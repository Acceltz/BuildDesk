//! Paso 4.5b: volver a vincular un número de WhatsApp sin quitarlo (lo guardado se queda), volver a conectarlo,
//! o vincularlo con el código de 8 letras en vez del QR.

use whatsapp::motor::Panel;

use crate::datos::{Datos, R};

/// «Volver a vincular» (`borrar`: se borra solo la sesión de ese número y sale un QR nuevo en la misma pantalla) o
/// «Volver a conectar» (la misma sesión). El servicio lo hace en segundos.
pub async fn reiniciar_numero(d: &Datos, panel: &Panel, id: &str, borrar: bool) -> R<()> {
    let numeros = whatsapp::cuentas::lista(&d.pool, &d.config.organizacion.id)
        .await
        .map_err(|e| e.to_string())?;
    if !numeros.iter().any(|n| n.id == id) {
        return Err("ese número ya no está en BuildDesk".into());
    }
    panel.pedir_reinicio(id, borrar);
    Ok(())
}

/// El código de 8 letras para «Vincular con el número de teléfono», como lo muestra WhatsApp (ABCD-EFGH), y los
/// segundos que sirve (0.4.5: la pantalla dice cuánto le queda y ofrece «Pedir otro»).
pub async fn codigo_numero(panel: &Panel, id: &str, telefono: &str) -> R<whatsapp::motor::Codigo> {
    let c = whatsapp::motor::pedir_codigo(panel, id, telefono)
        .await
        .map_err(|e| e.to_string())?;
    let codigo = match (c.codigo.get(..4), c.codigo.get(4..)) {
        (Some(a), Some(b)) if c.codigo.len() == 8 => format!("{a}-{b}"),
        _ => c.codigo,
    };
    Ok(whatsapp::motor::Codigo { codigo, ..c })
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    #[tokio::test]
    async fn volver_a_vincular_y_el_codigo_sin_tocar_whatsapp() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let config = Config::de_fabrica();
        let pool = nucleo::base::abrir(&carpeta.base()).await.unwrap();
        nucleo::base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        let d = Datos {
            carpeta,
            config,
            pool,
        };
        let id = whatsapp::cuentas::agregar(&d.pool, &d.config.organizacion.id, "Obra")
            .await
            .unwrap();
        let panel = Panel::default();
        assert!(reiniciar_numero(&d, &panel, "otro", true).await.is_err());
        reiniciar_numero(&d, &panel, &id, true).await.unwrap();
        let s = panel.tablilla(&id).situacion();
        assert_eq!(s.fase, "arrancando");
        assert!(s.detalle.unwrap().contains("sesión vieja"));
        assert_eq!(panel.tomar_pedidos().get(&id), Some(&true));
        // Nada sale a WhatsApp en una prueba: un número mal escrito o sin QR en pantalla se dice antes.
        let mal = codigo_numero(&panel, &id, "300 abc").await.unwrap_err();
        assert!(mal.contains("indicativo"), "{mal}");
        let sin_qr = codigo_numero(&panel, &id, "+57 300 000 0001")
            .await
            .unwrap_err();
        assert!(sin_qr.contains("código QR"), "{sin_qr}");
    }
}
