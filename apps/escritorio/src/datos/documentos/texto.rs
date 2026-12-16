//! Lo que se muestra como texto: .rtf (sin formato), .eml (el correo con sus datos y la lista de adjuntos) y texto
//! plano de adentro de un .zip.

use super::xml::esc;
use super::{Documento, MAX_HTML, danado, parrafos};

/// Texto plano: UTF-8, o Windows-1252 (como lo guarda Excel en español) si no es UTF-8.
pub fn plano(bytes: &[u8]) -> Documento {
    let b = &bytes[..bytes.len().min(MAX_HTML)];
    let t = match std::str::from_utf8(b) {
        Ok(t) => t.trim_start_matches('\u{feff}').to_string(),
        Err(e) if e.error_len().is_none() => String::from_utf8_lossy(b).into_owned(),
        Err(_) => b.iter().map(|&b| super::word::cp1252(b)).collect(),
    };
    Documento::Html {
        html: format!("<pre class=\"doc-pre\">{}</pre>", esc(&t)),
        recortado: bytes.len() > MAX_HTML,
    }
}

/// Un correo guardado (.eml): de quién, para quién, asunto, fecha, el texto y los nombres de sus adjuntos.
pub fn eml(bytes: &[u8]) -> Documento {
    let l = correo::lectura::leer(bytes);
    let mut html = String::from("<table class=\"doc-correo\">");
    let de = match (&l.remitente_nombre, &l.remitente) {
        (Some(n), Some(d)) => format!("{n} <{d}>"),
        (None, Some(d)) => d.clone(),
        (Some(n), None) => n.clone(),
        (None, None) => String::new(),
    };
    for (campo, valor) in [
        ("De", de),
        ("Para", l.para.join(", ")),
        ("CC", l.cc.join(", ")),
        ("Asunto", l.asunto.clone().unwrap_or_default()),
        (
            "Fecha",
            l.fecha
                .map(|f| {
                    // Hora de Colombia (UTC menos 5).
                    (f - chrono::Duration::hours(5))
                        .format("%d/%m/%Y %H:%M")
                        .to_string()
                })
                .unwrap_or_default(),
        ),
    ] {
        if !valor.is_empty() {
            html.push_str(&format!(
                "<tr><th>{campo}</th><td>{}</td></tr>",
                esc(&valor)
            ));
        }
    }
    if !l.adjuntos.is_empty() {
        let nombres: Vec<&str> = l.adjuntos.iter().map(|a| a.nombre.as_str()).collect();
        html.push_str(&format!(
            "<tr><th>Adjuntos</th><td>{}</td></tr>",
            esc(&nombres.join(", "))
        ));
    }
    html.push_str("</table>");
    let (cuerpo, recortado) = parrafos(&l.texto);
    html.push_str(&cuerpo);
    Documento::Html { html, recortado }
}

/// Grupos de RTF que no son texto del documento (tablas de letras, colores, estilos, imágenes, datos ocultos…).
const NO_TEXTO: &[&str] = &[
    "fonttbl",
    "colortbl",
    "stylesheet",
    "info",
    "pict",
    "object",
    "header",
    "headerl",
    "headerr",
    "headerf",
    "footer",
    "footerl",
    "footerr",
    "footerf",
    "footnote",
    "listtable",
    "listoverridetable",
    "rsidtbl",
    "generator",
    "xmlnstbl",
    "themedata",
    "colorschememapping",
    "latentstyles",
    "datastore",
    "fldinst",
    "filetbl",
    "revtbl",
    "pgdsctbl",
    "bkmkstart",
    "bkmkend",
];

/// El texto de un .rtf.
pub fn rtf(bytes: &[u8]) -> Result<Documento, String> {
    if !bytes.starts_with(b"{\\rtf") {
        return Err(danado("no es RTF"));
    }
    let texto = texto_rtf(bytes);
    let (html, recortado) = parrafos(&texto);
    Ok(Documento::Html { html, recortado })
}

fn texto_rtf(b: &[u8]) -> String {
    let mut s = String::new();
    // Por grupo: si se salta, y cuántas letras de reemplazo van después de \uN.
    let mut pila: Vec<(bool, usize)> = vec![(false, 1)];
    let mut saltar_letras = 0usize;
    let mut i = 0;
    while i < b.len() && s.len() < MAX_HTML {
        let (salta, uc) = *pila.last().unwrap_or(&(false, 1));
        match b[i] {
            b'{' => {
                pila.push((salta, uc));
                i += 1;
            }
            b'}' => {
                if pila.len() > 1 {
                    pila.pop();
                }
                i += 1;
            }
            b'\\' => {
                i += 1;
                let Some(&c) = b.get(i) else { break };
                if c.is_ascii_alphabetic() {
                    let ini = i;
                    while i < b.len() && b[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let palabra = std::str::from_utf8(&b[ini..i]).unwrap_or("");
                    let ini_n = i;
                    if i < b.len() && (b[i] == b'-' || b[i].is_ascii_digit()) {
                        i += 1;
                        while i < b.len() && b[i].is_ascii_digit() {
                            i += 1;
                        }
                    }
                    let n: Option<i64> = std::str::from_utf8(&b[ini_n..i])
                        .ok()
                        .and_then(|t| t.parse().ok());
                    if i < b.len() && b[i] == b' ' {
                        i += 1;
                    }
                    if NO_TEXTO.contains(&palabra) {
                        if let Some(g) = pila.last_mut() {
                            g.0 = true;
                        }
                        continue;
                    }
                    if salta {
                        continue;
                    }
                    match palabra {
                        "par" | "line" | "row" | "page" | "sect" => s.push('\n'),
                        "tab" | "cell" => s.push('\t'),
                        "uc" => {
                            if let Some(g) = pila.last_mut() {
                                g.1 = n.unwrap_or(1).clamp(0, 10) as usize;
                            }
                        }
                        "u" => {
                            let n = n.unwrap_or(0);
                            let n = if n < 0 { n + 65_536 } else { n };
                            if let Some(c) = char::from_u32(n as u32) {
                                s.push(c);
                            }
                            saltar_letras = uc;
                        }
                        "emdash" => s.push('—'),
                        "endash" => s.push('–'),
                        "bullet" => s.push('•'),
                        "lquote" => s.push('‘'),
                        "rquote" => s.push('’'),
                        "ldblquote" => s.push('“'),
                        "rdblquote" => s.push('”'),
                        _ => {}
                    }
                } else {
                    i += 1;
                    match c {
                        b'*' => {
                            if let Some(g) = pila.last_mut() {
                                g.0 = true;
                            }
                        }
                        b'\'' => {
                            let hex = b.get(i..i + 2).and_then(|h| std::str::from_utf8(h).ok());
                            i += 2;
                            if saltar_letras > 0 {
                                saltar_letras -= 1;
                            } else if !salta
                                && let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok())
                            {
                                s.push(super::word::cp1252(v));
                            }
                        }
                        b'~' if !salta => s.push('\u{a0}'),
                        b'_' if !salta => s.push('-'),
                        b'\\' | b'{' | b'}' if !salta => s.push(c as char),
                        b'\n' | b'\r' if !salta => s.push('\n'),
                        _ => {}
                    }
                }
            }
            b'\r' | b'\n' => i += 1,
            _ => {
                // Texto: hasta el siguiente control (en UTF-8 por si acaso; el RTF normal es ASCII).
                let ini = i;
                while i < b.len() && !matches!(b[i], b'{' | b'}' | b'\\' | b'\r' | b'\n') {
                    i += 1;
                }
                if salta {
                    continue;
                }
                let mut t: &[u8] = &b[ini..i];
                while saltar_letras > 0 && !t.is_empty() {
                    t = &t[1..];
                    saltar_letras -= 1;
                }
                s.push_str(&String::from_utf8_lossy(t));
            }
        }
    }
    s
}
