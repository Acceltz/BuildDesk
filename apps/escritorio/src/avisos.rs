//! Avisos de Windows de los chats vigilados (paso 4.3b): un recuadro en la esquina con el chat, quién escribió y
//! el comienzo del mensaje; al tocarlo se abre ese chat. Solo mientras la app está abierta (08-decisiones, n.º 125).
//!
//! Windows muestra avisos de una app que se registra con un nombre (AUMID). La app se registra al abrir, en el
//! registro del usuario; si Windows no la reconoce, el aviso sale a nombre de Windows PowerShell (lo mismo que
//! hacen otras apps sin instalador). Si el usuario apagó los avisos de BuildDesk en Windows, no sale nada.
//!
//! Versión 3.2: la app se llama BuildDesk; el nombre de antes (`TableroDeObras.Tablero`) se borra del registro al
//! registrar el nuevo, para que en la configuración de Windows no quede una app «Tablero de obras» suelta.

use std::collections::VecDeque;
use std::sync::Mutex;

use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{
    NotificationSetting, ToastNotification, ToastNotificationManager,
};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, REG_SZ, RegDeleteTreeW, RegSetKeyValueW,
};
use windows::core::{HSTRING, w};

const APP: &str = "BuildDesk";
/// El nombre que mostraba antes de la versión 3.2.
const APP_VIEJA: &str = "TableroDeObras.Tablero";
const NOMBRE: &str = "BuildDesk";
const CLASES: &str = "Software\\Classes\\AppUserModelId\\";
const POWERSHELL: &str =
    "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe";

/// Los avisos en pantalla: se guardan para que al tocarlos todavía llegue el clic (los últimos 20).
static VIVOS: Mutex<VecDeque<ToastNotification>> = Mutex::new(VecDeque::new());

/// Registra el nombre de la app para sus avisos (una vez al abrir; si falla, se usa el de PowerShell).
pub fn preparar() {
    let _ = registrar(HKEY_CURRENT_USER);
}

/// Deja en `raiz` (el registro del usuario; en las pruebas, uno de mentira en un archivo) el nombre de la app para
/// sus avisos y quita el de antes.
fn registrar(raiz: HKEY) -> windows::core::Result<()> {
    let nombre: Vec<u16> = format!("{NOMBRE}\0").encode_utf16().collect();
    let nueva = HSTRING::from(format!("{CLASES}{APP}"));
    let vieja = HSTRING::from(format!("{CLASES}{APP_VIEJA}"));
    // SAFETY: cadenas terminadas en cero que viven durante las llamadas; el tamaño va en bytes.
    unsafe {
        RegSetKeyValueW(
            raiz,
            &nueva,
            w!("DisplayName"),
            REG_SZ.0,
            Some(nombre.as_ptr().cast()),
            (nombre.len() * 2) as u32,
        )
        .ok()?;
        let borrada = RegDeleteTreeW(raiz, &vieja);
        if borrada != ERROR_FILE_NOT_FOUND {
            borrada.ok()?;
        }
    }
    Ok(())
}

fn xml(texto: &str) -> String {
    // Un carácter de control haría fallar el aviso entero.
    texto
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\t' | '\n'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Muestra un aviso. `al_tocar` corre si el usuario lo toca (en otro hilo).
pub fn mostrar(
    titulo: &str,
    texto: &str,
    al_tocar: impl Fn() + Send + Sync + 'static,
) -> windows::core::Result<()> {
    let contenido = XmlDocument::new()?;
    contenido.LoadXml(&HSTRING::from(format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        xml(titulo),
        xml(texto)
    )))?;
    let aviso = ToastNotification::CreateToastNotification(&contenido)?;
    aviso.Activated(&TypedEventHandler::new(move |_, _| {
        al_tocar();
        Ok(())
    }))?;
    let propio = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP))?;
    match propio.Setting() {
        Ok(NotificationSetting::Enabled) => propio.Show(&aviso)?,
        // Apagados por el usuario (o por la empresa) en Windows: se respeta.
        Ok(_) => return Ok(()),
        Err(_) => ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(POWERSHELL))?
            .Show(&aviso)?,
    }
    let mut vivos = VIVOS.lock().unwrap_or_else(|e| e.into_inner());
    vivos.push_back(aviso);
    if vivos.len() > 20 {
        vivos.pop_front();
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use windows::Win32::System::Registry::{
        KEY_ALL_ACCESS, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW, RegLoadAppKeyW,
    };

    /// El DisplayName de `app` en `raiz`, si está.
    fn nombre(raiz: HKEY, app: &str) -> Option<String> {
        let mut buf = [0u16; 128];
        let mut largo = (buf.len() * 2) as u32;
        // SAFETY: el búfer y su tamaño (en bytes) viven durante la llamada.
        let r = unsafe {
            RegGetValueW(
                raiz,
                &HSTRING::from(format!("{CLASES}{app}")),
                w!("DisplayName"),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut largo),
            )
        };
        r.is_ok().then(|| {
            String::from_utf16_lossy(&buf[..(largo as usize / 2).saturating_sub(1)])
        })
    }

    /// Versión 3.2: los avisos salen a nombre de BuildDesk y el nombre de antes se borra. Se prueba en un registro de
    /// mentira (un archivo de la carpeta de la prueba, `RegLoadAppKeyW`): el del usuario no se toca.
    #[test]
    fn registra_builddesk_y_borra_el_nombre_de_antes() {
        let tmp = ::pruebas::carpeta();
        let archivo = HSTRING::from(tmp.path().join("registro.dat").as_os_str());
        let mut raiz = HKEY::default();
        // SAFETY: `raiz` vive durante la llamada; se cierra al final.
        unsafe { RegLoadAppKeyW(&archivo, &mut raiz, KEY_ALL_ACCESS.0, 0, None) }
            .ok()
            .unwrap();
        let viejo: Vec<u16> = "Tablero de obras\0".encode_utf16().collect();
        // SAFETY: como en `registrar`.
        unsafe {
            RegSetKeyValueW(
                raiz,
                &HSTRING::from(format!("{CLASES}{APP_VIEJA}")),
                w!("DisplayName"),
                REG_SZ.0,
                Some(viejo.as_ptr().cast()),
                (viejo.len() * 2) as u32,
            )
        }
        .ok()
        .unwrap();
        assert_eq!(nombre(raiz, APP_VIEJA).as_deref(), Some("Tablero de obras"));

        registrar(raiz).unwrap();
        assert_eq!(nombre(raiz, APP).as_deref(), Some("BuildDesk"));
        assert_eq!(nombre(raiz, APP_VIEJA), None);
        // Las veces siguientes (ya sin el de antes) tampoco falla.
        registrar(raiz).unwrap();
        assert_eq!(nombre(raiz, APP).as_deref(), Some("BuildDesk"));
        // SAFETY: se abrió arriba y no se vuelve a usar.
        let _ = unsafe { RegCloseKey(raiz) };
    }
}
