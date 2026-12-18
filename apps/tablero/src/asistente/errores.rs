//! Versión 0.3.9: los errores de Claude en palabras simples. Cuando una llamada a Claude Code falla, la pantalla
//! mostraba textos como «expected value at line 1 column 1». Aquí se traducen los comunes a qué pasó y qué hacer;
//! el detalle técnico va solo al registro (recortado: puede traer un pedazo de lo que contestó Claude).
//!
//! Se usa donde termina cada llamada a Claude: `programa::correr_con_parar` (no se pudo abrir, no contestó bien,
//! «Claude no pudo», se demoró) y `salida_json` (contestó algo que no tiene la forma pedida). Un error que no es de
//! esos (los textos propios de BuildDesk, como «se detuvo») pasa tal cual.

/// Qué le pasó a Claude.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    NoInstalado,
    SinSesion,
    SinCupo,
    SinInternet,
    NoEntendida,
    Tardo,
    /// N.º 596: la conversación ya no le cabe a Claude («prompt is too long»).
    MuyLarga,
    /// Claude dijo que no pudo, sin decir algo que se reconozca.
    NoPudo,
    /// No es un error de Claude (un texto de BuildDesk): se muestra tal cual.
    Otro,
}

impl Tipo {
    /// Lo que ve el usuario.
    pub fn texto(self) -> Option<&'static str> {
        Some(match self {
            Tipo::NoInstalado => {
                "BuildDesk no encuentra Claude Code en este PC. Instálelo desde claude.ai/code o escójalo en \
                 Sistema › Claude («Buscar Claude Code…»)."
            }
            Tipo::SinSesion => {
                "Claude Code no tiene la sesión iniciada. Ábralo una vez en este PC (por ejemplo con «Abrir en \
                 terminal») e inicie sesión con su cuenta; después intente otra vez."
            }
            Tipo::SinCupo => {
                "Se acabó su cupo de Claude por ahora. Espere a que se renueve (Claude dice a qué hora) e intente \
                 otra vez."
            }
            Tipo::SinInternet => {
                "No hay internet o no se pudo llegar a Claude. Revise la conexión e intente otra vez."
            }
            Tipo::NoEntendida => {
                "Claude respondió algo que BuildDesk no entendió; intente otra vez."
            }
            Tipo::Tardo => {
                "Claude se demoró demasiado y se canceló; intente otra vez. Si se repite, pida algo más corto."
            }
            Tipo::MuyLarga => {
                "La conversación ya es muy larga para Claude. Use «Archivar y empezar otra»."
            }
            Tipo::NoPudo => "Claude no pudo contestar esta vez; intente otra vez en un rato.",
            Tipo::Otro => return None,
        })
    }
}

/// Qué pasó, según el detalle técnico (el error con todas sus causas).
pub fn tipo(detalle: &str) -> Tipo {
    let t = detalle.to_lowercase();
    let hay = |palabras: &[&str]| palabras.iter().any(|p| t.contains(p));
    if hay(&[
        "no encontré claude code",
        "no se pudo abrir claude code",
        "program not found",
        "cannot find the file",
        "no puede encontrar el archivo",
        "is not recognized as",
        "no se reconoce como",
    ]) {
        Tipo::NoInstalado
    } else if hay(&[
        "not logged in",
        "/login",
        "please log in",
        "invalid api key",
        "authentication_error",
        "authentication failed",
        "oauth token",
        "unauthorized",
    ]) || numero(&t, "401")
    {
        Tipo::SinSesion
    } else if hay(&[
        "usage limit",
        "limit reached",
        "hit your limit",
        "rate limit",
        "rate_limit",
        "quota",
        "credit balance",
        "out of extra usage",
    ]) || numero(&t, "429")
    {
        Tipo::SinCupo
    } else if hay(&[
        "getaddrinfo",
        "enotfound",
        "econnrefused",
        "econnreset",
        "etimedout",
        "enetunreach",
        "network error",
        "connection error",
        "unable to connect",
        "fetch failed",
        "socket hang up",
        "could not resolve",
    ]) {
        Tipo::SinInternet
    } else if hay(&[
        "prompt is too long",
        "prompt too long",
        "input is too long",
        "context window",
        "context length",
        "context_length_exceeded",
        "maximum context",
        "conversation is too long",
        "conversation too long",
        "too many tokens",
    ]) {
        Tipo::MuyLarga
    } else if hay(&["tardó demasiado", "timed out", "timeout"]) {
        Tipo::Tardo
    } else if hay(&[
        "expected value",
        "eof while parsing",
        "invalid type",
        "missing field",
        "unknown variant",
        "trailing characters",
        "key must be a string",
        "forma pedida",
        "no contestó bien",
    ]) {
        Tipo::NoEntendida
    } else if t.contains("claude no pudo") {
        Tipo::NoPudo
    } else {
        Tipo::Otro
    }
}

/// `n` (un código como 401) suelto en el texto, no dentro de otro número.
fn numero(t: &str, n: &str) -> bool {
    t.match_indices(n).any(|(i, _)| {
        let antes = t[..i].chars().next_back();
        let despues = t[i + n.len()..].chars().next();
        !antes.is_some_and(|c| c.is_ascii_digit()) && !despues.is_some_and(|c| c.is_ascii_digit())
    })
}

/// El texto para la pantalla de un error de Claude.
pub fn en_palabras(e: &anyhow::Error) -> String {
    let detalle = format!("{e:#}");
    tipo(&detalle)
        .texto()
        .map(str::to_string)
        .unwrap_or(detalle)
}

/// Cambia un error de una llamada a Claude por su texto simple y anota el detalle (recortado) en el registro. Uno
/// que no es de Claude (`Tipo::Otro`) sigue igual.
pub fn simple(e: anyhow::Error) -> anyhow::Error {
    let detalle = format!("{e:#}");
    let t = tipo(&detalle);
    if t == Tipo::SinCupo {
        super::uso::avisar_sin_cupo(); // versión 0.4.3: el pie del menú se pone rojo
    }
    match t.texto() {
        Some(texto) => {
            let corto: String = detalle.chars().take(300).collect();
            tracing::warn!("Claude falló ({t:?}): {corto}");
            anyhow::anyhow!(texto)
        }
        None => e,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_errores_comunes_salen_en_palabras_simples() {
        for (detalle, esperado) in [
            (
                "No encontré Claude Code en este PC. Instálelo desde claude.ai/code…",
                Tipo::NoInstalado,
            ),
            (
                "no se pudo abrir Claude Code: program not found",
                Tipo::NoInstalado,
            ),
            (
                "Claude Code no contestó bien: Invalid API key · Please run /login",
                Tipo::SinSesion,
            ),
            (
                "Claude no pudo: Not logged in · Please run /login",
                Tipo::SinSesion,
            ),
            (
                "Claude no pudo: API Error: 401 {\"type\":\"error\"}",
                Tipo::SinSesion,
            ),
            (
                "Claude no pudo: Claude AI usage limit reached|1766000000",
                Tipo::SinCupo,
            ),
            (
                "Claude no pudo: API Error: 429 rate_limit_error",
                Tipo::SinCupo,
            ),
            (
                "Claude no pudo: API Error: Connection error. (getaddrinfo ENOTFOUND api.anthropic.com)",
                Tipo::SinInternet,
            ),
            (
                "Claude tardó demasiado en contestar; pruebe otra vez: deadline has elapsed",
                Tipo::Tardo,
            ),
            (
                "Claude Code no contestó bien: sin detalle: expected value at line 1 column 1",
                Tipo::NoEntendida,
            ),
            (
                "Claude no contestó con la forma pedida: expected value at line 1 column 1",
                Tipo::NoEntendida,
            ),
            (
                "missing field `resumen` at line 1 column 2",
                Tipo::NoEntendida,
            ),
            ("Claude no pudo: Prompt is too long", Tipo::MuyLarga),
            (
                "Claude no pudo: API Error: 400 input length and `max_tokens` exceed context limit; the context window is 200000",
                Tipo::MuyLarga,
            ),
            (
                "Claude Code no contestó bien: This conversation is too long to continue",
                Tipo::MuyLarga,
            ),
            ("Claude no pudo: algo raro", Tipo::NoPudo),
            ("se detuvo", Tipo::Otro),
            ("El resumen del día ya está haciendo", Tipo::Otro),
        ] {
            assert_eq!(tipo(detalle), esperado, "{detalle}");
        }
    }

    #[test]
    fn un_codigo_dentro_de_otro_numero_no_cuenta() {
        assert_eq!(tipo("Claude no pudo: sesión 14012345"), Tipo::NoPudo);
        assert_eq!(tipo("Claude no pudo: 3429 cosas"), Tipo::NoPudo);
    }

    #[test]
    fn la_pantalla_no_ve_el_detalle_tecnico_y_lo_propio_pasa_igual() {
        let e = anyhow::anyhow!("expected value at line 1 column 1")
            .context("Claude no contestó con la forma pedida");
        let s = simple(e).to_string();
        assert_eq!(
            s,
            "Claude respondió algo que BuildDesk no entendió; intente otra vez."
        );
        assert!(!s.contains("expected"));
        let propio = simple(anyhow::anyhow!("se detuvo"));
        assert_eq!(propio.to_string(), "se detuvo");
        assert_eq!(
            en_palabras(&anyhow::anyhow!("Claude no pudo: Please run /login")),
            Tipo::SinSesion.texto().unwrap()
        );
    }
}
