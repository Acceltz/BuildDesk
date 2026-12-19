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

/// 0.4.4 (pedido del usuario: «cambiale el nombre y que se llame solo claude, la gente no entiende que es un
/// orquestador»): lo que ve el usuario dice «Claude», nunca «orquestador». Por dentro siguen los nombres de siempre
/// (`orquestador.js`, `orquestador_lista`, `TABLERO_ORQUESTADOR`…), así que se busca la palabra suelta: en la
/// pantalla fuera de los comentarios, y en Rust dentro de los textos con espacios (lo que se muestra o se le dice a
/// Claude, que lo repetiría), sin las pruebas.
#[test]
fn el_usuario_ve_claude_y_no_orquestador() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut quedan = Vec::new();
    for e in std::fs::read_dir(app.join("ui")).unwrap() {
        let archivo = e.unwrap().path();
        let ext = archivo.extension().and_then(|x| x.to_str()).unwrap_or("");
        if !["js", "html", "css"].contains(&ext) {
            continue;
        }
        let texto = std::fs::read_to_string(&archivo).unwrap();
        for (n, linea) in texto.lines().enumerate() {
            let sin = linea.trim_start();
            if sin.starts_with("//") || sin.starts_with('*') || sin.starts_with("/*") {
                continue;
            }
            let linea = linea.split(" // ").next().unwrap_or(linea);
            if suelta(linea) {
                quedan.push(format!("{}:{}: {}", archivo.display(), n + 1, linea.trim()));
            }
        }
    }
    for carpeta in [app.join("src"), app.join("../tablero/src")] {
        for archivo in rust(&carpeta) {
            let texto = std::fs::read_to_string(&archivo).unwrap();
            let texto = texto.split("#[cfg(test)]").next().unwrap_or("");
            for (n, literal) in literales(texto) {
                if literal.contains(' ') && suelta(&literal) {
                    quedan.push(format!("{}:{}: {}", archivo.display(), n, literal.trim()));
                }
            }
        }
    }
    assert!(
        quedan.is_empty(),
        "el usuario vería «orquestador» (debe decir «Claude»):\n{}",
        quedan.join("\n")
    );
}

/// «orquestador» como palabra (no `orquestador_lista`, `orquestador.js`, `{ORQUESTADOR}`, `data-p="orquestador"`…).
fn suelta(linea: &str) -> bool {
    let bajo = linea.to_lowercase();
    let b = bajo.as_bytes();
    let pegado = |c: u8| c.is_ascii_alphanumeric() || b"_-{}\"'.(:/".contains(&c);
    bajo.match_indices("orquestador").any(|(i, p)| {
        let antes = i.checked_sub(1).map(|j| b[j]);
        let despues = b.get(i + p.len()).copied();
        !antes.is_some_and(pegado) && !despues.is_some_and(pegado)
    })
}

fn rust(carpeta: &Path) -> Vec<std::path::PathBuf> {
    let mut todos = Vec::new();
    for e in std::fs::read_dir(carpeta).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != "pruebas") {
                todos.extend(rust(&p));
            }
        } else if p.extension().is_some_and(|x| x == "rs")
            && p.file_name().is_some_and(|n| n != "pruebas.rs")
        {
            todos.push(p);
        }
    }
    todos
}

/// Los textos entre comillas de un archivo de Rust (con su línea), sin los comentarios.
fn literales(t: &str) -> Vec<(usize, String)> {
    let c: Vec<char> = t.chars().collect();
    let (mut i, mut linea, mut todos) = (0, 1, Vec::new());
    while i < c.len() {
        match c[i] {
            '\n' => {
                linea += 1;
                i += 1;
            }
            '/' if c.get(i + 1) == Some(&'/') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            // Un carácter ('a', '\n', '"') o una vida ('a): se salta sin tomarlo por un texto.
            '\'' => {
                if c.get(i + 1) == Some(&'\\') {
                    i += 2;
                    while i < c.len() && c[i] != '\'' {
                        i += 1;
                    }
                    i += 1;
                } else if c.get(i + 2) == Some(&'\'') {
                    i += 3;
                } else {
                    i += 1;
                }
            }
            'r' if (c.get(i + 1) == Some(&'"') || c.get(i + 1) == Some(&'#'))
                && !(i > 0 && (c[i - 1].is_alphanumeric() || c[i - 1] == '_')) =>
            {
                let mut j = i + 1;
                let mut hashes = 0;
                while c.get(j) == Some(&'#') {
                    hashes += 1;
                    j += 1;
                }
                if c.get(j) != Some(&'"') {
                    i += 1;
                    continue;
                }
                let inicio = linea;
                let mut s = String::new();
                j += 1;
                while j < c.len()
                    && !(c[j] == '"' && (0..hashes).all(|k| c.get(j + 1 + k) == Some(&'#')))
                {
                    if c[j] == '\n' {
                        linea += 1;
                    }
                    s.push(c[j]);
                    j += 1;
                }
                todos.push((inicio, s));
                i = j + 1 + hashes;
            }
            '"' => {
                let inicio = linea;
                let mut s = String::new();
                let mut j = i + 1;
                while j < c.len() && c[j] != '"' {
                    if c[j] == '\n' {
                        linea += 1;
                    }
                    if c[j] == '\\' {
                        j += 1;
                        if c.get(j) == Some(&'\n') {
                            linea += 1;
                        }
                    } else {
                        s.push(c[j]);
                    }
                    j += 1;
                }
                todos.push((inicio, s));
                i = j + 1;
            }
            _ => i += 1,
        }
    }
    todos
}
