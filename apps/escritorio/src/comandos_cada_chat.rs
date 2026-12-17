//! Comandos de la versión 3.3 para cada chat: su foto de perfil y «Claude puede leer este chat». Lo que hacen está en
//! `datos::cada_chat`, con sus pruebas.

use std::collections::BTreeMap;

use crate::Pedido;
use crate::datos::{self, R};

/// Los chats con foto y su versión (la pantalla pide otra vez la foto solo si cambió).
#[tauri::command(rename_all = "snake_case")]
pub async fn fotos_chats(e: Pedido<'_>) -> R<BTreeMap<String, String>> {
    datos::cada_chat::fotos(e.datos()?).await
}

/// La foto de un chat como `data:image/jpeg;base64,…`, o nada.
#[tauri::command(rename_all = "snake_case")]
pub async fn foto_chat(e: Pedido<'_>, jid: String) -> R<Option<String>> {
    datos::cada_chat::foto(e.datos()?, &jid).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn claude_lee_chat(e: Pedido<'_>, chat_id: String, si: bool) -> R<u64> {
    datos::cada_chat::claude_lee(e.datos()?, &chat_id, si).await
}
