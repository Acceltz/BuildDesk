//! Comandos de la pantalla del paso 4.6e, segunda parte (stickers, GIF, editar, borrar y reaccionar). Lo que hacen
//! está en `datos::stickers`, con sus pruebas. Todo lo que sale pasa por `tablero::envio` (APAGADO de fábrica).

use tablero::stickers::{Permitido, Propio, Reciente};
use whatsapp::motor::salida::PorMotor;

use crate::Pedido;
use crate::datos::{self, R};

macro_rules! salida {
    ($e:expr, $d:expr) => {
        PorMotor {
            pool: &$d.pool,
            org: &$d.config.organizacion.id,
            panel: &$e.motor,
        }
    };
}

#[tauri::command(rename_all = "snake_case")]
pub async fn stickers_recientes(e: Pedido<'_>) -> R<Vec<Reciente>> {
    datos::stickers::recientes(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn enviar_reciente(
    e: Pedido<'_>,
    chat_id: String,
    huella: String,
    desde: Option<String>,
) -> R<()> {
    let d = e.datos()?;
    datos::stickers::enviar_reciente(d, &salida!(e, d), &chat_id, &huella, desde.as_deref()).await
}

/// «Foto propia…»: la ventana de Windows para escoger una foto, un .gif o un video; `None` si canceló.
#[tauri::command(rename_all = "snake_case")]
pub async fn elegir_propio() -> R<Option<String>> {
    #[cfg(windows)]
    {
        let ruta = tauri::async_runtime::spawn_blocking(crate::elegir::foto_o_video)
            .await
            .map_err(|e| e.to_string())?;
        Ok(ruta.map(|r| r.display().to_string()))
    }
    #[cfg(not(windows))]
    Err("solo en Windows".into())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn revisar_propio(ruta: String) -> R<Propio> {
    datos::stickers::revisar_propio(&ruta).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn enviar_propio(
    e: Pedido<'_>,
    chat_id: String,
    ruta: String,
    como: String,
    desde: Option<String>,
) -> R<()> {
    let d = e.datos()?;
    datos::stickers::enviar_propio(d, &salida!(e, d), &chat_id, &ruta, &como, desde.as_deref())
        .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn editar_mensaje(e: Pedido<'_>, mensaje_id: String, texto: String) -> R<()> {
    let d = e.datos()?;
    datos::stickers::editar(d, &salida!(e, d), &mensaje_id, &texto).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn borrar_mensaje(e: Pedido<'_>, mensaje_id: String) -> R<()> {
    let d = e.datos()?;
    datos::stickers::borrar(d, &salida!(e, d), &mensaje_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reaccionar_mensaje(
    e: Pedido<'_>,
    mensaje_id: String,
    emoji: String,
    desde: Option<String>,
) -> R<()> {
    let d = e.datos()?;
    datos::stickers::reaccionar(d, &salida!(e, d), &mensaje_id, &emoji, desde.as_deref()).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn gifs_chat(e: Pedido<'_>, chat_id: String) -> R<Vec<String>> {
    datos::stickers::gifs_chat(e.datos()?, &chat_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn stickers_regla(e: Pedido<'_>, chat_id: String) -> R<Vec<Permitido>> {
    datos::stickers::permitidos(e.datos()?, &chat_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn permitir_sticker(
    e: Pedido<'_>,
    chat_id: String,
    huella: String,
    nombre: String,
) -> R<()> {
    datos::stickers::permitir(e.datos()?, &chat_id, &huella, &nombre).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn quitar_sticker(e: Pedido<'_>, chat_id: String, nombre: String) -> R<()> {
    datos::stickers::quitar(e.datos()?, &chat_id, &nombre).await
}
