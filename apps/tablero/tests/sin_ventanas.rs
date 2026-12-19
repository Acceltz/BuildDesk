//! Regla 13 de la versión 2: al usar el programa no puede aparecer ninguna ventana negra (consola). Todo programa
//! externo que lance el código de producción va con `creation_flags(0x0800_0000)` (CREATE_NO_WINDOW), como
//! `asistente/programa.rs`. Esta prueba lee el código de `apps/*/src` y `crates/*/src` y falla si un
//! `Command::new` no lo tiene cerca.
//!
//! Una sola excepción (paso 4.5j): «Abrir en terminal» abre a propósito una terminal de Windows, y solo cuando el
//! usuario toca ese botón. Vale únicamente para el `Command::new` de `apps/tablero/src/asistente/terminal.rs` que
//! lleva la marca en su mismo renglón; la marca en cualquier otro lugar no sirve, y una segunda también falla.

use std::fs;
use std::path::{Path, PathBuf};

/// Renglones después de `Command::new` en que debe estar la bandera (el armado de la orden).
const CERCA: usize = 25;

/// La única ventana pedida: el archivo y la marca que lleva su `Command::new` en el mismo renglón.
const EXCEPCION: (&str, &str) = ("apps/tablero/src/asistente/terminal.rs", "VENTANA PEDIDA");

fn archivos_rs(carpeta: &Path, lista: &mut Vec<PathBuf>) {
    let Ok(entradas) = fs::read_dir(carpeta) else {
        return;
    };
    for e in entradas.flatten() {
        let ruta = e.path();
        if ruta.is_dir() {
            archivos_rs(&ruta, lista);
        } else if ruta.extension().is_some_and(|x| x == "rs") {
            lista.push(ruta);
        }
    }
}

#[test]
fn todo_programa_externo_se_abre_sin_ventana() {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut archivos = Vec::new();
    for grupo in ["apps", "crates"] {
        for paquete in fs::read_dir(raiz.join(grupo)).unwrap().flatten() {
            archivos_rs(&paquete.path().join("src"), &mut archivos);
        }
    }
    assert!(
        archivos.len() > 20,
        "no encontró el código: {}",
        raiz.display()
    );

    let mut vistos = 0;
    let mut excepciones = Vec::new();
    let mut sin_bandera = Vec::new();
    for archivo in &archivos {
        let codigo = fs::read_to_string(archivo).unwrap();
        let renglones: Vec<&str> = codigo.lines().collect();
        for (n, renglon) in renglones.iter().enumerate() {
            let sin_comentario = renglon.split("//").next().unwrap_or_default();
            if !sin_comentario.contains("Command::new") {
                continue;
            }
            vistos += 1;
            let tiene = renglones[n..renglones.len().min(n + CERCA)]
                .iter()
                .any(|r| {
                    r.contains("creation_flags(")
                        && (r.contains("0x0800_0000") || r.contains("CREATE_NO_WINDOW"))
                });
            let donde = format!("{}:{}", archivo.display(), n + 1);
            let ruta = archivo.to_string_lossy().replace('\\', "/");
            if !tiene && ruta.ends_with(EXCEPCION.0) && renglon.contains(EXCEPCION.1) {
                excepciones.push(donde);
            } else if !tiene {
                sin_bandera.push(donde);
            }
        }
    }
    assert!(
        vistos >= 2,
        "debería ver por lo menos los de asistente/programa.rs"
    );
    assert_eq!(
        excepciones.len(),
        1,
        "la única ventana que el programa abre es la de «Abrir en terminal»: {excepciones:?}"
    );
    assert!(
        sin_bandera.is_empty(),
        "estos programas externos abrirían una ventana negra; agregar creation_flags(0x0800_0000) // CREATE_NO_WINDOW: {sin_bandera:?}"
    );
}

/// 0.4.4 voz: builddesk-consola.exe solo pide DLL de Windows al abrir (una actualización trae solo los dos programas;
/// la voz de Claude se carga al usarla). La de BuildDesk.exe está en `apps/escritorio/tests/arranque.rs`.
#[cfg(windows)]
#[test]
fn la_consola_solo_pide_dll_de_windows() {
    let exe = Path::new(env!("CARGO_BIN_EXE_builddesk-consola"));
    let dlls = pruebas::pe::dlls(exe)
        .expect("builddesk-consola.exe no se pudo leer como programa de Windows");
    assert!(dlls.iter().any(|d| d == "kernel32.dll"), "{dlls:?}");
    let ajenas: Vec<&String> = dlls
        .iter()
        .filter(|d| !pruebas::pe::es_de_windows(d))
        .collect();
    assert!(
        ajenas.is_empty(),
        "builddesk-consola.exe pide DLL que no son de Windows: {ajenas:?}"
    );
    assert!(
        !dlls
            .iter()
            .any(|d| ["sherpa", "onnx", "opus"].iter().any(|p| d.contains(p))),
        "la voz no se enlaza al abrir: {dlls:?}"
    );
}
