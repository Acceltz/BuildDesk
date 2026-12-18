//! Versión 0.4.2 (paso 4.8): los comandos de la clave para abrir. Lo que hacen está en [`crate::clave`].
//! `clave_estado`, `clave_abrir` y `clave_con_windows` funcionan sin la clave ([`crate::clave::SIN_CLAVE`]); los
//! demás, como todo comando, solo con la clave escrita.

use tauri::{AppHandle, Manager};

use crate::Pedido;
use crate::clave::{self, Estado};
use crate::datos::{Datos, R};

/// La clave quedó escrita (o Windows confirmó): la pantalla de siempre puede abrir y ver las fotos y adjuntos.
fn abrir_pantalla(app: &AppHandle, d: &Datos) {
    clave::marcar_abierta();
    if let Err(e) = crate::permitir_archivos(app, d) {
        tracing::error!(
            "Clave: no se pudieron abrir las carpetas de fotos y adjuntos a la pantalla: {e}"
        );
    }
}

/// Al abrir la carpeta (antes de avisar «listo»): sin clave, o al reabrirse solo con la clave ya escrita, la
/// pantalla abre sin pedirla.
pub async fn al_abrir(app: &AppHandle, d: &Datos) {
    match clave::al_abrir(d).await {
        Ok(true) => abrir_pantalla(app, d),
        Ok(false) => {}
        // Si no se puede leer, se pide la clave (no se abre sin ella por un error).
        Err(e) => tracing::error!("Clave: no se pudo leer si hay clave: {e}"),
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn clave_estado(e: Pedido<'_>) -> R<Estado> {
    match e.datos.get() {
        None => Ok(match e.otra_cuenta.cuenta() {
            Some(cuenta) => Estado::en_otra_cuenta(cuenta),
            None => Estado::sin_datos(true, None),
        }),
        Some(Err(error)) => Ok(Estado::sin_datos(false, Some(error.clone()))),
        Some(Ok(d)) => clave::estado(d, clave::abierta()).await,
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn clave_abrir(app: AppHandle, e: Pedido<'_>, clave: String) -> R<()> {
    let d = e.datos()?;
    let escrita = zeroize::Zeroizing::new(clave);
    crate::clave::probar(d, &escrita).await?;
    abrir_pantalla(&app, d);
    Ok(())
}

/// «¿Olvidó la clave? Confirmar con Windows» (también en Sistema, para quitarla sin la de antes). Si Windows
/// confirma, abre y por un rato deja poner otra clave o quitarla sin la de antes.
#[tauri::command(rename_all = "snake_case")]
pub async fn clave_con_windows(app: AppHandle, e: Pedido<'_>) -> R<bool> {
    let d = e.datos()?;
    #[cfg(windows)]
    let si = {
        let ventana = app
            .get_webview_window("main")
            .and_then(|v| v.hwnd().ok())
            .map_or(0, |h| h.0 as isize);
        clave::recuperar(d, clave::con_windows::DeVerdad { ventana }).await?
    };
    #[cfg(not(windows))]
    let si = false;
    if si {
        clave::marcar_recuperada();
        abrir_pantalla(&app, d);
    }
    Ok(si)
}

/// Poner la clave o cambiarla (Sistema › Usuarios y permisos, o tras confirmar con Windows).
#[tauri::command(rename_all = "snake_case")]
pub async fn clave_poner(e: Pedido<'_>, nueva: String, actual: Option<String>) -> R<()> {
    let (nueva, actual) = (
        zeroize::Zeroizing::new(nueva),
        actual.map(zeroize::Zeroizing::new),
    );
    let recuperada = clave::tomar_recuperada();
    let r = clave::poner(
        e.datos()?,
        &nueva,
        actual.as_deref().map(|a| a.as_str()),
        recuperada.is_some(),
    )
    .await;
    if let (Err(_), Some(desde)) = (&r, recuperada) {
        // No se gastó: vale para intentar otra vez, con su hora de antes (n.º 781: un fallo no alarga los 10 minutos).
        clave::devolver_recuperada(desde);
    }
    r
}

#[tauri::command(rename_all = "snake_case")]
pub async fn clave_quitar(e: Pedido<'_>, actual: Option<String>) -> R<()> {
    let actual = actual.map(zeroize::Zeroizing::new);
    let recuperada = clave::tomar_recuperada();
    let r = clave::quitar(
        e.datos()?,
        actual.as_deref().map(|a| a.as_str()),
        recuperada.is_some(),
    )
    .await;
    if let (Err(_), Some(desde)) = (&r, recuperada) {
        clave::devolver_recuperada(desde);
    }
    r
}

/// 0.4.3: «Intentar de nuevo» cuando BuildDesk está abierto en la otra cuenta de Windows.
#[tauri::command(rename_all = "snake_case")]
pub async fn reintentar_abrir(e: Pedido<'_>) -> R<()> {
    e.otra_cuenta.reintentar();
    Ok(())
}

/// «Ahora no» a «Ponga una clave para abrir BuildDesk».
#[tauri::command(rename_all = "snake_case")]
pub async fn clave_ahora_no(e: Pedido<'_>) -> R<()> {
    clave::ahora_no(e.datos()?).await
}
