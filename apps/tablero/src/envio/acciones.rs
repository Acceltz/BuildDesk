//! Paso 4.6e, segunda parte: mandar stickers, editar y borrar «para todos» lo propio y reaccionar, del usuario y de
//! Claude por una regla. Todo detrás del mismo interruptor (APAGADO) y anotado en la auditoría; lo que sale queda en
//! la base como lo que llega (`wa_cambios`: editado, eliminado, reacción), así la pantalla y Claude lo ven igual.
//! Claude solo manda los stickers que el usuario dejó en la regla y solo corrige lo que él mismo mandó por ella.

use chrono::DateTime;
use sha2::{Digest, Sha256};
use whatsapp::ediciones::{self, Cambio, Tipo};
use whatsapp::motor::salida::{Salida, Salio};

use super::*;

/// WhatsApp deja editar lo propio hasta 15 minutos después de mandarlo...
pub const MINUTOS_EDITAR: i64 = 15;
/// ...y borrarlo para todos hasta 2 días después.
pub const DIAS_BORRAR: i64 = 2;
/// Las reacciones que se pueden mandar («» quita la que se puso).
pub const EMOJIS: [&str; 6] = ["👍", "❤️", "😂", "😮", "🙏", "✅"];
/// Un sticker de WhatsApp pesa poco; más que esto no es un sticker.
const STICKER_MAXIMO: usize = 1024 * 1024;

/// El mensaje al que se le hace algo, como lo conoce WhatsApp.
#[derive(Debug, sqlx::FromRow)]
struct Objetivo {
    jid: String,
    canal_id: String,
    mio: bool,
    remitente: String,
    fecha: String,
    tipo: String,
    texto: String,
    eliminado: bool,
}

/// Por el id del Tablero (lo que toca el usuario en la pantalla).
async fn objetivo_de_pantalla(pool: &SqlitePool, org: &str, mensaje_id: &str) -> Result<Objetivo> {
    let (jid, canal_id): (String, String) = sqlx::query_as(
        "SELECT w.canal_id, m.canal_id FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id
         WHERE m.organizacion_id = ? AND m.id = ?",
    )
    .bind(org)
    .bind(mensaje_id)
    .fetch_optional(pool)
    .await?
    .context("ese mensaje ya no está guardado")?;
    objetivo(pool, org, &jid, &canal_id).await
}

/// Por el chat y el id en WhatsApp: lo guardado en el chat o, si todavía no ha pasado, lo del buzón del motor.
async fn objetivo(pool: &SqlitePool, org: &str, jid: &str, canal_id: &str) -> Result<Objetivo> {
    // Borrado: marcado en el mensaje o con un aviso que todavía no se aplica.
    let o: Objetivo = sqlx::query_as(
        "SELECT ?2 AS jid, ?3 AS canal_id, mio, remitente, fecha, tipo, texto,
                eliminado OR EXISTS (SELECT 1 FROM wa_cambios c WHERE c.organizacion_id = ?1 AND c.chat_canal_id = ?2
                                     AND c.mensaje = ?3 AND c.tipo = 'eliminado' AND c.estado <> 'ignorado')
                    AS eliminado
         FROM (SELECT m.mio, m.remitente, m.fecha, m.tipo, m.texto, m.eliminado IS NOT NULL AS eliminado, 1 AS o
               FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id
               WHERE w.organizacion_id = ?1 AND w.canal_id = ?2 AND m.canal_id = ?3
               UNION ALL
               SELECT mio, remitente, fecha, COALESCE(medio_tipo, 'texto'), COALESCE(texto, ''), 0, 2
               FROM wa_motor_mensajes WHERE organizacion_id = ?1 AND chat_jid = ?2 AND id = ?3)
         ORDER BY o LIMIT 1",
    )
    .bind(org)
    .bind(jid)
    .bind(canal_id)
    .fetch_optional(pool)
    .await?
    .context("ese mensaje ya no está guardado")?;
    // Lo que vino de una exportación o de la copia del celular no siempre tiene el id de WhatsApp.
    if o.canal_id.contains(':') || jid.starts_with(whatsapp::importar::CHAT_IMPORTADO) {
        bail!("Ese mensaje vino de un chat exportado: WhatsApp no lo reconoce para cambiarlo.");
    }
    Ok(o)
}

/// Si pasó menos de `limite` desde `fecha`.
fn dentro_de(fecha: &str, limite: Duration) -> bool {
    DateTime::parse_from_rfc3339(fecha).is_ok_and(|f| Utc::now() - f.to_utc() <= limite)
}

fn puede_editar(o: &Objetivo) -> Result<()> {
    if !o.mio {
        bail!("Solo se puede editar lo que usted mandó.");
    }
    if o.eliminado {
        bail!("Ese mensaje ya se borró para todos.");
    }
    if o.tipo != "texto" {
        bail!("Solo se pueden editar mensajes de texto.");
    }
    if !dentro_de(&o.fecha, Duration::minutes(MINUTOS_EDITAR)) {
        bail!("WhatsApp solo deja editar un mensaje hasta {MINUTOS_EDITAR} minutos después de mandarlo.");
    }
    Ok(())
}

fn texto_nuevo<'a>(o: &Objetivo, texto: &'a str) -> Result<&'a str> {
    let texto = texto.trim();
    if texto.is_empty() {
        bail!("El texto nuevo está vacío (para quitarlo, bórrelo para todos).");
    }
    if texto.chars().count() > LARGO_MAXIMO {
        bail!("El mensaje es muy largo (hasta {LARGO_MAXIMO} letras).");
    }
    if texto == o.texto.trim() {
        bail!("El texto nuevo es igual al que ya tiene.");
    }
    Ok(texto)
}

fn listo_para_salir(config: &Config) -> Result<()> {
    permitido(config)?;
    if !config.whatsapp.motor {
        bail!("Para enviar, WhatsApp debe ir por el motor propio del Tablero (Configuración → WhatsApp).");
    }
    Ok(())
}

/// Lo que salió, a `wa_cambios` como si hubiera llegado (y aplicado ya): el chat lo muestra igual que lo que llega.
async fn como_lo_que_llega(
    pool: &SqlitePool,
    org: &str,
    o: &Objetivo,
    s: &Salio,
    tipo: Tipo,
    texto: &str,
) {
    let c = Cambio {
        chat: o.jid.clone(),
        id: s.id.clone(),
        mensaje: o.canal_id.clone(),
        tipo,
        texto: texto.to_string(),
        autor: s.numero.clone(),
        autor_alterno: None,
        mio: true,
        fecha: Utc::now(),
    };
    let r = match ediciones::anotar(pool, org, Some(&s.numero), &[c]).await {
        Ok(()) => ediciones::aplicar(pool, org).await,
        Err(e) => Err(e),
    };
    // Ya salió: si anotarlo falla, igual salió (la próxima revisión lo aplica si quedó anotado).
    if let Err(e) = r {
        warn!("Salió un {}, pero no se pudo anotar en el chat: {e}", tipo.nombre());
    }
}

/// Un .webp: empieza con «RIFF....WEBP».
fn es_webp(b: &[u8]) -> bool {
    b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP"
}

fn huella(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

// ---------------------------------------------------------------- lo que hace el usuario

/// Manda un sticker (.webp) a un chat, por su número (en un grupo con varios, `desde`).
pub async fn sticker<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    org: &str,
    salida: &S,
    chat_id: &str,
    webp: &[u8],
    desde: Option<&str>,
) -> Result<()> {
    listo_para_salir(config)?;
    if !es_webp(webp) || webp.len() > STICKER_MAXIMO {
        bail!("Eso no es un sticker (.webp de hasta 1 MB).");
    }
    let (jid, _) = chat(pool, org, chat_id).await?;
    salida.sticker(&jid, webp, desde).await?;
    anotar(pool, org, "usuario", "sticker_enviado", &format!("{chat_id} {}", huella(webp))).await;
    Ok(())
}

/// Edita un mensaje de texto que mandó el usuario (hasta 15 minutos después).
pub async fn editar<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    org: &str,
    salida: &S,
    mensaje_id: &str,
    texto: &str,
) -> Result<()> {
    listo_para_salir(config)?;
    let o = objetivo_de_pantalla(pool, org, mensaje_id).await?;
    puede_editar(&o)?;
    let texto = texto_nuevo(&o, texto)?;
    let s = salida.editar(&o.jid, &o.canal_id, texto, &o.remitente).await?;
    como_lo_que_llega(pool, org, &o, &s, Tipo::Editado, texto).await;
    anotar(pool, org, "usuario", "mensaje_editado", mensaje_id).await;
    Ok(())
}

/// Borra para todos un mensaje que mandó el usuario (hasta 2 días después). En el Tablero se conserva marcado.
pub async fn borrar<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    org: &str,
    salida: &S,
    mensaje_id: &str,
) -> Result<()> {
    listo_para_salir(config)?;
    let o = objetivo_de_pantalla(pool, org, mensaje_id).await?;
    if !o.mio {
        bail!("Solo se puede borrar para todos lo que usted mandó.");
    }
    if o.eliminado {
        bail!("Ese mensaje ya se borró para todos.");
    }
    if !dentro_de(&o.fecha, Duration::days(DIAS_BORRAR)) {
        bail!("WhatsApp solo deja borrar para todos hasta {DIAS_BORRAR} días después de mandarlo.");
    }
    let s = salida.borrar(&o.jid, &o.canal_id, &o.remitente).await?;
    como_lo_que_llega(pool, org, &o, &s, Tipo::Eliminado, "").await;
    anotar(pool, org, "usuario", "mensaje_borrado_para_todos", mensaje_id).await;
    Ok(())
}

/// Reacciona a un mensaje (de cualquiera) con uno de [`EMOJIS`]; vacío quita la reacción.
pub async fn reaccionar<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    org: &str,
    salida: &S,
    mensaje_id: &str,
    emoji: &str,
    desde: Option<&str>,
) -> Result<()> {
    listo_para_salir(config)?;
    if !emoji.is_empty() && !EMOJIS.contains(&emoji) {
        bail!("Esa reacción no está en la lista.");
    }
    let o = objetivo_de_pantalla(pool, org, mensaje_id).await?;
    if o.eliminado {
        bail!("Ese mensaje se borró para todos.");
    }
    let s = salida
        .reaccionar(&o.jid, &o.canal_id, o.mio, emoji, desde)
        .await?;
    como_lo_que_llega(pool, org, &o, &s, Tipo::Reaccion, emoji).await;
    anotar(pool, org, "usuario", "reaccion_enviada", mensaje_id).await;
    Ok(())
}

// ---------------------------------------------------------------- lo que hace Claude por una regla

/// El sticker que Claude escogió por su nombre, solo si el usuario lo dejó en la regla de ese chat.
pub async fn sticker_permitido(
    pool: &SqlitePool,
    org: &str,
    jid: &str,
    nombre: &str,
) -> Result<Vec<u8>> {
    let fila: Option<(String, Vec<u8>)> = sqlx::query_as(
        "SELECT huella, archivo FROM wa_reglas_stickers
         WHERE organizacion_id = ? AND chat_jid = ? AND LOWER(nombre) = LOWER(?)",
    )
    .bind(org)
    .bind(jid)
    .bind(nombre.trim())
    .fetch_optional(pool)
    .await?;
    match fila {
        Some((h, archivo)) if huella(&archivo) == h => Ok(archivo),
        Some(_) => bail!("el sticker «{nombre}» quedó dañado en la base"),
        None => bail!("el sticker «{nombre}» no está entre los que usted permitió en esta regla"),
    }
}

/// Manda un sticker de los permitidos en la regla del chat.
pub async fn sticker_por_regla<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    salida: &S,
    jid: &str,
    nombre: &str,
) -> Result<Salio> {
    listo_para_salir(config)?;
    let org = config.organizacion.id.as_str();
    let webp = match sticker_permitido(pool, org, jid, nombre).await {
        Ok(w) => w,
        Err(e) => {
            anotar(pool, org, "claude", "rechazado_por_envio", &format!("{jid} sticker: {e}")).await;
            return Err(e);
        }
    };
    let s = salida.sticker(jid, &webp, None).await?;
    anotar(pool, org, "claude", "sticker_por_regla", &format!("{jid} {}", s.id)).await;
    Ok(s)
}

/// Claude corrige un mensaje que él mismo mandó por la regla de ese chat, dentro de los 15 minutos. Nunca lo que
/// escribió el usuario ni lo de otros. La auditoría guarda qué decía y qué dice ahora. Devuelve lo que salió.
pub async fn corregir_por_regla<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    salida: &S,
    jid: &str,
    canal_id: &str,
    texto: &str,
) -> Result<Salio> {
    listo_para_salir(config)?;
    let org = config.organizacion.id.as_str();
    let revisar = async {
        let suyo: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM wa_claude_respuestas
                            WHERE organizacion_id = ? AND chat_jid = ? AND mensaje = ? AND decision = 'enviada')",
        )
        .bind(org)
        .bind(jid)
        .bind(canal_id)
        .fetch_one(pool)
        .await?;
        if !suyo {
            bail!("Claude solo puede corregir lo que él mismo mandó por esta regla");
        }
        let o = objetivo(pool, org, jid, canal_id).await?;
        puede_editar(&o)?;
        let nuevo = texto_nuevo(&o, texto)?.to_string();
        Ok((o, nuevo))
    };
    let (o, nuevo) = match revisar.await {
        Ok(x) => x,
        Err(e) => {
            anotar(pool, org, "claude", "rechazado_por_envio", &format!("{jid} {canal_id} corregir: {e}")).await;
            return Err(e);
        }
    };
    let s = salida.editar(jid, canal_id, &nuevo, &o.remitente).await?;
    como_lo_que_llega(pool, org, &o, &s, Tipo::Editado, &nuevo).await;
    anotar(
        pool,
        org,
        "claude",
        "correccion_por_regla",
        &format!("{jid} {canal_id}: antes «{}» → ahora «{nuevo}»", o.texto.trim()),
    )
    .await;
    Ok(s)
}
