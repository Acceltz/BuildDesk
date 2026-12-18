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

/// Versión 3.6 (n.º 428): el aviso de «Borrar de todos modos» dice lo que pasa en cada caso: con el más reciente
/// sano, que habría que recuperar uno más viejo; «BuildDesk hace otro enseguida», solo si es el de hoy.
#[test]
fn el_aviso_del_respaldo_dice_lo_que_pasa_en_cada_caso() {
    let js = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("ui")
            .join("respaldos.js"),
    )
    .unwrap();
    let inicio = js
        .find("function avisoRespaldo(")
        .expect("falta avisoRespaldo");
    let funcion = &js[inicio..inicio + js[inicio..].find("\n}\n").unwrap()];
    assert!(funcion.contains("\"ultimo_completo\""));
    assert!(funcion.contains("no habrá de dónde recuperarla"));
    assert!(funcion.contains("recuperar uno más viejo y se perderían los días"));
    assert!(funcion.contains(
        "nombre === hoy ? \" Como es el de hoy, BuildDesk hace otro enseguida.\" : \"\""
    ));
    assert!(
        !js.contains("(Si es el de hoy"),
        "el aviso de antes lo decía siempre"
    );
}

/// Versión 3.9: las tarjetas de las acciones del orquestador y «Hecho por Claude» llevan nombres de chats y asuntos
/// que escribió otra persona: todo va por `esc()`, nunca suelto en el HTML.
#[test]
fn las_acciones_escapan_todo_lo_que_muestran() {
    let js = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("ui")
            .join("acciones.js"),
    )
    .unwrap();
    for campo in ["descripcion", "aviso", "resultado", "id"] {
        assert!(
            !js.contains(&format!("${{a.{campo}}}")),
            "a.{campo} sin esc() en acciones.js"
        );
        assert!(
            js.contains(&format!("esc(a.{campo})")),
            "falta esc(a.{campo})"
        );
    }
}
