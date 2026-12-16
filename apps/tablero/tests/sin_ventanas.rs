//! Regla 13 de la versión 2: al usar el programa no puede aparecer ninguna ventana negra (consola). Todo programa
//! externo que lance el código de producción va con `creation_flags(0x0800_0000)` (CREATE_NO_WINDOW), como
//! `asistente/programa.rs`. Esta prueba lee el código de `apps/*/src` y `crates/*/src` y falla si un
//! `Command::new` no lo tiene cerca.

use std::fs;
use std::path::{Path, PathBuf};

/// Renglones después de `Command::new` en que debe estar la bandera (el armado de la orden).
const CERCA: usize = 25;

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
            if !tiene {
                sin_bandera.push(format!("{}:{}", archivo.display(), n + 1));
            }
        }
    }
    assert!(
        vistos >= 2,
        "debería ver por lo menos los de asistente/programa.rs"
    );
    assert!(
        sin_bandera.is_empty(),
        "estos programas externos abrirían una ventana negra; agregar creation_flags(0x0800_0000) // CREATE_NO_WINDOW: {sin_bandera:?}"
    );
}
