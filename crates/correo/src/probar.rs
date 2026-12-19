//! 0.4.5 (conexión): «Probar» una cuenta ya guardada (entra de verdad a leer y, en Gmail y hosting, al servidor de
//! salida; no baja ni envía nada) y los errores al agregar o probar una cuenta en palabras para un novato
//! («use la contraseña de aplicación, no la normal», «sin internet»…).

use std::time::Duration;

use nucleo::carpeta::Carpeta;
use serde::Serialize;

use crate::cuentas::Cuenta;
use crate::microsoft::{self, GraphConfig};
use crate::{Error, Resultado, envio, imap, sincronizar};

/// Lo más que espera «Probar» cada paso con el servidor: sin internet no se queda dos minutos.
const ESPERA: Duration = Duration::from_secs(30);

/// Cómo salió «Probar». `None`: entra bien; `Some`: por qué no, ya explicado.
#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Probado {
    pub leer: Option<String>,
    /// El servidor de salida (Gmail y hosting). `None` también si no se probó: Microsoft envía con su mismo permiso,
    /// y si no entra a leer no se prueba enviar (sería el mismo error).
    pub enviar: Option<String>,
    /// Se probó el servidor de salida.
    pub enviar_probado: bool,
}

/// Prueba una cuenta guardada con su clave cifrada. No cambia su estado: solo dice si entra. `graph`: el registro de
/// Microsoft (`GraphConfig::de` de config.toml; solo se usa en una cuenta de Microsoft).
pub async fn cuenta(cuenta: &Cuenta, datos: &Carpeta, graph: Resultado<GraphConfig>) -> Probado {
    let clave = match nucleo::claves::leer(datos, &cuenta.clave) {
        Ok(c) => c,
        Err(_) if nucleo::claves::es_ajena(datos, &cuenta.clave) => {
            return Probado {
                leer: Some(
                    "la contraseña de esta cuenta la guardó otra cuenta de Windows: abra BuildDesk una vez allá, o toque «Volver a conectar» y escríbala aquí"
                        .into(),
                ),
                ..Default::default()
            };
        }
        Err(_) => {
            return Probado {
                leer: Some(
                    "no encuentro la contraseña guardada: toque «Volver a conectar» y escríbala otra vez".into(),
                ),
                ..Default::default()
            };
        }
    };
    if cuenta.proveedor == "microsoft" {
        return Probado {
            leer: microsoft_entra(cuenta, datos, graph, &clave)
                .await
                .err()
                .map(|e| explicar(&cuenta.proveedor, &e)),
            ..Default::default()
        };
    }
    let leer = match sincronizar::config_imap(cuenta, clave.clone()) {
        Ok(cfg) => imap::probar_con(&cfg, ESPERA).await,
        Err(e) => Err(e),
    };
    if let Err(e) = leer {
        return Probado {
            leer: Some(explicar(&cuenta.proveedor, &e)),
            ..Default::default()
        };
    }
    let usuario = cuenta.usuario.as_deref().unwrap_or(&cuenta.direccion);
    let enviar = match envio::smtp_de(cuenta) {
        Ok(s) => envio::probar_smtp(&s, usuario, &clave, ESPERA).await,
        Err(e) => Err(e),
    };
    Probado {
        leer: None,
        enviar: enviar.err().map(|e| explicar(&cuenta.proveedor, &e)),
        enviar_probado: true,
    }
}

/// Microsoft: renueva el permiso (guarda el token nuevo si Microsoft da uno, como al leer) y pregunta quién es.
async fn microsoft_entra(
    cuenta: &Cuenta,
    datos: &Carpeta,
    cfg: Resultado<GraphConfig>,
    refresh: &str,
) -> Resultado<()> {
    let cfg = cfg?;
    let http = microsoft::cliente_http();
    let t = microsoft::renovar(&http, &cfg, refresh).await?;
    if let Some(nuevo) = t.refresh_token.as_deref().filter(|n| *n != refresh) {
        nucleo::claves::guardar(datos, &cuenta.clave, nuevo)?;
    }
    microsoft::quien_soy(&http, &cfg, &t.access_token).await?;
    Ok(())
}

/// El error de agregar o probar una cuenta, para un novato. `proveedor`: `gmail`, `imap` o `microsoft`.
pub fn explicar(proveedor: &str, e: &Error) -> String {
    let t = e.to_string();
    let b = t.to_lowercase();
    let tiene = |palabras: &[&str]| palabras.iter().any(|p| b.contains(p));
    let gmail = proveedor == "gmail";
    let salida = b.contains("servidor de salida");
    match e {
        // Gmail con la contraseña normal (la cuenta tiene la verificación en dos pasos).
        Error::Autenticacion(_) if gmail && tiene(&["application-specific password", "app password"]) => {
            "Gmail pide la contraseña de aplicación (16 letras), no la contraseña normal de su cuenta. Siga la guía: \
             verificación en dos pasos, luego «Contraseñas de aplicaciones», y pegue aquí la que le da Google."
                .into()
        }
        Error::Autenticacion(_) if tiene(&["not enabled for imap", "imap access is disabled", "imap is disabled"]) => {
            "Esta cuenta tiene apagado IMAP (la forma en que BuildDesk lee el correo). En Gmail: Configuración › Ver \
             toda la configuración › Reenvío y correo POP/IMAP › Habilitar IMAP. En un hosting, pídale a su \
             proveedor que lo prenda. Luego vuelva a probar."
                .into()
        }
        Error::Autenticacion(_) if gmail && tiene(&["web login", "webalert", "log in via your web browser"]) => {
            "Google frenó la entrada por seguridad. Abra Gmail en el navegador con esa cuenta, confirme que fue usted y \
             vuelva a probar."
                .into()
        }
        Error::Autenticacion(_) if gmail => {
            "Gmail no aceptó la contraseña. Use la contraseña de aplicación de 16 letras (no la normal) y revise que la \
             dirección esté bien escrita. Si la borró en Google o cambió la contraseña de su cuenta, saque una nueva."
                .into()
        }
        Error::Autenticacion(x) if proveedor == "microsoft" => x.clone(),
        Error::Autenticacion(_) => {
            "El servidor no aceptó el usuario o la contraseña. Revise la contraseña y, si su proveedor lo pide, el \
             usuario (a veces es la dirección completa)."
                .into()
        }
        Error::Conexion(_) if salida && tiene(&["535", "authentication", "credentials", "username and password"]) => {
            format!(
                "Lee bien, pero el servidor de salida no aceptó la contraseña: {}",
                if gmail {
                    "use la contraseña de aplicación también para enviar (es la misma)."
                } else {
                    "pregúntele a su proveedor si el correo de salida usa otra contraseña u otro servidor."
                }
            )
        }
        Error::Conexion(_) if tiene(&["cifrar la conexión", "certificate", "certificado"]) => {
            "El servidor no tiene un certificado válido con ese nombre. Pregúntele a su proveedor el nombre exacto del \
             servidor (por ejemplo mail.suempresa.com) y vuelva a probar."
                .into()
        }
        Error::Conexion(_) => {
            let servidor = if gmail || proveedor == "microsoft" {
                ""
            } else {
                " y que el nombre del servidor esté bien escrito (por ejemplo mail.suempresa.com)"
            };
            format!(
                "No se pudo llegar al servidor{}. Revise que este PC tenga internet{servidor}, y vuelva a probar.",
                if salida { " de salida" } else { "" }
            )
        }
        _ => t,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn aut(t: &str) -> Error {
        Error::Autenticacion(t.into())
    }

    #[test]
    fn gmail_con_la_contrasena_normal_pide_la_de_aplicacion() {
        let e = explicar(
            "gmail",
            &aut(
                "No Response: [ALERT] Application-specific password required: https://support.google.com/accounts/answer/185833 (Failure)",
            ),
        );
        assert!(
            e.contains("contraseña de aplicación") && e.contains("no la contraseña normal"),
            "{e}"
        );
        let e = explicar(
            "gmail",
            &aut("No Response: [AUTHENTICATIONFAILED] Invalid credentials (Failure)"),
        );
        assert!(e.contains("16 letras"), "{e}");
    }

    #[test]
    fn imap_apagado_y_sin_internet_se_dicen_claro() {
        let e = explicar(
            "gmail",
            &aut(
                "[ALERT] Your account is not enabled for IMAP use. Please visit your Gmail settings page.",
            ),
        );
        assert!(e.contains("Habilitar IMAP"), "{e}");
        let red = Error::Conexion("conectar: No such host is known. (os error 11001)".into());
        let e = explicar("gmail", &red);
        assert!(
            e.contains("internet") && !e.contains("nombre del servidor"),
            "{e}"
        );
        let e = explicar("imap", &red);
        assert!(
            e.contains("internet") && e.contains("nombre del servidor"),
            "{e}"
        );
        let e = explicar(
            "imap",
            &Error::Conexion("cifrar la conexión: certificate name mismatch".into()),
        );
        assert!(e.contains("certificado"), "{e}");
    }

    #[test]
    fn la_salida_y_lo_demas() {
        let e = explicar(
            "gmail",
            &Error::Conexion(
                "el servidor de salida smtp.gmail.com: permanent error (535): 5.7.8 Username and Password not accepted"
                    .into(),
            ),
        );
        assert!(e.starts_with("Lee bien") && e.contains("aplicación"), "{e}");
        let e = explicar("imap", &aut("LOGIN failed"));
        assert!(e.contains("usuario o la contraseña"), "{e}");
        // Lo que ya está dicho para el usuario no se cambia.
        let e = explicar("imap", &Error::Config("falta el servidor IMAP".into()));
        assert_eq!(e, "falta el servidor IMAP");
        let ms = aut("Microsoft no renovó el acceso (invalid_grant): toque «Volver a conectar»");
        assert!(explicar("microsoft", &ms).contains("Volver a conectar"));
    }
}
