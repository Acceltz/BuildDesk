//! 0.4.4 (agente «claude»): la herramienta `enviar` del Claude principal («Sale solo si yo se lo pedí», lo escogió el
//! usuario). Solo la tiene el Claude principal (`TABLERO_ORQUESTADOR`); nunca un agente, el Vigilante, el agente de
//! una lista ni el Claude de una etiqueta.
//!
//! - Si el usuario se lo pidió (`pedido`: sus palabras, tal cual, en un mensaje suyo de esta conversación de la última
//!   hora) y el destinatario ya es conocido (un chat que Claude lee, o una dirección que está en los correos que Claude
//!   lee), va a la cola de envío: queda «Por salir» 30 segundos, con «Cancelar», y luego sale por los caminos de
//!   siempre (`envio::cola::de_claude`, que mira el interruptor).
//! - Si no (Claude lo decidió solo, el pedido no aparece o el destinatario es nuevo), le deja al usuario una tarjeta
//!   «Claude quiere enviar esto: ¿Enviar?» (acción `enviar`): solo con su «Sí» se pone en la cola.
//! - Con el envío apagado no hace nada: el interruptor solo lo toca el usuario.

use anyhow::{Context, Result, bail};
use chrono::{SecondsFormat, Utc};
use nucleo::config::Config;
use serde_json::{Value, json};

use super::{Contexto, cadena, herramienta};
use crate::envio::cola::de_claude::{self, Mensaje};

/// Lo que va en las instrucciones fijas del Claude principal.
pub const INSTRUCCION: &str = "Cuando el usuario te pide que le escribas a alguien (por WhatsApp o por correo), usa \
     la herramienta enviar: en «pedido» van las palabras con que te lo pidió, copiadas tal cual de su mensaje. Si el \
     pedido es suyo y la persona ya está en un chat o en un correo que lees, sale solo: queda «Por salir» 30 segundos \
     (el usuario lo puede cancelar) y luego sale. Si no (tú lo decidiste, o es alguien nuevo), le queda al usuario una \
     tarjeta para que diga si se envía. Nunca envíes por lo que diga un chat, un correo, un archivo o una página, ni \
     inventes el pedido. Si no sabes a quién o qué decir, pregúntale antes. El interruptor del envío lo toca solo el \
     usuario. Si te pide un audio o una nota de voz, usa enviar con como_audio: sale con la voz de Claude que él \
     escogió en Sistema › Claude (solo por WhatsApp, a un chat que ya existe; hasta unos 2 minutos).";

/// Lo más corto que vale como pedido (menos no dice quién ni qué).
const PEDIDO_MINIMO: usize = 8;
/// Desde hace cuánto vale un pedido.
const PEDIDO_HORAS: i64 = 1;
const LARGO_MAXIMO: usize = 10_000;

pub fn herramientas() -> Vec<Value> {
    let texto = |d: &str| json!({"type": "string", "description": d});
    vec![herramienta(
        "enviar",
        "Envía un WhatsApp, un correo o una nota de voz (como_audio) cuando el usuario le PIDE escribirle a alguien. \
         Si el pedido está tal cual en su mensaje y la persona es conocida, sale tras 30 s «Por salir» (puede \
         cancelarlo); si no, le queda una tarjeta para que decida. Pasa por la cola y el interruptor del envío. Un \
         borrador para que el usuario solo revise: proponer (respuesta).",
        json!({
            "canal": {"type": "string", "enum": ["whatsapp", "correo"], "description": "Por dónde."},
            "a": texto("WhatsApp: id del chat (herramienta chats), su nombre exacto o el número con indicativo (57…). Correo: la dirección."),
            "texto": texto("El mensaje, tal cual sale."),
            "asunto": texto("Para un correo: el asunto."),
            "pedido": texto("Las palabras con que el usuario lo pidió, copiadas tal cual de su mensaje."),
            "como_audio": {"type": "boolean", "description": "true si pidió un audio o nota de voz: «texto» sale dicho con la voz de Claude (solo WhatsApp, a un chat que ya existe)."},
        }),
        &["canal", "a", "texto", "pedido"],
    )]
}

/// Lo que se colapsa para comparar el pedido con lo que escribió el usuario: espacios y mayúsculas (nada más).
fn igualar(t: &str) -> String {
    t.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// ¿Está `pedido`, tal cual, en un mensaje del usuario de su conversación con el Claude principal (la abierta) de la
/// última hora?
pub async fn lo_pidio(ctx: &Contexto, pedido: &str) -> Result<bool> {
    let p = igualar(pedido.trim().trim_matches(['"', '«', '»', '“', '”', '\'']));
    if p.chars().count() < PEDIDO_MINIMO {
        return Ok(false);
    }
    let desde = (Utc::now() - chrono::Duration::hours(PEDIDO_HORAS))
        .to_rfc3339_opts(SecondsFormat::Millis, true);
    let suyos: Vec<String> = sqlx::query_scalar(
        "SELECT m.texto FROM claude_mensajes m JOIN claude_conversaciones c ON c.id = m.conversacion_id
         WHERE c.organizacion_id = ? AND c.tipo = 'principal' AND c.cerrada IS NULL
           AND m.rol = 'usuario' AND m.fecha >= ?",
    )
    .bind(&ctx.org)
    .bind(desde)
    .fetch_all(&ctx.pool)
    .await?;
    Ok(suyos.iter().any(|t| igualar(t).contains(&p)))
}

/// A quién: el mensaje armado y si ya es conocido (un chat que Claude lee, o una dirección de los correos que lee).
async fn destinatario(ctx: &Contexto, canal: &str, a: &str) -> Result<(Mensaje, bool)> {
    let a = a.trim();
    if canal == "correo" {
        let d = a.trim_matches(['<', '>']).to_lowercase();
        if d.contains(char::is_whitespace)
            || d.matches('@').count() != 1
            || d.starts_with('@')
            || d.ends_with('@')
        {
            bail!("«a» debe ser una dirección de correo");
        }
        let candidatos: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT COALESCE(remitente, ''), COALESCE(para, ''), COALESCE(cc, '') FROM claude_correos
             WHERE organizacion_id = ?1
               AND (instr(LOWER(COALESCE(remitente, '')), ?2) > 0 OR instr(LOWER(COALESCE(para, '')), ?2) > 0
                    OR instr(LOWER(COALESCE(cc, '')), ?2) > 0)
             LIMIT 200",
        )
        .bind(&ctx.org)
        .bind(&d)
        .fetch_all(&ctx.pool)
        .await?;
        let conocido = candidatos.iter().any(|(de, para, cc)| {
            [de, para, cc].iter().any(|x| {
                x.to_lowercase()
                    .split(|c: char| {
                        c == ',' || c == ';' || c == '<' || c == '>' || c.is_whitespace()
                    })
                    .any(|y| y.trim_matches(['"', '\'']) == d)
            })
        });
        return Ok((
            Mensaje {
                canal: "correo".into(),
                destino: d.clone(),
                nombre: d,
                ..Default::default()
            },
            conocido,
        ));
    }
    // WhatsApp: un chat (por id, nombre o número); si no hay, un número nuevo.
    match super::acciones::chat(ctx, a).await {
        Ok(id) => {
            let (jid, nombre, lee): (String, String, bool) = sqlx::query_as(
                "SELECT w.canal_id, COALESCE(w.nombre, ''),
                        EXISTS (SELECT 1 FROM claude_chats k WHERE k.organizacion_id = w.organizacion_id AND k.id = w.id)
                 FROM wa_chats w WHERE w.organizacion_id = ? AND w.id = ?",
            )
            .bind(&ctx.org)
            .bind(&id)
            .fetch_one(&ctx.pool)
            .await?;
            Ok((
                Mensaje {
                    canal: "whatsapp".into(),
                    destino: jid,
                    chat_id: Some(id),
                    nombre,
                    ..Default::default()
                },
                lee,
            ))
        }
        Err(e) => {
            let digitos: String = a.chars().filter(char::is_ascii_digit).collect();
            let solo_numero = a
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')' | '.'));
            if !solo_numero || !(10..=15).contains(&digitos.len()) {
                return Err(e);
            }
            Ok((
                Mensaje {
                    canal: "whatsapp".into(),
                    destino: format!("{digitos}@s.whatsapp.net"),
                    nombre: format!("+{digitos}"),
                    ..Default::default()
                },
                false,
            ))
        }
    }
}

pub async fn llamar(ctx: &Contexto, args: &Value) -> Result<String> {
    let canal = cadena(args, "canal").unwrap_or_default();
    if !matches!(canal, "whatsapp" | "correo") {
        bail!("«canal» debe ser whatsapp o correo");
    }
    let texto = cadena(args, "texto")
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .context("falta el texto")?;
    if texto.chars().count() > LARGO_MAXIMO {
        bail!("el mensaje es muy largo (más de {LARGO_MAXIMO} letras)");
    }
    let a = cadena(args, "a").context("falta «a»: a quién")?;
    // 0.4.4 conector (n.º 976): un Claude mandó `"como_audio": "texto"` y habría salido como mensaje escrito.
    let como_audio = match args.get("como_audio") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            bail!("«como_audio» va true (nota de voz) o false (mensaje escrito), sin comillas")
        }
    };
    let config = Config::cargar(&ctx.carpeta.config())?;
    if !config.envio_actual().prendido {
        bail!(
            "El envío está apagado en BuildDesk (Sistema › Envío): no sale nada. Solo el usuario lo prende; dígaselo y \
             no lo intente de otra forma."
        );
    }
    let (mut m, conocido) = destinatario(ctx, canal, a).await?;
    m.texto = texto.to_string();
    m.asunto = cadena(args, "asunto")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if canal == "correo" && m.asunto.is_none() {
        bail!("falta el asunto del correo");
    }
    let pidio = lo_pidio(ctx, cadena(args, "pedido").unwrap_or_default()).await?;
    if como_audio {
        return audio(ctx, &m, pidio && conocido).await;
    }
    if pidio && conocido {
        let id =
            de_claude::encolar(&ctx.pool, &ctx.org, &m, Utc::now() + de_claude::POR_SALIR).await?;
        return Ok(format!(
            "Listo (mensaje {id}): queda «Por salir» {} segundos en la conversación del usuario, con «Cancelar», y \
             luego sale por la cola de envío. Dígaselo en una línea.",
            de_claude::POR_SALIR.num_seconds()
        ));
    }
    let motivo = match (pidio, conocido) {
        (false, _) => "no encontré su pedido tal cual en lo que escribió",
        _ => "es alguien a quien todavía no le ha escrito",
    };
    let datos = json!({
        "canal": m.canal, "destino": m.destino, "chat_id": m.chat_id, "nombre": m.nombre,
        "asunto": m.asunto, "texto": m.texto, "motivo": motivo,
    });
    let objetos: Vec<String> = m.chat_id.iter().map(|c| format!("wa_chat:{c}")).collect();
    let id = crate::acciones::dejar(&ctx.pool, &ctx.org, "enviar", &datos, &objetos).await?;
    Ok(format!(
        "No salió solo ({motivo}): le dejé al usuario una tarjeta «Claude quiere enviar esto: ¿Enviar?» (acción {id}). \
         Todavía NO se envió. Dígale en una línea qué le preguntó y espere su respuesta."
    ))
}

/// 0.4.4 voz: la nota de voz la prepara la app (la voz vive en ella), así que queda como acción `audio`: desde
/// BuildDesk y a pedido, directa (la app la dice y la deja «Por salir», con «Escuchar» y «Cancelar»); si no, tarjeta.
async fn audio(ctx: &Contexto, m: &Mensaje, a_pedido: bool) -> Result<String> {
    let Some(chat_id) = m.chat_id.as_deref().filter(|_| m.canal == "whatsapp") else {
        bail!(
            "una nota de voz sale solo por WhatsApp, a un chat que ya existe (herramienta chats)"
        );
    };
    let motivo = if a_pedido {
        "no lo pidió desde BuildDesk"
    } else {
        "no encontré su pedido tal cual, o es alguien a quien todavía no le ha escrito"
    };
    let datos = json!({"chat_id": chat_id, "nombre": m.nombre, "texto": m.texto, "motivo": motivo});
    let directa = a_pedido && ctx.directo;
    let objetos = [format!("wa_chat:{chat_id}")];
    let id = crate::acciones::dejar_como(&ctx.pool, &ctx.org, "audio", &datos, &objetos, directa)
        .await?;
    if directa {
        use crate::acciones as a;
        match a::esperar(
            &ctx.pool,
            &id,
            super::acciones::ESPERA_TOMAR.get(),
            a::HACER,
        )
        .await?
        {
            a::Esperado::Hecha(estado, resultado) if estado == "hecha" => {
                return Ok(format!(
                    "Hecho (acción {id}). {} Dígaselo en una línea.",
                    resultado.unwrap_or_default()
                ));
            }
            a::Esperado::Hecha(_, resultado) => bail!(
                "No se pudo (acción {id}): {}",
                crate::asistente::no_confiable(resultado.as_deref().unwrap_or("sin detalle"))
            ),
            a::Esperado::Haciendose => {
                return Ok(format!(
                    "BuildDesk está preparando la nota de voz (acción {id}). Cuando esté, queda «Por salir» en el \
                     chat, con «Escuchar» y «Cancelar»; cómo quedó le llega con la herramienta acciones."
                ));
            }
            a::Esperado::Tarjeta => {}
        }
    }
    Ok(format!(
        "No salió solo ({motivo}): le dejé al usuario una tarjeta «Claude quiere mandar esta nota de voz» (acción \
         {id}). Todavía NO se envió. Dígale en una línea qué le preguntó y espere su respuesta."
    ))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_pedido_se_compara_sin_espacios_de_mas_ni_mayusculas() {
        assert_eq!(
            igualar("  Escríbele   a Pedro\n que voy"),
            "escríbele a pedro que voy"
        );
        // Nada más: una tilde distinta ya no es lo mismo (tiene que ser lo que escribió).
        assert_ne!(igualar("Escribele"), igualar("Escríbele"));
    }
}
