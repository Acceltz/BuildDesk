//! Paso 4.5i: restablecer o borrar una cuenta de correo o un número de WhatsApp, y borrar correos o chats sueltos,
//! con lo de Claude de cada uno (decisión 155).
//!
//! - **Restablecer** borra lo bajado que se puede volver a traer y deja la cuenta, su clave o su vinculación: el
//!   servicio lo vuelve a traer. En el correo, lo de la ventana de la primera descarga (`meses_primera_descarga`;
//!   con 0, todo); lo más viejo se queda, porque no volvería. En WhatsApp, solo los mensajes que están en el buzón
//!   del motor (lo único que la revisión vuelve a leer); lo que trajo el conector viejo o se importó de un «Exportar
//!   chat» (o también vino en uno) se queda con sus archivos. Los chats se quedan (con su marca, contrato, etiquetas
//!   y lo de Claude) y las ediciones de sus mensajes se vuelven a aplicar a los que vuelven.
//! - **Borrar** quita además la cuenta (su clave cifrada o la sesión del motor), lo de Claude de sus chats y
//!   correos (conversaciones, también las que guardó Claude Code en este PC, notas «Cómo le hablo», alertas,
//!   reglas, propuestas y los puntos del resumen del día que los citan), lo que WhatsApp avisó de sus mensajes
//!   (ediciones, borrados, reacciones) y los contactos que el Tablero juntó solo y ya nada usa. Lo juntado de un
//!   chat exportado (`wa_juntados`) y el texto de los audios se van con sus mensajes.
//! - Lo que también está en otra cuenta propia (un correo que llegó a dos cuentas suyas, un grupo con dos de sus
//!   números) no se borra: solo pierde la cuenta borrada.
//!
//! Todo lo de la base va en una sola transacción. Los archivos se apuntan en `archivos_por_borrar` dentro de esa
//! misma transacción y se borran después del commit; uno que no se puede borrar (abierto en otro programa) se
//! queda apuntado y se reintenta al arrancar el servicio. Un archivo solo se borra si ya ninguna fila lo usa (los
//! archivos repetidos se guardan una sola vez y los comparten varios correos o mensajes).
//!
//! Una cuenta o número entero se borra con el servicio detenido (la app lo detiene, borra y se reabre): así ni la
//! lectura del correo ni el motor de ese número escriben a medias, y el motor suelta su sesión; sus archivos se
//! borran enseguida. Lo suelto se borra con el servicio andando: la transacción espera su turno (`BEGIN
//! IMMEDIATE`), lo de ese chat en el buzón del motor se borra también (para que la revisión siguiente no lo vuelva
//! a traer) y un correo suelto deja su huella en `correos_borrados` (para que no vuelva a bajarse). Sus archivos
//! quedan apuntados y se borran al arrancar el servicio, antes de que empiece a leer: con el servicio andando, una
//! revisión puede haber escogido ese mismo archivo (una foto repetida) y estar por guardar la fila que lo usa.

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
    /// Con los meses de la primera descarga del correo (`[correo] meses_primera_descarga`; 0 = todo el historial):
    /// en una cuenta de correo solo se borra lo que la revisión vuelve a bajar.
    Restablecer(u32),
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
    "CREATE TEMP TABLE IF NOT EXISTS b_contactos (tipo TEXT NOT NULL, valor TEXT NOT NULL, nombre TEXT,
                                                  PRIMARY KEY (tipo, valor))",
    "CREATE TEMP TABLE IF NOT EXISTS b_personas (id TEXT PRIMARY KEY)",
    "DELETE FROM temp.b_correos",
    "DELETE FROM temp.b_chats",
    "DELETE FROM temp.b_jids",
    "DELETE FROM temp.b_mensajes",
    "DELETE FROM temp.b_contactos",
    "DELETE FROM temp.b_personas",
];

/// Margen de días al restablecer una cuenta de correo con la primera descarga limitada: la fecha del correo no
/// siempre es la que usa el servidor para «desde», así que lo del borde se queda (al volver a bajarlo, se ve que
/// ya estaba).
const MARGEN_DIAS: u64 = 2;

/// Desde qué fecha (AAAA-MM-DD) se borra al restablecer una cuenta de correo; `None`: todo.
fn desde_correo(meses: u32, hoy: chrono::NaiveDate) -> Option<String> {
    if meses == 0 {
        return None;
    }
    let desde = hoy
        .checked_sub_months(chrono::Months::new(meses))
        .unwrap_or(hoy)
        .checked_add_days(chrono::Days::new(MARGEN_DIAS))
        .unwrap_or(hoy);
    Some(desde.format("%Y-%m-%d").to_string())
}

async fn uno(c: &mut SqliteConnection, sql: &'static str, org: &str) -> Result<i64> {
    Ok(sqlx::query_scalar(sql).bind(org).fetch_one(c).await?)
}

/// Marca en las tablas temporales lo que se borra. Devuelve el nombre de la cuenta (vacío en lo suelto) y cuántos
/// compartidos se quedan.
async fn marcar(
    c: &mut SqliteConnection,
    org: &str,
    que: Que<'_>,
    modo: Modo,
) -> Result<(String, i64)> {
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
            // Los suyos: los que llegaron a ella (o se guardaron desde ella) y a ninguna otra cuenta propia. Al
            // restablecer con la primera descarga limitada, solo los de esa ventana (lo demás no volvería).
            let desde = match modo {
                Modo::Restablecer(meses) => desde_correo(meses, chrono::Local::now().date_naive()),
                Modo::Borrar => None,
            };
            sqlx::query(
                "INSERT INTO temp.b_correos (id)
                 SELECT x.id FROM (SELECT correo_id AS id FROM correo_copias WHERE cuenta_id = ?2
                                   UNION SELECT id FROM correos WHERE organizacion_id = ?1 AND cuenta_id = ?2) x
                 JOIN correos c ON c.id = x.id AND c.organizacion_id = ?1
                 WHERE NOT EXISTS (SELECT 1 FROM correo_copias k WHERE k.correo_id = x.id AND k.cuenta_id <> ?2)
                   AND (?3 IS NULL OR c.fecha >= ?3)",
            )
            .bind(org)
            .bind(id)
            .bind(desde)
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
    if let (Que::Numero(_), Modo::Restablecer(_)) = (que, modo) {
        // Restablecer un número: solo lo que el buzón del motor puede devolver (la revisión vuelve a leer de ahí).
        // Lo que trajo el conector viejo no está en el buzón: se queda. Lo importado de un «Exportar chat» (o que
        // también vino en uno) nunca se toca, aunque el motor lo haya traído después: al volver del buzón perdería
        // lo que sabía la exportación (que se editó, que también venía ahí).
        sqlx::query(
            "INSERT INTO temp.b_mensajes (id) SELECT m.id FROM temp.b_chats b
             JOIN wa_chats w ON w.id = b.id JOIN wa_mensajes m ON m.chat_id = b.id
             WHERE m.origen = 'motor'
               AND NOT EXISTS (SELECT 1 FROM wa_juntados j WHERE j.mensaje_id = m.id AND j.origen <> 'motor')
               AND EXISTS (SELECT 1 FROM wa_motor_mensajes x WHERE x.organizacion_id = w.organizacion_id
                             AND x.chat_jid = w.canal_id AND x.id = m.canal_id)",
        )
        .execute(&mut *c)
        .await?;
    } else {
        sqlx::query(
            "INSERT INTO temp.b_mensajes (id) SELECT m.id FROM temp.b_chats b JOIN wa_mensajes m ON m.chat_id = b.id",
        )
        .execute(&mut *c)
        .await?;
    }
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
        claude += resumenes_que_citan(c, org)
            .await?
            .iter()
            .map(|r| r.quitados)
            .sum::<i64>();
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
    let (nombre, compartidos) = marcar(&mut c, org, que, modo).await?;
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
    let entera = matches!(que, Que::CuentaCorreo(_) | Que::Numero(_));
    if !entera && modo != Modo::Borrar {
        bail!("lo suelto solo se puede borrar");
    }
    if entera {
        let previo = cuanto(pool, org, que, modo).await?;
        let escrito = confirmacion.unwrap_or_default().trim().to_lowercase();
        if escrito != previo.nombre.trim().to_lowercase() {
            bail!(
                "para confirmar escriba exactamente «{}»; no se borró nada",
                previo.nombre
            );
        }
    }
    nucleo::respaldo::antes_de_borrar(pool, carpeta, entera)
        .await
        .map_err(|e| anyhow::anyhow!("{e}; no se borró nada"))?;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let (nombre, compartidos) = marcar(&mut tx, org, que, modo).await?;
    let hecho = contar(&mut tx, org, modo, nombre, compartidos).await?;
    // Las conversaciones del panel de Claude que Claude Code guardó en este PC (fuera de la carpeta de datos), de los
    // chats que se borran enteros.
    let sesiones: Vec<String> = if modo == Modo::Borrar {
        sqlx::query_scalar(
            "SELECT sesion FROM claude_conversaciones WHERE organizacion_id = ?
               AND chat_id IN (SELECT id FROM temp.b_chats) AND sesion IS NOT NULL",
        )
        .bind(org)
        .fetch_all(&mut *tx)
        .await?
    } else {
        Vec::new()
    };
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
        (Que::CuentaCorreo(_), Modo::Restablecer(_)) => {
            ("cuenta_correo_restablecida", hecho.nombre.as_str())
        }
        (Que::Numero(_), Modo::Borrar) => ("numero_whatsapp_borrado", hecho.nombre.as_str()),
        (Que::Numero(_), Modo::Restablecer(_)) => {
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
    if !sesiones.is_empty()
        && let Some(dir) = dir_de_claude_code()
    {
        let n = quitar_sesiones(&dir, &sesiones);
        tracing::info!("Se borraron {n} conversaciones guardadas por Claude Code");
    }
    // Los archivos, ya con la base al día. Lo que no se pueda queda apuntado para la próxima vez. Lo suelto, al
    // arrancar el servicio (con el servicio andando, una revisión puede estar por guardar una fila que use uno de
    // estos archivos: una foto repetida en otro chat).
    if entera {
        let (_, quedan) = borrar_archivos(pool, carpeta, org).await?;
        if quedan > 0 {
            tracing::warn!(
                "{quedan} archivos no se pudieron borrar todavía; se reintenta al arrancar el servicio"
            );
        }
    }
    Ok(hecho)
}

/// Dónde guarda Claude Code sus conversaciones en este PC: `CLAUDE_CONFIG_DIR` o `~\.claude`.
pub(crate) fn dir_de_claude_code() -> Option<std::path::PathBuf> {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(|casa| Path::new(&casa).join(".claude"))
        })
}

/// Borra lo que Claude Code guardó de esas sesiones (`projects\<carpeta>\<sesión>.jsonl` y la carpeta
/// `<sesión>\`, si la hay), en cualquier carpeta de `projects`: el nombre de esa carpeta es cosa de Claude Code y
/// puede cambiar; las sesiones son UUID únicos. Lo que no está no es error. Devuelve cuántas sesiones encontró.
pub fn quitar_sesiones(dir_claude: &Path, sesiones: &[String]) -> usize {
    let validas: Vec<&String> = sesiones
        .iter()
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        .collect();
    let mut halladas = 0;
    for proyecto in std::fs::read_dir(dir_claude.join("projects"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let p = proyecto.path();
        if !p.is_dir() {
            continue;
        }
        for s in &validas {
            let jsonl = p.join(format!("{s}.jsonl"));
            if jsonl.is_file() && std::fs::remove_file(&jsonl).is_ok() {
                halladas += 1;
            }
            let dir = p.join(s.as_str());
            if dir.is_dir() {
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
    }
    halladas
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
    if modo == Modo::Borrar {
        contactos_marcar(c, org).await?;
    }
    // Un correo suelto deja su huella para no volver a bajarse si la cuenta se lee otra vez desde el principio.
    if let Que::Correos(_) = que {
        let ids: Vec<String> = sqlx::query_scalar(
            "SELECT message_id FROM correos WHERE id IN (SELECT id FROM temp.b_correos)",
        )
        .fetch_all(&mut *c)
        .await?;
        for id in ids {
            sqlx::query(
                "INSERT OR IGNORE INTO correos_borrados (organizacion_id, huella) VALUES (?, ?)",
            )
            .bind(org)
            .bind(correo::guardar::huella_de_borrado(&id))
            .execute(&mut *c)
            .await?;
        }
    }
    // 2. Correos: lo que cuelga de ellos y ellos. Las filas del buscador se encuentran por `busqueda_filas` (0020).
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
            "DELETE FROM wa_reglas_stickers WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
            "DELETE FROM wa_claude_respuestas WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
            "DELETE FROM wa_respuestas_auto WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
            "DELETE FROM wa_motor_mensajes WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
            "DELETE FROM wa_motor_chats WHERE organizacion_id = ?1 AND jid IN (SELECT jid FROM temp.b_jids)",
            "DELETE FROM wa_chat_numeros WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
            "DELETE FROM wa_chats WHERE id IN (SELECT id FROM temp.b_chats)",
        ] {
            sqlx::query(sql).bind(org).execute(&mut *c).await?;
        }
        // Lo que WhatsApp avisó de sus mensajes (ediciones, borrados para todos, reacciones).
        for jid in jids(c).await? {
            whatsapp::ediciones::borrar_de_chat(c, org, &jid).await?;
        }
    } else {
        // Restablecer: los chats se quedan y se vuelven a leer enteros desde el buzón del motor (lo que se quedó
        // porque no está en el buzón, la revisión lo salta: ya está guardado).
        sqlx::query(
            "UPDATE wa_chats SET leido_hasta = NULL WHERE id IN (SELECT id FROM temp.b_chats)",
        )
        .execute(&mut *c)
        .await?;
        // Los mensajes vuelven con el texto con que llegaron: sus ediciones y borrados se aplican otra vez.
        for jid in jids(c).await? {
            whatsapp::ediciones::rehacer_de_chat(c, org, &jid).await?;
        }
    }
    if modo == Modo::Borrar {
        // Los puntos del resumen del día que citan un correo o un chat borrado: su texto habla de lo borrado. El
        // resto del resumen se queda.
        for r in resumenes_que_citan(c, org).await? {
            sqlx::query("UPDATE claude_resumenes SET puntos = ? WHERE id = ?")
                .bind(&r.puntos)
                .bind(&r.id)
                .execute(&mut *c)
                .await?;
        }
    }

    // 4. La cuenta misma.
    match que {
        Que::CuentaCorreo(id) => {
            // Los cursores: la próxima revisión baja todo desde la primera fecha (lo que se quedó, lo salta).
            sqlx::query("DELETE FROM cuentas_carpetas WHERE cuenta_id = ?")
                .bind(id)
                .execute(&mut *c)
                .await?;
            if modo == Modo::Borrar {
                // Lo compartido se queda con otra de sus cuentas. (Al restablecer, lo compartido y lo más viejo
                // que la primera descarga se quedan con sus copias: la cuenta sigue y así se ven como ya bajados.)
                sqlx::query(
                    "UPDATE correos SET cuenta_id = (SELECT k.cuenta_id FROM correo_copias k
                                                     WHERE k.correo_id = correos.id AND k.cuenta_id <> ?1 LIMIT 1)
                     WHERE cuenta_id = ?1 AND EXISTS (SELECT 1 FROM correo_copias k
                                                      WHERE k.correo_id = correos.id AND k.cuenta_id <> ?1)",
                )
                .bind(id)
                .execute(&mut *c)
                .await?;
                sqlx::query("DELETE FROM correo_copias WHERE cuenta_id = ?")
                    .bind(id)
                    .execute(&mut *c)
                    .await?;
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
    if modo == Modo::Borrar {
        contactos_quitar(c, org).await?;
    }
    Ok(())
}

async fn jids(c: &mut SqliteConnection) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar("SELECT jid FROM temp.b_jids")
        .fetch_all(&mut *c)
        .await?)
}

/// Un resumen del día con puntos que citan lo marcado: cómo quedan sus puntos sin ellos.
struct ResumenSinLoBorrado {
    id: String,
    puntos: String,
    quitados: i64,
}

/// Los resúmenes del día (`claude_resumenes`) con algún punto que cita un correo o un chat marcado.
async fn resumenes_que_citan(
    c: &mut SqliteConnection,
    org: &str,
) -> Result<Vec<ResumenSinLoBorrado>> {
    let correos: std::collections::HashSet<String> =
        sqlx::query_scalar("SELECT id FROM temp.b_correos")
            .fetch_all(&mut *c)
            .await?
            .into_iter()
            .collect();
    let chats: std::collections::HashSet<String> =
        sqlx::query_scalar("SELECT id FROM temp.b_chats")
            .fetch_all(&mut *c)
            .await?
            .into_iter()
            .collect();
    if correos.is_empty() && chats.is_empty() {
        return Ok(Vec::new());
    }
    let filas: Vec<(String, String)> = sqlx::query_as(
        "SELECT id, puntos FROM claude_resumenes WHERE organizacion_id = ? AND puntos IS NOT NULL",
    )
    .bind(org)
    .fetch_all(&mut *c)
    .await?;
    let cita = |p: &serde_json::Value, campo: &str, ids: &std::collections::HashSet<String>| {
        p[campo].as_array().is_some_and(|l| {
            l.iter()
                .any(|x| x.as_str().is_some_and(|x| ids.contains(x)))
        })
    };
    let mut lista = Vec::new();
    for (id, puntos) in filas {
        let Ok(serde_json::Value::Array(todos)) = serde_json::from_str(&puntos) else {
            continue;
        };
        let antes = todos.len();
        let quedan: Vec<serde_json::Value> = todos
            .into_iter()
            .filter(|p| !cita(p, "correos", &correos) && !cita(p, "chats", &chats))
            .collect();
        if quedan.len() < antes {
            lista.push(ResumenSinLoBorrado {
                id,
                quitados: (antes - quedan.len()) as i64,
                puntos: serde_json::to_string(&quedan)?,
            });
        }
    }
    Ok(lista)
}

/// Antes de borrar: los contactos que el Tablero juntó solo (`origen = 'auto'`) y que salen de lo que se borra (el
/// remitente de un correo, el número de un chat o de quien escribe en un grupo), con el nombre que daban (el que el
/// Tablero le puso a la ficha al juntarla).
async fn contactos_marcar(c: &mut SqliteConnection, org: &str) -> Result<()> {
    sqlx::query(
        "INSERT OR IGNORE INTO temp.b_contactos (tipo, valor, nombre)
         SELECT 'correo', p.valor,
                (SELECT MAX(remitente_nombre) FROM correos x WHERE x.organizacion_id = ?1 AND LOWER(x.remitente) = p.valor)
         FROM persona_contactos p
         WHERE p.organizacion_id = ?1 AND p.tipo = 'correo' AND p.origen = 'auto'
           AND p.valor IN (SELECT LOWER(remitente) FROM correos WHERE id IN (SELECT id FROM temp.b_correos))",
    )
    .bind(org)
    .execute(&mut *c)
    .await?;
    let auto: Vec<String> = sqlx::query_scalar(
        "SELECT valor FROM persona_contactos WHERE organizacion_id = ? AND tipo = 'wa' AND origen = 'auto'",
    )
    .bind(org)
    .fetch_all(&mut *c)
    .await?;
    if auto.is_empty() {
        return Ok(());
    }
    let de_lo_marcado: Vec<String> = sqlx::query_scalar(
        "SELECT remitente FROM wa_mensajes WHERE id IN (SELECT id FROM temp.b_mensajes)
           AND mio = 0 AND remitente IS NOT NULL
         UNION SELECT canal_id FROM wa_chats WHERE id IN (SELECT id FROM temp.b_chats) AND es_grupo = 0",
    )
    .fetch_all(&mut *c)
    .await?;
    let numeros = solo_numeros(&de_lo_marcado);
    for valor in auto.into_iter().filter(|v| numeros.contains(v)) {
        sqlx::query(
            "INSERT OR IGNORE INTO temp.b_contactos (tipo, valor, nombre)
             VALUES ('wa', ?2, (SELECT MAX(remitente_nombre) FROM wa_mensajes
                                WHERE organizacion_id = ?1 AND mio = 0 AND remitente = ?2))",
        )
        .bind(org)
        .bind(valor)
        .execute(&mut *c)
        .await?;
    }
    Ok(())
}

/// Los números (solo dígitos, como se guardan en `persona_contactos`) de unos remitentes o chats.
fn solo_numeros(lista: &[String]) -> std::collections::HashSet<String> {
    lista
        .iter()
        .filter_map(|x| nucleo::personas::normalizar("wa", x).ok())
        .collect()
}

/// Después de borrar: quita los contactos marcados que ya nada usa y las fichas que quedaron vacías (fuera del
/// equipo, sin nota y sin contactos), como al quitar un contacto a mano. Una ficha juntada sola que se queda por
/// otro contacto (su WhatsApp) y que tenía el nombre sacado de lo borrado toma el nombre de lo que le queda.
async fn contactos_quitar(c: &mut SqliteConnection, org: &str) -> Result<()> {
    let marcados: Vec<(String, String, Option<String>)> =
        sqlx::query_as("SELECT tipo, valor, nombre FROM temp.b_contactos")
            .fetch_all(&mut *c)
            .await?;
    if marcados.is_empty() {
        return Ok(());
    }
    // Los números que todavía usa algo que se queda (solo si hay alguno de WhatsApp por mirar).
    let en_uso_wa = if marcados.iter().any(|(t, _, _)| t == "wa") {
        let quedan: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT remitente FROM wa_mensajes WHERE organizacion_id = ?1 AND mio = 0
               AND remitente IS NOT NULL
             UNION SELECT canal_id FROM wa_chats WHERE organizacion_id = ?1 AND es_grupo = 0",
        )
        .bind(org)
        .fetch_all(&mut *c)
        .await?;
        solo_numeros(&quedan)
    } else {
        Default::default()
    };
    // (ficha, los nombres que le pudo haber puesto el Tablero por el contacto quitado)
    let mut renombrar: Vec<(String, Vec<String>)> = Vec::new();
    for (tipo, valor, nombre) in marcados {
        let sigue = if tipo == "correo" {
            sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM correos WHERE organizacion_id = ? AND LOWER(remitente) = ?)",
            )
            .bind(org)
            .bind(&valor)
            .fetch_one(&mut *c)
            .await?
        } else {
            en_uso_wa.contains(&valor)
        };
        if sigue {
            continue;
        }
        let Some(persona): Option<String> = sqlx::query_scalar(
            "SELECT persona_id FROM persona_contactos
             WHERE organizacion_id = ? AND tipo = ? AND valor = ? AND origen = 'auto'",
        )
        .bind(org)
        .bind(&tipo)
        .bind(&valor)
        .fetch_optional(&mut *c)
        .await?
        else {
            continue;
        };
        sqlx::query("INSERT OR IGNORE INTO temp.b_personas (id) VALUES (?)")
            .bind(&persona)
            .execute(&mut *c)
            .await?;
        let mut nombres = vec![valor.clone(), format!("+{valor}")];
        nombres.extend(
            nombre
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty()),
        );
        renombrar.push((persona, nombres));
        sqlx::query(
            "DELETE FROM persona_contactos WHERE organizacion_id = ? AND tipo = ? AND valor = ? AND origen = 'auto'",
        )
        .bind(org)
        .bind(&tipo)
        .bind(&valor)
        .execute(&mut *c)
        .await?;
    }
    sqlx::query(
        "DELETE FROM personas WHERE organizacion_id = ? AND id IN (SELECT id FROM temp.b_personas)
           AND equipo = 0 AND nota IS NULL
           AND NOT EXISTS (SELECT 1 FROM persona_contactos WHERE persona_id = personas.id)",
    )
    .bind(org)
    .execute(&mut *c)
    .await?;
    // El nombre de lo que le queda: el de su WhatsApp, el de sus correos, o el contacto mismo. Solo si todos sus
    // contactos son juntados solos y el nombre es el que salía de lo borrado (uno puesto a mano se respeta).
    for (persona, nombres) in renombrar {
        for viejo in nombres {
            sqlx::query(
                "UPDATE personas SET nombre = COALESCE(
                     (SELECT NULLIF(TRIM(MAX(m.remitente_nombre)), '') FROM persona_contactos k
                      JOIN wa_mensajes m ON m.organizacion_id = k.organizacion_id AND m.mio = 0 AND m.remitente = k.valor
                      WHERE k.persona_id = personas.id AND k.tipo = 'wa'),
                     (SELECT NULLIF(TRIM(MAX(x.remitente_nombre)), '') FROM persona_contactos k
                      JOIN correos x ON x.organizacion_id = k.organizacion_id AND LOWER(x.remitente) = k.valor
                      WHERE k.persona_id = personas.id AND k.tipo = 'correo'),
                     (SELECT CASE k.tipo WHEN 'wa' THEN '+' || k.valor ELSE k.valor END FROM persona_contactos k
                      WHERE k.persona_id = personas.id ORDER BY k.tipo DESC LIMIT 1),
                     nombre)
                 WHERE organizacion_id = ?1 AND id = ?2 AND nombre = ?3
                   AND NOT EXISTS (SELECT 1 FROM persona_contactos k WHERE k.persona_id = personas.id
                                     AND k.origen <> 'auto')",
            )
            .bind(org)
            .bind(&persona)
            .bind(&viejo)
            .execute(&mut *c)
            .await?;
        }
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
    fn las_conversaciones_de_claude_code_se_borran_en_cualquier_proyecto() {
        let tmp = tempfile::tempdir().unwrap();
        let claude = tmp.path().join(".claude");
        let uno = claude.join("projects").join("C--datos-claude");
        let otro = claude.join("projects").join("otro-nombre");
        std::fs::create_dir_all(&uno).unwrap();
        std::fs::create_dir_all(otro.join("1111-aaaa").join("subagentes")).unwrap();
        for f in [
            uno.join("1111-aaaa.jsonl"),
            otro.join("2222-bbbb.jsonl"),
            otro.join("3333-cccc.jsonl"),
        ] {
            std::fs::write(f, b"{}").unwrap();
        }
        let sesiones = [
            "1111-aaaa".to_string(),
            "2222-bbbb".into(),
            "../x".into(),
            "9999".into(),
        ];
        assert_eq!(quitar_sesiones(&claude, &sesiones), 2);
        assert!(!uno.join("1111-aaaa.jsonl").exists());
        assert!(!otro.join("1111-aaaa").exists());
        assert!(!otro.join("2222-bbbb.jsonl").exists());
        assert!(
            otro.join("3333-cccc.jsonl").exists(),
            "la de otro chat se queda"
        );
        // Sin carpeta de Claude Code, nada.
        assert_eq!(quitar_sesiones(&tmp.path().join("no-hay"), &sesiones), 0);
    }

    #[test]
    fn restablecer_con_la_primera_descarga_limitada_borra_desde_esa_fecha() {
        let hoy = chrono::NaiveDate::from_ymd_opt(2026, 12, 16).unwrap();
        assert_eq!(desde_correo(0, hoy), None);
        assert_eq!(desde_correo(3, hoy).as_deref(), Some("2026-09-18"));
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
