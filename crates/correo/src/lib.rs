//! Módulo de correo (paso 2 del plan).
//!
//! Cada proveedor (IMAP para Gmail y hosting, Microsoft Graph para Microsoft 365) implementa el trait
//! [`Buzon`]: entrega los mensajes nuevos de Recibidos y Enviados por lotes, con un [`Cursor`] que dice
//! hasta dónde se leyó. Todo lo demás es igual para los dos:
//!
//! - [`lectura`]: saca remitente, asunto, fecha, texto y adjuntos del correo original (MIME).
//! - [`clasificar`]: contrato, prioridad P1 a P4 y plazos (Ley 1755) con reglas; lo dudoso va a `preguntas`.
//! - [`guardar`]: el .eml y los adjuntos a la carpeta de datos, los campos a la base, sin duplicar.
//! - [`sincronizar`]: lee una cuenta completa, guarda el cursor por lote y anota los errores.
//! - [`cuentas`]: cuentas y reglas en la base; [`alta`]: agregar una cuenta (consola y app).
//! - [`consultas`]: listas de solo lectura para los comandos.
//! - [`pendientes`]: responder de qué contrato es un correo y marcarlo hecho (paso 4.3c).
//! - [`envio`]: enviar un correo (paso 4.3d). Solo lo llama `tablero::envio`, que mira antes que el usuario
//!   haya prendido el envío.

pub mod alta;
pub mod clasificar;
pub mod consultas;
pub mod cuentas;
pub mod envio;
pub mod guardar;
pub mod imap;
pub mod lectura;
pub mod microsoft;
pub mod pendientes;
pub mod probar;
pub mod sincronizar;

use std::future::Future;

use chrono::NaiveDate;

/// Las dos carpetas que se leen de cada cuenta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CarpetaCorreo {
    Recibidos,
    Enviados,
    /// Lo archivado (fuera de Recibidos): «Todos» en Gmail sin lo de Recibidos ni Enviados, «Archivo» en
    /// otros. Tiene su propio punto de lectura, pero se guarda como recibido.
    Archivo,
}

impl CarpetaCorreo {
    pub const TODAS: [CarpetaCorreo; 3] = [
        CarpetaCorreo::Recibidos,
        CarpetaCorreo::Enviados,
        CarpetaCorreo::Archivo,
    ];

    pub fn como_texto(self) -> &'static str {
        match self {
            CarpetaCorreo::Recibidos => "recibidos",
            CarpetaCorreo::Enviados => "enviados",
            CarpetaCorreo::Archivo => "archivo",
        }
    }
}

/// Un correo tal como lo entrega el servidor.
#[derive(Debug, Clone)]
pub struct Mensaje {
    /// UID de IMAP o id de Microsoft.
    pub id_servidor: String,
    /// El correo original completo (MIME), que se guarda como .eml.
    pub crudo: Vec<u8>,
    /// Enlace para abrirlo en la web, si el proveedor lo da.
    pub enlace_web: Option<String>,
}

/// Hasta dónde se leyó una carpeta. IMAP usa `uidvalidity` y `ultimo_uid`; Microsoft, `enlace`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cursor {
    pub uidvalidity: Option<i64>,
    pub ultimo_uid: Option<i64>,
    pub enlace: Option<String>,
}

/// Un lote de mensajes y el cursor que queda después de guardarlos.
#[derive(Debug, Clone, Default)]
pub struct Lote {
    pub mensajes: Vec<Mensaje>,
    pub cursor: Cursor,
    /// Quedan más mensajes: pedir otro lote.
    pub hay_mas: bool,
    /// La carpeta cambió en el servidor (otro `uidvalidity` o enlace vencido) y se volvió a leer
    /// desde el principio; los repetidos los descarta el guardado por Message-ID.
    pub reiniciada: bool,
    /// Correos que fallaron dos veces al bajarlos mientras el servidor sí respondía (uno de 30 MB por una conexión
    /// lenta, uno dañado): se dejan pasar para que la cuenta no quede parada, y se anotan (`id_servidor`).
    pub saltados: Vec<String>,
}

/// Un buzón de correo, sea cual sea el proveedor.
pub trait Buzon: Send {
    /// Trae el siguiente lote de mensajes nuevos de `carpeta` después de `cursor`. En la primera
    /// lectura (cursor vacío) trae lo recibido desde `desde`. Lo que `ya` tiene guardado no se vuelve a bajar
    /// cuando el buzón lo puede saber antes (Microsoft siempre; IMAP cuando la carpeta se reinició).
    fn lote(
        &mut self,
        carpeta: CarpetaCorreo,
        cursor: &Cursor,
        desde: NaiveDate,
        ya: &guardar::Guardados<'_>,
    ) -> impl Future<Output = Result<Lote, Error>> + Send;

    /// Cierra la conexión (no falla: si ya estaba cerrada, no pasa nada).
    fn cerrar(&mut self) -> impl Future<Output = ()> + Send;
}

/// Errores del correo. Nunca llevan claves, tokens ni el texto de un mensaje.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no se pudo conectar con el servidor: {0}")]
    Conexion(String),
    #[error("el servidor no aceptó el usuario o la clave: {0}")]
    Autenticacion(String),
    #[error("el servidor respondió con un error: {0}")]
    Servidor(String),
    #[error("{0}")]
    Config(String),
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
