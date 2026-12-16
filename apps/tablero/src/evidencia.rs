//! Paso 4.7a: un chat de trabajo de WhatsApp (o una parte, entre dos fechas) a PDF, como evidencia para
//! expedientes, actas y respuestas a la entidad. Lleva el nombre del chat, el contrato, el número propio, quién
//! escribió cada mensaje con su fecha y hora de Colombia, las fotos dentro (reducidas) y los audios, videos y
//! documentos como lista con su nombre y su huella SHA-256 (para probar que el archivo es el mismo). Al final dice
//! cuándo se sacó y con qué programa (nunca el nombre del PC ni rutas). Solo chats de trabajo: lee por la vista
//! `claude_chats`, como el exportar de la 4.3c; un chat personal no sale. Queda en `datos\exportes\`.

mod pdf;

use std::fs;
use std::path::{Component, Path};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, Timelike, Utc};
use nucleo::base::SqlitePool;
use nucleo::carpeta::Carpeta;
use serde::Serialize;
use sha2::{Digest, Sha256};

use pdf::Documento;

/// Colombia no cambia de hora en el año: UTC-5 siempre (America/Bogota).
fn colombia() -> FixedOffset {
    FixedOffset::west_opt(5 * 3600).expect("UTC-5 es válido")
}

/// Lo que quedó.
#[derive(Debug, Serialize)]
pub struct Evidencia {
    /// El PDF, relativo a la carpeta de datos (para «Abrir»).
    pub ruta: String,
    pub mensajes: usize,
    pub fotos: usize,
    /// Audios, videos, documentos y fotos que no se pudieron mostrar: van en lista con su huella.
    pub archivos: usize,
    /// Archivos que la base nombra pero no están en este PC (van con la huella guardada al bajarlos, si la hay).
    pub faltan: usize,
    pub paginas: usize,
}

struct Chat {
    nombre: String,
    es_grupo: bool,
    contrato: Option<String>,
    numeros: Option<String>,
}

#[derive(sqlx::FromRow)]
struct Fila {
    id: String,
    fecha: String,
    remitente: String,
    remitente_nombre: Option<String>,
    mio: bool,
    texto: String,
    tipo: String,
    adjunto: Option<String>,
    tamano: Option<i64>,
    ruta: Option<String>,
    huella: Option<String>,
}

/// Exporta el chat `chat_id` (de trabajo) entre `desde` y `hasta` (días de Colombia, ambos incluidos; sin ellos,
/// todo). `version` es la de la app, para el pie.
pub async fn exportar_chat(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    org: &str,
    chat_id: &str,
    desde: Option<NaiveDate>,
    hasta: Option<NaiveDate>,
) -> Result<Evidencia> {
    if let (Some(d), Some(h)) = (desde, hasta)
        && d > h
    {
        bail!("La fecha «desde» va después de «hasta».");
    }
    // Una sola lectura: el chat y sus mensajes cuadran aunque el servicio esté guardando.
    let mut tx = pool.begin().await?;
    let chat: Option<(Option<String>, String, bool, Option<String>, Option<String>, Option<String>)> =
        sqlx::query_as(
            "SELECT w.nombre, w.canal_id, w.es_grupo, k.codigo, k.nombre,
                    (SELECT GROUP_CONCAT(n.numero, ', ') FROM wa_chat_numeros n
                      WHERE n.organizacion_id = w.organizacion_id AND n.chat_jid = w.canal_id)
             FROM claude_chats w LEFT JOIN contratos k ON k.id = w.contrato_id
             WHERE w.organizacion_id = ? AND w.id = ?",
        )
        .bind(org)
        .bind(chat_id)
        .fetch_optional(&mut *tx)
        .await?;
    let Some((nombre, canal, es_grupo, codigo, contrato, numeros)) = chat else {
        bail!(
            "Solo se pueden sacar a PDF los chats de trabajo (sin la etiqueta Personal): marque el chat «Es de \
             trabajo» y pruebe otra vez."
        );
    };
    let chat = Chat {
        nombre: nombre.unwrap_or_else(|| canal.split('@').next().unwrap_or_default().to_string()),
        es_grupo,
        contrato: codigo.map(|c| match contrato {
            Some(n) => format!("{c} · {n}"),
            None => c,
        }),
        numeros: numeros.map(|n| {
            n.split(", ")
                .map(|x| format!("+{x}"))
                .collect::<Vec<_>>()
                .join(", ")
        }),
    };
    let limite = |dia: NaiveDate| {
        dia.and_hms_opt(0, 0, 0)
            .and_then(|f| f.and_local_timezone(colombia()).single())
            .map(|f| f.with_timezone(&Utc).format("%Y-%m-%dT%H:%M:%S").to_string())
    };
    let filas: Vec<Fila> = sqlx::query_as(
        "SELECT m.id, m.fecha, m.remitente, m.remitente_nombre, m.mio, m.texto, m.tipo,
                a.nombre AS adjunto, a.tamano, a.ruta, a.huella
         FROM wa_mensajes m
         LEFT JOIN wa_adjuntos a ON a.mensaje_id = m.id AND a.organizacion_id = m.organizacion_id
         WHERE m.organizacion_id = ?1 AND m.chat_id = ?2
           AND (?3 IS NULL OR m.fecha >= ?3) AND (?4 IS NULL OR m.fecha < ?4)
         ORDER BY m.fecha, m.id",
    )
    .bind(org)
    .bind(chat_id)
    .bind(desde.and_then(limite))
    .bind(hasta.and_then(|h| h.succ_opt()).and_then(limite))
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    if filas.is_empty() {
        bail!("Ese chat no tiene mensajes guardados en esas fechas.");
    }

    let raiz = carpeta.raiz().to_path_buf();
    let nombre_archivo = format!(
        "{} chat {}.pdf",
        Utc::now().with_timezone(&colombia()).format("%Y-%m-%d %H%M%S"),
        nucleo::carpeta::nombre_seguro(&chat.nombre, "chat")
    );
    // Leer los archivos, reducir las fotos y armar el PDF ocupa la CPU: aparte, para no frenar al servicio.
    tokio::task::spawn_blocking(move || armar(&raiz, &chat, filas, desde, hasta, &nombre_archivo))
        .await
        .context("se cayó el armado del PDF")?
}

/// Arma el PDF y lo guarda en `exportes`.
fn armar(
    raiz: &Path,
    chat: &Chat,
    filas: Vec<Fila>,
    desde: Option<NaiveDate>,
    hasta: Option<NaiveDate>,
    nombre_archivo: &str,
) -> Result<Evidencia> {
    let programa = format!("Tablero de obras {}", env!("CARGO_PKG_VERSION"));
    let mut doc = Documento::nuevo(pdf::letras_de_windows()?);
    let n_mensajes = {
        let mut ids: Vec<&str> = filas.iter().map(|f| f.id.as_str()).collect();
        ids.dedup();
        ids.len()
    };
    let primera = hora(&filas[0].fecha);
    let ultima = hora(&filas[filas.len() - 1].fecha);

    // Encabezado.
    doc.parrafo("Conversación de WhatsApp · evidencia", 16.0, true, 0.0, 0.0);
    doc.y += 4.0;
    let dato = |doc: &mut Documento, que: &str, valor: &str| {
        doc.parrafo(&format!("{que}: {valor}"), 10.0, false, 0.15, 0.0);
    };
    dato(
        &mut doc,
        if chat.es_grupo { "Grupo" } else { "Chat" },
        &chat.nombre,
    );
    dato(
        &mut doc,
        "Contrato",
        chat.contrato.as_deref().unwrap_or("sin contrato"),
    );
    dato(
        &mut doc,
        "Número propio",
        chat.numeros.as_deref().unwrap_or("no registrado"),
    );
    let parte = match (desde, hasta) {
        (None, None) => "todo lo guardado".to_string(),
        (Some(d), None) => format!("desde el {}", dia_corto(d)),
        (None, Some(h)) => format!("hasta el {}", dia_corto(h)),
        (Some(d), Some(h)) => format!("del {} al {}", dia_corto(d), dia_corto(h)),
    };
    dato(&mut doc, "Parte del chat", &parte);
    dato(
        &mut doc,
        "Mensajes",
        &format!(
            "{n_mensajes}, del {} al {} (hora de Colombia, UTC-5)",
            primera.as_ref().map(fecha_hora).unwrap_or_default(),
            ultima.as_ref().map(fecha_hora).unwrap_or_default(),
        ),
    );
    doc.linea();

    let (mut fotos, mut archivos, mut faltan) = (0, 0, 0);
    let mut dia_anterior = None;
    let mut ultimo_id = "";
    for f in &filas {
        let cuando = hora(&f.fecha);
        if f.id != ultimo_id {
            ultimo_id = &f.id;
            let dia = cuando.map(|c| c.date_naive());
            if dia != dia_anterior {
                doc.y += 4.0;
                doc.centrado(&dia.map(dia_largo).unwrap_or_else(|| f.fecha.clone()), 9.0, 0.4);
                dia_anterior = dia;
            }
            // Quién y cuándo, sin separarlo de lo primero que dijo.
            doc.espacio(34.0);
            doc.y += 6.0;
            let quien = quien(f, chat);
            let hora_texto = cuando
                .map(|c| format!("{:02}:{:02}", c.hour(), c.minute()))
                .unwrap_or_else(|| f.fecha.clone());
            doc.parrafo(&format!("{quien} · {hora_texto}"), 9.5, true, 0.1, 0.0);
            let texto = f.texto.trim();
            if !texto.is_empty() {
                doc.parrafo(texto, 10.0, false, 0.0, 10.0);
            }
        }
        let Some(nombre) = &f.adjunto else {
            if f.tipo != "texto" && f.tipo != "text" && f.texto.trim().is_empty() {
                doc.parrafo(&format!("[{}]", nombre_tipo(&f.tipo)), 9.0, false, 0.4, 10.0);
            }
            continue;
        };
        // El archivo tal como está guardado: de ahí sale la huella (y la foto).
        let bytes = f.ruta.as_deref().and_then(|r| leer(raiz, r));
        let huella = match (&bytes, &f.huella) {
            (Some(b), _) => hex::encode(Sha256::digest(b)),
            (None, Some(h)) => format!("{h} (guardada al bajarlo; el archivo no está en este PC)"),
            (None, None) => "(no se bajó: sin huella)".into(),
        };
        if bytes.is_none() {
            faltan += 1;
        }
        let foto = (f.tipo == "image")
            .then_some(bytes.as_deref())
            .flatten()
            .and_then(pdf::foto);
        let tamano = f.tamano.map(tamano).unwrap_or_default();
        match foto {
            Some(foto) => {
                fotos += 1;
                doc.foto(foto, 300.0, 10.0);
                doc.parrafo(
                    &format!("Foto: {nombre}{tamano} · SHA-256: {huella}"),
                    7.5,
                    false,
                    0.35,
                    10.0,
                );
            }
            None => {
                archivos += 1;
                doc.parrafo(
                    &format!(
                        "{}: {nombre}{tamano} · SHA-256: {huella}",
                        nombre_tipo(&f.tipo)
                    ),
                    8.5,
                    false,
                    0.25,
                    10.0,
                );
            }
        }
    }

    // El cierre: cuándo y con qué se sacó (nada del PC).
    doc.y += 10.0;
    doc.linea();
    let ahora = Utc::now().with_timezone(&colombia());
    doc.parrafo(
        &format!(
            "Fin de la conversación. Sacado el {} con {programa}, desde lo guardado en el Tablero de este \
             computador: {n_mensajes} mensajes, {fotos} fotos y {archivos} archivos en lista{}.",
            fecha_hora(&ahora),
            if faltan > 0 {
                format!(" ({faltan} no están en este PC)")
            } else {
                String::new()
            }
        ),
        9.0,
        false,
        0.2,
        0.0,
    );
    doc.parrafo(
        "Las huellas SHA-256 permiten probar que un archivo es el mismo que llegó al chat: en Windows, \
         «certutil -hashfile archivo SHA256» debe dar la misma huella. Las fotos de este PDF van reducidas; la \
         huella es la del archivo original.",
        8.0,
        false,
        0.35,
        0.0,
    );

    let cabeza = format!(
        "{} · {}",
        chat.nombre,
        chat.contrato.as_deref().unwrap_or("sin contrato")
    );
    doc.marcar_paginas(
        |n| if n == 1 { String::new() } else { cabeza.clone() },
        |n, total| {
            (
                format!("{programa} · evidencia de WhatsApp"),
                format!("Página {n} de {total}"),
            )
        },
    );
    let paginas = doc.paginas();
    let bytes = doc.terminar(&format!("Chat {} · evidencia", chat.nombre), &programa)?;

    let relativa = Path::new("exportes").join(nombre_archivo);
    let destino = raiz.join(&relativa);
    fs::create_dir_all(destino.parent().unwrap_or(raiz))?;
    // Primero a un temporal: un PDF a medias nunca queda con el nombre bueno.
    let temporal = destino.with_extension("pdf.tmp");
    fs::write(&temporal, &bytes).context("no se pudo escribir el PDF")?;
    fs::rename(&temporal, &destino).context("no se pudo guardar el PDF")?;
    Ok(Evidencia {
        ruta: relativa.display().to_string(),
        mensajes: n_mensajes,
        fotos,
        archivos,
        faltan,
        paginas,
    })
}

/// Lee un archivo de la carpeta de datos (solo rutas que se quedan dentro de ella).
fn leer(raiz: &Path, ruta: &str) -> Option<Vec<u8>> {
    let ruta = Path::new(ruta);
    if !ruta.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    fs::read(raiz.join(ruta)).ok()
}

fn hora(iso: &str) -> Option<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(iso)
        .ok()
        .map(|f| f.with_timezone(&colombia()))
}

fn quien(f: &Fila, chat: &Chat) -> String {
    let numero = (!f.remitente.is_empty() && f.remitente.chars().all(|c| c.is_ascii_digit()))
        .then(|| format!("+{}", f.remitente));
    if f.mio {
        return match numero.or_else(|| chat.numeros.clone()) {
            Some(n) => format!("Número propio ({n})"),
            None => "Número propio".into(),
        };
    }
    match (f.remitente_nombre.as_deref().map(str::trim).filter(|n| !n.is_empty()), numero) {
        (Some(n), Some(t)) => format!("{n} ({t})"),
        (Some(n), None) => n.to_string(),
        (None, Some(t)) => t,
        (None, None) => f.remitente.clone(),
    }
}

fn nombre_tipo(tipo: &str) -> &'static str {
    match tipo {
        "image" => "Foto",
        "video" => "Video",
        "audio" => "Audio",
        "document" => "Documento",
        "sticker" => "Sticker",
        _ => "Archivo",
    }
}

fn tamano(n: i64) -> String {
    if n < 1024 * 1024 {
        format!(" ({} KB)", (n / 1024).max(1))
    } else {
        format!(" ({:.1} MB)", n as f64 / 1024.0 / 1024.0).replace('.', ",")
    }
}

const MESES: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];
const DIAS: [&str; 7] = [
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
    "domingo",
];

pub fn dia_largo(d: NaiveDate) -> String {
    format!(
        "{} {} de {} de {}",
        DIAS[d.weekday().num_days_from_monday() as usize],
        d.day(),
        MESES[d.month0() as usize],
        d.year()
    )
}

fn dia_corto(d: NaiveDate) -> String {
    format!("{:02}/{:02}/{}", d.day(), d.month(), d.year())
}

fn fecha_hora(f: &DateTime<FixedOffset>) -> String {
    format!(
        "{} a las {:02}:{:02}",
        dia_corto(f.date_naive()),
        f.hour(),
        f.minute()
    )
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_hora_es_la_de_colombia() {
        let f = hora("2026-12-15T02:30:00Z").unwrap();
        assert_eq!(fecha_hora(&f), "14/12/2026 a las 21:30");
        assert_eq!(dia_largo(f.date_naive()), "lunes 14 de diciembre de 2026");
        assert_eq!(tamano(2_621_440), " (2,5 MB)");
    }
}
