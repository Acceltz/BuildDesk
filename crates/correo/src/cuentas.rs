//! Cuentas de correo, el cursor de cada carpeta y las reglas del usuario, en la base.

use nucleo::base::ahora;
use sqlx::{FromRow, SqlitePool};

use crate::clasificar::Regla;
use crate::{CarpetaCorreo, Cursor, Error, Resultado};

#[derive(Debug, Clone, PartialEq, FromRow, serde::Serialize)]
pub struct Cuenta {
    pub id: String,
    pub direccion: String,
    pub proveedor: String,
    pub servidor: Option<String>,
    pub puerto: Option<i64>,
    pub usuario: Option<String>,
    pub contrato_id: Option<String>,
    pub clave: String,
    pub estado: String,
    pub ultimo_error: Option<String>,
    pub errores_seguidos: i64,
    pub ultima_sincronizacion: Option<String>,
    /// Servidor de salida («servidor:puerto»), si no es el de siempre (ver `envio::smtp_de`).
    pub smtp: Option<String>,
}

/// Datos de una cuenta nueva.
pub struct Nueva<'a> {
    pub direccion: &'a str,
    pub proveedor: &'a str,
    pub servidor: Option<&'a str>,
    pub puerto: Option<u16>,
    pub usuario: Option<&'a str>,
    pub contrato_id: Option<&'a str>,
}

/// Columnas de `Cuenta` (como macro para que la consulta siga siendo texto fijo).
macro_rules! campos {
    () => {
        "id, direccion, proveedor, servidor, puerto, usuario, contrato_id, clave, estado, \
         ultimo_error, errores_seguidos, ultima_sincronizacion, smtp"
    };
}

/// Nombre del archivo de la clave de una cuenta (sin la extensión .bin).
pub fn nombre_clave(direccion: &str) -> String {
    format!("correo-{}", crate::guardar::carpeta_de_cuenta(direccion))
}

/// Guarda la cuenta en la base. La clave ya debe estar guardada cifrada con [`nombre_clave`].
pub async fn agregar(pool: &SqlitePool, org: &str, n: &Nueva<'_>) -> Resultado<Cuenta> {
    let direccion = n.direccion.trim().to_lowercase();
    if !direccion.contains('@') {
        return Err(Error::Config(format!(
            "«{direccion}» no parece una dirección de correo"
        )));
    }
    if !["microsoft", "gmail", "imap"].contains(&n.proveedor) {
        return Err(Error::Config(
            "el tipo de cuenta es microsoft, gmail o imap".into(),
        ));
    }
    if por_direccion(pool, org, &direccion).await?.is_some() {
        return Err(Error::Config(format!(
            "la cuenta {direccion} ya estaba agregada"
        )));
    }
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, servidor, puerto, usuario,
             contrato_id, clave, creada)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(org)
    .bind(&direccion)
    .bind(n.proveedor)
    .bind(n.servidor)
    .bind(n.puerto.map(i64::from))
    .bind(n.usuario)
    .bind(n.contrato_id)
    .bind(nombre_clave(&direccion))
    .bind(ahora())
    .execute(pool)
    .await?;
    Ok(por_direccion(pool, org, &direccion)
        .await?
        .expect("recién agregada"))
}

pub async fn por_direccion(
    pool: &SqlitePool,
    org: &str,
    direccion: &str,
) -> Resultado<Option<Cuenta>> {
    Ok(sqlx::query_as(concat!(
        "SELECT ",
        campos!(),
        " FROM cuentas_correo WHERE organizacion_id = ? AND direccion = ?"
    ))
    .bind(org)
    .bind(direccion.trim().to_lowercase())
    .fetch_optional(pool)
    .await?)
}

pub async fn lista(pool: &SqlitePool, org: &str) -> Resultado<Vec<Cuenta>> {
    Ok(sqlx::query_as(concat!(
        "SELECT ",
        campos!(),
        " FROM cuentas_correo WHERE organizacion_id = ? ORDER BY direccion"
    ))
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// La lectura salió bien: estado activa, sin error.
pub async fn marcar_bien(pool: &SqlitePool, cuenta_id: &str) -> Resultado<()> {
    sqlx::query(
        "UPDATE cuentas_correo SET estado = 'activa', ultimo_error = NULL, errores_seguidos = 0,
             ultima_sincronizacion = ? WHERE id = ?",
    )
    .bind(ahora())
    .bind(cuenta_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Se volvió a iniciar sesión: sin error y con su turno ya (la próxima revisión la lee).
pub async fn sin_error(pool: &SqlitePool, cuenta_id: &str) -> Resultado<()> {
    sqlx::query(
        "UPDATE cuentas_correo SET estado = 'activa', ultimo_error = NULL, errores_seguidos = 0 WHERE id = ?",
    )
    .bind(cuenta_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Cuántos correos de esta cuenta se dejaron pasar (auditoría `correo_saltado`, «<dirección> <carpeta> <id>»)
/// desde su último «Reintentar».
pub async fn saltados(pool: &SqlitePool, org: &str, direccion: &str) -> Resultado<i64> {
    // rowid: el orden en que se anotaron (la fecha va al segundo y la auditoría no se cambia ni se borra).
    Ok(sqlx::query_scalar(
        "SELECT COUNT(*) FROM auditoria WHERE organizacion_id = ?1 AND accion = 'correo_saltado'
           AND substr(detalle, 1, length(?2) + 1) = ?2 || ' '
           AND rowid > COALESCE((SELECT MAX(rowid) FROM auditoria WHERE organizacion_id = ?1
                                   AND accion = 'correo_reintentar' AND detalle = ?2), 0)",
    )
    .bind(org)
    .bind(direccion)
    .fetch_one(pool)
    .await?)
}

/// «Reintentar»: la próxima revisión vuelve a mirar todas las carpetas de la cuenta y baja solo lo que falta (IMAP:
/// como si la carpeta hubiera cambiado en el servidor, que compara por Message-ID; Microsoft: la lista desde el
/// principio, que salta lo ya guardado). Los que se habían dejado pasar se vuelven a intentar.
pub async fn reintentar_saltados(pool: &SqlitePool, org: &str, cuenta: &Cuenta) -> Resultado<()> {
    sqlx::query(
        "UPDATE cuentas_carpetas SET uidvalidity = CASE WHEN uidvalidity IS NULL THEN NULL ELSE -1 END,
                enlace_delta = NULL
         WHERE cuenta_id = ?",
    )
    .bind(&cuenta.id)
    .execute(pool)
    .await?;
    nucleo::base::auditar(
        pool,
        org,
        "usuario",
        "correo_reintentar",
        Some(&cuenta.direccion),
    )
    .await?;
    Ok(())
}

/// La lectura falló: se anota el error (sin claves) y se cuenta para esperar más la próxima vez.
pub async fn marcar_error(pool: &SqlitePool, cuenta_id: &str, error: &str) -> Resultado<i64> {
    Ok(sqlx::query_scalar(
        "UPDATE cuentas_correo SET estado = 'error', ultimo_error = ?, errores_seguidos = errores_seguidos + 1
         WHERE id = ? RETURNING errores_seguidos",
    )
    .bind(error)
    .bind(cuenta_id)
    .fetch_one(pool)
    .await?)
}

pub async fn cursor(
    pool: &SqlitePool,
    cuenta_id: &str,
    carpeta: CarpetaCorreo,
) -> Resultado<Cursor> {
    let fila: Option<(Option<i64>, Option<i64>, Option<String>)> = sqlx::query_as(
        "SELECT uidvalidity, ultimo_uid, enlace_delta FROM cuentas_carpetas WHERE cuenta_id = ? AND carpeta = ?",
    )
    .bind(cuenta_id)
    .bind(carpeta.como_texto())
    .fetch_optional(pool)
    .await?;
    Ok(fila
        .map(|(uidvalidity, ultimo_uid, enlace)| Cursor {
            uidvalidity,
            ultimo_uid,
            enlace,
        })
        .unwrap_or_default())
}

pub async fn guardar_cursor(
    pool: &SqlitePool,
    org: &str,
    cuenta_id: &str,
    carpeta: CarpetaCorreo,
    c: &Cursor,
) -> Resultado<()> {
    sqlx::query(
        "INSERT INTO cuentas_carpetas (cuenta_id, organizacion_id, carpeta, uidvalidity, ultimo_uid, enlace_delta, actualizada)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (cuenta_id, carpeta) DO UPDATE SET uidvalidity = excluded.uidvalidity,
             ultimo_uid = excluded.ultimo_uid, enlace_delta = excluded.enlace_delta, actualizada = excluded.actualizada",
    )
    .bind(cuenta_id)
    .bind(org)
    .bind(carpeta.como_texto())
    .bind(c.uidvalidity)
    .bind(c.ultimo_uid)
    .bind(&c.enlace)
    .bind(ahora())
    .execute(pool)
    .await?;
    Ok(())
}

/// Olvida hasta dónde se leyó cada cuenta: la próxima revisión vuelve a buscar desde la primera
/// fecha de config.toml (se usa al ampliar el historial). Lo que ya estaba no se duplica.
pub async fn releer_todo(pool: &SqlitePool, org: &str) -> Resultado<()> {
    sqlx::query("DELETE FROM cuentas_carpetas WHERE organizacion_id = ?")
        .bind(org)
        .execute(pool)
        .await?;
    Ok(())
}

/// Agrega una regla. Debe decir a qué contrato o a qué prioridad lleva (o las dos).
pub async fn agregar_regla(
    pool: &SqlitePool,
    org: &str,
    tipo: &str,
    valor: &str,
    contrato_id: Option<&str>,
    prioridad: Option<&str>,
) -> Resultado<()> {
    if !["remitente", "dominio", "palabra", "codigo_asunto"].contains(&tipo) {
        return Err(Error::Config(
            "el tipo de regla es remitente, dominio, palabra o codigo_asunto".into(),
        ));
    }
    if valor.trim().is_empty() {
        return Err(Error::Config("la regla necesita un valor".into()));
    }
    if contrato_id.is_none() && prioridad.is_none() {
        return Err(Error::Config(
            "la regla debe llevar un contrato, una prioridad o las dos".into(),
        ));
    }
    if prioridad.is_some_and(|p| !["P1", "P2", "P3", "P4"].contains(&p)) {
        return Err(Error::Config("la prioridad es P1, P2, P3 o P4".into()));
    }
    sqlx::query(
        "INSERT INTO reglas (id, organizacion_id, tipo, valor, contrato_id, prioridad, creada) VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(org)
    .bind(tipo)
    .bind(valor.trim().to_lowercase())
    .bind(contrato_id)
    .bind(prioridad)
    .bind(ahora())
    .execute(pool)
    .await?;
    Ok(())
}

/// Una regla de contrato o prioridad, como la muestra la app.
#[derive(Debug, Clone, sqlx::FromRow, serde::Serialize)]
pub struct FilaRegla {
    pub id: String,
    pub tipo: String,
    pub valor: String,
    pub contrato: Option<String>,
    pub prioridad: Option<String>,
}

pub async fn reglas(pool: &SqlitePool, org: &str) -> Resultado<Vec<FilaRegla>> {
    Ok(sqlx::query_as(
        "SELECT r.id, r.tipo, r.valor, c.codigo AS contrato, r.prioridad
         FROM reglas r LEFT JOIN contratos c ON c.id = r.contrato_id
         WHERE r.organizacion_id = ? AND r.activa = 1 ORDER BY r.creada",
    )
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// La regla deja de aplicarse a los correos que lleguen (lo ya clasificado no cambia).
pub async fn quitar_regla(pool: &SqlitePool, org: &str, id: &str) -> Resultado<()> {
    sqlx::query("UPDATE reglas SET activa = 0 WHERE organizacion_id = ? AND id = ?")
        .bind(org)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn reglas_activas(pool: &SqlitePool, org: &str) -> Resultado<Vec<Regla>> {
    Ok(sqlx::query_as(
        "SELECT tipo, valor, contrato_id, prioridad FROM reglas WHERE organizacion_id = ? AND activa = 1 ORDER BY creada",
    )
    .bind(org)
    .fetch_all(pool)
    .await?)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_nombre_de_la_clave_no_se_sale_de_la_carpeta() {
        assert_eq!(
            nombre_clave(" Obra@Ejemplo.invalid "),
            "correo-obra@ejemplo.invalid"
        );
        assert_eq!(nombre_clave("a/../b@x"), "correo-a_.._b@x");
    }
}
