//! Word: .docx (y .docm, .dotx) a HTML para leer, y el texto de los .doc viejos.
//!
//! No busca verse idéntico a Word: párrafos, títulos, negrita, cursiva, subrayado, tachado, listas con su número,
//! tablas (con celdas unidas a lo ancho), imágenes, saltos de línea y de página. Los encabezados, pies de página,
//! notas al pie y comentarios no se muestran.

use std::collections::{HashMap, HashSet};
use std::io::Read;

use super::xml::{self, Ev, esc};
use super::{
    Documento, FALTA_IMAGEN, MAX_HTML, MAX_PARTE, MAX_PROFUNDIDAD, Paquete, Salida, danado,
    parrafos,
};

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

/// Las listas numeradas (`numbering.xml`): cada lista (`num`) apunta a un modelo (`abstractNum`) con 9 niveles.
#[derive(Default)]
struct Numeracion {
    modelos: HashMap<String, Vec<Nivel>>,
    /// Lista → modelo.
    listas: HashMap<String, String>,
    /// «Establecer valor de numeración»: (lista, nivel) → con qué número empieza esa lista.
    inicios: HashMap<(String, usize), u32>,
    /// Las listas con inicio propio, y las que ya empezaron.
    con_inicio: HashSet<String>,
    arrancadas: HashSet<String>,
    /// La cuenta va por modelo: varias listas del mismo modelo siguen una sola numeración, como en Word.
    cuentas: HashMap<String, [Option<u32>; 9]>,
}

impl Numeracion {
    fn leer(xml: &str) -> Self {
        let mut n = Numeracion::default();
        let (mut modelo, mut nivel, mut lista) = (None::<String>, None::<usize>, None::<String>);
        let mut cambiado = None::<usize>;
        // Modelos que son solo un enlace a un estilo de lista (`numStyleLink`), y el modelo que define cada estilo.
        let (mut enlaces, mut definidos) = (HashMap::new(), HashMap::new());
        let _ = xml::recorrer(xml, |ev| {
            match ev {
                Ev::Abre(e) => match e.nombre {
                    "numStyleLink" | "styleLink" => {
                        if let (Some(m), Some(v)) = (&modelo, e.attr("val")) {
                            if e.nombre == "numStyleLink" {
                                enlaces.insert(m.clone(), v);
                            } else {
                                definidos.insert(v, m.clone());
                            }
                        }
                    }
                    "lvlOverride" => cambiado = e.attr("ilvl").and_then(|v| v.parse().ok()),
                    "startOverride" => {
                        if let (Some(l), Some(i), Some(v)) =
                            (&lista, cambiado, e.attr("val").and_then(|v| v.parse().ok()))
                        {
                            n.inicios.insert((l.clone(), i.min(8)), v);
                            n.con_inicio.insert(l.clone());
                        }
                    }
                    "abstractNum" => {
                        modelo = e.attr("abstractNumId");
                        if let Some(m) = &modelo {
                            let nivel = || Nivel {
                                inicio: 1,
                                ..Default::default()
                            };
                            n.modelos
                                .insert(m.clone(), (0..9).map(|_| nivel()).collect());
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
                Ev::Cierra("lvlOverride") => cambiado = None,
                Ev::Cierra("num") => lista = None,
                _ => {}
            }
            true
        });
        // Una lista hecha con un estilo de lista: sus niveles están en el modelo que define ese estilo.
        for modelo in n.listas.values_mut() {
            if let Some(real) = enlaces.get(modelo).and_then(|estilo| definidos.get(estilo)) {
                *modelo = real.clone();
            }
        }
        n
    }

    /// El número o la viñeta de un párrafo de la lista `id`, nivel `ilvl` (y avanza la cuenta).
    fn siguiente(&mut self, id: &str, ilvl: usize) -> Option<String> {
        let ilvl = ilvl.min(8);
        let modelo = self.listas.get(id)?;
        let niveles = self.modelos.get(modelo)?;
        let nv = niveles.get(ilvl)?;
        let cuentas = self.cuentas.entry(modelo.clone()).or_insert([None; 9]);
        let inicios = &self.inicios;
        let inicio = |k: usize, otro: &Nivel| {
            inicios
                .get(&(id.to_string(), k))
                .copied()
                .unwrap_or(otro.inicio)
        };
        // Una lista con inicio propio vuelve a empezar la cuenta la primera vez que aparece.
        if self.con_inicio.contains(id) && self.arrancadas.insert(id.to_string()) {
            for k in 0..9 {
                if inicios.contains_key(&(id.to_string(), k)) {
                    cuentas[k..].fill(None);
                    break;
                }
            }
        }
        cuentas[ilvl] = Some(cuentas[ilvl].map_or(inicio(ilvl, nv), |c| c + 1));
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
                    let valor = cuentas[k].unwrap_or(inicio(k, otro));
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
            if formato == "upperLetter" {
                s.to_uppercase()
            } else {
                s
            }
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
            if formato == "upperRoman" {
                s.to_uppercase()
            } else {
                s
            }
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
/// de cambios y el formato de antes de cada cambio (`pPrChange`…: se ve el formato actual), y la configuración de
/// la sección.
const SALTAR: &[&str] = &[
    "Fallback",
    "instrText",
    "delText",
    "del",
    "moveFrom",
    "sectPr",
    "pPrChange",
    "rPrChange",
    "tcPrChange",
    "tblPrChange",
    "trPrChange",
    "tblGridChange",
    "numberingChange",
    "sectPrChange",
];

/// Un símbolo insertado (`w:sym`) de las letras de símbolos, para las casillas de las listas de chequeo. Los
/// demás no se muestran (sería adivinar).
fn simbolo(fuente: &str, codigo: u32) -> Option<&'static str> {
    // Word los guarda en la zona privada (F0FE) o sin ella (00FE).
    let c = if codigo >= 0xF000 {
        codigo - 0xF000
    } else {
        codigo
    };
    match (fuente.to_lowercase().as_str(), c) {
        ("wingdings", 0xFE | 0x78 | 0xFD) | ("wingdings 2", 0x54 | 0x53) => Some("☒"),
        ("wingdings", 0xA8 | 0x6F | 0x72) | ("wingdings 2", 0xA3 | 0xA0) => Some("☐"),
        ("wingdings", 0xFC) | ("wingdings 2", 0x50) => Some("✓"),
        ("wingdings", 0xFB) | ("wingdings 2", 0x4F) => Some("✗"),
        _ => None,
    }
}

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
    // Una casilla de formulario (`w:checkBox`): si está marcada, y lo que trae de fábrica.
    let mut casilla: Option<(Option<bool>, bool)> = None;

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
                // Tablas dentro de tablas sin fin (un archivo armado para trabar): hasta aquí se lee.
                if matches!(e.nombre, "p" | "tbl" | "tr" | "tc") && pila.len() >= MAX_PROFUNDIDAD {
                    salida.recortado = true;
                    return false;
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
                                *ancho =
                                    val().and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 60);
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
                    "sym" => {
                        let codigo = e
                            .attr("char")
                            .and_then(|c| u32::from_str_radix(&c, 16).ok())
                            .unwrap_or(0);
                        if let Some(s) = simbolo(&e.attr("font").unwrap_or_default(), codigo) {
                            poner(&mut pila, &mut largo, s);
                        }
                    }
                    "checkBox" => casilla = Some((None, false)),
                    "checked" | "default" if casilla.is_some() => {
                        if let Some((marcada, de_fabrica)) = &mut casilla {
                            if e.nombre == "checked" {
                                *marcada = Some(!apagado());
                            } else {
                                *de_fabrica = !apagado();
                            }
                        }
                    }
                    // Imágenes: solo las que vienen dentro del documento (`r:embed`), nunca las vinculadas. Cuentan
                    // contra su propio tope (en `Paquete`), no contra el del texto.
                    "blip" | "imagedata" => {
                        let id = if e.nombre == "blip" {
                            e.attr_r("embed")
                        } else {
                            e.attr_r("id")
                        };
                        if let Some(parte) = id.and_then(|id| rels.get(&id)) {
                            let img = p.imagen(parte);
                            // El aviso de la que falta sí es texto (miles de ellos no pasan del tope).
                            if img == FALTA_IMAGEN {
                                largo += img.len();
                            }
                            if let Some(m) = pila.last_mut() {
                                m.html.push_str(&img);
                            }
                        }
                    }
                    // Un diagrama (SmartArt): su texto está en otra parte del paquete.
                    "relIds" => {
                        let (html, cortado) = p.diagrama(
                            e.attr_r("dm").and_then(|id| rels.get(&id)),
                            MAX_HTML.saturating_sub(largo),
                        );
                        poner(&mut pila, &mut largo, &html);
                        if cortado || !salida.cabe(largo) {
                            salida.recortado = true;
                            return false;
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
                "checkBox" => {
                    if let Some((marcada, de_fabrica)) = casilla.take() {
                        let marca = if marcada.unwrap_or(de_fabrica) {
                            "☒"
                        } else {
                            "☐"
                        };
                        poner(&mut pila, &mut largo, marca);
                    }
                }
                "p" | "tbl" | "tr" | "tc" if pila.len() > 1 => {
                    let m = pila.pop().expect("hay marco");
                    let dentro = m.html.len();
                    let html = cerrar(m, &estilos, &mut numeracion);
                    // Lo que suman las etiquetas del párrafo o la tabla (el texto ya se contó al ponerlo).
                    largo += html.len().saturating_sub(dentro);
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

    // Lo que quedó abierto (documento cortado o dañado) también se muestra (son pocos: hay tope de profundidad).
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
        recortado: salida.recortado || p.sin_cupo,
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
            // La continuación de una celda unida hacia abajo va vacía y sin la raya de arriba (se ve unida).
            if sigue {
                format!("<td class=\"doc-sigue\"{span}></td>")
            } else {
                format!("<td{span}>{}</td>", m.html)
            }
        }
        Clase::Parrafo {
            estilo,
            num,
            ilvl,
            alinear,
            salto_antes,
            salto_despues,
        } => {
            let est = estilo
                .and_then(|e| estilos.get(&e))
                .cloned()
                .unwrap_or_default();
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
                    html.push_str(&format!(
                        "<h{n} class=\"doc-t{alinear}\">{contenido}</h{n}>"
                    ));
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

fn flujo(
    c: &mut cfb::CompoundFile<std::io::Cursor<&[u8]>>,
    nombre: &str,
) -> Result<Vec<u8>, String> {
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
    let tabla = flujo(
        &mut c,
        if banderas & 0x0200 != 0 {
            "1Table"
        } else {
            "0Table"
        },
    )?;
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
            let u: Vec<u16> = b
                .chunks(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect();
            texto.push_str(&String::from_utf16_lossy(&u));
        }
    }
    Ok(limpiar_doc(&texto))
}

/// Las marcas de Word en el texto: fin de párrafo, celdas, saltos y campos (se deja solo el resultado del campo).
pub(super) fn limpiar_doc(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    // Pila de campos: true mientras se está en el código del campo (antes del separador); y cuántos de la pila
    // están en el código (para no recorrerla a cada letra).
    let mut campos: Vec<bool> = Vec::new();
    let mut en_codigo = 0usize;
    // En una tabla cada celda termina con 0x07 y la fila con otro 0x07: dos seguidos son fin de fila. (Una celda
    // vacía también parte la fila; para leer el texto basta.)
    let mut celda_antes = false;
    for c in t.chars() {
        let fin_de_fila = c == '\u{07}' && celda_antes;
        celda_antes = c == '\u{07}' && !fin_de_fila;
        match c {
            '\u{13}' => {
                campos.push(true);
                en_codigo += 1;
            }
            '\u{14}' => {
                if let Some(c) = campos.last_mut()
                    && *c
                {
                    *c = false;
                    en_codigo -= 1;
                }
            }
            '\u{15}' => {
                if campos.pop() == Some(true) {
                    en_codigo -= 1;
                }
            }
            _ if en_codigo > 0 => {}
            '\r' | '\u{0b}' | '\u{0c}' => s.push('\n'),
            '\u{07}' if fin_de_fila => s.push('\n'),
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
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9F => ALTOS[(b - 0x80) as usize],
        b => b as char,
    }
}
