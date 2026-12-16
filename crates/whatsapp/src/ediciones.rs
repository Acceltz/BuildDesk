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

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use nucleo::base::ahora;
use serde::Serialize;
use sqlx::SqlitePool;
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

fn iso(f: DateTime<Utc>) -> String {
    f.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Anota los avisos (lo repetido no se duplica). Lo propio queda con el número propio `propio` (el que lo
/// recibió), y en un grupo lo que hizo otro de los números propios también es propio, como en los mensajes.
pub async fn anotar(
    pool: &SqlitePool,
    org: &str,
    propio: Option<&str>,
    cambios: &[Cambio],
) -> Resultado<()> {
    if cambios.is_empty() {
        return Ok(());
    }
    let propios: BTreeSet<String> = sqlx::query_scalar(
        "SELECT numero FROM wa_cuentas WHERE organizacion_id = ? AND numero IS NOT NULL",
    )
    .bind(org)
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();
    let recibido = ahora();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    for c in cambios {
        let (autor, mio) = match (propio, c.mio) {
            (Some(p), true) => (p, true),
            _ => (
                c.autor.as_str(),
                c.mio || (c.chat.ends_with("@g.us") && propios.contains(&c.autor)),
            ),
        };
        // Una reacción no cambia el mensaje: se muestra sin más.
        let estado = if c.tipo == Tipo::Reaccion {
            "aplicado"
        } else {
            "pendiente"
        };
        sqlx::query(
            "INSERT OR IGNORE INTO wa_cambios (organizacion_id, chat_canal_id, id, mensaje, tipo, texto, autor, mio,
                 fecha, recibido, estado)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(org)
        .bind(&c.chat)
        .bind(&c.id)
        .bind(&c.mensaje)
        .bind(c.tipo.nombre())
        .bind(&c.texto)
        .bind(autor)
        .bind(mio)
        .bind(iso(c.fecha))
        .bind(&recibido)
        .bind(estado)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Aplica a los mensajes guardados los avisos pendientes cuyo mensaje ya llegó, del más viejo al más nuevo.
/// Devuelve cuántos aplicó o ignoró. Lo que sigue sin mensaje queda pendiente para la próxima vez.
pub async fn aplicar(pool: &SqlitePool, org: &str) -> Resultado<usize> {
    // chat, aviso, tipo, texto, autor, mío, fecha, mensaje, mensaje mío, remitente del mensaje, es grupo.
    type Fila = (
        String,
        String,
        String,
        String,
        String,
        bool,
        String,
        String,
        bool,
        String,
        bool,
    );
    let filas: Vec<Fila> = sqlx::query_as(
        "SELECT c.chat_canal_id, c.id, c.tipo, c.texto, c.autor, c.mio, c.fecha, m.id, m.mio, m.remitente, w.es_grupo
         FROM wa_cambios c
         JOIN wa_chats w ON w.organizacion_id = c.organizacion_id AND w.canal_id = c.chat_canal_id
         JOIN wa_mensajes m ON m.chat_id = w.id AND m.canal_id = c.mensaje
         WHERE c.organizacion_id = ? AND c.estado = 'pendiente'
         ORDER BY c.fecha, c.id",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    if filas.is_empty() {
        return Ok(0);
    }
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    for (chat, id, tipo, texto, autor, mio, fecha, mensaje, mensaje_mio, remitente, grupo) in &filas
    {
        let del_autor = mio == mensaje_mio && (*mensaje_mio || !grupo || autor == remitente);
        // En un grupo, un administrador también puede borrar para todos lo de otro.
        let vale = del_autor || (tipo == "eliminado" && *grupo);
        if vale && tipo == "editado" {
            // Una edición vieja que llega después de una más nueva queda como versión, sin pisar el texto.
            sqlx::query(
                "UPDATE wa_mensajes SET texto_original = COALESCE(texto_original, texto), texto = ?1, editado = ?2
                 WHERE id = ?3 AND (editado IS NULL OR editado <= ?2)",
            )
            .bind(texto)
            .bind(fecha)
            .bind(mensaje)
            .execute(&mut *tx)
            .await?;
        } else if vale {
            sqlx::query("UPDATE wa_mensajes SET eliminado = COALESCE(eliminado, ?) WHERE id = ?")
                .bind(fecha)
                .bind(mensaje)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query(
            "UPDATE wa_cambios SET estado = ? WHERE organizacion_id = ? AND chat_canal_id = ? AND id = ?",
        )
        .bind(if vale { "aplicado" } else { "ignorado" })
        .bind(org)
        .bind(chat)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        if !vale {
            tracing::warn!(
                "WhatsApp: llegó un aviso de {tipo} que no hizo el autor del mensaje; no se aplicó"
            );
        }
    }
    tx.commit().await?;
    Ok(filas.len())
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
