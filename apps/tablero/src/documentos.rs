//! Visor de documentos (versión 2): Word, Excel, PowerPoint, .zip, .doc/.ppt viejos, .rtf, .eml y fotos HEIC se ven
//! dentro del Tablero, solo para ver, sin ningún programa aparte (todo con librerías de Rust).
//!
//! Versión 3.8: vive en la librería `tablero` (antes en la app) para que lo usen la app (el visor y las listas) y el
//! conector de Claude (`claude::archivos`); la app lo sigue llamando `datos::documentos`. [`leer`] es lo que se le
//! pasa a Claude de cada documento.
//!
//! Los archivos vienen de otras personas, así que:
//! - solo se abren los de `adjuntos\` y `whatsapp\medios\` (la ruta se revisa con [`super::archivo`]);
//! - todo se lee en un hilo aparte con tope de tiempo, y con topes de tamaño (un zip-bomba o un documento enorme
//!   no traba la app: se muestra el principio con «el archivo sigue»);
//! - lo que sale es HTML armado aquí con todo el texto escapado: nada del documento entra como HTML, ni enlaces, ni
//!   estilos; las imágenes van como `data:` (solo PNG, JPEG, GIF, BMP y WebP); nunca se corren macros ni se siguen
//!   enlaces externos (imágenes «vinculadas» incluidas).

use std::cell::Cell;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use serde::Serialize;

pub mod leer;

mod hojas;
mod presentacion;
mod texto;
mod word;
mod xml;

use xml::esc;

/// Lo más grande que se abre (más que eso, «Abrir con Windows»).
pub const MAX_ARCHIVO: u64 = 60 * 1024 * 1024;
/// Lo más que se descomprime de una parte de un documento o de un archivo dentro de un .zip.
const MAX_PARTE: u64 = 40 * 1024 * 1024;
/// Lo más de texto que se muestra (en HTML).
const MAX_HTML: usize = 3 * 1024 * 1024;
/// Lo más de imágenes por documento (en bytes, antes de pasarlas a `data:`), y por imagen.
const MAX_IMAGENES: usize = 25 * 1024 * 1024;
const MAX_IMAGEN: u64 = 8 * 1024 * 1024;
/// Lo más que se espera a que un archivo se lea (y lo más que trabaja el hilo que lo lee: ver [`vencido`]).
const TIEMPO: Duration = Duration::from_secs(30);
/// Cuántos archivos se pueden estar leyendo a la vez (cada lectura ocupa memoria y un núcleo).
const MAX_A_LA_VEZ: usize = 2;
/// Lo más de diagramas (SmartArt) que se leen por documento.
const MAX_DIAGRAMAS: usize = 50;
/// Lo más de párrafos, tablas, filas y celdas metidos unos dentro de otros (un documento normal no pasa de 20).
const MAX_PROFUNDIDAD: usize = 64;

/// Lo que ve la pantalla (`ui/documentos.js`).
#[derive(Debug, Serialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Documento {
    /// Word, .rtf, .eml, texto, fotos: HTML ya escapado.
    Html {
        html: String,
        recortado: bool,
    },
    /// Excel: una tabla por hoja. `recortado`: el libro trae más hojas o más celdas de las que se muestran.
    Hojas {
        hojas: Vec<Hoja>,
        recortado: bool,
    },
    /// PowerPoint: cada diapositiva con su texto y sus imágenes.
    Diapositivas {
        diapositivas: Vec<Diapositiva>,
        recortado: bool,
    },
    /// Un .zip: lo que trae, sin sacarlo a disco.
    Lista {
        archivos: Vec<EnZip>,
        recortado: bool,
    },
    NoSePuede {
        razon: String,
    },
}

#[derive(Debug, Serialize)]
pub struct Hoja {
    pub nombre: String,
    /// Desde la celda A1 (fila 1 = `filas[0]`), los valores ya calculados como los guardó Excel.
    pub filas: Vec<Vec<String>>,
    /// Celdas combinadas: `[fila, columna, cuántas filas, cuántas columnas]`, desde 0.
    pub combinadas: Vec<[u32; 4]>,
    /// La hoja sigue (más filas o columnas de las que se muestran).
    pub recortado: bool,
}

#[derive(Debug, Serialize)]
pub struct Diapositiva {
    /// El texto, ya en HTML escapado.
    pub html: String,
    /// Las imágenes como `data:`.
    pub imagenes: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct EnZip {
    pub nombre: String,
    pub tamano: u64,
    /// Se puede ver aquí mismo (con `ver_en_zip`).
    pub se_ve: bool,
    /// Versión 0.3.9 (n.º 180): un PDF, video o audio, que el visor muestra desde un archivo: se saca a
    /// `datos\temporal` con [`sacar_de_zip`] y se ve con el visor de siempre.
    pub sacar: bool,
}

fn no_se_puede(razon: impl Into<String>) -> Documento {
    Documento::NoSePuede {
        razon: razon.into(),
    }
}

// ---------------------------------------------------------------- comandos

/// Lo que muestra el visor de un archivo ya guardado (la app revisa antes que la ruta sea de un adjunto o de un
/// archivo de WhatsApp). `dentro`: un archivo de adentro de un .zip.
pub async fn ver_ruta(ruta: std::path::PathBuf, dentro: Option<String>) -> Documento {
    en_hilo(move || leer_archivo(&ruta, dentro.as_deref())).await
}

/// Paso 4.7d: un documento de una lista (ya copiado en `listas\`), con los mismos topes, para sacarle el texto.
pub async fn leer_ruta(ruta: std::path::PathBuf) -> Documento {
    en_hilo(move || leer_archivo(&ruta, None)).await
}

/// Aparte de la ventana y con tope de tiempo; si se cae por dentro (un archivo armado para eso), la app sigue.
/// Pasado el tope, el hilo deja de trabajar solo (tokio no puede pararlo desde afuera): los ciclos largos miran
/// [`vencido`]. Y no se leen más de [`MAX_A_LA_VEZ`] archivos al mismo tiempo.
async fn en_hilo(f: impl FnOnce() -> Documento + Send + 'static) -> Documento {
    en_hilo_con(&EN_CURSO, f).await
}

/// [`en_hilo`] con la cuenta de lecturas en curso aparte (las pruebas usan otra, para no cruzarse entre ellas).
async fn en_hilo_con(
    en_curso: &'static AtomicUsize,
    f: impl FnOnce() -> Documento + Send + 'static,
) -> Documento {
    let Some(cupo) = Cupo::tomar(en_curso) else {
        return no_se_puede(
            "Todavía se están abriendo otros archivos: espere un momento y vuelva a intentar.",
        );
    };
    let tarea = tokio::task::spawn_blocking(move || {
        // Se sueltan al terminar el hilo de verdad, también si se cae por dentro.
        let _cupo = cupo;
        let _plazo = Plazo::poner(TIEMPO);
        f()
    });
    match tokio::time::timeout(TIEMPO, tarea).await {
        Ok(Ok(doc)) => doc,
        Ok(Err(_)) => no_se_puede("No se pudo leer este archivo (puede estar dañado)."),
        Err(_) => no_se_puede("Este archivo tarda demasiado en abrirse aquí."),
    }
}

/// Las lecturas en curso.
static EN_CURSO: AtomicUsize = AtomicUsize::new(0);

struct Cupo(&'static AtomicUsize);

impl Cupo {
    fn tomar(en_curso: &'static AtomicUsize) -> Option<Self> {
        en_curso
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_A_LA_VEZ).then_some(n + 1)
            })
            .ok()
            .map(|_| Cupo(en_curso))
    }
}

impl Drop for Cupo {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

thread_local! {
    /// Hasta cuándo puede trabajar la lectura de este hilo (`None`: sin tope, como en las pruebas).
    static PLAZO: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// El tope de tiempo de la lectura de este hilo, mientras viva.
struct Plazo;

impl Plazo {
    fn poner(tiempo: Duration) -> Self {
        PLAZO.with(|p| p.set(Some(Instant::now() + tiempo)));
        Plazo
    }
}

impl Drop for Plazo {
    fn drop(&mut self) {
        PLAZO.with(|p| p.set(None));
    }
}

/// A esta lectura se le acabó el tiempo: hay que dejar de trabajar (la pantalla ya dijo «tarda demasiado»).
fn vencido() -> bool {
    PLAZO.with(|p| p.get().is_some_and(|t| Instant::now() >= t))
}

fn leer_archivo(ruta: &Path, dentro: Option<&str>) -> Documento {
    let bytes = match leer_con_tope(ruta) {
        Ok(b) => b,
        Err(razon) => return no_se_puede(razon),
    };
    let nombre = ruta.file_name().unwrap_or_default().to_string_lossy();
    match dentro {
        None => ver_bytes(&bytes, &nombre, false),
        Some(interno) if extension(&nombre) == "zip" => abrir_de_zip(&bytes, interno),
        Some(_) => no_se_puede("Ese archivo no es un .zip."),
    }
}

fn leer_con_tope(ruta: &Path) -> Result<Vec<u8>, String> {
    let archivo =
        std::fs::File::open(ruta).map_err(|_| "No se pudo abrir el archivo.".to_string())?;
    let largo = archivo.metadata().map(|m| m.len()).unwrap_or(0);
    if largo > MAX_ARCHIVO {
        return Err(format!(
            "Este archivo pesa {} MB: es muy grande para verlo aquí.",
            largo / (1024 * 1024)
        ));
    }
    let mut bytes = Vec::with_capacity(largo as usize);
    archivo
        .take(MAX_ARCHIVO)
        .read_to_end(&mut bytes)
        .map_err(|_| "No se pudo leer el archivo.".to_string())?;
    Ok(bytes)
}

/// Un byte de Windows-1252 (€, comillas, rayas en 0x80-0x9F; lo demás igual que Latín-1). Lo usan los documentos
/// viejos (.doc, .ppt, .rtf) y el visor de texto de la app.
pub fn windows_1252(b: u8) -> char {
    const ALTOS: [char; 32] = [
        '€', '\u{FFFD}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{FFFD}', 'Ž',
        '\u{FFFD}', '\u{FFFD}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ',
        '\u{FFFD}', 'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9F => ALTOS[(b - 0x80) as usize],
        _ => b as char,
    }
}

fn extension(nombre: &str) -> String {
    Path::new(nombre)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Las extensiones que sabe mostrar este visor (la pantalla tiene la misma lista en `documentos.js`).
pub fn sabe(ext: &str) -> bool {
    matches!(
        ext,
        "docx"
            | "docm"
            | "dotx"
            | "dotm"
            | "doc"
            | "dot"
            | "rtf"
            | "xlsx"
            | "xlsm"
            | "xltx"
            | "xltm"
            | "xlsb"
            | "xls"
            | "ods"
            | "pptx"
            | "pptm"
            | "ppsx"
            | "ppsm"
            | "potx"
            | "ppt"
            | "pps"
            | "zip"
            | "eml"
            | "heic"
            | "heif"
    )
}

/// Lo que hay en `bytes` según la extensión del nombre. `en_zip`: viene de adentro de un .zip (ahí también se
/// muestran fotos y texto, que afuera los muestra el visor general; un .zip dentro de otro no se abre).
pub fn ver_bytes(bytes: &[u8], nombre: &str, en_zip: bool) -> Documento {
    let ext = extension(nombre);
    // La extensión solo dice qué familia se espera; qué es de verdad lo dice el contenido (su firma). Un archivo
    // disfrazado (un «.docx» que es HTML, por ejemplo) no se abre.
    let firma = Firma::de(bytes);
    let disfrazado = || {
        Err::<Documento, String>(format!(
            "Este archivo dice ser .{ext} pero por dentro es otra cosa: no se abre aquí. Ábralo con Windows solo \
             si confía en quien lo mandó."
        ))
    };
    let hecho = match ext.as_str() {
        "docx" | "docm" | "dotx" | "dotm" | "doc" | "dot" => match firma {
            Firma::Zip => word::docx(bytes),
            Firma::Cfb => word::doc(bytes),
            _ => disfrazado(),
        },
        "rtf" => match firma {
            Firma::Rtf => texto::rtf(bytes),
            _ => disfrazado(),
        },
        "xlsx" | "xlsm" | "xltx" | "xltm" | "xlsb" | "xls" | "ods" => match firma {
            Firma::Zip | Firma::Cfb => hojas::libro(bytes),
            _ => disfrazado(),
        },
        "pptx" | "pptm" | "ppsx" | "ppsm" | "potx" | "ppt" | "pps" => match firma {
            Firma::Zip => presentacion::pptx(bytes),
            Firma::Cfb => presentacion::ppt(bytes),
            _ => disfrazado(),
        },
        "heic" | "heif" => match firma {
            Firma::Heif => heic(bytes),
            _ => disfrazado(),
        },
        "zip" if en_zip => Err("Es un .zip dentro de otro .zip: ábralo con Windows.".into()),
        "zip" => match firma {
            Firma::Zip => lista_zip(bytes),
            _ => disfrazado(),
        },
        // Texto: se muestra escapado, sea lo que sea (un HTML se ve como letras, no se ejecuta).
        "eml" => Ok(texto::eml(bytes)),
        "txt" | "csv" | "log" => Ok(texto::plano(bytes)),
        _ if tipo_imagen(&ext).is_some() => match firma {
            Firma::Imagen(tipo) => Ok(Documento::Html {
                html: format!(
                    "<img class=\"doc-foto\" alt=\"\" src=\"{}\">",
                    data_uri(tipo, bytes)
                ),
                recortado: false,
            }),
            _ => disfrazado(),
        },
        _ => Err(format!(
            "Los archivos .{} no se pueden ver dentro de BuildDesk.",
            if ext.is_empty() {
                "sin extensión"
            } else {
                &ext
            }
        )),
    };
    hecho.unwrap_or_else(no_se_puede)
}

/// Qué es un archivo según sus primeros bytes.
#[derive(Debug, PartialEq)]
enum Firma {
    /// .docx, .xlsx, .pptx, .ods, .zip.
    Zip,
    /// Los de Office viejos (.doc, .xls, .ppt) y los nuevos protegidos con clave.
    Cfb,
    Rtf,
    /// Fotos HEIC/HEIF (caja `ftyp` al principio).
    Heif,
    /// Una imagen que el visor muestra, con su tipo real.
    Imagen(&'static str),
    Otra,
}

impl Firma {
    fn de(b: &[u8]) -> Self {
        if b.starts_with(b"PK\x03\x04") || b.starts_with(b"PK\x05\x06") {
            Firma::Zip
        } else if b.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
            Firma::Cfb
        } else if b.starts_with(b"{\\rtf") {
            Firma::Rtf
        } else if b.get(4..8) == Some(b"ftyp") {
            Firma::Heif
        } else {
            imagen_real(b).map_or(Firma::Otra, Firma::Imagen)
        }
    }
}

/// El tipo de una imagen por su contenido (nunca por el nombre): PNG, JPEG, GIF, BMP o WebP. SVG no (puede traer
/// código).
fn imagen_real(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if b.starts_with(b"BM") && b.len() > 26 {
        Some("image/bmp")
    } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

/// El mensaje de siempre cuando un archivo no se deja leer.
fn danado(detalle: impl std::fmt::Display) -> String {
    tracing::debug!("documento que no se pudo leer: {detalle}");
    "No se pudo leer este archivo: puede estar dañado o protegido con clave.".into()
}

// ---------------------------------------------------------------- imágenes

fn tipo_imagen(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" => "image/png",
        "jpg" | "jpeg" | "jpe" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        _ => return None,
    })
}

fn data_uri(tipo: &str, bytes: &[u8]) -> String {
    format!(
        "data:{tipo};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

/// Una foto de iPhone (HEIC) pasada a JPEG dentro del programa.
fn heic(bytes: &[u8]) -> Result<Documento, String> {
    use image::ExtendedColorType;
    use image::codecs::jpeg::JpegEncoder;
    use zune_heic::HeifDecoder;
    use zune_heic::zune_core::bytestream::ZCursor;
    use zune_heic::zune_core::colorspace::ColorSpace;
    use zune_heic::zune_core::options::DecoderOptions;

    let opciones = DecoderOptions::default()
        .set_max_width(10_000)
        .set_max_height(10_000);
    let mut dec = HeifDecoder::new_with_options(ZCursor::new(bytes), opciones);
    let pixeles = dec.decode().map_err(|e| danado(format!("{e:?}")))?;
    let (Some(ancho), Some(alto), Some(color)) = (dec.width(), dec.height(), dec.colorspace())
    else {
        return Err(danado("HEIC sin tamaño"));
    };
    // A JPEG con `image` (la misma librería del PDF de evidencia). JPEG no lleva transparencia: va sobre blanco.
    let sobre_blanco = |p: &[u8]| {
        let a = u16::from(p[p.len() - 1]);
        p[..p.len() - 1]
            .iter()
            .map(|&c| ((u16::from(c) * a + 255 * (255 - a)) / 255) as u8)
            .collect::<Vec<u8>>()
    };
    let (pixeles, tipo) = match color {
        ColorSpace::RGB => (pixeles, ExtendedColorType::Rgb8),
        ColorSpace::RGBA => (
            pixeles.chunks(4).flat_map(sobre_blanco).collect(),
            ExtendedColorType::Rgb8,
        ),
        ColorSpace::Luma => (pixeles, ExtendedColorType::L8),
        ColorSpace::LumaA => (
            pixeles.chunks(2).flat_map(sobre_blanco).collect(),
            ExtendedColorType::L8,
        ),
        otro => return Err(danado(format!("HEIC en {otro:?}"))),
    };
    let (Ok(w), Ok(h)) = (u32::try_from(ancho), u32::try_from(alto)) else {
        return Err(danado("HEIC demasiado grande"));
    };
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 88)
        .encode(&pixeles, w, h, tipo)
        .map_err(danado)?;
    Ok(Documento::Html {
        html: format!(
            "<img class=\"doc-foto\" alt=\"\" src=\"{}\">",
            data_uri("image/jpeg", &jpeg)
        ),
        recortado: false,
    })
}

// ---------------------------------------------------------------- .zip

/// Lo más que se lista de un .zip.
const MAX_LISTA: usize = 2000;

/// Un nombre de adentro del .zip que no se sale de él (`..`, rutas absolutas o con unidad: se ignoran).
fn nombre_sano(nombre: &str) -> bool {
    !nombre.is_empty()
        && !nombre.starts_with(['/', '\\'])
        && !nombre.contains(':')
        && !nombre.split(['/', '\\']).any(|p| p == "..")
}

fn lista_zip(bytes: &[u8]) -> Result<Documento, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(danado)?;
    let mut archivos = Vec::new();
    let mut recortado = false;
    for i in 0..zip.len() {
        let Ok(e) = zip.by_index_raw(i) else { continue };
        if e.is_dir() {
            continue;
        }
        let Ok(nombre) = e.name().map(|n| n.to_string()) else {
            continue;
        };
        if !nombre_sano(&nombre) {
            continue;
        }
        if archivos.len() == MAX_LISTA {
            recortado = true;
            break;
        }
        let tamano = e.size();
        let ext = extension(&nombre);
        let se_ve = tamano <= MAX_PARTE
            && !e.encrypted()
            && ext != "zip"
            && (sabe(&ext)
                || tipo_imagen(&ext).is_some()
                || matches!(ext.as_str(), "txt" | "csv" | "log"));
        let sacar = !se_ve && tamano <= MAX_SACAR && !e.encrypted() && se_saca(&ext);
        archivos.push(EnZip {
            nombre,
            tamano,
            se_ve,
            sacar,
        });
    }
    Ok(Documento::Lista {
        archivos,
        recortado,
    })
}

/// Versión 0.3.9 (n.º 180): lo que el visor muestra desde un archivo en disco (el visor de PDF de Edge, el
/// reproductor de video y de audio) y que, dentro de un .zip, hay que sacar antes. La misma lista que `claseArchivo`
/// de `ui/visor.js`.
pub fn se_saca(ext: &str) -> bool {
    matches!(
        ext,
        "pdf"
            | "mp4"
            | "m4v"
            | "webm"
            | "mov"
            | "3gp"
            | "ogg"
            | "oga"
            | "opus"
            | "mp3"
            | "m4a"
            | "aac"
            | "wav"
            | "weba"
    )
}

/// Lo más grande que se saca de un .zip para verlo (un video de obra cabe; más, «Abrir con Windows»).
pub const MAX_SACAR: u64 = 200 * 1024 * 1024;
/// Topes contra un .zip armado para llenar el disco («zip bomba»): cuántos archivos puede traer y cuánto pueden
/// sumar descomprimidos, según dice el propio .zip, para sacar algo de él.
const MAX_ENTRADAS: usize = 10_000;
const MAX_TOTAL: u64 = 4 * 1024 * 1024 * 1024;

/// Versión 0.3.9 (n.º 180): saca un archivo de un .zip guardado (un PDF, video o audio: [`se_saca`]) a `carpeta`
/// (en la app, `datos\temporal\visor-zip`, nunca la carpeta temporal de Windows), para verlo con el visor de
/// siempre. Antes vacía `carpeta` (lo sacado para ver antes ya no hace falta), así lo sacado no se acumula. Topes:
/// nombres que se salen del .zip (`..`, absolutos, con unidad), más de [`MAX_ENTRADAS`] archivos o de [`MAX_TOTAL`]
/// en total, o un archivo de más de [`MAX_SACAR`] (también si dice pesar menos y al descomprimirlo crece). Devuelve
/// la ruta del archivo sacado. Lee y escribe: va en un hilo aparte.
pub fn sacar_de_zip(zip_ruta: &Path, interno: &str, carpeta: &Path) -> Result<PathBuf, String> {
    sacar_con(
        zip_ruta,
        interno,
        carpeta,
        Topes {
            archivo: MAX_SACAR,
            entradas: MAX_ENTRADAS,
            total: MAX_TOTAL,
        },
    )
}

/// Los topes de [`sacar_de_zip`] (las pruebas usan unos pequeños).
struct Topes {
    archivo: u64,
    entradas: usize,
    total: u64,
}

fn sacar_con(zip_ruta: &Path, interno: &str, carpeta: &Path, t: Topes) -> Result<PathBuf, String> {
    let no_esta = || "Ese archivo no está en el .zip.".to_string();
    let grande = || "Ese archivo es muy grande para verlo aquí: ábralo con Windows.".to_string();
    if !nombre_sano(interno) {
        return Err(no_esta());
    }
    let ext = extension(interno);
    if !se_saca(&ext) {
        return Err("Ese archivo se ve sin sacarlo del .zip.".into());
    }
    let archivo =
        std::fs::File::open(zip_ruta).map_err(|_| "No se pudo abrir el .zip.".to_string())?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(archivo)).map_err(danado)?;
    if zip.len() > t.entradas {
        return Err(
            "Este .zip trae demasiados archivos para abrirlo aquí: ábralo con Windows.".into(),
        );
    }
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        if let Ok(e) = zip.by_index_raw(i) {
            total = total.saturating_add(e.size());
        }
    }
    if total > t.total {
        return Err(
            "Este .zip es demasiado grande por dentro para abrirlo aquí: ábralo con Windows."
                .into(),
        );
    }
    let mut e = zip.by_name(interno).map_err(|_| no_esta())?;
    if e.is_dir() {
        return Err(no_esta());
    }
    if e.encrypted() {
        return Err("Ese archivo tiene clave: ábralo con Windows.".into());
    }
    if e.size() > t.archivo {
        return Err(grande());
    }
    // Lo sacado antes ya no se usa; lo que esté abierto en otro programa se queda (lo borra la limpieza diaria).
    if let Ok(viejos) = std::fs::read_dir(carpeta) {
        for v in viejos.flatten() {
            let _ = std::fs::remove_dir_all(v.path());
        }
    }
    let dir = carpeta.join(&uuid::Uuid::new_v4().simple().to_string()[..12]);
    std::fs::create_dir_all(&dir)
        .map_err(|_| "No se pudo preparar la carpeta temporal.".to_string())?;
    let solo = interno.rsplit(['/', '\\']).next().unwrap_or(interno);
    let destino = dir.join(nucleo::carpeta::nombre_seguro(
        solo,
        &format!("archivo.{ext}"),
    ));
    let hecho = (|| {
        let mut salida = std::fs::File::create(&destino)
            .map_err(|_| "No se pudo sacar el archivo.".to_string())?;
        let copiado =
            std::io::copy(&mut (&mut e).take(t.archivo + 1), &mut salida).map_err(danado)?;
        if copiado > t.archivo {
            return Err(grande());
        }
        Ok(())
    })();
    if let Err(razon) = hecho {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(razon);
    }
    // Lo mandó otra persona: con la marca de internet, por si después se abre con Windows.
    nucleo::carpeta::marcar_de_internet(&destino);
    Ok(destino)
}

fn abrir_de_zip(bytes: &[u8], interno: &str) -> Documento {
    if !nombre_sano(interno) {
        return no_se_puede("Ese archivo no está en el .zip.");
    }
    let hecho = (|| {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(danado)?;
        let e = zip
            .by_name(interno)
            .map_err(|_| "Ese archivo no está en el .zip.".to_string())?;
        if e.size() > MAX_PARTE {
            return Err("Ese archivo es muy grande para verlo aquí.".to_string());
        }
        let mut datos = Vec::new();
        e.take(MAX_PARTE + 1)
            .read_to_end(&mut datos)
            .map_err(danado)?;
        if datos.len() as u64 > MAX_PARTE {
            return Err("Ese archivo es muy grande para verlo aquí.".to_string());
        }
        Ok(ver_bytes(&datos, interno, true))
    })();
    hecho.unwrap_or_else(no_se_puede)
}

// ---------------------------------------------------------------- paquetes de Office (zip con XML)

/// Un documento de Office nuevo (.docx, .pptx): un zip con partes XML e imágenes.
struct Paquete<'a> {
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
    /// Bytes de imágenes ya puestas (tope [`MAX_IMAGENES`]).
    imagenes: usize,
    /// Alguna imagen se dejó de mostrar porque ya no cabían más (se avisa que el documento sigue).
    sin_cupo: bool,
    /// Diagramas (SmartArt) ya leídos.
    diagramas: usize,
}

impl<'a> Paquete<'a> {
    fn abrir(bytes: &'a [u8]) -> Result<Self, String> {
        Ok(Self {
            zip: zip::ZipArchive::new(Cursor::new(bytes)).map_err(danado)?,
            imagenes: 0,
            sin_cupo: false,
            diagramas: 0,
        })
    }

    /// Una parte, con tope; `None` si no está o pasa del tope.
    fn bytes(&mut self, nombre: &str, tope: u64) -> Option<Vec<u8>> {
        let e = self.zip.by_name(nombre).ok()?;
        if e.size() > tope {
            return None;
        }
        let mut datos = Vec::new();
        e.take(tope + 1).read_to_end(&mut datos).ok()?;
        (datos.len() as u64 <= tope).then_some(datos)
    }

    /// Una parte XML como texto; `Err` si pasa del tope (más que eso no se muestra).
    fn texto(&mut self, nombre: &str) -> Result<Option<String>, String> {
        match self.zip.by_name(nombre) {
            Err(_) => Ok(None),
            Ok(e) if e.size() > MAX_PARTE => {
                Err("Este documento es muy grande para verlo aquí.".into())
            }
            Ok(e) => {
                let mut datos = Vec::new();
                e.take(MAX_PARTE + 1)
                    .read_to_end(&mut datos)
                    .map_err(danado)?;
                if datos.len() as u64 > MAX_PARTE {
                    return Err("Este documento es muy grande para verlo aquí.".into());
                }
                Ok(Some(String::from_utf8_lossy(&datos).into_owned()))
            }
        }
    }

    /// Las relaciones de una parte (`word/document.xml` → `word/_rels/document.xml.rels`): id → parte del paquete.
    /// Las externas (enlaces a internet o a otros archivos) no se toman: nunca se siguen.
    fn relaciones(&mut self, parte: &str) -> HashMap<String, String> {
        let (carpeta, archivo) = parte.rsplit_once('/').unwrap_or(("", parte));
        let rels = if carpeta.is_empty() {
            format!("_rels/{archivo}.rels")
        } else {
            format!("{carpeta}/_rels/{archivo}.rels")
        };
        let mut mapa = HashMap::new();
        let Ok(Some(xml)) = self.texto(&rels) else {
            return mapa;
        };
        let _ = xml::recorrer(&xml, |ev| {
            if let xml::Ev::Abre(e) = ev
                && e.nombre == "Relationship"
                && e.attr("TargetMode").is_none_or(|m| m != "External")
                && let (Some(id), Some(destino)) = (e.attr("Id"), e.attr("Target"))
            {
                mapa.insert(id, unir(carpeta, &destino));
            }
            true
        });
        mapa
    }

    /// Una imagen del paquete como `data:`; `None` si no se puede mostrar (EMF, TIFF, muy grande, ya hay muchas).
    /// Las imágenes cuentan solo contra su tope ([`MAX_IMAGENES`]), no contra el del texto.
    fn imagen_src(&mut self, parte: &str) -> Option<String> {
        tipo_imagen(&extension(parte))?;
        if self.imagenes >= MAX_IMAGENES {
            self.sin_cupo = true;
            return None;
        }
        let datos = self.bytes(parte, MAX_IMAGEN)?;
        // El tipo lo dice el contenido, no el nombre de la parte.
        let tipo = imagen_real(&datos)?;
        if self.imagenes + datos.len() > MAX_IMAGENES {
            self.sin_cupo = true;
            return None;
        }
        self.imagenes += datos.len();
        Some(data_uri(tipo, &datos))
    }

    /// Una imagen del paquete como `<img>`, o un aviso si no se puede mostrar.
    fn imagen(&mut self, parte: &str) -> String {
        match self.imagen_src(parte) {
            Some(src) => format!("<img class=\"doc-img\" alt=\"\" src=\"{src}\">"),
            None => FALTA_IMAGEN.into(),
        }
    }

    /// El texto de un diagrama (SmartArt: organigramas, flujos), que está en otra parte del paquete
    /// (`diagrams/dataN.xml`), un párrafo por cuadro. Si no se puede, un aviso. `tope`: lo que aún cabe de texto
    /// en el documento; si se llega, el `bool` dice que el diagrama quedó cortado.
    fn diagrama(&mut self, parte: Option<&String>, tope: usize) -> (String, bool) {
        const AVISO: &str =
            "<div class=\"doc-aviso\">[Diagrama: ábralo con Windows para verlo completo.]</div>";
        self.diagramas += 1;
        let xml = match parte {
            Some(p) if self.diagramas <= MAX_DIAGRAMAS => self.texto(p).ok().flatten(),
            _ => None,
        };
        let Some(xml) = xml else {
            return (AVISO.into(), false);
        };
        let (mut html, mut linea, mut en_t) = (String::new(), String::new(), false);
        let mut cortado = false;
        let _ = xml::recorrer(&xml, |ev| {
            match ev {
                // Solo el texto que está directo en un `t` (`a:t`), no los espacios entre etiquetas.
                xml::Ev::Abre(e) => en_t = e.nombre == "t",
                xml::Ev::Texto(t) if en_t => linea.push_str(t),
                xml::Ev::Cierra("p") => {
                    if !linea.trim().is_empty() {
                        html.push_str(&format!("<div class=\"doc-p\">{}</div>", esc(&linea)));
                    }
                    linea.clear();
                }
                xml::Ev::Cierra(_) => en_t = false,
                xml::Ev::Texto(_) => {}
            }
            cortado = html.len() + linea.len() >= tope;
            !cortado
        });
        if html.is_empty() {
            return (AVISO.into(), cortado);
        }
        (format!("<div class=\"doc-diagrama\">{html}</div>"), cortado)
    }
}

/// Lo que se pone donde iba una imagen que no se puede mostrar.
const FALTA_IMAGEN: &str = "<span class=\"doc-falta\">[imagen]</span>";

/// `word` + `media/image1.png` → `word/media/image1.png`; `ppt/slides` + `../media/a.png` → `ppt/media/a.png`;
/// `/xl/x.xml` → `xl/x.xml`. Nunca sale de la raíz del paquete.
fn unir(carpeta: &str, destino: &str) -> String {
    let mut partes: Vec<&str> = if destino.starts_with('/') {
        vec![]
    } else {
        carpeta.split('/').filter(|p| !p.is_empty()).collect()
    };
    for p in destino.split(['/', '\\']) {
        match p {
            "" | "." => {}
            ".." => {
                partes.pop();
            }
            p => partes.push(p),
        }
    }
    partes.join("/")
}

/// Para cortar el HTML cuando pasa del tope.
struct Salida {
    recortado: bool,
}

impl Salida {
    fn cabe(&mut self, largo: usize) -> bool {
        if largo > MAX_HTML {
            self.recortado = true;
        }
        !self.recortado
    }
}

/// Texto en párrafos (de .doc, .ppt, .rtf, .eml): cada línea un párrafo, todo escapado, con tope.
fn parrafos(texto: &str) -> (String, bool) {
    let mut html = String::new();
    let mut s = Salida { recortado: false };
    for linea in texto.lines() {
        if !s.cabe(html.len()) {
            break;
        }
        if linea.trim().is_empty() {
            html.push_str("<div class=\"doc-p vacio\"></div>");
        } else {
            html.push_str("<div class=\"doc-p\">");
            html.push_str(&esc(linea).replace('\t', "&emsp;"));
            html.push_str("</div>");
        }
    }
    (html, s.recortado)
}

#[cfg(test)]
mod pruebas;
