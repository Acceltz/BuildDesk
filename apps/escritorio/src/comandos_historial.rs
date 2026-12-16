//! Comandos de la pantalla del paso 4.6b («Traer 1 año más de historial» en un chat). Lo que hacen está en
//! `datos::historial`, con sus pruebas.

use crate::Pedido;
use crate::datos::{self, R};
use whatsapp::motor::historial::Vista;

#[tauri::command(rename_all = "snake_case")]
pub async fn historial_anio(e: Pedido<'_>, chat_id: String) -> R<Option<Vista>> {
    datos::historial::historial_anio(e.datos()?, &chat_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn traer_anio(e: Pedido<'_>, chat_id: String) -> R<Vista> {
    datos::historial::traer_anio(e.datos()?, &e.motor, &chat_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn detener_anio(e: Pedido<'_>, chat_id: String) -> R<()> {
    datos::historial::detener_anio(e.datos()?, &chat_id).await
}
