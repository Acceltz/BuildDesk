//! Exportar (paso 4.3c): el correo y WhatsApp, cada uno en su carpeta (`datos\exportes\`), para pasarlos a la
//! app completa. Solo lo de trabajo, lo mismo que ve Claude (vistas `claude_correos` y `claude_chats`): lo
//! personal y lo sin decidir no salen. Cada tabla va en un CSV separado por «;» y en UTF-8 con BOM (Excel en
//! español lo abre con sus tildes; PostgreSQL con `COPY … CSV HEADER DELIMITER ';'`), y los archivos en
//! `archivos\` con la misma ruta que dice la tabla. Las claves de las cuentas no salen.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};
use nucleo::carpeta::Carpeta;
use serde::Serialize;
use sqlx::{AssertSqlSafe, Column, Executor, Row, SqlSafeStr, SqlitePool, Statement};

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Que {
    Correo,
    Whatsapp,
}

/// Lo que quedó: la carpeta (relativa a la de datos), cuántas filas tiene cada tabla y los archivos.
#[derive(Debug, Serialize)]
pub struct Exportado {
    pub carpeta: String,
    pub tablas: Vec<(String, usize)>,
    pub archivos: usize,
    /// Archivos que la tabla nombra pero no están en la carpeta de datos.
    pub faltan: usize,
}

const CORREOS: &str = "SELECT id FROM claude_correos WHERE organizacion_id = ?1";
const CHATS: &str = "SELECT id FROM claude_chats WHERE organizacion_id = ?1";

/// Cada tabla con lo que lleva. `?1` es la organización.
fn tablas(que: Que) -> Vec<(&'static str, String)> {
    let comunes = [
        (
            "contratos",
            "SELECT * FROM contratos WHERE organizacion_id = ?1".to_owned(),
        ),
        (
            "empresas",
            "SELECT * FROM empresas WHERE organizacion_id = ?1".into(),
        ),
        (
            "etiquetas",
            "SELECT * FROM etiquetas WHERE organizacion_id = ?1".into(),
        ),
    ];
    let mut t: Vec<(&'static str, String)> = match que {
        Que::Correo => vec![
            ("correos", "SELECT * FROM claude_correos WHERE organizacion_id = ?1".into()),
            ("adjuntos", format!("SELECT * FROM adjuntos WHERE organizacion_id = ?1 AND correo_id IN ({CORREOS})")),
            ("correo_copias", format!("SELECT * FROM correo_copias WHERE organizacion_id = ?1 AND correo_id IN ({CORREOS})")),
            // Las cuentas de esos correos, sin la columna de la clave.
            ("cuentas_correo", format!("SELECT id, organizacion_id, direccion, proveedor, servidor, puerto, usuario, empresa_id,
                     contrato_id, estado, ultima_sincronizacion, creada FROM cuentas_correo WHERE organizacion_id = ?1
                     AND id IN (SELECT cuenta_id FROM correo_copias WHERE organizacion_id = ?1 AND correo_id IN ({CORREOS}))")),
            ("plazos", format!("SELECT * FROM plazos WHERE organizacion_id = ?1 AND origen_tipo = 'correo' AND origen_id IN ({CORREOS})")),
            ("preguntas", format!("SELECT * FROM preguntas WHERE organizacion_id = ?1 AND objeto_tipo = 'correo' AND objeto_id IN ({CORREOS})")),
            // Solo las que llevan a un contrato (las de prioridad pueden ser de lo personal).
            ("reglas", "SELECT * FROM reglas WHERE organizacion_id = ?1 AND contrato_id IS NOT NULL".into()),
            ("etiquetados", format!("SELECT * FROM etiquetados WHERE organizacion_id = ?1 AND objeto_tipo = 'correo' AND objeto_id IN ({CORREOS})")),
            // Las fichas de quien escribe esos correos, las de quien los tiene a cargo y su equipo.
            ("personas", "SELECT * FROM personas p WHERE organizacion_id = ?1 AND (equipo = 1
                     OR id IN (SELECT a_cargo FROM claude_correos WHERE organizacion_id = ?1)
                     OR id IN (SELECT persona_id FROM persona_contactos WHERE organizacion_id = ?1 AND tipo = 'correo'
                               AND valor IN (SELECT LOWER(remitente) FROM claude_correos WHERE organizacion_id = ?1)))".into()),
            ("persona_contactos", "SELECT * FROM persona_contactos WHERE organizacion_id = ?1 AND tipo = 'correo'
                     AND valor IN (SELECT LOWER(remitente) FROM claude_correos WHERE organizacion_id = ?1)".into()),
        ],
        Que::Whatsapp => vec![
            ("wa_chats", "SELECT * FROM claude_chats WHERE organizacion_id = ?1".into()),
            ("wa_mensajes", format!("SELECT * FROM wa_mensajes WHERE organizacion_id = ?1 AND chat_id IN ({CHATS})")),
            ("wa_adjuntos", format!("SELECT a.* FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id
                     WHERE a.organizacion_id = ?1 AND m.chat_id IN ({CHATS})")),
            ("wa_cuentas", "SELECT * FROM wa_cuentas WHERE organizacion_id = ?1".into()),
            ("etiquetados", format!("SELECT * FROM etiquetados WHERE organizacion_id = ?1 AND objeto_tipo = 'wa_chat' AND objeto_id IN ({CHATS})")),
            // Las fichas de quien escribe en esos chats y su equipo.
            ("personas", format!("SELECT * FROM personas WHERE organizacion_id = ?1 AND (equipo = 1
                     OR id IN (SELECT persona_id FROM persona_contactos WHERE organizacion_id = ?1 AND tipo = 'wa'
                               AND valor IN (SELECT remitente FROM wa_mensajes WHERE organizacion_id = ?1 AND chat_id IN ({CHATS}))))")),
            ("persona_contactos", format!("SELECT * FROM persona_contactos WHERE organizacion_id = ?1 AND tipo = 'wa'
                     AND valor IN (SELECT remitente FROM wa_mensajes WHERE organizacion_id = ?1 AND chat_id IN ({CHATS}))")),
        ],
    };
    t.extend(comunes);
    t
}

/// Los archivos que van con lo exportado (rutas relativas a la carpeta de datos).
fn archivos(que: Que) -> String {
    match que {
        Que::Correo => format!(
            "SELECT ruta_eml FROM claude_correos WHERE organizacion_id = ?1
             UNION SELECT ruta FROM adjuntos WHERE organizacion_id = ?1 AND correo_id IN ({CORREOS})"
        ),
        Que::Whatsapp => format!(
            "SELECT DISTINCT a.ruta FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id
             WHERE a.organizacion_id = ?1 AND a.huella IS NOT NULL AND m.chat_id IN ({CHATS})"
        ),
    }
}

/// Exporta todo de una vez (una sola lectura de la base, así las tablas cuadran entre ellas aunque el servicio
/// esté guardando).
pub async fn exportar(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    org: &str,
    que: Que,
) -> Result<Exportado> {
    let nombre = format!(
        "{} {}",
        chrono::Local::now().format("%Y-%m-%d %H%M%S"),
        match que {
            Que::Correo => "correo",
            Que::Whatsapp => "whatsapp",
        }
    );
    let relativa = Path::new("exportes").join(&nombre);
    let destino = carpeta.raiz().join(&relativa);
    fs::create_dir_all(&destino)
        .with_context(|| format!("no se pudo crear {}", destino.display()))?;

    let mut tx = pool.begin().await?;
    let mut hechas = Vec::new();
    // Las consultas son las de este archivo (nada que escriba el usuario).
    for (tabla, sql) in tablas(que) {
        let columnas: Vec<String> = (&mut *tx)
            .prepare(AssertSqlSafe(sql.clone()).into_sql_str())
            .await?
            .columns()
            .iter()
            .map(|c| c.name().to_owned())
            .collect();
        let filas = sqlx::query(AssertSqlSafe(sql))
            .bind(org)
            .fetch_all(&mut *tx)
            .await?;
        let mut csv = BufWriter::new(File::create(destino.join(format!("{tabla}.csv")))?);
        csv.write_all("\u{feff}".as_bytes())?;
        linea(&mut csv, columnas.iter().map(|c| Some(c.as_str())))?;
        for f in &filas {
            let valores: Vec<Option<String>> = (0..columnas.len())
                // Sin mirar el tipo: SQLite da el número como texto.
                .map(|i| f.try_get_unchecked::<Option<String>, _>(i))
                .collect::<Result<_, _>>()?;
            linea(&mut csv, valores.iter().map(Option::as_deref))?;
        }
        csv.flush()?;
        hechas.push((tabla.to_owned(), filas.len()));
    }
    let rutas: Vec<String> = sqlx::query_scalar(AssertSqlSafe(archivos(que)))
        .bind(org)
        .fetch_all(&mut *tx)
        .await?;
    tx.commit().await?;

    let (mut copiados, mut faltan) = (0, 0);
    for ruta in rutas {
        match llevar(carpeta.raiz(), &destino.join("archivos"), &ruta) {
            Ok(()) => copiados += 1,
            Err(_) => faltan += 1,
        }
    }
    fs::write(
        destino.join("LEEME.txt"),
        leeme(que, &hechas, copiados, faltan),
    )?;
    Ok(Exportado {
        carpeta: relativa.display().to_string(),
        tablas: hechas,
        archivos: copiados,
        faltan,
    })
}

/// Una fila del CSV: todo entre comillas; vacío sin comillas es «nada» (NULL en PostgreSQL).
fn linea<'a>(
    out: &mut impl Write,
    valores: impl Iterator<Item = Option<&'a str>>,
) -> std::io::Result<()> {
    let campos: Vec<String> = valores
        .map(|v| {
            v.map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
                .unwrap_or_default()
        })
        .collect();
    write!(out, "{}\r\n", campos.join(";"))
}

/// Copia el archivo a la exportación (una copia, no un enlace: lo que se cambie allá no toca el original). Solo
/// rutas que se quedan dentro de la carpeta de datos.
/// La ruta de un archivo de la base, dentro de la carpeta de datos: solo si no se sale de ella (nada de «..», de
/// letras de disco ni de rutas completas). La usan el exportar y el PDF de un chat (paso 4.7a).
pub(crate) fn dentro_de(raiz: &Path, ruta: &str) -> Option<PathBuf> {
    let ruta = Path::new(ruta);
    ruta.components()
        .all(|c| matches!(c, Component::Normal(_)))
        .then(|| raiz.join(ruta))
}

fn llevar(raiz: &Path, archivos: &Path, ruta: &str) -> std::io::Result<()> {
    let Some(origen) = dentro_de(raiz, ruta) else {
        return Err(std::io::Error::other("ruta fuera de la carpeta de datos"));
    };
    let copia = archivos.join(ruta);
    if copia.exists() {
        return Ok(());
    }
    fs::create_dir_all(copia.parent().unwrap_or(archivos))?;
    fs::copy(&origen, &copia).map(drop)
}

fn leeme(que: Que, tablas: &[(String, usize)], archivos: usize, faltan: usize) -> String {
    let lista: String = tablas
        .iter()
        .map(|(t, n)| format!("  {t}.csv: {n} filas\r\n"))
        .collect();
    format!(
        "Exportado del Tablero de obras el {}: {} (solo lo de trabajo; lo personal no sale).\r\n\r\n\
         Tablas (abren en Excel; separadas por punto y coma, UTF-8):\r\n{lista}\r\n\
         Archivos: {archivos} en la carpeta «archivos», con la misma ruta que dicen las tablas.{}\r\n\r\n\
         Para mirarlas en Excel es mejor abrirlas con Datos → Desde texto/CSV (así un texto que empiece con «=»\r\n\
         no se vuelve fórmula).\r\n\
         Para PostgreSQL: COPY tabla FROM 'tabla.csv' WITH (FORMAT csv, HEADER, DELIMITER ';');\r\n\
         Esta carpeta se puede borrar cuando ya no se necesite: no afecta al Tablero.\r\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M"),
        match que {
            Que::Correo => "el correo",
            Que::Whatsapp => "WhatsApp",
        },
        if faltan > 0 {
            format!(" Faltan {faltan} que la base nombra pero no están en la carpeta de datos.")
        } else {
            String::new()
        }
    )
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_csv_lleva_comillas_y_nada_queda_vacio() {
        let mut out = Vec::new();
        linea(
            &mut out,
            [Some("a;b"), None, Some("dijo \"sí\"\nfin")].into_iter(),
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "\"a;b\";;\"dijo \"\"sí\"\"\nfin\"\r\n"
        );
    }

    #[test]
    fn un_archivo_no_se_sale_de_la_carpeta() {
        let tmp = tempfile::tempdir().unwrap();
        let datos = tmp.path().join("datos");
        fs::create_dir_all(datos.join("correo")).unwrap();
        fs::write(tmp.path().join("secreto.txt"), "x").unwrap();
        fs::write(datos.join("correo/a.eml"), "hola").unwrap();
        let destino = tmp.path().join("exp");
        assert!(llevar(&datos, &destino, "../secreto.txt").is_err());
        // La misma guarda la usa el PDF de un chat.
        assert!(dentro_de(&datos, "correo/../../secreto.txt").is_none());
        assert!(dentro_de(&datos, "C:/secreto.txt").is_none());
        assert_eq!(
            dentro_de(&datos, "correo/a.eml"),
            Some(datos.join("correo/a.eml"))
        );
        assert!(llevar(&datos, &destino, "correo/no-esta.eml").is_err());
        llevar(&datos, &destino, "correo/a.eml").unwrap();
        assert_eq!(
            fs::read_to_string(destino.join("correo/a.eml")).unwrap(),
            "hola"
        );
    }
}
