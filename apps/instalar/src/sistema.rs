//! Lo de Windows: las carpetas del usuario, los accesos (menú Inicio y escritorio), la entrada en «Aplicaciones
//! instaladas» (para desinstalar), WebView2 y los cuadros con botones.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, IPersistFile,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE,
    REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW,
    RegSetValueExW,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_UserProgramFiles, IShellLinkW, KNOWN_FOLDER_FLAG,
    SHGetKnownFolderPath, ShellLink,
};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, w};

/// La entrada en «Aplicaciones instaladas» de Windows (de este usuario).
const DESINSTALAR: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\";

/// Una carpeta conocida de Windows (la del usuario: escritorio, menú Inicio, sus programas).
fn conocida(id: &GUID) -> Option<PathBuf> {
    // SAFETY: Windows devuelve un texto que se copia y se libera con CoTaskMemFree.
    unsafe {
        let p = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let ruta = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0 as *const _));
        ruta
    }
}

/// Dónde va cada cosa.
#[derive(Debug, Clone)]
pub struct Lugares {
    /// `%LOCALAPPDATA%\Programs\BuildDesk`
    pub programa: PathBuf,
    /// La carpeta del menú Inicio del usuario.
    pub menu: PathBuf,
    /// El escritorio del usuario.
    pub escritorio: PathBuf,
    /// La clave de «Aplicaciones instaladas».
    pub clave: String,
}

/// Los lugares de verdad (`programa` puede venir de `/D=`). En la copia de pruebas (debug),
/// `TABLERO_INSTALAR_PRUEBA` pone los accesos dentro de esa carpeta y usa otra clave, para no tocar el escritorio.
pub fn lugares(programa: Option<PathBuf>) -> Result<Lugares, String> {
    let programa = match programa {
        Some(p) => p,
        None => conocida(&FOLDERID_UserProgramFiles)
            .or_else(|| std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Programs")))
            .ok_or("No se encontró la carpeta de programas de su usuario.")?
            .join("BuildDesk"),
    };
    if cfg!(debug_assertions)
        && let Some(p) = std::env::var_os("TABLERO_INSTALAR_PRUEBA")
    {
        let p = PathBuf::from(p);
        return Ok(Lugares {
            programa,
            menu: p.join("menu"),
            escritorio: p.join("escritorio"),
            clave: "BuildDesk-prueba".into(),
        });
    }
    Ok(Lugares {
        programa,
        menu: conocida(&FOLDERID_Programs).ok_or("No se encontró el menú Inicio.")?,
        escritorio: conocida(&FOLDERID_Desktop).ok_or("No se encontró el escritorio.")?,
        clave: "BuildDesk".into(),
    })
}

/// El acceso `BuildDesk.lnk` en `carpeta`, que abre `programa\BuildDesk.exe`.
pub fn acceso(carpeta: &Path, programa: &Path) -> Result<(), String> {
    std::fs::create_dir_all(carpeta).map_err(|e| e.to_string())?;
    let exe = programa.join(crate::archivos::PROGRAMAS[0]);
    // SAFETY: COM se inicia en este hilo; las interfaces viven mientras se usan y los textos durante cada llamada.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let enlace: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        enlace
            .SetPath(&HSTRING::from(exe.as_os_str()))
            .map_err(|e| e.to_string())?;
        enlace
            .SetWorkingDirectory(&HSTRING::from(programa.as_os_str()))
            .map_err(|e| e.to_string())?;
        enlace
            .SetDescription(w!("BuildDesk: correo y WhatsApp de la obra"))
            .map_err(|e| e.to_string())?;
        let archivo: IPersistFile = enlace.cast().map_err(|e| e.to_string())?;
        archivo
            .Save(
                &HSTRING::from(carpeta.join("BuildDesk.lnk").as_os_str()),
                true,
            )
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Quita el acceso de `carpeta`, si está.
pub fn quitar_acceso(carpeta: &Path) {
    let _ = std::fs::remove_file(carpeta.join("BuildDesk.lnk"));
}

fn texto_reg(llave: HKEY, nombre: &str, valor: &str) -> Result<(), String> {
    let datos: Vec<u8> = valor
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    // SAFETY: la llave está abierta y los datos viven durante la llamada.
    let r = unsafe { RegSetValueExW(llave, &HSTRING::from(nombre), None, REG_SZ, Some(&datos)) };
    (r == ERROR_SUCCESS)
        .then_some(())
        .ok_or_else(|| format!("no se pudo anotar {nombre}"))
}

/// La entrada en «Aplicaciones instaladas» (de este usuario, sin administrador): desde ahí se desinstala. No lleva
/// la versión: BuildDesk se actualiza solo y dejaría de ser cierta.
pub fn registrar(l: &Lugares, bytes: u64) -> Result<(), String> {
    let mut llave = HKEY::default();
    // SAFETY: la llave se cierra al terminar; los textos viven durante cada llamada.
    unsafe {
        let r = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(format!("{DESINSTALAR}{}", l.clave)),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut llave,
            None,
        );
        if r != ERROR_SUCCESS {
            return Err("no se pudo anotar BuildDesk en las aplicaciones de Windows".into());
        }
        let desinstalar = l.programa.join(crate::archivos::DESINSTALAR);
        let exe = l.programa.join(crate::archivos::PROGRAMAS[0]);
        let r = (|| {
            texto_reg(llave, "DisplayName", "BuildDesk")?;
            texto_reg(llave, "Publisher", "BuildDesk")?;
            texto_reg(llave, "DisplayIcon", &format!("{},0", exe.display()))?;
            texto_reg(llave, "InstallLocation", &l.programa.display().to_string())?;
            texto_reg(
                llave,
                "UninstallString",
                &format!("\"{}\"", desinstalar.display()),
            )?;
            texto_reg(
                llave,
                "QuietUninstallString",
                &format!("\"{}\" /S", desinstalar.display()),
            )?;
            for (nombre, valor) in [
                ("NoModify", 1u32),
                ("NoRepair", 1),
                ("EstimatedSize", (bytes / 1024) as u32),
            ] {
                let r = RegSetValueExW(
                    llave,
                    &HSTRING::from(nombre),
                    None,
                    REG_DWORD,
                    Some(&valor.to_le_bytes()),
                );
                if r != ERROR_SUCCESS {
                    return Err(format!("no se pudo anotar {nombre}"));
                }
            }
            Ok(())
        })();
        let _ = RegCloseKey(llave);
        r
    }
}

/// Quita la entrada de «Aplicaciones instaladas».
pub fn quitar_registro(clave: &str) {
    // SAFETY: el texto vive durante la llamada.
    let _ = unsafe {
        RegDeleteTreeW(
            HKEY_CURRENT_USER,
            &HSTRING::from(format!("{DESINSTALAR}{clave}")),
        )
    };
}

/// Un texto del registro, si está.
fn leer(raiz: HKEY, ruta: &str, nombre: &str) -> Option<String> {
    let mut buf = [0u16; 128];
    let mut largo = (buf.len() * 2) as u32;
    // SAFETY: el búfer y su tamaño (en bytes) viven durante la llamada.
    let r = unsafe {
        RegGetValueW(
            raiz,
            &HSTRING::from(ruta),
            &HSTRING::from(nombre),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut largo),
        )
    };
    (r == ERROR_SUCCESS)
        .then(|| String::from_utf16_lossy(&buf[..(largo as usize / 2).saturating_sub(1)]))
}

/// ¿Está WebView2 (lo que BuildDesk usa para mostrar su pantalla)? Viene con Windows 10 y 11 al día.
pub fn webview2() -> bool {
    const ID: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    [
        (HKEY_LOCAL_MACHINE, format!(r"SOFTWARE\WOW6432Node\{ID}")),
        (HKEY_LOCAL_MACHINE, format!(r"SOFTWARE\{ID}")),
        (HKEY_CURRENT_USER, format!(r"Software\{ID}")),
    ]
    .iter()
    .any(|(raiz, ruta)| leer(*raiz, ruta, "pv").is_some_and(|v| !v.is_empty() && v != "0.0.0.0"))
}

/// Lo que se dice si no se pudo poner WebView2 solo (n.º 886).
pub const WEBVIEW2_A_MANO: &str = "Baje WebView2 de la página de Microsoft («Microsoft Edge WebView2», el «Evergreen Bootstrapper»), instálelo y \
     vuelva a abrir este instalador.";

/// Baja de Microsoft el instalador de WebView2 (a `carpeta`, nunca a la carpeta temporal de Windows), revisa que lo
/// firmó Microsoft, lo corre sin ventana y lo borra.
pub fn poner_webview2(carpeta: &Path) -> Result<(), String> {
    std::fs::create_dir_all(carpeta).map_err(|e| e.to_string())?;
    let archivo = carpeta.join("MicrosoftEdgeWebview2Setup.exe");
    bajar(
        "https://go.microsoft.com/fwlink/p/?LinkId=2124703",
        &archivo,
    )
    .map_err(|e| format!("no se pudo bajar WebView2 de Microsoft ({e}). {WEBVIEW2_A_MANO}"))?;
    // N.º 886: solo se corre si tiene firma válida y la firmó Microsoft.
    if let Err(e) = firmado_por_microsoft(&archivo) {
        let _ = std::fs::remove_file(&archivo);
        return Err(format!(
            "lo que se bajó como WebView2 no trae la firma de Microsoft ({e}), así que no se abrió. {WEBVIEW2_A_MANO}"
        ));
    }
    let mut orden = std::process::Command::new(&archivo);
    orden.args(["/silent", "/install"]);
    {
        use std::os::windows::process::CommandExt;
        orden.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let r = orden.status();
    let _ = std::fs::remove_file(&archivo);
    match r {
        Ok(s) if s.success() || webview2() => Ok(()),
        Ok(s) => Err(format!("el instalador de WebView2 terminó con {s}")),
        Err(e) => Err(format!("no se pudo correr el instalador de WebView2 ({e})")),
    }
}

/// Tope de lo que se baja (el instalador de WebView2 pesa unos 2 MB).
const TOPE_BAJADA: u64 = 64 * 1024 * 1024;

/// Baja `url` a `destino` con WinINet, sin guardar nada en la caché de Internet Explorer (`URLDownloadToFileW` sí la
/// usaba) y sin tomar una copia vieja de ella. Solo https.
fn bajar(url: &str, destino: &Path) -> Result<(), String> {
    use std::io::Write as _;
    use windows::Win32::Networking::WinInet::{
        HTTP_QUERY_FLAG_NUMBER, HTTP_QUERY_STATUS_CODE, HttpQueryInfoW,
        INTERNET_FLAG_NO_CACHE_WRITE, INTERNET_FLAG_PRAGMA_NOCACHE, INTERNET_FLAG_RELOAD,
        INTERNET_FLAG_SECURE, INTERNET_OPEN_TYPE_PRECONFIG, InternetCloseHandle, InternetOpenUrlW,
        InternetOpenW, InternetReadFile,
    };
    if !url.starts_with("https://") {
        return Err("solo se baja por https".into());
    }
    struct Mango(*mut core::ffi::c_void);
    impl Drop for Mango {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: el mango lo abrió WinINet y se cierra una vez.
                let _ = unsafe { InternetCloseHandle(self.0) };
            }
        }
    }
    // SAFETY: los textos viven durante cada llamada; los mangos se cierran al salir (`Mango`).
    unsafe {
        let sesion = Mango(InternetOpenW(
            w!("BuildDesk-instalar"),
            INTERNET_OPEN_TYPE_PRECONFIG.0,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if sesion.0.is_null() {
            return Err(windows::core::Error::from_thread().message());
        }
        let pedido = Mango(InternetOpenUrlW(
            sesion.0,
            &HSTRING::from(url),
            None,
            INTERNET_FLAG_NO_CACHE_WRITE
                | INTERNET_FLAG_RELOAD
                | INTERNET_FLAG_PRAGMA_NOCACHE
                | INTERNET_FLAG_SECURE,
            None,
        ));
        if pedido.0.is_null() {
            return Err(windows::core::Error::from_thread().message());
        }
        let mut estado = 0u32;
        let mut largo = 4u32;
        HttpQueryInfoW(
            pedido.0,
            HTTP_QUERY_STATUS_CODE | HTTP_QUERY_FLAG_NUMBER,
            Some((&raw mut estado).cast()),
            &mut largo,
            None,
        )
        .map_err(|e| e.message())?;
        if estado != 200 {
            return Err(format!("la página respondió {estado}"));
        }
        let mut f = std::fs::File::create(destino).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut total = 0u64;
        loop {
            let mut leidos = 0u32;
            InternetReadFile(
                pedido.0,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut leidos,
            )
            .map_err(|e| e.message())?;
            if leidos == 0 {
                break;
            }
            total += u64::from(leidos);
            if total > TOPE_BAJADA {
                drop(f);
                let _ = std::fs::remove_file(destino);
                return Err("lo que se bajaba era demasiado grande".into());
            }
            f.write_all(&buf[..leidos as usize])
                .map_err(|e| e.to_string())?;
        }
        f.sync_all().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// N.º 886: ¿`archivo` tiene firma Authenticode válida (WinVerifyTrust, con la cadena revisada) y el firmante es
/// Microsoft? El nombre del certificado del firmante debe ser «Microsoft Corporation».
pub fn firmado_por_microsoft(archivo: &Path) -> Result<(), String> {
    let firmante = firma_valida(archivo)?;
    if firmante == "Microsoft Corporation" {
        Ok(())
    } else {
        Err(format!("la firmó «{firmante}», no Microsoft"))
    }
}

/// La firma de `archivo` es válida: devuelve el nombre del firmante.
fn firma_valida(archivo: &Path) -> Result<String, String> {
    use windows::Win32::Foundation::{HANDLE, HWND};
    use windows::Win32::Security::Cryptography::{
        CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW,
    };
    use windows::Win32::Security::WinTrust::{
        WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
        WTD_CHOICE_FILE, WTD_REVOKE_WHOLECHAIN, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY,
        WTD_UI_NONE, WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain,
        WTHelperProvDataFromStateData, WinVerifyTrust,
    };
    let ruta = HSTRING::from(archivo.as_os_str());
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(ruta.as_ptr()),
        hFile: HANDLE::default(),
        pgKnownSubject: std::ptr::null_mut(),
    };
    let mut datos = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..Default::default()
    };
    let mut accion = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: `info`, `ruta` y `datos` viven durante las llamadas; el estado se cierra con WTD_STATEACTION_CLOSE.
    unsafe {
        let r = WinVerifyTrust(HWND::default(), &mut accion, (&raw mut datos).cast());
        let firmante = if r == 0 {
            let prov = WTHelperProvDataFromStateData(datos.hWVTStateData);
            let sgnr = if prov.is_null() {
                std::ptr::null_mut()
            } else {
                WTHelperGetProvSignerFromChain(prov, 0, false, 0)
            };
            let cert = if sgnr.is_null() {
                std::ptr::null_mut()
            } else {
                WTHelperGetProvCertFromChain(sgnr, 0)
            };
            if cert.is_null() || (*cert).pCert.is_null() {
                Err("no se pudo leer quién la firmó".to_string())
            } else {
                let mut nombre = [0u16; 256];
                let n = CertGetNameStringW(
                    (*cert).pCert,
                    CERT_NAME_SIMPLE_DISPLAY_TYPE,
                    0,
                    None,
                    Some(&mut nombre),
                );
                Ok(String::from_utf16_lossy(
                    &nombre[..(n as usize).saturating_sub(1)],
                ))
            }
        } else {
            Err(format!("sin firma válida (código {:#010x})", r as u32))
        };
        datos.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(HWND::default(), &mut accion, (&raw mut datos).cast());
        firmante
    }
}

/// Un cuadro de Windows con dos botones (`si` y `no`, en español). Devuelve si tocó `si`. Con `no` vacío, solo un
/// botón.
pub fn preguntar(instruccion: &str, texto: &str, si: &str, no: &str) -> bool {
    use windows::Win32::UI::Controls::{
        TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TDF_ALLOW_DIALOG_CANCELLATION, TDF_SIZE_TO_CONTENT,
        TaskDialogIndirect,
    };
    let titulo = HSTRING::from("BuildDesk");
    let (instruccion_w, texto_w) = (HSTRING::from(instruccion), HSTRING::from(texto));
    let (si_w, no_w) = (HSTRING::from(si), HSTRING::from(no));
    let mut botones = vec![TASKDIALOG_BUTTON {
        nButtonID: 100,
        pszButtonText: PCWSTR(si_w.as_ptr()),
    }];
    if !no.is_empty() {
        botones.push(TASKDIALOG_BUTTON {
            nButtonID: 101,
            pszButtonText: PCWSTR(no_w.as_ptr()),
        });
    }
    let config = TASKDIALOGCONFIG {
        cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT,
        pszWindowTitle: PCWSTR(titulo.as_ptr()),
        pszMainInstruction: PCWSTR(instruccion_w.as_ptr()),
        pszContent: PCWSTR(texto_w.as_ptr()),
        cButtons: botones.len() as u32,
        pButtons: botones.as_ptr(),
        nDefaultButton: 100,
        ..Default::default()
    };
    let mut tocado = 0i32;
    // SAFETY: la configuración, los botones y los textos viven durante la llamada.
    match unsafe { TaskDialogIndirect(&config, Some(&mut tocado), None, None) } {
        Ok(()) => tocado == 100,
        Err(_) => respaldo(instruccion, texto, !no.is_empty()),
    }
}

/// Si el cuadro moderno no sale (un Windows raro), el de siempre (Sí / No o Aceptar).
fn respaldo(instruccion: &str, texto: &str, dos: bool) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{IDOK, IDYES, MB_OK, MB_YESNO, MessageBoxW};
    let cuerpo = HSTRING::from(format!("{instruccion}\n\n{texto}"));
    // SAFETY: los textos viven durante la llamada.
    let r = unsafe {
        MessageBoxW(
            None,
            &cuerpo,
            w!("BuildDesk"),
            if dos { MB_YESNO } else { MB_OK },
        )
    };
    r == IDYES || (!dos && r == IDOK)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// N.º 886: un programa sin firma (el de esta misma prueba, hecho aquí: nada de internet) no se acepta como
    /// WebView2; uno firmado por Microsoft que ya esté en el PC (el de Edge), sí.
    #[test]
    fn solo_se_corre_lo_que_firmo_microsoft() {
        let sin_firma = std::env::current_exe().unwrap();
        let e = firmado_por_microsoft(&sin_firma).unwrap_err();
        assert!(e.contains("sin firma"), "{e}");
        // Un archivo que no es programa, tampoco.
        let tmp = ::pruebas::carpeta();
        let falso = tmp.path().join("MicrosoftEdgeWebview2Setup.exe");
        std::fs::write(&falso, b"MZ esto no es un programa").unwrap();
        assert!(firmado_por_microsoft(&falso).is_err());
        assert!(WEBVIEW2_A_MANO.contains("Baje WebView2 de la página de Microsoft"));
        // Si el PC tiene Edge (casi siempre), su programa sí pasa.
        let edge =
            std::path::Path::new(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe");
        if edge.is_file() {
            assert_eq!(firmado_por_microsoft(edge), Ok(()));
        }
    }

    #[test]
    fn solo_se_baja_por_https() {
        let tmp = ::pruebas::carpeta();
        let destino = tmp.path().join("x.exe");
        assert!(bajar("http://ejemplo.invalid/x.exe", &destino).is_err());
        assert!(!destino.exists());
    }
}
