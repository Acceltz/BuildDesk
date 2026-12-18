//! El motor propio de WhatsApp (paso 4.2): el Tablero se vincula con un QR como un dispositivo más del
//! celular y recibe los mensajes él mismo, sin el conector. Usa la biblioteca `whatsapp-rust` (MIT, no oficial).
//!
//! Lo que llega (en vivo, o el historial que manda el celular al vincular) se anota en el buzón
//! (`wa_motor_chats` y `wa_motor_mensajes`). [`Buzon`] es un [`Canal`] que lee ese buzón: `sincronizar` no
//! cambia. Solo envía lo que pasa por [`enviar`] (paso 4.3d, y solo con el envío prendido): la presencia es manual
//! (el Tablero nunca sale «en línea», así el celular sigue avisando los mensajes), no marca leído ni reacciona. Lo único que sale son las consultas de
//! lectura (nombres de los grupos, la agenda y las fotos de perfil: versión 3.3) y los acuses de recibo que el protocolo
//! exige, como con el conector.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use nucleo::base::SqlitePool;
use nucleo::carpeta::Carpeta;
use serde::Serialize;
use tokio::sync::Notify;
use tracing::{error, info, warn};
use whatsapp_rust::download::Downloadable;
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::*;
use whatsapp_rust::proto_helpers::MessageExt;
use whatsapp_rust::wacore::types::events::LazyHistorySync;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{
    HistorySyncCaptureHook, HookError, InboundDurabilityHook, Jid, MediaRetryResult,
    MediaReuploadRequest, MessageId, MessageRef, PresencePolicy,
};

use crate::ediciones::{self, Cambio};
use crate::numeros;

pub mod fotos;
pub mod historial;
mod nombres;
use crate::contactos::{self, Contacto};
use crate::{Canal, Chat, Error, Medio, Mensaje, Resultado};

pub mod salida;

/// Lo que comparten los motores (uno por número), el servicio y la pantalla.
#[derive(Default)]
pub struct Panel {
    numeros: Mutex<BTreeMap<String, Arc<Tablilla>>>,
    /// Llegó algo nuevo al buzón: el servicio lo pasa ya, sin esperar su turno.
    pub llego: Notify,
    /// Chats a los que otro les escribió en vivo (no en el historial) desde la última vez que se miró: solo a esos
    /// puede salir una respuesta automática (paso 4.3d).
    vivos: Mutex<BTreeSet<String>>,
    /// Lo que llega se anota de a un lote a la vez entre todos los números: así dos números que reciben a la vez
    /// a la misma persona no arman el mismo chat (paso 4.5a).
    anotando: tokio::sync::Mutex<()>,
    /// Lo que pidió la pantalla por número: `true` «Volver a vincular» (borra la sesión), `false` «Volver a
    /// conectar». El servicio lo hace en su próxima vuelta.
    pedidos: Mutex<BTreeMap<String, bool>>,
    /// Paso 4.6b: respuestas del celular a un pedido de historial (aunque vengan vacías), ya anotadas en el buzón.
    respuestas: std::sync::atomic::AtomicU64,
    /// Versión 3.7: los mensajes de otros que llegaron en vivo (chat y mensaje, como en el buzón), para los avisos de
    /// Windows de la app: nunca el historial ni lo importado. Como mucho [`PARA_AVISAR`].
    para_avisar: Mutex<Vec<(String, String)>>,
}

/// Versión 3.7: cuántos mensajes en vivo se guardan para avisar si nadie los toma (la app cerrada: la consola).
const PARA_AVISAR: usize = 500;

impl Panel {
    /// La tablilla de un número (de `wa_cuentas`); se crea si no estaba.
    pub fn tablilla(&self, cuenta_id: &str) -> Arc<Tablilla> {
        self.numeros
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(cuenta_id.to_string())
            .or_default()
            .clone()
    }

    pub fn olvidar(&self, cuenta_id: &str) {
        self.numeros
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(cuenta_id);
    }

    /// El primero de estos números (filas de `wa_cuentas`) que esté conectado.
    fn conectado(&self, cuentas: &[String]) -> Option<(String, Arc<Client>)> {
        let numeros = self.numeros.lock().unwrap_or_else(|e| e.into_inner());
        cuentas.iter().find_map(|c| {
            numeros
                .get(c)
                .and_then(|t| t.cliente())
                .map(|cl| (c.clone(), cl))
        })
    }

    /// Cualquier número conectado (para bajar un archivo basta cualquiera: el mensaje trae su llave).
    fn cualquiera(&self) -> Option<Arc<Client>> {
        let numeros = self.numeros.lock().unwrap_or_else(|e| e.into_inner());
        numeros.values().find_map(|t| t.cliente())
    }

    /// Para pedirle algo al celular sobre un chat (historial, un archivo vencido): un número de ese chat que esté
    /// conectado (otro número no tiene ese chat); cualquiera solo si el chat no es de ningún número. Nunca para
    /// enviar.
    async fn cliente_para(
        &self,
        pool: &SqlitePool,
        org: &str,
        chat: &str,
    ) -> Resultado<Option<Arc<Client>>> {
        let suyos = numeros::de_chat(pool, org, chat).await?;
        if suyos.is_empty() {
            return Ok(self.cualquiera());
        }
        let mut cuentas = Vec::new();
        for n in &suyos {
            cuentas.extend(numeros::cuentas_de(pool, org, n).await?);
        }
        match self.conectado(&cuentas) {
            Some((_, c)) => Ok(Some(c)),
            None => Err(Error::Canal(format!(
                "el número +{} de este chat no está conectado: vuelva a intentarlo cuando se conecte",
                suyos.join(" ni el +")
            ))),
        }
    }

    /// Paso 4.5b: «Volver a vincular» (`borrar`: se borra la sesión de ese número y sale un QR nuevo; lo guardado
    /// se queda) o «Volver a conectar» (la misma sesión, por ejemplo después de que otro programa la usó).
    pub fn pedir_reinicio(&self, cuenta_id: &str, borrar: bool) {
        let tablilla = self.tablilla(cuenta_id);
        tablilla.empezar_historial(false);
        tablilla.poner(
            "arrancando",
            None,
            Some(if borrar {
                "borrando la sesión vieja…".into()
            } else {
                "volviendo a conectar…".into()
            }),
        );
        self.pedidos
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(cuenta_id.to_string(), borrar);
    }

    /// Lo que pidió la pantalla desde la última vez, y se vacía.
    pub fn tomar_pedidos(&self) -> BTreeMap<String, bool> {
        std::mem::take(&mut *self.pedidos.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Paso 4.5b: no se pudo borrar la sesión vieja de un número; no arranca hasta que se reabra el Tablero.
    pub fn sesion_no_borrada(&self, cuenta_id: &str) {
        self.tablilla(cuenta_id).poner(
            "desvinculado",
            None,
            Some("no se pudo borrar la sesión vieja: cierre y abra BuildDesk".into()),
        );
    }

    /// Anota que a un chat le escribieron en vivo.
    pub fn anotar_vivo(&self, chat: &str) {
        self.vivos
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(chat.to_string());
    }

    /// Paso 4.6b: el celular respondió un pedido de historial (lo que trajo ya está en el buzón).
    fn respondio(&self) {
        self.respuestas
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    /// Cuántas respuestas a pedidos de historial han llegado desde que arrancó la app.
    pub fn respuestas(&self) -> u64 {
        self.respuestas.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Los chats a los que les escribieron en vivo desde la última vez, y se vacía.
    pub fn tomar_vivos(&self) -> BTreeSet<String> {
        std::mem::take(&mut *self.vivos.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Versión 3.7: anota un mensaje de otro que llegó en vivo (chat y mensaje del buzón), para su aviso de Windows.
    pub fn anotar_para_avisar(&self, chat: &str, mensaje: &str) {
        let mut lista = self.para_avisar.lock().unwrap_or_else(|e| e.into_inner());
        lista.push((chat.to_string(), mensaje.to_string()));
        if lista.len() > PARA_AVISAR {
            let sobran = lista.len() - PARA_AVISAR;
            lista.drain(..sobran);
        }
    }

    /// Versión 3.7: los mensajes en vivo que faltan por avisar (chat y mensaje del buzón), y se vacía.
    pub fn tomar_para_avisar(&self) -> Vec<(String, String)> {
        std::mem::take(&mut *self.para_avisar.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// Cuántos mensajes anteriores se piden de una vez (como WhatsApp Web al subir en un chat).
const PEDIDO: i32 = 50;

fn sin_motor() -> Error {
    Error::Canal(
        "el motor no está conectado: pruebe cuando Sistema › Cuentas › WhatsApp diga «Conectado»"
            .into(),
    )
}

/// El mensaje más viejo guardado de un chat (en el Tablero o en el buzón): id, si es propio y fecha. Desde
/// ahí se le pide al celular lo anterior.
async fn mas_viejo(
    pool: &SqlitePool,
    org: &str,
    chat: &str,
) -> Resultado<Option<(String, bool, String)>> {
    Ok(sqlx::query_as(
        "SELECT id, mio, fecha FROM (
             SELECT m.canal_id AS id, m.mio, m.fecha FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id
             WHERE w.organizacion_id = ?1 AND w.canal_id = ?2 AND INSTR(m.canal_id, ':') = 0
             UNION ALL
             SELECT id, mio, fecha FROM wa_motor_mensajes WHERE organizacion_id = ?1 AND chat_jid = ?2)
         ORDER BY fecha, id LIMIT 1",
    )
    .bind(org)
    .bind(chat)
    .fetch_optional(pool)
    .await?)
}

/// Paso 4.2b, solo cuando el usuario toca «Traer mensajes más viejos»: le pide a su propio celular los
/// [`PEDIDO`] mensajes anteriores al más viejo guardado. Va solo al celular propio (nunca a un contacto; nadie
/// ve nada) y lo autorizó el usuario (decisión n.º 116). La respuesta llega como un historial más y se anota
/// en el buzón como cualquiera.
pub async fn pedir_historial(
    pool: &SqlitePool,
    org: &str,
    panel: &Panel,
    chat: &str,
) -> Resultado<()> {
    let (id, mio, fecha) = mas_viejo(pool, org, chat).await?.ok_or_else(|| {
        Error::Canal("este chat no tiene mensajes guardados para saber desde dónde pedir".into())
    })?;
    let cliente = panel
        .cliente_para(pool, org, chat)
        .await?
        .ok_or_else(sin_motor)?;
    let jid = jid_whatsapp(chat)?;
    let ms = DateTime::parse_from_rfc3339(&fecha).map_or(0, |d| d.timestamp_millis());
    cliente
        .fetch_message_history(&jid, &id, mio, ms, PEDIDO)
        .await
        .map_err(|e| Error::Canal(format!("el celular no recibió el pedido: {e}")))?;
    info!("WhatsApp: se le pidió al celular propio el historial anterior de un chat");
    Ok(())
}

/// El chat como lo entiende WhatsApp (sin el número propio que el Tablero le pone detrás).
fn jid_whatsapp(chat: &str) -> Resultado<Jid> {
    // Paso 4.6c: un chat creado al importar una exportación no tiene dirección de WhatsApp.
    if chat.starts_with(crate::importar::CHAT_IMPORTADO) {
        return Err(Error::Canal(
            "este chat vino de una exportación: WhatsApp no lo conoce todavía".into(),
        ));
    }
    numeros::jid_de(chat)
        .parse()
        .map_err(|_| Error::Canal(format!("no se entiende el chat {chat}")))
}

/// Paso 4.5a: el número propio por el que sale lo que se escribe en un chat, y su motor. Siempre el del chat (en un
/// grupo con varios, `desde`, que escoge el usuario); si no está conectado, no sale por otro.
async fn para_enviar(
    pool: &SqlitePool,
    org: &str,
    panel: &Panel,
    chat: &str,
    desde: Option<&str>,
) -> Resultado<(String, Arc<Client>)> {
    let numero = numeros::para_enviar(pool, org, chat, desde).await?;
    let cuentas = numeros::cuentas_de(pool, org, &numero).await?;
    panel.conectado(&cuentas).ok_or_else(|| {
        Error::Canal(format!(
            "el número +{numero} de este chat no está conectado: no salió nada (mire Sistema › Cuentas › WhatsApp)"
        ))
    })
}

/// Paso 4.3d: envía un texto a un chat por su número (paso 4.5a; en un grupo con varios números propios, por
/// `desde`). Solo se llama si el usuario prendió el envío (Configuración → Envío): eso lo mira quien llama. Lo
/// enviado queda en el buzón como propio y la revisión siguiente lo pasa al chat. Devuelve el id del mensaje.
pub async fn enviar(
    pool: &SqlitePool,
    org: &str,
    panel: &Panel,
    chat: &str,
    texto: &str,
    desde: Option<&str>,
) -> Resultado<String> {
    let texto = texto.trim();
    if texto.is_empty() {
        return Err(Error::Canal("el mensaje está vacío".into()));
    }
    let (cuenta, cliente) = para_enviar(pool, org, panel, chat, desde).await?;
    let jid = jid_whatsapp(chat)?;
    let grupo = jid.server.as_str() == "g.us";
    let enviado = match cliente
        .send_message(jid.clone(), wa::Message::text(texto))
        .await
    {
        Ok(e) => e,
        // Versión 3.3 (n.º 390): un 400 a un grupo viene de las consultas que se hacen antes de mandar (los datos del
        // grupo o los aparatos de sus miembros), así que el mensaje no salió: se intenta una vez más pidiéndolos de
        // nuevo, sin lo guardado.
        Err(e) if grupo && rechazo(&e) == Some(400) => {
            warn!(
                "WhatsApp: WhatsApp rechazó un envío a un grupo (400); se intenta otra vez con el grupo al día"
            );
            let opciones = whatsapp_rust::SendOptions::default()
                .with_group_metadata_freshness(whatsapp_rust::Freshness::Refresh)
                .with_device_freshness(whatsapp_rust::Freshness::Refresh);
            cliente
                .send(
                    whatsapp_rust::SendRequest::new(&jid, wa::Message::text(texto))
                        .with_options(opciones),
                )
                .await
                .map_err(|e| fallo_al_enviar(&e, grupo, true))?
        }
        Err(e) => return Err(fallo_al_enviar(&e, grupo, false)),
    };
    let id = enviado.message_id.to_string();
    // Ya salió: si anotarlo falla, igual salió (decirle «no salió» lo haría enviarlo dos veces).
    match anotar_enviado(pool, org, &cuenta, chat, &id, texto).await {
        Ok(()) => panel.llego.notify_one(),
        Err(e) => warn!("WhatsApp: salió un mensaje, pero no se pudo anotar en el buzón: {e}"),
    }
    info!("WhatsApp: se envió un mensaje a un chat");
    Ok(id)
}

/// El código con que WhatsApp rechazó un pedido, si fue eso.
fn rechazo(e: &whatsapp_rust::SendError) -> Option<u16> {
    use whatsapp_rust::ErrorChainExt;
    e.server_rejection().map(|r| r.code)
}

/// Versión 3.3 (n.º 390): un envío que falló queda en el registro (sin el texto ni a quién) y el aviso dice en
/// español qué pasó.
fn fallo_al_enviar(e: &whatsapp_rust::SendError, grupo: bool, reintentado: bool) -> Error {
    use whatsapp_rust::ErrorChainExt;
    let codigo = e.server_rejection().map(|r| (r.code, r.text.to_string()));
    let (tiempo, corte) = (
        e.is_timeout(),
        e.is_transport_unavailable() || matches!(e, whatsapp_rust::SendError::NotLoggedIn),
    );
    let a = if grupo { "a un grupo" } else { "a una persona" };
    match &codigo {
        Some((c, t)) => error!("WhatsApp: un mensaje {a} no salió: WhatsApp lo rechazó ({c} {t})"),
        None if tiempo => error!("WhatsApp: un mensaje {a} quedó sin respuesta de WhatsApp"),
        None if corte => error!("WhatsApp: un mensaje {a} no salió: no había conexión"),
        None => error!("WhatsApp: un mensaje {a} no salió por un error del motor"),
    }
    Error::Canal(aviso_de_envio(
        codigo.map(|c| c.0),
        tiempo,
        corte,
        grupo,
        reintentado,
    ))
}

/// Lo que ve el usuario cuando un mensaje no salió (lo escrito se queda en la caja).
fn aviso_de_envio(
    codigo: Option<u16>,
    tiempo: bool,
    corte: bool,
    grupo: bool,
    reintentado: bool,
) -> String {
    let otra = if reintentado {
        " Se intentó dos veces, la segunda con los datos del grupo al día."
    } else {
        ""
    };
    match codigo {
        Some(c) if grupo => format!(
            "WhatsApp rechazó el mensaje para este grupo (código {c}).{otra} No salió: lo escrito no se perdió. \
             Pruebe más tarde, o envíelo desde el celular."
        ),
        Some(c) => format!(
            "WhatsApp rechazó el mensaje (código {c}). No salió: lo escrito no se perdió. Pruebe más tarde."
        ),
        None if tiempo => "WhatsApp no respondió a tiempo. Mire el chat en el celular antes de volver a enviarlo: \
                           puede que sí haya salido."
            .into(),
        None if corte => "Se cortó la conexión con WhatsApp: el mensaje no salió. Vuelva a enviarlo cuando \
                          Sistema › Cuentas › WhatsApp diga «Conectado»."
            .into(),
        None => "El mensaje no salió por un error del motor de WhatsApp. Lo escrito no se perdió.".into(),
    }
}

/// Lo enviado desde el Tablero, al buzón como propio.
async fn anotar_enviado(
    pool: &SqlitePool,
    org: &str,
    cuenta: &str,
    chat: &str,
    id: &str,
    texto: &str,
) -> Resultado<()> {
    let fila = Fila {
        chat: chat.to_string(),
        chat_nombre: None,
        es_grupo: chat.ends_with("@g.us"),
        id: id.to_string(),
        remitente: String::new(),
        remitente_nombre: None,
        mio: true,
        fecha: Utc::now(),
        texto: texto.to_string(),
        citado: None,
        medio: None,
        remitente_jid: None,
    };
    guardar(pool, org, cuenta, &[fila]).await
}

/// Dónde está el archivo de un mensaje (su camino en WhatsApp) y su llave.
fn camino_y_llave(m: &mut wa::Message) -> Option<(&mut Option<String>, Option<Vec<u8>>)> {
    macro_rules! parte {
        ($($campo:ident),*) => {$(
            if let Some(x) = m.$campo.as_option_mut() {
                return Some((&mut x.direct_path, x.media_key.clone()));
            }
        )*};
    }
    parte!(
        image_message,
        video_message,
        ptv_message,
        audio_message,
        document_message,
        sticker_message
    );
    None
}

/// Paso 4.7d: cuáles de estos números (solo dígitos, con indicativo) tienen WhatsApp. Solo se le pregunta a WhatsApp,
/// como hace el celular al guardar un contacto: a esas personas no les llega nada. Se pregunta de a 50. `None` si
/// ningún número propio está conectado (quedan «sin revisar»).
pub async fn tiene_whatsapp(
    panel: &Panel,
    numeros: &[String],
) -> Resultado<Option<BTreeMap<String, bool>>> {
    let Some(cliente) = panel.cualquiera() else {
        return Ok(None);
    };
    let mut hallados = BTreeMap::new();
    for tanda in numeros.chunks(50) {
        let jids: Vec<Jid> = tanda.iter().map(|n| Jid::pn(n.as_str())).collect();
        let r = cliente
            .contacts()
            .is_on_whatsapp(&jids)
            .await
            .map_err(|e| Error::Canal(format!("WhatsApp no contestó: {e}")))?;
        hallados.extend(tanda.iter().map(|n| (n.clone(), false)));
        for x in r.into_iter().filter(|x| x.is_registered) {
            let jid = x.pn_jid.unwrap_or(x.jid);
            hallados.insert(jid.user.to_string(), true);
        }
    }
    Ok(Some(hallados))
}

/// Paso 4.2b, solo cuando el usuario toca «Pedir a quien lo envió» en un archivo que ya no está en WhatsApp:
/// WhatsApp le pide al teléfono de quien lo envió que lo vuelva a subir (un aviso técnico; a esa persona no le
/// llega ningún mensaje). Lo autorizó el usuario (decisión n.º 116). Si se pudo, el mensaje queda con su
/// camino nuevo y la próxima revisión lo baja como siempre.
pub async fn pedir_de_nuevo(
    pool: &SqlitePool,
    org: &str,
    panel: &Panel,
    chat: &str,
    mensaje: &str,
) -> Resultado<()> {
    type FilaMedio = (Option<Vec<u8>>, bool, String, Option<String>);
    let fila: Option<FilaMedio> = sqlx::query_as(
        "SELECT medio_proto, mio, remitente, remitente_jid FROM wa_motor_mensajes
         WHERE organizacion_id = ? AND chat_jid = ? AND id = ?",
    )
    .bind(org)
    .bind(chat)
    .bind(mensaje)
    .fetch_optional(pool)
    .await?;
    let Some((Some(proto), mio, remitente, remitente_jid)) = fila else {
        return Err(Error::Canal(
            "ese archivo llegó por el conector: el motor no lo puede pedir de nuevo".into(),
        ));
    };
    let cliente = panel
        .cliente_para(pool, org, chat)
        .await?
        .ok_or_else(sin_motor)?;
    let mut msg = wa::Message::decode_from_slice(&proto)
        .map_err(|e| Error::Canal(format!("el archivo quedó mal anotado: {e}")))?;
    let Some((camino, Some(llave))) = camino_y_llave(&mut msg) else {
        return Err(Error::Canal("ese mensaje no tiene archivo".into()));
    };
    let llave: [u8; 32] = llave
        .try_into()
        .map_err(|_| Error::Canal("la llave del archivo no sirve".into()))?;
    let jid = jid_whatsapp(chat)?;
    // En un grupo hay que decir quién lo envió, con el mismo nombre que usó WhatsApp (en los grupos nuevos, su
    // número interno «@lid»).
    let autor: Option<Jid> = if jid.server.as_str() == "g.us" && !mio {
        match remitente_jid {
            Some(j) => j.parse().ok(),
            None => Some(autor_viejo(&cliente, &remitente).await),
        }
    } else {
        None
    };
    let id = MessageId::new(mensaje).map_err(|e| Error::Canal(format!("mensaje raro: {e}")))?;
    let destino = MessageRef::new(&jid, id, autor.as_ref(), mio)
        .map_err(|e| Error::Canal(format!("no se pudo pedir: {e}")))?;
    let pedido = MediaReuploadRequest {
        target: destino,
        media_key: &llave,
    };
    match cliente.media_reupload().request(&pedido).await {
        Ok(MediaRetryResult::Success { direct_path, .. }) => *camino = Some(direct_path),
        Ok(MediaRetryResult::NotFound) => {
            return Err(Error::Canal(
                "el teléfono de quien lo envió ya no tiene ese archivo".into(),
            ));
        }
        Ok(_) => {
            return Err(Error::Canal(
                "WhatsApp no pudo recuperar ese archivo".into(),
            ));
        }
        Err(e) => {
            return Err(Error::Canal(format!(
                "no hubo respuesta (el teléfono de quien lo envió puede estar apagado): {e}"
            )));
        }
    }
    sqlx::query(
        "UPDATE wa_motor_mensajes SET medio_proto = ? WHERE organizacion_id = ? AND chat_jid = ? AND id = ?",
    )
    .bind(msg.encode_to_vec())
    .bind(org)
    .bind(chat)
    .bind(mensaje)
    .execute(pool)
    .await?;
    info!("WhatsApp: un archivo vencido se volvió a subir");
    Ok(())
}

/// Quién envió un mensaje anotado antes de guardar su nombre completo (paso 4.4b, punto 18): solo quedó el
/// número. Si WhatsApp lo conoce con un número interno, ese (los grupos ya van por números internos); si no, el
/// teléfono.
async fn autor_viejo(cliente: &Client, remitente: &str) -> Jid {
    let lid = Jid::lid(remitente);
    if let Ok(Some(_)) = cliente.get_lid_pn_entry(&lid).await {
        return lid;
    }
    let pn = Jid::pn(remitente);
    match cliente.get_lid_pn_entry(&pn).await {
        Ok(Some(e)) => Jid::lid(e.lid.as_ref()),
        _ => pn,
    }
}

/// Cómo va el motor de un número: lo que se muestra en Configuración.
#[derive(Default)]
pub struct Tablilla {
    situacion: Mutex<Situacion>,
    cliente: Mutex<Option<Arc<Client>>>,
    /// Mientras muestra el QR: con él se pide el código de 8 letras (paso 4.5b).
    vinculando: Mutex<Option<Arc<Client>>>,
    /// Recién vinculado: solo entonces se cuenta el historial que llega (para el paso a paso).
    recien: std::sync::atomic::AtomicBool,
    /// Versión 3.3: cambios de la agenda del celular en espera de anotarse juntos.
    agenda: Mutex<Vec<nombres::Agenda>>,
    /// Ya se intentó repasar la agenda en esta sesión.
    repaso: std::sync::atomic::AtomicBool,
    /// Dónde van las fotos de perfil de este número, y si se están bajando.
    dir_fotos: Mutex<Option<std::path::PathBuf>>,
    bajando_fotos: std::sync::atomic::AtomicBool,
}

/// Cómo está el motor, para mostrarlo en Configuración.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Situacion {
    /// apagado, arrancando, qr (esperando que lo lean con el celular), conectado, desconectado, desvinculado o
    /// reemplazado (otro programa abrió la misma sesión).
    pub fase: String,
    /// El texto del QR para vincular (solo en la fase «qr»).
    pub qr: Option<String>,
    pub detalle: Option<String>,
    /// Mensajes del historial que mandó el celular desde que arrancó (para ver el avance al vincular).
    pub historial: usize,
}

impl Tablilla {
    pub fn situacion(&self) -> Situacion {
        let s = self
            .situacion
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if s.fase.is_empty() {
            Situacion {
                fase: "apagado".into(),
                ..s
            }
        } else {
            s
        }
    }

    fn poner(&self, fase: &str, qr: Option<String>, detalle: Option<String>) {
        let mut s = self.situacion.lock().unwrap_or_else(|e| e.into_inner());
        *s = Situacion {
            fase: fase.into(),
            qr,
            detalle,
            historial: s.historial,
        };
    }

    /// Un número desvinculado o reemplazado no se reconecta solo: ese aviso se queda hasta que el usuario actúe.
    fn parado(&self) -> bool {
        let s = self.situacion.lock().unwrap_or_else(|e| e.into_inner());
        s.fase == "desvinculado" || s.fase == "reemplazado"
    }

    fn sumar_historial(&self, n: usize) {
        if self.recien.load(std::sync::atomic::Ordering::Relaxed) {
            self.situacion
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .historial += n;
        }
    }

    /// El conteo del historial vuelve a cero; `recien`: se acaba de vincular y lo que llegue se cuenta.
    fn empezar_historial(&self, recien: bool) {
        self.recien
            .store(recien, std::sync::atomic::Ordering::Relaxed);
        self.situacion
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .historial = 0;
    }

    fn poner_vinculando(&self, c: Option<Arc<Client>>) {
        *self.vinculando.lock().unwrap_or_else(|e| e.into_inner()) = c;
    }

    fn cliente(&self) -> Option<Arc<Client>> {
        self.cliente
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn poner_cliente(&self, c: Option<Arc<Client>>) {
        *self.cliente.lock().unwrap_or_else(|e| e.into_inner()) = c;
    }

    fn dir_fotos(&self) -> Option<std::path::PathBuf> {
        self.dir_fotos
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn poner_dir_fotos(&self, dir: std::path::PathBuf) {
        *self.dir_fotos.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir);
    }
}

/// El buzón como [`Canal`]: uno solo para todos los números (un grupo en el que están dos números propios
/// queda una vez). Lee lo anotado y baja archivos con cualquier número conectado. Se puede leer aunque no
/// haya motor corriendo (los archivos esperan a que alguno se conecte).
#[derive(Clone)]
pub struct Buzon {
    pool: SqlitePool,
    org: String,
    panel: Arc<Panel>,
}

impl Buzon {
    pub fn nuevo(pool: SqlitePool, org: String, panel: Arc<Panel>) -> Buzon {
        Buzon { pool, org, panel }
    }
}

/// El archivo de la sesión de un número (sus llaves: como una contraseña, no sale del PC).
pub fn sesion(carpeta: &Carpeta, cuenta_id: &str) -> std::path::PathBuf {
    carpeta.raiz().join("whatsapp").join("motor").join(format!(
        "{}.db",
        nucleo::carpeta::nombre_seguro(cuenta_id, "numero")
    ))
}

/// El motor de un número, corriendo. Se cierra con [`Motor::cerrar`]; si solo se suelta, se corta.
pub struct Motor {
    tablilla: Arc<Tablilla>,
    bot: BotHandle,
}

impl Motor {
    /// Arranca el motor de un número con su sesión guardada. Sin sesión, muestra un QR para vincularlo
    /// (en su [`Tablilla`]).
    pub async fn arrancar(carpeta: &Carpeta, buzon: &Buzon, cuenta_id: &str) -> Resultado<Motor> {
        let ruta = sesion(carpeta, cuenta_id);
        if let Some(dir) = ruta.parent() {
            std::fs::create_dir_all(dir).map_err(|fuente| Error::Archivo {
                ruta: dir.to_path_buf(),
                fuente,
            })?;
        }
        let tablilla = buzon.panel.tablilla(cuenta_id);
        tablilla.poner("arrancando", None, None);
        tablilla.poner_dir_fotos(fotos::carpeta_de(carpeta, cuenta_id));
        let bot = armar(&ruta, buzon, cuenta_id).await?;
        Ok(Motor {
            tablilla,
            bot: bot.spawn(),
        })
    }

    /// Cierra la conexión con orden (la sesión queda guardada para la próxima vez).
    pub async fn cerrar(self) {
        self.tablilla.poner_cliente(None);
        self.tablilla.poner_vinculando(None);
        let _ = self.bot.shutdown().await;
        self.tablilla.poner("apagado", None, None);
    }
}

/// Lo que se escucha de la biblioteca: lo demás (presencias, recibos, llamadas…) ni se arma, así no llena la cola.
const EVENTOS: &[EventKind] = &[
    EventKind::PairingQrCode,
    EventKind::PairSuccess,
    EventKind::Connected,
    EventKind::Disconnected,
    EventKind::LoggedOut,
    EventKind::StreamReplaced,
    EventKind::PairingQrCodesExhausted,
    EventKind::TemporaryBan,
    EventKind::ClientOutdated,
    // Solo por los que el celular recupera (PDO): esos no pasan por el guardián.
    EventKind::Messages,
    // Versión 3.3: la agenda del celular (los nombres) y los cambios de foto de perfil.
    EventKind::ContactUpdate,
    EventKind::ContactRemoved,
    EventKind::PictureUpdate,
];

/// Eventos en espera, en orden (paso 4.4b, punto 2). Los mensajes y el historial no pasan por aquí sino por
/// [`Guardian`], que nunca bota nada; aquí quedan los avisos de conexión.
const COLA: usize = 4096;

/// El cliente de un número, sin arrancar: el motor y las pruebas (que nunca lo conectan).
async fn armar(ruta: &std::path::Path, buzon: &Buzon, cuenta_id: &str) -> Resultado<Bot> {
    let tienda = SqliteStore::open(&ruta.to_string_lossy())
        .await
        .map_err(|e| Error::Canal(format!("no se pudo abrir la sesión del motor: {e}")))?;
    let tablilla = buzon.panel.tablilla(cuenta_id);
    let (b, t, c) = (buzon.clone(), tablilla, cuenta_id.to_string());
    Bot::builder()
        .with_backend(tienda)
        // Nunca «en línea»: si no, el celular deja de avisar los mensajes nuevos.
        .with_presence_policy(PresencePolicy::Manual)
        // Paso 4.4b, punto 1: WhatsApp da el mensaje por recibido solo después de guardarlo en el buzón; si
        // guardar falla, lo vuelve a mandar en la próxima conexión.
        .with_inbound_durability_hook(Guardian {
            buzon: buzon.clone(),
            cuenta: cuenta_id.to_string(),
        })
        // Igual el historial: el celular no recibe el «recibido» de una tanda hasta que quedó guardada.
        .with_history_sync_capture_hook(Guardian {
            buzon: buzon.clone(),
            cuenta: cuenta_id.to_string(),
        })
        .with_event_delivery(EventDelivery::Ordered { capacity: COLA })
        .on_event_for(EVENTOS, move |evento, cliente| {
            let (b, t, c) = (b.clone(), t.clone(), c.clone());
            async move { atender(&b, &t, &c, &evento, cliente).await }
        })
        .build()
        .await
        .map_err(|e| Error::Canal(format!("no se pudo arrancar el motor: {e}")))
}

/// Guarda cada tanda de mensajes antes de que WhatsApp la dé por recibida (lo que no se guardó, se repite).
struct Guardian {
    buzon: Buzon,
    cuenta: String,
}

#[whatsapp_rust::async_trait]
impl InboundDurabilityHook for Guardian {
    async fn on_messages(
        &self,
        cliente: Arc<Client>,
        lote: &[InboundMessage],
    ) -> Result<(), HookError> {
        anotar_llegados(&self.buzon, &self.cuenta, &cliente, lote.iter())
            .await
            .map_err(|e| {
                error!(
                    "WhatsApp: el motor no pudo anotar lo que llegó; WhatsApp lo vuelve a mandar: {e}"
                );
                Box::new(e) as HookError
            })
    }
}

/// Tope al descomprimir una tanda de historial (el celular las manda de pocos MB).
const TOPE_HISTORIAL: usize = 1 << 30;

#[whatsapp_rust::async_trait]
impl HistorySyncCaptureHook for Guardian {
    async fn on_history_sync(
        &self,
        cliente: Arc<Client>,
        _id: &str,
        tipo: Option<wa::message::HistorySyncType>,
        comprimido: &[u8],
    ) -> Result<(), HookError> {
        let tanda = LazyHistorySync::new(
            whatsapp_rust::bytes::Bytes::copy_from_slice(comprimido),
            TOPE_HISTORIAL,
            0,
            None,
            None,
        );
        let Some(historial) = tanda.get() else {
            warn!("WhatsApp: llegó una tanda de historial que no se pudo leer");
            return Ok(());
        };
        let a_pedido = tipo == Some(wa::message::HistorySyncType::ON_DEMAND);
        // El celular no promete volver a mandar una tanda sin «recibido»: se insiste un poco antes de rendirse.
        let mut intento = 0;
        loop {
            match anotar_historial(&self.buzon, &self.cuenta, &cliente, historial, a_pedido).await {
                Ok(()) => {
                    if a_pedido {
                        self.buzon.panel.respondio();
                    }
                    return Ok(());
                }
                Err(e) if intento < 2 => {
                    warn!("WhatsApp: no se pudo anotar una tanda de historial; se reintenta: {e}");
                    intento += 1;
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
                Err(e) => {
                    error!("WhatsApp: una tanda de historial no se pudo anotar: {e}");
                    return Err(Box::new(e));
                }
            }
        }
    }
}

/// Guarda lo que llegó en vivo y avisa al servicio (paso 4.4b, punto 1). Lo usan el guardián y los mensajes que
/// el celular recupera (PDO), que solo llegan como evento.
async fn anotar_llegados<'a>(
    b: &Buzon,
    cuenta: &str,
    cliente: &Client,
    lote: impl Iterator<Item = &'a InboundMessage> + Send,
) -> Result<(), Error> {
    let (pool, org) = (&b.pool, b.org.as_str());
    let filas = {
        let _turno = b.panel.anotando.lock().await;
        let propio = numero_propio(pool, org, cuenta).await;
        let (mut filas, mut cambios) = (Vec::new(), Vec::new());
        for m in lote {
            match de_vivo(pool, org, cliente, propio.as_deref(), &m.info, &m.message).await {
                Some(Ok(f)) => filas.push(f),
                Some(Err(c)) => cambios.push(c),
                None => {}
            }
        }
        guardar(pool, org, cuenta, &filas).await?;
        // Paso 4.6e: ediciones, borrados para todos y reacciones; se aplican en la revisión.
        ediciones::anotar(pool, org, propio.as_deref(), &cambios).await?;
        if !cambios.is_empty() {
            b.panel.llego.notify_one();
        }
        filas
    };
    for f in filas.iter().filter(|f| !f.mio && !f.es_grupo) {
        b.panel.anotar_vivo(&f.chat);
    }
    // Versión 3.7: también los grupos, para los avisos de Windows.
    for f in filas.iter().filter(|f| !f.mio) {
        b.panel.anotar_para_avisar(&f.chat, &f.id);
    }
    if !filas.is_empty() {
        b.panel.llego.notify_one();
    }
    Ok(())
}

/// Guarda una tanda del historial que manda el celular. `a_pedido`: es la respuesta a un pedido de historial viejo
/// (4.2b y 4.6b).
async fn anotar_historial(
    b: &Buzon,
    cuenta: &str,
    cliente: &Client,
    historial: &wa::HistorySync,
    a_pedido: bool,
) -> Result<(), Error> {
    let (pool, org) = (&b.pool, b.org.as_str());
    let n = {
        let _turno = b.panel.anotando.lock().await;
        let propio = numero_propio(pool, org, cuenta).await;
        // Versión 3.3: los nombres que trae (agenda, chats, los que se pusieron las personas) y los números de los «@lid».
        nombres::anotar_del_historial(b, propio.as_deref(), historial).await?;
        let (filas, cambios) =
            del_historial(pool, org, cliente, propio.as_deref(), historial).await;
        let (filas, cambios) = if a_pedido {
            de_chats_que_siguen(pool, org, filas, cambios).await?
        } else {
            (filas, cambios)
        };
        guardar(pool, org, cuenta, &filas).await?;
        ediciones::anotar(pool, org, propio.as_deref(), &cambios).await?;
        filas.len()
    };
    contactos::poner_todos(pool, org).await?;
    info!("WhatsApp: el celular mandó historial ({n} mensajes)");
    b.panel.tablilla(cuenta).sumar_historial(n);
    b.panel.llego.notify_one();
    Ok(())
}

/// Paso 4.6b: la respuesta a un pedido de historial puede llegar después de que el usuario borró ese chat (el pedido
/// ya iba en camino). Lo de un chat que ya no está ni en el Tablero ni en el buzón se descarta: si no, el chat volvería
/// con 50 mensajes viejos. Un pedido así solo se hace sobre un chat que ya tenía mensajes, así que no se pierde un
/// chat nuevo de verdad.
async fn de_chats_que_siguen(
    pool: &SqlitePool,
    org: &str,
    filas: Vec<Fila>,
    cambios: Vec<Cambio>,
) -> Result<(Vec<Fila>, Vec<Cambio>), Error> {
    let mut siguen = BTreeMap::new();
    for chat in filas
        .iter()
        .map(|f| &f.chat)
        .chain(cambios.iter().map(|c| &c.chat))
    {
        if siguen.contains_key(chat) {
            continue;
        }
        let sigue: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM wa_chats WHERE organizacion_id = ?1 AND canal_id = ?2)
                 OR EXISTS (SELECT 1 FROM wa_motor_mensajes WHERE organizacion_id = ?1 AND chat_jid = ?2)",
        )
        .bind(org)
        .bind(chat)
        .fetch_one(pool)
        .await?;
        if !sigue {
            info!("WhatsApp: llegó historial pedido de un chat que ya se borró; no se guarda");
        }
        siguen.insert(chat.clone(), sigue);
    }
    Ok((
        filas.into_iter().filter(|f| siguen[&f.chat]).collect(),
        cambios.into_iter().filter(|c| siguen[&c.chat]).collect(),
    ))
}

/// El teléfono de un número propio (se sabe al vincularlo).
async fn numero_propio(pool: &SqlitePool, org: &str, cuenta_id: &str) -> Option<String> {
    sqlx::query_scalar(
        "SELECT numero FROM wa_cuentas WHERE organizacion_id = ? AND id = ? AND numero IS NOT NULL",
    )
    .bind(org)
    .bind(cuenta_id)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
}

async fn atender(
    b: &Buzon,
    tablilla: &Tablilla,
    cuenta_id: &str,
    evento: &Event,
    cliente: Arc<Client>,
) {
    let (pool, org) = (&b.pool, b.org.as_str());
    let r = match evento {
        Event::PairingQrCode(q) => {
            tablilla.poner_vinculando(Some(cliente));
            tablilla.poner("qr", Some(q.code.clone()), None);
            return;
        }
        Event::PairSuccess(p) => {
            info!("WhatsApp: un número quedó vinculado con el motor");
            tablilla.poner_vinculando(None);
            tablilla.empezar_historial(true);
            tablilla.poner("arrancando", None, Some("vinculado; conectando…".into()));
            sqlx::query("UPDATE wa_cuentas SET numero = ? WHERE organizacion_id = ? AND id = ?")
                .bind(p.id.user.to_string())
                .bind(org)
                .bind(cuenta_id)
                .execute(pool)
                .await
                .map(drop)
                .map_err(Error::from)
        }
        Event::Connected(_) => {
            tablilla.poner_vinculando(None);
            tablilla.poner_cliente(Some(cliente.clone()));
            tablilla.poner("conectado", None, None);
            let r = nombres_de_grupos(pool, org, cuenta_id, &cliente).await;
            // Versión 3.3: los nombres de los chats de personas y las fotos, en segundo plano.
            nombres::al_conectar(b, cuenta_id, &cliente);
            fotos::arrancar(b, cuenta_id, &cliente);
            r
        }
        // Versión 3.3 (n.º 389): la agenda del celular, en vivo o al repasarla. Se juntan y se anotan poco después
        // (al repasarla llegan miles seguidos y aquí no se puede esperar a la base).
        Event::ContactUpdate(u) => {
            nombres::anotar_agenda(
                b,
                cuenta_id,
                nombres::Agenda::Poner(nombres::de_agenda(&u.jid, &u.action)),
            );
            return;
        }
        Event::ContactRemoved(r) => {
            nombres::anotar_agenda(
                b,
                cuenta_id,
                nombres::Agenda::Quitar(r.jid.to_non_ad_string()),
            );
            return;
        }
        Event::PictureUpdate(p) => {
            fotos::cambio(b, cuenta_id, &p.jid, &cliente).await;
            return;
        }
        Event::Disconnected(_) => {
            // Sin conexión los archivos esperan (no gastan intentos) hasta que vuelva.
            tablilla.poner_cliente(None);
            if !tablilla.parado() {
                tablilla.poner("desconectado", None, Some("se reconecta solo".into()));
            }
            return;
        }
        Event::LoggedOut(_) => {
            warn!("WhatsApp: el celular desvinculó un número del motor");
            tablilla.poner_cliente(None);
            tablilla.poner(
                "desvinculado",
                None,
                Some(
                    "el celular lo desvinculó: toque «Volver a vincular»; lo guardado se queda"
                        .into(),
                ),
            );
            return;
        }
        // Paso 4.4b, punto 10: otro programa abrió esta misma sesión. La biblioteca ya no se reconecta: antes
        // quedaba «Conectado» sin recibir nada.
        Event::StreamReplaced(_) => {
            warn!("WhatsApp: otro programa abrió la sesión de un número; el motor quedó parado");
            tablilla.poner_cliente(None);
            tablilla.poner(
                "reemplazado",
                None,
                Some(
                    "otro programa abrió esta misma sesión (¿BuildDesk abierto en otra cuenta de Windows?): \
                     ciérrelo y toque «Volver a conectar»"
                        .into(),
                ),
            );
            return;
        }
        Event::PairingQrCodesExhausted(_) => {
            tablilla.poner_vinculando(None);
            tablilla.poner(
                "desvinculado",
                None,
                Some(
                    "se acabaron los códigos sin leer: toque «Volver a vincular» para otro".into(),
                ),
            );
            return;
        }
        Event::TemporaryBan(_) => {
            error!(
                "WhatsApp: el servidor suspendió un número por un tiempo; el motor no se conecta"
            );
            tablilla.poner(
                "desconectado",
                None,
                Some("WhatsApp suspendió la cuenta por un tiempo".into()),
            );
            return;
        }
        Event::ClientOutdated(_) => {
            error!(
                "WhatsApp: el motor quedó viejo; hay que actualizar la biblioteca whatsapp-rust"
            );
            tablilla.poner(
                "desconectado",
                None,
                Some("el motor quedó viejo: hay que actualizarlo".into()),
            );
            return;
        }
        // Lo demás ya lo guardó el guardián antes de confirmarlo.
        Event::Messages(lote) => {
            let recuperados: Vec<&InboundMessage> = lote
                .iter()
                .filter(|m| m.info.unavailable_request_id.is_some())
                .collect();
            if recuperados.is_empty() {
                return;
            }
            anotar_llegados(b, cuenta_id, &cliente, recuperados.into_iter()).await
        }
        _ => return,
    };
    match r {
        Ok(()) => b.panel.llego.notify_one(),
        Err(e) => error!("WhatsApp: el motor no pudo anotar lo que llegó: {e}"),
    }
}

/// Un mensaje listo para el buzón.
#[derive(Debug, Clone, PartialEq)]
struct Fila {
    chat: String,
    chat_nombre: Option<String>,
    es_grupo: bool,
    id: String,
    remitente: String,
    remitente_nombre: Option<String>,
    mio: bool,
    fecha: DateTime<Utc>,
    texto: String,
    citado: Option<String>,
    medio: Option<(Medio, Vec<u8>)>,
    /// Quién lo envió, como lo nombra WhatsApp (para «Pedir a quien lo envió» en grupos).
    remitente_jid: Option<String>,
}

/// Texto, medio (con el mensaje para bajarlo después) y mensaje citado. `None`: no es para guardar
/// (reacciones, avisos del sistema, llamadas…).
#[allow(clippy::type_complexity)]
pub(crate) fn contenido(
    msg: &wa::Message,
) -> Option<(String, Option<(Medio, Vec<u8>)>, Option<String>)> {
    let base = msg.get_base_message();
    let mut texto = base
        .text_content()
        .or_else(|| base.get_caption())
        .unwrap_or_default()
        .to_string();
    if texto.trim().is_empty() {
        texto = como_texto(base).unwrap_or_default();
    }
    let medio =
        |tipo: &str, nombre: Option<&String>, tamano: Option<u64>, huella: Option<&[u8]>| {
            (
                Medio {
                    tipo: tipo.into(),
                    nombre: nombre.cloned(),
                    tamano: tamano.and_then(|t| i64::try_from(t).ok()),
                    huella: huella.filter(|h| h.len() == 32).map(hex::encode),
                },
                solo_el_archivo(base),
            )
        };
    let m = if let Some(x) = base.image_message.as_option() {
        Some(medio(
            "image",
            None,
            x.file_length,
            x.file_sha256.as_deref(),
        ))
    } else if let Some(x) = base
        .video_message
        .as_option()
        .or(base.ptv_message.as_option())
    {
        Some(medio(
            "video",
            None,
            x.file_length,
            x.file_sha256.as_deref(),
        ))
    } else if let Some(x) = base.audio_message.as_option() {
        Some(medio(
            "audio",
            None,
            x.file_length,
            x.file_sha256.as_deref(),
        ))
    } else if let Some(x) = base.document_message.as_option() {
        Some(medio(
            "document",
            x.file_name.as_ref(),
            x.file_length,
            x.file_sha256.as_deref(),
        ))
    } else {
        base.sticker_message
            .as_option()
            .map(|x| medio("sticker", None, x.file_length, x.file_sha256.as_deref()))
    };
    if texto.trim().is_empty() && m.is_none() {
        return None;
    }
    let citado = base
        .extended_text_message
        .as_option()
        .and_then(|x| x.context_info.as_option())
        .and_then(|c| c.stanza_id.clone());
    Some((texto, m, citado))
}

/// Paso 4.4b, punto 12: ubicaciones, contactos, videonotas y encuestas, como texto en el chat (antes no se veían).
fn como_texto(base: &wa::Message) -> Option<String> {
    let mapa = |lat: Option<f64>, lon: Option<f64>| match (lat, lon) {
        (Some(a), Some(o)) => format!(" https://maps.google.com/?q={a},{o}"),
        _ => String::new(),
    };
    let juntar = |partes: &[Option<&String>]| {
        partes
            .iter()
            .flatten()
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let contacto = |c: &wa::message::ContactMessage| {
        let telefonos: Vec<&str> = c
            .vcard
            .as_deref()
            .unwrap_or_default()
            .lines()
            .filter(|l| l.to_ascii_uppercase().contains("TEL"))
            .filter_map(|l| l.rsplit(':').next())
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .collect();
        let nombre = c.display_name.as_deref().unwrap_or("(sin nombre)");
        if telefonos.is_empty() {
            nombre.to_string()
        } else {
            format!("{nombre} ({})", telefonos.join(", "))
        }
    };
    if let Some(x) = base.location_message.as_option() {
        let lugar = juntar(&[x.name.as_ref(), x.address.as_ref()]);
        let lugar = if lugar.is_empty() {
            String::new()
        } else {
            format!(" {lugar}")
        };
        return Some(format!(
            "📍 Ubicación:{lugar}{}",
            mapa(x.degrees_latitude, x.degrees_longitude)
        ));
    }
    if let Some(x) = base.live_location_message.as_option() {
        return Some(format!(
            "📍 Ubicación en tiempo real{}",
            mapa(x.degrees_latitude, x.degrees_longitude)
        ));
    }
    if let Some(x) = base.contact_message.as_option() {
        return Some(format!("👤 Contacto: {}", contacto(x)));
    }
    if let Some(x) = base.contacts_array_message.as_option() {
        let todos: Vec<String> = x.contacts.iter().map(contacto).collect();
        return Some(format!("👤 Contactos: {}", todos.join("; ")));
    }
    if base.ptv_message.is_set() {
        return Some("🎥 Videonota".into());
    }
    let encuesta = base
        .poll_creation_message
        .as_option()
        .or(base.poll_creation_message_v2.as_option())
        .or(base.poll_creation_message_v3.as_option())?;
    let mut t = format!(
        "📊 Encuesta: {}",
        encuesta.name.as_deref().unwrap_or_default()
    );
    for o in &encuesta.options {
        t.push_str(&format!(
            "\n• {}",
            o.option_name.as_deref().unwrap_or_default()
        ));
    }
    Some(t)
}

/// Paso 4.4b, punto 19: del mensaje se guarda solo lo que sirve para bajar el archivo, sin la foto en miniatura ni
/// el mensaje citado (antes cada mensaje llevaba su miniatura y la base crecía de más).
fn solo_el_archivo(base: &wa::Message) -> Vec<u8> {
    use whatsapp_rust::protobuf::MessageField;
    let mut m = wa::Message::default();
    macro_rules! copiar {
        ($($campo:ident $(: $miniatura:ident)?),*) => {$(
            if let Some(x) = base.$campo.as_option() {
                let mut x = x.clone();
                $(x.$miniatura = None;)?
                x.context_info = MessageField::default();
                m.$campo = MessageField::some(x);
            }
        )*};
    }
    copiar!(
        image_message: jpeg_thumbnail,
        video_message: jpeg_thumbnail,
        ptv_message: jpeg_thumbnail,
        audio_message,
        document_message: jpeg_thumbnail,
        sticker_message: png_thumbnail
    );
    m.encode_to_vec()
}

/// El chat como ya lo conoce el Tablero: el conector guardaba unos chats con el número y otros con el
/// identificador nuevo de WhatsApp («@lid»). Se usa la forma que ya existe, para no partir un chat en dos;
/// si es nuevo, el número cuando se sabe. El chat de una persona es el de ese número propio (paso 4.5a): si a la
/// misma persona le escribe otro número propio, es otro chat.
async fn jid_chat(
    pool: &SqlitePool,
    org: &str,
    cliente: &Client,
    propio: Option<&str>,
    jid: &Jid,
) -> String {
    let crudo = jid.to_non_ad_string();
    if !(jid.server.is_lid_family() || jid.server.is_pn_family()) {
        return crudo;
    }
    let alterno = match cliente.get_lid_pn_entry(jid).await {
        Ok(Some(e)) if jid.server.is_lid_family() => {
            Some(format!("{}@s.whatsapp.net", e.phone_number))
        }
        Ok(Some(e)) => Some(format!("{}@lid", e.lid)),
        _ => None,
    };
    let nueva = match (&alterno, jid.server.is_lid_family()) {
        (Some(a), true) => a.clone(),
        _ => crudo.clone(),
    };
    let formas: Vec<String> = std::iter::once(crudo).chain(alterno).collect();
    numeros::chat_de_persona(pool, org, propio, &formas, &nueva)
        .await
        .unwrap_or(nueva)
}

/// Quién escribió, sin @servidor: el número cuando se sabe.
async fn quien(cliente: &Client, jid: &Jid) -> String {
    formas(cliente, jid).await.0
}

/// Quién escribió (como [`quien`]) y su otra forma, si se sabe: el identificador nuevo («LID») si salió el número,
/// o el número si salió el LID. Un aviso de edición puede llegar con una forma y su mensaje haber quedado con la otra.
async fn formas(cliente: &Client, jid: &Jid) -> (String, Option<String>) {
    let crudo = jid.user.to_string();
    if !(jid.server.is_lid_family() || jid.server.is_pn_family()) {
        return (crudo, None);
    }
    match cliente.get_lid_pn_entry(jid).await {
        Ok(Some(e)) if jid.server.is_lid_family() => (e.phone_number.to_string(), Some(crudo)),
        Ok(Some(e)) => (crudo, Some(e.lid.to_string())),
        _ => (crudo, None),
    }
}

async fn de_vivo(
    pool: &SqlitePool,
    org: &str,
    cliente: &Client,
    propio: Option<&str>,
    info: &MessageInfo,
    msg: &wa::Message,
) -> Option<Result<Fila, Cambio>> {
    let s = &info.source;
    if s.chat.server.as_str() != "s.whatsapp.net"
        && s.chat.server.as_str() != "lid"
        && s.chat.server.as_str() != "g.us"
    {
        return None; // estados, canales y difusiones no se guardan
    }
    let fecha = DateTime::from_timestamp(info.timestamp.as_secs(), 0).unwrap_or_else(Utc::now);
    let Some((texto, medio, citado)) = contenido(msg) else {
        // Paso 4.6e: una edición, un borrado para todos o una reacción a otro mensaje.
        let a = ediciones::aviso(msg)?;
        let (autor, autor_alterno) = formas(cliente, &s.sender).await;
        return Some(Err(Cambio {
            chat: jid_chat(pool, org, cliente, propio, &s.chat).await,
            id: info.id.to_string(),
            mensaje: a.mensaje,
            tipo: a.tipo,
            texto: a.texto,
            autor,
            autor_alterno,
            mio: s.is_from_me,
            fecha,
        }));
    };
    Some(Ok(Fila {
        chat: jid_chat(pool, org, cliente, propio, &s.chat).await,
        chat_nombre: None,
        es_grupo: s.is_group,
        id: info.id.to_string(),
        remitente: quien(cliente, &s.sender).await,
        remitente_nombre: (!s.is_from_me && !info.push_name.is_empty())
            .then(|| info.push_name.to_string()),
        mio: s.is_from_me,
        fecha,
        texto,
        citado,
        medio,
        remitente_jid: Some(s.sender.to_non_ad_string()),
    }))
}

async fn del_historial(
    pool: &SqlitePool,
    org: &str,
    cliente: &Client,
    propio: Option<&str>,
    h: &wa::HistorySync,
) -> (Vec<Fila>, Vec<Cambio>) {
    let (mut filas, mut cambios) = (Vec::new(), Vec::new());
    let fecha_de = |segundos: Option<u64>| {
        segundos
            .and_then(|t| DateTime::from_timestamp(i64::try_from(t).ok()?, 0))
            .unwrap_or_else(Utc::now)
    };
    for conv in &h.conversations {
        let Ok(jid) = conv.id.parse::<Jid>() else {
            continue;
        };
        let es_grupo = jid.server.as_str() == "g.us";
        if !es_grupo && !jid.server.is_lid_family() && !jid.server.is_pn_family() {
            continue;
        }
        let chat = jid_chat(pool, org, cliente, propio, &jid).await;
        for hm in &conv.messages {
            let Some(w) = hm.message.as_option() else {
                continue;
            };
            let Some(clave) = w.key.as_option() else {
                continue;
            };
            let id = clave.id.clone().unwrap_or_default();
            if id.is_empty() {
                continue;
            }
            let mio = clave.from_me.unwrap_or(false);
            let fecha = fecha_de(w.message_timestamp);
            // Paso 4.6e: las reacciones que tiene el mensaje (quién y cuál).
            for r in &w.reactions {
                let Some(k) = r.key.as_option() else { continue };
                let de = if es_grupo {
                    k.participant.as_deref()
                } else {
                    k.remote_jid.as_deref()
                };
                let (autor, autor_alterno) = match de.and_then(|d| d.parse::<Jid>().ok()) {
                    Some(j) => formas(cliente, &j).await,
                    None => (String::new(), None),
                };
                cambios.push(Cambio {
                    chat: chat.clone(),
                    id: k
                        .id
                        .clone()
                        .filter(|i| !i.is_empty())
                        .unwrap_or_else(|| format!("{id}:reaccion:{autor}")),
                    mensaje: id.clone(),
                    tipo: ediciones::Tipo::Reaccion,
                    texto: r.text.clone().unwrap_or_default(),
                    autor,
                    autor_alterno,
                    mio: k.from_me.unwrap_or(false),
                    fecha: r
                        .sender_timestamp_ms
                        .and_then(DateTime::from_timestamp_millis)
                        .unwrap_or(fecha),
                });
            }
            let de = if es_grupo {
                w.participant.as_deref().or(clave.participant.as_deref())
            } else {
                clave.remote_jid.as_deref()
            };
            let de = de.and_then(|d| d.parse::<Jid>().ok());
            let (remitente, alterno) = match &de {
                Some(j) => formas(cliente, j).await,
                None => (String::new(), None),
            };
            // Borrado para todos: el celular lo manda como un aviso en el lugar del mensaje, con su mismo id. Si lo
            // borró un administrador del grupo, el aviso dice quién cuando lo trae (si no, queda «un administrador»).
            use wa::web_message_info::StubType;
            if matches!(
                w.message_stub_type,
                Some(StubType::REVOKE | StubType::ADMIN_REVOKE)
            ) {
                let admin = w.message_stub_type == Some(StubType::ADMIN_REVOKE);
                let (autor, autor_alterno) = match w
                    .message_stub_parameters
                    .first()
                    .and_then(|d| d.parse::<Jid>().ok())
                {
                    Some(j) if admin => formas(cliente, &j).await,
                    _ if admin => (String::new(), None),
                    _ => (remitente, alterno),
                };
                cambios.push(Cambio {
                    chat: chat.clone(),
                    id: format!("{id}:borrado"),
                    mensaje: id,
                    tipo: ediciones::Tipo::Eliminado,
                    texto: String::new(),
                    autor,
                    autor_alterno,
                    mio: mio && !admin,
                    fecha: w
                        .revoke_message_timestamp
                        .map_or(fecha, |t| fecha_de(Some(t))),
                });
                continue;
            }
            let Some(msg) = w.message.as_option() else {
                continue;
            };
            let Some((texto, medio, citado)) = contenido(msg) else {
                if let Some(a) = ediciones::aviso(msg) {
                    cambios.push(Cambio {
                        chat: chat.clone(),
                        id,
                        mensaje: a.mensaje,
                        tipo: a.tipo,
                        texto: a.texto,
                        autor: remitente,
                        autor_alterno: alterno,
                        mio,
                        fecha,
                    });
                }
                continue;
            };
            filas.push(Fila {
                chat: chat.clone(),
                chat_nombre: conv.name.clone().filter(|n| !n.is_empty()),
                es_grupo,
                id,
                remitente,
                remitente_nombre: w.push_name.clone().filter(|n| !mio && !n.is_empty()),
                mio,
                fecha,
                texto,
                citado,
                medio,
                remitente_jid: de.map(|j| j.to_non_ad_string()),
            });
        }
    }
    (filas, cambios)
}

/// Los nombres de todos los grupos (una consulta al conectar; los mensajes en vivo no traen el nombre). Cada grupo
/// queda anotado con este número propio (paso 4.5a: al escribir en un grupo con varios, se escoge cuál).
async fn nombres_de_grupos(
    pool: &SqlitePool,
    org: &str,
    cuenta_id: &str,
    cliente: &Client,
) -> Result<(), Error> {
    let grupos = match cliente.groups().list_participating().await {
        Ok(g) => g,
        Err(e) => {
            warn!("WhatsApp: no se pudieron leer los nombres de los grupos: {e}");
            return Ok(());
        }
    };
    let propio = numero_propio(pool, org, cuenta_id).await;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    for g in grupos {
        let jid = g.id.to_non_ad_string();
        sqlx::query(
            "INSERT INTO wa_motor_chats (organizacion_id, jid, nombre, es_grupo) VALUES (?, ?, ?, 1)
             ON CONFLICT DO UPDATE SET nombre = COALESCE(excluded.nombre, wa_motor_chats.nombre)",
        )
        .bind(org)
        .bind(&jid)
        .bind(g.subject)
        .execute(&mut *tx)
        .await?;
        if let Some(p) = &propio {
            numeros::anotar(&mut *tx, org, &jid, p).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Anota en el buzón; lo que ya estaba no se repite. Lo propio queda con el número de quien lo recibió (el
/// historial trae como autor de lo propio al otro, o a nadie en los grupos); en un grupo, lo que escribió otro de
/// los números propios también es propio y lleva ese número. Lo que llega más viejo que lo ya leído de un chat (el
/// celular manda el historial de lo nuevo a lo viejo) le corre atrás la marca de leído, para que la próxima
/// revisión lo pase. Cada chat queda anotado con el número propio que lo recibió (paso 4.5a).
async fn guardar(
    pool: &SqlitePool,
    org: &str,
    cuenta_id: &str,
    filas: &[Fila],
) -> Result<(), Error> {
    if filas.is_empty() {
        return Ok(());
    }
    let ahora = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let propio = numero_propio(pool, org, cuenta_id).await;
    let propios = ediciones::numeros_propios(pool, org).await?;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    for f in filas {
        let (remitente, mio) =
            ediciones::autor_y_mio(propio.as_deref(), &propios, f.mio, f.es_grupo, &f.remitente);
        let fecha = f.fecha.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        sqlx::query(
            "INSERT INTO wa_motor_chats (organizacion_id, jid, nombre, es_grupo, ultimo) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT DO UPDATE SET
                 nombre = COALESCE(excluded.nombre, wa_motor_chats.nombre),
                 ultimo = MAX(COALESCE(wa_motor_chats.ultimo, ''), excluded.ultimo)",
        )
        .bind(org)
        .bind(&f.chat)
        // El nombre del chat de una persona lo pone `contactos` (la agenda va primero).
        .bind(f.chat_nombre.as_ref().filter(|_| f.es_grupo))
        .bind(f.es_grupo)
        .bind(&fecha)
        .execute(&mut *tx)
        .await?;
        if let Some(p) = &propio {
            numeros::anotar(&mut *tx, org, &f.chat, p).await?;
        }
        let (m, proto) = match &f.medio {
            Some((m, p)) => (Some(m), Some(p)),
            None => (None, None),
        };
        let nuevo = sqlx::query(
            "INSERT OR IGNORE INTO wa_motor_mensajes (organizacion_id, chat_jid, id, remitente, remitente_nombre,
                 mio, fecha, texto, citado, medio_tipo, medio_nombre, medio_tamano, medio_huella, medio_proto, recibido,
                 cuenta_id, remitente_jid)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(org)
        .bind(&f.chat)
        .bind(&f.id)
        .bind(remitente)
        .bind(&f.remitente_nombre)
        .bind(mio)
        .bind(&fecha)
        .bind(&f.texto)
        .bind(&f.citado)
        .bind(m.map(|m| &m.tipo))
        .bind(m.and_then(|m| m.nombre.as_ref()))
        .bind(m.and_then(|m| m.tamano))
        .bind(m.and_then(|m| m.huella.as_ref()))
        .bind(proto)
        .bind(&ahora)
        .bind(cuenta_id)
        .bind(&f.remitente_jid)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        // Un segundo antes, también si llega con la misma fecha que lo leído: un chat que no es de trabajo solo
        // se vuelve a leer si su último mensaje es más nuevo que lo leído.
        if nuevo > 0 {
            let antes = (f.fecha - chrono::TimeDelta::seconds(1))
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
            sqlx::query(
                "UPDATE wa_chats SET leido_hasta = ?1
                 WHERE organizacion_id = ?2 AND canal_id = ?3 AND leido_hasta >= ?4",
            )
            .bind(&antes)
            .bind(org)
            .bind(&f.chat)
            .bind(&fecha)
            .execute(&mut *tx)
            .await?;
        }
    }
    // Versión 3.3 (n.º 389): el nombre que se puso quien escribió, y el nombre de los chats de personas.
    let mut gente = Vec::new();
    let mut personas = BTreeSet::new();
    for f in filas {
        if !f.es_grupo && contactos::es_persona(numeros::jid_de(&f.chat)) {
            personas.insert(f.chat.clone());
        }
        // Versión 0.3.6 (n.º 421): también sin el nombre que se puso, el par LID ↔ número que sabía la sesión al
        // recibirlo, para los mensajes que quedaron con el LID.
        let jid = f.remitente_jid.as_deref().and_then(nombres::jid_limpio);
        if let (false, Some(jid)) = (f.mio, jid) {
            let numero = !f.remitente.is_empty() && !jid.starts_with(&format!("{}@", f.remitente));
            let pushname = contactos::limpio(f.remitente_nombre.as_deref());
            if numero || pushname.is_some() {
                gente.push(Contacto {
                    alterno: numero.then(|| format!("{}@s.whatsapp.net", f.remitente)),
                    pushname,
                    jid,
                    ..Default::default()
                });
            }
        }
    }
    contactos::anotar(&mut tx, org, propio.as_deref().unwrap_or_default(), &gente).await?;
    contactos::poner_nombres(&mut tx, org, &personas.into_iter().collect::<Vec<_>>()).await?;
    tx.commit().await?;
    Ok(())
}

type FilaBuzon = (
    String,
    String,
    Option<String>,
    bool,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<String>,
);

impl Canal for Buzon {
    async fn chats(&mut self) -> Resultado<Vec<Chat>> {
        let filas: Vec<(String, Option<String>, bool, Option<String>)> = sqlx::query_as(
            "SELECT jid, nombre, es_grupo, ultimo FROM wa_motor_chats WHERE organizacion_id = ? ORDER BY jid",
        )
        .bind(&self.org)
        .fetch_all(&self.pool)
        .await?;
        Ok(filas
            .into_iter()
            .map(|(id, nombre, es_grupo, ultimo)| Chat {
                id,
                nombre,
                es_grupo,
                ultimo: ultimo
                    .and_then(|u| DateTime::parse_from_rfc3339(&u).ok())
                    .map(|d| d.to_utc()),
            })
            .collect())
    }

    async fn mensajes(&mut self, chat: &str, desde: DateTime<Utc>) -> Resultado<Vec<Mensaje>> {
        let filas: Vec<FilaBuzon> = sqlx::query_as(
            "SELECT id, remitente, remitente_nombre, mio, fecha, texto, citado, medio_tipo, medio_nombre,
                    medio_tamano, medio_huella
             FROM wa_motor_mensajes WHERE organizacion_id = ? AND chat_jid = ? AND fecha >= ?
             ORDER BY fecha, id",
        )
        .bind(&self.org)
        .bind(chat)
        .bind(desde.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .fetch_all(&self.pool)
        .await?;
        Ok(filas
            .into_iter()
            .map(
                |(
                    id,
                    remitente,
                    remitente_nombre,
                    mio,
                    fecha,
                    texto,
                    citado,
                    tipo,
                    nombre,
                    tamano,
                    huella,
                )| {
                    Mensaje {
                        id,
                        remitente,
                        remitente_nombre,
                        mio,
                        fecha: DateTime::parse_from_rfc3339(&fecha)
                            .map(|d| d.to_utc())
                            .unwrap_or_default(),
                        texto,
                        medio: tipo.map(|tipo| Medio {
                            tipo,
                            nombre,
                            tamano,
                            huella,
                        }),
                        citado,
                    }
                },
            )
            .collect())
    }

    async fn medio(&mut self, chat: &str, mensaje: &str) -> Resultado<Vec<u8>> {
        let proto: Option<Vec<u8>> = sqlx::query_scalar(
            "SELECT medio_proto FROM wa_motor_mensajes WHERE organizacion_id = ? AND chat_jid = ? AND id = ?",
        )
        .bind(&self.org)
        .bind(chat)
        .bind(mensaje)
        .fetch_optional(&self.pool)
        .await?
        .flatten();
        let proto = proto.ok_or_else(|| {
            Error::Canal("el motor no tiene ese archivo (llegó antes, por el conector)".into())
        })?;
        let cliente = self.panel.cualquiera().ok_or_else(|| {
            Error::Despues("el motor no está conectado; se baja cuando vuelva".into())
        })?;
        let msg = wa::Message::decode_from_slice(&proto)
            .map_err(|e| Error::Canal(format!("el archivo quedó mal anotado: {e}")))?;
        let base = msg.get_base_message();
        let d: &dyn Downloadable = if let Some(x) = base.image_message.as_option() {
            x
        } else if let Some(x) = base.video_message.as_option() {
            x
        } else if let Some(x) = base.ptv_message.as_option() {
            x
        } else if let Some(x) = base.audio_message.as_option() {
            x
        } else if let Some(x) = base.document_message.as_option() {
            x
        } else if let Some(x) = base.sticker_message.as_option() {
            x
        } else {
            return Err(Error::Canal("ese mensaje no tiene archivo".into()));
        };
        match cliente.download(d, Default::default()).await {
            Ok(bytes) => Ok(bytes),
            // Paso 4.4b, punto 11: al despertar el PC la conexión vieja está muerta y todo falla; eso no es culpa
            // del archivo: espera a que vuelva la conexión, sin gastar un intento.
            Err(e) if !cliente.is_logged_in() || self.panel.cualquiera().is_none() => Err(
                Error::Despues(format!("se cortó la conexión; se baja cuando vuelva: {e}")),
            ),
            // Versión 0.3.6 (n.º 422): el servidor de WhatsApp rechaza el archivo mismo (401, 403, 404 o 410, ya
            // después de renovar la ruta): lo borró. Pedirlo otra vez cada rato no sirve.
            Err(e @ whatsapp_rust::download::ClientDownloadError::ReferenceRejected(_)) => Err(
                Error::Vencido(format!("el archivo ya no está en WhatsApp: {e}")),
            ),
            Err(e) => Err(Error::Canal(format!("no se pudo bajar el archivo: {e}"))),
        }
    }
}

/// Paso 4.5b: «Vincular con el número de teléfono», solo cuando el usuario lo toca. Mientras el número muestra su
/// QR, WhatsApp da un código de 8 letras que se escribe en el celular (Dispositivos vinculados → Vincular con el
/// número de teléfono). `telefono`: el del celular que se vincula, con el indicativo del país.
pub async fn pedir_codigo(panel: &Panel, cuenta_id: &str, telefono: &str) -> Resultado<String> {
    let digitos: String = telefono.chars().filter(char::is_ascii_digit).collect();
    let raro = telefono
        .chars()
        .any(|c| !(c.is_ascii_digit() || " +-()".contains(c)));
    if raro || !(10..=15).contains(&digitos.len()) {
        return Err(Error::Datos(
            "escriba el número del celular con el indicativo del país (57 en Colombia), por ejemplo 57 300 123 4567"
                .into(),
        ));
    }
    let cliente = panel
        .tablilla(cuenta_id)
        .vinculando
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or_else(|| {
            Error::Canal(
                "espere a que este número muestre su código QR y vuelva a intentarlo".into(),
            )
        })?;
    let codigo = cliente
        .pair_with_code(PairCodeOptions {
            phone_number: digitos,
            ..Default::default()
        })
        .await
        .map_err(|e| Error::Canal(format!("WhatsApp no dio el código: {e}")))?;
    info!("WhatsApp: se pidió un código para vincular un número");
    Ok(codigo)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use whatsapp_rust::protobuf::MessageField;

    fn texto(t: &str) -> wa::Message {
        let mut m = wa::Message::default();
        m.conversation = Some(t.into());
        m
    }

    #[test]
    fn saca_texto_foto_con_leyenda_documento_y_descarta_lo_demas() {
        assert_eq!(contenido(&texto("Buenos días")).unwrap().0, "Buenos días");
        assert!(contenido(&texto("  ")).is_none(), "vacío");
        assert!(
            contenido(&wa::Message::default()).is_none(),
            "reacciones y avisos"
        );

        let mut foto = wa::message::ImageMessage::default();
        foto.caption = Some("Avance del tramo 2".into());
        foto.file_length = Some(1234);
        foto.file_sha256 = Some(vec![7; 32]);
        let mut m = wa::Message::default();
        m.image_message = MessageField::some(foto);
        // Dentro de un mensaje temporal (chats con mensajes que desaparecen).
        let mut efimero = wa::message::FutureProofMessage::default();
        efimero.message = MessageField::some(m);
        let mut envuelto = wa::Message::default();
        envuelto.ephemeral_message = MessageField::some(efimero);
        let (t, medio, _) = contenido(&envuelto).unwrap();
        let (medio, proto) = medio.unwrap();
        assert_eq!(t, "Avance del tramo 2");
        assert_eq!(
            medio,
            Medio {
                tipo: "image".into(),
                nombre: None,
                tamano: Some(1234),
                huella: Some("07".repeat(32)),
            }
        );
        let otra_vez = wa::Message::decode_from_slice(&proto).unwrap();
        assert!(
            otra_vez.image_message.is_set(),
            "se guarda el mensaje de adentro, el que se baja"
        );

        let mut doc = wa::message::DocumentMessage::default();
        doc.file_name = Some("Acta 12.pdf".into());
        let mut m = wa::Message::default();
        m.document_message = MessageField::some(doc);
        let (t, medio, _) = contenido(&m).unwrap();
        assert_eq!(t, "");
        assert_eq!(medio.unwrap().0.nombre.as_deref(), Some("Acta 12.pdf"));
    }

    #[tokio::test]
    async fn lo_anotado_se_lee_como_cualquier_canal_sin_repetir() {
        let tmp = ::pruebas::carpeta();
        let pool = nucleo::base::abrir(&tmp.path().join("tablero.db"))
            .await
            .unwrap();
        let org = "00000000-0000-4000-8000-000000000001".to_string();
        sqlx::query("INSERT INTO organizaciones VALUES (?, 'x', '2026-01-01')")
            .bind(&org)
            .execute(&pool)
            .await
            .unwrap();
        let fila = |id: &str, minuto: u32, medio| Fila {
            chat: "120363000000000001@g.us".into(),
            chat_nombre: Some("Obra de prueba".into()),
            es_grupo: true,
            id: id.into(),
            remitente: "573000000041".into(),
            remitente_nombre: Some("Residente".into()),
            mio: false,
            fecha: DateTime::parse_from_rfc3339(&format!("2026-12-01T10:{minuto:02}:00Z"))
                .unwrap()
                .to_utc(),
            texto: format!("mensaje {id}"),
            citado: None,
            medio,
            remitente_jid: None,
        };
        let foto = Medio {
            tipo: "image".into(),
            nombre: None,
            tamano: Some(10),
            huella: None,
        };
        let filas = [
            fila("A", 1, None),
            fila("B", 2, Some((foto.clone(), vec![1, 2]))),
        ];
        guardar(&pool, &org, "n1", &filas).await.unwrap();
        guardar(&pool, &org, "n2", &filas).await.unwrap();

        let mut m = Buzon::nuevo(pool.clone(), org.clone(), Arc::default());
        let chats = m.chats().await.unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].nombre.as_deref(), Some("Obra de prueba"));
        assert_eq!(
            chats[0].ultimo.unwrap().to_rfc3339(),
            "2026-12-01T10:02:00+00:00"
        );
        let desde = DateTime::parse_from_rfc3339("2026-12-01T10:02:00Z")
            .unwrap()
            .to_utc();
        let lista = m.mensajes(&chats[0].id, desde).await.unwrap();
        assert_eq!(lista.len(), 1, "solo desde la fecha pedida, sin repetir");
        assert_eq!(lista[0].medio.as_ref(), Some(&foto));
        // Sin conexión no se puede bajar: se reintenta luego, nada queda como fallido.
        assert!(matches!(
            m.medio(&chats[0].id, "B").await,
            Err(Error::Despues(_))
        ));
        assert_eq!(m.panel.tablilla("n1").situacion().fase, "apagado");
    }

    #[tokio::test]
    async fn los_pedidos_a_mano_saben_desde_donde_y_sin_motor_no_salen() {
        let tmp = ::pruebas::carpeta();
        let pool = nucleo::base::abrir(&tmp.path().join("tablero.db"))
            .await
            .unwrap();
        let org = "00000000-0000-4000-8000-000000000001".to_string();
        sqlx::query("INSERT INTO organizaciones VALUES (?, 'x', '2026-01-01')")
            .bind(&org)
            .execute(&pool)
            .await
            .unwrap();
        let chat = "120363000000000001@g.us";
        // Del conector (en el Tablero) y del motor (en el buzón): lo más viejo puede estar en cualquiera.
        for q in [
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
             VALUES ('w1', ?1, ?2, 'Obra', 1, 'trabajo', '2026-01-01')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m1', ?1, 'w1', 'DEL-CONECTOR', '573000000041', 1, '2026-11-02T08:00:00Z', 'hola', 'texto',
                 '2026-11-02')",
        ] {
            sqlx::query(q).bind(&org).bind(chat).execute(&pool).await.unwrap();
        }
        assert_eq!(
            mas_viejo(&pool, &org, chat).await.unwrap(),
            Some(("DEL-CONECTOR".into(), true, "2026-11-02T08:00:00Z".into()))
        );
        let mut foto = wa::message::ImageMessage::default();
        foto.media_key = Some(vec![9; 32]);
        foto.direct_path = Some("/viejo".into());
        let mut m = wa::Message::default();
        m.image_message = MessageField::some(foto);
        let fila = Fila {
            chat: chat.into(),
            chat_nombre: None,
            es_grupo: true,
            id: "DEL-MOTOR".into(),
            remitente: "573000000042".into(),
            remitente_nombre: None,
            mio: false,
            fecha: DateTime::parse_from_rfc3339("2026-10-01T08:00:00Z")
                .unwrap()
                .to_utc(),
            texto: String::new(),
            citado: None,
            medio: Some((
                Medio {
                    tipo: "image".into(),
                    nombre: None,
                    tamano: None,
                    huella: None,
                },
                m.encode_to_vec(),
            )),
            remitente_jid: None,
        };
        guardar(&pool, &org, "n1", &[fila]).await.unwrap();
        assert_eq!(
            mas_viejo(&pool, &org, chat).await.unwrap().unwrap().0,
            "DEL-MOTOR"
        );
        assert!(mas_viejo(&pool, &org, "otro@g.us").await.unwrap().is_none());

        // El archivo guardado trae su llave y su camino (lo que se cambia al pedirlo de nuevo).
        let (camino, llave) = camino_y_llave(&mut m).unwrap();
        assert_eq!(
            (camino.as_deref(), llave),
            (Some("/viejo"), Some(vec![9; 32]))
        );

        // Sin motor conectado nada sale; y un archivo del conector no se puede pedir de nuevo.
        let panel = Panel::default();
        let sin = pedir_historial(&pool, &org, &panel, chat)
            .await
            .unwrap_err();
        assert!(sin.to_string().contains("no está conectado"), "{sin}");
        let sin = pedir_de_nuevo(&pool, &org, &panel, chat, "DEL-MOTOR")
            .await
            .unwrap_err();
        assert!(sin.to_string().contains("no está conectado"), "{sin}");
        let conector = pedir_de_nuevo(&pool, &org, &panel, chat, "DEL-CONECTOR")
            .await
            .unwrap_err();
        assert!(conector.to_string().contains("conector"), "{conector}");
    }

    #[tokio::test]
    async fn el_historial_viejo_que_llega_despues_tambien_se_pasa_y_lo_propio_lleva_el_numero_propio()
     {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let pool = nucleo::base::abrir(&tmp.path().join("tablero.db"))
            .await
            .unwrap();
        let org = "00000000-0000-4000-8000-000000000001".to_string();
        sqlx::query("INSERT INTO organizaciones VALUES (?, 'x', '2026-01-01')")
            .bind(&org)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
             VALUES ('n1', ?, 'Mío', '573000000089', '2026-01-01')",
        )
        .bind(&org)
        .execute(&pool)
        .await
        .unwrap();
        let chat = "573000000041@s.whatsapp.net";
        let fila = |id: &str, dia: u32, mio: bool| Fila {
            chat: chat.into(),
            chat_nombre: None,
            es_grupo: false,
            id: id.into(),
            // Así trae el historial lo propio en un chat de dos: con el número del otro.
            remitente: "573000000041".into(),
            remitente_nombre: None,
            mio,
            fecha: DateTime::parse_from_rfc3339(&format!("2026-12-{dia:02}T10:00:00Z"))
                .unwrap()
                .to_utc(),
            texto: format!("mensaje {id}"),
            citado: None,
            medio: None,
            remitente_jid: None,
        };
        let destino = crate::sincronizar::Destino {
            pool: &pool,
            datos: &carpeta,
            org: &org,
        };
        let mut buzon = Buzon::nuevo(pool.clone(), org.clone(), Arc::default());

        // Primero lo nuevo (en vivo o la primera tanda), y se pasa.
        guardar(&pool, &org, "n1", &[fila("nuevo", 14, false)])
            .await
            .unwrap();
        crate::sincronizar::revisar(&destino, &mut buzon)
            .await
            .unwrap();
        // Después la tanda vieja: semanas antes de lo ya leído.
        guardar(
            &pool,
            &org,
            "n1",
            &[fila("viejo", 1, false), fila("mio", 2, true)],
        )
        .await
        .unwrap();
        crate::sincronizar::revisar(&destino, &mut buzon)
            .await
            .unwrap();

        let mensajes: Vec<(String, String, bool)> =
            sqlx::query_as("SELECT canal_id, remitente, mio FROM wa_mensajes ORDER BY fecha")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            mensajes,
            [
                ("viejo".into(), "573000000041".into(), false),
                ("mio".into(), "573000000089".into(), true),
                ("nuevo".into(), "573000000041".into(), false),
            ]
        );
        let leido: String = sqlx::query_scalar("SELECT leido_hasta FROM wa_chats")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(leido, "2026-12-14T10:00:00Z", "vuelve a lo último");
    }

    #[test]
    fn ediciones_borrados_y_reacciones_no_se_guardan_como_mensajes_nuevos() {
        let mut reaccion = wa::message::ReactionMessage::default();
        reaccion.text = Some("👍".into());
        let mut m = wa::Message::default();
        m.reaction_message = MessageField::some(reaccion);
        assert!(contenido(&m).is_none(), "reacción");

        // Editar o borrar para todos llega como un aviso del protocolo (a veces dentro de «editado»).
        let mut aviso = wa::message::ProtocolMessage::default();
        aviso.edited_message = MessageField::some(texto("texto corregido"));
        let mut m = wa::Message::default();
        m.protocol_message = MessageField::some(aviso);
        assert!(contenido(&m).is_none(), "edición");
        let mut envuelto = wa::message::FutureProofMessage::default();
        envuelto.message = MessageField::some(m);
        let mut editado = wa::Message::default();
        editado.edited_message = MessageField::some(envuelto);
        assert!(contenido(&editado).is_none(), "edición envuelta");
        let mut m = wa::Message::default();
        m.protocol_message = MessageField::some(wa::message::ProtocolMessage::default());
        assert!(contenido(&m).is_none(), "borrado para todos");

        // El texto raro pasa tal cual.
        for t in [
            "antes\0después",
            "👷🏽\u{200D}♀\u{FE0F}",
            "مرحبا",
            &"x".repeat(70_000),
        ] {
            assert_eq!(contenido(&texto(t)).unwrap().0, t);
        }
    }

    async fn banco_motor() -> (::pruebas::Temporal, Carpeta, SqlitePool, String) {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let pool = nucleo::base::abrir(&tmp.path().join("tablero.db"))
            .await
            .unwrap();
        let org = "00000000-0000-4000-8000-000000000001".to_string();
        sqlx::query("INSERT INTO organizaciones VALUES (?, 'x', '2026-01-01')")
            .bind(&org)
            .execute(&pool)
            .await
            .unwrap();
        (tmp, carpeta, pool, org)
    }

    fn de(chat: &str, id: &str, fecha: &str) -> Fila {
        Fila {
            chat: chat.into(),
            chat_nombre: None,
            es_grupo: chat.ends_with("@g.us"),
            id: id.into(),
            remitente: "573000000041".into(),
            remitente_nombre: None,
            mio: false,
            fecha: DateTime::parse_from_rfc3339(fecha).unwrap().to_utc(),
            texto: format!("mensaje {id}"),
            citado: None,
            medio: None,
            remitente_jid: None,
        }
    }

    async fn ids(pool: &SqlitePool) -> Vec<String> {
        sqlx::query_scalar("SELECT canal_id FROM wa_mensajes ORDER BY fecha, canal_id")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    /// El buzón, y a media revisión el celular manda una tanda de historial viejo (como pasa al vincular: el
    /// historial llega en varias tandas mientras el servicio ya está pasando lo primero).
    struct ConIntruso {
        buzon: Buzon,
        intruso: Option<Fila>,
    }

    impl Canal for ConIntruso {
        async fn chats(&mut self) -> Resultado<Vec<Chat>> {
            self.buzon.chats().await
        }

        async fn mensajes(&mut self, chat: &str, desde: DateTime<Utc>) -> Resultado<Vec<Mensaje>> {
            let lista = self.buzon.mensajes(chat, desde).await?;
            if let Some(f) = self.intruso.take() {
                guardar(&self.buzon.pool, &self.buzon.org, "n1", &[f]).await?;
            }
            Ok(lista)
        }

        async fn medio(&mut self, chat: &str, mensaje: &str) -> Resultado<Vec<u8>> {
            self.buzon.medio(chat, mensaje).await
        }
    }

    #[tokio::test]
    async fn el_historial_que_llega_en_plena_revision_no_se_pierde() {
        let (_tmp, carpeta, pool, org) = banco_motor().await;
        let chat = "573000000041@s.whatsapp.net";
        let destino = crate::sincronizar::Destino {
            pool: &pool,
            datos: &carpeta,
            org: &org,
        };
        let buzon = Buzon::nuevo(pool.clone(), org.clone(), Arc::default());
        guardar(&pool, &org, "n1", &[de(chat, "A", "2026-12-14T10:00:00Z")])
            .await
            .unwrap();
        crate::sincronizar::revisar(&destino, &mut buzon.clone())
            .await
            .unwrap();
        guardar(&pool, &org, "n1", &[de(chat, "B", "2026-12-15T10:00:00Z")])
            .await
            .unwrap();
        let mut c = ConIntruso {
            buzon: buzon.clone(),
            intruso: Some(de(chat, "VIEJO", "2026-11-01T10:00:00Z")),
        };
        crate::sincronizar::revisar(&destino, &mut c).await.unwrap();
        for _ in 0..2 {
            crate::sincronizar::revisar(&destino, &mut buzon.clone())
                .await
                .unwrap();
        }
        assert_eq!(ids(&pool).await, ["VIEJO", "A", "B"]);
        pool.close().await;
    }

    #[tokio::test]
    async fn lo_que_llega_con_la_misma_fecha_que_lo_leido_tambien_se_pasa() {
        let (_tmp, carpeta, pool, org) = banco_motor().await;
        let chat = "573000000041@s.whatsapp.net";
        let destino = crate::sincronizar::Destino {
            pool: &pool,
            datos: &carpeta,
            org: &org,
        };
        let mut buzon = Buzon::nuevo(pool.clone(), org.clone(), Arc::default());
        guardar(&pool, &org, "n1", &[de(chat, "A", "2026-12-14T10:00:00Z")])
            .await
            .unwrap();
        crate::sincronizar::revisar(&destino, &mut buzon)
            .await
            .unwrap();
        // Llega otro (en vivo con la hora del celular, o del historial) en el mismo segundo que lo ya leído.
        guardar(&pool, &org, "n1", &[de(chat, "B", "2026-12-14T10:00:00Z")])
            .await
            .unwrap();
        crate::sincronizar::revisar(&destino, &mut buzon)
            .await
            .unwrap();
        assert_eq!(ids(&pool).await, ["A", "B"]);
        let leido: String = sqlx::query_scalar("SELECT leido_hasta FROM wa_chats")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(leido, "2026-12-14T10:00:00Z");
        pool.close().await;
    }

    #[tokio::test]
    async fn dos_numeros_en_el_mismo_grupo_y_la_misma_tanda_repetida_quedan_una_vez() {
        let (_tmp, carpeta, pool, org) = banco_motor().await;
        let grupo = "120363000000000001@g.us";
        let destino = crate::sincronizar::Destino {
            pool: &pool,
            datos: &carpeta,
            org: &org,
        };
        let mut buzon = Buzon::nuevo(pool.clone(), org.clone(), Arc::default());
        let tanda = [
            de(grupo, "A", "2026-12-14T10:00:00Z"),
            de(grupo, "A", "2026-12-14T10:00:00Z"),
            de(grupo, "B", "2026-12-14T10:00:00Z"),
        ];
        guardar(&pool, &org, "n1", &tanda).await.unwrap();
        crate::sincronizar::revisar(&destino, &mut buzon)
            .await
            .unwrap();
        // El otro número recibe lo mismo (en vivo y luego en su historial).
        guardar(&pool, &org, "n2", &tanda).await.unwrap();
        guardar(&pool, &org, "n2", &tanda).await.unwrap();
        crate::sincronizar::revisar(&destino, &mut buzon)
            .await
            .unwrap();
        assert_eq!(ids(&pool).await, ["A", "B"]);
        let cuentas: Vec<String> =
            sqlx::query_scalar("SELECT DISTINCT cuenta_id FROM wa_motor_mensajes")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(cuentas, ["n1"], "queda el número que lo recibió primero");
        pool.close().await;
    }

    #[test]
    fn ubicaciones_contactos_videonotas_y_encuestas_se_ven_como_texto() {
        let mut lugar = wa::message::LocationMessage::default();
        lugar.name = Some("Frente 3".into());
        lugar.degrees_latitude = Some(4.6);
        lugar.degrees_longitude = Some(-74.1);
        let mut m = wa::Message::default();
        m.location_message = MessageField::some(lugar);
        assert_eq!(
            contenido(&m).unwrap().0,
            "📍 Ubicación: Frente 3 https://maps.google.com/?q=4.6,-74.1"
        );

        let mut tarjeta = wa::message::ContactMessage::default();
        tarjeta.display_name = Some("Residente".into());
        tarjeta.vcard = Some(
            "BEGIN:VCARD\nFN:Residente\nTEL;type=CELL;waid=573000000001:+57 300 0000001\nEND:VCARD"
                .into(),
        );
        let mut m = wa::Message::default();
        m.contact_message = MessageField::some(tarjeta);
        assert_eq!(
            contenido(&m).unwrap().0,
            "👤 Contacto: Residente (+57 300 0000001)"
        );

        let mut encuesta = wa::message::PollCreationMessage::default();
        encuesta.name = Some("¿Vaciado el lunes?".into());
        for o in ["Sí", "No"] {
            let mut op = wa::message::poll_creation_message::Option::default();
            op.option_name = Some(o.into());
            encuesta.options.push(op);
        }
        let mut m = wa::Message::default();
        m.poll_creation_message_v3 = MessageField::some(encuesta);
        assert_eq!(
            contenido(&m).unwrap().0,
            "📊 Encuesta: ¿Vaciado el lunes?\n• Sí\n• No"
        );

        // La videonota es un video que se baja como cualquier otro, sin la miniatura ni el mensaje citado.
        let mut nota = wa::message::VideoMessage::default();
        nota.jpeg_thumbnail = Some(vec![1; 5000]);
        nota.media_key = Some(vec![9; 32]);
        nota.context_info = MessageField::some(wa::ContextInfo::default());
        let mut m = wa::Message::default();
        m.ptv_message = MessageField::some(nota);
        let (t, medio, _) = contenido(&m).unwrap();
        let (medio, proto) = medio.unwrap();
        assert_eq!((t.as_str(), medio.tipo.as_str()), ("🎥 Videonota", "video"));
        assert!(proto.len() < 100, "sin la miniatura: {} bytes", proto.len());
        let mut guardado = wa::Message::decode_from_slice(&proto).unwrap();
        let ptv = guardado.ptv_message.as_option().unwrap();
        assert!(ptv.jpeg_thumbnail.is_none() && !ptv.context_info.is_set());
        assert!(
            camino_y_llave(&mut guardado).unwrap().1.is_some(),
            "con su llave"
        );
    }

    /// Paso 4.5a, con dos números de mentira (nunca se conecta nada): la misma persona escribe a los dos y hay un
    /// grupo con los dos.
    #[tokio::test]
    async fn dos_numeros_propios_con_el_mismo_contacto_no_se_mezclan() {
        let (_tmp, carpeta, pool, org) = banco_motor().await;
        let (obra, personal) = ("573000000002", "573000000003");
        for (id, numero) in [("n1", obra), ("n2", personal)] {
            sqlx::query(
                "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada) VALUES (?, ?, ?, ?, ?)",
            )
            .bind(id)
            .bind(&org)
            .bind(id)
            .bind(numero)
            .bind(format!("2026-01-0{}", &id[1..]))
            .execute(&pool)
            .await
            .unwrap();
        }
        let ana = "573000000001@s.whatsapp.net".to_string();
        let grupo = "120363000000000001@g.us";
        // Lo que hace el motor de cada número con lo que le llega (en orden: primero el de obra).
        let mut chats = Vec::new();
        for (cuenta, propio, id) in [("n1", obra, "A1"), ("n2", personal, "A2")] {
            let chat = numeros::chat_de_persona(
                &pool,
                &org,
                Some(propio),
                std::slice::from_ref(&ana),
                &ana,
            )
            .await
            .unwrap();
            guardar(
                &pool,
                &org,
                cuenta,
                &[de(&chat, id, "2026-12-14T10:00:00Z")],
            )
            .await
            .unwrap();
            chats.push(chat);
        }
        assert_eq!(chats, [ana.clone(), format!("{ana}/{personal}")]);
        // En el grupo, lo que escribió el número de obra le llega también al personal (como de otro).
        let mut propio_en_grupo = de(grupo, "G1", "2026-12-14T11:00:00Z");
        propio_en_grupo.mio = true;
        guardar(&pool, &org, "n1", &[propio_en_grupo])
            .await
            .unwrap();
        let mut copia = de(grupo, "G1", "2026-12-14T11:00:00Z");
        copia.remitente = obra.into();
        guardar(
            &pool,
            &org,
            "n2",
            &[copia, de(grupo, "G2", "2026-12-14T11:05:00Z")],
        )
        .await
        .unwrap();

        let destino = crate::sincronizar::Destino {
            pool: &pool,
            datos: &carpeta,
            org: &org,
        };
        let mut buzon = Buzon::nuevo(pool.clone(), org.clone(), Arc::default());
        crate::sincronizar::revisar(&destino, &mut buzon)
            .await
            .unwrap();
        let lista = crate::chats::lista(&pool, &org, None, None).await.unwrap();
        let numeros_de = |c: &str| {
            lista
                .iter()
                .find(|x| x.canal_id == c)
                .unwrap()
                .numeros
                .clone()
                .unwrap()
        };
        assert_eq!(lista.len(), 3, "Ana en cada número y el grupo una vez");
        assert_eq!(numeros_de(&ana), obra);
        assert_eq!(numeros_de(&chats[1]), personal);
        assert_eq!(numeros_de(grupo), format!("{obra},{personal}"));
        let en_grupo: Vec<(String, String, bool)> = sqlx::query_as(
            "SELECT m.canal_id, m.remitente, m.mio FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id
             WHERE w.canal_id = ? ORDER BY m.fecha",
        )
        .bind(grupo)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            en_grupo,
            [
                ("G1".into(), obra.into(), true),
                ("G2".into(), "573000000041".into(), false)
            ],
            "lo propio dice desde qué número salió"
        );
        // Cada respuesta sale por su número; en el grupo se pregunta; sin conexión no sale por ningún otro.
        let panel = Panel::default();
        for (chat, numero) in [(&ana, obra), (&chats[1], personal)] {
            let e = enviar(&pool, &org, &panel, chat, "hola", None)
                .await
                .unwrap_err();
            assert!(e.to_string().contains(&format!("+{numero}")), "{e}");
        }
        let e = enviar(&pool, &org, &panel, grupo, "hola", None)
            .await
            .unwrap_err();
        assert!(e.to_string().contains("escoja"), "{e}");
        let e = enviar(&pool, &org, &panel, grupo, "hola", Some(personal))
            .await
            .unwrap_err();
        assert!(e.to_string().contains(&format!("+{personal}")), "{e}");
        pool.close().await;
    }

    #[tokio::test]
    async fn el_motor_acepta_guardar_antes_de_confirmar_y_una_sesion_reemplazada_no_queda_conectada()
     {
        let (tmp, _carpeta, pool, org) = banco_motor().await;
        let panel = Arc::new(Panel::default());
        let buzon = Buzon::nuevo(pool.clone(), org, panel.clone());
        // Se arma (sin conectar nunca): la sesión de SQLite admite confirmar solo después de guardar.
        let bot = armar(&tmp.path().join("sesion-prueba.db"), &buzon, "n1")
            .await
            .unwrap();
        let cliente = bot.client();
        let tablilla = panel.tablilla("n1");
        tablilla.poner("conectado", None, None);
        tablilla.poner_cliente(Some(cliente.clone()));
        use whatsapp_rust::wacore::types::events::{Disconnected, StreamReplaced};
        let reemplazo = Event::StreamReplaced(StreamReplaced::builder().build());
        atender(&buzon, &tablilla, "n1", &reemplazo, cliente.clone()).await;
        let corte = Event::Disconnected(
            Disconnected::builder()
                .reason(whatsapp_rust::wacore::net::DisconnectReason::StreamEnded)
                .build(),
        );
        atender(&buzon, &tablilla, "n1", &corte, cliente).await;
        assert_eq!(tablilla.situacion().fase, "reemplazado");
        assert!(tablilla.cliente().is_none());
        assert!(panel.cualquiera().is_none());
        pool.close().await;
    }

    /// Paso 4.4b, punto 1: el guardián guarda antes de que WhatsApp lo dé por recibido (y si no puede, no lo da),
    /// y lo que el celular recupera (PDO, que solo llega como evento) también se guarda. Nunca se conecta nada.
    #[tokio::test]
    async fn el_guardian_guarda_antes_de_confirmar_y_lo_recuperado_por_el_celular_tambien() {
        use whatsapp_rust::wacore::types::events::{BatchOrigin, MessageBatch};
        use whatsapp_rust::wacore::types::message::{MessageInfo, MessageSource};
        let (tmp, _carpeta, pool, org) = banco_motor().await;
        sqlx::query(
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
             VALUES ('n1', ?, 'Obra', '573000000002', 'x')",
        )
        .bind(&org)
        .execute(&pool)
        .await
        .unwrap();
        let panel = Arc::new(Panel::default());
        let buzon = Buzon::nuevo(pool.clone(), org.clone(), panel.clone());
        let bot = armar(&tmp.path().join("sesion-prueba.db"), &buzon, "n1")
            .await
            .unwrap();
        let cliente = bot.client();
        let ana: Jid = "573000000001@s.whatsapp.net".parse().unwrap();
        let llegado = |id: &str, pdo: bool| {
            let mut m = wa::Message::default();
            m.conversation = Some(format!("hola {id}"));
            let info = MessageInfo {
                source: MessageSource {
                    chat: ana.clone(),
                    sender: ana.clone(),
                    ..Default::default()
                },
                id: id.into(),
                timestamp: whatsapp_rust::wacore::Timestamp::from_secs(1_797_000_000).unwrap(),
                unavailable_request_id: pdo.then(|| "PEDIDO".to_string()),
                ..Default::default()
            };
            InboundMessage::builder()
                .message(Arc::new(m))
                .info(Arc::new(info))
                .build()
        };
        let guardian = Guardian {
            buzon: buzon.clone(),
            cuenta: "n1".into(),
        };
        guardian
            .on_messages(cliente.clone(), &[llegado("A1", false)])
            .await
            .unwrap();
        // Por evento: el recuperado se guarda; el otro ya lo guardó el guardián (no se toca).
        let lote = Event::Messages(
            MessageBatch::builder()
                .messages(Arc::from([llegado("A2", true), llegado("A3", false)]))
                .origin(BatchOrigin::Live)
                .build(),
        );
        atender(&buzon, &panel.tablilla("n1"), "n1", &lote, cliente.clone()).await;
        let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM wa_motor_mensajes ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(ids, ["A1", "A2"]);
        assert_eq!(
            numeros::de_chat(&pool, &org, "573000000001@s.whatsapp.net")
                .await
                .unwrap(),
            ["573000000002"],
            "el chat queda del número que lo recibió"
        );
        assert_eq!(panel.tomar_vivos().len(), 1);
        // Sin poder guardar, WhatsApp no recibe el «recibido» (y lo vuelve a mandar).
        pool.close().await;
        assert!(
            guardian
                .on_messages(cliente, &[llegado("A4", false)])
                .await
                .is_err()
        );
    }

    /// Paso 4.6e: avisos de edición (suelto, en «editado» y en el tipo MESSAGE_EDIT), de borrado para todos y
    /// reacciones; lo que no dice a qué mensaje, o es otro aviso del protocolo, no cuenta.
    #[test]
    fn se_leen_los_avisos_de_edicion_borrado_y_reaccion() {
        use crate::ediciones::{Aviso, Tipo, aviso};
        use wa::message::protocol_message::Type;
        let clave = |id: &str| {
            let mut k = wa::MessageKey::default();
            k.id = Some(id.into());
            k
        };
        let protocolo = |id: Option<&str>, tipo: Option<Type>, nuevo: Option<&str>| {
            let mut pm = wa::message::ProtocolMessage::default();
            if let Some(id) = id {
                pm.key = MessageField::some(clave(id));
            }
            pm.r#type = tipo;
            if let Some(t) = nuevo {
                pm.edited_message = MessageField::some(texto(t));
            }
            let mut m = wa::Message::default();
            m.protocol_message = MessageField::some(pm);
            m
        };
        let editado = |id: &str, t: &str| Aviso {
            tipo: Tipo::Editado,
            mensaje: id.into(),
            texto: t.into(),
        };
        assert_eq!(
            aviso(&protocolo(
                Some("A1"),
                Some(Type::MESSAGE_EDIT),
                Some("nuevo")
            )),
            Some(editado("A1", "nuevo"))
        );
        // Sin tipo pero con el texto nuevo (así llegan algunos), y envuelto en «editado».
        let mut envuelto = wa::message::FutureProofMessage::default();
        envuelto.message = MessageField::some(protocolo(Some("A2"), None, Some("otra vez")));
        let mut m = wa::Message::default();
        m.edited_message = MessageField::some(envuelto);
        assert_eq!(aviso(&m), Some(editado("A2", "otra vez")));
        assert_eq!(
            aviso(&protocolo(Some("A3"), Some(Type::REVOKE), None)).map(|a| a.tipo),
            Some(Tipo::Eliminado)
        );
        assert_eq!(
            aviso(&protocolo(None, Some(Type::REVOKE), None)),
            None,
            "sin a qué mensaje"
        );
        assert_eq!(aviso(&protocolo(Some(""), Some(Type::REVOKE), None)), None);
        assert_eq!(
            aviso(&protocolo(Some("A4"), Some(Type::EPHEMERAL_SETTING), None)),
            None
        );
        assert_eq!(aviso(&wa::Message::default()), None);
        assert_eq!(aviso(&texto("hola")), None);
        let mut r = wa::message::ReactionMessage::default();
        r.key = MessageField::some(clave("A5"));
        r.text = Some("👍".into());
        let mut m = wa::Message::default();
        m.reaction_message = MessageField::some(r);
        assert_eq!(
            aviso(&m),
            Some(Aviso {
                tipo: Tipo::Reaccion,
                mensaje: "A5".into(),
                texto: "👍".into()
            })
        );
    }

    /// Paso 4.6e de punta a punta con el motor armado (sin conectarse nunca): llegan por el guardián mensajes,
    /// ediciones (una de un mensaje que todavía no está, dos seguidas, una vieja que llega tarde), un borrado de un
    /// editado y una reacción; la revisión los deja en el chat. Y el historial trae los borrados y reacciones.
    #[tokio::test]
    async fn las_ediciones_y_borrados_que_llegan_quedan_en_el_chat() {
        use crate::ediciones::Tipo;
        use wa::message::protocol_message::Type;
        use whatsapp_rust::wacore::types::message::{MessageInfo, MessageSource};
        let (tmp, carpeta, pool, org) = banco_motor().await;
        sqlx::query(
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
             VALUES ('n1', ?, 'Obra', '573000000002', 'x')",
        )
        .bind(&org)
        .execute(&pool)
        .await
        .unwrap();
        let panel = Arc::new(Panel::default());
        let mut buzon = Buzon::nuevo(pool.clone(), org.clone(), panel.clone());
        let bot = armar(&tmp.path().join("sesion-prueba.db"), &buzon, "n1")
            .await
            .unwrap();
        let cliente = bot.client();
        let ana: Jid = "573000000001@s.whatsapp.net".parse().unwrap();
        let llegado = |id: &str, segundo: i64, m: wa::Message| {
            let info = MessageInfo {
                source: MessageSource {
                    chat: ana.clone(),
                    sender: ana.clone(),
                    ..Default::default()
                },
                id: id.into(),
                timestamp: whatsapp_rust::wacore::Timestamp::from_secs(1_797_000_000 + segundo)
                    .unwrap(),
                ..Default::default()
            };
            InboundMessage::builder()
                .message(Arc::new(m))
                .info(Arc::new(info))
                .build()
        };
        let aviso = |de: &str, tipo: Type, nuevo: Option<&str>| {
            let mut k = wa::MessageKey::default();
            k.id = Some(de.into());
            let mut pm = wa::message::ProtocolMessage::default();
            pm.key = MessageField::some(k);
            pm.r#type = Some(tipo);
            if let Some(t) = nuevo {
                pm.edited_message = MessageField::some(texto(t));
            }
            let mut m = wa::Message::default();
            m.protocol_message = MessageField::some(pm);
            m
        };
        let edicion = |de: &str, t: &str| aviso(de, Type::MESSAGE_EDIT, Some(t));
        let mut reaccion = wa::message::ReactionMessage::default();
        let mut k = wa::MessageKey::default();
        k.id = Some("A1".into());
        reaccion.key = MessageField::some(k);
        reaccion.text = Some("👍".into());
        let mut con_reaccion = wa::Message::default();
        con_reaccion.reaction_message = MessageField::some(reaccion);

        let guardian = Guardian {
            buzon: buzon.clone(),
            cuenta: "n1".into(),
        };
        guardian
            .on_messages(
                cliente.clone(),
                &[
                    llegado("A1", 0, texto("Fundimos el lunes")),
                    llegado("A2", 10, texto("Mándeme el acta")),
                    llegado("E1", 60, edicion("A1", "Fundimos el martes")),
                    llegado("E2", 120, edicion("A1", "Fundimos el miércoles")),
                    llegado("E3", 70, edicion("A2", "Mándeme el acta 7")),
                    llegado("B1", 130, aviso("A2", Type::REVOKE, None)),
                    llegado("E4", 80, edicion("A9", "de un mensaje que no está")),
                    llegado("R1", 90, con_reaccion),
                ],
            )
            .await
            .unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM wa_motor_mensajes")
                .fetch_one(&pool)
                .await
                .unwrap(),
            2,
            "los avisos no son mensajes nuevos"
        );
        let destino = crate::sincronizar::Destino {
            pool: &pool,
            datos: &carpeta,
            org: &org,
        };
        crate::ediciones::PASADAS.set(0);
        crate::sincronizar::revisar(&destino, &mut buzon)
            .await
            .unwrap();
        assert_eq!(
            crate::ediciones::PASADAS.get(),
            1,
            "tres ediciones, una sola pasada por el buscador"
        );
        let hallados = |q: &'static str| nucleo::busqueda::buscar(&pool, &org, q, None, 10);
        assert_eq!(hallados("miércoles").await.unwrap().len(), 1);
        assert!(hallados("lunes").await.unwrap().is_empty());
        type Fila = (String, Option<String>, Option<String>, Option<String>);
        let leer = |id: &'static str| {
            sqlx::query_as::<_, Fila>(
                "SELECT texto, texto_original, editado, eliminado FROM wa_mensajes WHERE canal_id = ?",
            )
            .bind(id)
            .fetch_one(&pool)
        };
        let (t, original, editado, eliminado) = leer("A1").await.unwrap();
        assert_eq!(t, "Fundimos el miércoles");
        assert_eq!(original.as_deref(), Some("Fundimos el lunes"));
        assert_eq!(editado.as_deref(), Some("2026-12-11T14:42:00Z"));
        assert!(eliminado.is_none());
        let (t, _, _, eliminado) = leer("A2").await.unwrap();
        assert_eq!(
            t, "Mándeme el acta 7",
            "borrar un editado conserva lo último que decía"
        );
        assert_eq!(eliminado.as_deref(), Some("2026-12-11T14:42:10Z"));

        // La edición vieja que llega tarde queda como versión, sin pisar la nueva; la del mensaje que no estaba se
        // aplica cuando el mensaje llega.
        guardian
            .on_messages(
                cliente.clone(),
                &[
                    llegado("E0", 30, edicion("A1", "Fundimos el domingo")),
                    llegado("A9", 5, texto("viejo")),
                ],
            )
            .await
            .unwrap();
        crate::sincronizar::revisar(&destino, &mut buzon)
            .await
            .unwrap();
        assert_eq!(leer("A1").await.unwrap().0, "Fundimos el miércoles");
        assert_eq!(leer("A9").await.unwrap().0, "de un mensaje que no está");
        let id: String = sqlx::query_scalar("SELECT id FROM wa_mensajes WHERE canal_id = 'A1'")
            .fetch_one(&pool)
            .await
            .unwrap();
        let v = crate::ediciones::versiones(&pool, &org, &id).await.unwrap();
        let textos: Vec<&str> = v.iter().map(|x| x.texto.as_str()).collect();
        assert_eq!(
            textos,
            [
                "Fundimos el lunes",
                "Fundimos el domingo",
                "Fundimos el martes",
                "Fundimos el miércoles"
            ]
        );
        let chat: String =
            sqlx::query_scalar("SELECT chat_id FROM wa_mensajes WHERE canal_id = 'A1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        let lista = crate::chats::mensajes(&pool, &chat, None, 10)
            .await
            .unwrap();
        assert_eq!(lista[0].reacciones.as_deref(), Some("👍"));

        // El historial que manda el celular: un borrado (en el lugar del mensaje, con su mismo id) y una reacción.
        let mut stub = wa::WebMessageInfo::default();
        let mut k = wa::MessageKey::default();
        k.id = Some("A9".into());
        k.remote_jid = Some(ana.to_string());
        k.from_me = Some(false);
        stub.key = MessageField::some(k);
        stub.message_timestamp = Some(1_797_000_200);
        stub.message_stub_type = Some(wa::web_message_info::StubType::REVOKE);
        let mut r = wa::Reaction::default();
        let mut rk = wa::MessageKey::default();
        rk.id = Some("R9".into());
        rk.remote_jid = Some(ana.to_string());
        rk.from_me = Some(true);
        r.key = MessageField::some(rk);
        r.text = Some("✅".into());
        stub.reactions.push(r);
        let mut hm = wa::HistorySyncMsg::default();
        hm.message = MessageField::some(stub);
        let mut conv = wa::Conversation::default();
        conv.id = ana.to_string();
        conv.messages.push(hm);
        let mut h = wa::HistorySync::default();
        h.conversations.push(conv);
        let (filas, cambios) = del_historial(&pool, &org, &cliente, Some("573000000002"), &h).await;
        assert!(filas.is_empty());
        let tipos: Vec<(Tipo, &str, bool)> = cambios
            .iter()
            .map(|c| (c.tipo, c.mensaje.as_str(), c.mio))
            .collect();
        assert_eq!(
            tipos,
            [(Tipo::Reaccion, "A9", true), (Tipo::Eliminado, "A9", false)]
        );
        // Y una edición que viene dentro del historial: las dos se aplican al revisar.
        let mut ed = wa::WebMessageInfo::default();
        let mut k = wa::MessageKey::default();
        k.id = Some("E7".into());
        k.remote_jid = Some(ana.to_string());
        k.from_me = Some(false);
        ed.key = MessageField::some(k);
        ed.message_timestamp = Some(1_797_000_150);
        ed.message = MessageField::some(edicion("A1", "Fundimos el jueves"));
        let mut hm = wa::HistorySyncMsg::default();
        hm.message = MessageField::some(ed);
        h.conversations[0].messages.push(hm);
        anotar_historial(&buzon, "n1", &cliente, &h, false)
            .await
            .unwrap();
        crate::sincronizar::revisar(&destino, &mut buzon)
            .await
            .unwrap();
        let (t, _, _, eliminado) = leer("A9").await.unwrap();
        assert_eq!(t, "de un mensaje que no está", "lo borrado se conserva");
        assert_eq!(eliminado.as_deref(), Some("2026-12-11T14:43:20Z"));
        assert_eq!(leer("A1").await.unwrap().0, "Fundimos el jueves");
        assert_eq!(hallados("jueves").await.unwrap().len(), 1);

        // En un grupo, el borrado que hizo un administrador (del historial) queda con quién lo borró.
        let grupo = "120000000000000009@g.us";
        let historial_de_grupo = |w: wa::WebMessageInfo| {
            let mut hm = wa::HistorySyncMsg::default();
            hm.message = MessageField::some(w);
            let mut conv = wa::Conversation::default();
            conv.id = grupo.into();
            conv.messages.push(hm);
            let mut h = wa::HistorySync::default();
            h.conversations.push(conv);
            h
        };
        let clave = || {
            let mut k = wa::MessageKey::default();
            k.id = Some("G1".into());
            k.remote_jid = Some(grupo.into());
            k.participant = Some("573000000005@s.whatsapp.net".into());
            k.from_me = Some(false);
            k
        };
        let mut g1 = wa::WebMessageInfo::default();
        g1.key = MessageField::some(clave());
        g1.message_timestamp = Some(1_797_000_400);
        g1.message = MessageField::some(texto("Mañana no hay acceso"));
        anotar_historial(&buzon, "n1", &cliente, &historial_de_grupo(g1), false)
            .await
            .unwrap();
        let mut borrado = wa::WebMessageInfo::default();
        borrado.key = MessageField::some(clave());
        borrado.message_timestamp = Some(1_797_000_400);
        borrado.message_stub_type = Some(wa::web_message_info::StubType::ADMIN_REVOKE);
        borrado
            .message_stub_parameters
            .push("573000000007@s.whatsapp.net".into());
        anotar_historial(&buzon, "n1", &cliente, &historial_de_grupo(borrado), false)
            .await
            .unwrap();
        crate::sincronizar::revisar(&destino, &mut buzon)
            .await
            .unwrap();
        let (eliminado, por): (Option<String>, Option<String>) = sqlx::query_as(
            "SELECT eliminado, eliminado_por FROM wa_mensajes WHERE canal_id = 'G1'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(eliminado.is_some());
        assert_eq!(por.as_deref(), Some("573000000007"));
        pool.close().await;
    }

    /// Paso 4.5a: lo que se le pide al celular sobre un chat va por el número de ese chat, nunca por otro.
    #[tokio::test]
    async fn los_pedidos_al_celular_van_por_el_numero_del_chat() {
        let (_tmp, _carpeta, pool, org) = banco_motor().await;
        let panel = Panel::default();
        let chat = "573000000001@s.whatsapp.net";
        guardar(&pool, &org, "n1", &[de(chat, "A1", "2026-12-14T10:00:00Z")])
            .await
            .unwrap();
        numeros::anotar(&pool, &org, chat, "573000000002")
            .await
            .unwrap();
        let e = pedir_historial(&pool, &org, &panel, chat)
            .await
            .unwrap_err();
        assert!(e.to_string().contains("+573000000002"), "{e}");
        // «Volver a vincular» empieza el conteo del historial en cero.
        let t = panel.tablilla("n1");
        t.empezar_historial(true);
        t.sumar_historial(1200);
        panel.pedir_reinicio("n1", true);
        assert_eq!(panel.tablilla("n1").situacion().historial, 0);
        t.sumar_historial(5);
        assert_eq!(t.situacion().historial, 0, "solo cuenta recién vinculado");
        pool.close().await;
    }

    /// Versión 0.3.6 (n.º 421), sin conectar nada: quien escribe en un grupo con su identificador interno («@lid»)
    /// queda anotado con su número: el que traía el mensaje (aunque no venga con el nombre que se puso) y, para lo
    /// viejo que quedó con el LID, el que sabe la sesión. Con eso su nombre sale en los mensajes.
    #[tokio::test]
    async fn quien_escribe_con_su_lid_queda_con_su_numero() {
        use whatsapp_rust::wacore::types::LearningSource;
        let (tmp, _carpeta, pool, org) = banco_motor().await;
        sqlx::query(
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
             VALUES ('n1', ?, 'Obra', '573000000002', 'x')",
        )
        .bind(&org)
        .execute(&pool)
        .await
        .unwrap();
        let buzon = Buzon::nuevo(pool.clone(), org.clone(), Arc::new(Panel::default()));
        let bot = armar(&tmp.path().join("sesion-prueba.db"), &buzon, "n1")
            .await
            .unwrap();
        let cliente = bot.client();
        let par = |jid: &'static str| {
            let pool = pool.clone();
            async move {
                sqlx::query_scalar::<_, Option<String>>(
                    "SELECT alterno FROM wa_contactos WHERE jid = ?",
                )
                .bind(jid)
                .fetch_optional(&pool)
                .await
                .unwrap()
                .flatten()
            }
        };
        // 1. En vivo: llegó con el LID y la sesión ya sabía su número; no trae el nombre que se puso.
        let mut f = de("120363000000000001@g.us", "G1", "2026-12-14T10:00:00Z");
        f.remitente = "573000000011".into();
        f.remitente_jid = Some("100000000000011@lid".into());
        guardar(&pool, &org, "n1", &[f]).await.unwrap();
        assert_eq!(
            par("100000000000011@lid").await.as_deref(),
            Some("573000000011@s.whatsapp.net")
        );
        // 2. Lo viejo en BuildDesk quedó con otro LID; la sesión sabe su número.
        for q in [
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, creado)
             VALUES ('g', ?, '120363000000000001@g.us', 1, 'x')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                 creado)
             VALUES ('v', ?, 'g', 'V1', '100000000000022', 0, '2026-12-01T10:00:00Z', 'viejo', 'texto', 'x')",
            "INSERT INTO wa_contactos (organizacion_id, propio, jid, agenda, actualizado)
             VALUES (?, '573000000002', '573000000022@s.whatsapp.net', 'Beto Maestro', 'x')",
        ] {
            sqlx::query(q).bind(&org).execute(&pool).await.unwrap();
        }
        cliente
            .add_lid_pn_mapping("100000000000022", "573000000022", LearningSource::Usync)
            .await
            .unwrap();
        assert!(
            nombres::numeros_de_remitentes(&buzon, "n1", &cliente)
                .await
                .unwrap()
                >= 1
        );
        assert_eq!(
            par("573000000022@s.whatsapp.net").await.as_deref(),
            Some("100000000000022@lid")
        );
        contactos::poner_todos(&pool, &org).await.unwrap();
        let nombre: Option<String> =
            sqlx::query_scalar("SELECT remitente_nombre FROM wa_mensajes WHERE id = 'v'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(nombre.as_deref(), Some("Beto Maestro"));
        pool.close().await;
    }

    /// Versión 3.3 (n.º 389), sin conectar nada: un chat «@lid» sale con el número que la sesión le conoce; la agenda
    /// del celular (ContactUpdate) le pone el nombre en el buzón y en BuildDesk; si lo borran de la agenda vuelve el
    /// número.
    #[tokio::test]
    async fn la_agenda_le_pone_nombre_a_los_chats_y_el_lid_sale_con_su_numero() {
        use whatsapp_rust::wacore::types::LearningSource;
        use whatsapp_rust::wacore::types::events::{ContactRemoved, ContactUpdate};
        let (tmp, carpeta, pool, org) = banco_motor().await;
        sqlx::query(
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
             VALUES ('n1', ?, 'Obra', '573000000002', 'x')",
        )
        .bind(&org)
        .execute(&pool)
        .await
        .unwrap();
        let panel = Arc::new(Panel::default());
        let buzon = Buzon::nuevo(pool.clone(), org.clone(), panel.clone());
        let bot = armar(&tmp.path().join("sesion-prueba.db"), &buzon, "n1")
            .await
            .unwrap();
        let cliente = bot.client();
        let lid = "100000000000011@lid";
        let mut fila = de(lid, "A1", "2026-12-14T10:00:00Z");
        fila.remitente = "100000000000011".into();
        guardar(&pool, &org, "n1", &[fila]).await.unwrap();
        let nombre = || async {
            sqlx::query_scalar::<_, String>("SELECT nombre FROM wa_motor_chats WHERE jid = ?")
                .bind(lid)
                .fetch_one(&pool)
                .await
                .unwrap()
        };
        assert_eq!(nombre().await, "Contacto de WhatsApp (…0011)");
        // La sesión sabe su número (lo aprendió al vincular): sale el número con formato.
        cliente
            .add_lid_pn_mapping("100000000000011", "573000000011", LearningSource::Usync)
            .await
            .unwrap();
        assert_eq!(
            nombres::numeros_de_lids(&buzon, "n1", &cliente)
                .await
                .unwrap(),
            1
        );
        contactos::poner_todos(&pool, &org).await.unwrap();
        assert_eq!(nombre().await, "+57 300 000 0011");

        // La agenda del celular (con el número; el chat está con el LID).
        let ana: Jid = "573000000011@s.whatsapp.net".parse().unwrap();
        let mut accion = wa::sync_action_value::ContactAction::default();
        accion.full_name = Some("Ana Ruiz Residente".into());
        accion.first_name = Some("Ana".into());
        let evento = Event::ContactUpdate(
            ContactUpdate::builder()
                .jid(ana.clone())
                .timestamp(whatsapp_rust::wacore::Timestamp::from_secs(1_797_000_000).unwrap())
                .action(Box::new(accion))
                .from_full_sync(true)
                .build(),
        );
        let tablilla = panel.tablilla("n1");
        atender(&buzon, &tablilla, "n1", &evento, cliente.clone()).await;
        assert_eq!(nombres::vaciar_agenda(&buzon, "n1").await.unwrap(), 1);
        assert_eq!(nombre().await, "Ana Ruiz Residente");
        let destino = crate::sincronizar::Destino {
            pool: &pool,
            datos: &carpeta,
            org: &org,
        };
        crate::sincronizar::revisar(&destino, &mut buzon.clone())
            .await
            .unwrap();
        let en_pantalla: String =
            sqlx::query_scalar("SELECT nombre FROM wa_chats WHERE canal_id = ?")
                .bind(lid)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(en_pantalla, "Ana Ruiz Residente");
        let lista = crate::chats::buscar(&pool, &org, "ruiz").await.unwrap();
        assert_eq!(lista.canal_id, lid, "se encuentra por el nombre nuevo");

        // La borran de la agenda: vuelve el número.
        let borrado = Event::ContactRemoved(
            ContactRemoved::builder()
                .jid(ana)
                .timestamp(whatsapp_rust::wacore::Timestamp::from_secs(1_797_000_100).unwrap())
                .from_full_sync(false)
                .build(),
        );
        atender(&buzon, &tablilla, "n1", &borrado, cliente).await;
        nombres::vaciar_agenda(&buzon, "n1").await.unwrap();
        assert_eq!(nombre().await, "+57 300 000 0011");
        pool.close().await;
    }

    /// Lo que trae el historial: los nombres que se pusieron las personas, la agenda que viene dentro, el nombre de
    /// cada chat y los pares número ↔ LID. El nombre que se puso alguien al escribir también queda.
    #[tokio::test]
    async fn el_historial_y_los_mensajes_traen_nombres() {
        let (tmp, _carpeta, pool, org) = banco_motor().await;
        sqlx::query(
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
             VALUES ('n1', ?, 'Obra', '573000000002', 'x')",
        )
        .bind(&org)
        .execute(&pool)
        .await
        .unwrap();
        let panel = Arc::new(Panel::default());
        let buzon = Buzon::nuevo(pool.clone(), org.clone(), panel.clone());
        let bot = armar(&tmp.path().join("sesion-prueba.db"), &buzon, "n1")
            .await
            .unwrap();
        let cliente = bot.client();
        let mut h = wa::HistorySync::default();
        let mut par = wa::PhoneNumberToLIDMapping::default();
        par.pn_jid = Some("573000000021@s.whatsapp.net".into());
        par.lid_jid = Some("100000000000021@lid".into());
        h.phone_number_to_lid_mappings.push(par);
        let mut puesto = wa::Pushname::default();
        puesto.id = Some("100000000000021@lid".into());
        puesto.pushname = Some("Carlos Topógrafo".into());
        h.pushnames.push(puesto);
        let mut agenda = wa::InlineContact::default();
        agenda.pn_jid = Some("573000000022@s.whatsapp.net".into());
        agenda.full_name = Some("Diana Almacén".into());
        h.inline_contacts.push(agenda);
        let mut conv = wa::Conversation::default();
        conv.id = "573000000023@s.whatsapp.net".into();
        conv.display_name = Some("Eva Proveedora".into());
        h.conversations.push(conv);
        let lista = nombres::del_historial(&h);
        assert!(lista.iter().any(|c| c.jid == "100000000000021@lid"
            && c.alterno.as_deref() == Some("573000000021@s.whatsapp.net")
            && c.pushname.as_deref() == Some("Carlos Topógrafo")));
        for (chat, id) in [
            ("100000000000021@lid", "C1"),
            ("573000000022@s.whatsapp.net", "D1"),
            ("573000000023@s.whatsapp.net", "E1"),
            ("573000000024@s.whatsapp.net", "F1"),
        ] {
            let mut f = de(chat, id, "2026-12-14T10:00:00Z");
            f.remitente = chat.split('@').next().unwrap().into();
            f.remitente_jid = Some(chat.into());
            if id == "F1" {
                f.remitente_nombre = Some("Fabio Maestro".into());
            }
            guardar(&pool, &org, "n1", &[f]).await.unwrap();
        }
        anotar_historial(&buzon, "n1", &cliente, &h, false)
            .await
            .unwrap();
        let nombres: Vec<(String, String)> =
            sqlx::query_as("SELECT jid, nombre FROM wa_motor_chats ORDER BY jid")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            nombres,
            [
                ("100000000000021@lid".into(), "Carlos Topógrafo".into()),
                ("573000000022@s.whatsapp.net".into(), "Diana Almacén".into()),
                (
                    "573000000023@s.whatsapp.net".into(),
                    "Eva Proveedora".into()
                ),
                ("573000000024@s.whatsapp.net".into(), "Fabio Maestro".into()),
            ]
        );
        pool.close().await;
    }

    /// La agenda se repasa una vez si faltan nombres; otra vez solo si pasó un día sin que llegara ninguno.
    #[test]
    fn la_agenda_se_repasa_una_vez() {
        let ayer = (Utc::now() - chrono::TimeDelta::hours(30))
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let hoy = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        assert!(nombres::decidir_repaso(None, 0, 5), "nunca se repasó");
        assert!(!nombres::decidir_repaso(None, 0, 0), "no falta ninguno");
        assert!(
            !nombres::decidir_repaso(Some(&hoy), 0, 5),
            "hoy ya se intentó"
        );
        assert!(
            nombres::decidir_repaso(Some(&ayer), 0, 5),
            "pasó un día sin nombres"
        );
        assert!(
            !nombres::decidir_repaso(Some(&ayer), 40, 5),
            "ya llegaron nombres: los que faltan no están en la agenda"
        );
    }

    /// Versión 3.3 (n.º 390): el aviso de un envío que falló, en español y sin el texto técnico en inglés.
    #[test]
    fn el_aviso_de_un_envio_fallido_es_en_espanol() {
        let grupo = aviso_de_envio(Some(400), false, false, true, true);
        assert!(
            grupo.starts_with("WhatsApp rechazó el mensaje para este grupo (código 400)"),
            "{grupo}"
        );
        assert!(
            grupo.contains("no se perdió") && grupo.contains("dos veces"),
            "{grupo}"
        );
        for a in [
            grupo,
            aviso_de_envio(Some(403), false, false, false, false),
            aviso_de_envio(None, true, false, true, false),
            aviso_de_envio(None, false, true, false, false),
            aviso_de_envio(None, false, false, false, false),
        ] {
            for ingles in ["bad-request", "server error", "received"] {
                assert!(!a.contains(ingles), "{a}");
            }
        }
    }

    /// Versión 3.3 (n.º 392): las fotos se piden de a una, la del chat más reciente primero, y una ya revisada no se
    /// vuelve a pedir hasta que pasen unos días (tenga foto o no).
    #[tokio::test]
    async fn las_fotos_se_piden_de_a_una_y_no_se_repiten() {
        let (_tmp, _carpeta, pool, org) = banco_motor().await;
        let propio = "573000000002";
        for (chat, dia) in [
            ("573000000001@s.whatsapp.net", 10),
            ("120363000000000001@g.us", 12),
            ("573000000003@s.whatsapp.net/573000000002", 11),
        ] {
            guardar(
                &pool,
                &org,
                "n1",
                &[de(chat, "x", &format!("2026-12-{dia}T10:00:00Z"))],
            )
            .await
            .unwrap();
            numeros::anotar(&pool, &org, chat, propio).await.unwrap();
        }
        let siguiente = || async { fotos::siguiente(&pool, &org, "n1", propio).await.unwrap() };
        assert_eq!(
            siguiente().await.as_deref(),
            Some("120363000000000001@g.us")
        );
        let hoy = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        sqlx::query(
            "INSERT INTO wa_fotos (organizacion_id, cuenta_id, jid, archivo, revisada)
             VALUES (?1, 'n1', '120363000000000001@g.us', 'g.jpg', ?2),
                    (?1, 'n1', '573000000003@s.whatsapp.net', NULL, ?2)",
        )
        .bind(&org)
        .bind(&hoy)
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            siguiente().await.as_deref(),
            Some("573000000001@s.whatsapp.net"),
            "la que no tiene foto tampoco se vuelve a pedir"
        );
        sqlx::query("UPDATE wa_fotos SET revisada = '' WHERE jid LIKE '%@g.us'")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            siguiente().await.as_deref(),
            Some("120363000000000001@g.us"),
            "cambió"
        );
        let archivo = fotos::archivo_de("../120363000000000001@g.us");
        assert!(
            archivo.ends_with(".jpg") && !archivo.contains(['/', '\\']),
            "{archivo}"
        );
        pool.close().await;
    }
}
