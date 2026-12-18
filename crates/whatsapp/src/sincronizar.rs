//! Una revisión: pone al día la lista de chats y guarda lo nuevo de todos. Funciona con cualquier [`Canal`].
//!
//! - Chats de trabajo: se releen siempre (el último día también) y sus archivos se bajan solos a
//!   `whatsapp\medios\<chat>\<AAAA-MM>\` (si «Bajar archivos solos» está prendido; versión 3.7).
//! - Los demás (personales y sin decidir): se leen solo si llegó algo, y sus archivos quedan «a pedido».
//! - Versión 3.7: cada chat puede decir «Siempre» o «Nunca» (`wa_chats.archivos`), por encima de lo general. Un
//!   archivo que el usuario borró para liberar espacio (`wa_adjuntos.borrado`) no se vuelve a bajar solo.
//! - Un archivo que ya está guardado (el mismo, reenviado a varios grupos) no se baja ni se guarda otra vez.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, TimeDelta, Utc};
use nucleo::base::ahora;
use nucleo::carpeta::{Carpeta, nombre_seguro};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

use crate::chats::{huella, personales};
use crate::{Canal, Error, Mensaje, Resultado};
use nucleo::etiquetas::{self, PERSONAL};

/// Cada revisión vuelve a mirar el último día, por si el canal entregó tarde algún mensaje.
const RELECTURA: TimeDelta = TimeDelta::days(1);
/// Veces que se intenta bajar un archivo antes de dejarlo como «no se pudo».
const INTENTOS: i64 = 5;
/// Archivos que baja una revisión como mucho. Los demás quedan pendientes para las siguientes: así un
/// chat recién marcado con cientos de fotos no frena los mensajes nuevos de los otros chats.
const CUPO: usize = 30;
/// Mensajes de chats que no son de trabajo que guarda una revisión como mucho: la primera vez son decenas
/// de miles, y así no frenan los chats de trabajo (siguen en las revisiones siguientes).
const TOPE_OTROS: usize = 3000;
/// Paso 4.4b, punto 11: cuánto se espera para volver a intentar un archivo que falló, según las veces que ya se
/// intentó (1 min, 5 min, 30 min, 2 h): así un rato sin señal no gasta los cinco intentos.
fn proximo_intento(intentos: i64) -> String {
    let minutos = match intentos {
        ..=1 => 1,
        2 => 5,
        3 => 30,
        _ => 120,
    };
    iso(Utc::now() + TimeDelta::minutes(minutos))
}

/// Medios que se bajan (todos: los stickers también se muestran en la app).
const SE_BAJAN: &[&str] = &["image", "video", "audio", "document", "sticker"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Resumen {
    pub chats_nuevos: usize,
    pub mensajes: usize,
    pub adjuntos: usize,
    pub adjuntos_fallidos: usize,
    /// Versión 0.3.6 (n.º 422): archivos que WhatsApp ya borró de sus servidores (no se vuelven a pedir solos).
    pub adjuntos_vencidos: usize,
}

impl Resumen {
    /// La línea del registro: «3 chats nuevos, 10 mensajes, 2 archivos (1 no se pudo bajar, 28 ya no están en
    /// WhatsApp)».
    pub fn texto(&self) -> String {
        let mut fallas = Vec::new();
        if self.adjuntos_fallidos > 0 {
            fallas.push(format!("{} no se pudieron bajar", self.adjuntos_fallidos));
        }
        if self.adjuntos_vencidos > 0 {
            fallas.push(format!(
                "{} ya no están en WhatsApp",
                self.adjuntos_vencidos
            ));
        }
        let fallas = if fallas.is_empty() {
            String::new()
        } else {
            format!(" ({})", fallas.join(", "))
        };
        format!(
            "{} chats nuevos, {} mensajes, {} archivos{fallas}",
            self.chats_nuevos, self.mensajes, self.adjuntos
        )
    }

    /// Trajo algo nuevo (chats, mensajes o archivos), no solo fallas.
    pub fn trajo_algo(&self) -> bool {
        self.chats_nuevos + self.mensajes + self.adjuntos > 0
    }
}

/// Por qué no se bajó un archivo: el texto que ve el usuario y si ya no está en WhatsApp (no se reintenta solo).
type Falla = (String, bool);

/// Lo que se anota de un archivo que ya no está en WhatsApp.
const YA_NO_ESTA: &str = "ya no está en WhatsApp: se borró de sus servidores";

/// Dónde se guarda.
pub struct Destino<'a> {
    pub pool: &'a SqlitePool,
    pub datos: &'a Carpeta,
    pub org: &'a str,
}

pub(crate) fn iso(f: DateTime<Utc>) -> String {
    f.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn de_iso(t: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(t)
        .ok()
        .map(|f| f.with_timezone(&Utc))
}

/// Versión 3.7: cómo se hace una revisión.
#[derive(Debug, Clone, Copy)]
pub struct Opciones {
    /// «Bajar archivos solos» (Sistema › Cuentas › WhatsApp, `[whatsapp] bajar_archivos`): los de los chats de trabajo
    /// se bajan solos. Cada chat puede decir otra cosa (`wa_chats.archivos`).
    pub bajar_solos: bool,
}

impl Default for Opciones {
    fn default() -> Self {
        Self { bajar_solos: true }
    }
}

/// Una revisión con lo de fábrica (los archivos de los chats de trabajo se bajan solos).
pub async fn revisar<C: Canal>(d: &Destino<'_>, canal: &mut C) -> Resultado<Resumen> {
    revisar_con(d, canal, Opciones::default()).await
}

pub async fn revisar_con<C: Canal>(
    d: &Destino<'_>,
    canal: &mut C,
    opciones: Opciones,
) -> Resultado<Resumen> {
    let mut resumen = Resumen::default();
    let mut cupo = CUPO;

    // 1. La lista de chats.
    let viejos_personales = personales(d.pool, d.org).await?;
    // Lo que ya se sabe de cada chat: solo se escribe el que es nuevo o cambió (se revisa cada pocos segundos).
    let conocidos: HashMap<String, (Option<String>, Option<String>)> =
        sqlx::query_as::<_, (String, Option<String>, Option<String>)>(
            "SELECT canal_id, nombre, ultimo_mensaje FROM wa_chats WHERE organizacion_id = ?",
        )
        .bind(d.org)
        .fetch_all(d.pool)
        .await?
        .into_iter()
        .map(|(id, nombre, ultimo)| (id, (nombre, ultimo)))
        .collect();
    let lista = canal.chats().await?;
    let mut eran_personales = Vec::new();
    // Una sola transacción: pueden ser cientos de chats.
    let mut tx = d.pool.begin_with("BEGIN IMMEDIATE").await?;
    for chat in lista {
        let ultimo = chat.ultimo.map(iso);
        match conocidos.get(&chat.id) {
            None => resumen.chats_nuevos += 1,
            Some((nombre, antes)) => {
                let mismo_nombre = chat.nombre.is_none() || chat.nombre == *nombre;
                if mismo_nombre && (ultimo.is_none() || ultimo == *antes) {
                    continue;
                }
            }
        }
        if viejos_personales.contains(&huella(&chat.id)) {
            eran_personales.push(chat.id.clone());
        }
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, ultimo_mensaje, creado)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (organizacion_id, canal_id) DO UPDATE SET
                 nombre = COALESCE(excluded.nombre, wa_chats.nombre),
                 ultimo_mensaje = COALESCE(excluded.ultimo_mensaje, wa_chats.ultimo_mensaje)",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(d.org)
        .bind(&chat.id)
        .bind(&chat.nombre)
        .bind(chat.es_grupo)
        .bind(ultimo)
        .bind(ahora())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    // Los que antes se marcaron personales (de ellos solo quedaba la huella) ahora se guardan con su etiqueta.
    if !eran_personales.is_empty() {
        let personal = etiquetas::crear(d.pool, d.org, PERSONAL).await?;
        for canal_id in eran_personales {
            let id: String = sqlx::query_scalar(
                "SELECT id FROM wa_chats WHERE organizacion_id = ? AND canal_id = ?",
            )
            .bind(d.org)
            .bind(&canal_id)
            .fetch_one(d.pool)
            .await?;
            etiquetas::poner(d.pool, d.org, &personal, "wa_chat", &id, "manual").await?;
            sqlx::query("DELETE FROM wa_personales WHERE organizacion_id = ? AND huella = ?")
                .bind(d.org)
                .bind(huella(&canal_id))
                .execute(d.pool)
                .await?;
        }
    }

    // 2. Los archivos pendientes de antes, los más nuevos primero (lo de esta vuelta, en la próxima).
    reintentar(d, canal, &mut cupo, &mut resumen, opciones).await?;

    // 3. Lo nuevo de cada chat: primero los de trabajo.
    // id, canal_id, de trabajo, leído hasta, último mensaje, sus archivos se bajan solos (versión 3.7).
    type Fila = (String, String, bool, Option<String>, Option<String>, bool);
    let chats: Vec<Fila> = sqlx::query_as(
        "SELECT id, canal_id, marca = 'trabajo', leido_hasta, ultimo_mensaje,
                IFNULL(archivos, '') = 'siempre' OR (archivos IS NULL AND marca = 'trabajo' AND ?)
         FROM wa_chats
         WHERE organizacion_id = ? ORDER BY marca = 'trabajo' DESC, ultimo_mensaje DESC",
    )
    .bind(opciones.bajar_solos)
    .bind(d.org)
    .fetch_all(d.pool)
    .await?;
    let mut otros = 0;
    // Versión 0.3.6 (n.º 421): quienes escribieron lo nuevo, para ponerles su nombre al final.
    let mut remitentes: HashSet<String> = HashSet::new();
    for (chat_id, canal_id, trabajo, leido_hasta, ultimo, auto) in chats {
        let leido = leido_hasta.as_deref().and_then(de_iso);
        let ultimo = ultimo.as_deref().and_then(de_iso);
        // Los que no son de trabajo solo si llegó algo después de lo guardado.
        if !trabajo && (otros >= TOPE_OTROS || ultimo.is_none() || ultimo <= leido) {
            continue;
        }
        // Nunca leído: todo lo que el canal tenga guardado de ese chat.
        let desde = match leido {
            Some(f) => f - RELECTURA,
            None => DateTime::UNIX_EPOCH,
        };
        let mensajes = canal.mensajes(&canal_id, desde).await?;
        // Desde lo más viejo que entregó el canal, no desde `desde`: un canal puede entregar de antes (el conector
        // viejo comparaba fechas como texto y lo hacía si el PC cambiaba de zona horaria), y eso ya guardado no se
        // debe repetir.
        let mas_viejo = mensajes.iter().map(|m| m.fecha).min().unwrap_or(desde);
        let mut guardados: HashSet<String> = sqlx::query_scalar(
            "SELECT canal_id FROM wa_mensajes WHERE organizacion_id = ? AND chat_id = ? AND fecha >= ?",
        )
        .bind(d.org)
        .bind(&chat_id)
        .bind(iso(mas_viejo.min(desde)))
        .fetch_all(d.pool)
        .await?
        .into_iter()
        .collect();
        let mut hasta = leido;
        let mut completo = true;
        for m in &mensajes {
            if !guardados.contains(&m.id) {
                if !trabajo && otros >= TOPE_OTROS {
                    completo = false;
                    break;
                }
                guardar(
                    d,
                    canal,
                    &chat_id,
                    &canal_id,
                    auto,
                    m,
                    &mut cupo,
                    &mut resumen,
                )
                .await?;
                // El canal puede repetir un mensaje en la misma lista.
                guardados.insert(m.id.clone());
                if !m.mio {
                    remitentes.insert(m.remitente.clone());
                }
                if !trabajo {
                    otros += 1;
                }
            }
            hasta = hasta.max(Some(m.fecha));
        }
        // Leído entero: hasta su último mensaje, aunque el canal no lo entregue (una reacción), para no
        // volver a leerlo en cada revisión.
        if completo && !trabajo {
            hasta = hasta.max(ultimo);
        }
        // Cortado por el tope: un segundo antes, para que la próxima revisión lo siga aunque lo que falta
        // tenga la misma fecha que lo último guardado.
        if !completo {
            hasta = hasta.map(|h| h - TimeDelta::seconds(1));
        }
        // Solo si nadie la cambió mientras tanto: el motor la corre atrás cuando le llega historial viejo de
        // este chat en plena revisión, y pisarla perdería esos mensajes.
        if hasta != leido {
            sqlx::query("UPDATE wa_chats SET leido_hasta = ? WHERE id = ? AND leido_hasta IS ?")
                .bind(hasta.map(iso))
                .bind(&chat_id)
                .bind(&leido_hasta)
                .execute(d.pool)
                .await?;
        }
    }
    // Paso 4.6e: las ediciones y borrados que llegaron, ya con sus mensajes guardados.
    crate::ediciones::aplicar(d.pool, d.org).await?;
    if !remitentes.is_empty() {
        let lista: Vec<String> = remitentes.into_iter().collect();
        if let Err(e) = crate::contactos::poner_remitentes(d.pool, d.org, Some(&lista)).await {
            tracing::warn!("WhatsApp: no se pudo poner el nombre de quien escribió: {e}");
        }
    }
    Ok(resumen)
}

/// La ruta de un archivo igual (misma huella) que ya está en la carpeta.
pub(crate) async fn ya_guardado(d: &Destino<'_>, huella: &str) -> Resultado<Option<String>> {
    let ruta: Option<String> = sqlx::query_scalar(
        "SELECT ruta FROM wa_adjuntos WHERE organizacion_id = ? AND huella = ? LIMIT 1",
    )
    .bind(d.org)
    .bind(huella)
    .fetch_optional(d.pool)
    .await?;
    Ok(ruta.filter(|r| d.datos.raiz().join(r).is_file()))
}

/// Baja el archivo de un mensaje a `ruta` (o, si ya hay uno igual guardado, usa ese). Devuelve huella,
/// tamaño y la ruta donde quedó. `Ok(Some(Err(..)))`: no se pudo (queda anotado para reintentar);
/// `Ok(None)`: ahora no se puede (el motor sin conexión), queda pendiente sin gastar un intento; `Err`: no se
/// pudo guardar en la base.
async fn bajar<C: Canal>(
    d: &Destino<'_>,
    canal: &mut C,
    canal_id: &str,
    mensaje: &str,
    ruta: &str,
    resumen: &mut Resumen,
) -> Resultado<Option<Result<(String, i64, String), Falla>>> {
    // Paso 4.6a: con poco espacio en el disco, el archivo espera (sin gastar intentos) a que haya.
    if nucleo::disco::poco_para_bajar(d.datos.raiz()) {
        return Ok(None);
    }
    match canal.medio(canal_id, mensaje).await {
        Err(Error::Despues(_)) => Ok(None),
        Ok(bytes) => {
            let huella = hex::encode(Sha256::digest(&bytes));
            let ruta = match ya_guardado(d, &huella).await? {
                Some(igual) => igual,
                None => {
                    // Un archivo que no se puede escribir (lo bloquea el antivirus, un nombre que Windows no
                    // acepta…) queda para reintentar: cortar aquí dejaría sin leer todo lo que sigue.
                    if let Err(e) = d.datos.escribir(ruta, &bytes) {
                        if let nucleo::Error::Archivo { fuente, .. } = &e {
                            tracing::warn!("WhatsApp: no se pudo guardar un archivo: {fuente}");
                        }
                        resumen.adjuntos_fallidos += 1;
                        return Ok(Some(Err((e.to_string(), false))));
                    }
                    ruta.to_string()
                }
            };
            resumen.adjuntos += 1;
            Ok(Some(Ok((huella, bytes.len() as i64, ruta))))
        }
        // Versión 0.3.6 (n.º 422): WhatsApp ya lo borró (410, 403…): no se vuelve a pedir solo. Sin registro por
        // cada uno (eran decenas cada 15 segundos): la cuenta va en el resumen de la vuelta.
        Err(Error::Vencido(_)) => {
            resumen.adjuntos_vencidos += 1;
            Ok(Some(Err((YA_NO_ESTA.to_string(), true))))
        }
        Err(e) => {
            tracing::warn!("WhatsApp: no se pudo bajar un archivo: {e}");
            resumen.adjuntos_fallidos += 1;
            Ok(Some(Err((e.to_string(), false))))
        }
    }
}

/// La cola de archivos por bajar. Versión 3.1 («se nota demasiado lag»; en el registro del usuario pasaba de 1 s cada
/// 15 s): de cada mensaje solo se lee el índice `wa_mensajes_cola` (migración 0027), no la fila con su texto.
#[doc(hidden)] // pública solo para la prueba de carga de la app (apps/escritorio/src/datos/carga.rs)
///
/// Versión 3.7: entra lo que el usuario pidió (`a_pedido = 0`) y lo de los chats que bajan sus archivos solos
/// («Siempre», o de trabajo con «Bajar archivos solos», que va en `?5`); nunca lo que el usuario borró para liberar
/// espacio.
pub const SQL_COLA: &str = "SELECT a.id, w.canal_id, m.canal_id, a.ruta, a.huella_canal, a.intentos
     FROM wa_adjuntos a JOIN wa_mensajes m INDEXED BY wa_mensajes_cola ON m.id = a.mensaje_id
          JOIN wa_chats w ON w.id = m.chat_id
     WHERE a.organizacion_id = ?1 AND a.huella IS NULL AND a.intentos < ?2 AND a.borrado IS NULL
       AND (a.a_pedido = 0 OR w.archivos = 'siempre' OR (w.archivos IS NULL AND w.marca = 'trabajo' AND ?5))
       AND (a.proximo IS NULL OR a.proximo <= ?3)
     ORDER BY m.fecha DESC LIMIT ?4";

/// Baja los archivos pendientes: los de chats de trabajo que no se pudieron bajar (el teléfono sin señal,
/// el número desvinculado…) o que no cupieron, y los que el usuario pidió. Hasta [`INTENTOS`] veces cada uno.
async fn reintentar<C: Canal>(
    d: &Destino<'_>,
    canal: &mut C,
    cupo: &mut usize,
    resumen: &mut Resumen,
    opciones: Opciones,
) -> Resultado<()> {
    if *cupo == 0 {
        return Ok(());
    }
    type Pendiente = (String, String, String, String, Option<String>, i64);
    let pendientes: Vec<Pendiente> = sqlx::query_as(SQL_COLA)
        .bind(d.org)
        .bind(INTENTOS)
        .bind(iso(Utc::now()))
        .bind(*cupo as i64)
        .bind(opciones.bajar_solos)
        .fetch_all(d.pool)
        .await?;
    *cupo -= pendientes.len();
    for (id, chat, mensaje, ruta, huella_canal, intentos) in pendientes {
        let igual = match &huella_canal {
            Some(h) => ya_guardado(d, h).await?.map(|r| (h.clone(), r)),
            None => None,
        };
        let bajado = match igual {
            Some((h, r)) => {
                let tamano =
                    std::fs::metadata(d.datos.raiz().join(&r)).map_or(0, |m| m.len() as i64);
                Ok((h, tamano, r))
            }
            None => match bajar(d, canal, &chat, &mensaje, &ruta, resumen).await? {
                Some(b) => b,
                None => continue,
            },
        };
        let consulta = match bajado {
            Ok((huella, tamano, ruta)) => sqlx::query(
                "UPDATE wa_adjuntos SET huella = ?, tamano = ?, ruta = ?, error = NULL, a_pedido = 0,
                     intentos = intentos + 1 WHERE id = ?",
            )
            .bind(huella)
            .bind(tamano)
            .bind(ruta),
            // Ya no está en WhatsApp: se gastan sus intentos (solo «Intentar otra vez» o «Pedir a quien lo envió»
            // lo vuelven a la cola).
            Err((error, true)) => sqlx::query(
                "UPDATE wa_adjuntos SET error = ?, intentos = MAX(intentos + 1, ?), proximo = NULL WHERE id = ?",
            )
            .bind(error)
            .bind(INTENTOS),
            Err((error, false)) => sqlx::query(
                "UPDATE wa_adjuntos SET error = ?, intentos = intentos + 1, proximo = ? WHERE id = ?",
            )
            .bind(error)
            .bind(proximo_intento(intentos + 1)),
        };
        consulta.bind(&id).execute(d.pool).await?;
    }
    Ok(())
}

/// Guarda un mensaje nuevo. El archivo va primero: si algo falla después, se vuelve a bajar. `auto`: los archivos
/// de este chat se bajan solos (versión 3.7: un chat de trabajo con «Bajar archivos solos», o «Siempre»).
#[allow(clippy::too_many_arguments)]
async fn guardar<C: Canal>(
    d: &Destino<'_>,
    canal: &mut C,
    chat_id: &str,
    canal_id: &str,
    auto: bool,
    m: &Mensaje,
    cupo: &mut usize,
    resumen: &mut Resumen,
) -> Resultado<()> {
    let medio = m
        .medio
        .as_ref()
        .filter(|x| SE_BAJAN.contains(&x.tipo.as_str()));
    let mut adjunto = None;
    if let Some(x) = medio {
        let por_defecto = match x.tipo.as_str() {
            "image" => "jpg",
            "audio" => "ogg",
            "video" => "mp4",
            "sticker" => "webp",
            _ => "bin",
        };
        let nombre = nombre_seguro(
            x.nombre.as_deref().unwrap_or_default(),
            &format!("{}-{}.{por_defecto}", x.tipo, nombre_seguro(&m.id, "x")),
        );
        let ruta = format!(
            "whatsapp/medios/{}/{}/{}_{}",
            nombre_seguro(canal_id, "chat"),
            m.fecha.format("%Y-%m"),
            &hex::encode(Sha256::digest(m.id.as_bytes()))[..8],
            nombre
        );
        let igual = match &x.huella {
            Some(h) => ya_guardado(d, h).await?.map(|r| (h.clone(), r)),
            None => None,
        };
        // Ya guardado: nada que bajar. Fuera de los chats de trabajo, o sin cupo: queda pendiente (sin
        // huella, sin intentos) y lo baja una revisión siguiente si es de trabajo o si el usuario lo pide.
        // Paso 4.6c: si ya se importó con su archivo, tampoco se baja (lo toma `adoptar`).
        let bajado = if let Some((h, r)) = igual {
            Some(Ok((h, x.tamano.unwrap_or(0), r)))
        } else if !auto
            || *cupo == 0
            || crate::juntar::importado_con_archivo(&mut *d.pool.acquire().await?, chat_id, m)
                .await?
        {
            None
        } else {
            *cupo -= 1;
            bajar(d, canal, canal_id, &m.id, &ruta, resumen).await?
        };
        adjunto = Some((x, nombre, ruta, bajado));
    }

    let mut tx = d.pool.begin_with("BEGIN IMMEDIATE").await?;
    // Paso 4.6c: si ya estaba porque se importó de una exportación, ese toma este id en vez de repetirse.
    let adoptado = crate::juntar::adoptar(&mut tx, chat_id, m).await?;
    // Lo que se bajó para nada (se importó con su archivo mientras tanto) se quita después de guardar.
    let mut sobra = None;
    if adoptado
        .as_ref()
        .is_some_and(|(_, con_archivo)| *con_archivo)
    {
        if let Some((_, _, ruta, Some(Ok((_, _, r))))) = &adjunto
            && r == ruta
        {
            sobra = Some(r.clone());
        }
        adjunto = None;
    }
    let mensaje_id = match &adoptado {
        Some((id, _)) => id.clone(),
        None => uuid::Uuid::new_v4().to_string(),
    };
    if adoptado.is_none() {
        sqlx::query(
        "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio,
             fecha, texto, tipo, citado, creado)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&mensaje_id)
    .bind(d.org)
    .bind(chat_id)
    .bind(&m.id)
    .bind(&m.remitente)
    .bind(&m.remitente_nombre)
    .bind(m.mio)
    .bind(iso(m.fecha))
    .bind(&m.texto)
    .bind(m.medio.as_ref().map_or("texto", |x| x.tipo.as_str()))
    .bind(&m.citado)
    .bind(ahora())
    .execute(&mut *tx)
    .await?;
    }
    if let Some((x, nombre, ruta, bajado)) = adjunto {
        let (huella, tamano, ruta, error, intentos) = match bajado {
            Some(Ok((huella, tamano, ruta))) => (Some(huella), Some(tamano), ruta, None, 1),
            Some(Err((error, false))) => (None, x.tamano, ruta, Some(error), 1),
            Some(Err((error, true))) => (None, x.tamano, ruta, Some(error), INTENTOS),
            None => (None, x.tamano, ruta, None, 0),
        };
        let proximo = error
            .as_ref()
            .filter(|_| intentos < INTENTOS)
            .map(|_| proximo_intento(1));
        sqlx::query(
            "INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, tamano, ruta, huella, error,
                 intentos, a_pedido, huella_canal, proximo)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(d.org)
        .bind(&mensaje_id)
        .bind(nombre)
        .bind(&x.tipo)
        .bind(tamano)
        .bind(ruta)
        .bind(&huella)
        .bind(error)
        .bind(intentos)
        .bind(!auto && huella.is_none())
        .bind(&x.huella)
        .bind(proximo)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    if let Some(r) = sobra {
        let usado: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM wa_adjuntos WHERE organizacion_id = ? AND ruta = ?",
        )
        .bind(d.org)
        .bind(&r)
        .fetch_one(d.pool)
        .await
        .unwrap_or(1);
        if usado == 0 {
            let _ = std::fs::remove_file(d.datos.raiz().join(&r));
        }
    }
    resumen.mensajes += 1;
    Ok(())
}

#[cfg(test)]
mod pruebas {
    /// Versión 3.1: la cola de archivos no lee la fila entera de cada mensaje (solo su índice).
    #[tokio::test]
    async fn la_cola_de_archivos_lee_solo_el_indice_de_los_mensajes() {
        let tmp = ::pruebas::carpeta();
        let pool = nucleo::base::abrir(&tmp.path().join("tablero.db"))
            .await
            .unwrap();
        let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "EXPLAIN QUERY PLAN {}",
            super::SQL_COLA
        )))
        .bind("o")
        .bind(5)
        .bind("2026-12-16T00:00:00Z")
        .bind(50)
        .bind(true)
        .fetch_all(&pool)
        .await
        .unwrap();
        let plan = plan
            .into_iter()
            .map(|f| f.3)
            .collect::<Vec<_>>()
            .join(" | ");
        assert!(plan.contains("COVERING INDEX wa_mensajes_cola"), "{plan}");
    }
}
