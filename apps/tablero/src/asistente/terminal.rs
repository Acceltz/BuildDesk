//! Paso 4.5i: «Abrir en terminal». Abre la misma conversación de Claude Code (`claude --resume <sesión>`) en una
//! terminal de Windows (Windows Terminal si está, si no PowerShell), en su carpeta (`datos\claude-fijas\<clave>`), con los mismos argumentos que
//! el panel (permisos de `programa::permisos`, el conector del Tablero —el de la etiqueta, si es de una etiqueta— y
//! sus instrucciones), salvo lo que solo sirve sin nadie mirando (`-p` y la salida en JSON).
//!
//! Es la ÚNICA ventana que abre el programa, y solo cuando el usuario toca el botón (la excepción está anotada en
//! `tests/sin_ventanas.rs`). Las pruebas solo arman la orden ([`armar`]); nunca la abren.
//!
//! Lo largo (la configuración del conector, los permisos y las instrucciones) va en archivos en `datos\claude-terminal`
//! (fuera de la carpeta donde Claude escribe), y PowerShell recibe todo con `-EncodedCommand`: así ninguna comilla,
//! espacio o salto de línea se pierde en el camino.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use base64::Engine;

use super::programa::{ENTORNO, Programa};

/// Lo que se abre: el programa, sus argumentos y la carpeta. Solo la arma [`armar`] (los campos no se pueden poner
/// desde fuera), para que «Abrir en terminal» no sirva para abrir otra cosa.
#[derive(Debug, Clone, PartialEq)]
pub struct Orden {
    pub(crate) programa: PathBuf,
    pub(crate) args: Vec<String>,
    pub(crate) carpeta: PathBuf,
    /// PowerShell suelto necesita su propia consola (el Tablero no tiene).
    pub(crate) consola_nueva: bool,
}

/// Dónde están las terminales de este PC.
#[derive(Debug, Clone, PartialEq)]
pub struct Terminales {
    pub windows_terminal: Option<PathBuf>,
    pub powershell: PathBuf,
}

/// Busca Windows Terminal (`wt.exe`, un alias de la Tienda: se mira que exista sin seguirlo) y PowerShell.
pub fn buscar_terminales() -> Terminales {
    let mut lugares: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| {
            std::env::split_paths(&p)
                .map(|d| d.join("wt.exe"))
                .collect()
        })
        .unwrap_or_default();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        lugares.push(
            Path::new(&local)
                .join("Microsoft")
                .join("WindowsApps")
                .join("wt.exe"),
        );
    }
    let windows_terminal = lugares
        .into_iter()
        .find(|p| std::fs::symlink_metadata(p).is_ok());
    let powershell = std::env::var_os("SystemRoot")
        .map(|r| {
            Path::new(&r)
                .join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe")
        })
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("powershell.exe"));
    Terminales {
        windows_terminal,
        powershell,
    }
}

/// Lo que PowerShell toma como comilla simple: la normal y las tipográficas ‘ ’ ‚ ‛ (U+2018 a U+201B).
const COMILLAS_SIMPLES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'];

/// Un texto entre comillas simples de PowerShell: cada comilla de adentro (también las tipográficas, que PowerShell
/// toma como simples) se dobla repitiendo ese mismo carácter, así el texto queda en un solo argumento literal y no
/// puede cerrar la comilla y meter otro comando.
fn comillas(t: &str) -> String {
    let mut s = String::with_capacity(t.len() + 2);
    s.push('\'');
    for c in t.chars() {
        if COMILLAS_SIMPLES.contains(&c) {
            s.push(c);
        }
        s.push(c);
    }
    s.push('\'');
    s
}

/// Los argumentos del panel, para una terminal con alguien mirando: sin `-p` ni la salida en JSON; lo largo en
/// archivos dentro de `archivos` (con `clave` en el nombre). Todo lo demás (herramientas, permisos, conector,
/// carpetas, sesión, nombre) queda igual.
fn para_terminal(panel: &[String], archivos: &Path, clave: &str) -> Result<Vec<String>> {
    std::fs::create_dir_all(archivos)?;
    let mut a = Vec::new();
    let mut i = panel.iter();
    while let Some(x) = i.next() {
        let valor = |i: &mut std::slice::Iter<String>| -> Result<String> {
            i.next()
                .cloned()
                .with_context(|| format!("falta el valor de {x}"))
        };
        let archivo = |nombre: &str, contenido: &str| -> Result<String> {
            let ruta = archivos.join(format!("{clave}.{nombre}"));
            std::fs::write(&ruta, contenido)
                .with_context(|| format!("al escribir {}", ruta.display()))?;
            Ok(ruta.display().to_string())
        };
        match x.as_str() {
            "-p" | "--verbose" => {}
            "--output-format" => {
                valor(&mut i)?;
            }
            "--mcp-config" => {
                let v = valor(&mut i)?;
                a.extend([x.clone(), archivo("mcp.json", &v)?]);
            }
            "--settings" => {
                let v = valor(&mut i)?;
                a.extend([x.clone(), archivo("ajustes.json", &v)?]);
            }
            "--append-system-prompt" => {
                let v = valor(&mut i)?;
                a.extend([
                    "--append-system-prompt-file".into(),
                    archivo("instrucciones.txt", &v)?,
                ]);
            }
            // Vacío no pasa bien por PowerShell 5: `--setting-sources=` es lo mismo (ninguna configuración).
            "--setting-sources" => {
                let v = valor(&mut i)?;
                a.push(format!("--setting-sources={v}"));
            }
            _ => a.push(x.clone()),
        }
    }
    if a.iter().any(|x| x.is_empty()) {
        bail!("un argumento quedó vacío y PowerShell lo perdería");
    }
    Ok(a)
}

/// Lo que corre PowerShell: el entorno de Claude Code del panel (sin memoria ni CLAUDE.md), la carpeta y Claude.
fn guion(claude: &Programa, args: &[String], cwd: &Path) -> String {
    let mut g: Vec<String> = ENTORNO
        .iter()
        .map(|(k, v)| format!("$env:{k} = {}", comillas(v)))
        .collect();
    g.push("Remove-Item Env:CLAUDECODE -ErrorAction SilentlyContinue".into());
    g.push(format!(
        "Set-Location -LiteralPath {}",
        comillas(&cwd.display().to_string())
    ));
    let mut linea = format!("& {}", comillas(&claude.exe.display().to_string()));
    for x in claude
        .antes
        .iter()
        .map(|o| o.to_string_lossy().into_owned())
        .chain(args.iter().cloned())
    {
        linea.push(' ');
        linea.push_str(&comillas(&x));
    }
    g.push(linea);
    g.join("; ")
}

/// `-EncodedCommand` de PowerShell: el guion en UTF-16LE y base64.
fn codificado(guion: &str) -> String {
    let bytes: Vec<u8> = guion.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Arma la orden (y deja sus archivos en `archivos`) sin abrir nada.
pub fn armar(
    claude: &Programa,
    panel: &[String],
    cwd: &Path,
    archivos: &Path,
    clave: &str,
    terminales: &Terminales,
) -> Result<Orden> {
    let args = para_terminal(panel, archivos, clave)?;
    let ps = vec![
        "-NoLogo".to_string(),
        "-NoProfile".into(),
        "-NoExit".into(),
        "-EncodedCommand".into(),
        codificado(&guion(claude, &args, cwd)),
    ];
    Ok(match &terminales.windows_terminal {
        Some(wt) => {
            let mut a = vec![
                "-d".to_string(),
                cwd.display().to_string(),
                terminales.powershell.display().to_string(),
            ];
            a.extend(ps);
            Orden {
                programa: wt.clone(),
                args: a,
                carpeta: cwd.to_path_buf(),
                consola_nueva: false,
            }
        }
        None => Orden {
            programa: terminales.powershell.clone(),
            args: ps,
            carpeta: cwd.to_path_buf(),
            consola_nueva: true,
        },
    })
}

/// Abre la terminal. La única ventana del programa: solo se llama cuando el usuario toca «Abrir en terminal», y solo
/// abre Windows Terminal o PowerShell de este PC.
pub fn abrir(orden: &Orden) -> Result<()> {
    let t = buscar_terminales();
    if !es_terminal(&orden.programa, &t) {
        bail!("«Abrir en terminal» solo abre Windows Terminal o PowerShell.");
    }
    std::fs::create_dir_all(&orden.carpeta)?;
    let mut c = std::process::Command::new(&orden.programa); // VENTANA PEDIDA: «Abrir en terminal» (sin_ventanas.rs)
    c.args(&orden.args).current_dir(&orden.carpeta);
    #[cfg(windows)]
    if orden.consola_nueva {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0000_0010); // CREATE_NEW_CONSOLE: aquí sí se quiere la ventana
    }
    c.spawn().context("no se pudo abrir la terminal")?;
    Ok(())
}

fn es_terminal(programa: &Path, t: &Terminales) -> bool {
    programa == t.powershell || t.windows_terminal.as_deref() == Some(programa)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Lee los argumentos de `& 'exe' 'a' 'b'…` como PowerShell: cualquiera de las comillas simples abre y cierra,
    /// y dentro, una comilla seguida de otra es una comilla literal.
    fn argumentos_de(linea: &str) -> Vec<String> {
        let mut args = Vec::new();
        let mut c = linea.chars().peekable();
        while let Some(x) = c.next() {
            if !COMILLAS_SIMPLES.contains(&x) {
                assert!(
                    x == ' ' || x == '&',
                    "fuera de comillas quedó {x:?} en {linea}"
                );
                continue;
            }
            let mut a = String::new();
            loop {
                let y = c.next().expect("comilla sin cerrar");
                if COMILLAS_SIMPLES.contains(&y) {
                    if c.peek().is_some_and(|z| COMILLAS_SIMPLES.contains(z)) {
                        a.push(c.next().unwrap());
                        continue;
                    }
                    break;
                }
                a.push(y);
            }
            args.push(a);
        }
        args
    }

    /// Una etiqueta con comillas tipográficas, `;`, `&` o saltos de línea no rompe la orden ni mete otro comando:
    /// queda un solo argumento con el nombre tal cual (sin saltos de línea, que quita `nombre_seguro`).
    #[test]
    fn un_nombre_raro_queda_en_un_solo_argumento() {
        let claude = Programa {
            exe: PathBuf::from(r"C:\x\claude.exe"),
            antes: Vec::new(),
            ruta: PathBuf::from("claude.exe"),
        };
        for etiqueta in [
            "Obra d’Ávila",
            "x’; Start-Process calc; ’",
            "a‘b‚c‛d'e",
            "uno; dos & tres\n$(calc)\r`n",
        ] {
            let nombre = super::super::fijas::nombre_sesion(etiqueta);
            assert!(
                !nombre.contains('\n') && !nombre.contains('\r'),
                "{nombre:?}"
            );
            let args = vec!["--name".to_string(), nombre.clone()];
            let g = guion(&claude, &args, Path::new(r"C:\datos\claude"));
            let linea = g.split("; & ").last().unwrap();
            assert_eq!(
                argumentos_de(&format!("& {linea}")),
                [r"C:\x\claude.exe".to_string(), "--name".into(), nombre],
                "{g}"
            );
        }
    }

    #[test]
    fn abrir_solo_abre_una_terminal() {
        let t = Terminales {
            windows_terminal: Some(PathBuf::from(r"C:\a\wt.exe")),
            powershell: PathBuf::from(r"C:\w\powershell.exe"),
        };
        assert!(es_terminal(Path::new(r"C:\a\wt.exe"), &t));
        assert!(es_terminal(Path::new(r"C:\w\powershell.exe"), &t));
        assert!(!es_terminal(Path::new(r"C:\w\calc.exe"), &t));
        let otra = Orden {
            programa: PathBuf::from(r"C:\Windows\System32\calc.exe"),
            args: Vec::new(),
            carpeta: std::env::temp_dir(),
            consola_nueva: false,
        };
        assert!(abrir(&otra).is_err(), "nunca abre otro programa");
    }

    fn decodificar(b64: &str) -> String {
        let b = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap();
        let u: Vec<u16> = b
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16(&u).unwrap()
    }

    #[test]
    fn la_terminal_lleva_lo_mismo_que_el_panel_sin_abrir_nada() {
        let tmp = tempfile::tempdir().unwrap();
        let cwd = tmp.path().join("datos").join("claude");
        let archivos = tmp.path().join("datos").join("claude-terminal");
        let claude = Programa {
            exe: PathBuf::from(r"C:\Program Files\Claude\claude.exe"),
            antes: Vec::new(),
            ruta: PathBuf::from("claude.exe"),
        };
        let panel: Vec<String> = [
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--tools",
            "Read,Glob,Grep,WebSearch,WebFetch,Write,Edit",
            "--strict-mcp-config",
            "--setting-sources",
            "",
            "--permission-mode",
            "dontAsk",
            "--add-dir",
            r"D:\Informes de obra",
            "--mcp-config",
            r#"{"mcpServers":{"tablero":{"env":{"TABLERO_ETIQUETA":"e1"}}}}"#,
            "--settings",
            r#"{"permissions":{"deny":["Bash"]}}"#,
            "--append-system-prompt",
            "Eres el Claude de «Cotización 'A'»\ny no envías nada.",
            "--resume",
            "0b1f6a3e-0000-4000-8000-000000000001",
            "--name",
            "Tablero · Cotización 'A'",
        ]
        .map(String::from)
        .into();
        let wt = Terminales {
            windows_terminal: Some(PathBuf::from(r"C:\WindowsApps\wt.exe")),
            powershell: PathBuf::from(r"C:\Windows\powershell.exe"),
        };
        let o = armar(&claude, &panel, &cwd, &archivos, "etiqueta-e1", &wt).unwrap();
        assert_eq!(o.programa, PathBuf::from(r"C:\WindowsApps\wt.exe"));
        assert_eq!(
            o.args[..3],
            [
                "-d".to_string(),
                cwd.display().to_string(),
                r"C:\Windows\powershell.exe".into()
            ]
        );
        assert!(!o.consola_nueva);
        let g = decodificar(o.args.last().unwrap());
        // Sin memoria ni CLAUDE.md, en su carpeta, y Claude con los mismos permisos, conector e instrucciones.
        assert!(g.starts_with("$env:CLAUDE_CODE_DISABLE_AUTO_MEMORY = '1'; $env:CLAUDE_CODE_DISABLE_CLAUDE_MDS = '1'"), "{g}");
        assert!(g.contains(&format!("Set-Location -LiteralPath '{}'", cwd.display())));
        assert!(g.contains(r"& 'C:\Program Files\Claude\claude.exe'"));
        for x in [
            "'-p'",
            "'stream-json'",
            "'--verbose'",
            "'--append-system-prompt'",
        ] {
            assert!(!g.contains(x), "{x} en {g}");
        }
        for x in [
            "'--tools' 'Read,Glob,Grep,WebSearch,WebFetch,Write,Edit'",
            "'--strict-mcp-config' '--setting-sources=' '--permission-mode' 'dontAsk'",
            r"'--add-dir' 'D:\Informes de obra'",
            "'--resume' '0b1f6a3e-0000-4000-8000-000000000001'",
            "'--name' 'Tablero · Cotización ''A'''",
        ] {
            assert!(g.contains(x), "falta {x} en {g}");
        }
        // Lo largo, en archivos tal cual (fuera de la carpeta de Claude).
        let leer =
            |n: &str| std::fs::read_to_string(archivos.join(format!("etiqueta-e1.{n}"))).unwrap();
        assert_eq!(leer("mcp.json"), panel[14]);
        assert_eq!(leer("ajustes.json"), panel[16]);
        assert_eq!(leer("instrucciones.txt"), panel[18]);
        assert!(g.contains(&format!(
            "'--append-system-prompt-file' '{}'",
            archivos.join("etiqueta-e1.instrucciones.txt").display()
        )));

        // Sin Windows Terminal: PowerShell con su propia consola.
        let solo = Terminales {
            windows_terminal: None,
            powershell: PathBuf::from(r"C:\Windows\powershell.exe"),
        };
        let o = armar(&claude, &panel, &cwd, &archivos, "etiqueta-e1", &solo).unwrap();
        assert_eq!(o.programa, PathBuf::from(r"C:\Windows\powershell.exe"));
        assert!(o.consola_nueva);
        assert_eq!(
            o.args[..4],
            ["-NoLogo", "-NoProfile", "-NoExit", "-EncodedCommand"]
        );
        assert_eq!(decodificar(&o.args[4]), g);
    }
}
