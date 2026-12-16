//! Avisos de Windows de los chats vigilados (paso 4.3b): un recuadro en la esquina con el chat, quién escribió y
//! el comienzo del mensaje; al tocarlo se abre ese chat. Solo mientras la app está abierta (08-decisiones, n.º 125).
//!
//! Windows muestra avisos de una app que se registra con un nombre (AUMID). La app se registra al abrir, en el
//! registro del usuario; si Windows no la reconoce, el aviso sale a nombre de Windows PowerShell (lo mismo que
//! hacen otras apps sin instalador). Si el usuario apagó los avisos del Tablero en Windows, no sale nada.

use std::collections::VecDeque;
use std::sync::Mutex;

use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{
    NotificationSetting, ToastNotification, ToastNotificationManager,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
use windows::core::{HSTRING, w};

const APP: &str = "TableroDeObras.Tablero";
const POWERSHELL: &str =
    "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe";

/// Los avisos en pantalla: se guardan para que al tocarlos todavía llegue el clic (los últimos 20).
static VIVOS: Mutex<VecDeque<ToastNotification>> = Mutex::new(VecDeque::new());

/// Registra el nombre de la app para sus avisos (una vez al abrir; si falla, se usa el de PowerShell).
pub fn preparar() {
    let nombre: Vec<u16> = "Tablero de obras\0".encode_utf16().collect();
    // SAFETY: cadenas terminadas en cero que viven durante las llamadas; el tamaño va en bytes.
    unsafe {
        let _ = RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Classes\\AppUserModelId\\TableroDeObras.Tablero"),
            w!("DisplayName"),
            REG_SZ.0,
            Some(nombre.as_ptr().cast()),
            (nombre.len() * 2) as u32,
        );
    }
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
