//! Claude Code del PC (paso 4.5d): dónde está, cómo se abre, con qué permisos y cómo se corre sin ventana.
//!
//! Se abre `claude.exe` (el instalador de Claude Code) o el `claude.cmd` que deja npm; ese se abre con `node` y el
//! `cli.js` del paquete (un .cmd no acepta bien textos largos con comillas o saltos de línea), y solo si no se
//! encuentra el paquete, el .cmd tal cual.

use anyhow::{Context, Result, bail};
use nucleo::config::Config;
use serde_json::{Value, json};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Cómo se abre Claude Code: el programa y lo que va antes de los argumentos (el `cli.js` si es con node).
#[derive(Debug, Clone, PartialEq)]
pub struct Programa {
    pub exe: PathBuf,
    pub antes: Vec<OsString>,
    /// El archivo que se encontró o escogió (el que se le muestra al usuario).
    pub ruta: PathBuf,
}

const NO_ESTA: &str = "No encontré Claude Code en este PC. Instálelo desde claude.ai/code y ábralo una vez para \
     iniciar sesión, o escójalo en Configuración → Claude («Buscar Claude Code…»).";

/// Dónde está Claude Code: el que escogió el usuario (si sigue ahí) o los lugares de siempre: el PATH, donde lo
/// deja su instalador (`~\.local\bin`) y donde lo deja npm (`%APPDATA%\npm\claude.cmd`).
pub fn buscar(escogido: &str) -> Result<Programa> {
    let path = std::env::var_os("PATH");
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    let appdata = std::env::var_os("APPDATA");
    let ruta = lugares(
        escogido,
        path.as_deref(),
        casa.as_deref(),
        appdata.as_deref(),
    )
    .into_iter()
    .find(|p| p.is_file())
    .context(NO_ESTA)?;
    Ok(desde_archivo(&ruta, path.as_deref()))
}

/// Los lugares donde se busca, en orden.
fn lugares(
    escogido: &str,
    path: Option<&OsStr>,
    casa: Option<&OsStr>,
    appdata: Option<&OsStr>,
) -> Vec<PathBuf> {
    let escogido = escogido.trim();
    let en_path = |nombre: &str| -> Vec<PathBuf> {
        path.map(|p| std::env::split_paths(p).map(|d| d.join(nombre)).collect())
            .unwrap_or_default()
    };
    let exe = if cfg!(windows) {
        "claude.exe"
    } else {
        "claude"
    };
    let mut l: Vec<PathBuf> = Vec::new();
    if !escogido.is_empty() {
        l.push(escogido.into());
    }
    l.extend(en_path(exe));
    l.extend(casa.map(|c| Path::new(c).join(".local").join("bin").join(exe)));
    l.extend(en_path("claude.cmd"));
    l.extend(appdata.map(|a| Path::new(a).join("npm").join("claude.cmd")));
    l
}

/// Cómo abrir un archivo de Claude Code: un .exe tal cual; un .cmd de npm con node y el cli.js de su paquete.
pub fn desde_archivo(ruta: &Path, path: Option<&OsStr>) -> Programa {
    let tal_cual = Programa {
        exe: ruta.to_path_buf(),
        antes: Vec::new(),
        ruta: ruta.to_path_buf(),
    };
    let es_cmd = ruta
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    let Some(dir) = ruta.parent().filter(|_| es_cmd) else {
        return tal_cual;
    };
    let paquete = dir
        .join("node_modules")
        .join("@anthropic-ai")
        .join("claude-code");
    for nativo in [
        paquete.join("bin").join("claude.exe"),
        paquete.join("claude.exe"),
    ] {
        if nativo.is_file() {
            return Programa {
                exe: nativo,
                ..tal_cual
            };
        }
    }
    let cli = paquete.join("cli.js");
    let node = std::iter::once(dir.join("node.exe"))
        .chain(
            path.map(|p| {
                std::env::split_paths(p)
                    .map(|d| d.join("node.exe"))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
        )
        .find(|n| n.is_file());
    match node {
        Some(node) if cli.is_file() => Programa {
            exe: node,
            antes: vec![cli.into_os_string()],
            ruta: ruta.to_path_buf(),
        },
        _ => tal_cual,
    }
}

/// Lo que tarda como mucho `--version`.
const ESPERA_VERSION: Duration = Duration::from_secs(20);

/// Prueba que el archivo de verdad es Claude Code: corre `--version` y devuelve lo que dice.
pub async fn version(p: &Programa) -> Result<String> {
    let mut orden = tokio::process::Command::new(&p.exe);
    orden
        .args(&p.antes)
        .arg("--version")
        .env_remove("CLAUDECODE")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    orden.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let salida = tokio::time::timeout(ESPERA_VERSION, orden.output())
        .await
        .context("no contestó a tiempo")?
        .context("no se pudo abrir")?;
    let dice = String::from_utf8_lossy(&salida.stdout).trim().to_string();
    if !salida.status.success() || dice.is_empty() {
        bail!("ese archivo no contestó como Claude Code");
    }
    Ok(dice.lines().next().unwrap_or_default().to_string())
}

// ---------------------------------------------------------------- correr sin ventana

/// Lo que se le pone a Claude Code en el entorno (las dos formas): sin memoria propia (`MEMORY.md`) ni CLAUDE.md
/// de nadie, para que nada pase de un chat a otro ni a las reglas, y que una orden metida en un chat no quede
/// guardada. `--setting-sources ""` no apaga la memoria automática (docs: memory, env-vars).
pub const ENTORNO: [(&str, &str); 2] = [
    ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"),
    ("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1"),
];

/// Corre Claude Code sin ventana con `entrada` como pedido y devuelve el resultado final (el evento «result»).
/// Con `--output-format stream-json` cada herramienta que usa se cuenta por `paso` mientras trabaja.
pub async fn correr(
    p: &Programa,
    cwd: &Path,
    args: &[String],
    entrada: &str,
    espera: Duration,
    paso: &(dyn Fn(String) + Send + Sync),
) -> Result<Value> {
    correr_con_pid(p, cwd, args, entrada, espera, paso, &|_| {}).await
}

/// Como [`correr`], y además avisa el número de proceso de Claude Code apenas arranca (versión 3.7: «Detener» un
/// agente lo cierra por ese número, [`matar`]).
pub async fn correr_con_pid(
    p: &Programa,
    cwd: &Path,
    args: &[String],
    entrada: &str,
    espera: Duration,
    paso: &(dyn Fn(String) + Send + Sync),
    pid: &(dyn Fn(u32) + Send + Sync),
) -> Result<Value> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
    std::fs::create_dir_all(cwd)?;
    let mut orden = tokio::process::Command::new(&p.exe);
    orden
        .args(&p.antes)
        .args(args)
        .current_dir(cwd)
        // Si el Tablero se abrió desde una sesión de Claude Code, que esta no se crea anidada.
        .env_remove("CLAUDECODE")
        .envs(ENTORNO)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    orden.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: ninguna ventana negra (n.º 131).
    let mut hijo = orden.spawn().context("no se pudo abrir Claude Code")?;
    #[cfg(windows)]
    al_trabajo(&hijo);
    if let Some(n) = hijo.id() {
        pid(n);
    }
    let mut stdin = hijo.stdin.take().context("sin entrada")?;
    let stdout = hijo.stdout.take().context("sin salida")?;
    let mut stderr = hijo.stderr.take().context("sin salida de errores")?;
    let trabajo = async {
        // Se escribe, se lee y se espera a la vez: si no, un pedido largo y una salida larga se trancan.
        let escribir = async {
            // Si Claude se cierra antes de leer, lo que vale es lo que dijo (abajo), no el error de escribir.
            let _ = stdin.write_all(entrada.as_bytes()).await;
            drop(stdin);
        };
        let leer = async {
            let mut lineas = tokio::io::BufReader::new(stdout).lines();
            let mut todo = String::new();
            let mut resultado = None;
            while let Ok(Some(linea)) = lineas.next_line().await {
                if let Ok(evento) = serde_json::from_str::<Value>(&linea) {
                    describir(&evento).into_iter().for_each(paso);
                    if evento["type"] == "result" {
                        resultado = Some(evento);
                    }
                }
                todo.push_str(&linea);
                todo.push('\n');
            }
            (resultado, todo)
        };
        let errores = async {
            let mut t = String::new();
            let _ = stderr.read_to_string(&mut t).await;
            t
        };
        let ((), (resultado, todo), errores) = tokio::join!(escribir, leer, errores);
        let _ = hijo.wait().await;
        (resultado, todo, errores)
    };
    let (resultado, todo, errores) = tokio::time::timeout(espera, trabajo)
        .await
        .context("Claude tardó demasiado en contestar; pruebe otra vez")?;
    // Con `--output-format json` la salida es un solo objeto (puede venir en varias líneas).
    let respuesta = match resultado {
        Some(r) => r,
        None => serde_json::from_str(todo.trim()).with_context(|| {
            let dijo = [errores.trim(), todo.trim()]
                .into_iter()
                .find(|t| !t.is_empty());
            format!(
                "Claude Code no contestó bien: {}",
                dijo.and_then(|t| t.lines().last()).unwrap_or("sin detalle")
            )
        })?,
    };
    if respuesta["is_error"].as_bool().unwrap_or(false) {
        bail!(
            "Claude no pudo: {}",
            respuesta["result"].as_str().unwrap_or("sin detalle")
        );
    }
    Ok(respuesta)
}

/// Lo que Claude está haciendo, en palabras, a partir de un evento de `stream-json` (lo que se ve en pantalla).
pub fn describir(evento: &Value) -> Vec<String> {
    if evento["type"] != "assistant" {
        return Vec::new();
    }
    let Some(partes) = evento["message"]["content"].as_array() else {
        return Vec::new();
    };
    partes
        .iter()
        .filter(|p| p["type"] == "tool_use")
        .map(|p| {
            let e = &p["input"];
            let s = |k: &str| e[k].as_str().unwrap_or_default().to_string();
            let archivo = || {
                let r = s("file_path");
                Path::new(&r)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or(r)
            };
            match p["name"].as_str().unwrap_or_default() {
                "Read" => format!("Leyendo {}", archivo()),
                "Write" => format!("Escribiendo {}", archivo()),
                "Edit" => format!("Cambiando {}", archivo()),
                "Glob" => format!("Buscando archivos «{}»", s("pattern")),
                "Grep" => format!("Buscando «{}» en archivos", s("pattern")),
                "WebSearch" => format!("Buscando en internet: {}", s("query")),
                "WebFetch" => format!("Leyendo la página {}", s("url")),
                otra => match otra
                    .strip_prefix("mcp__")
                    .and_then(|x| x.strip_prefix(crate::claude::CONECTOR))
                    .and_then(|x| x.strip_prefix("__"))
                {
                    Some(h) => format!("Consultando BuildDesk ({h})"),
                    None => format!("Usando {otra}"),
                },
            }
        })
        .collect()
}

/// Versión 3.7: cierra un proceso por su número (solo los que abrió BuildDesk: «Detener» un agente). Devuelve si se
/// pudo; si ya no estaba, no es error.
pub fn matar(pid: u32) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
        // SAFETY: se abre el proceso solo para terminarlo y la llave se cierra enseguida.
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) else {
                return false;
            };
            let hecho = TerminateProcess(h, 1).is_ok();
            let _ = CloseHandle(h);
            hecho
        }
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

/// Mete a Claude Code (y lo que él abra) en un «trabajo» de Windows que se cierra con el Tablero: si la app se
/// cierra o se cae con Claude pensando, Windows cierra claude.exe y lo suyo (no quedan abiertos, 4.4b punto 15).
#[cfg(windows)]
fn al_trabajo(hijo: &tokio::process::Child) {
    use std::sync::OnceLock;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    // El trabajo vive mientras viva el Tablero (nunca se cierra a mano): al salir, Windows lo cierra.
    static TRABAJO: OnceLock<Option<usize>> = OnceLock::new();
    let trabajo = TRABAJO.get_or_init(|| {
        // SAFETY: llamadas de Windows con una estructura propia, del tamaño que se le dice.
        unsafe {
            let job = CreateJobObjectW(None, windows::core::PCWSTR::null()).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .ok()?;
            Some(job.0 as usize)
        }
    });
    if let (Some(job), Some(proceso)) = (trabajo, hijo.raw_handle()) {
        // SAFETY: el trabajo es nuestro y el proceso sigue abierto (lo tiene `hijo`).
        if let Err(e) = unsafe { AssignProcessToJobObject(HANDLE(*job as _), HANDLE(proceso)) } {
            tracing::warn!("Claude Code quedó fuera del trabajo de Windows: {e}");
        }
    }
}

// ---------------------------------------------------------------- permisos de la charla

/// Una ruta como la escriben las reglas de permisos de Claude Code: `//k/carpeta/...` (en Windows la letra del
/// disco va en minúscula después de `//`; `/` separa; `*`, `?` y `[` se escapan porque son comodines).
pub fn patron(ruta: &Path) -> String {
    let mut s = ruta.to_string_lossy().replace('\\', "/");
    if let Some(sin) = s.strip_prefix("//?/") {
        s = sin.to_string();
    }
    let mut escapado = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '*' | '?' | '[') {
            escapado.push('\\');
        }
        escapado.push(c);
    }
    let b = escapado.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        format!(
            "//{}{}",
            (b[0] as char).to_ascii_lowercase(),
            &escapado[2..]
        )
    } else if escapado.starts_with('/') {
        format!("/{escapado}")
    } else {
        escapado
    }
}

/// Lo que hay en `datos\` aunque todavía no exista (se niega por su nombre): lo privado de BuildDesk.
const EN_DATOS: [&str; 19] = [
    "claves",
    "respaldos",
    "correo",
    "adjuntos",
    "whatsapp",
    "claude",
    "claude-agentes",
    "claude-fijas",
    "claude-terminal",
    "claude-vigilante",
    "exportes",
    "listas",
    "temporal",
    "copia-temporal",
    "config.toml",
    "servicio.candado",
    "tablero.db",
    "tablero.db-wal",
    "tablero.db-shm",
];

/// Las reglas que cierran `raiz` entera, menos el camino hasta `propia` (si está dentro), que queda libre. Claude
/// Code hace ganar siempre a lo negado, así que no se puede negar la carpeta del programa y abrir una de adentro:
/// se niega, en cada nivel del camino, cada cosa que no es el paso siguiente (lo que hay, lo que se sabe que habrá
/// por su nombre, y los archivos sueltos `*.*` y `.*`). Devuelve los patrones (sin `Read(` ni `Edit(`).
fn cerrar(
    raiz: &Path,
    propia: Option<&Path>,
    conocidos: &dyn Fn(&Path) -> Vec<String>,
) -> Vec<String> {
    let Some(resto) = propia.and_then(|p| p.strip_prefix(raiz).ok()) else {
        return vec![format!("{}/**", patron(raiz))];
    };
    let mut fuera = Vec::new();
    let mut nivel = raiz.to_path_buf();
    for paso in resto.components() {
        let paso = paso.as_os_str().to_string_lossy().to_string();
        let n = patron(&nivel);
        if !paso.contains('.') {
            fuera.push(format!("{n}/*.*"));
        }
        if !paso.starts_with('.') {
            fuera.push(format!("{n}/.*"));
        }
        let mut nombres: Vec<String> = std::fs::read_dir(&nivel)
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default();
        nombres.extend(conocidos(&nivel));
        nombres.sort();
        nombres.dedup();
        for nombre in nombres.iter().filter(|x| !x.eq_ignore_ascii_case(&paso)) {
            let p = patron(&nivel.join(nombre));
            fuera.push(p.clone());
            fuera.push(format!("{p}/**"));
        }
        nivel.push(&paso);
    }
    fuera
}

/// Lo que se niega en toda conversación con herramientas (decisión 403): la consola y la carpeta del programa con
/// todo lo que tiene (`datos` incluida: base, claves, WhatsApp, respaldos, correo, config.toml…), menos `propia`
/// (la carpeta de trabajo de la conversación) y, en `datos\claude-fijas`, las de las otras conversaciones
/// (`todas`). Versión 3.7 (n.º 466): el repositorio entero (el código, `.git`, `local`, `.worktrees`, `.claude`,
/// `tools`…) tampoco se escribe; leerlo sí, menos el programa y los datos. Fuera del programa se niega solo lo que es de BuildDesk o de Claude Code: la copia externa de los
/// respaldos (la base entera), la carpeta del conector viejo (su sesión de WhatsApp) y `~\.claude` (la sesión de
/// Claude Code y sus ajustes). Claude no puede cambiar los ajustes de su propia carpeta. Versión 3.6 (n.º 405): ni
/// escribir lo que se saltaría el «sin consola» ([`de_claude_y_de_windows`]).
fn negado(
    programa: &Path,
    datos: &Path,
    config: &Config,
    propia: Option<&Path>,
    todas: &[String],
) -> Vec<String> {
    let mut niega: Vec<String> = vec!["Bash".into(), "PowerShell".into(), "NotebookEdit".into()];
    let fijas = datos.join("claude-fijas");
    let conocidos = |nivel: &Path| -> Vec<String> {
        if nivel == datos {
            EN_DATOS.iter().map(|x| x.to_string()).collect()
        } else if nivel == fijas {
            todas.to_vec()
        } else {
            Vec::new()
        }
    };
    let mut fuera = cerrar(programa, propia, &conocidos);
    if !datos.starts_with(programa) {
        fuera.extend(cerrar(datos, propia, &conocidos));
    }
    // Versión 3.7 (n.º 466): el repositorio, solo para escribir (con el camino hasta la carpeta propia libre).
    let codigo = carpeta_del_codigo(programa)
        .map(|c| cerrar(&c, propia, &conocidos))
        .unwrap_or_default();
    // Las bases (y sus -wal y -shm) en datos, también las que se llamen distinto.
    fuera.push(format!("{}/*.db*", patron(datos)));
    let externa = config.respaldo.copia_externa.trim();
    if !externa.is_empty() {
        // Versión 3.2: la carpeta de ahora y la de antes del nombre BuildDesk (si todavía no se le cambió).
        for c in [
            nucleo::respaldo::CARPETA_EXTERNA,
            nucleo::respaldo::CARPETA_EXTERNA_VIEJA,
        ] {
            fuera.push(format!("{}/**", patron(&Path::new(externa).join(c))));
        }
    }
    // shortcut (paso 4.5h): la carpeta del conector viejo, por traer (en la config) o ya traída (su marca), mientras
    // siga en el PC; se quita junto con `whatsapp::conector_viejo`.
    let conector = config.whatsapp.carpeta_conector.trim();
    let traida = whatsapp::conector_viejo::carpeta_traida(datos);
    for c in (!conector.is_empty())
        .then(|| PathBuf::from(conector))
        .into_iter()
        .chain(traida)
    {
        fuera.push(format!("{}/**", patron(&c)));
    }
    let (privado, sin_escribir) = de_claude_y_de_windows(&|k| std::env::var_os(k));
    fuera.extend(privado);
    for x in fuera {
        niega.push(format!("Read({x})"));
        niega.push(format!("Edit({x})"));
    }
    // `Edit(…)` niega también Write (probado a mano con el CLI, versión 3.6).
    niega.extend(sin_escribir.into_iter().map(|x| format!("Edit({x})")));
    for x in codigo {
        let regla = format!("Edit({x})");
        if !niega.contains(&regla) {
            niega.push(regla);
        }
    }
    if let Some(p) = propia {
        let suya = patron(p);
        for archivo in [".claude/**", ".mcp.json", "CLAUDE.md", "CLAUDE.local.md"] {
            niega.push(format!("Edit({suya}/{archivo})"));
        }
    }
    niega
}

/// Lo que «sin consola» no deja hacer por la puerta de atrás (versión 3.6, n.º 405): con Write o Edit, Claude podría
/// dejar algo que corra solo o que cambie sus propios permisos (un programa en la carpeta Inicio de Windows, un perfil
/// de PowerShell, un `CLAUDE.md`, `.mcp.json` o `.claude\settings.json` en cualquier carpeta, `~\.claude.json`).
/// Devuelve (lo que no se lee ni se escribe, lo que no se escribe), sin `Read(` ni `Edit(`. `entorno` lee las
/// variables (en las pruebas, unas falsas). Claude Code compara estas rutas sin mirar mayúsculas y con `\` o `/`
/// (probado a mano con el CLI, versión 3.6).
fn de_claude_y_de_windows(
    entorno: &dyn Fn(&str) -> Option<OsString>,
) -> (Vec<String>, Vec<String>) {
    let mut privado = Vec::new();
    // En cualquier carpeta de cualquier disco (`//**/` es desde la raíz).
    let mut sin_escribir: Vec<String> = [
        "CLAUDE.md",
        "CLAUDE.local.md",
        ".mcp.json",
        ".claude/**",
        "Microsoft.PowerShell_profile.ps1",
        "profile.ps1",
        "*_profile.ps1",
        "Start Menu/Programs/Startup/**",
        // Versión 3.6 (n.º 423): lo que corre solo otro programa. Git corre `core.fsmonitor` y los hooks con cualquier
        // `git status` (también los del repositorio); las terminales, sus perfiles; cargo, su `.cargo\config.toml`;
        // VS Code, sus `tasks.json`.
        ".git/**",
        ".gitconfig",
        ".bashrc",
        ".bash_profile",
        ".profile",
        ".cargo/**",
        ".vscode/**",
    ]
    .iter()
    .map(|x| format!("//**/{x}"))
    .collect();
    if let Some(casa) = entorno("USERPROFILE").or_else(|| entorno("HOME")) {
        let casa = Path::new(&casa);
        privado.push(format!("{}/**", patron(&casa.join(".claude"))));
        privado.push(patron(&casa.join(".claude.json")));
    }
    if let Some(c) = entorno("CLAUDE_CONFIG_DIR").filter(|c| !c.is_empty()) {
        privado.push(format!("{}/**", patron(Path::new(&c))));
    }
    let inicio = Path::new("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs");
    for (variable, carpeta) in [("APPDATA", "Startup"), ("ProgramData", "StartUp")] {
        if let Some(raiz) = entorno(variable).filter(|c| !c.is_empty()) {
            let p = Path::new(&raiz).join(&inicio).join(carpeta);
            sin_escribir.push(format!("{}/**", patron(&p)));
        }
    }
    // Versión 3.6 (n.º 423): Claude Desktop (un `mcpServers` con `command: powershell` corre al abrirlo; su carpeta
    // no lleva punto), la de Claude Desktop de la Tienda y los ajustes de Windows Terminal (un perfil es un programa).
    if let Some(roaming) = entorno("APPDATA").filter(|c| !c.is_empty()) {
        sin_escribir.push(format!(
            "{}/**",
            patron(&Path::new(&roaming).join("Claude"))
        ));
    }
    if let Some(local) = entorno("LOCALAPPDATA").filter(|c| !c.is_empty()) {
        let local = Path::new(&local);
        let paquetes = patron(&local.join("Packages"));
        sin_escribir.push(format!("{paquetes}/*Claude*/**"));
        sin_escribir.push(format!("{paquetes}/Microsoft.WindowsTerminal*/**"));
        sin_escribir.push(format!(
            "{}/**",
            patron(&local.join("Microsoft").join("Windows Terminal"))
        ));
    }
    if let Some(c) = entorno("CARGO_HOME").filter(|c| !c.is_empty()) {
        sin_escribir.push(format!("{}/**", patron(Path::new(&c))));
    }
    (privado, sin_escribir)
}

/// Lo que Claude puede en una conversación que maneja el usuario (decisión 403, «control total menos la carpeta del
/// programa»): leer, crear, cambiar y borrar archivos en cualquier carpeta del PC, internet y el conector; sin
/// consola. Sin carpeta propia todo el programa queda cerrado (la de cada conversación la abre [`permisos_fija`]).
pub fn permisos(programa: &Path, datos: &Path, config: &Config) -> Value {
    control_total(negado(programa, datos, config, None, &[]))
}

fn control_total(niega: Vec<String>) -> Value {
    json!({
        "autoMemoryEnabled": false,
        "permissions": {
            "allow": ["Read", "Glob", "Grep", "WebSearch", "WebFetch", "Write", "Edit", format!("mcp__{}__*", crate::claude::CONECTOR)],
            "deny": niega,
            "blockWritesOutsideWorkingDirectories": false,
        },
    })
}

/// Paso 4.5i: la carpeta de trabajo de una conversación fija (`principal`, `etiqueta-<id>`). Cada una tiene la
/// suya, para que no vea lo que escribió otra y `/resume` (que lista las sesiones de la carpeta) no muestre las de
/// las demás.
pub fn carpeta_fija(datos: &Path, clave: &str) -> PathBuf {
    datos.join("claude-fijas").join(clave)
}

/// Versión 3.5 (n.º 401): la carpeta de trabajo del Vigilante de una etiqueta (sus borradores, cada uno con su
/// sesión), aparte de la conversación fija de esa etiqueta.
pub fn carpeta_vigilante(datos: &Path, clave: &str) -> PathBuf {
    datos.join("claude-vigilante").join(clave)
}

/// Versión 3.7: la carpeta de trabajo de un agente del orquestador (lo único que puede escribir dentro de la carpeta
/// del programa).
pub fn carpeta_agente(datos: &Path, id: &str) -> PathBuf {
    let limpio: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    datos.join("claude-agentes").join(limpio)
}

/// Versión 3.7 (n.º 465, «leer todo, escribir solo lo suyo»): los permisos de un agente que desplegó el orquestador.
/// Lee en todo el PC (Read, Glob, Grep) menos lo negado de siempre, busca en internet sin abrir páginas (sin
/// WebFetch, como el Vigilante: una dirección armada con lo que leyó sacaría datos del PC), escribe solo en su carpeta
/// (`datos\claude-agentes\<id>`), el conector tapado y sin consola. Lo que produce son propuestas. «Abrir en
/// terminal» de un agente usa estos mismos.
pub fn permisos_agente(programa: &Path, datos: &Path, config: &Config, propia: &Path) -> Value {
    let suya = patron(propia);
    let mut niega = negado(programa, datos, config, Some(propia), &[]);
    niega.push("WebFetch".into());
    json!({
        "autoMemoryEnabled": false,
        "permissions": {
            "allow": ["Read", "Glob", "Grep", "WebSearch", format!("Edit({suya}/**)"), format!("mcp__{}__*", crate::claude::CONECTOR)],
            "deny": niega,
            "blockWritesOutsideWorkingDirectories": true,
        },
    })
}

/// Las herramientas de un agente (n.º 465): las de la charla sin WebFetch.
pub const HERRAMIENTAS_AGENTE: &str = "Read,Glob,Grep,WebSearch,Write,Edit";

/// Una conversación fija: su clave y las claves de todas (la principal y las etiquetas).
pub struct Fija<'a> {
    pub clave: &'a str,
    pub todas: &'a [String],
}

/// Los permisos de una conversación fija (la maneja el usuario): control total menos la carpeta del programa, con su
/// carpeta abierta y las de las demás conversaciones cerradas (el Claude de una etiqueta no ve lo que escribió otro).
pub fn permisos_fija(programa: &Path, datos: &Path, config: &Config, fija: &Fija) -> Value {
    let propia = carpeta_fija(datos, fija.clave);
    control_total(negado(programa, datos, config, Some(&propia), fija.todas))
}

/// Versión 3.5 (n.º 401 y 403): el Opus del Vigilante. Lo despierta el mensaje de otra persona, no el usuario: por eso
/// SOLO LEE (las carpetas de referencia de su etiqueta, su propia carpeta, búsquedas en internet sin abrir páginas
/// —n.º 404— y el conector, que solo propone)
/// y solo escribe en su carpeta. Lo mismo vale al abrir su sesión en la terminal. Las prohibiciones de siempre
/// mandan aunque una carpeta de referencia las contenga.
pub fn permisos_vigilante(
    programa: &Path,
    datos: &Path,
    config: &Config,
    propia: &Path,
    carpetas: &[PathBuf],
) -> Value {
    let suya = patron(propia);
    let mut deja = vec![
        format!("Read({suya}/**)"),
        format!("Edit({suya}/**)"),
        "WebSearch".to_string(),
        format!("mcp__{}__*", crate::claude::CONECTOR),
    ];
    deja.extend(carpetas.iter().map(|c| format!("Read({}/**)", patron(c))));
    // Versión 3.6 (n.º 404): sin WebFetch, y negado aunque alguien lo agregue a sus herramientas: una dirección web
    // armada con lo que leyó (`https://…/?d=<datos>`) sacaría los datos del usuario del PC.
    let mut niega = negado(programa, datos, config, Some(propia), &[]);
    niega.push("WebFetch".into());
    json!({
        "autoMemoryEnabled": false,
        "permissions": {
            "allow": deja,
            "deny": niega,
            "blockWritesOutsideWorkingDirectories": true,
        },
    })
}

/// Paso 4.5i: los ajustes de la carpeta de una conversación fija (`.claude\settings.json`), que leen Claude Desktop
/// (pestaña Code) y un `claude` abierto a mano en esa carpeta, donde no van los permisos del panel: los mismos de
/// [`permisos_fija`] (salen de esa misma función, para que no se separen), las carpetas que el usuario autorizó y sin
/// memoria ni CLAUDE.md. Además ahí no se usa el conector del Tablero: desde Claude Desktop no se sabe de qué
/// etiqueta es la conversación, y la de una etiqueta solo puede ver lo suyo (para consultar el Tablero, el panel o
/// «Abrir en terminal»).
pub fn ajustes_de_carpeta(programa: &Path, datos: &Path, config: &Config, fija: &Fija) -> Value {
    let mut v = permisos_fija(programa, datos, config, fija);
    // Versión 3.2: también el nombre de antes, por si el usuario todavía lo tiene registrado en Claude.
    if let Some(niega) = v["permissions"]["deny"].as_array_mut() {
        for c in [crate::claude::CONECTOR, crate::claude::CONECTOR_VIEJO] {
            niega.push(format!("mcp__{c}").into());
        }
    }
    let suyo = format!("mcp__{}__*", crate::claude::CONECTOR);
    if let Some(deja) = v["permissions"]["allow"].as_array_mut() {
        deja.retain(|x| x != suyo.as_str());
    }
    let carpetas: Vec<String> = config
        .claude
        .escribir
        .iter()
        .filter_map(|c| carpeta_para_escribir(programa, datos, c).ok())
        .map(|c| c.display().to_string())
        .collect();
    v["permissions"]["additionalDirectories"] = json!(carpetas);
    v["env"] = Value::Object(
        ENTORNO
            .iter()
            .map(|(k, x)| (k.to_string(), Value::from(*x)))
            .collect(),
    );
    v
}

/// Deja al día la carpeta de una conversación fija con su `.claude\settings.json` (solo lo escribe si cambió).
pub fn escribir_ajustes_de_carpeta(
    programa: &Path,
    datos: &Path,
    config: &Config,
    fija: &Fija,
) -> Result<()> {
    let dir = carpeta_fija(datos, fija.clave).join(".claude");
    std::fs::create_dir_all(&dir)?;
    let ruta = dir.join("settings.json");
    let texto = serde_json::to_string_pretty(&ajustes_de_carpeta(programa, datos, config, fija))?;
    if std::fs::read_to_string(&ruta).ok().as_deref() != Some(texto.as_str()) {
        std::fs::write(&ruta, texto).with_context(|| format!("al escribir {}", ruta.display()))?;
    }
    Ok(())
}

/// La carpeta del código fuente, si el programa está dentro de ella (`<código>\programa`, o `<código>\target\debug`
/// al probar, con `Cargo.toml`).
fn carpeta_del_codigo(programa: &Path) -> Option<PathBuf> {
    programa
        .ancestors()
        .skip(1)
        .take(2)
        .find(|c| c.join("Cargo.toml").is_file())
        .map(Path::to_path_buf)
}

/// Revisa una carpeta que el usuario quiere dejar escribir a Claude: debe existir y no puede ser, contener ni estar
/// dentro del código, del programa ni de los datos del Tablero. Devuelve la ruta completa.
pub fn carpeta_para_escribir(programa: &Path, datos: &Path, carpeta: &str) -> Result<PathBuf> {
    let ruta = std::fs::canonicalize(carpeta.trim())
        .with_context(|| format!("No encontré la carpeta «{}».", carpeta.trim()))?;
    if !ruta.is_dir() {
        bail!("«{}» no es una carpeta.", carpeta.trim());
    }
    let prohibidas = [
        Some(programa.to_path_buf()),
        Some(datos.to_path_buf()),
        carpeta_del_codigo(programa),
    ];
    for prohibida in prohibidas.into_iter().flatten() {
        let Ok(prohibida) = std::fs::canonicalize(&prohibida) else {
            continue;
        };
        if ruta.starts_with(&prohibida) || prohibida.starts_with(&ruta) {
            bail!(
                "Claude no puede escribir en «{}»: es o tiene adentro el programa, el código o los datos de BuildDesk.",
                carpeta.trim()
            );
        }
    }
    // Sin el «\\?\» que pone Windows al resolverla: así la ve el usuario y así la entiende Claude.
    let texto = ruta.display().to_string();
    Ok(texto
        .strip_prefix(r"\\?\")
        .map(PathBuf::from)
        .unwrap_or(ruta))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_rutas_de_windows_quedan_como_las_reglas_de_claude() {
        assert_eq!(
            patron(Path::new(r"K:\Mis Proyectos\Tablero\apps")),
            "//k/Mis Proyectos/Tablero/apps"
        );
        assert_eq!(patron(Path::new(r"\\?\C:\x\[a]*.txt")), r"//c/x/\[a]\*.txt");
        assert_eq!(patron(Path::new("/tmp/d")), "//tmp/d");
    }

    #[test]
    fn se_busca_donde_lo_dejan_el_instalador_y_npm() {
        let l = lugares(
            "",
            Some(OsStr::new(r"C:\bin")),
            Some(OsStr::new(r"C:\Users\u")),
            Some(OsStr::new(r"C:\Users\u\AppData\Roaming")),
        );
        let l: Vec<String> = l.iter().map(|p| p.display().to_string()).collect();
        assert_eq!(
            l,
            [
                r"C:\bin\claude.exe",
                r"C:\Users\u\.local\bin\claude.exe",
                r"C:\bin\claude.cmd",
                r"C:\Users\u\AppData\Roaming\npm\claude.cmd"
            ]
        );
        assert_eq!(lugares(r"D:\x\claude.exe", None, None, None).len(), 1);
    }

    #[test]
    fn el_claude_cmd_de_npm_se_abre_con_node_y_su_cli() {
        let tmp = ::pruebas::carpeta();
        let cmd = tmp.path().join("claude.cmd");
        std::fs::write(&cmd, "@echo off\r\n").unwrap();
        // Sin el paquete: el .cmd tal cual.
        assert_eq!(desde_archivo(&cmd, None).exe, cmd);
        let paquete = tmp
            .path()
            .join("node_modules")
            .join("@anthropic-ai")
            .join("claude-code");
        std::fs::create_dir_all(&paquete).unwrap();
        std::fs::write(paquete.join("cli.js"), "").unwrap();
        std::fs::write(tmp.path().join("node.exe"), "").unwrap();
        let p = desde_archivo(&cmd, None);
        assert_eq!(p.exe, tmp.path().join("node.exe"));
        assert_eq!(p.antes, [paquete.join("cli.js").into_os_string()]);
        assert_eq!(p.ruta, cmd);
        // Un .exe, tal cual.
        let exe = tmp.path().join("claude.exe");
        assert_eq!(desde_archivo(&exe, None).exe, exe);
    }

    /// `--version` con un .cmd inventado que contesta como Claude Code (no es Claude: nada sale del PC).
    #[cfg(windows)]
    #[tokio::test]
    async fn buscar_claude_prueba_el_archivo_con_version() {
        let tmp = ::pruebas::carpeta();
        let cmd = tmp.path().join("claude.cmd");
        std::fs::write(&cmd, "@echo 9.9.9 (Claude Code)\r\n").unwrap();
        let p = desde_archivo(&cmd, None);
        assert_eq!(version(&p).await.unwrap(), "9.9.9 (Claude Code)");
        let otro = tmp.path().join("otro.cmd");
        std::fs::write(&otro, "@exit /b 3\r\n").unwrap();
        assert!(version(&desde_archivo(&otro, None)).await.is_err());
    }

    #[test]
    fn se_cuenta_lo_que_claude_lee_y_busca() {
        let e = json!({"type": "assistant", "message": {"content": [
            {"type": "text", "text": "Voy a mirar"},
            {"type": "tool_use", "name": "Read", "input": {"file_path": r"C:\x\acta.pdf"}},
            {"type": "tool_use", "name": "WebSearch", "input": {"query": "norma INVIAS"}},
            {"type": "tool_use", "name": "mcp__builddesk__leer_chat", "input": {}},
            {"type": "tool_use", "name": "mcp__tablero__leer_chat", "input": {}},
        ]}});
        assert_eq!(
            describir(&e),
            [
                "Leyendo acta.pdf",
                "Buscando en internet: norma INVIAS",
                "Consultando BuildDesk (leer_chat)",
                "Usando mcp__tablero__leer_chat"
            ]
        );
        assert!(describir(&json!({"type": "result"})).is_empty());
    }

    fn lista(v: &Value, k: &str) -> Vec<String> {
        v["permissions"][k]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect()
    }

    /// Como en este PC: el código, y dentro programa\datos con lo de siempre.
    fn pc_falso() -> (::pruebas::Temporal, PathBuf, PathBuf) {
        let tmp = ::pruebas::carpeta();
        let codigo = tmp.path();
        for d in [
            "apps",
            "crates",
            "docs",
            ".git",
            "programa/datos/claude",
            "programa/datos/claves",
            "programa/datos/whatsapp/motor",
            "programa/datos/claude-fijas/principal",
            "programa/datos/claude-fijas/etiqueta-cot",
            "programa/datos/claude-fijas/etiqueta-a",
            "programa/datos/sinpunto",
            "programa/recursos",
        ] {
            std::fs::create_dir_all(codigo.join(d)).unwrap();
        }
        for f in [
            "Cargo.toml",
            "CLAUDE.md",
            "programa/builddesk-consola.exe",
            "programa/BuildDesk.exe",
            "programa/datos/tablero.db",
            "programa/datos/config.toml",
        ] {
            std::fs::write(codigo.join(f), "").unwrap();
        }
        let programa = codigo.join("programa");
        let datos = programa.join("datos");
        (tmp, programa, datos)
    }

    /// Decisión 403: en las conversaciones del usuario, control total de archivos fuera de la carpeta del programa
    /// (escribir y borrar también), sin consola; dentro del programa, todo negado menos su propia carpeta.
    #[test]
    fn control_total_menos_la_carpeta_del_programa() {
        let (_tmp, programa, datos) = pc_falso();
        let codigo = programa.parent().unwrap().to_path_buf();
        let mut config = Config::de_fabrica();
        config.respaldo.copia_externa = r"E:\USB".into();
        config.whatsapp.carpeta_conector = r"C:\conector\store".into();
        let todas = [
            "principal".to_string(),
            "etiqueta-cot".into(),
            "etiqueta-a".into(),
            "etiqueta-b".into(),
        ];
        let v = permisos_fija(
            &programa,
            &datos,
            &config,
            &Fija {
                clave: "etiqueta-a",
                todas: &todas,
            },
        );
        assert_eq!(
            v["permissions"]["blockWritesOutsideWorkingDirectories"],
            false
        );
        assert_eq!(v["autoMemoryEnabled"], false);
        assert_eq!(
            lista(&v, "allow"),
            [
                "Read",
                "Glob",
                "Grep",
                "WebSearch",
                "WebFetch",
                "Write",
                "Edit",
                "mcp__builddesk__*"
            ]
        );
        let niega = lista(&v, "deny");
        let (p, d) = (patron(&programa), patron(&datos));
        let f = patron(&datos.join("claude-fijas"));
        for regla in [
            "Bash".to_string(),
            "PowerShell".to_string(),
            // La carpeta del programa: sus archivos y sus otras carpetas.
            format!("Read({p}/*.*)"),
            format!("Edit({p}/*.*)"),
            format!("Read({p}/recursos/**)"),
            format!("Edit({p}/BuildDesk.exe)"),
            // Lo de datos, exista o no todavía.
            format!("Read({d}/*.*)"),
            format!("Edit({d}/config.toml)"),
            format!("Read({d}/claves/**)"),
            format!("Read({d}/whatsapp/**)"),
            format!("Read({d}/respaldos/**)"),
            format!("Read({d}/correo/**)"),
            format!("Read({d}/adjuntos/**)"),
            format!("Read({d}/exportes/**)"),
            format!("Read({d}/listas/**)"),
            format!("Read({d}/temporal/**)"),
            format!("Read({d}/copia-temporal/**)"),
            format!("Read({d}/claude-terminal/**)"),
            format!("Read({d}/claude-vigilante/**)"),
            format!("Read({d}/claude/**)"),
            format!("Read({d}/sinpunto/**)"),
            format!("Read({d}/*.db*)"),
            format!("Read({d}/tablero.db)"),
            // Las carpetas de las otras conversaciones, existan o no.
            format!("Read({f}/principal/**)"),
            format!("Edit({f}/etiqueta-cot/**)"),
            format!("Read({f}/etiqueta-b/**)"),
            // Claude no cambia los ajustes de su carpeta.
            format!("Edit({f}/etiqueta-a/.claude/**)"),
            // Fuera del programa, solo lo de BuildDesk y de Claude Code.
            "Read(//e/USB/BuildDesk/**)".to_string(),
            "Read(//e/USB/Tablero/**)".to_string(),
            "Read(//c/conector/store/**)".to_string(),
        ] {
            assert!(niega.contains(&regla), "falta {regla} en {niega:#?}");
        }
        assert!(
            niega
                .iter()
                .any(|r| r.starts_with("Read(") && r.ends_with("/.claude/**)"))
        );
        // N.º 405: «sin consola» no se salta escribiendo algo que corra solo o que cambie los permisos de Claude, en
        // ninguna carpeta (también la del código, que sí puede cambiar).
        for regla in [
            "Edit(//**/CLAUDE.md)",
            "Edit(//**/CLAUDE.local.md)",
            "Edit(//**/.mcp.json)",
            "Edit(//**/.claude/**)",
            "Edit(//**/Microsoft.PowerShell_profile.ps1)",
            "Edit(//**/profile.ps1)",
            "Edit(//**/Start Menu/Programs/Startup/**)",
        ] {
            assert!(niega.contains(&regla.to_string()), "falta {regla}");
        }
        assert!(
            niega
                .iter()
                .any(|r| r.starts_with("Read(") && r.ends_with("/.claude.json)"))
        );
        // Su carpeta queda libre (ninguna regla la toca entera ni toca el camino hasta ella). Versión 3.7 (n.º 466):
        // el repositorio entero no se escribe (el código, .git, sus archivos sueltos), pero se lee.
        let c = patron(&codigo);
        for libre in [
            format!("Read({p}/**)"),
            format!("Read({d}/**)"),
            format!("Read({d}/claude-fijas)"),
            format!("Read({f}/etiqueta-a/**)"),
            format!("Edit({f}/etiqueta-a/**)"),
            format!("Edit({c}/programa/**)"),
            format!("Edit({c}/**)"),
            format!("Read({c}/apps/**)"),
            format!("Read({c}/*.*)"),
        ] {
            assert!(!niega.contains(&libre), "{libre}");
        }
        for cerrada in [
            format!("Edit({c}/apps/**)"),
            format!("Edit({c}/crates/**)"),
            format!("Edit({c}/docs/**)"),
            format!("Edit({c}/.git/**)"),
            format!("Edit({c}/*.*)"),
            format!("Edit({c}/.*)"),
        ] {
            assert!(niega.contains(&cerrada), "falta {cerrada}");
        }
        // Sin carpeta propia (lo que va antes de cambiarlo por el de la conversación): todo el programa cerrado, y
        // todo el repositorio sin escribir.
        let solo = lista(&permisos(&programa, &datos, &config), "deny");
        assert!(solo.contains(&format!("Read({p}/**)")));
        assert!(solo.contains(&format!("Edit({p}/**)")));
        assert!(solo.contains(&format!("Edit({c}/**)")));
        assert!(!solo.contains(&format!("Read({c}/**)")));
        // Datos fuera del programa: el programa entero y datos menos la carpeta propia.
        let otro = ::pruebas::carpeta();
        let (p2, d2) = (otro.path().join("p"), otro.path().join("datos"));
        std::fs::create_dir_all(&p2).unwrap();
        std::fs::create_dir_all(d2.join("claves")).unwrap();
        let v = lista(
            &permisos_fija(
                &p2,
                &d2,
                &Config::de_fabrica(),
                &Fija {
                    clave: "principal",
                    todas: &todas,
                },
            ),
            "deny",
        );
        assert!(v.contains(&format!("Read({}/**)", patron(&p2))));
        assert!(v.contains(&format!("Read({}/claves/**)", patron(&d2))));
        assert!(!v.contains(&format!("Read({}/**)", patron(&d2))));
        // Paso 4.5h: ya traído lo del conector viejo, su carpeta sale de la config pero sigue prohibida (su marca).
        std::fs::create_dir_all(d2.join("whatsapp")).unwrap();
        std::fs::write(
            d2.join("whatsapp").join("conector-viejo.toml"),
            "carpeta = 'C:\\conector\\store'\nfecha = 'x'\nmensajes = 0\narchivos = 0\nchats_saltados = 0\n",
        )
        .unwrap();
        let v = permisos(&p2, &d2, &Config::de_fabrica());
        assert!(v.to_string().contains("Read(//c/conector/store/**)"), "{v}");
    }

    /// N.º 405: la carpeta Inicio de Windows (la del usuario y la de todos), `~\.claude.json` y `CLAUDE_CONFIG_DIR`
    /// salen de las variables de entorno; sin ellas quedan los patrones de cualquier carpeta.
    #[test]
    fn sin_consola_tampoco_por_la_puerta_de_atras() {
        let falso = |k: &str| -> Option<OsString> {
            match k {
                "USERPROFILE" => Some(r"C:\Users\u".into()),
                "APPDATA" => Some(r"C:\Users\u\AppData\Roaming".into()),
                "ProgramData" => Some(r"C:\ProgramData".into()),
                "CLAUDE_CONFIG_DIR" => Some(r"D:\claude-config".into()),
                "LOCALAPPDATA" => Some(r"C:\Users\u\AppData\Local".into()),
                "CARGO_HOME" => Some(r"D:\rust\.cargo".into()),
                _ => None,
            }
        };
        let (privado, sin_escribir) = de_claude_y_de_windows(&falso);
        assert_eq!(
            privado,
            [
                "//c/Users/u/.claude/**",
                "//c/Users/u/.claude.json",
                "//d/claude-config/**"
            ]
        );
        for regla in [
            "//c/Users/u/AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Startup/**",
            "//c/ProgramData/Microsoft/Windows/Start Menu/Programs/StartUp/**",
            "//**/CLAUDE.md",
            "//**/.claude/**",
            // n.º 423: Claude Desktop, git, terminales, cargo y VS Code.
            "//c/Users/u/AppData/Roaming/Claude/**",
            "//c/Users/u/AppData/Local/Packages/*Claude*/**",
            "//c/Users/u/AppData/Local/Packages/Microsoft.WindowsTerminal*/**",
            "//c/Users/u/AppData/Local/Microsoft/Windows Terminal/**",
            "//d/rust/.cargo/**",
            "//**/.git/**",
            "//**/.gitconfig",
            "//**/.bashrc",
            "//**/.bash_profile",
            "//**/.profile",
            "//**/.cargo/**",
            "//**/.vscode/**",
            "//**/*_profile.ps1",
        ] {
            assert!(sin_escribir.contains(&regla.to_string()), "falta {regla}");
        }
        let (privado, sin_escribir) = de_claude_y_de_windows(&|_| None);
        assert!(privado.is_empty());
        assert_eq!(sin_escribir.len(), 15);
        assert!(sin_escribir.iter().all(|x| x.starts_with("//**/")));
    }

    /// Paso 4.5i: Claude Desktop y la terminal a mano leen el `.claude\settings.json` de la carpeta de cada
    /// conversación: las mismas prohibiciones de la conversación (salen de la misma función), sin el conector y sin
    /// memoria; Claude no puede cambiarlo.
    #[test]
    fn la_carpeta_de_claude_lleva_las_mismas_prohibiciones_que_el_panel() {
        let (_tmp, programa, datos) = pc_falso();
        let fuera = ::pruebas::carpeta();
        let mut config = Config::de_fabrica();
        config.claude.escribir = vec![
            fuera.path().display().to_string(),
            datos.display().to_string(),
        ];
        let todas = ["principal".to_string(), "etiqueta-cot".into()];
        let cot = Fija {
            clave: "etiqueta-cot",
            todas: &todas,
        };
        let panel = permisos_fija(&programa, &datos, &config, &cot);
        let carpeta = ajustes_de_carpeta(&programa, &datos, &config, &cot);
        let niega = lista(&carpeta, "deny");
        for regla in lista(&panel, "deny") {
            assert!(niega.contains(&regla), "falta {regla}");
        }
        // Versión 3.2: el conector con el nombre nuevo y con el de antes (si sigue registrado en Claude).
        assert!(niega.contains(&"mcp__builddesk".to_string()));
        assert!(niega.contains(&"mcp__tablero".to_string()));
        assert!(
            !lista(&carpeta, "allow")
                .iter()
                .any(|x| x.starts_with("mcp__builddesk") || x.starts_with("mcp__tablero"))
        );
        assert_eq!(carpeta["autoMemoryEnabled"], false);
        assert_eq!(carpeta["env"]["CLAUDE_CODE_DISABLE_CLAUDE_MDS"], "1");
        assert_eq!(carpeta["env"]["CLAUDE_CODE_DISABLE_AUTO_MEMORY"], "1");
        // Solo la carpeta autorizada de afuera, no la de datos.
        let extra = lista(&carpeta, "additionalDirectories");
        assert_eq!(extra.len(), 1);
        assert_eq!(
            std::fs::canonicalize(&extra[0]).unwrap(),
            std::fs::canonicalize(fuera.path()).unwrap()
        );
        // Se escribe en datos\claude-fijas\etiqueta-cot\.claude\settings.json y es JSON válido igual al de arriba.
        escribir_ajustes_de_carpeta(&programa, &datos, &config, &cot).unwrap();
        let escrito: Value = serde_json::from_str(
            &std::fs::read_to_string(
                carpeta_fija(&datos, "etiqueta-cot").join(".claude/settings.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(escrito, carpeta);
    }

    /// Decisión 403: el Opus del Vigilante solo lee (sus carpetas de referencia y la suya) y solo escribe en su
    /// carpeta; las prohibiciones de siempre ganan aunque una carpeta de referencia sea la de datos.
    #[test]
    fn el_vigilante_solo_lee_sus_carpetas() {
        let (_tmp, programa, datos) = pc_falso();
        let propia = carpeta_vigilante(&datos, "etiqueta-a");
        let empresa = PathBuf::from(r"C:\Cotizaciones\Empresa A");
        let v = permisos_vigilante(
            &programa,
            &datos,
            &Config::de_fabrica(),
            &propia,
            &[empresa.clone(), datos.clone()],
        );
        let deja = lista(&v, "allow");
        let suya = patron(&propia);
        assert!(deja.contains(&format!("Read({})", "//c/Cotizaciones/Empresa A/**")));
        assert!(deja.contains(&format!("Edit({suya}/**)")));
        for nada in ["Read", "Write", "Edit", "Glob", "Grep", "Bash"] {
            assert!(!deja.contains(&nada.to_string()), "{nada} a secas");
        }
        assert!(
            !deja
                .iter()
                .any(|x| (x.starts_with("Edit(") || x.starts_with("Write("))
                    && *x != format!("Edit({suya}/**)")),
            "{deja:?}"
        );
        assert_eq!(
            v["permissions"]["blockWritesOutsideWorkingDirectories"],
            true
        );
        let niega = lista(&v, "deny");
        let d = patron(&datos);
        for regla in [
            "Bash".to_string(),
            "WebFetch".to_string(),
            format!("Read({d}/claves/**)"),
            format!("Read({d}/*.db*)"),
        ] {
            assert!(niega.contains(&regla), "falta {regla}");
        }
        // N.º 404: busca en internet, pero no abre páginas (una dirección armada con datos los sacaría del PC).
        assert!(deja.contains(&"WebSearch".to_string()));
        assert!(!deja.iter().any(|x| x.starts_with("WebFetch")), "{deja:?}");
        assert!(
            deja.contains(&format!("Read({d}/**)")),
            "la escogió, pero lo negado gana"
        );
    }

    /// Versión 3.7 (n.º 465, «leer todo, escribir solo lo suyo»): un agente del orquestador lee en todo el PC (menos lo
    /// negado), busca en internet sin abrir páginas y solo escribe en su carpeta; el repositorio no lo escribe.
    #[test]
    fn el_agente_lee_todo_y_escribe_solo_lo_suyo() {
        let (_tmp, programa, datos) = pc_falso();
        let codigo = programa.parent().unwrap().to_path_buf();
        let propia = carpeta_agente(&datos, "ag-1");
        let v = permisos_agente(&programa, &datos, &Config::de_fabrica(), &propia);
        let suya = patron(&propia);
        assert_eq!(
            lista(&v, "allow"),
            [
                "Read",
                "Glob",
                "Grep",
                "WebSearch",
                &format!("Edit({suya}/**)"),
                "mcp__builddesk__*"
            ]
        );
        assert_eq!(
            v["permissions"]["blockWritesOutsideWorkingDirectories"],
            true
        );
        let niega = lista(&v, "deny");
        let (d, c) = (patron(&datos), patron(&codigo));
        for regla in [
            "Bash".to_string(),
            "WebFetch".to_string(),
            format!("Read({d}/claves/**)"),
            format!("Read({d}/*.db*)"),
            format!("Read({d}/claude-fijas/**)"),
            format!("Edit({c}/apps/**)"),
            format!("Edit({c}/.git/**)"),
        ] {
            assert!(niega.contains(&regla), "falta {regla}");
        }
        for libre in [format!("Edit({suya}/**)"), format!("Read({c}/apps/**)")] {
            assert!(!niega.contains(&libre), "{libre}");
        }
        assert!(!HERRAMIENTAS_AGENTE.contains("WebFetch"));
    }

    #[test]
    fn claude_corre_sin_memoria_propia_ni_claude_md() {
        assert!(ENTORNO.contains(&("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")));
        assert!(ENTORNO.contains(&("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1")));
    }

    #[test]
    fn solo_se_deja_escribir_en_carpetas_fuera_del_tablero() {
        let tmp = ::pruebas::carpeta();
        let codigo = tmp.path().join("codigo");
        let programa = codigo.join("programa");
        let datos = programa.join("datos");
        let afuera = tmp.path().join("Informes");
        for d in [&datos.join("exportes"), &codigo.join("apps"), &afuera] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(codigo.join("Cargo.toml"), "").unwrap();
        let bien = carpeta_para_escribir(&programa, &datos, afuera.to_str().unwrap()).unwrap();
        assert!(bien.ends_with("Informes"));
        for mala in [
            datos.join("exportes"),
            datos.clone(),
            programa.clone(),
            codigo.join("apps"),
            codigo.clone(),
            tmp.path().to_path_buf(),
            tmp.path().join("no-existe"),
        ] {
            assert!(
                carpeta_para_escribir(&programa, &datos, mala.to_str().unwrap()).is_err(),
                "{}",
                mala.display()
            );
        }
    }
}
