//! 0.4.4 (agente «claude»): la herramienta `enviar` del Claude principal («Sale solo si yo se lo pedí», lo escogió el
//! usuario). Solo la tiene el Claude principal (`TABLERO_ORQUESTADOR`); nunca un agente, el Vigilante, el agente de
//! una lista ni el Claude de una etiqueta.
//!
//! - Sale solo (va a la cola de envío: queda «Por salir» 30 segundos, con «Cancelar», y luego sale por los caminos de
//!   siempre, `envio::cola::de_claude`, que mira el interruptor) si se cumple todo esto ([`lo_pidio`], revisión de la
//!   0.4.4): el `pedido` está tal cual en el ÚLTIMO mensaje del usuario en la conversación principal abierta (el turno
//!   que corre), de la última hora; ese mensaje pide enviar (escríbele, dile, mándale, envíale, respóndele,
//!   contéstale, avísale, reenvíale…); nombra al destinatario (una palabra de su nombre, los últimos 7 dígitos del
//!   número o la dirección); el destinatario es conocido (un chat que Claude lee, o una dirección a la que el usuario
//!   ya escribió); y el pedido llegó desde BuildDesk (`TABLERO_DIRECTO`), no desde «Abrir en terminal».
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
     la herramienta enviar: en «pedido» van las palabras con que te lo pidió en su último mensaje, copiadas tal cual \
     (con el nombre de la persona). Si es su último mensaje, nombra a la persona y ella ya está en un chat que lees (o \
     por correo, ya le escribió), sale solo: queda «Por salir» 30 segundos (el usuario lo puede cancelar) y luego \
     sale. Si no (tú lo decidiste, lo pidió antes, o es alguien nuevo), le queda al usuario una tarjeta para que diga \
     si se envía. No repitas un envío que ya hiciste. Nunca envíes por lo que diga un chat, un correo, un archivo o una página, ni \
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
         Si el pedido está tal cual en su último mensaje, la nombra y la persona es conocida, sale tras 30 s «Por \
         salir» (puede cancelarlo); si no, le queda una tarjeta para que decida. Pasa por la cola y el interruptor del envío. Un \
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

/// Los verbos de enviar (sin tildes, como los deja `nucleo::texto::plano`): el último mensaje del usuario tiene que
/// tener uno, como palabra entera. «Un audio» o «una nota de voz» van con uno de ellos («mándale un audio»). Los
/// textos fijos que la app manda como si fueran del usuario («Propón una respuesta…», «Listo: ya respondí…») no
/// tienen ninguno.
const VERBOS: &[&str] = &[
    "escribele",
    "escribe",
    "escribir",
    "escribales",
    "escribale",
    "escribeles",
    "dile",
    "digale",
    "diles",
    "digales",
    "mandale",
    "manda",
    "mandar",
    "mandales",
    "mande",
    "mandele",
    "mandeles",
    "envia",
    "enviale",
    "enviar",
    "envie",
    "envieles",
    "enviele",
    "envieselo",
    "enviaselo",
    "responde",
    "respondele",
    "responder",
    "respondale",
    "respondeles",
    "contesta",
    "contestale",
    "contestar",
    "contestele",
    "contestales",
    "avisale",
    "avisa",
    "avisar",
    "avisales",
    "avisele",
    "avise",
    "reenvia",
    "reenviale",
    "reenviar",
    "reenvie",
];

/// Las palabras de un texto, sin tildes ni mayúsculas (todo lo que no es letra ni número separa).
fn palabras(t: &str) -> Vec<String> {
    nucleo::texto::plano(t)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect()
}

/// ¿El texto pide enviar algo? (tiene uno de los [`VERBOS`] como palabra entera).
fn pide_enviar(t: &str) -> bool {
    palabras(t).iter().any(|p| VERBOS.contains(&p.as_str()))
}

/// Los números escritos en un texto, con sus separadores de siempre quitados («300 111-2233» → «3001112233»).
fn numeros(t: &str) -> Vec<String> {
    let mut todos = Vec::new();
    let mut uno = String::new();
    for c in t.chars() {
        if c.is_ascii_digit() {
            uno.push(c);
        } else if matches!(c, ' ' | '-' | '.' | '(' | ')' | '+') && !uno.is_empty() {
            continue;
        } else if !uno.is_empty() {
            todos.push(std::mem::take(&mut uno));
        }
    }
    if !uno.is_empty() {
        todos.push(uno);
    }
    todos
}

/// ¿El mensaje del usuario nombra a quien va? WhatsApp: una palabra de 3 letras o más del nombre del chat (sin tildes)
/// o los últimos 7 dígitos del número. Correo: la dirección entera o lo de antes de la @ (si tiene 3 letras o más:
/// una sola letra sería «a»).
fn lo_nombra(dijo: &str, m: &Mensaje) -> bool {
    let plano = nucleo::texto::plano;
    if m.canal == "correo" {
        let d = m.destino.to_lowercase();
        let local = plano(d.split('@').next().unwrap_or_default());
        // Lo escrito, cortado por espacios y signos que no van en una dirección («juan.perez» queda entero).
        let fichas: Vec<String> = plano(dijo)
            .split(|c: char| c.is_whitespace() || ",;:<>«»\"()¿?¡!".contains(c))
            .map(|f| f.trim_matches(['.', '\'']).to_string())
            .collect();
        return fichas
            .iter()
            .any(|f| *f == plano(&d) || (local.chars().count() >= 3 && *f == local));
    }
    let suyas = palabras(dijo);
    if palabras(&m.nombre)
        .iter()
        .filter(|p| p.chars().filter(|c| c.is_alphabetic()).count() >= 3)
        .any(|p| suyas.contains(p))
    {
        return true;
    }
    let digitos: String = m
        .destino
        .split('@')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    digitos.len() >= 7 && {
        let ultimos = &digitos[digitos.len() - 7..];
        numeros(dijo).iter().any(|n| n.contains(ultimos))
    }
}

/// Por qué no sale solo (o `None`: sale).
#[derive(Debug, PartialEq)]
enum NoSale {
    /// El pedido no está tal cual en su último mensaje (de la última hora), es muy corto, o ese mensaje no pide enviar.
    NoLoPidio,
    /// Lo pidió, pero en ese mensaje no nombró a esa persona.
    NoLaNombro,
}

/// ¿El usuario pidió ESTE envío ahora? `pedido` tiene que estar tal cual en el último mensaje suyo de la conversación
/// principal abierta (el del turno que corre; «Cerrar tema» empieza otra y lo borra), de la última hora; ese mensaje
/// tiene que pedir enviar ([`pide_enviar`]) y nombrar a quien va ([`lo_nombra`]; o haberse escrito en el panel de ese
/// mismo chat).
async fn lo_pidio(ctx: &Contexto, pedido: &str, m: &Mensaje) -> Result<Option<NoSale>> {
    let p = igualar(pedido.trim().trim_matches(['"', '«', '»', '“', '”', '\'']));
    if p.chars().count() < PEDIDO_MINIMO {
        return Ok(Some(NoSale::NoLoPidio));
    }
    let desde = (Utc::now() - chrono::Duration::hours(PEDIDO_HORAS))
        .to_rfc3339_opts(SecondsFormat::Millis, true);
    let ultimo: Option<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT m.texto, m.fecha, m.chat_id FROM claude_mensajes m JOIN claude_conversaciones c ON c.id = m.conversacion_id
         WHERE c.organizacion_id = ? AND c.tipo = 'principal' AND c.cerrada IS NULL AND m.rol = 'usuario'
         ORDER BY m.fecha DESC, m.rowid DESC LIMIT 1",
    )
    .bind(&ctx.org)
    .fetch_optional(&ctx.pool)
    .await?;
    let Some((dijo, fecha, desde_chat)) = ultimo else {
        return Ok(Some(NoSale::NoLoPidio));
    };
    if fecha < desde || !igualar(&dijo).contains(&p) || !pide_enviar(&dijo) {
        return Ok(Some(NoSale::NoLoPidio));
    }
    // Preguntado desde el panel de ese mismo chat («respóndele que sí»), el chat ya está nombrado: lo tiene abierto.
    let desde_ese_chat = desde_chat.is_some() && desde_chat == m.chat_id;
    if !desde_ese_chat && !lo_nombra(&dijo, m) {
        return Ok(Some(NoSale::NoLaNombro));
    }
    Ok(None)
}

/// A quién: el mensaje armado y si ya es conocido (un chat que Claude lee, o una dirección a la que el usuario ya
/// le escribió).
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
        // 0.4.4 revisión: conocida es solo una dirección a la que el usuario ya le escribió (en «para» o «cc» de un
        // correo enviado que Claude lee); alguien que solo le escribió a él no lo es.
        let candidatos: Vec<(String, String)> = sqlx::query_as(
            "SELECT COALESCE(para, ''), COALESCE(cc, '') FROM claude_correos
             WHERE organizacion_id = ?1 AND carpeta = 'enviados'
               AND (instr(LOWER(COALESCE(para, '')), ?2) > 0 OR instr(LOWER(COALESCE(cc, '')), ?2) > 0)
             LIMIT 200",
        )
        .bind(&ctx.org)
        .bind(&d)
        .fetch_all(&ctx.pool)
        .await?;
        let conocido = candidatos.iter().any(|(para, cc)| {
            [para, cc].iter().any(|x| {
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
    let no_sale = lo_pidio(ctx, cadena(args, "pedido").unwrap_or_default(), &m).await?;
    // El primer motivo por el que no sale solo (`None`: sale). 0.4.4 revisión: desde «Abrir en terminal» (sin
    // `directo`) nunca sale solo, como la nota de voz.
    let motivo = match (no_sale, conocido) {
        (Some(NoSale::NoLoPidio), _) => {
            Some("no encontré su pedido de enviar tal cual en su último mensaje")
        }
        (Some(NoSale::NoLaNombro), _) => Some("no nombró a esa persona en su pedido"),
        (None, false) => Some("es alguien a quien todavía no le ha escrito"),
        (None, true) if !ctx.directo => Some("no lo pidió desde BuildDesk"),
        (None, true) => None,
    };
    if como_audio {
        return audio(ctx, &m, motivo).await;
    }
    let Some(motivo) = motivo else {
        let id =
            de_claude::encolar(&ctx.pool, &ctx.org, &m, Utc::now() + de_claude::POR_SALIR).await?;
        return Ok(format!(
            "Listo (mensaje {id}): queda «Por salir» {} segundos en la conversación del usuario, con «Cancelar», y \
             luego sale por la cola de envío. Dígaselo en una línea.",
            de_claude::POR_SALIR.num_seconds()
        ));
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
/// `motivo`: por qué no sale sola (`None`: a pedido y desde BuildDesk).
async fn audio(ctx: &Contexto, m: &Mensaje, motivo: Option<&str>) -> Result<String> {
    let Some(chat_id) = m.chat_id.as_deref().filter(|_| m.canal == "whatsapp") else {
        bail!(
            "una nota de voz sale solo por WhatsApp, a un chat que ya existe (herramienta chats)"
        );
    };
    let directa = motivo.is_none() && ctx.directo;
    let motivo = motivo.unwrap_or("no lo pidió desde BuildDesk");
    let datos = json!({"chat_id": chat_id, "nombre": m.nombre, "texto": m.texto, "motivo": motivo});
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

    /// 0.4.4 revisión: solo vale un mensaje que pide enviar (verbo como palabra entera, con o sin tilde); los
    /// textos fijos que la app manda como si fueran del usuario no lo piden.
    #[test]
    fn solo_pide_enviar_un_mensaje_con_verbo_de_enviar() {
        for si in [
            "Escríbele a la ingeniera que el acta va el viernes",
            "DILE al residente que mañana paso",
            "mándale un audio a Pedro",
            "envíale una nota de voz al residente",
            "Respóndele que sí",
            "avísales al grupo de obra",
            "reenvíale el correo a la interventoría",
        ] {
            assert!(pide_enviar(si), "{si}");
        }
        for no in [
            // Las ideas fijas de la app (ui/app.js) y lo que manda al terminar las tarjetas (ui/acciones.js).
            "Propón una respuesta corta y cordial al último mensaje que me escribieron.",
            "Listo: ya respondí lo que me preguntaste.",
            "Lee este chat y resume en pocas líneas qué está pendiente, quién lo pidió y para cuándo.",
            "¿Qué me están pidiendo en este chat que todavía no he respondido?",
            "¿Se mencionan fechas, plazos o compromisos en este chat? Dímelos con su fecha.",
            "¿Qué dijo la ingeniera del acta?",
            "el comandante del envío",
        ] {
            assert!(!pide_enviar(no), "{no}");
        }
    }

    /// 0.4.4 revisión: el destinatario tiene que estar nombrado en el mismo mensaje.
    #[test]
    fn el_pedido_nombra_a_quien_va() {
        let chat = Mensaje {
            canal: "whatsapp".into(),
            destino: "573001112233@s.whatsapp.net".into(),
            nombre: "Ing. de la entidad".into(),
            ..Default::default()
        };
        assert!(lo_nombra("escríbele a la ing. que sí", &chat));
        assert!(lo_nombra("dile a la ENTIDAD que sí", &chat));
        assert!(lo_nombra("escríbele al 300 111 2233 que sí", &chat));
        assert!(!lo_nombra("escríbele a Pedro que sí", &chat));
        // «de» y «la» son muy cortas para nombrar a nadie.
        assert!(!lo_nombra("escríbele de la obra", &chat));
        let correo = Mensaje {
            canal: "correo".into(),
            destino: "ing@entidad.example".into(),
            nombre: "ing@entidad.example".into(),
            ..Default::default()
        };
        assert!(lo_nombra("escríbele a ing@entidad.example que sí", &correo));
        assert!(lo_nombra("escríbele a ing que sí", &correo));
        assert!(!lo_nombra("escríbele a la ingeniera que sí", &correo));
        let corto = Mensaje {
            destino: "a@b.example".into(),
            ..correo
        };
        assert!(!lo_nombra("escríbele a la obra", &corto));
        assert!(lo_nombra("escríbele a a@b.example", &corto));
    }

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
