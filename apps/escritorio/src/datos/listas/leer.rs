//! Paso 4.7d: lo que se le pasa a Claude de cada documento de una lista. El texto de Word, Excel, PowerPoint, .rtf,
//! .eml y texto lo saca el visor (`documentos`); el de los PDF, `lopdf`. Fotos y PDF escaneados (sin texto) van como
//! imágenes reducidas: las de un PDF escaneado son las fotos de sus páginas (JPEG, o sin comprimir en RGB o grises).
//! Todo dentro del programa, sin nada aparte.

use std::io::Cursor;
use std::path::PathBuf;
use std::time::Duration;

use base64::Engine;
use tablero::asistente::listas::Imagen;

use crate::datos::documentos::{self, Documento};

/// Lo más de texto que se pasa de un documento.
pub const MAX_TEXTO: usize = 60_000;
/// Lo más de páginas de un PDF que se leen, y de imágenes de un PDF escaneado.
const MAX_PAGINAS: u32 = 60;
const MAX_IMAGENES: usize = 8;
/// El lado largo de una imagen para Claude (más grande no le sirve y pesa).
const LADO: u32 = 1568;
const MAX_PDF: u64 = 60 * 1024 * 1024;
const TIEMPO_PDF: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub enum Contenido {
    Texto(String),
    Imagenes(Vec<Imagen>),
    /// No se pudo: el porqué.
    Nada(String),
}

pub fn extension(nombre: &str) -> String {
    std::path::Path::new(nombre)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Las extensiones que se copian a una lista (las demás se dejan).
pub fn sirve(nombre: &str) -> bool {
    let ext = extension(nombre);
    ext != "zip"
        && (documentos::sabe(&ext)
            || matches!(
                ext.as_str(),
                "pdf" | "txt" | "csv" | "jpg" | "jpeg" | "png" | "webp"
            ))
}

/// El contenido de un archivo ya copiado a la lista.
pub async fn contenido(ruta: PathBuf) -> Contenido {
    let nombre = ruta
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    match extension(&nombre).as_str() {
        "pdf" => {
            let tarea = tokio::task::spawn_blocking(move || pdf(&ruta));
            match tokio::time::timeout(TIEMPO_PDF, tarea).await {
                Ok(Ok(c)) => c,
                Ok(Err(_)) => Contenido::Nada("El PDF está dañado.".into()),
                Err(_) => Contenido::Nada("El PDF tarda demasiado en leerse.".into()),
            }
        }
        "jpg" | "jpeg" | "png" | "webp" => match std::fs::read(&ruta) {
            Ok(b) => reducir(&b).map_or_else(
                || Contenido::Nada("La foto está dañada.".into()),
                |i| Contenido::Imagenes(vec![i]),
            ),
            Err(_) => Contenido::Nada("No se pudo abrir la foto.".into()),
        },
        _ => {
            // El visor deja leer dos archivos a la vez: si está ocupado (el usuario abrió otro), se espera un poco.
            for _ in 0..20 {
                match documentos::leer_ruta(ruta.clone()).await {
                    Documento::NoSePuede { razon } if razon.starts_with("Todavía se están") => {
                        tokio::time::sleep(Duration::from_millis(500)).await;
                    }
                    d => return de_documento(d),
                }
            }
            Contenido::Nada("El visor está ocupado; vuelva a intentar.".into())
        }
    }
}

fn de_documento(d: Documento) -> Contenido {
    let texto = match d {
        Documento::Html { html, .. } => sin_etiquetas(&html),
        Documento::Hojas { hojas, .. } => hojas
            .iter()
            .map(|h| {
                let filas: Vec<String> = h
                    .filas
                    .iter()
                    .filter(|f| f.iter().any(|c| !c.trim().is_empty()))
                    .map(|f| f.join(" | "))
                    .collect();
                format!("Hoja «{}»:\n{}", h.nombre, filas.join("\n"))
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
        Documento::Diapositivas { diapositivas, .. } => diapositivas
            .iter()
            .map(|d| sin_etiquetas(&d.html))
            .collect::<Vec<_>>()
            .join("\n\n"),
        Documento::Lista { .. } => {
            return Contenido::Nada("Un .zip no se lee: sáquelo primero.".into());
        }
        Documento::NoSePuede { razon } => return Contenido::Nada(razon),
    };
    con_texto(texto)
}

fn con_texto(texto: String) -> Contenido {
    if texto.trim().is_empty() {
        return Contenido::Nada("No tiene texto.".into());
    }
    Contenido::Texto(texto.chars().take(MAX_TEXTO).collect())
}

/// El texto de un HTML armado por el visor (ya escapado): sin etiquetas, con los saltos de párrafo y de fila.
pub fn sin_etiquetas(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut resto = html;
    while let Some(i) = resto.find('<') {
        out.push_str(&resto[..i]);
        let Some(j) = resto[i..].find('>') else {
            resto = "";
            break;
        };
        let etiqueta = resto[i + 1..i + j].to_ascii_lowercase();
        let nombre = etiqueta
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        if matches!(
            nombre,
            "p" | "br" | "tr" | "li" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "table"
        ) {
            out.push('\n');
        } else if matches!(nombre, "td" | "th") && etiqueta.starts_with('/') {
            out.push_str(" | ");
        }
        resto = &resto[i + j + 1..];
    }
    out.push_str(resto);
    let out = out
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    let mut lineas: Vec<&str> = Vec::new();
    for l in out.lines().map(str::trim_end) {
        if !(l.trim().is_empty() && lineas.last().is_some_and(|x| x.trim().is_empty())) {
            lineas.push(l);
        }
    }
    lineas.join("\n").trim().to_string()
}

/// Una foto para Claude: reducida y en JPEG.
pub fn reducir(bytes: &[u8]) -> Option<Imagen> {
    let img = image::load_from_memory(bytes).ok()?;
    de_imagen(img)
}

fn de_imagen(img: image::DynamicImage) -> Option<Imagen> {
    let img = if img.width().max(img.height()) > LADO {
        img.resize(LADO, LADO, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut salida = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img.to_rgb8())
        .write_to(&mut salida, image::ImageFormat::Jpeg)
        .ok()?;
    Some(Imagen {
        tipo: "image/jpeg".into(),
        base64: base64::engine::general_purpose::STANDARD.encode(salida.into_inner()),
    })
}

/// Un PDF: su texto; si casi no tiene (escaneado), las fotos de sus páginas.
fn pdf(ruta: &std::path::Path) -> Contenido {
    let bytes = match std::fs::metadata(ruta) {
        Ok(m) if m.len() > MAX_PDF => return Contenido::Nada("El PDF es muy grande.".into()),
        Ok(_) => match std::fs::read(ruta) {
            Ok(b) => b,
            Err(_) => return Contenido::Nada("No se pudo abrir el PDF.".into()),
        },
        Err(_) => return Contenido::Nada("No se pudo abrir el PDF.".into()),
    };
    pdf_de(&bytes)
}

pub fn pdf_de(bytes: &[u8]) -> Contenido {
    let Ok(doc) = lopdf::Document::load_mem(bytes) else {
        return Contenido::Nada("El PDF está dañado o tiene clave.".into());
    };
    if doc.is_encrypted() {
        return Contenido::Nada("El PDF tiene clave: ábralo y guárdelo sin clave.".into());
    }
    let paginas: Vec<(u32, lopdf::ObjectId)> = doc
        .get_pages()
        .into_iter()
        .filter(|(n, _)| *n <= MAX_PAGINAS)
        .collect();
    let mut texto = String::new();
    for (n, _) in &paginas {
        if let Ok(t) = doc.extract_text(&[*n]) {
            texto.push_str(&t);
            texto.push('\n');
        }
        if texto.len() > MAX_TEXTO {
            break;
        }
    }
    if texto.chars().filter(|c| c.is_alphanumeric()).count() >= 40 {
        return con_texto(texto);
    }
    // Escaneado: las fotos de las páginas.
    let mut imagenes = Vec::new();
    for (_, id) in &paginas {
        for img in doc.get_page_images(*id).unwrap_or_default() {
            if imagenes.len() >= MAX_IMAGENES {
                break;
            }
            if let Some(i) = imagen_pdf(&img) {
                imagenes.push(i);
            }
        }
    }
    if imagenes.is_empty() {
        Contenido::Nada(
            "El PDF no tiene texto ni fotos que se puedan leer: ábralo y copie los datos a mano."
                .into(),
        )
    } else {
        Contenido::Imagenes(imagenes)
    }
}

/// Una imagen de una página: JPEG tal cual, o sin comprimir (o con Flate) en RGB o grises de 8 bits.
fn imagen_pdf(img: &lopdf::xobject::PdfImage<'_>) -> Option<Imagen> {
    let filtros = img.filters.clone().unwrap_or_default();
    if filtros.iter().any(|f| f == "DCTDecode") {
        return reducir(img.content);
    }
    if img.bits_per_component != Some(8) || filtros.iter().any(|f| f != "FlateDecode") {
        return None;
    }
    let crudo = if filtros.is_empty() {
        img.content.to_vec()
    } else {
        use std::io::Read;
        let mut v = Vec::new();
        flate2::read::ZlibDecoder::new(img.content)
            .take(64 * 1024 * 1024)
            .read_to_end(&mut v)
            .ok()?;
        v
    };
    let (w, h) = (
        u32::try_from(img.width).ok()?,
        u32::try_from(img.height).ok()?,
    );
    let dyn_img = match img.color_space.as_deref() {
        Some("DeviceRGB") => {
            image::DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, crudo)?)
        }
        Some("DeviceGray") => {
            image::DynamicImage::ImageLuma8(image::GrayImage::from_raw(w, h, crudo)?)
        }
        _ => return None,
    };
    de_imagen(dyn_img)
}
