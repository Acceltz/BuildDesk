//! 0.4.4 voz: BuildDesk.exe solo pide DLL de Windows al abrir. Una actualización trae solo BuildDesk.exe y
//! builddesk-consola.exe (`src/actualizar.rs`), así que nada más puede hacerles falta: la voz de Claude (sherpa-onnx y
//! onnxruntime) se carga al usarla, desde `datos\voz-claude`, y el codificador Opus va dentro del programa. La de
//! builddesk-consola.exe está en `apps/tablero/tests/sin_ventanas.rs`.

#![cfg(windows)]

use std::path::Path;

#[test]
fn builddesk_solo_pide_dll_de_windows() {
    let exe = Path::new(env!("CARGO_BIN_EXE_BuildDesk"));
    let dlls =
        pruebas::pe::dlls(exe).expect("BuildDesk.exe no se pudo leer como programa de Windows");
    assert!(dlls.iter().any(|d| d == "kernel32.dll"), "{dlls:?}");
    let ajenas: Vec<&String> = dlls
        .iter()
        .filter(|d| !pruebas::pe::es_de_windows(d))
        .collect();
    assert!(
        ajenas.is_empty(),
        "BuildDesk.exe pide DLL que no son de Windows: {ajenas:?}"
    );
    for d in &dlls {
        assert!(
            !["sherpa", "onnx", "opus"].iter().any(|p| d.contains(p)),
            "la voz no se enlaza al abrir: {d}"
        );
    }
}
