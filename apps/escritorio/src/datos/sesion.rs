//! «Volver a conectar» en una cuenta de correo (paso 4.4b, punto 3): la contraseña nueva (IMAP) o el código
//! de Microsoft, sin borrar la cuenta ni lo ya bajado.

use correo::alta;
use correo::microsoft::{CodigoDispositivo, GraphConfig};

use super::{Datos, R, texto};

/// `clave`: la contraseña nueva (cuentas IMAP); en las de Microsoft no se usa (se pide el código con `mostrar`).
pub async fn volver_a_entrar(
    d: &Datos,
    cuenta_id: &str,
    clave: Option<&str>,
    mostrar: impl FnOnce(&CodigoDispositivo),
) -> R<()> {
    let cuenta = correo::cuentas::lista(&d.pool, d.org())
        .await
        .map_err(texto)?
        .into_iter()
        .find(|c| c.id == cuenta_id)
        .ok_or("esa cuenta ya no está")?;
    if cuenta.proveedor == "microsoft" {
        let cfg = GraphConfig::de(&d.config.correo.microsoft).map_err(texto)?;
        alta::nueva_sesion_microsoft(&d.alta(), &cfg, &cuenta, mostrar).await
    } else {
        alta::nueva_clave_imap(&d.alta(), &cuenta, clave.unwrap_or_default()).await
    }
    .map_err(|e| correo::probar::explicar(&cuenta.proveedor, &e))
}

/// «Reintentar» los correos que no se pudieron bajar: la próxima revisión los vuelve a probar.
pub async fn reintentar_saltados(d: &Datos, cuenta_id: &str) -> R<()> {
    let cuenta = correo::cuentas::lista(&d.pool, d.org())
        .await
        .map_err(texto)?
        .into_iter()
        .find(|c| c.id == cuenta_id)
        .ok_or("esa cuenta ya no está")?;
    correo::cuentas::reintentar_saltados(&d.pool, d.org(), &cuenta)
        .await
        .map_err(texto)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    #[tokio::test]
    async fn sin_contrasena_o_sin_cuenta_lo_dice() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let config = Config::de_fabrica();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        let d = Datos {
            carpeta,
            config,
            pool,
        };
        assert!(
            volver_a_entrar(&d, "no-hay", Some("x"), |_| {})
                .await
                .is_err()
        );
        let c = correo::cuentas::agregar(
            &d.pool,
            d.org(),
            &correo::cuentas::Nueva {
                direccion: "obra@propia.example",
                proveedor: "imap",
                servidor: Some("127.0.0.1"),
                puerto: Some(1),
                usuario: None,
                contrato_id: None,
            },
        )
        .await
        .unwrap();
        let e = volver_a_entrar(&d, &c.id, Some("  "), |_| {})
            .await
            .unwrap_err();
        assert!(e.contains("contraseña"), "{e}");
        // La prueba completa contra un servidor de mentira está en crates/correo/tests/imap.rs.

        // Un correo que se dejó pasar se cuenta en la cuenta hasta «Reintentar».
        nucleo::base::auditar(
            &d.pool,
            d.org(),
            "correo",
            "correo_saltado",
            Some("obra@propia.example recibidos 22"),
        )
        .await
        .unwrap();
        let cuenta = |i: super::super::Inicio| i.cuentas.into_iter().next().unwrap();
        assert_eq!(cuenta(super::super::inicio(&d).await.unwrap()).saltados, 1);
        reintentar_saltados(&d, &c.id).await.unwrap();
        assert_eq!(cuenta(super::super::inicio(&d).await.unwrap()).saltados, 0);
    }
}
