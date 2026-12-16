//! Registro (tracing): en pantalla y en `registro\tablero.AAAA-MM-DD.log`, un archivo por día.
//! Regla: el registro muestra la cuenta, nunca la clave ni el texto de un mensaje.

use std::sync::RwLock;

use tracing_appender::non_blocking::{NonBlocking, WorkerGuard};
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt;
use tracing_subscriber::fmt::writer::{MakeWriter, OptionalWriter};
use tracing_subscriber::prelude::*;

use crate::carpeta::Carpeta;
use crate::config::Registro;
use crate::{Error, Resultado};

/// Hora local del PC (Colombia), más fácil de leer que UTC.
fn hora_local() -> fmt::time::ChronoLocal {
    fmt::time::ChronoLocal::new("%Y-%m-%d %H:%M:%S".into())
}

/// El archivo donde escribe el registro ahora. Va aparte porque el registro de todo el programa se pone una sola vez:
/// si el servicio se detiene y vuelve a arrancar en el mismo programa (versión 3.1, la pausa de «Exportar todo»),
/// el archivo nuevo reemplaza al que se soltó y el registro sigue llegando.
static ARCHIVO: RwLock<Option<NonBlocking>> = RwLock::new(None);

struct AlArchivo;

impl<'a> MakeWriter<'a> for AlArchivo {
    type Writer = OptionalWriter<NonBlocking>;

    fn make_writer(&'a self) -> Self::Writer {
        ARCHIVO
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .into()
    }
}

/// Arranca el registro. Hay que guardar lo que devuelve mientras corra el programa: al soltarlo
/// se escribe lo pendiente en el archivo.
pub fn iniciar(carpeta: &Carpeta, opciones: &Registro) -> Resultado<WorkerGuard> {
    let nivel: LevelFilter = opciones
        .nivel
        .parse()
        .map_err(|_| Error::Config(format!("registro.nivel no válido: {}", opciones.nivel)))?;
    let archivo = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("tablero")
        .filename_suffix("log")
        .max_log_files(opciones.conservar)
        .build(carpeta.registro())
        .map_err(|e| Error::Config(format!("no se pudo abrir el registro: {e}")))?;
    let (escritor, guardia) = tracing_appender::non_blocking(archivo);
    *ARCHIVO.write().unwrap_or_else(|e| e.into_inner()) = Some(escritor);

    // Las bibliotecas de WhatsApp solo anotan advertencias y errores: en detalle podrían mostrar mensajes.
    let filtro = Targets::new()
        .with_default(nivel)
        .with_target("whatsapp_rust", LevelFilter::WARN.min(nivel))
        .with_target("wacore", LevelFilter::WARN.min(nivel))
        .with_target("waproto", LevelFilter::WARN.min(nivel));

    // Si ya había un registro (por ejemplo en pruebas), no se reemplaza.
    let _ = tracing_subscriber::registry()
        .with(filtro)
        .with(fmt::layer().with_target(false).with_timer(hora_local()))
        .with(
            fmt::layer()
                .with_target(false)
                .with_timer(hora_local())
                .with_ansi(false)
                .with_writer(AlArchivo),
        )
        .try_init();
    Ok(guardia)
}
