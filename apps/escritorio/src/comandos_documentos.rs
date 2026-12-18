//! Comandos del visor de documentos (Word, Excel, PowerPoint, .zip y otros). Lo que hacen está en
//! `datos::documentos`, con sus pruebas.

use crate::Pedido;
use crate::datos::{self, R};
use datos::documentos::Documento;

/// Un archivo guardado (adjunto o de WhatsApp), listo para verlo dentro del Tablero.
#[tauri::command(rename_all = "snake_case")]
pub async fn ver_documento(e: Pedido<'_>, relativa: String) -> R<Documento> {
    datos::documentos::ver_documento(e.datos()?, &relativa).await
}

/// Versión 0.3.9: un PDF, video o audio de adentro de un .zip guardado, sacado a `datos\temporal\visor-zip`; su
/// ruta relativa, para el visor de siempre.
#[tauri::command(rename_all = "snake_case")]
pub async fn sacar_de_zip(e: Pedido<'_>, relativa: String, nombre: String) -> R<String> {
    datos::documentos::sacar_de_zip(e.datos()?, &relativa, &nombre).await
}

/// Un archivo de adentro de un .zip guardado, sin sacarlo a disco.
#[tauri::command(rename_all = "snake_case")]
pub async fn ver_en_zip(e: Pedido<'_>, relativa: String, nombre: String) -> R<Documento> {
    datos::documentos::ver_en_zip(e.datos()?, &relativa, &nombre).await
}
