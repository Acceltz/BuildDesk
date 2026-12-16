//! «Buscar Claude Code…» (paso 4.5d): la ventana de Windows para escoger un archivo, solo `claude.exe` o
//! `claude.cmd` (el de npm); y «Importar chat exportado» (paso 4.6c), un .zip o .txt. Se llama fuera del hilo de la
//! ventana. Paso 4.7d: carpetas o archivos para una lista.

use std::path::PathBuf;

use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::core::{PCWSTR, PWSTR, w};

/// El archivo que escogió el usuario; `None` si canceló.
pub fn archivo_claude() -> Option<PathBuf> {
    escoger(
        w!("Claude Code (claude.exe, claude.cmd)\0claude.exe;claude.cmd\0\0"),
        w!("Buscar Claude Code"),
    )
}

/// Paso 4.6c: el chat que el usuario exportó de WhatsApp (.zip o .txt).
pub fn archivo_exportado() -> Option<PathBuf> {
    escoger(
        w!("Chat exportado de WhatsApp (.zip, .txt)\0*.zip;*.txt\0\0"),
        w!("Importar chat exportado de WhatsApp"),
    )
}

fn escoger(filtro: PCWSTR, titulo: PCWSTR) -> Option<PathBuf> {
    let mut nombre = vec![0u16; 1024];
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: filtro,
        lpstrFile: PWSTR(nombre.as_mut_ptr()),
        nMaxFile: nombre.len() as u32,
        lpstrTitle: titulo,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        lpstrInitialDir: PCWSTR::null(),
        ..Default::default()
    };
    // SAFETY: la estructura y el búfer del nombre viven mientras dura la llamada.
    if !unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
        return None;
    }
    let largo = nombre.iter().position(|c| *c == 0).unwrap_or(nombre.len());
    Some(PathBuf::from(String::from_utf16_lossy(&nombre[..largo])))
}

/// Paso 4.7d: carpetas (una o varias) o archivos para una lista, con la ventana moderna de Windows. Vacío si canceló.
pub fn para_lista(carpetas: bool) -> Vec<PathBuf> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree,
    };
    use windows::Win32::UI::Shell::{
        FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog,
        IFileOpenDialog, SIGDN_FILESYSPATH,
    };
    // SAFETY: COM se inicia en este hilo de trabajo (si ya estaba, no pasa nada); el diálogo y lo que devuelve viven
    // mientras se usan, y cada texto que entrega Windows se libera con CoTaskMemFree.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(dialogo) =
            CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
        else {
            return Vec::new();
        };
        let mut opciones = FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM;
        if carpetas {
            opciones |= FOS_PICKFOLDERS;
        }
        let _ = dialogo.SetOptions(opciones);
        let _ = dialogo.SetTitle(if carpetas {
            w!("Carpetas con los documentos de la lista")
        } else {
            w!("Documentos de la lista")
        });
        if dialogo.Show(None).is_err() {
            return Vec::new();
        }
        let Ok(escogidos) = dialogo.GetResults() else {
            return Vec::new();
        };
        let mut rutas = Vec::new();
        for i in 0..escogidos.GetCount().unwrap_or(0) {
            if let Ok(item) = escogidos.GetItemAt(i)
                && let Ok(nombre) = item.GetDisplayName(SIGDN_FILESYSPATH)
            {
                rutas.push(PathBuf::from(nombre.to_string().unwrap_or_default()));
                CoTaskMemFree(Some(nombre.0 as *const _));
            }
        }
        rutas
    }
}
