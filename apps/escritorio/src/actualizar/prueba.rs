//! 0.4.3 actualizar: la versión nueva queda **a prueba** hasta que demuestra que abre bien, y si no abre, BuildDesk
//! **vuelve solo a la anterior**. Además, lo que trajo la versión instalada (la tarjeta «BuildDesk se actualizó» de Hoy).
//!
//! - **La marca** (`datos\actualizar.json`, [`Marca`]): la versión a prueba con cuántas veces se intentó abrir, la
//!   última que abrió bien, la que no abrió (no se vuelve a poner sola), el aviso de la vuelta atrás y la última
//!   versión cuya tarjeta se cerró con «Entendido». Sin migración: es un archivo de `datos\`.
//! - **Abre bien** ([`confirmar`]): la ventana cargó `index.html` o `clave.html`, el servicio arrancó y pasaron 60
//!   segundos sin que se cayera (o se cerró en orden antes). Recién ahí se borran los programas de la anterior
//!   (`.viejo`); mientras tanto se guardan.
//! - **Cuenta los intentos al empezar `main`** ([`al_abrir_proceso`]): dos intentos seguidos sin quedar bien (pánico,
//!   sale con error o se cierra antes) y al tercero se ponen otra vez los programas de antes, se abren y este sale.
//! - **Antes de `main`** (falta una DLL, el programa no arranca): nadie podría contar ese intento. Lo cubre la versión
//!   anterior, que antes de soltar el cambio prueba los dos programas nuevos sin ventana ([`probar`]); si no arrancan,
//!   los devuelve en el mismo cierre.
//! - **La base no se toca al volver atrás.** Si la versión nueva ya puso al día la base (una migración), la anterior
//!   no la abriría (sqlx no conoce esa migración): no se vuelve y se avisa «Hay que instalar a mano».

use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::{PROGRAMAS, borrar_viejos, numero, poner_desde};
use crate::vida::anotar;

/// La marca, en `datos\`.
pub const ARCHIVO: &str = "actualizar.json";
/// El argumento con el que la versión anterior prueba que `BuildDesk.exe` nuevo arranca (sale en seguida, sin ventana
/// ni datos). Toda versión desde la 0.4.3 lo tiene que entender.
pub const PROBAR_ARRANQUE: &str = "--probar-arranque";
/// 0.4.5: también `BuildDesk.exe --version` contesta lo mismo y sale («BuildDesk 0.4.5» o «BuildDesk 0.4.5-a»).
pub const VERSION_ARG: &str = "--version";
/// Lo que escribe `BuildDesk.exe --probar-arranque` (y `builddesk-consola.exe --version` empieza por su nombre).
const RESPUESTA: &str = "BuildDesk";
/// Solo en la copia de pruebas (debug): la versión que dice ser (para probar el cambio con programas iguales).
pub const VERSION_PRUEBA: &str = "TABLERO_VERSION_PRUEBA";
/// Solo en la copia de pruebas (debug): si dice ser esa versión, se cae al abrir (para probar la vuelta atrás).
const CAERSE_PRUEBA: &str = "TABLERO_PRUEBA_CAERSE";
/// Intentos sin quedar bien antes de volver atrás: dos caídas seguidas y al tercero se vuelve.
const INTENTOS: u32 = 2;
/// Cuánto tiene que aguantar abierta (con la página y el servicio) para quedar bien.
const BIEN_TRAS: Duration = Duration::from_secs(60);
/// Cuánto se espera a que un programa nuevo responda a la prueba de arranque.
const ESPERA_PRUEBA: Duration = Duration::from_secs(60);
/// La primera versión que sabe volver atrás, mostrar el aviso y no volver a poner sola una versión que no abrió.
const PRIMERA_QUE_VUELVE: (u64, u64, u64) = (0, 4, 3);

/// El 00-LEEME, de donde salen las notas de cada versión (las mismas de `latest.json`, n.º 745).
const LEEME: &str = include_str!("../../../../docs/contexto/00-LEEME-PRIMERO.md");

// ---------------------------------------------------------------- la marca

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marca {
    /// La versión puesta que todavía no demuestra que abre bien.
    pub a_prueba: Option<APrueba>,
    /// La última versión que abrió bien en este PC.
    pub abierta: Option<String>,
    /// La versión que no abrió: no se vuelve a poner sola (hasta que salga una más nueva).
    pub descartada: Option<String>,
    /// «La versión X no abrió bien en este PC; volvimos a la Y…», hasta que el usuario toque «Entendido».
    pub volvimos: Option<String>,
    /// La última versión cuya tarjeta «BuildDesk se actualizó» se cerró con «Entendido».
    pub entendida: Option<String>,
    /// Las notas de `latest.json` de la versión que se puso (firmadas).
    pub notas: Option<Notas>,
    /// Ya se avisó «Hay que instalar a mano» para esta versión (no se repite en cada intento).
    pub sin_volver: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct APrueba {
    pub version: String,
    /// La versión de antes (`None`: una de antes de la 0.4.3, que no sabe volver).
    pub anterior: Option<String>,
    /// Cuántas veces se empezó a abrir sin quedar bien.
    pub intentos: u32,
    /// Desde cuándo (UTC, como `installed_on` de las migraciones): lo puesto en la base después es de la nueva.
    pub desde: String,
    /// Los programas de la anterior en la carpeta del programa (`BuildDesk.exe.viejo`, `builddesk-consola.exe.viejo`).
    pub viejos: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Notas {
    pub version: String,
    pub texto: String,
}

/// Una a la vez dentro de BuildDesk (la pantalla y el cierre pueden escribir a la vez).
static CANDADO: Mutex<()> = Mutex::new(());

pub fn leer(datos: &Path) -> Marca {
    fs::read(datos.join(ARCHIVO))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Por un `.parte` y cambiándole el nombre: un corte de luz no deja la marca a medias.
fn guardar(datos: &Path, m: &Marca) -> io::Result<()> {
    fs::create_dir_all(datos)?;
    let parte = datos.join(format!("{ARCHIVO}.parte"));
    let mut f = fs::File::create(&parte)?;
    f.write_all(&serde_json::to_vec_pretty(m).map_err(io::Error::other)?)?;
    f.sync_all()?;
    drop(f);
    fs::rename(parte, datos.join(ARCHIVO))
}

/// Lee, cambia y guarda la marca.
pub fn cambiar<T>(datos: &Path, f: impl FnOnce(&mut Marca) -> T) -> T {
    let _uno = CANDADO.lock().unwrap_or_else(|e| e.into_inner());
    let mut m = leer(datos);
    let antes = m.clone();
    let r = f(&mut m);
    if m != antes
        && let Err(e) = guardar(datos, &m)
    {
        anotar(&format!("Actualizar: no se pudo guardar {ARCHIVO} ({e})."));
    }
    r
}

fn ahora_utc() -> String {
    chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// La versión de este programa, con su edición (0.4.5: «0.4.5-a» en la edición -a, `crate::edicion`). Solo en la copia
/// de pruebas (debug), `TABLERO_VERSION_PRUEBA` la cambia.
pub fn version() -> String {
    if cfg!(debug_assertions)
        && let Ok(v) = std::env::var(VERSION_PRUEBA)
        && numero(&v).is_some()
    {
        return v;
    }
    crate::edicion::version()
}

fn sabe_volver(version: Option<&str>) -> bool {
    version
        .and_then(numero)
        .is_some_and(|v| v >= PRIMERA_QUE_VUELVE)
}

// ---------------------------------------------------------------- al abrir

/// Qué hacer al empezar `main`.
#[derive(Debug, PartialEq)]
pub enum AlAbrir {
    Seguir,
    /// Volver a la anterior.
    Volver(Volver),
    /// No se puede volver: mostrar el porqué (una vez) y seguir.
    Avisar(String),
}

#[derive(Debug, PartialEq)]
pub struct Volver {
    pub version: String,
    pub anterior: Option<String>,
    /// Los dos programas de la anterior, en el orden de [`PROGRAMAS`].
    pub origenes: Vec<PathBuf>,
}

/// Los programas de la versión anterior que quedaron en `programa` (de cada uno, el apartado más reciente:
/// `.viejo`, `.2.viejo`…). `None` si falta alguno.
pub fn viejos_en(programa: &Path) -> Option<Vec<String>> {
    let nombres: Vec<String> = fs::read_dir(programa)
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    PROGRAMAS
        .iter()
        .map(|p| {
            nombres
                .iter()
                .filter_map(|n| {
                    let resto = n.strip_prefix(p)?.strip_suffix(super::VIEJO)?;
                    match resto {
                        "" => Some((1, n)),
                        r => r.strip_prefix('.')?.parse::<u32>().ok().map(|k| (k, n)),
                    }
                })
                .max()
                .map(|(_, n)| n.clone())
        })
        .collect()
}

fn instalar_a_mano(version: &str, porque: &str) -> String {
    format!(
        "La versión {version} de BuildDesk no abrió bien en este PC y no pudo volver sola a la anterior ({porque}). \
         Hay que instalar a mano una versión que funcione. Sus datos no se tocaron."
    )
}

fn mensaje_volvimos(version: &str, anterior: Option<&str>) -> String {
    let anterior = anterior.map_or("versión anterior".to_string(), |a| a.to_string());
    format!(
        "La versión {version} no abrió bien en este PC; volvimos a la {anterior}. No se perdió nada."
    )
}

/// Decide al abrir, con la marca ya leída (se guarda después). `migro(desde)`: ¿la base tiene migraciones puestas
/// desde esa hora? (`None`: no se pudo saber).
pub fn decidir_al_abrir(
    m: &mut Marca,
    programa: &Path,
    version: &str,
    hay_base: bool,
    migro: impl FnOnce(&str) -> Option<bool>,
) -> AlAbrir {
    // Una prueba de otra versión ya no vale (se volvió atrás, o se instaló otra a mano).
    if m.a_prueba.as_ref().is_some_and(|p| p.version != version) {
        m.a_prueba = None;
    }
    // Recién instalado (sin base todavía): nada que contar de una versión nueva.
    if !hay_base && m.entendida.is_none() {
        m.entendida = Some(version.to_string());
    }
    let Some(p) = m.a_prueba.as_mut() else {
        // N.º 0.4.3: la anterior (de antes de la 0.4.3) no dejó la marca: si quedaron sus programas y esta versión
        // no ha abierto bien nunca, queda a prueba desde ahora.
        let ya_no = [&m.descartada, &m.sin_volver]
            .iter()
            .any(|x| x.as_deref() == Some(version));
        if m.abierta.as_deref() != Some(version)
            && !ya_no
            && hay_base
            && let Some(viejos) = viejos_en(programa)
        {
            m.a_prueba = Some(APrueba {
                version: version.to_string(),
                anterior: m.abierta.clone(),
                intentos: 1,
                desde: ahora_utc(),
                viejos,
            });
        }
        return AlAbrir::Seguir;
    };
    if p.intentos < INTENTOS {
        p.intentos += 1;
        return AlAbrir::Seguir;
    }
    // Dos intentos seguidos sin quedar bien: este es el tercero.
    let origenes: Vec<PathBuf> = p.viejos.iter().map(|n| programa.join(n)).collect();
    let porque = if origenes.len() != PROGRAMAS.len() || !origenes.iter().all(|o| o.is_file()) {
        Some("ya no están los programas de la versión anterior")
    } else {
        match migro(&p.desde) {
            Some(false) => None,
            Some(true) => Some("la versión nueva ya puso al día la base de datos"),
            None => Some("no se pudo revisar la base de datos"),
        }
    };
    if let Some(porque) = porque {
        m.a_prueba = None;
        m.sin_volver = Some(version.to_string());
        return AlAbrir::Avisar(instalar_a_mano(version, porque));
    }
    AlAbrir::Volver(Volver {
        version: version.to_string(),
        anterior: p.anterior.clone(),
        origenes,
    })
}

/// ¿Quedaron migraciones puestas en la base desde `desde`? (sqlx anota la hora de cada una en `installed_on`, UTC).
pub async fn migraciones_desde(base: &Path, desde: &str) -> Option<bool> {
    if !base.exists() {
        return Some(false);
    }
    let pool = nucleo::base::abrir_solo_lectura(base).await.ok()?;
    let n: Result<i64, _> =
        sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations WHERE installed_on >= ?")
            .bind(desde)
            .fetch_one(&pool)
            .await;
    pool.close().await;
    n.ok().map(|n| n > 0)
}

/// Vuelve a poner los programas de la anterior (con [`poner_desde`]: si algo falla a mitad, queda como estaba) y
/// deja la marca: la versión nueva descartada y el aviso. Con una anterior de antes de la 0.4.3 (que no sabe del
/// aviso ni de la descartada) además deja BuildDesk en «avisar», para que no la vuelva a poner sola al cerrar.
pub fn volver(datos: &Path, programa: &Path, config: &Path, v: &Volver) -> Result<String, String> {
    poner_desde(programa, &v.origenes).map_err(|e| e.to_string())?;
    let mut mensaje = mensaje_volvimos(&v.version, v.anterior.as_deref());
    if !sabe_volver(v.anterior.as_deref()) {
        match nucleo::config::Config::guardar_actualizar(config, "avisar") {
            Ok(()) => mensaje.push_str(
                " Para que no se vuelva a poner sola, BuildDesk quedó en «Avisar y yo toco Actualizar» (Sistema › \
                 Cuentas › General).",
            ),
            Err(e) => anotar(&format!(
                "Actualizar: no se pudo dejar el modo «avisar» ({e})."
            )),
        }
    }
    cambiar(datos, |m| {
        m.a_prueba = None;
        m.descartada = Some(v.version.clone());
        m.volvimos = Some(mensaje.clone());
    });
    Ok(mensaje)
}

/// Lo de este proceso: la carpeta de datos y la del programa (las pone [`al_abrir_proceso`]).
static LUGAR: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
/// La ventana cargó `index.html` o `clave.html`.
static PAGINA: AtomicBool = AtomicBool::new(false);
/// El servicio arrancó (la carpeta se abrió).
static SERVICIO: AtomicBool = AtomicBool::new(false);
/// La carpeta estaba tomada por otro BuildDesk (otra cuenta de Windows): ese intento no es culpa de la versión.
static NO_CONTAR: AtomicBool = AtomicBool::new(false);
/// Ya quedó bien en este proceso.
static CONFIRMADA: AtomicBool = AtomicBool::new(false);

/// Lo primero de `main`: si la versión anterior está probando que este programa arranca (o se pidió `--version`),
/// responde y sale.
pub fn es_prueba_de_arranque() -> bool {
    if !matches!(
        std::env::args().nth(1).as_deref(),
        Some(PROBAR_ARRANQUE | VERSION_ARG)
    ) {
        return false;
    }
    let _ = writeln!(io::stdout(), "{RESPUESTA} {}", version());
    true
}

/// Al empezar `main` (ya con el registro): cuenta el intento y, al tercero sin quedar bien, vuelve a la anterior,
/// la abre y sale. Si no se puede volver, lo dice una vez (un cuadro de Windows, sin ventana de cmd) y sigue.
pub fn al_abrir_proceso(c: &nucleo::carpeta::Carpeta) {
    let Some(programa) = super::PROGRAMA.clone() else {
        return;
    };
    let datos = c.raiz().to_path_buf();
    let _ = LUGAR.set((datos.clone(), programa.clone()));
    let version = version();
    let base = c.base();
    let r = cambiar(&datos, |m| {
        decidir_al_abrir(m, &programa, &version, base.exists(), |desde| {
            tauri::async_runtime::block_on(migraciones_desde(&base, desde))
        })
    });
    if let Some(p) = leer(&datos).a_prueba {
        anotar(&format!(
            "Actualizar: la versión {version} está a prueba (intento {} de abrir).",
            p.intentos
        ));
    }
    match r {
        AlAbrir::Seguir => {}
        AlAbrir::Avisar(texto) => {
            anotar(&format!("Actualizar: {texto}"));
            mostrar(&texto);
        }
        AlAbrir::Volver(v) => match volver(&datos, &programa, &c.config(), &v) {
            Ok(mensaje) => {
                anotar(&format!("Actualizar: {mensaje}"));
                abrir_anterior(&programa, v.anterior.as_deref());
                // La anterior de antes de la 0.4.3 no sabe mostrar el aviso: se muestra aquí.
                if !sabe_volver(v.anterior.as_deref()) {
                    mostrar(&mensaje);
                }
                std::process::exit(0);
            }
            Err(e) => {
                let texto = instalar_a_mano(
                    &version,
                    &format!("no se pudieron poner los programas de antes: {e}"),
                );
                anotar(&format!("Actualizar: {texto}"));
                cambiar(&datos, |m| {
                    m.a_prueba = None;
                    m.sin_volver = Some(version.clone());
                });
                mostrar(&texto);
            }
        },
    }
    // Solo en la copia de pruebas: una versión que se cae al abrir (después de contar el intento).
    if cfg!(debug_assertions) && std::env::var(CAERSE_PRUEBA).is_ok_and(|v| v == version) {
        panic!("caída de prueba ({CAERSE_PRUEBA})");
    }
}

/// Abre el BuildDesk que quedó (la anterior), sin ventana de cmd.
fn abrir_anterior(programa: &Path, anterior: Option<&str>) {
    let mut orden = std::process::Command::new(programa.join(PROGRAMAS[0]));
    orden.env_remove(crate::clave::VARIABLE_REABRIR);
    if cfg!(debug_assertions)
        && let Some(a) = anterior
    {
        orden.env(VERSION_PRUEBA, a);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        orden.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    if let Err(e) = orden.spawn() {
        anotar(&format!(
            "Actualizar: no se pudo abrir la versión anterior ({e}); ábrala con su acceso."
        ));
    }
}

/// Un cuadro de Windows con el aviso (cuando todavía no hay ventana de BuildDesk que lo muestre).
fn mostrar(texto: &str) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MessageBoxW,
        };
        use windows::core::{HSTRING, w};
        // SAFETY: las cadenas terminan en cero y viven mientras dura la llamada.
        unsafe {
            MessageBoxW(
                None,
                &HSTRING::from(texto),
                w!("BuildDesk"),
                MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
            );
        }
    }
    #[cfg(not(windows))]
    let _ = texto;
}

// ---------------------------------------------------------------- abrió bien

/// La ventana cargó una página: si es `index.html` o `clave.html`, la pantalla abrió.
pub fn pagina(url: &tauri::Url) {
    let ruta = url.path();
    if ruta.ends_with("/index.html") || ruta.ends_with("/clave.html") {
        PAGINA.store(true, Ordering::SeqCst);
    }
}

/// La carpeta de datos no se pudo abrir porque otro BuildDesk la tiene (otra cuenta de Windows): no se cuenta.
pub fn si_tomada(e: &anyhow::Error) {
    if tomada(e) {
        NO_CONTAR.store(true, Ordering::SeqCst);
    }
}

/// ¿La carpeta la tenía otro BuildDesk? De esta cuenta de Windows (`ServicioYaCorriendo`) o de la otra
/// (`otra_cuenta::EnOtraCuenta`, n.º 883): no es culpa de la versión.
pub fn tomada(e: &anyhow::Error) -> bool {
    matches!(
        e.downcast_ref::<nucleo::Error>(),
        Some(nucleo::Error::ServicioYaCorriendo(_))
    ) || e
        .downcast_ref::<crate::otra_cuenta::EnOtraCuenta>()
        .is_some()
}

/// Al terminar de abrir la carpeta: con el servicio andando, espera la página y 60 segundos; si no se cayó, abrió bien.
pub fn al_arrancar(ok: bool, caido: Arc<Mutex<Option<String>>>) {
    SERVICIO.store(ok, Ordering::SeqCst);
    if !ok {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let empezo = Instant::now();
        while !PAGINA.load(Ordering::SeqCst) {
            if empezo.elapsed() > Duration::from_secs(600) {
                return;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        tokio::time::sleep(BIEN_TRAS).await;
        if caido.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
            confirmar();
        }
    });
}

/// Al salir. Cerrado en orden con la página y el servicio: abrió bien (el usuario solo cerró antes del minuto). Con la
/// carpeta tomada por otro BuildDesk, o cerrada por el usuario mientras todavía abría (`abriendo`: la carpeta no
/// terminó de abrirse, sin falla; por ejemplo mientras la primera apertura pone al día la base, n.º 884): el intento no
/// cuenta. Lo demás (no pudo abrir la carpeta, o se cayó) queda contado.
pub fn al_salir(cerrado_bien: bool, abriendo: bool) {
    if CONFIRMADA.load(Ordering::SeqCst) {
        return;
    }
    let Some((datos, _)) = LUGAR.get() else {
        return;
    };
    let que = al_salir_que(
        cerrado_bien && PAGINA.load(Ordering::SeqCst) && SERVICIO.load(Ordering::SeqCst),
        NO_CONTAR.load(Ordering::SeqCst) || abriendo,
    );
    match que {
        AlSalir::Confirmar => confirmar(),
        AlSalir::Descontar => {
            let version = version();
            cambiar(datos, |m| descontar(m, &version));
        }
        AlSalir::Contado => {}
    }
}

/// Lo que se hace al salir (sin tocar archivos, para las pruebas).
#[derive(Debug, PartialEq)]
pub enum AlSalir {
    Confirmar,
    Descontar,
    Contado,
}

pub fn al_salir_que(abrio_bien: bool, no_contar: bool) -> AlSalir {
    if abrio_bien {
        AlSalir::Confirmar
    } else if no_contar {
        AlSalir::Descontar
    } else {
        AlSalir::Contado
    }
}

/// El intento de este proceso no cuenta.
pub fn descontar(m: &mut Marca, version: &str) {
    if let Some(p) = m.a_prueba.as_mut().filter(|p| p.version == version) {
        p.intentos = p.intentos.saturating_sub(1);
    }
}

/// La marca de «abrió bien»: ya no está a prueba (devuelve si lo estaba).
pub fn confirmar_en(m: &mut Marca, version: &str) -> bool {
    let estaba = m.a_prueba.as_ref().is_some_and(|p| p.version == version);
    if estaba {
        m.a_prueba = None;
    }
    m.abierta = Some(version.to_string());
    for x in [&mut m.descartada, &mut m.sin_volver] {
        if x.as_deref() == Some(version) {
            *x = None;
        }
    }
    estaba
}

fn confirmar() {
    if CONFIRMADA.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some((datos, programa)) = LUGAR.get() else {
        return;
    };
    let version = version();
    if cambiar(datos, |m| confirmar_en(m, &version)) {
        let n = borrar_viejos(programa);
        anotar(&format!(
            "Actualizar: la versión {version} abrió bien; se borraron {n} programa(s) de la anterior."
        ));
    }
}

/// ¿Esta versión está a prueba? (mientras tanto, los programas de la anterior no se borran).
pub fn en_prueba() -> bool {
    !CONFIRMADA.load(Ordering::SeqCst)
        && LUGAR
            .get()
            .is_some_and(|(datos, _)| leer(datos).a_prueba.is_some_and(|p| p.version == version()))
}

// ---------------------------------------------------------------- la versión anterior, al poner la nueva

/// Corre un programa sin ventana y devuelve lo que escribió, si terminó bien antes de [`ESPERA_PRUEBA`].
fn correr(exe: &Path, arg: &str) -> Result<String, String> {
    let mut orden = std::process::Command::new(exe);
    orden
        .arg(arg)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .env_remove(crate::clave::VARIABLE_REABRIR);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        orden.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut hijo = orden.spawn().map_err(|e| format!("no arranca ({e})"))?;
    let empezo = Instant::now();
    let estado = loop {
        match hijo.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if empezo.elapsed() < ESPERA_PRUEBA => {
                std::thread::sleep(Duration::from_millis(200));
            }
            Ok(None) => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                return Err("no respondió en un minuto".into());
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let mut salida = String::new();
    if let Some(mut s) = hijo.stdout.take() {
        let _ = s.read_to_string(&mut salida);
    }
    if !estado.success() {
        return Err(format!("salió con error ({estado})"));
    }
    Ok(salida)
}

/// ¿Arrancan los dos programas recién puestos en `programa`? (`BuildDesk.exe --probar-arranque` y
/// `builddesk-consola.exe --version`, sin ventana). 0.4.5: y el BuildDesk nuevo es de la misma edición que este.
pub fn probar(programa: &Path) -> Result<(), String> {
    probar_con(programa, crate::edicion::sufijo_de(&version()), &correr)
}

/// `edicion`: la que debe tener el BuildDesk nuevo («-a» o «»): una copia -a nunca se queda con un programa de la
/// completa, ni al revés (aunque llegara a publicarse mal), porque si no es la suya vuelven los de antes.
pub fn probar_con(
    programa: &Path,
    edicion: &str,
    correr: &dyn Fn(&Path, &str) -> Result<String, String>,
) -> Result<(), String> {
    for (p, arg, debe) in [
        (PROGRAMAS[0], PROBAR_ARRANQUE, RESPUESTA),
        (PROGRAMAS[1], "--version", "builddesk-consola"),
    ] {
        let salida = correr(&programa.join(p), arg).map_err(|e| format!("{p} {e}"))?;
        let salida = salida.trim();
        if !salida.starts_with(debe) {
            return Err(format!("{p} no respondió como BuildDesk"));
        }
        // «BuildDesk 0.4.5-a»: la edición va en el número.
        let numero = salida.split_whitespace().nth(1).unwrap_or_default();
        if p == PROGRAMAS[0] && crate::edicion::sufijo_de(numero) != edicion {
            return Err(format!("{p} es de la otra edición de BuildDesk"));
        }
    }
    Ok(())
}

/// Puesta y probada la versión nueva: queda a prueba hasta que abra bien (con los programas de antes guardados y sus
/// notas para la tarjeta de Hoy).
pub fn empezar(datos: &Path, version: &str, notas: &str, viejos: &[PathBuf]) {
    let anterior = self::version();
    let viejos = viejos
        .iter()
        .filter_map(|v| v.file_name().map(|n| n.to_string_lossy().to_string()))
        .collect();
    cambiar(datos, |m| {
        m.a_prueba = Some(APrueba {
            version: version.to_string(),
            anterior: Some(anterior),
            intentos: 0,
            desde: ahora_utc(),
            viejos,
        });
        m.notas = Some(Notas {
            version: version.to_string(),
            texto: notas.to_string(),
        });
    });
}

/// La versión nueva no arrancó en la prueba: se devuelven los de antes en el mismo cierre y queda descartada.
pub fn volver_ya(datos: &Path, programa: &Path, version: &str, viejos: &[PathBuf], porque: &str) {
    match poner_desde(programa, viejos) {
        Ok(_) => {
            let mensaje = mensaje_volvimos(version, Some(&self::version()));
            anotar(&format!(
                "Actualizar: la versión {version} no arrancó en este PC ({porque}); se volvió a la de antes."
            ));
            cambiar(datos, |m| {
                m.descartada = Some(version.to_string());
                m.volvimos = Some(mensaje);
            });
        }
        Err(e) => anotar(&format!(
            "Actualizar: la versión {version} no arrancó ({porque}) y no se pudieron devolver los programas de \
             antes ({e}): hay que instalar a mano."
        )),
    }
}

// ---------------------------------------------------------------- lo que trajo la versión

/// Las notas de esa versión: las de `latest.json` si se puso sola; si no (instalada a mano), las de su fila del
/// 00-LEEME, con la misma regla de `tools/publicar.py`.
pub fn notas_de(m: &Marca, version: &str) -> String {
    if let Some(n) = m.notas.as_ref().filter(|n| n.version == version)
        && !n.texto.trim().is_empty()
    {
        return n.texto.trim().to_string();
    }
    let t = notas_del_leeme(LEEME, crate::edicion::sin_edicion(version));
    if t.is_empty() {
        "Esta versión trae arreglos y mejoras.".into()
    } else {
        t
    }
}

static NUMERO: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"\d+\.\d+(?:\.\d+)?").expect("regex"));
static DECISION: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"\s*\([^()]*n\.º[^()]*\)").expect("regex"));
static ESPACIOS: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"\s+").expect("regex"));

/// La columna «Qué» de la fila de esa versión en la tabla del 00-LEEME, en texto simple (sin negritas, código ni
/// números de decisión). Igual que `notas_de` de `tools/publicar.py`. Vacío si no está.
pub fn notas_del_leeme(leeme: &str, version: &str) -> String {
    let partes: Vec<&str> = version.split('.').collect();
    let [mayor, menor, parche] = partes[..] else {
        return String::new();
    };
    let mut nombres = vec![version.to_string()];
    if mayor == "0" {
        nombres.push(format!("{menor}.{parche}"));
    }
    for linea in leeme.lines() {
        let celdas: Vec<&str> = linea
            .trim()
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if celdas.len() < 3 || !celdas[0].starts_with("Versión") {
            continue;
        }
        let numeros: Vec<&str> = NUMERO.find_iter(celdas[0]).map(|x| x.as_str()).collect();
        let es = numeros.contains(&version)
            || (numeros.iter().any(|n| nombres.iter().any(|x| x == n))
                && !numeros.iter().any(|n| n.matches('.').count() == 2));
        if es {
            let texto = celdas[1].replace("**", "").replace('`', "");
            let texto = DECISION.replace_all(&texto, "");
            return ESPACIOS.replace_all(&texto, " ").trim().to_string();
        }
    }
    String::new()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn programa_con_viejos(raiz: &Path) -> PathBuf {
        let programa = raiz.join("programa");
        fs::create_dir_all(&programa).unwrap();
        for p in PROGRAMAS {
            fs::write(programa.join(p), format!("nuevo {p}")).unwrap();
            fs::write(programa.join(format!("{p}.viejo")), format!("viejo {p}")).unwrap();
        }
        programa
    }

    /// N.º 883: la carpeta tomada por otro BuildDesk, de esta cuenta de Windows o de la otra, no cuenta como intento.
    #[test]
    fn la_carpeta_tomada_en_esta_o_en_la_otra_cuenta_no_cuenta() {
        let de_esta: anyhow::Error = nucleo::Error::ServicioYaCorriendo("x".into()).into();
        let de_la_otra: anyhow::Error = crate::otra_cuenta::EnOtraCuenta("Otra".into()).into();
        assert!(tomada(&de_esta));
        assert!(tomada(&de_la_otra));
        assert!(
            tomada(&de_la_otra.context("al abrir")),
            "aunque venga envuelto"
        );
        assert!(!tomada(&anyhow::anyhow!("la base está dañada")));
        assert_eq!(al_salir_que(false, true), AlSalir::Descontar);
        assert_eq!(al_salir_que(false, false), AlSalir::Contado);
        assert_eq!(al_salir_que(true, true), AlSalir::Confirmar);
    }

    /// N.º 884: la primera apertura de la 0.4.3 (después de la 0.4.2) pone al día la base mientras dice «Abriendo
    /// BuildDesk…». Si el usuario la cierra dos veces en ese rato, al tercer intento sigue abriendo: no vuelve atrás
    /// ni sale «Hay que instalar a mano».
    #[test]
    fn cerrarla_mientras_abre_no_cuenta_como_intento() {
        let tmp = ::pruebas::carpeta();
        let programa = programa_con_viejos(tmp.path());
        let mut m = Marca::default();
        for _ in 0..2 {
            assert_eq!(
                decidir_al_abrir(&mut m, &programa, "0.4.3", true, |_| Some(true)),
                AlAbrir::Seguir
            );
            // El usuario cerró la ventana antes de que la carpeta terminara de abrirse.
            assert_eq!(al_salir_que(false, true), AlSalir::Descontar);
            descontar(&mut m, "0.4.3");
        }
        assert_eq!(
            decidir_al_abrir(&mut m, &programa, "0.4.3", true, |_| Some(true)),
            AlAbrir::Seguir,
            "al tercer intento sigue abriendo"
        );
        assert_eq!(m.sin_volver, None);
        assert_eq!(m.a_prueba.as_ref().unwrap().intentos, 1);
        // Una de verdad sin abrir (contada) sí llega a «instalar a mano» al tercer intento, como antes.
        let mut m = Marca::default();
        decidir_al_abrir(&mut m, &programa, "0.4.3", true, |_| Some(true));
        decidir_al_abrir(&mut m, &programa, "0.4.3", true, |_| Some(true));
        assert!(matches!(
            decidir_al_abrir(&mut m, &programa, "0.4.3", true, |_| Some(true)),
            AlAbrir::Avisar(_)
        ));
    }

    fn a_prueba(intentos: u32) -> Marca {
        Marca {
            a_prueba: Some(APrueba {
                version: "0.5.0".into(),
                anterior: Some("0.4.3".into()),
                intentos,
                desde: "2026-12-18 10:00:00".into(),
                viejos: PROGRAMAS.iter().map(|p| format!("{p}.viejo")).collect(),
            }),
            abierta: Some("0.4.3".into()),
            ..Default::default()
        }
    }

    #[test]
    fn la_marca_se_guarda_entera_y_sin_archivo_es_la_de_fabrica() {
        let tmp = ::pruebas::carpeta();
        assert_eq!(leer(tmp.path()), Marca::default());
        let m = a_prueba(1);
        cambiar(tmp.path(), |x| *x = m.clone());
        assert_eq!(leer(tmp.path()), m);
        assert!(!tmp.path().join(format!("{ARCHIVO}.parte")).exists());
        // Un archivo dañado no frena nada: vale como vacío.
        fs::write(tmp.path().join(ARCHIVO), b"{roto").unwrap();
        assert_eq!(leer(tmp.path()), Marca::default());
    }

    /// Dos intentos sin quedar bien y al tercero se vuelve a la anterior: los programas de antes en su sitio, la
    /// versión nueva descartada y el aviso para el usuario. La base no se toca.
    #[test]
    fn dos_caidas_seguidas_y_al_tercer_intento_vuelve_a_la_anterior() {
        let tmp = ::pruebas::carpeta();
        let programa = programa_con_viejos(tmp.path());
        let datos = tmp.path().join("datos");
        fs::create_dir_all(&datos).unwrap();
        fs::write(datos.join("tablero.db"), b"base").unwrap();
        let mut m = a_prueba(0);
        let sin_migrar = |_: &str| Some(false);
        // Primer y segundo intento: solo se cuentan.
        for n in 1..=2 {
            assert_eq!(
                decidir_al_abrir(&mut m, &programa, "0.5.0", true, sin_migrar),
                AlAbrir::Seguir
            );
            assert_eq!(m.a_prueba.as_ref().unwrap().intentos, n);
        }
        // Tercero: vuelve.
        let AlAbrir::Volver(v) = decidir_al_abrir(&mut m, &programa, "0.5.0", true, sin_migrar)
        else {
            panic!("debía volver");
        };
        assert_eq!(v.anterior.as_deref(), Some("0.4.3"));
        guardar(&datos, &m).unwrap();
        let config = datos.join("config.toml");
        let mensaje = volver(&datos, &programa, &config, &v).unwrap();
        assert_eq!(
            mensaje,
            "La versión 0.5.0 no abrió bien en este PC; volvimos a la 0.4.3. No se perdió nada."
        );
        for p in PROGRAMAS {
            assert_eq!(
                fs::read_to_string(programa.join(p)).unwrap(),
                format!("viejo {p}")
            );
        }
        assert_eq!(fs::read(datos.join("tablero.db")).unwrap(), b"base");
        assert!(
            !config.exists(),
            "una anterior que sabe volver no cambia el modo"
        );
        let m = leer(&datos);
        assert_eq!(m.a_prueba, None);
        assert_eq!(m.descartada.as_deref(), Some("0.5.0"));
        assert_eq!(m.volvimos.as_deref(), Some(mensaje.as_str()));
        // Al abrir la anterior: lo que quedó de la nueva se borra (ya no hay prueba) y no se vuelve a poner sola.
        let mut m2 = m.clone();
        assert_eq!(
            decidir_al_abrir(&mut m2, &programa, "0.4.3", true, sin_migrar),
            AlAbrir::Seguir
        );
        assert_eq!(m2.a_prueba, None);
        assert_eq!(borrar_viejos(&programa), 4);
        for p in PROGRAMAS {
            assert_eq!(
                fs::read_to_string(programa.join(p)).unwrap(),
                format!("viejo {p}")
            );
        }
    }

    #[test]
    fn si_la_nueva_ya_puso_al_dia_la_base_no_vuelve_y_avisa_una_vez() {
        let tmp = ::pruebas::carpeta();
        let programa = programa_con_viejos(tmp.path());
        for (migro, porque) in [
            (Some(true), "ya puso al día la base"),
            (None, "no se pudo revisar la base"),
        ] {
            let mut m = a_prueba(2);
            let AlAbrir::Avisar(t) = decidir_al_abrir(&mut m, &programa, "0.5.0", true, |_| migro)
            else {
                panic!("debía avisar");
            };
            assert!(t.contains("Hay que instalar a mano"), "{t}");
            assert!(t.contains(porque), "{t}");
            assert_eq!(m.a_prueba, None);
            // Ya avisado: la próxima vez no vuelve a quedar a prueba ni a avisar.
            assert_eq!(
                decidir_al_abrir(&mut m, &programa, "0.5.0", true, |_| migro),
                AlAbrir::Seguir
            );
            assert_eq!(m.a_prueba, None);
        }
        // Sin los programas de antes, tampoco.
        let mut m = a_prueba(2);
        fs::remove_file(programa.join("BuildDesk.exe.viejo")).unwrap();
        let AlAbrir::Avisar(t) =
            decidir_al_abrir(&mut m, &programa, "0.5.0", true, |_| Some(false))
        else {
            panic!("debía avisar");
        };
        assert!(t.contains("ya no están los programas"), "{t}");
    }

    /// La versión que abre bien deja de estar a prueba y se borran los programas de la anterior; mientras está a
    /// prueba se guardan.
    #[test]
    fn al_abrir_bien_deja_la_prueba_y_recien_ahi_se_borran_los_viejos() {
        let tmp = ::pruebas::carpeta();
        let programa = programa_con_viejos(tmp.path());
        let mut m = a_prueba(1);
        m.descartada = Some("0.5.0".into());
        assert!(confirmar_en(&mut m, "0.5.0"));
        assert_eq!(m.a_prueba, None);
        assert_eq!(m.abierta.as_deref(), Some("0.5.0"));
        assert_eq!(m.descartada, None, "instalada a mano y abrió bien");
        // Sin prueba, otra vez: no hay nada que borrar de una prueba.
        assert!(!confirmar_en(&mut m, "0.5.0"));
        assert_eq!(borrar_viejos(&programa), 2);
    }

    /// Una anterior de antes de la 0.4.3 no deja la marca: la versión nueva queda a prueba sola si encuentra los
    /// programas de antes; instalada a mano (sin `.viejo`) o recién instalada, no.
    #[test]
    fn sin_marca_de_la_anterior_queda_a_prueba_si_estan_sus_programas() {
        let tmp = ::pruebas::carpeta();
        let programa = programa_con_viejos(tmp.path());
        // Un conector más viejo que sigue tomado (`.viejo`) y el de esta vez (`.2.viejo`): vale el más reciente.
        fs::rename(
            programa.join("builddesk-consola.exe.viejo"),
            programa.join("builddesk-consola.exe.2.viejo"),
        )
        .unwrap();
        fs::write(programa.join("builddesk-consola.exe.viejo"), "mas viejo").unwrap();
        let mut m = Marca::default();
        assert_eq!(
            decidir_al_abrir(&mut m, &programa, "0.4.3", true, |_| Some(false)),
            AlAbrir::Seguir
        );
        let p = m.a_prueba.clone().unwrap();
        assert_eq!(
            (p.version.as_str(), p.intentos, p.anterior),
            ("0.4.3", 1, None)
        );
        assert_eq!(
            p.viejos,
            ["BuildDesk.exe.viejo", "builddesk-consola.exe.2.viejo"]
        );
        // Al tercer intento vuelve; como la anterior no sabe volver, queda en «avisar» y lo dice.
        decidir_al_abrir(&mut m, &programa, "0.4.3", true, |_| Some(false));
        let AlAbrir::Volver(v) =
            decidir_al_abrir(&mut m, &programa, "0.4.3", true, |_| Some(false))
        else {
            panic!("debía volver");
        };
        let datos = tmp.path().join("datos");
        let config = datos.join("config.toml");
        fs::create_dir_all(&datos).unwrap();
        nucleo::config::Config::de_fabrica()
            .guardar(&config)
            .unwrap();
        let mensaje = volver(&datos, &programa, &config, &v).unwrap();
        assert!(mensaje.starts_with(
            "La versión 0.4.3 no abrió bien en este PC; volvimos a la versión anterior."
        ));
        assert!(mensaje.contains("Avisar y yo toco Actualizar"));
        assert_eq!(
            nucleo::config::Config::cargar(&config)
                .unwrap()
                .actualizar_actual()
                .modo,
            "avisar"
        );
        assert_eq!(
            fs::read_to_string(programa.join("builddesk-consola.exe")).unwrap(),
            "viejo builddesk-consola.exe"
        );

        // Instalada a mano (sin `.viejo`) o recién instalada: no queda a prueba.
        let tmp = ::pruebas::carpeta();
        let solo = tmp.path().join("programa");
        fs::create_dir_all(&solo).unwrap();
        let mut m = Marca::default();
        decidir_al_abrir(&mut m, &solo, "0.4.3", true, |_| Some(false));
        assert_eq!(m.a_prueba, None);
        let programa = programa_con_viejos(tmp.path());
        let mut m = Marca::default();
        decidir_al_abrir(&mut m, &programa, "0.4.3", false, |_| Some(false));
        assert_eq!(m.a_prueba, None);
        assert_eq!(
            m.entendida.as_deref(),
            Some("0.4.3"),
            "recién instalado: sin tarjeta"
        );
        // Ya abrió bien antes: tampoco.
        let mut m = Marca {
            abierta: Some("0.4.3".into()),
            ..Default::default()
        };
        decidir_al_abrir(&mut m, &programa, "0.4.3", true, |_| Some(false));
        assert_eq!(m.a_prueba, None);
    }

    #[test]
    fn la_prueba_de_otra_version_no_vale() {
        let tmp = ::pruebas::carpeta();
        let programa = programa_con_viejos(tmp.path());
        let mut m = a_prueba(2);
        m.abierta = Some("0.4.3".into());
        // La anterior abre (se volvió atrás): su propia versión ya abrió bien, nada a prueba.
        assert_eq!(
            decidir_al_abrir(&mut m, &programa, "0.4.3", true, |_| Some(false)),
            AlAbrir::Seguir
        );
        assert_eq!(m.a_prueba, None);
    }

    #[tokio::test]
    async fn las_migraciones_de_la_version_nueva_se_ven_por_su_hora() {
        let tmp = ::pruebas::carpeta();
        let base = tmp.path().join("tablero.db");
        assert_eq!(
            migraciones_desde(&base, "2000-01-01 00:00:00").await,
            Some(false)
        );
        nucleo::base::abrir(&base).await.unwrap().close().await;
        assert_eq!(
            migraciones_desde(&base, "2000-01-01 00:00:00").await,
            Some(true)
        );
        assert_eq!(
            migraciones_desde(&base, "9999-01-01 00:00:00").await,
            Some(false)
        );
    }

    #[test]
    fn la_prueba_de_arranque_pide_que_los_dos_programas_respondan() {
        let tmp = ::pruebas::carpeta();
        let bien = |exe: &Path, arg: &str| -> Result<String, String> {
            Ok(if arg == PROBAR_ARRANQUE {
                format!("BuildDesk 0.5.0 {}", exe.display())
            } else {
                "builddesk-consola 0.5.0".into()
            })
        };
        assert_eq!(probar_con(tmp.path(), "", &bien), Ok(()));
        // 0.4.5: una copia de la edición -a no se queda con el BuildDesk de la completa, ni al revés.
        assert!(
            probar_con(tmp.path(), "-a", &bien)
                .unwrap_err()
                .contains("otra edición")
        );
        let bien_a = |_: &Path, arg: &str| -> Result<String, String> {
            Ok(if arg == PROBAR_ARRANQUE {
                "BuildDesk 0.5.0-a".into()
            } else {
                "builddesk-consola 0.5.0".into()
            })
        };
        assert_eq!(probar_con(tmp.path(), "-a", &bien_a), Ok(()));
        assert!(probar_con(tmp.path(), "", &bien_a).is_err());
        let consola_rara = |_: &Path, arg: &str| -> Result<String, String> {
            Ok(if arg == PROBAR_ARRANQUE {
                "BuildDesk".into()
            } else {
                "otra cosa".into()
            })
        };
        assert!(probar_con(tmp.path(), "", &consola_rara).is_err());
        let no_arranca = |_: &Path, _: &str| -> Result<String, String> { Err("no arranca".into()) };
        assert!(
            probar_con(tmp.path(), "", &no_arranca)
                .unwrap_err()
                .contains("BuildDesk.exe")
        );
        // De verdad: un «programa» que no es un programa (como uno al que le falta una DLL) no arranca.
        let programa = programa_con_viejos(tmp.path());
        assert!(probar(&programa).is_err());
    }

    /// Si la versión nueva no arranca en la prueba, en el mismo cierre vuelven los de antes y queda descartada.
    #[test]
    fn si_no_arranca_en_la_prueba_vuelven_los_de_antes_en_el_mismo_cierre() {
        let tmp = ::pruebas::carpeta();
        let programa = tmp.path().join("programa");
        let nuevos = tmp.path().join("nuevos");
        let datos = tmp.path().join("datos");
        for (c, t) in [(&programa, "viejo"), (&nuevos, "nuevo")] {
            fs::create_dir_all(c).unwrap();
            for p in PROGRAMAS {
                fs::write(c.join(p), format!("{t} {p}")).unwrap();
            }
        }
        let viejos = super::super::poner(&programa, &nuevos).unwrap();
        assert_eq!(viejos.len(), 2);
        volver_ya(&datos, &programa, "0.5.0", &viejos, "prueba");
        for p in PROGRAMAS {
            assert_eq!(
                fs::read_to_string(programa.join(p)).unwrap(),
                format!("viejo {p}")
            );
        }
        let m = leer(&datos);
        assert_eq!(m.descartada.as_deref(), Some("0.5.0"));
        assert!(
            m.volvimos
                .unwrap()
                .starts_with("La versión 0.5.0 no abrió bien en este PC; volvimos a la ")
        );
        // Si arranca: queda a prueba con los programas de antes y las notas firmadas.
        empezar(&datos, "0.5.1", "Notas de la 0.5.1.", &viejos);
        let m = leer(&datos);
        let p = m.a_prueba.clone().unwrap();
        assert_eq!((p.version.as_str(), p.intentos), ("0.5.1", 0));
        assert_eq!(
            p.viejos,
            ["BuildDesk.exe.viejo", "builddesk-consola.exe.viejo"]
        );
        assert_eq!(notas_de(&m, "0.5.1"), "Notas de la 0.5.1.");
    }

    #[test]
    fn las_notas_salen_de_la_fila_del_leeme_como_en_publicar() {
        let leeme = "| Versión | Qué | Estado |\n\
                     | Versión 0.4.1 | **Quitar lo repetido** con `código` (n.º 690-700) y más. | Hecha |\n\
                     | Versión 4.0 (0.4.0) | La **pantalla**. | Hecha |\n\
                     | Versión 3.9 | Lo del orquestador. | Hecha |\n";
        assert_eq!(
            notas_del_leeme(leeme, "0.4.1"),
            "Quitar lo repetido con código y más."
        );
        assert_eq!(notas_del_leeme(leeme, "0.4.0"), "La pantalla.");
        assert_eq!(notas_del_leeme(leeme, "0.3.9"), "Lo del orquestador.");
        assert_eq!(notas_del_leeme(leeme, "0.4.9"), "");
        // Sin fila: un texto sencillo.
        assert_eq!(
            notas_de(&Marca::default(), "9.9.9"),
            "Esta versión trae arreglos y mejoras."
        );
    }

    /// La fila de esta versión tiene que estar en el 00-LEEME (de ahí salen sus notas, también en `latest.json`).
    #[test]
    fn la_version_de_este_programa_tiene_sus_notas_en_el_leeme() {
        let n = notas_del_leeme(LEEME, env!("CARGO_PKG_VERSION"));
        assert!(
            !n.is_empty(),
            "falta la fila de esta versión en 00-LEEME-PRIMERO.md"
        );
        assert!(!n.contains("**") && !n.contains('`'));
    }

    /// N.º 891: las notas de la 0.4.3 van en puntos cortos, separados con « · » (la tarjeta de Hoy los muestra en
    /// lista), sin los números de decisión.
    #[test]
    fn las_notas_de_la_0_4_3_van_en_puntos_cortos() {
        let n = notas_del_leeme(LEEME, "0.4.3");
        let puntos: Vec<&str> = n.split(" · ").collect();
        assert!(puntos.len() >= 10, "{n}");
        for p in &puntos {
            assert!(
                !p.trim().is_empty() && p.chars().count() <= 260,
                "punto largo o vacío: {p}"
            );
        }
        assert!(!n.contains("n.º"));
    }
}
