//! Paso 4.5b y 0.4.5 (conexión): «Vincular con el número de teléfono», como camino igual al QR. Mientras el número
//! muestra su QR, WhatsApp da un código de 8 letras que se escribe en el celular (Dispositivos vinculados → Vincular
//! un dispositivo → Vincular con el número de teléfono). Solo cuando el usuario lo toca; nunca solo.
//!
//! El código vence (la biblioteca dice cuánto: unos 3 minutos) y cada toque de «Pedir el código» o «Pedir otro» deja
//! sin valor el de antes. WhatsApp contesta `bad-request` también cuando se piden demasiados seguidos (lo frena por
//! número): ese caso dice «espere unos minutos», no «número malo».

use std::time::Duration;

use serde::Serialize;
use tracing::info;
use whatsapp_rust::pair_code::{PairCodeError, PairCodeOptions, PairCodeRejection, PairError};
use whatsapp_rust::request::IqError;
use whatsapp_rust::wacore::pair_code::PairCodeUtils;

use super::Panel;
use crate::{Error, Resultado};

/// El código para escribir en el celular y cuánto le queda.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Codigo {
    /// Las 8 letras, como las da WhatsApp (sin guion).
    pub codigo: String,
    /// Segundos que sirve desde ahora (lo dice la biblioteca).
    pub segundos: u64,
}

const NUMERO_MAL: &str = "escriba el número del celular con el indicativo del país (57 en Colombia), por ejemplo 57 300 123 4567";

/// El número del celular, solo los dígitos (con el indicativo del país). Se revisa antes de pedir nada a WhatsApp.
pub fn digitos(telefono: &str) -> Resultado<String> {
    let digitos: String = telefono.chars().filter(char::is_ascii_digit).collect();
    let raro = telefono
        .chars()
        .any(|c| !(c.is_ascii_digit() || " +-()".contains(c)));
    if raro || !(10..=15).contains(&digitos.len()) || digitos.starts_with('0') {
        return Err(Error::Datos(NUMERO_MAL.into()));
    }
    Ok(digitos)
}

/// Pide el código. `telefono`: el del celular que se vincula, con el indicativo del país.
pub async fn pedir_codigo(panel: &Panel, cuenta_id: &str, telefono: &str) -> Resultado<Codigo> {
    let digitos = digitos(telefono)?;
    let cliente = panel
        .tablilla(cuenta_id)
        .vinculando
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or_else(|| {
            Error::Canal(
                "espere a que este número muestre su código QR y vuelva a intentarlo".into(),
            )
        })?;
    // Cada pedido es un toque del usuario («Pedir el código» o «Pedir otro»): el de antes deja de servir (si no, la
    // biblioteca no da otro mientras el primero no vence).
    cliente.cancel_pair_code().await;
    let codigo = cliente
        .pair_with_code(PairCodeOptions {
            phone_number: digitos,
            ..Default::default()
        })
        .await
        .map_err(|e| explicar(falla(&e)))?;
    info!("WhatsApp: se pidió un código para vincular un número");
    Ok(Codigo {
        codigo,
        segundos: PairCodeUtils::code_validity().as_secs(),
    })
}

/// Por qué no salió el código, en lo que importa para decirlo.
#[derive(Debug)]
enum Falla {
    /// El número no sirve (lo dice la biblioteca antes de pedir).
    Numero,
    /// WhatsApp lo rechazó: cómo y cuánto pide esperar (casi nunca lo dice).
    Rechazo(Option<PairCodeRejection>, Option<Duration>),
    /// Se cortó la conexión o no contestó.
    SinConexion,
    Otra(String),
}

fn falla(e: &PairError) -> Falla {
    match e {
        PairError::PairCode(
            PairCodeError::PhoneNumberRequired
            | PairCodeError::PhoneNumberTooShort
            | PairCodeError::PhoneNumberNotInternational,
        ) => Falla::Numero,
        PairError::RequestFailed(
            IqError::NotConnected
            | IqError::Timeout
            | IqError::Socket(_)
            | IqError::Disconnected(_)
            | IqError::InternalChannelClosed,
        ) => Falla::SinConexion,
        PairError::RequestFailed(IqError::ServerError { .. }) => {
            Falla::Rechazo(e.rejection(), e.backoff())
        }
        otra => Falla::Otra(otra.to_string()),
    }
}

/// Lo que ve el usuario.
fn explicar(f: Falla) -> Error {
    match f {
        Falla::Numero => Error::Datos(NUMERO_MAL.into()),
        Falla::Rechazo(Some(PairCodeRejection::FeatureNotAvailable), _) => Error::Canal(
            "WhatsApp todavía no deja vincular ese número con el número de teléfono: use el código QR".into(),
        ),
        // `bad-request` es también «demasiados pedidos seguidos» (WhatsApp lo frena por número): no se culpa al número.
        Falla::Rechazo(r, espera) if r.is_none_or(PairCodeRejection::is_throttled) => {
            let minutos = espera.map_or(5, |d| d.as_secs().div_ceil(60).max(1));
            Error::Canal(format!(
                "WhatsApp no dio el código ahora: pasa cuando se piden varios seguidos. Espere unos {minutos} minutos y \
                 vuelva a pedirlo. Si sigue igual, revise que el número sea el de ese celular con el indicativo del \
                 país, o use el código QR"
            ))
        }
        Falla::Rechazo(..) => Error::Canal(
            "WhatsApp no dio el código: vuelva a pedirlo en un momento o use el código QR".into(),
        ),
        Falla::SinConexion => Error::Canal(
            "se cortó la conexión con WhatsApp: espere a que vuelva a salir el código QR y pida el código otra vez"
                .into(),
        ),
        Falla::Otra(e) => Error::Canal(format!(
            "WhatsApp no dio el código ({e}): vuelva a pedirlo o use el código QR"
        )),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_numero_se_revisa_antes_de_pedir_nada() {
        assert_eq!(digitos("+57 300 000-0001").unwrap(), "573000000001");
        assert_eq!(digitos("(57) 3000000001").unwrap(), "573000000001");
        for malo in [
            "300 abc",
            "3000000",
            "",
            "0573000000001",
            "57 300 000 0001 9999",
        ] {
            let e = digitos(malo).unwrap_err().to_string();
            assert!(e.contains("indicativo"), "{malo}: {e}");
        }
    }

    #[test]
    fn el_codigo_dura_lo_que_dice_la_biblioteca() {
        let s = PairCodeUtils::code_validity().as_secs();
        assert!((60..=600).contains(&s), "{s}");
    }

    #[test]
    fn muchos_pedidos_seguidos_dicen_espere_no_numero_malo() {
        for rechazo in [
            Some(PairCodeRejection::BadRequest),
            Some(PairCodeRejection::RateOverlimit),
            None,
        ] {
            let e = explicar(Falla::Rechazo(rechazo, None)).to_string();
            assert!(e.contains("Espere unos 5 minutos"), "{e}");
            assert!(!e.starts_with("escriba el número"), "{e}");
        }
        // Si WhatsApp dice cuánto esperar, se usa eso.
        let e = explicar(Falla::Rechazo(
            Some(PairCodeRejection::BadRequest),
            Some(Duration::from_secs(90)),
        ))
        .to_string();
        assert!(e.contains("unos 2 minutos"), "{e}");
        let e = explicar(Falla::Rechazo(
            Some(PairCodeRejection::FeatureNotAvailable),
            None,
        ))
        .to_string();
        assert!(
            e.contains("use el código QR") && !e.contains("Espere"),
            "{e}"
        );
        assert!(
            explicar(Falla::SinConexion)
                .to_string()
                .contains("se cortó")
        );
        assert!(explicar(Falla::Numero).to_string().contains("indicativo"));
    }

    #[test]
    fn los_errores_de_la_biblioteca_se_clasifican() {
        let numero = PairError::PairCode(PairCodeError::PhoneNumberTooShort);
        assert!(matches!(falla(&numero), Falla::Numero));
        let corte = PairError::RequestFailed(IqError::NotConnected);
        assert!(matches!(falla(&corte), Falla::SinConexion));
    }
}
