//! Claves cifradas con DPAPI de Windows (`CryptProtectData` / `CryptUnprotectData`).
//!
//! Versión 0.4.3 (pedido del usuario: «prefiero el candado que cualquier cuenta del pc puede abrir para no reconectar
//! nada»): se cifran con el alcance de **la máquina** (`CRYPTPROTECT_LOCAL_MACHINE`), así que cualquier cuenta de
//! Windows de este PC las abre (las dos cuentas usan la misma carpeta de datos). En otro PC no se abren: es a
//! propósito (para llevar BuildDesk a otro PC está la copia completa `.builddesk`). Las de antes, con el alcance de
//! un usuario, se siguen leyendo y se pasan solas al abrir BuildDesk en la cuenta que las guardó
//! ([`pasar_a_maquina`]).
//!
//! Un archivo de máquina empieza con [`MAQUINA`] y sigue el blob de DPAPI; uno de antes (de usuario) es el blob solo.
//!
//! Revisión de la 0.4.3 (n.º 885): el alcance de máquina solo cuando los datos van junto al programa (la carpeta que
//! usan varias cuentas, [`Carpeta::claves_de_maquina`]). En la carpeta del usuario (la del instalador) se guardan con
//! el alcance de esa cuenta, como antes: con el de máquina, quien se lleve el PC (o el disco, si no está cifrado con
//! BitLocker) podría abrirlas sin la clave de Windows. Descifrar abre siempre las dos formas.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HLOCAL, LocalFree, NTE_BAD_KEY_STATE};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_LOCAL_MACHINE, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    CryptUnprotectData,
};
use windows::core::PCWSTR;

use crate::carpeta::Carpeta;
use crate::{Error, Resultado, archivo};

/// Entropía propia de la app: no es secreta, pero otro programa del PC no descifra estas claves por casualidad.
const ENTROPIA: &[u8] = b"TableroObras/claves/v1";

/// Marca del principio de una clave de máquina (0.4.3). Un blob de DPAPI empieza con su versión (`01 00 00 00`),
/// así que nunca se confunde con esta marca.
const MAQUINA: &[u8] = b"BuildDesk/maquina/1\n";

/// Cifra con DPAPI para cualquier cuenta de Windows de este PC (alcance de máquina, con la marca [`MAQUINA`]).
pub fn cifrar(datos: &[u8]) -> Resultado<Vec<u8>> {
    let mut salida = MAQUINA.to_vec();
    salida.extend(proteger(datos, true)?);
    Ok(salida)
}

/// Cifra como corresponde a la carpeta: de máquina si los datos van junto al programa, si no solo para esta cuenta.
pub fn cifrar_para(carpeta: &Carpeta, datos: &[u8]) -> Resultado<Vec<u8>> {
    if carpeta.claves_de_maquina() {
        cifrar(datos)
    } else {
        proteger(datos, false)
    }
}

/// Cifra con DPAPI: para la máquina o (como antes de la 0.4.3) solo para la cuenta de Windows de ahora.
fn proteger(datos: &[u8], maquina: bool) -> Resultado<Vec<u8>> {
    let entrada = blob(datos);
    let entropia = blob(ENTROPIA);
    let mut salida = CRYPT_INTEGER_BLOB::default();
    let banderas = if maquina {
        CRYPTPROTECT_UI_FORBIDDEN | CRYPTPROTECT_LOCAL_MACHINE
    } else {
        CRYPTPROTECT_UI_FORBIDDEN
    };
    // SAFETY: los blobs de entrada apuntan a datos vivos durante la llamada; la salida la
    // reserva Windows y se libera en `tomar`.
    unsafe {
        CryptProtectData(
            &entrada,
            PCWSTR::null(),
            Some(&entropia),
            None,
            None,
            banderas,
            &mut salida,
        )
    }
    .map_err(|e| Error::Dpapi(e.message()))?;
    Ok(tomar(salida, false))
}

/// ¿Es de las de antes (alcance de un usuario de Windows)?
fn es_de_usuario(cifrado: &[u8]) -> bool {
    !cifrado.starts_with(MAQUINA)
}

/// Descifra lo que cifró [`cifrar`] en este PC (o, de antes de la 0.4.3, lo que cifró esta cuenta de Windows): primero
/// la forma de máquina, después la de usuario. Si es de usuario y la cifró otra cuenta de Windows (o es de otro PC),
/// [`Error::ClaveAjena`].
pub fn descifrar(cifrado: &[u8]) -> Resultado<Vec<u8>> {
    let blob_dpapi = cifrado.strip_prefix(MAQUINA).unwrap_or(cifrado);
    let entrada = blob(blob_dpapi);
    let entropia = blob(ENTROPIA);
    let mut salida = CRYPT_INTEGER_BLOB::default();
    // SAFETY: igual que en `proteger`.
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
    let cifrado = cifrar_para(carpeta, secreto.as_bytes())?;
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

/// Lo que hizo [`pasar_a_maquina`]: los nombres de las claves (nunca su valor).
#[derive(Debug, Default, PartialEq)]
pub struct Paso {
    /// Las que eran de esta cuenta de Windows y ya abren en cualquier cuenta.
    pub pasadas: Vec<String>,
    /// Las de otra cuenta de Windows: se pasan cuando se abra BuildDesk allá. No se tocan.
    pub de_otra_cuenta: Vec<String>,
}

/// Lo que queda a medio pasar si se va la luz: se borra la próxima vez (la clave de antes sigue entera).
const PASANDO: &str = ".pasando";

/// Versión 0.4.3: al abrir BuildDesk, cada clave de las de antes (alcance de usuario) que esta cuenta de Windows puede
/// abrir se cifra otra vez con el alcance de la máquina, sin pedir nada. También su copia `.anterior`. Por cada una:
/// se escribe aparte, se fuerza al disco, se comprueba que se abre y da lo mismo, y solo entonces reemplaza a la de
/// antes (si algo falla, la de antes queda como estaba: nunca se pierde). Las que no se abren aquí (de la otra cuenta
/// de Windows, o dañadas) no se tocan.
pub fn pasar_a_maquina(carpeta: &Carpeta) -> Paso {
    let mut paso = Paso::default();
    // N.º 885: en la carpeta de una sola cuenta (la del instalador) se quedan como están.
    if !carpeta.claves_de_maquina() {
        return paso;
    }
    let Ok(entradas) = fs::read_dir(carpeta.claves()) else {
        return paso;
    };
    let mut archivos: Vec<PathBuf> = entradas.flatten().map(|e| e.path()).collect();
    archivos.sort();
    for ruta in archivos {
        let nombre = ruta
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if nombre.ends_with(PASANDO) {
            let _ = fs::remove_file(&ruta);
            continue;
        }
        let (clave, principal) = match (
            nombre.strip_suffix(".bin"),
            nombre.strip_suffix(".bin.anterior"),
        ) {
            (Some(c), _) => (c.to_string(), true),
            (None, Some(c)) => (c.to_string(), false),
            _ => continue,
        };
        match pasar_una(&ruta) {
            Ok(true) if principal => paso.pasadas.push(clave),
            Ok(_) => {}
            Err(Error::ClaveAjena(_)) if principal => paso.de_otra_cuenta.push(clave),
            Err(e) => tracing::warn!("La clave {clave} no se pudo pasar a todas las cuentas: {e}"),
        }
    }
    paso
}

/// Pasa un archivo a la forma de máquina. `Ok(false)` si ya lo estaba.
fn pasar_una(ruta: &Path) -> Resultado<bool> {
    let antes = fs::read(ruta).map_err(archivo(ruta))?;
    if !es_de_usuario(&antes) {
        return Ok(false);
    }
    let claro = descifrar(&antes)?;
    let nuevo = cifrar(&claro)?;
    let mut aparte = ruta.as_os_str().to_owned();
    aparte.push(PASANDO);
    let aparte = PathBuf::from(aparte);
    let escribir = || -> Resultado<()> {
        let mut f = fs::File::create(&aparte).map_err(archivo(&aparte))?;
        f.write_all(&nuevo).map_err(archivo(&aparte))?;
        f.sync_all().map_err(archivo(&aparte))?;
        drop(f);
        // Antes de reemplazar: lo escrito se abre y da lo mismo.
        let escrito = fs::read(&aparte).map_err(archivo(&aparte))?;
        if es_de_usuario(&escrito) || descifrar(&escrito)? != claro {
            return Err(Error::Dpapi(
                "la clave pasada no dio lo mismo al abrirla".into(),
            ));
        }
        fs::rename(&aparte, ruta).map_err(archivo(ruta))
    };
    escribir().inspect_err(|_| {
        let _ = fs::remove_file(&aparte);
    })?;
    Ok(true)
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
        let tmp = ::pruebas::carpeta();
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
        let tmp = ::pruebas::carpeta();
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

    /// 0.4.3: lo nuevo se guarda con el alcance de la máquina (cualquier cuenta de Windows de este PC lo abre).
    #[test]
    fn lo_nuevo_es_de_maquina() {
        let cifrado = cifrar(SECRETO.as_bytes()).unwrap();
        assert!(cifrado.starts_with(MAQUINA) && !es_de_usuario(&cifrado));
        assert_eq!(descifrar(&cifrado).unwrap(), SECRETO.as_bytes());
        // Sin la entropía de BuildDesk no se abre (otro programa no la lee por casualidad).
        let mut salida = CRYPT_INTEGER_BLOB::default();
        let entrada = blob(&cifrado[MAQUINA.len()..]);
        // SAFETY: igual que en `descifrar`.
        let sin_entropia = unsafe {
            CryptUnprotectData(
                &entrada,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut salida,
            )
        };
        assert!(sin_entropia.is_err());
    }

    /// 0.4.3: las de antes (de una cuenta de Windows) se leen y se pasan a la máquina sin cambiar su valor, también
    /// la copia `.anterior`; pasar otra vez no hace nada.
    #[test]
    fn las_de_antes_se_leen_y_se_pasan_a_la_maquina() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let nombre = "correo-viejo@ejemplo.invalid";
        let principal = ruta(&carpeta, nombre).unwrap();
        let copia = anterior(&principal);
        fs::write(&principal, proteger(SECRETO.as_bytes(), false).unwrap()).unwrap();
        fs::write(&copia, proteger(b"la-de-antes", false).unwrap()).unwrap();
        assert!(es_de_usuario(&fs::read(&principal).unwrap()));
        assert_eq!(
            leer(&carpeta, nombre).unwrap(),
            SECRETO,
            "se lee antes de pasarla"
        );

        let paso = pasar_a_maquina(&carpeta);
        assert_eq!(paso.pasadas, [nombre]);
        assert!(paso.de_otra_cuenta.is_empty());
        for r in [&principal, &copia] {
            assert!(!es_de_usuario(&fs::read(r).unwrap()), "{}", r.display());
        }
        assert_eq!(leer(&carpeta, nombre).unwrap(), SECRETO);
        assert_eq!(
            descifrar(&fs::read(&copia).unwrap()).unwrap(),
            b"la-de-antes"
        );
        assert_eq!(pasar_a_maquina(&carpeta), Paso::default(), "una sola vez");
        assert_eq!(
            fs::read_dir(carpeta.claves()).unwrap().count(),
            2,
            "sin restos"
        );
    }

    /// N.º 885: con los datos en la carpeta del usuario (el instalador) las claves son solo de esa cuenta de Windows,
    /// no se pasan a la máquina, y se leen igual las de máquina que ya hubiera (por ejemplo, copiadas a mano).
    #[test]
    fn en_la_carpeta_del_usuario_las_claves_son_de_esa_cuenta() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap().con_claves_de_usuario();
        guardar(&carpeta, "correo-solo@ejemplo.invalid", SECRETO).unwrap();
        let principal = ruta(&carpeta, "correo-solo@ejemplo.invalid").unwrap();
        assert!(es_de_usuario(&fs::read(&principal).unwrap()));
        assert_eq!(
            leer(&carpeta, "correo-solo@ejemplo.invalid").unwrap(),
            SECRETO
        );
        assert_eq!(pasar_a_maquina(&carpeta), Paso::default());
        assert!(es_de_usuario(&fs::read(&principal).unwrap()), "no se pasa");
        fs::write(ruta(&carpeta, "de-maquina").unwrap(), cifrar(b"m").unwrap()).unwrap();
        assert_eq!(
            leer(&carpeta, "de-maquina").unwrap(),
            "m",
            "las dos formas se abren"
        );
        // Junto al programa (la de siempre): de máquina.
        let comun = Carpeta::en(tmp.path().join("otra")).unwrap();
        guardar(&comun, "c", SECRETO).unwrap();
        assert!(!es_de_usuario(
            &fs::read(ruta(&comun, "c").unwrap()).unwrap()
        ));
    }

    /// 0.4.3: una clave que no se abre aquí (dañada, o de la otra cuenta de Windows) no se toca, y lo que quedó a
    /// medio pasar de una vez anterior se borra (la de antes sigue entera).
    #[test]
    fn la_que_no_se_abre_no_se_toca() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let danada = ruta(&carpeta, "danada").unwrap();
        fs::write(&danada, b"basura").unwrap();
        let buena = ruta(&carpeta, "buena").unwrap();
        fs::write(&buena, proteger(b"x", false).unwrap()).unwrap();
        let mut resto = buena.as_os_str().to_owned();
        resto.push(PASANDO);
        fs::write(&resto, b"a medias").unwrap();
        let paso = pasar_a_maquina(&carpeta);
        assert_eq!(paso.pasadas, ["buena"]);
        assert_eq!(fs::read(&danada).unwrap(), b"basura");
        assert!(!std::path::Path::new(&resto).exists());
        assert_eq!(leer(&carpeta, "buena").unwrap(), "x");
        // Sin carpeta de claves no pasa nada.
        fs::remove_dir_all(carpeta.claves()).unwrap();
        assert_eq!(pasar_a_maquina(&carpeta), Paso::default());
    }

    #[test]
    fn nombres_que_se_salen_de_la_carpeta_se_rechazan() {
        let tmp = ::pruebas::carpeta();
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
