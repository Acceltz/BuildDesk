//! Comandos de «Abrir la copia del celular» (paso 4.6d). Lo que hacen está en `datos::celular`, con sus pruebas.

use crate::Pedido;
use crate::datos::{self, R, celular};

/// «Escoger…»: la ventana de Windows para escoger la copia (`msgstore.db.crypt15`); devuelve su carpeta WhatsApp.
#[tauri::command(rename_all = "snake_case")]
pub async fn celular_elegir() -> R<Option<String>> {
    #[cfg(windows)]
    {
        let ruta = tauri::async_runtime::spawn_blocking(crate::elegir::copia_del_celular)
            .await
            .map_err(|e| e.to_string())?;
        Ok(ruta.map(|r| celular::carpeta_de(&r).display().to_string()))
    }
    #[cfg(not(windows))]
    Err("solo en Windows".into())
}

/// Abre la copia con la clave (la clave no se guarda en ningún lado), de la carpeta copiada a mano o, con `cable`,
/// del celular conectado por cable.
#[tauri::command(rename_all = "snake_case")]
pub async fn celular_abrir(
    e: Pedido<'_>,
    carpeta: String,
    cable: Option<bool>,
    clave: String,
    numero: Option<String>,
) -> R<celular::Vista> {
    let fuente = if cable == Some(true) {
        celular::Fuente::Cable
    } else {
        celular::Fuente::Carpeta(&carpeta)
    };
    celular::abrir(&celular::ESTADO, e.datos()?, fuente, clave, numero).await
}

/// Empieza a guardar los chats escogidos por detrás; cómo va se pregunta con `celular_avance`.
#[tauri::command(rename_all = "snake_case")]
pub async fn celular_traer(e: Pedido<'_>, chats: Vec<i64>) -> R<()> {
    let d: datos::Datos = e.datos()?.clone();
    let trabajo = celular::empezar(&celular::ESTADO).await?;
    tauri::async_runtime::spawn(async move {
        // El resultado (y el error, si lo hay) queda en el avance.
        let _ = celular::trabajar(&celular::ESTADO, &d, trabajo, chats).await;
    });
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn celular_avance() -> whatsapp::copia::Avance {
    celular::avance(&celular::ESTADO)
}

#[tauri::command(rename_all = "snake_case")]
pub fn celular_detener() {
    celular::detener(&celular::ESTADO);
}

#[tauri::command(rename_all = "snake_case")]
pub async fn celular_cerrar() -> R<()> {
    celular::cerrar(&celular::ESTADO).await
}
