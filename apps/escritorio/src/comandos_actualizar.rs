//! 0.4.2 actualizar (paso 4.9): los comandos de Sistema › General › Actualizaciones y del aviso «Hay una versión
//! nueva». Cada uno solo llama a `actualizar` (fácil de envolver en la revisión de «BuildDesk desbloqueado»).

use crate::actualizar;
use crate::datos::R;
use crate::{Pedido, cerrar};
use tauri::AppHandle;

/// Cómo van las actualizaciones: versión instalada, última revisión, modo y lo que está bajado y esperando.
#[tauri::command(rename_all = "snake_case")]
pub fn actualizar_estado(e: Pedido<'_>) -> R<actualizar::Vista> {
    Ok(actualizar::estado(e.datos()?))
}

/// «Buscar ahora».
#[tauri::command(rename_all = "snake_case")]
pub fn actualizar_buscar(e: Pedido<'_>) -> R<()> {
    e.datos()?;
    actualizar::buscar_ahora();
    Ok(())
}

/// «Se actualiza solo» o «Avisar y yo toco Actualizar» (sin reabrir BuildDesk).
#[tauri::command(rename_all = "snake_case")]
pub fn actualizar_modo(e: Pedido<'_>, modo: String) -> R<()> {
    actualizar::guardar_modo(e.datos()?, &modo)
}

/// «Actualizar»: si se puede (sin mensajes enviándose ni «¿Salió?» sin responder), BuildDesk se cierra en orden, pone
/// la versión nueva y se vuelve a abrir.
#[tauri::command(rename_all = "snake_case")]
pub async fn actualizar_ahora(app: AppHandle, e: Pedido<'_>) -> R<()> {
    let d = e.datos()?;
    actualizar::pedir_ahora(d).await?;
    // 0.4.2 clave: BuildDesk se reabre solo con la clave ya escrita; no la vuelve a pedir (como «Guardar y reabrir»).
    if let Err(error) = crate::clave::reabrir_sin_pedir(d).await {
        tracing::warn!("Clave: no se pudo anotar que se reabre sola: {error}");
    }
    crate::vida::anotar(
        "Actualizar: el usuario tocó «Actualizar»; BuildDesk se cierra, se actualiza y se reabre.",
    );
    tauri::async_runtime::spawn(cerrar(app));
    Ok(())
}
