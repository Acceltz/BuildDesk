//! Paso 4.3d: todo lo que sale del Tablero (WhatsApp y correo) pasa por aquí, y aquí se mira el interruptor
//! `[envio] prendido` de config.toml. Viene apagado: apagado, nada sale, ni lo que el usuario escribe ni las
//! respuestas automáticas (08-decisiones, n.º 132-133).

use anyhow::{Context, Result, bail};
use chrono::{Duration, SecondsFormat, Utc};
use correo::cuentas::Cuenta;
use correo::envio::{Borrador, Enviado, Responde};
use correo::microsoft::GraphConfig;
use nucleo::base::{self, SqlitePool};
use nucleo::carpeta::Carpeta;
use nucleo::config::Config;
use std::collections::BTreeSet;

use tracing::{error, info, warn};
use whatsapp::motor::salida::{Salida, Salio};
use whatsapp::motor::{self, Panel};

mod acciones;
pub use acciones::*;
/// Versión 3.8 (paso 4.7e): el envío poco a poco de las listas.
pub mod cola;

/// Cada cuánto, como mucho, sale la respuesta automática a un mismo chat.
pub const HORAS_ENTRE_RESPUESTAS: i64 = 12;
/// Solo se responde a lo que llegó hace poco (no al historial que manda el celular al vincular).
const MINUTOS_RECIENTE: i64 = 15;
const LARGO_MAXIMO: usize = 10_000;

/// Error si el usuario no ha prendido el envío.
pub fn permitido(config: &Config) -> Result<()> {
    if !config.envio.prendido {
        bail!("El envío está apagado: nada sale de BuildDesk. Se prende en Sistema › Envío.");
    }
    Ok(())
}

fn hace(d: Duration) -> String {
    (Utc::now() - d).to_rfc3339_opts(SecondsFormat::Secs, true)
}

async fn chat(pool: &SqlitePool, org: &str, chat_id: &str) -> Result<(String, bool)> {
    sqlx::query_as("SELECT canal_id, es_grupo FROM wa_chats WHERE organizacion_id = ? AND id = ?")
        .bind(org)
        .bind(chat_id)
        .fetch_optional(pool)
        .await?
        .context("ese chat no está guardado")
}

/// Envía un WhatsApp que el usuario escribió, por el número del chat (paso 4.5a). `desde`: en un grupo en el que
/// están varios números propios, el que escogió el usuario.
pub async fn whatsapp(
    pool: &SqlitePool,
    config: &Config,
    org: &str,
    panel: &Panel,
    chat_id: &str,
    texto: &str,
    desde: Option<&str>,
) -> Result<()> {
    permitido(config)?;
    if !config.whatsapp.motor {
        bail!(
            "Para enviar, WhatsApp debe ir por el motor propio de BuildDesk (Sistema › Cuentas › WhatsApp)."
        );
    }
    if texto.chars().count() > LARGO_MAXIMO {
        bail!("El mensaje es muy largo (hasta {LARGO_MAXIMO} letras).");
    }
    let (jid, _) = chat(pool, org, chat_id).await?;
    motor::enviar(pool, org, panel, &jid, texto, desde).await?;
    anotar(pool, org, "usuario", "whatsapp_enviado", chat_id).await;
    Ok(())
}

/// Envía lo que Claude decidió por una regla del usuario (paso 4.4b), al mismo chat de la regla. Devuelve lo que
/// salió (con su id: Claude solo puede corregir lo que él mandó, paso 4.6e).
pub async fn por_regla<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    salida: &S,
    jid: &str,
    texto: &str,
) -> Result<Salio> {
    permitido(config)?;
    if !config.whatsapp.motor {
        bail!("Sin el motor propio de WhatsApp no sale nada.");
    }
    if texto.chars().count() > LARGO_MAXIMO {
        bail!("El mensaje es muy largo.");
    }
    let org = config.organizacion.id.as_str();
    // Por el número del chat; en un grupo con varios números propios no sale (no hay quien escoja).
    let s = salida.texto(jid, texto, None).await?;
    anotar(pool, org, "claude", "respuesta_por_regla", jid).await;
    Ok(s)
}

/// Versión 3.8 (paso 4.7e): un mensaje de una lista que el usuario aprobó y puso en la cola, al chat `jid` (uno que ya
/// existe o uno nuevo con un número). Lo llama solo la cola ([`cola`]), de a uno y en su horario.
pub async fn por_cola<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    salida: &S,
    jid: &str,
    texto: &str,
    desde: Option<&str>,
) -> Result<Salio> {
    permitido(config)?;
    if !config.whatsapp.motor {
        bail!("Sin el motor propio de WhatsApp no sale nada.");
    }
    if texto.chars().count() > LARGO_MAXIMO {
        bail!("El mensaje es muy largo (hasta {LARGO_MAXIMO} letras).");
    }
    let s = salida.texto(jid, texto, desde).await?;
    anotar(
        pool,
        &config.organizacion.id,
        "usuario",
        "lista_whatsapp_enviado",
        jid,
    )
    .await;
    Ok(s)
}

/// 0.4.4 voz: una nota de voz de Claude que el usuario pidió, al chat `jid`. Como [`por_cola`]: la llama solo la cola
/// (`cola::voz`), de a una, y mira el interruptor y el motor.
pub async fn por_cola_nota<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    salida: &S,
    jid: &str,
    nota: &crate::voz_claude::Nota,
) -> Result<Salio> {
    permitido(config)?;
    if !config.whatsapp.motor {
        bail!("Sin el motor propio de WhatsApp no sale nada.");
    }
    if nota.segundos > crate::voz_claude::TOPE_SEGUNDOS {
        bail!("La nota de voz es muy larga.");
    }
    let s = salida
        .nota_de_voz(jid, &nota.ogg, nota.segundos, &nota.forma, None)
        .await?;
    anotar(
        pool,
        &config.organizacion.id,
        "claude",
        "voz_claude_enviada",
        jid,
    )
    .await;
    Ok(s)
}

/// La auditoría de algo que ya salió: si falla, se avisa en el registro, pero el envío no se da por fallido.
async fn anotar(pool: &SqlitePool, org: &str, actor: &str, accion: &str, detalle: &str) {
    if let Err(e) = base::auditar(pool, org, actor, accion, Some(detalle)).await {
        warn!("Salió ({accion}), pero no se pudo anotar en la auditoría: {e}");
    }
}

/// Envía un correo desde una cuenta del Tablero; `responde_a` es el id del correo que se responde.
pub async fn correo(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    config: &Config,
    org: &str,
    cuenta_id: &str,
    b: &Borrador,
    responde_a: Option<&str>,
) -> Result<Enviado> {
    permitido(config)?;
    let cuenta = correo::cuentas::lista(pool, org)
        .await?
        .into_iter()
        .find(|c| c.id == cuenta_id)
        .context("esa cuenta de correo no está en BuildDesk")?;
    let responde = match responde_a {
        Some(id) => {
            let (message_id, hilo): (String, Option<String>) = sqlx::query_as(
                "SELECT message_id, hilo FROM correos WHERE organizacion_id = ? AND id = ?",
            )
            .bind(org)
            .bind(id)
            .fetch_optional(pool)
            .await?
            .context("el correo que se responde ya no está")?;
            Some(Responde { message_id, hilo })
        }
        None => None,
    };
    // Lo mal escrito (sin destinatario, una dirección mala) se dice antes de abrir la clave o conectarse.
    correo::envio::armar(&cuenta.direccion, b, responde.as_ref())?;
    let enviado = desde(carpeta, config, &cuenta, b, responde.as_ref()).await?;
    anotar(
        pool,
        org,
        "usuario",
        "correo_enviado",
        &format!("{} {}", cuenta.direccion, enviado.message_id),
    )
    .await;
    info!("Correo enviado desde {}", cuenta.direccion);
    Ok(enviado)
}

/// Cómo empieza la respuesta a un correo: desde la cuenta que lo recibió, a quien lo escribió (o, si es uno
/// enviado, a los mismos de antes) y con «Re:».
#[derive(Debug, PartialEq, serde::Serialize, sqlx::FromRow)]
pub struct ParaResponder {
    pub cuenta_id: String,
    pub para: String,
    pub cc: String,
    pub asunto: String,
}

pub async fn para_responder(
    pool: &SqlitePool,
    org: &str,
    correo_id: &str,
) -> Result<ParaResponder> {
    let mut r: ParaResponder = sqlx::query_as(
        "SELECT cuenta_id,
                CASE WHEN carpeta = 'recibidos' THEN COALESCE(remitente, '') ELSE COALESCE(para, '') END AS para,
                CASE WHEN carpeta = 'recibidos' THEN '' ELSE COALESCE(cc, '') END AS cc,
                COALESCE(asunto, '') AS asunto
         FROM correos WHERE organizacion_id = ? AND id = ?",
    )
    .bind(org)
    .bind(correo_id)
    .fetch_optional(pool)
    .await?
    .context("ese correo ya no está")?;
    let ya = r
        .asunto
        .get(..3)
        .is_some_and(|p| p.eq_ignore_ascii_case("re:"));
    if !ya {
        r.asunto = format!("Re: {}", r.asunto);
    }
    Ok(r)
}

#[cfg(windows)]
async fn desde(
    carpeta: &Carpeta,
    config: &Config,
    cuenta: &Cuenta,
    b: &Borrador,
    responde: Option<&Responde>,
) -> Result<Enviado> {
    let clave = nucleo::claves::leer(carpeta, &cuenta.clave)?;
    let graph = match cuenta.proveedor.as_str() {
        "microsoft" => Some(GraphConfig::de(&config.correo.microsoft)?),
        _ => None,
    };
    let guardar = |nuevo: &str| Ok(nucleo::claves::guardar(carpeta, &cuenta.clave, nuevo)?);
    Ok(correo::envio::enviar(cuenta, &clave, graph.as_ref(), guardar, b, responde).await?)
}

#[cfg(not(windows))]
async fn desde(
    _: &Carpeta,
    _: &Config,
    _: &Cuenta,
    _: &Borrador,
    _: Option<&Responde>,
) -> Result<Enviado> {
    bail!("las claves solo se leen en Windows")
}

// ---------------------------------------------------------------- respuestas automáticas

/// El texto automático de un chat, si tiene.
pub async fn respuesta_auto(pool: &SqlitePool, org: &str, chat_id: &str) -> Result<Option<String>> {
    let (jid, _) = chat(pool, org, chat_id).await?;
    Ok(sqlx::query_scalar(
        "SELECT texto FROM wa_respuestas_auto WHERE organizacion_id = ? AND chat_jid = ?",
    )
    .bind(org)
    .bind(&jid)
    .fetch_optional(pool)
    .await?)
}

/// Los chats con respuesta automática, para Sistema › Envío.
#[derive(Debug, serde::Serialize, sqlx::FromRow)]
pub struct ConRespuesta {
    pub chat_id: String,
    pub nombre: Option<String>,
    pub texto: String,
    pub enviada: Option<String>,
}

pub async fn con_respuesta(pool: &SqlitePool, org: &str) -> Result<Vec<ConRespuesta>> {
    Ok(sqlx::query_as(
        "SELECT w.id AS chat_id, COALESCE(w.nombre, w.canal_id) AS nombre, r.texto, r.enviada
         FROM wa_respuestas_auto r JOIN wa_chats w
              ON w.organizacion_id = r.organizacion_id AND w.canal_id = r.chat_jid
         WHERE r.organizacion_id = ? ORDER BY 2",
    )
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// Pone (o quita, con el texto vacío) la respuesta automática de un chat de una persona. Solo responde a lo
/// que llegue desde ahora.
pub async fn poner_respuesta_auto(
    pool: &SqlitePool,
    org: &str,
    chat_id: &str,
    texto: &str,
) -> Result<()> {
    let (jid, grupo) = chat(pool, org, chat_id).await?;
    let texto = texto.trim();
    if texto.is_empty() {
        sqlx::query("DELETE FROM wa_respuestas_auto WHERE organizacion_id = ? AND chat_jid = ?")
            .bind(org)
            .bind(&jid)
            .execute(pool)
            .await?;
        return Ok(());
    }
    if grupo {
        bail!("Las respuestas automáticas son solo para chats de una persona, nunca para grupos.");
    }
    if texto.chars().count() > LARGO_MAXIMO {
        bail!("El texto es muy largo (hasta {LARGO_MAXIMO} letras).");
    }
    sqlx::query(
        "INSERT INTO wa_respuestas_auto (organizacion_id, chat_jid, texto, creada) VALUES (?, ?, ?, ?)
         ON CONFLICT DO UPDATE SET texto = excluded.texto",
    )
    .bind(org)
    .bind(&jid)
    .bind(texto)
    .bind(hace(Duration::zero()))
    .execute(pool)
    .await?;
    Ok(())
}

/// Los chats que ahora deben recibir su respuesta automática: entre los que recibieron algo en vivo (`vivos`), a
/// los que les escribieron hace poco, después de que se puso la respuesta y de la última vez que salió (que fue
/// hace más de [`HORAS_ENTRE_RESPUESTAS`]), y el usuario no ha contestado después.
async fn por_responder(
    pool: &SqlitePool,
    org: &str,
    vivos: &BTreeSet<String>,
) -> Result<Vec<(String, String, Option<String>)>> {
    if vivos.is_empty() {
        return Ok(Vec::new());
    }
    let lista: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT r.chat_jid, r.texto, r.enviada FROM wa_respuestas_auto r
         WHERE r.organizacion_id = ?1 AND r.chat_jid NOT LIKE '%@g.us'
           AND (r.enviada IS NULL OR r.enviada < ?2)
           AND EXISTS (SELECT 1 FROM wa_motor_mensajes m
                       WHERE m.organizacion_id = r.organizacion_id AND m.chat_jid = r.chat_jid AND m.mio = 0
                         AND m.fecha >= ?3 AND m.fecha > r.creada AND m.fecha > COALESCE(r.enviada, '')
                         AND NOT EXISTS (SELECT 1 FROM wa_motor_mensajes p
                                         WHERE p.organizacion_id = m.organizacion_id AND p.chat_jid = m.chat_jid
                                           AND p.mio = 1 AND p.fecha >= m.fecha))",
    )
    .bind(org)
    .bind(hace(Duration::hours(HORAS_ENTRE_RESPUESTAS)))
    .bind(hace(Duration::minutes(MINUTOS_RECIENTE)))
    .fetch_all(pool)
    .await?;
    Ok(lista
        .into_iter()
        .filter(|(jid, ..)| vivos.contains(jid))
        .collect())
}

/// Manda las respuestas automáticas que tocan. Apagado el envío (o sin el motor), no hace nada. Cada una se
/// aparta antes de enviarla, así dos revisiones a la vez no la mandan dos veces; si falla, se devuelve.
pub async fn respuestas_auto(
    pool: &SqlitePool,
    config: &Config,
    org: &str,
    panel: &Panel,
    vivos: &BTreeSet<String>,
) -> usize {
    if permitido(config).is_err() || !config.whatsapp.motor {
        return 0;
    }
    let lista = match por_responder(pool, org, vivos).await {
        Ok(l) => l,
        Err(e) => {
            error!("No se pudieron revisar las respuestas automáticas: {e:#}");
            return 0;
        }
    };
    let mut enviadas = 0;
    for (jid, texto, antes) in lista {
        let ahora = hace(Duration::zero());
        let apartada = sqlx::query(
            "UPDATE wa_respuestas_auto SET enviada = ?1
             WHERE organizacion_id = ?2 AND chat_jid = ?3 AND enviada IS ?4",
        )
        .bind(&ahora)
        .bind(org)
        .bind(&jid)
        .bind(&antes)
        .execute(pool)
        .await
        .map(|r| r.rows_affected() == 1);
        if !matches!(apartada, Ok(true)) {
            continue;
        }
        match motor::enviar(pool, org, panel, &jid, &texto, None).await {
            Ok(_) => {
                enviadas += 1;
                anotar(pool, org, "tablero", "respuesta_automatica", &jid).await;
            }
            Err(e) => {
                error!("No salió una respuesta automática: {e}");
                let _ = sqlx::query(
                    "UPDATE wa_respuestas_auto SET enviada = ?1 WHERE organizacion_id = ?2 AND chat_jid = ?3",
                )
                .bind(&antes)
                .bind(org)
                .bind(&jid)
                .execute(pool)
                .await;
            }
        }
    }
    enviadas
}

#[cfg(test)]
mod pruebas {
    use super::*;

    async fn base() -> (::pruebas::Temporal, SqlitePool, Config) {
        let (tmp, _, pool, config) = crate::prueba::base(|_| {}).await;
        (tmp, pool, config)
    }

    #[tokio::test]
    async fn apagado_no_sale_nada() {
        let (_tmp, pool, mut config) = base().await;
        let org = config.organizacion.id.clone();
        let panel = Panel::default();
        let e = whatsapp(&pool, &config, &org, &panel, "x", "hola", None)
            .await
            .unwrap_err();
        assert!(e.to_string().contains("apagado"), "{e}");
        let b = Borrador {
            para: "a@b.example".into(),
            texto: "hola".into(),
            ..Default::default()
        };
        let e = correo(
            &pool,
            &Carpeta::en(_tmp.path()).unwrap(),
            &config,
            &org,
            "c",
            &b,
            None,
        )
        .await
        .unwrap_err();
        assert!(e.to_string().contains("apagado"), "{e}");
        assert_eq!(
            respuestas_auto(&pool, &config, &org, &panel, &BTreeSet::new()).await,
            0
        );

        // Prendido pero sin el motor: WhatsApp tampoco sale.
        config.envio.prendido = true;
        let e = whatsapp(&pool, &config, &org, &panel, "x", "hola", None)
            .await
            .unwrap_err();
        assert!(e.to_string().contains("motor"), "{e}");
    }

    #[tokio::test]
    async fn la_respuesta_a_un_correo_empieza_bien() {
        let (_tmp, pool, config) = base().await;
        let org = config.organizacion.id.clone();
        sqlx::query(
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
             VALUES ('cu1', ?1, 'obra@empresa.example', 'imap', 'correo-x', 'x');
             INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, para, cc, asunto,
                                  fecha, ruta_eml, creado) VALUES
               ('r1', ?1, 'cu1', 'm1', 'recibidos', 'ing@entidad.example', 'obra@empresa.example', 'otro@x.example',
                'Acta 7', 'x', 'x', 'x'),
               ('e1', ?1, 'cu1', 'm2', 'enviados', 'obra@empresa.example', 'ing@entidad.example', 'jefe@x.example',
                'RE: Acta 7', 'x', 'x', 'x')",
        )
        .bind(&org)
        .execute(&pool)
        .await
        .unwrap();
        let r = para_responder(&pool, &org, "r1").await.unwrap();
        assert_eq!(
            (
                r.cuenta_id.as_str(),
                r.para.as_str(),
                r.cc.as_str(),
                r.asunto.as_str()
            ),
            ("cu1", "ing@entidad.example", "", "Re: Acta 7")
        );
        let e = para_responder(&pool, &org, "e1").await.unwrap();
        assert_eq!(
            (e.para.as_str(), e.cc.as_str(), e.asunto.as_str()),
            ("ing@entidad.example", "jefe@x.example", "RE: Acta 7")
        );
    }

    #[tokio::test]
    async fn la_respuesta_automatica_es_para_lo_reciente_y_una_vez_cada_12_horas() {
        let (_tmp, pool, config) = base().await;
        let org = config.organizacion.id.clone();
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, creado) VALUES
               ('w1', ?1, '573000000001@s.whatsapp.net', 0, '2026-01-01T00:00:00Z'),
               ('w2', ?1, '120363000000000001@g.us', 1, '2026-01-01T00:00:00Z')",
        )
        .bind(&org)
        .execute(&pool)
        .await
        .unwrap();
        assert!(
            poner_respuesta_auto(&pool, &org, "w2", "Recibido")
                .await
                .is_err(),
            "nunca a un grupo"
        );
        poner_respuesta_auto(&pool, &org, "w1", " Recibido, le respondo pronto ")
            .await
            .unwrap();
        assert_eq!(
            respuesta_auto(&pool, &org, "w1").await.unwrap().as_deref(),
            Some("Recibido, le respondo pronto")
        );
        // La respuesta se puso hace un rato (para poder fechar los mensajes alrededor).
        sqlx::query("UPDATE wa_respuestas_auto SET creada = ?")
            .bind(hace(Duration::minutes(30)))
            .execute(&pool)
            .await
            .unwrap();
        let mensaje = |id: &str, mio: bool, hace_min: i64| {
            let pool = pool.clone();
            let (org, id) = (org.clone(), id.to_string());
            async move {
                sqlx::query(
                    "INSERT INTO wa_motor_mensajes (organizacion_id, chat_jid, id, remitente, mio, fecha, recibido)
                     VALUES (?, '573000000001@s.whatsapp.net', ?, '573000000001', ?, ?, ?)",
                )
                .bind(&org)
                .bind(&id)
                .bind(mio)
                .bind(hace(Duration::minutes(hace_min)))
                .bind(hace(Duration::zero()))
                .execute(&pool)
                .await
                .unwrap();
            }
        };
        let vivos = BTreeSet::from(["573000000001@s.whatsapp.net".to_string()]);
        // Antes de poner la respuesta: no cuenta.
        mensaje("viejo", false, 40).await;
        assert!(por_responder(&pool, &org, &vivos).await.unwrap().is_empty());
        // Le escriben ahora: toca, pero solo si llegó en vivo (no en el historial que manda el celular).
        mensaje("nuevo", false, 3).await;
        assert!(
            por_responder(&pool, &org, &BTreeSet::new())
                .await
                .unwrap()
                .is_empty()
        );
        let toca = por_responder(&pool, &org, &vivos).await.unwrap();
        assert_eq!(toca.len(), 1);
        // El usuario ya contestó desde el celular después: no sale.
        mensaje("mio", true, 2).await;
        assert!(por_responder(&pool, &org, &vivos).await.unwrap().is_empty());
        // Le vuelven a escribir: toca otra vez.
        mensaje("otro", false, 1).await;
        assert_eq!(por_responder(&pool, &org, &vivos).await.unwrap().len(), 1);
        assert_eq!(toca[0].1, "Recibido, le respondo pronto");
        // Salió hace 2 horas: aunque escriba otra vez, no se repite hasta las 12 horas.
        sqlx::query("UPDATE wa_respuestas_auto SET enviada = ?")
            .bind(hace(Duration::hours(2)))
            .execute(&pool)
            .await
            .unwrap();
        assert!(por_responder(&pool, &org, &vivos).await.unwrap().is_empty());
        sqlx::query("UPDATE wa_respuestas_auto SET enviada = ?")
            .bind(hace(Duration::hours(13)))
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(por_responder(&pool, &org, &vivos).await.unwrap().len(), 1);
        // Apagado el envío no sale aunque toque.
        assert_eq!(
            respuestas_auto(&pool, &config, &org, &Panel::default(), &vivos).await,
            0
        );
        assert_eq!(con_respuesta(&pool, &org).await.unwrap().len(), 1);
        // Texto vacío: se quita.
        poner_respuesta_auto(&pool, &org, "w1", "  ").await.unwrap();
        assert_eq!(respuesta_auto(&pool, &org, "w1").await.unwrap(), None);
    }
}
