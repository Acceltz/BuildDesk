//! Ediciones, borrados «para todos» y reacciones que llegan (paso 4.6e, primera parte; decisión 148).
//!
//! WhatsApp no cambia el mensaje: manda un aviso aparte («el mensaje X ahora dice…», «borraron X», «👍 a X»). El
//! canal que lo sabe (hoy solo el motor propio; el conector viejo no los guarda) lo anota con [`anotar`] en
//! `wa_cambios`, y cada revisión lo aplica con [`aplicar`] al mensaje ya guardado:
//!
//! - Editado: `wa_mensajes.texto` pasa a ser el texto nuevo (el buscador y Claude leen ese), `texto_original` guarda
//!   el de antes y `editado` la hora. Cada versión queda en `wa_cambios` con su hora ([`versiones`]).
//! - Eliminado: `wa_mensajes.eliminado` con la hora. El texto y el archivo se conservan para el registro de la obra.
//! - Reacción: solo se anota y se muestra (la última de cada persona; vacía = la quitó).
//!
//! Si el aviso llega antes que el mensaje (o el mensaje nunca llega) queda «pendiente» y se aplica cuando llegue.
//! Un aviso que no hizo el autor del mensaje queda «ignorado» (en un grupo, un administrador sí puede borrar).

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, TimeDelta, Utc};
use nucleo::base::ahora;
use serde::Serialize;
use sqlx::{SqliteConnection, SqlitePool};
use whatsapp_rust::proto_helpers::MessageExt;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::Resultado;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Editado,
    Eliminado,
    Reaccion,
}

impl Tipo {
    pub fn nombre(self) -> &'static str {
        match self {
            Tipo::Editado => "editado",
            Tipo::Eliminado => "eliminado",
            Tipo::Reaccion => "reaccion",
        }
    }
}

/// Un aviso listo para anotar.
#[derive(Debug, Clone, PartialEq)]
pub struct Cambio {
    /// El chat como lo nombra el canal (= `wa_chats.canal_id`).
    pub chat: String,
    /// Id del aviso en WhatsApp.
    pub id: String,
    /// Id del mensaje al que se refiere (= `wa_mensajes.canal_id`).
    pub mensaje: String,
    pub tipo: Tipo,
    /// Texto nuevo (editado) o el emoji (reacción; vacío = la quitó).
    pub texto: String,
    /// Número de quien lo hizo.
    pub autor: String,
    /// La otra forma del mismo autor (su identificador nuevo «LID» o su número), si se sabía: el mensaje pudo quedar
    /// guardado con la otra.
    pub autor_alterno: Option<String>,
    pub mio: bool,
    pub fecha: DateTime<Utc>,
}

/// Lo que dice un mensaje de WhatsApp que es un aviso: qué es, a qué mensaje y el texto nuevo o el emoji.
#[derive(Debug, Clone, PartialEq)]
pub struct Aviso {
    pub tipo: Tipo,
    pub mensaje: String,
    pub texto: String,
}

/// Lee un aviso de edición (`protocolMessage` tipo MESSAGE_EDIT, suelto o dentro de «editado»; los cifrados de
/// 2026 ya llegan abiertos por la biblioteca con esa misma forma), de borrado para todos (REVOKE) o una reacción.
/// `None` si no es ninguno de esos o no dice a qué mensaje.
pub fn aviso(msg: &wa::Message) -> Option<Aviso> {
    use wa::message::protocol_message::Type;
    let base = msg.get_base_message();
    let id_de = |k: &wa::MessageKey| k.id.clone().filter(|i| !i.trim().is_empty());
    if let Some(pm) = base.protocol_message.as_option() {
        let mensaje = id_de(pm.key.as_option()?)?;
        if pm.r#type == Some(Type::MESSAGE_EDIT) || pm.edited_message.is_set() {
            let texto = pm
                .edited_message
                .as_option()
                .and_then(crate::motor::contenido)
                .map(|c| c.0)
                .unwrap_or_default();
            return Some(Aviso {
                tipo: Tipo::Editado,
                mensaje,
                texto,
            });
        }
        return (pm.r#type == Some(Type::REVOKE)).then(|| Aviso {
            tipo: Tipo::Eliminado,
            mensaje,
            texto: String::new(),
        });
    }
    let r = base.reaction_message.as_option()?;
    Some(Aviso {
        tipo: Tipo::Reaccion,
        mensaje: id_de(r.key.as_option()?)?,
        texto: r.text.clone().unwrap_or_default(),
    })
}

/// Los números propios vinculados (para reconocer en un grupo lo escrito desde otro número propio).
pub(crate) async fn numeros_propios(pool: &SqlitePool, org: &str) -> Resultado<BTreeSet<String>> {
    Ok(sqlx::query_scalar(
        "SELECT numero FROM wa_cuentas WHERE organizacion_id = ? AND numero IS NOT NULL",
    )
    .bind(org)
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect())
}

/// Quién quedó como autor y si es propio, igual para mensajes y avisos: lo propio lleva el número propio que lo
/// recibió; en un grupo, lo de otro de los números propios también es propio.
pub(crate) fn autor_y_mio<'a>(
    propio: Option<&'a str>,
    propios: &BTreeSet<String>,
    mio: bool,
    grupo: bool,
    autor: &'a str,
) -> (&'a str, bool) {
    match (propio, mio) {
        (Some(p), true) => (p, true),
        _ => (autor, mio || (grupo && propios.contains(autor))),
    }
}

/// Anota los avisos (lo repetido no se duplica).
pub async fn anotar(
    pool: &SqlitePool,
    org: &str,
    propio: Option<&str>,
    cambios: &[Cambio],
) -> Resultado<()> {
    if cambios.is_empty() {
        return Ok(());
    }
    let propios = numeros_propios(pool, org).await?;
    let recibido = ahora();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    for c in cambios {
        let (autor, mio) =
            autor_y_mio(propio, &propios, c.mio, c.chat.ends_with("@g.us"), &c.autor);
        // Una reacción no cambia el mensaje: se muestra sin más.
        let estado = if c.tipo == Tipo::Reaccion {
            "aplicado"
        } else {
            "pendiente"
        };
        sqlx::query(
            "INSERT OR IGNORE INTO wa_cambios (organizacion_id, chat_canal_id, id, mensaje, tipo, texto, autor,
                 autor_alterno, mio, fecha, recibido, estado)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(org)
        .bind(&c.chat)
        .bind(&c.id)
        .bind(&c.mensaje)
        .bind(c.tipo.nombre())
        .bind(&c.texto)
        .bind(autor)
        .bind(c.autor_alterno.as_deref().filter(|a| !mio && *a != autor))
        .bind(mio)
        .bind(crate::sincronizar::iso(c.fecha))
        .bind(&recibido)
        .bind(estado)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Avisos que se aplican en una misma transacción: la base queda trabada solo un momento y el buscador se recorre
/// una vez por tanda, no una vez por edición.
const TANDA: i64 = 200;
/// Un aviso cuyo mensaje no llega en una semana ya no va a llegar en vivo (WhatsApp deja editar 15 minutos y borrar
/// 2 días); si llega después en un historial viejo, ya viene como quedó.
const CADUCA: TimeDelta = TimeDelta::days(7);

#[derive(sqlx::FromRow)]
struct Pendiente {
    chat_canal_id: String,
    id: String,
    tipo: String,
    texto: String,
    autor: String,
    autor_alterno: Option<String>,
    mio: bool,
    fecha: String,
    mensaje_id: String,
    mensaje_mio: bool,
    remitente: String,
    es_grupo: bool,
}

/// Aplica a los mensajes guardados los avisos pendientes cuyo mensaje ya llegó, del más viejo al más nuevo, por
/// tandas cortas. Lo que sigue sin mensaje queda pendiente; después de una semana, caducado.
pub async fn aplicar(pool: &SqlitePool, org: &str) -> Resultado<()> {
    sqlx::query(
        "UPDATE wa_cambios SET estado = 'caducado'
         WHERE organizacion_id = ? AND estado = 'pendiente' AND recibido < ?",
    )
    .bind(org)
    .bind(crate::sincronizar::iso(Utc::now() - CADUCA))
    .execute(pool)
    .await?;
    loop {
        let filas: Vec<Pendiente> = sqlx::query_as(
            "SELECT c.chat_canal_id, c.id, c.tipo, c.texto, c.autor, c.autor_alterno, c.mio, c.fecha,
                    m.id AS mensaje_id, m.mio AS mensaje_mio, m.remitente, w.es_grupo
             FROM wa_cambios c
             JOIN wa_chats w ON w.organizacion_id = c.organizacion_id AND w.canal_id = c.chat_canal_id
             JOIN wa_mensajes m ON m.chat_id = w.id AND m.canal_id = c.mensaje
             WHERE c.organizacion_id = ? AND c.estado = 'pendiente'
             ORDER BY c.fecha, c.id LIMIT ?",
        )
        .bind(org)
        .bind(TANDA)
        .fetch_all(pool)
        .await?;
        if filas.is_empty() {
            return Ok(());
        }
        let ultima = (filas.len() as i64) < TANDA;
        let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
        // Mensaje → (texto que tenía en el buscador, texto nuevo).
        let mut cambiados: BTreeMap<String, (String, String)> = BTreeMap::new();
        for p in &filas {
            let del_autor = p.mio == p.mensaje_mio
                && (p.mensaje_mio
                    || !p.es_grupo
                    || p.autor == p.remitente
                    || p.autor_alterno.as_deref() == Some(p.remitente.as_str()));
            // En un grupo, un administrador también puede borrar para todos lo de otro (se muestra quién).
            let vale = del_autor || (p.tipo == "eliminado" && p.es_grupo);
            if vale && p.tipo == "editado" {
                let antes: String =
                    sqlx::query_scalar("SELECT texto FROM wa_mensajes WHERE id = ?")
                        .bind(&p.mensaje_id)
                        .fetch_one(&mut *tx)
                        .await?;
                // Una edición vieja que llega después de una más nueva queda como versión, sin pisar el texto.
                let hecho = sqlx::query(
                    "UPDATE wa_mensajes SET texto_original = COALESCE(texto_original, texto), texto = ?1,
                         editado = ?2
                     WHERE id = ?3 AND (editado IS NULL OR editado <= ?2)",
                )
                .bind(&p.texto)
                .bind(&p.fecha)
                .bind(&p.mensaje_id)
                .execute(&mut *tx)
                .await?
                .rows_affected();
                if hecho > 0 {
                    cambiados
                        .entry(p.mensaje_id.clone())
                        .or_insert_with(|| (antes, String::new()))
                        .1 = p.texto.clone();
                }
            } else if vale {
                sqlx::query(
                    "UPDATE wa_mensajes SET eliminado = COALESCE(eliminado, ?1),
                         eliminado_por = CASE WHEN eliminado IS NULL THEN ?2 ELSE eliminado_por END
                     WHERE id = ?3",
                )
                .bind(&p.fecha)
                .bind((!del_autor).then_some(&p.autor))
                .bind(&p.mensaje_id)
                .execute(&mut *tx)
                .await?;
            }
            sqlx::query(
                "UPDATE wa_cambios SET estado = ? WHERE organizacion_id = ? AND chat_canal_id = ? AND id = ?",
            )
            .bind(if vale { "aplicado" } else { "ignorado" })
            .bind(org)
            .bind(&p.chat_canal_id)
            .bind(&p.id)
            .execute(&mut *tx)
            .await?;
            if !vale {
                tracing::warn!(
                    "WhatsApp: llegó un aviso de {} que no hizo el autor del mensaje; no se aplicó",
                    p.tipo
                );
            }
        }
        al_buscador(&mut tx, &cambiados).await?;
        tx.commit().await?;
        if ultima {
            return Ok(());
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Pasadas por el buscador (para la prueba de que es una por tanda, no una por edición).
    pub(crate) static PASADAS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Pone el texto nuevo de los mensajes editados en el buscador, en UNA sola pasada: en FTS5 la fila no se puede
/// buscar por `objeto_id` sin recorrer el buscador entero (columna UNINDEXED). Solo cambia la fila que tenía el
/// texto viejo, así no toca otra fila del mismo mensaje (la del audio en texto de Whisper).
/// Al juntar con la tabla `busqueda_filas` (fila del buscador → objeto), cambiar el WHERE por `rowid IN (…)`: así
/// deja de recorrer el buscador. Si un día la fila del mensaje lleva también la transcripción, el texto nuevo es
/// `nuevo || ' ' || transcripcion` y la fila se escoge por `busqueda_filas`, no por el texto viejo.
async fn al_buscador(
    tx: &mut SqliteConnection,
    cambiados: &BTreeMap<String, (String, String)>,
) -> Resultado<()> {
    if cambiados.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "CREATE TEMP TABLE IF NOT EXISTS b_editados (objeto_id TEXT PRIMARY KEY, viejo TEXT NOT NULL,
             nuevo TEXT NOT NULL)",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM temp.b_editados")
        .execute(&mut *tx)
        .await?;
    for (id, (viejo, nuevo)) in cambiados {
        sqlx::query("INSERT INTO temp.b_editados VALUES (?, ?, ?)")
            .bind(id)
            .bind(viejo)
            .bind(nuevo)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(
        "UPDATE busqueda SET texto = (SELECT e.nuevo FROM temp.b_editados e WHERE e.objeto_id = busqueda.objeto_id)
         WHERE tipo = 'wa' AND objeto_id IN (SELECT objeto_id FROM temp.b_editados)
           AND texto = (SELECT e.viejo FROM temp.b_editados e WHERE e.objeto_id = busqueda.objeto_id)",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM temp.b_editados")
        .execute(&mut *tx)
        .await?;
    #[cfg(test)]
    PASADAS.set(PASADAS.get() + 1);
    Ok(())
}

/// Borra lo anotado de un chat (para «Borrar» un chat o un número: si no, quedan sus textos editados y reacciones).
pub async fn borrar_de_chat(pool: &SqlitePool, org: &str, chat_canal_id: &str) -> Resultado<()> {
    sqlx::query("DELETE FROM wa_cambios WHERE organizacion_id = ? AND chat_canal_id = ?")
        .bind(org)
        .bind(chat_canal_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Vuelve a dejar pendientes las ediciones y borrados de un chat (para «Restablecer»: sus mensajes se vuelven a
/// traer del buzón con el texto con que llegaron, y la próxima revisión les aplica otra vez lo que cambió).
pub async fn rehacer_de_chat(pool: &SqlitePool, org: &str, chat_canal_id: &str) -> Resultado<()> {
    sqlx::query(
        "UPDATE wa_cambios SET estado = 'pendiente', recibido = ?
         WHERE organizacion_id = ? AND chat_canal_id = ? AND tipo <> 'reaccion'",
    )
    .bind(ahora())
    .bind(org)
    .bind(chat_canal_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Una versión del texto de un mensaje editado.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Version {
    pub fecha: String,
    pub texto: String,
    /// La que se ve ahora.
    pub actual: bool,
}

/// Todas las versiones de un mensaje (id en `wa_mensajes`), de la primera a la que se ve ahora. Un mensaje que no
/// se editó tiene una sola.
pub async fn versiones(pool: &SqlitePool, org: &str, mensaje_id: &str) -> Resultado<Vec<Version>> {
    let fila: Option<(String, String, Option<String>, String, String)> = sqlx::query_as(
        "SELECT m.fecha, m.texto, m.texto_original, w.canal_id, m.canal_id
         FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id
         WHERE m.organizacion_id = ? AND m.id = ?",
    )
    .bind(org)
    .bind(mensaje_id)
    .fetch_optional(pool)
    .await?;
    let Some((fecha, texto, original, chat, canal_id)) = fila else {
        return Err(crate::Error::Datos("ese mensaje no está guardado".into()));
    };
    let Some(original) = original else {
        return Ok(vec![Version {
            fecha,
            texto,
            actual: true,
        }]);
    };
    let ediciones: Vec<(String, String)> = sqlx::query_as(
        "SELECT fecha, texto FROM wa_cambios
         WHERE organizacion_id = ? AND chat_canal_id = ? AND mensaje = ? AND tipo = 'editado' AND estado = 'aplicado'
         ORDER BY fecha, id",
    )
    .bind(org)
    .bind(&chat)
    .bind(&canal_id)
    .fetch_all(pool)
    .await?;
    let mut lista: Vec<Version> = std::iter::once((fecha, original))
        .chain(ediciones)
        .map(|(fecha, texto)| Version {
            fecha,
            texto,
            actual: false,
        })
        .collect();
    if let Some(ultima) = lista.last_mut() {
        ultima.actual = true;
    }
    Ok(lista)
}
