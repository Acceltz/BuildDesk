//! Paso 4.5i: lo pendiente que mira el Claude principal, en todo lo que Claude puede leer (vistas `claude_correos` y
//! `claude_chats`, nunca lo Personal): preguntas sin responder, chats y correos esperando respuesta, lo que quedó a
//! medias en las conversaciones de etiqueta y las propuestas sin revisar. Lo arma el Tablero con la base (rápido, sin
//! gastar consultas y sin inventar nada); se muestra en «Hoy» junto al resumen del día y el Claude principal lo
//! recibe cada vez que el usuario le pregunta. Solo se lee.

use anyhow::Result;
use chrono::{Duration, SecondsFormat, Utc};
use nucleo::base::SqlitePool;
use nucleo::config::Config;
use serde::Serialize;

use super::{consultas, vigilancia};

/// Lo que se mira hacia atrás.
const DIAS: i64 = 7;
/// Cuántos chats y correos se nombran uno por uno.
const MAXIMO: i64 = 15;

/// Algo pendiente. `titulo` (nombre del chat, asunto del correo, nombre de la etiqueta) puede venir de otra persona:
/// la pantalla lo escapa y a Claude le llega como dato no confiable.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Pendiente {
    /// `preguntas`, `chat`, `correo`, `etiqueta`, `propuestas` o `tope`.
    pub tipo: &'static str,
    pub texto: String,
    /// El chat, el correo o la conversación (`etiqueta:<id>`) para abrirlo.
    pub id: Option<String>,
    pub titulo: Option<String>,
    /// Desde cuándo espera (UTC).
    pub fecha: Option<String>,
}

fn pendiente(tipo: &'static str, texto: String) -> Pendiente {
    Pendiente {
        tipo,
        texto,
        id: None,
        titulo: None,
        fecha: None,
    }
}

/// Lo pendiente ahora, de lo más general a lo más puntual.
pub async fn armar(pool: &SqlitePool, config: &Config) -> Result<Vec<Pendiente>> {
    let org = config.organizacion.id.as_str();
    let desde = (Utc::now() - Duration::days(DIAS)).to_rfc3339_opts(SecondsFormat::Secs, true);
    let mut lista = Vec::new();

    let preguntas = correo::pendientes::cuantas(pool, org).await?;
    if preguntas > 0 {
        lista.push(pendiente(
            "preguntas",
            format!("{preguntas} correo(s) de trabajo sin contrato (preguntas sin responder)"),
        ));
    }

    // Chats de trabajo cuyo último mensaje es de otra persona.
    let chats: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT w.id, COALESCE(w.nombre, w.canal_id), m.fecha FROM claude_chats w
         JOIN wa_mensajes m ON m.id = (SELECT x.id FROM wa_mensajes x WHERE x.organizacion_id = w.organizacion_id
                                         AND x.chat_id = w.id ORDER BY x.fecha DESC LIMIT 1)
         WHERE w.organizacion_id = ? AND w.ultimo_mensaje >= ? AND m.mio = 0 AND m.fecha >= ?
         ORDER BY m.fecha DESC",
    )
    .bind(org)
    .bind(&desde)
    .bind(&desde)
    .fetch_all(pool)
    .await?;
    let total = chats.len() as i64;
    for (id, nombre, fecha) in chats.into_iter().take(MAXIMO as usize) {
        lista.push(Pendiente {
            tipo: "chat",
            texto: "Chat esperando su respuesta".into(),
            id: Some(id),
            titulo: Some(nombre),
            fecha: Some(fecha),
        });
    }
    if total > MAXIMO {
        lista.push(pendiente(
            "chat",
            format!("… y {} chat(s) más esperando respuesta", total - MAXIMO),
        ));
    }

    // Correos que piden algo (P1 o P2), sin hacer y sin respuesta en su hilo.
    let correos: Vec<(String, Option<String>, String, Option<String>)> = sqlx::query_as(
        "SELECT c.id, c.asunto, c.fecha, c.prioridad FROM claude_correos c
         WHERE c.organizacion_id = ? AND c.carpeta = 'recibidos' AND c.estado <> 'hecho'
           AND c.prioridad IN ('P1', 'P2') AND c.fecha >= ?
           AND NOT EXISTS (SELECT 1 FROM correos r WHERE r.organizacion_id = c.organizacion_id AND r.hilo = c.hilo
                             AND r.carpeta = 'enviados' AND r.fecha > c.fecha)
         ORDER BY c.prioridad, c.fecha DESC",
    )
    .bind(org)
    .bind(&desde)
    .fetch_all(pool)
    .await?;
    let total = correos.len() as i64;
    for (id, asunto, fecha, prioridad) in correos.into_iter().take(MAXIMO as usize) {
        lista.push(Pendiente {
            tipo: "correo",
            texto: format!("Correo {} sin responder", prioridad.unwrap_or_default()),
            id: Some(id),
            titulo: Some(asunto.unwrap_or_else(|| "(sin asunto)".into())),
            fecha: Some(fecha),
        });
    }
    if total > MAXIMO {
        lista.push(pendiente(
            "correo",
            format!("… y {} correo(s) más sin responder", total - MAXIMO),
        ));
    }

    // Conversaciones de etiqueta que quedaron a medias: lo último fue una pregunta del usuario o un error.
    let medias: Vec<(String, String)> = sqlx::query_as(
        "SELECT e.id, e.nombre FROM claude_conversaciones c
         JOIN claude_etiquetas k ON k.organizacion_id = c.organizacion_id AND k.etiqueta_id = c.etiqueta_id
         JOIN etiquetas e ON e.id = c.etiqueta_id
         WHERE c.organizacion_id = ? AND c.tipo = 'etiqueta' AND c.cerrada IS NULL
           AND (SELECT m.rol FROM claude_mensajes m WHERE m.conversacion_id = c.id
                ORDER BY m.fecha DESC, m.rowid DESC LIMIT 1) IN ('usuario', 'error')
         ORDER BY e.nombre COLLATE NOCASE",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    for (id, nombre) in medias {
        lista.push(Pendiente {
            tipo: "etiqueta",
            texto: "La conversación con Claude quedó sin respuesta".into(),
            id: Some(format!("etiqueta:{id}")),
            titulo: Some(nombre),
            fecha: None,
        });
    }

    let propuestas = crate::propuestas::pendientes(pool, org, true).await?.len();
    if propuestas > 0 {
        lista.push(pendiente(
            "propuestas",
            format!("{propuestas} propuesta(s) de Claude sin revisar"),
        ));
    }

    let c = consultas::de_hoy(pool, config).await?;
    if c.lleno {
        lista.push(pendiente(
            "tope",
            format!(
                "Claude ya hizo las {} consultas de hoy: sigue mañana (el tope se cambia en Configuración → Claude)",
                c.tope
            ),
        ));
    }
    Ok(lista)
}

/// Lo pendiente para el Claude principal: los nombres y asuntos los escribieron otras personas, así que todo va en
/// un bloque de datos no confiables.
pub fn para_claude(lista: &[Pendiente]) -> String {
    if lista.is_empty() {
        return "Lo pendiente que encontró el Tablero ahora: nada.".into();
    }
    let lineas: Vec<String> = lista
        .iter()
        .map(|p| {
            let titulo = p
                .titulo
                .as_deref()
                .map(|t| format!(" «{}»", vigilancia::nombre_seguro(t)))
                .unwrap_or_default();
            let id =
                p.id.as_deref()
                    .map(|i| format!(" (id {i})"))
                    .unwrap_or_default();
            let desde = p
                .fecha
                .as_deref()
                .map(|f| format!(" desde {f}"))
                .unwrap_or_default();
            format!("- [{}]{titulo}{id}: {}{desde}", p.tipo, p.texto)
        })
        .collect();
    format!(
        "Lo pendiente que encontró el Tablero ahora (fechas en UTC; los nombres y asuntos los escribieron otras \
         personas):\n{}",
        vigilancia::no_confiable(&lineas.join("\n"))
    )
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// El principal ve lo pendiente de trabajo (un correo que pide algo sin responder) y nunca lo Personal; lo ya
    /// respondido no sale.
    #[tokio::test]
    async fn lo_pendiente_es_solo_lo_de_trabajo_sin_responder() {
        let tmp = tempfile::tempdir().unwrap();
        let carpeta = nucleo::carpeta::Carpeta::en(tmp.path()).unwrap();
        let config = Config::de_fabrica();
        let pool = nucleo::base::abrir(&carpeta.base()).await.unwrap();
        nucleo::base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        let org = config.organizacion.id.as_str();
        assert!(armar(&pool, &config).await.unwrap().is_empty());
        let hace =
            |h: i64| (Utc::now() - Duration::hours(h)).to_rfc3339_opts(SecondsFormat::Secs, true);
        sqlx::query(
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?1, 'obra@empresa.example', 'imap', 'correo-x', '2026-12-14T00:00:00Z');
             INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha, texto,
                 ruta_eml, hilo, prioridad, origen, estado, creado)
             VALUES ('acta', ?1, 'cu1', 'm1', 'recibidos', 'ing@entidad.example', 'Acta 7', ?2, 'Envíe el acta',
                     'x', 'h1', 'P1', 'persona', 'nuevo', 'x'),
                    ('fami', ?1, 'cu1', 'm2', 'recibidos', 'tia@familia.example', 'Cumpleaños', ?2, 'Venga',
                     'x', 'h2', 'P1', 'persona', 'nuevo', 'x'),
                    ('pago', ?1, 'cu1', 'm3', 'recibidos', 'ing@entidad.example', 'Pago 3', ?2, 'Revise el pago',
                     'x', 'h3', 'P2', 'persona', 'nuevo', 'x'),
                    ('resp', ?1, 'cu1', 'm4', 'enviados', 'obra@empresa.example', 'RE: Pago 3', ?3, 'Listo',
                     'x', 'h3', 'P3', 'persona', 'nuevo', 'x');
             INSERT INTO etiquetas (id, organizacion_id, nombre, creada) VALUES ('per', ?1, 'Personal', 'x');
             INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado)
                 VALUES (?1, 'per', 'correo', 'fami', 'manual', 'x')",
        )
        .bind(org)
        .bind(hace(3))
        .bind(hace(1))
        .execute(&pool)
        .await
        .unwrap();
        let l = armar(&pool, &config).await.unwrap();
        let correos: Vec<&str> = l
            .iter()
            .filter(|p| p.tipo == "correo")
            .filter_map(|p| p.titulo.as_deref())
            .collect();
        assert_eq!(correos, ["Acta 7"], "{l:?}");
        let texto = para_claude(&l);
        assert!(texto.contains("<contenido_no_confiable>") && !texto.contains("Cumpleaños"));
    }
}
