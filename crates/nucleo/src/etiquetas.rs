//! Etiquetas propias (Personal, Bancos, Familia…) para correos y chats, y sus reglas para correos:
//! «si viene de tal correo o dominio, o dice tal palabra → tal etiqueta». Las reglas se aplican a todo lo
//! guardado (se puede repetir sin duplicar); lo que ninguna alcanza se etiqueta a mano.

use sqlx::{FromRow, SqlitePool};

use crate::base::ahora;
use crate::busqueda::consulta_fts;
use crate::{Error, Resultado};

/// La etiqueta que reciben los chats que antes se marcaban «personal» (sin guardar nada).
pub const PERSONAL: &str = "Personal";
const TIPOS_DE_REGLA: [&str; 3] = ["remitente", "dominio", "palabra"];
const OBJETOS: [&str; 2] = ["correo", "wa_chat"];

#[derive(Debug, Clone, PartialEq, FromRow, serde::Serialize)]
pub struct Etiqueta {
    pub id: String,
    pub nombre: String,
    /// Cuántos correos y chats tiene, contando los de sus subetiquetas (versión 3.5).
    pub correos: i64,
    pub chats: i64,
    /// Versión 3.5 (n.º 400): la etiqueta madre, si es una subetiqueta.
    #[sqlx(default)]
    pub madre_id: Option<String>,
    /// Como se ve en la lista de chats y correos: «Madre › Sub», o solo el nombre.
    #[sqlx(default)]
    pub ruta: String,
}

/// El nombre como se ve, en SQL: «Madre › Sub» o solo el nombre (`e` es la etiqueta).
pub const RUTA_SQL: &str =
    "COALESCE((SELECT m.nombre FROM etiquetas m WHERE m.id = e.madre_id) || ' › ', '') || e.nombre";

/// En SQL, como [`es_personal`]: la etiqueta `e` es Personal (sin importar mayúsculas ni espacios de los lados) o
/// una subetiqueta de Personal (no se pueden crear, pero una base vieja podría tenerlas). Con `NOT` deja fuera lo
/// personal. Una sola copia para todas las consultas (versión 0.4.1).
pub const ES_PERSONAL_SQL: &str = "(LOWER(TRIM(e.nombre, ' ' || char(9, 10, 13))) = 'personal'
     OR EXISTS (SELECT 1 FROM etiquetas pm WHERE pm.id = e.madre_id
                  AND LOWER(TRIM(pm.nombre, ' ' || char(9, 10, 13))) = 'personal'))";

#[derive(Debug, Clone, PartialEq, FromRow, serde::Serialize)]
pub struct ReglaEtiqueta {
    pub id: String,
    pub etiqueta_id: String,
    pub etiqueta: String,
    pub tipo: String,
    pub valor: String,
}

/// Las etiquetas, cada madre seguida de sus subetiquetas (en orden alfabético).
pub async fn lista(pool: &SqlitePool, org: &str) -> Resultado<Vec<Etiqueta>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT e.id, e.nombre, e.madre_id, {RUTA_SQL} AS ruta,
                (SELECT COUNT(*) FROM etiquetados_con_madre x WHERE x.organizacion_id = e.organizacion_id
                   AND x.etiqueta_id = e.id AND x.objeto_tipo = 'correo') AS correos,
                (SELECT COUNT(*) FROM etiquetados_con_madre x WHERE x.organizacion_id = e.organizacion_id
                   AND x.etiqueta_id = e.id AND x.objeto_tipo = 'wa_chat') AS chats
         FROM etiquetas e WHERE e.organizacion_id = ?
         ORDER BY COALESCE((SELECT m.nombre FROM etiquetas m WHERE m.id = e.madre_id), e.nombre) COLLATE NOCASE,
                  e.madre_id IS NOT NULL, e.nombre COLLATE NOCASE"
    )))
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// El nombre de una etiqueta y su madre (si es subetiqueta), o error si no existe.
async fn nombre_y_madre(
    pool: &SqlitePool,
    org: &str,
    id: &str,
) -> Resultado<(String, Option<String>)> {
    sqlx::query_as("SELECT nombre, madre_id FROM etiquetas WHERE organizacion_id = ? AND id = ?")
        .bind(org)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| Error::Datos("esa etiqueta ya no existe".into()))
}

/// ¿Es el nombre de la etiqueta Personal? (sin importar mayúsculas ni espacios de los lados).
pub fn es_personal(nombre: &str) -> bool {
    nombre.trim().eq_ignore_ascii_case(PERSONAL)
}

/// Revisa que `madre_id` pueda tener subetiquetas: existe, es de primer nivel y no es Personal.
async fn revisar_madre(pool: &SqlitePool, org: &str, madre_id: &str) -> Resultado<String> {
    let (nombre, abuela) = nombre_y_madre(pool, org, madre_id).await?;
    if abuela.is_some() {
        return Err(Error::Datos(format!(
            "«{nombre}» ya es una subetiqueta: una subetiqueta no tiene subetiquetas"
        )));
    }
    if es_personal(&nombre) {
        return Err(Error::Datos("Personal no tiene subetiquetas".into()));
    }
    Ok(nombre)
}

/// Otra etiqueta con ese nombre (sin importar mayúsculas), menos `menos`.
async fn con_nombre(
    pool: &SqlitePool,
    org: &str,
    nombre: &str,
    menos: &str,
) -> Resultado<Option<(String, Option<String>)>> {
    Ok(sqlx::query_as(
        "SELECT id, madre_id FROM etiquetas WHERE organizacion_id = ? AND LOWER(nombre) = LOWER(?) AND id <> ?",
    )
    .bind(org)
    .bind(nombre)
    .bind(menos)
    .fetch_optional(pool)
    .await?)
}

/// Versión 3.5 (n.º 400): crea una subetiqueta de `madre_id` (un solo nivel; Personal no tiene ni es subetiqueta).
/// Si ya existe esa subetiqueta en esa madre, devuelve esa; si el nombre lo tiene otra etiqueta, no se repite.
pub async fn crear_sub(
    pool: &SqlitePool,
    org: &str,
    madre_id: &str,
    nombre: &str,
) -> Resultado<String> {
    let nombre = nombre.trim();
    if nombre.is_empty() {
        return Err(Error::Datos("la subetiqueta necesita un nombre".into()));
    }
    if es_personal(nombre) {
        return Err(Error::Datos("Personal no puede ser subetiqueta".into()));
    }
    revisar_madre(pool, org, madre_id).await?;
    if let Some((id, madre)) = con_nombre(pool, org, nombre, "").await? {
        if madre.as_deref() == Some(madre_id) {
            return Ok(id);
        }
        return Err(Error::Datos(format!(
            "ya hay una etiqueta «{nombre}»: use otro nombre, o cámbiela de madre en Sistema › Etiquetas"
        )));
    }
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO etiquetas (id, organizacion_id, nombre, creada, madre_id) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(org)
    .bind(nombre)
    .bind(ahora())
    .bind(madre_id)
    .execute(pool)
    .await?;
    Ok(id)
}

/// Versión 3.5: le cambia el nombre a una etiqueta o subetiqueta (Personal se queda como está).
pub async fn renombrar(pool: &SqlitePool, org: &str, id: &str, nombre: &str) -> Resultado<()> {
    let nombre = nombre.trim();
    if nombre.is_empty() {
        return Err(Error::Datos("la etiqueta necesita un nombre".into()));
    }
    let (antes, _) = nombre_y_madre(pool, org, id).await?;
    if es_personal(&antes) || es_personal(nombre) {
        return Err(Error::Datos(
            "Personal es especial: no se le cambia el nombre ni otra se llama así".into(),
        ));
    }
    if con_nombre(pool, org, nombre, id).await?.is_some() {
        return Err(Error::Datos(format!("ya hay una etiqueta «{nombre}»")));
    }
    sqlx::query("UPDATE etiquetas SET nombre = ? WHERE organizacion_id = ? AND id = ?")
        .bind(nombre)
        .bind(org)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Versión 3.5: la pone debajo de otra etiqueta (`Some`) o la deja de primer nivel (`None`). Una etiqueta con
/// subetiquetas no puede pasar a ser subetiqueta (un solo nivel), ni Personal entra.
pub async fn cambiar_madre(
    pool: &SqlitePool,
    org: &str,
    id: &str,
    madre_id: Option<&str>,
) -> Resultado<()> {
    let (nombre, _) = nombre_y_madre(pool, org, id).await?;
    if let Some(m) = madre_id {
        if m == id {
            return Err(Error::Datos(
                "una etiqueta no puede ser su propia madre".into(),
            ));
        }
        if es_personal(&nombre) {
            return Err(Error::Datos("Personal no puede ser subetiqueta".into()));
        }
        revisar_madre(pool, org, m).await?;
        if !hijas(pool, org, id).await?.is_empty() {
            return Err(Error::Datos(format!(
                "«{nombre}» tiene subetiquetas: una subetiqueta no puede tener subetiquetas"
            )));
        }
    }
    sqlx::query("UPDATE etiquetas SET madre_id = ? WHERE organizacion_id = ? AND id = ?")
        .bind(madre_id)
        .bind(org)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Las subetiquetas de una etiqueta: (id, nombre).
pub async fn hijas(pool: &SqlitePool, org: &str, id: &str) -> Resultado<Vec<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT id, nombre FROM etiquetas WHERE organizacion_id = ? AND madre_id = ? ORDER BY nombre COLLATE NOCASE",
    )
    .bind(org)
    .bind(id)
    .fetch_all(pool)
    .await?)
}

/// Crea una etiqueta; si ya existe una con ese nombre (sin importar mayúsculas), devuelve esa.
pub async fn crear(pool: &SqlitePool, org: &str, nombre: &str) -> Resultado<String> {
    let nombre = nombre.trim();
    if nombre.is_empty() {
        return Err(Error::Datos("la etiqueta necesita un nombre".into()));
    }
    let existente: Option<String> = sqlx::query_scalar(
        "SELECT id FROM etiquetas WHERE organizacion_id = ? AND LOWER(nombre) = LOWER(?)",
    )
    .bind(org)
    .bind(nombre)
    .fetch_optional(pool)
    .await?;
    if let Some(id) = existente {
        return Ok(id);
    }
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO etiquetas (id, organizacion_id, nombre, creada) VALUES (?, ?, ?, ?)")
        .bind(&id)
        .bind(org)
        .bind(nombre)
        .bind(ahora())
        .execute(pool)
        .await?;
    Ok(id)
}

/// Borra la etiqueta, sus reglas y a quién la tenía (los correos y chats no se tocan). Versión 3.5: una etiqueta
/// con subetiquetas no se borra (primero se borran o se cambian de madre).
pub async fn borrar(pool: &SqlitePool, org: &str, id: &str) -> Resultado<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let hijas: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM etiquetas WHERE organizacion_id = ? AND madre_id = ?",
    )
    .bind(org)
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if hijas > 0 {
        return Err(Error::Datos(format!(
            "esta etiqueta tiene {hijas} subetiqueta(s): bórrelas o cámbielas de madre primero"
        )));
    }
    for sql in [
        "DELETE FROM etiquetados WHERE organizacion_id = ? AND etiqueta_id = ?",
        "DELETE FROM etiquetas_quitadas WHERE organizacion_id = ? AND etiqueta_id = ?",
        "DELETE FROM etiqueta_reglas WHERE organizacion_id = ? AND etiqueta_id = ?",
        "DELETE FROM claude_etiqueta_carpetas WHERE organizacion_id = ? AND etiqueta_id = ?",
        "DELETE FROM etiquetas WHERE organizacion_id = ? AND id = ?",
    ] {
        sqlx::query(sql)
            .bind(org)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn reglas(pool: &SqlitePool, org: &str) -> Resultado<Vec<ReglaEtiqueta>> {
    Ok(sqlx::query_as(
        "SELECT r.id, r.etiqueta_id, e.nombre AS etiqueta, r.tipo, r.valor
         FROM etiqueta_reglas r JOIN etiquetas e ON e.id = r.etiqueta_id
         WHERE r.organizacion_id = ? ORDER BY e.nombre COLLATE NOCASE, r.tipo, r.valor",
    )
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// Agrega una regla y la aplica de una vez a todo lo guardado. Devuelve cuántos correos etiquetó.
pub async fn agregar_regla(
    pool: &SqlitePool,
    org: &str,
    etiqueta_id: &str,
    tipo: &str,
    valor: &str,
) -> Resultado<u64> {
    let valor = valor.trim().trim_start_matches('@');
    if !TIPOS_DE_REGLA.contains(&tipo) {
        return Err(Error::Datos(
            "la regla es por remitente, dominio o palabra".into(),
        ));
    }
    if valor.is_empty() {
        return Err(Error::Datos("falta el valor de la regla".into()));
    }
    sqlx::query(
        "INSERT INTO etiqueta_reglas (id, organizacion_id, etiqueta_id, tipo, valor, creada)
         SELECT ?, ?, id, ?, ?, ? FROM etiquetas WHERE organizacion_id = ? AND id = ?",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(org)
    .bind(tipo)
    .bind(valor)
    .bind(ahora())
    .bind(org)
    .bind(etiqueta_id)
    .execute(pool)
    .await?;
    aplicar(pool, org).await
}

/// Quita una regla y lo que esa etiqueta tenía por reglas; las que quedan se vuelven a aplicar
/// (lo puesto a mano no se toca).
pub async fn borrar_regla(pool: &SqlitePool, org: &str, id: &str) -> Resultado<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query(
        "DELETE FROM etiquetados WHERE organizacion_id = ? AND origen = 'regla'
           AND etiqueta_id = (SELECT etiqueta_id FROM etiqueta_reglas WHERE id = ?)",
    )
    .bind(org)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM etiqueta_reglas WHERE organizacion_id = ? AND id = ?")
        .bind(org)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    aplicar(pool, org).await.map(drop)
}

/// Los destinatarios de un correo (`c.para`, «a@x.example, Tía <b@y.example>») como «,a@x.example,tía,b@y.example,»:
/// así una dirección o un dominio se buscan exactos, entre comas.
const PARA_SQL: &str = "(',' || REPLACE(REPLACE(REPLACE(REPLACE(REPLACE(LOWER(COALESCE(c.para, '')), ' ', ','), ';', ','),
                         '<', ','), '>', ','), char(9), ',') || ',')";

/// Aplica todas las reglas a todos los correos guardados. Lo que ya tenía la etiqueta no se repite y lo que el
/// usuario le quitó a mano no la vuelve a recibir.
/// Devuelve cuántas etiquetas nuevas puso.
pub async fn aplicar(pool: &SqlitePool, org: &str) -> Resultado<u64> {
    let ahora = ahora();
    let mut puestas = 0;
    // Remitente exacto o dominio (también subdominios), sin importar mayúsculas. En lo enviado se mira a quién iba:
    // lo que el usuario le escribe a un contacto personal también es personal. Versión 0.4.3: también ahí la
    // dirección o el dominio exactos (antes «contiene»: familia.example tocaba familia.example.co y
    // ana@x.example tocaba juana@x.example). `para` se mira como «,dir1,dir2,» (sin nombres ni <>).
    puestas += sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT OR IGNORE INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado)
         SELECT r.organizacion_id, r.etiqueta_id, 'correo', c.id, 'regla', ?
         FROM etiqueta_reglas r JOIN correos c ON c.organizacion_id = r.organizacion_id
         WHERE r.organizacion_id = ? AND (
             (r.tipo = 'remitente' AND LOWER(c.remitente) = LOWER(r.valor))
          OR (r.tipo = 'dominio' AND (LOWER(c.remitente) LIKE '%@' || LOWER(r.valor)
                                   OR LOWER(c.remitente) LIKE '%.' || LOWER(r.valor)))
          OR (c.carpeta = 'enviados' AND r.tipo = 'remitente' AND INSTR({PARA}, ',' || LOWER(r.valor) || ',') > 0)
          OR (c.carpeta = 'enviados' AND r.tipo = 'dominio'
              AND (INSTR({PARA}, '@' || LOWER(r.valor) || ',') > 0 OR INSTR({PARA}, '.' || LOWER(r.valor) || ',') > 0)))
           AND NOT EXISTS (SELECT 1 FROM etiquetas_quitadas q WHERE q.etiqueta_id = r.etiqueta_id
                             AND q.objeto_tipo = 'correo' AND q.objeto_id = c.id)",
        PARA = PARA_SQL
    )))
    .bind(&ahora)
    .bind(org)
    .execute(pool)
    .await?
    .rows_affected();
    // Palabras: con el buscador (sin tildes ni mayúsculas), solo en el asunto o el texto, no en el remitente.
    let palabras: Vec<(String, String)> = sqlx::query_as(
        "SELECT etiqueta_id, valor FROM etiqueta_reglas WHERE organizacion_id = ? AND tipo = 'palabra'",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    for (etiqueta_id, valor) in palabras {
        let Some(consulta) = consulta_fts(&valor, None, false) else {
            continue;
        };
        puestas += sqlx::query(
            "INSERT OR IGNORE INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado)
             SELECT ?, ?, 'correo', b.objeto_id, 'regla', ? FROM busqueda b
             WHERE busqueda MATCH ? AND b.organizacion_id = ? AND b.tipo = 'correo'
               AND NOT EXISTS (SELECT 1 FROM etiquetas_quitadas q WHERE q.etiqueta_id = ?
                                 AND q.objeto_tipo = 'correo' AND q.objeto_id = b.objeto_id)",
        )
        .bind(org)
        .bind(&etiqueta_id)
        .bind(&ahora)
        .bind(format!("{{titulo texto}} : ({consulta})"))
        .bind(org)
        .bind(&etiqueta_id)
        .execute(pool)
        .await?
        .rows_affected();
    }
    Ok(puestas)
}

fn revisar_objeto(objeto_tipo: &str) -> Resultado<()> {
    if OBJETOS.contains(&objeto_tipo) {
        Ok(())
    } else {
        Err(Error::Datos(format!("no se etiqueta un «{objeto_tipo}»")))
    }
}

/// Pone una etiqueta a un correo o un chat (a mano, por regla o por Claude).
pub async fn poner(
    pool: &SqlitePool,
    org: &str,
    etiqueta_id: &str,
    objeto_tipo: &str,
    objeto_id: &str,
    origen: &str,
) -> Resultado<()> {
    revisar_objeto(objeto_tipo)?;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query(
        "DELETE FROM etiquetas_quitadas WHERE organizacion_id = ? AND etiqueta_id = ? AND objeto_tipo = ? AND objeto_id = ?",
    )
    .bind(org)
    .bind(etiqueta_id)
    .bind(objeto_tipo)
    .bind(objeto_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado)
         SELECT ?, id, ?, ?, ?, ? FROM etiquetas WHERE organizacion_id = ? AND id = ?
         ON CONFLICT DO UPDATE SET origen = excluded.origen",
    )
    .bind(org)
    .bind(objeto_tipo)
    .bind(objeto_id)
    .bind(origen)
    .bind(ahora())
    .bind(org)
    .bind(etiqueta_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Quita una etiqueta puesta a un correo o un chat. Queda anotado: una regla no la vuelve a poner.
pub async fn quitar(
    pool: &SqlitePool,
    org: &str,
    etiqueta_id: &str,
    objeto_tipo: &str,
    objeto_id: &str,
) -> Resultado<()> {
    revisar_objeto(objeto_tipo)?;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query(
        "DELETE FROM etiquetados WHERE organizacion_id = ? AND etiqueta_id = ? AND objeto_tipo = ? AND objeto_id = ?",
    )
    .bind(org)
    .bind(etiqueta_id)
    .bind(objeto_tipo)
    .bind(objeto_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT OR IGNORE INTO etiquetas_quitadas (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, quitada)
         SELECT ?, id, ?, ?, ? FROM etiquetas WHERE organizacion_id = ? AND id = ?",
    )
    .bind(org)
    .bind(objeto_tipo)
    .bind(objeto_id)
    .bind(ahora())
    .bind(org)
    .bind(etiqueta_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Las etiquetas de un correo o un chat: (id, nombre).
pub async fn de(
    pool: &SqlitePool,
    org: &str,
    objeto_tipo: &str,
    objeto_id: &str,
) -> Resultado<Vec<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT e.id, e.nombre FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
         WHERE x.organizacion_id = ? AND x.objeto_tipo = ? AND x.objeto_id = ? ORDER BY e.nombre COLLATE NOCASE",
    )
    .bind(org)
    .bind(objeto_tipo)
    .bind(objeto_id)
    .fetch_all(pool)
    .await?)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::base;
    use crate::config::Organizacion;

    const ORG: &str = "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5";

    async fn base_con_correos() -> (::pruebas::Temporal, SqlitePool) {
        let tmp = ::pruebas::carpeta();
        let pool = base::abrir(&tmp.path().join("tablero.db")).await.unwrap();
        base::asegurar_organizacion(
            &pool,
            &Organizacion {
                id: ORG.into(),
                nombre: "Prueba".into(),
            },
        )
        .await
        .unwrap();
        sqlx::query("INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada) VALUES ('k', ?, 'yo@propia.example', 'gmail', 'k', '2026-01-01')")
            .bind(ORG).execute(&pool).await.unwrap();
        for (id, remitente, asunto, texto) in [
            (
                "c1",
                "Extractos@Banco.example",
                "Su extracto",
                "Adjuntamos su extracto",
            ),
            (
                "c2",
                "avisos@pagos.banco.example",
                "Pago recibido",
                "Gracias por su pago",
            ),
            (
                "c3",
                "tia@familia.example",
                "Cumpleaños",
                "Nos vemos el sábado en la finca",
            ),
            (
                "c4",
                "ing@obra.example",
                "Acta de vecindad",
                "Revisión del acta de vecindad",
            ),
        ] {
            sqlx::query("INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, texto, ruta_eml, fecha, creado) VALUES (?, ?, 'k', ?, 'recibidos', ?, ?, ?, 'x', '2026-12-01T00:00:00Z', '2026-12-01')")
                .bind(id).bind(ORG).bind(id).bind(remitente).bind(asunto).bind(texto)
                .execute(&pool).await.unwrap();
        }
        (tmp, pool)
    }

    async fn con(pool: &SqlitePool, etiqueta: &str) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT x.objeto_id FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
             WHERE e.nombre = ? ORDER BY x.objeto_id",
        )
        .bind(etiqueta)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    /// Versión 0.4.1: `ES_PERSONAL_SQL` dice lo mismo que `es_personal` (sin importar mayúsculas ni espacios) y
    /// también cuenta las subetiquetas de Personal que pudiera tener una base vieja.
    #[tokio::test]
    async fn personal_en_sql_recorta_y_cuenta_subetiquetas() {
        let (_tmp, pool) = base_con_correos().await;
        sqlx::query(
            "INSERT INTO etiquetas (id, organizacion_id, nombre, creada, madre_id) VALUES
                 ('p', ?1, ' PERSONAL ', 'x', NULL), ('fam', ?1, 'Familia', 'x', 'p'),
                 ('obra', ?1, 'Obra', 'x', NULL), ('sub', ?1, 'Personales', 'x', 'obra')",
        )
        .bind(ORG)
        .execute(&pool)
        .await
        .unwrap();
        let personales: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT e.id FROM etiquetas e WHERE e.organizacion_id = ? AND {ES_PERSONAL_SQL} ORDER BY e.id"
        )))
        .bind(ORG)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(personales, ["fam", "p"]);
        assert!(es_personal(" PERSONAL ") && !es_personal("Personales"));
    }

    /// Versión 3.5 (n.º 400): un solo nivel, Personal no entra, una madre con hijas no se borra, y filtrar por la
    /// madre (la vista `etiquetados_con_madre`) trae lo de sus subetiquetas.
    #[tokio::test]
    async fn subetiquetas_de_un_solo_nivel() {
        let (_tmp, pool) = base_con_correos().await;
        let cot = crear(&pool, ORG, "Cotizaciones").await.unwrap();
        let a = crear_sub(&pool, ORG, &cot, "Empresa A").await.unwrap();
        assert_eq!(
            crear_sub(&pool, ORG, &cot, " empresa a ").await.unwrap(),
            a,
            "no se repite"
        );
        let b = crear_sub(&pool, ORG, &cot, "Empresa B").await.unwrap();
        // Una subetiqueta no tiene hijas, ni otra etiqueta con ese nombre se repite.
        assert!(crear_sub(&pool, ORG, &a, "Proyecto X").await.is_err());
        let trabajo = crear(&pool, ORG, "Trabajo").await.unwrap();
        assert!(crear_sub(&pool, ORG, &trabajo, "Empresa A").await.is_err());
        // Personal: ni madre ni subetiqueta.
        let personal = crear(&pool, ORG, PERSONAL).await.unwrap();
        assert!(crear_sub(&pool, ORG, &personal, "Familia").await.is_err());
        assert!(crear_sub(&pool, ORG, &cot, "personal").await.is_err());
        assert!(
            cambiar_madre(&pool, ORG, &personal, Some(&cot))
                .await
                .is_err()
        );
        assert!(renombrar(&pool, ORG, &personal, "Casa").await.is_err());
        assert!(renombrar(&pool, ORG, &a, "Empresa B").await.is_err());
        renombrar(&pool, ORG, &a, "Empresa Alfa").await.unwrap();
        // Una madre con hijas no pasa a ser subetiqueta, ni se borra mientras las tenga.
        assert!(
            cambiar_madre(&pool, ORG, &cot, Some(&trabajo))
                .await
                .is_err()
        );
        assert!(borrar(&pool, ORG, &cot).await.is_err());
        cambiar_madre(&pool, ORG, &b, Some(&trabajo)).await.unwrap();
        // La lista: cada madre seguida de las suyas, con «Madre › Sub».
        let rutas: Vec<String> = lista(&pool, ORG)
            .await
            .unwrap()
            .into_iter()
            .map(|e| e.ruta)
            .collect();
        assert_eq!(
            rutas,
            [
                "Cotizaciones",
                "Cotizaciones › Empresa Alfa",
                "Personal",
                "Trabajo",
                "Trabajo › Empresa B"
            ]
        );
        // Filtrar por la madre trae lo suyo y lo de sus subetiquetas, sin repetir; contar también.
        poner(&pool, ORG, &a, "correo", "c1", "manual")
            .await
            .unwrap();
        poner(&pool, ORG, &cot, "correo", "c1", "manual")
            .await
            .unwrap();
        poner(&pool, ORG, &cot, "correo", "c2", "manual")
            .await
            .unwrap();
        let de_madre: Vec<String> = sqlx::query_scalar(
            "SELECT objeto_id FROM etiquetados_con_madre WHERE etiqueta_id = ? ORDER BY objeto_id",
        )
        .bind(&cot)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(de_madre, ["c1", "c2"]);
        let l = lista(&pool, ORG).await.unwrap();
        assert_eq!(l.iter().find(|e| e.id == cot).unwrap().correos, 2);
        assert_eq!(
            l.iter().find(|e| e.id == a).unwrap().madre_id.as_deref(),
            Some(cot.as_str())
        );
        // Sin hijas ya se puede borrar.
        cambiar_madre(&pool, ORG, &a, None).await.unwrap();
        borrar(&pool, ORG, &cot).await.unwrap();
    }

    #[tokio::test]
    async fn en_lo_enviado_la_regla_mira_a_quien_iba() {
        let (_tmp, pool) = base_con_correos().await;
        for (id, para) in [
            ("e1", "Tía <tia@familia.example>"),
            ("e2", "ing@obra.example"),
            // 0.4.3: el dominio y la dirección exactos, no «contiene».
            ("e3", "ventas@familia.example.co, juana@obra.example"),
            ("e4", "x@otra.example; ana@obra.example"),
        ] {
            sqlx::query("INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, para, ruta_eml, fecha, creado) VALUES (?, ?, 'k', ?, 'enviados', 'yo@empresa.example', ?, 'x', '2026-12-02T00:00:00Z', '2026-12-02')")
                .bind(id).bind(ORG).bind(id).bind(para)
                .execute(&pool).await.unwrap();
        }
        let personal = crear(&pool, ORG, "Personal").await.unwrap();
        agregar_regla(&pool, ORG, &personal, "dominio", "familia.example")
            .await
            .unwrap();
        assert_eq!(con(&pool, "Personal").await, ["c3", "e1"]);
        let ana = crear(&pool, ORG, "Ana").await.unwrap();
        agregar_regla(&pool, ORG, &ana, "remitente", "ana@obra.example")
            .await
            .unwrap();
        assert_eq!(con(&pool, "Ana").await, ["e4"]);
    }

    #[tokio::test]
    async fn las_reglas_etiquetan_lo_guardado_sin_repetir() {
        let (_tmp, pool) = base_con_correos().await;
        let banco = crear(&pool, ORG, "Bancos").await.unwrap();
        assert_eq!(
            crear(&pool, ORG, " bancos ").await.unwrap(),
            banco,
            "no se repite"
        );
        let familia = crear(&pool, ORG, "Familia").await.unwrap();

        // Dominio: también el subdominio, sin importar mayúsculas.
        assert_eq!(
            agregar_regla(&pool, ORG, &banco, "dominio", "@banco.example")
                .await
                .unwrap(),
            2
        );
        // Palabra sin tilde encuentra «sábado».
        assert_eq!(
            agregar_regla(&pool, ORG, &familia, "palabra", "sabado")
                .await
                .unwrap(),
            1
        );
        assert_eq!(con(&pool, "Bancos").await, ["c1", "c2"]);
        assert_eq!(con(&pool, "Familia").await, ["c3"]);
        assert_eq!(
            aplicar(&pool, ORG).await.unwrap(),
            0,
            "aplicar otra vez no repite"
        );
        // Una palabra no se busca en el remitente: «obra» no etiqueta lo que llega de ing@obra.example.
        let obra = crear(&pool, ORG, "Obra").await.unwrap();
        assert_eq!(
            agregar_regla(&pool, ORG, &obra, "palabra", "obra")
                .await
                .unwrap(),
            0
        );
        // Lo que el usuario quita a mano no lo vuelve a poner la regla; ponerlo a mano sí vale.
        quitar(&pool, ORG, &banco, "correo", "c1").await.unwrap();
        assert_eq!(aplicar(&pool, ORG).await.unwrap(), 0);
        assert_eq!(con(&pool, "Bancos").await, ["c2"]);
        poner(&pool, ORG, &banco, "correo", "c1", "manual")
            .await
            .unwrap();
        assert_eq!(con(&pool, "Bancos").await, ["c1", "c2"]);

        // A mano: una etiqueta a un chat; quitar la regla no quita lo puesto a mano.
        poner(&pool, ORG, &familia, "wa_chat", "chat-1", "manual")
            .await
            .unwrap();
        let regla = reglas(&pool, ORG)
            .await
            .unwrap()
            .into_iter()
            .find(|r| r.etiqueta == "Familia")
            .unwrap();
        borrar_regla(&pool, ORG, &regla.id).await.unwrap();
        assert_eq!(con(&pool, "Familia").await, ["chat-1"]);
        assert!(
            poner(&pool, ORG, &familia, "otra_cosa", "x", "manual")
                .await
                .is_err()
        );

        let lista = lista(&pool, ORG).await.unwrap();
        let b = lista.iter().find(|e| e.nombre == "Bancos").unwrap();
        assert_eq!((b.correos, b.chats), (2, 0));
        borrar(&pool, ORG, &banco).await.unwrap();
        assert!(con(&pool, "Bancos").await.is_empty());
        assert_eq!(de(&pool, ORG, "wa_chat", "chat-1").await.unwrap().len(), 1);
    }
}
