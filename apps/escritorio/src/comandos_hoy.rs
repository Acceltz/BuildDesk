//! Versión 0.4.0: los comandos de Hoy (la tabla de pendientes) y de Contratos (el registro). Lo que hacen está en
//! `datos::{hoy, registro}`, con sus pruebas. 0.4.4 hoy: Descartar en Hoy y el nivel de un remitente
//! (`datos::nivel`).

use crate::Pedido;
use crate::datos::{self, R};

#[tauri::command(rename_all = "snake_case")]
pub async fn hoy_tabla(e: Pedido<'_>) -> R<datos::hoy::HoyTabla> {
    datos::hoy::hoy_tabla(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn registro_contratos(e: Pedido<'_>) -> R<Vec<datos::registro::FilaRegistro>> {
    datos::registro::registro_contratos(e.datos()?).await
}

/// 0.4.1: la empresa de un contrato desde su ficha (vacío la quita).
#[tauri::command(rename_all = "snake_case")]
pub async fn poner_empresa(e: Pedido<'_>, codigo: String, nombre: String) -> R<()> {
    datos::registro::poner_empresa(e.datos()?, &codigo, &nombre).await
}

// ---------------------------------------------------------------- 0.4.4 hoy

/// «Descartar» una fila de Hoy (un correo o un chat): sale de Hoy sin contar como hecha.
#[tauri::command(rename_all = "snake_case")]
pub async fn hoy_descartar(e: Pedido<'_>, objeto_tipo: String, objeto_id: String) -> R<()> {
    datos::hoy::descartar(e.datos()?, &objeto_tipo, &objeto_id).await
}

/// «Deshacer» o «Devolver a Hoy».
#[tauri::command(rename_all = "snake_case")]
pub async fn hoy_deshacer_descarte(
    e: Pedido<'_>,
    objeto_tipo: String,
    objeto_id: String,
) -> R<bool> {
    datos::hoy::deshacer_descarte(e.datos()?, &objeto_tipo, &objeto_id).await
}

/// «Nivel de este remitente»: P1 a P4, o vacío para «Como lo decida BuildDesk».
#[tauri::command(rename_all = "snake_case")]
pub async fn nivel_remitente(
    e: Pedido<'_>,
    remitente: String,
    nivel: Option<String>,
) -> R<datos::nivel::CambioNivel> {
    datos::nivel::nivel_remitente(e.datos()?, &remitente, nivel.as_deref()).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn deshacer_nivel(e: Pedido<'_>, cambio: datos::nivel::CambioNivel) -> R<u64> {
    datos::nivel::deshacer_nivel(e.datos()?, &cambio).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn remitentes_con_nivel(e: Pedido<'_>) -> R<Vec<datos::nivel::RemitenteConNivel>> {
    datos::nivel::remitentes_con_nivel(e.datos()?).await
}
