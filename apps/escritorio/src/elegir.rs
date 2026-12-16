//! «Buscar Claude Code…» (paso 4.5d): la ventana de Windows para escoger un archivo, solo `claude.exe` o
//! `claude.cmd` (el de npm); «Importar chat exportado» (paso 4.6c), un .zip o .txt; y la copia del celular (paso
//! 4.6d). Se llama fuera del hilo de la ventana.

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
