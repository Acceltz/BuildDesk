//! Versión 0.4.2 (paso 4.8): «¿Olvidó la clave? Confirmar con Windows». Windows confirma que quien está frente al PC
//! es el usuario de esta cuenta; BuildDesk solo recibe un sí o un no.
//!
//! 1. **Windows Hello** (`UserConsentVerifier`, con la ventana de BuildDesk como dueña): PIN, huella o cara. Lo que
//!    se escribe o se toca lo maneja Windows: BuildDesk no lo ve.
//! 2. Si Hello no está configurado en este PC: el **cuadro de Windows para la clave de su cuenta**
//!    (`CredUIPromptForWindowsCredentialsW`, solo con la cuenta de ahora). Ese cuadro le devuelve la clave al
//!    programa para validarla (`LogonUserW`): se valida, se revisa que sea la misma cuenta de Windows que tiene
//!    abierto BuildDesk y **se borra de la memoria enseguida** (zeroize), también el paquete que entregó Windows.
//!    Nunca se guarda ni se anota.
//!
//! Las dos son ventanas del sistema que aparecen solo al tocar el enlace («ventana pedida»); no son ventanas de cmd.
//! No se puede probar solo: lo prueba el usuario a mano (las pruebas usan un [`super::ConWindows`] de mentira).

use windows::Security::Credentials::UI::{
    UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE, HWND};
use windows::Win32::Security::Credentials::{
    CRED_PACK_FLAGS, CREDUI_INFOW, CREDUIWIN_ENUMERATE_CURRENT_USER,
    CredUIPromptForWindowsCredentialsW, CredUnPackAuthenticationBufferW,
};
use windows::Win32::Security::{
    GetLengthSid, GetTokenInformation, LOGON32_LOGON_INTERACTIVE, LOGON32_PROVIDER_DEFAULT,
    LogonUserW, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
use windows::core::{HSTRING, PCWSTR, PWSTR};
use zeroize::{Zeroize, Zeroizing};

use crate::datos::R;

const PARA_QUE: &str = "BuildDesk: confirme que es usted para poner otra clave para abrir.";

/// El de verdad: la ventana de BuildDesk (su `HWND`) es la dueña del cuadro de Windows.
pub struct DeVerdad {
    pub ventana: isize,
}

impl super::ConWindows for DeVerdad {
    fn confirmar(&self) -> R<bool> {
        let ventana = HWND(self.ventana as *mut core::ffi::c_void);
        match con_hello(ventana) {
            Ok(Some(si)) => Ok(si),
            Ok(None) => con_la_clave_de_windows(ventana),
            Err(e) => {
                tracing::warn!(
                    "Clave: Windows Hello no respondió ({e}); se usa la clave de Windows."
                );
                con_la_clave_de_windows(ventana)
            }
        }
    }
}

/// Windows Hello. `None` si no está configurado en este PC (o lo apagó la empresa).
fn con_hello(ventana: HWND) -> windows::core::Result<Option<bool>> {
    let hay = UserConsentVerifier::CheckAvailabilityAsync()?.join()?;
    if hay != UserConsentVerifierAvailability::Available {
        return Ok(None);
    }
    let interop = windows::core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
    // SAFETY: la ventana es la de BuildDesk (viva mientras está abierta) y el texto vive durante la llamada.
    let pedido: windows::Foundation::IAsyncOperation<UserConsentVerificationResult> =
        unsafe { interop.RequestVerificationForWindowAsync(ventana, &HSTRING::from(PARA_QUE)) }?;
    Ok(Some(
        pedido.join()? == UserConsentVerificationResult::Verified,
    ))
}

/// El cuadro de Windows para la clave de la cuenta de ahora. La clave pasa por la memoria de BuildDesk solo para
/// validarla y se borra enseguida.
fn con_la_clave_de_windows(ventana: HWND) -> R<bool> {
    let mensaje = HSTRING::from(
        "Escriba la clave de su cuenta de Windows para poner otra clave para abrir BuildDesk. \
         BuildDesk no la guarda.",
    );
    let titulo = HSTRING::from("BuildDesk");
    let info = CREDUI_INFOW {
        cbSize: size_of::<CREDUI_INFOW>() as u32,
        hwndParent: ventana,
        pszMessageText: PCWSTR(mensaje.as_ptr()),
        pszCaptionText: PCWSTR(titulo.as_ptr()),
        ..Default::default()
    };
    let mut paquete = 0u32;
    let mut salida: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut largo = 0u32;
    // VENTANA DEL SISTEMA PEDIDA: el cuadro de Windows, solo al tocar «Confirmar con Windows».
    // SAFETY: `info` y sus textos viven durante la llamada; Windows deja en `salida` un búfer suyo que se borra y se
    // libera abajo.
    let r = unsafe {
        CredUIPromptForWindowsCredentialsW(
            Some(&info),
            0,
            &mut paquete,
            None,
            0,
            &mut salida,
            &mut largo,
            None,
            CREDUIWIN_ENUMERATE_CURRENT_USER,
        )
    };
    if r == ERROR_CANCELLED.0 {
        return Ok(false);
    }
    if r != 0 || salida.is_null() {
        return Err(format!(
            "Windows no pudo mostrar el cuadro de su clave (código {r})."
        ));
    }
    let mut usuario = vec![0u16; 514];
    let mut dominio = vec![0u16; 338];
    let mut clave = Zeroizing::new(vec![0u16; 1024]);
    let (mut nu, mut nd, mut nc) = (
        usuario.len() as u32,
        dominio.len() as u32,
        clave.len() as u32,
    );
    // SAFETY: los búferes y sus tamaños (en caracteres) viven durante la llamada; `salida` es el de arriba.
    let sacado = unsafe {
        CredUnPackAuthenticationBufferW(
            CRED_PACK_FLAGS(0),
            salida,
            largo,
            Some(PWSTR(usuario.as_mut_ptr())),
            &mut nu,
            Some(PWSTR(dominio.as_mut_ptr())),
            Some(&mut nd),
            Some(PWSTR(clave.as_mut_ptr())),
            &mut nc,
        )
    };
    // El paquete de Windows también lleva la clave: se borra antes de devolverlo.
    // SAFETY: `salida` tiene `largo` bytes, es de Windows y no se usa más.
    unsafe {
        std::slice::from_raw_parts_mut(salida.cast::<u8>(), largo as usize).zeroize();
        CoTaskMemFree(Some(salida));
    }
    if let Err(e) = sacado {
        return Err(format!("Windows no entregó la confirmación: {e}"));
    }
    // «EQUIPO\usuario» o «MicrosoftAccount\correo»: el dominio va aparte.
    let texto = |b: &[u16]| b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())].to_vec();
    let completo = texto(&usuario);
    let (dom, usu) = match completo.iter().position(|&c| c == u16::from(b'\\')) {
        Some(i) => (completo[..i].to_vec(), completo[i + 1..].to_vec()),
        None => (texto(&dominio), completo.clone()),
    };
    let z = |mut v: Vec<u16>| {
        v.push(0);
        v
    };
    let (usu, dom) = (z(usu), z(dom));
    let mut token = HANDLE::default();
    // SAFETY: cadenas terminadas en cero que viven durante la llamada; el token se cierra abajo.
    let entro = unsafe {
        LogonUserW(
            PCWSTR(usu.as_ptr()),
            if dom.len() > 1 {
                PCWSTR(dom.as_ptr())
            } else {
                PCWSTR::null()
            },
            PCWSTR(clave.as_ptr()),
            LOGON32_LOGON_INTERACTIVE,
            LOGON32_PROVIDER_DEFAULT,
            &mut token,
        )
    };
    clave.zeroize();
    drop(clave);
    if entro.is_err() {
        return Ok(false);
    }
    // Tiene que ser la misma cuenta de Windows que tiene abierto BuildDesk.
    let misma = sid(token).zip(sid_propio()).is_some_and(|(a, b)| a == b);
    // SAFETY: el token es de `LogonUserW` y no se usa más.
    let _ = unsafe { CloseHandle(token) };
    Ok(misma)
}

/// El SID (quién es) de la cuenta de un token, en bytes.
fn sid(token: HANDLE) -> Option<Vec<u8>> {
    let mut largo = 0u32;
    // SAFETY: primero se pregunta el tamaño; luego el búfer vive durante la llamada.
    unsafe {
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut largo);
        let mut buf = vec![0u8; largo as usize];
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            largo,
            &mut largo,
        )
        .ok()?;
        let usuario = &*(buf.as_ptr().cast::<TOKEN_USER>());
        let psid = usuario.User.Sid;
        let n = GetLengthSid(psid) as usize;
        Some(std::slice::from_raw_parts(psid.0.cast::<u8>(), n).to_vec())
    }
}

/// El SID de la cuenta con que corre BuildDesk.
fn sid_propio() -> Option<Vec<u8>> {
    let mut token = HANDLE::default();
    // SAFETY: el token del proceso propio, que se cierra abajo.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let s = sid(token);
        let _ = CloseHandle(token);
        s
    }
}
