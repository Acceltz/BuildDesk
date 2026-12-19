//! Versión 0.4.3: los comandos del Claude conectado (Sistema › Claude y la franja al abrir), del panel de uso de
//! tokens (Sistema › Costos y plazos) y de la línea «Claude» del pie. Lo que hacen está en `datos::uso`, con sus
//! pruebas.

use crate::Pedido;
use crate::datos::{self, R};
use tablero::asistente::cuenta::Tarjeta;
use tablero::asistente::uso::Pie;

/// La tarjeta «Claude conectado» (y si hay que mostrar la franja «¿Reconectar?»).
#[tauri::command(rename_all = "snake_case")]
pub async fn claude_cuenta(e: Pedido<'_>) -> R<Tarjeta> {
    datos::uso::tarjeta(e.datos()?).await
}

/// El nombre propio de una cuenta de Claude («Claude de la oficina»); vacío lo quita.
#[tauri::command(rename_all = "snake_case")]
pub async fn claude_cuenta_nombre(e: Pedido<'_>, id: String, nombre: String) -> R<Tarjeta> {
    datos::uso::poner_nombre(e.datos()?, &id, &nombre).await
}

/// «Reconectar Claude».
#[tauri::command(rename_all = "snake_case")]
pub async fn claude_reconectar(e: Pedido<'_>) -> R<datos::uso::Reconectado> {
    datos::uso::reconectar(e.datos()?).await
}

/// El panel de uso de tokens de una cuenta de Claude (vacío: todas).
#[tauri::command(rename_all = "snake_case")]
pub async fn uso_claude(e: Pedido<'_>, cuenta: Option<String>) -> R<datos::uso::PanelVista> {
    datos::uso::panel(e.datos()?, cuenta).await
}

/// 0.4.4 historial: un mes de todo el historial de tokens («AAAA-MM»): sus días y quién gastó.
#[tauri::command(rename_all = "snake_case")]
pub async fn uso_claude_mes(
    e: Pedido<'_>,
    cuenta: Option<String>,
    mes: String,
) -> R<tablero::asistente::uso::DetalleMes> {
    datos::uso::mes(e.datos()?, cuenta, &mes).await
}

/// La línea «Claude» del pie del menú.
#[tauri::command(rename_all = "snake_case")]
pub async fn uso_claude_pie(e: Pedido<'_>) -> R<Pie> {
    datos::uso::pie(e.datos()?).await
}
