//! 0.4.2 actualizar (paso 4.9): BuildDesk se actualiza solo desde GitHub, sin perder datos ni enlaces.
//!
//! - **Revisar:** a los 2 minutos de abrir y cada 6 horas (o con «Buscar ahora») pide `latest.json` de la última
//!   versión publicada ([`BASE`]). Si es mayor que la instalada, comprueba la firma (Ed25519, con la llave pública que
//!   va dentro del programa, [`llave`]), baja el zip a `datos\temporal\actualizar` (nunca al temporal de Windows),
//!   revisa su sha256 y saca los dos programas. Sin firma válida o con otro sha256 se descarta y queda una línea en el
//!   registro. Sin internet o con el repositorio privado falla callado (una línea) y vuelve a intentar la próxima vez.
//!   Nunca se baja una versión igual o menor a la instalada.
//! - **Poner** ([`poner`]): con BuildDesk cerrándose, el servicio ya detenido y su respaldo final hecho, los programas
//!   en uso se cambian de nombre a `.viejo` (Windows deja cambiar el nombre de un .exe abierto, también el del
//!   conector de Claude Desktop) y se ponen los nuevos; los `.viejo` se borran al abrir la vez siguiente
//!   ([`borrar_viejos`]). Si algo falla a mitad, todo vuelve a como estaba: nunca un BuildDesk a medias.
//! - **Modo** (`[actualizar] modo` en config.toml): «solo» (así viene) se pone al cerrar; «avisar» muestra «Hay una
//!   versión nueva» y se pone al tocar «Actualizar» (cierra en orden, la pone y vuelve a abrir BuildDesk, sin ventana).
//! - **No interrumpe el envío:** si la cola está mandando algo o hay un «¿Salió?» sin responder, se espera.
//!
//! Las migraciones nuevas corren solas al abrir la versión nueva, como siempre (con su respaldo de antes).
//!
//! 0.4.3 actualizar ([`prueba`]): la versión nueva queda a prueba hasta que abre bien (los `.viejo` se guardan hasta
//! entonces); si no arranca o se cae al abrir, BuildDesk vuelve solo a la anterior. Y la tarjeta «BuildDesk se
//! actualizó» de Hoy con lo que trajo.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime};

use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Emitter;

use crate::datos::{Datos, R};
use crate::vida::anotar;

/// De dónde se baja `latest.json` (la última versión publicada en GitHub). Las pruebas usan otra dirección. 0.4.5: la
/// edición -a lee `latest-a.json` de la misma página (`edicion::ultima_json`).
pub const BASE: &str = "https://github.com/Acceltz/BuildDesk/releases/latest/download";
/// La llave pública de las versiones (la escribe `tools/llave_actualizar.py`).
const LLAVE: &str = include_str!("../llave-actualizar.pub");
/// Los dos programas de BuildDesk: los que trae el zip y los que se cambian.
pub const PROGRAMAS: [&str; 2] = ["BuildDesk.exe", "builddesk-consola.exe"];
const PRIMERA: Duration = Duration::from_secs(120);
const CADA: Duration = Duration::from_secs(6 * 3600);
/// Topes: nada de lo que llegue de internet puede llenar el disco.
const TOPE_JSON: usize = 256 * 1024;
const TOPE_ZIP: u64 = 600 * 1024 * 1024;
const VIEJO: &str = ".viejo";
const NUEVO: &str = ".nuevo";

// ---------------------------------------------------------------- lo que se baja

/// `latest.json`: lo que publica `tools/publicar.py` junto al zip de cada versión.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ultima {
    pub version: String,
    #[serde(default)]
    pub notas: String,
    /// La dirección del zip.
    pub zip: String,
    /// sha256 del zip, en hexadecimal.
    pub sha256: String,
    /// Firma Ed25519 (base64) de [`mensaje`].
    pub firma: String,
}

/// Lo que se firma: la versión, el sha256 del zip y las notas (así nadie cambia las notas ni hace pasar un zip viejo
/// por una versión nueva). 0.4.5: en la edición -a la versión lleva su «-a» («0.4.5-a»), así que su firma no sirve para
/// la completa ni al revés; el mensaje de la completa no cambia (las 0.4.4 instaladas lo siguen aceptando).
pub fn mensaje(version: &str, sha256: &str, notas: &str) -> String {
    format!(
        "BuildDesk\n{}\n{}\n{notas}",
        version.trim(),
        sha256.trim().to_lowercase()
    )
}

/// Una versión nueva bajada, revisada y lista para ponerse.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lista {
    pub version: String,
    pub notas: String,
    /// La carpeta con los dos programas nuevos.
    #[serde(skip)]
    pub carpeta: PathBuf,
}

#[derive(Debug, PartialEq)]
pub enum Revisado {
    /// No hay nada más nuevo (la versión publicada).
    AlDia(String),
    Lista(Lista),
    /// 0.4.3 actualizar: la publicada es la que no abrió bien en este PC; no se vuelve a poner sola.
    Descartada(String),
}

/// «0.4.2» (o «v0.4.2») como tres números, para comparar. 0.4.5: la edición («0.4.5-a») no cuenta para comparar; de
/// qué edición es lo dice `edicion::sufijo_de`.
pub fn numero(v: &str) -> Option<(u64, u64, u64)> {
    let mut p = crate::edicion::sin_edicion(v)
        .trim_start_matches('v')
        .split('.');
    let n = (
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
    );
    p.next().is_none().then_some(n)
}

/// La llave pública de [`LLAVE`] (base64 de 32 bytes; las líneas con `#` son comentarios). Sin llave, nada se acepta.
pub fn llave_de(texto: &str) -> Option<VerifyingKey> {
    let linea = texto
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(linea)
        .ok()?;
    let bytes: [u8; 32] = bytes.try_into().ok()?;
    VerifyingKey::from_bytes(&bytes).ok()
}

/// La llave del programa. Solo en la copia de pruebas (debug) se puede cambiar por una de prueba con
/// `TABLERO_ACTUALIZAR_LLAVE`; el programa instalado (release) usa siempre la suya.
pub fn llave() -> Option<VerifyingKey> {
    if cfg!(debug_assertions)
        && let Ok(v) = std::env::var("TABLERO_ACTUALIZAR_LLAVE")
    {
        return llave_de(&v);
    }
    llave_de(LLAVE)
}

/// La dirección de `latest.json`. Solo en la copia de pruebas (debug), `TABLERO_ACTUALIZAR_BASE` la cambia.
pub fn base() -> String {
    if cfg!(debug_assertions)
        && let Ok(v) = std::env::var("TABLERO_ACTUALIZAR_BASE")
    {
        return v;
    }
    BASE.to_string()
}

/// ¿La firma de esa versión es buena?
pub fn firma_buena(llave: &VerifyingKey, u: &Ultima) -> bool {
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(u.firma.trim()) else {
        return false;
    };
    let Ok(bytes) = <[u8; 64]>::try_from(bytes) else {
        return false;
    };
    llave
        .verify_strict(
            mensaje(&u.version, &u.sha256, &u.notas).as_bytes(),
            &Signature::from_bytes(&bytes),
        )
        .is_ok()
}

/// Adónde se puede ir a buscar una versión: en la copia instalada (sin `debug_assertions`), solo a
/// `https://github.com/` (n.º 780); en la de pruebas, cualquier https o este mismo PC por http (el GitHub de mentira).
fn direccion_permitida(u: &str) -> bool {
    permitida(u, cfg!(debug_assertions), false)
}

/// Lo que GitHub usa para entregar lo de una versión: `github.com` (donde se pide) y, al redirigir, sus servidores de
/// archivos.
const DE_GITHUB: [&str; 3] = [
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// N.º 780: ¿se puede pedir `u`? `de_prueba`: la copia de pruebas (también https a cualquier lado y http a este PC).
/// `redireccion`: es adonde mandó GitHub (también sus servidores de archivos); si no, solo `github.com`.
fn permitida(u: &str, de_prueba: bool, redireccion: bool) -> bool {
    let Ok(url) = reqwest::Url::parse(u) else {
        return false;
    };
    let host = url.host_str().unwrap_or_default();
    match url.scheme() {
        "http" => de_prueba && matches!(host, "127.0.0.1" | "localhost"),
        "https" if de_prueba => true,
        "https" => {
            url.username().is_empty()
                && url.password().is_none()
                && url.port().is_none()
                && if redireccion {
                    DE_GITHUB.contains(&host)
                } else {
                    host == DE_GITHUB[0]
                }
        }
        _ => false,
    }
}

fn sha256_de(ruta: &Path) -> io::Result<String> {
    let mut f = File::open(ruta)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

/// El cliente de internet de las actualizaciones (sin datos del usuario: solo «BuildDesk» y la versión).
pub fn cliente() -> R<reqwest::Client> {
    // N.º 780: en la copia instalada, GitHub solo puede mandar a sus propios servidores.
    let redirigir = reqwest::redirect::Policy::custom(|a| {
        if a.previous().len() >= 10 {
            a.error("demasiadas redirecciones")
        } else if permitida(a.url().as_str(), cfg!(debug_assertions), true) {
            a.follow()
        } else {
            a.error("GitHub mandó a un sitio que no es de GitHub")
        }
    });
    reqwest::Client::builder()
        .redirect(redirigir)
        .connect_timeout(Duration::from_secs(20))
        .user_agent(concat!("BuildDesk/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

/// Revisa si hay una versión mayor que `instalada` en `base`; si la hay, la baja a `carpeta`, la revisa y saca sus
/// programas. `Err` con el porqué en palabras (para el registro y Sistema). 0.4.3: `descartada` (la que no abrió bien
/// en este PC) no se baja. 0.4.5: la edición de `instalada` dice qué se lee (`latest.json` o `latest-a.json`) y solo se
/// acepta una versión de esa misma edición.
pub async fn revisar(
    cliente: &reqwest::Client,
    base: &str,
    llave: &VerifyingKey,
    instalada: &str,
    carpeta: &Path,
    descartada: Option<&str>,
) -> R<Revisado> {
    let edicion = crate::edicion::sufijo_de(instalada);
    let url = format!(
        "{}/{}",
        base.trim_end_matches('/'),
        crate::edicion::ultima_json(edicion)
    );
    if !direccion_permitida(&url) {
        return Err("la dirección de las versiones no es la de GitHub".into());
    }
    let mut r = cliente
        .get(&url)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("no se pudo llegar a GitHub ({e})"))?;
    if !r.status().is_success() {
        return Err(format!(
            "GitHub no mostró la última versión (respondió {})",
            r.status().as_u16()
        ));
    }
    // N.º 778: por trozos y con tope, como el zip: algo de internet no llena la memoria.
    let mut texto = Vec::new();
    while let Some(trozo) = r
        .chunk()
        .await
        .map_err(|e| format!("se cortó al leer la última versión ({e})"))?
    {
        if texto.len() + trozo.len() > TOPE_JSON {
            return Err("la descripción de la última versión es demasiado grande".into());
        }
        texto.extend_from_slice(&trozo);
    }
    let u: Ultima = serde_json::from_slice(&texto)
        .map_err(|e| format!("la descripción de la última versión está mal escrita ({e})"))?;
    // N.º 779: la firma antes que nada: sin ella no se cree ni el número de versión (tampoco para decir «al día»).
    if !firma_buena(llave, &u) {
        return Err(format!(
            "la versión {} no tiene una firma válida: se descarta",
            u.version
        ));
    }
    let (Some(nueva), Some(actual)) = (numero(&u.version), numero(instalada)) else {
        return Err(format!("número de versión raro: «{}»", u.version));
    };
    // 0.4.5: nunca la de la otra edición (la versión va firmada: no se le puede quitar ni poner el «-a»).
    if crate::edicion::sufijo_de(&u.version) != edicion {
        return Err(format!(
            "la versión {} es de la otra edición de BuildDesk: se descarta",
            u.version
        ));
    }
    if nueva <= actual {
        return Ok(Revisado::AlDia(u.version));
    }
    if descartada.and_then(numero) == Some(nueva) {
        return Ok(Revisado::Descartada(u.version));
    }
    let sha = u.sha256.trim().to_lowercase();
    if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("la versión {} no trae un sha256 válido", u.version));
    }
    if !direccion_permitida(&u.zip) {
        return Err(format!("la versión {} trae una dirección rara", u.version));
    }
    let version = u.version.trim().trim_start_matches('v').to_string();
    fs::create_dir_all(carpeta).map_err(|e| e.to_string())?;
    let zip = carpeta.join(format!("builddesk-{version}-windows.zip"));
    // Si ya se había bajado entera (una vez anterior), no se vuelve a bajar.
    let ya_estaba = sha256_de(&zip).ok().as_deref() == Some(sha.as_str());
    if !ya_estaba {
        bajar(cliente, &u.zip, &zip, &sha).await?;
    }
    let dir = carpeta.join(&version);
    // Los programas ya sacados (cada uno queda en su sitio solo cuando está entero) no se vuelven a sacar.
    let sacados = PROGRAMAS.iter().all(|p| dir.join(p).is_file());
    if !(ya_estaba && sacados) {
        sacar(&zip, &dir).inspect_err(|_| {
            let _ = fs::remove_file(&zip);
        })?;
    }
    // Lo de versiones anteriores ya no sirve (salvo que BuildDesk se esté cerrando con una de ellas).
    if !CERRANDO.load(Ordering::SeqCst)
        && let Ok(entradas) = fs::read_dir(carpeta)
    {
        for e in entradas.flatten() {
            let p = e.path();
            if p != zip && p != dir {
                let _ = if p.is_dir() {
                    fs::remove_dir_all(&p)
                } else {
                    fs::remove_file(&p)
                };
            }
        }
    }
    Ok(Revisado::Lista(Lista {
        version,
        notas: u.notas,
        carpeta: dir,
    }))
}

/// Baja el zip a `destino` (por un `.parte`), con tope, y revisa su sha256. Si no coincide, no queda nada.
async fn bajar(cliente: &reqwest::Client, url: &str, destino: &Path, sha: &str) -> R<()> {
    let parte = destino.with_extension("zip.parte");
    let r = async {
        let mut resp = cliente
            .get(url)
            .timeout(Duration::from_secs(30 * 60))
            .send()
            .await
            .map_err(|e| format!("no se pudo bajar la versión nueva ({e})"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "no se pudo bajar la versión nueva (respondió {})",
                resp.status().as_u16()
            ));
        }
        let mut f = File::create(&parte).map_err(|e| e.to_string())?;
        let mut h = Sha256::new();
        let mut total: u64 = 0;
        while let Some(trozo) = resp
            .chunk()
            .await
            .map_err(|e| format!("se cortó la descarga ({e})"))?
        {
            total += trozo.len() as u64;
            if total > TOPE_ZIP {
                return Err("la versión nueva es demasiado grande: se descarta".into());
            }
            h.update(&trozo);
            f.write_all(&trozo).map_err(|e| e.to_string())?;
        }
        f.sync_all().map_err(|e| e.to_string())?;
        if hex::encode(h.finalize()) != sha {
            return Err(
                "el archivo bajado no es el que se firmó (otro sha256): se descarta".into(),
            );
        }
        Ok(())
    }
    .await;
    if r.is_err() {
        let _ = fs::remove_file(&parte);
        return r;
    }
    fs::rename(&parte, destino).map_err(|e| e.to_string())
}

/// Saca los dos programas del zip a `dir` (vacía antes). El zip tiene que traer los dos, en su raíz.
pub fn sacar(zip: &Path, dir: &Path) -> R<()> {
    let mut z = zip::ZipArchive::new(File::open(zip).map_err(|e| e.to_string())?)
        .map_err(|e| format!("el zip de la versión nueva está dañado ({e})"))?;
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let r = (|| {
        for p in PROGRAMAS {
            let mut e = z
                .by_name(p)
                .map_err(|_| format!("el zip de la versión nueva no trae {p}: se descarta"))?;
            if !e.is_file() || e.size() > TOPE_ZIP {
                return Err(format!("el zip de la versión nueva trae un {p} raro"));
            }
            let parte = dir.join(format!("{p}.parte"));
            let mut f = File::create(&parte).map_err(|e| e.to_string())?;
            io::copy(&mut (&mut e).take(TOPE_ZIP), &mut f).map_err(|e| e.to_string())?;
            f.sync_all().map_err(|e| e.to_string())?;
            drop(f);
            fs::rename(&parte, dir.join(p)).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    if r.is_err() {
        let _ = fs::remove_dir_all(dir);
    }
    r
}

// ---------------------------------------------------------------- poner la versión nueva

/// Un nombre libre para apartar el programa en uso (`BuildDesk.exe.viejo`; si ese sigue tomado por un proceso viejo,
/// `BuildDesk.exe.2.viejo`…). 0.4.3: nunca uno de `evitar` (los programas de antes, al volver a ellos).
fn apartado(programa: &Path, p: &str, evitar: &[PathBuf]) -> PathBuf {
    for n in 1..100 {
        let nombre = if n == 1 {
            format!("{p}{VIEJO}")
        } else {
            format!("{p}.{n}{VIEJO}")
        };
        let ruta = programa.join(nombre);
        if evitar.contains(&ruta) {
            continue;
        }
        if !ruta.exists() || fs::remove_file(&ruta).is_ok() {
            return ruta;
        }
    }
    programa.join(format!("{p}.{}{VIEJO}", std::process::id()))
}

/// Pone los programas de `nuevos` en `programa`. Si algo falla, todo queda como estaba. 0.4.3: devuelve dónde
/// quedaron los de antes (los `.viejo`), para volver a ellos si la nueva no abre.
pub fn poner(programa: &Path, nuevos: &Path) -> io::Result<Vec<PathBuf>> {
    poner_con(programa, nuevos, &mut |_: &str| -> io::Result<()> {
        Ok(())
    })
}

/// 0.4.3: [`poner`] desde dos archivos sueltos (`origenes`, en el orden de [`PROGRAMAS`]): así se vuelve a los de antes.
pub fn poner_desde(programa: &Path, origenes: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    poner_origenes(programa, origenes, &mut |_: &str| -> io::Result<()> {
        Ok(())
    })
}

/// [`poner`], con `paso` antes de cada paso (las pruebas lo hacen fallar en cada uno).
fn poner_con(
    programa: &Path,
    nuevos: &Path,
    paso: &mut dyn FnMut(&str) -> io::Result<()>,
) -> io::Result<Vec<PathBuf>> {
    poner_origenes(programa, &PROGRAMAS.map(|p| nuevos.join(p)), paso)
}

fn poner_origenes(
    programa: &Path,
    origenes: &[PathBuf],
    paso: &mut dyn FnMut(&str) -> io::Result<()>,
) -> io::Result<Vec<PathBuf>> {
    if origenes.len() != PROGRAMAS.len() {
        return Err(io::Error::other("faltan programas"));
    }
    let (mut copiados, mut apartados, mut puestos) = (Vec::new(), Vec::new(), Vec::new());
    let r = pasos(
        programa,
        origenes,
        paso,
        &mut copiados,
        &mut apartados,
        &mut puestos,
    );
    if let Err(e) = r {
        // Vuelta atrás, en orden inverso.
        for p in &puestos {
            let _ = fs::remove_file(p);
        }
        for (actual, viejo) in apartados.iter().rev() {
            if let Err(e) = fs::rename(viejo, actual) {
                anotar(&format!(
                    "Actualizar: no se pudo devolver {} a su sitio ({e}); quedó como {}.",
                    actual.display(),
                    viejo.display()
                ));
            }
        }
        for c in &copiados {
            let _ = fs::remove_file(c);
        }
        return Err(e);
    }
    Ok(apartados.into_iter().map(|(_, viejo)| viejo).collect())
}

fn pasos(
    programa: &Path,
    origenes: &[PathBuf],
    paso: &mut dyn FnMut(&str) -> io::Result<()>,
    copiados: &mut Vec<PathBuf>,
    apartados: &mut Vec<(PathBuf, PathBuf)>,
    puestos: &mut Vec<PathBuf>,
) -> io::Result<()> {
    // 1. Los nuevos, al lado, como `.nuevo` (si falla aquí, no se tocó nada).
    for (p, origen) in PROGRAMAS.iter().zip(origenes) {
        paso(&format!("copiar {p}"))?;
        let destino = programa.join(format!("{p}{NUEVO}"));
        fs::copy(origen, &destino)?;
        copiados.push(destino);
    }
    // 2. Los de ahora, apartados como `.viejo` (Windows deja cambiarle el nombre a un .exe abierto).
    for p in PROGRAMAS {
        let actual = programa.join(p);
        if !actual.exists() {
            continue;
        }
        paso(&format!("apartar {p}"))?;
        let viejo = apartado(programa, p, origenes);
        fs::rename(&actual, &viejo)?;
        apartados.push((actual, viejo));
    }
    // 3. Los nuevos, en su sitio.
    for p in PROGRAMAS {
        paso(&format!("poner {p}"))?;
        let destino = programa.join(p);
        fs::rename(programa.join(format!("{p}{NUEVO}")), &destino)?;
        puestos.push(destino);
    }
    Ok(())
}

/// Al abrir: los programas viejos de la actualización anterior (y lo que quedó a medias) se borran. Si uno sigue
/// abierto (el conector de Claude Desktop de antes), se deja para la próxima vez.
pub fn borrar_viejos(programa: &Path) -> usize {
    let Ok(entradas) = fs::read_dir(programa) else {
        return 0;
    };
    let mut borrados = 0;
    for e in entradas.flatten() {
        let nombre = e.file_name().to_string_lossy().to_string();
        let de_builddesk = PROGRAMAS.iter().any(|p| nombre.starts_with(p));
        if de_builddesk
            && (nombre.ends_with(VIEJO) || nombre.ends_with(NUEVO))
            && fs::remove_file(e.path()).is_ok()
        {
            borrados += 1;
        }
    }
    borrados
}

/// N.º 774: ¿quedó el conector de antes (`builddesk-consola.exe…viejo`) sin poder borrarse? Es que Claude Desktop lo
/// tiene abierto: sigue usando el de antes hasta que se reinicie.
pub fn queda_conector_viejo(programa: &Path) -> bool {
    fs::read_dir(programa).is_ok_and(|entradas| {
        entradas.flatten().any(|e| {
            let nombre = e.file_name().to_string_lossy().to_string();
            nombre.starts_with(PROGRAMAS[1]) && nombre.ends_with(VIEJO)
        })
    })
}

/// Borra lo de la versión anterior y anota si el conector de antes sigue abierto (para la franja de arriba).
fn limpiar_viejos() {
    let Some(p) = PROGRAMA.as_deref() else {
        return;
    };
    // Mientras se pone una versión, sus `.viejo` y `.nuevo` son parte del cambio: no se tocan. 0.4.3: tampoco mientras
    // la versión nueva está a prueba (son la vuelta atrás).
    if CERRANDO.load(Ordering::SeqCst) || prueba::en_prueba() {
        return;
    }
    let n = borrar_viejos(p);
    if n > 0 {
        anotar(&format!(
            "Actualizar: se borraron {n} programa(s) de la versión anterior."
        ));
    }
    let queda = queda_conector_viejo(p);
    let mut v = vista();
    if queda && !v.conector_viejo {
        anotar(
            "Actualizar: Claude Desktop sigue con el conector de antes (no se pudo borrar): se pide reiniciarlo.",
        );
    }
    v.conector_viejo = queda;
}

/// ¿La cola de envío está mandando algo o tiene un «¿Salió?» sin responder? (`Some("enviando")` o `Some("dudoso")`)
pub async fn envio_ocupado(d: &Datos) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT estado FROM envio_cola WHERE organizacion_id = ? AND estado IN ('enviando', 'dudoso')
         ORDER BY estado = 'enviando' DESC LIMIT 1",
    )
    .bind(&d.config.organizacion.id)
    .fetch_optional(&d.pool)
    .await
}

fn por_que_espera(estado: &str) -> String {
    if estado == "enviando" {
        "se está enviando un mensaje de la cola".into()
    } else {
        "hay un «¿Salió?» sin responder en Sistema › Envío".into()
    }
}

// ---------------------------------------------------------------- el estado en la app

/// Lo que muestra Sistema › General › Actualizaciones (y el aviso de versión nueva).
#[derive(Debug, Clone, Default, Serialize)]
pub struct Vista {
    pub instalada: String,
    pub modo: String,
    /// Cuándo se revisó por última vez (hora de este PC).
    pub revisada: Option<String>,
    /// Cómo salió: «Al día», o el porqué si no se pudo.
    pub resultado: Option<String>,
    pub fallo: bool,
    pub revisando: bool,
    /// Lo que está bajado y esperando.
    pub lista: Option<Lista>,
    /// Por qué no se puso al cerrar la última vez (la cola de envío).
    pub espera: Option<String>,
    /// Sin llave pública: esta copia no se actualiza sola.
    pub sin_llave: bool,
    /// N.º 774: Claude Desktop sigue con el conector de antes (hay que reiniciarlo).
    pub conector_viejo: bool,
    // ---- 0.4.3 actualizar
    /// Mostrar en Hoy «BuildDesk se actualizó a la X» (hasta que toque «Entendido»).
    pub cambios: bool,
    /// Lo que trajo la versión instalada (las notas de `latest.json` o de su fila del 00-LEEME).
    pub notas: String,
    /// «La versión X no abrió bien en este PC; volvimos a la Y…» (hasta «Entendido»).
    pub volvimos: Option<String>,
    // ---- fin 0.4.3 actualizar
}

#[derive(Default)]
pub struct Estado {
    vista: Mutex<Vista>,
    buscar: tokio::sync::Notify,
    revisando: tokio::sync::Mutex<()>,
}

pub static ESTADO: LazyLock<Estado> = LazyLock::new(Estado::default);
/// El usuario tocó «Actualizar»: se pone aunque el modo sea «avisar» y se vuelve a abrir BuildDesk.
static PEDIDO: AtomicBool = AtomicBool::new(false);
/// N.º 772: el valor de «reabrir sin pedir la clave» que lleva el BuildDesk que se reabre (en su variable).
static REABRIR_CON: Mutex<Option<String>> = Mutex::new(None);
/// BuildDesk se está cerrando: una revisión que termina ahora no borra lo que se va a poner.
static CERRANDO: AtomicBool = AtomicBool::new(false);
/// La carpeta del programa, leída al abrir (antes de cambiar el nombre de nada).
static PROGRAMA: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
});

fn vista() -> std::sync::MutexGuard<'static, Vista> {
    ESTADO.vista.lock().unwrap_or_else(|x| x.into_inner())
}

/// Para la pantalla: cómo va, con el modo como está en config.toml.
pub fn estado(d: &Datos) -> Vista {
    let mut v = vista().clone();
    v.instalada = prueba::version();
    v.modo = d.config.actualizar_actual().modo;
    v.sin_llave = llave().is_none();
    // ---- 0.4.3 actualizar
    let m = prueba::leer(d.carpeta.raiz());
    v.cambios = m.entendida.as_deref() != Some(v.instalada.as_str());
    v.notas = prueba::notas_de(&m, &v.instalada);
    v.volvimos = m.volvimos;
    // ---- fin 0.4.3 actualizar
    v
}

/// 0.4.3: «Entendido» en la tarjeta de Hoy (`cambios`: no vuelve a salir para esta versión) o en el aviso de la vuelta
/// atrás (`volvimos`).
pub fn entendido(d: &Datos, que: &str) -> R<()> {
    let version = prueba::version();
    match que {
        "cambios" => prueba::cambiar(d.carpeta.raiz(), |m| m.entendida = Some(version)),
        "volvimos" => prueba::cambiar(d.carpeta.raiz(), |m| m.volvimos = None),
        _ => return Err("No sé qué cerrar.".into()),
    }
    Ok(())
}

/// «Buscar ahora».
pub fn buscar_ahora() {
    ESTADO.buscar.notify_one();
}

/// Sistema: el modo, sin reabrir BuildDesk.
pub fn guardar_modo(d: &Datos, modo: &str) -> R<()> {
    nucleo::config::Config::guardar_actualizar(&d.carpeta.config(), modo).map_err(|e| e.to_string())
}

/// Corre mientras BuildDesk está abierto: borra lo viejo, revisa a los 2 minutos y luego cada 6 horas (o al tocar
/// «Buscar ahora»).
pub async fn vigilar(app: tauri::AppHandle, d: Datos) {
    limpiar_viejos();
    let _ = app.emit("actualizacion", ());
    tokio::select! {
        _ = tokio::time::sleep(PRIMERA) => {}
        _ = ESTADO.buscar.notified() => {}
    }
    loop {
        una_vez(&app, &d).await;
        tokio::select! {
            _ = tokio::time::sleep(CADA) => {}
            _ = ESTADO.buscar.notified() => {}
        }
    }
}

async fn una_vez(app: &tauri::AppHandle, d: &Datos) {
    let Ok(_uno) = ESTADO.revisando.try_lock() else {
        return;
    };
    // Lo de la versión anterior que no se pudo borrar al abrir (el conector de antes), otra vez.
    limpiar_viejos();
    let ahora = || chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    let Some(llave) = llave() else {
        let mut v = vista();
        v.revisada = Some(ahora());
        v.resultado = Some("Esta copia de BuildDesk no tiene la llave de las actualizaciones: no se actualiza sola.".into());
        v.fallo = true;
        return;
    };
    vista().revisando = true;
    let _ = app.emit("actualizacion", ());
    let descartada = prueba::leer(d.carpeta.raiz()).descartada;
    let r = match cliente() {
        Ok(c) => {
            revisar(
                &c,
                &base(),
                &llave,
                &prueba::version(),
                &d.carpeta.temporal().join("actualizar"),
                descartada.as_deref(),
            )
            .await
        }
        Err(e) => Err(e),
    };
    {
        let mut v = vista();
        v.revisando = false;
        v.revisada = Some(ahora());
        match r {
            Ok(Revisado::AlDia(publicada)) => {
                tracing::info!("Actualizar: al día (la publicada es la {publicada}).");
                v.resultado = Some("BuildDesk está al día.".into());
                v.fallo = false;
            }
            Ok(Revisado::Lista(l)) => {
                if v.lista.as_ref().map(|x| &x.version) != Some(&l.version) {
                    anotar(&format!(
                        "Actualizar: la versión {} está bajada y revisada (firma y sha256).",
                        l.version
                    ));
                }
                v.resultado = Some(format!("La versión {} está lista.", l.version));
                v.fallo = false;
                v.lista = Some(l);
            }
            Ok(Revisado::Descartada(version)) => {
                v.resultado = Some(format!(
                    "La versión {version} no abrió bien en este PC: no se vuelve a poner sola; se espera una más nueva."
                ));
                v.fallo = false;
                v.lista = None;
            }
            Err(e) => {
                // Sin internet, repositorio privado, firma mala…: una línea y se intenta la próxima vez.
                anotar(&format!("Actualizar: no se pudo revisar: {e}."));
                v.resultado = Some(format!("No se pudo revisar: {e}."));
                v.fallo = true;
            }
        }
    }
    let _ = app.emit("actualizacion", ());
}

/// Lo que se va a poner al cerrar.
pub struct AlCerrar {
    lista: Lista,
    carpeta: nucleo::carpeta::Carpeta,
    desde: SystemTime,
    reabrir: bool,
}

/// Antes de detener el servicio (con la base todavía abierta): ¿se pone una versión nueva al cerrar? Sí si hay una
/// lista, el modo es «solo» (o el usuario tocó «Actualizar») y la cola de envío no está ocupada.
pub async fn antes_de_cerrar(d: Option<&Datos>) -> Option<AlCerrar> {
    let lista = vista().lista.clone();
    let r = decidir(lista, d?, PEDIDO.load(Ordering::SeqCst)).await;
    if r.is_some() {
        CERRANDO.store(true, Ordering::SeqCst);
    }
    r
}

async fn decidir(lista: Option<Lista>, d: &Datos, pedido: bool) -> Option<AlCerrar> {
    let lista = lista?;
    if !pedido && d.config.actualizar_actual().modo != "solo" {
        return None;
    }
    match envio_ocupado(d).await {
        Ok(None) => {}
        Ok(Some(estado)) => {
            let porque = por_que_espera(&estado);
            anotar(&format!(
                "Actualizar: la versión {} no se pone todavía: {porque}. Se pone la próxima vez que cierre.",
                lista.version
            ));
            vista().espera = Some(porque);
            return None;
        }
        Err(e) => {
            anotar(&format!(
                "Actualizar: no se pudo mirar la cola de envío ({e}); se pone la próxima vez."
            ));
            return None;
        }
    }
    Some(AlCerrar {
        lista,
        carpeta: d.carpeta.clone(),
        desde: SystemTime::now(),
        reabrir: pedido,
    })
}

/// ¿Quedó un respaldo de la base hecho después de `desde`? (el final del servicio, `nucleo::respaldo`)
fn respaldo_desde(carpeta: &nucleo::carpeta::Carpeta, desde: SystemTime) -> bool {
    let dias = [
        chrono::Local::now().date_naive(),
        chrono::DateTime::<chrono::Local>::from(desde).date_naive(),
    ];
    dias.iter().any(|dia| {
        nucleo::respaldo::existe(carpeta, *dia)
            && fs::metadata(
                carpeta
                    .respaldos()
                    .join(dia.format("%Y-%m-%d").to_string())
                    .join("tablero.db"),
            )
            .and_then(|m| m.modified())
            .is_ok_and(|t| t >= desde - Duration::from_secs(2))
    })
}

/// Con el servicio ya detenido: pone la versión nueva (solo si el servicio se cerró bien y dejó su respaldo) y, si el
/// usuario tocó «Actualizar», vuelve a abrir BuildDesk.
pub fn al_cerrar(a: Option<AlCerrar>, cerrado_bien: bool) {
    let Some(programa) = PROGRAMA.as_deref() else {
        return;
    };
    let Some(a) = a else {
        // N.º 773: el usuario tocó «Actualizar» pero al cerrar ya no tocaba ponerla (la cola empezó a enviar, o no se
        // pudo mirar): igual se vuelve a abrir, con la versión de antes. BuildDesk nunca queda cerrado tras «Actualizar».
        if hay_que_reabrir(None, PEDIDO.load(Ordering::SeqCst)) {
            anotar(
                "Actualizar: la versión nueva no se puso esta vez; se vuelve a abrir la de antes.",
            );
            reabrir(programa);
        }
        return;
    };
    let puesta = if !cerrado_bien {
        anotar(
            "Actualizar: el servicio no se cerró bien; la versión nueva se pone la próxima vez.",
        );
        false
    } else if !respaldo_desde(&a.carpeta, a.desde) {
        anotar(
            "Actualizar: no quedó el respaldo del cierre; la versión nueva se pone la próxima vez.",
        );
        false
    } else {
        match poner(programa, &a.lista.carpeta) {
            // ---- 0.4.3 actualizar: ¿arranca en este PC? Si no, vuelven los de antes en este mismo cierre.
            Ok(viejos) => match prueba::probar(programa) {
                Ok(()) => {
                    prueba::empezar(a.carpeta.raiz(), &a.lista.version, &a.lista.notas, &viejos);
                    anotar(&format!(
                        "Actualizar: se puso la versión {}; queda a prueba (los programas de antes se guardan hasta \
                         que abra bien).",
                        a.lista.version
                    ));
                    true
                }
                Err(e) => {
                    prueba::volver_ya(a.carpeta.raiz(), programa, &a.lista.version, &viejos, &e);
                    false
                }
            },
            // ---- fin 0.4.3 actualizar
            Err(e) => {
                anotar(&format!(
                    "Actualizar: no se pudo poner la versión {} ({e}); BuildDesk sigue con la de antes.",
                    a.lista.version
                ));
                false
            }
        }
    };
    if puesta {
        let _ = fs::remove_dir_all(a.carpeta.temporal().join("actualizar"));
    }
    if hay_que_reabrir(Some(&a), PEDIDO.load(Ordering::SeqCst)) {
        // Solo en la copia de pruebas: el que se reabre dice ser la versión que quedó puesta.
        if cfg!(debug_assertions) && puesta {
            *VERSION_REABRIR.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(a.lista.version.clone());
        }
        reabrir(programa);
    }
}

/// Solo en la copia de pruebas (debug): la versión que dice ser el BuildDesk que se reabre.
static VERSION_REABRIR: Mutex<Option<String>> = Mutex::new(None);

/// ¿Se vuelve a abrir BuildDesk al terminar de cerrar? Sí siempre que el usuario tocó «Actualizar» (`pedido`), se
/// haya podido poner la versión nueva o no (n.º 773); al cerrar la ventana sin tocarlo, no.
fn hay_que_reabrir(a: Option<&AlCerrar>, pedido: bool) -> bool {
    a.map_or(pedido, |a| a.reabrir || pedido)
}

/// Vuelve a abrir BuildDesk (el nuevo, o el de antes si no se pudo poner), sin ventana de cmd. El nuevo espera a que
/// este suelte la carpeta de datos.
fn reabrir(programa: &Path) {
    let mut orden = std::process::Command::new(programa.join("BuildDesk.exe"));
    // N.º 772: solo este BuildDesk lleva el valor para entrar sin volver a pedir la clave.
    if let Some(v) = REABRIR_CON.lock().unwrap_or_else(|e| e.into_inner()).take() {
        orden.env(crate::clave::VARIABLE_REABRIR, v);
    }
    if let Some(v) = VERSION_REABRIR
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
    {
        orden.env(prueba::VERSION_PRUEBA, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        orden.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    if let Err(e) = orden.spawn() {
        anotar(&format!(
            "Actualizar: no se pudo volver a abrir BuildDesk ({e}); ábralo con su acceso."
        ));
    }
}

/// N.º 772: el valor que debe llevar el BuildDesk que se reabre tras «Actualizar» (`None`: sin clave escrita).
pub fn reabrir_con(valor: Option<String>) {
    *REABRIR_CON.lock().unwrap_or_else(|e| e.into_inner()) = valor;
}

/// «Actualizar» (modo «avisar»): revisa que haya una versión lista y que la cola de envío no esté ocupada (si está
/// mandando algo, espera hasta 3 minutos). Si se puede, queda pedido: al cerrar se pone y se vuelve a abrir.
pub async fn pedir_ahora(d: &Datos) -> R<()> {
    if vista().lista.is_none() {
        return Err("No hay una versión nueva lista todavía.".into());
    }
    let empezo = std::time::Instant::now();
    loop {
        match envio_ocupado(d).await.map_err(|e| e.to_string())? {
            None => break,
            Some(e) if e == "enviando" && empezo.elapsed() < Duration::from_secs(180) => {
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Some(e) => {
                return Err(format!(
                    "Todavía no: {}. Vuelva a tocar «Actualizar» cuando termine.",
                    por_que_espera(&e)
                ));
            }
        }
    }
    PEDIDO.store(true, Ordering::SeqCst);
    Ok(())
}

pub mod prueba;

#[cfg(test)]
mod pruebas;
