//! Paso 4.5i: restablecer o borrar una cuenta de correo o un número de WhatsApp, y borrar correos o chats sueltos,
//! con lo de Claude de cada uno (decisión 155).
//!
//! - **Restablecer** borra lo bajado (correos o mensajes, sus archivos) y deja la cuenta, su clave o su vinculación:
//!   el servicio lo vuelve a traer. En WhatsApp los chats se quedan (con su marca, contrato, etiquetas y lo de Claude)
//!   y se vuelven a llenar desde el buzón del motor, que no se toca.
//! - **Borrar** quita además la cuenta (su clave cifrada o la sesión del motor) y lo de Claude de sus chats y
//!   correos (conversaciones, notas «Cómo le hablo», alertas, reglas, propuestas).
//! - Lo que también está en otra cuenta propia (un correo que llegó a dos cuentas suyas, un grupo con dos de sus
//!   números) no se borra: solo pierde la cuenta borrada.
//!
//! Todo lo de la base va en una sola transacción. Los archivos se apuntan en `archivos_por_borrar` dentro de esa
//! misma transacción y se borran después del commit; uno que no se puede borrar (abierto en otro programa) se
//! queda apuntado y se reintenta al arrancar el servicio. Un archivo solo se borra si ya ninguna fila lo usa (los
//! archivos repetidos se guardan una sola vez y los comparten varios correos o mensajes).
//!
//! Una cuenta o número entero se borra con el servicio detenido (la app lo detiene, borra y se reabre): así ni la
//! lectura del correo ni el motor de ese número escriben a medias, y el motor suelta su sesión. Lo suelto se borra
//! con el servicio andando: la transacción espera su turno (`BEGIN IMMEDIATE`) y lo de ese chat en el buzón del
//! motor se borra también, para que la revisión siguiente no lo vuelva a traer.

use std::path::{Component, Path};

use anyhow::{Result, bail};
use nucleo::base::{self, SqlitePool};
use nucleo::carpeta::Carpeta;
use serde::Serialize;
use sqlx::SqliteConnection;

/// Qué se borra o restablece.
#[derive(Debug, Clone, Copy)]
pub enum Que<'a> {
    /// Una cuenta de correo (`cuentas_correo.id`).
    CuentaCorreo(&'a str),
    /// Un número de WhatsApp (`wa_cuentas.id`).
    Numero(&'a str),
    /// Correos sueltos (`correos.id`).
    Correos(&'a [String]),
    /// Un chat suelto (`wa_chats.id`).
    Chat(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    Borrar,
    Restablecer,
}

/// Lo que se va a borrar (o se borró), para decirlo antes de confirmar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Cuanto {
    /// Cómo se llama la cuenta o el número (lo que hay que escribir para confirmar); vacío en lo suelto.
    pub nombre: String,
    pub correos: i64,
    pub chats: i64,
    pub mensajes: i64,
    pub archivos: i64,
    /// Conversaciones con Claude, notas «Cómo le hablo», alertas, reglas y propuestas.
    pub claude: i64,
    /// Correos o chats que también son de otra cuenta propia: se quedan.
    pub compartidos: i64,
}

/// Qué tablas temporales llevan lo marcado (por conexión: se vacían antes de usarlas).
const TEMPORALES: &[&str] = &[
    "CREATE TEMP TABLE IF NOT EXISTS b_correos (id TEXT PRIMARY KEY)",
    "CREATE TEMP TABLE IF NOT EXISTS b_chats (id TEXT PRIMARY KEY)",
    "CREATE TEMP TABLE IF NOT EXISTS b_jids (jid TEXT PRIMARY KEY)",
    "CREATE TEMP TABLE IF NOT EXISTS b_mensajes (id TEXT PRIMARY KEY)",
    "DELETE FROM temp.b_correos",
    "DELETE FROM temp.b_chats",
    "DELETE FROM temp.b_jids",
    "DELETE FROM temp.b_mensajes",
];

async fn uno(c: &mut SqliteConnection, sql: &'static str, org: &str) -> Result<i64> {
    Ok(sqlx::query_scalar(sql).bind(org).fetch_one(c).await?)
}

/// Marca en las tablas temporales lo que se borra. Devuelve el nombre de la cuenta (vacío en lo suelto) y cuántos
/// compartidos se quedan.
async fn marcar(c: &mut SqliteConnection, org: &str, que: Que<'_>) -> Result<(String, i64)> {
    for sql in TEMPORALES {
        sqlx::query(*sql).execute(&mut *c).await?;
    }
    let (nombre, compartidos) = match que {
        Que::CuentaCorreo(id) => {
            let Some(direccion): Option<String> = sqlx::query_scalar(
                "SELECT direccion FROM cuentas_correo WHERE organizacion_id = ? AND id = ?",
            )
            .bind(org)
            .bind(id)
            .fetch_optional(&mut *c)
            .await?
            else {
                bail!("esa cuenta de correo ya no está");
            };
            // Los suyos: los que llegaron a ella (o se guardaron desde ella) y a ninguna otra cuenta propia.
            sqlx::query(
                "INSERT INTO temp.b_correos (id)
                 SELECT x.id FROM (SELECT correo_id AS id FROM correo_copias WHERE cuenta_id = ?2
                                   UNION SELECT id FROM correos WHERE organizacion_id = ?1 AND cuenta_id = ?2) x
                 JOIN correos c ON c.id = x.id AND c.organizacion_id = ?1
                 WHERE NOT EXISTS (SELECT 1 FROM correo_copias k WHERE k.correo_id = x.id AND k.cuenta_id <> ?2)",
            )
            .bind(org)
            .bind(id)
            .execute(&mut *c)
            .await?;
            let compartidos: i64 = sqlx::query_scalar(
                "SELECT COUNT(DISTINCT k.correo_id) FROM correo_copias k WHERE k.cuenta_id = ?
                 AND EXISTS (SELECT 1 FROM correo_copias o WHERE o.correo_id = k.correo_id AND o.cuenta_id <> k.cuenta_id)",
            )
            .bind(id)
            .fetch_one(&mut *c)
            .await?;
            (direccion, compartidos)
        }
        Que::Numero(id) => {
            let Some((nombre, numero)): Option<(String, Option<String>)> = sqlx::query_as(
                "SELECT nombre, numero FROM wa_cuentas WHERE organizacion_id = ? AND id = ?",
            )
            .bind(org)
            .bind(id)
            .fetch_optional(&mut *c)
            .await?
            else {
                bail!("ese número de WhatsApp ya no está");
            };
            // Si el mismo teléfono está agregado dos veces, sus chats siguen siendo del otro.
            let otro_igual: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM wa_cuentas WHERE organizacion_id = ? AND id <> ? AND numero = ?",
            )
            .bind(org)
            .bind(id)
            .bind(&numero)
            .fetch_one(&mut *c)
            .await?;
            let mut compartidos = 0;
            if let Some(tel) = numero.as_deref().filter(|_| otro_igual == 0) {
                sqlx::query(
                    "INSERT INTO temp.b_jids (jid) SELECT n.chat_jid FROM wa_chat_numeros n
                     WHERE n.organizacion_id = ?1 AND n.numero = ?2 AND NOT EXISTS (
                         SELECT 1 FROM wa_chat_numeros o WHERE o.organizacion_id = n.organizacion_id
                           AND o.chat_jid = n.chat_jid AND o.numero <> n.numero)",
                )
                .bind(org)
                .bind(tel)
                .execute(&mut *c)
                .await?;
                compartidos = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM wa_chat_numeros WHERE organizacion_id = ? AND numero = ?
                     AND chat_jid NOT IN (SELECT jid FROM temp.b_jids)",
                )
                .bind(org)
                .bind(tel)
                .fetch_one(&mut *c)
                .await?;
            }
            // Para confirmar se escribe el nombre que le puso el usuario.
            (nombre, compartidos)
        }
        Que::Correos(ids) => {
            for id in ids {
                sqlx::query(
                    "INSERT OR IGNORE INTO temp.b_correos (id) SELECT id FROM correos WHERE organizacion_id = ? AND id = ?",
                )
                .bind(org)
                .bind(id)
                .execute(&mut *c)
                .await?;
            }
            (String::new(), 0)
        }
        Que::Chat(id) => {
            sqlx::query(
                "INSERT INTO temp.b_jids (jid) SELECT canal_id FROM wa_chats WHERE organizacion_id = ? AND id = ?",
            )
            .bind(org)
            .bind(id)
            .execute(&mut *c)
            .await?;
            (String::new(), 0)
        }
    };
    sqlx::query(
        "INSERT INTO temp.b_chats (id) SELECT id FROM wa_chats
         WHERE organizacion_id = ? AND canal_id IN (SELECT jid FROM temp.b_jids)",
    )
    .bind(org)
    .execute(&mut *c)
    .await?;
    sqlx::query(
        "INSERT INTO temp.b_mensajes (id) SELECT m.id FROM temp.b_chats b JOIN wa_mensajes m ON m.chat_id = b.id",
    )
    .execute(&mut *c)
    .await?;
    Ok((nombre, compartidos))
}

/// Cuenta lo marcado.
async fn contar(
    c: &mut SqliteConnection,
    org: &str,
    modo: Modo,
    nombre: String,
    compartidos: i64,
) -> Result<Cuanto> {
    let archivos = uno(
        c,
        "SELECT COUNT(DISTINCT ruta) FROM (
             SELECT ruta_eml AS ruta FROM correos WHERE id IN (SELECT id FROM temp.b_correos)
             UNION ALL SELECT ruta FROM adjuntos WHERE correo_id IN (SELECT id FROM temp.b_correos)
             UNION ALL SELECT ruta FROM wa_adjuntos WHERE huella IS NOT NULL
                 AND mensaje_id IN (SELECT id FROM temp.b_mensajes)) WHERE ?1 IS NOT NULL",
        org,
    )
    .await?;
    // Lo de Claude de los correos (propuestas) se va siempre con ellos; el de los chats, solo al borrar.
    let mut claude = uno(
        c,
        "SELECT COUNT(*) FROM propuestas WHERE organizacion_id = ?1 AND objeto_tipo = 'correo'
           AND objeto_id IN (SELECT id FROM temp.b_correos)",
        org,
    )
    .await?;
    if modo == Modo::Borrar {
        claude += uno(
            c,
            "SELECT (SELECT COUNT(*) FROM claude_conversaciones WHERE organizacion_id = ?1
                       AND chat_id IN (SELECT id FROM temp.b_chats))
                  + (SELECT COUNT(*) FROM claude_notas WHERE organizacion_id = ?1
                       AND chat_id IN (SELECT id FROM temp.b_chats))
                  + (SELECT COUNT(*) FROM claude_alertas WHERE organizacion_id = ?1
                       AND chat_jid IN (SELECT jid FROM temp.b_jids))
                  + (SELECT COUNT(*) FROM wa_reglas_claude WHERE organizacion_id = ?1
                       AND chat_jid IN (SELECT jid FROM temp.b_jids))
                  + (SELECT COUNT(*) FROM propuestas WHERE organizacion_id = ?1 AND objeto_tipo = 'wa_chat'
                       AND objeto_id IN (SELECT id FROM temp.b_chats))",
            org,
        )
        .await?;
    }
    Ok(Cuanto {
        nombre,
        correos: uno(
            c,
            "SELECT COUNT(*) FROM temp.b_correos WHERE ?1 IS NOT NULL",
            org,
        )
        .await?,
        chats: uno(
            c,
            "SELECT COUNT(*) FROM temp.b_jids WHERE ?1 IS NOT NULL",
            org,
        )
        .await?,
        mensajes: uno(
            c,
            "SELECT COUNT(*) FROM temp.b_mensajes WHERE ?1 IS NOT NULL",
            org,
        )
        .await?,
        archivos,
        claude,
        compartidos,
    })
}

/// Lo que se borraría, sin borrar nada.
pub async fn cuanto(pool: &SqlitePool, org: &str, que: Que<'_>, modo: Modo) -> Result<Cuanto> {
    let mut c = pool.acquire().await?;
    let (nombre, compartidos) = marcar(&mut c, org, que).await?;
    contar(&mut c, org, modo, nombre, compartidos).await
}

/// Borra o restablece. `confirmacion`: en una cuenta o número entero, lo que escribió el usuario (debe ser su
/// nombre, sin importar mayúsculas ni espacios de más); en lo suelto no se pide. Antes hace un respaldo
/// (`respaldos\antes-de-borrar-…`); si no se puede, no borra nada. Devuelve lo que se borró.
pub async fn hacer(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    org: &str,
    que: Que<'_>,
    modo: Modo,
    confirmacion: Option<&str>,
) -> Result<Cuanto> {
    if matches!(que, Que::Correos(_) | Que::Chat(_)) && modo == Modo::Restablecer {
        bail!("lo suelto solo se puede borrar");
    }
    if let Que::CuentaCorreo(_) | Que::Numero(_) = que {
        let previo = cuanto(pool, org, que, modo).await?;
        let escrito = confirmacion.unwrap_or_default().trim().to_lowercase();
        if escrito != previo.nombre.trim().to_lowercase() {
            bail!(
                "para confirmar escriba exactamente «{}»; no se borró nada",
                previo.nombre
            );
        }
    }
    nucleo::respaldo::antes_de_borrar(pool, carpeta)
        .await
        .map_err(|e| anyhow::anyhow!("no se pudo hacer el respaldo de antes de borrar (¿queda poco espacio en el disco? borre respaldos viejos en la carpeta de respaldos), así que no se borró nada: {e}"))?;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let (nombre, compartidos) = marcar(&mut tx, org, que).await?;
    let hecho = contar(&mut tx, org, modo, nombre, compartidos).await?;
    // Las carpetas de la cuenta o de los chats: también se mira lo que quedó en ellas sin fila en la base (un
    // archivo escrito justo antes de que se cortara una lectura).
    let mut carpetas: Vec<String> = sqlx::query_scalar("SELECT jid FROM temp.b_jids")
        .fetch_all(&mut *tx)
        .await?
        .iter()
        .map(|jid: &String| {
            format!(
                "whatsapp/medios/{}",
                nucleo::carpeta::nombre_seguro(jid, "chat")
            )
        })
        .collect();
    if let Que::CuentaCorreo(_) = que {
        let dir = correo::guardar::carpeta_de_cuenta(&hecho.nombre);
        carpetas.extend([format!("correo/{dir}"), format!("adjuntos/{dir}")]);
    }
    aplicar(&mut tx, org, que, modo).await?;
    let (accion, actor_que) = match (que, modo) {
        (Que::CuentaCorreo(_), Modo::Borrar) => ("cuenta_correo_borrada", hecho.nombre.as_str()),
        (Que::CuentaCorreo(_), Modo::Restablecer) => {
            ("cuenta_correo_restablecida", hecho.nombre.as_str())
        }
        (Que::Numero(_), Modo::Borrar) => ("numero_whatsapp_borrado", hecho.nombre.as_str()),
        (Que::Numero(_), Modo::Restablecer) => {
            ("numero_whatsapp_restablecido", hecho.nombre.as_str())
        }
        (Que::Correos(_), _) => ("correos_borrados", ""),
        (Que::Chat(_), _) => ("chat_borrado", ""),
    };
    // Qué se borró, sin el contenido (ni asuntos, ni nombres de chats, ni textos).
    let detalle = format!(
        "{}{}{} correos, {} chats, {} mensajes, {} archivos, {} de Claude; {} compartidos se quedan",
        actor_que,
        if actor_que.is_empty() { "" } else { ": " },
        hecho.correos,
        hecho.chats,
        hecho.mensajes,
        hecho.archivos,
        hecho.claude,
        hecho.compartidos
    );
    sqlx::query(
        "INSERT INTO auditoria (id, organizacion_id, fecha, actor, accion, detalle) VALUES (?, ?, ?, 'usuario', ?, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(org)
    .bind(base::ahora())
    .bind(accion)
    .bind(&detalle)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    tracing::info!("Borrado ({accion}): {detalle}");
    let ahora = base::ahora();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    for dir in carpetas {
        for ruta in archivos_en(carpeta.raiz(), &dir) {
            apuntar(&mut tx, org, &ruta, &ahora).await?;
        }
    }
    tx.commit().await?;
    // Los archivos, ya con la base al día. Lo que no se pueda queda apuntado para la próxima vez.
    let (_, quedan) = borrar_archivos(pool, carpeta, org).await?;
    if quedan > 0 {
        tracing::warn!(
            "{quedan} archivos no se pudieron borrar todavía; se reintenta al arrancar el servicio"
        );
    }
    Ok(hecho)
}

/// Lo que se borra en la base, sobre lo marcado.
async fn aplicar(c: &mut SqliteConnection, org: &str, que: Que<'_>, modo: Modo) -> Result<()> {
    let ahora = base::ahora();
    // 1. Los archivos de lo marcado, apuntados para borrarlos después del commit.
    for sql in [
        "INSERT OR IGNORE INTO archivos_por_borrar (organizacion_id, ruta, desde)
         SELECT ?1, ruta_eml, ?2 FROM correos WHERE id IN (SELECT id FROM temp.b_correos)",
        "INSERT OR IGNORE INTO archivos_por_borrar (organizacion_id, ruta, desde)
         SELECT ?1, ruta, ?2 FROM adjuntos WHERE correo_id IN (SELECT id FROM temp.b_correos)",
        "INSERT OR IGNORE INTO archivos_por_borrar (organizacion_id, ruta, desde)
         SELECT ?1, ruta, ?2 FROM wa_adjuntos WHERE huella IS NOT NULL AND mensaje_id IN (SELECT id FROM temp.b_mensajes)",
    ] {
        sqlx::query(sql).bind(org).bind(&ahora).execute(&mut *c).await?;
    }
    // 2. Correos: lo que cuelga de ellos y ellos. Las filas del buscador se encuentran por `busqueda_filas` (0017).
    for sql in [
        "DELETE FROM busqueda WHERE rowid IN (
             SELECT fila FROM busqueda_filas WHERE tipo = 'correo' AND objeto_id IN (SELECT id FROM temp.b_correos)
             UNION ALL
             SELECT fila FROM busqueda_filas WHERE tipo = 'wa' AND objeto_id IN (SELECT id FROM temp.b_mensajes))",
        "DELETE FROM busqueda_filas WHERE fila IN (
             SELECT fila FROM busqueda_filas WHERE tipo = 'correo' AND objeto_id IN (SELECT id FROM temp.b_correos)
             UNION ALL
             SELECT fila FROM busqueda_filas WHERE tipo = 'wa' AND objeto_id IN (SELECT id FROM temp.b_mensajes))",
        "DELETE FROM adjuntos WHERE correo_id IN (SELECT id FROM temp.b_correos)",
        "DELETE FROM correo_copias WHERE correo_id IN (SELECT id FROM temp.b_correos)",
        "DELETE FROM telefonos_en_firmas WHERE organizacion_id = ?1 AND correo_id IN (SELECT id FROM temp.b_correos)",
        "DELETE FROM preguntas WHERE objeto_tipo = 'correo' AND objeto_id IN (SELECT id FROM temp.b_correos)",
        "DELETE FROM propuestas WHERE objeto_tipo = 'correo' AND objeto_id IN (SELECT id FROM temp.b_correos)",
        "DELETE FROM etiquetados WHERE objeto_tipo = 'correo' AND objeto_id IN (SELECT id FROM temp.b_correos)",
        "DELETE FROM etiquetas_quitadas WHERE objeto_tipo = 'correo' AND objeto_id IN (SELECT id FROM temp.b_correos)",
        "DELETE FROM correos WHERE id IN (SELECT id FROM temp.b_correos)",
        // Mensajes de los chats marcados (lo que cuelga de un mensaje con borrado en cascada se va con él).
        "DELETE FROM wa_adjuntos WHERE mensaje_id IN (SELECT id FROM temp.b_mensajes)",
        "DELETE FROM wa_mensajes WHERE id IN (SELECT id FROM temp.b_mensajes)",
        // Plazos que arrancó un correo o un mensaje borrado (y que ya nadie usa).
        "DELETE FROM plazos WHERE organizacion_id = ?1
           AND ((origen_tipo = 'correo' AND origen_id IN (SELECT id FROM temp.b_correos))
             OR (origen_tipo = 'wa_mensaje' AND origen_id IN (SELECT id FROM temp.b_mensajes)))
           AND id NOT IN (SELECT plazo_id FROM correos WHERE plazo_id IS NOT NULL)",
    ] {
        sqlx::query(sql).bind(org).execute(&mut *c).await?;
    }

    let chats_enteros = modo == Modo::Borrar || matches!(que, Que::Chat(_));
    if chats_enteros {
        // 3. Los chats con todo lo suyo: lo de Claude, las reglas y el buzón del motor (si no, la revisión
        // siguiente los traería otra vez).
        for sql in [
            "DELETE FROM claude_mensajes WHERE conversacion_id IN (SELECT id FROM claude_conversaciones
                 WHERE organizacion_id = ?1 AND chat_id IN (SELECT id FROM temp.b_chats))",
            "DELETE FROM claude_conversaciones WHERE organizacion_id = ?1 AND chat_id IN (SELECT id FROM temp.b_chats)",
            "DELETE FROM claude_notas WHERE organizacion_id = ?1 AND chat_id IN (SELECT id FROM temp.b_chats)",
            "DELETE FROM propuestas WHERE objeto_tipo = 'wa_chat' AND objeto_id IN (SELECT id FROM temp.b_chats)",
            "DELETE FROM preguntas WHERE objeto_tipo = 'wa_chat' AND objeto_id IN (SELECT id FROM temp.b_chats)",
            "DELETE FROM etiquetados WHERE objeto_tipo = 'wa_chat' AND objeto_id IN (SELECT id FROM temp.b_chats)",
            "DELETE FROM etiquetas_quitadas WHERE objeto_tipo = 'wa_chat' AND objeto_id IN (SELECT id FROM temp.b_chats)",
            "DELETE FROM wa_propuestos WHERE organizacion_id = ?1 AND chat_id IN (SELECT id FROM temp.b_chats)",
            "DELETE FROM claude_alertas WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
            "DELETE FROM wa_reglas_claude WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
            "DELETE FROM wa_claude_respuestas WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
            "DELETE FROM wa_respuestas_auto WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
            "DELETE FROM wa_motor_mensajes WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
            "DELETE FROM wa_motor_chats WHERE organizacion_id = ?1 AND jid IN (SELECT jid FROM temp.b_jids)",
            "DELETE FROM wa_chat_numeros WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
            "DELETE FROM wa_chats WHERE id IN (SELECT id FROM temp.b_chats)",
        ] {
            sqlx::query(sql).bind(org).execute(&mut *c).await?;
        }
    } else {
        // Restablecer: los chats se quedan y se vuelven a leer enteros desde el buzón del motor.
        sqlx::query(
            "UPDATE wa_chats SET leido_hasta = NULL WHERE id IN (SELECT id FROM temp.b_chats)",
        )
        .execute(&mut *c)
        .await?;
    }

    // 4. La cuenta misma.
    match que {
        Que::CuentaCorreo(id) => {
            // Lo compartido se queda con otra de sus cuentas.
            sqlx::query(
                "UPDATE correos SET cuenta_id = (SELECT k.cuenta_id FROM correo_copias k
                                                 WHERE k.correo_id = correos.id AND k.cuenta_id <> ?1 LIMIT 1)
                 WHERE cuenta_id = ?1 AND EXISTS (SELECT 1 FROM correo_copias k
                                                  WHERE k.correo_id = correos.id AND k.cuenta_id <> ?1)",
            )
            .bind(id)
            .execute(&mut *c)
            .await?;
            for sql in [
                "DELETE FROM correo_copias WHERE cuenta_id = ?",
                "DELETE FROM cuentas_carpetas WHERE cuenta_id = ?",
            ] {
                sqlx::query(sql).bind(id).execute(&mut *c).await?;
            }
            if modo == Modo::Borrar {
                let clave: String =
                    sqlx::query_scalar("SELECT clave FROM cuentas_correo WHERE id = ?")
                        .bind(id)
                        .fetch_one(&mut *c)
                        .await?;
                for archivo in [
                    format!("claves/{clave}.bin"),
                    format!("claves/{clave}.bin.anterior"),
                ] {
                    apuntar(c, org, &archivo, &ahora).await?;
                }
                sqlx::query("DELETE FROM cuentas_correo WHERE id = ?")
                    .bind(id)
                    .execute(&mut *c)
                    .await?;
            } else {
                // Como recién agregada: la próxima revisión baja todo desde la primera fecha.
                sqlx::query(
                    "UPDATE cuentas_correo SET estado = 'activa', ultimo_error = NULL, errores_seguidos = 0,
                         ultima_sincronizacion = NULL WHERE id = ?",
                )
                .bind(id)
                .execute(&mut *c)
                .await?;
            }
        }
        Que::Numero(id) if modo == Modo::Borrar => {
            let numero: Option<String> =
                sqlx::query_scalar("SELECT numero FROM wa_cuentas WHERE id = ?")
                    .bind(id)
                    .fetch_one(&mut *c)
                    .await?;
            let otro_igual: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM wa_cuentas WHERE organizacion_id = ? AND id <> ? AND numero = ?",
            )
            .bind(org)
            .bind(id)
            .bind(&numero)
            .fetch_one(&mut *c)
            .await?;
            // Los grupos que quedan (con otro de sus números) dejan de ser de este.
            if otro_igual == 0 {
                sqlx::query("DELETE FROM wa_chat_numeros WHERE organizacion_id = ? AND numero = ?")
                    .bind(org)
                    .bind(&numero)
                    .execute(&mut *c)
                    .await?;
            }
            sqlx::query("UPDATE wa_motor_mensajes SET cuenta_id = NULL WHERE organizacion_id = ? AND cuenta_id = ?")
                .bind(org)
                .bind(id)
                .execute(&mut *c)
                .await?;
            let sesion = format!(
                "whatsapp/motor/{}.db",
                nucleo::carpeta::nombre_seguro(id, "numero")
            );
            for extra in ["", "-wal", "-shm"] {
                apuntar(c, org, &format!("{sesion}{extra}"), &ahora).await?;
            }
            sqlx::query("DELETE FROM wa_cuentas WHERE id = ?")
                .bind(id)
                .execute(&mut *c)
                .await?;
        }
        _ => {}
    }
    Ok(())
}

async fn apuntar(c: &mut SqliteConnection, org: &str, ruta: &str, ahora: &str) -> Result<()> {
    sqlx::query(
        "INSERT OR IGNORE INTO archivos_por_borrar (organizacion_id, ruta, desde) VALUES (?, ?, ?)",
    )
    .bind(org)
    .bind(ruta)
    .bind(ahora)
    .execute(c)
    .await?;
    Ok(())
}

/// ¿Alguna fila usa todavía ese archivo? (otro correo o mensaje con el mismo archivo, una cuenta agregada otra vez
/// con la misma clave, un número que sigue con esa sesión)
async fn en_uso(pool: &SqlitePool, org: &str, ruta: &str) -> Result<bool> {
    if let Some(nombre) = ruta.strip_prefix("claves/").and_then(|n| {
        n.strip_suffix(".bin")
            .or_else(|| n.strip_suffix(".bin.anterior"))
    }) {
        return Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM cuentas_correo WHERE organizacion_id = ? AND clave = ?)",
        )
        .bind(org)
        .bind(nombre)
        .fetch_one(pool)
        .await?);
    }
    if let Some(id) = ruta.strip_prefix("whatsapp/motor/").map(|n| {
        n.trim_end_matches("-wal")
            .trim_end_matches("-shm")
            .trim_end_matches(".db")
    }) {
        let ids: Vec<String> =
            sqlx::query_scalar("SELECT id FROM wa_cuentas WHERE organizacion_id = ?")
                .bind(org)
                .fetch_all(pool)
                .await?;
        return Ok(ids
            .iter()
            .any(|i| nucleo::carpeta::nombre_seguro(i, "numero") == id));
    }
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM correos WHERE ruta_eml = ?1)
             OR EXISTS (SELECT 1 FROM adjuntos WHERE ruta = ?1)
             OR EXISTS (SELECT 1 FROM wa_adjuntos WHERE ruta = ?1)",
    )
    .bind(ruta)
    .fetch_one(pool)
    .await?)
}

/// Solo rutas relativas dentro de la carpeta de datos (nada de «..» ni rutas completas).
fn segura(ruta: &str) -> bool {
    let p = Path::new(ruta);
    !ruta.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Los archivos dentro de `dir` (relativa a la carpeta de datos), con su ruta relativa y «/».
fn archivos_en(raiz: &Path, dir: &str) -> Vec<String> {
    let mut lista = Vec::new();
    let mut pendientes = vec![raiz.join(dir)];
    while let Some(d) = pendientes.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                pendientes.push(p);
            } else if let Ok(r) = p.strip_prefix(raiz) {
                lista.push(r.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    lista
}

/// Quita las carpetas que quedaron vacías (la de la cuenta, la del mes…) hasta las de arriba de todo (correo,
/// adjuntos, whatsapp\medios…), que se quedan.
fn quitar_vacias(raiz: &Path, archivo: &Path) {
    let fijas = [
        raiz.to_path_buf(),
        raiz.join("whatsapp"),
        raiz.join("whatsapp").join("medios"),
        raiz.join("whatsapp").join("motor"),
    ];
    let mut dir = archivo.parent();
    while let Some(d) = dir {
        if !d.starts_with(raiz) || fijas.iter().any(|f| f == d) || d.parent() == Some(raiz) {
            break;
        }
        if std::fs::remove_dir(d).is_err() {
            break;
        }
        dir = d.parent();
    }
}

async fn quitar(pool: &SqlitePool, org: &str, ruta: &str) -> Result<()> {
    sqlx::query("DELETE FROM archivos_por_borrar WHERE organizacion_id = ? AND ruta = ?")
        .bind(org)
        .bind(ruta)
        .execute(pool)
        .await?;
    Ok(())
}

/// Borra los archivos apuntados que ya nadie usa. Devuelve (borrados, los que no se pudieron y quedan para
/// después). Se llama después de cada borrado y al arrancar el servicio.
pub async fn borrar_archivos(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    org: &str,
) -> Result<(usize, usize)> {
    let lista: Vec<String> = sqlx::query_scalar(
        "SELECT ruta FROM archivos_por_borrar WHERE organizacion_id = ? ORDER BY ruta",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    let (mut borrados, mut quedan) = (0, 0);
    for ruta in lista {
        if !segura(&ruta) || en_uso(pool, org, &ruta).await? {
            quitar(pool, org, &ruta).await?;
            continue;
        }
        let completa = carpeta.raiz().join(&ruta);
        match std::fs::remove_file(&completa) {
            Ok(()) => {
                borrados += 1;
                quitar_vacias(carpeta.raiz(), &completa);
                quitar(pool, org, &ruta).await?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                quitar_vacias(carpeta.raiz(), &completa);
                quitar(pool, org, &ruta).await?;
            }
            Err(e) => {
                quedan += 1;
                sqlx::query(
                    "UPDATE archivos_por_borrar SET intentos = intentos + 1, error = ?
                     WHERE organizacion_id = ? AND ruta = ?",
                )
                .bind(e.to_string())
                .bind(org)
                .bind(&ruta)
                .execute(pool)
                .await?;
            }
        }
    }
    Ok((borrados, quedan))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_rutas_dentro_de_la_carpeta() {
        assert!(segura("correo/a@b.example/2026-12/x.eml"));
        assert!(!segura("../fuera.txt"));
        assert!(!segura("correo/../../fuera.txt"));
        assert!(!segura("C:/Windows/x"));
        assert!(!segura("/x"));
        assert!(!segura(""));
    }

    #[test]
    fn quita_las_carpetas_vacias_hasta_las_de_arriba() {
        let tmp = tempfile::tempdir().unwrap();
        let raiz = tmp.path();
        let archivo = raiz.join("correo/a@b.example/2026-12/x.eml");
        std::fs::create_dir_all(archivo.parent().unwrap()).unwrap();
        quitar_vacias(raiz, &archivo);
        assert!(!raiz.join("correo/a@b.example").exists());
        assert!(raiz.join("correo").is_dir(), "la de arriba se queda");
        let foto = raiz.join("whatsapp/medios/chat/2026-12/f.jpg");
        std::fs::create_dir_all(foto.parent().unwrap()).unwrap();
        std::fs::write(raiz.join("whatsapp/medios/chat/otra.jpg"), b"x").unwrap();
        quitar_vacias(raiz, &foto);
        assert!(!raiz.join("whatsapp/medios/chat/2026-12").exists());
        assert!(raiz.join("whatsapp/medios/chat").is_dir(), "no está vacía");
    }
}
