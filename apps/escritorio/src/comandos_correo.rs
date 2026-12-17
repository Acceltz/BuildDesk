//! Comandos de la pantalla de la versión 1 (correo, respaldos y chats propuestos). Lo que hacen está en
//! `datos::{respaldos, propuestos, sesion}`, con sus pruebas.

use tauri::{AppHandle, Emitter};

use crate::datos::{self, R};
use crate::{CodigoMicrosoft, Pedido, detener_servicio};

#[tauri::command(rename_all = "snake_case")]
pub fn respaldos(e: Pedido<'_>) -> R<Vec<nucleo::respaldo::Copia>> {
    datos::respaldos::respaldos(e.datos()?)
}

/// «Recuperar este»: detiene el servicio (suelta la base), pone el respaldo y reabre la app. Si algo falla, la base
/// de antes queda como estaba y la app igual se reabre (nunca queda sin servicio).
#[tauri::command(rename_all = "snake_case")]
pub async fn recuperar_respaldo(app: AppHandle, e: Pedido<'_>, nombre: String) -> R<()> {
    let d = e.datos()?;
    detener_servicio(&e).await;
    let hecho = datos::respaldos::recuperar_respaldo(d, &nombre).await;
    if let Err(error) = &hecho {
        tracing::error!("No se pudo recuperar el respaldo {nombre}: {error}");
    }
    app.request_restart();
    hecho.map(drop)
}

/// «Borrar» un respaldo (para liberar espacio). Revisa el más reciente, así que va fuera del hilo de la ventana.
#[tauri::command(rename_all = "snake_case")]
pub async fn borrar_respaldo(
    e: Pedido<'_>,
    nombre: String,
    aun_asi: Option<bool>,
) -> R<datos::respaldos::Borrado> {
    datos::respaldos::borrar_respaldo(e.datos()?, &nombre, aun_asi.unwrap_or(false)).await
}

#[tauri::command(rename_all = "snake_case")]
pub fn copia_externa(e: Pedido<'_>) -> R<datos::respaldos::CopiaExterna> {
    Ok(datos::respaldos::copia_externa(e.datos()?))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn copiar_ahora(e: Pedido<'_>, carpeta: String) -> R<nucleo::respaldo::Copiado> {
    datos::respaldos::copiar_ahora(e.datos()?, &carpeta).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn chats_propuestos(e: Pedido<'_>) -> R<Vec<datos::propuestos::ChatPropuesto>> {
    datos::propuestos::chats_propuestos(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn responder_propuesto(e: Pedido<'_>, canal_id: String, respuesta: String) -> R<()> {
    datos::propuestos::responder_propuesto(e.datos()?, &canal_id, &respuesta).await
}

/// «Reintentar» los correos que no se pudieron bajar; la revisión empieza ya.
#[tauri::command(rename_all = "snake_case")]
pub async fn reintentar_saltados(e: Pedido<'_>, cuenta_id: String) -> R<()> {
    datos::sesion::reintentar_saltados(e.datos()?, &cuenta_id).await?;
    e.ahora.notify_one();
    Ok(())
}

/// «Volver a iniciar sesión»: con la contraseña nueva, o con el código de Microsoft (evento `codigo-microsoft`).
#[tauri::command(rename_all = "snake_case")]
pub async fn volver_a_entrar(
    app: AppHandle,
    e: Pedido<'_>,
    cuenta_id: String,
    clave: Option<String>,
) -> R<()> {
    datos::sesion::volver_a_entrar(e.datos()?, &cuenta_id, clave.as_deref(), |c| {
        let _ = app.emit(
            "codigo-microsoft",
            CodigoMicrosoft {
                pagina: c.verification_uri.clone(),
                codigo: c.user_code.clone(),
            },
        );
    })
    .await?;
    // Con la clave nueva, que lea ya.
    e.ahora.notify_one();
    Ok(())
}
