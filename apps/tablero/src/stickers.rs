//! Paso 4.6e, segunda parte: qué stickers y GIF se pueden mandar (pedido del usuario: «mejorar el motor para poder
//! mandar stickers y editar mensajes»; y «hay stickers que son gif y con sonido»).
//!
//! - «Recientes»: los stickers y GIF que ya llegaron en los chats, sin repetir (por su huella). Salen tal cual
//!   llegaron: un sticker animado sigue animado y un GIF (en WhatsApp es un video corto en bucle) con su sonido.
//! - Una foto propia pasa a sticker (.webp de 512×512) dentro del programa, con `image`; un .gif pasa a sticker
//!   animado (WebP animado armado aquí). Un video no se puede volver sticker dentro del programa (no hay con qué
//!   leer sus cuadros): se manda como GIF, con su sonido si lo tiene.
//! - Los stickers que el usuario le deja a Claude en la regla de un chat (`wa_reglas_stickers`).
//!
//! Nada de aquí envía: eso es `envio` (detrás del interruptor).

use std::path::Path;

use anyhow::{Context, Result, bail};
use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPEncoder;
use image::imageops::{self, FilterType};
use image::{
    AnimationDecoder, DynamicImage, ExtendedColorType, ImageDecoder, ImageReader, RgbaImage,
};
use nucleo::base::{SqlitePool, ahora};
use nucleo::carpeta::Carpeta;
use serde::Serialize;
use sha2::{Digest, Sha256};
use whatsapp::motor::salida::{Forma, gif_de};

/// Lado de un sticker de WhatsApp.
pub const LADO: u32 = 512;
/// Lo que WhatsApp acepta: un sticker quieto hasta 100 KB, uno animado hasta 500 KB.
const FIJO_MAXIMO: usize = 100 * 1024;
const ANIMADO_MAXIMO: usize = 500 * 1024;
/// Un sticker animado dura como mucho 10 segundos.
const ANIMADO_MS: u32 = 10_000;
/// Un GIF de WhatsApp es un video corto: hasta 16 MB.
pub const GIF_MAXIMO: usize = 16 * 1024 * 1024;
/// Cuántos se muestran en «recientes».
const RECIENTES: usize = 40;

pub fn huella(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

// ---------------------------------------------------------------- recientes

/// Un sticker o GIF que ya llegó. `clase`: «sticker» o «gif».
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Reciente {
    pub huella: String,
    /// Relativa a la carpeta de datos (para verlo en la pantalla).
    pub ruta: String,
    pub clase: String,
    /// Un sticker animado (WebP con varios cuadros).
    pub animado: bool,
}

/// Lo primero de un archivo (para saber qué es sin leerlo entero).
fn cabeza(ruta: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut b = vec![0; 64];
    let n = std::fs::File::open(ruta).ok()?.read(&mut b).ok()?;
    b.truncate(n);
    Some(b)
}

pub fn es_webp(b: &[u8]) -> bool {
    b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP"
}

pub fn es_animado(b: &[u8]) -> bool {
    b.windows(4).take(64).any(|w| w == b"ANIM")
}

/// Los stickers y GIF que llegaron, del más reciente al más viejo, sin repetir. Solo los que ya están bajados; los
/// stickers de WhatsApp hechos con «Lottie» (no son .webp) no se pueden mostrar ni mandar desde aquí y no salen.
pub async fn recientes(pool: &SqlitePool, carpeta: &Carpeta, org: &str) -> Result<Vec<Reciente>> {
    let stickers: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT a.huella, a.ruta, MAX(m.fecha) FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id
         WHERE a.organizacion_id = ? AND m.tipo = 'sticker' AND COALESCE(a.huella, '') <> ''
         GROUP BY a.huella ORDER BY 3 DESC LIMIT 200",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    let videos: Vec<(String, String, String, Vec<u8>)> = sqlx::query_as(
        "SELECT a.huella, a.ruta, m.fecha, mm.medio_proto
         FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id JOIN wa_chats w ON w.id = m.chat_id
         JOIN wa_motor_mensajes mm ON mm.organizacion_id = w.organizacion_id AND mm.chat_jid = w.canal_id
              AND mm.id = m.canal_id
         WHERE a.organizacion_id = ? AND m.tipo = 'video' AND COALESCE(a.huella, '') <> ''
           AND mm.medio_proto IS NOT NULL
         ORDER BY m.fecha DESC LIMIT 300",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    let mut todos: Vec<(String, Reciente)> = Vec::new();
    let mut vistos = std::collections::BTreeSet::new();
    for (h, ruta, fecha) in stickers {
        let Some(c) = cabeza(&carpeta.raiz().join(&ruta)) else {
            continue;
        };
        if es_webp(&c) && vistos.insert(h.clone()) {
            let animado = es_animado(&c);
            todos.push((
                fecha,
                Reciente {
                    huella: h,
                    ruta,
                    clase: "sticker".into(),
                    animado,
                },
            ));
        }
    }
    for (h, ruta, fecha, proto) in videos {
        if gif_de(&proto).is_some()
            && carpeta.raiz().join(&ruta).is_file()
            && vistos.insert(h.clone())
        {
            todos.push((
                fecha,
                Reciente {
                    huella: h,
                    ruta,
                    clase: "gif".into(),
                    animado: true,
                },
            ));
        }
    }
    todos.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(todos.into_iter().take(RECIENTES).map(|(_, r)| r).collect())
}

/// Un reciente listo para mandar: el archivo (revisado contra su huella) y, si es un GIF, su forma.
pub struct Archivo {
    pub bytes: Vec<u8>,
    pub gif: Option<Forma>,
}

/// El archivo de un sticker o GIF que llegó, por su huella.
pub async fn archivo(pool: &SqlitePool, carpeta: &Carpeta, org: &str, h: &str) -> Result<Archivo> {
    let filas: Vec<(String, String, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT a.ruta, m.tipo, mm.medio_proto
         FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id JOIN wa_chats w ON w.id = m.chat_id
         LEFT JOIN wa_motor_mensajes mm ON mm.organizacion_id = w.organizacion_id AND mm.chat_jid = w.canal_id
              AND mm.id = m.canal_id
         WHERE a.organizacion_id = ? AND a.huella = ? AND m.tipo IN ('sticker', 'video')",
    )
    .bind(org)
    .bind(h)
    .fetch_all(pool)
    .await?;
    for (ruta, tipo, proto) in filas {
        let gif = match tipo.as_str() {
            "sticker" => None,
            _ => match proto.as_deref().and_then(gif_de) {
                Some(f) => Some(f),
                None => continue, // un video que no es GIF no está en «recientes»
            },
        };
        let Ok(bytes) = std::fs::read(carpeta.raiz().join(&ruta)) else {
            continue;
        };
        if huella(&bytes) != h || (gif.is_none() && !es_webp(&bytes)) {
            continue;
        }
        return Ok(Archivo { bytes, gif });
    }
    bail!("Ese sticker ya no está en la carpeta del Tablero.")
}

/// Los mensajes de un chat (ids del Tablero) que son «GIF» de WhatsApp: la pantalla los muestra en movimiento.
pub async fn gifs_de_chat(pool: &SqlitePool, org: &str, chat_id: &str) -> Result<Vec<String>> {
    let filas: Vec<(String, Vec<u8>)> = sqlx::query_as(
        "SELECT m.id, mm.medio_proto FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id
         JOIN wa_motor_mensajes mm ON mm.organizacion_id = w.organizacion_id AND mm.chat_jid = w.canal_id
              AND mm.id = m.canal_id
         WHERE m.organizacion_id = ? AND m.chat_id = ? AND m.tipo = 'video' AND mm.medio_proto IS NOT NULL",
    )
    .bind(org)
    .bind(chat_id)
    .fetch_all(pool)
    .await?;
    Ok(filas
        .into_iter()
        .filter(|(_, p)| gif_de(p).is_some())
        .map(|(id, _)| id)
        .collect())
}

// ---------------------------------------------------------------- un archivo propio

/// Qué es un archivo que escogió el usuario para mandar.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Propio {
    /// «imagen» (foto quieta), «gif» (un .gif animado) o «video».
    pub clase: String,
    /// Solo videos: si trae sonido (los stickers de WhatsApp no llevan sonido).
    pub sonido: bool,
}

fn extension(ruta: &Path) -> String {
    ruta.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_lowercase()
}

pub fn revisar_propio(ruta: &Path) -> Result<Propio> {
    let clase = match extension(ruta).as_str() {
        "jpg" | "jpeg" | "png" | "webp" => "imagen",
        "gif" => "gif",
        "mp4" | "m4v" | "mov" | "3gp" => "video",
        _ => bail!("Escoja una foto (.jpg, .png, .webp), un .gif o un video corto (.mp4)."),
    };
    let sonido = if clase == "video" {
        let b = leer_video(ruta)?;
        video(&b)
            .context("ese video no se entiende (debe ser .mp4)")?
            .1
    } else {
        false
    };
    Ok(Propio {
        clase: clase.into(),
        sonido,
    })
}

/// Una foto o un .gif propio, pasado a sticker (.webp de 512×512; el .gif, animado).
pub fn sticker_propio(ruta: &Path) -> Result<Vec<u8>> {
    match revisar_propio(ruta)?.clase.as_str() {
        "imagen" => sticker_fijo(ruta),
        "gif" => {
            let f = std::io::BufReader::new(std::fs::File::open(ruta)?);
            sticker_animado(GifDecoder::new(f).context("ese .gif no se pudo leer")?)
        }
        _ => bail!(
            "Un video no se puede volver sticker dentro del programa (no hay con qué leer sus cuadros). Mándelo como GIF."
        ),
    }
}

/// Un video propio, leído solo si no pasa de lo que WhatsApp deja mandar como GIF: uno grande no se carga entero.
fn leer_video(ruta: &Path) -> Result<Vec<u8>> {
    let largo = std::fs::metadata(ruta)
        .context("no se pudo leer el archivo")?
        .len();
    if largo > GIF_MAXIMO as u64 {
        bail!("El video es muy pesado para mandarlo como GIF (hasta 16 MB).");
    }
    std::fs::read(ruta).context("no se pudo leer el archivo")
}

/// Un video propio para mandar como GIF (con su sonido si lo tiene).
pub fn gif_propio(ruta: &Path) -> Result<(Vec<u8>, Forma)> {
    let b = leer_video(ruta)?;
    let (forma, _) = video(&b).context("ese video no se entiende (debe ser .mp4)")?;
    Ok((b, forma))
}

/// La imagen dentro de un cuadro de 512×512 transparente, sin deformarla.
fn encuadrar(img: &RgbaImage, filtro: FilterType) -> RgbaImage {
    let (w, h) = img.dimensions();
    let escala = f64::from(LADO) / f64::from(w.max(h).max(1));
    let (nw, nh) = (
        ((f64::from(w) * escala).round() as u32).clamp(1, LADO),
        ((f64::from(h) * escala).round() as u32).clamp(1, LADO),
    );
    let chica = imageops::resize(img, nw, nh, filtro);
    let mut cuadro = RgbaImage::new(LADO, LADO);
    imageops::overlay(
        &mut cuadro,
        &chica,
        i64::from((LADO - nw) / 2),
        i64::from((LADO - nh) / 2),
    );
    cuadro
}

/// Menos colores (se borran los `bits` bajos de cada color): el .webp sin pérdida pesa mucho menos.
fn reducir(img: &RgbaImage, bits: u8) -> RgbaImage {
    let mut img = img.clone();
    if bits > 0 {
        let mascara = !((1u8 << bits) - 1);
        for p in img.pixels_mut() {
            for c in 0..3 {
                p[c] &= mascara;
            }
        }
    }
    img
}

fn webp(img: &RgbaImage) -> Result<Vec<u8>> {
    let mut b = Vec::new();
    WebPEncoder::new_lossless(&mut b).encode(
        img,
        img.width(),
        img.height(),
        ExtendedColorType::Rgba8,
    )?;
    Ok(b)
}

fn sticker_fijo(ruta: &Path) -> Result<Vec<u8>> {
    let mut lector = ImageReader::open(ruta)?
        .with_guessed_format()?
        .into_decoder()
        .context("esa foto no se pudo leer")?;
    let giro = lector.orientation()?;
    let mut img = DynamicImage::from_decoder(lector).context("esa foto no se pudo leer")?;
    img.apply_orientation(giro); // las fotos del celular vienen «acostadas» con una marca
    let cuadro = encuadrar(&img.to_rgba8(), FilterType::Lanczos3);
    for bits in [0, 2, 3, 4, 5] {
        let b = webp(&reducir(&cuadro, bits))?;
        if b.len() <= FIJO_MAXIMO {
            return Ok(b);
        }
    }
    bail!("Esa foto quedó muy pesada para un sticker (WhatsApp acepta hasta 100 KB).")
}

/// Un .gif (o cualquier animación) pasado a sticker animado: WebP animado de 512×512, hasta 10 segundos y 500 KB.
/// `image` arma cada cuadro (.webp sin pérdida) y aquí se juntan en el WebP animado (bloques ANIM y ANMF).
fn sticker_animado<'a>(animacion: impl AnimationDecoder<'a>) -> Result<Vec<u8>> {
    let mut cuadros: Vec<(RgbaImage, u32)> = Vec::new();
    let mut total = 0;
    for f in animacion.into_frames() {
        let f = f.context("ese .gif está dañado")?;
        let (n, d) = f.delay().numer_denom_ms();
        let ms = if n == 0 { 100 } else { (n / d.max(1)).max(20) };
        if total + ms > ANIMADO_MS {
            break;
        }
        total += ms;
        cuadros.push((encuadrar(f.buffer(), FilterType::Triangle), ms));
    }
    if cuadros.is_empty() {
        bail!("Ese .gif no tiene cuadros.");
    }
    // Si pesa mucho: menos cuadros (cada uno dura más, así dura lo mismo) y menos colores.
    for (paso, bits) in [(1, 0), (1, 3), (2, 3), (2, 4), (3, 4), (4, 5)] {
        let mut juntos: Vec<(RgbaImage, u32)> = Vec::new();
        for (i, (img, ms)) in cuadros.iter().enumerate() {
            if i % paso == 0 {
                juntos.push((reducir(img, bits), *ms));
            } else if let Some(u) = juntos.last_mut() {
                u.1 += ms;
            }
        }
        let b = webp_animado(&juntos)?;
        if b.len() <= ANIMADO_MAXIMO {
            return Ok(b);
        }
    }
    bail!(
        "Ese .gif quedó muy pesado para un sticker (WhatsApp acepta hasta 500 KB): pruebe con uno más corto."
    )
}

fn bloque(salida: &mut Vec<u8>, nombre: &[u8; 4], datos: &[u8]) {
    salida.extend_from_slice(nombre);
    salida.extend_from_slice(&(datos.len() as u32).to_le_bytes());
    salida.extend_from_slice(datos);
    if datos.len() % 2 == 1 {
        salida.push(0);
    }
}

fn tres(v: u32) -> [u8; 3] {
    let b = v.to_le_bytes();
    [b[0], b[1], b[2]]
}

/// El bloque VP8L (la imagen sin pérdida) de un .webp que armó `image`.
fn vp8l(archivo: &[u8]) -> Result<&[u8]> {
    let mut i = 12;
    while i + 8 <= archivo.len() {
        let largo = u32::from_le_bytes(archivo[i + 4..i + 8].try_into()?) as usize;
        let fin = (i + 8 + largo).min(archivo.len());
        if &archivo[i..i + 4] == b"VP8L" {
            return Ok(&archivo[i + 8..fin]);
        }
        i = fin + largo % 2;
    }
    bail!("no salió la imagen del cuadro")
}

/// Junta cuadros de 512×512 en un WebP animado que se repite sin fin.
fn webp_animado(cuadros: &[(RgbaImage, u32)]) -> Result<Vec<u8>> {
    let mut cuerpo = b"WEBP".to_vec();
    let mut vp8x = vec![0x02 | 0x10, 0, 0, 0]; // animación y transparencia
    vp8x.extend(tres(LADO - 1));
    vp8x.extend(tres(LADO - 1));
    bloque(&mut cuerpo, b"VP8X", &vp8x);
    bloque(&mut cuerpo, b"ANIM", &[0, 0, 0, 0, 0, 0]); // fondo transparente, sin fin
    for (img, ms) in cuadros {
        let mut anmf = Vec::new();
        anmf.extend(tres(0));
        anmf.extend(tres(0));
        anmf.extend(tres(img.width() - 1));
        anmf.extend(tres(img.height() - 1));
        anmf.extend(tres((*ms).min(0xFF_FFFF)));
        anmf.push(0x02); // cada cuadro reemplaza al anterior (sin mezclar)
        let archivo = webp(img)?;
        bloque(&mut anmf, b"VP8L", vp8l(&archivo)?);
        bloque(&mut cuerpo, b"ANMF", &anmf);
    }
    let mut b = b"RIFF".to_vec();
    b.extend_from_slice(&(cuerpo.len() as u32).to_le_bytes());
    b.extend(cuerpo);
    Ok(b)
}

// ---------------------------------------------------------------- videos (.mp4)

/// Ancho, alto y duración de un .mp4 y si trae sonido, leyendo sus cajas (moov → trak → tkhd, mdia → hdlr).
pub fn video(b: &[u8]) -> Option<(Forma, bool)> {
    fn cajas(b: &[u8]) -> Vec<(&[u8], &[u8])> {
        let mut v = Vec::new();
        let mut i = 0;
        while i + 8 <= b.len() {
            let largo =
                u32::from_be_bytes(b[i..i + 4].try_into().ok().unwrap_or_default()) as usize;
            let (cab, largo) = match largo {
                1 if i + 16 <= b.len() => (
                    16,
                    u64::from_be_bytes(b[i + 8..i + 16].try_into().unwrap_or_default()) as usize,
                ),
                0 => (8, b.len() - i),
                n => (8, n),
            };
            // Sin sumar: un largo enorme (archivo dañado o hecho a mala fe) no se desborda.
            if largo < cab || largo > b.len() - i {
                break;
            }
            v.push((&b[i + 4..i + 8], &b[i + cab..i + largo]));
            i += largo;
        }
        v
    }
    let num = |b: &[u8], i: usize| -> Option<u32> {
        Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
    };
    let num8 = |b: &[u8], i: usize| -> Option<u64> {
        Some(u64::from_be_bytes(b.get(i..i + 8)?.try_into().ok()?))
    };
    let moov = cajas(b).into_iter().find(|(t, _)| *t == b"moov")?.1;
    let mut forma = Forma::default();
    let mut sonido = false;
    let mut hay_video = false;
    for (t, c) in cajas(moov) {
        if t == b"mvhd" {
            let (escala, duracion) = if c.first() == Some(&1) {
                (num(c, 20)?, num8(c, 24)?)
            } else {
                (num(c, 12)?, u64::from(num(c, 16)?))
            };
            forma.segundos = (duracion / u64::from(escala.max(1))) as u32;
        }
        if t != b"trak" {
            continue;
        }
        let hijos = cajas(c);
        let tipo = hijos
            .iter()
            .find(|(t, _)| *t == b"mdia")
            .and_then(|(_, m)| cajas(m).into_iter().find(|(t, _)| *t == b"hdlr"))
            .and_then(|(_, h)| h.get(8..12));
        match tipo {
            Some(b"soun") => sonido = true,
            Some(b"vide") => {
                hay_video = true;
                if let Some((_, k)) = hijos.iter().find(|(t, _)| *t == b"tkhd") {
                    let i = if k.first() == Some(&1) { 88 } else { 76 };
                    forma.ancho = num(k, i)? >> 16;
                    forma.alto = num(k, i + 4)? >> 16;
                }
            }
            _ => {}
        }
    }
    hay_video.then_some((forma, sonido))
}

// ---------------------------------------------------------------- los permitidos a Claude en una regla

#[derive(Debug, Serialize, sqlx::FromRow, PartialEq)]
pub struct Permitido {
    pub nombre: String,
    pub huella: String,
    /// Dónde verlo, si sigue en la carpeta.
    pub ruta: Option<String>,
}

async fn jid_de(pool: &SqlitePool, org: &str, chat_id: &str) -> Result<String> {
    sqlx::query_scalar("SELECT canal_id FROM wa_chats WHERE organizacion_id = ? AND id = ?")
        .bind(org)
        .bind(chat_id)
        .fetch_optional(pool)
        .await?
        .context("ese chat no está guardado")
}

pub async fn permitidos(pool: &SqlitePool, org: &str, chat_id: &str) -> Result<Vec<Permitido>> {
    let jid = jid_de(pool, org, chat_id).await?;
    Ok(sqlx::query_as(
        "SELECT s.nombre, s.huella,
                (SELECT a.ruta FROM wa_adjuntos a WHERE a.organizacion_id = s.organizacion_id AND a.huella = s.huella
                 LIMIT 1) AS ruta
         FROM wa_reglas_stickers s WHERE s.organizacion_id = ? AND s.chat_jid = ? ORDER BY s.nombre",
    )
    .bind(org)
    .bind(&jid)
    .fetch_all(pool)
    .await?)
}

/// Deja que Claude mande este sticker (de «recientes») en la regla del chat, con el nombre por el que lo escoge.
/// Si ya estaba (o el nombre ya era de otro), se cambia.
pub async fn permitir(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    org: &str,
    chat_id: &str,
    h: &str,
    nombre: &str,
) -> Result<()> {
    let jid = jid_de(pool, org, chat_id).await?;
    let nombre = nombre.trim();
    if nombre.is_empty() || nombre.chars().count() > 40 || nombre.contains(['\n', '\r', '<', '>']) {
        bail!("Póngale un nombre corto (hasta 40 letras), por ejemplo «gracias» o «listo».");
    }
    let hay_regla: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM wa_reglas_claude WHERE organizacion_id = ? AND chat_jid = ?)",
    )
    .bind(org)
    .bind(&jid)
    .fetch_one(pool)
    .await?;
    if !hay_regla {
        bail!("Primero escriba la instrucción de la regla de este chat.");
    }
    let a = archivo(pool, carpeta, org, h).await?;
    if a.gif.is_some() {
        bail!("A Claude solo se le dejan stickers, no GIF.");
    }
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query(
        "DELETE FROM wa_reglas_stickers WHERE organizacion_id = ? AND chat_jid = ? AND (LOWER(nombre) = LOWER(?) OR huella = ?)",
    )
    .bind(org)
    .bind(&jid)
    .bind(nombre)
    .bind(h)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO wa_reglas_stickers (organizacion_id, chat_jid, nombre, huella, archivo, creado)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(org)
    .bind(&jid)
    .bind(nombre)
    .bind(h)
    .bind(&a.bytes)
    .bind(ahora())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn quitar(pool: &SqlitePool, org: &str, chat_id: &str, nombre: &str) -> Result<()> {
    let jid = jid_de(pool, org, chat_id).await?;
    sqlx::query(
        "DELETE FROM wa_reglas_stickers WHERE organizacion_id = ? AND chat_jid = ? AND nombre = ?",
    )
    .bind(org)
    .bind(&jid)
    .bind(nombre)
    .execute(pool)
    .await?;
    Ok(())
}

/// Los nombres de los stickers permitidos en la regla de un chat (para decírselos a Claude).
pub async fn nombres_permitidos(pool: &SqlitePool, org: &str, jid: &str) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT nombre FROM wa_reglas_stickers WHERE organizacion_id = ? AND chat_jid = ? ORDER BY nombre",
    )
    .bind(org)
    .bind(jid)
    .fetch_all(pool)
    .await?)
}

#[cfg(test)]
pub(crate) mod pruebas {
    use super::*;
    use image::codecs::gif::GifEncoder;
    use image::codecs::webp::WebPDecoder;
    use image::{Delay, Frame, Rgba};
    use std::io::Cursor;

    /// Un .gif inventado de `n` cuadros de colores.
    pub(crate) fn gif_inventado(n: u8) -> Vec<u8> {
        let mut b = Vec::new();
        {
            let mut e = GifEncoder::new(&mut b);
            e.set_repeat(image::codecs::gif::Repeat::Infinite).unwrap();
            for i in 0..n {
                let img = RgbaImage::from_pixel(40, 30, Rgba([i * 60, 100, 200 - i * 50, 255]));
                e.encode_frame(Frame::from_parts(
                    img,
                    0,
                    0,
                    Delay::from_numer_denom_ms(150, 1),
                ))
                .unwrap();
            }
        }
        b
    }

    /// Un .mp4 inventado: solo las cajas que se leen (una pista de video de 480×270, 3 segundos y, si `sonido`,
    /// una pista de sonido). No es un video que se pueda ver.
    pub(crate) fn mp4_inventado(sonido: bool) -> Vec<u8> {
        fn caja(t: &[u8; 4], datos: &[u8]) -> Vec<u8> {
            let mut v = ((datos.len() + 8) as u32).to_be_bytes().to_vec();
            v.extend_from_slice(t);
            v.extend_from_slice(datos);
            v
        }
        let hdlr = |t: &[u8; 4]| caja(b"hdlr", &[&[0u8; 8][..], t, &[0u8; 12]].concat());
        let mut tkhd = vec![0u8; 84];
        tkhd[76..80].copy_from_slice(&(480u32 << 16).to_be_bytes());
        tkhd[80..84].copy_from_slice(&(270u32 << 16).to_be_bytes());
        let mut mvhd = vec![0u8; 100];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&3000u32.to_be_bytes());
        let video = caja(
            b"trak",
            &[caja(b"tkhd", &tkhd), caja(b"mdia", &hdlr(b"vide"))].concat(),
        );
        let audio = caja(
            b"trak",
            &[caja(b"tkhd", &[0u8; 84]), caja(b"mdia", &hdlr(b"soun"))].concat(),
        );
        let mut moov = [caja(b"mvhd", &mvhd), video].concat();
        if sonido {
            moov.extend(audio);
        }
        [
            caja(b"ftyp", b"isomiso2"),
            caja(b"moov", &moov),
            caja(b"mdat", &[0; 32]),
        ]
        .concat()
    }

    #[test]
    fn una_foto_pasa_a_sticker_de_512_y_un_gif_a_sticker_animado() {
        let tmp = tempfile::tempdir().unwrap();
        let foto = tmp.path().join("obra.png");
        RgbaImage::from_fn(800, 400, |x, y| {
            Rgba([(x % 256) as u8, (y % 256) as u8, 90, 255])
        })
        .save(&foto)
        .unwrap();
        let s = sticker_propio(&foto).unwrap();
        assert!(es_webp(&s) && !es_animado(&s) && s.len() <= FIJO_MAXIMO);
        let img = image::load_from_memory(&s).unwrap();
        assert_eq!((img.width(), img.height()), (LADO, LADO));
        // Sin deformarla: arriba y abajo queda transparente.
        assert_eq!(img.to_rgba8().get_pixel(256, 10)[3], 0);
        assert_eq!(img.to_rgba8().get_pixel(256, 256)[3], 255);

        let gif = tmp.path().join("baile.gif");
        std::fs::write(&gif, gif_inventado(3)).unwrap();
        assert_eq!(revisar_propio(&gif).unwrap().clase, "gif");
        let s = sticker_propio(&gif).unwrap();
        assert!(es_webp(&s) && es_animado(&s), "sale animado, no quieto");
        let cuadros: Vec<_> = WebPDecoder::new(Cursor::new(&s))
            .unwrap()
            .into_frames()
            .collect_frames()
            .unwrap();
        assert_eq!(cuadros.len(), 3);
        assert_eq!(cuadros[0].buffer().dimensions(), (LADO, LADO));
        assert_eq!(cuadros[1].delay().numer_denom_ms().0, 150);

        let otro = tmp.path().join("acta.pdf");
        std::fs::write(&otro, b"%PDF").unwrap();
        assert!(sticker_propio(&otro).is_err());
    }

    #[test]
    fn un_video_no_se_vuelve_sticker_y_se_sabe_si_trae_sonido() {
        let tmp = tempfile::tempdir().unwrap();
        let con = tmp.path().join("con.mp4");
        let sin = tmp.path().join("sin.mp4");
        std::fs::write(&con, mp4_inventado(true)).unwrap();
        std::fs::write(&sin, mp4_inventado(false)).unwrap();
        assert_eq!(
            revisar_propio(&con).unwrap(),
            Propio {
                clase: "video".into(),
                sonido: true
            }
        );
        assert!(!revisar_propio(&sin).unwrap().sonido);
        let e = sticker_propio(&con).unwrap_err().to_string();
        assert!(e.contains("GIF"), "{e}");
        let (b, forma) = gif_propio(&con).unwrap();
        assert_eq!(b, mp4_inventado(true), "sale tal cual, con su sonido");
        assert_eq!(
            forma,
            Forma {
                ancho: 480,
                alto: 270,
                segundos: 3
            }
        );
        assert!(video(b"no es un video").is_none());
    }

    #[test]
    fn un_video_grande_no_se_lee_y_uno_danado_no_cierra_el_programa() {
        let tmp = tempfile::tempdir().unwrap();
        // Más de 16 MB: se rechaza mirando solo el tamaño, antes de leerlo.
        let grande = tmp.path().join("grande.mp4");
        std::fs::File::create(&grande)
            .unwrap()
            .set_len(GIF_MAXIMO as u64 + 1)
            .unwrap();
        for e in [
            revisar_propio(&grande).unwrap_err().to_string(),
            gif_propio(&grande).unwrap_err().to_string(),
        ] {
            assert!(e.contains("muy pesado"), "{e}");
        }
        // Cajas con un largo enorme (de 64 bits y de 32) después de otra caja, afuera y dentro de «moov»: antes,
        // «posición + largo» se desbordaba y cerraba el programa.
        let mut enorme = vec![0, 0, 0, 8];
        enorme.extend(b"free");
        enorme.extend([0, 0, 0, 1]);
        enorme.extend(b"moov");
        enorme.extend([0xFF; 8]);
        enorme.extend([0; 16]);
        let mut adentro = Vec::new();
        adentro.extend(40u32.to_be_bytes());
        adentro.extend(b"moov");
        adentro.extend([0, 0, 0, 8]);
        adentro.extend(b"free");
        adentro.extend([0, 0, 0, 1]);
        adentro.extend(b"trak");
        adentro.extend(u64::MAX.to_be_bytes());
        adentro.extend([0; 8]);
        let mut grande32 = vec![0, 0, 0, 8];
        grande32.extend(b"free");
        grande32.extend([0xFF, 0xFF, 0xFF, 0xFF]);
        grande32.extend(b"moov");
        for (n, b) in [enorme, adentro, grande32].into_iter().enumerate() {
            assert!(video(&b).is_none(), "{n}");
            let f = tmp.path().join(format!("danado{n}.mp4"));
            std::fs::write(&f, &b).unwrap();
            let e = revisar_propio(&f).unwrap_err().to_string();
            assert!(e.contains("no se entiende"), "{e}");
        }
    }
}
