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

/// Lo que Claude puede y no puede en la charla del panel (paso 4.5d). Escribe solo en sus carpetas de trabajo:
/// `datos\claude` y las que el usuario le dio en Configuración → Claude (`--add-dir`), con
/// `blockWritesOutsideWorkingDirectories` (docs: settings-reference, Claude Code 2.1.314 o más nuevo). Las reglas
/// de abajo sobran mientras esa llave funcione; quedan por si acaso. Lee donde quiera, menos lo privado: las claves,
/// la base, el correo, los adjuntos y WhatsApp del Tablero (eso lo lee por el conector, solo lo de trabajo), la
/// copia externa de los respaldos, el conector viejo y lo de Claude Code (`~\.claude`, con su sesión).
pub fn permisos(programa: &Path, datos: &Path, config: &Config) -> Value {
    let mut niega: Vec<String> = vec!["Bash".into(), "PowerShell".into(), "NotebookEdit".into()];
    let p = patron(programa);
    // Los ejecutables y archivos sueltos del programa (las carpetas no: ahí está `datos`).
    niega.extend([format!("Edit({p}/*.*)"), format!("Edit({p}/.*)")]);
    if let Some(codigo) = carpeta_del_codigo(programa) {
        let c = patron(&codigo);
        niega.extend([format!("Edit({c}/*.*)"), format!("Edit({c}/.*)")]);
        for carpeta in ["apps", "crates", "docs"] {
            niega.push(format!("Edit({c}/{carpeta}/**)"));
        }
    }
    let d = patron(datos);
    for archivo in ["config.toml", "servicio.candado"] {
        niega.push(format!("Edit({d}/{archivo})"));
    }
    // Paso 4.5i: lo que Claude Desktop y la terminal leen de su carpeta (permisos, conectores e instrucciones) lo
    // escribe solo el Tablero: Claude no puede aflojarse los permisos para la próxima vez.
    let suya = patron(&datos.join("claude"));
    for archivo in [".claude/**", ".mcp.json", "CLAUDE.md", "CLAUDE.local.md"] {
        niega.push(format!("Edit({suya}/{archivo})"));
    }
    let mut privados: Vec<String> = [
        "claves/**",
        "*.db*",
        "respaldos/**",
        "correo/**",
        "adjuntos/**",
        "whatsapp/**",
        // Paso 4.5i: lo que el Tablero deja para otras conversaciones o saca de todo lo de trabajo: las instrucciones
        // de la terminal (con lo pendiente de todo), los exportes y las listas (hojas de vida, cotizaciones).
        "claude-terminal/**",
        "exportes/**",
        "listas/**",
        // Lo temporal del Tablero (la copia del celular abierta, lo de SQLite): pedido del 2026-12-16.
        "temporal/**",
        // Versión 3.1: la copia completa a medio armar (la base, las sesiones de WhatsApp y las claves de la copia).
        "copia-temporal/**",
        // Versión 3.3: las fotos de perfil de los chats (ya quedan dentro de whatsapp/**; aparte por si eso cambia).
        "whatsapp/fotos/**",
    ]
    .iter()
    .map(|x| format!("{d}/{x}"))
    .collect();
    let externa = config.respaldo.copia_externa.trim();
    if !externa.is_empty() {
        // Versión 3.2: la carpeta de ahora y la de antes del nombre BuildDesk (si todavía no se le cambió).
        for c in [
            nucleo::respaldo::CARPETA_EXTERNA,
            nucleo::respaldo::CARPETA_EXTERNA_VIEJA,
        ] {
            privados.push(format!("{}/**", patron(&Path::new(externa).join(c))));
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
        privados.push(format!("{}/**", patron(&c)));
    }
    if let Some(casa) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        privados.push(format!("{}/**", patron(&Path::new(&casa).join(".claude"))));
    }
    for x in privados {
        niega.push(format!("Read({x})"));
        niega.push(format!("Edit({x})"));
    }
    json!({
        "autoMemoryEnabled": false,
        "permissions": {
            "allow": ["Read", "Glob", "Grep", "WebSearch", "WebFetch", "Write", "Edit", format!("mcp__{}__*", crate::claude::CONECTOR)],
            "deny": niega,
            "blockWritesOutsideWorkingDirectories": true,
        },
    })
}

/// Paso 4.5i: la carpeta de trabajo de una conversación fija (`principal`, `etiqueta-<id>`). Cada una tiene la
/// suya, para que no vea lo que escribió otra y `/resume` (que lista las sesiones de la carpeta) no muestre las de
/// las demás.
pub fn carpeta_fija(datos: &Path, clave: &str) -> PathBuf {
    datos.join("claude-fijas").join(clave)
}

/// Una conversación fija: su clave, si es de una etiqueta y las claves de todas (la principal y las etiquetas).
pub struct Fija<'a> {
    pub clave: &'a str,
    pub etiqueta: bool,
    pub todas: &'a [String],
}

/// Los permisos de una conversación fija: los de [`permisos`], sin que Claude pueda cambiar los ajustes de su
/// carpeta y, si es de una etiqueta, sin leer la carpeta del panel de antes (`datos\claude`), la del principal ni
/// las de otras etiquetas: el Claude de una etiqueta solo ve lo suyo, también en archivos.
pub fn permisos_fija(programa: &Path, datos: &Path, config: &Config, fija: &Fija) -> Value {
    let mut v = permisos(programa, datos, config);
    let mut extra = Vec::new();
    let suya = patron(&carpeta_fija(datos, fija.clave));
    for archivo in [".claude/**", ".mcp.json", "CLAUDE.md", "CLAUDE.local.md"] {
        extra.push(format!("Edit({suya}/{archivo})"));
    }
    if fija.etiqueta {
        let mut ajenas = vec![patron(&datos.join("claude"))];
        ajenas.extend(
            fija.todas
                .iter()
                .filter(|c| c.as_str() != fija.clave)
                .map(|c| patron(&carpeta_fija(datos, c))),
        );
        for a in ajenas {
            extra.push(format!("Read({a}/**)"));
            extra.push(format!("Edit({a}/**)"));
        }
    }
    if let Some(niega) = v["permissions"]["deny"].as_array_mut() {
        niega.extend(extra.into_iter().map(Value::from));
    }
    v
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

/// La carpeta del código fuente, si el programa está dentro de ella (`<código>\programa`, con `Cargo.toml`).
fn carpeta_del_codigo(programa: &Path) -> Option<PathBuf> {
    programa
        .parent()
        .filter(|c| c.join("Cargo.toml").is_file())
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

    #[test]
    fn claude_no_puede_cambiar_el_codigo_ni_la_config_ni_las_claves_ni_la_base() {
        // Como en este PC: el código, y dentro programa\datos.
        let tmp = ::pruebas::carpeta();
        let codigo = tmp.path();
        for d in ["apps", "crates", "docs", ".git", "programa/datos/claude"] {
            std::fs::create_dir_all(codigo.join(d)).unwrap();
        }
        for f in ["Cargo.toml", "CLAUDE.md", "programa/builddesk-consola.exe"] {
            std::fs::write(codigo.join(f), "").unwrap();
        }
        let datos = codigo.join("programa").join("datos");
        let mut config = Config::de_fabrica();
        config.respaldo.copia_externa = r"E:\USB".into();
        config.whatsapp.carpeta_conector = r"C:\conector\store".into();
        let v = permisos(&codigo.join("programa"), &datos, &config);
        assert_eq!(
            v["permissions"]["blockWritesOutsideWorkingDirectories"],
            true
        );
        assert_eq!(v["autoMemoryEnabled"], false);
        let niega: Vec<&str> = v["permissions"]["deny"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap())
            .collect();
        let c = patron(codigo);
        let d = patron(&datos);
        for regla in [
            "Bash".to_string(),
            "PowerShell".to_string(),
            format!("Edit({c}/apps/**)"),
            format!("Edit({c}/crates/**)"),
            format!("Edit({c}/docs/**)"),
            format!("Edit({c}/*.*)"),
            format!("Edit({c}/.*)"),
            format!("Edit({c}/programa/*.*)"),
            format!("Edit({d}/config.toml)"),
            format!("Read({d}/claves/**)"),
            format!("Edit({d}/claves/**)"),
            format!("Read({d}/*.db*)"),
            format!("Read({d}/whatsapp/**)"),
            format!("Read({d}/respaldos/**)"),
            // Paso 4.5i: lo pendiente de todo (terminal), los exportes y las listas.
            format!("Read({d}/claude-terminal/**)"),
            format!("Read({d}/exportes/**)"),
            format!("Read({d}/listas/**)"),
            format!("Read({d}/temporal/**)"),
            format!("Read({d}/copia-temporal/**)"),
            format!("Read({d}/whatsapp/fotos/**)"),
            format!("Edit({d}/whatsapp/fotos/**)"),
            "Read(//e/USB/BuildDesk/**)".to_string(),
            "Read(//e/USB/Tablero/**)".to_string(),
            "Read(//c/conector/store/**)".to_string(),
        ] {
            assert!(
                niega.contains(&regla.as_str()),
                "falta {regla} en {niega:#?}"
            );
        }
        assert!(
            niega
                .iter()
                .any(|r| r.starts_with("Read(") && r.ends_with("/.claude/**)"))
        );
        // Su carpeta y el resto de datos quedan libres: ninguna regla toca programa\ ni datos\ enteros.
        for libre in [
            format!("Edit({c}/programa/**)"),
            format!("Edit({c}/programa/datos/**)"),
            format!("Edit({d}/claude/**)"),
        ] {
            assert!(!niega.contains(&libre.as_str()), "{libre}");
        }
        assert_eq!(
            v["permissions"]["allow"],
            json!([
                "Read",
                "Glob",
                "Grep",
                "WebSearch",
                "WebFetch",
                "Write",
                "Edit",
                "mcp__builddesk__*"
            ])
        );
        // Instalado en otra parte (sin Cargo.toml arriba): sin reglas del código.
        let otro = ::pruebas::carpeta();
        std::fs::create_dir_all(otro.path().join("p/datos")).unwrap();
        let v = permisos(
            &otro.path().join("p"),
            &otro.path().join("p").join("datos"),
            &Config::de_fabrica(),
        );
        assert!(!v.to_string().contains("apps/**"));
        // Paso 4.5h: ya traído lo del conector viejo, su carpeta sale de la config pero sigue prohibida (su marca).
        let datos = otro.path().join("p").join("datos");
        std::fs::create_dir_all(datos.join("whatsapp")).unwrap();
        std::fs::write(
            datos.join("whatsapp").join("conector-viejo.toml"),
            "carpeta = 'C:\\conector\\store'\nfecha = 'x'\nmensajes = 0\narchivos = 0\nchats_saltados = 0\n",
        )
        .unwrap();
        let v = permisos(&otro.path().join("p"), &datos, &Config::de_fabrica());
        assert!(v.to_string().contains("Read(//c/conector/store/**)"), "{v}");
    }

    /// Paso 4.5i: Claude Desktop y la terminal a mano leen el `.claude\settings.json` de la carpeta de cada conversación: lleva las mismas
    /// prohibiciones del panel (salen de la misma función), sin el conector y sin memoria; Claude no puede cambiarlo.
    #[test]
    fn la_carpeta_de_claude_lleva_las_mismas_prohibiciones_que_el_panel() {
        let tmp = ::pruebas::carpeta();
        let codigo = tmp.path();
        for d in ["apps", "programa/datos/claude"] {
            std::fs::create_dir_all(codigo.join(d)).unwrap();
        }
        std::fs::write(codigo.join("Cargo.toml"), "").unwrap();
        let programa = codigo.join("programa");
        let datos = programa.join("datos");
        let fuera = ::pruebas::carpeta();
        let mut config = Config::de_fabrica();
        config.claude.escribir = vec![
            fuera.path().display().to_string(),
            datos.display().to_string(),
        ];
        let panel = permisos(&programa, &datos, &config);
        let todas = [
            "principal".to_string(),
            "etiqueta-cot".into(),
            "etiqueta-obra".into(),
        ];
        let cot = Fija {
            clave: "etiqueta-cot",
            etiqueta: true,
            todas: &todas,
        };
        let carpeta = ajustes_de_carpeta(&programa, &datos, &config, &cot);
        let lista = |v: &Value, k: &str| -> Vec<String> {
            v["permissions"][k]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_string())
                .collect()
        };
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
        let suya = patron(&carpeta_fija(&datos, "etiqueta-cot"));
        for regla in [
            format!("Edit({suya}/.claude/**)"),
            format!("Edit({suya}/.mcp.json)"),
            format!("Edit({suya}/CLAUDE.md)"),
        ] {
            assert!(niega.contains(&regla), "falta {regla}");
        }
        assert!(
            !niega.iter().any(|r| r.ends_with(&format!("{suya}/**)"))),
            "su carpeta queda libre"
        );
        // El Claude de una etiqueta no lee la carpeta del panel de antes, la del principal ni la de otra etiqueta.
        for ajena in [
            patron(&datos.join("claude")),
            patron(&carpeta_fija(&datos, "principal")),
            patron(&carpeta_fija(&datos, "etiqueta-obra")),
        ] {
            assert!(
                niega.contains(&format!("Read({ajena}/**)")),
                "falta {ajena}"
            );
        }
        // El principal sí (ve todo lo de trabajo), pero tampoco cambia los ajustes de su carpeta.
        let principal = permisos_fija(
            &programa,
            &datos,
            &config,
            &Fija {
                clave: "principal",
                etiqueta: false,
                todas: &todas,
            },
        );
        let niega_p = lista(&principal, "deny");
        assert!(!niega_p.iter().any(|r| r.contains("claude-fijas/etiqueta")));
        assert!(niega_p.contains(&format!(
            "Edit({}/.claude/**)",
            patron(&carpeta_fija(&datos, "principal"))
        )));
        assert_eq!(
            carpeta["permissions"]["blockWritesOutsideWorkingDirectories"],
            true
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
