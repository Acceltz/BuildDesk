//! Comandos de «Traer historial del celular por cable» (paso 4.6d, mitad «cable»). Lo que hacen está en
//! `datos::cable`, con sus pruebas.

use crate::Pedido;
use crate::datos::{self, R, cable::EstadoCable};

/// «Buscar el celular»: empieza a buscar (si no estaba) y dice cómo va. Es `async` para correr dentro de tokio
/// (la búsqueda sigue en una tarea aparte).
#[tauri::command(rename_all = "snake_case")]
pub async fn cable_buscar(e: Pedido<'_>) -> R<EstadoCable> {
    Ok(datos::cable::buscar(e.datos()?))
}

/// Cómo va (la pantalla pregunta cada segundo mientras el cajón está abierto).
#[tauri::command(rename_all = "snake_case")]
pub fn cable_estado() -> EstadoCable {
    datos::cable::estado()
}

/// «Desconectar» o «Dejar de buscar».
#[tauri::command(rename_all = "snake_case")]
pub fn cable_soltar() -> EstadoCable {
    datos::cable::soltar();
    datos::cable::estado()
}

/// «Revisar otra vez» si está la copia cifrada (después de hacer una copia nueva en WhatsApp).
#[tauri::command(rename_all = "snake_case")]
pub async fn cable_revisar() -> R<EstadoCable> {
    datos::cable::revisar_copia().await
}
