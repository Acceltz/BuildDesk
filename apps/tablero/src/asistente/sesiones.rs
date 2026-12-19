//! Paso 4.5j: lo que se habla con Claude fuera del panel (en la terminal de «Abrir en terminal» o en Claude Desktop)
//! queda en la sesión de Claude Code, un archivo `.jsonl` en el perfil del usuario (`~\.claude\projects\<carpeta>\
//! <sesión>.jsonl`). De ahí se saca solo lo necesario para verlo en el panel: el texto del usuario y el de Claude.
//! El formato es de Claude Code y puede cambiar: una línea que no se entiende se salta, nunca rompe nada.

use std::io::BufRead;
use std::path::{Path, PathBuf};

use chrono::{DateTime, SecondsFormat, Timelike, Utc};
use serde_json::Value;

/// Algo dicho en la sesión: `usuario` o `claude`, con su fecha (UTC, como las de la base).
#[derive(Debug, Clone, PartialEq)]
pub struct Dicho {
    pub rol: &'static str,
    pub texto: String,
    pub fecha: String,
}

/// Versión 3.6 (hallazgo 10): el bloque que BuildDesk pone antes de cada pregunta del panel con lo que cambia en cada
/// turno (el chat abierto, su nota, lo pendiente). Va en el mensaje y no en `--append-system-prompt`, porque al seguir
/// una sesión con `--resume` Claude Code se queda con las instrucciones de la primera vez.
pub const BLOQUE: &str = "contexto_de_buildDesk";

/// La pregunta sin el bloque de BuildDesk (lo que se trae de la sesión y se muestra en el panel).
pub fn sin_bloque(texto: &str) -> &str {
    let t = texto.trim_start();
    let abre = format!("<{BLOQUE}>");
    let cierra = format!("</{BLOQUE}>");
    if !t.starts_with(&abre) {
        return texto;
    }
    match t.find(&cierra) {
        Some(i) => t[i + cierra.len()..].trim_start(),
        None => texto,
    }
}

/// Una sesión es un UUID: nada de rutas.
pub fn sesion_valida(sesion: &str) -> bool {
    !sesion.is_empty()
        && sesion.len() <= 64
        && sesion.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// El archivo de una sesión, en cualquier carpeta de `projects` (el nombre de esa carpeta es cosa de Claude Code).
pub fn archivo(dir_claude: &Path, sesion: &str) -> Option<PathBuf> {
    if !sesion_valida(sesion) {
        return None;
    }
    std::fs::read_dir(dir_claude.join("projects"))
        .ok()?
        .flatten()
        .map(|p| p.path().join(format!("{sesion}.jsonl")))
        .find(|r| r.is_file())
}

/// Versión 3.7 (n.º 474): las sesiones que están en el PC, leídas una sola vez (la lista de la sección Claude se arma
/// cada 4 s y antes revisaba el disco una vez por conversación).
pub fn en_el_pc(dir_claude: &Path) -> std::collections::HashSet<String> {
    let Ok(carpetas) = std::fs::read_dir(dir_claude.join("projects")) else {
        return Default::default();
    };
    carpetas
        .flatten()
        .filter_map(|c| std::fs::read_dir(c.path()).ok())
        .flat_map(|d| d.flatten())
        .filter_map(|a| {
            let n = a.file_name().to_string_lossy().to_string();
            n.strip_suffix(".jsonl").map(String::from)
        })
        .collect()
}

/// Al milisegundo, como se guarda en la base (si no, lo ya traído volvería a entrar).
fn fecha(v: &Value) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(v.as_str()?)
        .ok()
        .map(|f| f.with_timezone(&Utc))
        .and_then(|f| f.with_nanosecond(f.nanosecond() / 1_000_000 * 1_000_000))
}

/// El texto de un mensaje: una cadena, o las partes de texto de una lista. `None` si es el resultado de una
/// herramienta (no lo escribió nadie).
fn texto(contenido: &Value) -> Option<String> {
    match contenido {
        Value::String(t) => Some(t.clone()),
        Value::Array(partes) => {
            if partes.iter().any(|p| p["type"] == "tool_result") {
                return None;
            }
            let textos: Vec<&str> = partes
                .iter()
                .filter(|p| p["type"] == "text")
                .filter_map(|p| p["text"].as_str())
                .collect();
            Some(textos.join("\n\n"))
        }
        _ => None,
    }
}

/// Lo dicho en la sesión después de `desde` (fecha ISO), en orden. Lo de Claude seguido (entre herramientas) va
/// junto. Se saltan los mensajes internos de Claude Code (órdenes con `/`, recordatorios, subagentes).
pub fn leer(ruta: &Path, desde: &str) -> Vec<Dicho> {
    let Ok(f) = std::fs::File::open(ruta) else {
        return Vec::new();
    };
    let desde = fecha(&Value::from(desde));
    let mut dicho: Vec<Dicho> = Vec::new();
    for linea in std::io::BufReader::new(f).lines() {
        let Ok(linea) = linea else { break };
        let Ok(v) = serde_json::from_str::<Value>(&linea) else {
            continue;
        };
        let rol = match v["type"].as_str() {
            Some("user") => "usuario",
            Some("assistant") => "claude",
            _ => continue,
        };
        // 0.4.4 historial: el resumen que escribe Claude Code al resumir la conversación no lo dijo el usuario.
        if v["isSidechain"] == true || v["isMeta"] == true || v["isCompactSummary"] == true {
            continue;
        }
        let Some(cuando) = fecha(&v["timestamp"]) else {
            continue;
        };
        if desde.is_some_and(|d| cuando <= d) {
            continue;
        }
        let Some(t) = texto(&v["message"]["content"]) else {
            continue;
        };
        let t = if rol == "usuario" { sin_bloque(&t) } else { &t };
        let t = t.trim();
        let interno = [
            "<command-",
            "<local-command-",
            "<system-reminder>",
            "Caveat:",
        ];
        if t.is_empty() || (rol == "usuario" && interno.iter().any(|x| t.starts_with(x))) {
            continue;
        }
        let cuando = cuando.to_rfc3339_opts(SecondsFormat::Millis, true);
        match dicho.last_mut() {
            Some(antes) if antes.rol == "claude" && rol == "claude" => {
                antes.texto.push_str("\n\n");
                antes.texto.push_str(t);
            }
            _ => dicho.push(Dicho {
                rol,
                texto: t.to_string(),
                fecha: cuando,
            }),
        }
    }
    dicho
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn de_la_sesion_sale_solo_lo_que_dijeron_el_usuario_y_claude() {
        let tmp = ::pruebas::carpeta();
        let dir = tmp.path().join("projects").join("C--x-datos-claude");
        std::fs::create_dir_all(&dir).unwrap();
        let s = "0b1f6a3e-0000-4000-8000-000000000001";
        let lineas = [
            r#"{"type":"custom-title","customTitle":"Tablero · principal","sessionId":"x"}"#,
            r#"{"type":"user","message":{"role":"user","content":"Lo del panel"},"timestamp":"2026-12-16T10:00:00.000Z"}"#,
            r#"{"type":"user","message":{"role":"user","content":"<contexto_de_buildDesk>\nEl chat abierto es X.\n</contexto_de_buildDesk>\n\n¿Qué falta en la obra?"},"timestamp":"2026-12-16T12:00:00.000Z"}"#,
            r#"{"type":"api-request-blob","message":{"role":"user","content":"<system-reminder>datos</system-reminder>"}}"#,
            r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Voy a mirar."},{"type":"tool_use","name":"Read","input":{}}]},"timestamp":"2026-12-16T12:00:01.000Z"}"#,
            r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"secreto"}]},"timestamp":"2026-12-16T12:00:02.000Z"}"#,
            r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Falta el acta."}]},"timestamp":"2026-12-16T12:00:03.000Z"}"#,
            r#"{"type":"user","isMeta":true,"message":{"role":"user","content":"Caveat: interno"},"timestamp":"2026-12-16T12:00:04.000Z"}"#,
            r#"{"type":"user","message":{"role":"user","content":"<command-name>/rename</command-name>"},"timestamp":"2026-12-16T12:00:05.000Z"}"#,
            r#"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"subagente"}]},"timestamp":"2026-12-16T12:00:06.000Z"}"#,
            "esto no es json",
            r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"Gracias"}]},"timestamp":"2026-12-16T12:01:00Z"}"#,
            r#"{"type":"assistant","message":"formato nuevo que no se entiende","timestamp":"2026-12-16T12:02:00Z"}"#,
        ];
        std::fs::write(dir.join(format!("{s}.jsonl")), lineas.join("\n")).unwrap();
        let ruta = archivo(tmp.path(), s).expect("la encuentra en cualquier carpeta de projects");
        let d = leer(&ruta, "2026-12-16T11:00:00.000Z");
        let vista: Vec<(&str, &str)> = d.iter().map(|x| (x.rol, x.texto.as_str())).collect();
        assert_eq!(
            vista,
            [
                ("usuario", "¿Qué falta en la obra?"),
                ("claude", "Voy a mirar.\n\nFalta el acta."),
                ("usuario", "Gracias"),
            ]
        );
        assert_eq!(d[0].fecha, "2026-12-16T12:00:00.000Z");
        assert_eq!(d[2].fecha, "2026-12-16T12:01:00.000Z");
        // Nada nuevo después del último; una sesión que no está o un nombre raro no rompen.
        assert!(leer(&ruta, "2026-12-16T12:05:00.000Z").is_empty());
        assert!(archivo(tmp.path(), "0b1f6a3e-0000-4000-8000-000000000002").is_none());
        assert!(archivo(tmp.path(), "../../x").is_none());
        assert!(archivo(&tmp.path().join("no-hay"), s).is_none());
    }

    /// Hallazgo 10: el bloque de BuildDesk no se muestra; un texto sin bloque (o con uno sin cerrar) queda igual.
    #[test]
    fn el_bloque_de_buildesk_no_se_muestra() {
        assert_eq!(
            sin_bloque("<contexto_de_buildDesk>\nchat\n</contexto_de_buildDesk>\n\nHola"),
            "Hola"
        );
        assert_eq!(sin_bloque("Hola"), "Hola");
        assert_eq!(
            sin_bloque("<contexto_de_buildDesk> sin cerrar"),
            "<contexto_de_buildDesk> sin cerrar"
        );
    }
}
