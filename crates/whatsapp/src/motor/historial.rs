//! Paso 4.6b: «Traer 1 año más de historial» en el chat que escoja el usuario.
//!
//! Al tocar el botón queda un pedido en la base (`wa_historial_pedidos`) con su meta: un año antes del mensaje más
//! viejo guardado de ese chat (llegado por cualquier camino: motor, exportación o cable); si ya estaba trayendo, cada
//! toque suma otro año (decisión del usuario: «desde lo más viejo»). El servicio ([`trabajar`]) le pide al celular
//! propio, de a una tanda de 50 y con una pausa entre tandas, lo anterior al mensaje más viejo que WhatsApp conoce
//! (el mismo pedido de 4.2b, [`super::pedir_historial`]). Lo que responde entra por el buzón como cualquier historial
//! y la revisión lo pasa al chat sin repetir lo que ya había llegado por otro camino (`juntar::adoptar`).
//!
//! Termina al llegar a la meta, cuando el celular no manda nada más viejo tres veces seguidas («el celular no tiene
//! más») o cuando el usuario lo detiene. Al cerrar la app queda en la base y sigue al abrirla.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Months, TimeDelta, Utc};
use nucleo::base::SqlitePool;
use serde::Serialize;
use tracing::{info, warn};

use super::{Panel, jid_whatsapp, mas_viejo, pedir_historial, sin_motor};
use crate::sincronizar::iso;
use crate::{Error, Resultado};

/// Qué tan despacio va (para no parecer un robot): pausa entre tandas, cuánto se espera la respuesta y cuántos
/// pedidos seguidos sin nada nuevo se aguantan antes de dar por hecho que el celular no tiene más.
#[derive(Debug, Clone)]
pub struct Ritmo {
    pub pausa: TimeDelta,
    /// Se suma a la pausa una parte al azar de esto (así las tandas no van como un reloj).
    pub azar: TimeDelta,
    pub espera: TimeDelta,
    pub intentos: i64,
}

impl Default for Ritmo {
    fn default() -> Ritmo {
        Ritmo {
            pausa: TimeDelta::seconds(20),
            azar: TimeDelta::seconds(20),
            espera: TimeDelta::seconds(90),
            intentos: 3,
        }
    }
}

impl Ritmo {
    fn pausa(&self, ahora: DateTime<Utc>) -> TimeDelta {
        let parte = i64::from(ahora.timestamp_subsec_nanos() % 1000);
        self.pausa + TimeDelta::milliseconds(self.azar.num_milliseconds() * parte / 1000)
    }
}

/// A quién se le pide: el motor (el celular propio) o, en las pruebas, un celular de mentira.
pub trait Pedidor: Sync {
    /// ¿Hay un número de ese chat conectado para pedirle?
    fn conectado(&self, chat: &str) -> impl Future<Output = bool> + Send;
    /// Cuántas veces ha respondido el celular un pedido de historial (aunque no trajera nada); lo que trajo ya está
    /// en el buzón cuando esto sube.
    fn respuestas(&self) -> u64;
    /// Le pide al celular los 50 anteriores al mensaje más viejo guardado del chat.
    fn pedir(&self, chat: &str) -> impl Future<Output = Resultado<()>> + Send;
}

/// El de verdad: el motor del número de ese chat.
pub struct PorMotor {
    pub pool: SqlitePool,
    pub org: String,
    pub panel: Arc<Panel>,
}

impl Pedidor for PorMotor {
    async fn conectado(&self, chat: &str) -> bool {
        matches!(
            self.panel.cliente_para(&self.pool, &self.org, chat).await,
            Ok(Some(_))
        )
    }

    fn respuestas(&self) -> u64 {
        self.panel.respuestas()
    }

    async fn pedir(&self, chat: &str) -> Resultado<()> {
        pedir_historial(&self.pool, &self.org, &self.panel, chat).await
    }
}

/// Cómo va el pedido de un chat, para la pantalla.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Vista {
    /// trayendo, listo, sin_mas (el celular no mandó más) o detenido.
    pub estado: String,
    /// La meta.
    pub hasta: String,
    /// La fecha del mensaje más viejo al que se llegó (desde ahí se pide lo anterior).
    pub llego: Option<String>,
    pub tandas: i64,
    /// Se le pidió al celular y se espera su respuesta.
    pub esperando: bool,
    pub detalle: Option<String>,
}

const ESPERA_NUMERO: &str = "esperando que el número de este chat se conecte";
const SIN_MAS: &str = "el celular no mandó nada más viejo de este chat: puede que no tenga más, o que esté \
                       apagado o sin internet";

fn fecha(t: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(t).map_or(DateTime::UNIX_EPOCH, |f| f.to_utc())
}

fn un_anio_antes(f: DateTime<Utc>) -> DateTime<Utc> {
    f.checked_sub_months(Months::new(12)).unwrap_or(f)
}

async fn canal_de(pool: &SqlitePool, org: &str, chat_id: &str) -> Resultado<String> {
    sqlx::query_scalar("SELECT canal_id FROM wa_chats WHERE organizacion_id = ? AND id = ?")
        .bind(org)
        .bind(chat_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| Error::Datos("ese chat ya no existe".into()))
}

/// Cómo va el pedido de un chat (`None`: nunca se pidió).
pub async fn ver(pool: &SqlitePool, org: &str, chat_id: &str) -> Resultado<Option<Vista>> {
    let fila: Option<(String, String, String, i64, bool, Option<String>)> = sqlx::query_as(
        "SELECT w.canal_id, p.estado, p.hasta, p.tandas, p.pedido_en IS NOT NULL, p.detalle
         FROM wa_historial_pedidos p JOIN wa_chats w ON w.id = p.chat_id
         WHERE p.organizacion_id = ? AND p.chat_id = ?",
    )
    .bind(org)
    .bind(chat_id)
    .fetch_optional(pool)
    .await?;
    let Some((canal, estado, hasta, tandas, esperando, detalle)) = fila else {
        return Ok(None);
    };
    let llego = mas_viejo(pool, org, &canal).await?.map(|(_, _, f)| f);
    Ok(Some(Vista {
        estado,
        hasta,
        llego,
        tandas,
        esperando,
        detalle,
    }))
}

/// El botón: revisa que se pueda pedir (el chat es de WhatsApp, tiene desde dónde y su número está conectado) y
/// deja el pedido para el servicio. Si no se puede, dice por qué y no deja nada.
pub async fn empezar(
    pool: &SqlitePool,
    org: &str,
    panel: &Panel,
    chat_id: &str,
) -> Resultado<Vista> {
    let canal = canal_de(pool, org, chat_id).await?;
    jid_whatsapp(&canal)?;
    if mas_viejo(pool, org, &canal).await?.is_none() {
        return Err(Error::Canal(
            "este chat no tiene mensajes de WhatsApp guardados para saber desde dónde pedir".into(),
        ));
    }
    panel
        .cliente_para(pool, org, &canal)
        .await?
        .ok_or_else(sin_motor)?;
    anotar(pool, org, chat_id, &canal, Utc::now()).await?;
    info!("WhatsApp: se pidió un año más de historial de un chat");
    ver(pool, org, chat_id)
        .await?
        .ok_or_else(|| Error::Datos("ese chat ya no existe".into()))
}

/// Deja el pedido: un año antes de lo más viejo guardado; si ya estaba trayendo, otro año más atrás de su meta.
async fn anotar(
    pool: &SqlitePool,
    org: &str,
    chat_id: &str,
    canal: &str,
    ahora: DateTime<Utc>,
) -> Resultado<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let activo: Option<String> = sqlx::query_scalar(
        "SELECT hasta FROM wa_historial_pedidos WHERE chat_id = ? AND estado = 'trayendo'",
    )
    .bind(chat_id)
    .fetch_optional(&mut *tx)
    .await?;
    let desde = match activo {
        Some(h) => fecha(&h),
        None => {
            let viejo: Option<String> = sqlx::query_scalar(
                "SELECT MIN(f) FROM (
                     SELECT MIN(m.fecha) AS f FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id
                     WHERE w.organizacion_id = ?1 AND w.canal_id = ?2
                     UNION ALL
                     SELECT MIN(fecha) FROM wa_motor_mensajes WHERE organizacion_id = ?1 AND chat_jid = ?2)",
            )
            .bind(org)
            .bind(canal)
            .fetch_one(&mut *tx)
            .await?;
            viejo.as_deref().map_or(ahora, fecha)
        }
    };
    let ahora = iso(ahora);
    sqlx::query(
        "INSERT INTO wa_historial_pedidos (chat_id, organizacion_id, hasta, estado, creado, actualizado)
         VALUES (?, ?, ?, 'trayendo', ?, ?)
         ON CONFLICT (chat_id) DO UPDATE SET
             hasta = excluded.hasta,
             tandas = CASE WHEN estado = 'trayendo' THEN tandas ELSE 0 END,
             ancla = CASE WHEN estado = 'trayendo' THEN ancla END,
             pedido_en = CASE WHEN estado = 'trayendo' THEN pedido_en END,
             estado = 'trayendo', sin_respuesta = 0, detalle = NULL, actualizado = excluded.actualizado",
    )
    .bind(chat_id)
    .bind(org)
    .bind(iso(un_anio_antes(desde)))
    .bind(&ahora)
    .bind(&ahora)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// «Detener»: no se pide nada más (lo que ya llegó se queda). `false` si no estaba trayendo.
pub async fn detener(pool: &SqlitePool, org: &str, chat_id: &str) -> Resultado<bool> {
    Ok(sqlx::query(
        "UPDATE wa_historial_pedidos SET estado = 'detenido', ancla = NULL, pedido_en = NULL,
             detalle = 'lo detuvo usted', actualizado = ?
         WHERE organizacion_id = ? AND chat_id = ? AND estado = 'trayendo'",
    )
    .bind(iso(Utc::now()))
    .bind(org)
    .bind(chat_id)
    .execute(pool)
    .await?
    .rows_affected()
        > 0)
}

/// Al arrancar el servicio: lo que se esperaba cuando se cerró la app se vuelve a pedir (sin contarlo como un
/// pedido sin respuesta). Si la respuesta llegó antes del cierre, igual se cuenta (la ancla se queda).
pub async fn reanudar(pool: &SqlitePool, org: &str) -> Resultado<()> {
    sqlx::query(
        "UPDATE wa_historial_pedidos SET pedido_en = NULL
         WHERE organizacion_id = ? AND estado = 'trayendo' AND pedido_en IS NOT NULL",
    )
    .bind(org)
    .execute(pool)
    .await?;
    Ok(())
}

/// Lo que el servicio recuerda entre vueltas (no hace falta guardarlo: al arrancar se empieza de cero).
#[derive(Debug, Default)]
pub struct Trabajo {
    /// No se pide otra tanda antes de esto (la pausa).
    proxima: Option<DateTime<Utc>>,
    /// Las respuestas del celular cuando se hizo el último pedido.
    al_pedir: u64,
}

/// Cada cuánto mira el servicio.
const PULSO: Duration = Duration::from_secs(5);

/// Corre mientras corre el servicio (con el motor prendido), aparte de la revisión de lo nuevo: no la frena.
pub async fn trabajar(pool: SqlitePool, org: String, panel: Arc<Panel>) {
    if let Err(e) = reanudar(&pool, &org).await {
        warn!("WhatsApp: no se pudo retomar el historial pedido: {e}");
    }
    let pedidor = PorMotor {
        pool: pool.clone(),
        org: org.clone(),
        panel,
    };
    let (mut trabajo, ritmo) = (Trabajo::default(), Ritmo::default());
    let mut pulso = tokio::time::interval(PULSO);
    let mut fallaba = false;
    loop {
        pulso.tick().await;
        match vuelta(&pool, &org, &mut trabajo, &pedidor, &ritmo, Utc::now()).await {
            Ok(()) => fallaba = false,
            // Una vez, no cada 5 segundos.
            Err(e) if !fallaba => {
                warn!("WhatsApp: falló el historial pedido; se sigue intentando: {e}");
                fallaba = true;
            }
            Err(_) => {}
        }
    }
}

/// Lo que cambia en un pedido que sigue trayendo.
#[derive(Clone, Copy)]
enum Cambio {
    /// Llegó una tanda más vieja.
    Tanda,
    /// No hay nada en espera (el número no está conectado).
    SinPedido,
    /// No se puede seguir.
    Detener,
}

async fn poner(
    pool: &SqlitePool,
    chat_id: &str,
    cambio: Cambio,
    detalle: Option<&str>,
    ahora: DateTime<Utc>,
) -> Resultado<()> {
    let sql = match cambio {
        Cambio::Tanda => {
            "UPDATE wa_historial_pedidos SET tandas = tandas + 1, sin_respuesta = 0, ancla = NULL, pedido_en = NULL,
                 detalle = ?, actualizado = ?
             WHERE chat_id = ? AND estado = 'trayendo'"
        }
        Cambio::SinPedido => {
            "UPDATE wa_historial_pedidos SET pedido_en = NULL, detalle = ?, actualizado = ?
             WHERE chat_id = ? AND estado = 'trayendo'"
        }
        Cambio::Detener => {
            "UPDATE wa_historial_pedidos SET estado = 'detenido', ancla = NULL, pedido_en = NULL, detalle = ?,
                 actualizado = ?
             WHERE chat_id = ? AND estado = 'trayendo'"
        }
    };
    sqlx::query(sql)
        .bind(detalle)
        .bind(iso(ahora))
        .bind(chat_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Un pedido que no trajo nada más viejo (respuesta vacía o repetida, sin respuesta, o no se pudo hacer): al llegar a
/// `ritmo.intentos` seguidos queda «el celular no tiene más»; si no, se vuelve a pedir con `detalle`.
async fn sin_nada(
    pool: &SqlitePool,
    chat_id: &str,
    sin_respuesta: i64,
    ritmo: &Ritmo,
    detalle: &str,
    ahora: DateTime<Utc>,
) -> Resultado<()> {
    let n = sin_respuesta + 1;
    let (estado, detalle) = if n >= ritmo.intentos {
        ("sin_mas", SIN_MAS)
    } else {
        ("trayendo", detalle)
    };
    sqlx::query(
        "UPDATE wa_historial_pedidos SET estado = ?, sin_respuesta = ?, pedido_en = NULL, detalle = ?, actualizado = ?
         WHERE chat_id = ? AND estado = 'trayendo'",
    )
    .bind(estado)
    .bind(n)
    .bind(detalle)
    .bind(iso(ahora))
    .bind(chat_id)
    .execute(pool)
    .await?;
    if estado == "sin_mas" {
        info!("WhatsApp: el celular no mandó más historial de un chat");
    }
    Ok(())
}

/// Una vuelta: mira cómo va cada pedido y, si no hay nada en espera y pasó la pausa, pide una tanda (una sola, para
/// un solo chat; los chats se turnan).
pub async fn vuelta<P: Pedidor>(
    pool: &SqlitePool,
    org: &str,
    t: &mut Trabajo,
    p: &P,
    ritmo: &Ritmo,
    ahora: DateTime<Utc>,
) -> Resultado<()> {
    // Antes de mirar la base: si el celular respondió, lo que trajo ya está en el buzón.
    let respuestas = p.respuestas();
    type Fila = (String, String, String, Option<String>, Option<String>, i64);
    let filas: Vec<Fila> = sqlx::query_as(
        "SELECT p.chat_id, w.canal_id, p.hasta, p.ancla, p.pedido_en, p.sin_respuesta
         FROM wa_historial_pedidos p JOIN wa_chats w ON w.id = p.chat_id
         WHERE p.organizacion_id = ? AND p.estado = 'trayendo' ORDER BY p.actualizado, p.chat_id",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    let mut esperando = false;
    let mut para_pedir = Vec::new();
    for (chat_id, canal, hasta, ancla, pedido_en, sin_respuesta) in filas {
        let Some((id, _, viejo)) = mas_viejo(pool, org, &canal).await? else {
            poner(
                pool,
                &chat_id,
                Cambio::Detener,
                Some("este chat ya no tiene mensajes de WhatsApp desde donde pedir"),
                ahora,
            )
            .await?;
            continue;
        };
        let llego = fecha(&viejo) <= fecha(&hasta);
        if ancla.as_ref().is_some_and(|a| *a != id) {
            // Llegó una tanda más vieja (también si llegó cuando la app estaba cerrada).
            poner(pool, &chat_id, Cambio::Tanda, None, ahora).await?;
            if pedido_en.is_some() {
                t.proxima = Some(ahora + ritmo.pausa(ahora));
            }
        } else if !llego && let Some(pedido_en) = pedido_en {
            if !p.conectado(&canal).await {
                // Se desconectó mientras esperaba: no cuenta; se vuelve a pedir cuando se conecte.
                poner(
                    pool,
                    &chat_id,
                    Cambio::SinPedido,
                    Some(ESPERA_NUMERO),
                    ahora,
                )
                .await?;
                continue;
            }
            let respondio = respuestas > t.al_pedir;
            if !respondio && ahora - fecha(&pedido_en) < ritmo.espera {
                esperando = true;
                continue;
            }
            // Respondió sin nada más viejo (vacío o la misma tanda), o no respondió.
            let detalle = if respondio {
                "el celular respondió sin nada más viejo: se le vuelve a pedir"
            } else {
                "el celular no respondió: se le vuelve a pedir"
            };
            sin_nada(pool, &chat_id, sin_respuesta, ritmo, detalle, ahora).await?;
            t.proxima = Some(ahora + ritmo.pausa(ahora));
            continue;
        }
        if llego {
            // Solo si nadie le sumó otro año mientras tanto.
            sqlx::query(
                "UPDATE wa_historial_pedidos SET estado = 'listo', ancla = NULL, pedido_en = NULL, detalle = NULL,
                     actualizado = ?
                 WHERE chat_id = ? AND estado = 'trayendo' AND hasta = ?",
            )
            .bind(iso(ahora))
            .bind(&chat_id)
            .bind(&hasta)
            .execute(pool)
            .await?;
            info!("WhatsApp: llegó el año de historial pedido de un chat");
            continue;
        }
        para_pedir.push((chat_id, canal, id, sin_respuesta));
    }
    if esperando || t.proxima.is_some_and(|x| ahora < x) {
        return Ok(());
    }
    for (chat_id, canal, id, sin_respuesta) in para_pedir {
        if !p.conectado(&canal).await {
            poner(
                pool,
                &chat_id,
                Cambio::SinPedido,
                Some(ESPERA_NUMERO),
                ahora,
            )
            .await?;
            continue;
        }
        t.al_pedir = p.respuestas();
        match p.pedir(&canal).await {
            Ok(()) => {
                sqlx::query(
                    "UPDATE wa_historial_pedidos SET ancla = ?, pedido_en = ?, detalle = NULL, actualizado = ?
                     WHERE chat_id = ? AND estado = 'trayendo'",
                )
                .bind(&id)
                .bind(iso(ahora))
                .bind(iso(ahora))
                .bind(&chat_id)
                .execute(pool)
                .await?;
            }
            // Se desconectó justo: se vuelve a pedir cuando se conecte, sin contarlo.
            Err(_) if !p.conectado(&canal).await => {
                poner(
                    pool,
                    &chat_id,
                    Cambio::SinPedido,
                    Some(ESPERA_NUMERO),
                    ahora,
                )
                .await?;
            }
            // Sigue figurando conectado (un corte corto del wifi avisa segundos después): no se detiene un trabajo
            // de horas por eso; cuenta como un pedido sin respuesta y se vuelve a intentar después de la pausa.
            Err(e) => {
                warn!("WhatsApp: no se pudo pedir historial al celular; se vuelve a intentar: {e}");
                let detalle = "no se pudo pedir al celular; se vuelve a intentar";
                sin_nada(pool, &chat_id, sin_respuesta, ritmo, detalle, ahora).await?;
                t.proxima = Some(ahora + ritmo.pausa(ahora));
            }
        }
        // Una tanda a la vez.
        return Ok(());
    }
    Ok(())
}

#[cfg(test)]
mod pruebas;
