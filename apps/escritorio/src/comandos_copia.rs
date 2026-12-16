//! Comandos de la copia completa (versión 3.1). Lo que hacen está en `datos::copia` y `tablero::copia`, con sus
//! pruebas.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::AppHandle;

use crate::datos::{self, R};
use crate::{Pedido, detener_servicio, vida};

/// Dónde guardar la copia (la ventana de Windows de «Guardar como»); `None` si canceló.
#[tauri::command(rename_all = "snake_case")]
pub async fn copia_destino() -> R<Option<String>> {
    #[cfg(windows)]
    {
        let nombre = datos::copia::nombre_sugerido();
        let ruta =
            tauri::async_runtime::spawn_blocking(move || crate::elegir::guardar_copia(&nombre))
                .await
                .map_err(|e| e.to_string())?;
        Ok(ruta.map(|r| r.display().to_string()))
    }
    #[cfg(not(windows))]
    Err("solo en Windows".into())
}

/// La copia que se quiere cargar (la ventana de Windows para escoger un archivo); `None` si canceló.
#[tauri::command(rename_all = "snake_case")]
pub async fn copia_elegir() -> R<Option<String>> {
    #[cfg(windows)]
    {
        let ruta = tauri::async_runtime::spawn_blocking(crate::elegir::copia_completa)
            .await
            .map_err(|e| e.to_string())?;
        Ok(ruta.map(|r| r.display().to_string()))
    }
    #[cfg(not(windows))]
    Err("solo en Windows".into())
}

#[tauri::command(rename_all = "snake_case")]
pub fn copia_avance() -> tablero::copia::VistaAvance {
    datos::copia::avance()
}

/// «Exportar todo (copia completa)»: copia los archivos con el servicio andando; para la base y las sesiones de
/// WhatsApp lo detiene un momento y, al terminar, el Tablero se vuelve a abrir (con lo que salió en un aviso).
#[tauri::command(rename_all = "snake_case")]
pub async fn copia_exportar(
    app: AppHandle,
    e: Pedido<'_>,
    destino: String,
) -> R<tablero::copia::Exportada> {
    let d = e.datos()?;
    let parado = AtomicBool::new(false);
    let (p, estado) = (&parado, &*e);
    let hecho = datos::copia::exportar(d, &destino, move || async move {
        p.store(true, Ordering::SeqCst);
        detener_servicio(estado).await;
    })
    .await;
    if parado.load(Ordering::SeqCst) {
        let texto = match &hecho {
            Ok(x) => format!(
                "Copia completa lista en {} ({} correos, {} chats, {} archivos). Este archivo trae sus sesiones de \
                 WhatsApp y las claves de sus correos: guárdelo como guarda sus claves.",
                x.archivo, x.manifiesto.correos, x.manifiesto.chats, x.manifiesto.archivos
            ),
            Err(error) => format!("No se pudo hacer la copia completa: {error}"),
        };
        if let Some(r) = &e.registro {
            vida::avisar_al_abrir(r, &texto);
        }
        app.request_restart();
    }
    hecho
}

#[tauri::command(rename_all = "snake_case")]
pub fn copia_revisar(ruta: String) -> R<tablero::copia::Vista> {
    datos::copia::revisar(&ruta)
}

/// «Cargar esta copia»: la arma al lado sin tocar nada (si falla, todo sigue igual y el Tablero no se cierra); si
/// quedó lista, detiene el servicio y el Tablero se vuelve a abrir con ella.
#[tauri::command(rename_all = "snake_case")]
pub async fn copia_cargar(app: AppHandle, e: Pedido<'_>, ruta: String) -> R<tablero::copia::Vista> {
    let vista = datos::copia::preparar(e.datos()?, &ruta).await?;
    detener_servicio(&e).await;
    app.request_restart();
    Ok(vista)
}
