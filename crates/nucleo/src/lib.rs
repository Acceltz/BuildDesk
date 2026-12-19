//! Núcleo del Tablero de obras: todo lo que comparten correo y WhatsApp.
//!
//! - [`carpeta`]: dónde viven los datos (`TABLERO_DATOS` o `datos\` junto al programa).
//! - [`config`]: `config.toml` con valores de fábrica (nunca claves).
//! - [`contratos`]: contratos con su código y su lado.
//! - [`claves`]: contraseñas y tokens cifrados con DPAPI de Windows (para cualquier cuenta de Windows del PC).
//! - [`base`]: `tablero.db` en modo WAL, migraciones y auditoría.
//! - [`respaldo`]: copia diaria en caliente (se guardan 14), recuperar una y la copia a otro disco.
//! - [`disco`]: espacio libre en el disco de los datos (aviso y descargas que se detienen, paso 4.6a).
//! - [`dias_habiles`]: festivos de Colombia (Ley 51 de 1983) y conteo de días hábiles.
//! - [`registro`]: archivos de registro, uno por día.
//! - [`etiquetas`]: etiquetas propias (Personal, Bancos…) y sus reglas, para correos y chats.
//! - [`busqueda`]: buscador de texto en todos los correos y mensajes.
//! - [`personas`]: fichas que juntan el correo y el WhatsApp de alguien; el equipo y sus correos a cargo.
//! - [`directorio`]: quién es quién en cada contrato: roles, participaciones y dominios de empresa (0.4.5).
//! - [`propuestos`]: chats propuestos como de trabajo por reglas fijas, sin IA (paso 4.5c).
//! - [`texto`]: comparar sin tildes y los caracteres invisibles (una sola forma, 0.4.3).

pub mod base;
pub mod busqueda;
pub mod carpeta;
#[cfg(windows)]
pub mod claves;
pub mod config;
pub mod contratos;
pub mod dias_habiles;
pub mod directorio;
pub mod disco;
pub mod etiquetas;
pub mod personas;
pub mod propuestos;
pub mod registro;
pub mod respaldo;
pub mod texto;

use std::path::PathBuf;

/// Errores del núcleo, con mensajes para quien usa la app.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "La carpeta de datos {ruta} está dentro de {servicio}. Una base de datos en una carpeta sincronizada se puede dañar: escoja una ruta fuera de OneDrive y de Dropbox (variable TABLERO_DATOS)."
    )]
    CarpetaSincronizada { ruta: PathBuf, servicio: String },

    /// Versión 3.6 (hallazgo 19): un respaldo que BuildDesk cuida (`codigo`: `ultimo_completo` o
    /// `mas_reciente_sano`); la pantalla lo reconoce por el código y pregunta si se borra de todos modos.
    #[error("{mensaje}")]
    RespaldoProtegido {
        codigo: &'static str,
        mensaje: String,
    },

    #[error(
        "TABLERO_DATOS debe ser una ruta completa (por ejemplo D:\\BuildDesk\\datos); se recibió «{0}»"
    )]
    RutaNoAbsoluta(PathBuf),

    #[error("No se encontró la carpeta del programa; defina la variable TABLERO_DATOS")]
    SinCarpetaDelPrograma,

    #[error(
        "Ya está abierta la app de BuildDesk o corriendo el servicio con la carpeta {0}. Solo uno puede escribir en la base."
    )]
    ServicioYaCorriendo(PathBuf),

    #[error("No se pudo usar {ruta}: {fuente}")]
    Archivo {
        ruta: PathBuf,
        #[source]
        fuente: std::io::Error,
    },

    #[error("config.toml no es válido: {0}")]
    Config(String),

    #[error(
        "Nombre de clave no válido: «{0}» (solo letras, números, punto, guion, guion bajo y @)"
    )]
    NombreDeClave(String),

    #[error("No se pudo cifrar o descifrar la clave con DPAPI: {0}")]
    Dpapi(String),

    #[error(
        "La clave «{0}» se guardó desde otra cuenta de Windows y todavía no sirve en esta: abra BuildDesk una vez en la cuenta de Windows donde la agregó, para que sirva en todas (o toque «Volver a conectar» en Sistema › Cuentas)"
    )]
    ClaveAjena(String),

    #[error(
        "No hay festivos cargados para el año {0}: no se puede contar días hábiles con seguridad"
    )]
    SinFestivos(i32),

    #[error("{0}")]
    Datos(String),

    #[error("Error de la base de datos: {0}")]
    Base(#[from] sqlx::Error),

    #[error("Error al correr las migraciones: {0}")]
    Migracion(#[from] sqlx::migrate::MigrateError),
}

pub type Resultado<T> = Result<T, Error>;

/// Atajo para envolver errores de archivo con su ruta.
pub(crate) fn archivo(ruta: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Error {
    let ruta = ruta.into();
    move |fuente| Error::Archivo { ruta, fuente }
}
