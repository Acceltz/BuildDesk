//! Excel (.xlsx, .xlsm, .xlsb, .xls) y hojas de cálculo de OpenDocument (.ods): una tabla por hoja con los valores
//! ya calculados como los guardó Excel (nunca se recalcula ni se corre una macro), fechas legibles y celdas
//! combinadas.

use std::io::Cursor;

use calamine::{DataType, Dimensions, Reader, SheetVisible, Sheets};

use super::{Documento, Hoja, MAX_PARTE, danado};

/// Lo más que se muestra de cada hoja, y de todo el libro.
const MAX_FILAS: u32 = 2000;
const MAX_COLUMNAS: u32 = 60;
const MAX_CELDAS: usize = 300_000;
const MAX_HOJAS: usize = 60;
/// Un .xlsx/.ods cuyas partes, descomprimidas, pasan de esto no se abre (un zip-bomba no se lee). Las hojas de un
/// .xlsx/.xlsb no cuentan: se leen celda por celda y se cortan a las [`MAX_FILAS`]; tienen su propio tope.
const MAX_DESCOMPRIMIDO: u64 = 300 * 1024 * 1024;
const MAX_HOJA_XML: u64 = 200 * 1024 * 1024;
/// Y entre todas las hojas (muchas hojas grandes de puro relleno no ocupan el hilo minutos).
const MAX_HOJAS_XML: u64 = 400 * 1024 * 1024;

pub fn libro(bytes: &[u8]) -> Result<Documento, String> {
    revisar_zip(bytes)?;
    let mut libro = calamine::open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(danado)?;
    // Primero las hojas visibles, como las muestra Excel; las ocultas al final y marcadas.
    let mut nombres: Vec<(String, bool)> = libro
        .sheets_metadata()
        .iter()
        .map(|s| (s.name.clone(), s.visible != SheetVisible::Visible))
        .collect();
    nombres.sort_by_key(|&(_, oculta)| oculta);
    let mut recortado = nombres.len() > MAX_HOJAS;
    nombres.truncate(MAX_HOJAS);
    let mut hojas = Vec::new();
    let mut celdas = 0usize;
    for (nombre, oculta) in nombres {
        let mut h = Armado::default();
        // .xlsx y .xlsb: celda por celda (una hoja con una celda en A1 y otra en XFD1048576 no arma una tabla
        // gigante); en .xlsx, con el formato de cada celda (porcentaje, miles, decimales). .xls y .ods: la hoja
        // entera, con el tope que trae la librería.
        let leida: Result<(), String> = match &mut libro {
            Sheets::Xlsx(x) => match x.worksheet_cells_reader(&nombre) {
                Ok(mut r) => {
                    let formatos: Vec<Option<String>> = r
                        .styles()
                        .iter()
                        .map(|s| s.number_format.as_ref().map(|n| n.format_code.clone()))
                        .collect();
                    celda_por_celda(&mut h, &mut celdas, || {
                        Ok(r.next_cell_with_style_id().map_err(danado)?.map(|(c, s)| {
                            let (f, col) = c.get_position();
                            let formato = formatos.get(s).and_then(|f| f.as_deref());
                            (f, col, texto(c.get_value(), formato))
                        }))
                    })
                }
                Err(e) => Err(danado(e)),
            },
            Sheets::Xlsb(x) => match x.worksheet_cells_reader(&nombre) {
                Ok(mut r) => celda_por_celda(&mut h, &mut celdas, || {
                    Ok(r.next_cell().map_err(danado)?.map(|c| {
                        let (f, col) = c.get_position();
                        (f, col, texto(c.get_value(), None))
                    }))
                }),
                Err(e) => Err(danado(e)),
            },
            otro => otro.worksheet_range(&nombre).map_err(danado).map(|rango| {
                let (f0, c0) = rango.start().unwrap_or((0, 0));
                for (f, c, v) in rango.used_cells() {
                    if !h.poner(f0 + f as u32, c0 + c as u32, texto(v, None), &mut celdas) {
                        break;
                    }
                }
            }),
        };
        let combinadas = match &mut libro {
            // Buscarlas recorre la hoja entera: si ya se acabó el tiempo, no.
            _ if super::vencido() => vec![],
            Sheets::Xlsx(x) => x.merge_cells_by_sheet_name(&nombre).unwrap_or_default(),
            Sheets::Xls(x) => x.merge_cells_by_sheet_name(&nombre).unwrap_or_default(),
            _ => vec![],
        };
        let mut hoja = h.hoja(if oculta {
            format!("{nombre} (oculta)")
        } else {
            nombre
        });
        if leida.is_err() && hoja.filas.is_empty() {
            hoja.filas = vec![vec!["(Esta hoja no se pudo leer.)".into()]];
        }
        hoja.combinadas = combinadas_que_se_ven(&combinadas);
        hojas.push(hoja);
        // Se acabó el tiempo: las hojas que siguen no se leen (y se avisa que el libro sigue).
        if super::vencido() {
            recortado = true;
            break;
        }
    }
    if hojas.is_empty() {
        return Err(danado("libro sin hojas"));
    }
    recortado |= celdas >= MAX_CELDAS;
    Ok(Documento::Hojas { hojas, recortado })
}

/// Las celdas combinadas como `[fila, columna, filas, columnas]`: solo las bien hechas (en un .xls dañado o armado
/// pueden venir al revés), recortadas a lo que se muestra, y con tope de celdas tapadas entre todas (la pantalla
/// recorre cada una).
fn combinadas_que_se_ven(dims: &[Dimensions]) -> Vec<[u32; 4]> {
    let mut tapadas = 0usize;
    let mut v = Vec::new();
    for d in dims {
        let ((f0, c0), (f1, c1)) = (d.start, d.end);
        if f1 < f0 || c1 < c0 || f0 >= MAX_FILAS || c0 >= MAX_COLUMNAS {
            continue;
        }
        let nf = f1.min(MAX_FILAS - 1) - f0 + 1;
        let nc = c1.min(MAX_COLUMNAS - 1) - c0 + 1;
        tapadas += nf as usize * nc as usize;
        if tapadas > MAX_CELDAS {
            break;
        }
        v.push([f0, c0, nf, nc]);
    }
    v
}

/// Antes de dárselo a la librería: si es un zip (.xlsx, .xlsb, .ods), que lo que dice traer descomprimido no sea
/// desmedido (ver [`tamanos_aceptables`]).
fn revisar_zip(bytes: &[u8]) -> Result<(), String> {
    if !bytes.starts_with(b"PK") {
        return Ok(());
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(danado)?;
    let mut partes = Vec::new();
    for i in 0..zip.len() {
        let e = zip.by_index_raw(i).map_err(danado)?;
        let hoja = e
            .name()
            .is_ok_and(|n| n.to_lowercase().starts_with("xl/worksheets/"));
        partes.push((hoja, e.size()));
    }
    if tamanos_aceptables(&partes) {
        Ok(())
    } else {
        Err("Este libro de Excel es muy grande para verlo aquí.".into())
    }
}

/// Las partes de un libro (si es una hoja, y cuánto dice pesar descomprimida): ninguna pasa de [`MAX_PARTE`] (las
/// cadenas compartidas y los estilos se leen enteros), ni todas juntas de [`MAX_DESCOMPRIMIDO`]; las hojas, de
/// [`MAX_HOJA_XML`] cada una y [`MAX_HOJAS_XML`] entre todas.
fn tamanos_aceptables(partes: &[(bool, u64)]) -> bool {
    let (mut hojas, mut resto) = (0u64, 0u64);
    for &(hoja, tamano) in partes {
        if tamano > if hoja { MAX_HOJA_XML } else { MAX_PARTE } {
            return false;
        }
        if hoja {
            hojas = hojas.saturating_add(tamano);
        } else {
            resto = resto.saturating_add(tamano);
        }
    }
    hojas <= MAX_HOJAS_XML && resto <= MAX_DESCOMPRIMIDO
}

/// Las celdas de una hoja, una por una (fila, columna y lo que se ve), hasta que no quepan más.
fn celda_por_celda<E>(
    h: &mut Armado,
    celdas: &mut usize,
    mut siguiente: impl FnMut() -> Result<Option<(u32, u32, String)>, E>,
) -> Result<(), E> {
    while let Some((f, col, valor)) = siguiente()? {
        if super::vencido() || !h.poner(f, col, valor, celdas) {
            break;
        }
    }
    Ok(())
}

#[derive(Default)]
struct Armado {
    filas: Vec<Vec<String>>,
    recortado: bool,
}

impl Armado {
    /// `false`: ya no cabe más (se deja de leer la hoja).
    fn poner(&mut self, f: u32, c: u32, valor: String, celdas: &mut usize) -> bool {
        if f >= MAX_FILAS || *celdas >= MAX_CELDAS {
            self.recortado = true;
            // Las celdas llegan fila por fila: de aquí en adelante ya no cabe ninguna.
            return false;
        }
        if c >= MAX_COLUMNAS {
            self.recortado |= !valor.is_empty();
            return true;
        }
        if valor.is_empty() {
            return true;
        }
        let (f, c) = (f as usize, c as usize);
        if self.filas.len() <= f {
            self.filas.resize_with(f + 1, Vec::new);
        }
        let fila = &mut self.filas[f];
        if fila.len() <= c {
            fila.resize(c + 1, String::new());
        }
        fila[c] = valor;
        *celdas += 1;
        true
    }

    fn hoja(self, nombre: String) -> Hoja {
        Hoja {
            nombre,
            filas: self.filas,
            combinadas: vec![],
            recortado: self.recortado,
        }
    }
}

/// Un valor como se lee en pantalla: números con coma decimal (como en Colombia) y con el formato de la celda si
/// se conoce (`formato`, el código de Excel: «0,00 %», «#.##0»), fechas día/mes/año, horas solas como hora.
fn texto<T: DataType>(v: &T, formato: Option<&str>) -> String {
    if let Some(d) = v.get_datetime() {
        if d.is_duration() {
            let s = (d.as_f64() * 86_400.0).round() as i64;
            return format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60);
        }
        // Una celda con formato de hora (7:00) guarda solo la fracción del día.
        if (0.0..1.0).contains(&d.as_f64()) {
            return d
                .as_datetime()
                .map(|f| f.format("%H:%M").to_string())
                .unwrap_or_default();
        }
        return match d.as_datetime() {
            Some(f) if f.time() == chrono::NaiveTime::MIN => f.format("%d/%m/%Y").to_string(),
            Some(f) => f.format("%d/%m/%Y %H:%M").to_string(),
            None => d.as_f64().to_string(),
        };
    }
    // Fechas y horas de LibreOffice (.ods) y de algunos .xlsx: vienen como texto ISO (2026-12-16, PT07H00M00S).
    if let Some(iso) = v.get_datetime_iso() {
        return match v.as_datetime() {
            Some(f) if f.time() == chrono::NaiveTime::MIN => f.format("%d/%m/%Y").to_string(),
            Some(f) => f.format("%d/%m/%Y %H:%M").to_string(),
            None => v
                .as_date()
                .map(|d| d.format("%d/%m/%Y").to_string())
                .unwrap_or_else(|| iso.to_string()),
        };
    }
    if let Some(iso) = v.get_duration_iso() {
        return v
            .as_time()
            .map(|t| t.format("%H:%M").to_string())
            .unwrap_or_else(|| iso.to_string());
    }
    let x = v.get_int().map(|i| i as f64).or_else(|| v.get_float());
    if let Some(x) = x {
        if let Some(con) = formato.and_then(|f| con_formato(x, f)) {
            return con;
        }
        return match v.get_int() {
            Some(i) => i.to_string(),
            None => numero(x),
        };
    }
    if let Some(b) = v.get_bool() {
        return if b { "VERDADERO" } else { "FALSO" }.into();
    }
    if let Some(e) = v.get_error() {
        return e.to_string();
    }
    v.as_string().unwrap_or_default()
}

/// Como lo muestra Excel en «General»: hasta 10 decimales, sin ceros de más, con coma decimal.
fn numero(x: f64) -> String {
    if !x.is_finite() {
        return x.to_string();
    }
    if x.abs() >= 1e15 || (x != 0.0 && x.abs() < 1e-9) {
        return format!("{x:e}").replace('.', ",");
    }
    let s = format!("{x:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    let s = if s == "-0" { "0" } else { s };
    s.replace('.', ",")
}

/// Un número con el formato de Excel de la celda, en lo que importa para leerlo: porcentaje, separador de miles,
/// cantidad de decimales y los símbolos de antes y después ($, «und»). Con coma decimal y punto de miles, como en
/// Colombia. `None` si el formato es otro (General, científico, texto, fecha): se muestra como en «General».
fn con_formato(x: f64, formato: &str) -> Option<String> {
    if !x.is_finite() {
        return None;
    }
    // Las secciones: positivo; negativo; cero. El negativo de la segunda sección va sin el signo.
    let secciones = secciones(formato);
    let (k, x) = match secciones.len() {
        2.. if x < 0.0 => (1, -x),
        3.. if x == 0.0 => (2, x),
        _ => (0, x),
    };
    // Lo que no es parte del número va antes o después de él.
    let (mut antes, mut despues, mut patron) = (String::new(), String::new(), String::new());
    let mut cs = secciones[k].chars();
    while let Some(c) = cs.next() {
        let lado = if patron.is_empty() {
            &mut antes
        } else {
            &mut despues
        };
        match c {
            '"' => lado.extend(cs.by_ref().take_while(|&c| c != '"')),
            '[' => {
                let t: String = cs.by_ref().take_while(|&c| c != ']').collect();
                // [$$-240A]: el símbolo de moneda; [Rojo], [>100]: nada.
                if let Some(moneda) = t.strip_prefix('$') {
                    lado.push_str(moneda.split('-').next().unwrap_or(""));
                }
            }
            '\\' => lado.extend(cs.next()),
            // Relleno y espacio del ancho de una letra: nada.
            '_' | '*' => {
                cs.next();
            }
            '0' | '#' | '?' | '.' | ',' => {
                // Algo en medio del número (raro): mejor como en «General».
                if !despues.is_empty() {
                    return None;
                }
                patron.push(c);
            }
            // Científico, texto, fechas y horas, fracciones: como en «General».
            '@' | '/' => return None,
            c if c.is_ascii_alphabetic() => return None,
            c => lado.push(c),
        }
    }
    if !patron.contains(['0', '#', '?']) {
        // La sección del cero o del negativo puede ser solo un signo («-» en los formatos de contabilidad).
        let solo = antes.trim();
        return (k > 0 && !solo.is_empty()).then(|| solo.to_string());
    }
    let porcentaje = antes.contains('%') || despues.contains('%');
    let (entera, decimal) = patron.split_once('.').unwrap_or((&patron, ""));
    let decimales = decimal
        .chars()
        .filter(|c| matches!(c, '0' | '#' | '?'))
        .count()
        .min(10);
    let miles = entera.trim_end_matches(',').contains(',');
    let mut x = if porcentaje { x * 100.0 } else { x };
    // «#,##0,» (en Excel en español se ve «#.##0.»): en miles.
    if !porcentaje {
        let escala = entera.len() - entera.trim_end_matches(',').len();
        x /= 1000f64.powi(escala as i32);
    }
    // Redondeo como Excel (la mitad hacia arriba), no al par.
    let factor = 10f64.powi(decimales as i32);
    let redondo = (x.abs() * factor).round() / factor;
    let s = format!("{redondo:.decimales$}");
    let (ent, dec) = s.split_once('.').unwrap_or((&s, ""));
    let mut numero = String::new();
    for (i, c) in ent.chars().enumerate() {
        if miles && i > 0 && (ent.len() - i) % 3 == 0 {
            numero.push('.');
        }
        numero.push(c);
    }
    // Los ceros de más a la derecha se quitan donde el formato los deja opcionales («#»).
    let mut dec = dec.to_string();
    for _ in 0..decimal.chars().rev().take_while(|&c| c == '#').count() {
        if dec.ends_with('0') {
            dec.pop();
        }
    }
    if !dec.is_empty() {
        numero = format!("{numero},{dec}");
    }
    let signo = if x < 0.0 && redondo != 0.0 { "-" } else { "" };
    Some(
        format!("{signo}{antes}{numero}{despues}")
            .trim()
            .to_string(),
    )
}

/// Las secciones de un formato (separadas por `;` fuera de comillas).
fn secciones(formato: &str) -> Vec<&str> {
    let mut v = Vec::new();
    let (mut ini, mut comillas) = (0, false);
    for (i, c) in formato.char_indices() {
        match c {
            '"' => comillas = !comillas,
            ';' if !comillas => {
                v.push(&formato[ini..i]);
                ini = i + 1;
            }
            _ => {}
        }
    }
    v.push(&formato[ini..]);
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn numeros_como_en_excel() {
        assert_eq!(numero(3.0), "3");
        assert_eq!(numero(0.1 + 0.2), "0,3");
        assert_eq!(numero(-1234.5), "-1234,5");
        assert_eq!(numero(1e20), "1e20");
    }

    #[test]
    fn numeros_con_su_formato() {
        assert_eq!(con_formato(0.8534, "0.00%").as_deref(), Some("85,34%"));
        assert_eq!(con_formato(0.85, "0%").as_deref(), Some("85%"));
        assert_eq!(
            con_formato(1234567890.5, "\"$\" #,##0").as_deref(),
            Some("$ 1.234.567.891")
        );
        assert_eq!(
            con_formato(-1234.5, "[$$-240A]\\ #,##0.00").as_deref(),
            Some("-$ 1.234,50")
        );
        assert_eq!(
            con_formato(-1234.5, "#,##0;(#,##0)").as_deref(),
            Some("(1.235)")
        );
        assert_eq!(
            con_formato(0.0, "_-* #,##0_-;-* #,##0_-;_-* \"-\"_-;_-@_-").as_deref(),
            Some("-")
        );
        assert_eq!(
            con_formato(12.5, "0.00 \"m³\"").as_deref(),
            Some("12,50 m³")
        );
        assert_eq!(con_formato(3.0, "0.0#").as_deref(), Some("3,0"));
        assert_eq!(con_formato(3.0, "General"), None);
        assert_eq!(con_formato(3.0, "0.00E+00"), None);
        assert_eq!(con_formato(46371.0, "dd/mm/yyyy"), None);
        assert_eq!(con_formato(3.0, "@"), None);
    }

    #[test]
    fn libros_con_hojas_enormes_no_se_leen() {
        const MB: u64 = 1024 * 1024;
        assert!(tamanos_aceptables(&[
            (true, 150 * MB),
            (true, 150 * MB),
            (false, 30 * MB)
        ]));
        // Una hoja sola de más de 200 MB, o entre todas más de 400 MB.
        assert!(!tamanos_aceptables(&[(true, 201 * MB)]));
        assert!(!tamanos_aceptables(&[(true, 150 * MB); 3]));
        // Una parte que se lee entera, de más de 40 MB.
        assert!(!tamanos_aceptables(&[(false, 41 * MB)]));
        assert!(!tamanos_aceptables(&[(false, 39 * MB); 8]));
    }

    #[test]
    fn combinadas_al_reves_o_sin_fin_no_traban_la_pantalla() {
        let d = |f0, c0, f1, c1| Dimensions {
            start: (f0, c0),
            end: (f1, c1),
        };
        // Al revés (.xls dañado): no se toma. Más allá de lo que se ve: se recorta.
        assert_eq!(
            combinadas_que_se_ven(&[d(5, 0, 0, 2), d(0, 3, 0, 1), d(1, 1, 9999, 9999)]),
            vec![[1, 1, 1999, 59]]
        );
        // Miles de combinadas que tapan toda la hoja: hasta el tope de celdas.
        let muchas = vec![d(0, 0, 1999, 59); 10_000];
        let v = combinadas_que_se_ven(&muchas);
        let tapadas: usize = v.iter().map(|c| (c[2] * c[3]) as usize).sum();
        assert!(tapadas <= MAX_CELDAS && !v.is_empty());
    }
}
