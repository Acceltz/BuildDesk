//! Paso 4.5j: lo pendiente que mira el Claude principal, en todo lo que Claude puede leer (vistas `claude_correos` y
//! `claude_chats`, nunca lo Personal): preguntas sin responder, chats y correos esperando respuesta, lo que quedó a
//! medias en las conversaciones de etiqueta y las propuestas sin revisar. Lo arma el Tablero con la base (rápido, sin
//! gastar consultas y sin inventar nada); se muestra en «Hoy» junto al resumen del día y el Claude principal lo
//! recibe cada vez que el usuario le pregunta. Solo se lee.

use anyhow::Result;
use chrono::{Duration, SecondsFormat, Utc};
use nucleo::base::SqlitePool;
use nucleo::config::Config;
use serde::Serialize;

use super::vigilancia;

pub mod esperando;

/// Lo que se mira hacia atrás.
const DIAS: i64 = 7;
/// Cuántos chats y correos se nombran uno por uno.
const MAXIMO: i64 = 15;

/// Algo pendiente. `titulo` (nombre del chat, asunto del correo, nombre de la etiqueta) puede venir de otra persona:
/// la pantalla lo escapa y a Claude le llega como dato no confiable.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Pendiente {
    /// `preguntas`, `chat`, `borrador`, `correo`, `etiqueta` o `propuestas`.
    pub tipo: &'static str,
    pub texto: String,
    /// El chat, el correo o la conversación (`etiqueta:<id>`) para abrirlo.
    pub id: Option<String>,
    pub titulo: Option<String>,
    /// Desde cuándo espera (UTC).
    pub fecha: Option<String>,
    /// Versión 3.4: en un borrador de respuesta, la propuesta (para enviarlo o copiarlo desde «Hoy»).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub propuesta: Option<String>,
}

fn pendiente(tipo: &'static str, texto: String) -> Pendiente {
    Pendiente {
        tipo,
        texto,
        id: None,
        titulo: None,
        fecha: None,
        propuesta: None,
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

    // Versión 3.4: los borradores de respuesta de Claude sin enviar (los que dejó el Vigilante y los que se le
    // pidieron), uno por uno: el chat ya tiene qué responder.
    let borradores: Vec<(String, String, String, String, String, bool)> = sqlx::query_as(
        "SELECT p.id, w.id, COALESCE(w.nombre, w.canal_id), p.valor, p.creada, p.urgente FROM propuestas p
         JOIN claude_chats w ON w.organizacion_id = p.organizacion_id AND w.id = p.objeto_id
         WHERE p.organizacion_id = ? AND p.estado = 'pendiente' AND p.objeto_tipo = 'wa_chat' AND p.tipo = 'respuesta'
         ORDER BY p.urgente DESC, p.creada DESC",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    let total = borradores.len() as i64;
    let sin_enviar = total;
    for (propuesta, id, nombre, valor, fecha, urgente) in
        borradores.into_iter().take(MAXIMO as usize)
    {
        let corto: String = valor.chars().take(160).collect();
        lista.push(Pendiente {
            tipo: "borrador",
            texto: format!(
                "{}Borrador de respuesta sin enviar: «{corto}{}»",
                if urgente { "URGENTE. " } else { "" },
                if corto.len() < valor.len() { "…" } else { "" }
            ),
            id: Some(id),
            titulo: Some(nombre),
            fecha: Some(fecha),
            propuesta: Some(propuesta),
        });
    }
    if total > MAXIMO {
        lista.push(pendiente(
            "borrador",
            format!(
                "… y {} borrador(es) más sin enviar (en Propuestas)",
                total - MAXIMO
            ),
        ));
    }

    // Chats de trabajo que esperan su respuesta, con la misma regla de «Hoy» y del resumen (versión 3.6:
    // `esperando`; sin los terminados o archivados ni los que ya tienen un borrador: salen arriba).
    let candidatos: Vec<(String, String, bool)> = sqlx::query_as(
        "SELECT w.id, COALESCE(w.nombre, w.canal_id), w.es_grupo FROM claude_chats w
         WHERE w.organizacion_id = ? AND w.ultimo_mensaje >= ?
           AND NOT EXISTS (SELECT 1 FROM propuestas p WHERE p.organizacion_id = w.organizacion_id
                             AND p.estado = 'pendiente' AND p.objeto_tipo = 'wa_chat' AND p.objeto_id = w.id
                             AND p.tipo = 'respuesta')
         ORDER BY w.ultimo_mensaje DESC",
    )
    .bind(org)
    .bind(&desde)
    .fetch_all(pool)
    .await?;
    let propios = esperando::Propios::leer(pool, org).await?;
    let mut chats = Vec::new();
    for (id, nombre, es_grupo) in candidatos {
        if let Some(e) = esperando::espera(pool, org, &id, es_grupo, &desde, &propios).await? {
            chats.push((id, nombre, e.desde));
        }
    }
    chats.sort_by(|a, b| b.2.cmp(&a.2));
    let total = chats.len() as i64;
    for (id, nombre, fecha) in chats.into_iter().take(MAXIMO as usize) {
        lista.push(Pendiente {
            tipo: "chat",
            texto: "Chat esperando su respuesta".into(),
            id: Some(id),
            titulo: Some(nombre),
            fecha: Some(fecha),
            propuesta: None,
        });
    }
    if total > MAXIMO {
        lista.push(pendiente(
            "chat",
            format!("… y {} chat(s) más esperando respuesta", total - MAXIMO),
        ));
    }

    // Correos que piden algo (P1 o P2), sin hacer, sin archivar y sin respuesta en su hilo.
    let correos: Vec<(String, Option<String>, String, Option<String>)> = sqlx::query_as(
        "SELECT c.id, c.asunto, c.fecha, c.prioridad FROM claude_correos c
         WHERE c.organizacion_id = ? AND c.carpeta = 'recibidos' AND c.estado <> 'hecho'
           AND c.prioridad IN ('P1', 'P2') AND c.fecha >= ?
           AND NOT EXISTS (SELECT 1 FROM claude_resumen_estados e WHERE e.organizacion_id = c.organizacion_id
                             AND e.objeto_tipo = 'correo' AND e.objeto_id = c.id)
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
            propuesta: None,
        });
    }
    if total > MAXIMO {
        lista.push(pendiente(
            "correo",
            format!("… y {} correo(s) más sin responder", total - MAXIMO),
        ));
    }

    // Conversaciones de etiqueta que quedaron a medias: lo último fue una pregunta del usuario o un error.
    // Versión 3.5: también las de las subetiquetas (su Claude va con el de su madre), con «Madre › Sub».
    let medias: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT e.id, {} FROM claude_conversaciones c
         JOIN claude_etiquetas_activas k ON k.organizacion_id = c.organizacion_id AND k.etiqueta_id = c.etiqueta_id
         JOIN etiquetas e ON e.id = c.etiqueta_id
         WHERE c.organizacion_id = ? AND c.tipo = 'etiqueta' AND c.cerrada IS NULL
           AND (SELECT m.rol FROM claude_mensajes m WHERE m.conversacion_id = c.id
                ORDER BY m.fecha DESC, m.rowid DESC LIMIT 1) IN ('usuario', 'error')
         ORDER BY 2 COLLATE NOCASE",
        nucleo::etiquetas::RUTA_SQL
    )))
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
            propuesta: None,
        });
    }

    // Sin contar los borradores de arriba (ya salen uno por uno).
    let propuestas =
        (crate::propuestas::pendientes(pool, org, true).await?.len() as i64 - sin_enviar).max(0);
    if propuestas > 0 {
        lista.push(pendiente(
            "propuestas",
            format!("{propuestas} propuesta(s) más de Claude sin revisar"),
        ));
    }
    Ok(lista)
}

/// Lo pendiente para el Claude principal: los nombres y asuntos los escribieron otras personas, así que todo va en
/// un bloque de datos no confiables.
pub fn para_claude(lista: &[Pendiente]) -> String {
    if lista.is_empty() {
        return "Lo pendiente que encontró BuildDesk ahora: nada.".into();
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
        "Lo pendiente que encontró BuildDesk ahora (fechas en UTC; los nombres y asuntos los escribieron otras \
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
        let tmp = ::pruebas::carpeta();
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

        // Versión 3.4: un borrador sin enviar sale solo (con su propuesta) y no se cuenta otra vez abajo.
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
                 VALUES ('obra', ?1, '573000000001@s.whatsapp.net', 'Obra', 0, 'trabajo', 'x');
             INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, estado, creada, urgente)
                 VALUES ('b1', ?1, 'wa_chat', 'obra', 'respuesta', 'Listo', 'pendiente', 'x', 1),
                        ('p1', ?1, 'correo', 'acta', 'prioridad', 'P2', 'pendiente', 'x', 0)",
        )
        .bind(org)
        .execute(&pool)
        .await
        .unwrap();
        let l = armar(&pool, &config).await.unwrap();
        let b = l
            .iter()
            .find(|p| p.tipo == "borrador")
            .expect("el borrador");
        assert_eq!(b.propuesta.as_deref(), Some("b1"));
        assert!(b.texto.contains("URGENTE"), "{b:?}");
        let resto: Vec<&str> = l
            .iter()
            .filter(|p| p.tipo == "propuestas")
            .map(|p| p.texto.as_str())
            .collect();
        assert_eq!(resto, ["1 propuesta(s) más de Claude sin revisar"]);
    }

    /// Versión 3.6 (n.º 426): en un grupo con más de 400 mensajes de otros, la mención al final cuenta (antes se
    /// miraban los 400 más viejos y nunca se llegaba a ella).
    #[tokio::test]
    async fn una_mencion_al_final_de_un_chat_largo_espera() {
        let tmp = ::pruebas::carpeta();
        let carpeta = nucleo::carpeta::Carpeta::en(tmp.path()).unwrap();
        let config = Config::de_fabrica();
        let pool = nucleo::base::abrir(&carpeta.base()).await.unwrap();
        nucleo::base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        let org = config.organizacion.id.as_str();
        let hace =
            |s: i64| (Utc::now() - Duration::seconds(s)).to_rfc3339_opts(SecondsFormat::Secs, true);
        sqlx::query(
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
                 VALUES ('n1', ?1, 'Obra', '573000000001', 'x');
             INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, ultimo_mensaje, creado)
                 VALUES ('largo', ?1, 'largo@g.us', 'Cuadrillas', 1, 'trabajo', ?2, 'x');
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 450)
             INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
                 SELECT 'f' || i, ?1, 'largo', 'F' || i, '573000000009', 0,
                        strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-' || (3000 - i) || ' seconds'), '', 'image', 'x'
                 FROM n;
             INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
                 VALUES ('ultimo', ?1, 'largo', 'U', '573000000009', 0, ?2, '@573000000001 revise el acta', 'texto',
                         'x')",
        )
        .bind(org)
        .bind(hace(60))
        .execute(&pool)
        .await
        .unwrap();
        let esperan: Vec<String> = armar(&pool, &config)
            .await
            .unwrap()
            .into_iter()
            .filter(|p| p.tipo == "chat")
            .filter_map(|p| p.id)
            .collect();
        assert_eq!(esperan, ["largo"]);
    }

    /// Versión 3.6 (hallazgo 17): un chat espera solo si de verdad le piden algo; «Ya está» lo saca y algo nuevo
    /// que pida respuesta lo devuelve. Lo mismo ve el Claude principal.
    #[tokio::test]
    async fn solo_esperan_los_chats_que_piden_respuesta() {
        let tmp = ::pruebas::carpeta();
        let carpeta = nucleo::carpeta::Carpeta::en(tmp.path()).unwrap();
        let config = Config::de_fabrica();
        let pool = nucleo::base::abrir(&carpeta.base()).await.unwrap();
        nucleo::base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        let org = config.organizacion.id.as_str();
        let hace =
            |h: i64| (Utc::now() - Duration::hours(h)).to_rfc3339_opts(SecondsFormat::Secs, true);
        // (chat, es grupo, [(mío, tipo, texto)]) del más viejo al más nuevo.
        type Chat = (
            &'static str,
            bool,
            &'static [(bool, &'static str, &'static str)],
        );
        let chats: [Chat; 7] = [
            (
                "foto",
                true,
                &[(true, "texto", "Manden el reporte"), (false, "image", "")],
            ),
            (
                "sticker",
                false,
                &[
                    (false, "texto", "¿Listo el acta?"),
                    (true, "texto", "Sí"),
                    (false, "sticker", ""),
                ],
            ),
            (
                "ok",
                false,
                &[
                    (true, "texto", "Ya la mandé"),
                    (false, "texto", "Ok, gracias"),
                ],
            ),
            (
                "pregunta",
                false,
                &[(false, "texto", "¿Me manda el plano?")],
            ),
            (
                "mencion",
                true,
                &[(false, "texto", "@573000000001 revise el acta")],
            ),
            (
                "charla",
                true,
                &[
                    (false, "texto", "Fundida la placa"),
                    (false, "document", "informe.pdf"),
                ],
            ),
            (
                "respondido",
                false,
                &[
                    (false, "texto", "¿Viene mañana?"),
                    (true, "texto", "Sí, a las 8"),
                ],
            ),
        ];
        sqlx::query(
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
             VALUES ('n1', ?, 'Obra', '573000000001', 'x')",
        )
        .bind(org)
        .execute(&pool)
        .await
        .unwrap();
        for (chat, grupo, mensajes) in chats {
            sqlx::query(
                "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, ultimo_mensaje, creado)
                 VALUES (?1, ?2, ?1 || '@g.us', ?1, ?3, 'trabajo', ?4, 'x')",
            )
            .bind(chat)
            .bind(org)
            .bind(grupo)
            .bind(hace(1))
            .execute(&pool)
            .await
            .unwrap();
            for (n, (mio, tipo, texto)) in mensajes.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto,
                         tipo, creado) VALUES (?1 || ?2, ?3, ?1, ?1 || ?2, ?4, ?5, ?6, ?7, ?8, 'x')",
                )
                .bind(chat)
                .bind(n as i64)
                .bind(org)
                .bind(if *mio { "573000000001" } else { "573000000099" })
                .bind(mio)
                .bind(hace(10 - n as i64))
                .bind(texto)
                .bind(tipo)
                .execute(&pool)
                .await
                .unwrap();
            }
        }
        let esperan = || async {
            let mut v: Vec<String> = armar(&pool, &config)
                .await
                .unwrap()
                .into_iter()
                .filter(|p| p.tipo == "chat")
                .filter_map(|p| p.id)
                .collect();
            v.sort();
            v
        };
        assert_eq!(esperan().await, ["mencion", "pregunta"]);
        assert!(para_claude(&armar(&pool, &config).await.unwrap()).contains("pregunta"));

        // «Ya está»: deja de esperar. Un sticker después no lo devuelve; una pregunta nueva, sí.
        esperando::marcar(&pool, org, "wa_chat", "pregunta", Some("terminado"))
            .await
            .unwrap();
        assert_eq!(esperan().await, ["mencion"]);
        let nuevo = |id: &'static str, tipo: &'static str, texto: &'static str| {
            sqlx::query(
                "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                     creado) VALUES (?1, ?2, 'pregunta', ?1, '573000000099', 0, ?3, ?4, ?5, 'x')",
            )
            .bind(id)
            .bind(org)
            .bind((Utc::now() + Duration::seconds(5)).to_rfc3339_opts(SecondsFormat::Secs, true))
            .bind(texto)
            .bind(tipo)
            .execute(&pool)
        };
        nuevo("n1", "sticker", "").await.unwrap();
        assert_eq!(esperan().await, ["mencion"]);
        nuevo("n2", "texto", "¿Y el plano?").await.unwrap();
        assert_eq!(esperan().await, ["mencion", "pregunta"]);
    }
}
