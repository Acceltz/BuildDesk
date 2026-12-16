//! Comandos de la pantalla de los pasos 4.5i (borrar o restablecer) y 4.6a (espacio). Lo que hacen está en
//! `datos::{borrar, espacio}`, con sus pruebas.

use tablero::borrar::Cuanto;
use tauri::AppHandle;

use crate::datos::{self, R};
use crate::{Pedido, detener_servicio, vida};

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
/// escrito no es el nombre o no cabe el respaldo de antes, no detiene nada. Si algo falla después de detenerlo, la
/// app igual se reabre (nunca queda sin servicio) y el error se muestra al abrir.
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
        if let Some(r) = &e.registro {
            vida::avisar_al_abrir(
                r,
                &format!(
                    "No se pudo {} la cuenta o el número: {error}",
                    if restablecer { "restablecer" } else { "borrar" }
                ),
            );
        }
    }
    app.request_restart();
    hecho
}

#[tauri::command(rename_all = "snake_case")]
pub async fn espacio_whatsapp(e: Pedido<'_>) -> R<Vec<datos::espacio::DeTipo>> {
    datos::espacio::whatsapp_por_tipo(e.datos()?).await
}

/// Fuera del hilo de la ventana: con los datos en un disco de red o uno que se duerme, mirar el espacio puede tardar.
#[tauri::command(rename_all = "snake_case")]
pub async fn disco(e: Pedido<'_>) -> R<nucleo::disco::Disco> {
    let d = e.datos()?.clone();
    tauri::async_runtime::spawn_blocking(move || datos::espacio::disco(&d))
        .await
        .map_err(|e| e.to_string())
}
