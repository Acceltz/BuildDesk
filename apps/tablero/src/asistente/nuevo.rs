//! 0.4.4 (agente «claude»): lo que necesita un usuario nuevo para hablar con Claude en BuildDesk.
//!
//! - [`estado`]: ¿está Claude Code en el PC y con la sesión iniciada? (`claude auth status`, sin ventana y sin gastar,
//!   como «Reconectar Claude» en `cuenta.rs`). El Claude de BuildDesk ya tiene el conector (`--mcp-config`): no hay
//!   que instalar nada más.
//! - [`conectar_desktop`]: SOLO cuando el usuario toca «Conectar BuildDesk a Claude Desktop», agrega la entrada
//!   `builddesk` a la configuración de Claude Desktop sin tocar las demás, con una copia del archivo antes. Ese
//!   conector es el de solo leer y proponer (sin `TABLERO_ORQUESTADOR`): lo que BuildDesk hace solo, y enviar, es del
//!   Claude de BuildDesk, que ve lo que el usuario escribió.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use nucleo::config::Config;
use serde::Serialize;
use serde_json::{Map, Value, json};

/// Cómo está Claude para este usuario.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Listo {
    /// Claude Code está en el PC.
    pub instalado: bool,
    /// Tiene la sesión iniciada (`claude auth status`).
    pub sesion: bool,
    /// Se encontró Claude Desktop en este PC (para mostrar «Conectar BuildDesk a Claude Desktop»).
    pub desktop: bool,
    /// Ya tiene la entrada `builddesk`.
    pub desktop_conectado: bool,
}

/// ¿Claude está listo? No llama a Claude ni gasta.
pub async fn estado(config: &Config) -> Listo {
    estado_con(config, archivo_desktop().as_deref()).await
}

/// Como [`estado`], con el archivo de Claude Desktop que se diga (las pruebas: uno de mentira, o ninguno).
pub async fn estado_con(config: &Config, desktop: Option<&Path>) -> Listo {
    let (instalado, sesion) = match super::programa::buscar(&config.claude.programa) {
        Ok(p) => (true, super::cuenta::con_sesion(&p).await.unwrap_or(false)),
        Err(_) => (false, false),
    };
    Listo {
        instalado,
        sesion,
        desktop: desktop.is_some(),
        desktop_conectado: desktop.is_some_and(conectado_en),
    }
}

/// El archivo de configuración de Claude Desktop de esta cuenta de Windows (`%APPDATA%\Claude`, o el de la versión
/// de la Tienda), si Claude Desktop está instalado. `None`: no está.
pub fn archivo_desktop() -> Option<PathBuf> {
    let mut lugares = Vec::new();
    if let Some(a) = std::env::var_os("APPDATA") {
        lugares.push(PathBuf::from(a).join("Claude"));
    }
    if let Some(l) = std::env::var_os("LOCALAPPDATA")
        && let Ok(paquetes) = std::fs::read_dir(PathBuf::from(l).join("Packages"))
    {
        for p in paquetes.flatten() {
            if p.file_name().to_string_lossy().starts_with("Claude_") {
                lugares.push(p.path().join("LocalCache").join("Roaming").join("Claude"));
            }
        }
    }
    lugares
        .into_iter()
        .find(|d| d.is_dir())
        .map(|d| d.join("claude_desktop_config.json"))
}

fn conectado_en(archivo: &Path) -> bool {
    std::fs::read_to_string(archivo)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(sin_bom(&t)).ok())
        .is_some_and(|v| v["mcpServers"][crate::claude::CONECTOR].is_object())
}

/// 0.4.4 revisión: el Bloc de notas de Windows guarda a veces con la marca BOM (U+FEFF) al principio, y serde_json no
/// la acepta: se quita antes de leer (al mirar el estado y al conectar). Lo demás que no sea JSON se sigue negando.
fn sin_bom(t: &str) -> &str {
    t.strip_prefix('\u{FEFF}').unwrap_or(t)
}

/// Lo que quedó al conectar.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Conectado {
    /// La copia del archivo de antes (`None`: no había archivo).
    pub respaldo: Option<PathBuf>,
}

/// Agrega (o pone al día) la entrada `builddesk` en `archivo` (la configuración de Claude Desktop), con el conector
/// `programa` (`builddesk-consola.exe`). Antes copia el archivo al lado (`.builddesk-<fecha>.json`). Las demás
/// entradas y ajustes quedan como estaban; un archivo que no es JSON no se toca.
pub fn conectar_desktop(archivo: &Path, programa: &Path) -> Result<Conectado> {
    let antes = match std::fs::read_to_string(archivo) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e).context("no se pudo leer la configuración de Claude Desktop"),
    };
    let mut v: Value = match antes.as_deref().map(|t| sin_bom(t).trim()) {
        None | Some("") => json!({}),
        Some(t) => serde_json::from_str(t).context(
            "la configuración de Claude Desktop no se entiende (no es JSON): no se tocó",
        )?,
    };
    let Some(raiz) = v.as_object_mut() else {
        bail!("la configuración de Claude Desktop no se entiende: no se tocó");
    };
    let servidores = raiz
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(servidores) = servidores.as_object_mut() else {
        bail!("la configuración de Claude Desktop no se entiende (mcpServers): no se tocó");
    };
    servidores.insert(
        crate::claude::CONECTOR.into(),
        json!({"command": programa.to_string_lossy(), "args": ["mcp"]}),
    );
    let respaldo = match &antes {
        Some(t) => {
            let r = archivo.with_extension(format!(
                "builddesk-{}.json",
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            ));
            std::fs::write(&r, t).context("no se pudo copiar la configuración de antes")?;
            Some(r)
        }
        None => None,
    };
    if let Some(d) = archivo.parent() {
        std::fs::create_dir_all(d)?;
    }
    // Se escribe completo en uno aparte y se cambia de nombre: si algo falla, el de antes queda entero.
    let nuevo = archivo.with_extension("json.builddesk-nuevo");
    std::fs::write(&nuevo, serde_json::to_string_pretty(&v)?)?;
    std::fs::rename(&nuevo, archivo)
        .context("no se pudo guardar la configuración de Claude Desktop")?;
    Ok(Conectado { respaldo })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Con una carpeta de mentira: nunca la configuración de verdad.
    #[test]
    fn conectar_claude_desktop_agrega_builddesk_sin_tocar_lo_demas_y_con_copia() {
        let tmp = ::pruebas::carpeta();
        let archivo = tmp.path().join("Claude").join("claude_desktop_config.json");
        let programa = tmp.path().join("programa").join("builddesk-consola.exe");
        // Sin archivo: lo crea.
        let r = conectar_desktop(&archivo, &programa).unwrap();
        assert_eq!(r.respaldo, None);
        assert!(conectado_en(&archivo));
        // Con otras cosas: quedan igual, y queda la copia de antes.
        let antes =
            r#"{"mcpServers": {"otro": {"command": "otro.exe"}}, "globalShortcut": "Ctrl+Space"}"#;
        std::fs::write(&archivo, antes).unwrap();
        let r = conectar_desktop(&archivo, &programa).unwrap();
        let copia = r.respaldo.unwrap();
        assert_eq!(std::fs::read_to_string(&copia).unwrap(), antes);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&archivo).unwrap()).unwrap();
        assert_eq!(v["mcpServers"]["otro"]["command"], "otro.exe");
        assert_eq!(v["globalShortcut"], "Ctrl+Space");
        assert_eq!(v["mcpServers"]["builddesk"]["args"], json!(["mcp"]));
        assert_eq!(
            v["mcpServers"]["builddesk"]["command"],
            programa.to_string_lossy().as_ref()
        );
        assert!(
            v["mcpServers"]["builddesk"].get("env").is_none(),
            "sin poder total"
        );
        // Un archivo que no es JSON no se toca.
        std::fs::write(&archivo, "no es json").unwrap();
        assert!(conectar_desktop(&archivo, &programa).is_err());
        assert_eq!(std::fs::read_to_string(&archivo).unwrap(), "no es json");
    }

    /// 0.4.4 revisión: un archivo guardado con BOM (el Bloc de notas) se entiende al mirar y al conectar; lo demás
    /// queda igual, y uno con BOM que no es JSON sigue sin tocarse.
    #[test]
    fn la_configuracion_con_bom_se_entiende() {
        let tmp = ::pruebas::carpeta();
        let archivo = tmp.path().join("claude_desktop_config.json");
        let programa = tmp.path().join("builddesk-consola.exe");
        std::fs::write(
            &archivo,
            "\u{FEFF}{\"mcpServers\": {\"builddesk\": {\"command\": \"x.exe\"}, \"otro\": {}}}",
        )
        .unwrap();
        assert!(conectado_en(&archivo));
        conectar_desktop(&archivo, &programa).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&archivo).unwrap()).unwrap();
        assert!(v["mcpServers"]["otro"].is_object());
        assert_eq!(v["mcpServers"]["builddesk"]["args"], json!(["mcp"]));
        std::fs::write(&archivo, "\u{FEFF}no es json").unwrap();
        assert!(conectar_desktop(&archivo, &programa).is_err());
        assert_eq!(
            std::fs::read_to_string(&archivo).unwrap(),
            "\u{FEFF}no es json"
        );
    }
}
