//! Versión 3.9: comandos de las acciones que el orquestador le pide al usuario (las tarjetas con «Sí, hazlo» y «No»
//! y «Hecho por Claude»). Lo que hacen está en `datos::acciones`, con sus pruebas.

use crate::Pedido;
use crate::datos::R;
use crate::datos::acciones::{self, Accion};

#[tauri::command(rename_all = "snake_case")]
pub async fn acciones_pendientes(e: Pedido<'_>) -> R<Vec<Accion>> {
    acciones::pendientes(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn acciones_hechas(e: Pedido<'_>) -> R<Vec<Accion>> {
    acciones::hechas(e.datos()?).await
}

/// «Sí, hazlo» (`si = true`) o «No».
#[tauri::command(rename_all = "snake_case")]
pub async fn accion_responder(e: Pedido<'_>, id: String, si: bool) -> R<Accion> {
    let a = acciones::responder(e.datos()?, &id, si).await;
    // Lo de los archivos (bajar solos, borrar) lo nota el servicio ya, como desde la pantalla.
    e.ahora.notify_one();
    a
}

/// «Sí a todas»: solo las tarjetas que se pintaron (`ids`), no una que llegó después.
#[tauri::command(rename_all = "snake_case")]
pub async fn acciones_responder_todas(e: Pedido<'_>, ids: Vec<String>) -> R<Vec<Accion>> {
    let a = acciones::responder_todas(e.datos()?, &ids).await;
    e.ahora.notify_one();
    a
}

#[tauri::command(rename_all = "snake_case")]
pub async fn accion_deshacer(e: Pedido<'_>, id: String) -> R<Accion> {
    let a = acciones::deshacer(e.datos()?, &id).await;
    e.ahora.notify_one();
    a
}
