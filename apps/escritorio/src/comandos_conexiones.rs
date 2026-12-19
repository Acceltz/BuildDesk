//! 0.4.5 (conexión): comandos de Sistema › Cuentas › Conexiones. Lo que hacen está en `datos::conexiones`, con sus
//! pruebas.

use crate::Pedido;
use crate::datos::{self, R};

/// «Probar» una cuenta de correo. Si entra y estaba con error, la revisión empieza ya.
#[tauri::command(rename_all = "snake_case")]
pub async fn probar_correo(e: Pedido<'_>, cuenta_id: String) -> R<correo::probar::Probado> {
    let (p, despertar) = datos::conexiones::probar_correo(e.datos()?, &cuenta_id).await?;
    if despertar {
        e.ahora.notify_one();
    }
    Ok(p)
}
