//! Registro (tracing): en pantalla y en `registro\tablero.AAAA-MM-DD.log`, un archivo por día.
//! Regla: el registro muestra la cuenta, nunca la clave ni el texto de un mensaje.

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt;
use tracing_subscriber::prelude::*;

use crate::carpeta::Carpeta;
use crate::config::Registro;
use crate::{Error, Resultado};

/// Hora local del PC (Colombia), más fácil de leer que UTC.
fn hora_local() -> fmt::time::ChronoLocal {
    fmt::time::ChronoLocal::new("%Y-%m-%d %H:%M:%S".into())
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
                .with_writer(escritor),
        )
        .try_init();
    Ok(guardia)
}
