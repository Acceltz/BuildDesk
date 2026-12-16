//! De dónde sale la copia de WhatsApp del celular y sus archivos (paso 4.6d): por cable (ADB) o de una carpeta
//! que el usuario copió a mano. Las rutas van con `/` y son relativas a la carpeta de WhatsApp del celular
//! (`Android/media/com.whatsapp/WhatsApp`), p. ej. `Databases/msgstore.db.crypt15` o `Media/WhatsApp Images`.

use std::io;
use std::path::{Path, PathBuf};

/// Lo que se necesita del celular: ver qué hay y traer un archivo. Bloquea (va en un hilo aparte).
pub trait Celular: Send + Sync {
    /// Archivos (no carpetas) dentro de `carpeta`: nombre y tamaño en bytes.
    fn listar(&self, carpeta: &str) -> io::Result<Vec<(String, u64)>>;
    /// Copia `ruta` del celular al archivo `destino` del PC (lo reemplaza si existe).
    fn traer(&self, ruta: &str, destino: &Path) -> io::Result<()>;
}

/// Una carpeta del PC con la misma forma que la del celular (lo que el usuario copió a mano).
pub struct Carpeta(pub PathBuf);

impl Carpeta {
    fn dentro(&self, ruta: &str) -> io::Result<PathBuf> {
        Ok(partes(ruta)?.iter().fold(self.0.clone(), |r, p| r.join(p)))
    }
}

/// La única regla de rutas para todo [`Celular`] (la carpeta a mano y el cable): los pedazos de `ruta` sin `/` de sobra
/// ni `.`; con `..`, `\`, `:` o un carácter nulo no deja salir de la carpeta de WhatsApp.
pub(crate) fn partes(ruta: &str) -> io::Result<Vec<&str>> {
    let partes: Vec<&str> = ruta
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if partes
        .iter()
        .any(|p| *p == ".." || p.contains(['\\', ':', '\0']))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "esa ruta queda fuera de la carpeta de WhatsApp",
        ));
    }
    Ok(partes)
}

impl Celular for Carpeta {
    fn listar(&self, carpeta: &str) -> io::Result<Vec<(String, u64)>> {
        let mut lista = Vec::new();
        for e in std::fs::read_dir(self.dentro(carpeta)?)? {
            let e = e?;
            let m = e.metadata()?;
            if m.is_file() {
                lista.push((e.file_name().to_string_lossy().into_owned(), m.len()));
            }
        }
        lista.sort();
        Ok(lista)
    }

    fn traer(&self, ruta: &str, destino: &Path) -> io::Result<()> {
        std::fs::copy(self.dentro(ruta)?, destino).map(|_| ())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn una_carpeta_sirve_de_celular_y_no_deja_salir() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Databases")).unwrap();
        std::fs::write(dir.path().join("Databases/msgstore.db.crypt15"), b"abc").unwrap();
        let c = Carpeta(dir.path().to_path_buf());
        assert_eq!(
            c.listar("Databases").unwrap(),
            vec![("msgstore.db.crypt15".to_string(), 3)]
        );
        let destino = dir.path().join("copia");
        c.traer("Databases/msgstore.db.crypt15", &destino).unwrap();
        assert_eq!(std::fs::read(&destino).unwrap(), b"abc");
        assert!(c.traer("../fuera", &destino).is_err());
        assert!(c.listar("C:/Windows").is_err());
    }

    #[test]
    fn la_regla_de_rutas_no_deja_salir() {
        assert_eq!(
            partes("/Media//./WhatsApp Images/").unwrap(),
            vec!["Media", "WhatsApp Images"]
        );
        assert!(partes("").unwrap().is_empty());
        for mala in [
            "../",
            "Databases/../../..",
            "..\\Download",
            "C:/Windows",
            "./../x",
            "a\0b",
        ] {
            let e = partes(mala).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{mala}");
        }
    }
}
