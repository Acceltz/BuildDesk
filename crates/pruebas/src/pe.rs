//! 0.4.4 voz: qué DLL pide un `.exe` de Windows al abrir (su tabla de importaciones, también las de carga diferida).
//! Para la prueba de que BuildDesk.exe y builddesk-consola.exe solo piden DLL de Windows: una actualización trae solo
//! esos dos programas, así que nada más (la voz de Claude, por ejemplo) puede hacerles falta para abrir.

use std::path::Path;

fn u16_en(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_en(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// Los nombres de las DLL que importa el ejecutable (en minúsculas, sin repetir). `None` si no es un PE válido.
pub fn dlls(exe: &Path) -> Option<Vec<String>> {
    let b = std::fs::read(exe).ok()?;
    let pe = u32_en(&b, 0x3c)? as usize;
    if b.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let coff = pe + 4;
    let secciones = usize::from(u16_en(&b, coff + 2)?);
    let largo_opcional = usize::from(u16_en(&b, coff + 16)?);
    let opcional = coff + 20;
    let directorios = match u16_en(&b, opcional)? {
        0x20b => opcional + 112,
        0x10b => opcional + 96,
        _ => return None,
    };
    let tabla = opcional + largo_opcional;
    let a_archivo = |rva: u32| -> Option<usize> {
        (0..secciones).find_map(|i| {
            let s = tabla + i * 40;
            let virt = u32_en(&b, s + 12)?;
            let tam = u32_en(&b, s + 8)?.max(u32_en(&b, s + 16)?);
            let crudo = u32_en(&b, s + 20)?;
            (rva >= virt && rva < virt + tam).then(|| (rva - virt + crudo) as usize)
        })
    };
    let nombre = |rva: u32| -> Option<String> {
        let i = a_archivo(rva)?;
        let fin = b.get(i..)?.iter().position(|c| *c == 0)?;
        Some(String::from_utf8_lossy(&b[i..i + fin]).to_lowercase())
    };
    let mut lista = Vec::new();
    // Las de siempre (directorio 1: descriptores de 20 bytes, el nombre en +12) y las de carga diferida (directorio
    // 13: de 32 bytes, el nombre en +4).
    for (dir, paso, campo) in [(1usize, 20usize, 12usize), (13, 32, 4)] {
        let rva = u32_en(&b, directorios + dir * 8)?;
        if rva == 0 {
            continue;
        }
        let mut i = a_archivo(rva)?;
        loop {
            let n = u32_en(&b, i + campo)?;
            if n == 0 {
                break;
            }
            lista.push(nombre(n)?);
            i += paso;
        }
    }
    lista.sort();
    lista.dedup();
    Some(lista)
}

/// ¿Es una DLL que trae Windows? Las `api-ms-win-*` y `ext-ms-*` (de Windows, sin archivo propio) o una que está en
/// `System32` y no es del Visual C++ Redistributable (que no todos los PC tienen).
pub fn es_de_windows(dll: &str) -> bool {
    let d = dll.to_lowercase();
    if d.starts_with("api-ms-win-") || d.starts_with("ext-ms-") {
        return true;
    }
    if ["vcruntime", "msvcp", "ucrtbased", "concrt", "vccorlib"]
        .iter()
        .any(|p| d.starts_with(p))
    {
        return false;
    }
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    Path::new(&windows).join("System32").join(&d).is_file()
}
