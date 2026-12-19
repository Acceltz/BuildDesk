//! 0.4.5: las dos ediciones de BuildDesk, que se deciden **al armar el programa** (nunca en la configuración):
//!
//! - la **completa** (la de siempre): `cargo build -p escritorio`;
//! - la **«-a»** (la del cliente): `cargo build -p escritorio --features edicion-a`. Lo que todavía no está construido
//!   queda oculto (nunca borrado del código): la pantalla lo sabe por `<html data-edicion="a">`, que pone [`plugin`]
//!   antes de pintar, y `ui/marco.js` (`edicionA`) y `ui/app.css` (`[data-solo-completa]`) lo esconden.
//!
//! La versión de la -a dice «0.4.5-a» (`BuildDesk.exe --version`, Sistema y la tarjeta «qué cambió»). Cada edición se
//! actualiza solo con lo suyo: la completa lee `latest.json` y la -a `latest-a.json`, en la misma versión de GitHub, y
//! la versión firmada lleva el «-a», así que la firma de una no sirve para la otra (`actualizar::revisar`).

/// ¿Este programa es la edición -a?
pub const ES_A: bool = cfg!(feature = "edicion-a");
/// Lo que se le suma al número de versión: «-a» en la edición -a, nada en la completa.
pub const SUFIJO: &str = if ES_A { "-a" } else { "" };

/// La versión de este programa como la ve el usuario: «0.4.5» o «0.4.5-a».
pub fn version() -> String {
    format!("{}{SUFIJO}", env!("CARGO_PKG_VERSION"))
}

/// La edición de un número de versión: «-a» si termina así, «» si no.
pub fn sufijo_de(version: &str) -> &'static str {
    if version.trim().ends_with("-a") {
        "-a"
    } else {
        ""
    }
}

/// El número sin la edición («0.4.5-a» → «0.4.5»).
pub fn sin_edicion(version: &str) -> &str {
    let v = version.trim();
    v.strip_suffix("-a").unwrap_or(v)
}

/// El archivo que describe la última versión de esa edición, en la página de la versión de GitHub. La completa sigue
/// con `latest.json` (las copias 0.4.4 instaladas lo leen así); la -a con `latest-a.json`.
pub fn ultima_json(sufijo: &str) -> String {
    format!("latest{sufijo}.json")
}

/// Lo que corre en la página antes que todo (también antes de `ui/tema.js`, que pasa la marca al `<html>`).
pub const SCRIPT_A: &str =
    "Object.defineProperty(window, \"__BUILDDESK_EDICION__\", { value: \"a\" });";

/// En la edición -a, el «plugin» que deja la marca de la edición en cada página antes de pintar; en la completa, nada.
pub fn plugin<R: tauri::Runtime>() -> Option<tauri::plugin::TauriPlugin<R>> {
    ES_A.then(|| {
        tauri::plugin::Builder::new("edicion")
            .js_init_script(SCRIPT_A.to_string())
            .build()
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_version_lleva_la_edicion() {
        assert_eq!(version(), format!("{}{SUFIJO}", env!("CARGO_PKG_VERSION")));
        assert_eq!(sufijo_de("0.4.5-a"), "-a");
        assert_eq!(sufijo_de("0.4.5"), "");
        assert_eq!(sin_edicion("0.4.5-a"), "0.4.5");
        assert_eq!(sin_edicion("0.4.5"), "0.4.5");
        assert_eq!(ultima_json(""), "latest.json");
        assert_eq!(ultima_json("-a"), "latest-a.json");
        assert_eq!(ES_A, version().ends_with("-a"));
    }
}
