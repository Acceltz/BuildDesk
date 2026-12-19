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
     iniciar sesión, o escójalo en Sistema › Claude («Buscar Claude Code…»).";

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
    correr_con_parar(p, cwd, args, entrada, espera, paso, None).await
}

/// Como [`correr`], y además se cierra Claude Code apenas llegue la señal `parar` (versión 3.7: «Detener» un agente).
/// Lo cierra quien lo abrió, con su propio manejador (`kill_on_drop`), nunca por su número de proceso: un número
/// viejo podía ser ya de otro programa (n.º 471). Versión 0.3.9: si falla, el error sale en palabras simples
/// (`super::errores`) y el detalle va al registro.
pub async fn correr_con_parar(
    p: &Programa,
    cwd: &Path,
    args: &[String],
    entrada: &str,
    espera: Duration,
    paso: &(dyn Fn(String) + Send + Sync),
    parar: Option<&tokio::sync::Notify>,
) -> Result<Value> {
    correr_y_esperar(p, cwd, args, entrada, espera, paso, parar)
        .await
        .map_err(super::errores::simple)
}

async fn correr_y_esperar(
    p: &Programa,
    cwd: &Path,
    args: &[String],
    entrada: &str,
    espera: Duration,
    paso: &(dyn Fn(String) + Send + Sync),
    parar: Option<&tokio::sync::Notify>,
) -> Result<Value> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
    // N.º 470: los permisos van siempre en un archivo ([`ajustes_en_archivo`]); en la línea de comandos no caben.
    if let Some(i) = args.iter().position(|x| x == "--settings")
        && args
            .get(i + 1)
            .is_some_and(|v| v.trim_start().starts_with('{'))
    {
        bail!("los permisos de Claude deben ir en un archivo");
    }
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
            let mut resumio = false;
            while let Ok(Some(linea)) = lineas.next_line().await {
                if let Ok(evento) = serde_json::from_str::<Value>(&linea) {
                    // Versión 0.4.3: el límite semanal del plan, si Claude Code lo dice.
                    super::uso::anotar_evento(&evento);
                    // 0.4.4 historial: Claude Code resumió la conversación (se le llenó).
                    resumio |= super::historial::es_compactacion(&evento);
                    describir(&evento).into_iter().for_each(paso);
                    if evento["type"] == "result" {
                        resultado = Some(evento);
                    }
                }
                todo.push_str(&linea);
                todo.push('\n');
            }
            if resumio && let Some(r) = resultado.as_mut() {
                r[super::historial::MARCA] = true.into();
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
    let detener = async {
        match parar {
            Some(n) => n.notified().await,
            None => std::future::pending().await,
        }
    };
    // Al salir por el tiempo o por «Detener», `hijo` se suelta y con él se cierra Claude Code (`kill_on_drop`).
    let (resultado, todo, errores) = tokio::select! {
        r = tokio::time::timeout(espera, trabajo) => {
            r.context("Claude tardó demasiado en contestar; pruebe otra vez")?
        }
        () = detener => bail!("se detuvo"),
    };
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
                    // 0.4.4 claude: en palabras, no el nombre de la herramienta.
                    Some(h) => super::progreso::amable(h),
                    None => format!("Usando {otra}"),
                },
            }
        })
        .collect()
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
const EN_DATOS: [&str; 22] = [
    "claves",
    "respaldos",
    "correo",
    "adjuntos",
    "whatsapp",
    "claude",
    "claude-agentes",
    "claude-fijas",
    super::historial::CARPETA, // 0.4.4 historial
    "claude-terminal",
    "claude-vigilante",
    CARPETA_PERMISOS,
    "exportes",
    "listas",
    "temporal",
    "copia-temporal",
    "config.toml",
    "servicio.candado",
    "servicio.quien",
    "tablero.db",
    "tablero.db-wal",
    "tablero.db-shm",
];

/// Las reglas que cierran `raiz` entera, menos el camino hasta cada una de `propias` (las que estén dentro), que queda
/// libre. Claude Code hace ganar siempre a lo negado, así que no se puede negar la carpeta del programa y abrir una de
/// adentro: se niega, en cada nivel del camino, cada cosa que no es un paso siguiente (lo que hay, lo que se sabe que
/// habrá por su nombre, y los archivos sueltos `*.*` y `.*`). Devuelve los patrones (sin `Read(` ni `Edit(`).
/// Versión 3.8: varias carpetas abiertas (la del agente de una lista y los documentos de su lista); con una sola,
/// las mismas reglas de antes.
fn cerrar(
    raiz: &Path,
    propias: &[&Path],
    conocidos: &dyn Fn(&Path) -> Vec<String>,
    de_buildesk: &dyn Fn(&Path) -> bool,
) -> Vec<String> {
    let restos: Vec<Vec<String>> = propias
        .iter()
        .filter_map(|p| p.strip_prefix(raiz).ok())
        .map(|r| {
            r.components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect()
        })
        .collect();
    if restos.is_empty() {
        return vec![format!("{}/**", patron(raiz))];
    }
    let mut fuera = Vec::new();
    cerrar_nivel(raiz, &restos, conocidos, de_buildesk, &mut fuera);
    fuera
}

/// Un nivel de [`cerrar`]: `restos` son los caminos que faltan desde `nivel` hasta cada carpeta abierta.
fn cerrar_nivel(
    nivel: &Path,
    restos: &[Vec<String>],
    conocidos: &dyn Fn(&Path) -> Vec<String>,
    de_buildesk: &dyn Fn(&Path) -> bool,
    fuera: &mut Vec<String>,
) {
    // Una carpeta abierta es este mismo nivel: todo lo de adentro queda libre.
    if restos.iter().any(Vec::is_empty) {
        return;
    }
    let mut pasos: Vec<String> = Vec::new();
    for r in restos {
        if !pasos.iter().any(|p| p.eq_ignore_ascii_case(&r[0])) {
            pasos.push(r[0].clone());
        }
    }
    let n = patron(nivel);
    if !pasos.iter().any(|p| p.contains('.')) {
        fuera.push(format!("{n}/*.*"));
    }
    if !pasos.iter().any(|p| p.starts_with('.')) {
        fuera.push(format!("{n}/.*"));
    }
    match pasos.as_slice() {
        // Versión 3.7 (n.º 470): donde los nombres los pone solo BuildDesk (las carpetas de cada conversación), no se
        // lista lo que hay: con decenas de agentes la lista no cabía, y una carpeta nueva quedaba abierta.
        [paso] if de_buildesk(nivel) && nombre_de_buildesk(paso) => {
            // Lo de adentro de lo que tiene punto (arriba se niega solo el nombre), y todo lo que no es `paso`.
            fuera.extend([format!("{n}/*.*/**"), format!("{n}/.*/**")]);
            for p in todo_menos(&n, paso) {
                fuera.push(format!("{p}/**"));
                fuera.push(p);
            }
        }
        _ => {
            let mut nombres: Vec<String> = std::fs::read_dir(nivel)
                .map(|d| {
                    d.flatten()
                        .map(|e| e.file_name().to_string_lossy().to_string())
                        .collect()
                })
                .unwrap_or_default();
            nombres.extend(conocidos(nivel));
            nombres.sort();
            nombres.dedup();
            for nombre in nombres
                .iter()
                .filter(|x| !pasos.iter().any(|p| x.eq_ignore_ascii_case(p)))
            {
                let p = patron(&nivel.join(nombre));
                fuera.push(p.clone());
                fuera.push(format!("{p}/**"));
            }
        }
    }
    for paso in &pasos {
        let siguen: Vec<Vec<String>> = restos
            .iter()
            .filter(|r| r[0].eq_ignore_ascii_case(paso))
            .map(|r| r[1..].to_vec())
            .collect();
        cerrar_nivel(&nivel.join(paso), &siguen, conocidos, de_buildesk, fuera);
    }
}

/// Las carpetas de `datos\` donde cada conversación tiene la suya, con un nombre que pone BuildDesk. Versión 3.8:
/// también `listas` (los documentos de cada lista, con su id): el agente de una lista abre la de su lista y las de
/// las demás quedan negadas aunque se creen después.
/// 0.4.4 historial: también `claude-historial` (el de cada conversación fija, que solo ella lee).
const DE_CADA_CONVERSACION: [&str; 6] = [
    "claude-agentes",
    "claude-fijas",
    super::historial::CARPETA,
    "claude-terminal",
    "claude-vigilante",
    "listas",
];

/// Un nombre como los que pone BuildDesk a esas carpetas: letras sin tilde, números y `-`.
fn nombre_de_buildesk(nombre: &str) -> bool {
    !nombre.is_empty()
        && nombre
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Versión 3.7 (n.º 470): las reglas que niegan en la carpeta `n` todo nombre de BuildDesk que no sea `paso`, sin
/// saber cuáles hay. Claude Code no entiende `[!x]` ni `[^x]` como «todo menos x» (los toma como la lista `!`, `x`;
/// probado a mano con el CLI), así que en cada letra se escribe la lista de las demás: «empieza igual hasta aquí y
/// sigue con otra letra». Además lo que es el comienzo de `paso` y lo que sigue después de él. Compara sin mirar
/// mayúsculas, como las rutas de Windows (probado también).
fn todo_menos(n: &str, paso: &str) -> Vec<String> {
    let letras: Vec<char> = paso.chars().map(|c| c.to_ascii_lowercase()).collect();
    let mut v = Vec::new();
    for (i, c) in letras.iter().enumerate() {
        let antes: String = letras[..i].iter().collect();
        v.push(format!("{n}/{antes}{}*", menos(*c)));
        if i > 0 {
            v.push(format!("{n}/{antes}"));
        }
    }
    v.push(format!("{n}/{paso}?*"));
    v
}

/// `[…]` con `0-9`, `a-z` y `-` menos `c`, en rangos (`[0-46-9a-z-]` para `5`).
fn menos(c: char) -> String {
    let todas: Vec<char> = ('0'..='9').chain('a'..='z').filter(|x| *x != c).collect();
    let mut s = String::from("[");
    let mut i = 0;
    while i < todas.len() {
        let mut j = i;
        while j + 1 < todas.len() && todas[j + 1] as u32 == todas[j] as u32 + 1 {
            j += 1;
        }
        match j - i {
            0 => s.push(todas[i]),
            1 => s.extend([todas[i], todas[j]]),
            _ => s.extend([todas[i], '-', todas[j]]),
        }
        i = j + 1;
    }
    if c != '-' {
        s.push('-');
    }
    s.push(']');
    s
}

/// Lo que se niega en toda conversación con herramientas (decisión 403): la consola y la carpeta del programa con
/// todo lo que tiene (`datos` incluida: base, claves, WhatsApp, respaldos, correo, config.toml…), menos `propia`
/// (la carpeta de trabajo de la conversación); en `datos\claude-fijas`, `claude-agentes`… también las de las otras
/// conversaciones, también las que se creen después (n.º 470). Versión 3.7 (n.º 466): el repositorio entero (el código, `.git`, `local`, `.worktrees`, `.claude`,
/// `tools`…) tampoco se escribe; leerlo sí, menos el programa y los datos. Fuera del programa se niega solo lo que es de BuildDesk o de Claude Code: la copia externa de los
/// respaldos (la base entera) y `~\.claude` (la sesión de
/// Claude Code y sus ajustes). Claude no puede cambiar los ajustes de su propia carpeta. Versión 3.6 (n.º 405): ni
/// escribir lo que se saltaría el «sin consola» ([`de_claude_y_de_windows`]).
fn negado(programa: &Path, datos: &Path, config: &Config, propia: Option<&Path>) -> Vec<String> {
    negado_con(programa, datos, config, propia, &[])
}

/// Como [`negado`], con más carpetas abiertas para leer (`mas`: los documentos de una lista, versión 3.8), que no se
/// niegan aquí; quien las abre decide qué se puede hacer en ellas.
fn negado_con(
    programa: &Path,
    datos: &Path,
    config: &Config,
    propia: Option<&Path>,
    mas: &[&Path],
) -> Vec<String> {
    let abiertas: Vec<&Path> = propia.into_iter().chain(mas.iter().copied()).collect();
    let mut niega: Vec<String> = vec!["Bash".into(), "PowerShell".into(), "NotebookEdit".into()];
    let conocidos = |nivel: &Path| -> Vec<String> {
        if nivel == datos {
            EN_DATOS.iter().map(|x| x.to_string()).collect()
        } else {
            Vec::new()
        }
    };
    let de_buildesk = |nivel: &Path| -> bool {
        nivel.parent() == Some(datos)
            && nivel.file_name().is_some_and(|f| {
                DE_CADA_CONVERSACION
                    .iter()
                    .any(|c| f.eq_ignore_ascii_case(*c))
            })
    };
    let mut fuera = cerrar(programa, &abiertas, &conocidos, &de_buildesk);
    if !datos.starts_with(programa) {
        fuera.extend(cerrar(datos, &abiertas, &conocidos, &de_buildesk));
    }
    // Versión 3.7 (n.º 466): el repositorio, solo para escribir (con el camino hasta la carpeta propia libre).
    let codigo = carpeta_del_codigo(programa)
        .map(|c| cerrar(&c, &abiertas, &conocidos, &de_buildesk))
        .unwrap_or_default();
    // Las bases (y sus -wal y -shm) en datos, también las que se llamen distinto.
    fuera.push(format!("{}/*.db*", patron(datos)));
    for c in de_buildesk_fuera(config) {
        fuera.push(format!("{}/**", patron(&c)));
    }
    let (privado, sin_escribir) = de_claude_y_de_windows(&|k| std::env::var_os(k));
    fuera.extend(privado);
    // Versión 0.4.2 (n.º 770): la llave privada de las actualizaciones (`local\llaves` del repositorio, que se lee
    // por el n.º 466); los `*.llave` de cualquier carpeta van en `de_claude_y_de_windows`.
    fuera.extend(llaves_del_repositorio(programa));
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

/// Versión 0.4.2 (n.º 770): la extensión de la llave privada de las actualizaciones (`tools/llave_actualizar.py` la
/// guarda como `local\llaves\actualizar.llave`). Ninguna conversación lee ni escribe un archivo así, en ninguna
/// carpeta.
pub const EXTENSION_LLAVE: &str = "llave";

/// Versión 0.4.2 (n.º 770): la carpeta de las llaves del repositorio (`local\llaves`), entera, como regla.
fn llaves_del_repositorio(programa: &Path) -> Option<String> {
    carpeta_del_codigo(programa).map(|c| format!("{}/**", patron(&c.join("local").join("llaves"))))
}

/// Lo de BuildDesk que está fuera del programa: la copia externa de los respaldos (la de ahora y la de antes del
/// nombre BuildDesk, versión 3.2).
fn de_buildesk_fuera(config: &Config) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let externa = config.respaldo.copia_externa.trim();
    if !externa.is_empty() {
        for c in [
            nucleo::respaldo::CARPETA_EXTERNA,
            nucleo::respaldo::CARPETA_EXTERNA_VIEJA,
        ] {
            v.push(Path::new(externa).join(c));
        }
    }
    v
}

/// N.º 473: lo privado de la carpeta del usuario que ninguna conversación lee (las sesiones y ajustes de Claude
/// Code, las llaves y claves de otros programas). (ruta, es carpeta).
fn privado_del_usuario(entorno: &dyn Fn(&str) -> Option<OsString>) -> Vec<(PathBuf, bool)> {
    let mut v = Vec::new();
    if let Some(casa) = entorno("USERPROFILE").or_else(|| entorno("HOME")) {
        let casa = Path::new(&casa);
        v.push((casa.join(".claude"), true));
        v.push((casa.join(".claude.json"), false));
        for c in [".ssh", ".aws", ".azure"] {
            v.push((casa.join(c), true));
        }
        v.push((casa.join(".config").join("gh"), true));
        for f in [".git-credentials", ".npmrc", ".netrc"] {
            v.push((casa.join(f), false));
        }
    }
    if let Some(c) = entorno("CLAUDE_CONFIG_DIR").filter(|c| !c.is_empty()) {
        v.push((PathBuf::from(c), true));
    }
    v
}

/// Versión 3.8 (n.º 557): lo que Claude no lee, como rutas (no como reglas de Claude Code), para quien copia
/// archivos de parte de Claude (los documentos que el orquestador agrega a una lista): el programa, los datos, el
/// código, lo de BuildDesk fuera del programa y lo privado del usuario. Además, ningún `*.builddesk`
/// ([`se_puede_leer`]). `entorno` lee las variables (en las pruebas, unas falsas).
pub fn no_se_leen(
    programa: &Path,
    datos: &Path,
    config: &Config,
    entorno: &dyn Fn(&str) -> Option<OsString>,
) -> Vec<PathBuf> {
    let mut v = vec![programa.to_path_buf(), datos.to_path_buf()];
    v.extend(carpeta_del_codigo(programa));
    v.extend(de_buildesk_fuera(config));
    v.extend(privado_del_usuario(entorno).into_iter().map(|(p, _)| p));
    // Comparadas ya resueltas (como las rutas que se revisan); las que no existen no pueden tener nada.
    v.into_iter()
        .filter_map(|p| std::fs::canonicalize(p).ok())
        .collect()
}

/// N.º 557: si una ruta ya resuelta (`canonicalize`) se puede leer: no está dentro de nada de [`no_se_leen`] y no es
/// una copia completa de BuildDesk (`*.builddesk`, n.º 473: trae las claves y las sesiones de WhatsApp).
pub fn se_puede_leer(prohibidas: &[PathBuf], ruta: &Path) -> bool {
    // N.º 770: tampoco la llave privada de las actualizaciones, esté donde esté.
    let copia = ruta.extension().is_some_and(|x| {
        x.eq_ignore_ascii_case("builddesk") || x.eq_ignore_ascii_case(EXTENSION_LLAVE)
    });
    !copia && !prohibidas.iter().any(|p| ruta.starts_with(p))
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
    // Versión 3.7 (n.º 473): las copias completas de BuildDesk (traen las claves y las sesiones de WhatsApp), en
    // cualquier carpeta; `~\.claude`, `CLAUDE_CONFIG_DIR` y las llaves y claves de otros programas.
    privado.push("//**/*.builddesk".into());
    // Versión 0.4.2 (n.º 770): la llave privada de las actualizaciones, también si alguien la copió a otra carpeta.
    privado.push(format!("//**/*.{EXTENSION_LLAVE}"));
    for (p, carpeta) in privado_del_usuario(entorno) {
        privado.push(if carpeta {
            format!("{}/**", patron(&p))
        } else {
            patron(&p)
        });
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
    control_total(negado(programa, datos, config, None))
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

/// Versión 3.7 (n.º 470): la carpeta de `datos\` donde van los permisos de cada conversación, en un archivo. Ninguna
/// conversación la lee ni la escribe (está en lo negado de `datos`).
pub const CARPETA_PERMISOS: &str = "claude-permisos";

/// Versión 3.7 (n.º 470): cambia los permisos de `--settings` (un JSON) por un archivo con ellos en
/// `datos\claude-permisos\<nombre>.json`, como hace «Abrir en terminal». Con decenas de agentes el JSON pasaba de los
/// 32.767 caracteres que deja Windows en la línea de comandos y ninguno arrancaba. Solo escribe si cambió, y de una
/// vez (otro archivo y luego cambiarle el nombre), para que un Claude que arranca no lea uno a medias.
pub fn ajustes_en_archivo(args: &[String], datos: &Path, nombre: &str) -> Result<Vec<String>> {
    let mut a = args.to_vec();
    let Some(v) = a
        .iter()
        .position(|x| x == "--settings")
        .and_then(|i| a.get_mut(i + 1))
        .filter(|v| v.trim_start().starts_with('{'))
    else {
        return Ok(a);
    };
    let dir = datos.join(CARPETA_PERMISOS);
    std::fs::create_dir_all(&dir)?;
    let limpio = limpio(nombre);
    let ruta = dir.join(format!("{limpio}.json"));
    if std::fs::read_to_string(&ruta).ok().as_deref() != Some(v.as_str()) {
        let nuevo = dir.join(format!("{limpio}.{}.nuevo", uuid::Uuid::new_v4()));
        std::fs::write(&nuevo, v.as_bytes())
            .with_context(|| format!("al escribir {}", nuevo.display()))?;
        std::fs::rename(&nuevo, &ruta).inspect_err(|_| {
            let _ = std::fs::remove_file(&nuevo);
        })?;
    }
    *v = ruta.display().to_string();
    Ok(a)
}

/// Paso 4.5j: la carpeta de trabajo de una conversación fija (`principal`, `etiqueta-<id>`). Cada una tiene la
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
    datos.join("claude-agentes").join(limpio(id))
}

/// Un nombre que sirve de carpeta o archivo: solo letras y números sin tilde; lo demás, guion.
fn limpio(nombre: &str) -> String {
    nombre
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// Versión 3.7 (n.º 465, «leer todo, escribir solo lo suyo»): los permisos de un agente que desplegó el orquestador.
/// Lee en todo el PC (Read, Glob, Grep) menos lo negado de siempre, busca en internet sin abrir páginas (sin
/// WebFetch, como el Vigilante: una dirección armada con lo que leyó sacaría datos del PC), escribe solo en su carpeta
/// (`datos\claude-agentes\<id>`), el conector tapado y sin consola. Lo que produce son propuestas. «Abrir en
/// terminal» de un agente usa estos mismos.
pub fn permisos_agente(programa: &Path, datos: &Path, config: &Config, propia: &Path) -> Value {
    let suya = patron(propia);
    let mut niega = negado(programa, datos, config, Some(propia));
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

/// Una conversación fija: su clave (`principal`, `etiqueta-<id>`).
pub struct Fija<'a> {
    pub clave: &'a str,
}

/// Los permisos de una conversación fija (la maneja el usuario): control total menos la carpeta del programa, con su
/// carpeta abierta y las de las demás conversaciones cerradas (el Claude de una etiqueta no ve lo que escribió otro).
/// 0.4.4 historial: además lee su historial (`datos\claude-historial\<clave>`, lo de los temas cerrados), que no
/// puede cambiar ni borrar; el de las demás conversaciones sigue cerrado.
pub fn permisos_fija(programa: &Path, datos: &Path, config: &Config, fija: &Fija) -> Value {
    let propia = carpeta_fija(datos, fija.clave);
    let historial = super::historial::carpeta(datos, fija.clave);
    let mut niega = negado_con(programa, datos, config, Some(&propia), &[&historial]);
    niega.push(format!("Edit({}/**)", patron(&historial)));
    control_total(niega)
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
    solo_lectura(programa, datos, config, propia, carpetas, None)
}

/// Versión 3.8: el agente de una lista. Lo despierta la respuesta de OTRA persona (un proveedor), como al Vigilante,
/// así que tiene sus mismos permisos de solo lectura: su carpeta (`datos\claude-agentes\<id>`, la única donde
/// escribe), las carpetas de referencia de la etiqueta de la lista y, además, los documentos de su lista
/// (`datos\listas\<lista>`, solo leer). Sin WebFetch, sin consola; el conector tapado a su lista (`TABLERO_LISTA`).
/// «Abrir en terminal» usa estos mismos.
pub fn permisos_lista(
    programa: &Path,
    datos: &Path,
    config: &Config,
    propia: &Path,
    carpetas: &[PathBuf],
    documentos: &Path,
) -> Value {
    solo_lectura(programa, datos, config, propia, carpetas, Some(documentos))
}

/// La carpeta de los documentos de una lista (`datos\listas\<lista>`).
pub fn carpeta_lista(datos: &Path, lista: &str) -> PathBuf {
    datos.join("listas").join(limpio(lista))
}

fn solo_lectura(
    programa: &Path,
    datos: &Path,
    config: &Config,
    propia: &Path,
    carpetas: &[PathBuf],
    documentos: Option<&Path>,
) -> Value {
    let suya = patron(propia);
    let mut deja = vec![
        format!("Read({suya}/**)"),
        format!("Edit({suya}/**)"),
        "WebSearch".to_string(),
        format!("mcp__{}__*", crate::claude::CONECTOR),
    ];
    deja.extend(carpetas.iter().map(|c| format!("Read({}/**)", patron(c))));
    deja.extend(documentos.map(|d| format!("Read({}/**)", patron(d))));
    // Versión 3.6 (n.º 404): sin WebFetch, y negado aunque alguien lo agregue a sus herramientas: una dirección web
    // armada con lo que leyó (`https://…/?d=<datos>`) sacaría los datos del usuario del PC.
    let mut niega = negado_con(programa, datos, config, Some(propia), documentos.as_slice());
    niega.push("WebFetch".into());
    // Los documentos de la lista se leen, nunca se escriben.
    niega.extend(documentos.map(|d| format!("Edit({}/**)", patron(d))));
    json!({
        "autoMemoryEnabled": false,
        "permissions": {
            "allow": deja,
            "deny": niega,
            "blockWritesOutsideWorkingDirectories": true,
        },
    })
}

/// Paso 4.5j: los ajustes de la carpeta de una conversación fija (`.claude\settings.json`), que leen Claude Desktop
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

/// Que una ruta ya resuelta (`canonicalize`) no sea, no tenga adentro ni esté dentro del programa, de los datos ni
/// del código de BuildDesk. La usan las carpetas que Claude puede escribir y, desde la 3.8 (n.º 552), las carpetas y
/// archivos que el orquestador agrega a una lista.
pub fn fuera_de_buildesk(programa: &Path, datos: &Path, ruta: &Path) -> Result<()> {
    let prohibidas = [
        Some(programa.to_path_buf()),
        Some(datos.to_path_buf()),
        carpeta_del_codigo(programa),
    ];
    for prohibida in prohibidas.into_iter().flatten() {
        let Ok(prohibida) = std::fs::canonicalize(&prohibida) else {
            continue;
        };
        if ruta.starts_with(&prohibida) || prohibida.starts_with(ruta) {
            bail!(
                "«{}» es o tiene adentro el programa, el código o los datos de BuildDesk",
                ruta.display()
            );
        }
    }
    Ok(())
}

/// Una ruta resuelta sin el «\\?\» que pone Windows: así la ve el usuario y así la entiende Claude. Versión 3.8
/// (n.º 563): una de red, `\\?\UNC\servidor\carpeta`, queda `\\servidor\carpeta` (sin «UNC\», que no es una ruta).
pub fn a_la_vista(ruta: PathBuf) -> PathBuf {
    let texto = ruta.display().to_string();
    if let Some(red) = texto.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{red}"));
    }
    texto
        .strip_prefix(r"\\?\")
        .map(PathBuf::from)
        .unwrap_or(ruta)
}

/// Para las pruebas: si las reglas negadas de `ajustes` (`deny`) cierran `ruta` a la herramienta `h` (`Read` o
/// `Edit`), comparando como Claude Code (sin mirar mayúsculas; `**` cualquier camino, `*` y `?` dentro de un nombre,
/// `[…]` una de esas letras, `\x` la letra tal cual).
#[cfg(test)]
pub(crate) fn niega(ajustes: &Value, h: &str, ruta: &Path) -> bool {
    fn igual(p: &[char], s: &[char]) -> bool {
        match p {
            [] => s.is_empty(),
            ['*', '*', resto @ ..] => (0..=s.len()).any(|k| igual(resto, &s[k..])),
            ['*', resto @ ..] => (0..=s.len())
                .take_while(|k| *k == 0 || s[*k - 1] != '/')
                .any(|k| igual(resto, &s[k..])),
            ['?', resto @ ..] => !s.is_empty() && s[0] != '/' && igual(resto, &s[1..]),
            ['[', ..] => {
                let Some(fin) = p.iter().skip(2).position(|c| *c == ']').map(|f| f + 2) else {
                    return false;
                };
                let clase = &p[1..fin];
                let Some(c) = s.first().map(|c| c.to_ascii_lowercase()) else {
                    return false;
                };
                let mut dentro = false;
                let mut i = 0;
                while i < clase.len() {
                    if i + 2 < clase.len() && clase[i + 1] == '-' {
                        dentro |= (clase[i]..=clase[i + 2]).contains(&c);
                        i += 3;
                    } else {
                        dentro |= clase[i] == c;
                        i += 1;
                    }
                }
                dentro && igual(&p[fin + 1..], &s[1..])
            }
            ['\\', x, resto @ ..] => {
                s.first().map(|c| c.to_ascii_lowercase()) == Some(x.to_ascii_lowercase())
                    && igual(resto, &s[1..])
            }
            [x, resto @ ..] => {
                s.first().map(|c| c.to_ascii_lowercase()) == Some(x.to_ascii_lowercase())
                    && igual(resto, &s[1..])
            }
        }
    }
    let s: Vec<char> = patron(ruta).chars().collect();
    ajustes["permissions"]["deny"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r.as_str())
        .filter_map(|r| r.strip_prefix(h)?.strip_prefix('(')?.strip_suffix(')'))
        .any(|p| igual(&p.chars().collect::<Vec<_>>(), &s))
}

#[cfg(test)]
mod pruebas {
    use super::niega as niega_;
    use super::*;

    /// Versión 3.8, segunda revisión (n.º 563): una ruta de red resuelta (`\\?\UNC\…`) se muestra como `\\servidor\…`; una
    /// de disco, sin el `\\?\`.
    #[test]
    fn una_ruta_de_red_queda_como_la_escribe_el_usuario() {
        assert_eq!(
            a_la_vista(PathBuf::from(r"\\?\UNC\servidor\obras\cotizaciones")),
            PathBuf::from(r"\\servidor\obras\cotizaciones")
        );
        assert_eq!(
            a_la_vista(PathBuf::from(r"\\?\C:\Obras\cotizaciones")),
            PathBuf::from(r"C:\Obras\cotizaciones")
        );
        assert_eq!(a_la_vista(PathBuf::from(r"D:\x")), PathBuf::from(r"D:\x"));
    }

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

    /// 0.4.4 historial: un Claude Code inventado (un .cmd que escribe un stream-json guardado, sin Claude) que resume la
    /// conversación a mitad de la vuelta: el resultado lleva la marca; sin el evento, no.
    #[cfg(windows)]
    #[tokio::test]
    async fn el_resumen_de_claude_code_queda_marcado_en_el_resultado() {
        let tmp = ::pruebas::carpeta();
        let cmd = tmp.path().join("claude.cmd");
        std::fs::write(&cmd, "@type \"%~dp0salida.jsonl\"\r\n").unwrap();
        let p = desde_archivo(&cmd, None);
        let salida = |con_resumen: bool| {
            let mut l = vec![
                json!({"type": "system", "subtype": "init", "session_id": "s"}).to_string(),
                json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "Hola"}]}}).to_string(),
            ];
            if con_resumen {
                l.insert(
                    1,
                    json!({"type": "system", "subtype": "compact_boundary", "session_id": "s",
                    "compact_metadata": {"trigger": "auto", "pre_tokens": 190000}})
                    .to_string(),
                );
            }
            l.push(json!({"type": "result", "subtype": "success", "is_error": false, "result": "Hola", "session_id": "s"}).to_string());
            std::fs::write(tmp.path().join("salida.jsonl"), l.join("\n") + "\n").unwrap();
        };
        let espera = Duration::from_secs(60);
        salida(true);
        let r = correr(&p, tmp.path(), &[], "", espera, &|_| {})
            .await
            .unwrap();
        assert_eq!(r["result"], "Hola");
        assert!(super::super::historial::compactado(&r));
        salida(false);
        let r = correr(&p, tmp.path(), &[], "", espera, &|_| {})
            .await
            .unwrap();
        assert!(!super::super::historial::compactado(&r));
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
                "Leyendo chats de WhatsApp",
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
        let v = permisos_fija(
            &programa,
            &datos,
            &config,
            &Fija {
                clave: "etiqueta-a",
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
            // Claude no cambia los ajustes de su carpeta.
            format!("Edit({f}/etiqueta-a/.claude/**)"),
            // Fuera del programa, solo lo de BuildDesk y de Claude Code.
            "Read(//e/USB/BuildDesk/**)".to_string(),
            "Read(//e/USB/Tablero/**)".to_string(),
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
        // N.º 470: las carpetas de las otras conversaciones, existan o no, sin listarlas; la suya no.
        let fijas = datos.join("claude-fijas");
        for otra in [
            "principal",
            "etiqueta-cot",
            "etiqueta-b",
            "etiqueta-ab",
            "etiqueta",
            "ETIQUETA-B",
            "etiqueta-a2",
            ".x",
            "otra cosa",
        ] {
            for h in ["Read", "Edit"] {
                assert!(niega_(&v, h, &fijas.join(otra).join("n.txt")), "{h} {otra}");
            }
        }
        assert!(!niega_(&v, "Read", &fijas.join("etiqueta-a").join("n.txt")));
        assert!(!niega_(&v, "Edit", &fijas.join("ETIQUETA-A").join("n.txt")));
        assert!(niega_(
            &v,
            "Read",
            &datos.join("claude-agentes").join("x").join("n.txt")
        ));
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
                &Fija { clave: "principal" },
            ),
            "deny",
        );
        assert!(v.contains(&format!("Read({}/**)", patron(&p2))));
        assert!(v.contains(&format!("Read({}/claves/**)", patron(&d2))));
        assert!(!v.contains(&format!("Read({}/**)", patron(&d2))));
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
                "//**/*.builddesk",
                "//**/*.llave",
                "//c/Users/u/.claude/**",
                "//c/Users/u/.claude.json",
                // N.º 473: llaves y claves de otros programas.
                "//c/Users/u/.ssh/**",
                "//c/Users/u/.aws/**",
                "//c/Users/u/.azure/**",
                "//c/Users/u/.config/gh/**",
                "//c/Users/u/.git-credentials",
                "//c/Users/u/.npmrc",
                "//c/Users/u/.netrc",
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
        assert_eq!(privado, ["//**/*.builddesk", "//**/*.llave"]);
        assert_eq!(sin_escribir.len(), 15);
        assert!(sin_escribir.iter().all(|x| x.starts_with("//**/")));
    }

    /// N.º 770: la llave privada de las actualizaciones (`local\llaves` del repositorio, y cualquier `*.llave`) no
    /// la lee ni la escribe ninguna conversación: el orquestador y las de etiqueta, los agentes, el Vigilante y el
    /// agente de una lista (Bash y PowerShell ya están negados en todas; Grep y Glob siguen las reglas de Read).
    /// Tampoco se puede agregar a una lista (`se_puede_leer`). El resto del repositorio se sigue leyendo (n.º 466).
    #[test]
    fn ninguna_conversacion_lee_la_llave_de_las_actualizaciones() {
        let (_tmp, programa, datos) = pc_falso();
        let codigo = programa.parent().unwrap().to_path_buf();
        let llaves = codigo.join("local").join("llaves");
        std::fs::create_dir_all(&llaves).unwrap();
        let config = Config::de_fabrica();
        let propia = carpeta_agente(&datos, "a1");
        let todas = [
            ("sin carpeta", permisos(&programa, &datos, &config)),
            (
                "orquestador",
                permisos_fija(&programa, &datos, &config, &Fija { clave: "principal" }),
            ),
            (
                "etiqueta",
                permisos_fija(
                    &programa,
                    &datos,
                    &config,
                    &Fija {
                        clave: "etiqueta-a",
                    },
                ),
            ),
            (
                "agente",
                permisos_agente(&programa, &datos, &config, &propia),
            ),
            (
                "vigilante",
                permisos_vigilante(
                    &programa,
                    &datos,
                    &config,
                    &propia,
                    std::slice::from_ref(&codigo),
                ),
            ),
            // Aunque la carpeta de documentos fuera la de las llaves: lo negado manda sobre lo permitido.
            (
                "lista",
                permisos_lista(
                    &programa,
                    &datos,
                    &config,
                    &propia,
                    std::slice::from_ref(&codigo),
                    &llaves,
                ),
            ),
            (
                "carpeta de Claude Desktop",
                ajustes_de_carpeta(&programa, &datos, &config, &Fija { clave: "principal" }),
            ),
        ];
        let otra = PathBuf::from(r"D:\copias\actualizar.LLAVE"); // solo se compara, no se crea
        for (nombre, v) in &todas {
            for h in ["Read", "Edit"] {
                for ruta in [
                    llaves.join("actualizar.llave"),
                    llaves.join("otra-cosa.txt"),
                    llaves.join("sub").join("x"),
                    otra.clone(),
                ] {
                    assert!(niega_(v, h, &ruta), "{nombre}: {h} {}", ruta.display());
                }
            }
            for h in ["Bash", "PowerShell"] {
                assert!(lista(v, "deny").contains(&h.to_string()), "{nombre}: {h}");
            }
        }
        // El resto del repositorio se sigue leyendo (n.º 466), también `local` y la llave pública.
        let (_, v) = &todas[1];
        assert!(!niega_(v, "Read", &codigo.join("local").join("notas.txt")));
        assert!(!niega_(
            v,
            "Read",
            &codigo.join("apps").join("llave-actualizar.pub")
        ));
        // Ni copiarla a una lista.
        let prohibidas = no_se_leen(&programa, &datos, &config, &|_| None);
        std::fs::write(llaves.join("actualizar.llave"), "x").unwrap();
        let resuelta = std::fs::canonicalize(llaves.join("actualizar.llave")).unwrap();
        assert!(!se_puede_leer(&prohibidas, &resuelta));
        let fuera = ::pruebas::carpeta();
        let suelta = fuera.path().join("actualizar.llave");
        std::fs::write(&suelta, "x").unwrap();
        assert!(!se_puede_leer(
            &[],
            &std::fs::canonicalize(&suelta).unwrap()
        ));
    }

    /// Paso 4.5j: Claude Desktop y la terminal a mano leen el `.claude\settings.json` de la carpeta de cada
    /// conversación: las mismas prohibiciones de la conversación (salen de la misma función), sin el conector y sin
    /// memoria; Claude no puede cambiarlo.
    #[test]
    fn la_carpeta_de_claude_lleva_las_mismas_prohibiciones_que_el_panel() {
        let (_tmp, programa, datos) = pc_falso();
        let config = Config::de_fabrica();

        let cot = Fija {
            clave: "etiqueta-cot",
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
        // 0.4.3: sin carpetas extra (`[claude] escribir` se quitó: ya escribe en todo el PC menos BuildDesk).
        assert!(
            carpeta["permissions"]
                .get("additionalDirectories")
                .is_none()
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

    /// 0.4.4 historial: cada conversación fija lee su historial (`datos\claude-historial\<clave>`) y no lo cambia ni lo
    /// borra; no lee el de otra conversación (tampoco uno que se cree después), y los agentes, el Vigilante y las
    /// listas no leen ninguno. Lo mismo en los ajustes de su carpeta (terminal y Claude Desktop).
    #[test]
    fn cada_conversacion_lee_solo_su_historial_y_no_lo_cambia() {
        let (_tmp, programa, datos) = pc_falso();
        std::fs::create_dir_all(datos.join("claude-historial").join("principal")).unwrap();
        std::fs::create_dir_all(datos.join("claude-historial").join("etiqueta-cot")).unwrap();
        let config = Config::de_fabrica();
        let h = |clave: &str| {
            datos
                .join("claude-historial")
                .join(clave)
                .join("2026-12-18-tema.md")
        };
        for v in [
            permisos_fija(&programa, &datos, &config, &Fija { clave: "principal" }),
            ajustes_de_carpeta(&programa, &datos, &config, &Fija { clave: "principal" }),
        ] {
            assert!(!niega_(&v, "Read", &h("principal")), "lee su historial");
            assert!(
                niega_(&v, "Edit", &h("principal")),
                "no lo cambia ni lo borra"
            );
            assert!(!niega_(
                &v,
                "Edit",
                &carpeta_fija(&datos, "principal").join("nota.md")
            ));
            for otra in ["etiqueta-cot", "etiqueta-nueva", "princip", "principal2"] {
                assert!(
                    niega_(&v, "Read", &h(otra)),
                    "no lee el historial de {otra}"
                );
            }
            assert!(niega_(
                &v,
                "Read",
                &datos.join("claude-historial").join("x.md")
            ));
        }
        let agente = carpeta_agente(&datos, "a1");
        let vigilante = carpeta_vigilante(&datos, "etiqueta-cot");
        for v in [
            permisos_agente(&programa, &datos, &config, &agente),
            permisos_vigilante(&programa, &datos, &config, &vigilante, &[]),
            permisos(&programa, &datos, &config),
        ] {
            for clave in ["principal", "etiqueta-cot"] {
                assert!(niega_(&v, "Read", &h(clave)), "{clave}");
            }
        }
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

    /// N.º 470: la carpeta de cada agente se cierra a los demás sin listarlas: 200 que ya están y una que se crea
    /// después quedan negadas igual, la suya no, y las reglas no crecen con la cantidad de agentes.
    #[test]
    fn un_agente_no_lee_a_los_demas_ni_a_los_que_llegan_despues() {
        let (_tmp, programa, datos) = pc_falso();
        let mio = "3f2a9c1e-0b7d-4e55-9a1c-77d0e2b4c6aa";
        let propia = carpeta_agente(&datos, mio);
        std::fs::create_dir_all(&propia).unwrap();
        let config = Config::de_fabrica();
        let solo = permisos_agente(&programa, &datos, &config, &propia);
        let mut otros = Vec::new();
        for _ in 0..200 {
            let o = carpeta_agente(&datos, &uuid::Uuid::new_v4().to_string());
            std::fs::create_dir_all(&o).unwrap();
            otros.push(o);
        }
        let v = permisos_agente(&programa, &datos, &config, &propia);
        assert_eq!(v, solo, "las reglas no dependen de cuántos agentes hay");
        let despues = carpeta_agente(&datos, "3f2a9c1e-0b7d-4e55-9a1c-77d0e2b4c6ab");
        let agentes = datos.join("claude-agentes");
        for o in otros.iter().chain([
            &despues,
            &agentes.join("3f2a9c1e"),
            &agentes.join(format!("{mio}x")),
            &agentes.join(mio.to_uppercase().replace("AA", "AB")),
            &agentes.join(".x"),
        ]) {
            for h in ["Read", "Edit"] {
                assert!(niega_(&v, h, &o.join("nota.txt")), "{h} {}", o.display());
            }
        }
        for h in ["Read", "Edit"] {
            assert!(!niega_(&v, h, &propia.join("sub").join("nota.txt")), "{h}");
        }
        assert!(!niega_(&v, "Read", Path::new(r"C:\Obras\acta.pdf")));
        assert!(niega_(
            &v,
            "Read",
            &datos.join("claude-permisos").join("a.json")
        ));
        assert!(niega_(
            &v,
            "Read",
            &datos.join("claude-fijas").join("principal").join("n.txt")
        ));
        assert_eq!(menos('5'), "[0-46-9a-z-]");
        assert_eq!(menos('-'), "[0-9a-z]");
        assert_eq!(menos('a'), "[0-9b-z-]");
        assert_eq!(menos('z'), "[0-9a-y-]");
    }

    #[test]
    fn claude_corre_sin_memoria_propia_ni_claude_md() {
        assert!(ENTORNO.contains(&("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")));
        assert!(ENTORNO.contains(&("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1")));
    }
}
