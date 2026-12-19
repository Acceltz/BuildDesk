//! 0.4.4 (agente «claude»): comandos de Claude con poder total. Lo que hacen está en `datos::claude_poder`, con sus
//! pruebas.

use crate::Pedido;
use crate::datos::{self, R};
use tablero::asistente::nuevo::{Conectado, Listo};
use tablero::asistente::progreso::EnCurso;
use tablero::envio::cola::de_claude::PorSalir;

#[tauri::command(rename_all = "snake_case")]
pub async fn acciones_directas(e: Pedido<'_>) -> R<Vec<datos::acciones::Accion>> {
    datos::claude_poder::hechas(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn claude_por_salir(e: Pedido<'_>) -> R<Vec<PorSalir>> {
    datos::claude_poder::por_salir(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn claude_cancelar_envio(e: Pedido<'_>, id: String) -> R<()> {
    datos::claude_poder::cancelar_envio(e.datos()?, &id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn agregar_agente(
    e: Pedido<'_>,
    tarea: String,
    etiqueta: Option<String>,
    chats: Vec<String>,
) -> R<String> {
    datos::claude_poder::agregar_agente(e.datos()?, &tarea, etiqueta.as_deref(), &chats).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn claude_progreso() -> R<Vec<EnCurso>> {
    Ok(datos::claude_poder::progreso())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn claude_listo(e: Pedido<'_>) -> R<Listo> {
    datos::claude_poder::listo(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn conectar_claude_desktop(e: Pedido<'_>) -> R<Conectado> {
    datos::claude_poder::conectar_desktop(e.datos()?).await
}
