//! 0.4.4 (agente «claude»): lo que el Claude principal envía porque el usuario se lo pidió («Sale solo si yo se lo
//! pedí»). Va por la misma cola que las listas (`envio_cola`, migración 0046, `origen` = 'claude', sin lista ni fila)
//! y por los mismos caminos (`envio::por_cola` y `envio::correo`, que miran el interruptor):
//!
//! - Queda «Por salir» unos segundos (`sale`): el usuario lo ve en su conversación y en la cola, con «Cancelar».
//! - Cuando llega su hora sale primero que lo de las listas, sin el horario ni la espera al azar de las listas (el
//!   usuario lo pidió ahora), pero respeta la pausa de la cola y el interruptor del envío.
//! - Nunca sale dos veces (se aparta «enviando» antes de mandar, como lo de las listas).
//! - Queda en el Registro: «Enviado por Claude a pedido del usuario».

use anyhow::{Result, bail};
use chrono::{DateTime, Duration, Utc};
use correo::envio::Borrador;
use nucleo::base::{self, SqlitePool};
use nucleo::config::Config;
use serde::Serialize;
use tracing::{error, info};

use super::{Canales, Vuelta, fecha, frenar, freno, leer_fecha, quiza_salio};

/// Cuánto queda «Por salir» lo que Claude envía a pedido del usuario.
pub const POR_SALIR: Duration = Duration::seconds(30);

/// 0.4.4 revisión: lo mismo a la misma persona no se vuelve a poner en la cola si salió hace menos de esto.
pub const REPETIDO: Duration = Duration::minutes(10);
/// 0.4.4 revisión: lo de Claude (y sus notas de voz) que lleva esto esperando después de su hora (cola en pausa o
/// envío apagado) ya no sale: se cancela.
pub const VENCE: Duration = Duration::minutes(30);
/// El motivo de lo que se cancela por [`VENCE`].
pub const VENCIDO: &str = "No salió a tiempo; pídaselo de nuevo a Claude.";

/// Lo que se pone en la cola.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mensaje {
    /// «whatsapp» o «correo».
    pub canal: String,
    /// El jid del chat, o la dirección de correo.
    pub destino: String,
    pub chat_id: Option<String>,
    /// La cuenta de correo desde la que sale; `None`: la que ya le escribió a esa dirección (o la última usada).
    pub cuenta_id: Option<String>,
    /// El nombre del chat o de la persona (para la pantalla).
    pub nombre: String,
    pub asunto: Option<String>,
    pub texto: String,
}

/// Pone un mensaje en la cola: sale a la hora `sale`. Devuelve su id.
pub async fn encolar(
    pool: &SqlitePool,
    org: &str,
    m: &Mensaje,
    sale: DateTime<Utc>,
) -> Result<String> {
    if !matches!(m.canal.as_str(), "whatsapp" | "correo") {
        bail!("«{}» no es un canal", m.canal);
    }
    if m.texto.trim().is_empty() || m.destino.trim().is_empty() {
        bail!("falta el texto o a quién");
    }
    // 0.4.4 revisión: nunca dos veces lo mismo (Claude a veces repite la herramienta).
    let repetido: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM envio_cola
                        WHERE organizacion_id = ? AND origen = 'claude' AND destino = ? AND texto = ?
                          AND (estado IN ('en_cola', 'enviando')
                               OR (estado IN ('enviado', 'dudoso') AND COALESCE(enviado, intentado, creado) >= ?)))",
    )
    .bind(org)
    .bind(m.destino.trim())
    .bind(m.texto.trim())
    .bind(fecha(Utc::now() - REPETIDO))
    .fetch_one(pool)
    .await?;
    if repetido {
        bail!(
            "Ese mismo mensaje a esa persona ya está en la cola o ya salió hace un momento: no lo repita. Dígale al \
             usuario que ya va (o que ya salió)."
        );
    }
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO envio_cola (id, organizacion_id, origen, canal, destino, chat_id, cuenta_id, nombre, asunto, texto,
                                 estado, creado, sale)
         VALUES (?, ?, 'claude', ?, ?, ?, ?, ?, ?, ?, 'en_cola', ?, ?)",
    )
    .bind(&id)
    .bind(org)
    .bind(&m.canal)
    .bind(m.destino.trim())
    .bind(&m.chat_id)
    .bind(&m.cuenta_id)
    .bind(&m.nombre)
    .bind(&m.asunto)
    .bind(m.texto.trim())
    .bind(base::ahora())
    .bind(fecha(sale))
    .execute(pool)
    .await?;
    let _ = base::auditar(
        pool,
        org,
        "claude",
        "claude_envio_en_cola",
        Some(&format!(
            "Claude puso en la cola un {} a pedido del usuario ({id}).",
            m.canal
        )),
    )
    .await;
    Ok(id)
}

/// Lo que Claude envía y todavía no salió (para «Por salir», con «Cancelar»).
#[derive(Debug, Clone, Serialize, sqlx::FromRow, PartialEq)]
pub struct PorSalir {
    pub id: String,
    pub canal: String,
    pub nombre: String,
    pub destino: String,
    pub asunto: Option<String>,
    pub texto: String,
    pub estado: String,
    /// Cuándo sale (UTC).
    pub sale: Option<String>,
    pub creado: String,
    pub enviado: Option<String>,
    pub error: Option<String>,
}

/// Lo que Claude envía: lo que espera o se está mandando, y lo de las últimas `horas` (salido, cancelado o fallido).
pub async fn por_salir(pool: &SqlitePool, org: &str, horas: i64) -> Result<Vec<PorSalir>> {
    let desde = fecha(Utc::now() - Duration::hours(horas));
    Ok(sqlx::query_as(
        "SELECT id, canal, nombre, destino, asunto, texto, estado, sale, creado, enviado, error FROM envio_cola
         WHERE organizacion_id = ? AND origen = 'claude'
           AND (estado IN ('en_cola', 'enviando', 'dudoso') OR creado >= ?)
         ORDER BY creado DESC, rowid DESC LIMIT 30",
    )
    .bind(org)
    .bind(desde)
    .fetch_all(pool)
    .await?)
}

/// «Cancelar» de lo que Claude envía: solo si todavía espera (lo que ya se está mandando, no).
pub async fn cancelar(pool: &SqlitePool, org: &str, id: &str) -> Result<()> {
    let n = sqlx::query(
        "UPDATE envio_cola SET estado = 'cancelado', error = 'Lo canceló usted.'
         WHERE organizacion_id = ? AND id = ? AND origen = 'claude' AND estado = 'en_cola'",
    )
    .bind(org)
    .bind(id)
    .execute(pool)
    .await?
    .rows_affected();
    if n == 0 {
        bail!("Ese mensaje ya salió, se está enviando o ya se canceló.");
    }
    let _ = base::auditar(pool, org, "usuario", "claude_envio_cancelado", Some(id)).await;
    Ok(())
}

/// 0.4.4 revisión: lo de Claude y sus notas de voz que sigue en la cola más de [`VENCE`] después de su hora (la cola
/// en pausa o el envío apagado) se cancela: salir tarde sería peor (el usuario ya no lo espera). Devuelve cuántos.
pub async fn vencer(pool: &SqlitePool, org: &str, ahora: DateTime<Utc>) -> Result<u64> {
    let n = sqlx::query(
        "UPDATE envio_cola SET estado = 'cancelado', error = ?
         WHERE organizacion_id = ? AND origen IN ('claude', 'voz') AND estado = 'en_cola'
           AND COALESCE(sale, creado) < ?",
    )
    .bind(VENCIDO)
    .bind(org)
    .bind(fecha(ahora - VENCE))
    .execute(pool)
    .await?
    .rows_affected();
    if n > 0 {
        let _ = base::auditar(
            pool,
            org,
            "tablero",
            "claude_envio_vencido",
            Some(&format!(
                "{n} mensaje(s) de Claude no salieron a tiempo y se cancelaron."
            )),
        )
        .await;
    }
    Ok(n)
}

/// Cuándo le toca al próximo de Claude que espera (para que la cola no duerma de más).
pub async fn proxima(pool: &SqlitePool, org: &str) -> Result<Option<DateTime<Utc>>> {
    let s: Option<String> = sqlx::query_scalar(
        "SELECT MIN(COALESCE(sale, creado)) FROM envio_cola
         WHERE organizacion_id = ? AND origen = 'claude' AND estado = 'en_cola'",
    )
    .bind(org)
    .fetch_one(pool)
    .await?;
    Ok(s.as_deref().and_then(leer_fecha))
}

#[derive(sqlx::FromRow)]
struct Turno {
    id: String,
    canal: String,
    destino: String,
    cuenta_id: Option<String>,
    asunto: Option<String>,
    texto: String,
}

/// Si a uno de Claude ya le toca (`sale` pasó), lo manda (uno solo). `None`: no hay ninguno al que le toque. La pausa
/// la mira quien llama ([`super::una_vuelta`]).
pub async fn una<C: Canales>(
    pool: &SqlitePool,
    config: &Config,
    canales: &C,
    ahora: DateTime<Utc>,
) -> Result<Option<Vuelta>> {
    let org = config.organizacion.id.as_str();
    let turno: Option<Turno> = sqlx::query_as(
        "SELECT id, canal, destino, cuenta_id, asunto, texto FROM envio_cola
         WHERE organizacion_id = ? AND origen = 'claude' AND estado = 'en_cola' AND COALESCE(sale, creado) <= ?
         ORDER BY COALESCE(sale, creado), rowid LIMIT 1",
    )
    .bind(org)
    .bind(fecha(ahora))
    .fetch_optional(pool)
    .await?;
    let Some(t) = turno else {
        return Ok(None);
    };
    if !config.envio_actual().prendido {
        return Ok(Some(Vuelta::Apagado));
    }
    if t.canal == "whatsapp"
        && let Some(motivo) = canales.aviso_whatsapp(&t.destino, None).await
    {
        frenar(pool, org, &motivo).await?;
        return Ok(Some(Vuelta::Frenada(motivo)));
    }
    let cuenta = match (&t.canal[..], &t.cuenta_id) {
        ("correo", None) => {
            super::cuenta_para(&mut *pool.acquire().await?, org, &t.destino).await?
        }
        _ => t.cuenta_id.clone(),
    };
    let apartado = sqlx::query(
        "UPDATE envio_cola SET estado = 'enviando', intentos = intentos + 1, intentado = ?, cuenta_id = ?
         WHERE id = ? AND estado = 'en_cola'",
    )
    .bind(fecha(ahora))
    .bind(&cuenta)
    .bind(&t.id)
    .execute(pool)
    .await?
    .rows_affected();
    if apartado != 1 {
        // Lo cancelaron justo ahora.
        return Ok(Some(Vuelta::Vacia));
    }
    let r = match t.canal.as_str() {
        "whatsapp" => canales.whatsapp(config, &t.destino, &t.texto, None).await,
        _ => {
            let b = Borrador {
                para: t.destino.clone(),
                asunto: t.asunto.clone().unwrap_or_default(),
                texto: t.texto.clone(),
                ..Default::default()
            };
            match &cuenta {
                Some(c) => canales.correo(config, c, &b).await,
                None => Err(anyhow::anyhow!("No hay cuenta de correo para enviarlo.")),
            }
        }
    };
    match r {
        Ok(()) => {
            sqlx::query(
                "UPDATE envio_cola SET estado = 'enviado', enviado = ?, error = NULL WHERE id = ?",
            )
            .bind(fecha(ahora))
            .bind(&t.id)
            .execute(pool)
            .await?;
            let _ = base::auditar(
                pool,
                org,
                "claude",
                "enviado_por_claude",
                Some(&format!(
                    "Enviado por Claude a pedido del usuario: un {} ({}).",
                    t.canal, t.id
                )),
            )
            .await;
            info!("Cola de envío: salió un mensaje de Claude por {}", t.canal);
            Ok(Some(Vuelta::Salio(t.id)))
        }
        Err(e) => {
            let texto = format!("{e:#}");
            if let Some(motivo) = freno(&t.canal, &texto) {
                sqlx::query("UPDATE envio_cola SET estado = 'en_cola', error = ? WHERE id = ?")
                    .bind(&texto)
                    .bind(&t.id)
                    .execute(pool)
                    .await?;
                frenar(pool, org, motivo).await?;
                return Ok(Some(Vuelta::Frenada(motivo.to_string())));
            }
            let estado = if quiza_salio(&texto) {
                "dudoso"
            } else {
                "fallo"
            };
            sqlx::query("UPDATE envio_cola SET estado = ?, error = ? WHERE id = ?")
                .bind(estado)
                .bind(&texto)
                .bind(&t.id)
                .execute(pool)
                .await?;
            error!(
                "Cola de envío: un mensaje de Claude no salió por {}",
                t.canal
            );
            Ok(Some(Vuelta::NoSalio(t.id)))
        }
    }
}
