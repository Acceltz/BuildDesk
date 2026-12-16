//! Paso 4.6c: lee el texto de un «Exportar chat» de WhatsApp, del celular Android o del iPhone, en español o en
//! inglés. Solo lee: lo guarda [`crate::importar`].
//!
//! Formas que conoce (cada renglón nuevo empieza con fecha y hora; lo que no, sigue el mensaje anterior):
//!
//! - Android: `15/12/26, 10:31 - Juan: hola` (también `15/12/2026, 10:31 a. m. - …` y `12/15/26, 10:31 AM - …`).
//! - iPhone: `[15/12/26, 10:31:59] Juan: hola` (también con `a. m.`/`AM`), a veces con una marca invisible
//!   (U+200E) delante.
//! - Fechas día/mes o mes/día (se decide mirando todo el archivo), años de 2 o 4 cifras, 12 o 24 horas, con los
//!   espacios raros que pone WhatsApp (U+202F, U+00A0).
//! - Mensajes del sistema (cifrado, «creó el grupo», «añadió a»…), que no se guardan; «Se eliminó este mensaje»,
//!   que tampoco; «<Se editó este mensaje.>», que se quita del texto; archivos omitidos («<Multimedia omitido>»,
//!   «imagen omitida», «<Media omitted>»…) y adjuntos («IMG-….jpg (archivo adjunto)», «<adjunto: …>»,
//!   «<attached: …>»).

use std::sync::LazyLock;

use chrono::{NaiveDate, NaiveDateTime};
use regex::Regex;

/// De qué celular salió la exportación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Plataforma {
    Android,
    Iphone,
}

/// Cómo vienen las fechas: `15/12/26` (día/mes) o `12/15/26` (mes/día).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orden {
    DiaMes,
    MesDia,
}

/// Un mensaje leído del archivo, con la hora del celular (sin zona: la exportación no la trae).
#[derive(Debug, Clone, PartialEq)]
pub struct Escrito {
    pub fecha: NaiveDateTime,
    /// El iPhone pone los segundos; Android no.
    pub con_segundos: bool,
    /// Como el usuario tiene guardado el contacto (o su número, si no lo tiene guardado).
    pub autor: String,
    /// Sin las marcas de adjunto ni de editado; puede tener varias líneas.
    pub texto: String,
    /// texto, image, video, audio, document, sticker o «medio» (un archivo omitido sin decir de qué tipo).
    pub tipo: &'static str,
    /// El nombre del archivo dentro del .zip, si la exportación lo trae.
    pub archivo: Option<String>,
    pub editado: bool,
}

/// Todo lo leído de un archivo.
#[derive(Debug, Clone, PartialEq)]
pub struct Lectura {
    pub plataforma: Plataforma,
    pub orden: Orden,
    /// Ninguna fecha deja claro si es día/mes o mes/día (todas con día de 12 o menos): la pantalla pregunta.
    pub orden_dudoso: bool,
    pub mensajes: Vec<Escrito>,
    /// Avisos del sistema (cifrado, entradas y salidas del grupo…): no se guardan.
    pub sistema: usize,
    /// «Se eliminó este mensaje»: no se guardan (no queda nada que guardar).
    pub eliminados: usize,
}

// Las marcas que pone WhatsApp (en minúsculas, sin puntos finales).
const OMITIDOS_ANDROID: &[&str] = &[
    "<multimedia omitido>",
    "<media omitted>",
    "<medios omitidos>",
    "<archivo omitido>",
];
const OMITIDOS_IPHONE: &[(&str, &str)] = &[
    ("imagen omitida", "image"),
    ("image omitted", "image"),
    ("foto omitida", "image"),
    ("video omitido", "video"),
    ("video omitted", "video"),
    ("gif omitido", "video"),
    ("gif omitted", "video"),
    ("audio omitido", "audio"),
    ("audio omitted", "audio"),
    ("sticker omitido", "sticker"),
    ("sticker omitted", "sticker"),
    ("documento omitido", "document"),
    ("document omitted", "document"),
    ("tarjeta de contacto omitida", "document"),
    ("contact card omitted", "document"),
];
const ELIMINADOS: &[&str] = &[
    "se eliminó este mensaje",
    "eliminaste este mensaje",
    "este mensaje fue eliminado",
    "this message was deleted",
    "you deleted this message",
];
const EDITADOS: &[&str] = &[
    "<se editó este mensaje>",
    "<se editó este mensaje.>",
    "<este mensaje fue editado>",
    "<this message was edited>",
];
const ADJUNTO_ANDROID: &[&str] = &[" (archivo adjunto)", " (file attached)"];
const ADJUNTO_IPHONE: &[&str] = &["<adjunto: ", "<attached: "];

static ANDROID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(\d{1,2})[/.\-](\d{1,2})[/.\-](\d{2,4}),? +(\d{1,2})[:.](\d{2})(?:[:.](\d{2}))? ?([aApP]\.? ?[mM]\.?)? +- (.*)$",
    )
    .unwrap()
});
static IPHONE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\[(\d{1,2})[/.\-](\d{1,2})[/.\-](\d{2,4}),? +(\d{1,2})[:.](\d{2})(?:[:.](\d{2}))? ?([aApP]\.? ?[mM]\.?)?\] ?(.*)$",
    )
    .unwrap()
});

/// Las marcas invisibles que WhatsApp mete en el texto (dirección y aislamiento de nombres). No se tocan las
/// que unen emojis (U+200D).
fn marca_invisible(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

/// El texto sin las marcas invisibles y con los espacios raros como espacios normales.
pub fn limpiar(t: &str) -> String {
    t.chars()
        .filter(|c| !marca_invisible(*c))
        .map(|c| {
            if matches!(c, '\u{202F}' | '\u{00A0}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// Un renglón que empieza un mensaje, antes de saber si la fecha es día/mes o mes/día.
struct Cabecera {
    a: u32,
    b: u32,
    anio: i32,
    hora: u32,
    minuto: u32,
    segundo: Option<u32>,
    /// `Some(true)`: p. m.; `Some(false)`: a. m.; `None`: 24 horas.
    tarde: Option<bool>,
    /// «AM»/«PM» en mayúscula y sin puntos, como en el inglés de Estados Unidos (no «a. m.» ni «pm»).
    ingles: bool,
    resto: String,
}

fn cabecera(linea: &str) -> Option<(Plataforma, Cabecera)> {
    // Sin la marca invisible del comienzo y con espacios normales; las marcas de adentro se dejan (en el iPhone
    // dicen qué no lo escribió nadie).
    let l: String = linea
        .trim_start_matches(marca_invisible)
        .chars()
        .map(|c| {
            if matches!(c, '\u{202F}' | '\u{00A0}') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let (plataforma, c) = if let Some(c) = ANDROID.captures(&l) {
        (Plataforma::Android, c)
    } else {
        (Plataforma::Iphone, IPHONE.captures(&l)?)
    };
    let n = |i: usize| c.get(i).and_then(|x| x.as_str().parse::<u32>().ok());
    let anio = n(3)? as i32;
    let tarde = c.get(7).map(|x| {
        x.as_str()
            .trim_start()
            .chars()
            .next()
            .is_some_and(|p| p.eq_ignore_ascii_case(&'p'))
    });
    Some((
        plataforma,
        Cabecera {
            a: n(1)?,
            b: n(2)?,
            anio: if anio < 100 { 2000 + anio } else { anio },
            hora: n(4)?,
            minuto: n(5)?,
            segundo: n(6),
            tarde,
            ingles: c.get(7).is_some_and(|x| {
                let s = x.as_str();
                !s.contains('.') && s.contains('M')
            }),
            resto: c.get(8).map_or("", |x| x.as_str()).to_string(),
        },
    ))
}

fn fecha(c: &Cabecera, orden: Orden) -> Option<NaiveDateTime> {
    let (dia, mes) = match orden {
        Orden::DiaMes => (c.a, c.b),
        Orden::MesDia => (c.b, c.a),
    };
    let hora = match c.tarde {
        None => c.hora,
        Some(_) if c.hora == 0 || c.hora > 12 => return None,
        Some(false) => c.hora % 12,
        Some(true) => c.hora % 12 + 12,
    };
    NaiveDate::from_ymd_opt(c.anio, mes, dia)?.and_hms_opt(hora, c.minuto, c.segundo.unwrap_or(0))
}

/// Cuántas veces la fecha va hacia atrás leyendo en ese orden (un chat va siempre hacia adelante).
fn retrocesos(cabeceras: &[Cabecera], orden: Orden) -> usize {
    let fechas: Vec<NaiveDateTime> = cabeceras.iter().filter_map(|c| fecha(c, orden)).collect();
    fechas.windows(2).filter(|w| w[1] < w[0]).count()
        + cabeceras.len().saturating_sub(fechas.len()) * 1000
}

/// Lee el texto de una exportación. `orden`: si el usuario ya dijo cómo vienen las fechas.
pub fn leer(texto: &str, orden: Option<Orden>) -> Result<Lectura, String> {
    let mut plataforma = None;
    let mut cabeceras: Vec<Cabecera> = Vec::new();
    for linea in texto.trim_start_matches('\u{FEFF}').lines() {
        match cabecera(linea) {
            Some((p, c)) => {
                plataforma.get_or_insert(p);
                cabeceras.push(c);
            }
            // Lo que va antes del primer mensaje no es de nadie; lo demás es la línea siguiente de un mensaje.
            None => {
                if let Some(ultima) = cabeceras.last_mut() {
                    ultima.resto.push('\n');
                    ultima.resto.push_str(linea);
                }
            }
        }
    }
    let Some(plataforma) = plataforma else {
        return Err("ese archivo no parece un chat exportado de WhatsApp (no tiene renglones con fecha y hora)".into());
    };

    let dm = cabeceras.iter().any(|c| c.a > 12);
    let md = cabeceras.iter().any(|c| c.b > 12);
    let (orden, orden_dudoso) = match (orden, dm, md) {
        (Some(o), ..) => (o, false),
        (None, true, false) => (Orden::DiaMes, false),
        (None, false, true) => (Orden::MesDia, false),
        _ => {
            let (r_dm, r_md) = (
                retrocesos(&cabeceras, Orden::DiaMes),
                retrocesos(&cabeceras, Orden::MesDia),
            );
            if r_dm != r_md {
                (
                    if r_dm < r_md {
                        Orden::DiaMes
                    } else {
                        Orden::MesDia
                    },
                    false,
                )
            } else {
                // Sin pistas: con la hora en «AM/PM» (inglés de Estados Unidos) suele ser mes/día; si no, día/mes
                // (Colombia). Solo se mira la hora de cada renglón, nunca lo escrito («el PMT», «AMPARO»).
                let ingles = cabeceras.iter().any(|c| c.ingles);
                (if ingles { Orden::MesDia } else { Orden::DiaMes }, true)
            }
        }
    };

    let mut lectura = Lectura {
        plataforma,
        orden,
        orden_dudoso,
        mensajes: Vec::new(),
        sistema: 0,
        eliminados: 0,
    };
    for c in &cabeceras {
        let Some(f) = fecha(c, orden) else {
            lectura.sistema += 1;
            continue;
        };
        match mensaje(plataforma, &c.resto) {
            Clase::Sistema => lectura.sistema += 1,
            Clase::Eliminado => lectura.eliminados += 1,
            Clase::Mensaje(mut m) => {
                m.fecha = f;
                m.con_segundos = c.segundo.is_some();
                lectura.mensajes.push(m);
            }
        }
    }
    Ok(lectura)
}

enum Clase {
    Sistema,
    Eliminado,
    Mensaje(Escrito),
}

/// Lo que va después de la fecha: «Autor: texto» o un aviso del sistema.
fn mensaje(plataforma: Plataforma, resto: &str) -> Clase {
    let primera = resto.lines().next().unwrap_or("");
    let Some(p) = primera.find(": ") else {
        return Clase::Sistema;
    };
    let autor = autor(&primera[..p]);
    // Un aviso del sistema con dos puntos adentro («cambió el asunto a "Obra: fase 2"»): lo que queda antes de
    // los dos puntos tiene comillas sin cerrar. Un contacto con apodo entre comillas («Pedro "Plomero"») las cierra.
    let abierto = autor.matches('"').count() % 2 == 1
        || autor.matches('“').count() != autor.matches('”').count()
        || autor.matches('«').count() != autor.matches('»').count();
    if autor.is_empty() || autor.chars().count() > 80 || abierto {
        return Clase::Sistema;
    }
    let cuerpo = &resto[p + 2..];
    // En el iPhone, lo que no escribió nadie empieza con la marca invisible (adjuntos y omitidos también).
    let marcado = cuerpo.starts_with('\u{200E}');
    let cuerpo = limpiar(cuerpo);
    let comparable = cuerpo.trim().trim_end_matches('.').to_lowercase();
    if ELIMINADOS.contains(&comparable.as_str()) {
        return Clase::Eliminado;
    }
    let mut m = Escrito {
        fecha: NaiveDateTime::default(),
        con_segundos: false,
        autor,
        texto: String::new(),
        tipo: "texto",
        archivo: None,
        editado: false,
    };
    let mut texto = cuerpo.trim_end().to_string();
    // «<Se editó este mensaje.>» al final.
    let bajo = texto.to_lowercase();
    if let Some(marca) = EDITADOS.iter().find(|e| bajo.ends_with(*e)) {
        texto.truncate(texto.len() - marca.len());
        texto = texto.trim_end().to_string();
        m.editado = true;
    }
    let (primera, siguientes) = match texto.split_once('\n') {
        Some((a, b)) => (a.trim().to_string(), b.to_string()),
        None => (texto.trim().to_string(), String::new()),
    };
    let primera_baja = primera.to_lowercase();
    if OMITIDOS_ANDROID.contains(&primera_baja.as_str()) {
        m.tipo = "medio";
        m.texto = siguientes.trim().to_string();
    } else if let Some((_, tipo)) = OMITIDOS_IPHONE
        .iter()
        // La marca sola, o (en el iPhone) al final de lo que empieza con la marca invisible: «Favor enviar el
        // documento omitido» lo escribió alguien.
        .find(|(marca, _)| {
            primera_baja == *marca
                || (marcado && plataforma == Plataforma::Iphone && primera_baja.ends_with(marca))
        })
    {
        m.tipo = tipo;
        m.texto = siguientes.trim().to_string();
    } else if let Some(nombre) = ADJUNTO_IPHONE.iter().find_map(|a| {
        primera_baja
            .starts_with(a)
            .then(|| primera[a.len()..].trim_end_matches('>').trim().to_string())
    }) {
        m.tipo = tipo_de(&nombre);
        m.archivo = Some(nombre);
        m.texto = siguientes.trim().to_string();
    } else if let Some(nombre) = ADJUNTO_ANDROID.iter().find_map(|a| {
        primera_baja
            .ends_with(a)
            .then(|| primera[..primera.len() - a.len()].trim().to_string())
    }) {
        m.tipo = tipo_de(&nombre);
        m.archivo = Some(nombre);
        m.texto = siguientes.trim().to_string();
    } else if marcado && plataforma == Plataforma::Iphone && !es_ubicacion(&primera_baja) {
        return Clase::Sistema;
    } else {
        m.texto = texto;
    }
    Clase::Mensaje(m)
}

fn es_ubicacion(t: &str) -> bool {
    [
        "ubicación:",
        "location:",
        "ubicación en tiempo real",
        "live location",
    ]
    .iter()
    .any(|u| t.starts_with(u))
}

/// El autor tal como sale: sin marcas, sin la «~» de los que no están en los contactos.
fn autor(t: &str) -> String {
    limpiar(t).trim().trim_start_matches('~').trim().to_string()
}

/// Qué es un archivo por su nombre (los de WhatsApp dicen IMG, VID, PTT, STK… o PHOTO, VIDEO, AUDIO, STICKER).
pub fn tipo_de(nombre: &str) -> &'static str {
    let n = nombre.to_uppercase();
    let ext = n.rsplit_once('.').map_or("", |(_, e)| e);
    if n.starts_with("STK-") || n.contains("-STICKER-") {
        "sticker"
    } else if n.starts_with("PTT-") || n.starts_with("AUD-") || n.contains("-AUDIO-") {
        "audio"
    } else if n.starts_with("VID-") || n.contains("-VIDEO-") || n.contains("-GIF-") {
        "video"
    } else if n.starts_with("IMG-") || n.contains("-PHOTO-") {
        "image"
    } else {
        match ext {
            "JPG" | "JPEG" | "PNG" | "GIF" | "HEIC" | "BMP" => "image",
            "WEBP" => "sticker",
            "MP4" | "MOV" | "3GP" | "MKV" => "video",
            "OPUS" | "OGG" | "M4A" | "MP3" | "AAC" | "AMR" | "WAV" => "audio",
            _ => "document",
        }
    }
}

/// El número de teléfono (solo cifras) si el autor es un número no guardado («+57 300 0000001»).
pub fn telefono(autor: &str) -> Option<String> {
    let cifras: String = autor.chars().filter(char::is_ascii_digit).collect();
    let solo_numero = autor
        .chars()
        .all(|c| c.is_ascii_digit() || " +-().".contains(c));
    (solo_numero && (7..=15).contains(&cifras.len())).then_some(cifras)
}

/// El nombre del chat según el nombre del archivo: «Chat de WhatsApp con Juan.txt», «WhatsApp Chat with Juan.zip»,
/// «WhatsApp Chat - Juan.zip» (sin el « (1)» que pone Windows a las copias).
pub fn nombre_de_archivo(archivo: &str) -> Option<String> {
    let base = archivo
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(archivo)
        .trim_end_matches(|c: char| c != '.')
        .trim_end_matches('.');
    let base = base
        .strip_suffix(')')
        .and_then(|b| b.rsplit_once(" ("))
        .filter(|(_, n)| n.chars().all(|c| c.is_ascii_digit()))
        .map_or(base, |(b, _)| b);
    let bajo = base.to_lowercase();
    for prefijo in [
        "chat de whatsapp con ",
        "whatsapp chat with ",
        "chat de whatsapp - ",
        "whatsapp chat - ",
    ] {
        if bajo.starts_with(prefijo) {
            let nombre = limpiar(&base[prefijo.len()..]).trim().to_string();
            return (!nombre.is_empty()).then_some(nombre);
        }
    }
    None
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn f(t: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(t, "%Y-%m-%d %H:%M:%S").unwrap()
    }

    #[test]
    fn android_en_espanol_con_varias_lineas_y_sistema() {
        let t = "\u{FEFF}15/12/26, 09:05 - Los mensajes y las llamadas están cifrados de extremo a extremo.\n\
                 15/12/26, 09:06 - Residente creó el grupo \"Obra: fase 2\"\n\
                 15/12/26, 09:07 - Residente: Buenos días\r\n\
                 segunda línea\r\n\
                 \r\n\
                 cuarta\n\
                 15/12/26, 21:40 - +57 300 0000001: <Multimedia omitido>\n\
                 15/12/26, 21:41 - Residente: Se eliminó este mensaje\n\
                 16/12/26, 07:00 - Residente: Corregido <Se editó este mensaje.>\n\
                 16/12/26, 07:01 - Pedro \"Plomero\": ya llegó el cemento\n\
                 16/12/26, 07:02 - Ferretería «El Tornillo»: Favor enviar el documento omitido\n\
                 16/12/26, 07:03 - Residente cambió el asunto de \"Obra 1\" a \"Obra: fase 2\"\n";
        let l = leer(t, None).unwrap();
        assert_eq!(l.plataforma, Plataforma::Android);
        assert_eq!((l.orden, l.orden_dudoso), (Orden::DiaMes, false));
        assert_eq!((l.sistema, l.eliminados), (3, 1));
        assert_eq!(l.mensajes.len(), 5);
        // Un apodo entre comillas no vuelve aviso del sistema lo que escribió esa persona.
        assert_eq!(
            (l.mensajes[3].autor.as_str(), l.mensajes[3].texto.as_str()),
            ("Pedro \"Plomero\"", "ya llegó el cemento")
        );
        // Lo escrito que termina como una marca del iPhone sigue siendo texto.
        assert_eq!(
            (l.mensajes[4].autor.as_str(), l.mensajes[4].tipo),
            ("Ferretería «El Tornillo»", "texto")
        );
        assert_eq!(l.mensajes[4].texto, "Favor enviar el documento omitido");
        assert_eq!(l.mensajes[0].texto, "Buenos días\nsegunda línea\n\ncuarta");
        assert_eq!(l.mensajes[0].fecha, f("2026-12-15 09:07:00"));
        assert_eq!(l.mensajes[1].tipo, "medio");
        assert_eq!(
            telefono(&l.mensajes[1].autor).as_deref(),
            Some("573000000001")
        );
        assert_eq!(
            (l.mensajes[2].texto.as_str(), l.mensajes[2].editado),
            ("Corregido", true)
        );
    }

    #[test]
    fn android_12_horas_con_espacios_raros_y_adjuntos() {
        let t = "15/12/2026, 10:31\u{202F}a.\u{202F}m. - Inspector: IMG-20261215-WA0003.jpg (archivo adjunto)\n\
                 Foto del vaciado\n\
                 15/12/2026, 12:05\u{202F}p.\u{202F}m. - Inspector: Acta 7.pdf (archivo adjunto)\n\
                 15/12/2026, 12:00\u{202F}a.\u{202F}m. - Inspector: medianoche\n";
        let l = leer(t, None).unwrap();
        assert_eq!(l.mensajes.len(), 3);
        let m = &l.mensajes[0];
        assert_eq!(m.fecha, f("2026-12-15 10:31:00"));
        assert_eq!(
            (m.tipo, m.archivo.as_deref()),
            ("image", Some("IMG-20261215-WA0003.jpg"))
        );
        assert_eq!(m.texto, "Foto del vaciado");
        assert_eq!(l.mensajes[1].fecha, f("2026-12-15 12:05:00"));
        assert_eq!(l.mensajes[1].tipo, "document");
        assert_eq!(l.mensajes[2].fecha, f("2026-12-15 00:00:00"));
    }

    #[test]
    fn android_en_ingles_mes_dia() {
        let t = "12/15/26, 10:31\u{202F}AM - John Doe: <Media omitted>\n\
                 12/15/26, 1:02\u{202F}PM - John Doe: PTT-20261215-WA0001.opus (file attached)\n\
                 12/15/26, 1:03\u{202F}PM - John Doe: This message was deleted\n\
                 12/15/26, 1:04\u{202F}PM - John Doe: Fixed <This message was edited>\n";
        let l = leer(t, None).unwrap();
        assert_eq!((l.orden, l.orden_dudoso), (Orden::MesDia, false));
        assert_eq!(l.mensajes.len(), 3);
        assert_eq!(l.mensajes[1].fecha, f("2026-12-15 13:02:00"));
        assert_eq!(l.mensajes[1].tipo, "audio");
        assert_eq!(l.eliminados, 1);
        assert!(l.mensajes[2].editado);
    }

    #[test]
    fn iphone_en_espanol_y_en_ingles() {
        let t = "[15/12/26, 10:31:59] Obra C001: \u{200E}Los mensajes y las llamadas están cifrados de extremo a extremo.\n\
                 \u{200E}[15/12/26, 10:32:01] Residente: \u{200E}<adjunto: 00000012-PHOTO-2026-12-15-10-32-01.jpg>\n\
                 [15/12/26, 10:33:00] ~\u{202F}Maestro: \u{200E}imagen omitida\n\
                 [15/12/26, 10:34:00] Residente: \u{200E}Acta.pdf • \u{200E}3 páginas \u{200E}documento omitido\n\
                 [15/12/26, 10:35:00] Residente: \u{200E}Ubicación: https://maps.example/?q=1,2\n\
                 [15/12/26, 10:36:00] Residente: \u{200E}Se eliminó este mensaje.\n\
                 [15/12/26, 10:37:00] Residente: Listo \u{200E}<Se editó este mensaje.>\n\
                 [15/12/26, 10:38:00] Inspector: Falta la foto omitida\n";
        let l = leer(t, None).unwrap();
        assert_eq!(l.plataforma, Plataforma::Iphone);
        assert_eq!((l.sistema, l.eliminados), (1, 1));
        let m = &l.mensajes;
        assert_eq!(m.len(), 6);
        assert_eq!(
            (m[5].tipo, m[5].texto.as_str()),
            ("texto", "Falta la foto omitida")
        );
        assert_eq!(m[0].fecha, f("2026-12-15 10:32:01"));
        assert!(m[0].con_segundos);
        assert_eq!(
            m[0].archivo.as_deref(),
            Some("00000012-PHOTO-2026-12-15-10-32-01.jpg")
        );
        assert_eq!(m[0].tipo, "image");
        assert_eq!((m[1].autor.as_str(), m[1].tipo), ("Maestro", "image"));
        assert_eq!(m[2].tipo, "document");
        assert!(m[3].texto.starts_with("Ubicación:"));
        assert_eq!((m[4].texto.as_str(), m[4].editado), ("Listo", true));

        let t = "[12/15/26, 10:31:59\u{202F}AM] John: \u{200E}<attached: 00000013-VIDEO-2026-12-15-10-31-59.mp4>\n\
                 [12/15/26, 10:32:00\u{202F}PM] John: \u{200E}sticker omitted\n";
        let l = leer(t, None).unwrap();
        assert_eq!(l.orden, Orden::MesDia);
        assert_eq!(l.mensajes[0].tipo, "video");
        assert_eq!(l.mensajes[1].fecha, f("2026-12-15 22:32:00"));
        assert_eq!(l.mensajes[1].tipo, "sticker");
    }

    #[test]
    fn el_orden_de_las_fechas_sin_dias_mayores_a_12() {
        // En día/mes: 5 ene, 6 ene, 1 feb (avanza); en mes/día: 1 may, 1 jun, 2 ene (retrocede).
        let t = "05/01/26, 10:00 - A: uno\n06/01/26, 10:00 - A: dos\n01/02/26, 10:00 - A: tres\n";
        let l = leer(t, None).unwrap();
        assert_eq!((l.orden, l.orden_dudoso), (Orden::DiaMes, false));
        // Sin ninguna pista: día/mes y la pantalla pregunta.
        let t = "05/05/26, 10:00 - A: uno\n";
        let l = leer(t, None).unwrap();
        assert_eq!((l.orden, l.orden_dudoso), (Orden::DiaMes, true));
        // «PMT» o «AMPARO» en lo escrito no vuelven inglés un chat con «p. m.».
        let t = "03/12/26, 7:10\u{202F}p.\u{202F}m. - AMPARO: Mañana se revisa el PMT\n\
                 10/12/26, 8:00\u{202F}a.\u{202F}m. - Residente: A las 3 PM\n";
        let l = leer(t, None).unwrap();
        assert_eq!((l.orden, l.orden_dudoso), (Orden::DiaMes, true));
        // Con la hora en «PM» sí.
        let t = "03/12/26, 7:10\u{202F}PM - Amparo: hola\n";
        assert_eq!(leer(t, None).unwrap().orden, Orden::MesDia);
        let t = "05/05/26, 10:00 - A: uno\n";
        // El usuario dijo mes/día.
        let l = leer(t, Some(Orden::MesDia)).unwrap();
        assert!(!l.orden_dudoso);
    }

    #[test]
    fn un_archivo_que_no_es_un_chat() {
        assert!(leer("hola\nesto no es un chat\n", None).is_err());
        assert!(leer("", None).is_err());
    }

    #[test]
    fn nombres_de_archivo_y_tipos() {
        assert_eq!(
            nombre_de_archivo("Chat de WhatsApp con Obra C001.txt").as_deref(),
            Some("Obra C001")
        );
        assert_eq!(
            nombre_de_archivo("C:\\x\\WhatsApp Chat with John Doe (1).zip").as_deref(),
            Some("John Doe")
        );
        assert_eq!(
            nombre_de_archivo("WhatsApp Chat - Residente.zip").as_deref(),
            Some("Residente")
        );
        assert_eq!(nombre_de_archivo("_chat.txt"), None);
        assert_eq!(tipo_de("STK-20261215-WA0001.webp"), "sticker");
        assert_eq!(tipo_de("00000014-AUDIO-2026-12-15.opus"), "audio");
        assert_eq!(tipo_de("Presupuesto.xlsx"), "document");
        assert_eq!(telefono("Juan"), None);
        assert_eq!(
            telefono("+1 (555) 000-0001").as_deref(),
            Some("15550000001")
        );
    }
}
