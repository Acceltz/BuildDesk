//! 0.4.4 voz: la voz de Claude, para mandar una nota de voz de WhatsApp cuando el usuario se lo pide («un modelo de voz
//! para claude en caso de que yo quiera que le mandes un audio a alguien»). Escogió Supertonic 3, con sus diez voces.
//!
//! - **La voz** (el modelo Supertonic 3 y el motor sherpa-onnx con onnxruntime) no viene con el programa: se baja una
//!   vez, cuando el usuario toca «Bajar la voz» en Sistema › Claude o pide el primer audio (la app, `voz_claude.rs`),
//!   desde [`PAQUETES`] (fuente fija por https, con su tamaño y su sha256), y queda en `datos\voz-claude`.
//! - **Nada de la voz se carga al abrir BuildDesk:** las dos DLL se cargan al pedir la primera nota ([`sherpa`], con
//!   `libloading`), y solo si su sha256 es el esperado. Así una actualización (que solo trae los dos .exe) nunca depende
//!   de ellas, y sin la voz el programa abre igual.
//! - **La nota** ([`nota`]): Ogg Opus mono de 48 kHz, como las de WhatsApp, con su duración y su forma de onda; el
//!   codificador Opus (libopus) va dentro del programa. Tope: [`nota::TOPE_SEGUNDOS`].
//! - Sale solo por la cola de envío (`envio::cola::voz`), que mira el interruptor.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

pub mod nota;
mod sherpa;

pub use nota::{Nota, TOPE_SEGUNDOS};

/// La carpeta de la voz dentro de `datos`.
pub const CARPETA: &str = "voz-claude";
/// Las notas preparadas, dentro de [`CARPETA`].
pub const AUDIOS: &str = "audios";
/// Lo que «Escuchar» ya dijo una vez (una frase por voz y velocidad), dentro de [`CARPETA`].
pub const MUESTRAS: &str = "muestras";
/// Si existe, la voz se quitó pero una DLL estaba cargada: se termina de borrar al abrir otra vez.
const QUITAR: &str = "quitar.pendiente";
/// Lo más largo que se acepta escribir para una nota (unos 2 minutos hablando despacio); la duración se mira después.
pub const LARGO_MAXIMO: usize = 2_500;
/// La frase de «Escuchar».
pub const FRASE_DE_MUESTRA: &str =
    "Buenos días, ingeniero. Le confirmo que mañana a las siete llega el material a la obra.";

/// Los nombres de las diez voces, en el orden de la voz (`sid` 0 a 9 del modelo).
pub const VOCES: [&str; 10] = [
    "Mujer 1", "Mujer 2", "Mujer 3", "Mujer 4", "Mujer 5", "Hombre 1", "Hombre 2", "Hombre 3",
    "Hombre 4", "Hombre 5",
];

/// Un paquete que se baja: de dónde, cómo se revisa y qué se saca de él.
#[derive(Debug, Clone, Copy)]
pub struct Paquete {
    /// El nombre del archivo bajado (también el de su `.parcial`).
    pub nombre: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub tamano: u64,
    /// La subcarpeta de [`CARPETA`] donde queda.
    pub sub: &'static str,
    /// Los archivos que se sacan (por su nombre, estén en la carpeta que estén dentro del paquete).
    pub archivos: &'static [&'static str],
}

/// El motor: sherpa-onnx 2.0.4 para Windows, la versión «MT» (no pide el Visual C++ Redistributable; solo DLL de
/// Windows), solo las bibliotecas. Apache-2.0 (sherpa-onnx) y MIT (onnxruntime).
pub const MOTOR: Paquete = Paquete {
    nombre: "sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-lib.tar.bz2",
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-lib.tar.bz2",
    sha256: "895a0160132486804490370626028fc97eac9c2fa3fcf6284b838ebbe4d15050",
    tamano: 8_720_908,
    sub: "motor",
    archivos: &[sherpa::ONNXRUNTIME, sherpa::API],
};

/// El modelo: Supertonic 3 (int8), diez voces y 31 idiomas. BigScience OpenRAIL-M.
pub const MODELO: Paquete = Paquete {
    nombre: "sherpa-onnx-supertonic-3-tts-int8-2026-05-11.tar.bz2",
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/sherpa-onnx-supertonic-3-tts-int8-2026-05-11.tar.bz2",
    sha256: "82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427",
    tamano: 128_774_318,
    sub: "modelo",
    archivos: &[
        "duration_predictor.int8.onnx",
        "text_encoder.int8.onnx",
        "vector_estimator.int8.onnx",
        "vocoder.int8.onnx",
        "tts.json",
        "unicode_indexer.bin",
        "voice.bin",
        "LICENSE",
    ],
};

/// Lo que se baja, en orden (el motor primero: es chico).
pub const PAQUETES: [Paquete; 2] = [MOTOR, MODELO];

/// Lo que se baja en total (para «Preparando la voz (… MB, una sola vez)»).
pub fn tamano_total() -> u64 {
    PAQUETES.iter().map(|p| p.tamano).sum()
}

pub fn carpeta(datos: &Path) -> PathBuf {
    datos.join(CARPETA)
}

/// ¿Está este paquete en su sitio?
pub fn tiene(datos: &Path, p: &Paquete) -> bool {
    let dir = carpeta(datos).join(p.sub);
    p.archivos.iter().all(|a| dir.join(a).is_file())
}

/// ¿Está la voz lista para usarse? (los dos paquetes en su sitio y nada a medio quitar).
pub fn lista(datos: &Path) -> bool {
    terminar_de_quitar(datos);
    !carpeta(datos).join(QUITAR).exists() && PAQUETES.iter().all(|p| tiene(datos, p))
}

/// Lo que ocupa la voz en el disco (sin las notas ya preparadas).
pub fn ocupa(datos: &Path) -> u64 {
    let raiz = carpeta(datos);
    let Ok(leer) = fs::read_dir(&raiz) else {
        return 0;
    };
    leer.flatten()
        .filter(|e| e.file_name() != AUDIOS)
        .map(|e| tamano_de(&e.path()))
        .sum()
}

fn tamano_de(ruta: &Path) -> u64 {
    match fs::symlink_metadata(ruta) {
        Ok(m) if m.is_dir() => fs::read_dir(ruta)
            .map(|l| l.flatten().map(|e| tamano_de(&e.path())).sum())
            .unwrap_or(0),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

/// Saca de `bajado` (un .tar.bz2 ya revisado) los archivos del paquete y los deja en su subcarpeta. Se arma aparte
/// (`<sub>.nuevo`) y se cambia de una vez: nunca queda un paquete a medias en su sitio.
pub fn instalar(datos: &Path, p: &Paquete, bajado: &Path) -> Result<()> {
    let raiz = carpeta(datos);
    let nuevo = raiz.join(format!("{}.nuevo", p.sub));
    let destino = raiz.join(p.sub);
    let _ = fs::remove_dir_all(&nuevo);
    fs::create_dir_all(&nuevo)?;
    let archivo =
        fs::File::open(bajado).with_context(|| format!("no se pudo abrir {}", p.nombre))?;
    let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(std::io::BufReader::new(
        archivo,
    )));
    for entrada in tar.entries().context("el paquete de la voz está dañado")? {
        let mut e = entrada.context("el paquete de la voz está dañado")?;
        if !e.header().entry_type().is_file() {
            continue;
        }
        let ruta = e.path()?.into_owned();
        let Some(nombre) = ruta.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(quiero) = p.archivos.iter().find(|a| **a == nombre) else {
            continue;
        };
        // Nada más grande que el paquete entero (por si el paquete viniera mal armado).
        if e.size() > p.tamano * 4 {
            bail!("el paquete de la voz trae un archivo demasiado grande");
        }
        let mut salida = fs::File::create(nuevo.join(quiero))?;
        std::io::copy(&mut (&mut e).take(p.tamano * 4), &mut salida)?;
        salida.sync_all()?;
    }
    if let Some(falta) = p.archivos.iter().find(|a| !nuevo.join(a).is_file()) {
        let _ = fs::remove_dir_all(&nuevo);
        bail!("al paquete de la voz le falta {falta}");
    }
    if destino.exists() {
        fs::remove_dir_all(&destino).context("no se pudo cambiar la voz que estaba")?;
    }
    fs::rename(&nuevo, &destino)?;
    // Si se había quitado en esta misma sesión, lo que quedó (el motor en uso) vuelve a valer.
    let _ = fs::remove_file(raiz.join(QUITAR));
    Ok(())
}

/// «Quitar la voz»: borra el motor, el modelo, las muestras y lo bajado a medias (las notas preparadas se quedan: puede
/// haber alguna por salir). Si las DLL están cargadas (ya se usó la voz en esta sesión), el motor no se toca (está en
/// uso; así, si la vuelve a bajar antes de cerrar, solo baja el modelo) y se borra la próxima vez que se mire con
/// BuildDesk recién abierto. Devuelve lo que liberó.
pub fn quitar(datos: &Path) -> Result<u64> {
    let raiz = carpeta(datos);
    let antes = ocupa(datos);
    let Ok(leer) = fs::read_dir(&raiz) else {
        return Ok(0);
    };
    let en_uso = sherpa::cargada();
    let mut quedo = false;
    for e in leer.flatten() {
        if e.file_name() == AUDIOS {
            continue;
        }
        if en_uso && e.file_name() == MOTOR.sub {
            quedo = true;
            continue;
        }
        let ruta = e.path();
        let borrado = if ruta.is_dir() {
            fs::remove_dir_all(&ruta)
        } else {
            fs::remove_file(&ruta)
        };
        quedo |= borrado.is_err();
    }
    if quedo {
        fs::write(raiz.join(QUITAR), b"")?;
    }
    Ok(antes.saturating_sub(ocupa(datos)))
}

/// Si la voz se quitó con una DLL cargada, la borra ahora (si en este programa no está cargada).
fn terminar_de_quitar(datos: &Path) {
    let raiz = carpeta(datos);
    if !raiz.join(QUITAR).exists() || sherpa::cargada() {
        return;
    }
    let Ok(leer) = fs::read_dir(&raiz) else {
        return;
    };
    let mut quedo = false;
    for e in leer.flatten() {
        let n = e.file_name();
        if n == AUDIOS || n == QUITAR {
            continue;
        }
        let ruta = e.path();
        quedo |= if ruta.is_dir() {
            fs::remove_dir_all(&ruta).is_err()
        } else {
            fs::remove_file(&ruta).is_err()
        };
    }
    if !quedo {
        let _ = fs::remove_file(raiz.join(QUITAR));
    }
}

/// El texto como lo dice la voz: sin caracteres de control ni espacios de más.
pub fn limpio(texto: &str) -> String {
    texto
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Dice `texto` con la voz `voz` (0 a 9) a `velocidad` y devuelve la nota de voz. Tarda (segundos): llamarla fuera
/// del hilo de la pantalla. Una a la vez.
pub fn decir(datos: &Path, texto: &str, voz: u8, velocidad: f32) -> Result<Nota> {
    let texto = limpio(texto);
    if texto.is_empty() {
        bail!("No hay nada que decir.");
    }
    if texto.chars().count() > LARGO_MAXIMO {
        bail!(
            "El texto es muy largo para una nota de voz (hasta unos {} minutos): acórtelo.",
            TOPE_SEGUNDOS / 60
        );
    }
    if !lista(datos) {
        bail!("La voz de Claude no está bajada (Sistema › Claude, «Bajar la voz»).");
    }
    let (muestras, tasa) = sherpa::decir(
        &carpeta(datos).join(MOTOR.sub),
        &carpeta(datos).join(MODELO.sub),
        &texto,
        voz.min(9),
        velocidad,
    )?;
    nota::de_muestras(&muestras, tasa)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::io::Write;

    /// Un .tar.bz2 inventado con los archivos de `p` (dentro de una carpeta, como los de verdad) y otro que sobra.
    fn paquete_de_mentira(dir: &Path, p: &Paquete, faltando: Option<&str>) -> PathBuf {
        let ruta = dir.join(p.nombre);
        let f = fs::File::create(&ruta).unwrap();
        let mut t = tar::Builder::new(bzip2::write::BzEncoder::new(f, bzip2::Compression::fast()));
        for a in p.archivos.iter().chain(["sobra.txt"].iter()) {
            if Some(*a) == faltando {
                continue;
            }
            let datos = format!("contenido de {a}");
            let mut h = tar::Header::new_gnu();
            h.set_size(datos.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            t.append_data(&mut h, format!("paquete/lib/{a}"), datos.as_bytes())
                .unwrap();
        }
        t.into_inner().unwrap().finish().unwrap().flush().unwrap();
        ruta
    }

    #[test]
    fn instala_los_dos_paquetes_y_la_voz_queda_lista() {
        let tmp = ::pruebas::carpeta();
        let datos = tmp.path();
        assert!(!lista(datos));
        for p in &PAQUETES {
            let bajado = paquete_de_mentira(datos, p, None);
            instalar(datos, p, &bajado).unwrap();
            assert!(tiene(datos, p));
            assert!(
                !carpeta(datos).join(p.sub).join("sobra.txt").exists(),
                "solo lo que se usa"
            );
            assert!(!carpeta(datos).join(format!("{}.nuevo", p.sub)).exists());
        }
        assert!(lista(datos));
        // Quitada a medias (con el motor en uso) y vuelta a bajar en la misma sesión: vale otra vez.
        fs::write(carpeta(datos).join(QUITAR), b"").unwrap();
        let bajado = paquete_de_mentira(datos, &MODELO, None);
        instalar(datos, &MODELO, &bajado).unwrap();
        assert!(!carpeta(datos).join(QUITAR).exists());
        assert!(lista(datos));
        assert_eq!(
            fs::read_to_string(carpeta(datos).join("modelo/tts.json")).unwrap(),
            "contenido de tts.json"
        );
        // Instalar otra vez cambia lo que estaba.
        let bajado = paquete_de_mentira(datos, &MODELO, None);
        instalar(datos, &MODELO, &bajado).unwrap();
        assert!(lista(datos));
    }

    #[test]
    fn un_paquete_incompleto_no_deja_nada_a_medias() {
        let tmp = ::pruebas::carpeta();
        let datos = tmp.path();
        let bajado = paquete_de_mentira(datos, &MODELO, Some("voice.bin"));
        let e = instalar(datos, &MODELO, &bajado).unwrap_err();
        assert!(e.to_string().contains("voice.bin"), "{e}");
        assert!(!carpeta(datos).join("modelo").exists());
        assert!(!carpeta(datos).join("modelo.nuevo").exists());
        fs::write(datos.join("basura.tar.bz2"), b"no es un paquete").unwrap();
        assert!(instalar(datos, &MODELO, &datos.join("basura.tar.bz2")).is_err());
        assert!(!carpeta(datos).join("modelo").exists());
    }

    /// «Quitar la voz» borra todo menos las notas preparadas (alguna puede estar por salir).
    #[test]
    fn quitar_la_voz_deja_las_notas() {
        let tmp = ::pruebas::carpeta();
        let datos = tmp.path();
        for p in &PAQUETES {
            let bajado = paquete_de_mentira(datos, p, None);
            instalar(datos, p, &bajado).unwrap();
        }
        let raiz = carpeta(datos);
        fs::create_dir_all(raiz.join(AUDIOS)).unwrap();
        fs::write(raiz.join(AUDIOS).join("a.ogg"), b"nota").unwrap();
        fs::create_dir_all(raiz.join(MUESTRAS)).unwrap();
        fs::write(raiz.join(MUESTRAS).join("0-100.ogg"), b"muestra").unwrap();
        fs::write(raiz.join(format!("{}.parcial", MODELO.nombre)), b"a medias").unwrap();
        assert!(ocupa(datos) > 0);
        let liberado = quitar(datos).unwrap();
        assert!(liberado > 0);
        assert!(!lista(datos));
        assert_eq!(ocupa(datos), 0);
        assert!(raiz.join(AUDIOS).join("a.ogg").exists());
        assert_eq!(quitar(tmp.path().join("no-hay").as_path()).unwrap(), 0);
    }

    #[test]
    fn el_texto_y_los_paquetes() {
        assert_eq!(limpio("  Hola,\n\tingeniero.\u{7}  "), "Hola, ingeniero.");
        let tmp = ::pruebas::carpeta();
        let e = decir(tmp.path(), " \n ", 0, 1.0).unwrap_err();
        assert!(e.to_string().contains("nada"), "{e}");
        let e = decir(tmp.path(), &"a".repeat(LARGO_MAXIMO + 1), 0, 1.0).unwrap_err();
        assert!(e.to_string().contains("largo"), "{e}");
        let e = decir(tmp.path(), "Hola", 0, 1.0).unwrap_err();
        assert!(e.to_string().contains("no está bajada"), "{e}");
        for p in &PAQUETES {
            assert!(
                p.url
                    .starts_with("https://github.com/k2-fsa/sherpa-onnx/releases/download/")
            );
            assert!(p.url.ends_with(p.nombre));
            assert_eq!(p.sha256.len(), 64);
        }
        assert_eq!(tamano_total(), 8_720_908 + 128_774_318);
        assert_eq!(VOCES.len(), usize::from(nucleo::config::VozClaude::VOCES));
    }
}
