//! Word: .docx (y .docm, .dotx) a HTML para leer, y el texto de los .doc viejos.
//!
//! No busca verse idéntico a Word: párrafos, títulos, negrita, cursiva, subrayado, tachado, listas con su número,
//! tablas (con celdas unidas a lo ancho), imágenes, saltos de línea y de página. Los encabezados, pies de página,
//! notas al pie y comentarios no se muestran.

use std::collections::HashMap;
use std::io::Read;

use super::xml::{self, Ev, esc};
use super::{Documento, MAX_PARTE, Paquete, Salida, danado, parrafos};

#[derive(Default, Clone)]
struct Estilo {
    titulo: Option<u8>,
    num: Option<(String, usize)>,
}

#[derive(Default)]
struct Nivel {
    inicio: u32,
    formato: String,
    texto: String,
}

/// Las listas numeradas (`numbering.xml`): cada lista apunta a un modelo con 9 niveles.
#[derive(Default)]
struct Numeracion {
    modelos: HashMap<String, Vec<Nivel>>,
    listas: HashMap<String, String>,
    cuentas: HashMap<String, [Option<u32>; 9]>,
}

impl Numeracion {
    fn leer(xml: &str) -> Self {
        let mut n = Numeracion::default();
        let (mut modelo, mut nivel, mut lista) = (None::<String>, None::<usize>, None::<String>);
        let _ = xml::recorrer(xml, |ev| {
            match ev {
                Ev::Abre(e) => match e.nombre {
                    "abstractNum" => {
                        modelo = e.attr("abstractNumId");
                        if let Some(m) = &modelo {
                            let nivel = || Nivel {
                                inicio: 1,
                                ..Default::default()
                            };
                            n.modelos.insert(m.clone(), (0..9).map(|_| nivel()).collect());
                        }
                    }
                    "lvl" => nivel = e.attr("ilvl").and_then(|v| v.parse().ok()),
                    "num" => lista = e.attr("numId"),
                    "abstractNumId" => {
                        if let (Some(l), Some(m)) = (&lista, e.attr("val")) {
                            n.listas.insert(l.clone(), m);
                        }
                    }
                    "start" | "numFmt" | "lvlText" => {
                        if let (Some(m), Some(i)) = (&modelo, nivel)
                            && let Some(nv) = n.modelos.get_mut(m).and_then(|v| v.get_mut(i))
                        {
                            let val = e.attr("val").unwrap_or_default();
                            match e.nombre {
                                "start" => nv.inicio = val.parse().unwrap_or(1),
                                "numFmt" => nv.formato = val,
                                _ => nv.texto = val,
                            }
                        }
                    }
                    _ => {}
                },
                Ev::Cierra("abstractNum") => modelo = None,
                Ev::Cierra("lvl") => nivel = None,
                Ev::Cierra("num") => lista = None,
                _ => {}
            }
            true
        });
        n
    }

    /// El número o la viñeta de un párrafo de la lista `id`, nivel `ilvl` (y avanza la cuenta).
    fn siguiente(&mut self, id: &str, ilvl: usize) -> Option<String> {
        let ilvl = ilvl.min(8);
        let niveles = self.modelos.get(self.listas.get(id)?)?;
        let nv = niveles.get(ilvl)?;
        let cuentas = self.cuentas.entry(id.to_string()).or_insert([None; 9]);
        cuentas[ilvl] = Some(cuentas[ilvl].map_or(nv.inicio, |c| c + 1));
        for c in cuentas.iter_mut().skip(ilvl + 1) {
            *c = None;
        }
        match nv.formato.as_str() {
            "bullet" => Some("•".into()),
            "none" => None,
            _ => {
                let mut texto = nv.texto.clone();
                // De atrás para adelante, para que «%1» no se coma el principio de «%10».
                for (k, otro) in niveles.iter().enumerate().take(ilvl + 1).rev() {
                    let valor = cuentas[k].unwrap_or(otro.inicio);
                    texto = texto.replace(&format!("%{}", k + 1), &numero(valor, &otro.formato));
                }
                Some(texto)
            }
        }
    }
}

fn numero(n: u32, formato: &str) -> String {
    match formato {
        "lowerLetter" | "upperLetter" => {
            let mut s = String::new();
            let mut k = n.max(1);
            while k > 0 {
                k -= 1;
                s.insert(0, (b'a' + (k % 26) as u8) as char);
                k /= 26;
            }
            if formato == "upperLetter" { s.to_uppercase() } else { s }
        }
        "lowerRoman" | "upperRoman" => {
            let mut s = String::new();
            let mut k = n;
            for (v, r) in [
                (1000, "m"),
                (900, "cm"),
                (500, "d"),
                (400, "cd"),
                (100, "c"),
                (90, "xc"),
                (50, "l"),
                (40, "xl"),
                (10, "x"),
                (9, "ix"),
                (5, "v"),
                (4, "iv"),
                (1, "i"),
            ] {
                while k >= v {
                    s.push_str(r);
                    k -= v;
                }
            }
            if formato == "upperRoman" { s.to_uppercase() } else { s }
        }
        _ => n.to_string(),
    }
}

/// Los estilos de párrafo: cuáles son títulos (por su nombre en inglés, que Word guarda siempre igual, o por su
/// nivel de esquema) y cuáles traen numeración.
fn estilos(xml: &str) -> HashMap<String, Estilo> {
    let mut crudos: HashMap<String, (Estilo, Option<String>)> = HashMap::new();
    let mut actual: Option<String> = None;
    let mut en_ppr = false;
    let mut ilvl = 0;
    let _ = xml::recorrer(xml, |ev| {
        match ev {
            Ev::Abre(e) => match e.nombre {
                "style" => {
                    ilvl = 0;
                    actual = e.attr("styleId");
                    if let Some(id) = &actual {
                        crudos.insert(id.clone(), Default::default());
                    }
                }
                "pPr" => en_ppr = true,
                _ => {
                    let Some(est) = actual.as_ref().and_then(|a| crudos.get_mut(a)) else {
                        return true;
                    };
                    let val = e.attr("val").unwrap_or_default();
                    match e.nombre {
                        "name" => {
                            let n = val.to_lowercase();
                            if n == "title" {
                                est.0.titulo = Some(1);
                            } else if let Some(k) = n.strip_prefix("heading ") {
                                est.0.titulo = k.parse().ok();
                            }
                        }
                        "basedOn" => est.1 = Some(val),
                        "outlineLvl" if en_ppr => {
                            if let Ok(k) = val.parse::<u8>()
                                && k < 6
                            {
                                est.0.titulo.get_or_insert(k + 1);
                            }
                        }
                        "numId" if en_ppr && val != "0" => est.0.num = Some((val, ilvl)),
                        "ilvl" if en_ppr => {
                            ilvl = val.parse().unwrap_or(0);
                            if let Some((_, i)) = &mut est.0.num {
                                *i = ilvl;
                            }
                        }
                        _ => {}
                    }
                }
            },
            Ev::Cierra("pPr") => en_ppr = false,
            Ev::Cierra("style") => actual = None,
            _ => {}
        }
        true
    });
    // «basado en»: lo que no tenga, lo toma del estilo padre (hasta 10 pasos, por si hay vueltas).
    let mut listos = HashMap::new();
    for id in crudos.keys() {
        let mut est = crudos[id].0.clone();
        let mut padre = crudos[id].1.clone();
        for _ in 0..10 {
            let Some(p) = padre.and_then(|p| crudos.get(&p)) else {
                break;
            };
            est.titulo = est.titulo.or(p.0.titulo);
            est.num = est.num.or_else(|| p.0.num.clone());
            padre = p.1.clone();
        }
        listos.insert(id.clone(), est);
    }
    listos
}

enum Clase {
    Raiz,
    Parrafo {
        estilo: Option<String>,
        num: Option<String>,
        ilvl: Option<usize>,
        alinear: &'static str,
        salto_antes: bool,
        salto_despues: bool,
    },
    Tabla,
    Fila,
    Celda {
        ancho: u32,
        sigue: bool,
    },
}

struct Marco {
    clase: Clase,
    html: String,
}

#[derive(Default, Clone, Copy)]
struct Formato {
    negrita: bool,
    cursiva: bool,
    subrayado: bool,
    tachado: bool,
}

/// Lo que se salta entero: la versión vieja repetida (`mc:Fallback`), los códigos de campo, lo borrado con control
/// de cambios, y la configuración de la sección.
const SALTAR: &[&str] = &["Fallback", "instrText", "delText", "del", "moveFrom", "sectPr"];

pub fn docx(bytes: &[u8]) -> Result<Documento, String> {
    let mut p = Paquete::abrir(bytes)?;
    let Some(cuerpo) = p.texto("word/document.xml")? else {
        return Err(danado("sin word/document.xml"));
    };
    let estilos = p
        .texto("word/styles.xml")
        .ok()
        .flatten()
        .map(|x| estilos(&x))
        .unwrap_or_default();
    let mut numeracion = p
        .texto("word/numbering.xml")
        .ok()
        .flatten()
        .map(|x| Numeracion::leer(&x))
        .unwrap_or_default();
    let rels = p.relaciones("word/document.xml");

    let mut pila = vec![Marco {
        clase: Clase::Raiz,
        html: String::new(),
    }];
    let mut largo = 0usize;
    let mut salida = Salida { recortado: false };
    let (mut saltar, mut en_ppr, mut en_rpr, mut en_t) = (0usize, false, false, false);
    let mut formato = Formato::default();

    let leido = xml::recorrer(&cuerpo, |ev| {
        if saltar > 0 {
            match ev {
                Ev::Abre(_) => saltar += 1,
                Ev::Cierra(_) => saltar -= 1,
                Ev::Texto(_) => {}
            }
            return true;
        }
        let poner = |pila: &mut Vec<Marco>, largo: &mut usize, html: &str| {
            *largo += html.len();
            if let Some(m) = pila.last_mut() {
                m.html.push_str(html);
            }
        };
        match ev {
            Ev::Abre(e) => {
                let val = || e.attr("val");
                let apagado = || matches!(e.attr("val").as_deref(), Some("0" | "false" | "none"));
                if SALTAR.contains(&e.nombre) {
                    // Un cambio de sección dentro de un párrafo: salto de página después.
                    if e.nombre == "sectPr"
                        && en_ppr
                        && let Some(Marco {
                            clase: Clase::Parrafo { salto_despues, .. },
                            ..
                        }) = pila.last_mut()
                    {
                        *salto_despues = true;
                    }
                    saltar = 1;
                    return true;
                }
                match e.nombre {
                    "p" => pila.push(Marco {
                        clase: Clase::Parrafo {
                            estilo: None,
                            num: None,
                            ilvl: None,
                            alinear: "",
                            salto_antes: false,
                            salto_despues: false,
                        },
                        html: String::new(),
                    }),
                    "pPr" => en_ppr = true,
                    "rPr" => en_rpr = true,
                    "r" => formato = Formato::default(),
                    "t" => en_t = true,
                    "tbl" => pila.push(Marco {
                        clase: Clase::Tabla,
                        html: String::new(),
                    }),
                    "tr" => pila.push(Marco {
                        clase: Clase::Fila,
                        html: String::new(),
                    }),
                    "tc" => pila.push(Marco {
                        clase: Clase::Celda {
                            ancho: 1,
                            sigue: false,
                        },
                        html: String::new(),
                    }),
                    "gridSpan" | "vMerge" => {
                        if let Some(Marco {
                            clase: Clase::Celda { ancho, sigue },
                            ..
                        }) = pila.last_mut()
                        {
                            if e.nombre == "gridSpan" {
                                *ancho = val().and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 60);
                            } else {
                                *sigue = val().is_none_or(|v| v == "continue");
                            }
                        }
                    }
                    "pStyle" | "numId" | "ilvl" | "jc" | "pageBreakBefore" if en_ppr && !en_rpr => {
                        if let Some(Marco {
                            clase:
                                Clase::Parrafo {
                                    estilo,
                                    num,
                                    ilvl,
                                    alinear,
                                    salto_antes,
                                    ..
                                },
                            ..
                        }) = pila.last_mut()
                        {
                            match e.nombre {
                                "pStyle" => *estilo = val(),
                                "numId" => *num = val(),
                                "ilvl" => *ilvl = val().and_then(|v| v.parse().ok()),
                                "pageBreakBefore" => *salto_antes = !apagado(),
                                _ => {
                                    *alinear = match val().as_deref() {
                                        Some("center") => " doc-centro",
                                        Some("right" | "end") => " doc-derecha",
                                        Some("both" | "distribute") => " doc-justificado",
                                        _ => "",
                                    }
                                }
                            }
                        }
                    }
                    "b" | "i" | "u" | "strike" | "dstrike" if en_rpr && !en_ppr => {
                        let si = !apagado();
                        match e.nombre {
                            "b" => formato.negrita = si,
                            "i" => formato.cursiva = si,
                            "u" => formato.subrayado = si,
                            _ => formato.tachado = si,
                        }
                    }
                    "tab" if !en_ppr => poner(&mut pila, &mut largo, "&emsp;"),
                    "br" | "cr" => {
                        let html = if e.attr("type").as_deref() == Some("page") {
                            "<hr class=\"doc-salto\">"
                        } else {
                            "<br>"
                        };
                        poner(&mut pila, &mut largo, html);
                    }
                    "noBreakHyphen" => poner(&mut pila, &mut largo, "-"),
                    // Imágenes: solo las que vienen dentro del documento (`r:embed`), nunca las vinculadas.
                    "blip" | "imagedata" => {
                        let id = if e.nombre == "blip" {
                            e.attr("embed")
                        } else {
                            e.attr("id")
                        };
                        if let Some(parte) = id.and_then(|id| rels.get(&id)) {
                            let img = p.imagen(parte);
                            poner(&mut pila, &mut largo, &img);
                        }
                    }
                    _ => {}
                }
            }
            Ev::Texto(t) if en_t => {
                let mut html = String::new();
                for (si, abre) in [
                    (formato.negrita, "<b>"),
                    (formato.cursiva, "<i>"),
                    (formato.subrayado, "<u>"),
                    (formato.tachado, "<s>"),
                ] {
                    if si {
                        html.push_str(abre);
                    }
                }
                html.push_str(&esc(t));
                for (si, cierra) in [
                    (formato.tachado, "</s>"),
                    (formato.subrayado, "</u>"),
                    (formato.cursiva, "</i>"),
                    (formato.negrita, "</b>"),
                ] {
                    if si {
                        html.push_str(cierra);
                    }
                }
                poner(&mut pila, &mut largo, &html);
            }
            Ev::Texto(_) => {}
            Ev::Cierra(nombre) => match nombre {
                "pPr" => en_ppr = false,
                "rPr" => en_rpr = false,
                "t" => en_t = false,
                "p" | "tbl" | "tr" | "tc" if pila.len() > 1 => {
                    let m = pila.pop().expect("hay marco");
                    let html = cerrar(m, &estilos, &mut numeracion);
                    if let Some(arriba) = pila.last_mut() {
                        arriba.html.push_str(&html);
                    }
                    if !salida.cabe(largo) {
                        return false;
                    }
                }
                _ => {}
            },
        }
        true
    });

    // Lo que quedó abierto (documento cortado o dañado) también se muestra.
    while pila.len() > 1 {
        let m = pila.pop().expect("hay marco");
        let html = cerrar(m, &estilos, &mut numeracion);
        pila[0].html.push_str(&html);
    }
    let mut html = pila.pop().map(|m| m.html).unwrap_or_default();
    if leido.is_err() {
        html.push_str(
            "<div class=\"doc-aviso\">El documento está dañado: se muestra lo que se pudo leer.</div>",
        );
    }
    Ok(Documento::Html {
        html,
        recortado: salida.recortado,
    })
}

/// El HTML de un párrafo, tabla, fila o celda ya leído.
fn cerrar(m: Marco, estilos: &HashMap<String, Estilo>, numeracion: &mut Numeracion) -> String {
    match m.clase {
        Clase::Raiz => m.html,
        Clase::Tabla => format!("<table class=\"doc-tabla\">{}</table>", m.html),
        Clase::Fila => format!("<tr>{}</tr>", m.html),
        Clase::Celda { ancho, sigue } => {
            let span = if ancho > 1 {
                format!(" colspan=\"{ancho}\"")
            } else {
                String::new()
            };
            // La continuación de una celda unida hacia abajo va vacía.
            let html = if sigue { String::new() } else { m.html };
            format!("<td{span}>{html}</td>")
        }
        Clase::Parrafo {
            estilo,
            num,
            ilvl,
            alinear,
            salto_antes,
            salto_despues,
        } => {
            let est = estilo.and_then(|e| estilos.get(&e)).cloned().unwrap_or_default();
            let lista = match num {
                Some(n) if n != "0" => Some((n, ilvl.unwrap_or(0))),
                Some(_) => None,
                None => est.num.clone().map(|(n, i)| (n, ilvl.unwrap_or(i))),
            };
            let mut html = String::new();
            if salto_antes {
                html.push_str("<hr class=\"doc-salto\">");
            }
            let marca = lista
                .as_ref()
                .and_then(|(n, i)| numeracion.siguiente(n, *i))
                .map(|m| format!("<span class=\"doc-num\">{}</span>", esc(&m)));
            let sangria = lista
                .as_ref()
                .map(|(_, i)| format!(" style=\"margin-left:{}em\"", 1.5 * (*i as f32 + 1.0)))
                .unwrap_or_default();
            let contenido = format!("{}{}", marca.unwrap_or_default(), m.html);
            match est.titulo {
                Some(n) if lista.is_none() || n <= 3 => {
                    let n = n.clamp(1, 6);
                    html.push_str(&format!("<h{n} class=\"doc-t{alinear}\">{contenido}</h{n}>"));
                }
                _ if contenido.is_empty() => html.push_str("<div class=\"doc-p vacio\"></div>"),
                _ => html.push_str(&format!(
                    "<div class=\"doc-p{alinear}\"{sangria}>{contenido}</div>"
                )),
            }
            if salto_despues {
                html.push_str("<hr class=\"doc-salto\">");
            }
            html
        }
    }
}

// ---------------------------------------------------------------- .doc (Word 97-2003)

/// El texto de un .doc viejo (sin formato ni imágenes): se lee la tabla de pedazos del documento principal.
pub fn doc(bytes: &[u8]) -> Result<Documento, String> {
    let texto = texto_doc(bytes)?;
    let (html, recortado) = parrafos(&texto);
    Ok(Documento::Html {
        html: format!(
            "<div class=\"doc-aviso\">Documento de Word antiguo (.doc): se muestra solo el texto.</div>{html}"
        ),
        recortado,
    })
}

fn flujo(c: &mut cfb::CompoundFile<std::io::Cursor<&[u8]>>, nombre: &str) -> Result<Vec<u8>, String> {
    let s = c.open_stream(nombre).map_err(danado)?;
    let mut v = Vec::new();
    s.take(MAX_PARTE).read_to_end(&mut v).map_err(danado)?;
    Ok(v)
}

fn u16_en(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_en(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

fn texto_doc(bytes: &[u8]) -> Result<String, String> {
    let mut c = cfb::CompoundFile::open(std::io::Cursor::new(bytes)).map_err(danado)?;
    let wd = flujo(&mut c, "WordDocument")?;
    if u16_en(&wd, 0) != Some(0xA5EC) {
        return Err(danado("no es Word 97"));
    }
    let banderas = u16_en(&wd, 0x0A).unwrap_or(0);
    if banderas & 0x0100 != 0 {
        return Err("Este documento está protegido con clave: ábralo con Windows.".into());
    }
    let tabla = flujo(&mut c, if banderas & 0x0200 != 0 { "1Table" } else { "0Table" })?;
    let ccp_text = u32_en(&wd, 0x4C).ok_or_else(|| danado("FIB corto"))? as usize;
    let fc_clx = u32_en(&wd, 0x1A2).ok_or_else(|| danado("FIB corto"))? as usize;
    let lcb_clx = u32_en(&wd, 0x1A6).ok_or_else(|| danado("FIB corto"))? as usize;
    let clx = tabla
        .get(fc_clx..fc_clx.saturating_add(lcb_clx))
        .ok_or_else(|| danado("Clx fuera"))?;
    // Clx: varios Prc (0x01) y luego el Pcdt (0x02).
    let mut i = 0;
    let plc = loop {
        match clx.get(i) {
            Some(1) => i += 3 + u16_en(clx, i + 1).unwrap_or(0) as usize,
            Some(2) => {
                let lcb = u32_en(clx, i + 1).ok_or_else(|| danado("Pcdt"))? as usize;
                break clx.get(i + 5..i + 5 + lcb).ok_or_else(|| danado("Pcdt"))?;
            }
            _ => return Err(danado("sin Pcdt")),
        }
    };
    let n = plc.len().saturating_sub(4) / 12;
    let mut texto = String::new();
    let mut quedan = ccp_text.min(MAX_PARTE as usize);
    for k in 0..n {
        if quedan == 0 {
            break;
        }
        let (Some(desde), Some(hasta)) = (u32_en(plc, k * 4), u32_en(plc, (k + 1) * 4)) else {
            break;
        };
        let cuantos = (hasta.saturating_sub(desde) as usize).min(quedan);
        quedan -= cuantos;
        let Some(fc) = u32_en(plc, (n + 1) * 4 + k * 8 + 2) else {
            break;
        };
        if fc & 0x4000_0000 != 0 {
            let ini = ((fc & !0x4000_0000) / 2) as usize;
            if let Some(b) = wd.get(ini..ini + cuantos) {
                texto.extend(b.iter().map(|&b| cp1252(b)));
            }
        } else if let Some(b) = wd.get(fc as usize..fc as usize + cuantos * 2) {
            let u: Vec<u16> = b.chunks(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect();
            texto.push_str(&String::from_utf16_lossy(&u));
        }
    }
    Ok(limpiar_doc(&texto))
}

/// Las marcas de Word en el texto: fin de párrafo, celdas, saltos y campos (se deja solo el resultado del campo).
fn limpiar_doc(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    // Pila de campos: true mientras se está en el código del campo (antes del separador).
    let mut campos: Vec<bool> = Vec::new();
    for c in t.chars() {
        match c {
            '\u{13}' => campos.push(true),
            '\u{14}' => {
                if let Some(c) = campos.last_mut() {
                    *c = false;
                }
            }
            '\u{15}' => {
                campos.pop();
            }
            _ if campos.iter().any(|&c| c) => {}
            '\r' | '\u{0b}' | '\u{0c}' => s.push('\n'),
            '\u{07}' => s.push('\t'),
            '\t' => s.push('\t'),
            c if (c as u32) < 0x20 => {}
            c => s.push(c),
        }
    }
    s
}

/// Windows-1252 (el de los documentos viejos en español): igual que Latin-1 salvo 0x80–0x9F.
pub(super) fn cp1252(b: u8) -> char {
    const ALTOS: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}',
        '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9F => ALTOS[(b - 0x80) as usize],
        b => b as char,
    }
}
