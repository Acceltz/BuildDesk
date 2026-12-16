//! PowerPoint: cada diapositiva con su texto (títulos, párrafos, tablas) y sus imágenes, una debajo de otra. No
//! busca el diseño exacto. De los .ppt viejos, solo el texto.

use std::io::Read;

use super::xml::{self, Ev, esc};
use super::{
    Diapositiva, Documento, FALTA_IMAGEN, MAX_HTML, MAX_PARTE, MAX_PROFUNDIDAD, Paquete, danado,
};

/// Lo más de diapositivas que se muestran.
const MAX_DIAPOSITIVAS: usize = 300;

pub fn pptx(bytes: &[u8]) -> Result<Documento, String> {
    let mut p = Paquete::abrir(bytes)?;
    let Some(pres) = p.texto("ppt/presentation.xml")? else {
        return Err(danado("sin ppt/presentation.xml"));
    };
    let rels = p.relaciones("ppt/presentation.xml");
    let mut orden = Vec::new();
    let _ = xml::recorrer(&pres, |ev| {
        if let Ev::Abre(e) = ev
            && e.nombre == "sldId"
            && let Some(parte) = e.attr_r("id").and_then(|id| rels.get(&id))
        {
            orden.push(parte.clone());
        }
        true
    });
    let mut diapositivas = Vec::new();
    let mut largo = 0;
    let mut recortado = orden.len() > MAX_DIAPOSITIVAS;
    for parte in orden.iter().take(MAX_DIAPOSITIVAS) {
        if largo > MAX_HTML {
            recortado = true;
            break;
        }
        let d = match p.texto(parte) {
            Ok(Some(x)) => diapositiva(&mut p, parte, &x),
            _ => Diapositiva {
                html: "<div class=\"doc-aviso\">Esta diapositiva no se pudo leer.</div>".into(),
                imagenes: vec![],
            },
        };
        largo += d.html.len();
        diapositivas.push(d);
    }
    Ok(Documento::Diapositivas {
        diapositivas,
        recortado: recortado || p.sin_cupo,
    })
}

fn diapositiva(p: &mut Paquete<'_>, parte: &str, x: &str) -> Diapositiva {
    let rels = p.relaciones(parte);
    // Pila de HTML: la diapositiva, y dentro las tablas, filas y celdas. `largo`: lo que suma todo lo puesto (sin
    // recorrer la pila a cada paso).
    let mut pila = vec![String::new()];
    let mut largo = 0usize;
    let mut cortada = false;
    let mut parrafo = String::new();
    let mut imagenes = Vec::new();
    let (mut saltar, mut titulo, mut en_t, mut negrita) = (0usize, false, false, false);
    let leido = xml::recorrer(x, |ev| {
        if saltar > 0 {
            match ev {
                Ev::Abre(_) => saltar += 1,
                Ev::Cierra(_) => saltar -= 1,
                Ev::Texto(_) => {}
            }
            return true;
        }
        match ev {
            Ev::Abre(e) => match e.nombre {
                "Fallback" => saltar = 1,
                "sp" | "graphicFrame" | "cxnSp" => titulo = false,
                "ph" => {
                    titulo = matches!(e.attr("type").as_deref(), Some("title" | "ctrTitle"));
                }
                "p" => parrafo.clear(),
                "r" => negrita = false,
                "rPr" => negrita = matches!(e.attr("b").as_deref(), Some("1" | "true")),
                "t" => en_t = true,
                "br" => parrafo.push_str("<br>"),
                // Tablas dentro de tablas sin fin (un archivo armado para trabar): hasta aquí se lee.
                "tbl" | "tr" | "tc" if pila.len() >= MAX_PROFUNDIDAD => {
                    cortada = true;
                    return false;
                }
                "tbl" | "tr" | "tc" => pila.push(String::new()),
                "blip" => {
                    if let Some(parte) = e.attr_r("embed").and_then(|id| rels.get(&id)) {
                        match p.imagen_src(parte) {
                            Some(src) => imagenes.push(src),
                            // Que se note que ahí iba una foto.
                            None => {
                                largo += FALTA_IMAGEN.len();
                                if let Some(arriba) = pila.last_mut() {
                                    arriba.push_str(FALTA_IMAGEN);
                                }
                            }
                        }
                    }
                }
                // Un diagrama (SmartArt): su texto está en otra parte del paquete.
                "relIds" => {
                    let (html, corto) = p.diagrama(
                        e.attr_r("dm").and_then(|id| rels.get(&id)),
                        MAX_HTML.saturating_sub(largo + parrafo.len()),
                    );
                    largo += html.len();
                    if let Some(arriba) = pila.last_mut() {
                        arriba.push_str(&html);
                    }
                    if corto {
                        cortada = true;
                        return false;
                    }
                }
                _ => {}
            },
            Ev::Texto(t) if en_t => {
                if negrita && !titulo {
                    parrafo.push_str(&format!("<b>{}</b>", esc(t)));
                } else {
                    parrafo.push_str(&esc(t));
                }
            }
            Ev::Texto(_) => {}
            Ev::Cierra(nombre) => match nombre {
                "t" => en_t = false,
                "p" if !parrafo.is_empty() => {
                    let html = if titulo {
                        format!("<h3 class=\"doc-t\">{parrafo}</h3>")
                    } else {
                        format!("<div class=\"doc-p\">{parrafo}</div>")
                    };
                    largo += html.len();
                    if let Some(arriba) = pila.last_mut() {
                        arriba.push_str(&html);
                    }
                    parrafo.clear();
                }
                "tbl" | "tr" | "tc" if pila.len() > 1 => {
                    let dentro = pila.pop().unwrap_or_default();
                    let html = match nombre {
                        "tbl" => format!("<table class=\"doc-tabla\">{dentro}</table>"),
                        "tr" => format!("<tr>{dentro}</tr>"),
                        _ => format!("<td>{dentro}</td>"),
                    };
                    // Lo de adentro ya se contó: solo suman las etiquetas.
                    largo += html.len() - dentro.len();
                    if let Some(arriba) = pila.last_mut() {
                        arriba.push_str(&html);
                    }
                }
                _ => {}
            },
        }
        cortada = largo + parrafo.len() >= MAX_HTML;
        !cortada
    });
    let mut html = pila.concat();
    if cortada {
        html.push_str(
            "<div class=\"doc-aviso\">Esta diapositiva sigue: ábrala con Windows para verla completa.</div>",
        );
    }
    if leido.is_err() {
        html.push_str("<div class=\"doc-aviso\">Esta diapositiva está dañada: se muestra lo que se pudo leer.</div>");
    }
    Diapositiva { html, imagenes }
}

// ---------------------------------------------------------------- .ppt (PowerPoint 97-2003)

const SLIDE_LIST_WITH_TEXT: u16 = 0x0FF0;
const SLIDE_PERSIST_ATOM: u16 = 0x03F3;
const TEXT_CHARS_ATOM: u16 = 0x0FA0;
const TEXT_BYTES_ATOM: u16 = 0x0FA8;

/// El texto de cada diapositiva de un .ppt viejo: está en la lista de diapositivas del documento (`SlideListWithText`,
/// instancia 0), un `SlidePersistAtom` por diapositiva seguido de sus textos.
pub fn ppt(bytes: &[u8]) -> Result<Documento, String> {
    let mut c = cfb::CompoundFile::open(std::io::Cursor::new(bytes)).map_err(danado)?;
    let mut s = Vec::new();
    c.open_stream("PowerPoint Document")
        .map_err(danado)?
        .take(MAX_PARTE)
        .read_to_end(&mut s)
        .map_err(danado)?;
    let mut textos: Vec<Vec<String>> = Vec::new();
    let mut vueltas = 0u32;
    // Fin de cada contenedor abierto y si es la lista de diapositivas.
    let mut abiertos: Vec<(usize, bool)> = Vec::new();
    // Cuántos de los abiertos son la lista (para no recorrer la pila a cada registro).
    let mut listas = 0usize;
    let mut i = 0;
    while i + 8 <= s.len() {
        vueltas = vueltas.wrapping_add(1);
        if vueltas.is_multiple_of(4096) && super::vencido() {
            break;
        }
        while let Some(&(fin, lista)) = abiertos.last()
            && i >= fin
        {
            abiertos.pop();
            listas -= usize::from(lista);
        }
        let ver_inst = u16::from_le_bytes([s[i], s[i + 1]]);
        let tipo = u16::from_le_bytes([s[i + 2], s[i + 3]]);
        let largo = u32::from_le_bytes([s[i + 4], s[i + 5], s[i + 6], s[i + 7]]) as usize;
        let cuerpo = i + 8;
        let fin = cuerpo.saturating_add(largo).min(s.len());
        let en_lista = listas > 0;
        if ver_inst & 0x0F == 0x0F {
            let lista = tipo == SLIDE_LIST_WITH_TEXT && ver_inst >> 4 == 0;
            listas += usize::from(lista);
            abiertos.push((fin, lista));
            i = cuerpo;
            continue;
        }
        if en_lista {
            match tipo {
                SLIDE_PERSIST_ATOM => textos.push(Vec::new()),
                TEXT_CHARS_ATOM | TEXT_BYTES_ATOM => {
                    let b = &s[cuerpo..fin];
                    let t = if tipo == TEXT_CHARS_ATOM {
                        let u: Vec<u16> = b
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|p| u16::from_le_bytes(*p))
                            .collect();
                        String::from_utf16_lossy(&u)
                    } else {
                        b.iter()
                            .map(|&b| crate::datos::visor::windows_1252(b))
                            .collect()
                    };
                    if let Some(d) = textos.last_mut() {
                        d.push(t);
                    }
                }
                _ => {}
            }
        }
        i = fin;
    }
    if textos.is_empty() {
        return Err(danado("sin texto de diapositivas"));
    }
    let recortado = textos.len() > MAX_DIAPOSITIVAS;
    let diapositivas = textos
        .into_iter()
        .take(MAX_DIAPOSITIVAS)
        .enumerate()
        .map(|(n, partes)| {
            let mut html = String::new();
            if n == 0 {
                html.push_str(
                    "<div class=\"doc-aviso\">Presentación antigua (.ppt): se muestra solo el texto de títulos y \
                     cuerpo, sin imágenes ni cuadros de texto sueltos.</div>",
                );
            }
            for (k, t) in partes.iter().enumerate() {
                for linea in t
                    .split(['\r', '\n', '\u{0b}'])
                    .filter(|l| !l.trim().is_empty())
                {
                    if k == 0 {
                        html.push_str(&format!("<h3 class=\"doc-t\">{}</h3>", esc(linea)));
                    } else {
                        html.push_str(&format!("<div class=\"doc-p\">{}</div>", esc(linea)));
                    }
                }
            }
            Diapositiva {
                html,
                imagenes: vec![],
            }
        })
        .collect();
    Ok(Documento::Diapositivas {
        diapositivas,
        recortado,
    })
}
