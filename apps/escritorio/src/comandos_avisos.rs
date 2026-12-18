//! Comandos de la versión 3.7: los archivos de WhatsApp (bajar solos, qué ocupa cada chat y borrarlos), los avisos de
//! Windows y el correo con formato. Lo que hacen está en `datos::archivos`, `datos::avisos` y `datos::correo_html`,
//! con sus pruebas.

use std::collections::HashMap;

use serde::Serialize;
use tauri::AppHandle;

use crate::Pedido;
use crate::datos::archivos::{Filtro, Libera, PorChat};
use crate::datos::correo_html::CorreoHtml;
use crate::datos::{self, R};

/// «Ver qué ocupa»: los archivos de cada chat.
#[tauri::command(rename_all = "snake_case")]
pub async fn archivos_por_chat(e: Pedido<'_>) -> R<PorChat> {
    datos::archivos::por_chat(e.datos()?).await
}

/// Cuánto se liberaría al borrar los archivos de un chat (para la confirmación).
#[tauri::command(rename_all = "snake_case")]
pub async fn archivos_cuanto_libera(e: Pedido<'_>, filtro: Filtro) -> R<Libera> {
    datos::archivos::cuanto_libera(e.datos()?, &filtro).await
}

/// «Borrar archivos de este chat».
#[tauri::command(rename_all = "snake_case")]
pub async fn archivos_borrar_de_chat(e: Pedido<'_>, filtro: Filtro) -> R<Libera> {
    datos::archivos::borrar_de_chat(e.datos()?, &filtro).await
}

/// Los ajustes de esta versión como están en config.toml ahora.
#[derive(Serialize)]
pub struct Ajustes {
    bajar_archivos: bool,
    avisos_whatsapp: String,
    avisos_correo: String,
}

#[tauri::command(rename_all = "snake_case")]
pub fn ajustes_avisos(e: Pedido<'_>) -> R<Ajustes> {
    let d = e.datos()?;
    let c =
        nucleo::config::Config::cargar(&d.carpeta.config()).unwrap_or_else(|_| d.config.clone());
    Ok(Ajustes {
        bajar_archivos: c.whatsapp.bajar_archivos,
        avisos_whatsapp: c.avisos.whatsapp,
        avisos_correo: c.avisos.correo,
    })
}

/// «Bajar archivos solos» general.
#[tauri::command(rename_all = "snake_case")]
pub async fn bajar_archivos_solos(e: Pedido<'_>, prendido: bool) -> R<()> {
    let d = e.datos()?;
    datos::archivos::poner_bajar_solos(d, prendido).await?;
    e.ahora.notify_one();
    Ok(())
}

/// «Bajar archivos solos» de un chat: «siempre», «nunca» o vacío («Como lo general»).
#[tauri::command(rename_all = "snake_case")]
pub async fn archivos_de_chat(e: Pedido<'_>, chat_id: String, modo: String) -> R<()> {
    datos::archivos::archivos_de_chat(e.datos()?, &chat_id, Some(&modo)).await?;
    e.ahora.notify_one();
    Ok(())
}

/// «Silenciar avisos» de un chat (o quitarlo).
#[tauri::command(rename_all = "snake_case")]
pub async fn silenciar_chat(e: Pedido<'_>, chat_id: String, si: bool) -> R<()> {
    datos::avisos::silenciar(e.datos()?, &chat_id, si).await
}

/// Sistema › Avisos.
#[tauri::command(rename_all = "snake_case")]
pub fn poner_avisos(e: Pedido<'_>, whatsapp: String, correo: String) -> R<()> {
    datos::avisos::poner_niveles(e.datos()?, &whatsapp, &correo)
}

/// 0.4.3: cómo está el interruptor «Avisos de Windows».
#[tauri::command(rename_all = "snake_case")]
pub fn avisos_windows(e: Pedido<'_>) -> R<datos::avisos::AvisosWindows> {
    Ok(datos::avisos::avisos_windows(e.datos()?))
}

/// 0.4.3: el interruptor «Avisos de Windows» y «Silenciar por…» (`por`: «hora», «manana» o «siempre»).
#[tauri::command(rename_all = "snake_case")]
pub fn poner_avisos_windows(
    e: Pedido<'_>,
    prendidos: bool,
    por: Option<String>,
) -> R<datos::avisos::AvisosWindows> {
    datos::avisos::poner_avisos_windows(e.datos()?, prendidos, por.as_deref())
}

/// «Probar un aviso»: devuelve si llevaba una foto de perfil.
#[tauri::command(rename_all = "snake_case")]
pub async fn probar_aviso(app: AppHandle, e: Pedido<'_>) -> R<bool> {
    crate::avisar::probar(&app, e.datos()?).await
}

/// La pantalla dice qué chat tiene abierto (para no avisar lo que el usuario ya está viendo).
#[tauri::command(rename_all = "snake_case")]
pub fn chat_abierto(chat_id: Option<String>) {
    crate::avisar::chat_abierto(chat_id);
}

/// De cada remitente de la lista de correos que tiene foto (por su ficha de Personas), el chat de esa foto.
#[tauri::command(rename_all = "snake_case")]
pub async fn fotos_remitentes(e: Pedido<'_>, correos: Vec<String>) -> R<HashMap<String, String>> {
    datos::avisos::fotos_remitentes(e.datos()?, &correos).await
}

/// El correo con formato, limpio, para el marco aislado.
#[tauri::command(rename_all = "snake_case")]
pub async fn correo_html(e: Pedido<'_>, id: String, esta_vez: bool) -> R<CorreoHtml> {
    datos::correo_html::correo_html(e.datos()?, &id, esta_vez).await
}

/// «Mostrar imágenes de este remitente» (o dejar de).
#[tauri::command(rename_all = "snake_case")]
pub async fn permitir_imagenes(e: Pedido<'_>, remitente: String, si: bool) -> R<()> {
    datos::correo_html::permitir_imagenes(e.datos()?, &remitente, si).await
}
