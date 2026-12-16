//! Comandos de la pantalla de la versión 2: el visor (paso 4.5e) y los audios a texto (paso 4.5f). Lo que hacen está
//! en `datos::visor`, con sus pruebas.

use crate::Pedido;
use crate::datos::{self, R};

/// El texto de un .txt o .csv para el visor (solo de los adjuntos y los archivos de WhatsApp).
#[tauri::command(rename_all = "snake_case")]
pub fn texto_archivo(e: Pedido<'_>, relativa: String) -> R<datos::visor::TextoArchivo> {
    datos::visor::texto_archivo(e.datos()?, &relativa)
}

/// Configuración → Audios a texto: si Whisper está junto al programa y cuántos audios van.
#[tauri::command(rename_all = "snake_case")]
pub async fn audios_a_texto(e: Pedido<'_>) -> R<datos::visor::EstadoAudios> {
    datos::visor::estado_audios(e.datos()?, tablero::whisper::ubicar().is_some()).await
}
