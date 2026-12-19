//! 0.4.4 voz: comandos de la voz de Claude (Sistema › Claude, «Voz de Claude», y las notas de voz en el chat y en la
//! cola). Lo que hacen está en `datos::voz_claude`, con sus pruebas.

use crate::Pedido;
use crate::datos::R;
use crate::datos::voz_claude::{self, Estado};
use tablero::envio::cola::voz::{Audio, EnCola};

#[tauri::command(rename_all = "snake_case")]
pub fn voz_claude_estado(e: Pedido<'_>) -> R<Estado> {
    Ok(voz_claude::estado(e.datos()?))
}

/// La voz y la velocidad escogidas (sin reabrir BuildDesk).
#[tauri::command(rename_all = "snake_case")]
pub fn voz_claude_guardar(e: Pedido<'_>, voz: u8, velocidad: f32) -> R<()> {
    voz_claude::guardar_voz(e.datos()?, voz, velocidad)
}

#[tauri::command(rename_all = "snake_case")]
pub fn voz_claude_bajar(e: Pedido<'_>) -> R<()> {
    voz_claude::bajar(e.datos()?);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn voz_claude_quitar(e: Pedido<'_>) -> R<u64> {
    voz_claude::quitar(e.datos()?)
}

/// «Escuchar»: la ruta (dentro de datos) de la frase de muestra con esa voz y velocidad.
#[tauri::command(rename_all = "snake_case")]
pub async fn voz_claude_escuchar(e: Pedido<'_>, voz: u8, velocidad: f32) -> R<String> {
    voz_claude::escuchar(e.datos()?, voz, velocidad).await
}

/// Prepara una nota de voz para un chat (no la manda).
#[tauri::command(rename_all = "snake_case")]
pub async fn voz_claude_preparar(e: Pedido<'_>, chat_id: String, texto: String) -> R<Audio> {
    voz_claude::preparar_audio(e.datos()?, &chat_id, &texto).await
}

/// Pone una nota preparada en la cola de envío, «Por salir».
#[tauri::command(rename_all = "snake_case")]
pub async fn voz_claude_mandar(e: Pedido<'_>, audio_id: String) -> R<String> {
    voz_claude::mandar_audio(e.datos()?, &audio_id).await
}

/// Las notas de voz en la cola (de un chat, o todas sin `chat_id`).
#[tauri::command(rename_all = "snake_case")]
pub async fn voz_claude_en_cola(e: Pedido<'_>, chat_id: Option<String>) -> R<Vec<EnCola>> {
    voz_claude::en_cola(e.datos()?, chat_id.as_deref()).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn voz_claude_cancelar(e: Pedido<'_>, id: String) -> R<()> {
    voz_claude::cancelar(e.datos()?, &id).await
}
