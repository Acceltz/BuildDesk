//! Versión 0.4.0: los comandos de Hoy (la tabla de pendientes) y de Contratos (el registro). Lo que hacen está en
//! `datos::{hoy, registro}`, con sus pruebas.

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
