//! Claves cifradas con DPAPI de Windows (`CryptProtectData` / `CryptUnprotectData`).
//!
//! Solo el mismo usuario de Windows en el mismo PC puede descifrarlas. Si se cambia de PC o de
//! usuario hay que volver a escribir las contraseñas: es a propósito.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HLOCAL, LocalFree, NTE_BAD_KEY_STATE};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::PCWSTR;

use crate::carpeta::Carpeta;
use crate::{Error, Resultado, archivo};

/// Entropía propia de la app: otra app del mismo usuario no descifra estas claves por accidente.
const ENTROPIA: &[u8] = b"TableroObras/claves/v1";

/// Cifra con DPAPI para el usuario actual de Windows.
pub fn cifrar(datos: &[u8]) -> Resultado<Vec<u8>> {
    let entrada = blob(datos);
    let entropia = blob(ENTROPIA);
    let mut salida = CRYPT_INTEGER_BLOB::default();
    // SAFETY: los blobs de entrada apuntan a datos vivos durante la llamada; la salida la
    // reserva Windows y se libera en `tomar`.
    unsafe {
        CryptProtectData(
            &entrada,
            PCWSTR::null(),
            Some(&entropia),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut salida,
        )
    }
    .map_err(|e| Error::Dpapi(e.message()))?;
    Ok(tomar(salida, false))
}

/// Descifra lo que cifró [`cifrar`] el mismo usuario en el mismo PC. Si la cifró otro usuario de Windows (u otro
/// PC), [`Error::ClaveAjena`].
pub fn descifrar(cifrado: &[u8]) -> Resultado<Vec<u8>> {
    let entrada = blob(cifrado);
    let entropia = blob(ENTROPIA);
    let mut salida = CRYPT_INTEGER_BLOB::default();
    // SAFETY: igual que en `cifrar`.
    unsafe {
        CryptUnprotectData(
            &entrada,
            None,
            Some(&entropia),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut salida,
        )
    }
    .map_err(|e| {
        if e.code() == NTE_BAD_KEY_STATE {
            Error::ClaveAjena(String::new())
        } else {
            Error::Dpapi(e.message())
        }
    })?;
    Ok(tomar(salida, true))
}

fn blob(datos: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: datos.len() as u32,
        pbData: datos.as_ptr() as *mut u8,
    }
}

/// Copia el blob que reservó Windows y lo libera (borrándolo antes si es texto claro).
fn tomar(b: CRYPT_INTEGER_BLOB, borrar: bool) -> Vec<u8> {
    if b.pbData.is_null() {
        return Vec::new();
    }
    // SAFETY: Windows entregó `cbData` bytes válidos en `pbData`, reservados con LocalAlloc.
    unsafe {
        let copia = std::slice::from_raw_parts(b.pbData, b.cbData as usize).to_vec();
        if borrar {
            std::ptr::write_bytes(b.pbData, 0, b.cbData as usize);
        }
        LocalFree(Some(HLOCAL(b.pbData.cast())));
        copia
    }
}

/// Ruta del archivo de una clave, p. ej. `claves\correo-obra@ejemplo.invalid.bin`.
pub fn ruta(carpeta: &Carpeta, nombre: &str) -> Resultado<PathBuf> {
    let valido = !nombre.is_empty()
        && !nombre.starts_with('.')
        && nombre
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '@'));
    if !valido {
        return Err(Error::NombreDeClave(nombre.to_string()));
    }
    Ok(carpeta.claves().join(format!("{nombre}.bin")))
}

/// La copia de la clave anterior (la que había antes de la última vez que se guardó).
fn anterior(destino: &Path) -> PathBuf {
    destino.with_extension("bin.anterior")
}

/// Guarda una clave cifrada (reemplaza la anterior si existía). Se escribe aparte, se fuerza al disco y se cambia
/// de nombre: si se va la luz, queda la de antes o la nueva, nunca una vacía. La de antes queda como `.anterior`
/// (la llave de Microsoft se reescribe cada pocos minutos; 4.4b, punto 7).
pub fn guardar(carpeta: &Carpeta, nombre: &str, secreto: &str) -> Resultado<()> {
    let destino = ruta(carpeta, nombre)?;
    let cifrado = cifrar(secreto.as_bytes())?;
    let temporal = destino.with_extension("bin.nuevo");
    let mut f = fs::File::create(&temporal).map_err(archivo(&temporal))?;
    f.write_all(&cifrado).map_err(archivo(&temporal))?;
    f.sync_all().map_err(archivo(&temporal))?;
    drop(f);
    // Solo una que sirve pasa a ser la anterior (una dañada no pisa la buena).
    if fs::read(&destino).is_ok_and(|b| descifrar(&b).is_ok()) {
        let copia = anterior(&destino);
        fs::copy(&destino, &copia).map_err(archivo(&copia))?;
    }
    fs::rename(&temporal, &destino).map_err(archivo(&destino))?;
    Ok(())
}

/// Lee y descifra una clave guardada con [`guardar`]. Si el archivo quedó dañado, usa la anterior. Si la guardó
/// otro usuario de Windows, [`Error::ClaveAjena`] (no es un error de la cuenta: 4.4b, punto 6).
pub fn leer(carpeta: &Carpeta, nombre: &str) -> Resultado<String> {
    let origen = ruta(carpeta, nombre)?;
    let abrir = |ruta: &Path| -> Resultado<String> {
        let cifrado = fs::read(ruta).map_err(archivo(ruta))?;
        let claro = descifrar(&cifrado).map_err(|e| match e {
            Error::ClaveAjena(_) => Error::ClaveAjena(nombre.to_string()),
            otro => otro,
        })?;
        String::from_utf8(claro).map_err(|_| Error::Dpapi("la clave descifrada no es texto".into()))
    };
    match abrir(&origen) {
        Err(e) if !matches!(e, Error::ClaveAjena(_)) && origen.exists() => {
            abrir(&anterior(&origen)).map_err(|_| e).inspect(|_| {
                tracing::warn!("La clave {nombre} estaba dañada: se usa la anterior");
            })
        }
        otro => otro,
    }
}

/// ¿La clave la guardó otra cuenta de Windows (y aquí no se puede abrir)?
pub fn es_ajena(carpeta: &Carpeta, nombre: &str) -> bool {
    matches!(leer(carpeta, nombre), Err(Error::ClaveAjena(_)))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    // Clave inventada para la prueba; nunca una real.
    const SECRETO: &str = "clave-de-prueba ñandú 123";

    #[test]
    fn ida_y_vuelta() {
        let cifrado = cifrar(SECRETO.as_bytes()).unwrap();
        assert_ne!(cifrado, SECRETO.as_bytes());
        assert_eq!(descifrar(&cifrado).unwrap(), SECRETO.as_bytes());
    }

    #[test]
    fn datos_alterados_no_se_descifran() {
        let mut cifrado = cifrar(SECRETO.as_bytes()).unwrap();
        let ultimo = cifrado.len() - 1;
        cifrado[ultimo] ^= 0xFF;
        assert!(matches!(descifrar(&cifrado), Err(Error::Dpapi(_))));
    }

    #[test]
    fn el_archivo_no_tiene_la_clave_en_texto_claro() {
        let tmp = tempfile::tempdir().unwrap();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        guardar(&carpeta, "correo-prueba@ejemplo.invalid", SECRETO).unwrap();
        let bytes = fs::read(ruta(&carpeta, "correo-prueba@ejemplo.invalid").unwrap()).unwrap();
        assert!(
            !bytes
                .windows(SECRETO.len())
                .any(|w| w == SECRETO.as_bytes())
        );
        assert_eq!(
            leer(&carpeta, "correo-prueba@ejemplo.invalid").unwrap(),
            SECRETO
        );
        // Guardar otra vez reemplaza.
        guardar(&carpeta, "correo-prueba@ejemplo.invalid", "otra").unwrap();
        assert_eq!(
            leer(&carpeta, "correo-prueba@ejemplo.invalid").unwrap(),
            "otra"
        );
    }

    #[test]
    fn una_clave_danada_al_guardar_usa_la_anterior() {
        let tmp = tempfile::tempdir().unwrap();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let nombre = "correo-ms@ejemplo.invalid";
        guardar(&carpeta, nombre, "token-1").unwrap();
        guardar(&carpeta, nombre, "token-2").unwrap();
        // Se fue la luz: el archivo quedó vacío.
        fs::write(ruta(&carpeta, nombre).unwrap(), b"").unwrap();
        assert_eq!(leer(&carpeta, nombre).unwrap(), "token-1");
        assert!(!es_ajena(&carpeta, nombre));
        // Guardar de nuevo no pone la dañada como anterior.
        guardar(&carpeta, nombre, "token-3").unwrap();
        fs::write(ruta(&carpeta, nombre).unwrap(), b"basura").unwrap();
        assert_eq!(leer(&carpeta, nombre).unwrap(), "token-1");
        assert!(
            !ruta(&carpeta, nombre)
                .unwrap()
                .with_extension("bin.nuevo")
                .exists()
        );
    }

    #[test]
    fn nombres_que_se_salen_de_la_carpeta_se_rechazan() {
        let tmp = tempfile::tempdir().unwrap();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        for malo in [
            "",
            "..",
            "../fuera",
            r"a\b",
            "a/b",
            ".oculto",
            "con espacio",
        ] {
            assert!(
                matches!(ruta(&carpeta, malo), Err(Error::NombreDeClave(_))),
                "{malo}"
            );
        }
    }
}
