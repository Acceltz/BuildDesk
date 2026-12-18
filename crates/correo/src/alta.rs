//! Agregar una cuenta: lo mismo desde la consola (`builddesk-consola correo agregar`) y desde la app.
//! Primero se prueba la conexión; solo si sirve se guarda la clave cifrada y la cuenta.

use nucleo::carpeta::Carpeta;
use sqlx::SqlitePool;

use crate::cuentas::{self, Cuenta, Nueva, nombre_clave};
use crate::imap::{self, ImapConfig};
use crate::microsoft::{self, CodigoDispositivo, GraphConfig};
use crate::{Error, Resultado};

/// Dónde se guarda la cuenta nueva.
pub struct Destino<'a> {
    pub pool: &'a SqlitePool,
    pub carpeta: &'a Carpeta,
    pub org: &'a str,
}

/// Una cuenta IMAP (Gmail u hosting).
pub struct Imap<'a> {
    pub direccion: &'a str,
    /// `gmail` o `imap`.
    pub tipo: &'a str,
    /// Para `imap`; Gmail ya lo sabe.
    pub servidor: Option<&'a str>,
    pub puerto: Option<u16>,
    /// Vacío: la dirección.
    pub usuario: Option<&'a str>,
    pub clave: &'a str,
    pub contrato_id: Option<&'a str>,
}

/// La dirección en minúsculas, y error si ya estaba agregada.
pub async fn direccion_nueva(d: &Destino<'_>, direccion: &str) -> Resultado<String> {
    let direccion = direccion.trim().to_lowercase();
    if !direccion.contains('@') {
        return Err(Error::Config(format!(
            "«{direccion}» no es una dirección de correo"
        )));
    }
    if cuentas::por_direccion(d.pool, d.org, &direccion)
        .await?
        .is_some()
    {
        return Err(Error::Config(format!(
            "la cuenta {direccion} ya estaba agregada"
        )));
    }
    Ok(direccion)
}

pub async fn imap(d: &Destino<'_>, c: &Imap<'_>) -> Resultado<Cuenta> {
    let direccion = direccion_nueva(d, c.direccion).await?;
    let (servidor, puerto) = match c.tipo {
        "gmail" => ("imap.gmail.com".to_string(), 993),
        "imap" => match c.servidor.map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => (s.to_string(), c.puerto.unwrap_or(993)),
            None => return Err(Error::Config("falta el servidor IMAP".into())),
        },
        otro => {
            return Err(Error::Config(format!(
                "tipo «{otro}» no válido: microsoft, gmail o imap"
            )));
        }
    };
    let clave = c.clave.trim();
    if clave.is_empty() {
        return Err(Error::Config("no se escribió la contraseña".into()));
    }
    let usuario = c
        .usuario
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .unwrap_or(&direccion)
        .to_string();
    imap::probar(&ImapConfig {
        tls: !imap::es_local(&servidor),
        servidor: servidor.clone(),
        puerto,
        usuario: usuario.clone(),
        clave: clave.to_string(),
    })
    .await?;
    nucleo::claves::guardar(d.carpeta, &nombre_clave(&direccion), clave)?;
    cuentas::agregar(
        d.pool,
        d.org,
        &Nueva {
            direccion: &direccion,
            proveedor: c.tipo,
            servidor: Some(&servidor),
            puerto: Some(puerto),
            usuario: Some(&usuario),
            contrato_id: c.contrato_id,
        },
    )
    .await
}

/// Microsoft 365: pide el código, se lo pasa a `mostrar` (la persona lo escribe en la página de
/// Microsoft) y espera a que inicie sesión con esa misma dirección.
pub async fn microsoft(
    d: &Destino<'_>,
    cfg: &GraphConfig,
    direccion: &str,
    contrato_id: Option<&str>,
    mostrar: impl FnOnce(&CodigoDispositivo),
) -> Resultado<Cuenta> {
    let direccion = direccion_nueva(d, direccion).await?;
    let refresh = iniciar_sesion(cfg, &direccion, false, mostrar).await?;
    nucleo::claves::guardar(d.carpeta, &nombre_clave(&direccion), &refresh)?;
    cuentas::agregar(
        d.pool,
        d.org,
        &Nueva {
            direccion: &direccion,
            proveedor: "microsoft",
            servidor: None,
            puerto: None,
            usuario: None,
            contrato_id,
        },
    )
    .await
}

/// Inicio de sesión con código, con esa misma dirección: el token de actualización. `enviar`: pide también
/// el permiso de enviar.
async fn iniciar_sesion(
    cfg: &GraphConfig,
    direccion: &str,
    enviar: bool,
    mostrar: impl FnOnce(&CodigoDispositivo),
) -> Resultado<String> {
    let http = microsoft::cliente_http();
    let codigo = microsoft::pedir_codigo(&http, cfg, enviar).await?;
    mostrar(&codigo);
    let tokens = microsoft::esperar_inicio(&http, cfg, &codigo).await?;
    let quien = microsoft::quien_soy(&http, cfg, &tokens.access_token).await?;
    if quien != direccion {
        return Err(Error::Autenticacion(format!(
            "inició sesión con {quien}, pero la cuenta es {direccion}"
        )));
    }
    tokens.refresh_token.ok_or_else(|| {
        Error::Autenticacion(
            "Microsoft no entregó el permiso para leer sin volver a iniciar sesión".into(),
        )
    })
}

/// «Volver a iniciar sesión» (4.4b, punto 3): una cuenta IMAP con la contraseña cambiada o vencida (la contraseña de
/// aplicación de Google) recibe la nueva; se prueba antes de guardarla. Lo leído no cambia y la cuenta sigue donde
/// iba.
pub async fn nueva_clave_imap(d: &Destino<'_>, cuenta: &Cuenta, clave: &str) -> Resultado<()> {
    let clave = clave.trim();
    if clave.is_empty() {
        return Err(Error::Config("no se escribió la contraseña".into()));
    }
    if cuenta.proveedor == "microsoft" {
        return Err(Error::Config(
            "una cuenta de Microsoft vuelve a iniciar sesión con el código, no con contraseña"
                .into(),
        ));
    }
    imap::probar(&crate::sincronizar::config_imap(cuenta, clave.to_string())?).await?;
    nucleo::claves::guardar(d.carpeta, &cuenta.clave, clave)?;
    cuentas::sin_error(d.pool, &cuenta.id).await
}

/// «Volver a iniciar sesión» de una cuenta de Microsoft (el permiso vence a los ~90 días o al cambiar la clave):
/// otra vez con el código y la misma dirección. Pide solo leer, como al agregarla (si tenía el permiso de enviar,
/// se vuelve a dar con «Autorizar envío»).
pub async fn nueva_sesion_microsoft(
    d: &Destino<'_>,
    cfg: &GraphConfig,
    cuenta: &Cuenta,
    mostrar: impl FnOnce(&CodigoDispositivo),
) -> Resultado<()> {
    if cuenta.proveedor != "microsoft" {
        return Err(Error::Config(
            "esta cuenta vuelve a iniciar sesión con su contraseña".into(),
        ));
    }
    let refresh = iniciar_sesion(cfg, &cuenta.direccion, false, mostrar).await?;
    nucleo::claves::guardar(d.carpeta, &cuenta.clave, &refresh)?;
    cuentas::sin_error(d.pool, &cuenta.id).await
}

/// Paso 4.3d: una cuenta de Microsoft vuelve a iniciar sesión, una vez, para dar el permiso de enviar (al
/// agregarla solo se pide leer, así una empresa que solo aprobó leer puede agregarla). Su clave se cambia por la
/// nueva; lo leído no cambia.
pub async fn autorizar_envio(
    carpeta: &Carpeta,
    cfg: &GraphConfig,
    cuenta: &Cuenta,
    mostrar: impl FnOnce(&CodigoDispositivo),
) -> Resultado<()> {
    if cuenta.proveedor != "microsoft" {
        return Err(Error::Config(
            "solo las cuentas de Microsoft necesitan autorizar el envío".into(),
        ));
    }
    let refresh = iniciar_sesion(cfg, &cuenta.direccion, true, mostrar).await?;
    nucleo::claves::guardar(carpeta, &cuenta.clave, &refresh)?;
    Ok(())
}
