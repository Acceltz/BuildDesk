//! Comandos de la pantalla de los pasos 4.7a (PDF de un chat) y 4.7b (resumen del día de Claude). Lo que hacen está
//! en `datos::{evidencia, resumen}`, con sus pruebas.

use crate::Pedido;
use crate::datos::{self, R};

#[tauri::command(rename_all = "snake_case")]
pub async fn pdf_chat(
    e: Pedido<'_>,
    chat_id: String,
    desde: Option<String>,
    hasta: Option<String>,
) -> R<tablero::evidencia::Evidencia> {
    datos::evidencia::pdf_chat(e.datos()?, &chat_id, desde.as_deref(), hasta.as_deref()).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn resumen_dia(
    e: Pedido<'_>,
    dia: Option<String>,
) -> R<tablero::asistente::resumen::Vista> {
    datos::resumen::resumen_dia(e.datos()?, dia.as_deref()).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn actualizar_resumen(e: Pedido<'_>) -> R<tablero::asistente::resumen::Vista> {
    datos::resumen::actualizar_resumen(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn correo_del_resumen(e: Pedido<'_>, id: String) -> R<correo::consultas::FilaCorreo> {
    datos::resumen::correo_del_resumen(e.datos()?, &id).await
}

/// Versión 3.6: «Ya está» en «Hoy» y Terminado, Archivado o Pendiente (deshacer) en cada punto del resumen.
#[tauri::command(rename_all = "snake_case")]
pub async fn estado_fuente(
    e: Pedido<'_>,
    objeto_tipo: String,
    objeto_id: String,
    estado: Option<String>,
) -> R<()> {
    datos::resumen::estado_fuente(e.datos()?, &objeto_tipo, &objeto_id, estado.as_deref()).await
}
