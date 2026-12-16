//! Excel (.xlsx, .xlsm, .xlsb, .xls) y hojas de cálculo de OpenDocument (.ods): una tabla por hoja con los valores
//! ya calculados como los guardó Excel (nunca se recalcula ni se corre una macro), fechas legibles y celdas
//! combinadas.

use std::io::Cursor;

use calamine::{Cell, DataRef, DataType, Reader, Sheets};

use super::{Documento, Hoja, MAX_PARTE, danado};

/// Lo más que se muestra de cada hoja, y de todo el libro.
const MAX_FILAS: u32 = 2000;
const MAX_COLUMNAS: u32 = 60;
const MAX_CELDAS: usize = 300_000;
const MAX_HOJAS: usize = 60;
/// Un .xlsx/.ods cuyas partes, descomprimidas, pasan de esto no se abre (un zip-bomba no se lee).
const MAX_DESCOMPRIMIDO: u64 = 300 * 1024 * 1024;

pub fn libro(bytes: &[u8]) -> Result<Documento, String> {
    revisar_zip(bytes)?;
    let mut libro =
        calamine::open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(danado)?;
    let nombres: Vec<String> = libro.sheet_names().into_iter().take(MAX_HOJAS).collect();
    let mut hojas = Vec::new();
    let mut celdas = 0usize;
    for nombre in nombres {
        let mut h = Armado::default();
        // .xlsx y .xlsb: celda por celda (una hoja con una celda en A1 y otra en XFD1048576 no arma una tabla
        // gigante). .xls y .ods: la hoja entera, con el tope que trae la librería.
        let leida: Result<(), String> = match &mut libro {
            Sheets::Xlsx(x) => match x.worksheet_cells_reader(&nombre) {
                Ok(mut r) => celda_por_celda(&mut h, &mut celdas, || r.next_cell().map_err(danado)),
                Err(e) => Err(danado(e)),
            },
            Sheets::Xlsb(x) => match x.worksheet_cells_reader(&nombre) {
                Ok(mut r) => celda_por_celda(&mut h, &mut celdas, || r.next_cell().map_err(danado)),
                Err(e) => Err(danado(e)),
            },
            otro => otro.worksheet_range(&nombre).map_err(danado).map(|rango| {
                let (f0, c0) = rango.start().unwrap_or((0, 0));
                for (f, c, v) in rango.used_cells() {
                    if !h.poner(f0 + f as u32, c0 + c as u32, texto(v), &mut celdas) {
                        break;
                    }
                }
            }),
        };
        let combinadas = match &mut libro {
            Sheets::Xlsx(x) => x.merge_cells_by_sheet_name(&nombre).unwrap_or_default(),
            Sheets::Xls(x) => x.merge_cells_by_sheet_name(&nombre).unwrap_or_default(),
            _ => vec![],
        };
        let mut hoja = h.hoja(nombre);
        if leida.is_err() && hoja.filas.is_empty() {
            hoja.filas = vec![vec!["(Esta hoja no se pudo leer.)".into()]];
        }
        hoja.combinadas = combinadas
            .iter()
            .filter(|d| d.start.0 < MAX_FILAS && d.start.1 < MAX_COLUMNAS)
            .map(|d| {
                [
                    d.start.0,
                    d.start.1,
                    (d.end.0.min(MAX_FILAS - 1) - d.start.0) + 1,
                    (d.end.1.min(MAX_COLUMNAS - 1) - d.start.1) + 1,
                ]
            })
            .collect();
        hojas.push(hoja);
    }
    if hojas.is_empty() {
        return Err(danado("libro sin hojas"));
    }
    Ok(Documento::Hojas { hojas })
}

/// Antes de dárselo a la librería: si es un zip (.xlsx, .xlsb, .ods), que lo que dice traer descomprimido no sea
/// desmedido, y ninguna parte pase de [`MAX_PARTE`] (las cadenas compartidas se leen enteras).
fn revisar_zip(bytes: &[u8]) -> Result<(), String> {
    if !bytes.starts_with(b"PK") {
        return Ok(());
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(danado)?;
    let mut total = 0u64;
    for i in 0..zip.len() {
        let e = zip.by_index_raw(i).map_err(danado)?;
        if e.size() > MAX_PARTE {
            return Err("Este libro de Excel es muy grande para verlo aquí.".into());
        }
        total += e.size();
    }
    if total > MAX_DESCOMPRIMIDO {
        return Err("Este libro de Excel es muy grande para verlo aquí.".into());
    }
    Ok(())
}

fn celda_por_celda<'a, E>(
    h: &mut Armado,
    celdas: &mut usize,
    mut siguiente: impl FnMut() -> Result<Option<Cell<DataRef<'a>>>, E>,
) -> Result<(), E> {
    while let Some(c) = siguiente()? {
        let (f, col) = c.get_position();
        if !h.poner(f, col, texto(c.get_value()), celdas) {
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

/// Un valor como se lee en pantalla: números con coma decimal (como en Colombia), fechas día/mes/año.
fn texto<T: DataType>(v: &T) -> String {
    if let Some(d) = v.get_datetime() {
        if d.is_duration() {
            let s = (d.as_f64() * 86_400.0).round() as i64;
            return format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60);
        }
        return match d.as_datetime() {
            Some(f) if f.time() == chrono::NaiveTime::MIN => f.format("%d/%m/%Y").to_string(),
            Some(f) => f.format("%d/%m/%Y %H:%M").to_string(),
            None => d.as_f64().to_string(),
        };
    }
    if let Some(i) = v.get_int() {
        return i.to_string();
    }
    if let Some(x) = v.get_float() {
        return numero(x);
    }
    if let Some(b) = v.get_bool() {
        return if b { "VERDADERO" } else { "FALSO" }.into();
    }
    if let Some(e) = v.get_error() {
        return format!("#{e:?}").to_uppercase();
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

#[cfg(test)]
mod pruebas {
    use super::numero;

    #[test]
    fn numeros_como_en_excel() {
        assert_eq!(numero(3.0), "3");
        assert_eq!(numero(0.1 + 0.2), "0,3");
        assert_eq!(numero(-1234.5), "-1234,5");
        assert_eq!(numero(1e20), "1e20");
    }
}
