//! «Buscar Claude Code…» (paso 4.5d): la ventana de Windows para escoger un archivo, solo `claude.exe` o
//! `claude.cmd` (el de npm). Se llama fuera del hilo de la ventana.

use std::path::PathBuf;

use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::core::{PCWSTR, PWSTR, w};

/// El archivo que escogió el usuario; `None` si canceló.
pub fn archivo_claude() -> Option<PathBuf> {
    let mut nombre = vec![0u16; 1024];
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: w!("Claude Code (claude.exe, claude.cmd)\0claude.exe;claude.cmd\0\0"),
        lpstrFile: PWSTR(nombre.as_mut_ptr()),
        nMaxFile: nombre.len() as u32,
        lpstrTitle: w!("Buscar Claude Code"),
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
