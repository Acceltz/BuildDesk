//! Paso 4.5f: los audios de los chats de trabajo pasados a texto en este PC, sin internet, con Whisper
//! (whisper.cpp). El servicio los pasa solos, por detrás y uno a la vez ([`Turno`]); el texto queda en la fila del
//! mensaje (`wa_mensajes.transcripcion`, migración 0016), entra al buscador y Claude lo lee por `claude_chats`.
//!
//! Whisper no viene en el repositorio (pesa 600 MB): `instalar.cmd` lo copia a `whisper\` junto al programa. Si no
//! está, no se transcribe nada y Configuración lo dice. Las notas de voz de WhatsApp son Ogg Opus, que whisper-cli
//! no lee: se pasan antes a WAV aquí mismo, con librerías de Rust ([`opus_a_wav`]).

use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use nucleo::base::SqlitePool;
use nucleo::carpeta::Carpeta;
use tracing::{error, info, warn};

/// Para probar a mano con otra carpeta de Whisper (la que tiene `bin\whisper-cli.exe` y el modelo `ggml-*.bin`).
pub const VARIABLE: &str = "TABLERO_WHISPER";

/// Cada cuánto se mira, sin nada en curso, si llegaron audios nuevos.
const CADA: Duration = Duration::from_secs(60);

/// Lo más que se espera un audio (uno muy largo, con el PC ocupado, a poca prioridad).
const ESPERA: Duration = Duration::from_secs(60 * 60);

/// Dónde está Whisper en este PC.
#[derive(Debug, Clone)]
pub struct Whisper {
    pub exe: PathBuf,
    pub modelo: PathBuf,
}

/// `whisper\` junto al programa (o la carpeta de `TABLERO_WHISPER`). `None`: no está instalado.
pub fn ubicar() -> Option<Whisper> {
    let carpeta = match std::env::var_os(VARIABLE) {
        Some(c) => PathBuf::from(c),
        None => std::env::current_exe().ok()?.parent()?.join("whisper"),
    };
    en(&carpeta)
}

/// Whisper en esa carpeta: `whisper-cli.exe` (en `bin\` o suelto) y un modelo `ggml-*.bin`.
pub fn en(carpeta: &Path) -> Option<Whisper> {
    let exe = [carpeta.join("bin").join("whisper-cli.exe"), carpeta.join("whisper-cli.exe")]
        .into_iter()
        .find(|p| p.is_file())?;
    let modelo = std::fs::read_dir(carpeta)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("bin"))
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("ggml-"))
        })
        .min()?;
    Some(Whisper { exe, modelo })
}

// ---------------------------------------------------------------- el turno del servicio

/// Lo que lleva el servicio: como mucho una tarea pasando audios. Se suelta (y con ella whisper-cli) al cerrar.
#[derive(Default)]
pub struct Turno {
    tarea: Option<tokio::task::JoinHandle<()>>,
    mirado: Option<Instant>,
}

impl Turno {
    /// En cada pulso del servicio: si no hay nada en curso y pasó un minuto, pasa los audios pendientes, uno a la
    /// vez, del más nuevo al más viejo. Lo que estaba a medias al cerrar se retoma al abrir (sigue pendiente).
    pub fn lanzar(&mut self, pool: &SqlitePool, carpeta: &Carpeta, org: &str) {
        if self.tarea.as_ref().is_some_and(|t| !t.is_finished())
            || self.mirado.is_some_and(|m| m.elapsed() < CADA)
        {
            return;
        }
        self.mirado = Some(Instant::now());
        let Some(w) = ubicar() else { return };
        let (pool, carpeta, org) = (pool.clone(), carpeta.clone(), org.to_string());
        self.tarea = Some(tokio::spawn(async move {
            let transcribir = |archivo: PathBuf| {
                let w = w.clone();
                async move { transcribir(&w, &archivo).await }
            };
            match pasar_pendientes(&pool, &carpeta, &org, transcribir).await {
                Ok(0) => {}
                Ok(n) => info!("Audios: {n} pasados a texto"),
                Err(e) => error!("No se pudieron pasar audios a texto: {e:#}"),
            }
        }));
    }

    /// Al cerrar: se corta lo que esté pasando (whisper-cli se cierra) y ese audio queda pendiente.
    pub fn parar(&mut self) {
        if let Some(t) = self.tarea.take() {
            t.abort();
        }
    }
}

impl Drop for Turno {
    fn drop(&mut self) {
        self.parar();
    }
}

// ---------------------------------------------------------------- los pendientes

/// El siguiente audio por pasar: de un chat de trabajo (la vista `claude_chats`, que deja fuera los personales),
/// ya bajado y sin texto todavía.
async fn siguiente(pool: &SqlitePool, org: &str) -> Result<Option<(String, String, String)>> {
    Ok(sqlx::query_as(
        "SELECT m.id, a.ruta, a.huella FROM wa_mensajes m JOIN wa_adjuntos a ON a.mensaje_id = m.id
         WHERE m.organizacion_id = ?1 AND m.tipo = 'audio' AND m.transcripcion_estado IS NULL
           AND a.huella IS NOT NULL AND m.chat_id IN (SELECT id FROM claude_chats WHERE organizacion_id = ?1)
         ORDER BY m.fecha DESC LIMIT 1",
    )
    .bind(org)
    .fetch_optional(pool)
    .await?)
}

/// Pasa a texto todos los audios pendientes, uno a la vez, con `transcribir` (whisper-cli, o uno de mentira en las
/// pruebas). Un audio que falla queda marcado «fallo» y no se vuelve a intentar solo. Devuelve cuántos quedaron
/// con texto. La base no queda ocupada mientras Whisper trabaja: solo se lee el siguiente y se guarda el texto.
pub async fn pasar_pendientes<F, Fut>(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    org: &str,
    transcribir: F,
) -> Result<usize>
where
    F: Fn(PathBuf) -> Fut,
    Fut: Future<Output = Result<String>>,
{
    let mut hechos = 0;
    let mut anterior = None;
    while let Some((id, ruta, huella)) = siguiente(pool, org).await? {
        // Si no se pudo guardar el anterior (el chat dejó de ser de trabajo a mitad), no se repite en bucle.
        if anterior.as_ref() == Some(&id) {
            bail!("el audio {id} no se pudo guardar");
        }
        // El mismo audio reenviado a otro chat ya tiene su texto: no se vuelve a pasar.
        let ya: Option<String> = sqlx::query_scalar(
            "SELECT m.transcripcion FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id
             WHERE a.organizacion_id = ? AND a.huella = ? AND m.transcripcion_estado = 'hecha' LIMIT 1",
        )
        .bind(org)
        .bind(&huella)
        .fetch_optional(pool)
        .await?;
        let resultado = match ya {
            Some(texto) => Ok(texto),
            None => {
                let archivo = carpeta.raiz().join(&ruta);
                if archivo.is_file() {
                    transcribir(archivo).await
                } else {
                    Err(anyhow::anyhow!("el archivo ya no está en la carpeta"))
                }
            }
        };
        let (texto, estado) = match resultado {
            Ok(t) => (Some(t), "hecha"),
            Err(e) => {
                // En el registro va el id, nunca lo que dice el audio.
                warn!("No se pudo pasar a texto el audio del mensaje {id}: {e:#}");
                (None, "fallo")
            }
        };
        sqlx::query(
            "UPDATE wa_mensajes SET transcripcion = ?1, transcripcion_estado = ?2
             WHERE organizacion_id = ?3 AND id = ?4 AND transcripcion_estado IS NULL
               AND chat_id IN (SELECT id FROM claude_chats WHERE organizacion_id = ?3)",
        )
        .bind(&texto)
        .bind(estado)
        .bind(org)
        .bind(&id)
        .execute(pool)
        .await?;
        if texto.is_some() {
            hechos += 1;
        }
        anterior = Some(id);
    }
    Ok(hechos)
}

// ---------------------------------------------------------------- whisper-cli

/// Pasa un audio a texto con whisper-cli, en español, sin ventana, con poca prioridad y menos de la mitad de los
/// núcleos (el PC sigue andando). Si el Tablero se cierra, whisper-cli se cierra con él.
pub async fn transcribir(w: &Whisper, archivo: &Path) -> Result<String> {
    // Ogg Opus (las notas de voz de WhatsApp): a WAV en un archivo temporal que se borra al terminar.
    let datos = tokio::fs::read(archivo)
        .await
        .context("no se pudo leer el audio")?;
    let _temporal;
    let entrada = if es_opus(&datos) {
        let wav = tokio::task::spawn_blocking(move || opus_a_wav(&datos)).await??;
        let ruta =
            std::env::temp_dir().join(format!("tablero-audio-{}.wav", uuid::Uuid::new_v4()));
        tokio::fs::write(&ruta, wav)
            .await
            .context("no se pudo preparar el audio")?;
        _temporal = Temporal(ruta.clone());
        ruta
    } else {
        archivo.to_path_buf()
    };
    let hilos = std::thread::available_parallelism()
        .map_or(2, |n| n.get() / 2)
        .clamp(1, 8);
    let mut orden = tokio::process::Command::new(&w.exe);
    orden
        .arg("-m")
        .arg(&w.modelo)
        .args(["-l", "es", "-nt", "-np", "-t", &hilos.to_string(), "-f"])
        .arg(&entrada)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    // Sin ventana negra (n.º 131) y con prioridad «por debajo de lo normal».
    #[cfg(windows)]
    orden.creation_flags(0x0800_0000 | 0x0000_4000);
    let hijo = orden.spawn().context("no se pudo abrir whisper-cli")?;
    #[cfg(windows)]
    crate::asistente::programa::al_trabajo(&hijo);
    let salida = tokio::time::timeout(ESPERA, hijo.wait_with_output())
        .await
        .context("whisper-cli no terminó a tiempo")?
        .context("whisper-cli se cerró")?;
    if !salida.status.success() {
        let error = String::from_utf8_lossy(&salida.stderr);
        let ultima = error.lines().rev().find(|l| !l.trim().is_empty());
        bail!(
            "whisper-cli no pudo ({}): {}",
            salida.status,
            ultima.unwrap_or("sin detalle")
        );
    }
    Ok(limpiar(&String::from_utf8_lossy(&salida.stdout)))
}

/// Lo que imprime whisper-cli (`-nt`): renglones con espacios al principio; queda un solo párrafo.
fn limpiar(salida: &str) -> String {
    salida
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Un archivo temporal que se borra al soltarlo (también si se corta la tarea al cerrar).
struct Temporal(PathBuf);

impl Drop for Temporal {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

// ---------------------------------------------------------------- Ogg Opus a WAV

/// Ogg con Opus adentro (la cabecera `OpusHead` va en la primera página).
pub fn es_opus(datos: &[u8]) -> bool {
    datos.starts_with(b"OggS") && datos.windows(8).take(80).any(|v| v == b"OpusHead")
}

/// Lo que Whisper quiere: WAV de 16 kHz, mono, 16 bits.
const TASA: u32 = 16_000;

/// Decodifica un Ogg Opus a WAV (16 kHz, mono). Librerías de Rust: `ogg` para separar los paquetes y
/// `opus-decoder` para el sonido (sin código en C ni programas de afuera).
pub fn opus_a_wav(datos: &[u8]) -> Result<Vec<u8>> {
    let mut lector = ogg::PacketReader::new(std::io::Cursor::new(datos));
    let cabecera = lector
        .read_packet()?
        .context("el audio está vacío")?
        .data;
    if !cabecera.starts_with(b"OpusHead") || cabecera.len() < 19 {
        bail!("no es un audio Opus");
    }
    // Lo que el codificador pide saltar al principio, contado a 48 kHz.
    let saltar = u16::from_le_bytes([cabecera[10], cabecera[11]]) as usize * TASA as usize / 48_000;
    let mut decodificador = opus_decoder::OpusDecoder::new(TASA, 1)
        .map_err(|e| anyhow::anyhow!("no se pudo preparar el decodificador: {e}"))?;
    let mut cuadro = vec![0i16; decodificador.max_frame_size_per_channel()];
    let mut muestras: Vec<i16> = Vec::new();
    let mut primero = true;
    while let Some(paquete) = lector.read_packet()? {
        // El segundo paquete son las etiquetas (OpusTags), no sonido.
        if std::mem::take(&mut primero) && paquete.data.starts_with(b"OpusTags") {
            continue;
        }
        let n = decodificador
            .decode(&paquete.data, &mut cuadro, false)
            .map_err(|e| anyhow::anyhow!("audio dañado: {e}"))?;
        muestras.extend_from_slice(&cuadro[..n]);
    }
    let muestras = muestras.get(saltar..).unwrap_or_default();
    if muestras.is_empty() {
        bail!("el audio no tiene sonido");
    }
    Ok(wav(muestras))
}

/// Un WAV PCM de 16 bits, mono, a [`TASA`].
fn wav(muestras: &[i16]) -> Vec<u8> {
    let bytes = (muestras.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + bytes as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + bytes).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes()); // tamaño del bloque fmt
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // mono
    w.extend_from_slice(&TASA.to_le_bytes());
    w.extend_from_slice(&(TASA * 2).to_le_bytes()); // bytes por segundo
    w.extend_from_slice(&2u16.to_le_bytes()); // bytes por muestra
    w.extend_from_slice(&16u16.to_le_bytes()); // bits
    w.extend_from_slice(b"data");
    w.extend_from_slice(&bytes.to_le_bytes());
    for m in muestras {
        w.extend_from_slice(&m.to_le_bytes());
    }
    w
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::config::Organizacion;

    const ORG: &str = "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5";
    /// Un tono de 1 s en Ogg Opus, hecho con un codificador de Opus aparte (no es una voz ni un audio de nadie).
    const TONO: &[u8] = include_bytes!("../tests/audios/tono-1s.ogg");

    #[test]
    fn un_ogg_opus_pasa_a_wav_de_16_khz() {
        assert!(es_opus(TONO));
        let w = opus_a_wav(TONO).unwrap();
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), 16_000);
        let muestras = (w.len() - 44) / 2;
        // 1 s a 16 kHz (más o menos un cuadro de 20 ms por el relleno del final).
        assert!((15_500..=16_700).contains(&muestras), "{muestras} muestras");
        // Suena: no es silencio.
        let alto = w[44..]
            .chunks(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs())
            .max()
            .unwrap();
        assert!(alto > 1000, "pico {alto}");
        // Lo que no es Opus no se decodifica (whisper-cli lee directo mp3, wav, flac y Ogg Vorbis).
        assert!(!es_opus(b"RIFF....WAVE"));
        assert!(opus_a_wav(b"OggS basura").is_err());
        assert!(opus_a_wav(&TONO[..200]).is_err());
    }

    /// A mano, con el Whisper de verdad y un audio inventado (nunca uno real del usuario):
    /// `TABLERO_WHISPER=<carpeta de whisper> TABLERO_AUDIO_PRUEBA=<nota.ogg> cargo test -p tablero --lib
    /// whisper_de_verdad -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "usa el Whisper instalado en el PC; se corre a mano"]
    async fn whisper_de_verdad() {
        let w = ubicar().expect("falta TABLERO_WHISPER con whisper-cli y el modelo");
        let audio = std::env::var_os("TABLERO_AUDIO_PRUEBA").expect("falta TABLERO_AUDIO_PRUEBA");
        let inicio = Instant::now();
        let texto = transcribir(&w, Path::new(&audio)).await.unwrap();
        println!("({:.0} s) {texto}", inicio.elapsed().as_secs_f64());
        assert!(!texto.is_empty());
    }

    #[test]
    fn lo_que_imprime_whisper_queda_en_un_parrafo() {
        assert_eq!(
            limpiar("\r\n Buenos días.\r\n  El vaciado es el viernes.\r\n"),
            "Buenos días. El vaciado es el viernes."
        );
        assert_eq!(limpiar("\n\n"), "");
    }

    #[test]
    fn whisper_se_busca_en_su_carpeta() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(en(tmp.path()).is_none());
        std::fs::create_dir(tmp.path().join("bin")).unwrap();
        std::fs::write(tmp.path().join("bin").join("whisper-cli.exe"), b"").unwrap();
        assert!(en(tmp.path()).is_none(), "sin modelo no sirve");
        std::fs::write(tmp.path().join("ggml-prueba.bin"), b"").unwrap();
        let w = en(tmp.path()).unwrap();
        assert!(w.exe.ends_with("whisper-cli.exe") && w.modelo.ends_with("ggml-prueba.bin"));
    }

    async fn base_con_audios(tmp: &Path) -> (SqlitePool, Carpeta) {
        let carpeta = Carpeta::en(tmp).unwrap();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(
            &pool,
            &Organizacion {
                id: ORG.into(),
                nombre: "Prueba".into(),
            },
        )
        .await
        .unwrap();
        for sql in [
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
             VALUES ('obra', ?1, 'g1@g.us', 'Obra · comité', 1, 'trabajo', 'x'),
                    ('casa', ?1, 'g2@g.us', 'Familia', 1, 'sin_decidir', 'x'),
                    ('etiq', ?1, 'g3@g.us', 'Trabajo pero personal', 1, 'trabajo', 'x')",
            "INSERT INTO etiquetas (id, organizacion_id, nombre, creada) VALUES ('p', ?1, 'Personal', 'x')",
            "INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado)
             VALUES (?1, 'p', 'wa_chat', 'etiq', 'manual', 'x')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio, fecha,
                 texto, tipo, creado) VALUES
             ('a1', ?1, 'obra', 'A1', '573000000001', 'Residente', 0, '2026-12-01T10:00:00Z', '', 'audio', 'x'),
             ('a2', ?1, 'obra', 'A2', '573000000001', 'Residente', 0, '2026-12-02T10:00:00Z', '', 'audio', 'x'),
             ('a3', ?1, 'obra', 'A3', '573000000001', 'Residente', 0, '2026-12-03T10:00:00Z', '', 'audio', 'x'),
             ('a4', ?1, 'obra', 'A4', '573000000001', 'Residente', 0, '2026-12-04T10:00:00Z', '', 'audio', 'x'),
             ('a5', ?1, 'obra', 'A5', '573000000002', 'Almacén', 0, '2026-12-05T10:00:00Z', '', 'audio', 'x'),
             ('c1', ?1, 'casa', 'C1', '573000000009', 'Tía', 0, '2026-12-06T10:00:00Z', '', 'audio', 'x'),
             ('e1', ?1, 'etiq', 'E1', '573000000008', 'Primo', 0, '2026-12-07T10:00:00Z', '', 'audio', 'x')",
            // a4 todavía no se ha bajado (sin huella); a5 es el mismo archivo que a2 (reenviado); a3 ya no está.
            "INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, ruta, huella) VALUES
             ('x1', ?1, 'a1', 'a1.ogg', 'audio', 'whatsapp/medios/g1/a1.ogg', 'h1'),
             ('x2', ?1, 'a2', 'a2.ogg', 'audio', 'whatsapp/medios/g1/a2.ogg', 'h2'),
             ('x3', ?1, 'a3', 'a3.ogg', 'audio', 'whatsapp/medios/g1/no-esta.ogg', 'h3'),
             ('x4', ?1, 'a4', 'a4.ogg', 'audio', 'whatsapp/medios/g1/a4.ogg', NULL),
             ('x5', ?1, 'a5', 'a5.ogg', 'audio', 'whatsapp/medios/g1/a2.ogg', 'h2'),
             ('y1', ?1, 'c1', 'c1.ogg', 'audio', 'whatsapp/medios/g2/c1.ogg', 'h4'),
             ('y2', ?1, 'e1', 'e1.ogg', 'audio', 'whatsapp/medios/g3/e1.ogg', 'h5')",
        ] {
            sqlx::query(sql).bind(ORG).execute(&pool).await.unwrap();
        }
        let medios = carpeta.raiz().join("whatsapp/medios");
        for r in ["g1/a1.ogg", "g1/a2.ogg", "g2/c1.ogg", "g3/e1.ogg"] {
            std::fs::create_dir_all(medios.join(r).parent().unwrap()).unwrap();
            std::fs::write(medios.join(r), TONO).unwrap();
        }
        (pool, carpeta)
    }

    async fn estado(pool: &SqlitePool, id: &str) -> (Option<String>, Option<String>) {
        sqlx::query_as("SELECT transcripcion, transcripcion_estado FROM wa_mensajes WHERE id = ?")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    /// Con un «transcriptor» de mentira: solo los audios bajados de chats de trabajo (no los personales ni los sin
    /// decidir), uno a la vez; lo que falla queda marcado y no se repite; el texto entra al buscador y a Claude.
    #[tokio::test]
    async fn pasa_los_audios_de_trabajo_y_quedan_en_el_buscador() {
        let tmp = tempfile::tempdir().unwrap();
        let (pool, carpeta) = base_con_audios(tmp.path()).await;
        let pedidos = std::sync::Mutex::new(Vec::new());
        let transcriptor = |archivo: PathBuf| {
            let nombre = archivo.file_name().unwrap().to_string_lossy().into_owned();
            pedidos.lock().unwrap().push(nombre.clone());
            async move {
                match nombre.as_str() {
                    "a1.ogg" => bail!("whisper-cli se cayó"),
                    _ => Ok("El vaciado de la losa queda para el viernes".to_string()),
                }
            }
        };
        let hechos = pasar_pendientes(&pool, &carpeta, ORG, transcriptor)
            .await
            .unwrap();
        // a5 (el más nuevo) se pasa; a2 es el mismo archivo y toma su texto sin volver a Whisper; a3 no está; a1
        // falla. Del más nuevo al más viejo.
        assert_eq!(*pedidos.lock().unwrap(), ["a2.ogg", "a1.ogg"]);
        assert_eq!(hechos, 2);
        let texto = Some("El vaciado de la losa queda para el viernes".to_string());
        assert_eq!(estado(&pool, "a5").await, (texto.clone(), Some("hecha".into())));
        assert_eq!(estado(&pool, "a2").await, (texto, Some("hecha".into())));
        assert_eq!(estado(&pool, "a3").await, (None, Some("fallo".into())));
        assert_eq!(estado(&pool, "a1").await, (None, Some("fallo".into())));
        assert_eq!(estado(&pool, "a4").await, (None, None), "sin bajar todavía");
        assert_eq!(estado(&pool, "c1").await, (None, None), "chat sin decidir");
        assert_eq!(estado(&pool, "e1").await, (None, None), "chat con la etiqueta Personal");

        // Otra vuelta: nada se repite (ni lo que falló).
        pedidos.lock().unwrap().clear();
        let otra = pasar_pendientes(&pool, &carpeta, ORG, transcriptor)
            .await
            .unwrap();
        assert_eq!(otra, 0);
        assert!(pedidos.lock().unwrap().is_empty());

        // El buscador lo encuentra y lleva al mensaje del audio.
        let hallados = nucleo::busqueda::buscar(&pool, ORG, "losa viernes", None, 10)
            .await
            .unwrap();
        let mut ids: Vec<_> = hallados.iter().map(|h| h.objeto_id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["a2", "a5"]);
        assert_eq!(hallados[0].chat_id.as_deref(), Some("obra"));
        assert_eq!(hallados[0].titulo, "Obra · comité");

        // Claude lo lee por la vista de lo de trabajo.
        let para_claude: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM wa_mensajes m JOIN claude_chats w ON w.id = m.chat_id
             WHERE m.transcripcion LIKE '%vaciado%'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(para_claude, 2);

        // Al borrar el mensaje, su texto se va con él (está en la misma fila).
        sqlx::query("DELETE FROM wa_adjuntos WHERE mensaje_id = 'a5'")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM wa_mensajes WHERE id = 'a5'")
            .execute(&pool)
            .await
            .unwrap();
        let quedan: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM wa_mensajes WHERE transcripcion LIKE '%vaciado%'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(quedan, 1);
    }

    /// Un chat que pasa a ser de trabajo: sus audios ya bajados entran a la fila sin hacer nada más.
    #[tokio::test]
    async fn un_chat_que_pasa_a_trabajo_entra_a_la_fila() {
        let tmp = tempfile::tempdir().unwrap();
        let (pool, carpeta) = base_con_audios(tmp.path()).await;
        sqlx::query("UPDATE wa_mensajes SET transcripcion_estado = 'fallo' WHERE chat_id = 'obra'")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE wa_chats SET marca = 'trabajo' WHERE id = 'casa'")
            .execute(&pool)
            .await
            .unwrap();
        let hechos = pasar_pendientes(&pool, &carpeta, ORG, |_| async {
            Ok::<_, anyhow::Error>(String::new())
        })
        .await
        .unwrap();
        assert_eq!(hechos, 1);
        // Un audio sin palabras queda «hecho» con el texto vacío (no se repite) y no ensucia el buscador.
        assert_eq!(estado(&pool, "c1").await, (Some(String::new()), Some("hecha".into())));
        let filas: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM busqueda WHERE objeto_id = 'c1'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(filas, 1, "solo la del mensaje");
    }
}
