//! «Buscar Claude Code…» (paso 4.5d): la ventana de Windows para escoger un archivo, solo `claude.exe` o
//! `claude.cmd` (el de npm); «Importar chat exportado» (paso 4.6c), un .zip o .txt; la copia del celular (paso
//! 4.6d); y carpetas o archivos para una lista (paso 4.7d). Se llama fuera del hilo de la ventana.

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

/// Paso 4.6d: la copia de WhatsApp que el usuario copió del celular (`WhatsApp\Databases\msgstore.db.crypt15`).
pub fn copia_del_celular() -> Option<PathBuf> {
    escoger(
        w!("Copia de WhatsApp (msgstore.db.crypt15)\0msgstore*.crypt15\0\0"),
        w!("Escoja la copia de WhatsApp: carpeta WhatsApp, Databases, msgstore.db.crypt15"),
    )
}

/// Paso 4.6e: una foto, un .gif o un video corto para mandar como sticker o GIF.
pub fn foto_o_video() -> Option<PathBuf> {
    escoger(
        w!(
            "Foto, GIF o video (.jpg, .png, .webp, .gif, .mp4)\0*.jpg;*.jpeg;*.png;*.webp;*.gif;*.mp4;*.m4v;*.mov;*.3gp\0\0"
        ),
        w!("Escoger una foto, un GIF o un video"),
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
    moderna(
        carpetas,
        if carpetas {
            w!("Carpetas con los documentos de la lista")
        } else {
            w!("Documentos de la lista")
        },
    )
}

/// Versión 3.5 (n.º 402): las carpetas de referencia de una etiqueta o subetiqueta. Vacío si canceló.
pub fn carpetas_de_etiqueta() -> Vec<PathBuf> {
    moderna(
        true,
        w!("Carpetas de referencia para el Claude de esta etiqueta"),
    )
}

/// La ventana moderna de Windows para escoger varias carpetas o archivos.
fn moderna(carpetas: bool, titulo: PCWSTR) -> Vec<PathBuf> {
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
        let _ = dialogo.SetTitle(titulo);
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

/// Versión 3.1: la copia completa que se quiere cargar: `.builddesk`, o `.tablero` si es de antes de la versión 3.2.
pub fn copia_completa() -> Option<PathBuf> {
    let filtro: Vec<u16> = filtro_copia().encode_utf16().collect();
    escoger(
        PCWSTR(filtro.as_ptr()),
        w!("Escoger la copia completa de BuildDesk"),
    )
}

/// El filtro de la ventana para cargar una copia: la de ahora y la de antes del nombre BuildDesk.
fn filtro_copia() -> String {
    format!(
        "Copia completa de BuildDesk (.{n}, .{v})\0*.{n};*.{v}\0\0",
        n = tablero::copia::EXTENSION,
        v = tablero::copia::EXTENSION_VIEJA
    )
}

/// Versión 3.1: dónde guardar la copia completa («Guardar como», con `nombre` ya escrito). `None` si canceló.
pub fn guardar_copia(nombre: &str) -> Option<PathBuf> {
    use windows::Win32::UI::Controls::Dialogs::{GetSaveFileNameW, OFN_OVERWRITEPROMPT};
    let mut buf: Vec<u16> = nombre.encode_utf16().collect();
    buf.resize(1024, 0);
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: w!("Copia completa de BuildDesk (.builddesk)\0*.builddesk\0\0"),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: w!("Guardar la copia completa de BuildDesk (por ejemplo en una memoria USB)"),
        lpstrDefExt: w!("builddesk"),
        Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: la estructura y el búfer del nombre viven mientras dura la llamada.
    if !unsafe { GetSaveFileNameW(&mut ofn) }.as_bool() {
        return None;
    }
    let largo = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..largo])))
}

#[cfg(test)]
mod pruebas {
    /// Versión 3.2: «Cargar una copia» deja escoger la de ahora (.builddesk) y las de antes (.tablero).
    #[test]
    fn la_ventana_de_cargar_acepta_builddesk_y_tablero() {
        let f = super::filtro_copia();
        assert!(f.contains("\0*.builddesk;*.tablero\0"), "{f:?}");
        assert!(f.ends_with("\0\0") && !f.contains("Tablero"));
    }
}
