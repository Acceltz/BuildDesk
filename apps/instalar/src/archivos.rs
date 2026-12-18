//! Lo que se hace con los archivos al instalar y al desinstalar (sin nada de Windows: se prueba en una carpeta).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Los dos programas de BuildDesk (los mismos del zip de cada versión).
pub const PROGRAMAS: [&str; 2] = ["BuildDesk.exe", "builddesk-consola.exe"];
/// El desinstalador: el mismo instalador sin los programas.
pub const DESINSTALAR: &str = "desinstalar.exe";
/// Lo más grande que se saca del paquete por programa (BuildDesk pesa unos 60 MB).
const TOPE: u64 = 512 * 1024 * 1024;
const NUEVO: &str = ".nuevo";
const VIEJO: &str = ".viejo";

/// El zip de la versión que viene pegado al final del instalador: sus programas y dónde empieza.
pub struct Paquete {
    zip: zip::ZipArchive<File>,
    /// Hasta aquí llega el instalador solo (el desinstalador).
    pub inicio: u64,
}

/// Abre el paquete que trae `exe`. `Err`: el instalador no trae los programas (está incompleto o es la copia de
/// pruebas sin armar).
pub fn paquete(exe: &Path) -> Result<Paquete, String> {
    const INCOMPLETO: &str =
        "Este instalador está incompleto: bájelo otra vez de la página de BuildDesk.";
    let f = File::open(exe).map_err(|e| format!("No se pudo leer el instalador ({e})."))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|_| INCOMPLETO.to_string())?;
    for p in PROGRAMAS {
        zip.by_name(p).map_err(|_| INCOMPLETO.to_string())?;
    }
    let inicio = zip.offset();
    if inicio == 0 {
        return Err(INCOMPLETO.into());
    }
    Ok(Paquete { zip, inicio })
}

/// ¿Ese programa está abierto? (Windows no deja abrir para escribir un .exe que está corriendo.)
pub fn abierto(ruta: &Path) -> bool {
    ruta.is_file() && OpenOptions::new().write(true).open(ruta).is_err()
}

/// Pone los programas del paquete y el desinstalador en `programa`. Cada uno se escribe primero al lado
/// (`.nuevo`) y solo al final reemplaza al de antes; uno que está en uso (el conector, que Claude Desktop tiene
/// abierto) se aparta como `.viejo`, que BuildDesk borra al abrir.
pub fn poner(exe: &Path, p: &mut Paquete, programa: &Path) -> Result<(), String> {
    let texto = |e: io::Error| {
        format!(
            "No se pudo copiar BuildDesk en {} ({e}).",
            programa.display()
        )
    };
    fs::create_dir_all(programa).map_err(texto)?;
    for nombre in PROGRAMAS {
        let mut dentro = p
            .zip
            .by_name(nombre)
            .map_err(|e| format!("El instalador está dañado ({e}): bájelo otra vez."))?;
        let mut f = File::create(programa.join(format!("{nombre}{NUEVO}"))).map_err(texto)?;
        let n = io::copy(&mut (&mut dentro).take(TOPE + 1), &mut f).map_err(texto)?;
        if n > TOPE {
            return Err("El instalador está dañado: bájelo otra vez.".into());
        }
        f.sync_all().map_err(texto)?;
    }
    // El desinstalador: el comienzo del instalador, sin el paquete.
    let mut origen = File::open(exe).map_err(texto)?.take(p.inicio);
    let mut f = File::create(programa.join(format!("{DESINSTALAR}{NUEVO}"))).map_err(texto)?;
    io::copy(&mut origen, &mut f).map_err(texto)?;
    f.sync_all().map_err(texto)?;
    drop(f);
    for nombre in PROGRAMAS.iter().chain(&[DESINSTALAR]) {
        cambiar(programa, nombre).map_err(texto)?;
    }
    Ok(())
}

/// El `.nuevo` en lugar del de antes.
fn cambiar(programa: &Path, nombre: &str) -> io::Result<()> {
    let actual = programa.join(nombre);
    if actual.exists() && fs::remove_file(&actual).is_err() {
        fs::rename(&actual, libre(programa, nombre))?;
    }
    fs::rename(programa.join(format!("{nombre}{NUEVO}")), &actual)
}

/// Un nombre `.viejo` que no esté tomado.
fn libre(programa: &Path, nombre: &str) -> PathBuf {
    for n in 1..100 {
        let r = if n == 1 {
            programa.join(format!("{nombre}{VIEJO}"))
        } else {
            programa.join(format!("{nombre}.{n}{VIEJO}"))
        };
        if !r.exists() || fs::remove_file(&r).is_ok() {
            return r;
        }
    }
    programa.join(format!("{nombre}.{}{VIEJO}", std::process::id()))
}

/// Quita de `programa` lo que puso el instalador (y lo que dejaron las actualizaciones). Lo que no se puede borrar
/// porque está abierto (el desinstalador mismo, o el conector si Claude Desktop lo tiene) se mueve a `apartar`
/// (`datos\temporal`, que BuildDesk limpia) si la carpeta de datos existe; si no, se aparta como `.viejo` dentro de la
/// misma carpeta del programa (n.º 889: desinstalar nunca crea carpetas nuevas en el perfil; la próxima
/// desinstalación lo quita). Nada más se toca: ni `datos` si estuviera al lado, ni archivos ajenos. La
/// carpeta se borra solo si quedó vacía.
pub fn quitar(programa: &Path, apartar: &Path) -> Result<(), String> {
    let Ok(entradas) = fs::read_dir(programa) else {
        return Ok(());
    };
    let hay_datos = apartar.parent().is_some_and(Path::is_dir);
    let entradas: Vec<_> = entradas.flatten().collect();
    let mut quedan = Vec::new();
    for e in entradas {
        let nombre = e.file_name().to_string_lossy().to_string();
        let nuestro = PROGRAMAS
            .iter()
            .chain(&[DESINSTALAR])
            .any(|p| nombre.eq_ignore_ascii_case(p) || nombre.starts_with(&format!("{p}.")));
        if !nuestro || !e.path().is_file() {
            continue;
        }
        if fs::remove_file(e.path()).is_ok() {
            continue;
        }
        let destino = if hay_datos {
            let _ = fs::create_dir_all(apartar);
            apartar.join(format!("{}-{nombre}", std::process::id()))
        } else {
            libre(programa, &nombre)
        };
        if fs::rename(e.path(), &destino).is_err() {
            quedan.push(nombre);
        }
    }
    let _ = fs::remove_dir(programa);
    if quedan.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "No se pudo quitar {} (está abierto). Cierre Claude Desktop y vuelva a desinstalar.",
            quedan.join(", ")
        ))
    }
}

/// La versión de un texto como «builddesk-consola 0.4.3».
pub fn numero(texto: &str) -> Option<(u64, u64, u64)> {
    let v = texto.split_whitespace().last()?.trim_start_matches('v');
    let mut p = v.split('.').map(|x| x.parse::<u64>().ok());
    Some((p.next()??, p.next()??, p.next().flatten().unwrap_or(0)))
}

/// ¿La versión instalada (lo que dice `builddesk-consola --version`) es más nueva que `esta`?
pub fn instalada_mas_nueva(instalada: Option<&str>, esta: &str) -> bool {
    match (instalada.and_then(numero), numero(esta)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// Lo que dice `builddesk-consola.exe --version` en `programa` (sin ventana).
pub fn version_instalada(programa: &Path) -> Option<String> {
    let consola = programa.join(PROGRAMAS[1]);
    if !consola.is_file() {
        return None;
    }
    let mut orden = std::process::Command::new(&consola);
    orden.arg("--version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        orden.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let salida = orden.output().ok()?;
    let texto = String::from_utf8_lossy(&salida.stdout).trim().to_string();
    (salida.status.success() && !texto.is_empty()).then_some(texto)
}

/// Escribe `datos` en `ruta` (para las pruebas).
#[cfg(test)]
pub fn escribir(ruta: &Path, datos: &[u8]) {
    fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    fs::write(ruta, datos).unwrap();
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::io::Write;

    /// Un instalador de mentira: un «programa» cualquiera y, pegado al final, el zip con los dos programas.
    fn instalador(dir: &Path, con: &[(&str, &[u8])]) -> PathBuf {
        let exe = dir.join("BuildDesk-instalar.exe");
        let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        for (n, d) in con {
            zip.start_file(*n, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(d).unwrap();
        }
        let zip = zip.finish().unwrap().into_inner();
        let mut todo = b"MZ instalador de mentira".to_vec();
        todo.extend_from_slice(&zip);
        escribir(&exe, &todo);
        exe
    }

    #[test]
    fn instala_los_dos_programas_y_el_desinstalador() {
        let tmp = ::pruebas::carpeta();
        let exe = instalador(
            tmp.path(),
            &[
                ("BuildDesk.exe", b"app"),
                ("builddesk-consola.exe", b"consola"),
                ("LEAME.txt", b"x"),
            ],
        );
        let programa = tmp.path().join("Programs").join("BuildDesk");
        let mut p = paquete(&exe).unwrap();
        assert_eq!(p.inicio, b"MZ instalador de mentira".len() as u64);
        poner(&exe, &mut p, &programa).unwrap();
        assert_eq!(fs::read(programa.join("BuildDesk.exe")).unwrap(), b"app");
        assert_eq!(
            fs::read(programa.join("builddesk-consola.exe")).unwrap(),
            b"consola"
        );
        assert_eq!(
            fs::read(programa.join(DESINSTALAR)).unwrap(),
            b"MZ instalador de mentira",
            "el desinstalador es el instalador sin el paquete"
        );
        assert!(!programa.join("LEAME.txt").exists());
        // Otra vez encima (reinstalar o una versión nueva): reemplaza, sin dejar .nuevo.
        let exe = instalador(
            tmp.path(),
            &[
                ("BuildDesk.exe", b"app 2"),
                ("builddesk-consola.exe", b"consola 2"),
            ],
        );
        let mut p = paquete(&exe).unwrap();
        poner(&exe, &mut p, &programa).unwrap();
        assert_eq!(fs::read(programa.join("BuildDesk.exe")).unwrap(), b"app 2");
        let nombres: Vec<String> = fs::read_dir(&programa)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(nombres.len(), 3, "{nombres:?}");
    }

    #[test]
    fn sin_los_programas_dice_que_esta_incompleto() {
        let tmp = ::pruebas::carpeta();
        let solo = tmp.path().join("solo.exe");
        escribir(&solo, b"MZ sin paquete");
        assert!(paquete(&solo).err().unwrap().contains("incompleto"));
        let exe = instalador(tmp.path(), &[("BuildDesk.exe", b"app")]);
        assert!(paquete(&exe).err().unwrap().contains("incompleto"));
    }

    /// Desinstalar quita solo lo de BuildDesk: los datos y lo ajeno se quedan; lo abierto se aparta.
    #[test]
    fn desinstalar_no_toca_los_datos() {
        let tmp = ::pruebas::carpeta();
        let programa = tmp.path().join("BuildDesk");
        for n in [
            "BuildDesk.exe",
            "builddesk-consola.exe",
            "desinstalar.exe",
            "BuildDesk.exe.viejo",
            "builddesk-consola.exe.2.viejo",
        ] {
            escribir(&programa.join(n), b"x");
        }
        escribir(&programa.join("datos").join("tablero.db"), b"base");
        escribir(&programa.join("mio.txt"), b"ajeno");
        // (Que el desinstalador, en uso, se aparta en vez de borrarse se prueba a mano con el de verdad.)
        let apartar = tmp.path().join("datos").join("temporal");
        quitar(&programa, &apartar).unwrap();
        let quedan: Vec<String> = fs::read_dir(&programa)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(quedan.len(), 2, "{quedan:?}");
        assert_eq!(
            fs::read(programa.join("datos").join("tablero.db")).unwrap(),
            b"base"
        );
        assert!(programa.join("mio.txt").exists());
        // Sin nada más, la carpeta se va.
        let solo = tmp.path().join("Solo");
        escribir(&solo.join("BuildDesk.exe"), b"x");
        quitar(&solo, &apartar).unwrap();
        assert!(!solo.exists());
        assert!(quitar(&tmp.path().join("no-existe"), &apartar).is_ok());
        assert!(!apartar.exists(), "sin datos no crea datos\\temporal");
    }

    /// El programa puesto en memoria como lo pone Windows al correrlo.
    fn en_memoria(ruta: &Path) -> windows::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_READ, MapViewOfFile, PAGE_READONLY, SEC_IMAGE,
        };
        let f = fs::File::open(ruta).unwrap();
        // SAFETY: el archivo está abierto durante la llamada; el mapeo se cierra y la vista queda hasta UnmapViewOfFile.
        unsafe {
            let mapeo = CreateFileMappingW(
                HANDLE(f.as_raw_handle()),
                None,
                PAGE_READONLY | SEC_IMAGE,
                0,
                0,
                windows::core::PCWSTR::null(),
            )
            .unwrap();
            let vista = MapViewOfFile(mapeo, FILE_MAP_READ, 0, 0, 0);
            assert!(!vista.Value.is_null());
            CloseHandle(mapeo).unwrap();
            vista
        }
    }

    /// N.º 889: lo abierto (aquí, un archivo con el candado de Windows tomado) se aparta en la carpeta de datos solo si
    /// esa carpeta existe; si no, dentro de la del programa, sin crear `datos\temporal`.
    #[test]
    fn lo_abierto_se_aparta_sin_crear_carpetas_nuevas() {
        let tmp = ::pruebas::carpeta();
        for con_datos in [false, true] {
            let raiz = tmp.path().join(if con_datos { "con" } else { "sin" });
            let programa = raiz.join("BuildDesk");
            escribir(&programa.join("BuildDesk.exe"), b"x");
            // Un programa de verdad (el de esta prueba, hecho aquí), para ponerlo en memoria como programa.
            fs::copy(
                std::env::current_exe().unwrap(),
                programa.join("desinstalar.exe"),
            )
            .unwrap();
            let datos = raiz.join("datos");
            if con_datos {
                fs::create_dir_all(&datos).unwrap();
            }
            // En memoria, como el desinstalador mientras corre: Windows no deja borrarlo, sí cambiarle el nombre.
            let vista = en_memoria(&programa.join("desinstalar.exe"));
            assert!(fs::remove_file(programa.join("desinstalar.exe")).is_err());
            let r = quitar(&programa, &datos.join("temporal"));
            // SAFETY: la vista la abrió `en_memoria` y se cierra una vez.
            unsafe { windows::Win32::System::Memory::UnmapViewOfFile(vista).unwrap() };
            r.unwrap();
            assert!(!programa.join("BuildDesk.exe").exists());
            assert!(!programa.join("desinstalar.exe").exists());
            if con_datos {
                assert_eq!(fs::read_dir(datos.join("temporal")).unwrap().count(), 1);
            } else {
                assert!(!datos.exists(), "no crea la carpeta de datos");
                let quedan: Vec<_> = fs::read_dir(&programa)
                    .unwrap()
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect();
                assert_eq!(quedan, ["desinstalar.exe.viejo"]);
                // La próxima vez se quita.
                quitar(&programa, &datos.join("temporal")).unwrap();
                assert!(!programa.exists());
            }
        }
    }

    #[test]
    fn la_version_instalada_mas_nueva_no_se_pisa() {
        assert!(instalada_mas_nueva(
            Some("builddesk-consola 0.4.5"),
            "0.4.3"
        ));
        assert!(!instalada_mas_nueva(
            Some("builddesk-consola 0.4.3"),
            "0.4.3"
        ));
        assert!(!instalada_mas_nueva(
            Some("builddesk-consola 0.4.2"),
            "0.4.3"
        ));
        assert!(instalada_mas_nueva(
            Some("builddesk-consola 0.10.0"),
            "0.4.3"
        ));
        assert!(!instalada_mas_nueva(None, "0.4.3"));
        assert!(!instalada_mas_nueva(Some("raro"), "0.4.3"));
    }
}
