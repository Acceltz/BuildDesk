//! 0.4.5 (conexión): lo que pide Sistema › Cuentas › Conexiones y la bienvenida. El estado de WhatsApp y de Claude ya
//! lo dan `motor_whatsapp` y `claude_listo`; aquí solo «Probar» el correo de verdad (`correo::probar`).

use super::{Datos, R, texto};
use correo::microsoft::GraphConfig;
use correo::probar::Probado;

/// «Probar» una cuenta de correo: entra a leer (y en Gmail y hosting al servidor de salida) y sale, sin bajar ni
/// enviar nada. No cambia el estado de la cuenta.
pub async fn probar_correo(d: &Datos, cuenta_id: &str) -> R<(Probado, bool)> {
    let cuenta = correo::cuentas::lista(&d.pool, d.org())
        .await
        .map_err(texto)?
        .into_iter()
        .find(|c| c.id == cuenta_id)
        .ok_or("esa cuenta ya no está")?;
    let graph = GraphConfig::de(&d.config.correo.microsoft);
    let p = correo::probar::cuenta(&cuenta, &d.carpeta, graph).await;
    // Entra bien y estaba con error: que la revisión siga ya (quien llama la despierta).
    let despertar = p.leer.is_none() && cuenta.estado == "error";
    Ok((p, despertar))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[tokio::test]
    async fn probar_una_cuenta_sin_clave_dice_que_hacer_sin_conectarse() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(tmp.path(), |_| {}).await;
        assert!(probar_correo(&d, "otra").await.is_err());
        let c = correo::cuentas::agregar(
            &d.pool,
            d.org(),
            &correo::cuentas::Nueva {
                direccion: "obra@propia.example",
                proveedor: "imap",
                // Nadie escucha aquí: si intentara conectarse, el error sería otro.
                servidor: Some("127.0.0.1"),
                puerto: Some(9),
                usuario: None,
                contrato_id: None,
            },
        )
        .await
        .unwrap();
        let (p, despertar) = probar_correo(&d, &c.id).await.unwrap();
        assert!(p.leer.unwrap().contains("Volver a conectar"));
        assert!(!p.enviar_probado && !despertar);
    }
}
