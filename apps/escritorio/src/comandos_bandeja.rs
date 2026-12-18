//! Versión 0.4.0: los comandos de Correo › Bandeja y de Sistema › Registro (antes Auditoría). Lo que hacen está en `datos::bandeja` y
//! `datos::auditoria`, con sus pruebas.

use crate::Pedido;
use crate::datos::R;
use crate::datos::auditoria::{self, LineaAuditoria};
use crate::datos::bandeja::{self, Bandeja, FiltroBandeja};

#[tauri::command(rename_all = "snake_case")]
pub async fn bandeja(e: Pedido<'_>, filtro: FiltroBandeja) -> R<Bandeja> {
    bandeja::bandeja(e.datos()?, filtro).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn auditoria(e: Pedido<'_>, limite: Option<i64>) -> R<Vec<LineaAuditoria>> {
    auditoria::auditoria(e.datos()?, limite).await
}
