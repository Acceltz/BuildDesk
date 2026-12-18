//! Versión 3.6 (08-decisiones, n.º 418): la ÚNICA regla de «este chat espera su respuesta», para «Hoy»
//! (`datos::hoy`), lo pendiente del Claude principal (`pendientes::armar`) y el resumen del día
//! (`resumen::material`, «espera respuesta»). Antes cada uno decía «el último mensaje es de otro → espera», y salían
//! grupos cuyo último mensaje era una foto de una cuadrilla o un sticker.
//!
//! Se miran los mensajes de otros DESPUÉS del último propio (y después de un «Ya está», terminado o archivado):
//! - no cuentan los stickers, los borrados para todos, ni los textos que son solo un acuse («ok», «gracias», «👍»…);
//!   las reacciones y los avisos del sistema no se guardan como mensajes;
//! - chat de una persona: espera si queda un texto, un audio, un documento, o una foto o video con texto;
//! - grupo: espera solo si uno de esos lo menciona a usted (sus números o su identificador de WhatsApp), le responde
//!   citando un mensaje suyo, o es un texto con «?». Una foto sin texto en un grupo nunca cuenta.
//!
//! También aquí lo de la migración 0031: marcar un correo o un chat como terminado o archivado (y deshacerlo).

use anyhow::{Result, bail};
use nucleo::base::SqlitePool;

/// Textos que, solos, solo acusan recibo: no piden respuesta. Se comparan sin tildes, sin mayúsculas, sin
/// signos (salvo «?») y sin letras repetidas («okkk», «graciasss»), y solo si el texto entero es eso.
pub const ACUSES: &[&str] = &[
    "ok",
    "okay",
    "oki",
    "okis",
    "listo",
    "listos",
    "gracias",
    "muchas gracias",
    "mil gracias",
    "ok gracias",
    "listo gracias",
    "dale",
    "de una",
    "recibido",
    "recibida",
    "perfecto",
    "vale",
    "bueno",
    "entendido",
    "enterado",
    "si",
    "claro",
    "excelente",
    "👍",
    "👌",
    "🙏",
    "👏",
    "✅",
    "🤝",
];

/// Cuántos mensajes de otros se miran, como mucho, después del último propio.
const MAXIMO: i64 = 400;

/// Sin tildes ni mayúsculas, sin signos (salvo «?»), sin letras repetidas y con cada emoji aparte.
fn normalizar(t: &str) -> String {
    let mut s = String::new();
    for c in t.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            // Variantes de color de piel y de emoji: «👍🏽» es «👍».
            '\u{fe0f}' | '\u{200d}' | '\u{1f3fb}'..='\u{1f3ff}' => continue,
            c if c.is_whitespace() || (c.is_ascii_punctuation() && c != '?') => ' ',
            '¡' | '¿' | '…' => ' ',
            c => c,
        };
        if c == ' ' {
            s.push(' ');
            continue;
        }
        // Un emoji va aparte aunque venga pegado a una palabra («listo👍»); repetido cuenta uno.
        if !c.is_alphanumeric() && c != '?' {
            if !s.trim_end().ends_with(c) {
                s.push(' ');
                s.push(c);
                s.push(' ');
            }
            continue;
        }
        if !s.ends_with(c) {
            s.push(c);
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// ¿El texto entero es solo un acuse de recibo? Uno de la lista, o varios juntos («listo 👍», «ok gracias 🙏»).
pub fn es_acuse(texto: &str) -> bool {
    let t = normalizar(texto);
    if t.is_empty() {
        return false;
    }
    let lista: Vec<String> = ACUSES.iter().map(|a| normalizar(a)).collect();
    if lista.contains(&t) {
        return true;
    }
    let sueltos: Vec<&str> = lista
        .iter()
        .filter(|a| !a.contains(' '))
        .map(String::as_str)
        .collect();
    t.split(' ').all(|p| sueltos.contains(&p))
}

/// Las formas en que WhatsApp nombra al usuario (sus números y sus identificadores «LID»), para ver si un mensaje de
/// un grupo lo menciona: una mención queda en el texto como «@<número>» o «@<LID>».
// shortcut: la base no guarda las menciones (solo el texto); se buscan «@<número>» y «@<LID>» en el texto. Los LID
// propios salen de los mensajes propios ya guardados y de la agenda (wa_contactos); uno que nunca se vio no se reconoce.
pub struct Propios(Vec<String>);

impl Propios {
    pub async fn leer(pool: &SqlitePool, org: &str) -> Result<Self> {
        let crudos: Vec<String> = sqlx::query_scalar(
            "SELECT numero FROM wa_cuentas WHERE organizacion_id = ?1 AND numero IS NOT NULL
             UNION SELECT DISTINCT remitente FROM wa_mensajes WHERE organizacion_id = ?1 AND mio = 1
             UNION SELECT c.alterno FROM wa_contactos c JOIN wa_cuentas k ON k.organizacion_id = c.organizacion_id
                   AND c.jid = k.numero || '@s.whatsapp.net' WHERE c.organizacion_id = ?1 AND c.alterno IS NOT NULL
             UNION SELECT c.jid FROM wa_contactos c JOIN wa_cuentas k ON k.organizacion_id = c.organizacion_id
                   AND c.alterno = k.numero || '@s.whatsapp.net' WHERE c.organizacion_id = ?1",
        )
        .bind(org)
        .fetch_all(pool)
        .await?;
        Ok(Self::de(crudos.iter().map(String::as_str)))
    }

    /// Solo la parte de dígitos (sin «@servidor» ni «:dispositivo»); las de menos de 6 dígitos no sirven.
    fn de<'a>(crudos: impl Iterator<Item = &'a str>) -> Self {
        let mut v: Vec<String> = crudos
            .filter_map(|c| c.split(['@', ':']).next())
            .map(|c| c.trim_start_matches('+').to_string())
            .filter(|c| c.len() >= 6 && c.chars().all(|x| x.is_ascii_digit()))
            .collect();
        v.sort();
        v.dedup();
        Propios(v)
    }

    fn mencionado(&self, texto: &str) -> bool {
        self.0.iter().any(|n| {
            texto.match_indices(&format!("@{n}")).any(|(i, m)| {
                // «@5730000000012» no es una mención de «@573000000001».
                !texto[i + m.len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_digit())
            })
        })
    }
}

#[derive(sqlx::FromRow)]
struct Mensaje {
    id: String,
    fecha: String,
    tipo: String,
    texto: String,
    eliminado: bool,
    /// Responde (cita) un mensaje propio.
    cita_mio: bool,
}

/// ¿Este mensaje de otra persona pide respuesta?
fn pide_respuesta(m: &Mensaje, es_grupo: bool, propios: &Propios) -> bool {
    let texto = m.texto.trim();
    if m.eliminado || m.tipo == "sticker" {
        return false;
    }
    let con_texto = !texto.is_empty() && !es_acuse(texto);
    let cuenta = match m.tipo.as_str() {
        "audio" | "document" => true,
        // Fotos, videos, texto y lo demás (ubicaciones, contactos…): solo con texto que no sea un acuse.
        _ => con_texto,
    };
    if !cuenta {
        return false;
    }
    if !es_grupo {
        return true;
    }
    m.cita_mio || propios.mencionado(texto) || (con_texto && texto.contains('?'))
}

/// Los mensajes de otros en un chat, desde `desde`, después del último propio (si `tras_lo_propio`) y después de
/// la marca de terminado o archivado, del más viejo al más nuevo.
async fn mensajes(
    pool: &SqlitePool,
    org: &str,
    chat_id: &str,
    desde: &str,
    tras_lo_propio: bool,
) -> Result<Vec<Mensaje>> {
    // Versión 3.6 (n.º 426): los 400 MÁS NUEVOS (antes, los más viejos: una mención al final de un chat largo no se
    // veía), y se voltean para ir del más viejo al más nuevo.
    let mut lista: Vec<Mensaje> = sqlx::query_as(
        "SELECT m.id, m.fecha, m.tipo, m.texto, m.eliminado IS NOT NULL AS eliminado,
                (m.citado IS NOT NULL AND EXISTS (SELECT 1 FROM wa_mensajes y WHERE y.chat_id = m.chat_id
                    AND y.canal_id = m.citado AND y.mio = 1)) AS cita_mio
         FROM wa_mensajes m
         WHERE m.organizacion_id = ?1 AND m.chat_id = ?2 AND m.fecha >= ?3 AND m.mio = 0
           AND (?4 = 0 OR m.fecha > COALESCE((SELECT x.fecha FROM wa_mensajes x WHERE x.organizacion_id = ?1
                  AND x.chat_id = ?2 AND x.mio = 1 AND x.fecha >= ?3 ORDER BY x.fecha DESC LIMIT 1), ''))
           AND m.fecha > COALESCE((SELECT e.fecha FROM claude_resumen_estados e WHERE e.organizacion_id = ?1
                  AND e.objeto_tipo = 'wa_chat' AND e.objeto_id = ?2), '')
         ORDER BY m.fecha DESC, m.rowid DESC LIMIT ?5",
    )
    .bind(org)
    .bind(chat_id)
    .bind(desde)
    .bind(tras_lo_propio)
    .bind(MAXIMO)
    .fetch_all(pool)
    .await?;
    lista.reverse();
    Ok(lista)
}

/// Un chat que espera respuesta.
#[derive(Debug, Clone, PartialEq)]
pub struct Espera {
    /// El primer mensaje sin responder que pide respuesta (desde cuándo espera).
    pub desde: String,
    /// El último que pide respuesta (el que se muestra).
    pub mensaje: String,
}

/// ¿El chat espera respuesta, mirando lo de otros desde `desde`? (ver arriba la regla).
pub async fn espera(
    pool: &SqlitePool,
    org: &str,
    chat_id: &str,
    es_grupo: bool,
    desde: &str,
    propios: &Propios,
) -> Result<Option<Espera>> {
    let lista = mensajes(pool, org, chat_id, desde, true).await?;
    let mut piden = lista
        .iter()
        .filter(|m| pide_respuesta(m, es_grupo, propios));
    let Some(primero) = piden.next() else {
        return Ok(None);
    };
    let ultimo = piden.next_back().unwrap_or(primero);
    Ok(Some(Espera {
        desde: primero.fecha.clone(),
        mensaje: ultimo.id.clone(),
    }))
}

// ---------------------------------------------------------------- terminado y archivado (migración 0031)

/// `terminado` o `archivado`, y cuándo se marcó.
pub async fn marca(
    pool: &SqlitePool,
    org: &str,
    objeto_tipo: &str,
    objeto_id: &str,
) -> Result<Option<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT estado, fecha FROM claude_resumen_estados
         WHERE organizacion_id = ? AND objeto_tipo = ? AND objeto_id = ?",
    )
    .bind(org)
    .bind(objeto_tipo)
    .bind(objeto_id)
    .fetch_optional(pool)
    .await?)
}

/// El estado de un chat: `terminado` o `archivado` mientras nadie escriba algo que pida respuesta después de la
/// marca; `None` (pendiente) si no tiene marca o si ya llegó algo nuevo.
pub async fn estado_chat(
    pool: &SqlitePool,
    org: &str,
    chat_id: &str,
    propios: &Propios,
) -> Result<Option<String>> {
    let Some((estado, fecha)) = marca(pool, org, "wa_chat", chat_id).await? else {
        return Ok(None);
    };
    let es_grupo: bool = sqlx::query_scalar(
        "SELECT COALESCE((SELECT es_grupo FROM wa_chats WHERE organizacion_id = ? AND id = ?), 0)",
    )
    .bind(org)
    .bind(chat_id)
    .fetch_one(pool)
    .await?;
    let nuevo = mensajes(pool, org, chat_id, &fecha, false)
        .await?
        .iter()
        .any(|m| pide_respuesta(m, es_grupo, propios));
    Ok((!nuevo).then_some(estado))
}

/// El estado de un correo: el de su marca, o `terminado` si ya está hecho (por el botón «Hecho» de siempre).
pub async fn estado_correo(pool: &SqlitePool, org: &str, id: &str) -> Result<Option<String>> {
    if let Some((estado, _)) = marca(pool, org, "correo", id).await? {
        return Ok(Some(estado));
    }
    let hecho: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM correos WHERE organizacion_id = ? AND id = ? AND estado = 'hecho')",
    )
    .bind(org)
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(hecho.then(|| "terminado".to_string()))
}

/// Marca un correo (`correo`) o un chat (`wa_chat`) como `terminado` o `archivado`; `None` lo deja pendiente otra
/// vez (deshacer). Un correo terminado se marca hecho por el camino de siempre (`correo::pendientes::marcar_hecho`,
/// que también cierra los anteriores de su conversación); al deshacerlo vuelve a no hecho. Archivar no toca el
/// correo ni el chat.
pub async fn marcar(
    pool: &SqlitePool,
    org: &str,
    objeto_tipo: &str,
    objeto_id: &str,
    estado: Option<&str>,
) -> Result<()> {
    let existe = match objeto_tipo {
        "correo" => "SELECT EXISTS (SELECT 1 FROM correos WHERE organizacion_id = ? AND id = ?)",
        "wa_chat" => "SELECT EXISTS (SELECT 1 FROM wa_chats WHERE organizacion_id = ? AND id = ?)",
        _ => bail!("solo se marcan correos y chats"),
    };
    if !matches!(estado, None | Some("terminado" | "archivado")) {
        bail!("el estado es terminado, archivado o pendiente");
    }
    let hay: bool = sqlx::query_scalar(existe)
        .bind(org)
        .bind(objeto_id)
        .fetch_one(pool)
        .await?;
    if !hay {
        bail!("ese correo o chat ya no está");
    }
    let antes = marca(pool, org, objeto_tipo, objeto_id).await?;
    match estado {
        Some(estado) => {
            sqlx::query(
                "INSERT INTO claude_resumen_estados (organizacion_id, objeto_tipo, objeto_id, estado, fecha)
                 VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT (organizacion_id, objeto_tipo, objeto_id)
                 DO UPDATE SET estado = excluded.estado, fecha = excluded.fecha",
            )
            .bind(org)
            .bind(objeto_tipo)
            .bind(objeto_id)
            .bind(estado)
            .bind(nucleo::base::ahora())
            .execute(pool)
            .await?;
        }
        None => {
            sqlx::query(
                "DELETE FROM claude_resumen_estados WHERE organizacion_id = ? AND objeto_tipo = ? AND objeto_id = ?",
            )
            .bind(org)
            .bind(objeto_tipo)
            .bind(objeto_id)
            .execute(pool)
            .await?;
        }
    }
    if objeto_tipo == "correo" {
        let era_terminado = antes.as_ref().is_none_or(|(e, _)| e == "terminado");
        match estado {
            Some("terminado") => {
                correo::pendientes::marcar_hecho(pool, org, objeto_id, true).await?;
            }
            // Deshacer un terminado (o un «Hecho» de siempre) lo vuelve a no hecho.
            None if era_terminado => {
                correo::pendientes::marcar_hecho(pool, org, objeto_id, false).await?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// 0.4.1 (n.º 698): al quitar «Hecho» a un correo (en Correo, el clic derecho o una acción de Claude), su «Terminado» del
/// resumen del día también se va: «Terminado» y «Hecho» son lo mismo y no pueden quedar distintos. «Archivado» se
/// queda (solo lo saca del resumen).
pub async fn quitar_terminado(pool: &SqlitePool, org: &str, correo_id: &str) -> Result<()> {
    sqlx::query(
        "DELETE FROM claude_resumen_estados
         WHERE organizacion_id = ? AND objeto_tipo = 'correo' AND objeto_id = ? AND estado = 'terminado'",
    )
    .bind(org)
    .bind(correo_id)
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn m(tipo: &str, texto: &str) -> Mensaje {
        Mensaje {
            id: "m".into(),
            fecha: "x".into(),
            tipo: tipo.into(),
            texto: texto.into(),
            eliminado: false,
            cita_mio: false,
        }
    }

    #[test]
    fn los_acuses_cortos_no_piden_respuesta() {
        for t in [
            "ok",
            "Ok.",
            "OKKK",
            "Listo!",
            "gracias",
            "Muchas gracias!!",
            "Ok, gracias",
            "dale",
            "👍",
            "👍🏽👍",
            "De una",
            "recibido",
            "Sí",
            "entendido.",
            "listo 👍",
            "listo👍",
            "Ok gracias 🙏",
        ] {
            assert!(es_acuse(t), "{t}");
        }
        for t in [
            "ok?",
            "listo, mañana le mando el acta",
            "gracias, ¿y el plano?",
            "",
            "no",
        ] {
            assert!(!es_acuse(t), "{t}");
        }
    }

    #[test]
    fn la_regla_de_persona_y_de_grupo() {
        let yo = Propios::de(
            [
                "573000000001",
                "100000000000051@lid",
                "57300:3@s.whatsapp.net",
            ]
            .into_iter(),
        );
        // Chat de una persona.
        assert!(pide_respuesta(
            &m("texto", "¿Ya mandó el acta?"),
            false,
            &yo
        ));
        assert!(pide_respuesta(
            &m("texto", "Mañana voy a la obra"),
            false,
            &yo
        ));
        assert!(pide_respuesta(&m("audio", ""), false, &yo));
        assert!(pide_respuesta(&m("document", "acta.pdf"), false, &yo));
        assert!(pide_respuesta(&m("image", "Así quedó el muro"), false, &yo));
        assert!(!pide_respuesta(&m("image", ""), false, &yo));
        assert!(!pide_respuesta(&m("sticker", ""), false, &yo));
        assert!(!pide_respuesta(&m("texto", "ok"), false, &yo));
        let mut borrado = m("texto", "¿Viene?");
        borrado.eliminado = true;
        assert!(!pide_respuesta(&borrado, false, &yo));
        // Grupo.
        assert!(
            !pide_respuesta(&m("image", ""), true, &yo),
            "foto de la cuadrilla"
        );
        assert!(!pide_respuesta(&m("texto", "Fundida la placa"), true, &yo));
        assert!(!pide_respuesta(&m("document", "informe.pdf"), true, &yo));
        assert!(pide_respuesta(
            &m("texto", "¿Quién firma el acta?"),
            true,
            &yo
        ));
        assert!(pide_respuesta(
            &m("texto", "@573000000001 revise esto"),
            true,
            &yo
        ));
        assert!(
            pide_respuesta(&m("image", "@100000000000051 mire"), true, &yo),
            "mención por LID"
        );
        assert!(
            !pide_respuesta(&m("texto", "@5730000000019 revise"), true, &yo),
            "otro número"
        );
        assert!(pide_respuesta(&m("texto", "@573000000001 ok"), true, &yo));
        let mut cita = m("texto", "Así es");
        cita.cita_mio = true;
        assert!(pide_respuesta(&cita, true, &yo));
    }
}
