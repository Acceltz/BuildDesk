//! El celular por cable (paso 4.6d, mitad «cable»): habla ADB por USB **dentro del programa** con la librería
//! `rsadb` (Rust puro, sin adb.exe, sin libusb), igual que lo haría `adb pull`. Solo lee dentro de la carpeta de
//! WhatsApp del celular y nunca escribe en él.
//!
//! - [`conectar`]: busca el celular, se presenta con la llave de este PC (el celular pregunta una vez «¿Permitir
//!   depuración USB?») y entrega un [`Cable`], que es un [`Celular`].
//! - [`Cable`]: `listar` y `traer` como la carpeta copiada a mano; `traer` revisa antes el espacio del disco, trae por
//!   tandas (no carga el archivo en memoria), avisa cómo va y deja el archivo solo cuando llegó completo.
//!
//! Los métodos de [`Cable`] bloquean: van en un hilo aparte (`spawn_blocking`), nunca dentro de una tarea `async`.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::StreamExt;
use rsadb::services::sync::{S_IFDIR, S_IFMT, S_IFREG};
use serde::Serialize;

use crate::celular::Celular;

/// La carpeta de WhatsApp del celular desde Android 11 (las rutas de [`Celular`] son relativas a ella).
pub const CARPETA: &str = "/sdcard/Android/media/com.whatsapp/WhatsApp";
/// Donde estaba antes (celulares o WhatsApp viejos): se usa solo si la de arriba no existe.
const CARPETA_VIEJA: &str = "/sdcard/WhatsApp";
/// Cuánto se espera a que el usuario toque «Permitir» en el celular antes de volver a preguntar.
pub const ESPERA_PERMISO: Duration = Duration::from_secs(60);
/// Plazo para todo [`conectar`]: si el celular no contesta ni el saludo (adb «offline», celular reiniciando), se suelta
/// el USB y quien llama vuelve a intentar.
pub const PLAZO: Duration = Duration::from_secs(90);
/// Cada cuánto se avisa el avance de un archivo grande.
const AVISO_CADA: u64 = 4 * 1024 * 1024;
/// El nombre con que el celular muestra a este PC en «Opciones de desarrollador» (nada del PC ni del usuario).
const NOMBRE_LLAVE: &str = "tablero@obras";
/// La llave de este PC para el celular, cifrada con DPAPI en `claves\cable-adb.bin` (como las de correo).
const CLAVE_LLAVE: &str = "cable-adb";

/// En qué va [`conectar`].
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", tag = "fase")]
pub enum Fase {
    /// Mirando si hay un celular con la depuración USB prendida.
    Buscando,
    /// Lo encontró y espera que el usuario toque «Permitir» en el celular.
    Esperando,
    /// Listo.
    Conectado { modelo: String },
}

/// Por qué no se conectó.
#[derive(Debug, Clone, PartialEq)]
pub enum Falla {
    /// No hay ningún celular con la depuración USB prendida (se puede seguir buscando).
    SinCelular,
    /// El usuario no tocó «Permitir» a tiempo (se puede volver a preguntar).
    SinPermiso,
    /// Algo que puede arreglarse solo o que el usuario arregla sin volver a tocar «Buscar» (otro programa tiene el
    /// celular, el controlador de Windows, un corte del USB, el celular no responde): se muestra y se sigue buscando.
    Reintentable(String),
    /// Otra cosa, ya explicada en español (se deja de buscar).
    Otra(String),
}

impl fmt::Display for Falla {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Falla::SinCelular => f.write_str(SIN_CELULAR),
            Falla::SinPermiso => f.write_str(SIN_PERMISO),
            Falla::Reintentable(t) | Falla::Otra(t) => f.write_str(t),
        }
    }
}

const SIN_CELULAR: &str = "No se encuentra el celular. Revise que esté conectado con el cable, desbloqueado y con la \
     depuración USB prendida. Si el celular pregunta para qué es el cable, escoja «Transferir archivos».";
pub const NO_RESPONDE: &str =
    "El celular no responde. Desconecte el cable, desbloquee el celular y vuelva a conectarlo.";
const SIN_PERMISO: &str = "El celular no dio permiso. Desbloquéelo y, en «¿Permitir depuración USB?», marque «Permitir \
     siempre desde esta computadora» y toque «Permitir».";

/// Cómo va un archivo que se está trayendo.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Avance {
    /// La ruta dentro de la carpeta de WhatsApp.
    pub archivo: String,
    pub hecho: u64,
    pub total: u64,
}

/// A quién se le avisa el avance.
pub type Aviso = Arc<dyn Fn(&Avance) + Send + Sync>;

/// Un archivo del celular, con su fecha (segundos desde 1970).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Archivo {
    pub nombre: String,
    pub tamano: u64,
    pub fecha: i64,
}

/// Lo que hay de la copia de WhatsApp en el celular (para decirle al usuario qué falta).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Copia {
    /// La copia cifrada de extremo a extremo que se puede abrir con la clave de 64 dígitos.
    pub cifrada: Option<Archivo>,
    /// Hay copias, pero ninguna `.crypt15`: la copia cifrada de extremo a extremo está apagada.
    pub otras: bool,
}

/// Lo que el [`Cable`] necesita del celular (así las pruebas usan uno de mentira). Errores ya en español.
trait Puerta: Send + Sync {
    /// Lo que hay en una carpeta: nombre, tipo (modo Unix), tamaño y fecha.
    fn lista(&self, ruta: &str) -> io::Result<Vec<(String, u32, u64, i64)>>;
    /// Tipo y tamaño de una ruta (tipo 0: no existe).
    fn ficha(&self, ruta: &str) -> io::Result<(u32, u64)>;
    /// Trae un archivo por tandas: `cada` recibe cada pedazo.
    fn bajar(&self, ruta: &str, cada: &mut dyn FnMut(&[u8]) -> io::Result<()>) -> io::Result<()>;
    /// ¿Sigue conectado?
    fn vivo(&self) -> bool;
    /// Corta la conexión (todos los clones del [`Cable`] quedan desconectados y sueltan el USB).
    fn cerrar(&self);
}

/// El celular conectado por cable. Se puede clonar (es la misma conexión).
#[derive(Clone)]
pub struct Cable {
    puerta: Arc<dyn Puerta>,
    base: String,
    modelo: String,
    aviso: Arc<Mutex<Option<Aviso>>>,
}

impl fmt::Debug for Cable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cable")
            .field("modelo", &self.modelo)
            .finish()
    }
}

/// Busca el celular y se conecta (una vez: quien llama vuelve a intentar si es [`Falla::SinCelular`],
/// [`Falla::SinPermiso`] o [`Falla::Reintentable`]). La llave de este PC va cifrada en `claves\` de la carpeta de datos
/// (nunca en el repositorio); si no hay, se crea, y el celular la pregunta una vez. Todo tiene un plazo ([`PLAZO`]).
/// Debe llamarse dentro de tokio.
pub async fn conectar(
    carpeta: &nucleo::carpeta::Carpeta,
    fase: &(dyn Fn(Fase) + Sync),
) -> Result<Cable, Falla> {
    tokio::time::timeout(PLAZO, conectar_sin_plazo(carpeta, fase))
        .await
        .unwrap_or_else(|_| Err(Falla::Reintentable(NO_RESPONDE.into())))
}

async fn conectar_sin_plazo(
    carpeta: &nucleo::carpeta::Carpeta,
    fase: &(dyn Fn(Fase) + Sync),
) -> Result<Cable, Falla> {
    use rsadb::transport::usb;
    fase(Fase::Buscando);
    let lista = usb::list().await.map_err(falla)?;
    let info = uno(lista)?;
    let llave = llave(carpeta)?;
    let puerto = usb::open(&info).await.map_err(falla)?;
    fase(Fase::Esperando);
    let sesion = rsadb::Session::connect(puerto, &llave, ESPERA_PERMISO)
        .await
        .map_err(falla)?;
    let modelo = modelo(&sesion.banner().properties, info.product());
    let puerta = Usb {
        aparato: rsadb::Device::new(sesion),
        tokio: tokio::runtime::Handle::current(),
    };
    // La carpeta de WhatsApp: la de Android 11 en adelante, o la vieja si solo existe esa.
    let es_carpeta =
        async |r| matches!(puerta.ficha_async(r).await, Ok((m, _)) if m & S_IFMT == S_IFDIR);
    let base = if !es_carpeta(CARPETA).await && es_carpeta(CARPETA_VIEJA).await {
        CARPETA_VIEJA
    } else {
        CARPETA
    };
    fase(Fase::Conectado {
        modelo: modelo.clone(),
    });
    Ok(Cable::con(Arc::new(puerta), base, modelo))
}

/// Uno solo: ninguno es «sin celular» y dos o más, confuso (no se sabe de cuál traer).
fn uno<T>(mut lista: Vec<T>) -> Result<T, Falla> {
    match lista.len() {
        0 => Err(Falla::SinCelular),
        1 => Ok(lista.remove(0)),
        n => Err(Falla::Otra(format!(
            "Hay {n} celulares conectados con la depuración USB prendida. Deje conectado solo el suyo."
        ))),
    }
}

/// Qué hacer con un error de la librería al conectar: un corte del USB (el celular se vuelve a presentar al cambiar
/// el modo del cable) es como no tenerlo todavía; otro programa con el celular o el controlador de Windows se
/// muestran y se sigue buscando; lo demás detiene la búsqueda.
fn falla(e: rsadb::Error) -> Falla {
    use rsadb::Error as E;
    match e {
        E::Unauthorized => Falla::SinPermiso,
        E::Disconnected | E::StreamClosed | E::NoDevice(None) => Falla::SinCelular,
        E::ClaimFailed(_) | E::Usb(_) | E::Timeout(_) => Falla::Reintentable(en_espanol(&e)),
        otra => Falla::Otra(en_espanol(&otra)),
    }
}

/// La llave de este PC: la guardada (cifrada) o una nueva. Si la guardó otra cuenta de Windows o se dañó, se hace otra
/// (el celular vuelve a preguntar una vez).
fn llave(carpeta: &nucleo::carpeta::Carpeta) -> Result<rsadb::HostKey, Falla> {
    let mal =
        |e: &dyn fmt::Display| Falla::Otra(format!("No se pudo preparar la llave de este PC: {e}"));
    if let Ok(pem) = nucleo::claves::leer(carpeta, CLAVE_LLAVE)
        && let Ok(k) = rsadb::HostKey::from_pem(&pem, NOMBRE_LLAVE)
    {
        return Ok(k);
    }
    let k = rsadb::HostKey::generate(NOMBRE_LLAVE).map_err(|e| mal(&en_espanol(&e)))?;
    let pem = k.to_pem().map_err(|e| mal(&en_espanol(&e)))?;
    nucleo::claves::guardar(carpeta, CLAVE_LLAVE, &pem).map_err(|e| mal(&e))?;
    Ok(k)
}

/// El nombre del celular para la pantalla: el modelo que anuncia (p. ej. «SM-A546E»), o el del USB.
fn modelo(propiedades: &BTreeMap<String, String>, usb: Option<&str>) -> String {
    let p = |k: &str| {
        propiedades
            .get(k)
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
    };
    match (p("ro.product.manufacturer"), p("ro.product.model").or(usb)) {
        (Some(marca), Some(m)) if !m.to_lowercase().starts_with(&marca.to_lowercase()) => {
            format!("{marca} {m}")
        }
        (_, Some(m)) => m.to_string(),
        (Some(marca), None) => marca.to_string(),
        (None, None) => "Celular Android".into(),
    }
}

impl Cable {
    fn con(puerta: Arc<dyn Puerta>, base: &str, modelo: String) -> Self {
        Self {
            puerta,
            base: base.into(),
            modelo,
            aviso: Arc::new(Mutex::new(None)),
        }
    }

    /// El modelo del celular, para la pantalla.
    pub fn modelo(&self) -> &str {
        &self.modelo
    }

    /// ¿Sigue conectado? (si se soltó el cable, no).
    pub fn vivo(&self) -> bool {
        self.puerta.vivo()
    }

    /// Corta la conexión de verdad: sirve para todos los clones (también los que tiene quien está trayendo, que
    /// fallan y borran su `.parcial`) y suelta el USB para otra búsqueda.
    pub fn cerrar(&self) {
        self.puerta.cerrar();
    }

    /// A quién avisarle el avance de lo que se trae (vale para todos los clones).
    pub fn al_avanzar(&self, aviso: Option<Aviso>) {
        *self.aviso.lock().unwrap_or_else(|e| e.into_inner()) = aviso;
    }

    /// La ruta completa en el celular, sin dejar salir de la carpeta de WhatsApp (la misma regla que la carpeta a mano).
    fn dentro(&self, ruta: &str) -> io::Result<String> {
        Ok(std::iter::once(self.base.as_str())
            .chain(crate::celular::partes(ruta)?)
            .collect::<Vec<_>>()
            .join("/"))
    }

    /// ¿Está la copia cifrada? Mira `Databases`: `msgstore.db.crypt15` es la de extremo a extremo.
    pub fn copia(&self) -> io::Result<Copia> {
        let lista = self.puerta.lista(&self.dentro("Databases")?)?;
        let archivos: Vec<_> = lista
            .into_iter()
            .filter(|(_, modo, _, _)| modo & S_IFMT == S_IFREG)
            .collect();
        let cifrada = archivos
            .iter()
            .find(|(n, ..)| n == "msgstore.db.crypt15")
            .map(|(n, _, t, f)| Archivo {
                nombre: n.clone(),
                tamano: *t,
                fecha: *f,
            });
        let otras = cifrada.is_none() && archivos.iter().any(|(n, ..)| n.starts_with("msgstore"));
        Ok(Copia { cifrada, otras })
    }

    fn avisar(&self, a: &Avance) {
        let aviso = self.aviso.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(f) = aviso {
            f(a);
        }
    }
}

impl Celular for Cable {
    fn listar(&self, carpeta: &str) -> io::Result<Vec<(String, u64)>> {
        let mut lista: Vec<(String, u64)> = self
            .puerta
            .lista(&self.dentro(carpeta)?)?
            .into_iter()
            .filter(|(_, modo, _, _)| modo & S_IFMT == S_IFREG)
            .map(|(n, _, t, _)| (n, t))
            .collect();
        lista.sort();
        Ok(lista)
    }

    fn traer(&self, ruta: &str, destino: &Path) -> io::Result<()> {
        let completa = self.dentro(ruta)?;
        let (modo, total) = self.puerta.ficha(&completa)?;
        if modo & S_IFMT != S_IFREG {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("No está en el celular: {ruta}"),
            ));
        }
        let carpeta = destino.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(carpeta)?;
        if let Some((libre, _)) = nucleo::disco::espacio(carpeta)
            && libre < total.saturating_add(nucleo::disco::PARAR)
        {
            return Err(io::Error::other(format!(
                "No hay espacio en el disco para traer {ruta}: pesa {}, quedan {} libres y se dejan 2 GB para \
                 la base y Windows. Libere espacio (Configuración → Espacio) y vuelva a intentar.",
                legible(total),
                legible(libre)
            )));
        }
        // Se escribe aparte y se cambia de nombre al final: un archivo a medias nunca queda con el nombre bueno.
        let parcial = PathBuf::from(format!("{}.parcial", destino.display()));
        let hecho = (|| {
            let mut salida = io::BufWriter::new(std::fs::File::create(&parcial)?);
            let mut avance = Avance {
                archivo: ruta.into(),
                hecho: 0,
                total,
            };
            self.avisar(&avance);
            let mut ultimo = 0;
            self.puerta.bajar(&completa, &mut |pedazo| {
                salida.write_all(pedazo)?;
                avance.hecho += pedazo.len() as u64;
                if avance.hecho - ultimo >= AVISO_CADA {
                    ultimo = avance.hecho;
                    self.avisar(&avance);
                }
                Ok(())
            })?;
            salida
                .into_inner()
                .map_err(|e| e.into_error())?
                .sync_all()?;
            if avance.hecho < total {
                return Err(io::Error::other(format!(
                    "{ruta} llegó incompleto ({} de {}). Vuelva a intentar.",
                    legible(avance.hecho),
                    legible(total)
                )));
            }
            if avance.hecho > total {
                return Err(io::Error::other(format!(
                    "{ruta} cambió mientras se traía (quizá WhatsApp estaba haciendo la copia). Vuelva a intentar."
                )));
            }
            self.avisar(&avance);
            std::fs::rename(&parcial, destino)
        })();
        if hecho.is_err() {
            let _ = std::fs::remove_file(&parcial);
            // Ya no se trae nada: el aviso en cero quita la barra de la pantalla.
            self.avisar(&Avance {
                archivo: ruta.into(),
                hecho: 0,
                total: 0,
            });
        }
        hecho
    }
}

/// «312 MB», para los mensajes.
fn legible(n: u64) -> String {
    const MB: u64 = 1024 * 1024;
    match n {
        n if n >= 1024 * MB => format!("{:.1} GB", n as f64 / (1024 * MB) as f64),
        n if n >= MB => format!("{} MB", n / MB),
        n => format!("{} KB", n.div_ceil(1024)),
    }
}

/// Lo que dice la librería, en español sencillo.
pub fn en_espanol(e: &rsadb::Error) -> String {
    use rsadb::Error as E;
    match e {
        E::NoDevice(None) => SIN_CELULAR.into(),
        E::NoDevice(Some(_)) => {
            "Hay más de un celular conectado con la depuración USB prendida. Deje conectado solo el suyo.".into()
        }
        E::Unauthorized => SIN_PERMISO.into(),
        E::ClaimFailed(_) => "Otro programa está usando la conexión del celular (por ejemplo Android Studio, «adb» o \
             el programa del fabricante). Ciérrelo, desconecte y vuelva a conectar el cable, e intente otra vez."
            .into(),
        E::Disconnected | E::StreamClosed => {
            "Se perdió la conexión con el celular (¿se soltó el cable o se bloqueó?). Conéctelo otra vez y vuelva a \
             intentar."
                .into()
        }
        E::Usb(t) if t.contains("WinUSB") || t.to_lowercase().contains("driver") => {
            "Windows tiene otro controlador para la depuración USB de este celular (el del fabricante), y el Tablero \
             necesita el de Windows (WinUSB). Vea «Si no lo encuentra» en esta misma pantalla."
                .into()
        }
        E::Usb(t) => format!("Falla del USB ({t}). Pruebe con otro cable u otro puerto del PC."),
        E::RemoteFailure(t) if t.contains("No such file") => "Eso no está en el celular.".into(),
        E::RemoteFailure(t) if t.contains("ermission denied") => {
            "El celular no deja leer eso (solo se puede la carpeta de WhatsApp).".into()
        }
        E::RemoteFailure(t) => format!("El celular respondió con un error: {t}"),
        E::ServiceRefused { .. } => {
            "El celular no dejó leer sus archivos. Desconecte y vuelva a conectar el cable.".into()
        }
        E::Timeout(_) => "El celular no respondió a tiempo. Desconecte y vuelva a conectar el cable.".into(),
        E::Unsupported(_) => "Este celular pide una forma de conectarse que el Tablero todavía no conoce.".into(),
        E::Io(e) => format!("Falla al leer o escribir: {e}"),
        E::Key(t) => format!("Falla con la llave de este PC: {t}"),
        otra => format!("Falla al hablar con el celular: {otra}"),
    }
}

fn a_io(e: rsadb::Error) -> io::Error {
    let tipo = match e {
        rsadb::Error::Disconnected | rsadb::Error::StreamClosed => io::ErrorKind::NotConnected,
        rsadb::Error::RemoteFailure(ref t) if t.contains("No such file") => io::ErrorKind::NotFound,
        _ => io::ErrorKind::Other,
    };
    io::Error::new(tipo, en_espanol(&e))
}

/// El celular de verdad, por USB.
struct Usb {
    aparato: rsadb::Device<rsadb::Session>,
    tokio: tokio::runtime::Handle,
}

impl Usb {
    async fn ficha_async(&self, ruta: &str) -> io::Result<(u32, u64)> {
        let f = self.aparato.stat(ruta).await.map_err(a_io)?;
        Ok(if f.exists() { (f.mode, f.size) } else { (0, 0) })
    }
}

impl Puerta for Usb {
    fn lista(&self, ruta: &str) -> io::Result<Vec<(String, u32, u64, i64)>> {
        let lista = self
            .tokio
            .block_on(self.aparato.list_dir(ruta))
            .map_err(a_io)?;
        Ok(lista
            .into_iter()
            .filter(|e| e.name != "." && e.name != "..")
            .map(|e| (e.name, e.mode, e.size, e.mtime))
            .collect())
    }

    fn ficha(&self, ruta: &str) -> io::Result<(u32, u64)> {
        self.tokio.block_on(self.ficha_async(ruta))
    }

    fn bajar(&self, ruta: &str, cada: &mut dyn FnMut(&[u8]) -> io::Result<()>) -> io::Result<()> {
        self.tokio.block_on(async {
            let mut tandas = std::pin::pin!(self.aparato.pull(ruta).await.map_err(a_io)?);
            while let Some(t) = tandas.next().await {
                cada(&t.map_err(a_io)?)?;
            }
            Ok(())
        })
    }

    fn vivo(&self) -> bool {
        self.aparato.connection().is_alive()
    }

    fn cerrar(&self) {
        self.aparato.connection().close();
    }
}

/// Un celular de mentira con esos archivos (rutas dentro de la carpeta de WhatsApp), para las pruebas de quien use
/// el cable sin un celular de verdad. [`Cable::cerrar`] lo deja desconectado (como soltar el cable).
#[doc(hidden)]
pub fn de_mentira(archivos: &[(&str, &[u8])]) -> Cable {
    mentira(archivos, None, None)
}

fn mentira(archivos: &[(&str, &[u8])], cortar: Option<usize>, anunciado: Option<u64>) -> Cable {
    let m = Mentira {
        archivos: archivos
            .iter()
            .map(|(r, c)| (format!("{CARPETA}/{r}"), c.to_vec()))
            .collect(),
        cortar,
        anunciado,
        cerrado: AtomicBool::new(false),
    };
    Cable::con(Arc::new(m), CARPETA, "Celular de prueba".into())
}

/// Un celular de mentira: archivos en memoria (ruta completa → contenido), traídos de a 3 bytes.
struct Mentira {
    archivos: BTreeMap<String, Vec<u8>>,
    /// Se corta después de tantos bytes (como si se soltara el cable).
    cortar: Option<usize>,
    /// El tamaño que dice tener cada archivo, si no es el de verdad (el celular corta sin error, o el archivo crece).
    anunciado: Option<u64>,
    cerrado: AtomicBool,
}

impl Mentira {
    fn abierto(&self) -> io::Result<()> {
        if self.cerrado.load(Ordering::SeqCst) {
            return Err(a_io(rsadb::Error::StreamClosed));
        }
        Ok(())
    }
}

impl Puerta for Mentira {
    fn lista(&self, ruta: &str) -> io::Result<Vec<(String, u32, u64, i64)>> {
        self.abierto()?;
        let pre = format!("{ruta}/");
        Ok(self
            .archivos
            .iter()
            .filter_map(|(r, c)| {
                let n = r.strip_prefix(&pre)?;
                Some(match n.split_once('/') {
                    Some((dir, _)) => (dir.to_string(), S_IFDIR | 0o755, 0, 0),
                    None => (
                        n.to_string(),
                        S_IFREG | 0o644,
                        c.len() as u64,
                        1_765_000_000,
                    ),
                })
            })
            .collect())
    }
    fn ficha(&self, ruta: &str) -> io::Result<(u32, u64)> {
        self.abierto()?;
        Ok(self.archivos.get(ruta).map_or((0, 0), |c| {
            (S_IFREG | 0o644, self.anunciado.unwrap_or(c.len() as u64))
        }))
    }
    fn bajar(&self, ruta: &str, cada: &mut dyn FnMut(&[u8]) -> io::Result<()>) -> io::Result<()> {
        let c = self
            .archivos
            .get(ruta)
            .ok_or_else(|| a_io(rsadb::Error::RemoteFailure("No such file".into())))?;
        for (i, t) in c.chunks(3).enumerate() {
            self.abierto()?;
            if self.cortar.is_some_and(|n| i * 3 >= n) {
                return Err(a_io(rsadb::Error::Disconnected));
            }
            cada(t)?;
        }
        Ok(())
    }
    fn vivo(&self) -> bool {
        !self.cerrado.load(Ordering::SeqCst)
    }
    fn cerrar(&self) {
        self.cerrado.store(true, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn cable(archivos: &[(&str, &[u8])], cortar: Option<usize>) -> Cable {
        mentira(archivos, cortar, None)
    }

    #[test]
    fn lista_solo_archivos_y_no_deja_salir_de_la_carpeta() {
        let c = cable(
            &[
                ("Databases/msgstore.db.crypt15", b"cifrada"),
                ("Databases/viejas/msgstore-2026-12-01.1.db.crypt15", b"x"),
            ],
            None,
        );
        assert_eq!(
            c.listar("Databases").unwrap(),
            vec![("msgstore.db.crypt15".to_string(), 7)]
        );
        assert_eq!(c.listar("/Databases/").unwrap().len(), 1, "barras de sobra");
        // La regla es la de celular::partes (probada allí); aquí, que se usa antes de pedirle nada al celular.
        for mala in ["../", "C:/Windows"] {
            assert_eq!(
                c.listar(mala).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
            let e = c.traer(mala, Path::new("nada")).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{mala}");
        }
        assert_eq!(
            c.dentro("Media/WhatsApp Images").unwrap(),
            format!("{CARPETA}/Media/WhatsApp Images")
        );
        assert_eq!(c.dentro("").unwrap(), CARPETA);
    }

    #[test]
    fn trae_por_tandas_avisa_y_reemplaza() {
        let tmp = tempfile::tempdir().unwrap();
        let contenido: Vec<u8> = (0..=255).cycle().take(10_000).collect();
        let c = cable(&[("Databases/msgstore.db.crypt15", &contenido)], None);
        let vistos = Arc::new(Mutex::new(Vec::new()));
        let v = vistos.clone();
        // El aviso puesto en un clon vale para el otro (es la misma conexión).
        c.clone().al_avanzar(Some(Arc::new(move |a: &Avance| {
            v.lock().unwrap().push(a.clone())
        })));
        let destino = tmp.path().join("copia").join("msgstore.db.crypt15");
        std::fs::create_dir_all(destino.parent().unwrap()).unwrap();
        std::fs::write(&destino, b"vieja").unwrap();
        let dyn_c: Box<dyn Celular> = Box::new(c.clone());
        dyn_c
            .traer("Databases/msgstore.db.crypt15", &destino)
            .unwrap();
        assert_eq!(std::fs::read(&destino).unwrap(), contenido);
        let vistos = vistos.lock().unwrap();
        assert_eq!(
            vistos.first().map(|a| (a.hecho, a.total)),
            Some((0, 10_000))
        );
        assert_eq!(
            vistos.last().map(|a| (a.hecho, a.total)),
            Some((10_000, 10_000))
        );
        assert_eq!(vistos[0].archivo, "Databases/msgstore.db.crypt15");
        assert!(
            !tmp.path()
                .join("copia/msgstore.db.crypt15.parcial")
                .exists()
        );
        // Lo que no está.
        let e = c.traer("Databases/no-esta.crypt15", &destino).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::NotFound);
        assert_eq!(
            std::fs::read(&destino).unwrap(),
            contenido,
            "no tocó lo que ya estaba"
        );
    }

    #[test]
    fn si_se_suelta_el_cable_no_queda_nada_a_medias() {
        let tmp = tempfile::tempdir().unwrap();
        let c = cable(
            &[("Media/WhatsApp Images/IMG-1.jpg", b"0123456789")],
            Some(6),
        );
        let destino = tmp.path().join("IMG-1.jpg");
        let ultimo = Arc::new(Mutex::new(None));
        let u = ultimo.clone();
        c.al_avanzar(Some(Arc::new(move |a: &Avance| {
            *u.lock().unwrap() = Some((a.hecho, a.total))
        })));
        let e = c
            .traer("Media/WhatsApp Images/IMG-1.jpg", &destino)
            .unwrap_err();
        assert_eq!(
            *ultimo.lock().unwrap(),
            Some((0, 0)),
            "al fallar avisa que ya no trae nada"
        );
        assert_eq!(e.kind(), io::ErrorKind::NotConnected);
        assert!(e.to_string().contains("Se perdió la conexión"), "{e}");
        assert!(!destino.exists());
        assert!(!tmp.path().join("IMG-1.jpg.parcial").exists());
    }

    #[test]
    fn sin_espacio_no_trae() {
        let tmp = tempfile::tempdir().unwrap();
        let c = cable(&[("Databases/msgstore.db.crypt15", b"cifrada")], None);
        nucleo::disco::simular(tmp.path(), Some(nucleo::disco::PARAR + 3));
        let destino = tmp.path().join("msgstore.db.crypt15");
        let e = c
            .traer("Databases/msgstore.db.crypt15", &destino)
            .unwrap_err();
        assert!(e.to_string().contains("No hay espacio en el disco"), "{e}");
        assert!(!destino.exists());
        nucleo::disco::simular(tmp.path(), Some(nucleo::disco::PARAR + 7));
        c.traer("Databases/msgstore.db.crypt15", &destino).unwrap();
        nucleo::disco::simular(tmp.path(), None);
    }

    #[test]
    fn dice_si_esta_la_copia_cifrada() {
        let c = cable(
            &[
                ("Databases/msgstore.db.crypt15", b"cifrada"),
                ("Databases/msgstore.db.crypt14", b"x"),
            ],
            None,
        );
        let copia = c.copia().unwrap();
        assert_eq!(
            copia
                .cifrada
                .as_ref()
                .map(|a| (a.nombre.as_str(), a.tamano)),
            Some(("msgstore.db.crypt15", 7))
        );
        assert!(!copia.otras);
        let c = cable(&[("Databases/msgstore.db.crypt14", b"x")], None);
        assert_eq!(
            c.copia().unwrap(),
            Copia {
                cifrada: None,
                otras: true
            }
        );
        let c = cable(&[], None);
        assert_eq!(
            c.copia().unwrap(),
            Copia {
                cifrada: None,
                otras: false
            }
        );
    }

    #[test]
    fn solo_queda_con_su_nombre_si_llego_completo() {
        let tmp = tempfile::tempdir().unwrap();
        let destino = tmp.path().join("msgstore.db.crypt15");
        let parcial = tmp.path().join("msgstore.db.crypt15.parcial");
        // El celular dice 20 bytes y entrega 10 sin error.
        let c = mentira(
            &[("Databases/msgstore.db.crypt15", b"0123456789")],
            None,
            Some(20),
        );
        let e = c
            .traer("Databases/msgstore.db.crypt15", &destino)
            .unwrap_err();
        assert!(e.to_string().contains("incompleto"), "{e}");
        assert!(!destino.exists() && !parcial.exists());
        // Dice 5 y entrega 10: el archivo cambió mientras se traía.
        let c = mentira(
            &[("Databases/msgstore.db.crypt15", b"0123456789")],
            None,
            Some(5),
        );
        let e = c
            .traer("Databases/msgstore.db.crypt15", &destino)
            .unwrap_err();
        assert!(e.to_string().contains("cambió mientras se traía"), "{e}");
        assert!(!destino.exists() && !parcial.exists());
    }

    #[test]
    fn cerrar_desconecta_todos_los_clones() {
        let tmp = tempfile::tempdir().unwrap();
        let c = cable(&[("Databases/msgstore.db.crypt15", b"cifrada")], None);
        let otro: Box<dyn Celular> = Box::new(c.clone());
        assert!(c.vivo());
        c.cerrar();
        assert!(!c.vivo());
        let e = otro
            .traer("Databases/msgstore.db.crypt15", &tmp.path().join("x"))
            .unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::NotConnected);
        assert!(otro.listar("Databases").is_err());
    }

    #[test]
    fn un_corte_del_usb_sigue_buscando_y_lo_grave_para() {
        use rsadb::Error as E;
        assert_eq!(
            falla(E::Disconnected),
            Falla::SinCelular,
            "el celular se vuelve a presentar al cambiar el modo del cable"
        );
        assert_eq!(falla(E::StreamClosed), Falla::SinCelular);
        assert_eq!(falla(E::Unauthorized), Falla::SinPermiso);
        assert!(
            matches!(falla(E::ClaimFailed("busy".into())), Falla::Reintentable(t) if t.contains("Otro programa"))
        );
        assert!(
            matches!(falla(E::Usb("not WinUSB".into())), Falla::Reintentable(t) if t.contains("controlador"))
        );
        assert!(
            matches!(falla(E::NoDevice(Some("2 devices".into()))), Falla::Otra(t) if t.contains("más de un celular"))
        );
        assert!(NO_RESPONDE.contains("no responde"));
    }

    #[test]
    fn la_llave_va_cifrada_y_se_reusa() {
        let tmp = tempfile::tempdir().unwrap();
        let carpeta = nucleo::carpeta::Carpeta::en(tmp.path()).unwrap();
        let k = llave(&carpeta).unwrap();
        let guardada = std::fs::read(tmp.path().join("claves").join("cable-adb.bin")).unwrap();
        let pem = k.to_pem().unwrap();
        assert!(
            !String::from_utf8_lossy(&guardada).contains("PRIVATE KEY"),
            "no queda en texto plano"
        );
        assert_eq!(
            llave(&carpeta).unwrap().to_pem().unwrap(),
            pem,
            "la segunda vez es la misma"
        );
    }

    #[test]
    fn sin_celular_o_con_dos_avisa_claro() {
        assert_eq!(uno(Vec::<()>::new()), Err(Falla::SinCelular));
        assert!(Falla::SinCelular.to_string().contains("depuración USB"));
        assert_eq!(uno(vec![7]), Ok(7));
        let Err(Falla::Otra(t)) = uno(vec![1, 2]) else {
            panic!()
        };
        assert!(t.contains("Hay 2 celulares"), "{t}");
    }

    #[test]
    fn los_errores_de_la_libreria_salen_en_espanol() {
        use rsadb::Error as E;
        let casos = [
            (E::NoDevice(None), "No se encuentra el celular"),
            (
                E::NoDevice(Some("2 devices attached".into())),
                "más de un celular",
            ),
            (E::Unauthorized, "Permitir"),
            (E::ClaimFailed("busy".into()), "Otro programa"),
            (E::Disconnected, "Se perdió la conexión"),
            (
                E::Usb("Device driver is \"ssudadb\", not WinUSB or USBCCGP".into()),
                "controlador",
            ),
            (E::Usb("pipe".into()), "otro cable"),
            (
                E::RemoteFailure("open failed: No such file or directory".into()),
                "no está en el celular",
            ),
            (
                E::RemoteFailure("open failed: Permission denied".into()),
                "no deja leer",
            ),
            (E::Timeout("x".into()), "no respondió"),
        ];
        for (e, debe) in casos {
            let t = en_espanol(&e);
            assert!(
                t.to_lowercase().contains(&debe.to_lowercase()),
                "{e:?} → {t}"
            );
        }
        assert_eq!(a_io(E::Disconnected).kind(), io::ErrorKind::NotConnected);
    }

    #[test]
    fn el_modelo_se_lee_bonito() {
        let p = |m: &[(&str, &str)]| {
            m.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<BTreeMap<_, _>>()
        };
        assert_eq!(
            modelo(
                &p(&[
                    ("ro.product.manufacturer", "samsung"),
                    ("ro.product.model", "SM-A546E")
                ]),
                None
            ),
            "samsung SM-A546E"
        );
        assert_eq!(
            modelo(
                &p(&[
                    ("ro.product.manufacturer", "Google"),
                    ("ro.product.model", "Pixel 7")
                ]),
                None
            ),
            "Google Pixel 7"
        );
        assert_eq!(
            modelo(
                &p(&[
                    ("ro.product.manufacturer", "motorola"),
                    ("ro.product.model", "motorola edge")
                ]),
                None
            ),
            "motorola edge"
        );
        assert_eq!(modelo(&p(&[]), Some("Galaxy")), "Galaxy");
        assert_eq!(modelo(&p(&[]), None), "Celular Android");
        assert_eq!(legible(312 * 1024 * 1024), "312 MB");
        assert_eq!(legible(3 * 1024 * 1024 * 1024 / 2), "1.5 GB");
    }
}
