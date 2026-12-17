//! Versión 3.6: los archivos de la pantalla (`ui/*.js`) se cargan uno tras otro en la misma página, así que un nombre
//! de primer nivel (`const`, `let`, `class` o `function`) no puede repetirse entre dos archivos: el navegador da
//! «Identifier … has already been declared» y no carga el segundo archivo entero. Pasó en la 3.5 con `enLista`
//! (app.js y listas.js): la sección Listas quedaba sin funcionar.

use std::collections::HashMap;
use std::path::Path;

/// El nombre declarado al principio de una línea sin sangría, si lo hay.
fn declarado(linea: &str) -> Option<&str> {
    let resto = ["const ", "let ", "class ", "function ", "async function "]
        .iter()
        .find_map(|p| linea.strip_prefix(p))?;
    let fin = resto
        .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
        .unwrap_or(resto.len());
    (fin > 0).then(|| &resto[..fin])
}

#[test]
fn ningun_nombre_de_primer_nivel_se_repite_entre_archivos() {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
    let mut vistos: HashMap<String, String> = HashMap::new();
    let mut repetidos = Vec::new();
    for e in std::fs::read_dir(&ui).unwrap() {
        let ruta = e.unwrap().path();
        if ruta.extension().is_none_or(|x| x != "js") {
            continue;
        }
        let archivo = ruta.file_name().unwrap().to_string_lossy().into_owned();
        let texto = std::fs::read_to_string(&ruta).unwrap();
        for linea in texto.lines() {
            if let Some(nombre) = declarado(linea)
                && let Some(otro) = vistos.insert(nombre.to_string(), archivo.clone())
                && otro != archivo
            {
                repetidos.push(format!("{nombre}: {otro} y {archivo}"));
            }
        }
    }
    assert!(
        repetidos.is_empty(),
        "nombres repetidos entre archivos de la pantalla:\n{}",
        repetidos.join("\n")
    );
}
