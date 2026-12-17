//! Lo que Claude propone (paso 4.3a) y el usuario acepta o descarta en la app. Nada cambia hasta que el usuario
//! acepta, y una respuesta aceptada solo se copia: no se envía nada (08-decisiones, n.º 117-120).

use anyhow::{Context, Result, bail};
use correo::pendientes::{self, Cuales};
use nucleo::base::{self, SqlitePool, ahora};
use nucleo::{contratos, etiquetas, personas};
use serde::Serialize;

/// Más de esto pendiente y Claude no puede dejar más (que no llene la lista).
pub const TOPE_PENDIENTES: i64 = 300;

/// Una propuesta pendiente, con lo necesario para mostrarla.
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
pub struct Propuesta {
    pub id: String,
    /// correo o wa_chat.
    pub objeto_tipo: String,
    pub objeto_id: String,
    /// El asunto del correo o el nombre del chat.
    pub objeto: Option<String>,
    /// respuesta, contrato, etiqueta o prioridad.
    pub tipo: String,
    pub valor: String,
    pub motivo: Option<String>,
    pub creada: String,
    /// Versión 3.4: el chat desde cuyo panel se le pidió a Claude (un borrador para otro chat sale también allí).
    #[sqlx(default)]
    pub pedido_en: Option<String>,
    /// Versión 3.4: lo dejó el Vigilante de Claude solo, al leer lo nuevo del chat.
    #[sqlx(default)]
    pub automatica: bool,
    /// Versión 3.4: el Vigilante dijo que es urgente.
    #[sqlx(default)]
    pub urgente: bool,
    /// Versión 3.5 (n.º 401): el borrador del Vigilante tiene su sesión de Claude Code («Abrir en terminal»).
    #[sqlx(default)]
    pub con_sesion: bool,
}

/// Deja una propuesta, solo sobre lo que Claude puede leer (las vistas de trabajo). Si ya hay una igual
/// pendiente, devuelve esa.
pub async fn proponer(
    pool: &SqlitePool,
    org: &str,
    objeto_tipo: &str,
    objeto_id: &str,
    tipo: &str,
    valor: &str,
    motivo: Option<&str>,
) -> Result<String> {
    proponer_desde(pool, org, objeto_tipo, objeto_id, tipo, valor, motivo, None).await
}

/// Como [`proponer`], anotando desde qué chat se le pidió a Claude (versión 3.4; el conector lo sabe por
/// `TABLERO_DESDE_CHAT`): así un borrador para otro chat sale también en el panel donde se pidió.
#[allow(clippy::too_many_arguments)]
pub async fn proponer_desde(
    pool: &SqlitePool,
    org: &str,
    objeto_tipo: &str,
    objeto_id: &str,
    tipo: &str,
    valor: &str,
    motivo: Option<&str>,
    pedido_en: Option<&str>,
) -> Result<String> {
    let id = proponer_sin_chat(pool, org, objeto_tipo, objeto_id, tipo, valor, motivo).await?;
    if let Some(chat) = pedido_en.map(str::trim).filter(|c| !c.is_empty()) {
        sqlx::query(
            "UPDATE propuestas SET pedido_en = COALESCE(pedido_en, ?) WHERE organizacion_id = ? AND id = ?",
        )
        .bind(chat)
        .bind(org)
        .bind(&id)
        .execute(pool)
        .await?;
    }
    Ok(id)
}

async fn proponer_sin_chat(
    pool: &SqlitePool,
    org: &str,
    objeto_tipo: &str,
    objeto_id: &str,
    tipo: &str,
    valor: &str,
    motivo: Option<&str>,
) -> Result<String> {
    let valor = valor.trim();
    let visible: i64 = match objeto_tipo {
        "correo" => {
            sqlx::query_scalar(
                "SELECT COUNT(*) FROM claude_correos WHERE organizacion_id = ? AND id = ?",
            )
            .bind(org)
            .bind(objeto_id)
            .fetch_one(pool)
            .await?
        }
        "wa_chat" => {
            sqlx::query_scalar(
                "SELECT COUNT(*) FROM claude_chats WHERE organizacion_id = ? AND id = ?",
            )
            .bind(org)
            .bind(objeto_id)
            .fetch_one(pool)
            .await?
        }
        _ => bail!("«sobre» debe ser correo o chat"),
    };
    if visible == 0 {
        bail!(
            "no hay un {} de trabajo con ese id",
            if objeto_tipo == "correo" {
                "correo"
            } else {
                "chat"
            }
        );
    }
    match tipo {
        "respuesta" if valor.is_empty() || valor.chars().count() > 10_000 => {
            bail!("la respuesta debe tener texto (hasta 10.000 letras)")
        }
        "etiqueta" if valor.is_empty() || valor.chars().count() > 40 => {
            bail!("la etiqueta debe tener nombre (hasta 40 letras)")
        }
        "prioridad" if objeto_tipo != "correo" => bail!("la prioridad es solo para correos"),
        "persona" => {
            let de_uno: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM claude_chats WHERE organizacion_id = ? AND id = ? AND es_grupo = 0",
            )
            .bind(org)
            .bind(objeto_id)
            .fetch_one(pool)
            .await?;
            if objeto_tipo != "wa_chat" || de_uno == 0 {
                bail!("«persona» es solo para chats de una persona (no grupos)");
            }
            let escribe: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM claude_correos WHERE organizacion_id = ? AND LOWER(remitente) = LOWER(?)",
            )
            .bind(org)
            .bind(valor)
            .fetch_one(pool)
            .await?;
            if escribe == 0 {
                bail!(
                    "no hay correos de trabajo de «{valor}»: el valor es la dirección de correo de esa persona"
                );
            }
        }
        "prioridad" if !["P1", "P2", "P3", "P4"].contains(&valor) => {
            bail!("la prioridad es P1, P2, P3 o P4")
        }
        "contrato" => {
            let existe: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM contratos WHERE organizacion_id = ? AND UPPER(codigo) = UPPER(?)",
            )
            .bind(org)
            .bind(valor)
            .fetch_one(pool)
            .await?;
            if existe == 0 {
                bail!("no hay un contrato con el código «{valor}» (vea la herramienta contratos)");
            }
        }
        "como_hablo" | "que_contar" if objeto_tipo != "wa_chat" => {
            bail!("la nota es solo para chats")
        }
        "como_hablo" | "que_contar" if valor.chars().count() > 2_000 => {
            bail!("la nota va hasta 2.000 letras")
        }
        "respuesta" | "etiqueta" | "prioridad" | "como_hablo" | "que_contar" => {}
        _ => bail!(
            "«tipo» debe ser respuesta, contrato, etiqueta, prioridad, persona, como_hablo o que_contar"
        ),
    }
    let igual: Option<String> = sqlx::query_scalar(
        "SELECT id FROM propuestas WHERE organizacion_id = ? AND estado = 'pendiente' AND objeto_tipo = ?
           AND objeto_id = ? AND tipo = ? AND valor = ?",
    )
    .bind(org)
    .bind(objeto_tipo)
    .bind(objeto_id)
    .bind(tipo)
    .bind(valor)
    .fetch_optional(pool)
    .await?;
    if let Some(id) = igual {
        return Ok(id);
    }
    let pendientes: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM propuestas WHERE organizacion_id = ? AND estado = 'pendiente'",
    )
    .bind(org)
    .fetch_one(pool)
    .await?;
    if pendientes >= TOPE_PENDIENTES {
        bail!("ya hay {pendientes} propuestas sin revisar: espere a que el usuario las revise");
    }
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, motivo, creada)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(org)
    .bind(objeto_tipo)
    .bind(objeto_id)
    .bind(tipo)
    .bind(valor)
    .bind(motivo.map(str::trim).filter(|m| !m.is_empty()))
    .bind(ahora())
    .execute(pool)
    .await?;
    Ok(id)
}

/// Las pendientes. `solo_de_trabajo` (el conector de Claude): sin las de lo que después se volvió personal.
pub async fn pendientes(
    pool: &SqlitePool,
    org: &str,
    solo_de_trabajo: bool,
) -> Result<Vec<Propuesta>> {
    Ok(sqlx::query_as(
        "SELECT p.id, p.objeto_tipo, p.objeto_id,
                CASE p.objeto_tipo WHEN 'correo' THEN (SELECT asunto FROM correos WHERE id = p.objeto_id)
                                   ELSE (SELECT COALESCE(nombre, canal_id) FROM wa_chats WHERE id = p.objeto_id) END
                    AS objeto,
                p.tipo, p.valor, p.motivo, p.creada, p.pedido_en, p.automatica, p.urgente,
                p.sesion IS NOT NULL AS con_sesion
         FROM propuestas p WHERE p.organizacion_id = ?1 AND p.estado = 'pendiente'
           AND (NOT ?2
                OR (p.objeto_tipo = 'correo' AND p.objeto_id IN (SELECT id FROM claude_correos WHERE organizacion_id = ?1))
                OR (p.objeto_tipo = 'wa_chat' AND p.objeto_id IN (SELECT id FROM claude_chats WHERE organizacion_id = ?1)))
         ORDER BY p.creada, p.id",
    )
    .bind(org)
    .bind(solo_de_trabajo)
    .fetch_all(pool)
    .await?)
}

/// Acepta una propuesta: pone el contrato, la prioridad o la etiqueta. Una respuesta no se aplica a nada (el
/// usuario la copia); queda como usada.
pub async fn aceptar(pool: &SqlitePool, org: &str, id: &str) -> Result<()> {
    let p: Propuesta = sqlx::query_as(
        "SELECT id, objeto_tipo, objeto_id, NULL AS objeto, tipo, valor, motivo, creada FROM propuestas
         WHERE organizacion_id = ? AND id = ? AND estado = 'pendiente'",
    )
    .bind(org)
    .bind(id)
    .fetch_optional(pool)
    .await?
    .context("esa propuesta ya no está pendiente")?;
    let razon = "propuesta de Claude, aceptada";
    match (p.objeto_tipo.as_str(), p.tipo.as_str()) {
        (_, "respuesta") => {}
        ("wa_chat", "como_hablo") => {
            crate::asistente::poner_nota(pool, org, &p.objeto_id, Some(&p.valor), None).await?;
        }
        ("wa_chat", "que_contar") => {
            crate::asistente::poner_nota(pool, org, &p.objeto_id, None, Some(&p.valor)).await?;
        }
        ("wa_chat", "persona") => {
            let canal: String = sqlx::query_scalar(
                "SELECT canal_id FROM wa_chats WHERE organizacion_id = ? AND id = ?",
            )
            .bind(org)
            .bind(&p.objeto_id)
            .fetch_optional(pool)
            .await?
            .context("ese chat ya no está")?;
            let ficha = personas::ficha(pool, org, "correo", &p.valor).await?;
            personas::juntar(pool, org, &ficha.id, "wa", &canal, "claude").await?;
        }
        (_, "etiqueta") => {
            let etiqueta = etiquetas::crear(pool, org, &p.valor).await?;
            // Queda anotado que vino de Claude (y que el usuario lo aceptó: si no, no estaría puesta).
            etiquetas::poner(pool, org, &etiqueta, &p.objeto_tipo, &p.objeto_id, "claude").await?;
        }
        ("correo", "prioridad") => {
            sqlx::query(
                "UPDATE correos SET prioridad = ?, prioridad_razon = ? WHERE organizacion_id = ? AND id = ?",
            )
            .bind(&p.valor)
            .bind(razon)
            .bind(org)
            .bind(&p.objeto_id)
            .execute(pool)
            .await?;
        }
        ("correo", "contrato") => {
            let contrato = contratos::por_codigo(pool, org, &p.valor)
                .await?
                .context("ese contrato ya no existe")?;
            // También deja respondida la pregunta «¿de qué contrato es?» de ese correo.
            pendientes::poner_contrato(
                pool,
                org,
                Cuales::Correo(&p.objeto_id),
                Some(&contrato),
                razon,
                false,
            )
            .await?;
        }
        (_, "contrato") => {
            let contrato = contratos::por_codigo(pool, org, &p.valor)
                .await?
                .context("ese contrato ya no existe")?;
            sqlx::query("UPDATE wa_chats SET contrato_id = ? WHERE organizacion_id = ? AND id = ?")
                .bind(&contrato.id)
                .bind(org)
                .bind(&p.objeto_id)
                .execute(pool)
                .await?;
        }
        (tabla, tipo) => bail!("no se sabe aplicar «{tipo}» a un {tabla}"),
    }
    resolver(pool, org, id, "aceptada").await
}

/// Versión 3.6 (hallazgo 12): lo que Claude dejó pendiente para chats que ya no puede leer se descarta solo, para que
/// el chat no siga mostrando «Borrador» como si Claude siguiera ahí: todas las propuestas pendientes de un chat que
/// salió de `claude_chats` («Claude puede leer este chat» apagado, marcado personal, sin la etiqueta de trabajo o con
/// la de Personal) y los borradores del Vigilante de un chat que ya no tiene ninguna etiqueta con Vigilante. Con
/// `leer` falso (`[claude] leer` apagado) no se descarta nada (n.º 431): lo pendiente solo no se muestra
/// ([`visible`]) y vuelve si se prende otra vez. `chat`: solo ese chat; `None`: todos. Cada una queda
/// auditada y sus sesiones de Claude Code se borran de `claude` (la carpeta de Claude Code; `None`: ninguna).
/// Devuelve cuántas se descartaron.
pub async fn descartar_no_legibles(
    pool: &SqlitePool,
    org: &str,
    chat: Option<&str>,
    leer: bool,
    claude: Option<&std::path::Path>,
) -> Result<u64> {
    if !leer {
        return Ok(0);
    }
    let quitadas: Vec<(String, Option<String>)> = sqlx::query_as(
        "UPDATE propuestas SET estado = 'descartada', resuelta = ?3
         WHERE organizacion_id = ?1 AND estado = 'pendiente' AND objeto_tipo = 'wa_chat'
           AND (?2 IS NULL OR objeto_id = ?2)
           AND (objeto_id NOT IN (SELECT id FROM claude_chats WHERE organizacion_id = ?1)
                OR (automatica = 1 AND objeto_id NOT IN (
                      SELECT x.objeto_id FROM etiquetados x
                      JOIN claude_vigilante_activas v
                        ON v.organizacion_id = x.organizacion_id AND v.etiqueta_id = x.etiqueta_id
                      WHERE x.organizacion_id = ?1 AND x.objeto_tipo = 'wa_chat')))
         RETURNING id, sesion",
    )
    .bind(org)
    .bind(chat)
    .bind(ahora())
    .fetch_all(pool)
    .await?;
    let mut sesiones = Vec::new();
    for (id, sesion) in &quitadas {
        base::auditar(
            pool,
            org,
            "tablero",
            "propuesta_descartada_sin_lectura",
            Some(id),
        )
        .await?;
        sesiones.extend(sesion.clone());
    }
    if let Some(dir) = claude
        && !sesiones.is_empty()
    {
        crate::borrar::quitar_sesiones(dir, &sesiones);
    }
    Ok(quitadas.len() as u64)
}

/// Versión 3.6 (n.º 431): con `[claude] leer` apagado, lo que Claude dejó para los chats no se muestra (tampoco se
/// descarta: vuelve a verse al prenderlo).
pub fn visible(p: &Propuesta, leer: bool) -> bool {
    leer || p.objeto_tipo != "wa_chat"
}

pub async fn descartar(pool: &SqlitePool, org: &str, id: &str) -> Result<()> {
    resolver(pool, org, id, "descartada").await
}

async fn resolver(pool: &SqlitePool, org: &str, id: &str, estado: &str) -> Result<()> {
    let hecho = sqlx::query(
        "UPDATE propuestas SET estado = ?, resuelta = ? WHERE organizacion_id = ? AND id = ? AND estado = 'pendiente'",
    )
    .bind(estado)
    .bind(ahora())
    .bind(org)
    .bind(id)
    .execute(pool)
    .await?
    .rows_affected();
    if hecho == 0 {
        bail!("esa propuesta ya no está pendiente");
    }
    base::auditar(
        pool,
        org,
        "usuario",
        &format!("propuesta_{estado}"),
        Some(id),
    )
    .await?;
    Ok(())
}
