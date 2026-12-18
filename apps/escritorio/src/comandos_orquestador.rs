//! Versión 3.7: comandos de la sección Claude como vista del orquestador (lista de conversaciones, agentes) y de Por
//! clasificar por correo. Lo que hacen está en `datos::orquestador`, con sus pruebas.

use crate::Pedido;
use crate::datos::R;
use crate::datos::orquestador::{self as o, Abierta, Lista, PorCorreo};
use tablero::asistente::clasificar::Hecho;

#[tauri::command(rename_all = "snake_case")]
pub async fn orquestador_lista(e: Pedido<'_>) -> R<Lista> {
    o::lista(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn orquestador_abrir(e: Pedido<'_>, clave: String) -> R<Abierta> {
    o::abrir(e.datos()?, &clave).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn orquestador_archivar(e: Pedido<'_>, clave: String, archivar: bool) -> R<String> {
    o::archivar(e.datos()?, &clave, archivar).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn agente_escribir(e: Pedido<'_>, id: String, texto: String) -> R<()> {
    o::escribir_agente(e.datos()?, &id, &texto).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn agente_detener(e: Pedido<'_>, id: String) -> R<()> {
    o::detener(e.datos()?, &id).await
}

/// N.º 481: «Borrar» un agente terminado, detenido, que falló o archivado.
#[tauri::command(rename_all = "snake_case")]
pub async fn agente_borrar(e: Pedido<'_>, id: String) -> R<()> {
    o::borrar_agente(e.datos()?, &id).await
}

/// «Abrir en terminal» de un agente (la ventana pedida con el botón).
#[tauri::command(rename_all = "snake_case")]
pub async fn agente_terminal(e: Pedido<'_>, id: String) -> R<()> {
    o::abrir_terminal_agente(e.datos()?, &id).await
}

/// Sistema › Claude: los modelos que se pueden escoger (los de Rust; la pantalla pone sus nombres).
#[tauri::command(rename_all = "snake_case")]
pub fn modelos_claude() -> Vec<&'static str> {
    o::modelos_claude()
}

/// Sistema › Claude: el modelo de cada uso (sin reabrir BuildDesk).
#[tauri::command(rename_all = "snake_case")]
pub fn guardar_modelos(e: Pedido<'_>, modelos: nucleo::config::Modelos) -> R<()> {
    o::guardar_modelos(e.datos()?, modelos)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn clasificar_por_correo(e: Pedido<'_>) -> R<Vec<PorCorreo>> {
    o::por_correo(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn clasificar_contrato(
    e: Pedido<'_>,
    id: String,
    codigo: Option<String>,
    aprender: bool,
) -> R<usize> {
    o::contrato_de_correo(e.datos()?, &id, codigo.as_deref(), aprender).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn clasificar_con_claude(e: Pedido<'_>) -> R<Hecho> {
    o::clasificar_con_claude(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn clasificar_aceptar_todas(e: Pedido<'_>) -> R<(usize, usize)> {
    o::aceptar_todas(e.datos()?).await
}
