//! 0.4.2 actualizar (paso 4.9): los comandos de Sistema › General › Actualizaciones y del aviso «Hay una versión
//! nueva». Cada uno solo llama a `actualizar` (fácil de envolver en la revisión de «BuildDesk desbloqueado»).

use crate::actualizar;
use crate::datos::R;
use crate::{Pedido, cerrar};
use tauri::{AppHandle, Manager};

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
    // N.º 772: solo el BuildDesk que se reabre, que recibe el valor en su variable.
    match crate::clave::reabrir_sin_pedir(d).await {
        Ok(valor) => actualizar::reabrir_con(valor),
        Err(error) => tracing::warn!("Clave: no se pudo anotar que se reabre sola: {error}"),
    }
    crate::vida::anotar(
        "Actualizar: el usuario tocó «Actualizar»; BuildDesk se cierra, se actualiza y se reabre.",
    );
    // N.º 771: el aviso ya dijo «No lo cierre»; la ventana se esconde mientras se cierra en orden, para que nadie la
    // cierre a medias (y si se cerrara igual, `cerrar` no se corta).
    for v in app.webview_windows().values() {
        let _ = v.hide();
    }
    tauri::async_runtime::spawn(cerrar(app));
    Ok(())
}

// ---- 0.4.3 actualizar
/// «Entendido»: en la tarjeta «BuildDesk se actualizó» de Hoy (`cambios`) o en el aviso de la vuelta atrás (`volvimos`).
#[tauri::command(rename_all = "snake_case")]
pub fn actualizar_entendido(e: Pedido<'_>, que: String) -> R<()> {
    actualizar::entendido(e.datos()?, &que)
}
// ---- fin 0.4.3 actualizar
