//! Comandos de la pantalla de los pasos 4.5i (borrar) y 4.6a (espacio). Lo que hacen está en
//! `datos::{borrar, espacio}`, con sus pruebas.

use tablero::borrar::Cuanto;

use crate::Pedido;
use crate::datos::{self, R};

/// Lo que se borraría, para decirlo antes de confirmar. `tipo`: cuenta_correo, numero, correo o chat.
#[tauri::command(rename_all = "snake_case")]
pub async fn cuanto_borrar(e: Pedido<'_>, tipo: String, id: String, sin_numero: bool) -> R<Cuanto> {
    datos::borrar::cuanto_borrar(e.datos()?, &tipo, &id, sin_numero).await
}

/// Borra un correo o un chat suelto (el servicio sigue andando).
#[tauri::command(rename_all = "snake_case")]
pub async fn borrar_suelto(e: Pedido<'_>, tipo: String, id: String) -> R<Cuanto> {
    datos::borrar::borrar_suelto(e.datos()?, &tipo, &id).await
}

/// Lo que dice «Exportar todo» o «Cargar una copia» si se pide mientras se borra una cuenta.
pub const BORRANDO: &str = "Se está borrando una cuenta o un número";

/// Borra una cuenta de correo o un número entero sin reiniciar la app: el servicio para solo lo de esa cuenta,
/// borra y sigue (versión 3.1).
/// No va a la vez que la copia completa (`Estado::tomar`): en su pausa nadie escucha las órdenes y se borraría
/// directo mientras se copia la base.
#[tauri::command(rename_all = "snake_case")]
pub async fn borrar_cuenta(
    e: Pedido<'_>,
    tipo: String,
    id: String,
    sin_numero: bool,
    confirmacion: String,
) -> R<Cuanto> {
    let _turno = e.tomar(BORRANDO)?;
    let ordenes = e.ordenes.lock().unwrap().clone();
    datos::borrar::borrar_cuenta(
        e.datos()?,
        ordenes.as_ref(),
        &tipo,
        &id,
        sin_numero,
        &confirmacion,
    )
    .await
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
