//! Versión 3.8, paso 4.7e: el envío poco a poco de las listas (08-decisiones n.º 298; decisiones de la 3.8 en
//! `docs/contexto/decisiones-v38-cola.md`).
//!
//! - [`encolar_lista`] pone en la cola (`envio_cola`, migración 0035) los mensajes que el usuario aprobó en una lista.
//! - [`trabajar`] corre en el servicio: saca de a UNO, solo en el horario de `[envio.cola]` y con una espera al azar
//!   entre uno y otro, y lo manda por los caminos de siempre (`envio::por_cola` para WhatsApp, `envio::correo`), que
//!   miran el interruptor. Con el envío apagado, la cola espera.
//! - Se frena sola (queda en pausa con el motivo a la vista; solo «Seguir» la quita) si WhatsApp da señales raras: el
//!   número desconectado o con la sesión cerrada, un rechazo de WhatsApp (límite o bloqueo) o
//!   [`FALLOS_PARA_FRENAR`] fallos seguidos.
//! - Nunca sale dos veces: se marca «enviando» antes de mandar; si BuildDesk se cierra a mitad, ese mensaje queda
//!   «dudoso» (¿salió?) y el usuario decide con «Marcar enviado» o «Volver a la cola».

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Datelike, Duration, FixedOffset, Local, NaiveDateTime, SecondsFormat, Utc};
use correo::envio::Borrador;
use nucleo::base::{self, SqlitePool};
use nucleo::carpeta::Carpeta;
use nucleo::config::{Cola, Config};
use serde::Serialize;
use tracing::{error, info, warn};
use whatsapp::motor::Panel;
use whatsapp::motor::salida::PorMotor;

/// Cuántos fallos seguidos frenan la cola.
pub const FALLOS_PARA_FRENAR: i64 = 3;
/// Cada cuánto mira la cola como mucho (así «Seguir», lo nuevo y el horario se ven pronto).
const PULSO: std::time::Duration = std::time::Duration::from_secs(15);
/// Lo que se muestra de lo que ya salió o falló.
const ULTIMOS: i64 = 20;
/// Lo que se muestra de lo que falta.
const FALTAN_A_LA_VISTA: i64 = 50;

/// Estados en que un mensaje todavía «está en la cola» (no se vuelve a poner).
const ACTIVOS: &str = "('en_cola', 'enviando', 'dudoso')";

fn fecha(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn leer_fecha(t: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(t)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

// ---------------------------------------------------------------- poner en la cola (contrato con las listas)

/// Una fila de la lista que se puede poner en la cola.
#[derive(sqlx::FromRow)]
struct FilaLista {
    id: String,
    nombre: String,
    camino: Option<String>,
    mensaje: String,
    chat_id: Option<String>,
    jid: Option<String>,
    whatsapp: Option<String>,
    telefonos: String,
    correo_existente: Option<String>,
    correos: String,
}

/// Solo los dígitos de un número; vacío si no hay.
fn digitos(t: &str) -> String {
    t.chars().filter(char::is_ascii_digit).collect()
}

/// La cuenta de correo por la que sale un correo a `direccion`: la de la última conversación con esa dirección; si no
/// hay, la de lo último que se envió; si nunca se ha enviado nada, la primera cuenta.
async fn cuenta_para(pool: &SqlitePool, org: &str, direccion: &str) -> Result<Option<String>> {
    let d = direccion.trim().to_lowercase();
    let con_ella: Option<String> = sqlx::query_scalar(
        "SELECT c.cuenta_id FROM correos c JOIN cuentas_correo k ON k.id = c.cuenta_id
         WHERE c.organizacion_id = ?1
           AND (instr(LOWER(COALESCE(c.remitente, '')), ?2) > 0 OR instr(LOWER(COALESCE(c.para, '')), ?2) > 0
                OR instr(LOWER(COALESCE(c.cc, '')), ?2) > 0)
         ORDER BY c.fecha DESC LIMIT 1",
    )
    .bind(org)
    .bind(&d)
    .fetch_optional(pool)
    .await?;
    if con_ella.is_some() {
        return Ok(con_ella);
    }
    Ok(sqlx::query_scalar(
        "SELECT k.id FROM cuentas_correo k
         WHERE k.organizacion_id = ?1
         ORDER BY (SELECT MAX(c.fecha) FROM correos c WHERE c.cuenta_id = k.id AND c.carpeta = 'enviados') DESC,
                  k.creada
         LIMIT 1",
    )
    .bind(org)
    .fetch_optional(pool)
    .await?)
}

/// Pone en la cola las filas de la lista que están «listo» (mensaje aprobado) con mensaje y camino y que no estén ya
/// en la cola. Por el camino «chat», al chat que ya existe; «whatsapp», a su número (el que tiene WhatsApp o, si no
/// se miró, el primero); «correo_existente» o «correo», a esa dirección, desde la cuenta de [`cuenta_para`]. Las de
/// «llamar» (o sin a dónde) no van. Devuelve cuántas quedaron en la cola. Se puede encolar con el envío apagado: la
/// cola espera.
pub async fn encolar_lista(pool: &SqlitePool, config: &Config, lista_id: &str) -> Result<usize> {
    let org = config.organizacion.id.as_str();
    let asunto: String =
        sqlx::query_scalar("SELECT nombre FROM listas WHERE organizacion_id = ? AND id = ?")
            .bind(org)
            .bind(lista_id)
            .fetch_optional(pool)
            .await?
            .context("Esa lista ya no está.")?;
    let filas: Vec<FilaLista> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT f.id, f.nombre, f.camino, f.mensaje, f.chat_id, w.canal_id AS jid, f.whatsapp, f.telefonos,
                f.correo_existente, f.correos
         FROM lista_filas f
         LEFT JOIN wa_chats w ON w.organizacion_id = f.organizacion_id AND w.id = f.chat_id
         WHERE f.organizacion_id = ?1 AND f.lista_id = ?2 AND f.estado = 'listo'
           AND f.mensaje IS NOT NULL AND TRIM(f.mensaje) <> ''
           AND NOT EXISTS (SELECT 1 FROM envio_cola c WHERE c.fila_id = f.id AND c.estado IN {ACTIVOS})
         ORDER BY f.creada, f.nombre"
    )))
    .bind(org)
    .bind(lista_id)
    .fetch_all(pool)
    .await?;
    let ahora = base::ahora();
    let mut tx = pool.begin().await?;
    let mut puestas = 0;
    for f in filas {
        let (canal, destino, chat_id, cuenta_id) = match f.camino.as_deref() {
            Some("chat") => match (&f.chat_id, &f.jid) {
                (Some(c), Some(j)) => ("whatsapp", j.clone(), Some(c.clone()), None),
                _ => continue,
            },
            Some("whatsapp") => {
                let n = f
                    .whatsapp
                    .as_deref()
                    .map(digitos)
                    .filter(|n| !n.is_empty())
                    .or_else(|| f.telefonos.split(',').map(digitos).find(|n| !n.is_empty()));
                match n {
                    Some(n) => ("whatsapp", format!("{n}@s.whatsapp.net"), None, None),
                    None => continue,
                }
            }
            Some(c @ ("correo_existente" | "correo")) => {
                let dir = if c == "correo" {
                    f.correos
                        .split([',', ';'])
                        .map(str::trim)
                        .find(|d| d.contains('@'))
                } else {
                    f.correo_existente.as_deref().map(str::trim)
                };
                let Some(dir) = dir.filter(|d| d.contains('@')) else {
                    continue;
                };
                let Some(cuenta) = cuenta_para(pool, org, dir).await? else {
                    continue;
                };
                ("correo", dir.to_lowercase(), None, Some(cuenta))
            }
            _ => continue,
        };
        sqlx::query(
            "INSERT INTO envio_cola (id, organizacion_id, origen, lista_id, fila_id, canal, destino, chat_id,
                                     cuenta_id, nombre, asunto, texto, creado)
             VALUES (?, ?, 'lista', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(org)
        .bind(lista_id)
        .bind(&f.id)
        .bind(canal)
        .bind(&destino)
        .bind(&chat_id)
        .bind(&cuenta_id)
        .bind(&f.nombre)
        .bind((canal == "correo").then_some(asunto.as_str()))
        .bind(f.mensaje.trim())
        .bind(&ahora)
        .execute(&mut *tx)
        .await?;
        puestas += 1;
    }
    tx.commit().await?;
    if puestas > 0 {
        let _ = base::auditar(
            pool,
            org,
            "usuario",
            "lista_a_la_cola",
            Some(&format!("{lista_id} {puestas}")),
        )
        .await;
    }
    Ok(puestas)
}

/// Cómo está en la cola una fila de una lista (el último mensaje suyo que pasó por la cola).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EnCola {
    /// en_cola, enviando, dudoso, enviado, fallo o cancelado.
    pub estado: String,
    pub error: Option<String>,
}

/// Para las listas: cómo está cada fila de esta lista en la cola (solo las que pasaron por ella).
pub async fn estado_de_filas(
    pool: &SqlitePool,
    org: &str,
    lista_id: &str,
) -> Result<BTreeMap<String, EnCola>> {
    let filas: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT fila_id, estado, error FROM envio_cola WHERE organizacion_id = ? AND lista_id = ?
         ORDER BY creado, rowid",
    )
    .bind(org)
    .bind(lista_id)
    .fetch_all(pool)
    .await?;
    Ok(filas
        .into_iter()
        .map(|(f, estado, error)| (f, EnCola { estado, error }))
        .collect())
}

// ---------------------------------------------------------------- horario y espera

/// Si a esta hora (la del PC) puede salir algo.
pub fn en_horario(c: &Cola, t: NaiveDateTime) -> bool {
    c.tramo(t.weekday())
        .is_some_and(|(a, b)| t.time() >= a && t.time() < b)
}

/// Desde cuándo puede salir algo: ya, si está en horario; si no, cuando abre el próximo día con horario. `None`: no
/// hay ningún día con horario.
pub fn proxima_apertura(c: &Cola, t: NaiveDateTime) -> Option<NaiveDateTime> {
    if en_horario(c, t) {
        return Some(t);
    }
    (0..8).find_map(|d| {
        let dia = t.date() + Duration::days(d);
        let (a, _) = c.tramo(dia.weekday())?;
        let abre = dia.and_time(a);
        (abre > t).then_some(abre)
    })
}

/// La espera al azar entre un mensaje y otro, en segundos, de `espera_minima` a `espera_maxima` minutos.
pub fn espera(c: &Cola) -> Duration {
    let (a, b) = (
        i64::from(c.espera_minima) * 60,
        i64::from(c.espera_maxima.max(c.espera_minima)) * 60,
    );
    let azar = (uuid::Uuid::new_v4().as_u128() % ((b - a) as u128 + 1)) as i64;
    Duration::seconds(a + azar)
}

// ---------------------------------------------------------------- la marcha de la cola

#[derive(Debug, Default, sqlx::FromRow)]
struct Marcha {
    pausa: Option<String>,
    pausada: Option<String>,
    siguiente: Option<String>,
    fallos_seguidos: i64,
}

async fn marcha(pool: &SqlitePool, org: &str) -> Result<Marcha> {
    Ok(sqlx::query_as(
        "SELECT pausa, pausada, siguiente, fallos_seguidos FROM envio_cola_marcha WHERE organizacion_id = ?",
    )
    .bind(org)
    .fetch_optional(pool)
    .await?
    .unwrap_or_default())
}

/// Cambia la marcha (se crea si no estaba). `sql` es lo que va después de SET.
async fn poner_marcha(
    pool: &SqlitePool,
    org: &str,
    sql: &str,
    valores: &[Option<String>],
) -> Result<()> {
    sqlx::query(
        "INSERT INTO envio_cola_marcha (organizacion_id) VALUES (?) ON CONFLICT DO NOTHING",
    )
    .bind(org)
    .execute(pool)
    .await?;
    let mut q = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE envio_cola_marcha SET {sql} WHERE organizacion_id = ?"
    )));
    for v in valores {
        q = q.bind(v.clone());
    }
    q.bind(org).execute(pool).await?;
    Ok(())
}

/// Deja la cola en pausa con el motivo a la vista (si ya estaba, se queda el primer motivo).
pub async fn frenar(pool: &SqlitePool, org: &str, motivo: &str) -> Result<()> {
    poner_marcha(
        pool,
        org,
        "pausa = COALESCE(pausa, ?), pausada = COALESCE(pausada, ?)",
        &[Some(motivo.to_string()), Some(base::ahora())],
    )
    .await?;
    warn!("La cola de envío quedó en pausa: {motivo}");
    let _ = base::auditar(pool, org, "tablero", "cola_en_pausa", Some(motivo)).await;
    Ok(())
}

/// «Pausar» del usuario.
pub async fn pausar(pool: &SqlitePool, org: &str) -> Result<()> {
    frenar(pool, org, "La pausó usted.").await
}

/// «Seguir»: quita la pausa y empieza de cero la cuenta de fallos seguidos.
pub async fn seguir(pool: &SqlitePool, org: &str) -> Result<()> {
    poner_marcha(
        pool,
        org,
        "pausa = NULL, pausada = NULL, fallos_seguidos = 0",
        &[],
    )
    .await?;
    let _ = base::auditar(pool, org, "usuario", "cola_sigue", None).await;
    Ok(())
}

/// «Cancelar lo que falta»: lo que espera en la cola ya no sale (lo que se está mandando en este momento, sí).
/// Devuelve cuántos se cancelaron.
pub async fn cancelar_lo_que_falta(pool: &SqlitePool, org: &str) -> Result<u64> {
    let n = sqlx::query(
        "UPDATE envio_cola SET estado = 'cancelado', error = 'Lo canceló usted.'
         WHERE organizacion_id = ? AND estado = 'en_cola'",
    )
    .bind(org)
    .execute(pool)
    .await?
    .rows_affected();
    let _ = base::auditar(pool, org, "usuario", "cola_cancelada", Some(&n.to_string())).await;
    Ok(n)
}

/// Un mensaje «dudoso» (¿salió?) que el usuario vio en el chat o en Enviados: queda enviado, y su fila también.
pub async fn marcar_enviado(pool: &SqlitePool, org: &str, id: &str) -> Result<()> {
    let mut tx = pool.begin().await?;
    let fila: Option<(String, String)> = sqlx::query_as(
        "UPDATE envio_cola SET estado = 'enviado', enviado = COALESCE(intentado, ?1), error = NULL
         WHERE organizacion_id = ?2 AND id = ?3 AND estado = 'dudoso' RETURNING fila_id, enviado",
    )
    .bind(base::ahora())
    .bind(org)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((fila, cuando)) = fila else {
        bail!("Ese mensaje ya no está en duda.");
    };
    fila_enviada(&mut tx, &fila, &cuando).await?;
    tx.commit().await?;
    Ok(())
}

/// «Volver a la cola»: un mensaje «dudoso» o que falló vuelve a esperar su turno (al final de la cola). La fila debe
/// seguir lista (si el usuario cambió el mensaje o ya se envió, no vuelve).
pub async fn volver_a_la_cola(pool: &SqlitePool, org: &str, id: &str) -> Result<()> {
    let hecho = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE envio_cola SET estado = 'en_cola', error = NULL, creado = ?1
         WHERE organizacion_id = ?2 AND id = ?3 AND estado IN ('dudoso', 'fallo')
           AND EXISTS (SELECT 1 FROM lista_filas f WHERE f.id = envio_cola.fila_id AND f.estado = 'listo'
                       AND TRIM(COALESCE(f.mensaje, '')) = envio_cola.texto)
           AND NOT EXISTS (SELECT 1 FROM envio_cola o WHERE o.fila_id = envio_cola.fila_id AND o.id <> envio_cola.id
                           AND o.estado IN {ACTIVOS})"
    )))
    .bind(base::ahora())
    .bind(org)
    .bind(id)
    .execute(pool)
    .await?;
    if hecho.rows_affected() == 0 {
        bail!(
            "Ese mensaje no puede volver a la cola: ya se envió, se cambió el mensaje en la lista o ya está en la cola."
        );
    }
    Ok(())
}

/// La fila de la lista queda «enviado» con su fecha (si todavía estaba lista).
async fn fila_enviada(c: &mut sqlx::SqliteConnection, fila: &str, cuando: &str) -> Result<()> {
    sqlx::query(
        "UPDATE lista_filas SET estado = 'enviado', enviado = ? WHERE id = ? AND estado = 'listo'",
    )
    .bind(cuando)
    .bind(fila)
    .execute(c)
    .await?;
    Ok(())
}

/// Al arrancar el servicio: lo que quedó «enviando» (BuildDesk se cerró mientras se mandaba) queda «dudoso». Nunca se
/// reenvía solo: pudo haber salido.
pub async fn soltar_enviando(pool: &SqlitePool, org: &str) -> Result<u64> {
    Ok(sqlx::query(
        "UPDATE envio_cola SET estado = 'dudoso',
                error = 'BuildDesk se cerró mientras se enviaba: mire el chat o Enviados para saber si salió.'
         WHERE organizacion_id = ? AND estado = 'enviando'",
    )
    .bind(org)
    .execute(pool)
    .await?
    .rows_affected())
}

// ---------------------------------------------------------------- una vuelta

/// Por dónde sale cada cosa. El de verdad es [`Reales`]; las pruebas usan uno con la salida de mentira de WhatsApp.
pub trait Canales: Sync {
    /// Antes de mandar un WhatsApp: si el número que lo mandaría avisa algo raro (desconectado, con la sesión cerrada
    /// o reemplazado), el motivo para frenar.
    fn aviso_whatsapp(&self, jid: &str) -> impl Future<Output = Option<String>> + Send;
    fn whatsapp(
        &self,
        config: &Config,
        jid: &str,
        texto: &str,
    ) -> impl Future<Output = Result<()>> + Send;
    fn correo(
        &self,
        config: &Config,
        cuenta_id: &str,
        b: &Borrador,
    ) -> impl Future<Output = Result<()>> + Send;
}

/// Los canales de verdad: el motor de WhatsApp y las cuentas de correo, siempre por `tablero::envio`.
pub struct Reales<'a> {
    pub pool: &'a SqlitePool,
    pub carpeta: &'a Carpeta,
    pub org: &'a str,
    pub panel: &'a Panel,
}

impl Canales for Reales<'_> {
    async fn aviso_whatsapp(&self, jid: &str) -> Option<String> {
        // Lo que no se sabe aquí (sin número, varios números) lo dice el envío mismo.
        let numero = whatsapp::numeros::para_enviar(self.pool, self.org, jid, None)
            .await
            .ok()?;
        let cuentas = whatsapp::numeros::cuentas_de(self.pool, self.org, &numero)
            .await
            .ok()?;
        let fases: Vec<String> = cuentas
            .iter()
            .map(|c| self.panel.tablilla(c).situacion().fase)
            .collect();
        if fases.iter().any(|f| f == "conectado") {
            None
        } else if fases
            .iter()
            .any(|f| f == "desvinculado" || f == "reemplazado")
        {
            Some(format!(
                "WhatsApp cerró la sesión del número +{numero} (o la abrió otro programa). Mire Configuración → WhatsApp."
            ))
        } else {
            Some(format!(
                "El número +{numero} no está conectado a WhatsApp. Mire Configuración → WhatsApp."
            ))
        }
    }

    async fn whatsapp(&self, config: &Config, jid: &str, texto: &str) -> Result<()> {
        let salida = PorMotor {
            pool: self.pool,
            org: self.org,
            panel: self.panel,
        };
        super::por_cola(self.pool, config, &salida, jid, texto).await?;
        Ok(())
    }

    async fn correo(&self, config: &Config, cuenta_id: &str, b: &Borrador) -> Result<()> {
        super::correo(
            self.pool,
            self.carpeta,
            config,
            self.org,
            cuenta_id,
            b,
            None,
        )
        .await?;
        Ok(())
    }
}

/// Lo que pasó en una vuelta.
#[derive(Debug, Clone, PartialEq)]
pub enum Vuelta {
    /// No hay nada en la cola.
    Vacia,
    /// El envío está apagado: la cola espera.
    Apagado,
    EnPausa,
    /// Fuera de horario: espera hasta esa hora (`None`: ningún día tiene horario).
    FueraDeHorario(Option<NaiveDateTime>),
    /// Espera al azar entre mensajes: hasta esa hora.
    Esperando(DateTime<Utc>),
    /// El mensaje ya no sale (la fila cambió): se canceló.
    Cancelado(String),
    Salio(String),
    NoSalio(String),
    /// La cola quedó en pausa por esto.
    Frenada(String),
}

/// Por qué un error de envío frena la cola (WhatsApp da señales raras). `None`: es un fallo de ese mensaje. En el
/// correo solo frena el interruptor apagado (sus fallos cuentan para los seguidos).
fn freno(canal: &str, error: &str) -> Option<&'static str> {
    let e = error.to_lowercase();
    if e.contains("apagado") && e.contains("configuración → envío") {
        Some("El envío está apagado.")
    } else if canal != "whatsapp" {
        None
    } else if e.contains("sin el motor propio") {
        Some("WhatsApp está apagado en BuildDesk (Configuración → WhatsApp).")
    } else if e.contains("rechazó")
        || e.contains("límite")
        || e.contains("bloque")
        || e.contains("429")
    {
        Some(
            "WhatsApp rechazó un mensaje: puede ser un límite o un bloqueo. Espere unas horas antes de seguir y mire \
             el celular.",
        )
    } else if e.contains("no está conectado")
        || e.contains("se cortó la conexión")
        || e.contains("no había conexión")
    {
        Some("WhatsApp está desconectado. Mire Configuración → WhatsApp.")
    } else if e.contains("cerró la sesión") || e.contains("desvincul") {
        Some("WhatsApp cerró la sesión. Mire Configuración → WhatsApp.")
    } else {
        None
    }
}

/// Un error que no dice si el mensaje salió o no (WhatsApp no respondió a tiempo): queda «dudoso».
fn quiza_salio(error: &str) -> bool {
    error.to_lowercase().contains("no respondió a tiempo")
}

#[derive(sqlx::FromRow)]
struct Turno {
    id: String,
    fila_id: String,
    canal: String,
    destino: String,
    cuenta_id: Option<String>,
    asunto: Option<String>,
    texto: String,
}

/// Una vuelta de la cola a la hora `ahora` (con la zona del PC): si toca, manda UN mensaje.
pub async fn una_vuelta<C: Canales>(
    pool: &SqlitePool,
    config: &Config,
    canales: &C,
    ahora: DateTime<FixedOffset>,
) -> Result<Vuelta> {
    let org = config.organizacion.id.as_str();
    let envio = config.envio_actual();
    let utc = ahora.with_timezone(&Utc);
    let m = marcha(pool, org).await?;
    if m.pausa.is_some() {
        return Ok(Vuelta::EnPausa);
    }
    let turno: Option<Turno> = sqlx::query_as(
        "SELECT id, fila_id, canal, destino, cuenta_id, asunto, texto FROM envio_cola
         WHERE organizacion_id = ? AND estado = 'en_cola' ORDER BY creado, rowid LIMIT 1",
    )
    .bind(org)
    .fetch_optional(pool)
    .await?;
    let Some(t) = turno else {
        return Ok(Vuelta::Vacia);
    };
    if !envio.prendido {
        return Ok(Vuelta::Apagado);
    }
    let local = ahora.naive_local();
    if !en_horario(&envio.cola, local) {
        return Ok(Vuelta::FueraDeHorario(proxima_apertura(&envio.cola, local)));
    }
    if let Some(s) = m.siguiente.as_deref().and_then(leer_fecha)
        && s > utc
    {
        return Ok(Vuelta::Esperando(s));
    }
    // La fila sigue lista y con el mismo mensaje (el usuario pudo cambiarlo, descartarla o enviarlo a mano).
    let sigue: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM lista_filas WHERE id = ? AND estado = 'listo' AND TRIM(COALESCE(mensaje, '')) = ?",
    )
    .bind(&t.fila_id)
    .bind(&t.texto)
    .fetch_optional(pool)
    .await?;
    if sigue.is_none() {
        sqlx::query(
            "UPDATE envio_cola SET estado = 'cancelado',
                    error = 'No salió: en la lista se cambió el mensaje, se descartó la fila o se envió a mano.'
             WHERE id = ? AND estado = 'en_cola'",
        )
        .bind(&t.id)
        .execute(pool)
        .await?;
        return Ok(Vuelta::Cancelado(t.id));
    }
    if t.canal == "whatsapp"
        && let Some(motivo) = canales.aviso_whatsapp(&t.destino).await
    {
        frenar(pool, org, &motivo).await?;
        return Ok(Vuelta::Frenada(motivo));
    }
    // Se aparta antes de mandar: si BuildDesk se cierra a mitad, queda «enviando» y al volver pasa a «dudoso».
    let apartado = sqlx::query(
        "UPDATE envio_cola SET estado = 'enviando', intentos = intentos + 1, intentado = ?
         WHERE id = ? AND estado = 'en_cola'",
    )
    .bind(fecha(utc))
    .bind(&t.id)
    .execute(pool)
    .await?
    .rows_affected();
    if apartado != 1 {
        return Ok(Vuelta::Vacia);
    }
    let r = match t.canal.as_str() {
        "whatsapp" => canales.whatsapp(config, &t.destino, &t.texto).await,
        _ => {
            let b = Borrador {
                para: t.destino.clone(),
                asunto: t.asunto.clone().unwrap_or_default(),
                texto: t.texto.clone(),
                ..Default::default()
            };
            match &t.cuenta_id {
                Some(c) => canales.correo(config, c, &b).await,
                None => Err(anyhow::anyhow!("No hay cuenta de correo para enviarlo.")),
            }
        }
    };
    let proxima = fecha(utc + espera(&envio.cola));
    match r {
        Ok(()) => {
            let cuando = fecha(utc);
            let mut tx = pool.begin().await?;
            sqlx::query(
                "UPDATE envio_cola SET estado = 'enviado', enviado = ?, error = NULL WHERE id = ?",
            )
            .bind(&cuando)
            .bind(&t.id)
            .execute(&mut *tx)
            .await?;
            fila_enviada(&mut tx, &t.fila_id, &cuando).await?;
            tx.commit().await?;
            poner_marcha(
                pool,
                org,
                "siguiente = ?, fallos_seguidos = 0",
                &[Some(proxima)],
            )
            .await?;
            info!(
                "Cola de envío: salió un mensaje de una lista por {}",
                t.canal
            );
            Ok(Vuelta::Salio(t.id))
        }
        Err(e) => {
            let texto = format!("{e:#}");
            if let Some(motivo) = freno(&t.canal, &texto) {
                // No salió: vuelve a esperar su turno (el primero) y la cola queda en pausa.
                sqlx::query("UPDATE envio_cola SET estado = 'en_cola', error = ? WHERE id = ?")
                    .bind(&texto)
                    .bind(&t.id)
                    .execute(pool)
                    .await?;
                frenar(pool, org, motivo).await?;
                return Ok(Vuelta::Frenada(motivo.to_string()));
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
            poner_marcha(
                pool,
                org,
                "siguiente = ?, fallos_seguidos = fallos_seguidos + 1",
                &[Some(proxima)],
            )
            .await?;
            error!(
                "Cola de envío: un mensaje de una lista no salió por {}",
                t.canal
            );
            if marcha(pool, org).await?.fallos_seguidos >= FALLOS_PARA_FRENAR {
                let motivo = format!(
                    "{FALLOS_PARA_FRENAR} mensajes seguidos no salieron. Mire el último error antes de seguir."
                );
                frenar(pool, org, &motivo).await?;
                return Ok(Vuelta::Frenada(motivo));
            }
            Ok(Vuelta::NoSalio(t.id))
        }
    }
}

/// La cola en el servicio: al arrancar suelta lo que quedó a medias y luego da una vuelta cada poco. Nunca manda
/// más de uno por vuelta y respeta la espera al azar entre uno y otro.
pub async fn trabajar(pool: SqlitePool, config: Arc<Config>, carpeta: Carpeta, panel: Arc<Panel>) {
    let org = config.organizacion.id.clone();
    match soltar_enviando(&pool, &org).await {
        Ok(0) => {}
        Ok(n) => warn!(
            "Cola de envío: {n} mensaje(s) quedaron en duda (BuildDesk se cerró mientras salían)"
        ),
        Err(e) => error!("Cola de envío: no se pudo revisar lo que quedó a medias: {e:#}"),
    }
    let canales = Reales {
        pool: &pool,
        carpeta: &carpeta,
        org: &org,
        panel: &panel,
    };
    loop {
        let dormir = match una_vuelta(&pool, &config, &canales, Local::now().fixed_offset()).await {
            Ok(Vuelta::Cancelado(_)) => std::time::Duration::from_secs(1),
            Ok(Vuelta::Esperando(hasta)) => {
                (hasta - Utc::now()).to_std().unwrap_or_default().min(PULSO)
            }
            Ok(_) => PULSO,
            Err(e) => {
                error!("Cola de envío: {e:#}");
                PULSO * 4
            }
        };
        tokio::time::sleep(dormir.max(std::time::Duration::from_secs(1))).await;
    }
}

// ---------------------------------------------------------------- lo que muestra la pantalla

/// Un mensaje de la cola, para la pantalla.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Linea {
    pub id: String,
    pub lista_id: String,
    pub lista: String,
    pub nombre: String,
    pub canal: String,
    pub destino: String,
    pub estado: String,
    pub error: Option<String>,
    pub intentado: Option<String>,
    pub enviado: Option<String>,
}

/// Configuración → Envío, «Envío poco a poco».
#[derive(Debug, Serialize)]
pub struct Vista {
    pub prendido: bool,
    pub horario: Cola,
    /// El motivo de la pausa y desde cuándo.
    pub pausa: Option<String>,
    pub pausada: Option<String>,
    /// Lo que espera en la cola.
    pub faltan: i64,
    /// Los primeros que esperan (el primero es el próximo).
    pub siguen: Vec<Linea>,
    /// Hora estimada (UTC) del próximo y del último, si la cola anda.
    pub proximo: Option<String>,
    pub ultimo: Option<String>,
    /// Lo que quedó en duda (¿salió?): el usuario decide.
    pub dudosos: Vec<Linea>,
    /// Lo último que salió, falló o se canceló.
    pub ultimos: Vec<Linea>,
}

const LINEA: &str = "SELECT c.id, c.lista_id, COALESCE(l.nombre, '') AS lista, c.nombre, c.canal, c.destino, c.estado,
                            c.error, c.intentado, c.enviado
                     FROM envio_cola c LEFT JOIN listas l ON l.id = c.lista_id
                     WHERE c.organizacion_id = ?1";

/// Cómo va la cola a la hora `ahora` (la del PC).
pub async fn vista(
    pool: &SqlitePool,
    config: &Config,
    ahora: DateTime<FixedOffset>,
) -> Result<Vista> {
    let org = config.organizacion.id.as_str();
    let envio = config.envio_actual();
    let m = marcha(pool, org).await?;
    let faltan: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM envio_cola WHERE organizacion_id = ? AND estado = 'en_cola'",
    )
    .bind(org)
    .fetch_one(pool)
    .await?;
    let lineas = |donde: &str, orden: &str, n: i64| {
        sqlx::query_as::<_, Linea>(sqlx::AssertSqlSafe(format!(
            "{LINEA} AND {donde} ORDER BY {orden} LIMIT {n}"
        )))
        .bind(org)
        .fetch_all(pool)
    };
    let siguen = lineas(
        "c.estado = 'en_cola'",
        "c.creado, c.rowid",
        FALTAN_A_LA_VISTA,
    )
    .await?;
    let dudosos = lineas("c.estado = 'dudoso'", "c.intentado DESC", 100).await?;
    let ultimos = lineas(
        "c.estado IN ('enviado', 'fallo', 'cancelado')",
        "COALESCE(c.enviado, c.intentado, c.creado) DESC, c.rowid DESC",
        ULTIMOS,
    )
    .await?;
    // La hora estimada: desde ya (o desde que termine la espera) en el horario, con la espera promedio entre uno y
    // otro. Sin estimado si está apagado, en pausa o sin horario.
    let (mut proximo, mut ultimo) = (None, None);
    if envio.prendido && m.pausa.is_none() && faltan > 0 {
        let tz = *ahora.offset();
        let mut t = ahora.with_timezone(&Utc);
        if let Some(s) = m.siguiente.as_deref().and_then(leer_fecha) {
            t = t.max(s);
        }
        let media = Duration::seconds(
            (i64::from(envio.cola.espera_minima) + i64::from(envio.cola.espera_maxima)) * 30,
        );
        let abrir = |t: DateTime<Utc>| {
            let local = t.with_timezone(&tz).naive_local();
            proxima_apertura(&envio.cola, local)
                .and_then(|a| a.and_local_timezone(tz).single())
                .map(|a| a.with_timezone(&Utc))
        };
        let mut t = abrir(t);
        proximo = t.map(fecha);
        for _ in 1..faltan.min(5000) {
            t = t.and_then(|x| abrir(x + media));
        }
        ultimo = t.map(fecha);
    }
    Ok(Vista {
        prendido: envio.prendido,
        horario: envio.cola,
        pausa: m.pausa,
        pausada: m.pausada,
        faltan,
        siguen,
        proximo,
        ultimo,
        dudosos,
        ultimos,
    })
}

#[cfg(test)]
mod pruebas;
