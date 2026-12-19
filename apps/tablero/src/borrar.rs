//! Paso 4.5i y versión 3.1: borrar una cuenta de correo o un número de WhatsApp (o todo WhatsApp), y correos o
//! chats sueltos, con todo lo suyo (decisión 155 y las de la versión 3.1).
//!
//! - **Borrar** quita la cuenta (su clave cifrada o la sesión del motor) con sus correos o chats, mensajes,
//!   archivos (también los que quedaron en sus carpetas sin fila en la base), buzón del motor, buscador, etiquetas,
//!   lo de Claude (conversaciones, también las que guardó Claude Code en este PC, notas «Cómo le hablo», alertas,
//!   reglas, stickers de las reglas, propuestas y los puntos del resumen del día que los citan), lo que WhatsApp avisó
//!   de sus mensajes (ediciones, borrados, reacciones), los pedidos de historial, los contactos que el Tablero juntó
//!   solo y ya nada usa, las reglas de contrato aprendidas de remitentes que ya no escriben a ninguna cuenta, y el
//!   enlace de las filas de listas con lo borrado.
//! - Lo que también está en otra cuenta propia (un correo que llegó a dos cuentas suyas, un grupo con dos de sus
//!   números) no se borra: solo pierde la cuenta borrada.
//! - Los chats que no son de ningún número (los del conector viejo que nunca se asignaron): con el último número se
//!   borran siempre (se borra todo WhatsApp); con varios, solo si el usuario lo marca (`sin_numero`).
//!
//! Todo lo de la base va en una sola transacción. Los archivos se apuntan en `archivos_por_borrar` dentro de esa
//! misma transacción y se borran después del commit; uno que no se puede borrar (abierto en otro programa) se
//! queda apuntado y se reintenta al arrancar el servicio. Un archivo solo se borra si ya ninguna fila que se queda
//! lo usa (los archivos repetidos se guardan una sola vez y los comparten varios correos o mensajes).
//!
//! Una cuenta o número entero se borra con el servicio andando, pero con lo suyo parado: el servicio corta la lectura
//! de esa cuenta o el motor de ese número (y la revisión de WhatsApp) antes de llamar aquí (`servicio::cuentas`), y
//! sus archivos se borran enseguida. Lo suelto se borra con todo andando: la transacción espera su turno (`BEGIN
//! IMMEDIATE`), lo de ese chat en el buzón del motor se borra también (para que la revisión siguiente no lo vuelva a
//! traer) y un correo suelto deja su huella en `correos_borrados` (para que no vuelva a bajarse). Sus archivos
//! quedan apuntados y se borran al arrancar el servicio, antes de que empiece a leer: con el servicio andando, una
//! revisión puede haber escogido ese mismo archivo (una foto repetida) y estar por guardar la fila que lo usa.

use std::path::Path;

use anyhow::{Result, bail};
use nucleo::base::{self, SqlitePool};
use nucleo::carpeta::Carpeta;
use serde::Serialize;
use sqlx::SqliteConnection;

/// Qué se borra.
#[derive(Debug, Clone, Copy)]
pub enum Que<'a> {
    /// Una cuenta de correo (`cuentas_correo.id`).
    CuentaCorreo(&'a str),
    /// Un número de WhatsApp (`wa_cuentas.id`). `sin_numero`: también los chats que no son de ningún número (con
    /// varios números; si es el último, se borra todo WhatsApp igual).
    Numero { id: &'a str, sin_numero: bool },
    /// Todos los números y todo lo de WhatsApp (`builddesk-consola whatsapp borrar-todo`).
    TodoWhatsapp,
    /// Correos sueltos (`correos.id`).
    Correos(&'a [String]),
    /// Un chat suelto (`wa_chats.id`).
    Chat(&'a str),
}

/// Una cuenta o un número, sin préstamos: para pedírselo al servicio. (Todo WhatsApp lo borra solo la consola, sin
/// servicio: `Que::TodoWhatsapp`; 0.4.3.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entera {
    CuentaCorreo(String),
    Numero { id: String, sin_numero: bool },
}

impl Entera {
    pub fn que(&self) -> Que<'_> {
        match self {
            Entera::CuentaCorreo(id) => Que::CuentaCorreo(id),
            Entera::Numero { id, sin_numero } => Que::Numero {
                id,
                sin_numero: *sin_numero,
            },
        }
    }

    /// ¿Toca WhatsApp? (el servicio para la revisión y los motores que hagan falta)
    pub fn es_whatsapp(&self) -> bool {
        !matches!(self, Entera::CuentaCorreo(_))
    }
}

/// Lo que se escribe para confirmar «borrar todo WhatsApp».
pub const CONFIRMAR_TODO: &str = "BORRAR";

/// Lo que se va a borrar (o se borró), para decirlo antes de confirmar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Cuanto {
    /// Cómo se llama la cuenta o el número (lo que hay que escribir para confirmar); vacío en lo suelto.
    pub nombre: String,
    pub correos: i64,
    pub chats: i64,
    pub mensajes: i64,
    /// Correos originales, adjuntos, fotos, audios y documentos que se borran del disco.
    pub archivos: i64,
    /// Lo que ocupan esos archivos.
    pub bytes: i64,
    /// Conversaciones con Claude, notas «Cómo le hablo», alertas, reglas, propuestas, puntos del resumen del día y
    /// resúmenes de archivos (versión 3.8).
    pub claude: i64,
    /// Reglas de contrato aprendidas de remitentes que solo escribían a esta cuenta.
    pub reglas: i64,
    /// Correos o chats que también son de otra cuenta propia: se quedan.
    pub compartidos: i64,
    /// Chats que no son de ningún número. Con varios números: cuántos hay (se borran solo si se pide); con el último:
    /// cuántos de los `chats` son de esos.
    pub sin_numero: i64,
    /// Es el último número (o todo WhatsApp): se borra todo lo de WhatsApp.
    pub ultimo: bool,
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
    "CREATE TEMP TABLE IF NOT EXISTS b_otros (numero TEXT PRIMARY KEY)",
    "CREATE TEMP TABLE IF NOT EXISTS b_archivos (ruta TEXT PRIMARY KEY)",
    "CREATE TEMP TABLE IF NOT EXISTS b_remitentes (valor TEXT PRIMARY KEY)",
    "DELETE FROM temp.b_correos",
    "DELETE FROM temp.b_chats",
    "DELETE FROM temp.b_jids",
    "DELETE FROM temp.b_mensajes",
    "DELETE FROM temp.b_contactos",
    "DELETE FROM temp.b_personas",
    "DELETE FROM temp.b_otros",
    "DELETE FROM temp.b_archivos",
    "DELETE FROM temp.b_remitentes",
];

async fn uno(c: &mut SqliteConnection, sql: &'static str, org: &str) -> Result<i64> {
    Ok(sqlx::query_scalar(sql).bind(org).fetch_one(c).await?)
}

/// Lo marcado, además de lo que queda en las tablas temporales.
struct Marcado {
    nombre: String,
    compartidos: i64,
    sin_numero: i64,
    ultimo: bool,
}

/// Todos los chats de WhatsApp, también los que solo están en el buzón del motor o en las tablas de los números.
async fn marcar_todo_whatsapp(c: &mut SqliteConnection, org: &str) -> Result<()> {
    sqlx::query(
        "INSERT OR IGNORE INTO temp.b_jids (jid)
         SELECT canal_id FROM wa_chats WHERE organizacion_id = ?1
         UNION SELECT jid FROM wa_motor_chats WHERE organizacion_id = ?1
         UNION SELECT DISTINCT chat_jid FROM wa_motor_mensajes WHERE organizacion_id = ?1
         UNION SELECT chat_jid FROM wa_chat_numeros WHERE organizacion_id = ?1",
    )
    .bind(org)
    .execute(&mut *c)
    .await?;
    Ok(())
}

/// Marca en las tablas temporales lo que se borra (también los archivos, con las carpetas que hay que recorrer).
async fn marcar(c: &mut SqliteConnection, raiz: &Path, org: &str, que: Que<'_>) -> Result<Marcado> {
    for sql in TEMPORALES {
        sqlx::query(*sql).execute(&mut *c).await?;
    }
    let mut m = Marcado {
        nombre: String::new(),
        compartidos: 0,
        sin_numero: 0,
        ultimo: false,
    };
    // Carpetas que se recorren buscando archivos sin fila en la base (uno escrito justo antes de que se cortara una
    // lectura) y archivos sueltos de la cuenta (clave, sesión), relativas a la carpeta de datos.
    let mut carpetas: Vec<String> = Vec::new();
    let mut sueltos: Vec<String> = Vec::new();
    match que {
        Que::CuentaCorreo(id) => {
            let Some((direccion, clave)): Option<(String, String)> = sqlx::query_as(
                "SELECT direccion, clave FROM cuentas_correo WHERE organizacion_id = ? AND id = ?",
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
            m.compartidos = sqlx::query_scalar(
                "SELECT COUNT(DISTINCT k.correo_id) FROM correo_copias k WHERE k.cuenta_id = ?
                 AND EXISTS (SELECT 1 FROM correo_copias o WHERE o.correo_id = k.correo_id AND o.cuenta_id <> k.cuenta_id)",
            )
            .bind(id)
            .fetch_one(&mut *c)
            .await?;
            // Los remitentes que ya no le escribirían a ninguna cuenta: sus reglas aprendidas se van.
            sqlx::query(
                "INSERT OR IGNORE INTO temp.b_remitentes (valor)
                 SELECT DISTINCT LOWER(remitente) FROM correos
                 WHERE id IN (SELECT id FROM temp.b_correos) AND remitente IS NOT NULL",
            )
            .execute(&mut *c)
            .await?;
            sqlx::query(
                "DELETE FROM temp.b_remitentes WHERE EXISTS (
                     SELECT 1 FROM correos x WHERE x.organizacion_id = ?1 AND LOWER(x.remitente) = b_remitentes.valor
                       AND x.id NOT IN (SELECT id FROM temp.b_correos))",
            )
            .bind(org)
            .execute(&mut *c)
            .await?;
            let dir = correo::guardar::carpeta_de_cuenta(&direccion);
            carpetas.extend([format!("correo/{dir}"), format!("adjuntos/{dir}")]);
            sueltos.extend([
                format!("claves/{clave}.bin"),
                format!("claves/{clave}.bin.anterior"),
            ]);
            // Para confirmar se escribe la dirección.
            m.nombre = direccion;
        }
        Que::Numero { id, sin_numero } => {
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
            let otros: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM wa_cuentas WHERE organizacion_id = ? AND id <> ?",
            )
            .bind(org)
            .bind(id)
            .fetch_one(&mut *c)
            .await?;
            let sesion = format!(
                "whatsapp/motor/{}.db",
                nucleo::carpeta::nombre_seguro(id, "numero")
            );
            sueltos.extend(["", "-wal", "-shm"].map(|x| format!("{sesion}{x}")));
            // Versión 3.3: sus fotos de perfil (se vuelven a bajar si se agrega otra vez).
            carpetas.push(format!(
                "whatsapp/fotos/{}",
                nucleo::carpeta::nombre_seguro(id, "numero")
            ));
            if otros == 0 {
                // El último número: todo WhatsApp, también lo que no es de ningún número.
                m.ultimo = true;
                marcar_todo_whatsapp(c, org).await?;
                carpetas.push("whatsapp/medios".into());
            } else {
                // Los teléfonos de los otros números (uno todavía sin vincular no tiene).
                sqlx::query(
                    "INSERT OR IGNORE INTO temp.b_otros (numero) SELECT numero FROM wa_cuentas
                     WHERE organizacion_id = ? AND id <> ? AND numero IS NOT NULL",
                )
                .bind(org)
                .bind(id)
                .execute(&mut *c)
                .await?;
                // Los suyos: los de su teléfono que no son también de otro de sus números. Si el mismo teléfono está
                // agregado dos veces, sus chats siguen siendo del otro.
                if let Some(tel) = numero.as_deref() {
                    sqlx::query(
                        "INSERT OR IGNORE INTO temp.b_jids (jid) SELECT n.chat_jid FROM wa_chat_numeros n
                         WHERE n.organizacion_id = ?1 AND n.numero = ?2
                           AND ?2 NOT IN (SELECT numero FROM temp.b_otros)
                           AND NOT EXISTS (SELECT 1 FROM wa_chat_numeros o WHERE o.organizacion_id = n.organizacion_id
                                             AND o.chat_jid = n.chat_jid AND o.numero IN (SELECT numero FROM temp.b_otros))",
                    )
                    .bind(org)
                    .bind(tel)
                    .execute(&mut *c)
                    .await?;
                    m.compartidos = sqlx::query_scalar(
                        "SELECT COUNT(*) FROM wa_chat_numeros WHERE organizacion_id = ? AND numero = ?
                         AND chat_jid NOT IN (SELECT jid FROM temp.b_jids)",
                    )
                    .bind(org)
                    .bind(tel)
                    .fetch_one(&mut *c)
                    .await?;
                }
                // Lo que solo está en su buzón (todavía no pasó a los chats).
                sqlx::query(
                    "INSERT OR IGNORE INTO temp.b_jids (jid) SELECT DISTINCT m.chat_jid FROM wa_motor_mensajes m
                     WHERE m.organizacion_id = ?1 AND m.cuenta_id = ?2
                       AND NOT EXISTS (SELECT 1 FROM wa_chats w WHERE w.organizacion_id = ?1 AND w.canal_id = m.chat_jid)
                       AND NOT EXISTS (SELECT 1 FROM wa_chat_numeros o WHERE o.organizacion_id = ?1
                                         AND o.chat_jid = m.chat_jid AND o.numero IN (SELECT numero FROM temp.b_otros))",
                )
                .bind(org)
                .bind(id)
                .execute(&mut *c)
                .await?;
                // Los chats que no son de ningún número que se queda (ni de este).
                let sin_numero_sql = "SELECT canal_id FROM wa_chats w WHERE w.organizacion_id = ?1
                     AND w.canal_id NOT IN (SELECT jid FROM temp.b_jids)
                     AND NOT EXISTS (SELECT 1 FROM wa_chat_numeros n WHERE n.organizacion_id = ?1
                                       AND n.chat_jid = w.canal_id
                                       AND (n.numero IN (SELECT numero FROM temp.b_otros) OR n.numero = ?2))";
                m.sin_numero = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                    "SELECT COUNT(*) FROM ({sin_numero_sql})"
                )))
                .bind(org)
                .bind(&numero)
                .fetch_one(&mut *c)
                .await?;
                if sin_numero {
                    // Texto fijo (sin nada que escriba el usuario): solo se repite la consulta de arriba.
                    sqlx::query(sqlx::AssertSqlSafe(format!(
                        "INSERT OR IGNORE INTO temp.b_jids (jid) {sin_numero_sql}"
                    )))
                    .bind(org)
                    .bind(&numero)
                    .execute(&mut *c)
                    .await?;
                }
            }
            // Para confirmar se escribe el nombre que le puso el usuario.
            m.nombre = nombre;
        }
        Que::TodoWhatsapp => {
            m.ultimo = true;
            marcar_todo_whatsapp(c, org).await?;
            carpetas.extend(["whatsapp/medios".into(), "whatsapp/fotos".into()]);
            let ids: Vec<String> =
                sqlx::query_scalar("SELECT id FROM wa_cuentas WHERE organizacion_id = ?")
                    .bind(org)
                    .fetch_all(&mut *c)
                    .await?;
            for id in ids {
                let sesion = format!(
                    "whatsapp/motor/{}.db",
                    nucleo::carpeta::nombre_seguro(&id, "numero")
                );
                sueltos.extend(["", "-wal", "-shm"].map(|x| format!("{sesion}{x}")));
            }
            // Las sesiones que quedaron de números ya quitados.
            carpetas.push("whatsapp/motor".into());
            m.nombre = CONFIRMAR_TODO.into();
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
        }
        Que::Chat(id) => {
            sqlx::query(
                "INSERT INTO temp.b_jids (jid) SELECT canal_id FROM wa_chats WHERE organizacion_id = ? AND id = ?",
            )
            .bind(org)
            .bind(id)
            .execute(&mut *c)
            .await?;
        }
    }
    sqlx::query(
        "INSERT INTO temp.b_chats (id) SELECT id FROM wa_chats
         WHERE organizacion_id = ? AND canal_id IN (SELECT jid FROM temp.b_jids)",
    )
    .bind(org)
    .execute(&mut *c)
    .await?;
    if m.ultimo {
        // Con el último número, los chats sin número que entran (para decirlo en la confirmación).
        m.sin_numero = sqlx::query_scalar(
            "SELECT COUNT(*) FROM wa_chats w WHERE w.organizacion_id = ?1 AND NOT EXISTS (
                 SELECT 1 FROM wa_chat_numeros n JOIN wa_cuentas k ON k.organizacion_id = n.organizacion_id
                                                                 AND k.numero = n.numero
                 WHERE n.organizacion_id = ?1 AND n.chat_jid = w.canal_id)",
        )
        .bind(org)
        .fetch_one(&mut *c)
        .await?;
    }
    // Los mensajes: por el índice de su chat (`wa_mensajes_por_chat`).
    sqlx::query(
        "INSERT INTO temp.b_mensajes (id) SELECT m.id FROM temp.b_chats b JOIN wa_mensajes m ON m.chat_id = b.id",
    )
    .execute(&mut *c)
    .await?;
    if !matches!(que, Que::Correos(_)) {
        let jids: Vec<String> = sqlx::query_scalar("SELECT jid FROM temp.b_jids")
            .fetch_all(&mut *c)
            .await?;
        // Con todo WhatsApp ya se recorre la carpeta entera.
        if !m.ultimo {
            carpetas.extend(jids.iter().map(|jid| {
                format!(
                    "whatsapp/medios/{}",
                    nucleo::carpeta::nombre_seguro(jid, "chat")
                )
            }));
        }
    }
    marcar_archivos(c, raiz, &carpetas, &sueltos).await?;
    Ok(m)
}

/// Los archivos de lo marcado: los de sus filas, los que hay en sus carpetas y los sueltos de la cuenta (clave o
/// sesión). Quedan fuera los que usa algo que se queda (un archivo repetido que comparten un correo o mensaje
/// borrado y otro que no).
async fn marcar_archivos(
    c: &mut SqliteConnection,
    raiz: &Path,
    carpetas: &[String],
    sueltos: &[String],
) -> Result<()> {
    for sql in [
        "INSERT OR IGNORE INTO temp.b_archivos (ruta)
         SELECT ruta_eml FROM correos WHERE id IN (SELECT id FROM temp.b_correos)",
        "INSERT OR IGNORE INTO temp.b_archivos (ruta)
         SELECT ruta FROM adjuntos WHERE correo_id IN (SELECT id FROM temp.b_correos)",
        "INSERT OR IGNORE INTO temp.b_archivos (ruta)
         SELECT ruta FROM wa_adjuntos WHERE huella IS NOT NULL AND mensaje_id IN (SELECT id FROM temp.b_mensajes)",
    ] {
        sqlx::query(sql).execute(&mut *c).await?;
    }
    let mut en_disco: Vec<String> = carpetas.iter().flat_map(|d| archivos_en(raiz, d)).collect();
    en_disco.extend(sueltos.iter().filter(|r| raiz.join(r).is_file()).cloned());
    for ruta in en_disco {
        sqlx::query("INSERT OR IGNORE INTO temp.b_archivos (ruta) VALUES (?)")
            .bind(ruta)
            .execute(&mut *c)
            .await?;
    }
    sqlx::query(
        "DELETE FROM temp.b_archivos WHERE
             EXISTS (SELECT 1 FROM correos x WHERE x.ruta_eml = b_archivos.ruta
                       AND x.id NOT IN (SELECT id FROM temp.b_correos))
          OR EXISTS (SELECT 1 FROM adjuntos x WHERE x.ruta = b_archivos.ruta
                       AND x.correo_id NOT IN (SELECT id FROM temp.b_correos))
          OR EXISTS (SELECT 1 FROM wa_adjuntos x WHERE x.ruta = b_archivos.ruta
                       AND x.mensaje_id NOT IN (SELECT id FROM temp.b_mensajes))",
    )
    .execute(&mut *c)
    .await?;
    Ok(())
}

/// ¿Es un archivo de lo guardado (correo, adjunto, foto…)? Las claves y las sesiones no se cuentan como archivos.
fn es_de_lo_guardado(ruta: &str) -> bool {
    !(ruta.starts_with("claves/") || ruta.starts_with("whatsapp/motor/"))
}

/// Cuenta lo marcado.
async fn contar(c: &mut SqliteConnection, raiz: &Path, org: &str, m: Marcado) -> Result<Cuanto> {
    let rutas: Vec<String> = sqlx::query_scalar("SELECT ruta FROM temp.b_archivos")
        .fetch_all(&mut *c)
        .await?;
    let rutas: Vec<&String> = rutas.iter().filter(|r| es_de_lo_guardado(r)).collect();
    let bytes: u64 = rutas
        .iter()
        .filter_map(|r| std::fs::metadata(raiz.join(r)).ok())
        .map(|x| x.len())
        .sum();
    let mut claude = uno(
        c,
        "SELECT (SELECT COUNT(*) FROM propuestas WHERE organizacion_id = ?1 AND objeto_tipo = 'correo'
                   AND objeto_id IN (SELECT id FROM temp.b_correos))
              + (SELECT COUNT(*) FROM claude_conversaciones WHERE organizacion_id = ?1
                   AND chat_id IN (SELECT id FROM temp.b_chats))
              + (SELECT COUNT(*) FROM claude_notas WHERE organizacion_id = ?1
                   AND chat_id IN (SELECT id FROM temp.b_chats))
              + (SELECT COUNT(*) FROM claude_alertas WHERE organizacion_id = ?1
                   AND chat_jid IN (SELECT jid FROM temp.b_jids))
              + (SELECT COUNT(*) FROM wa_reglas_claude WHERE organizacion_id = ?1
                   AND chat_jid IN (SELECT jid FROM temp.b_jids))
              + (SELECT COUNT(*) FROM propuestas WHERE organizacion_id = ?1 AND objeto_tipo = 'wa_chat'
                   AND objeto_id IN (SELECT id FROM temp.b_chats))
              + (SELECT COUNT(*) FROM claude_archivos k JOIN wa_adjuntos a ON a.id = k.adjunto_id
                   WHERE k.organizacion_id = ?1 AND k.resumen IS NOT NULL
                     AND a.mensaje_id IN (SELECT id FROM temp.b_mensajes))",
        org,
    )
    .await?;
    claude += resumenes_que_citan(c, org)
        .await?
        .iter()
        .map(|r| r.quitados)
        .sum::<i64>();
    Ok(Cuanto {
        nombre: m.nombre,
        correos: uno(
            c,
            "SELECT COUNT(*) FROM temp.b_correos WHERE ?1 IS NOT NULL",
            org,
        )
        .await?,
        chats: uno(
            c,
            "SELECT COUNT(*) FROM temp.b_chats WHERE ?1 IS NOT NULL",
            org,
        )
        .await?,
        mensajes: uno(
            c,
            "SELECT COUNT(*) FROM temp.b_mensajes WHERE ?1 IS NOT NULL",
            org,
        )
        .await?,
        archivos: rutas.len() as i64,
        bytes: bytes as i64,
        claude,
        reglas: uno(
            c,
            "SELECT COUNT(*) FROM reglas WHERE organizacion_id = ?1 AND tipo = 'remitente'
               AND valor IN (SELECT valor FROM temp.b_remitentes)",
            org,
        )
        .await?,
        compartidos: m.compartidos,
        sin_numero: m.sin_numero,
        ultimo: m.ultimo,
    })
}

/// Lo que se borraría, sin borrar nada.
pub async fn cuanto(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    org: &str,
    que: Que<'_>,
) -> Result<Cuanto> {
    let mut c = pool.acquire().await?;
    let m = marcar(&mut c, carpeta.raiz(), org, que).await?;
    contar(&mut c, carpeta.raiz(), org, m).await
}

/// ¿Es entera (una cuenta, un número o todo WhatsApp)?
fn es_entera(que: Que<'_>) -> bool {
    !matches!(que, Que::Correos(_) | Que::Chat(_))
}

/// ¿Lo escrito confirma? (el nombre de la cuenta o del número, sin importar mayúsculas ni espacios de más)
pub fn confirma(nombre: &str, escrito: &str) -> bool {
    escrito.trim().to_lowercase() == nombre.trim().to_lowercase()
}

/// Borra. `confirmacion`: en una cuenta o número entero, lo que escribió el usuario (debe ser su nombre; en todo
/// WhatsApp, [`CONFIRMAR_TODO`]); en lo suelto no se pide. Antes hace un respaldo (`respaldos\antes-de-borrar-…`);
/// si no se puede, no borra nada. Devuelve lo que se borró.
pub async fn hacer(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    org: &str,
    que: Que<'_>,
    confirmacion: Option<&str>,
) -> Result<Cuanto> {
    let claude = dir_de_claude_code();
    // Versión 3.7 (n.º 467): lo borrado ya no se avisa (los avisos de Windows que quedaban se quitan).
    let avisos = crate::avisos::que_quitar(&que);
    let hecho = hacer_con_claude(pool, carpeta, org, que, confirmacion, claude.as_deref()).await?;
    crate::avisos::quitar(&avisos);
    Ok(hecho)
}

/// [`hacer`] con la carpeta de Claude Code donde se borran las sesiones de lo borrado (en las pruebas, una de
/// mentira; `None`: no se borra ninguna).
pub async fn hacer_con_claude(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    org: &str,
    que: Que<'_>,
    confirmacion: Option<&str>,
    claude: Option<&Path>,
) -> Result<Cuanto> {
    let entera = es_entera(que);
    if entera {
        let previo = cuanto(pool, carpeta, org, que).await?;
        if !confirma(&previo.nombre, confirmacion.unwrap_or_default()) {
            bail!(
                "para confirmar escriba exactamente «{}»; no se borró nada",
                previo.nombre
            );
        }
    }
    nucleo::respaldo::antes_de_borrar(pool, carpeta, entera)
        .await
        .map_err(|e| anyhow::anyhow!("{e}; no se borró nada"))?;
    // Con mucho que borrar, la caché de páginas de siempre (unos 2 MB) hace que cada fila borrada vaya al disco:
    // mientras borra, esta conexión usa hasta 128 MB (un número de 420.000 mensajes: de 25 s a 6 s en borrar sus
    // mensajes). Al terminar vuelve a la de antes.
    let mut con = pool.acquire().await?;
    let cache: i64 = sqlx::query_scalar("PRAGMA cache_size")
        .fetch_one(&mut *con)
        .await?;
    sqlx::query("PRAGMA cache_size = -131072")
        .execute(&mut *con)
        .await?;
    let r = async {
        let mut tx = sqlx::Connection::begin_with(&mut *con, "BEGIN IMMEDIATE").await?;
        let m = marcar(&mut tx, carpeta.raiz(), org, que).await?;
        let ultimo = m.ultimo;
        let hecho = contar(&mut tx, carpeta.raiz(), org, m).await?;
        // Las conversaciones del panel de Claude que Claude Code guardó en este PC (fuera de la carpeta de datos), de los
        // chats que se borran. Versión 3.6 (n.º 407): también las de los borradores del Vigilante de esos chats
        // (`propuestas.sesion`; con todo WhatsApp, las de todos los chats), que tienen adentro lo que escribieron.
        let sesiones: Vec<String> = sqlx::query_scalar(
            "SELECT sesion FROM claude_conversaciones WHERE organizacion_id = ?1
               AND chat_id IN (SELECT id FROM temp.b_chats) AND sesion IS NOT NULL
             UNION
             SELECT sesion FROM propuestas WHERE organizacion_id = ?1 AND objeto_tipo = 'wa_chat'
               AND (?2 OR objeto_id IN (SELECT id FROM temp.b_chats)) AND sesion IS NOT NULL",
        )
        .bind(org)
        .bind(ultimo)
        .fetch_all(&mut *tx)
        .await?;
        let (sin_chats, mut sesiones) = (agentes_sin_chats(&mut tx, org).await?, sesiones);
        sesiones.extend(sin_chats.iter().filter_map(|(_, s)| s.clone()));
        // 0.4.4 revisión: las notas de voz de Claude de esos chats (sus filas se van con el chat): se leen antes.
        let voces: Vec<String> = sqlx::query_scalar(
            "SELECT archivo FROM voz_audios WHERE organizacion_id = ? AND chat_id IN (SELECT id FROM temp.b_chats)",
        )
        .bind(org)
        .fetch_all(&mut *tx)
        .await?;
        aplicar(&mut tx, org, que, ultimo).await?;
        let (accion, actor_que) = match que {
            Que::CuentaCorreo(_) => ("cuenta_correo_borrada", hecho.nombre.as_str()),
            Que::Numero { .. } => ("numero_whatsapp_borrado", hecho.nombre.as_str()),
            Que::TodoWhatsapp => ("whatsapp_borrado_todo", ""),
            Que::Correos(_) => ("correos_borrados", ""),
            Que::Chat(_) => ("chat_borrado", ""),
        };
        // Qué se borró, sin el contenido (ni asuntos, ni nombres de chats, ni textos).
        let detalle = format!(
            "{}{}{} correos, {} chats, {} mensajes, {} archivos ({} MB), {} de Claude, {} reglas; {} compartidos se quedan",
            actor_que,
            if actor_que.is_empty() { "" } else { ": " },
            hecho.correos,
            hecho.chats,
            hecho.mensajes,
            hecho.archivos,
            hecho.bytes / 1_048_576,
            hecho.claude,
            hecho.reglas,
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
        // La búsqueda (FTS5) guarda lo borrado en sus segmentos hasta que se juntan: se juntan ya, para que los
        // textos borrados no queden en el archivo de la base.
        for fts in ["busqueda", "busqueda_chats"] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "INSERT INTO {fts}({fts}) VALUES ('optimize')"
            )))
            .execute(&mut *con)
            .await?;
        }
        Ok::<_, anyhow::Error>((hecho, sesiones, accion, detalle, sin_chats, voces))
    }
    .await;
    let _ = sqlx::query(sqlx::AssertSqlSafe(format!("PRAGMA cache_size = {cache}")))
        .execute(&mut *con)
        .await;
    drop(con);
    let (hecho, sesiones, accion, detalle, sin_chats, voces) = r?;
    tracing::info!("Borrado ({accion}): {detalle}");
    quitar_voces(carpeta.raiz(), &voces);
    // Versión 3.7: un agente que se quedó sin chats deja de trabajar ya (antes de borrar su sesión) y su carpeta de
    // trabajo se borra (puede tener lo que sacó de esos chats).
    for (id, _) in &sin_chats {
        crate::asistente::agentes::quitar_sin_chats(carpeta.raiz(), id);
    }
    if !sesiones.is_empty()
        && let Some(dir) = claude
    {
        let n = quitar_sesiones(dir, &sesiones);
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

/// 0.4.4 revisión: borra los .ogg de las notas de voz de Claude de los chats borrados (rutas de `voz_audios.archivo`,
/// solo dentro de `datos\voz-claude\audios`). Cada nota es de un solo chat, así que se borran ya; si una no se puede,
/// la quita la limpieza de la próxima nota (`envio::cola::voz`, los archivos sin fila).
fn quitar_voces(raiz: &Path, archivos: &[String]) {
    let carpeta = format!(
        "{}/{}/",
        crate::voz_claude::CARPETA,
        crate::voz_claude::AUDIOS
    );
    for a in archivos.iter().filter(|a| a.starts_with(&carpeta)) {
        if let Some(ruta) = nucleo::carpeta::dentro(raiz, a) {
            let _ = std::fs::remove_file(ruta);
        }
    }
}

/// `builddesk-consola whatsapp borrar-todo`: todos los números y todo lo de WhatsApp, con el respaldo de antes, por el mismo
/// camino que el botón «Borrar» de un número (el último número también borra todo). `[whatsapp] motor` no se toca:
/// al abrir, WhatsApp queda vacío y pide «Agregar número». Va con la app cerrada (`escritor`).
pub async fn todo_whatsapp(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    org: &str,
    confirmacion: &str,
) -> Result<Cuanto> {
    hacer(pool, carpeta, org, Que::TodoWhatsapp, Some(confirmacion)).await
}

/// Dónde guarda Claude Code sus conversaciones en este PC: `CLAUDE_CONFIG_DIR` o `~\.claude`.
pub fn dir_de_claude_code() -> Option<std::path::PathBuf> {
    // Versión 0.4.3: en la copia de pruebas, la casa inventada de `TABLERO_CLAUDE_CASA` (`asistente::cuenta::lugar`).
    #[cfg(debug_assertions)]
    if let Some(casa) = std::env::var_os("TABLERO_CLAUDE_CASA") {
        return Some(Path::new(&casa).join(".claude"));
    }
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

/// Versión 3.7: los chats que se borran salen de los agentes del orquestador que los tenían (`claude_agentes.chats`).
/// Un agente sin etiqueta que se queda sin ningún chat pasa a «terminado» con el resumen «Se borraron sus chats.»:
/// lo hablado con él se borra (tiene lo que leyó de esos chats) y su sesión de Claude Code también (la devuelve para
/// borrarla con las demás). Devuelve (id, sesión) de esos agentes.
async fn agentes_sin_chats(
    c: &mut SqliteConnection,
    org: &str,
) -> Result<Vec<(String, Option<String>)>> {
    let sin: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT a.id, a.sesion FROM claude_agentes a WHERE a.organizacion_id = ?1 AND a.etiqueta_id IS NULL
           AND EXISTS (SELECT 1 FROM json_each(a.chats) j WHERE j.value IN (SELECT id FROM temp.b_chats))
           AND NOT EXISTS (SELECT 1 FROM json_each(a.chats) j WHERE j.value NOT IN (SELECT id FROM temp.b_chats))",
    )
    .bind(org)
    .fetch_all(&mut *c)
    .await?;
    sqlx::query(
        "UPDATE claude_agentes SET chats = (SELECT json_group_array(j.value) FROM json_each(claude_agentes.chats) j
                                            WHERE j.value NOT IN (SELECT id FROM temp.b_chats))
         WHERE organizacion_id = ?1
           AND EXISTS (SELECT 1 FROM json_each(claude_agentes.chats) j WHERE j.value IN (SELECT id FROM temp.b_chats))",
    )
    .bind(org)
    .execute(&mut *c)
    .await?;
    let ahora = base::ahora();
    for (id, _) in &sin {
        sqlx::query(
            "DELETE FROM claude_agentes_mensajes WHERE organizacion_id = ? AND agente_id = ?",
        )
        .bind(org)
        .bind(id)
        .execute(&mut *c)
        .await?;
        sqlx::query(
            "UPDATE claude_agentes SET estado = 'terminado', resumen = ?, terminado = ?, sesion = NULL, pedido = NULL
             WHERE organizacion_id = ? AND id = ?",
        )
        .bind(SIN_CHATS)
        .bind(&ahora)
        .bind(org)
        .bind(id)
        .execute(&mut *c)
        .await?;
        sqlx::query(
            "INSERT INTO claude_agentes_mensajes (id, organizacion_id, agente_id, rol, texto, fecha)
             VALUES (?, ?, ?, 'error', ?, ?)",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(org)
        .bind(id)
        .bind(SIN_CHATS)
        .bind(&ahora)
        .execute(&mut *c)
        .await?;
    }
    Ok(sin)
}

/// El resumen de un agente que se quedó sin chats.
pub const SIN_CHATS: &str = "Se borraron sus chats.";

/// Lo que se borra en la base, sobre lo marcado. `todo`: todo WhatsApp (el último número o «borrar todo»).
async fn aplicar(c: &mut SqliteConnection, org: &str, que: Que<'_>, todo: bool) -> Result<()> {
    let ahora = base::ahora();
    // 1. Los archivos de lo marcado, apuntados para borrarlos después del commit.
    sqlx::query(
        "INSERT OR IGNORE INTO archivos_por_borrar (organizacion_id, ruta, desde)
         SELECT ?1, ruta, ?2 FROM temp.b_archivos",
    )
    .bind(org)
    .bind(&ahora)
    .execute(&mut *c)
    .await?;
    contactos_marcar(c, org).await?;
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
    // 2. Correos y mensajes: lo que cuelga de ellos y ellos. Las filas del buscador se encuentran por
    // `busqueda_filas` (0020). Lo que cuelga de un mensaje con borrado en cascada (`wa_juntados`) se va con él.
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
        // Versión 3.6 (n.º 432): «Ya está» y «Archivar» de lo que se borra.
        "DELETE FROM claude_resumen_estados WHERE organizacion_id = ?1 AND objeto_tipo = 'correo'
           AND objeto_id IN (SELECT id FROM temp.b_correos)",
        "DELETE FROM etiquetados WHERE objeto_tipo = 'correo' AND objeto_id IN (SELECT id FROM temp.b_correos)",
        "DELETE FROM etiquetas_quitadas WHERE objeto_tipo = 'correo' AND objeto_id IN (SELECT id FROM temp.b_correos)",
        "DELETE FROM correos WHERE id IN (SELECT id FROM temp.b_correos)",
        "DELETE FROM wa_juntados WHERE mensaje_id IN (SELECT id FROM temp.b_mensajes)",
        // Versión 3.8: lo que Claude sacó y resumió de esos archivos.
        "DELETE FROM claude_archivos WHERE adjunto_id IN (
             SELECT id FROM wa_adjuntos WHERE mensaje_id IN (SELECT id FROM temp.b_mensajes))",
        "DELETE FROM wa_adjuntos WHERE mensaje_id IN (SELECT id FROM temp.b_mensajes)",
        "DELETE FROM wa_mensajes WHERE id IN (SELECT id FROM temp.b_mensajes)",
        // Plazos que arrancó un correo borrado (y que ya nadie usa). Ningún mensaje de WhatsApp arranca un plazo.
        "DELETE FROM plazos WHERE organizacion_id = ?1
           AND origen_tipo = 'correo' AND origen_id IN (SELECT id FROM temp.b_correos)
           AND id NOT IN (SELECT plazo_id FROM correos WHERE plazo_id IS NOT NULL)",
        // 3. Los chats con todo lo suyo: lo de Claude, las reglas, los pedidos de historial y el buzón del motor (si
        // no, la revisión siguiente los traería otra vez).
        "DELETE FROM claude_mensajes WHERE conversacion_id IN (SELECT id FROM claude_conversaciones
             WHERE organizacion_id = ?1 AND chat_id IN (SELECT id FROM temp.b_chats))",
        "DELETE FROM claude_conversaciones WHERE organizacion_id = ?1 AND chat_id IN (SELECT id FROM temp.b_chats)",
        "DELETE FROM claude_notas WHERE organizacion_id = ?1 AND chat_id IN (SELECT id FROM temp.b_chats)",
        // Versión 3.4: lo preguntado desde su panel sigue en la conversación de Claude, ya sin el chat; lo que el
        // Vigilante ya leyó de él se olvida.
        "UPDATE claude_mensajes SET chat_id = NULL WHERE organizacion_id = ?1 AND chat_id IN (SELECT id FROM temp.b_chats)",
        "UPDATE propuestas SET pedido_en = NULL WHERE organizacion_id = ?1 AND pedido_en IN (SELECT id FROM temp.b_chats)",
        "DELETE FROM claude_revisados WHERE organizacion_id = ?1 AND chat_id IN (SELECT id FROM temp.b_chats)",
        "DELETE FROM propuestas WHERE objeto_tipo = 'wa_chat' AND objeto_id IN (SELECT id FROM temp.b_chats)",
        "DELETE FROM claude_resumen_estados WHERE organizacion_id = ?1 AND objeto_tipo = 'wa_chat'
           AND objeto_id IN (SELECT id FROM temp.b_chats)",
        "DELETE FROM preguntas WHERE objeto_tipo = 'wa_chat' AND objeto_id IN (SELECT id FROM temp.b_chats)",
        "DELETE FROM etiquetados WHERE objeto_tipo = 'wa_chat' AND objeto_id IN (SELECT id FROM temp.b_chats)",
        "DELETE FROM etiquetas_quitadas WHERE objeto_tipo = 'wa_chat' AND objeto_id IN (SELECT id FROM temp.b_chats)",
        "DELETE FROM wa_propuestos WHERE organizacion_id = ?1 AND chat_id IN (SELECT id FROM temp.b_chats)",
        "DELETE FROM wa_historial_pedidos WHERE chat_id IN (SELECT id FROM temp.b_chats)",
        "DELETE FROM wa_juntados WHERE chat_id IN (SELECT id FROM temp.b_chats)",
        "DELETE FROM claude_alertas WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
        "DELETE FROM wa_reglas_claude WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
        "DELETE FROM wa_reglas_stickers WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
        "DELETE FROM wa_claude_respuestas WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
        "DELETE FROM wa_respuestas_auto WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
        "DELETE FROM wa_cambios WHERE organizacion_id = ?1 AND chat_canal_id IN (SELECT jid FROM temp.b_jids)",
        "DELETE FROM wa_motor_mensajes WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
        "DELETE FROM wa_motor_chats WHERE organizacion_id = ?1 AND jid IN (SELECT jid FROM temp.b_jids)",
        "DELETE FROM wa_chat_numeros WHERE organizacion_id = ?1 AND chat_jid IN (SELECT jid FROM temp.b_jids)",
        // Las filas de las listas dejan de apuntar al chat borrado (la fila es de la lista: sale de sus documentos).
        "UPDATE lista_filas SET chat_id = NULL,
                camino = CASE WHEN camino = 'chat' THEN NULL ELSE camino END,
                camino_propio = CASE WHEN camino = 'chat' THEN 0 ELSE camino_propio END
         WHERE organizacion_id = ?1 AND chat_id IN (SELECT id FROM temp.b_chats)",
        // Versión 3.8: lo que esperaba (o ya salió) en la cola de envío hacia esos chats.
        "DELETE FROM envio_cola WHERE organizacion_id = ?1 AND canal = 'whatsapp'
           AND (chat_id IN (SELECT id FROM temp.b_chats) OR destino IN (SELECT jid FROM temp.b_jids))",
        // Versión 3.9: las acciones del orquestador que nombran un chat o un correo borrado (su texto dice el nombre
        // del chat o el asunto).
        // N.º 592: la de borrar ese chat o ese correo (no lo nombra en `objetos`, para quedar en «Hecho por Claude»)
        // se queda, pero sin el nombre ni el asunto.
        "UPDATE claude_acciones SET descripcion = 'Borrar un chat de BuildDesk.'
         WHERE organizacion_id = ?1 AND tipo = 'borrar' AND json_extract(datos, '$.que') = 'chat'
           AND json_extract(datos, '$.id') IN (SELECT id FROM temp.b_chats)",
        "UPDATE claude_acciones SET descripcion = 'Borrar un correo de BuildDesk.'
         WHERE organizacion_id = ?1 AND tipo = 'borrar' AND json_extract(datos, '$.que') = 'correo'
           AND json_extract(datos, '$.id') IN (SELECT id FROM temp.b_correos)",
        "DELETE FROM claude_acciones WHERE organizacion_id = ?1 AND EXISTS (
             SELECT 1 FROM json_each(claude_acciones.objetos) j
             WHERE j.value IN (SELECT 'wa_chat:' || id FROM temp.b_chats)
                OR j.value IN (SELECT 'correo:' || id FROM temp.b_correos))",
        "DELETE FROM wa_chats WHERE id IN (SELECT id FROM temp.b_chats)",
    ] {
        sqlx::query(sql).bind(org).execute(&mut *c).await?;
    }
    // Los puntos del resumen del día que citan un correo o un chat borrado: su texto habla de lo borrado. El resto
    // del resumen se queda.
    for r in resumenes_que_citan(c, org).await? {
        sqlx::query("UPDATE claude_resumenes SET puntos = ? WHERE id = ?")
            .bind(&r.puntos)
            .bind(&r.id)
            .execute(&mut *c)
            .await?;
    }

    // 4. La cuenta misma.
    match que {
        Que::CuentaCorreo(id) => {
            sqlx::query("DELETE FROM cuentas_carpetas WHERE cuenta_id = ?")
                .bind(id)
                .execute(&mut *c)
                .await?;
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
                "DELETE FROM correo_copias WHERE cuenta_id = ?2",
                // Las reglas de contrato aprendidas de remitentes que ya no le escriben a ninguna cuenta.
                "DELETE FROM reglas WHERE organizacion_id = ?1 AND tipo = 'remitente'
                   AND valor IN (SELECT valor FROM temp.b_remitentes)",
                // Versión 3.7: y el «Mostrar siempre las imágenes de este remitente» de esos mismos.
                "DELETE FROM correo_imagenes_permitidas WHERE organizacion_id = ?1
                   AND remitente IN (SELECT TRIM(valor) FROM temp.b_remitentes)",
                // Las filas de las listas que se iban a escribir por un correo que ya no está.
                "UPDATE lista_filas SET correo_existente = NULL,
                        camino = CASE WHEN camino = 'correo_existente' THEN NULL ELSE camino END,
                        camino_propio = CASE WHEN camino = 'correo_existente' THEN 0 ELSE camino_propio END
                 WHERE organizacion_id = ?1 AND LOWER(correo_existente) IN (SELECT valor FROM temp.b_remitentes)",
                // Versión 3.8: lo de la cola de envío que salía por esa cuenta.
                "DELETE FROM envio_cola WHERE organizacion_id = ?1 AND cuenta_id = ?2",
                "DELETE FROM cuentas_correo WHERE organizacion_id = ?1 AND id = ?2",
            ] {
                sqlx::query(sql).bind(org).bind(id).execute(&mut *c).await?;
            }
        }
        Que::Numero { id, .. } if !todo => {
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
            // Versión 3.3: sus fotos de perfil y lo que se sabía de sus contactos (sus archivos van con la carpeta).
            sqlx::query("DELETE FROM wa_fotos WHERE organizacion_id = ? AND cuenta_id = ?")
                .bind(org)
                .bind(id)
                .execute(&mut *c)
                .await?;
            if otro_igual == 0 {
                sqlx::query("DELETE FROM wa_contactos WHERE organizacion_id = ? AND propio = ?")
                    .bind(org)
                    .bind(numero.as_deref().unwrap_or_default())
                    .execute(&mut *c)
                    .await?;
            }
            sqlx::query("DELETE FROM wa_cuentas WHERE id = ?")
                .bind(id)
                .execute(&mut *c)
                .await?;
        }
        _ if todo => {
            // Todo WhatsApp: también lo que no colgaba de ningún chat (números, huellas de personales, lo que quedó
            // suelto de versiones anteriores).
            for sql in [
                "DELETE FROM busqueda WHERE rowid IN (SELECT fila FROM busqueda_filas
                                                       WHERE organizacion_id = ?1 AND tipo = 'wa')",
                "DELETE FROM busqueda_filas WHERE organizacion_id = ?1 AND tipo = 'wa'",
                "DELETE FROM busqueda_chats WHERE organizacion_id = ?1",
                "DELETE FROM claude_mensajes WHERE conversacion_id IN (SELECT id FROM claude_conversaciones
                     WHERE organizacion_id = ?1 AND tipo = 'chat')",
                "DELETE FROM claude_conversaciones WHERE organizacion_id = ?1 AND tipo = 'chat'",
                "DELETE FROM claude_notas WHERE organizacion_id = ?1",
                "DELETE FROM claude_archivos WHERE organizacion_id = ?1",
                "UPDATE claude_mensajes SET chat_id = NULL WHERE organizacion_id = ?1",
                "UPDATE propuestas SET pedido_en = NULL WHERE organizacion_id = ?1",
                "DELETE FROM claude_revisados WHERE organizacion_id = ?1",
                "DELETE FROM claude_alertas WHERE organizacion_id = ?1",
                "DELETE FROM propuestas WHERE organizacion_id = ?1 AND objeto_tipo = 'wa_chat'",
                "DELETE FROM claude_resumen_estados WHERE organizacion_id = ?1 AND objeto_tipo = 'wa_chat'",
                "DELETE FROM preguntas WHERE organizacion_id = ?1 AND objeto_tipo = 'wa_chat'",
                "DELETE FROM etiquetados WHERE organizacion_id = ?1 AND objeto_tipo = 'wa_chat'",
                "DELETE FROM etiquetas_quitadas WHERE organizacion_id = ?1 AND objeto_tipo = 'wa_chat'",
                "DELETE FROM wa_propuestos WHERE organizacion_id = ?1",
                "DELETE FROM wa_historial_pedidos WHERE organizacion_id = ?1",
                "DELETE FROM wa_juntados WHERE organizacion_id = ?1",
                "DELETE FROM wa_reglas_claude WHERE organizacion_id = ?1",
                "DELETE FROM wa_reglas_stickers WHERE organizacion_id = ?1",
                "DELETE FROM wa_claude_respuestas WHERE organizacion_id = ?1",
                "DELETE FROM wa_respuestas_auto WHERE organizacion_id = ?1",
                "DELETE FROM wa_cambios WHERE organizacion_id = ?1",
                "DELETE FROM wa_motor_mensajes WHERE organizacion_id = ?1",
                "DELETE FROM wa_motor_chats WHERE organizacion_id = ?1",
                "DELETE FROM wa_chat_numeros WHERE organizacion_id = ?1",
                "DELETE FROM wa_personales WHERE organizacion_id = ?1",
                "DELETE FROM wa_contactos WHERE organizacion_id = ?1",
                "DELETE FROM wa_fotos WHERE organizacion_id = ?1",
                "UPDATE lista_filas SET chat_id = NULL,
                        camino = CASE WHEN camino = 'chat' THEN NULL ELSE camino END,
                        camino_propio = CASE WHEN camino = 'chat' THEN 0 ELSE camino_propio END
                 WHERE organizacion_id = ?1 AND chat_id IS NOT NULL",
                "DELETE FROM envio_cola WHERE organizacion_id = ?1 AND canal = 'whatsapp'",
                "DELETE FROM wa_cuentas WHERE organizacion_id = ?1",
            ] {
                sqlx::query(sql).bind(org).execute(&mut *c).await?;
            }
        }
        _ => {}
    }
    contactos_quitar(c, org).await?;
    Ok(())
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
           AND equipo = 0 AND nota IS NULL AND empresa_id IS NULL
           AND NOT EXISTS (SELECT 1 FROM persona_contactos WHERE persona_id = personas.id)
           AND NOT EXISTS (SELECT 1 FROM participaciones WHERE persona_id = personas.id)",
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
/// adjuntos, whatsapp\medios…), que se quedan. También la usa «Liberar espacio» de la app.
pub fn quitar_vacias(raiz: &Path, archivo: &Path) {
    let fijas = [
        raiz.to_path_buf(),
        raiz.join("whatsapp"),
        raiz.join("whatsapp").join("medios"),
        raiz.join("whatsapp").join("motor"),
        raiz.join("whatsapp").join("fotos"),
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

/// Versión 3.6 (n.º 410): las carpetas de la copia semanal a otro disco (`<copia externa>\BuildDesk` y la
/// `Tablero` de antes de la versión 3.2, si sigue ahí), si la copia está puesta en config.toml y el disco está
/// conectado. No les cambia el nombre (eso lo hace la copia).
/// `None` si no hay copia puesta; si está puesta, sus carpetas que están conectadas (puede no haber ninguna).
fn copias_externas(carpeta: &Carpeta) -> Option<Vec<std::path::PathBuf>> {
    let destino = match nucleo::config::Config::cargar(&carpeta.config()) {
        Ok(c) => c.respaldo.copia_externa.trim().to_string(),
        Err(_) => return None,
    };
    if destino.is_empty() {
        return None;
    }
    let destino = Path::new(&destino);
    Some(
        [
            nucleo::respaldo::CARPETA_EXTERNA,
            nucleo::respaldo::CARPETA_EXTERNA_VIEJA,
        ]
        .iter()
        .map(|c| destino.join(c))
        .filter(|d| d.is_dir() && !d.starts_with(carpeta.raiz()) && !carpeta.raiz().starts_with(d))
        .collect(),
    )
}

/// Lo que el usuario borró tampoco se queda en la copia semanal: se borra el mismo archivo allá (la copia no es un
/// espejo: solo se quita lo que se borra aquí). Un error allá (archivo abierto) no frena el borrado de aquí. Devuelve
/// `false` si no se pudo quitar de todas (el disco no está conectado o algo falló): la ruta queda anotada (n.º 427).
fn quitar_de_la_copia(externas: &[std::path::PathBuf], ruta: &str) -> bool {
    let mut bien = !externas.is_empty();
    for raiz in externas {
        let archivo = raiz.join(ruta);
        match std::fs::remove_file(&archivo) {
            Ok(()) => quitar_vacias(raiz, &archivo),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                bien = false;
                tracing::warn!(
                    "No se pudo borrar un archivo borrado de la copia en otro disco ({}): {e}",
                    raiz.display()
                )
            }
        }
    }
    bien
}

async fn quitar(pool: &SqlitePool, org: &str, ruta: &str) -> Result<()> {
    sqlx::query("DELETE FROM archivos_por_borrar WHERE organizacion_id = ? AND ruta = ?")
        .bind(org)
        .bind(ruta)
        .execute(pool)
        .await?;
    Ok(())
}

/// Quita de la copia semanal en otro disco unos archivos que se borraron aquí (rutas relativas a la carpeta de datos).
/// Lo que no se pudo quitar (disco desconectado) queda anotado y se quita en la próxima copia (versión 3.6, n.º 427).
/// La usa el borrado de cuentas y chats; «Borrar archivos» de un chat NO (n.º 451 y 882: la copia es su respaldo).
fn quitar_de_las_copias(carpeta: &Carpeta, rutas: &[String]) {
    if rutas.is_empty() {
        return;
    }
    let Some(externas) = copias_externas(carpeta) else {
        return;
    };
    let sin_quitar: Vec<String> = rutas
        .iter()
        .filter(|r| !quitar_de_la_copia(&externas, r))
        .cloned()
        .collect();
    nucleo::respaldo::anotar_por_quitar(carpeta, &sin_quitar);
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
    let mut quitados = Vec::new();
    let mut de_la_copia = |ruta: &str| quitados.push(ruta.to_string());
    for ruta in lista {
        let Some(completa) = nucleo::carpeta::dentro(carpeta.raiz(), &ruta) else {
            quitar(pool, org, &ruta).await?;
            continue;
        };
        if en_uso(pool, org, &ruta).await? {
            quitar(pool, org, &ruta).await?;
            continue;
        }
        match std::fs::remove_file(&completa) {
            Ok(()) => {
                borrados += 1;
                quitar_vacias(carpeta.raiz(), &completa);
                de_la_copia(&ruta);
                quitar(pool, org, &ruta).await?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                quitar_vacias(carpeta.raiz(), &completa);
                de_la_copia(&ruta);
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
    quitar_de_las_copias(carpeta, &quitados);
    Ok((borrados, quedan))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_conversaciones_de_claude_code_se_borran_en_cualquier_proyecto() {
        let tmp = ::pruebas::carpeta();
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
    fn quita_las_carpetas_vacias_hasta_las_de_arriba() {
        let tmp = ::pruebas::carpeta();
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
