//! Comandos de la pantalla del paso 4.6e (ediciones y borrados que llegan por WhatsApp). Lo que hacen está en
//! `datos::ediciones`, con su prueba.

use crate::Pedido;
use crate::datos::{self, R};

/// Todas las versiones de un mensaje editado («editado» en el globo del chat).
#[tauri::command(rename_all = "snake_case")]
pub async fn versiones_mensaje(
    e: Pedido<'_>,
    mensaje_id: String,
) -> R<Vec<whatsapp::ediciones::Version>> {
    datos::ediciones::versiones_mensaje(e.datos()?, &mensaje_id).await
}
