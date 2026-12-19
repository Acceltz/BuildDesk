//! 0.4.4 voz: lo que pide la pantalla de la voz de Claude, y lo que usa Claude para mandar un audio cuando el usuario
//! se lo pide («un modelo de voz para claude en caso de que yo quiera que le mandes un audio a alguien»).
//!
//! Para Claude (quien junte las versiones lo conecta a su herramienta de enviar «como audio"):
//! - [`preparar_audio`]`(d, chat, texto)`: dice el texto con la voz escogida en Sistema › Claude y deja la nota
//!   preparada (no sale nada). Si la voz no está, la baja primero (una sola vez).
//! - [`mandar_audio`]`(d, audio_id)`: la pone en la cola de envío, «Por salir» un minuto más lo que dura (para
//!   escucharla y cancelarla). Sale por la cola, que mira el interruptor; nunca de una.

use std::path::Path;

use chrono::Utc;
use nucleo::config::{Config, VozClaude};
use serde::Serialize;
use tablero::envio::cola::voz::{self, Audio, EnCola};
use tablero::voz_claude;

use super::{Datos, R};

fn en_palabras(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// La voz escogida, leída de config.toml en este momento (se cambia sin reabrir BuildDesk).
fn escogida(d: &Datos) -> VozClaude {
    Config::cargar(&d.carpeta.config())
        .map(|c| c.claude.voz)
        .unwrap_or_else(|_| d.config.claude.voz.clone())
}

/// Sistema › Claude, «Voz de Claude».
#[derive(Debug, Serialize)]
pub struct Estado {
    /// "" (no está), "bajando", "instalando", "lista" o "error".
    pub estado: &'static str,
    pub porcentaje: u8,
    pub detalle: String,
    /// Lo que se baja (una sola vez) y lo que ocupa ya bajada.
    pub tamano: u64,
    pub ocupa: u64,
    /// La voz escogida (0 a 9) y su velocidad.
    pub voz: u8,
    pub velocidad: f32,
    pub voces: Vec<&'static str>,
    pub velocidad_minima: f32,
    pub velocidad_maxima: f32,
    /// El tope de una nota, en segundos.
    pub tope: u32,
}

pub fn estado(d: &Datos) -> Estado {
    let raiz = d.carpeta.raiz();
    let v = crate::voz_claude::vista(raiz);
    let (voz, velocidad) = escogida(d).al_usar();
    Estado {
        estado: v.estado,
        porcentaje: v.porcentaje,
        detalle: v.detalle,
        tamano: voz_claude::tamano_total(),
        ocupa: voz_claude::ocupa(raiz),
        voz,
        velocidad,
        voces: voz_claude::VOCES.to_vec(),
        velocidad_minima: VozClaude::VELOCIDAD_MINIMA,
        velocidad_maxima: VozClaude::VELOCIDAD_MAXIMA,
        tope: voz_claude::TOPE_SEGUNDOS,
    }
}

/// La voz y la velocidad escogidas: se guardan sin reabrir BuildDesk.
pub fn guardar_voz(d: &Datos, voz: u8, velocidad: f32) -> R<()> {
    Config::guardar_voz_claude(&d.carpeta.config(), VozClaude { voz, velocidad })
        .map_err(|e| e.to_string())
}

/// «Bajar la voz»: empieza por detrás.
pub fn bajar(d: &Datos) {
    crate::voz_claude::bajar_en_fondo(d.carpeta.raiz().to_path_buf());
}

/// «Quitar la voz»: lo que liberó.
pub fn quitar(d: &Datos) -> R<u64> {
    voz_claude::quitar(d.carpeta.raiz()).map_err(en_palabras)
}

/// Dice `texto` en un hilo aparte (tarda unos segundos).
async fn decir(raiz: &Path, texto: &str, voz: u8, velocidad: f32) -> R<voz_claude::Nota> {
    let (r, t) = (raiz.to_path_buf(), texto.to_string());
    tokio::task::spawn_blocking(move || voz_claude::decir(&r, &t, voz, velocidad))
        .await
        .map_err(|e| e.to_string())?
        .map_err(en_palabras)
}

/// La voz tiene que estar: si no, se baja ahora (una sola vez; la pantalla dice «Preparando la voz…»).
async fn con_voz(d: &Datos) -> R<()> {
    if voz_claude::lista(d.carpeta.raiz()) {
        return Ok(());
    }
    crate::voz_claude::preparar(d.carpeta.raiz()).await
}

/// «Escuchar» una voz: la frase de muestra con esa voz y velocidad. Devuelve la ruta del .ogg dentro de `datos` (se
/// guarda: la segunda vez sale en seguida).
pub async fn escuchar(d: &Datos, voz: u8, velocidad: f32) -> R<String> {
    let (voz, velocidad) = VozClaude { voz, velocidad }.al_usar();
    let archivo = format!(
        "{}/{}/{voz}-{}.ogg",
        voz_claude::CARPETA,
        voz_claude::MUESTRAS,
        (velocidad * 100.0).round() as u32
    );
    let ruta = nucleo::carpeta::dentro(d.carpeta.raiz(), &archivo).ok_or("ruta de la muestra")?;
    if ruta.is_file() && voz_claude::lista(d.carpeta.raiz()) {
        return Ok(archivo);
    }
    con_voz(d).await?;
    let nota = decir(
        d.carpeta.raiz(),
        voz_claude::FRASE_DE_MUESTRA,
        voz,
        velocidad,
    )
    .await?;
    if let Some(dir) = ruta.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&ruta, &nota.ogg).map_err(|e| e.to_string())?;
    Ok(archivo)
}

/// Para Claude: dice `texto` con la voz escogida y deja la nota preparada para el chat `chat_id` (nada sale). Si la
/// voz no está, la baja primero.
pub async fn preparar_audio(d: &Datos, chat_id: &str, texto: &str) -> R<Audio> {
    let limpio = voz_claude::limpio(texto);
    if limpio.is_empty() {
        return Err("No hay nada que decir.".into());
    }
    if limpio.chars().count() > voz_claude::LARGO_MAXIMO {
        return Err(format!(
            "El texto es muy largo para una nota de voz (hasta unos {} minutos): acórtelo.",
            voz_claude::TOPE_SEGUNDOS / 60
        ));
    }
    con_voz(d).await?;
    let (voz, velocidad) = escogida(d).al_usar();
    let nota = decir(d.carpeta.raiz(), &limpio, voz, velocidad).await?;
    guardar(d, chat_id, &limpio, voz, velocidad, &nota).await
}

async fn guardar(
    d: &Datos,
    chat_id: &str,
    texto: &str,
    voz: u8,
    velocidad: f32,
    nota: &voz_claude::Nota,
) -> R<Audio> {
    voz::guardar(
        &d.pool,
        d.carpeta.raiz(),
        d.org(),
        chat_id,
        texto,
        voz,
        velocidad,
        nota,
    )
    .await
    .map_err(en_palabras)
}

/// Para Claude: pone la nota `audio_id` en la cola de envío, «Por salir» un minuto más lo que dura. Devuelve su id
/// en la cola. Sale por la cola (que mira el interruptor), nunca de una.
pub async fn mandar_audio(d: &Datos, audio_id: &str) -> R<String> {
    let segundos: Option<i64> =
        sqlx::query_scalar("SELECT segundos FROM voz_audios WHERE organizacion_id = ? AND id = ?")
            .bind(d.org())
            .bind(audio_id)
            .fetch_optional(&d.pool)
            .await
            .map_err(|e| e.to_string())?;
    let Some(s) = segundos else {
        return Err("Esa nota de voz ya no está.".into());
    };
    let sale = voz::por_salir_hasta(Utc::now(), s.clamp(0, i64::from(u32::MAX)) as u32);
    voz::encolar(&d.pool, d.org(), audio_id, sale)
        .await
        .map_err(en_palabras)
}

/// Las notas de voz en la cola (de un chat o de todas): las que esperan y las de las últimas 24 horas.
pub async fn en_cola(d: &Datos, chat_id: Option<&str>) -> R<Vec<EnCola>> {
    voz::en_cola(&d.pool, d.org(), chat_id, 24)
        .await
        .map_err(en_palabras)
}

/// «Cancelar» una nota que todavía espera.
pub async fn cancelar(d: &Datos, id: &str) -> R<()> {
    voz::cancelar(&d.pool, d.org(), id)
        .await
        .map_err(en_palabras)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    async fn datos(tmp: &::pruebas::Temporal) -> Datos {
        let d = Datos::de_prueba(tmp.path(), |c| {
            c.claude.voz = VozClaude {
                voz: 7,
                velocidad: 1.2,
            };
        })
        .await
        .con_config_guardada();
        d.sql(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
             VALUES ('w1', ?1, '573000000001@s.whatsapp.net', 'Ferretería', 0, 'x')",
        )
        .await;
        d
    }

    /// Lo que ve la pantalla: la voz escogida (de config.toml), las diez voces y que no está bajada.
    #[tokio::test]
    async fn el_estado_de_la_voz() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let e = estado(&d);
        assert_eq!((e.voz, e.velocidad), (7, 1.2));
        assert_eq!(e.voces.len(), 10);
        assert_eq!((e.voces[0], e.voces[9]), ("Mujer 1", "Hombre 5"));
        assert_ne!(e.estado, "lista");
        assert_eq!(e.ocupa, 0);
        assert!(e.tamano > 100_000_000);
        assert_eq!(quitar(&d).unwrap(), 0);
        // Escoger otra se guarda en config.toml (lo de fuera de rango, en su rango).
        guardar_voz(&d, 3, 0.9).unwrap();
        let e = estado(&d);
        assert_eq!((e.voz, e.velocidad), (3, 0.9));
        guardar_voz(&d, 42, 9.0).unwrap();
        let e = estado(&d);
        assert_eq!((e.voz, e.velocidad), (9, VozClaude::VELOCIDAD_MAXIMA));
    }

    /// Para Claude: lo que no se puede decir se dice antes de bajar nada; una nota preparada va a la cola «Por
    /// salir» (sin salir: el envío está apagado en esta prueba) y se puede cancelar.
    #[tokio::test]
    async fn preparar_y_mandar_un_audio_lo_deja_por_salir() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        assert!(
            preparar_audio(&d, "w1", " \n ")
                .await
                .unwrap_err()
                .contains("nada")
        );
        let largo = "palabra ".repeat(voz_claude::LARGO_MAXIMO);
        assert!(
            preparar_audio(&d, "w1", &largo)
                .await
                .unwrap_err()
                .contains("largo")
        );
        // Sin la voz (la copia de pruebas no la baja): lo dice.
        assert!(preparar_audio(&d, "w1", "Hola").await.is_err());

        // La voz de verdad no está en las pruebas: una nota inventada, guardada como la guardaría.
        let nota = voz_claude::Nota {
            ogg: b"OggS de mentira".to_vec(),
            segundos: 3,
            forma: vec![10; 64],
        };
        let a = guardar(&d, "w1", "Buenos días", 7, 1.2, &nota)
            .await
            .unwrap();
        let id = mandar_audio(&d, &a.id).await.unwrap();
        assert!(mandar_audio(&d, &a.id).await.is_err(), "no dos veces");
        assert!(mandar_audio(&d, "no-existe").await.is_err());
        let l = en_cola(&d, Some("w1")).await.unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(
            (l[0].id.as_str(), l[0].estado.as_str()),
            (id.as_str(), "en_cola")
        );
        let sale = chrono::DateTime::parse_from_rfc3339(l[0].sale.as_deref().unwrap()).unwrap();
        let falta = (sale.with_timezone(&Utc) - Utc::now()).num_seconds();
        assert!((55..=64).contains(&falta), "{falta}");
        assert!(
            tmp.path().join(&l[0].archivo).is_file(),
            "se puede escuchar antes"
        );
        cancelar(&d, &id).await.unwrap();
        assert!(cancelar(&d, &id).await.is_err());
        assert_eq!(en_cola(&d, None).await.unwrap()[0].estado, "cancelado");
    }
}
