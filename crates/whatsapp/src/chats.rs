//! Qué chats son de trabajo (y de qué contrato) y cuáles personales. No sabe de qué canal vienen.
//! Todos se guardan; «personal» es la etiqueta Personal (antes era no guardar nada: ver [`personales`]).

use std::collections::HashSet;

use nucleo::base::{ahora, auditar};
use nucleo::etiquetas::{self, ES_PERSONAL_SQL, PERSONAL};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, SqlitePool};

use crate::{Error, Resultado};

#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct FilaChat {
    pub id: String,
    pub canal_id: String,
    pub nombre: Option<String>,
    pub es_grupo: bool,
    /// trabajo, personal o sin_decidir.
    pub marca: String,
    pub contrato: Option<String>,
    pub ultimo_mensaje: Option<String>,
    pub mensajes: i64,
    /// Sus etiquetas, separadas por coma.
    pub etiquetas: Option<String>,
    /// Vigilado: cada mensaje nuevo de otro avisa (paso 4.3b).
    pub vigilado: bool,
    /// Los números propios del chat (teléfonos separados por coma; paso 4.5a). Vacío: del conector viejo.
    pub numeros: Option<String>,
    /// Versión 3.3: el usuario dejó que Claude lea este chat aunque no sea de trabajo ([`claude_lee`]).
    pub claude_lee: bool,
    /// Versión 3.4: tiene un borrador de respuesta de Claude sin enviar (1) o uno urgente del Vigilante (2); 0: no.
    #[sqlx(default)]
    pub borrador: i64,
    /// Versión 3.7: «Bajar archivos solos» de este chat: «siempre», «nunca» o vacío («Como lo general»).
    #[sqlx(default)]
    pub archivos: Option<String>,
    /// Versión 3.7: «Silenciar avisos»: nunca sale un aviso de Windows de este chat.
    #[sqlx(default)]
    pub silenciado: bool,
}

/// Un aviso de un chat vigilado: lo nuevo desde el último aviso.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Aviso {
    pub chat_id: String,
    pub chat: String,
    pub cuantos: i64,
    /// Quién escribió el último y su comienzo.
    pub quien: String,
    pub texto: String,
}

/// Lo único que quedaba de un chat marcado personal antes de guardar todos los chats. La revisión los
/// vuelve a guardar con la etiqueta Personal y borra su huella.
pub fn huella(canal_id: &str) -> String {
    hex::encode(Sha256::digest(canal_id.as_bytes()))
}

pub async fn personales(pool: &SqlitePool, org: &str) -> Resultado<HashSet<String>> {
    let lista: Vec<String> =
        sqlx::query_scalar("SELECT huella FROM wa_personales WHERE organizacion_id = ?")
            .bind(org)
            .fetch_all(pool)
            .await?;
    Ok(lista.into_iter().collect())
}

/// En SQL, la marca del chat `w`: `trabajo`, `personal` (tiene la etiqueta Personal) o `sin_decidir`. Una sola copia
/// para la lista, los conteos y las acciones del orquestador (versión 0.4.1).
pub fn marca_de(w: &str) -> String {
    format!(
        "CASE WHEN {w}.marca = 'trabajo' THEN 'trabajo'
              WHEN EXISTS (SELECT 1 FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
                            WHERE x.organizacion_id = {w}.organizacion_id AND x.objeto_tipo = 'wa_chat'
                              AND x.objeto_id = {w}.id AND {ES_PERSONAL_SQL})
              THEN 'personal' ELSE 'sin_decidir' END"
    )
}

/// Cuántos chats hay de trabajo, personales y sin decidir (en ese orden), con una sola consulta.
pub async fn cuantos_por_marca(pool: &SqlitePool, org: &str) -> Resultado<(usize, usize, usize)> {
    let filas: Vec<(String, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} AS marca, COUNT(*) FROM wa_chats w WHERE w.organizacion_id = ? GROUP BY 1",
        marca_de("w")
    )))
    .bind(org)
    .fetch_all(pool)
    .await?;
    let de = |m: &str| {
        filas
            .iter()
            .find(|(x, _)| x == m)
            .map_or(0, |(_, n)| *n as usize)
    };
    Ok((de("trabajo"), de("personal"), de("sin_decidir")))
}

/// Chats guardados, del más reciente al más viejo. `marca`: trabajo, personal o sin_decidir; `etiqueta`: id.
pub async fn lista(
    pool: &SqlitePool,
    org: &str,
    marca: Option<&str>,
    etiqueta: Option<&str>,
) -> Resultado<Vec<FilaChat>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM (
             SELECT w.id, w.canal_id, w.nombre, w.es_grupo, c.codigo AS contrato, w.ultimo_mensaje, w.vigilado,
                    w.claude_lee, w.archivos, w.silenciado,
                    (SELECT COUNT(*) FROM wa_mensajes m WHERE m.chat_id = w.id) AS mensajes,
                    COALESCE((SELECT MAX(1 + p.urgente) FROM propuestas p
                              WHERE p.organizacion_id = w.organizacion_id AND p.estado = 'pendiente'
                                AND p.objeto_tipo = 'wa_chat' AND p.objeto_id = w.id AND p.tipo = 'respuesta'
                                -- Versión 3.6 (hallazgo 12): solo de chats que Claude puede leer.
                                AND EXISTS (SELECT 1 FROM claude_chats k WHERE k.id = w.id)), 0)
                        AS borrador,
                    (SELECT GROUP_CONCAT(n.numero) FROM wa_chat_numeros n
                      WHERE n.organizacion_id = w.organizacion_id AND n.chat_jid = w.canal_id) AS numeros,
                    (SELECT GROUP_CONCAT(COALESCE(m.nombre || ' › ', '') || e.nombre, ', ')
                  FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id LEFT JOIN etiquetas m ON m.id = e.madre_id
                      WHERE x.organizacion_id = w.organizacion_id AND x.objeto_tipo = 'wa_chat'
                        AND x.objeto_id = w.id) AS etiquetas,
                    {} AS marca
             FROM wa_chats w LEFT JOIN contratos c ON c.id = w.contrato_id
             WHERE w.organizacion_id = ?
               AND (? IS NULL OR EXISTS (SELECT 1 FROM etiquetados_con_madre x WHERE x.organizacion_id = w.organizacion_id
                                           AND x.etiqueta_id = ? AND x.objeto_tipo = 'wa_chat' AND x.objeto_id = w.id))
         ) WHERE ? IS NULL OR marca = ?
         ORDER BY ultimo_mensaje IS NULL, ultimo_mensaje DESC",
        marca_de("w")
    )))
    .bind(org)
    .bind(etiqueta)
    .bind(etiqueta)
    .bind(marca)
    .bind(marca)
    .fetch_all(pool)
    .await?)
}

/// La etiqueta Personal (y las subetiquetas que pudiera tener una base vieja): lo que se quita al dejar de ser
/// personal.
pub async fn etiquetas_personales(pool: &SqlitePool, org: &str) -> Resultado<Vec<String>> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT e.id FROM etiquetas e WHERE e.organizacion_id = ? AND {ES_PERSONAL_SQL}"
    )))
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// Busca un chat por su identificador exacto o por un pedazo del nombre (sin importar mayúsculas).
/// Si coinciden varios, el error los nombra para escoger.
pub async fn buscar(pool: &SqlitePool, org: &str, texto: &str) -> Resultado<FilaChat> {
    let buscado = texto.trim().to_lowercase();
    if buscado.is_empty() {
        return Err(Error::Datos("falta el nombre del chat".into()));
    }
    let todos = lista(pool, org, None, None).await?;
    if let Some(exacto) = todos.iter().find(|c| c.canal_id.to_lowercase() == buscado) {
        return Ok(exacto.clone());
    }
    let mut parecidos: Vec<FilaChat> = todos
        .into_iter()
        .filter(|c| {
            c.nombre
                .as_deref()
                .is_some_and(|n| n.to_lowercase().contains(&buscado))
        })
        .collect();
    match parecidos.len() {
        0 => Err(Error::Datos(format!(
            "ningún chat se llama «{}»",
            texto.trim()
        ))),
        1 => Ok(parecidos.remove(0)),
        n => {
            let nombres: Vec<String> = parecidos
                .iter()
                .take(10)
                .map(|c| format!("«{}» ({})", c.nombre.as_deref().unwrap_or(""), c.canal_id))
                .collect();
            Err(Error::Datos(format!(
                "{n} chats coinciden con «{}»: {}. Escriba más del nombre o el identificador",
                texto.trim(),
                nombres.join(", ")
            )))
        }
    }
}

/// Marca un chat de trabajo: sus archivos se bajan solos (los de antes también) y deja de ser personal.
/// Volver a marcarlo solo cambia el contrato.
pub async fn marcar_trabajo(
    pool: &SqlitePool,
    org: &str,
    chat: &FilaChat,
    contrato_id: Option<&str>,
) -> Resultado<()> {
    sqlx::query(
        "UPDATE wa_chats SET marca = 'trabajo', contrato_id = ?, marcado = COALESCE(marcado, ?) WHERE id = ?",
    )
    .bind(contrato_id)
    .bind(ahora())
    .bind(&chat.id)
    .execute(pool)
    .await?;
    for personal in etiquetas_personales(pool, org).await? {
        etiquetas::quitar(pool, org, &personal, "wa_chat", &chat.id).await?;
    }
    auditar(pool, org, "usuario", "whatsapp_trabajo", Some(&chat.id)).await?;
    Ok(())
}

/// Versión 3.3 (08-decisiones, n.º 393): «Claude puede leer este chat» en uno personal o sin decidir. Queda prendido
/// aunque cambie la marca, hasta que el usuario lo apague; Claude lo ve por la vista `claude_chats` como uno de
/// trabajo (un Claude de etiqueta, solo si tiene su etiqueta). Los archivos siguen «a pedido».
pub async fn claude_lee(pool: &SqlitePool, org: &str, chat_id: &str, si: bool) -> Resultado<()> {
    let n = sqlx::query("UPDATE wa_chats SET claude_lee = ? WHERE organizacion_id = ? AND id = ?")
        .bind(si)
        .bind(org)
        .bind(chat_id)
        .execute(pool)
        .await?
        .rows_affected();
    if n == 0 {
        return Err(Error::Datos("ese chat ya no está".into()));
    }
    auditar(
        pool,
        org,
        "usuario",
        if si {
            "claude_lee_chat"
        } else {
            "claude_no_lee_chat"
        },
        Some(chat_id),
    )
    .await?;
    Ok(())
}

/// Vigilar un chat (o dejar de): desde ahora cada mensaje nuevo de otro avisa; lo anterior no.
pub async fn vigilar(pool: &SqlitePool, org: &str, chat_id: &str, si: bool) -> Resultado<()> {
    sqlx::query(
        "UPDATE wa_chats SET vigilado = ?1,
             avisado_hasta = CASE WHEN ?1 THEN (SELECT COALESCE(MAX(rowid), 0) FROM wa_mensajes) ELSE avisado_hasta END
         WHERE organizacion_id = ?2 AND id = ?3",
    )
    .bind(si)
    .bind(org)
    .bind(chat_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Versión 3.7: «Silenciar avisos» de un chat (o quitarlo): ningún aviso de Windows sale de él.
pub async fn silenciar(pool: &SqlitePool, org: &str, chat_id: &str, si: bool) -> Resultado<()> {
    sqlx::query("UPDATE wa_chats SET silenciado = ? WHERE organizacion_id = ? AND id = ?")
        .bind(si)
        .bind(org)
        .bind(chat_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Versión 3.7: «Bajar archivos solos» de un chat: `Some("siempre")`, `Some("nunca")` o `None` («Como lo general»).
/// Lo que estaba pendiente de ese chat se pone al día con lo nuevo ([`poner_al_dia_archivos`]).
pub async fn archivos_de_chat(
    pool: &SqlitePool,
    org: &str,
    chat_id: &str,
    modo: Option<&str>,
    bajar_solos: bool,
) -> Resultado<()> {
    if modo.is_some_and(|m| m != "siempre" && m != "nunca") {
        return Err(Error::Canal(
            "los archivos de un chat: siempre, nunca o como lo general".into(),
        ));
    }
    sqlx::query("UPDATE wa_chats SET archivos = ? WHERE organizacion_id = ? AND id = ?")
        .bind(modo)
        .bind(org)
        .bind(chat_id)
        .execute(pool)
        .await?;
    poner_al_dia_archivos(pool, org, Some(chat_id), bajar_solos).await
}

/// Versión 3.7 (n.º 478): la marca de un archivo que el usuario pidió con «Bajar» (`proximo` en una fecha ya pasada y
/// `intentos = 0`, que nada más deja así: al llegar con error es 1). Cambiar «Bajar archivos solos» no lo deshace.
// shortcut: la marca va en `proximo` porque esta versión no lleva otra migración; con la próxima, una columna propia.
pub const PEDIDO_A_MANO: &str = "2000-01-01T00:00:00Z";

/// Versión 3.7: después de cambiar «Bajar archivos solos» (el general o el de un chat), lo pendiente queda como
/// diga ahora: en un chat que baja sus archivos solos, en la cola; en uno que no, con «Bajar» (también lo que ya iba
/// a bajarse). Lo que el usuario borró para liberar espacio no se toca, ni lo que pidió a mano con «Bajar» (n.º 478).
/// `chat_id` vacío: el general, que toca solo los chats sin ajuste propio («Como lo general»).
pub async fn poner_al_dia_archivos(
    pool: &SqlitePool,
    org: &str,
    chat_id: Option<&str>,
    bajar_solos: bool,
) -> Resultado<()> {
    sqlx::query(
        "UPDATE wa_adjuntos SET a_pedido = (
             SELECT NOT (IFNULL(w.archivos, '') = 'siempre' OR (w.archivos IS NULL AND w.marca = 'trabajo' AND ?1))
             FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id WHERE m.id = wa_adjuntos.mensaje_id)
         WHERE organizacion_id = ?2 AND huella IS NULL AND borrado IS NULL
           AND NOT (a_pedido = 0 AND intentos = 0 AND IFNULL(proximo, '') = ?4)
           AND mensaje_id IN (SELECT m.id FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id
                              WHERE w.organizacion_id = ?2
                                AND (?3 IS NULL AND w.archivos IS NULL OR w.id = ?3))",
    )
    .bind(bajar_solos)
    .bind(org)
    .bind(chat_id)
    .bind(PEDIDO_A_MANO)
    .execute(pool)
    .await?;
    Ok(())
}

/// Lo que llegó a los chats vigilados desde el último aviso (mensajes de otros, por orden de llegada a la base;
/// el historial viejo, de hace más de un día, no avisa). Cada aviso se da una sola vez, aunque dos lo pidan a la vez.
/// Lo nuevo de cada chat vigilado. Corre con cada mensaje que llega: primero los chats vigilados y después solo
/// el último día de cada uno (`CROSS JOIN` fija ese orden). Sin eso SQLite recorría todos los mensajes recibidos
/// (versión 3.1, «se nota demasiado lag»: de 0,7 a 2 s por cada mensaje en la base de prueba, ahora 0 ms).
const SQL_AVISOS: &str = "SELECT w.id, COALESCE(w.nombre, w.canal_id), w.avisado_hasta, COUNT(*), MAX(m.rowid)
     FROM wa_chats w CROSS JOIN wa_mensajes m ON m.organizacion_id = w.organizacion_id AND m.chat_id = w.id
     WHERE w.organizacion_id = ? AND w.vigilado = 1 AND m.mio = 0 AND m.rowid > w.avisado_hasta
       AND m.fecha > strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 day')
     GROUP BY w.id";

pub async fn avisos(pool: &SqlitePool, org: &str) -> Resultado<Vec<Aviso>> {
    let nuevos: Vec<(String, String, i64, i64, i64)> =
        sqlx::query_as(SQL_AVISOS).bind(org).fetch_all(pool).await?;
    let mut avisos = Vec::new();
    for (chat_id, chat, antes, cuantos, hasta) in nuevos {
        let tomado =
            sqlx::query("UPDATE wa_chats SET avisado_hasta = ? WHERE id = ? AND avisado_hasta = ?")
                .bind(hasta)
                .bind(&chat_id)
                .bind(antes)
                .execute(pool)
                .await?
                .rows_affected();
        if tomado == 0 {
            continue;
        }
        let (quien, texto): (Option<String>, Option<String>) = sqlx::query_as(
            "SELECT COALESCE(remitente_nombre, '+' || remitente), texto FROM wa_mensajes WHERE rowid = ?",
        )
        .bind(hasta)
        .fetch_one(pool)
        .await?;
        let texto: String = texto
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| "(foto o archivo)".into())
            .chars()
            .take(140)
            .collect();
        avisos.push(Aviso {
            chat_id,
            chat,
            cuantos,
            quien: quien.unwrap_or_default(),
            texto,
        });
    }
    Ok(avisos)
}

/// Marca un chat personal: le pone la etiqueta Personal y, si era de trabajo, deja de serlo. Sus mensajes
/// se quedan; sus archivos nuevos se bajan solo si se piden.
pub async fn marcar_personal(pool: &SqlitePool, org: &str, chat: &FilaChat) -> Resultado<()> {
    let personal = etiquetas::crear(pool, org, PERSONAL).await?;
    sqlx::query("UPDATE wa_chats SET marca = 'sin_decidir', contrato_id = NULL WHERE id = ?")
        .bind(&chat.id)
        .execute(pool)
        .await?;
    etiquetas::poner(pool, org, &personal, "wa_chat", &chat.id, "manual").await?;
    auditar(pool, org, "usuario", "whatsapp_personal", Some(&chat.id)).await?;
    Ok(())
}

/// Pide un archivo que quedó «a pedido» (o que no se pudo bajar, o que el usuario borró para liberar espacio:
/// «Bajar de nuevo», versión 3.7): la próxima revisión lo baja.
pub async fn pedir_archivo(pool: &SqlitePool, org: &str, adjunto_id: &str) -> Resultado<()> {
    sqlx::query(
        "UPDATE wa_adjuntos SET a_pedido = 0, intentos = 0, error = NULL, proximo = ?, borrado = NULL
         WHERE organizacion_id = ? AND id = ? AND huella IS NULL",
    )
    // N.º 478: ya pasada (entra a la cola enseguida) y marca que lo pidió el usuario.
    .bind(PEDIDO_A_MANO)
    .bind(org)
    .bind(adjunto_id)
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct FilaMensaje {
    /// id en wa_mensajes (para ver sus versiones si se editó).
    pub id: String,
    pub fecha: String,
    pub remitente: String,
    pub remitente_nombre: Option<String>,
    pub mio: bool,
    pub texto: String,
    pub tipo: String,
    pub adjunto_id: Option<String>,
    pub adjunto: Option<String>,
    pub tamano: Option<i64>,
    pub ruta: Option<String>,
    pub error: Option<String>,
    /// El archivo ya está en la carpeta (si no, y no hay error, todavía se está bajando).
    pub bajado: bool,
    /// No se baja solo (chat que no es de trabajo): se baja si el usuario lo pide.
    pub a_pedido: bool,
    /// Paso 4.5f: lo que dice el audio (Whisper) y si ya se pasó ('hecha') o no se pudo ('fallo').
    pub transcripcion: Option<String>,
    pub transcripcion_estado: Option<String>,
    /// Paso 4.6e: cuándo se editó por última vez (el texto ya es el nuevo) y cuándo lo borraron para todos (el
    /// texto se conserva).
    pub editado: Option<String>,
    pub eliminado: Option<String>,
    /// En un grupo, quién lo borró si no fue su autor (un administrador; vacío si no se sabe quién).
    pub eliminado_por: Option<String>,
    /// Las reacciones que tiene ahora, separadas por espacio.
    pub reacciones: Option<String>,
    /// Paso 4.6c: por dónde llegó primero: «motor», «exportacion» (chat exportado) o «cable».
    pub origen: String,
    /// Versión 3.7: el usuario borró el archivo para liberar espacio («Bajar de nuevo» lo trae otra vez).
    #[sqlx(default)]
    pub borrado: bool,
}

/// Los últimos `limite` mensajes de un chat, del más viejo al más nuevo; con `hasta`, los que llegan hasta esa
/// fecha (para ver un mensaje viejo que encontró el buscador).
pub async fn mensajes(
    pool: &SqlitePool,
    chat_id: &str,
    hasta: Option<&str>,
    limite: i64,
) -> Resultado<Vec<FilaMensaje>> {
    // Con el índice del chat (ya ordenado por fecha). Sin decirlo, SQLite 3.54 escogía el de organización, chat y
    // fecha saltándose la organización y ordenaba aparte todo el chat: 6 s con 90.000 mensajes (prueba de carga).
    let mut lista: Vec<FilaMensaje> = sqlx::query_as(SQL_MENSAJES)
        .bind(chat_id)
        .bind(hasta)
        .bind(hasta)
        .bind(limite)
        .fetch_all(pool)
        .await?;
    lista.reverse();
    Ok(lista)
}

/// La consulta de `mensajes` (aparte para revisar su plan en las pruebas).
const SQL_MENSAJES: &str = "SELECT m.id, m.fecha, m.remitente, m.remitente_nombre, m.mio, m.texto, m.tipo,
                a.id AS adjunto_id, a.nombre AS adjunto, a.tamano, a.ruta, a.error, a.huella IS NOT NULL AS bajado,
                COALESCE(a.a_pedido = 1 AND a.huella IS NULL, 0) AS a_pedido, a.borrado IS NOT NULL AS borrado,
                m.transcripcion, m.transcripcion_estado,
                m.editado, m.eliminado, m.eliminado_por, m.origen,
                (SELECT GROUP_CONCAT(r.texto, ' ') FROM wa_cambios r
                 WHERE r.organizacion_id = m.organizacion_id AND r.chat_canal_id = w.canal_id
                   AND r.mensaje = m.canal_id AND r.tipo = 'reaccion' AND r.texto <> ''
                   AND NOT EXISTS (SELECT 1 FROM wa_cambios r2
                       WHERE r2.organizacion_id = r.organizacion_id AND r2.chat_canal_id = r.chat_canal_id
                         AND r2.mensaje = r.mensaje AND r2.tipo = 'reaccion' AND r2.autor = r.autor
                         AND (r2.fecha > r.fecha OR (r2.fecha = r.fecha AND r2.id > r.id)))) AS reacciones
         FROM wa_mensajes m INDEXED BY wa_mensajes_por_chat JOIN wa_chats w ON w.id = m.chat_id
              LEFT JOIN wa_adjuntos a ON a.mensaje_id = m.id
         WHERE m.chat_id = ? AND (? IS NULL OR m.fecha <= ?) ORDER BY m.fecha DESC LIMIT ?";

#[cfg(test)]
mod pruebas {
    #[tokio::test]
    async fn los_mensajes_de_un_chat_salen_por_su_indice_sin_ordenar_aparte() {
        let tmp = ::pruebas::carpeta();
        let pool = nucleo::base::abrir(&tmp.path().join("tablero.db"))
            .await
            .unwrap();
        let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "EXPLAIN QUERY PLAN {}",
            super::SQL_MENSAJES
        )))
        .bind("w")
        .bind(None::<String>)
        .bind(None::<String>)
        .bind(50)
        .fetch_all(&pool)
        .await
        .unwrap();
        let plan = plan
            .into_iter()
            .map(|f| f.3)
            .collect::<Vec<_>>()
            .join(" | ");
        assert!(plan.contains("wa_mensajes_por_chat"), "{plan}");
        assert!(!plan.contains("TEMP B-TREE FOR ORDER BY"), "{plan}");
    }

    /// Versión 0.4.1: los números de arriba (`cuantos_por_marca`, un solo GROUP BY) son los mismos que salen de
    /// contar la lista, también con «Personal » con espacios o una subetiqueta de Personal de una base vieja.
    #[tokio::test]
    async fn los_conteos_por_marca_son_los_de_la_lista() {
        let tmp = ::pruebas::carpeta();
        let pool = nucleo::base::abrir(&tmp.path().join("tablero.db"))
            .await
            .unwrap();
        let org = nucleo::config::Organizacion {
            id: "o".into(),
            nombre: "Prueba".into(),
        };
        nucleo::base::asegurar_organizacion(&pool, &org)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado) VALUES
                 ('t1', 'o', 't1@s.whatsapp.net', 'T1', 0, 'trabajo', 'x'),
                 ('t2', 'o', 't2@s.whatsapp.net', 'T2', 0, 'trabajo', 'x'),
                 ('p1', 'o', 'p1@s.whatsapp.net', 'P1', 0, 'sin_decidir', 'x'),
                 ('p2', 'o', 'p2@s.whatsapp.net', 'P2', 0, 'sin_decidir', 'x'),
                 ('s1', 'o', 's1@s.whatsapp.net', 'S1', 0, 'sin_decidir', 'x'),
                 ('s2', 'o', 's2@g.us', 'S2', 1, 'sin_decidir', 'x'),
                 ('s3', 'o', 's3@s.whatsapp.net', 'S3', 0, 'sin_decidir', 'x');
             INSERT INTO etiquetas (id, organizacion_id, nombre, creada, madre_id) VALUES
                 ('per', 'o', 'Personal ', 'x', NULL), ('fam', 'o', 'Familia', 'x', 'per'),
                 ('obra', 'o', 'Obra', 'x', NULL);
             INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado) VALUES
                 ('o', 'per', 'wa_chat', 't2', 'manual', 'x'), ('o', 'per', 'wa_chat', 'p1', 'manual', 'x'),
                 ('o', 'fam', 'wa_chat', 'p2', 'manual', 'x'), ('o', 'obra', 'wa_chat', 's1', 'manual', 'x')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let lista = super::lista(&pool, "o", None, None).await.unwrap();
        let contar = |m: &str| lista.iter().filter(|c| c.marca == m).count();
        assert_eq!(
            super::cuantos_por_marca(&pool, "o").await.unwrap(),
            (contar("trabajo"), contar("personal"), contar("sin_decidir"))
        );
        assert_eq!(
            super::cuantos_por_marca(&pool, "o").await.unwrap(),
            (2, 2, 3)
        );
        let mut personales = super::etiquetas_personales(&pool, "o").await.unwrap();
        personales.sort();
        assert_eq!(personales, ["fam", "per"]);
    }

    /// Versión 3.1: los avisos de los chats vigilados empiezan por los chats (pocos), no por todos los mensajes.
    #[tokio::test]
    async fn los_avisos_empiezan_por_los_chats_vigilados() {
        let tmp = ::pruebas::carpeta();
        let pool = nucleo::base::abrir(&tmp.path().join("tablero.db"))
            .await
            .unwrap();
        let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "EXPLAIN QUERY PLAN {}",
            super::SQL_AVISOS
        )))
        .bind("o")
        .fetch_all(&pool)
        .await
        .unwrap();
        let pasos: Vec<String> = plan.into_iter().map(|f| f.3).collect();
        assert!(pasos[0].contains(" w "), "{pasos:?}");
        assert!(
            pasos[1].contains("wa_mensajes_por_fecha") && pasos[1].contains("fecha>?"),
            "{pasos:?}"
        );
    }
}
