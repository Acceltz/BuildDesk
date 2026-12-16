//! Un PDF sencillo armado dentro de la app (paso 4.7a), sin programas de afuera: texto con la letra Arial de Windows
//! (recortada a las letras que se usan, así el archivo pesa poco y se ve igual en cualquier PC e impresora), fotos
//! en JPEG, líneas, páginas tamaño carta y su numeración. Lo que la letra no trae (emojis) se cambia por un marcador.

use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};

/// Carta (21,59 × 27,94 cm), la hoja de las oficinas en Colombia.
pub const ANCHO: f32 = 612.0;
pub const ALTO: f32 = 792.0;
pub const MARGEN: f32 = 54.0;
/// Arriba queda espacio para el encabezado de cada página y abajo para el número.
pub const ARRIBA: f32 = 64.0;
pub const ABAJO: f32 = 60.0;

/// Una letra TrueType leída de Windows, con lo que ya se buscó de ella.
pub struct Letra {
    datos: Vec<u8>,
    unidades: f32,
    /// Letra → (glifo, ancho en milésimas del tamaño).
    cache: HashMap<char, Option<(u16, f32)>>,
}

impl Letra {
    pub fn desde(datos: Vec<u8>) -> Result<Self> {
        let cara = ttf_parser::Face::parse(&datos, 0).context("la letra no se pudo leer")?;
        let unidades = f32::from(cara.units_per_em());
        Ok(Self {
            datos,
            unidades,
            cache: HashMap::new(),
        })
    }

    fn glifo(&mut self, c: char) -> Option<(u16, f32)> {
        if let Some(g) = self.cache.get(&c) {
            return *g;
        }
        let cara = ttf_parser::Face::parse(&self.datos, 0).ok()?;
        let g = cara.glyph_index(c).filter(|g| g.0 != 0).map(|g| {
            let ancho = f32::from(cara.glyph_hor_advance(g).unwrap_or(0)) * 1000.0 / self.unidades;
            (g.0, ancho)
        });
        self.cache.insert(c, g);
        g
    }

    /// Ancho del texto (ya limpio) en puntos.
    pub fn ancho(&mut self, texto: &str, tam: f32) -> f32 {
        texto
            .chars()
            .map(|c| self.glifo(c).map_or(0.0, |g| g.1))
            .sum::<f32>()
            * tam
            / 1000.0
    }
}

/// Las dos letras del documento (normal y negrita): Arial de Windows; si no está, Segoe UI.
pub fn letras_de_windows() -> Result<[Letra; 2]> {
    let fuentes = std::env::var_os("WINDIR")
        .map(|w| PathBuf::from(w).join("Fonts"))
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows\Fonts"));
    let leer = |nombres: &[&str]| -> Result<Letra> {
        let datos = nombres
            .iter()
            .find_map(|n| std::fs::read(fuentes.join(n)).ok())
            .context("No encontré la letra Arial de Windows para armar el PDF.")?;
        Letra::desde(datos)
    };
    Ok([
        leer(&["arial.ttf", "segoeui.ttf"])?,
        leer(&["arialbd.ttf", "segoeuib.ttf"])?,
    ])
}

/// Deja solo lo que la letra puede dibujar: los emojis (y cualquier signo que no tenga) se cambian por un marcador;
/// los caracteres invisibles y de control se quitan; los tabuladores pasan a espacios.
pub fn limpiar(letra: &mut Letra, texto: &str) -> String {
    let mut limpio = String::with_capacity(texto.len());
    let mut faltaba = false;
    for c in texto.chars() {
        let c = if c == '\t' { ' ' } else { c };
        // El salto de línea se queda (es de control, pero separa los renglones del mensaje); '\r' se va.
        if c == '\n' {
            limpio.push('\n');
            faltaba = false;
            continue;
        }
        // Lo que acompaña a un emoji (unión, variación, tono de piel) no se ve solo.
        if c.is_control()
            || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}'
                | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{1F3FB}'..='\u{1F3FF}' | '\u{E0000}'..='\u{E007F}')
        {
            continue;
        }
        if c == ' ' || letra.glifo(c).is_some() {
            limpio.push(c);
            faltaba = false;
        } else if !faltaba {
            // Varios seguidos (una familia, una bandera) quedan en un solo marcador.
            let emoji = matches!(c, '\u{2190}'..='\u{2BFF}' | '\u{1F000}'..='\u{1FAFF}');
            limpio.push_str(if emoji { "[emoji]" } else { "[?]" });
            faltaba = true;
        }
    }
    limpio
}

/// Parte un texto (ya limpio) en renglones que caben en `ancho`; respeta los saltos de línea y corta palabras que
/// no caben solas.
pub fn renglones(letra: &mut Letra, texto: &str, tam: f32, ancho: f32) -> Vec<String> {
    let mut salida = Vec::new();
    for parrafo in texto.split('\n') {
        let mut linea = String::new();
        for palabra in parrafo.split(' ') {
            let con = if linea.is_empty() {
                palabra.to_string()
            } else {
                format!("{linea} {palabra}")
            };
            if letra.ancho(&con, tam) <= ancho {
                linea = con;
                continue;
            }
            if !linea.is_empty() {
                salida.push(std::mem::take(&mut linea));
            }
            // La palabra sola tampoco cabe (un enlace largo): se corta por letras.
            for c in palabra.chars() {
                let mut prueba = linea.clone();
                prueba.push(c);
                if !linea.is_empty() && letra.ancho(&prueba, tam) > ancho {
                    salida.push(std::mem::take(&mut linea));
                    linea.push(c);
                } else {
                    linea = prueba;
                }
            }
        }
        salida.push(linea);
    }
    salida
}

/// Una foto ya lista para el PDF: JPEG y su tamaño en píxeles.
pub struct Foto {
    pub jpeg: Vec<u8>,
    pub ancho: u32,
    pub alto: u32,
}

/// Lado más largo de una foto dentro del PDF: se ve bien impresa en el tamaño en que va y no pesa de más.
const LADO_FOTO: u32 = 1280;

/// Reduce la foto a un tamaño razonable y la deja en JPEG (lo transparente sobre blanco). `None` si no es una
/// imagen que se pueda leer.
pub fn foto(bytes: &[u8]) -> Option<Foto> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width().max(img.height()) > LADO_FOTO {
        img.resize(LADO_FOTO, LADO_FOTO, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let (ancho, alto) = rgba.dimensions();
    let mut rgb = image::RgbImage::new(ancho, alto);
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = u16::from(p[3]);
        let mezcla = |v: u8| ((u16::from(v) * a + 255 * (255 - a)) / 255) as u8;
        rgb.put_pixel(x, y, image::Rgb([mezcla(p[0]), mezcla(p[1]), mezcla(p[2])]));
    }
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 75)
        .encode_image(&rgb)
        .ok()?;
    Some(Foto { jpeg, ancho, alto })
}

/// Lo que se dibuja en una página. `y` se mide desde arriba (como se lee).
enum Dibujo {
    Texto {
        x: f32,
        y: f32,
        tam: f32,
        negrita: bool,
        gris: f32,
        texto: String,
    },
    Foto {
        cual: usize,
        x: f32,
        y: f32,
        ancho: f32,
        alto: f32,
    },
    Linea {
        y: f32,
    },
}

/// El documento mientras se arma: páginas con lo que llevan y un cursor que baja.
pub struct Documento {
    pub letras: [Letra; 2],
    paginas: Vec<Vec<Dibujo>>,
    fotos: Vec<Foto>,
    /// Dónde va lo siguiente (desde arriba).
    pub y: f32,
}

impl Documento {
    /// Todo el texto puesto, renglón por renglón (para que las pruebas lean lo que dice el PDF).
    #[cfg(test)]
    pub fn texto(&self) -> String {
        self.paginas
            .iter()
            .flatten()
            .filter_map(|d| match d {
                Dibujo::Texto { texto, .. } => Some(texto.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn nuevo(letras: [Letra; 2]) -> Self {
        Self {
            letras,
            paginas: vec![Vec::new()],
            fotos: Vec::new(),
            y: ARRIBA,
        }
    }

    pub fn ancho_util() -> f32 {
        ANCHO - 2.0 * MARGEN
    }

    pub fn paginas(&self) -> usize {
        self.paginas.len()
    }

    pub fn nueva_pagina(&mut self) {
        self.paginas.push(Vec::new());
        self.y = ARRIBA;
    }

    /// Si no queda `alto` en la página, pasa a la siguiente.
    pub fn espacio(&mut self, alto: f32) {
        if self.y + alto > ALTO - ABAJO && self.y > ARRIBA {
            self.nueva_pagina();
        }
    }

    fn pagina(&mut self) -> &mut Vec<Dibujo> {
        self.paginas.last_mut().expect("siempre hay una página")
    }

    /// Un renglón ya limpio en (x, y actual), sin mover el cursor.
    pub fn poner(&mut self, x: f32, tam: f32, negrita: bool, gris: f32, texto: String) {
        let y = self.y;
        self.pagina().push(Dibujo::Texto {
            x,
            y,
            tam,
            negrita,
            gris,
            texto,
        });
    }

    /// Un párrafo: se limpia, se parte en renglones y pasa de página si hace falta.
    pub fn parrafo(&mut self, texto: &str, tam: f32, negrita: bool, gris: f32, sangria: f32) {
        let letra = &mut self.letras[usize::from(negrita)];
        let limpio = limpiar(letra, texto);
        let lineas = renglones(letra, &limpio, tam, Self::ancho_util() - sangria);
        let alto = tam * 1.35;
        for l in lineas {
            self.espacio(alto);
            self.y += tam;
            self.poner(MARGEN + sangria, tam, negrita, gris, l);
            self.y += alto - tam;
        }
    }

    /// Un renglón centrado (se corta si no cabe).
    pub fn centrado(&mut self, texto: &str, tam: f32, gris: f32) {
        let letra = &mut self.letras[0];
        let limpio = limpiar(letra, texto);
        let ancho = letra.ancho(&limpio, tam);
        self.espacio(tam * 1.6);
        self.y += tam;
        let x = MARGEN + ((Self::ancho_util() - ancho) / 2.0).max(0.0);
        self.poner(x, tam, false, gris, limpio);
        self.y += tam * 0.6;
    }

    pub fn linea(&mut self) {
        self.espacio(8.0);
        self.y += 4.0;
        let y = self.y;
        self.pagina().push(Dibujo::Linea { y });
        self.y += 4.0;
    }

    /// Una foto con su lado más largo de hasta `lado` puntos, a la izquierda con `sangria`.
    pub fn foto(&mut self, foto: Foto, lado: f32, sangria: f32) {
        let escala = (lado / foto.ancho.max(foto.alto) as f32).min(1.0);
        let (ancho, alto) = (foto.ancho as f32 * escala, foto.alto as f32 * escala);
        self.espacio(alto + 6.0);
        self.y += 3.0;
        let (cual, y) = (self.fotos.len(), self.y);
        self.fotos.push(foto);
        self.pagina().push(Dibujo::Foto {
            cual,
            x: MARGEN + sangria,
            y,
            ancho,
            alto,
        });
        self.y += alto + 3.0;
    }

    /// Encabezado y pie de cada página: `cabeza(n)` arriba (vacío: nada) y `pie(n, total)` abajo.
    pub fn marcar_paginas(
        &mut self,
        cabeza: impl Fn(usize) -> String,
        pie: impl Fn(usize, usize) -> (String, String),
    ) {
        let total = self.paginas.len();
        for n in 0..total {
            let arriba = cabeza(n + 1);
            let (izq, der) = pie(n + 1, total);
            let arriba = limpiar(&mut self.letras[0], &arriba);
            let izq = limpiar(&mut self.letras[0], &izq);
            let der = limpiar(&mut self.letras[0], &der);
            let ancho_der = self.letras[0].ancho(&der, 8.0);
            let p = &mut self.paginas[n];
            if !arriba.is_empty() {
                p.push(Dibujo::Texto {
                    x: MARGEN,
                    y: 38.0,
                    tam: 8.0,
                    negrita: false,
                    gris: 0.45,
                    texto: arriba,
                });
                p.push(Dibujo::Linea { y: 44.0 });
            }
            p.push(Dibujo::Linea { y: ALTO - 44.0 });
            p.push(Dibujo::Texto {
                x: MARGEN,
                y: ALTO - 32.0,
                tam: 8.0,
                negrita: false,
                gris: 0.45,
                texto: izq,
            });
            p.push(Dibujo::Texto {
                x: ANCHO - MARGEN - ancho_der,
                y: ALTO - 32.0,
                tam: 8.0,
                negrita: false,
                gris: 0.45,
                texto: der,
            });
        }
    }

    /// El PDF terminado.
    pub fn terminar(mut self, titulo: &str, programa: &str) -> Result<Vec<u8>> {
        // Las letras que se usan, con su número nuevo en la letra recortada (el 0 es «sin letra»).
        let mut usados: [Vec<(u16, char)>; 2] = [vec![(0, ' ')], vec![(0, ' ')]];
        let mut nuevos: [HashMap<u16, u16>; 2] = [HashMap::from([(0, 0)]), HashMap::from([(0, 0)])];
        for p in &self.paginas {
            for d in p {
                if let Dibujo::Texto { negrita, texto, .. } = d {
                    let i = usize::from(*negrita);
                    for c in texto.chars() {
                        if let Some((g, _)) = self.letras[i].glifo(c) {
                            let siguiente = nuevos[i].len() as u16;
                            nuevos[i].entry(g).or_insert_with(|| {
                                usados[i].push((g, c));
                                siguiente
                            });
                        }
                    }
                }
            }
        }

        let mut pdf = Pdf::new();
        let mut id = Ref::new(1);
        let mut otro = || id.bump();
        let catalogo = otro();
        let arbol = otro();
        let info = otro();
        let paginas: Vec<(Ref, Ref)> = self.paginas.iter().map(|_| (otro(), otro())).collect();
        let fotos: Vec<Ref> = self.fotos.iter().map(|_| otro()).collect();
        let letras: Vec<[Ref; 5]> = (0..2)
            .map(|_| [otro(), otro(), otro(), otro(), otro()])
            .collect();

        pdf.catalog(catalogo).pages(arbol);
        pdf.pages(arbol)
            .kids(paginas.iter().map(|p| p.0))
            .count(paginas.len() as i32);
        pdf.document_info(info)
            .title(TextStr(titulo))
            .creator(TextStr(programa))
            .producer(TextStr(programa));

        for (n, dibujos) in self.paginas.iter().enumerate() {
            let (pagina, contenido) = paginas[n];
            let mut c = Content::new();
            let mut sus_fotos = Vec::new();
            for d in dibujos {
                match d {
                    Dibujo::Texto {
                        x,
                        y,
                        tam,
                        negrita,
                        gris,
                        texto,
                    } => {
                        let i = usize::from(*negrita);
                        let mut bytes = Vec::with_capacity(texto.len() * 2);
                        for ch in texto.chars() {
                            if let Some((g, _)) = self.letras[i].glifo(ch) {
                                bytes.extend_from_slice(&nuevos[i][&g].to_be_bytes());
                            }
                        }
                        c.set_fill_gray(*gris);
                        c.begin_text();
                        c.set_font(Name(if *negrita { b"F2" } else { b"F1" }), *tam);
                        c.next_line(*x, ALTO - *y);
                        c.show(Str(&bytes));
                        c.end_text();
                    }
                    Dibujo::Foto {
                        cual,
                        x,
                        y,
                        ancho,
                        alto,
                    } => {
                        sus_fotos.push(*cual);
                        c.save_state();
                        c.transform([*ancho, 0.0, 0.0, *alto, *x, ALTO - *y - *alto]);
                        let nombre = format!("Im{cual}");
                        c.x_object(Name(nombre.as_bytes()));
                        c.restore_state();
                    }
                    Dibujo::Linea { y } => {
                        c.set_stroke_gray(0.75);
                        c.set_line_width(0.5);
                        c.move_to(MARGEN, ALTO - *y);
                        c.line_to(ANCHO - MARGEN, ALTO - *y);
                        c.stroke();
                    }
                }
            }
            pdf.stream(contenido, &c.finish());
            let mut p = pdf.page(pagina);
            p.media_box(Rect::new(0.0, 0.0, ANCHO, ALTO))
                .parent(arbol)
                .contents(contenido);
            let mut recursos = p.resources();
            recursos
                .fonts()
                .pair(Name(b"F1"), letras[0][0])
                .pair(Name(b"F2"), letras[1][0]);
            let nombres: Vec<String> = sus_fotos.iter().map(|f| format!("Im{f}")).collect();
            let mut x = recursos.x_objects();
            for (f, nombre) in sus_fotos.iter().zip(&nombres) {
                x.pair(Name(nombre.as_bytes()), fotos[*f]);
            }
            x.finish();
            recursos.finish();
            p.finish();
        }

        // Cada foto se suelta apenas pasa al PDF (no quedan dos copias de todas en memoria).
        for (foto, r) in std::mem::take(&mut self.fotos).into_iter().zip(&fotos) {
            let mut x = pdf.image_xobject(*r, &foto.jpeg);
            x.filter(Filter::DctDecode);
            x.width(foto.ancho as i32);
            x.height(foto.alto as i32);
            x.color_space().device_rgb();
            x.bits_per_component(8);
        }

        let sistema = SystemInfo {
            registry: Str(b"Adobe"),
            ordering: Str(b"Identity"),
            supplement: 0,
        };
        for i in 0..2 {
            let [tipo0, cid, descriptor, archivo, mapa] = letras[i];
            let letra = &self.letras[i];
            let cara =
                ttf_parser::Face::parse(&letra.datos, 0).context("la letra no se pudo leer")?;
            let escala = |v: i16| f32::from(v) * 1000.0 / letra.unidades;
            let nombre_ps = cara
                .names()
                .into_iter()
                .find(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME)
                .and_then(|n| n.to_string())
                .filter(|n| n.is_ascii() && !n.is_empty())
                .unwrap_or_else(|| "Letra".into());
            // Las letras recortadas llevan un prefijo de 6 mayúsculas, distinto en cada una.
            let base = format!("TBLRA{}+{}", ['A', 'B'][i], nombre_ps.replace(' ', ""));

            let mut mapa_glifos = subsetter::GlyphRemapper::new();
            for (g, _) in &usados[i] {
                mapa_glifos.remap(*g);
            }
            let recortada = subsetter::subset(&letra.datos, 0, &mapa_glifos)
                .map_err(|e| anyhow::anyhow!("no se pudo recortar la letra: {e:?}"))?;

            pdf.type0_font(tipo0)
                .base_font(Name(base.as_bytes()))
                .encoding_predefined(Name(b"Identity-H"))
                .descendant_font(cid)
                .to_unicode(mapa);
            let mut f = pdf.cid_font(cid);
            f.subtype(CidFontType::Type2)
                .base_font(Name(base.as_bytes()))
                .system_info(sistema)
                .font_descriptor(descriptor)
                .default_width(0.0)
                .cid_to_gid_map_predefined(Name(b"Identity"));
            let anchos: Vec<f32> = usados[i]
                .iter()
                .map(|(g, _)| {
                    f32::from(cara.glyph_hor_advance(ttf_parser::GlyphId(*g)).unwrap_or(0)) * 1000.0
                        / letra.unidades
                })
                .collect();
            f.widths().consecutive(0, anchos);
            f.finish();

            let caja = cara.global_bounding_box();
            let mut flags = FontFlags::NON_SYMBOLIC;
            if i == 1 {
                flags |= FontFlags::FORCE_BOLD;
            }
            pdf.font_descriptor(descriptor)
                .name(Name(base.as_bytes()))
                .flags(flags)
                .bbox(Rect::new(
                    escala(caja.x_min),
                    escala(caja.y_min),
                    escala(caja.x_max),
                    escala(caja.y_max),
                ))
                .italic_angle(0.0)
                .ascent(escala(cara.ascender()))
                .descent(escala(cara.descender()))
                .cap_height(escala(cara.capital_height().unwrap_or(cara.ascender())))
                .stem_v(if i == 1 { 140.0 } else { 80.0 })
                .font_file2(archivo);
            pdf.stream(archivo, &recortada)
                .pair(Name(b"Length1"), recortada.len() as i32);

            let mut cmap = UnicodeCmap::new(Name(b"Tablero-UTF16"), sistema);
            for (n, (_, c)) in usados[i].iter().enumerate().skip(1) {
                cmap.pair(n as u16, *c);
            }
            pdf.cmap(mapa, &cmap.finish());
        }
        Ok(pdf.finish())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn letra() -> Letra {
        letras_de_windows()
            .expect("letra de Windows")
            .into_iter()
            .next()
            .unwrap()
    }

    #[test]
    fn tildes_y_signos_se_quedan_y_los_emojis_cambian_por_un_marcador() {
        let mut l = letra();
        assert_eq!(
            limpiar(&mut l, "¿Mañana? ¡Sí! Ñandú"),
            "¿Mañana? ¡Sí! Ñandú"
        );
        assert_eq!(limpiar(&mut l, "listo 👍🏽 ya"), "listo [emoji] ya");
        assert_eq!(
            limpiar(&mut l, "familia 👨\u{200D}👩\u{200D}👧"),
            "familia [emoji]"
        );
        assert_eq!(limpiar(&mut l, "a\tb\u{0007}c\u{200B}"), "a bc");
        // Los saltos de línea del mensaje se quedan ("\r\n" pasa a "\n") y cada línea es su renglón.
        assert_eq!(limpiar(&mut l, "a\r\nb"), "a\nb");
        let limpio = limpiar(&mut l, "Pendientes:\r\n1. Concreto\n2. Acero");
        assert_eq!(
            renglones(&mut l, &limpio, 10.0, 400.0),
            vec!["Pendientes:", "1. Concreto", "2. Acero"]
        );
    }

    #[test]
    fn un_texto_largo_se_parte_sin_pasarse_del_ancho() {
        let mut l = letra();
        let texto = format!(
            "{} {}\nsegundo párrafo",
            "palabra ".repeat(40),
            "x".repeat(300)
        );
        let r = renglones(&mut l, &texto, 10.0, 200.0);
        assert!(r.len() > 5);
        assert!(r.iter().all(|x| l.ancho(x, 10.0) <= 200.5), "{r:?}");
        assert_eq!(r.last().unwrap(), "segundo párrafo");
        assert_eq!(renglones(&mut l, "", 10.0, 200.0), vec![String::new()]);
    }
}
