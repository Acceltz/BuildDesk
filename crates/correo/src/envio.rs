//! Paso 4.3d: enviar correo. Construido pero apagado: solo se llama si el usuario prendió el envío
//! (Sistema › Envío), y eso lo mira quien llama (`tablero::envio`). Gmail y hosting salen por SMTP con la
//! misma clave del IMAP (en hosting se deja la copia en Enviados por IMAP); Microsoft 365, por Graph `sendMail`.
//! Lo enviado entra al Tablero en la próxima revisión, desde la carpeta de enviados, como cualquier correo.

use std::time::Duration;

use lettre::message::header::ContentType;
use lettre::message::{Mailbox, Message};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

use crate::cuentas::Cuenta;
use crate::imap::es_local;
use crate::{Error, Resultado};

/// Lo que el usuario escribió.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct Borrador {
    /// Direcciones separadas por coma o punto y coma.
    pub para: String,
    #[serde(default)]
    pub cc: String,
    pub asunto: String,
    pub texto: String,
}

/// Si es una respuesta: el Message-ID del correo que se responde y el del primero de su conversación.
#[derive(Debug, Clone, Default)]
pub struct Responde {
    pub message_id: String,
    pub hilo: Option<String>,
}

fn direcciones(texto: &str) -> Resultado<Vec<Mailbox>> {
    texto
        .split([',', ';'])
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(|d| {
            d.parse::<Mailbox>()
                .map_err(|_| Error::Config(format!("«{d}» no parece una dirección de correo")))
        })
        .collect()
}

fn con_angulos(id: &str) -> String {
    let id = id.trim();
    if id.starts_with('<') {
        id.to_string()
    } else {
        format!("<{id}>")
    }
}

/// Arma el correo (texto simple). Devuelve el correo y su Message-ID.
pub fn armar(de: &str, b: &Borrador, responde: Option<&Responde>) -> Resultado<(Message, String)> {
    let para = direcciones(&b.para)?;
    if para.is_empty() {
        return Err(Error::Config("falta a quién va el correo".into()));
    }
    if b.texto.trim().is_empty() {
        return Err(Error::Config("el correo no tiene texto".into()));
    }
    let de: Mailbox = de
        .parse()
        .map_err(|_| Error::Config(format!("«{de}» no parece una dirección de correo")))?;
    let id = format!("<{}@{}>", uuid::Uuid::new_v4(), de.email.domain());
    let mut m = Message::builder()
        .from(de)
        .subject(b.asunto.trim())
        .message_id(Some(id.clone()));
    for p in para {
        m = m.to(p);
    }
    for c in direcciones(&b.cc)? {
        m = m.cc(c);
    }
    if let Some(r) = responde {
        let anterior = con_angulos(&r.message_id);
        let referencias = match r.hilo.as_deref().map(con_angulos) {
            Some(h) if h != anterior => format!("{h} {anterior}"),
            _ => anterior.clone(),
        };
        m = m.in_reply_to(anterior).references(referencias);
    }
    let correo = m
        .header(ContentType::TEXT_PLAIN)
        .body(b.texto.clone())
        .map_err(|e| Error::Config(format!("no se pudo armar el correo: {e}")))?;
    Ok((correo, id))
}

/// Servidor de salida de una cuenta de Gmail u hosting.
#[derive(Debug, PartialEq)]
pub struct Smtp {
    pub servidor: String,
    pub puerto: u16,
}

/// El de la cuenta si lo tiene; si no, smtp.gmail.com:465 en Gmail y en hosting el del IMAP («imap.» → «smtp.»).
pub fn smtp_de(cuenta: &Cuenta) -> Resultado<Smtp> {
    if let Some(s) = cuenta.smtp.as_deref().filter(|s| !s.trim().is_empty()) {
        let (servidor, puerto) = match s.trim().rsplit_once(':') {
            Some((h, p)) => (
                h,
                p.parse()
                    .map_err(|_| Error::Config(format!("puerto de salida malo: «{s}»")))?,
            ),
            None => (s.trim(), 465),
        };
        return Ok(Smtp {
            servidor: servidor.to_string(),
            puerto,
        });
    }
    let servidor = if cuenta.proveedor == "gmail" {
        "smtp.gmail.com".to_string()
    } else {
        let imap = cuenta
            .servidor
            .as_deref()
            .ok_or_else(|| Error::Config(format!("{}: falta el servidor", cuenta.direccion)))?;
        match imap.strip_prefix("imap.") {
            Some(resto) => format!("smtp.{resto}"),
            None => imap.to_string(),
        }
    };
    Ok(Smtp {
        servidor,
        puerto: 465,
    })
}

/// El error de un envío por SMTP en palabras. Versión 3.8 (n.º 543): si el servidor no contestó a tiempo, no se sabe
/// si el correo salió: lo dice («no respondió a tiempo»), y la cola de envío lo deja «¿Salió?» en vez de «No salió».
fn error_smtp(servidor: &str, e: &str, a_tiempo_no: bool) -> String {
    if a_tiempo_no {
        format!(
            "el servidor de salida {servidor} no respondió a tiempo: el correo pudo haber salido (mire Enviados antes \
             de volver a mandarlo) ({e})"
        )
    } else {
        format!("el servidor de salida {servidor}: {e}")
    }
}

/// Envía por SMTP: 465 con cifrado desde el saludo, 587 con STARTTLS. Sin cifrar solo hacia este PC (pruebas).
pub async fn por_smtp(s: &Smtp, usuario: &str, clave: &str, correo: &Message) -> Resultado<()> {
    transporte(s, usuario, clave, Duration::from_secs(120))?
        .send(correo.clone())
        .await
        .map_err(|e| malo(s, e))?;
    Ok(())
}

/// 0.4.5 conexión («Probar» de Sistema): entra al servidor de salida con la clave y sale, sin enviar nada. `espera`:
/// el tiempo máximo por paso.
pub async fn probar_smtp(s: &Smtp, usuario: &str, clave: &str, espera: Duration) -> Resultado<()> {
    if transporte(s, usuario, clave, espera)?
        .test_connection()
        .await
        .map_err(|e| malo(s, e))?
    {
        Ok(())
    } else {
        Err(Error::Conexion(error_smtp(
            &s.servidor,
            "no contestó como un servidor de correo",
            false,
        )))
    }
}

fn malo(s: &Smtp, e: lettre::transport::smtp::Error) -> Error {
    Error::Conexion(error_smtp(&s.servidor, &e.to_string(), e.is_timeout()))
}

fn transporte(
    s: &Smtp,
    usuario: &str,
    clave: &str,
    espera: Duration,
) -> Resultado<AsyncSmtpTransport<Tokio1Executor>> {
    if es_local(&s.servidor) {
        return Ok(
            AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&s.servidor)
                .port(s.puerto)
                .build(),
        );
    }
    let base = if s.puerto == 587 {
        AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&s.servidor)
    } else {
        AsyncSmtpTransport::<Tokio1Executor>::relay(&s.servidor)
    }
    .map_err(|e| malo(s, e))?;
    Ok(base
        .port(s.puerto)
        .credentials(Credentials::new(usuario.to_string(), clave.to_string()))
        .timeout(Some(espera))
        .build())
}

/// Cómo salió.
#[derive(Debug, serde::Serialize)]
pub struct Enviado {
    pub message_id: String,
    /// `false`: salió, pero el servidor no guardó la copia en Enviados (se dice en pantalla).
    pub copia: bool,
}

/// Envía desde una cuenta con su clave (descifrada por quien llama: en Microsoft, el token de actualización).
/// `al_renovar` guarda el token nuevo que a veces da Microsoft.
pub async fn enviar(
    cuenta: &Cuenta,
    clave: &str,
    graph: Option<&crate::microsoft::GraphConfig>,
    al_renovar: impl FnOnce(&str) -> Resultado<()>,
    b: &Borrador,
    responde: Option<&Responde>,
) -> Resultado<Enviado> {
    let (correo, message_id) = armar(&cuenta.direccion, b, responde)?;
    let mime = correo.formatted();
    if cuenta.proveedor == "microsoft" {
        let cfg = graph.ok_or_else(|| Error::Config("falta el registro de Microsoft".into()))?;
        let http = crate::microsoft::cliente_http();
        if let Some(nuevo) = crate::microsoft::enviar(&http, cfg, clave, &mime).await?
            && let Err(e) = al_renovar(&nuevo)
        {
            // Ya salió: no se dice «no salió» (lo enviaría dos veces). La próxima renovación pide otro.
            tracing::warn!(
                "{}: salió, pero no se guardó el acceso nuevo: {e}",
                cuenta.direccion
            );
        }
        return Ok(Enviado {
            message_id,
            copia: true,
        });
    }
    let usuario = cuenta.usuario.as_deref().unwrap_or(&cuenta.direccion);
    por_smtp(&smtp_de(cuenta)?, usuario, clave, &correo).await?;
    // Gmail guarda solo la copia de lo que sale por su SMTP.
    let copia = cuenta.proveedor == "gmail"
        || match async {
            let cfg = crate::sincronizar::config_imap(cuenta, clave.to_string())?;
            crate::imap::guardar_enviado(&cfg, &mime).await
        }
        .await
        {
            Ok(si) => si,
            Err(e) => {
                tracing::warn!(
                    "{}: salió, pero no quedó la copia en Enviados: {e}",
                    cuenta.direccion
                );
                false
            }
        };
    Ok(Enviado { message_id, copia })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn cuenta(proveedor: &str, servidor: Option<&str>, smtp: Option<&str>) -> Cuenta {
        Cuenta {
            id: "c".into(),
            direccion: "yo@empresa.example".into(),
            proveedor: proveedor.into(),
            servidor: servidor.map(Into::into),
            puerto: None,
            usuario: None,
            contrato_id: None,
            clave: "k".into(),
            estado: "activa".into(),
            ultimo_error: None,
            errores_seguidos: 0,
            ultima_sincronizacion: None,
            smtp: smtp.map(Into::into),
        }
    }

    /// N.º 543: sin respuesta del servidor no se sabe si salió: el error lo dice como lo reconoce la cola.
    #[test]
    fn sin_respuesta_del_servidor_no_se_sabe_si_salio() {
        let e = error_smtp("smtp.x.example", "timed out", true);
        assert!(
            e.contains("no respondió a tiempo") && e.contains("pudo haber salido"),
            "{e}"
        );
        let e = error_smtp("smtp.x.example", "clave mala", false);
        assert!(!e.contains("no respondió a tiempo"), "{e}");
    }

    #[test]
    fn el_servidor_de_salida_de_cada_cuenta() {
        let s = |c: Cuenta| {
            let x = smtp_de(&c).unwrap();
            format!("{}:{}", x.servidor, x.puerto)
        };
        assert_eq!(
            s(cuenta("gmail", Some("imap.gmail.com"), None)),
            "smtp.gmail.com:465"
        );
        assert_eq!(
            s(cuenta("imap", Some("imap.hosting.example"), None)),
            "smtp.hosting.example:465"
        );
        assert_eq!(
            s(cuenta("imap", Some("mail.empresa.example"), None)),
            "mail.empresa.example:465"
        );
        assert_eq!(
            s(cuenta("imap", Some("x"), Some("salida.example:587"))),
            "salida.example:587"
        );
        assert!(smtp_de(&cuenta("imap", Some("x"), Some("salida.example:abc"))).is_err());
    }

    #[test]
    fn una_respuesta_lleva_su_conversacion_y_lo_malo_no_se_arma() {
        let b = Borrador {
            para: "Ana <ana@obra.example>; pedro@obra.example".into(),
            cc: "jefe@obra.example".into(),
            asunto: "Re: Acta de vecindad".into(),
            texto: "Recibido, gracias. Revisión mañana a las 8.".into(),
        };
        let r = Responde {
            message_id: "m2@obra.example".into(),
            hilo: Some("<m1@obra.example>".into()),
        };
        let (c, id) = armar("yo@empresa.example", &b, Some(&r)).unwrap();
        let texto = String::from_utf8(c.formatted()).unwrap();
        assert!(id.ends_with("@empresa.example>"), "{id}");
        assert!(texto.contains(&format!("Message-ID: {id}")), "{texto}");
        assert!(texto.contains("In-Reply-To: <m2@obra.example>"), "{texto}");
        assert!(
            texto.contains("References: <m1@obra.example> <m2@obra.example>"),
            "{texto}"
        );
        assert!(
            texto.contains("To: Ana <ana@obra.example>, pedro@obra.example"),
            "{texto}"
        );
        assert!(texto.contains("Cc: jefe@obra.example"), "{texto}");
        assert_eq!(c.envelope().to().len(), 3);

        let sin = |para: &str, texto: &str| Borrador {
            para: para.into(),
            texto: texto.into(),
            ..Default::default()
        };
        assert!(armar("yo@empresa.example", &sin("", "hola"), None).is_err());
        assert!(armar("yo@empresa.example", &sin("no es correo", "hola"), None).is_err());
        assert!(armar("yo@empresa.example", &sin("a@b.example", "  "), None).is_err());
    }
}
