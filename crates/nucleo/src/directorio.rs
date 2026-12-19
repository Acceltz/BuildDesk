//! Versión 0.4.5: el directorio (Contratos › Directorio): quién es quién en cada contrato. Une las personas (sus
//! fichas, `personas`), las empresas, los contratos y los roles con las `participaciones` (migración 0049).
//!
//! - Los roles de fábrica se siembran por organización ([`asegurar_roles`]); el usuario escribe los suyos.
//! - Una persona está en varios contratos, por varias empresas, con un rol distinto en cada uno.
//! - Una empresa tiene sus dominios de correo (nunca uno de correo gratis): un correo de ahí se reconoce por la
//!   empresa aunque la persona no esté en el directorio.
//! - [`Pistas`]: lo que usa la clasificación del correo para ordenar sola lo que llega (`correo::clasificar`).
//!
//! Aquí el rol solo dice quién es quién: todavía no limita lo que nadie ve (no hay usuarios ni permisos).

use std::collections::HashMap;

use sqlx::{FromRow, SqlitePool};

use crate::base::ahora;
use crate::texto::simple;
use crate::{Error, Resultado};

/// Los roles de fábrica, en su orden (el que pidió el usuario).
pub const ROLES_DE_FABRICA: [&str; 18] = [
    "Gerente",
    "Coordinador",
    "Director de obra",
    "Director de interventoría",
    "Residente de obra",
    "Residente de interventoría",
    "SST",
    "Ambiental",
    "Social",
    "Calidad / laboratorio",
    "Topografía",
    "Financiero / contable",
    "Jurídico",
    "Administrativo",
    "Apoyo",
    "Supervisor de la entidad",
    "Contratista",
    "Interventoría externa",
];

/// Dominios de correo gratis: los usa cualquiera, así que nunca dicen de qué empresa es alguien.
pub const CORREO_GRATIS: [&str; 24] = [
    "gmail.com",
    "googlemail.com",
    "hotmail.com",
    "hotmail.es",
    "outlook.com",
    "outlook.es",
    "live.com",
    "live.com.mx",
    "msn.com",
    "yahoo.com",
    "yahoo.es",
    "yahoo.com.co",
    "ymail.com",
    "icloud.com",
    "me.com",
    "mac.com",
    "aol.com",
    "protonmail.com",
    "proton.me",
    "gmx.com",
    "zoho.com",
    "mail.com",
    "yandex.com",
    "hotmail.co",
];

/// Los tipos de empresa (como el CHECK de la tabla `empresas`).
pub const TIPOS_DE_EMPRESA: [&str; 3] = ["empresa", "consorcio", "union_temporal"];

#[derive(Debug, Clone, PartialEq, FromRow, serde::Serialize)]
pub struct Rol {
    pub id: String,
    pub nombre: String,
    pub de_fabrica: bool,
}

#[derive(Debug, Clone, PartialEq, FromRow, serde::Serialize)]
pub struct Empresa {
    pub id: String,
    pub nombre: String,
    pub nit: Option<String>,
    /// empresa, consorcio o union_temporal.
    pub tipo: String,
    /// Sus dominios de correo, separados por «, » (vacío si no tiene).
    pub dominios: String,
    /// Cuántas personas la tienen como su empresa o están por ella en un contrato.
    pub personas: i64,
    /// Los códigos de los contratos donde está (el contrato es suyo o alguien está por ella), separados por «, ».
    pub contratos: String,
}

/// Una persona en un contrato.
#[derive(Debug, Clone, PartialEq, FromRow, serde::Serialize, serde::Deserialize)]
pub struct Participacion {
    pub id: String,
    pub persona_id: String,
    pub contrato_id: String,
    /// El código del contrato.
    pub contrato: String,
    pub empresa_id: Option<String>,
    pub empresa: Option<String>,
    pub rol_id: Option<String>,
    pub rol: Option<String>,
    pub desde: Option<String>,
    pub hasta: Option<String>,
    /// El contrato está activo y hoy cae entre desde y hasta.
    pub activa: bool,
}

/// Lo que se guarda de una persona en un contrato (ya con ids).
#[derive(Debug, Clone, Copy, Default)]
pub struct Nueva<'a> {
    /// Para cambiar una que ya está.
    pub id: Option<&'a str>,
    pub persona_id: &'a str,
    pub contrato_id: &'a str,
    pub empresa_id: Option<&'a str>,
    pub rol_id: Option<&'a str>,
    pub desde: Option<&'a str>,
    pub hasta: Option<&'a str>,
    /// manual o claude.
    pub origen: &'a str,
}

/// Hoy en Colombia, «AAAA-MM-DD» (para saber qué participaciones están vigentes).
pub fn hoy() -> String {
    chrono::Utc::now()
        .with_timezone(&crate::dias_habiles::hora_colombia())
        .format("%Y-%m-%d")
        .to_string()
}

/// La condición de una participación vigente (`p`) en un contrato activo (`k`); el día va en `?hoy`.
const VIGENTE_SQL: &str = "k.estado = 'activo' AND (p.desde IS NULL OR p.desde <= :hoy) \
                           AND (p.hasta IS NULL OR p.hasta >= :hoy)";

fn vigente(hoy_pos: usize) -> String {
    VIGENTE_SQL.replace(":hoy", &format!("?{hoy_pos}"))
}

/// Los roles de fábrica que le falten a la organización (al usarlos por primera vez; uno que el usuario ya escribió
/// igual no se repite).
pub async fn asegurar_roles(pool: &SqlitePool, org: &str) -> Resultado<()> {
    let hay: Vec<String> = sqlx::query_scalar("SELECT nombre FROM roles WHERE organizacion_id = ?")
        .bind(org)
        .fetch_all(pool)
        .await?;
    let hay: Vec<String> = hay.iter().map(|n| simple(n)).collect();
    for (orden, nombre) in ROLES_DE_FABRICA.iter().enumerate() {
        if hay.contains(&simple(nombre)) {
            continue;
        }
        sqlx::query(
            "INSERT INTO roles (id, organizacion_id, nombre, de_fabrica, orden, creado) VALUES (?, ?, ?, 1, ?, ?)
             ON CONFLICT (organizacion_id, nombre) DO NOTHING",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(org)
        .bind(nombre)
        .bind(orden as i64)
        .bind(ahora())
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// Los roles: los de fábrica en su orden y después los propios, por nombre.
pub async fn roles(pool: &SqlitePool, org: &str) -> Resultado<Vec<Rol>> {
    asegurar_roles(pool, org).await?;
    Ok(sqlx::query_as(
        "SELECT id, nombre, de_fabrica FROM roles WHERE organizacion_id = ? ORDER BY orden, nombre COLLATE NOCASE",
    )
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// Un nombre con los espacios juntos; vacío es `None`.
fn limpio(t: Option<&str>) -> Option<String> {
    let t = t?.split_whitespace().collect::<Vec<_>>().join(" ");
    (!t.is_empty()).then_some(t)
}

/// El rol con ese nombre (sin importar mayúsculas, tildes ni espacios); si no hay, se crea como propio.
pub async fn rol_con_nombre(pool: &SqlitePool, org: &str, nombre: &str) -> Resultado<String> {
    let nombre = limpio(Some(nombre)).ok_or_else(|| Error::Datos("el rol está vacío".into()))?;
    for r in roles(pool, org).await? {
        if simple(&r.nombre) == simple(&nombre) {
            return Ok(r.id);
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO roles (id, organizacion_id, nombre, de_fabrica, creado) VALUES (?, ?, ?, 0, ?)",
    )
    .bind(&id)
    .bind(org)
    .bind(&nombre)
    .bind(ahora())
    .execute(pool)
    .await?;
    Ok(id)
}

/// La empresa con ese nombre (sin importar mayúsculas, tildes ni espacios); si no hay, se crea.
pub async fn empresa_con_nombre(pool: &SqlitePool, org: &str, nombre: &str) -> Resultado<String> {
    let nombre =
        limpio(Some(nombre)).ok_or_else(|| Error::Datos("la empresa necesita un nombre".into()))?;
    let todas: Vec<(String, String)> = sqlx::query_as(
        "SELECT id, nombre FROM empresas WHERE organizacion_id = ? ORDER BY creada, id",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    if let Some((id, _)) = todas
        .into_iter()
        .find(|(_, n)| simple(n) == simple(&nombre))
    {
        return Ok(id);
    }
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO empresas (id, organizacion_id, nombre, creada) VALUES (?, ?, ?, ?)")
        .bind(&id)
        .bind(org)
        .bind(&nombre)
        .bind(ahora())
        .execute(pool)
        .await?;
    Ok(id)
}

/// Crea o cambia una empresa: nombre, NIT (vacío: sin) y tipo. Devuelve su id. Dos empresas no pueden llamarse
/// igual ni tener el mismo NIT.
pub async fn guardar_empresa(
    pool: &SqlitePool,
    org: &str,
    id: Option<&str>,
    nombre: &str,
    nit: Option<&str>,
    tipo: &str,
) -> Resultado<String> {
    let nombre =
        limpio(Some(nombre)).ok_or_else(|| Error::Datos("la empresa necesita un nombre".into()))?;
    if !TIPOS_DE_EMPRESA.contains(&tipo) {
        return Err(Error::Datos(
            "el tipo es empresa, consorcio o unión temporal".into(),
        ));
    }
    let nit = limpio(nit);
    let otras: Vec<(String, String, Option<String>)> =
        sqlx::query_as("SELECT id, nombre, nit FROM empresas WHERE organizacion_id = ?")
            .bind(org)
            .fetch_all(pool)
            .await?;
    for (otra, n, x) in &otras {
        if Some(otra.as_str()) == id {
            continue;
        }
        if simple(n) == simple(&nombre) {
            return Err(Error::Datos(format!("ya hay una empresa «{n}»")));
        }
        if nit.is_some() && x.as_deref().map(simple) == nit.as_deref().map(simple) {
            return Err(Error::Datos(format!("la empresa «{n}» ya tiene ese NIT")));
        }
    }
    match id {
        Some(id) => {
            let n = sqlx::query(
                "UPDATE empresas SET nombre = ?, nit = ?, tipo = ? WHERE organizacion_id = ? AND id = ?",
            )
            .bind(&nombre)
            .bind(&nit)
            .bind(tipo)
            .bind(org)
            .bind(id)
            .execute(pool)
            .await?
            .rows_affected();
            if n == 0 {
                return Err(Error::Datos("esa empresa ya no está".into()));
            }
            Ok(id.to_string())
        }
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            sqlx::query(
                "INSERT INTO empresas (id, organizacion_id, nombre, nit, tipo, creada) VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(&id)
            .bind(org)
            .bind(&nombre)
            .bind(&nit)
            .bind(tipo)
            .bind(ahora())
            .execute(pool)
            .await?;
            Ok(id)
        }
    }
}

/// Las empresas, por nombre, con sus dominios, cuántas personas y en qué contratos están.
pub async fn empresas(pool: &SqlitePool, org: &str) -> Resultado<Vec<Empresa>> {
    Ok(sqlx::query_as(
        "SELECT e.id, e.nombre, e.nit, e.tipo,
                COALESCE((SELECT GROUP_CONCAT(dominio, ', ') FROM (SELECT d.dominio FROM empresa_dominios d
                          WHERE d.organizacion_id = e.organizacion_id AND d.empresa_id = e.id ORDER BY d.dominio)), '')
                    AS dominios,
                (SELECT COUNT(*) FROM personas x WHERE x.organizacion_id = e.organizacion_id AND (x.empresa_id = e.id
                    OR EXISTS (SELECT 1 FROM participaciones p WHERE p.persona_id = x.id AND p.empresa_id = e.id)))
                    AS personas,
                COALESCE((SELECT GROUP_CONCAT(codigo, ', ') FROM (SELECT DISTINCT k.codigo FROM contratos k
                          WHERE k.organizacion_id = e.organizacion_id AND (k.empresa_id = e.id OR EXISTS
                              (SELECT 1 FROM participaciones p WHERE p.contrato_id = k.id AND p.empresa_id = e.id))
                          ORDER BY k.codigo)), '') AS contratos
         FROM empresas e WHERE e.organizacion_id = ? ORDER BY e.nombre COLLATE NOCASE",
    )
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// El dominio de una dirección de correo («ana@obra.constructora.example» → «obra.constructora.example»).
pub fn dominio_de(correo: &str) -> Option<String> {
    let (_, d) = correo.trim().rsplit_once('@')?;
    let d = d.trim().trim_end_matches('>').to_lowercase();
    (!d.is_empty()).then_some(d)
}

/// ¿Es de correo gratis? (también sus subdominios, por si acaso).
pub fn es_gratis(dominio: &str) -> bool {
    let d = dominio.trim().to_lowercase();
    CORREO_GRATIS
        .iter()
        .any(|g| d == *g || d.ends_with(&format!(".{g}")))
}

/// Un dominio como se guarda: en minúsculas, sin «@» ni espacios, con un punto, y que no sea de correo gratis.
pub fn dominio_valido(dominio: &str) -> Resultado<String> {
    let d = dominio.trim().to_lowercase();
    let d = d.rsplit('@').next().unwrap_or_default().trim().to_string();
    if d.is_empty()
        || !d.contains('.')
        || d.starts_with('.')
        || d.ends_with('.')
        || d.contains(|c: char| c.is_whitespace() || c == '/' || c == ',')
    {
        return Err(Error::Datos(
            "escriba el dominio así: constructora.com (lo que va después de la @)".into(),
        ));
    }
    if es_gratis(&d) {
        return Err(Error::Datos(format!(
            "{d} es de correo gratis: lo usa cualquiera, así que no dice de qué empresa es alguien"
        )));
    }
    Ok(d)
}

/// Pone (o quita) un dominio de correo a una empresa. Un dominio es de una sola empresa.
pub async fn dominio(
    pool: &SqlitePool,
    org: &str,
    empresa_id: &str,
    dominio: &str,
    poner: bool,
) -> Resultado<()> {
    let d = if poner {
        dominio_valido(dominio)?
    } else {
        dominio.trim().to_lowercase()
    };
    if !poner {
        sqlx::query(
            "DELETE FROM empresa_dominios WHERE organizacion_id = ? AND empresa_id = ? AND dominio = ?",
        )
        .bind(org)
        .bind(empresa_id)
        .bind(&d)
        .execute(pool)
        .await?;
        return Ok(());
    }
    let de: Option<String> = sqlx::query_scalar(
        "SELECT e.nombre FROM empresa_dominios d JOIN empresas e ON e.id = d.empresa_id
         WHERE d.organizacion_id = ? AND d.dominio = ? AND d.empresa_id <> ?",
    )
    .bind(org)
    .bind(&d)
    .bind(empresa_id)
    .fetch_optional(pool)
    .await?;
    if let Some(otra) = de {
        return Err(Error::Datos(format!("{d} ya es de «{otra}»")));
    }
    sqlx::query(
        "INSERT INTO empresa_dominios (organizacion_id, dominio, empresa_id, creado) VALUES (?, ?, ?, ?)
         ON CONFLICT (organizacion_id, dominio) DO NOTHING",
    )
    .bind(org)
    .bind(&d)
    .bind(empresa_id)
    .bind(ahora())
    .execute(pool)
    .await?;
    Ok(())
}

/// La empresa de un dominio (o de uno más general: «obra.constructora.example» es de «constructora.example»).
pub async fn empresa_del_dominio(
    pool: &SqlitePool,
    org: &str,
    dominio: &str,
) -> Resultado<Option<(String, String)>> {
    let filas: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT d.dominio, e.id, e.nombre FROM empresa_dominios d JOIN empresas e ON e.id = d.empresa_id
         WHERE d.organizacion_id = ?",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    let d = dominio.trim().to_lowercase();
    Ok(filas
        .into_iter()
        .filter(|(x, _, _)| d == *x || d.ends_with(&format!(".{x}")))
        .max_by_key(|(x, _, _)| x.len())
        .map(|(_, id, nombre)| (id, nombre)))
}

/// La empresa habitual de una persona (`None`: sin).
pub async fn poner_empresa_persona(
    pool: &SqlitePool,
    org: &str,
    persona_id: &str,
    empresa_id: Option<&str>,
) -> Resultado<()> {
    let n = sqlx::query("UPDATE personas SET empresa_id = ? WHERE organizacion_id = ? AND id = ?")
        .bind(empresa_id)
        .bind(org)
        .bind(persona_id)
        .execute(pool)
        .await?
        .rows_affected();
    if n == 0 {
        return Err(Error::Datos("esa persona ya no está".into()));
    }
    Ok(())
}

const PARTICIPACION_SQL: &str =
    "SELECT p.id, p.persona_id, p.contrato_id, k.codigo AS contrato, p.empresa_id,
        e.nombre AS empresa, p.rol_id, r.nombre AS rol, p.desde, p.hasta, (:vigente) AS activa
    FROM participaciones p
    JOIN contratos k ON k.id = p.contrato_id
    LEFT JOIN empresas e ON e.id = p.empresa_id
    LEFT JOIN roles r ON r.id = p.rol_id";

fn participacion_sql(donde: &str, hoy_pos: usize) -> String {
    format!(
        "{} WHERE {donde} ORDER BY k.codigo, r.orden, r.nombre",
        PARTICIPACION_SQL.replace(":vigente", &vigente(hoy_pos))
    )
}

/// Los contratos de una persona, con su rol y su empresa en cada uno.
pub async fn de_persona(
    pool: &SqlitePool,
    org: &str,
    persona_id: &str,
) -> Resultado<Vec<Participacion>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(participacion_sql(
        "p.organizacion_id = ?1 AND p.persona_id = ?2",
        3,
    )))
    .bind(org)
    .bind(persona_id)
    .bind(hoy())
    .fetch_all(pool)
    .await?)
}

/// Todas las participaciones de la organización (el directorio y la ficha del contrato).
pub async fn todas(pool: &SqlitePool, org: &str) -> Resultado<Vec<Participacion>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(participacion_sql(
        "p.organizacion_id = ?1",
        2,
    )))
    .bind(org)
    .bind(hoy())
    .fetch_all(pool)
    .await?)
}

fn fecha(f: Option<&str>) -> Resultado<Option<String>> {
    let Some(f) = f.map(str::trim).filter(|f| !f.is_empty()) else {
        return Ok(None);
    };
    chrono::NaiveDate::parse_from_str(f, "%Y-%m-%d")
        .map(|d| Some(d.format("%Y-%m-%d").to_string()))
        .map_err(|_| Error::Datos(format!("la fecha «{f}» no es AAAA-MM-DD")))
}

/// Pone a una persona en un contrato (o cambia una participación, con `id`). Si ya está en ese contrato con ese
/// mismo rol, se cambia esa (no se repite). Devuelve su id.
pub async fn poner(pool: &SqlitePool, org: &str, n: &Nueva<'_>) -> Resultado<String> {
    let (desde, hasta) = (fecha(n.desde)?, fecha(n.hasta)?);
    if let (Some(d), Some(h)) = (&desde, &hasta)
        && h < d
    {
        return Err(Error::Datos("«hasta» no puede ser antes de «desde»".into()));
    }
    let origen = if n.origen == "claude" {
        "claude"
    } else {
        "manual"
    };
    // IMMEDIATE: lee y después escribe; así espera al servicio en vez de fallar con «ocupado».
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let persona: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM personas WHERE organizacion_id = ? AND id = ?)",
    )
    .bind(org)
    .bind(n.persona_id)
    .fetch_one(&mut *tx)
    .await?;
    let contrato: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM contratos WHERE organizacion_id = ? AND id = ?)",
    )
    .bind(org)
    .bind(n.contrato_id)
    .fetch_one(&mut *tx)
    .await?;
    if !persona {
        return Err(Error::Datos("esa persona ya no está".into()));
    }
    if !contrato {
        return Err(Error::Datos("ese contrato ya no está".into()));
    }
    let igual: Option<String> = match n.id {
        Some(id) => Some(id.to_string()),
        None => {
            sqlx::query_scalar(
                "SELECT id FROM participaciones WHERE organizacion_id = ? AND persona_id = ? AND contrato_id = ?
                   AND COALESCE(rol_id, '') = COALESCE(?, '')",
            )
            .bind(org)
            .bind(n.persona_id)
            .bind(n.contrato_id)
            .bind(n.rol_id)
            .fetch_optional(&mut *tx)
            .await?
        }
    };
    // Con `id` se edita a propósito (la ficha): queda tal cual. Sin `id`, la misma persona con el mismo contrato y
    // rol (otra vez «¿Quién es?», «Agregar persona», Claude) conserva la empresa y las fechas que ya tenía si no vienen
    // (revisión 0.4.5).
    let editar = n.id.is_some();
    let id = match igual {
        Some(id) => {
            let cambiadas = sqlx::query(
                "UPDATE participaciones SET contrato_id = ?1,
                        empresa_id = CASE WHEN ?9 THEN ?2 ELSE COALESCE(?2, empresa_id) END, rol_id = ?3,
                        desde = CASE WHEN ?9 THEN ?4 ELSE COALESCE(?4, desde) END,
                        hasta = CASE WHEN ?9 THEN ?5 ELSE COALESCE(?5, hasta) END
                 WHERE organizacion_id = ?6 AND id = ?7 AND persona_id = ?8",
            )
            .bind(n.contrato_id)
            .bind(n.empresa_id)
            .bind(n.rol_id)
            .bind(&desde)
            .bind(&hasta)
            .bind(org)
            .bind(&id)
            .bind(n.persona_id)
            .bind(editar)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if cambiadas == 0 {
                return Err(Error::Datos("eso ya no está en el directorio".into()));
            }
            // Lo que quedó (con lo que ya tenía) también tiene que tener «hasta» después de «desde».
            let al_reves: bool = sqlx::query_scalar(
                "SELECT COALESCE(hasta < desde, 0) FROM participaciones WHERE organizacion_id = ? AND id = ?",
            )
            .bind(org)
            .bind(&id)
            .fetch_one(&mut *tx)
            .await?;
            if al_reves {
                return Err(Error::Datos("«hasta» no puede ser antes de «desde»".into()));
            }
            id
        }
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            sqlx::query(
                "INSERT INTO participaciones (id, organizacion_id, persona_id, contrato_id, empresa_id, rol_id, desde,
                     hasta, origen, creada)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&id)
            .bind(org)
            .bind(n.persona_id)
            .bind(n.contrato_id)
            .bind(n.empresa_id)
            .bind(n.rol_id)
            .bind(&desde)
            .bind(&hasta)
            .bind(origen)
            .bind(ahora())
            .execute(&mut *tx)
            .await?;
            id
        }
    };
    tx.commit().await?;
    Ok(id)
}

/// Saca a una persona de un contrato (esa participación). Devuelve si había algo.
pub async fn quitar(pool: &SqlitePool, org: &str, id: &str) -> Resultado<bool> {
    Ok(
        sqlx::query("DELETE FROM participaciones WHERE organizacion_id = ? AND id = ?")
            .bind(org)
            .bind(id)
            .execute(pool)
            .await?
            .rows_affected()
            > 0,
    )
}

/// Una participación en la [`Foto`]: (contrato_id, empresa_id, rol_id, desde, hasta).
pub type EnLaFoto = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// Cómo está lo de una persona en el directorio (su empresa y sus contratos), para «Deshacer» lo que hizo Claude.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Foto {
    pub empresa_id: Option<String>,
    /// Sus participaciones, en orden.
    pub participaciones: Vec<EnLaFoto>,
}

pub async fn foto(pool: &SqlitePool, org: &str, persona_id: &str) -> Resultado<Foto> {
    let empresa_id: Option<Option<String>> =
        sqlx::query_scalar("SELECT empresa_id FROM personas WHERE organizacion_id = ? AND id = ?")
            .bind(org)
            .bind(persona_id)
            .fetch_optional(pool)
            .await?;
    let empresa_id = empresa_id.ok_or_else(|| Error::Datos("esa persona ya no está".into()))?;
    let participaciones = sqlx::query_as(
        "SELECT contrato_id, empresa_id, rol_id, desde, hasta FROM participaciones
         WHERE organizacion_id = ? AND persona_id = ?
         ORDER BY contrato_id, COALESCE(rol_id, ''), COALESCE(empresa_id, ''), COALESCE(desde, ''), COALESCE(hasta, '')",
    )
    .bind(org)
    .bind(persona_id)
    .fetch_all(pool)
    .await?;
    Ok(Foto {
        empresa_id,
        participaciones,
    })
}

/// Deja lo de una persona como en la foto (las participaciones de un contrato que ya no existe no vuelven).
pub async fn volver_a(pool: &SqlitePool, org: &str, persona_id: &str, f: &Foto) -> Resultado<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query("UPDATE personas SET empresa_id = ? WHERE organizacion_id = ? AND id = ?")
        .bind(&f.empresa_id)
        .bind(org)
        .bind(persona_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM participaciones WHERE organizacion_id = ? AND persona_id = ?")
        .bind(org)
        .bind(persona_id)
        .execute(&mut *tx)
        .await?;
    for (contrato, empresa, rol, desde, hasta) in &f.participaciones {
        sqlx::query(
            "INSERT INTO participaciones (id, organizacion_id, persona_id, contrato_id, empresa_id, rol_id, desde,
                 hasta, origen, creada)
             SELECT ?, ?, ?, k.id,
                    (SELECT id FROM empresas WHERE id = ?), (SELECT id FROM roles WHERE id = ?), ?, ?, 'manual', ?
             FROM contratos k WHERE k.organizacion_id = ? AND k.id = ?",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(org)
        .bind(persona_id)
        .bind(empresa)
        .bind(rol)
        .bind(desde)
        .bind(hasta)
        .bind(ahora())
        .bind(org)
        .bind(contrato)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Lo que usa la clasificación del correo para ordenar solo lo que llega (los contratos van por su id).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pistas {
    /// Dirección de correo (minúsculas) → los contratos activos de su persona (si tiene alguno vigente).
    pub por_correo: HashMap<String, Vec<String>>,
    /// Dominio de una empresa → los contratos activos de la empresa (el contrato es suyo o alguien está por ella).
    pub por_dominio: HashMap<String, Vec<String>>,
}

impl Pistas {
    /// Los contratos de quien escribe desde esa dirección, si está en el directorio con alguno vigente.
    pub fn de_persona(&self, correo: &str) -> &[String] {
        self.por_correo
            .get(&correo.trim().to_lowercase())
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// Los contratos de la empresa del dominio de esa dirección (el dominio más largo que calce; nunca correo
    /// gratis).
    pub fn de_empresa(&self, correo: &str) -> &[String] {
        let Some(d) = dominio_de(correo) else {
            return &[];
        };
        if es_gratis(&d) {
            return &[];
        }
        self.por_dominio
            .iter()
            .filter(|(x, _)| d == **x || d.ends_with(&format!(".{x}")))
            .max_by_key(|(x, _)| x.len())
            .map(|(_, v)| v.as_slice())
            .unwrap_or_default()
    }
}

pub async fn pistas(pool: &SqlitePool, org: &str) -> Resultado<Pistas> {
    let hoy = hoy();
    let mut p = Pistas::default();
    let filas: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT DISTINCT c.valor, p.contrato_id FROM persona_contactos c
         JOIN participaciones p ON p.organizacion_id = c.organizacion_id AND p.persona_id = c.persona_id
         JOIN contratos k ON k.id = p.contrato_id
         WHERE c.organizacion_id = ?1 AND c.tipo = 'correo' AND {}
         ORDER BY c.valor, p.contrato_id",
        vigente(2)
    )))
    .bind(org)
    .bind(&hoy)
    .fetch_all(pool)
    .await?;
    for (correo, contrato) in filas {
        p.por_correo.entry(correo).or_default().push(contrato);
    }
    let filas: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT DISTINCT d.dominio, k.id FROM empresa_dominios d
         JOIN contratos k ON k.organizacion_id = d.organizacion_id AND k.estado = 'activo'
         WHERE d.organizacion_id = ?1 AND (k.empresa_id = d.empresa_id OR EXISTS (
             SELECT 1 FROM participaciones p WHERE p.contrato_id = k.id AND p.empresa_id = d.empresa_id
               AND {}))
         ORDER BY d.dominio, k.id",
        vigente(2)
    )))
    .bind(org)
    .bind(&hoy)
    .fetch_all(pool)
    .await?;
    for (dominio, contrato) in filas {
        p.por_dominio.entry(dominio).or_default().push(contrato);
    }
    Ok(p)
}

/// Los contratos vigentes de una persona (sus ids, sin repetir).
pub async fn contratos_vigentes(
    pool: &SqlitePool,
    org: &str,
    persona_id: &str,
) -> Resultado<Vec<String>> {
    let mut v: Vec<String> = de_persona(pool, org, persona_id)
        .await?
        .into_iter()
        .filter(|p| p.activa)
        .map(|p| p.contrato_id)
        .collect();
    v.dedup();
    Ok(v)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const ORG: &str = "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5";

    async fn base() -> (::pruebas::Temporal, SqlitePool) {
        let tmp = ::pruebas::carpeta();
        let pool = crate::base::abrir(&tmp.path().join("tablero.db"))
            .await
            .unwrap();
        crate::base::asegurar_organizacion(
            &pool,
            &crate::config::Organizacion {
                id: ORG.into(),
                nombre: "Prueba".into(),
            },
        )
        .await
        .unwrap();
        (tmp, pool)
    }

    #[tokio::test]
    async fn la_0049_crea_las_tablas_y_los_roles_de_fabrica_una_vez() {
        let (_tmp, pool) = base().await;
        for t in ["roles", "participaciones", "empresa_dominios"] {
            let columnas: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?)")
                .bind(t)
                .fetch_all(&pool)
                .await
                .unwrap();
            assert!(columnas.contains(&"organizacion_id".to_string()), "{t}");
        }
        let columnas: Vec<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_info('personas')")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert!(columnas.contains(&"empresa_id".to_string()));
        // Un rol que el usuario ya escribió igual (otra forma de escribirlo) no se repite.
        sqlx::query(
            "INSERT INTO roles (id, organizacion_id, nombre, creado) VALUES ('r', ?, 'sst', 'x')",
        )
        .bind(ORG)
        .execute(&pool)
        .await
        .unwrap();
        let r = roles(&pool, ORG).await.unwrap();
        roles(&pool, ORG).await.unwrap();
        let r2 = roles(&pool, ORG).await.unwrap();
        assert_eq!(r, r2);
        assert_eq!(r.len(), ROLES_DE_FABRICA.len());
        assert_eq!(r[0].nombre, "Gerente");
        assert!(r.iter().any(|x| x.nombre == "sst"));
        // Uno nuevo queda propio, después de los de fábrica; otra forma de escribirlo es el mismo.
        let propio = rol_con_nombre(&pool, ORG, "Almacenista").await.unwrap();
        assert_eq!(
            rol_con_nombre(&pool, ORG, "ALMACENISTA ").await.unwrap(),
            propio
        );
        let r = roles(&pool, ORG).await.unwrap();
        let n = r.iter().position(|x| x.nombre == "Almacenista").unwrap();
        assert!(
            !r[n].de_fabrica && n >= ROLES_DE_FABRICA.len() - 1,
            "los propios van después"
        );
        assert_eq!(
            rol_con_nombre(&pool, ORG, "director de interventoria")
                .await
                .unwrap(),
            r.iter()
                .find(|x| x.nombre == "Director de interventoría")
                .unwrap()
                .id
        );
    }

    #[test]
    fn dominios_de_correo_gratis_no_valen() {
        assert_eq!(
            dominio_valido(" @Constructora.Example ").unwrap(),
            "constructora.example"
        );
        assert_eq!(dominio_valido("ana@obra.example").unwrap(), "obra.example");
        for malo in [
            "gmail.com",
            "HOTMAIL.COM",
            "outlook.com",
            "yahoo.com",
            "",
            "sinpunto",
            "a b.com",
        ] {
            assert!(dominio_valido(malo).is_err(), "{malo}");
        }
        assert_eq!(
            dominio_de("Ana <ana@Obra.Example>").as_deref(),
            Some("obra.example")
        );
        assert!(dominio_de("sin arroba").is_none());
    }

    #[tokio::test]
    async fn una_persona_en_varios_contratos_y_las_pistas() {
        let (_tmp, pool) = base().await;
        let c1 = crate::contratos::agregar(&pool, ORG, "OB-01", "Puente", "obra")
            .await
            .unwrap();
        let c2 = crate::contratos::agregar(&pool, ORG, "IN-02", "Vía", "interventoria")
            .await
            .unwrap();
        let c3 = crate::contratos::agregar(&pool, ORG, "OB-03", "Viejo", "obra")
            .await
            .unwrap();
        sqlx::query("UPDATE contratos SET estado = 'liquidado' WHERE id = ?")
            .bind(&c3.id)
            .execute(&pool)
            .await
            .unwrap();
        let ana = crate::personas::ficha(&pool, ORG, "correo", "Ana@Constructora.Example")
            .await
            .unwrap()
            .id;
        let empresa = empresa_con_nombre(&pool, ORG, "Constructora Ejemplo")
            .await
            .unwrap();
        assert_eq!(
            empresa_con_nombre(&pool, ORG, " constructora   EJEMPLO")
                .await
                .unwrap(),
            empresa
        );
        let residente = rol_con_nombre(&pool, ORG, "Residente de obra")
            .await
            .unwrap();
        fn de<'a>(
            persona: &'a str,
            empresa: &'a str,
            rol: &'a str,
            contrato: &'a str,
        ) -> Nueva<'a> {
            Nueva {
                persona_id: persona,
                contrato_id: contrato,
                empresa_id: Some(empresa),
                rol_id: Some(rol),
                origen: "manual",
                ..Default::default()
            }
        }
        let nueva = |contrato| de(&ana, &empresa, &residente, contrato);
        let p1 = poner(&pool, ORG, &nueva(&c1.id)).await.unwrap();
        // El mismo contrato con el mismo rol no se repite: se cambia.
        assert_eq!(poner(&pool, ORG, &nueva(&c1.id)).await.unwrap(), p1);
        let pistas1 = pistas(&pool, ORG).await.unwrap();
        assert_eq!(
            pistas1.de_persona("ana@constructora.example"),
            std::slice::from_ref(&c1.id)
        );
        assert!(pistas1.de_persona("otro@constructora.example").is_empty());
        // En un contrato liquidado no cuenta; en dos activos, las dos.
        poner(&pool, ORG, &nueva(&c3.id)).await.unwrap();
        let mut otra = nueva(&c2.id);
        otra.hasta = Some("2001-01-01");
        let vieja = poner(&pool, ORG, &otra).await.unwrap();
        assert_eq!(
            pistas(&pool, ORG)
                .await
                .unwrap()
                .de_persona("ana@constructora.example"),
            std::slice::from_ref(&c1.id),
            "lo que ya terminó (hasta) no cuenta"
        );
        assert!(quitar(&pool, ORG, &vieja).await.unwrap());
        poner(&pool, ORG, &nueva(&c2.id)).await.unwrap();
        let mut dos = pistas(&pool, ORG)
            .await
            .unwrap()
            .de_persona("ana@constructora.example")
            .to_vec();
        dos.sort();
        let mut esperado = vec![c1.id.clone(), c2.id.clone()];
        esperado.sort();
        assert_eq!(dos, esperado);
        let lista = de_persona(&pool, ORG, &ana).await.unwrap();
        assert_eq!(lista.len(), 3);
        assert_eq!(lista.iter().filter(|p| p.activa).count(), 2);
        assert_eq!(lista[0].rol.as_deref(), Some("Residente de obra"));
        assert_eq!(lista[0].empresa.as_deref(), Some("Constructora Ejemplo"));
        // Fechas al revés no.
        let mut mal = nueva(&c1.id);
        mal.desde = Some("2026-05-01");
        mal.hasta = Some("2026-01-01");
        assert!(poner(&pool, ORG, &mal).await.is_err());

        // El dominio de la empresa: de ella es solo OB-01 (contrato suyo) y lo de Ana (por ella).
        dominio(&pool, ORG, &empresa, "constructora.example", true)
            .await
            .unwrap();
        assert!(
            dominio(&pool, ORG, &empresa, "gmail.com", true)
                .await
                .is_err()
        );
        let otra_empresa = empresa_con_nombre(&pool, ORG, "Otra").await.unwrap();
        assert!(
            dominio(&pool, ORG, &otra_empresa, "Constructora.example", true)
                .await
                .is_err(),
            "un dominio es de una sola empresa"
        );
        let p = pistas(&pool, ORG).await.unwrap();
        let mut de_empresa = p.de_empresa("nuevo@obra.constructora.example").to_vec();
        de_empresa.sort();
        assert_eq!(de_empresa, esperado);
        assert!(p.de_empresa("x@gmail.com").is_empty());
        assert_eq!(
            empresa_del_dominio(&pool, ORG, "obra.constructora.example")
                .await
                .unwrap()
                .map(|x| x.1)
                .as_deref(),
            Some("Constructora Ejemplo")
        );
        let e = empresas(&pool, ORG).await.unwrap();
        let ce = e.iter().find(|x| x.id == empresa).unwrap();
        assert_eq!(ce.dominios, "constructora.example");
        assert_eq!(ce.personas, 1);
        assert_eq!(ce.contratos, "IN-02, OB-01, OB-03");

        // La foto y volver a ella (Deshacer).
        let antes = foto(&pool, ORG, &ana).await.unwrap();
        poner_empresa_persona(&pool, ORG, &ana, Some(&empresa))
            .await
            .unwrap();
        quitar(&pool, ORG, &p1).await.unwrap();
        assert_ne!(foto(&pool, ORG, &ana).await.unwrap(), antes);
        volver_a(&pool, ORG, &ana, &antes).await.unwrap();
        assert_eq!(foto(&pool, ORG, &ana).await.unwrap(), antes);
    }

    #[tokio::test]
    async fn empresas_con_nit_y_tipo_sin_repetir() {
        let (_tmp, pool) = base().await;
        let a = guardar_empresa(
            &pool,
            ORG,
            None,
            "Consorcio Vial",
            Some("900.000.001-1"),
            "consorcio",
        )
        .await
        .unwrap();
        assert!(
            guardar_empresa(&pool, ORG, None, "consorcio vial", None, "empresa")
                .await
                .is_err()
        );
        assert!(
            guardar_empresa(&pool, ORG, None, "Otra", Some("900.000.001-1"), "empresa")
                .await
                .is_err()
        );
        assert!(
            guardar_empresa(&pool, ORG, None, "Otra", None, "sociedad")
                .await
                .is_err()
        );
        assert_eq!(
            guardar_empresa(
                &pool,
                ORG,
                Some(&a),
                "Consorcio Vial 2026",
                Some("900.000.001-1"),
                "union_temporal"
            )
            .await
            .unwrap(),
            a
        );
        let e = &empresas(&pool, ORG).await.unwrap()[0];
        assert_eq!(
            (e.nombre.as_str(), e.tipo.as_str()),
            ("Consorcio Vial 2026", "union_temporal")
        );
    }

    /// Revisión 0.4.5: volver a poner a alguien en el mismo contrato y rol sin empresa ni fechas (otra vez «¿Quién
    /// es?», «Agregar persona», Claude) no borra lo que ya tenía; editar desde la ficha (con su id) sí lo deja tal cual.
    #[tokio::test]
    async fn volver_a_ponerla_conserva_empresa_y_fechas() {
        let (_tmp, pool) = base().await;
        let k = crate::contratos::agregar(&pool, ORG, "OB-01", "Puente", "obra")
            .await
            .unwrap();
        let ana = crate::personas::crear(&pool, ORG, "Ana", false)
            .await
            .unwrap();
        let vias = empresa_con_nombre(&pool, ORG, "Consorcio Vías")
            .await
            .unwrap();
        let residente = rol_con_nombre(&pool, ORG, "Residente de obra")
            .await
            .unwrap();
        let base = Nueva {
            persona_id: &ana,
            contrato_id: &k.id,
            rol_id: Some(&residente),
            origen: "manual",
            ..Default::default()
        };
        let p = poner(
            &pool,
            ORG,
            &Nueva {
                empresa_id: Some(&vias),
                desde: Some("2026-02-01"),
                ..base
            },
        )
        .await
        .unwrap();
        assert_eq!(poner(&pool, ORG, &base).await.unwrap(), p);
        let x = &de_persona(&pool, ORG, &ana).await.unwrap()[0];
        assert_eq!(x.empresa_id.as_deref(), Some(vias.as_str()));
        assert_eq!(x.desde.as_deref(), Some("2026-02-01"));
        // Un «hasta» antes del «desde» que ya tenía no pasa.
        assert!(
            poner(
                &pool,
                ORG,
                &Nueva {
                    hasta: Some("2026-01-01"),
                    ..base
                }
            )
            .await
            .is_err()
        );
        // Desde la ficha (con su id) se puede dejar sin empresa ni fecha.
        poner(
            &pool,
            ORG,
            &Nueva {
                id: Some(&p),
                ..base
            },
        )
        .await
        .unwrap();
        let x = &de_persona(&pool, ORG, &ana).await.unwrap()[0];
        assert!(x.empresa_id.is_none() && x.desde.is_none());
    }

    /// Revisión 0.4.5: al juntar dos fichas que estaban en el mismo contrato con el mismo rol queda una sola, la que
    /// tiene más datos; los otros roles se quedan.
    #[tokio::test]
    async fn juntar_dos_fichas_no_repite_el_mismo_rol() {
        let (_tmp, pool) = base().await;
        let k = crate::contratos::agregar(&pool, ORG, "OB-01", "Puente", "obra")
            .await
            .unwrap();
        let ana = crate::personas::ficha(&pool, ORG, "correo", "ana@obra.example")
            .await
            .unwrap()
            .id;
        let otra = crate::personas::ficha(&pool, ORG, "correo", "ana.g@obra.example")
            .await
            .unwrap()
            .id;
        let vias = empresa_con_nombre(&pool, ORG, "Consorcio Vías")
            .await
            .unwrap();
        let residente = rol_con_nombre(&pool, ORG, "Residente de obra")
            .await
            .unwrap();
        let sst = rol_con_nombre(&pool, ORG, "SST").await.unwrap();
        let en = |persona, rol| Nueva {
            persona_id: persona,
            contrato_id: &k.id,
            rol_id: Some(rol),
            origen: "manual",
            ..Default::default()
        };
        poner(&pool, ORG, &en(&ana, &residente)).await.unwrap();
        let buena = poner(
            &pool,
            ORG,
            &Nueva {
                empresa_id: Some(&vias),
                desde: Some("2026-02-01"),
                ..en(&otra, &residente)
            },
        )
        .await
        .unwrap();
        poner(&pool, ORG, &en(&otra, &sst)).await.unwrap();
        crate::personas::juntar(&pool, ORG, &ana, "correo", "ana.g@obra.example", "manual")
            .await
            .unwrap();
        let suyas = de_persona(&pool, ORG, &ana).await.unwrap();
        assert_eq!(suyas.len(), 2, "{suyas:?}");
        let r = suyas
            .iter()
            .find(|p| p.rol.as_deref() == Some("Residente de obra"))
            .unwrap();
        assert_eq!(r.id, buena, "queda la que tiene más datos");
        assert!(suyas.iter().any(|p| p.rol.as_deref() == Some("SST")));
    }
}
