//! 0.4.3 instalador: el modelo de voz (Whisper, para pasar los audios a texto) se baja solo.
//!
//! - **Cuándo:** un minuto después de abrir BuildDesk, si el modelo no está ni junto al programa (`instalar.cmd`) ni en
//!   `datos\whisper` ([`tablero::whisper::ubicar`]). Por detrás, sin ventana y sin frenar el arranque; si se corta o no
//!   hay internet, vuelve a intentar cada media hora mientras BuildDesk esté abierto y sigue donde quedó.
//! - **De dónde:** solo de [`FUENTE`] (el modelo publicado de whisper.cpp, en una versión fija), solo por https, y solo
//!   se acepta si mide [`TAMANO`] y su sha256 es [`SHA256`] (fijos en el programa). Al redirigir, solo a los servidores
//!   de esa misma página (`huggingface.co` y `*.hf.co`).
//! - **Adónde:** se baja a `datos\whisper\<modelo>.parcial` ([`parcial_en`]; nunca a la carpeta temporal de Windows,
//!   ni a `datos\temporal`, que se limpia de lo que lleva un día sin tocarse y en una conexión lenta la bajada puede
//!   tardar más, n.º 887) y, ya revisado el sha256, se le quita el `.parcial`: queda en `datos\whisper`, en la carpeta
//!   de datos (actualizar o desinstalar el programa no lo borra). Un `.parcial` nunca se usa como modelo.
//! - Mientras no está, los audios esperan su texto; el servicio los pasa solos cuando llega (mira cada minuto).
//! - La copia de pruebas (debug) solo baja si se le da otra fuente con `TABLERO_WHISPER_FUENTE`
//!   («dirección|sha256|tamaño», un servidor de mentira): nunca baja los 574 MB de verdad.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::vida::anotar;

/// El modelo de siempre (`ggml-large-v3-turbo-q5_0.bin`), en la versión fija de la página de whisper.cpp.
pub const FUENTE: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin";
/// Su huella: la misma del modelo que copia `instalar.cmd`.
pub const SHA256: &str = "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2";
/// Lo que mide (574 MB); nada más grande se acepta.
pub const TAMANO: u64 = 574_041_195;
/// Variable de la copia de pruebas: otra fuente, «dirección|sha256|tamaño».
pub const VARIABLE: &str = "TABLERO_WHISPER_FUENTE";
const PRIMERA: Duration = Duration::from_secs(60);
const REINTENTO: Duration = Duration::from_secs(30 * 60);
/// Lo que debe quedar libre en el disco además del modelo.
const MARGEN: u64 = 1024 * 1024 * 1024;

/// De dónde y qué se baja.
#[derive(Debug, Clone)]
pub struct Fuente {
    pub url: String,
    pub sha256: String,
    pub tamano: u64,
}

/// La fuente fija; en la copia de pruebas, solo la de `TABLERO_WHISPER_FUENTE` (sin ella no baja nada).
pub fn fuente() -> Option<Fuente> {
    if !cfg!(debug_assertions) {
        return Some(Fuente {
            url: FUENTE.into(),
            sha256: SHA256.into(),
            tamano: TAMANO,
        });
    }
    let v = std::env::var(VARIABLE).ok()?;
    let mut partes = v.split('|');
    Some(Fuente {
        url: partes.next()?.to_string(),
        sha256: partes.next()?.to_lowercase(),
        tamano: partes.next()?.parse().ok()?,
    })
}

/// Lo que se ve en Sistema › Avisos › Visor y audios a texto.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Vista {
    /// "" (todavía no miró), "bajando", "esperando" (se cortó o no hay internet: vuelve a intentar sola), "listo" o
    /// "no_baja" (la copia de pruebas, o un procesador en el que Whisper no sirve).
    pub estado: &'static str,
    pub porcentaje: u8,
    /// Por qué espera, en palabras.
    pub detalle: String,
}

static VISTA: Mutex<Vista> = Mutex::new(Vista {
    estado: "",
    porcentaje: 0,
    detalle: String::new(),
});

pub fn vista() -> Vista {
    VISTA.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn poner(estado: &'static str, porcentaje: u8, detalle: &str) {
    let mut v = VISTA.lock().unwrap_or_else(|e| e.into_inner());
    v.estado = estado;
    v.porcentaje = porcentaje;
    v.detalle = detalle.to_string();
}

/// Corre mientras BuildDesk está abierto: si falta el modelo, lo baja (y reintenta hasta tenerlo).
pub async fn vigilar(datos: PathBuf) {
    tokio::time::sleep(PRIMERA).await;
    loop {
        if tablero::whisper::ubicar(&datos).is_some() {
            return poner("listo", 100, "");
        }
        if !tablero::whisper::procesador_sirve() {
            return poner(
                "no_baja",
                0,
                "el procesador de este PC no sirve para Whisper",
            );
        }
        let Some(f) = fuente() else {
            return poner("no_baja", 0, "la copia de pruebas no baja el modelo");
        };
        let parcial = parcial_en(&datos);
        let destino = tablero::whisper::carpeta_bajada(&datos).join(tablero::whisper::MODELO);
        let ya = fs::metadata(&parcial).map(|m| m.len()).unwrap_or(0);
        let falta = f.tamano.saturating_sub(ya);
        if nucleo::disco::espacio(&datos).is_some_and(|(libre, _)| libre < falta + MARGEN) {
            poner(
                "esperando",
                0,
                &format!(
                    "falta espacio en el disco: hacen falta {} libres",
                    nucleo::disco::tamano(falta + MARGEN)
                ),
            );
        } else {
            poner("bajando", porcentaje(ya, f.tamano), "");
            anotar("Modelo de voz: bajándolo (no estaba en este PC).");
            let avance = |n: u64| {
                let p = porcentaje(n, f.tamano);
                if vista().porcentaje != p {
                    poner("bajando", p, "");
                }
            };
            match bajar(&f, &parcial, &destino, &avance).await {
                Ok(()) => {
                    anotar("Modelo de voz: listo; los audios se pasan a texto solos.");
                    return poner("listo", 100, "");
                }
                Err(e) => {
                    anotar(&format!(
                        "Modelo de voz: no se pudo terminar de bajar ({e}); se vuelve a intentar solo."
                    ));
                    let p = porcentaje(
                        fs::metadata(&parcial).map(|m| m.len()).unwrap_or(0),
                        f.tamano,
                    );
                    poner("esperando", p, &e);
                }
            }
        }
        tokio::time::sleep(REINTENTO).await;
    }
}

/// Dónde queda lo bajado a medias: junto al modelo, fuera de `datos\temporal` (n.º 887).
pub fn parcial_en(datos: &Path) -> PathBuf {
    tablero::whisper::carpeta_bajada(datos).join(format!("{}.parcial", tablero::whisper::MODELO))
}

fn porcentaje(n: u64, de: u64) -> u8 {
    if de == 0 {
        return 0;
    }
    (n.min(de) * 100 / de) as u8
}

/// Los servidores a los que se puede ir (por su nombre), además de lo de la copia de pruebas. 0.4.4 voz: la voz de
/// Claude (`voz_claude.rs`) baja con este mismo código, de GitHub.
pub type Servidores = fn(&str) -> bool;

/// Los de Whisper: la página del modelo y sus servidores de archivos.
fn de_whisper(host: &str) -> bool {
    host == "huggingface.co" || host.ends_with(".hf.co")
}

/// ¿Se puede ir a `u`? La fuente fija y, al redirigir, sus servidores de archivos; siempre por https. En la copia de
/// pruebas, también http a este mismo PC (el servidor de mentira).
fn permitida(u: &reqwest::Url, servidores: Servidores) -> bool {
    let host = u.host_str().unwrap_or_default();
    match u.scheme() {
        "http" => cfg!(debug_assertions) && matches!(host, "127.0.0.1" | "localhost"),
        "https" => {
            cfg!(debug_assertions)
                || (u.username().is_empty()
                    && u.password().is_none()
                    && u.port().is_none()
                    && servidores(host))
        }
        _ => false,
    }
}

fn cliente(servidores: Servidores) -> Result<reqwest::Client, String> {
    let redirigir = reqwest::redirect::Policy::custom(move |a| {
        if a.previous().len() >= 10 {
            a.error("demasiadas redirecciones")
        } else if permitida(a.url(), servidores) {
            a.follow()
        } else {
            a.error("la página del modelo mandó a otro sitio")
        }
    });
    reqwest::Client::builder()
        .redirect(redirigir)
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .user_agent(concat!("BuildDesk/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

/// Baja `f` a `parcial` (siguiendo donde quedó si ya hay un pedazo), revisa tamaño y sha256 y, si todo está bien, lo
/// pasa a `destino`. `avance` recibe lo bajado hasta ahora. Si el archivo no es el esperado, no queda nada; si solo se
/// cortó, el pedazo queda para la próxima vez.
pub async fn bajar(
    f: &Fuente,
    parcial: &Path,
    destino: &Path,
    avance: &(dyn Fn(u64) + Sync),
) -> Result<(), String> {
    bajar_de(f, parcial, destino, avance, de_whisper).await
}

/// [`bajar`], solo desde `servidores` (0.4.4 voz).
pub async fn bajar_de(
    f: &Fuente,
    parcial: &Path,
    destino: &Path,
    avance: &(dyn Fn(u64) + Sync),
    servidores: Servidores,
) -> Result<(), String> {
    let url = reqwest::Url::parse(&f.url).map_err(|e| e.to_string())?;
    if !permitida(&url, servidores) {
        return Err("la dirección del modelo no es la de siempre".into());
    }
    for dir in [parcial.parent(), destino.parent()].into_iter().flatten() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut ya = fs::metadata(parcial).map(|m| m.len()).unwrap_or(0);
    if ya > f.tamano {
        let _ = fs::remove_file(parcial);
        ya = 0;
    }
    if ya < f.tamano {
        ya = traer(f, url, parcial, ya, avance, servidores).await?;
    }
    avance(ya);
    if ya != f.tamano {
        return Err("se cortó la descarga".into());
    }
    let (p, sha) = (parcial.to_path_buf(), f.sha256.clone());
    let huella = tokio::task::spawn_blocking(move || sha256_de(&p))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    if huella != sha {
        let _ = fs::remove_file(parcial);
        return Err("el archivo bajado no es el modelo esperado (otra huella): se descartó".into());
    }
    fs::rename(parcial, destino).map_err(|e| e.to_string())
}

/// Pide desde el byte `ya` y lo agrega a `parcial`. Devuelve cuánto hay al terminar (o se corta con error).
async fn traer(
    f: &Fuente,
    url: reqwest::Url,
    parcial: &Path,
    mut ya: u64,
    avance: &(dyn Fn(u64) + Sync),
    servidores: Servidores,
) -> Result<u64, String> {
    let mut pedido = cliente(servidores)?.get(url);
    if ya > 0 {
        pedido = pedido.header(reqwest::header::RANGE, format!("bytes={ya}-"));
    }
    let mut r = pedido
        .send()
        .await
        .map_err(|e| format!("no se pudo llegar a la página del modelo ({e})"))?;
    let sigue = r.status() == reqwest::StatusCode::PARTIAL_CONTENT
        && r.headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with(&format!("bytes {ya}-")));
    if ya > 0 && !sigue {
        if r.status() != reqwest::StatusCode::OK {
            // No dejó seguir (416 u otro): se empieza de cero la próxima vez.
            let _ = fs::remove_file(parcial);
            return Err(format!(
                "la página del modelo respondió {}",
                r.status().as_u16()
            ));
        }
        ya = 0; // mandó el archivo entero: se empieza de nuevo
    } else if ya == 0 && !r.status().is_success() {
        return Err(format!(
            "la página del modelo respondió {}",
            r.status().as_u16()
        ));
    }
    if r.content_length().is_some_and(|n| ya + n > f.tamano) {
        return Err("el archivo de la página del modelo es más grande de lo esperado".into());
    }
    let mut archivo = if ya == 0 {
        File::create(parcial)
    } else {
        OpenOptions::new().append(true).open(parcial)
    }
    .map_err(|e| e.to_string())?;
    while let Some(trozo) = r
        .chunk()
        .await
        .map_err(|e| format!("se cortó la descarga ({e})"))?
    {
        if ya + trozo.len() as u64 > f.tamano {
            drop(archivo);
            let _ = fs::remove_file(parcial);
            return Err("el archivo de la página del modelo es más grande de lo esperado".into());
        }
        archivo.write_all(&trozo).map_err(|e| e.to_string())?;
        ya += trozo.len() as u64;
        avance(ya);
    }
    archivo.sync_all().map_err(|e| e.to_string())?;
    Ok(ya)
}

fn sha256_de(ruta: &Path) -> io::Result<String> {
    let mut f = File::open(ruta)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn huella(b: &[u8]) -> String {
        hex::encode(Sha256::digest(b))
    }

    fn modelo() -> Vec<u8> {
        (0..200_000u32).map(|i| (i % 251) as u8).collect()
    }

    async fn servidor(datos: &[u8]) -> (MockServer, Fuente) {
        let s = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/modelo.bin"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(datos.to_vec()))
            .mount(&s)
            .await;
        let f = Fuente {
            url: format!("{}/modelo.bin", s.uri()),
            sha256: huella(datos),
            tamano: datos.len() as u64,
        };
        (s, f)
    }

    #[tokio::test]
    async fn baja_revisa_y_lo_deja_en_su_sitio() {
        let tmp = ::pruebas::carpeta();
        let datos = modelo();
        let (_s, f) = servidor(&datos).await;
        let (parcial, destino) = (
            tmp.path().join("temporal/modelo-voz/m.parcial"),
            tmp.path().join("whisper/m.bin"),
        );
        let visto = std::sync::atomic::AtomicU64::new(0);
        bajar(&f, &parcial, &destino, &|n| {
            visto.store(n, std::sync::atomic::Ordering::Relaxed)
        })
        .await
        .unwrap();
        assert_eq!(fs::read(&destino).unwrap(), datos);
        assert!(!parcial.exists(), "el pedazo se renombró");
        assert_eq!(visto.into_inner(), datos.len() as u64);
    }

    /// Si se cortó, sigue desde donde quedó (pide con Range).
    #[tokio::test]
    async fn sigue_donde_quedo() {
        let tmp = ::pruebas::carpeta();
        let datos = modelo();
        let s = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/modelo.bin"))
            .and(header("range", "bytes=1000-"))
            .respond_with(
                ResponseTemplate::new(206)
                    .insert_header(
                        "content-range",
                        format!("bytes 1000-{}/{}", datos.len() - 1, datos.len()).as_str(),
                    )
                    .set_body_bytes(datos[1000..].to_vec()),
            )
            .expect(1)
            .mount(&s)
            .await;
        let f = Fuente {
            url: format!("{}/modelo.bin", s.uri()),
            sha256: huella(&datos),
            tamano: datos.len() as u64,
        };
        let parcial = tmp.path().join("t/m.parcial");
        fs::create_dir_all(parcial.parent().unwrap()).unwrap();
        fs::write(&parcial, &datos[..1000]).unwrap();
        let destino = tmp.path().join("whisper/m.bin");
        bajar(&f, &parcial, &destino, &|_| {}).await.unwrap();
        assert_eq!(fs::read(&destino).unwrap(), datos);
    }

    /// Otra huella: no queda nada (ni el pedazo ni el modelo).
    #[tokio::test]
    async fn otra_huella_no_deja_nada() {
        let tmp = ::pruebas::carpeta();
        let datos = modelo();
        let (_s, mut f) = servidor(&datos).await;
        f.sha256 = huella(b"otro");
        let (parcial, destino) = (tmp.path().join("t/m.parcial"), tmp.path().join("w/m.bin"));
        let e = bajar(&f, &parcial, &destino, &|_| {}).await.unwrap_err();
        assert!(e.contains("otra huella"), "{e}");
        assert!(!parcial.exists() && !destino.exists());
    }

    /// Más grande de lo esperado: se corta y no queda nada.
    #[tokio::test]
    async fn mas_grande_de_lo_esperado_se_descarta() {
        let tmp = ::pruebas::carpeta();
        let datos = modelo();
        let (_s, mut f) = servidor(&datos).await;
        f.tamano = 1000;
        let (parcial, destino) = (tmp.path().join("t/m.parcial"), tmp.path().join("w/m.bin"));
        let e = bajar(&f, &parcial, &destino, &|_| {}).await.unwrap_err();
        assert!(e.contains("más grande"), "{e}");
        assert!(!parcial.exists() && !destino.exists());
    }

    /// Un pedazo que no se puede seguir (el servidor manda todo de nuevo): se empieza de cero y queda bien.
    #[tokio::test]
    async fn sin_range_empieza_de_nuevo() {
        let tmp = ::pruebas::carpeta();
        let datos = modelo();
        let (_s, f) = servidor(&datos).await;
        let parcial = tmp.path().join("t/m.parcial");
        fs::create_dir_all(parcial.parent().unwrap()).unwrap();
        fs::write(&parcial, b"basura").unwrap();
        let destino = tmp.path().join("w/m.bin");
        bajar(&f, &parcial, &destino, &|_| {}).await.unwrap();
        assert_eq!(fs::read(&destino).unwrap(), datos);
    }

    /// La copia instalada solo va a la página del modelo, por https.
    /// N.º 887: con una conexión lenta la bajada puede tardar más de un día. Lo bajado a medias no está en
    /// `datos\temporal` (que se limpia de lo que lleva un día sin tocarse), así que sigue ahí; y nunca cuenta como
    /// modelo mientras sea `.parcial`.
    #[test]
    fn lo_bajado_a_medias_aguanta_la_limpieza_del_temporal() {
        let tmp = ::pruebas::carpeta();
        let carpeta = nucleo::carpeta::Carpeta::en(tmp.path()).unwrap();
        let parcial = parcial_en(carpeta.raiz());
        assert!(!parcial.starts_with(carpeta.temporal()));
        fs::create_dir_all(parcial.parent().unwrap()).unwrap();
        fs::write(&parcial, b"pedazo").unwrap();
        let hace_dos_dias = std::time::SystemTime::now() - Duration::from_secs(2 * 24 * 3600);
        let f = OpenOptions::new().write(true).open(&parcial).unwrap();
        f.set_modified(hace_dos_dias).unwrap();
        drop(f);
        // Lo viejo del temporal sí se va (como antes).
        let viejo = carpeta.temporal().join("viejo.txt");
        fs::create_dir_all(carpeta.temporal()).unwrap();
        fs::write(&viejo, b"x").unwrap();
        OpenOptions::new()
            .write(true)
            .open(&viejo)
            .unwrap()
            .set_modified(hace_dos_dias)
            .unwrap();
        carpeta.limpiar_temporal();
        assert!(!viejo.exists());
        assert_eq!(fs::read(&parcial).unwrap(), b"pedazo");
        assert!(
            tablero::whisper::en(parcial.parent().unwrap()).is_none(),
            "un .parcial no es modelo"
        );
    }

    #[test]
    fn solo_https_y_de_la_pagina_del_modelo() {
        let u = |s: &str| reqwest::Url::parse(s).unwrap();
        assert!(permitida(&u(FUENTE), de_whisper));
        assert!(permitida(
            &u("https://us.aws.cdn.hf.co/xet/abc"),
            de_whisper
        ));
        assert!(!permitida(&u("ftp://huggingface.co/x"), de_whisper));
        assert!(!permitida(&u("http://ejemplo.example/x"), de_whisper));
        if !cfg!(debug_assertions) {
            assert!(!permitida(&u("https://ejemplo.example/x"), de_whisper));
            assert!(!permitida(
                &u("https://huggingface.co.ejemplo.example/x"),
                de_whisper
            ));
        }
        assert_eq!(porcentaje(287_020_597, TAMANO), 49);
        assert_eq!(porcentaje(TAMANO + 5, TAMANO), 100);
        assert!(FUENTE.starts_with("https://") && FUENTE.ends_with(tablero::whisper::MODELO));
        assert_eq!(SHA256.len(), 64);
    }
}
