//! Paso 4.7d: lo que se le pasa a Claude de cada documento de una lista. El texto de Word, Excel, PowerPoint, .rtf,
//! .eml y texto lo saca el visor (`documentos`); el de los PDF, `lopdf`. Fotos y PDF escaneados (sin texto) van como
//! imágenes reducidas: las de un PDF escaneado son las fotos de sus páginas (JPEG, o sin comprimir en RGB o grises).
//! Todo dentro del programa, sin nada aparte.

use std::io::Cursor;
use std::path::PathBuf;
use std::time::Duration;

use base64::Engine;

use crate::asistente::listas::Imagen;
use crate::documentos::{self, Documento};

/// Lo más de texto que se pasa de un documento.
pub const MAX_TEXTO: usize = 60_000;
/// Lo más de páginas de un PDF que se leen, y de imágenes de un PDF escaneado.
const MAX_PAGINAS: u32 = 60;
const MAX_IMAGENES: usize = 8;
/// El lado largo de una imagen para Claude (más grande no le sirve y pesa).
const LADO: u32 = 1568;
pub const MAX_PDF: u64 = 60 * 1024 * 1024;
pub const TIEMPO_PDF: Duration = Duration::from_secs(60);
/// N.º 547: lo más que pueden ocupar, ya descomprimidas, todas las partes comprimidas de un PDF, y lo más de objetos.
/// Un PDF de 60 MB armado a propósito podría descomprimirse en muchos GB y llenar la memoria: se mira antes de abrirlo.
pub const MAX_DESCOMPRIMIDO: u64 = 256 * 1024 * 1024;
const MAX_OBJETOS: usize = 300_000;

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

// ---------------------------------------------------------------- por páginas (versión 3.8, el conector de Claude)

/// Lo más de páginas cuyo texto se saca y se guarda de un archivo (las demás se cuentan, no se leen).
pub const PAGINAS_GUARDADAS: usize = 150;
/// Lo más de texto que se saca y se guarda de un archivo.
pub const TEXTO_GUARDADO: usize = 200_000;
/// Las letras de una «página» de un documento sin páginas (Word, .rtf, texto): unas 4.000, como una hoja carta.
pub const LETRAS_POR_PAGINA: usize = 4_000;
/// Las filas de una «página» de una hoja de Excel.
pub const FILAS_POR_PAGINA: usize = 50;

/// Versión 3.8: un archivo partido en páginas, para que Claude lea solo las primeras (`leer_archivo`). Se guarda en
/// la base (`claude_archivos.paginas`) para no sacarlo otra vez.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Paginado {
    /// Qué es cada página («página», «diapositiva», «foto»…), para decírselo a Claude.
    pub unidad: String,
    /// Cuántas tiene en total, aunque solo se saque el texto de las primeras.
    pub total: usize,
    /// El texto de cada página sacada (hasta [`PAGINAS_GUARDADAS`] y [`TEXTO_GUARDADO`]). Vacío si son fotos.
    pub paginas: Vec<String>,
    /// Excel: dónde empieza cada hoja (su primera página en `paginas`).
    #[serde(default)]
    pub hojas: Vec<usize>,
    /// Son fotos (una foto o un PDF escaneado): las imágenes se sacan del archivo cada vez que se piden.
    #[serde(default)]
    pub imagenes: bool,
}

/// Un archivo en páginas; `Err` con el porqué si no se puede leer.
pub async fn por_paginas(ruta: PathBuf) -> Result<Paginado, String> {
    let nombre = ruta
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    match extension(&nombre).as_str() {
        "pdf" => {
            let tarea =
                tokio::task::spawn_blocking(move || leer_pdf(&ruta).and_then(|b| pdf_paginado(&b)));
            match tokio::time::timeout(TIEMPO_PDF, tarea).await {
                Ok(Ok(c)) => c,
                Ok(Err(_)) => Err("El PDF está dañado.".into()),
                Err(_) => Err("El PDF tarda demasiado en leerse.".into()),
            }
        }
        "jpg" | "jpeg" | "png" | "webp" | "gif" => Ok(Paginado {
            unidad: "foto".into(),
            total: 1,
            paginas: vec![],
            hojas: vec![],
            imagenes: true,
        }),
        _ => {
            for _ in 0..20 {
                match documentos::leer_ruta(ruta.clone()).await {
                    Documento::NoSePuede { razon } if razon.starts_with("Todavía se están") => {
                        tokio::time::sleep(Duration::from_millis(500)).await;
                    }
                    d => return paginado_de(d),
                }
            }
            Err("El visor está ocupado; vuelva a intentar.".into())
        }
    }
}

/// Las fotos sacadas de un archivo y de cuántas páginas salieron (una página escaneada puede tener varias).
#[derive(Debug, Default)]
pub struct Fotos {
    pub imagenes: Vec<Imagen>,
    pub paginas: usize,
}

/// Las fotos de un archivo de fotos (`Paginado::imagenes`): la foto, o las de las páginas de un PDF escaneado desde
/// la página `desde` (desde 0), hasta `cuantas` fotos, sin partir una página (salvo si la primera ya tiene más).
pub async fn imagenes_de(ruta: PathBuf, desde: usize, cuantas: usize) -> Result<Fotos, String> {
    let nombre = ruta
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let es_pdf = extension(&nombre) == "pdf";
    let tarea = tokio::task::spawn_blocking(move || {
        if es_pdf {
            let bytes = leer_pdf(&ruta)?;
            let doc = cargar_pdf(&bytes)?;
            let mut f = Fotos::default();
            for (_, id) in doc.get_pages().into_iter().skip(desde) {
                let de_la_pagina: Vec<Imagen> = doc
                    .get_page_images(id)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(imagen_pdf)
                    .take(cuantas)
                    .collect();
                if f.paginas > 0 && f.imagenes.len() + de_la_pagina.len() > cuantas {
                    break;
                }
                f.imagenes.extend(de_la_pagina);
                f.paginas += 1;
                if f.imagenes.len() >= cuantas {
                    break;
                }
            }
            Ok(f)
        } else {
            let bytes =
                std::fs::read(&ruta).map_err(|_| "No se pudo abrir la foto.".to_string())?;
            reducir(&bytes)
                .map(|i| Fotos {
                    imagenes: vec![i],
                    paginas: 1,
                })
                .ok_or_else(|| "La foto está dañada.".to_string())
        }
    });
    match tokio::time::timeout(TIEMPO_PDF, tarea).await {
        Ok(Ok(r)) => r,
        Ok(Err(_)) => Err("El archivo está dañado.".into()),
        Err(_) => Err("El archivo tarda demasiado en leerse.".into()),
    }
}

/// N.º 547: abre un PDF solo si lo comprimido que trae no pasa de [`MAX_DESCOMPRIMIDO`] al descomprimirlo (se mira
/// antes, sin abrirlo: `lopdf` descomprime partes al abrir y no deja poner tope) ni tiene más de [`MAX_OBJETOS`].
pub fn cargar_pdf(bytes: &[u8]) -> Result<lopdf::Document, String> {
    revisar_compresion(bytes, MAX_DESCOMPRIMIDO)?;
    let doc = lopdf::Document::load_mem(bytes)
        .map_err(|_| "El PDF está dañado o tiene clave.".to_string())?;
    if doc.objects.len() > MAX_OBJETOS {
        return Err("El PDF tiene demasiadas partes: BuildDesk no lo lee.".into());
    }
    Ok(doc)
}

/// Descomprime (sin guardar nada) cada parte comprimida del PDF («stream … endstream» con zlib) y suma lo que da;
/// `Err` si pasa de `tope`. Lo que no es zlib (fotos JPEG, por ejemplo) no suma.
pub fn revisar_compresion(bytes: &[u8], tope: u64) -> Result<(), String> {
    use std::io::Read;
    fn buscar(en: &[u8], que: &[u8]) -> Option<usize> {
        en.windows(que.len()).position(|w| w == que)
    }
    let (mut total, mut i) = (0u64, 0usize);
    let mut buf = vec![0u8; 64 * 1024];
    while let Some(p) = buscar(&bytes[i..], b"stream") {
        let ini = i + p;
        i = ini + 6;
        if ini >= 3 && &bytes[ini - 3..ini] == b"end" {
            continue;
        }
        let mut d = i;
        if bytes.get(d) == Some(&b'\r') {
            d += 1;
        }
        if bytes.get(d) == Some(&b'\n') {
            d += 1;
        }
        let fin = buscar(&bytes[d..], b"endstream").map_or(bytes.len(), |f| d + f);
        let mut z = flate2::read::ZlibDecoder::new(&bytes[d..fin]);
        loop {
            match z.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    total += n as u64;
                    if total > tope {
                        return Err(format!(
                            "El PDF se descomprime en algo enorme (más de {} MB): BuildDesk no lo lee.",
                            tope / (1024 * 1024)
                        ));
                    }
                }
            }
        }
        i = fin.max(i);
    }
    Ok(())
}

/// Los bytes de un PDF, si no pasa de [`MAX_PDF`].
fn leer_pdf(ruta: &std::path::Path) -> Result<Vec<u8>, String> {
    match std::fs::metadata(ruta) {
        Ok(m) if m.len() > MAX_PDF => Err("El PDF es muy grande (más de 60 MB).".into()),
        Ok(_) => std::fs::read(ruta).map_err(|_| "No se pudo abrir el PDF.".into()),
        Err(_) => Err("No se pudo abrir el PDF.".into()),
    }
}

/// Un PDF en páginas: el texto de cada una; si casi no tiene (escaneado), son fotos.
pub fn pdf_paginado(bytes: &[u8]) -> Result<Paginado, String> {
    let doc = cargar_pdf(bytes)?;
    if doc.is_encrypted() {
        return Err("El PDF tiene clave: ábralo y guárdelo sin clave.".into());
    }
    let paginas = doc.get_pages();
    let total = paginas.len();
    let (mut textos, mut letras) = (Vec::new(), 0);
    for n in paginas.keys().take(PAGINAS_GUARDADAS) {
        if letras >= TEXTO_GUARDADO {
            break;
        }
        let t: String = doc
            .extract_text(&[*n])
            .unwrap_or_default()
            .chars()
            .take(TEXTO_GUARDADO - letras)
            .collect();
        letras += t.chars().count();
        textos.push(t);
    }
    let escaneado = textos
        .iter()
        .flat_map(|t| t.chars())
        .filter(|c| c.is_alphanumeric())
        .count()
        < 40;
    Ok(Paginado {
        unidad: "página".into(),
        total,
        paginas: if escaneado { vec![] } else { textos },
        hojas: vec![],
        imagenes: escaneado,
    })
}

/// Lo que da el visor, en páginas.
fn paginado_de(d: Documento) -> Result<Paginado, String> {
    let (unidad, mut paginas, total, mut hojas) = match d {
        Documento::Html { html, .. } => {
            let partes = en_partes(&sin_etiquetas(&html));
            let total = partes.len();
            ("página de unas 4.000 letras", partes, total, vec![])
        }
        Documento::Diapositivas { diapositivas, .. } => {
            let partes: Vec<String> = diapositivas
                .iter()
                .map(|d| sin_etiquetas(&d.html))
                .collect();
            let total = partes.len();
            ("diapositiva", partes, total, vec![])
        }
        Documento::Hojas { hojas, .. } => {
            let (mut partes, mut inicios) = (Vec::new(), Vec::new());
            for h in &hojas {
                let filas: Vec<String> = h
                    .filas
                    .iter()
                    .filter(|f| f.iter().any(|c| !c.trim().is_empty()))
                    .map(|f| f.join(" | "))
                    .collect();
                inicios.push(partes.len());
                if filas.is_empty() {
                    partes.push(format!("Hoja «{}»: vacía.", h.nombre));
                }
                for (i, trozo) in filas.chunks(FILAS_POR_PAGINA).enumerate() {
                    let primera = i * FILAS_POR_PAGINA + 1;
                    partes.push(format!(
                        "Hoja «{}», filas con datos {} a {} de {}:\n{}",
                        h.nombre,
                        primera,
                        primera + trozo.len() - 1,
                        filas.len(),
                        trozo.join("\n")
                    ));
                }
            }
            let total = partes.len();
            ("página de 50 filas de una hoja", partes, total, inicios)
        }
        Documento::Lista {
            archivos,
            recortado,
        } => {
            let mut t = format!("Es un .zip con {} archivos:\n", archivos.len());
            for a in &archivos {
                t.push_str(&format!("- {} ({} KB)\n", a.nombre, a.tamano / 1024));
            }
            if recortado {
                t.push_str("(trae más)\n");
            }
            ("página", vec![t], 1, vec![])
        }
        Documento::NoSePuede { razon } => return Err(razon),
    };
    if paginas.iter().all(|p| p.trim().is_empty()) {
        return Err("No tiene texto.".into());
    }
    // El tope de lo que se guarda.
    let mut letras = 0;
    let mut hasta = paginas.len().min(PAGINAS_GUARDADAS);
    for (i, p) in paginas.iter_mut().enumerate().take(hasta) {
        if letras >= TEXTO_GUARDADO {
            hasta = i;
            break;
        }
        if p.chars().count() > TEXTO_GUARDADO - letras {
            *p = p.chars().take(TEXTO_GUARDADO - letras).collect();
        }
        letras += p.chars().count();
    }
    paginas.truncate(hasta);
    hojas.retain(|h| *h < paginas.len());
    Ok(Paginado {
        unidad: unidad.into(),
        total,
        paginas,
        hojas,
        imagenes: false,
    })
}

/// Un texto largo en partes de unas [`LETRAS_POR_PAGINA`] letras, cortadas en un salto de línea si se puede.
fn en_partes(texto: &str) -> Vec<String> {
    let mut partes = Vec::new();
    let mut actual = String::new();
    let mut letras = 0;
    for linea in texto.lines() {
        let largo = linea.chars().count() + 1;
        if letras > 0 && letras + largo > LETRAS_POR_PAGINA {
            partes.push(std::mem::take(&mut actual));
            letras = 0;
        }
        // Una línea enorme (sin saltos) se corta sola.
        let mut resto: Vec<char> = linea.chars().collect();
        while resto.len() > LETRAS_POR_PAGINA {
            let cola = resto.split_off(LETRAS_POR_PAGINA);
            partes.push(resto.into_iter().collect());
            resto = cola;
        }
        actual.extend(resto.iter());
        actual.push('\n');
        letras += resto.len() + 1;
    }
    if !actual.trim().is_empty() {
        partes.push(actual);
    }
    partes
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
    let doc = match cargar_pdf(bytes) {
        Ok(d) => d,
        Err(e) => return Contenido::Nada(e),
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

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::documentos::Hoja;

    #[test]
    fn un_texto_largo_va_en_paginas_de_unas_4000_letras() {
        let linea = "a".repeat(99);
        let texto = vec![linea.as_str(); 100].join("\n");
        let partes = en_partes(&texto);
        assert_eq!(partes.len(), 3, "10.000 letras: 3 páginas");
        assert!(
            partes
                .iter()
                .all(|p| p.chars().count() <= LETRAS_POR_PAGINA)
        );
        assert_eq!(partes.concat().replace('\n', "").len(), 9_900);
        // Una línea sin saltos también se corta.
        assert_eq!(en_partes(&"b".repeat(9_000)).len(), 3);
    }

    #[test]
    fn un_excel_va_en_paginas_de_50_filas_y_sabe_donde_empieza_cada_hoja() {
        let hoja = |nombre: &str, filas: usize| Hoja {
            nombre: nombre.into(),
            filas: (1..=filas)
                .map(|i| vec![format!("item {i}"), "".into()])
                .collect(),
            combinadas: vec![],
            recortado: false,
        };
        let p = paginado_de(Documento::Hojas {
            hojas: vec![hoja("Presupuesto", 120), hoja("Resumen", 3)],
            recortado: false,
        })
        .unwrap();
        assert_eq!((p.total, p.hojas.clone()), (4, vec![0, 3]));
        assert!(p.paginas[0].starts_with("Hoja «Presupuesto», filas con datos 1 a 50 de 120"));
        assert!(p.paginas[2].contains("item 120") && !p.paginas[2].contains("item 100\n"));
        assert!(p.paginas[3].contains("Hoja «Resumen»"));
        assert!(!p.imagenes);
    }

    #[test]
    fn lo_que_no_es_un_pdf_no_se_lee() {
        assert!(pdf_paginado(b"no es un pdf").is_err());
    }
}
