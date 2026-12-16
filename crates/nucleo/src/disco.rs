//! Espacio libre en el disco de la carpeta de datos (paso 4.6a): «Hoy» avisa cuando queda poco y las descargas
//! grandes (archivos de los chats, correos con sus adjuntos) se detienen solas antes de llenarlo; siguen cuando
//! vuelve a haber espacio. Los mensajes de WhatsApp (texto, pocos bytes) se siguen guardando siempre: no se pierden.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;

/// Con menos de esto libre, «Hoy» avisa.
pub const AVISO: u64 = 5 * 1024 * 1024 * 1024;
/// Con menos de esto libre, no se baja ningún archivo ni correo (queda para la base, los respaldos y Windows).
pub const PARAR: u64 = 2 * 1024 * 1024 * 1024;

/// Pruebas: carpetas con un espacio libre de mentira (cada prueba con la suya, así no se estorban).
static SIMULADO: Mutex<Vec<(PathBuf, u64)>> = Mutex::new(Vec::new());

/// Para las pruebas: hace creer que en el disco de `carpeta` quedan `libre` bytes (`None`: lo de verdad).
pub fn simular(carpeta: &Path, libre: Option<u64>) {
    let mut s = SIMULADO.lock().unwrap_or_else(|e| e.into_inner());
    s.retain(|(r, _)| r != carpeta);
    if let Some(l) = libre {
        s.push((carpeta.to_path_buf(), l));
    }
}

/// Espacio libre y total del disco donde está `ruta`. `None` si no se puede saber.
pub fn espacio(ruta: &Path) -> Option<(u64, u64)> {
    if let Some((_, l)) = SIMULADO
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(r, _)| ruta.starts_with(r))
    {
        return Some((*l, l.saturating_mul(10).max(PARAR * 10)));
    }
    de_verdad(ruta)
}

#[cfg(windows)]
fn de_verdad(ruta: &Path) -> Option<(u64, u64)> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::HSTRING;
    // La carpeta puede no existir todavía: se mira la primera de arriba que sí.
    let existente = ruta.ancestors().find(|r| r.exists())?;
    let (mut libre, mut total) = (0u64, 0u64);
    // SAFETY: la ruta termina en cero y los dos números viven durante la llamada.
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(existente.as_os_str()),
            Some(&mut libre),
            Some(&mut total),
            None,
        )
    }
    .ok()?;
    Some((libre, total))
}

#[cfg(not(windows))]
fn de_verdad(_ruta: &Path) -> Option<(u64, u64)> {
    None
}

/// ¿Hay que detener las descargas grandes? (si no se puede saber, no se detiene nada)
pub fn poco_para_bajar(ruta: &Path) -> bool {
    espacio(ruta).is_some_and(|(libre, _)| libre < PARAR)
}

/// Lo que muestra la pantalla: cuánto queda y si avisa o ya detuvo las descargas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Disco {
    pub libre: Option<u64>,
    pub total: Option<u64>,
    pub aviso: bool,
    pub parado: bool,
}

pub fn estado(ruta: &Path) -> Disco {
    match espacio(ruta) {
        Some((libre, total)) => Disco {
            libre: Some(libre),
            total: Some(total),
            aviso: libre < AVISO,
            parado: libre < PARAR,
        },
        None => Disco::default(),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_disco_de_verdad_se_lee_y_el_de_mentira_avisa_y_para() {
        let tmp = tempfile::tempdir().unwrap();
        #[cfg(windows)]
        {
            let d = estado(tmp.path());
            assert!(d.libre.is_some() && d.total.unwrap() >= d.libre.unwrap());
            // Una carpeta que todavía no existe: se mira su disco.
            assert!(espacio(&tmp.path().join("no").join("existe")).is_some());
        }
        simular(tmp.path(), Some(AVISO - 1));
        let d = estado(&tmp.path().join("correo"));
        assert!(d.aviso && !d.parado);
        assert!(!poco_para_bajar(tmp.path()));
        simular(tmp.path(), Some(PARAR - 1));
        assert!(estado(tmp.path()).parado);
        assert!(poco_para_bajar(&tmp.path().join("whatsapp")));
        // Otra carpeta no se ve afectada.
        let otra = tempfile::tempdir().unwrap();
        assert!(!poco_para_bajar(otra.path()));
        simular(tmp.path(), None);
        assert!(!estado(tmp.path()).parado);
    }
}
