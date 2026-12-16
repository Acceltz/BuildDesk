//! Comandos de la pantalla de los pasos 4.5i (borrar o restablecer) y 4.6a (espacio). Lo que hacen está en
//! `datos::{borrar, espacio}`, con sus pruebas.

use tablero::borrar::Cuanto;
use tauri::AppHandle;

use crate::datos::{self, R};
use crate::{Pedido, detener_servicio};

/// Lo que se borraría, para decirlo antes de confirmar. `tipo`: cuenta_correo, numero, correo o chat.
#[tauri::command(rename_all = "snake_case")]
pub async fn cuanto_borrar(
    e: Pedido<'_>,
    tipo: String,
    id: String,
    restablecer: bool,
) -> R<Cuanto> {
    datos::borrar::cuanto_borrar(e.datos()?, &tipo, &id, restablecer).await
}

/// Borra un correo o un chat suelto (el servicio sigue andando).
#[tauri::command(rename_all = "snake_case")]
pub async fn borrar_suelto(e: Pedido<'_>, tipo: String, id: String) -> R<Cuanto> {
    datos::borrar::borrar_suelto(e.datos()?, &tipo, &id).await
}

/// Borra o restablece una cuenta de correo o un número entero: detiene el servicio (la lectura del correo y los
/// motores de WhatsApp se cierran y sueltan sus archivos), borra con una conexión propia y reabre la app. Si lo
/// escrito no es el nombre, no detiene nada.
#[tauri::command(rename_all = "snake_case")]
pub async fn borrar_cuenta(
    app: AppHandle,
    e: Pedido<'_>,
    tipo: String,
    id: String,
    restablecer: bool,
    confirmacion: String,
) -> R<Cuanto> {
    let d = e.datos()?;
    datos::borrar::confirma(d, &tipo, &id, restablecer, &confirmacion).await?;
    detener_servicio(&e).await;
    let hecho = datos::borrar::borrar_cuenta(d, &tipo, &id, restablecer, &confirmacion).await;
    if let Err(error) = &hecho {
        tracing::error!("No se pudo borrar o restablecer ({tipo}): {error}");
    }
    app.request_restart();
    hecho
}

#[tauri::command(rename_all = "snake_case")]
pub async fn espacio_whatsapp(e: Pedido<'_>) -> R<Vec<datos::espacio::DeTipo>> {
    datos::espacio::whatsapp_por_tipo(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub fn disco(e: Pedido<'_>) -> R<nucleo::disco::Disco> {
    Ok(datos::espacio::disco(e.datos()?))
}
