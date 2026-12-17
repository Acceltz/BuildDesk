//! Lectura del correo original (MIME): los campos que van a la base y los adjuntos.

use chrono::{DateTime, Utc};
use mail_parser::{Message, MessageParser, PartKind};
use sha2::{Digest, Sha256};

/// Máximo de caracteres del texto que se guarda en la base (el original completo queda en el .eml).
const MAX_TEXTO: usize = 200_000;
/// Versión 3.7: máximo de bytes del HTML que se guarda en la base. Uno más grande se ve como texto (está entero en
/// el .eml).
const MAX_HTML: usize = 2_000_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Adjunto {
    pub nombre: String,
    pub tipo: Option<String>,
    pub contenido: Vec<u8>,
    /// Versión 3.7: el Content-ID (sin «<>») de una parte que va dentro del correo (una imagen «cid:» del HTML).
    pub content_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Leido {
    /// Message-ID sin «<>». Si el correo no trae, uno sacado de su contenido: `sin-id-<huella>`.
    pub message_id: String,
    pub remitente: Option<String>,
    pub remitente_nombre: Option<String>,
    pub para: Vec<String>,
    pub cc: Vec<String>,
    pub asunto: Option<String>,
    /// La fecha que trae el correo; si no trae, cuando llegó a su servidor (el último «Received»).
    pub fecha: Option<DateTime<Utc>>,
    /// Cuando llegó a su servidor (el último «Received»), si se sabe.
    pub llegada: Option<DateTime<Utc>>,
    pub texto: String,
    /// Versión 3.7: el HTML del correo, tal como llegó (sin limpiar), si trae una parte HTML.
    pub html: Option<String>,
    /// Message-ID del primer correo de la conversación.
    pub hilo: String,
    pub adjuntos: Vec<Adjunto>,
    /// Boletín o lista de correo (List-Unsubscribe, List-Id, Precedence: bulk).
    pub boletin: bool,
    /// Enviado por una máquina (Auto-Submitted, remitente «no-reply»).
    pub automatico: bool,
}

impl Leido {
    /// Sin fecha futura (reloj mal puesto, correo falso; 4.4b, punto 16): una de más de un día adelante de `ahora`
    /// se cambia por cuando llegó a su servidor o, si tampoco se sabe, por `ahora` (el día en que se bajó).
    pub fn sin_fecha_futura(mut self, ahora: DateTime<Utc>) -> Self {
        let creible = |f: &DateTime<Utc>| *f <= ahora + chrono::Duration::days(1);
        if self.fecha.is_some_and(|f| !creible(&f)) {
            self.fecha = Some(self.llegada.filter(creible).unwrap_or(ahora));
        }
        self
    }

    /// Lo escribió una persona, o es un boletín o una notificación automática (columna `origen`).
    pub fn origen(&self) -> &'static str {
        if self.boletin {
            "boletin"
        } else if self.automatico {
            "automatico"
        } else {
            "persona"
        }
    }
}

/// SHA-256 en hexadecimal.
pub fn huella(datos: &[u8]) -> String {
    hex::encode(Sha256::digest(datos))
}

pub(crate) fn limpiar_id(id: &str) -> String {
    id.trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim()
        .to_string()
}

/// Lee un correo original. Nunca falla: si el correo está dañado, devuelve lo que se pudo.
pub fn leer(crudo: &[u8]) -> Leido {
    let id_por_contenido = || format!("sin-id-{}", huella(crudo));
    let Some(m) = MessageParser::default().parse(crudo) else {
        let id = id_por_contenido();
        return Leido {
            hilo: id.clone(),
            message_id: id,
            remitente: None,
            remitente_nombre: None,
            para: vec![],
            cc: vec![],
            asunto: None,
            fecha: None,
            llegada: None,
            texto: String::new(),
            html: None,
            adjuntos: vec![],
            boletin: false,
            automatico: false,
        };
    };

    let message_id = m
        .message_id()
        .map(limpiar_id)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(id_por_contenido);
    let hilo = m
        .references()
        .and_then(|r| r.first().map(limpiar_id))
        .or_else(|| m.in_reply_to().and_then(|r| r.first().map(limpiar_id)))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| message_id.clone());

    let primero = m.from().and_then(|l| l.first());
    let remitente = primero
        .as_ref()
        .and_then(|a| a.address())
        .map(|a| a.trim().to_lowercase());
    let remitente_nombre = primero
        .as_ref()
        .and_then(|a| a.name())
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty());

    let llegada = m
        .all_received()
        .find_map(|r| r.date())
        .and_then(|d| DateTime::<Utc>::from_timestamp(d.to_timestamp(), 0));

    let mut texto = m.body_text(0).map(|t| t.into_owned()).unwrap_or_default();
    if let Some((corte, _)) = texto.char_indices().nth(MAX_TEXTO) {
        texto.truncate(corte);
    }
    // Solo las partes que de verdad son HTML (no el texto que mail-parser pasa a HTML cuando falta).
    let html: String = m
        .html_body()
        .filter(|p| matches!(p.kind(), PartKind::Html))
        .filter_map(|p| p.text())
        .collect::<Vec<_>>()
        .join("\n");
    let html = (!html.trim().is_empty() && html.len() <= MAX_HTML).then_some(html);

    Leido {
        para: direcciones(m.to()),
        cc: direcciones(m.cc()),
        asunto: m.subject().map(|s| s.trim().to_string()),
        fecha: m
            .date()
            .and_then(|d| DateTime::<Utc>::from_timestamp(d.to_timestamp(), 0))
            .or(llegada),
        llegada,
        adjuntos: adjuntos(&m),
        boletin: es_boletin(&m),
        automatico: es_automatico(&m, remitente.as_deref()),
        texto,
        html,
        hilo,
        message_id,
        remitente,
        remitente_nombre,
    }
}

fn direcciones(lista: Option<mail_parser::AddressList<'_>>) -> Vec<String> {
    lista
        .map(|l| {
            l.mailboxes()
                .filter_map(|a| a.address().map(|d| d.trim().to_lowercase()))
                .collect()
        })
        .unwrap_or_default()
}

/// Los adjuntos y, desde la versión 3.7, también las partes que van dentro del cuerpo (una imagen con Content-ID
/// que no está entre los adjuntos), cada parte una vez.
fn adjuntos(m: &Message<'_>) -> Vec<Adjunto> {
    let mut vistas = std::collections::HashSet::new();
    m.attachments()
        .chain(m.html_body().chain(m.text_body()).filter(|p| {
            matches!(p.kind(), PartKind::Binary | PartKind::InlineBinary)
                && p.content_id().is_some()
        }))
        .filter(|p| vistas.insert(p.id()))
        .enumerate()
        .map(|(i, parte)| {
            let tipo = parte.content_type().map(|t| match t.subtype() {
                Some(sub) => format!("{}/{}", t.ctype(), sub),
                None => t.ctype().to_string(),
            });
            let nombre = parte
                .attachment_name()
                .map(str::to_string)
                .unwrap_or_else(|| format!("adjunto-{}", i + 1));
            Adjunto {
                nombre,
                tipo,
                contenido: parte.decoded().into_owned(),
                content_id: parte.content_id().map(limpiar_id).filter(|c| !c.is_empty()),
            }
        })
        .collect()
}

fn valor_de(m: &Message<'_>, nombre: &str) -> Option<String> {
    m.headers()
        .get(nombre)
        .and_then(|h| h.value().as_text().map(|t| t.trim().to_lowercase()))
}

fn es_boletin(m: &Message<'_>) -> bool {
    let h = m.headers();
    h.contains("List-Unsubscribe")
        || h.contains("List-Id")
        || matches!(
            valor_de(m, "Precedence").as_deref(),
            Some("bulk" | "list" | "junk")
        )
}

fn es_automatico(m: &Message<'_>, remitente: Option<&str>) -> bool {
    let auto_submitted = valor_de(m, "Auto-Submitted").is_some_and(|v| v != "no");
    let auto_respuesta = matches!(valor_de(m, "Precedence").as_deref(), Some("auto_reply"));
    let maquina = remitente
        .and_then(|r| r.split('@').next())
        .is_some_and(|local| {
            let local = local.replace(['-', '_', '.'], "");
            [
                "noreply",
                "donotreply",
                "mailerdaemon",
                "postmaster",
                "notificaciones",
                "notificacion",
            ]
            .iter()
            .any(|p| local.starts_with(p))
        });
    auto_submitted || auto_respuesta || maquina
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const SIMPLE: &[u8] = b"From: Ana Prueba <Ana@Entidad.Example>\r\n\
To: obra@contratista.example, otra@contratista.example\r\n\
Cc: copia@contratista.example\r\n\
Subject: =?UTF-8?B?UmVxdWVyaW1pZW50byBOLsK6IDE0?=\r\n\
Date: Mon, 14 Dec 2026 09:30:00 -0500\r\n\
Message-ID: <abc123@entidad.example>\r\n\
References: <inicio@entidad.example> <medio@entidad.example>\r\n\
\r\n\
Texto de prueba con tildes: avenida.\r\n";

    #[test]
    fn lee_los_campos() {
        let l = leer(SIMPLE);
        assert_eq!(l.message_id, "abc123@entidad.example");
        assert_eq!(l.remitente.as_deref(), Some("ana@entidad.example"));
        assert_eq!(l.remitente_nombre.as_deref(), Some("Ana Prueba"));
        assert_eq!(
            l.para,
            vec!["obra@contratista.example", "otra@contratista.example"]
        );
        assert_eq!(l.cc, vec!["copia@contratista.example"]);
        assert_eq!(l.asunto.as_deref(), Some("Requerimiento N.º 14"));
        assert_eq!(l.fecha.unwrap().to_rfc3339(), "2026-12-14T14:30:00+00:00");
        assert!(l.texto.contains("tildes"));
        assert_eq!(l.hilo, "inicio@entidad.example");
        assert!(!l.boletin && !l.automatico);
    }

    #[test]
    fn sin_message_id_usa_la_huella_del_contenido() {
        let crudo = b"From: a@b.example\r\nSubject: hola\r\n\r\ncuerpo\r\n";
        let l = leer(crudo);
        assert!(l.message_id.starts_with("sin-id-"));
        assert_eq!(l.message_id, leer(crudo).message_id, "siempre el mismo");
        assert_eq!(l.hilo, l.message_id);
    }

    #[test]
    fn boletines_y_automaticos() {
        let boletin = b"From: info@tienda.example\r\nList-Unsubscribe: <mailto:salir@tienda.example>\r\nSubject: ofertas\r\n\r\nx\r\n";
        assert!(leer(boletin).boletin);
        let auto = b"From: no-reply@plataforma.example\r\nSubject: aviso\r\n\r\nx\r\n";
        assert!(leer(auto).automatico);
        let auto2 =
            b"From: x@y.example\r\nAuto-Submitted: auto-generated\r\nSubject: a\r\n\r\nx\r\n";
        assert!(leer(auto2).automatico);
    }

    #[test]
    fn sin_fecha_o_con_fecha_futura_queda_cuando_llego() {
        let llegada = "Received: from a.example by b.example; Tue, 10 Mar 2020 08:00:00 -0500\r\n";
        let sin = format!("{llegada}From: a@b.example\r\nSubject: s\r\n\r\nx\r\n");
        assert_eq!(
            leer(sin.as_bytes()).fecha.unwrap().to_rfc3339(),
            "2020-03-10T13:00:00+00:00"
        );
        let ahora = Utc::now();
        let futura = format!(
            "{llegada}From: a@b.example\r\nDate: Mon, 1 Jan 2091 10:00:00 -0500\r\n\r\nx\r\n"
        );
        assert_eq!(
            leer(futura.as_bytes())
                .sin_fecha_futura(ahora)
                .fecha
                .unwrap()
                .to_rfc3339(),
            "2020-03-10T13:00:00+00:00"
        );
        // Futura y sin «Received»: el momento en que se bajó.
        let sola = b"From: a@b.example\r\nDate: Mon, 1 Jan 2091 10:00:00 -0500\r\n\r\nx\r\n";
        assert_eq!(leer(sola).sin_fecha_futura(ahora).fecha, Some(ahora));
        assert_eq!(leer(b"From: a@b.example\r\n\r\nx\r\n").fecha, None);
        assert_eq!(
            leer(SIMPLE).fecha.unwrap().to_rfc3339(),
            "2026-12-14T14:30:00+00:00"
        );
    }

    #[test]
    fn datos_danados_no_rompen_nada() {
        let l = leer(b"");
        assert!(l.message_id.starts_with("sin-id-"));
    }
}
