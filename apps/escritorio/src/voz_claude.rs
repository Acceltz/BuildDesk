//! 0.4.4 voz: bajar e instalar la voz de Claude (el motor sherpa-onnx y el modelo Supertonic 3, unos 137 MB; ver
//! `tablero::voz_claude`).
//!
//! - **Cuándo:** solo al tocar «Bajar la voz» en Sistema › Claude o al pedir la primera nota de voz. **Nunca sola al
//!   abrir BuildDesk.** Por detrás, sin ventana.
//! - **De dónde:** solo de `tablero::voz_claude::PAQUETES` (las publicaciones de sherpa-onnx en GitHub, en versión
//!   fija), por https, y solo se acepta si mide lo que debe y su sha256 es el fijo; al redirigir, solo a los servidores
//!   de archivos de GitHub. Se baja con el mismo código que el modelo de Whisper ([`crate::voz::bajar_de`]): a
//!   `datos\voz-claude\<paquete>.parcial` (fuera de `datos\temporal`), y sigue donde quedó si se corta.
//! - Ya revisado, se desempaca (solo los archivos que se usan) y se borra el paquete.
//! - La copia de pruebas (debug) solo baja si se le dan otras fuentes con [`VARIABLE`] (servidores de mentira).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use tablero::voz_claude::{self, PAQUETES, Paquete};

use crate::vida::anotar;
use crate::voz::{Fuente, bajar_de};

/// Variable de la copia de pruebas: las fuentes del motor y del modelo, «dirección|sha256|tamaño;dirección|…».
pub const VARIABLE: &str = "TABLERO_VOZ_CLAUDE_FUENTES";

/// Lo que se ve en Sistema › Claude, «Voz de Claude».
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Vista {
    /// "" (no está), "bajando", "instalando", "lista" o "error".
    pub estado: &'static str,
    pub porcentaje: u8,
    /// Lo que pasó, en palabras (si hubo error).
    pub detalle: String,
}

static VISTA: Mutex<Vista> = Mutex::new(Vista {
    estado: "",
    porcentaje: 0,
    detalle: String::new(),
});
/// Una bajada a la vez: quien llega mientras tanto espera a que termine.
static PREPARANDO: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn poner(estado: &'static str, porcentaje: u8, detalle: &str) {
    let mut v = VISTA.lock().unwrap_or_else(|e| e.into_inner());
    v.estado = estado;
    v.porcentaje = porcentaje;
    v.detalle = detalle.to_string();
}

/// Cómo está la voz en `datos`.
pub fn vista(datos: &Path) -> Vista {
    let v = VISTA.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if matches!(v.estado, "bajando" | "instalando") {
        return v;
    }
    if voz_claude::lista(datos) {
        return Vista {
            estado: "lista",
            porcentaje: 100,
            detalle: String::new(),
        };
    }
    if v.estado == "lista" {
        // Se quitó.
        return Vista::default();
    }
    v
}

/// Las fuentes de los paquetes, en el orden de `PAQUETES`; en la copia de pruebas, solo las de [`VARIABLE`].
pub fn fuentes() -> Option<Vec<Fuente>> {
    if !cfg!(debug_assertions) {
        return Some(
            PAQUETES
                .iter()
                .map(|p| Fuente {
                    url: p.url.into(),
                    sha256: p.sha256.into(),
                    tamano: p.tamano,
                })
                .collect(),
        );
    }
    let v = std::env::var(VARIABLE).ok()?;
    let f: Option<Vec<Fuente>> = v
        .split(';')
        .map(|una| {
            let mut partes = una.split('|');
            Some(Fuente {
                url: partes.next()?.trim().to_string(),
                sha256: partes.next()?.trim().to_lowercase(),
                tamano: partes.next()?.trim().parse().ok()?,
            })
        })
        .collect();
    f.filter(|f| f.len() == PAQUETES.len())
}

/// Los servidores de GitHub de donde sale la voz (la página y, al redirigir, sus archivos).
fn de_github(host: &str) -> bool {
    host == "github.com" || host.ends_with(".githubusercontent.com")
}

/// Deja la voz lista en `datos` (si ya está, no hace nada). Si otra bajada está en curso, espera a que termine.
pub async fn preparar(datos: &Path) -> Result<(), String> {
    let Some(f) = fuentes() else {
        let e = "la copia de pruebas no baja la voz";
        poner("error", 0, e);
        return Err(e.into());
    };
    preparar_con(datos, &f).await
}

/// [`preparar`] con estas fuentes (las pruebas, con un servidor de mentira).
pub async fn preparar_con(datos: &Path, fuentes: &[Fuente]) -> Result<(), String> {
    let _turno = PREPARANDO.lock().await;
    if voz_claude::lista(datos) {
        poner("lista", 100, "");
        return Ok(());
    }
    let r = bajar_e_instalar(datos, fuentes).await;
    match &r {
        Ok(()) => {
            anotar("Voz de Claude: lista.");
            poner("lista", 100, "");
        }
        Err(e) => {
            anotar(&format!("Voz de Claude: no se pudo bajar ({e})."));
            let p = VISTA.lock().unwrap_or_else(|e| e.into_inner()).porcentaje;
            poner("error", p, e);
        }
    }
    r
}

async fn bajar_e_instalar(datos: &Path, fuentes: &[Fuente]) -> Result<(), String> {
    let total = voz_claude::tamano_total().max(1);
    let raiz = voz_claude::carpeta(datos);
    std::fs::create_dir_all(&raiz).map_err(|e| e.to_string())?;
    // Lo bajado, lo desempacado y un margen.
    let hace_falta = total * 3 + 200 * 1024 * 1024;
    if nucleo::disco::espacio(datos).is_some_and(|(libre, _)| libre < hace_falta) {
        return Err(format!(
            "falta espacio en el disco: hacen falta {} libres",
            nucleo::disco::tamano(hace_falta)
        ));
    }
    let mut antes = 0u64;
    poner("bajando", 0, "");
    anotar("Voz de Claude: bajándola (la pidió el usuario).");
    for (p, f) in PAQUETES.iter().zip(fuentes) {
        if voz_claude::tiene(datos, p) {
            antes += p.tamano;
            continue;
        }
        let (parcial, bajado) = rutas(datos, p);
        let base = antes;
        let avance = move |n: u64| {
            let pc = ((base + n.min(p.tamano)) * 100 / total).min(99) as u8;
            let mut v = VISTA.lock().unwrap_or_else(|e| e.into_inner());
            if v.porcentaje != pc || v.estado != "bajando" {
                v.estado = "bajando";
                v.porcentaje = pc;
            }
        };
        bajar_de(f, &parcial, &bajado, &avance, de_github).await?;
        let pc = ((antes + p.tamano) * 100 / total).min(99) as u8;
        poner("instalando", pc, "");
        let (d, paquete, b) = (datos.to_path_buf(), *p, bajado.clone());
        tokio::task::spawn_blocking(move || voz_claude::instalar(&d, &paquete, &b))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("{e:#}"))?;
        let _ = std::fs::remove_file(&bajado);
        antes += p.tamano;
    }
    if voz_claude::lista(datos) {
        Ok(())
    } else {
        Err("la voz quedó incompleta: quítela y bájela otra vez".into())
    }
}

/// Dónde se baja un paquete: a medias (`.parcial`) y ya revisado (antes de desempacarlo).
fn rutas(datos: &Path, p: &Paquete) -> (PathBuf, PathBuf) {
    let raiz = voz_claude::carpeta(datos);
    (
        raiz.join(format!("{}.parcial", p.nombre)),
        raiz.join(p.nombre),
    )
}

/// «Bajar la voz»: empieza por detrás (si ya está bajando, no hace nada) y vuelve en seguida.
pub fn bajar_en_fondo(datos: PathBuf) {
    if matches!(vista(&datos).estado, "bajando" | "instalando" | "lista") {
        return;
    }
    poner("bajando", 0, "");
    tauri::async_runtime::spawn(async move {
        let _ = preparar(&datos).await;
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::Write;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    /// Un paquete inventado con los archivos que pide `p` (dentro de una carpeta, como los de verdad).
    fn paquete(p: &Paquete) -> Vec<u8> {
        let mut t = tar::Builder::new(bzip2::write::BzEncoder::new(
            Vec::new(),
            bzip2::Compression::fast(),
        ));
        for a in p.archivos {
            let datos = format!("contenido de {a}");
            let mut h = tar::Header::new_gnu();
            h.set_size(datos.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            t.append_data(&mut h, format!("paquete/{a}"), datos.as_bytes())
                .unwrap();
        }
        let mut b = t.into_inner().unwrap().finish().unwrap();
        b.flush().unwrap();
        b
    }

    /// Baja los dos paquetes de un servidor de mentira, los revisa y los desempaca: la voz queda lista y sin los
    /// paquetes ni los `.parcial`. Uno con otra huella no se instala.
    #[tokio::test]
    async fn baja_los_dos_paquetes_y_deja_la_voz_lista() {
        let tmp = ::pruebas::carpeta();
        let datos = tmp.path();
        let s = MockServer::start().await;
        let mut fuentes = Vec::new();
        for p in &PAQUETES {
            let b = paquete(p);
            Mock::given(method("GET"))
                .and(path(format!("/{}", p.nombre)))
                .respond_with(ResponseTemplate::new(200).set_body_bytes(b.clone()))
                .mount(&s)
                .await;
            fuentes.push(Fuente {
                url: format!("{}/{}", s.uri(), p.nombre),
                sha256: hex::encode(Sha256::digest(&b)),
                tamano: b.len() as u64,
            });
        }
        // Con otra huella: no queda nada instalado.
        let mut malas = fuentes.clone();
        malas[1].sha256 = "0".repeat(64);
        let e = preparar_con(datos, &malas).await.unwrap_err();
        assert!(e.contains("huella"), "{e}");
        assert!(!voz_claude::lista(datos));
        assert_eq!(vista(datos).estado, "error");

        preparar_con(datos, &fuentes).await.unwrap();
        assert!(voz_claude::lista(datos));
        assert_eq!(vista(datos).estado, "lista");
        let quedan: Vec<String> = std::fs::read_dir(voz_claude::carpeta(datos))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert!(
            quedan.iter().all(|n| n == "motor" || n == "modelo"),
            "{quedan:?}"
        );
        // Ya lista: no vuelve a pedir nada.
        preparar_con(datos, &malas).await.unwrap();
        // Quitada: vuelve a «no está».
        voz_claude::quitar(datos).unwrap();
        assert_ne!(vista(datos).estado, "lista");
    }

    #[test]
    fn solo_de_github() {
        assert!(de_github("github.com"));
        assert!(de_github("release-assets.githubusercontent.com"));
        assert!(de_github("objects.githubusercontent.com"));
        assert!(!de_github("github.com.ejemplo.example"));
        assert!(!de_github("huggingface.co"));
        for p in &PAQUETES {
            let u = reqwest::Url::parse(p.url).unwrap();
            assert_eq!((u.scheme(), u.host_str()), ("https", Some("github.com")));
        }
    }
}
