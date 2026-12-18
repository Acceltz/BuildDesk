//! Recorrer el XML de los documentos de Office por dentro, sin armar el árbol entero (aguanta archivos grandes).

use std::borrow::Cow;

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

/// Un elemento que se abre: su nombre sin prefijo (`w:p` → `p`) y sus atributos.
pub struct Elem<'x> {
    pub nombre: &'x str,
    e: &'x BytesStart<'x>,
}

impl Elem<'_> {
    /// Un atributo con prefijo (`r:id`, `r:embed`), para no confundirlo con otro del mismo nombre sin prefijo
    /// (`<p:sldId id="256" r:id="rId2"/>`).
    pub fn attr_r(&self, nombre: &str) -> Option<String> {
        self.e
            .attributes()
            .flatten()
            .find(|a| a.key.as_ref().contains(':') && a.key.local_name().as_ref() == nombre)
            .map(|a| {
                a.normalized_value(XmlVersion::Implicit1_0)
                    .map(Cow::into_owned)
                    .unwrap_or_else(|_| a.value.clone().into_owned())
            })
    }

    /// Un atributo por su nombre sin prefijo (`w:val` → `val`, `r:embed` → `embed`).
    pub fn attr(&self, nombre: &str) -> Option<String> {
        self.e
            .attributes()
            .flatten()
            .find(|a| a.key.local_name().as_ref() == nombre)
            .map(|a| {
                a.normalized_value(XmlVersion::Implicit1_0)
                    .map(Cow::into_owned)
                    .unwrap_or_else(|_| a.value.clone().into_owned())
            })
    }
}

pub enum Ev<'x> {
    Abre(Elem<'x>),
    Cierra(&'x str),
    Texto(&'x str),
}

/// Pasa cada pedazo del XML a `f`; `f` devuelve `false` para parar (por ejemplo, si ya hay demasiado). Un elemento
/// vacío (`<w:br/>`) llega como `Abre` y `Cierra`. Si el XML está dañado devuelve el error, pero lo que ya pasó a `f`
/// queda (se muestra lo que se pudo leer). También para solo si a esta lectura se le acabó el tiempo
/// ([`super::vencido`]).
pub fn recorrer(xml: &str, mut f: impl FnMut(Ev<'_>) -> bool) -> Result<(), String> {
    let mut lector = Reader::from_str(xml);
    let mut vueltas = 0u32;
    loop {
        vueltas = vueltas.wrapping_add(1);
        if vueltas.is_multiple_of(4096) && super::vencido() {
            return Err("se acabó el tiempo".into());
        }
        let seguir = match lector.read_event().map_err(|e| e.to_string())? {
            Event::Start(e) => {
                let local = e.local_name();
                f(Ev::Abre(Elem {
                    nombre: local.as_ref(),
                    e: &e,
                }))
            }
            Event::Empty(e) => {
                let local = e.local_name();
                f(Ev::Abre(Elem {
                    nombre: local.as_ref(),
                    e: &e,
                })) && f(Ev::Cierra(local.as_ref()))
            }
            Event::End(e) => {
                let local = e.local_name();
                f(Ev::Cierra(local.as_ref()))
            }
            Event::Text(t) => f(Ev::Texto(&t.xml10_content())),
            Event::CData(t) => f(Ev::Texto(&t)),
            Event::GeneralRef(r) => {
                let c = match r.resolve_char_ref() {
                    Ok(Some(c)) => Some(c),
                    _ => match &*r {
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "quot" => Some('"'),
                        "apos" => Some('\''),
                        _ => None,
                    },
                };
                match c {
                    Some(c) => f(Ev::Texto(c.encode_utf8(&mut [0; 4]))),
                    None => true,
                }
            }
            Event::Eof => return Ok(()),
            _ => true,
        };
        if !seguir {
            return Ok(());
        }
    }
}

/// Texto para meter en HTML: nada del documento entra como HTML.
pub fn esc(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    for c in t.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' => s.push_str("&quot;"),
            '\'' => s.push_str("&#39;"),
            // Caracteres de control e invisibles que voltean el texto (U+202E…): fuera.
            c if c.is_control() && c != '\n' && c != '\t' => {}
            '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {}
            c => s.push(c),
        }
    }
    s
}
