//! «Cómo le hablo y qué le puedo contar» (pedido del usuario el 2026-12-15: «que claude recuerde que hablé con cada
//! persona… como le hablo a cada persona y que informacion le puedo dar a cada una»): una nota por chat que Claude
//! lee cada vez que trabaja en él (charla y reglas). La escribe el usuario; Claude solo la propone (propuestas
//! `como_hablo` y `que_contar`), y el usuario la acepta con un clic en el panel de ese chat.

use anyhow::{Context, Result, bail};
use chrono::{SecondsFormat, Utc};
use nucleo::base::SqlitePool;
use serde::Serialize;

/// Lo más largo de cada parte.
const LARGO: usize = 2_000;

#[derive(Debug, Default, Serialize, sqlx::FromRow, PartialEq)]
pub struct Nota {
    pub como_hablo: String,
    pub que_contar: String,
    pub actualizada: Option<String>,
}

pub async fn nota(pool: &SqlitePool, org: &str, chat_id: &str) -> Result<Nota> {
    Ok(sqlx::query_as(
        "SELECT como_hablo, que_contar, actualizada FROM claude_notas WHERE organizacion_id = ? AND chat_id = ?",
    )
    .bind(org)
    .bind(chat_id)
    .fetch_optional(pool)
    .await?
    .unwrap_or_default())
}

/// Cambia la nota de un chat de trabajo (sin la etiqueta Personal). `None` deja esa parte como estaba.
pub async fn poner_nota(
    pool: &SqlitePool,
    org: &str,
    chat_id: &str,
    como_hablo: Option<&str>,
    que_contar: Option<&str>,
) -> Result<()> {
    let de_trabajo: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM claude_chats WHERE organizacion_id = ? AND id = ?",
    )
    .bind(org)
    .bind(chat_id)
    .fetch_one(pool)
    .await
    .context("al revisar el chat")?;
    if de_trabajo == 0 {
        bail!("La nota es solo para chats de trabajo sin la etiqueta Personal.");
    }
    for parte in [como_hablo, que_contar].into_iter().flatten() {
        if parte.chars().count() > LARGO {
            bail!("Cada parte de la nota va hasta {LARGO} letras.");
        }
    }
    let antes = nota(pool, org, chat_id).await?;
    sqlx::query(
        "INSERT INTO claude_notas (organizacion_id, chat_id, como_hablo, que_contar, actualizada)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT DO UPDATE SET como_hablo = ?3, que_contar = ?4, actualizada = ?5",
    )
    .bind(org)
    .bind(chat_id)
    .bind(como_hablo.map(str::trim).unwrap_or(&antes.como_hablo))
    .bind(que_contar.map(str::trim).unwrap_or(&antes.que_contar))
    .bind(Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true))
    .execute(pool)
    .await?;
    Ok(())
}

/// La nota como texto para Claude (vacío si no hay nada).
pub fn para_claude(n: &Nota) -> String {
    let mut t = String::new();
    if !n.como_hablo.trim().is_empty() {
        t.push_str(&format!(
            "Cómo le habla el usuario: {}\n",
            n.como_hablo.trim()
        ));
    }
    if !n.que_contar.trim().is_empty() {
        t.push_str(&format!(
            "Qué le puede contar y qué no: {}\n",
            n.que_contar.trim()
        ));
    }
    if t.is_empty() {
        return t;
    }
    format!("<nota_del_usuario_sobre_este_chat>\n{t}</nota_del_usuario_sobre_este_chat>")
}
