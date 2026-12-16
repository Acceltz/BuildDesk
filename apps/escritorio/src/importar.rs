//! Comandos de «Importar chat exportado» (paso 4.6c). Lo que hacen está en `datos::importar`, con sus pruebas.

use crate::Pedido;
use crate::datos::{self, R};

/// «Escoger archivo…»: la ventana de Windows para escoger el .txt o .zip; `None` si canceló.
#[tauri::command(rename_all = "snake_case")]
pub async fn importar_elegir() -> R<Option<String>> {
    #[cfg(windows)]
    {
        let ruta = tauri::async_runtime::spawn_blocking(crate::elegir::archivo_exportado)
            .await
            .map_err(|e| e.to_string())?;
        Ok(ruta.map(|r| r.display().to_string()))
    }
    #[cfg(not(windows))]
    Err("solo en Windows".into())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn importar_revisar(
    e: Pedido<'_>,
    ruta: String,
    orden: Option<whatsapp::exportado::Orden>,
) -> R<whatsapp::importar::Vista> {
    datos::importar::revisar_exportado(e.datos()?, &ruta, orden).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn importar_chat(
    e: Pedido<'_>,
    pedido: whatsapp::importar::Pedido,
) -> R<whatsapp::importar::Hecho> {
    datos::importar::importar_exportado(e.datos()?, pedido).await
}
