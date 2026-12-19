//! Solo para las pruebas: la carpeta temporal de cada prueba, que se borra al terminar.
//!
//! `tempfile::tempdir()` intenta borrar su carpeta al soltarla, pero en Windows no puede si algo la tiene
//! abierta (la base SQLite que todavía se está cerrando, un `builddesk-consola.exe` hijo) y calla el error: así quedaron
//! miles de carpetas `.tmp*` con copias de `tablero.db` (pedido del usuario del 2026-12-16). Aquí, lo que no se
//! pudo borrar se anota y un PowerShell sin ventana lo borra cuando termina el proceso de pruebas.

/// 0.4.4 voz: qué DLL pide un ejecutable al abrir.
pub mod pe;

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};
use std::time::{Duration, SystemTime};

/// Una carpeta temporal de prueba, dentro de `%TEMP%\tablero-pruebas`.
pub struct Temporal(Option<tempfile::TempDir>);

/// La carpeta nueva de una prueba.
pub fn carpeta() -> Temporal {
    let base = base();
    static LIMPIAR: Once = Once::new();
    LIMPIAR.call_once(|| borrar_viejas(&base));
    fs::create_dir_all(&base).expect("crea la carpeta de las pruebas");
    Temporal(Some(
        tempfile::Builder::new()
            .tempdir_in(&base)
            .expect("crea la carpeta de la prueba"),
    ))
}

impl Temporal {
    pub fn path(&self) -> &Path {
        self.0.as_ref().expect("viva").path()
    }
}

impl AsRef<Path> for Temporal {
    fn as_ref(&self) -> &Path {
        self.path()
    }
}

impl Drop for Temporal {
    fn drop(&mut self) {
        if let Some(dir) = self.0.take() {
            let ruta = dir.path().to_path_buf();
            if dir.close().is_err() || ruta.exists() {
                borrar_al_salir(&ruta);
            }
        }
    }
}

fn base() -> PathBuf {
    std::env::temp_dir().join("tablero-pruebas")
}

/// Lo de corridas cortadas a mitad (el proceso murió antes de su limpieza): más de un día sin tocarse.
fn borrar_viejas(base: &Path) {
    let ayer = SystemTime::now() - Duration::from_secs(24 * 3600);
    for e in fs::read_dir(base).into_iter().flatten().flatten() {
        if e.metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t < ayer)
        {
            let _ = fs::remove_dir_all(e.path()).or_else(|_| fs::remove_file(e.path()));
        }
    }
}

static PENDIENTES: Mutex<Option<File>> = Mutex::new(None);

fn borrar_al_salir(ruta: &Path) {
    let mut lista = PENDIENTES.lock().unwrap_or_else(|e| e.into_inner());
    if lista.is_none() {
        let archivo = base().join(format!("pendientes-{}.txt", std::process::id()));
        let Ok(f) = File::create(&archivo) else {
            return;
        };
        lanzar_limpieza(&archivo);
        *lista = Some(f);
    }
    if let Some(f) = lista.as_mut() {
        let _ = writeln!(f, "{}", ruta.display()).and_then(|()| f.flush());
    }
}

/// Espera a que termine este proceso y borra lo anotado (reintenta unos segundos por si un hijo tarda en soltar).
fn lanzar_limpieza(lista: &Path) {
    let lista = lista.display().to_string().replace('\'', "''");
    let guion = format!(
        "$ErrorActionPreference='SilentlyContinue'; Wait-Process -Id {}; $l='{lista}'; \
         for($i=0; $i -lt 20; $i++){{ $r=@(Get-Content -LiteralPath $l | Where-Object {{ $_ -and (Test-Path -LiteralPath $_) }}); \
         if(-not $r.Count){{ break }}; $r | ForEach-Object {{ Remove-Item -LiteralPath $_ -Recurse -Force }}; Start-Sleep -Milliseconds 500 }}; \
         Remove-Item -LiteralPath $l",
        std::process::id()
    );
    let mut orden = std::process::Command::new("powershell.exe");
    orden
        .args(["-NoProfile", "-NonInteractive", "-Command", &guion])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut orden, 0x0800_0000); // CREATE_NO_WINDOW
    let _ = orden.spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn se_borra_aunque_tenga_un_archivo_abierto() {
        let t = carpeta();
        let ruta = t.path().to_path_buf();
        let abierto = File::create(ruta.join("tablero.db")).unwrap();
        drop(t);
        // Con el archivo abierto Windows no deja borrar: queda anotada para cuando termine el proceso.
        let lista = base().join(format!("pendientes-{}.txt", std::process::id()));
        if ruta.exists() {
            let anotadas = fs::read_to_string(&lista).unwrap();
            assert!(anotadas.contains(&ruta.display().to_string()));
        }
        drop(abierto);
        let t = carpeta();
        let otra = t.path().to_path_buf();
        drop(t);
        assert!(!otra.exists(), "sin nada abierto se borra enseguida");
    }

    /// Ninguna prueba usa `tempfile::tempdir()` directo (la carpeta podría quedar): todas usan [`carpeta`].
    #[test]
    fn todas_las_pruebas_usan_esta_carpeta() {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut malos = Vec::new();
        for grupo in ["apps", "crates"] {
            for paquete in fs::read_dir(raiz.join(grupo)).unwrap().flatten() {
                if paquete.file_name() == "pruebas" {
                    continue;
                }
                revisar(&paquete.path(), &mut malos);
            }
        }
        assert!(
            malos.is_empty(),
            "usar pruebas::carpeta() en vez de tempfile: {malos:?}"
        );
    }

    fn revisar(dir: &Path, malos: &mut Vec<PathBuf>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                if e.file_name() != "target" {
                    revisar(&p, malos);
                }
            } else if p.extension().is_some_and(|x| x == "rs")
                && fs::read_to_string(&p).is_ok_and(|t| {
                    t.contains("tempfile::tempdir") || t.contains("tempfile::TempDir")
                })
            {
                malos.push(p);
            }
        }
    }
}
