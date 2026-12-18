//! Versión 3.1: la copia completa del Tablero, para pasarlo a otro PC (o a otra cuenta de Windows) y que quede igual,
//! ya enlazado: un solo archivo `.builddesk` (un zip) con la base (copia al momento con `sqlite3_backup`), config.toml,
//! los archivos del usuario (correos .eml, adjuntos, medios de WhatsApp, listas, carpetas de Claude), las sesiones
//! del motor de WhatsApp tal cual y las claves de los correos descifradas en `claves.json` (decisión del usuario:
//! sin contraseña propia; el archivo se guarda como se guardan las claves). No van los registros, los respaldos,
//! los exportes, los temporales ni el candado.
//!
//! «Cargar una copia completa» se hace en dos partes, para que un corte a mitad nunca deje la carpeta dañada:
//! [`preparar_carga`] arma todo al lado (`datos\copia-temporal\datos`, con las claves cifradas otra vez con DPAPI de
//! este usuario de Windows) y al final deja la marca `datos\copia-cargar.json`; [`terminar_pendiente`] (al abrir la
//! carpeta, antes de que nadie abra la base) aparta lo de antes en `respaldos\antes-de-cargar-copia-<fecha>` y pone lo
//! de la copia. Si se corta, la próxima vez que se abra sigue donde iba.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Local, SecondsFormat, Utc};
use nucleo::base;
use nucleo::carpeta::Carpeta;
use nucleo::config::Config;
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// La extensión del archivo de la copia (versión 3.2: `.builddesk`).
pub const EXTENSION: &str = "builddesk";
/// La de las copias hechas antes de la versión 3.2: se siguen pudiendo cargar (el contenido es el mismo).
pub const EXTENSION_VIEJA: &str = "tablero";
/// Lo que dice qué trae la copia (de qué versión es, cuántos correos y chats…).
const MANIFIESTO: &str = "tablero-copia.json";
/// Las claves de los correos (y la del cable), descifradas: `{ "correo-…": "…" }`.
const CLAVES: &str = "claves.json";
/// Dentro del zip, todo lo de la carpeta de datos va bajo esta carpeta.
const DATOS: &str = "datos";
/// Carpeta de trabajo (dentro de la de datos): la base y las sesiones al momento al exportar, y la copia armada al
/// cargar.
const TEMPORAL: &str = "copia-temporal";
/// La copia armada está completa y espera a ponerse en su lugar.
const MARCA: &str = "copia-cargar.json";
/// Donde queda lo que había antes de cargar una copia (dentro de `respaldos\`).
pub const APARTE: &str = "antes-de-cargar-copia-";
const FORMATO: u32 = 1;
/// Los archivos de la base: al poner una copia se mueven primero, para que si otro programa los tiene abiertos no se
/// mueva nada.
const BASE: [&str; 3] = ["tablero.db", "tablero.db-wal", "tablero.db-shm"];
/// Lo que se dice si otro programa tiene abierto un archivo del Tablero al poner la copia.
pub const ABIERTO: &str = "No se pudo poner la copia porque otro programa tiene abierto un archivo de BuildDesk. \
     Cierre Claude (y la terminal de Claude) y los archivos de BuildDesk que tenga abiertos, y vuelva a abrir BuildDesk.";

/// Lo de la carpeta de datos que se queda donde está: ni sale en la copia ni se cambia al cargar una. Todo lo que la
/// copia arma de paso va dentro de la carpeta de datos ([`TEMPORAL`]), nunca en la carpeta temporal de Windows.
const SE_QUEDAN: &[&str] = &[
    // Los temporales propios del Tablero (nada va a la carpeta temporal de Windows).
    "temporal",
    "registro",
    "respaldos",
    "exportes",
    "servicio.candado",
    TEMPORAL,
    MARCA,
];

/// Lo que no sale en la copia (además de [`SE_QUEDAN`]) o sale aparte: las claves van descifradas en `claves.json`;
/// la base, config.toml y las sesiones, al final y con el servicio quieto; `claude-terminal` lo arma el Tablero cada
/// vez (con rutas de este PC); `vacuum-into.db` es un resto viejo.
const APARTE_DE_LOS_ARCHIVOS: &[&str] = &[
    "claves",
    "tablero.db",
    "tablero.db-wal",
    "tablero.db-shm",
    "config.toml",
    "claude-terminal",
    // N.º 470: los permisos de cada conversación, con rutas de este PC (se escriben en cada pregunta).
    crate::asistente::programa::CARPETA_PERMISOS,
    "vacuum-into.db",
];

/// Archivos a medias de cualquier parte del Tablero (se escriben aparte y luego se cambian de nombre).
const A_MEDIAS: &[&str] = &[
    ".nuevo",
    ".copiando",
    ".parcial",
    ".tmp",
    ".recuperando",
    "-journal",
];

/// Lo que ya viene comprimido: se guarda tal cual (comprimirlo otra vez solo gasta tiempo).
const YA_COMPRIMIDOS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "heic", "mp4", "m4v", "mov", "3gp", "avi", "mkv", "ogg",
    "opus", "mp3", "m4a", "aac", "amr", "zip", "rar", "7z", "gz", "pdf", "docx", "xlsx", "pptx",
    "odt", "ods",
];

/// Cómo va la copia, para la pantalla (la consulta cada medio segundo).
#[derive(Default)]
pub struct Avance {
    fase: Mutex<String>,
    hecho: AtomicU64,
    total: AtomicU64,
    /// Se cerró el Tablero a mitad de la copia: se deja sin terminar (y sin el archivo a medias).
    cancelada: AtomicBool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct VistaAvance {
    pub fase: String,
    pub hecho: u64,
    pub total: u64,
}

impl Avance {
    pub fn vista(&self) -> VistaAvance {
        VistaAvance {
            fase: self.fase.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            hecho: self.hecho.load(Ordering::Relaxed),
            total: self.total.load(Ordering::Relaxed),
        }
    }

    fn fase(&self, texto: &str) {
        *self.fase.lock().unwrap_or_else(|e| e.into_inner()) = texto.to_string();
    }

    fn empezar(&self, texto: &str, total: u64) {
        self.fase(texto);
        self.hecho.store(0, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
    }

    fn sumar(&self, n: u64) {
        self.hecho.fetch_add(n, Ordering::Relaxed);
    }

    /// Deja la copia sin terminar en cuanto pueda (entre un trozo y otro de lo que copia): borra lo que iba haciendo.
    pub fn cancelar(&self) {
        self.cancelada.store(true, Ordering::SeqCst);
    }
}

/// Lo que dice el archivo de la copia sobre sí mismo.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Manifiesto {
    pub formato: u32,
    /// La versión del Tablero que la hizo.
    pub programa: String,
    /// Cuándo (UTC, ISO 8601).
    pub fecha: String,
    /// Las migraciones de su base: número y huella (para no cargar una de una versión más nueva).
    pub migraciones: Vec<(i64, String)>,
    pub correos: i64,
    pub cuentas_correo: i64,
    pub chats: i64,
    pub mensajes: i64,
    pub numeros_whatsapp: i64,
    /// Sesiones del motor de WhatsApp que van en la copia (números vinculados).
    pub sesiones: usize,
    /// Claves que van en la copia.
    pub claves: usize,
    /// Claves que no se pudieron sacar (guardadas desde otra cuenta de Windows): esas cuentas piden volver a entrar.
    pub sin_clave: Vec<String>,
    pub archivos: u64,
    /// Lo que ocupa todo, sin comprimir.
    pub bytes: u64,
}

/// Lo que quedó al exportar.
#[derive(Debug, Clone, Serialize)]
pub struct Exportada {
    pub archivo: String,
    /// Lo que ocupa el archivo de la copia.
    pub tamano: u64,
    #[serde(flatten)]
    pub manifiesto: Manifiesto,
}

fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9).replace('.', ",")
}

fn a_medias(nombre: &str) -> bool {
    A_MEDIAS.iter().any(|s| nombre.ends_with(s))
}

/// ¿Esta ruta (relativa a la carpeta de datos, con `/`) sale con los archivos? Las de [`APARTE_DE_LOS_ARCHIVOS`] y
/// las sesiones salen aparte; los ajustes de las carpetas de Claude los vuelve a escribir el Tablero (llevan rutas de
/// este PC y permisos que dependen de ellas).
fn va_con_los_archivos(rel: &str) -> bool {
    let primera = rel.split('/').next().unwrap_or("");
    let nombre = rel.rsplit('/').next().unwrap_or("");
    if SE_QUEDAN.contains(&primera) || APARTE_DE_LOS_ARCHIVOS.contains(&primera) || a_medias(nombre)
    {
        return false;
    }
    // Versión 3.3 (n.º 392): las fotos de perfil no van; se vuelven a bajar solas. `.conector-viejo`: la copia que
    // hacía del conector viejo (borrado en la 0.3.9) por si quedó en el PC de alguien; no va.
    if rel == "whatsapp/motor"
        || rel.starts_with("whatsapp/motor/")
        || rel.starts_with("whatsapp/.conector-viejo")
        || rel == "whatsapp/fotos"
        || rel.starts_with("whatsapp/fotos/")
    {
        return false;
    }
    let partes: Vec<&str> = rel.split('/').collect();
    !(partes.len() == 4
        && partes[0] == "claude-fijas"
        && partes[2] == ".claude"
        && partes[3] == "settings.json")
}

/// Los archivos de `dir` (con su ruta relativa a `raiz`, con `/`) que cumplen `sirve`.
fn recorrer(
    raiz: &Path,
    dir: &Path,
    sirve: &dyn Fn(&str) -> bool,
    lista: &mut Vec<(PathBuf, String, u64)>,
) -> Result<()> {
    let Ok(entradas) = fs::read_dir(dir) else {
        return Ok(());
    };
    for e in entradas.flatten() {
        let ruta = e.path();
        let rel = ruta
            .strip_prefix(raiz)
            .unwrap_or(&ruta)
            .components()
            .filter_map(|c| match c {
                Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/");
        if !sirve(&rel) {
            continue;
        }
        let tipo = e
            .file_type()
            .with_context(|| format!("al leer {}", ruta.display()))?;
        if tipo.is_dir() {
            recorrer(raiz, &ruta, sirve, lista)?;
        } else if tipo.is_file() {
            let largo = e.metadata().map(|m| m.len()).unwrap_or(0);
            lista.push((ruta, rel, largo));
        }
    }
    Ok(())
}

fn opciones(rel: &str, largo: u64) -> SimpleFileOptions {
    let ext = rel.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let metodo = if YA_COMPRIMIDOS.contains(&ext.as_str()) {
        CompressionMethod::Stored
    } else {
        CompressionMethod::Deflated
    };
    SimpleFileOptions::default()
        .compression_method(metodo)
        .large_file(largo >= u32::MAX as u64 / 2)
}

/// Copia de `de` a `a` contando lo copiado en el avance.
fn copiar_contando(
    de: &mut impl Read,
    a: &mut impl Write,
    avance: &Avance,
) -> std::io::Result<u64> {
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0;
    loop {
        if avance.cancelada.load(Ordering::SeqCst) {
            return Err(std::io::Error::other(
                "se cerró BuildDesk: la copia se dejó sin terminar",
            ));
        }
        let n = de.read(&mut buf)?;
        if n == 0 {
            return Ok(total);
        }
        a.write_all(&buf[..n])?;
        avance.sumar(n as u64);
        total += n as u64;
    }
}

type Escritor = ZipWriter<BufWriter<File>>;

fn agregar_archivo(
    zip: &mut Escritor,
    origen: &Path,
    nombre: &str,
    largo: u64,
    avance: &Avance,
) -> Result<()> {
    let mut f = File::open(origen).with_context(|| format!("al abrir {}", origen.display()))?;
    zip.start_file(nombre, opciones(nombre, largo))?;
    copiar_contando(&mut f, zip, avance)
        .with_context(|| format!("al copiar {}", origen.display()))?;
    Ok(())
}

fn agregar_texto(zip: &mut Escritor, nombre: &str, texto: &[u8]) -> Result<()> {
    zip.start_file(nombre, SimpleFileOptions::default())?;
    zip.write_all(texto)?;
    Ok(())
}

fn largo(ruta: &Path) -> u64 {
    fs::metadata(ruta).map(|m| m.len()).unwrap_or(0)
}

/// Exporta todo a `destino` (un archivo `.builddesk`). Primero copia los archivos con el servicio andando; después
/// llama a `quieto` (la app pone el servicio en pausa: el motor de WhatsApp guarda su sesión; al terminar lo vuelve a
/// arrancar sin cerrar el Tablero) y copia la base al momento, config.toml, las claves, las sesiones y los archivos
/// que llegaron mientras tanto. Si falla, no queda ningún archivo a medias en `destino`.
pub async fn exportar<F, Fut>(
    carpeta: &Carpeta,
    destino: &Path,
    avance: Arc<Avance>,
    quieto: F,
) -> Result<Exportada>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = ()>,
{
    avance.cancelada.store(false, Ordering::SeqCst);
    let destino = revisar_destino(carpeta, destino)?;
    let parcial = destino.with_extension(format!("{EXTENSION}.parcial"));
    if carpeta.raiz().join(MARCA).exists() {
        bail!(
            "hay una copia lista para cargarse: cierre BuildDesk y vuelva a abrirlo antes de exportar"
        );
    }
    let temporal = carpeta.raiz().join(TEMPORAL);
    let _ = fs::remove_dir_all(&temporal);
    // Lo que ocupa todo, sin comprimir: tiene que caber en el disco de destino.
    let raiz = carpeta.raiz().to_path_buf();
    let mut archivos = Vec::new();
    recorrer(&raiz, &raiz, &va_con_los_archivos, &mut archivos)?;
    let sesiones = sesiones_de(carpeta);
    let base = largo(&carpeta.base()) + largo(&carpeta.base().with_extension("db-wal"));
    let total: u64 = archivos.iter().map(|a| a.2).sum::<u64>()
        + base
        + sesiones.iter().map(|s| largo(s)).sum::<u64>();
    cabe(&destino, total + 64 * 1024 * 1024, "la copia")?;
    cabe(
        carpeta.raiz(),
        base + 512 * 1024 * 1024,
        "la copia de la base (un momento, en la carpeta de datos)",
    )?;

    // 1. Los archivos, con el servicio andando (lo que llegue mientras tanto se agrega al final).
    avance.empezar(
        "Copiando los correos, adjuntos y archivos de WhatsApp…",
        total,
    );
    let a = avance.clone();
    let p = parcial.clone();
    let hecho = tokio::task::spawn_blocking(move || -> Result<(Escritor, BTreeSet<String>)> {
        let f = File::create(&p).with_context(|| format!("no se pudo crear {}", p.display()))?;
        let mut zip = ZipWriter::new(BufWriter::new(f));
        let mut puestos = BTreeSet::new();
        for (ruta, rel, largo) in archivos {
            let nombre = format!("{DATOS}/{rel}");
            // Un archivo que se borró mientras tanto (un correo borrado) ya no hace falta.
            if !ruta.is_file() {
                continue;
            }
            agregar_archivo(&mut zip, &ruta, &nombre, largo, &a)?;
            puestos.insert(rel);
        }
        Ok((zip, puestos))
    })
    .await?;
    let (zip, puestos) = match hecho {
        Ok(h) => h,
        Err(e) => {
            let _ = fs::remove_file(&parcial);
            return Err(e);
        }
    };

    // 2. Con el servicio quieto: la base, las sesiones, las claves y config.toml, al mismo momento.
    avance.fase("Terminando la copia: BuildDesk deja de traer correo y WhatsApp un momento…");
    quieto().await;
    let r = terminar_exportar(carpeta, zip, puestos, &destino, &parcial, avance).await;
    let _ = fs::remove_dir_all(&temporal);
    if r.is_err() {
        let _ = fs::remove_file(&parcial);
    }
    r
}

/// El destino: completo, fuera de la carpeta de datos, en una carpeta que existe, y con la extensión `.builddesk`.
fn revisar_destino(carpeta: &Carpeta, destino: &Path) -> Result<PathBuf> {
    if !destino.is_absolute() {
        bail!("escoja dónde guardar la copia (una carpeta completa, por ejemplo E:\\Copias)");
    }
    let destino = if destino
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
    {
        destino.to_path_buf()
    } else {
        let mut d = destino.as_os_str().to_owned();
        d.push(format!(".{EXTENSION}"));
        PathBuf::from(d)
    };
    if destino.starts_with(carpeta.raiz()) {
        bail!(
            "guarde la copia fuera de la carpeta de datos de BuildDesk (por ejemplo en una memoria USB o un disco externo)"
        );
    }
    // Versión 3.6 (n.º 406): ni en OneDrive ni en Dropbox (la subirían a internet con la base y las claves).
    nucleo::carpeta::revisar_copia_no_sincronizada(&destino).map_err(anyhow::Error::msg)?;
    if !destino.parent().is_some_and(Path::is_dir) {
        bail!(
            "la carpeta {} no existe o no está conectada",
            destino.parent().unwrap_or(Path::new("")).display()
        );
    }
    Ok(destino)
}

/// ¿Caben `bytes` en el disco de `ruta`? (si no se puede saber, se intenta igual)
fn cabe(ruta: &Path, bytes: u64, que: &str) -> Result<()> {
    if let Some((libre, _)) = nucleo::disco::espacio(ruta)
        && libre < bytes
    {
        bail!(
            "no hay espacio para {que}: necesita {} y en ese disco quedan {} libres",
            gb(bytes),
            gb(libre)
        );
    }
    Ok(())
}

/// Los archivos de las sesiones del motor de WhatsApp (uno por número).
fn sesiones_de(carpeta: &Carpeta) -> Vec<PathBuf> {
    let dir = carpeta.raiz().join("whatsapp").join("motor");
    let Ok(entradas) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = entradas
        .flatten()
        .map(|e| e.path())
        .filter(|r| r.is_file() && r.extension().is_some_and(|e| e == "db"))
        .collect();
    v.sort();
    v
}

/// Las claves guardadas (nombre y texto). Las que guardó otra cuenta de Windows no se pueden abrir aquí: van aparte.
#[cfg(windows)]
fn claves_de(carpeta: &Carpeta) -> (BTreeMap<String, String>, Vec<String>) {
    let mut claves = BTreeMap::new();
    let mut sin = Vec::new();
    let Ok(entradas) = fs::read_dir(carpeta.claves()) else {
        return (claves, sin);
    };
    for e in entradas.flatten() {
        let nombre = e.file_name().to_string_lossy().into_owned();
        let Some(clave) = nombre.strip_suffix(".bin") else {
            continue;
        };
        match nucleo::claves::leer(carpeta, clave) {
            Ok(texto) => {
                claves.insert(clave.to_string(), texto);
            }
            Err(e) => {
                tracing::warn!("Copia completa: la clave {clave} no se pudo sacar: {e}");
                sin.push(clave.to_string());
            }
        }
    }
    (claves, sin)
}

#[cfg(not(windows))]
fn claves_de(_carpeta: &Carpeta) -> (BTreeMap<String, String>, Vec<String>) {
    (BTreeMap::new(), Vec::new())
}

async fn terminar_exportar(
    carpeta: &Carpeta,
    mut zip: Escritor,
    puestos: BTreeSet<String>,
    destino: &Path,
    parcial: &Path,
    avance: Arc<Avance>,
) -> Result<Exportada> {
    let temporal = carpeta.raiz().join(TEMPORAL);
    fs::create_dir_all(&temporal).with_context(|| format!("al crear {}", temporal.display()))?;
    // La base y cada sesión, al momento (con `sqlite3_backup`, nunca el archivo vivo).
    let copia_base = temporal.join("tablero.db");
    let origen = carpeta.base();
    let sesiones = sesiones_de(carpeta);
    let (t, c) = (temporal.clone(), copia_base.clone());
    let s = sesiones.clone();
    let al_momento = tokio::task::spawn_blocking(move || -> Result<Vec<(PathBuf, String)>> {
        nucleo::respaldo::copia_en_caliente(&origen, &c)?;
        let mut copias = Vec::new();
        for (i, sesion) in s.iter().enumerate() {
            let nombre = sesion
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let copia = t.join(format!("sesion-{i}.db"));
            nucleo::respaldo::copia_en_caliente(sesion, &copia)
                .with_context(|| format!("no se pudo copiar la sesión de WhatsApp {nombre}"))?;
            copias.push((copia, nombre));
        }
        Ok(copias)
    })
    .await??;
    let mut m = resumen(&copia_base).await?;
    m.sesiones = al_momento.len();
    let (claves, sin_clave) = claves_de(carpeta);
    m.claves = claves.len();
    m.sin_clave = sin_clave;

    avance.fase("Terminando la copia: la base, las sesiones de WhatsApp y las claves…");
    let raiz = carpeta.raiz().to_path_buf();
    let config = carpeta.config();
    let (destino, parcial) = (destino.to_path_buf(), parcial.to_path_buf());
    let a = avance.clone();
    tokio::task::spawn_blocking(move || -> Result<Exportada> {
        // Lo que llegó mientras se copiaban los archivos.
        let mut nuevos = Vec::new();
        recorrer(&raiz, &raiz, &va_con_los_archivos, &mut nuevos)?;
        m.archivos = puestos.len() as u64;
        for (ruta, rel, largo) in nuevos.into_iter().filter(|n| !puestos.contains(&n.1)) {
            agregar_archivo(&mut zip, &ruta, &format!("{DATOS}/{rel}"), largo, &a)?;
            m.archivos += 1;
        }
        agregar_archivo(
            &mut zip,
            &copia_base,
            &format!("{DATOS}/tablero.db"),
            largo(&copia_base),
            &a,
        )?;
        if config.is_file() {
            agregar_archivo(
                &mut zip,
                &config,
                &format!("{DATOS}/config.toml"),
                largo(&config),
                &a,
            )?;
        }
        for (copia, nombre) in &al_momento {
            agregar_archivo(
                &mut zip,
                copia,
                &format!("{DATOS}/whatsapp/motor/{nombre}"),
                largo(copia),
                &a,
            )?;
        }
        agregar_texto(&mut zip, CLAVES, serde_json::to_string(&claves)?.as_bytes())?;
        m.bytes = a.hecho.load(Ordering::Relaxed);
        agregar_texto(
            &mut zip,
            MANIFIESTO,
            serde_json::to_string_pretty(&m)?.as_bytes(),
        )?;
        let f = zip.finish()?;
        let f = f.into_inner().map_err(|e| e.into_error())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&parcial, &destino)
            .with_context(|| format!("no se pudo dejar la copia en {}", destino.display()))?;
        Ok(Exportada {
            archivo: destino.display().to_string(),
            tamano: largo(&destino),
            manifiesto: m,
        })
    })
    .await?
}

/// Lo que dice la base de la copia (sus migraciones y cuánto trae).
async fn resumen(base_copia: &Path) -> Result<Manifiesto> {
    let pool = base::abrir_solo_lectura(base_copia).await?;
    let contar = |tabla: &str| format!("SELECT COUNT(*) FROM {tabla}");
    let mut m = Manifiesto {
        formato: FORMATO,
        programa: env!("CARGO_PKG_VERSION").to_string(),
        fecha: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        migraciones: migraciones(&pool).await?,
        ..Manifiesto::default()
    };
    for (tabla, valor) in [
        ("correos", &mut m.correos),
        ("cuentas_correo", &mut m.cuentas_correo),
        ("wa_chats", &mut m.chats),
        ("wa_mensajes", &mut m.mensajes),
        ("wa_cuentas", &mut m.numeros_whatsapp),
    ] {
        *valor = sqlx::query_scalar(sqlx::AssertSqlSafe(contar(tabla)))
            .fetch_one(&pool)
            .await
            .unwrap_or(0);
    }
    pool.close().await;
    Ok(m)
}

async fn migraciones(pool: &base::SqlitePool) -> Result<Vec<(i64, String)>> {
    let filas: Vec<(i64, Vec<u8>)> = sqlx::query_as(
        "SELECT version, checksum FROM _sqlx_migrations WHERE success ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .context("la base de la copia no tiene sus migraciones")?;
    Ok(filas
        .into_iter()
        .map(|(v, c)| (v, hex::encode(c)))
        .collect())
}

/// ¿Esta versión del programa puede abrir una base con estas migraciones? Una más vieja sí (se ponen al día al abrir);
/// una más nueva, o de otra rama con migraciones distintas, no.
fn compatible(aplicadas: &[(i64, String)], programa: &str) -> Result<()> {
    for (version, huella) in aplicadas {
        match base::MIGRACIONES.iter().find(|m| m.version == *version) {
            None => bail!(
                "esta copia es de una versión más nueva de BuildDesk ({programa}) que la de este PC ({}): instale aquí \
                 esa versión o una más nueva y vuelva a cargarla. No se cambió nada.",
                env!("CARGO_PKG_VERSION")
            ),
            Some(m) if hex::encode(&m.checksum) != *huella => bail!(
                "esta copia es de otra versión de BuildDesk ({programa}) que no coincide con la de este PC ({}): no se \
                 puede cargar. No se cambió nada.",
                env!("CARGO_PKG_VERSION")
            ),
            Some(_) => {}
        }
    }
    Ok(())
}

/// Lo que la pantalla muestra antes de cargar una copia.
#[derive(Debug, Clone, Serialize)]
pub struct Vista {
    #[serde(flatten)]
    pub manifiesto: Manifiesto,
    /// La fecha de la copia en hora de este PC («AAAA-MM-DD HH:MM»).
    pub hecha: String,
    /// Por qué no se puede cargar (vacío: se puede).
    pub problema: Option<String>,
}

fn abrir_zip(paquete: &Path) -> Result<ZipArchive<BufReader<File>>> {
    let f =
        File::open(paquete).with_context(|| format!("no se pudo abrir {}", paquete.display()))?;
    ZipArchive::new(BufReader::new(f))
        .context("este archivo no es una copia completa de BuildDesk (o está dañado)")
}

fn leer_manifiesto(z: &mut ZipArchive<BufReader<File>>) -> Result<Manifiesto> {
    let mut texto = String::new();
    z.by_name(MANIFIESTO)
        .context("este archivo no es una copia completa de BuildDesk (no trae tablero-copia.json)")?
        .read_to_string(&mut texto)?;
    let m: Manifiesto =
        serde_json::from_str(&texto).context("la copia está dañada (tablero-copia.json)")?;
    if m.formato > FORMATO {
        bail!(
            "esta copia es de una versión más nueva de BuildDesk ({}): instale aquí esa versión o una más nueva",
            m.programa
        );
    }
    Ok(m)
}

fn en_hora_local(fecha: &str) -> String {
    DateTime::parse_from_rfc3339(fecha)
        .map(|f| f.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|_| fecha.to_string())
}

/// Lee qué trae una copia, sin cambiar nada.
pub fn revisar(paquete: &Path) -> Result<Vista> {
    let mut z = abrir_zip(paquete)?;
    let manifiesto = leer_manifiesto(&mut z)?;
    let problema = compatible(&manifiesto.migraciones, &manifiesto.programa)
        .err()
        .map(|e| e.to_string());
    Ok(Vista {
        hecha: en_hora_local(&manifiesto.fecha),
        manifiesto,
        problema,
    })
}

/// Lo que deja [`preparar_carga`] para [`terminar_pendiente`].
#[derive(Debug, Serialize, Deserialize)]
struct Marca {
    /// La carpeta (dentro de `respaldos\`) donde va lo de antes.
    aparte: String,
    /// Lo que trae la copia (primer nivel de la carpeta de datos).
    nombres: Vec<String>,
    /// Cuándo se hizo la copia (UTC).
    fecha: String,
    sesiones: usize,
    /// Lo que hay que decirle al usuario al abrir.
    avisos: Vec<String>,
}

/// La ruta dentro de la carpeta de datos de una entrada del zip (`datos/…`), si es segura y se carga.
fn ruta_de_entrada(nombre: &Path) -> Option<PathBuf> {
    let mut partes = nombre.components();
    if partes.next() != Some(Component::Normal(std::ffi::OsStr::new(DATOS))) {
        return None;
    }
    let resto: PathBuf = partes.collect();
    let primera = resto.components().next()?;
    let primera = primera.as_os_str().to_string_lossy();
    (!SE_QUEDAN.contains(&primera.as_ref()) && primera != "claves").then_some(resto)
}

/// Primera parte de «Cargar una copia completa», con el servicio andando: arma todo en `datos\copia-temporal\datos`
/// (las claves cifradas otra vez con DPAPI de este usuario de Windows) y deja la marca. No toca nada de lo que hay:
/// si algo falla (copia dañada, de una versión más nueva, sin espacio), todo sigue igual. Lo demás lo hace
/// [`terminar_pendiente`] al volver a abrir el Tablero.
pub async fn preparar_carga(
    carpeta: &Carpeta,
    paquete: &Path,
    avance: Arc<Avance>,
) -> Result<Vista> {
    avance.cancelada.store(false, Ordering::SeqCst);
    if carpeta.raiz().join(MARCA).exists() {
        bail!("ya hay una copia lista para cargarse: cierre BuildDesk y vuelva a abrirlo");
    }
    let temporal = carpeta.raiz().join(TEMPORAL);
    let _ = fs::remove_dir_all(&temporal);
    let r = preparar(carpeta, paquete, avance).await;
    if r.is_err() {
        let _ = fs::remove_file(carpeta.raiz().join(MARCA));
        let _ = fs::remove_dir_all(&temporal);
    }
    r
}

async fn preparar(carpeta: &Carpeta, paquete: &Path, avance: Arc<Avance>) -> Result<Vista> {
    let vista = revisar(paquete)?;
    if let Some(p) = &vista.problema {
        bail!("{p}");
    }
    let armada = carpeta.raiz().join(TEMPORAL).join(DATOS);
    let paquete = paquete.to_path_buf();
    let a = avance.clone();
    let (dir, raiz) = (armada.clone(), carpeta.raiz().to_path_buf());
    let claves = tokio::task::spawn_blocking(move || -> Result<BTreeMap<String, String>> {
        let mut z = abrir_zip(&paquete)?;
        let total: u64 = (0..z.len())
            .filter_map(|i| z.by_index_raw(i).ok().map(|f| f.size()))
            .sum();
        cabe(&raiz, total + nucleo::disco::PARAR, "cargar la copia")?;
        a.empezar("Sacando los archivos de la copia…", total);
        Carpeta::en(&dir)?;
        let mut claves = BTreeMap::new();
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            let Some(nombre) = f.enclosed_name() else {
                continue;
            };
            if nombre == Path::new(CLAVES) {
                let mut texto = String::new();
                f.read_to_string(&mut texto)?;
                claves =
                    serde_json::from_str(&texto).context("la copia está dañada (claves.json)")?;
                continue;
            }
            let Some(rel) = ruta_de_entrada(&nombre) else {
                continue;
            };
            let destino = dir.join(&rel);
            if f.is_dir() {
                fs::create_dir_all(&destino)?;
                continue;
            }
            if let Some(p) = destino.parent() {
                fs::create_dir_all(p).with_context(|| format!("al crear {}", p.display()))?;
            }
            let mut salida = BufWriter::new(
                File::create(&destino)
                    .with_context(|| format!("al crear {}", destino.display()))?,
            );
            copiar_contando(&mut f, &mut salida, &a).with_context(|| {
                format!("la copia está dañada o no se pudo sacar {}", rel.display())
            })?;
            salida.flush()?;
        }
        Ok(claves)
    })
    .await??;

    avance.fase("Revisando la base de la copia…");
    let base_copia = armada.join("tablero.db");
    if !base_copia.is_file() {
        bail!("la copia está dañada: no trae la base de datos");
    }
    if !nucleo::respaldo::sana(&base_copia).await {
        bail!("la base de la copia está dañada (no pasó la revisión): no se cambió nada");
    }
    let pool = base::abrir_solo_lectura(&base_copia).await?;
    let aplicadas = migraciones(&pool).await;
    pool.close().await;
    compatible(&aplicadas?, &vista.manifiesto.programa)?;
    let config = Config::cargar(&armada.join("config.toml"))
        .context("la copia está dañada: su config.toml no se puede leer")?;

    // Las claves, cifradas otra vez con DPAPI para el usuario de Windows de este PC.
    avance.fase("Guardando las claves de los correos para este usuario de Windows…");
    let destino = Carpeta::en(&armada)?;
    for (nombre, texto) in &claves {
        guardar_clave(&destino, nombre, texto)?;
    }

    let mut avisos = Vec::new();
    if !vista.manifiesto.sin_clave.is_empty() {
        avisos.push(format!(
            "Estas claves no venían en la copia (se guardaron desde otra cuenta de Windows): {}. En Configuración → \
             Cuentas de correo toque «Volver a iniciar sesión» en esas cuentas.",
            vista.manifiesto.sin_clave.join(", ")
        ));
    }
    avisos.extend(rutas_que_faltan(&config));
    let mut nombres: Vec<String> = fs::read_dir(&armada)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !SE_QUEDAN.contains(&n.as_str()))
        .collect();
    nombres.sort();
    let marca = Marca {
        aparte: format!("{APARTE}{}", Local::now().format("%Y-%m-%d-%H%M%S")),
        nombres,
        fecha: vista.manifiesto.fecha.clone(),
        sesiones: vista.manifiesto.sesiones,
        avisos,
    };
    // La marca va de último, ya completa: desde aquí la copia se pone aunque se vaya la luz.
    let ruta = carpeta.raiz().join(MARCA);
    let nueva = ruta.with_extension("json.nuevo");
    fs::write(&nueva, serde_json::to_string_pretty(&marca)?)?;
    File::options().write(true).open(&nueva)?.sync_all()?;
    fs::rename(&nueva, &ruta)?;
    avance.fase("Listo: BuildDesk se cierra y se vuelve a abrir con la copia.");
    Ok(vista)
}

#[cfg(windows)]
fn guardar_clave(destino: &Carpeta, nombre: &str, texto: &str) -> Result<()> {
    nucleo::claves::guardar(destino, nombre, texto)
        .with_context(|| format!("no se pudo guardar la clave {nombre}"))
}

#[cfg(not(windows))]
fn guardar_clave(_destino: &Carpeta, _nombre: &str, _texto: &str) -> Result<()> {
    Ok(())
}

/// Lo de config.toml que es de otro PC y aquí no está: se dice al abrir (el Tablero sigue sin eso).
fn rutas_que_faltan(config: &Config) -> Vec<String> {
    let mut avisos = Vec::new();
    let faltan: Vec<&str> = config
        .claude
        .escribir
        .iter()
        .map(String::as_str)
        .filter(|c| !Path::new(c).is_dir())
        .collect();
    if !faltan.is_empty() {
        avisos.push(format!(
            "Estas carpetas donde Claude podía escribir no están en este PC y no se usan: {}. Cámbielas en \
             Configuración → Claude.",
            faltan.join(", ")
        ));
    }
    let copia = config.respaldo.copia_externa.trim();
    if !copia.is_empty()
        && !Path::new(copia).parent().is_some_and(Path::is_dir)
        && !Path::new(copia).is_dir()
    {
        avisos.push(format!(
            "La copia semanal a otro disco va a «{copia}», que no está conectado en este PC: cámbiela en \
             Configuración → Respaldos."
        ));
    }
    let claude = config.claude.programa.trim();
    if !claude.is_empty() && !Path::new(claude).is_file() {
        avisos.push(
            "Claude Code no está donde estaba en el otro PC: BuildDesk lo busca solo; si no lo encuentra, toque \
             «Buscar Claude Code…» en Configuración → Claude."
                .into(),
        );
    }
    avisos
}

/// ¿Windows no deja moverlo porque otro programa lo tiene abierto? (sin compartir, bloqueado, o una carpeta con algo
/// abierto adentro)
fn tomado(e: &std::io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

/// ¿Es una carpeta sin ningún archivo (solo carpetas vacías adentro)?
fn sin_archivos(ruta: &Path) -> bool {
    fs::read_dir(ruta).is_ok_and(|entradas| {
        entradas
            .flatten()
            .all(|e| e.file_type().is_ok_and(|t| t.is_dir()) && sin_archivos(&e.path()))
    })
}

/// ¿Cuándo se usó por última vez esta sesión? (la más reciente entre el archivo y su `-wal`)
fn usada(sesion: &Path) -> Option<DateTime<Utc>> {
    [
        sesion.to_path_buf(),
        PathBuf::from(format!("{}-wal", sesion.display())),
    ]
    .iter()
    .filter_map(|r| fs::metadata(r).and_then(|m| m.modified()).ok())
    .max()
    .map(DateTime::<Utc>::from)
}

/// Segunda parte de «Cargar una copia completa», al abrir la carpeta (con el candado tomado y antes de abrir la base):
/// si hay una copia armada, aparta lo de antes en `respaldos\antes-de-cargar-copia-<fecha>` y la pone en su lugar.
/// Si se cortó a mitad, sigue donde iba (cada paso se puede repetir). Sin marca, borra lo que haya quedado de una
/// copia a medias. Devuelve el aviso para el usuario (también queda en `registro\aviso-al-abrir.txt`, que la app
/// muestra al abrir).
pub fn terminar_pendiente(carpeta: &Carpeta) -> Result<Option<String>> {
    cambiar(carpeta, None)
}

fn cambiar(carpeta: &Carpeta, cortar_en: Option<usize>) -> Result<Option<String>> {
    let raiz = carpeta.raiz();
    let temporal = raiz.join(TEMPORAL);
    let ruta_marca = raiz.join(MARCA);
    let Ok(texto) = fs::read_to_string(&ruta_marca) else {
        if temporal.exists() {
            fs::remove_dir_all(&temporal)
                .with_context(|| format!("al borrar {}", temporal.display()))?;
        }
        return Ok(None);
    };
    let marca: Marca =
        serde_json::from_str(&texto).context("la marca de la copia por cargar está dañada")?;
    let armada = temporal.join(DATOS);
    let aparte = carpeta.respaldos().join(&marca.aparte);
    fs::create_dir_all(&aparte).with_context(|| format!("al crear {}", aparte.display()))?;
    let mut pasos = 0usize;
    let mut paso = |de: &Path, a: &Path| -> Result<()> {
        if cortar_en.is_some_and(|n| pasos >= n) {
            bail!("corte de prueba");
        }
        pasos += 1;
        fs::rename(de, a).map_err(|e| {
            let detalle = format!("no se pudo mover {} a {}: {e}", de.display(), a.display());
            if tomado(&e) {
                tracing::warn!("{detalle}");
                anyhow::anyhow!(ABIERTO)
            } else {
                anyhow::anyhow!(detalle)
            }
        })
    };
    // 1. Primero la base (lo que más suele estar abierto, por el conector de Claude): si otro programa la tiene
    // abierta, se deja todo como estaba.
    let mut movidos: Vec<(PathBuf, PathBuf)> = Vec::new();
    for nombre in BASE {
        let (de, hasta) = (raiz.join(nombre), aparte.join(nombre));
        let ya_es_de_la_copia =
            marca.nombres.iter().any(|n| n == nombre) && !armada.join(nombre).exists();
        if !de.is_file() || hasta.exists() || ya_es_de_la_copia {
            continue;
        }
        if let Err(e) = paso(&de, &hasta) {
            for (de, hasta) in movidos.iter().rev() {
                let _ = fs::rename(hasta, de);
            }
            let _ = fs::remove_dir(&aparte);
            return Err(e);
        }
        movidos.push((de, hasta));
    }
    // 2. Lo demás de antes, aparte (lo que ya es de la copia se deja).
    let de_antes: Vec<fs::DirEntry> = fs::read_dir(raiz)?.flatten().collect();
    for e in de_antes {
        let nombre = e.file_name().to_string_lossy().into_owned();
        if SE_QUEDAN.contains(&nombre.as_str()) || nombre.ends_with(".json.nuevo") {
            continue;
        }
        if marca.nombres.contains(&nombre) && !armada.join(&nombre).exists() {
            continue;
        }
        let hasta = aparte.join(&nombre);
        if hasta.exists() {
            // Ya se había apartado y al abrir se volvió a crear vacía (las subcarpetas de siempre).
            if !sin_archivos(&e.path()) {
                bail!(
                    "no se pudo poner la copia: {} ya estaba aparte",
                    e.path().display()
                );
            }
            fs::remove_dir_all(e.path())
                .with_context(|| format!("al borrar {}", e.path().display()))?;
            continue;
        }
        paso(&e.path(), &hasta)?;
    }
    // 3. Lo de la copia, en su lugar.
    for nombre in &marca.nombres {
        let de = armada.join(nombre);
        if de.exists() {
            paso(&de, &raiz.join(nombre))?;
        }
    }
    // 4. Si en este PC ya estaba la sesión de ese mismo número y se usó después de hacer la copia, la de aquí es la
    // buena (la de la copia quedó atrás): se queda la de aquí.
    let hecha = DateTime::parse_from_rfc3339(&marca.fecha)
        .ok()
        .map(|f| f.with_timezone(&Utc));
    let mut de_aqui = 0;
    for sesion in sesiones_de(carpeta) {
        let nombre = sesion.file_name().unwrap_or_default().to_owned();
        let vieja = aparte.join("whatsapp").join("motor").join(&nombre);
        if vieja.is_file() && hecha.is_some_and(|h| usada(&vieja).is_some_and(|u| u > h)) {
            for sufijo in ["", "-wal", "-shm"] {
                let (de, a) = (
                    PathBuf::from(format!("{}{sufijo}", vieja.display())),
                    PathBuf::from(format!("{}{sufijo}", sesion.display())),
                );
                let _ = fs::remove_file(&a);
                if de.is_file() {
                    fs::copy(&de, &a).with_context(|| format!("al copiar {}", de.display()))?;
                }
            }
            de_aqui += 1;
        }
    }
    let _ = fs::remove_dir_all(&temporal);
    let mut aviso = format!(
        "Se cargó la copia completa del {}. Lo que había antes quedó aparte en respaldos\\{}.",
        en_hora_local(&marca.fecha),
        marca.aparte
    );
    if marca.sesiones > 0 {
        aviso.push_str(
            " WhatsApp sigue vinculado, sin QR: no abra el BuildDesk viejo con este mismo WhatsApp (WhatsApp cerraría \
             uno de los dos). Lo que le llegó al BuildDesk viejo después de hacer la copia no está aquí. Si un número \
             queda en «Volver a vincular», vincúlelo con el QR: lo guardado se queda.",
        );
        if de_aqui > 0 {
            aviso.push_str(" La sesión de WhatsApp de este PC era más nueva que la de la copia y se dejó la de aquí.");
        }
    }
    for a in &marca.avisos {
        aviso.push(' ');
        aviso.push_str(a);
    }
    let _ = fs::create_dir_all(carpeta.registro());
    let _ = fs::write(carpeta.registro().join("aviso-al-abrir.txt"), &aviso);
    fs::remove_file(&ruta_marca).with_context(|| format!("al borrar {}", ruta_marca.display()))?;
    // n.º 434: lo de la copia llega sin la marca de internet: el servicio la pone otra vez al empezar.
    nucleo::carpeta::volver_a_marcar(carpeta);
    tracing::info!(
        "Copia completa cargada; lo de antes quedó en {}",
        aparte.display()
    );
    Ok(Some(aviso))
}

#[cfg(test)]
mod pruebas;
