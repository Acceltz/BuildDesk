//! WhatsApp: guarda todos los chats; los de trabajo con contrato y sus archivos, los demás con sus archivos a pedido.
//!
//! Las piezas, para poder cambiar el canal sin tocar lo demás:
//!
//! - [`Canal`]: de dónde salen los chats y mensajes. Es lo **único** que cambia si se cambia de canal.
//! - [`conector`]: el canal de hoy, el conector de WhatsApp que ya corre en el PC (lo lee, nunca escribe en él).
//! - [`chats`]: marcar un chat de trabajo (y su contrato) o personal (una etiqueta), y las listas.
//! - [`sincronizar`]: trae lo nuevo de los chats y lo guarda. No sabe qué canal es.
//!
//! Cambiar de canal = escribir otro `impl Canal` y cambiar [`abrir`]. Nada se envía desde aquí: solo se lee.

pub mod celular;
pub mod chats;
pub mod cifrado;
pub mod conector;
pub mod copia;
pub mod cuentas;
pub mod ediciones;
pub mod exportado;
pub mod importar;
pub mod juntar;
pub mod motor;
pub mod numeros;
pub mod sincronizar;

use std::future::Future;

use chrono::{DateTime, Utc};

/// Un chat tal como lo entrega el canal.
#[derive(Debug, Clone, PartialEq)]
pub struct Chat {
    /// Identificador estable del chat en el canal (en WhatsApp, el JID).
    pub id: String,
    pub nombre: Option<String>,
    pub es_grupo: bool,
    pub ultimo: Option<DateTime<Utc>>,
}

/// Un mensaje tal como lo entrega el canal.
#[derive(Debug, Clone, PartialEq)]
pub struct Mensaje {
    /// Identificador del mensaje dentro de su chat.
    pub id: String,
    pub remitente: String,
    pub remitente_nombre: Option<String>,
    pub mio: bool,
    pub fecha: DateTime<Utc>,
    pub texto: String,
    pub medio: Option<Medio>,
    /// Identificador del mensaje al que responde.
    pub citado: Option<String>,
}

/// Foto, audio, video, documento o sticker de un mensaje.
#[derive(Debug, Clone, PartialEq)]
pub struct Medio {
    /// image, video, audio, document o sticker.
    pub tipo: String,
    pub nombre: Option<String>,
    pub tamano: Option<i64>,
    /// SHA-256 del archivo en hexadecimal, si el canal lo sabe antes de bajarlo: un archivo que ya está
    /// guardado (reenviado a varios grupos) no se vuelve a bajar.
    pub huella: Option<String>,
}

/// De dónde salen los chats. Solo lectura.
pub trait Canal: Send {
    /// Todos los chats que el canal conoce (sin estados, canales ni difusiones).
    fn chats(&mut self) -> impl Future<Output = Resultado<Vec<Chat>>> + Send;

    /// Mensajes de un chat con fecha igual o posterior a `desde`, del más viejo al más nuevo.
    fn mensajes(
        &mut self,
        chat: &str,
        desde: DateTime<Utc>,
    ) -> impl Future<Output = Resultado<Vec<Mensaje>>> + Send;

    /// El archivo de un mensaje con medio.
    fn medio(
        &mut self,
        chat: &str,
        mensaje: &str,
    ) -> impl Future<Output = Resultado<Vec<u8>>> + Send;
}

/// El canal de hoy, según config.toml. `None` si WhatsApp está apagado (sin carpeta del conector).
pub async fn abrir(config: &nucleo::config::Whatsapp) -> Resultado<Option<conector::Conector>> {
    if config.carpeta_conector.trim().is_empty() {
        return Ok(None);
    }
    conector::Conector::abrir(
        config.carpeta_conector.trim().as_ref(),
        &config.url_conector,
    )
    .await
    .map(Some)
}

/// Errores de WhatsApp. Nunca llevan el texto de un mensaje ni el token del conector.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Canal(String),
    /// El canal no contesta (apagado): se reintenta en la próxima revisión, nada queda marcado como fallido.
    #[error("el conector de WhatsApp no contesta: {0}")]
    SinConexion(String),
    /// Ahora no se puede bajar el archivo (el motor está desconectado): queda pendiente, sin gastar un
    /// intento, y los mensajes se siguen guardando.
    #[error("{0}")]
    Despues(String),
    #[error("{0}")]
    Datos(String),
    #[error(transparent)]
    Nucleo(#[from] nucleo::Error),
    #[error("error de la base de datos: {0}")]
    Base(#[from] sqlx::Error),
    #[error("no se pudo escribir {ruta}: {fuente}")]
    Archivo {
        ruta: std::path::PathBuf,
        #[source]
        fuente: std::io::Error,
    },
}

pub type Resultado<T> = Result<T, Error>;
