//! Versión 3.2: el programa se llama BuildDesk (pedido del usuario: «Actualiza repositorio y todo en la app para que
//! ahora se llame BuildDesk»). En la pantalla (`ui/`) no puede quedar «Tablero», ni siquiera en un comentario (así la
//! prueba es simple y no hay que decidir qué se ve); tampoco los nombres de antes de los programas. Lo único con el
//! nombre viejo que sigue es la extensión de las copias de antes (`.tablero`, en minúscula), que se pueden cargar.

use std::path::Path;

#[test]
fn la_pantalla_y_la_ventana_dicen_builddesk() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut quedan = Vec::new();
    let mut archivos: Vec<_> = std::fs::read_dir(app.join("ui"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    archivos.push(app.join("tauri.conf.json"));
    for archivo in &archivos {
        let texto = std::fs::read_to_string(archivo).unwrap();
        for (n, linea) in texto.lines().enumerate() {
            if ["Tablero", "tablero.exe", "tablero-app"]
                .iter()
                .any(|v| linea.contains(v))
            {
                quedan.push(format!("{}:{}: {}", archivo.display(), n + 1, linea.trim()));
            }
        }
    }
    assert!(
        quedan.is_empty(),
        "queda el nombre de antes:\n{}",
        quedan.join("\n")
    );

    let conf: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(app.join("tauri.conf.json")).unwrap())
            .unwrap();
    assert_eq!(conf["productName"], "BuildDesk");
    assert_eq!(conf["app"]["windows"][0]["title"], "BuildDesk");
    // El identificador no cambia: de él sale la carpeta de WebView2 (lo guardado de la ventana).
    assert_eq!(conf["identifier"], "local.tablero.obras");
    let index = std::fs::read_to_string(app.join("ui/index.html")).unwrap();
    assert!(index.contains("<title>BuildDesk</title>"));
}

/// Los dos programas van en la misma carpeta y Windows no distingue mayúsculas: `BuildDesk.exe` y `builddesk.exe`
/// serían el mismo archivo. Por eso la consola (y el conector de Claude) es `builddesk-consola.exe`.
#[test]
fn los_dos_programas_no_se_tapan() {
    let app = Path::new(env!("CARGO_BIN_EXE_BuildDesk"))
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_lowercase();
    assert_eq!(app, "builddesk.exe");
    assert_ne!(app, tablero::claude::PROGRAMA.to_lowercase());
    assert_eq!(tablero::claude::PROGRAMA, "builddesk-consola.exe");
}
