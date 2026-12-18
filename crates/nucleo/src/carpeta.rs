//! La carpeta de datos: dónde está, qué subcarpetas tiene y que no esté sincronizada.

use std::ffi::OsString;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use crate::{Error, Resultado, archivo};

/// Variable de entorno que cambia la carpeta de datos (las pruebas la usan siempre).
pub const VARIABLE: &str = "TABLERO_DATOS";
/// Nombre de la carpeta de datos, junto al programa (decisión del usuario del 2026-12-14).
pub const NOMBRE: &str = "datos";
// ---- 0.4.3 instalador
/// La carpeta propia de BuildDesk dentro de la del usuario de Windows (`C:\Users\<usuario>\BuildDesk`), con
/// `datos` adentro: la de quien lo instala con `BuildDesk-instalar.exe` (pedido del usuario del 2026-12-18).
pub const CARPETA_DEL_USUARIO: &str = "BuildDesk";
/// Un archivo con este nombre (o `portatil.txt`) junto al programa: los datos van al lado aunque `datos` no exista
/// todavía (una copia en una memoria USB, por ejemplo).
pub const PORTATIL: &str = "portatil";
// ---- fin 0.4.3 instalador

const SUBCARPETAS: &[&str] = &[
    "claves",
    "correo",
    "adjuntos",
    "whatsapp",
    "whatsapp/medios",
    "respaldos",
    "registro",
];

/// Ruta de la carpeta de datos ya revisada.
#[derive(Debug, Clone)]
pub struct Carpeta {
    raiz: PathBuf,
    /// 0.4.3 (n.º 885): las claves se cifran para cualquier cuenta de Windows del PC (DPAPI de máquina) solo cuando
    /// los datos van junto al programa, que es lo que usan varias cuentas; en `%USERPROFILE%\BuildDesk\datos`, solo
    /// para esa cuenta.
    claves_de_maquina: bool,
}

impl Carpeta {
    /// Ubica la carpeta ([`ruta_de_datos`]: la variable `TABLERO_DATOS`, `datos` junto al programa o
    /// `%USERPROFILE%\BuildDesk\datos`) y revisa que no esté sincronizada. No crea nada.
    pub fn ubicar() -> Resultado<Self> {
        let programa = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf));
        // 0.4.3 instalador: la carpeta del usuario de Windows, para la copia instalada.
        let raiz = ruta_de_datos(std::env::var_os(VARIABLE), programa.clone(), casa())?;
        revisar_no_sincronizada(&raiz, &raices_sincronizadas())?;
        let claves_de_maquina = junto_al_programa(&raiz, programa.as_deref());
        Ok(Self {
            raiz,
            claves_de_maquina,
        })
    }

    /// Como [`Carpeta::ubicar`], y además crea la carpeta con todas sus subcarpetas.
    pub fn preparar() -> Resultado<Self> {
        let carpeta = Self::ubicar()?;
        carpeta.crear_subcarpetas()?;
        Ok(carpeta)
    }

    fn crear_subcarpetas(&self) -> Resultado<()> {
        for sub in SUBCARPETAS {
            let ruta = self.raiz.join(sub);
            fs::create_dir_all(&ruta).map_err(archivo(ruta))?;
        }
        Ok(())
    }

    /// Para pruebas: una carpeta temporal ya creada, sin mirar la variable.
    #[doc(hidden)]
    pub fn en(raiz: impl Into<PathBuf>) -> Resultado<Self> {
        let carpeta = Self {
            raiz: raiz.into(),
            claves_de_maquina: true,
        };
        carpeta.crear_subcarpetas()?;
        Ok(carpeta)
    }

    /// Para pruebas: la misma carpeta con las claves de una sola cuenta de Windows (como la del instalador).
    #[doc(hidden)]
    pub fn con_claves_de_usuario(mut self) -> Self {
        self.claves_de_maquina = false;
        self
    }

    /// ¿Las claves se cifran para cualquier cuenta de Windows de este PC? (n.º 885)
    pub fn claves_de_maquina(&self) -> bool {
        self.claves_de_maquina
    }

    pub fn raiz(&self) -> &Path {
        &self.raiz
    }
    pub fn config(&self) -> PathBuf {
        self.raiz.join("config.toml")
    }
    pub fn base(&self) -> PathBuf {
        self.raiz.join("tablero.db")
    }
    pub fn claves(&self) -> PathBuf {
        self.raiz.join("claves")
    }
    pub fn respaldos(&self) -> PathBuf {
        self.raiz.join("respaldos")
    }
    pub fn registro(&self) -> PathBuf {
        self.raiz.join("registro")
    }
    pub fn temporal(&self) -> PathBuf {
        self.raiz.join("temporal")
    }

    /// Lo temporal del programa y de lo que abre (SQLite, Claude, la copia del celular) va a `datos\temporal`,
    /// nunca a la carpeta temporal de Windows (pedido del usuario del 2026-12-16). Si la carpeta de datos
    /// todavía no existe no hace nada (no la crea).
    ///
    /// # Safety
    /// Cambia `TMP` y `TEMP` del proceso: llamar al empezar `main`, antes de abrir otros hilos.
    pub unsafe fn usar_temporal_propia(&self) -> Resultado<()> {
        if !self.raiz.is_dir() {
            return Ok(());
        }
        let dir = self.temporal();
        fs::create_dir_all(&dir).map_err(archivo(&dir))?;
        // SAFETY: lo promete quien llama (todavía no hay otros hilos).
        unsafe {
            std::env::set_var("TMP", &dir);
            std::env::set_var("TEMP", &dir);
        }
        Ok(())
    }

    /// Borra de `datos\temporal` lo que lleva más de un día sin tocarse (lo que dejó un cierre a mitad).
    pub fn limpiar_temporal(&self) {
        let ayer = std::time::SystemTime::now() - std::time::Duration::from_secs(24 * 3600);
        self.borrar_temporal_anterior_a(ayer);
    }

    /// Lo que no se puede borrar (abierto por otro proceso) se deja.
    fn borrar_temporal_anterior_a(&self, limite: std::time::SystemTime) {
        let Ok(entradas) = fs::read_dir(self.temporal()) else {
            return;
        };
        for e in entradas.flatten() {
            let tocado = e.metadata().and_then(|m| m.modified());
            if tocado.is_ok_and(|t| t < limite) {
                let ruta = e.path();
                let _ = if ruta.is_dir() {
                    fs::remove_dir_all(&ruta)
                } else {
                    fs::remove_file(&ruta)
                };
            }
        }
    }

    /// Toma el candado del servicio: solo un proceso escribe en la base. El candado se suelta
    /// cuando se suelta el archivo devuelto (o si el proceso muere). Versión 0.4.3: quien lo toma anota quién es
    /// ([`Carpeta::dueno_del_servicio`]).
    pub fn bloquear_servicio(&self) -> Resultado<File> {
        let candado = self.tomar_candado()?;
        self.anotar_dueno();
        Ok(candado)
    }

    /// Versión 0.4.3: quién tiene el candado, en `servicio.quien`: la cuenta de Windows (solo el nombre de usuario),
    /// la hora y el número de proceso. Va aparte porque Windows no deja leer un archivo con candado. Se escribe con el
    /// candado ya tomado, así que el último que lo escribió es quien lo tiene.
    fn anotar_dueno(&self) {
        let ruta = self.raiz.join(QUIEN);
        let texto = format!(
            "cuenta={}\nhora={}\npid={}\n",
            cuenta_de_windows(),
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
            std::process::id()
        );
        if let Err(e) = fs::write(&ruta, texto) {
            tracing::warn!("No se pudo anotar quién tiene abierto BuildDesk: {e}");
        }
    }

    /// Versión 0.4.3: quién anotó por última vez que tiene el candado (sirve solo si el candado está tomado: si no,
    /// es de una vez anterior). `None` si no hay nada anotado (lo abrió una versión de antes).
    pub fn dueno_del_servicio(&self) -> Option<Dueno> {
        let texto = fs::read_to_string(self.raiz.join(QUIEN)).ok()?;
        let campo = |nombre: &str| {
            texto.lines().find_map(|l| {
                l.split_once('=')
                    .filter(|(k, _)| k.trim() == nombre)
                    .map(|(_, v)| v.trim().to_string())
            })
        };
        Some(Dueno {
            cuenta: campo("cuenta").filter(|c| !c.is_empty())?,
            hora: campo("hora").unwrap_or_default(),
            pid: campo("pid").and_then(|p| p.parse().ok()).unwrap_or(0),
        })
    }

    fn tomar_candado(&self) -> Resultado<File> {
        let ruta = self.raiz.join("servicio.candado");
        let candado = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&ruta)
            .map_err(archivo(&ruta))?;
        match candado.try_lock() {
            Ok(()) => Ok(candado),
            Err(fs::TryLockError::WouldBlock) => Err(Error::ServicioYaCorriendo(self.raiz.clone())),
            Err(fs::TryLockError::Error(e)) => Err(archivo(ruta)(e)),
        }
    }

    /// Escribe un archivo en `relativa` (con `/`), creando las carpetas que falten. Si es algo que mandó otra persona
    /// (un correo, un adjunto, un archivo de WhatsApp), queda con la marca de internet ([`marcar_de_internet`]).
    pub fn escribir(&self, relativa: &str, datos: &[u8]) -> Resultado<()> {
        let ruta = self.raiz.join(relativa);
        if let Some(dir) = ruta.parent() {
            fs::create_dir_all(dir).map_err(archivo(dir))?;
        }
        fs::write(&ruta, datos).map_err(archivo(&ruta))?;
        if es_de_otros(relativa) {
            marcar_de_internet(&ruta);
        }
        Ok(())
    }

    /// ¿Hay un servicio corriendo con esta carpeta?
    pub fn servicio_corriendo(&self) -> bool {
        matches!(self.tomar_candado(), Err(Error::ServicioYaCorriendo(_)))
    }
}

/// Versión 0.4.3: el archivo donde quien tiene el candado del servicio anota quién es.
pub const QUIEN: &str = "servicio.quien";

/// Quién tiene abierto BuildDesk (o el servicio de consola) con esta carpeta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dueno {
    /// El nombre de usuario de la cuenta de Windows (sin rutas).
    pub cuenta: String,
    pub hora: String,
    pub pid: u32,
}

impl Dueno {
    /// ¿Es de otra cuenta de Windows? (Windows no distingue mayúsculas en el nombre de usuario.)
    pub fn es_otra_cuenta(&self) -> bool {
        !self.cuenta.eq_ignore_ascii_case(&cuenta_de_windows())
    }
}

/// El nombre de usuario de la cuenta de Windows de ahora (vacío si Windows no lo dice).
pub fn cuenta_de_windows() -> String {
    std::env::var("USERNAME").unwrap_or_default()
}

/// Versión 3.6 (hallazgo 5): las carpetas de `datos` con archivos que mandaron otras personas (n.º 434: también
/// `listas/`, donde se copian adjuntos de correos y chats).
pub const DE_OTROS: [&str; 4] = ["correo/", "adjuntos/", "whatsapp/medios/", "listas/"];

/// Versión 3.6 (n.º 434): se anota en `respaldos` cuando ya se marcó todo lo de antes (ver [`marcar_lo_de_antes`]).
const MARCAS_PUESTAS: &str = "marcas-de-internet.txt";

/// Versión 3.6 (n.º 434): una sola vez, la marca de internet a todo lo que mandaron otros y ya estaba guardado de
/// antes de la 3.6 (o llegó al cargar una copia completa `.builddesk`, que no trae las marcas). Corre por detrás al
/// empezar el servicio; si se corta, la próxima vez empieza de nuevo (marcar dos veces no cambia nada). Devuelve
/// cuántos archivos marcó.
pub fn marcar_lo_de_antes(carpeta: &Carpeta) -> usize {
    let hecho = carpeta.respaldos().join(MARCAS_PUESTAS);
    if hecho.exists() {
        return 0;
    }
    fn recorrer(dir: &Path, n: &mut usize) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(tipo) = e.file_type() else { continue };
            if tipo.is_dir() {
                recorrer(&e.path(), n);
            } else if tipo.is_file() && marcar_de_internet(&e.path()) {
                *n += 1;
            }
        }
    }
    let mut n = 0;
    for d in DE_OTROS {
        recorrer(&carpeta.raiz().join(d), &mut n);
    }
    let _ = fs::create_dir_all(carpeta.respaldos());
    let _ = fs::write(&hecho, format!("{n}\n"));
    n
}

/// Después de cargar una copia completa: sus archivos llegan sin la marca, se vuelve a marcar todo.
pub fn volver_a_marcar(carpeta: &Carpeta) {
    let _ = fs::remove_file(carpeta.respaldos().join(MARCAS_PUESTAS));
}

/// ¿Esa ruta (relativa a la carpeta de datos, con `/` o `\`) es de algo que mandó otra persona?
pub fn es_de_otros(relativa: &str) -> bool {
    let r = relativa.replace('\\', "/");
    DE_OTROS.iter().any(|d| r.starts_with(d))
}

/// Versión 3.6 (hallazgo 5): la marca de internet de Windows (el flujo `<archivo>:Zone.Identifier` con
/// `ZoneId=3`), la misma que pone el navegador a lo descargado: Word abre el documento en vista protegida, Windows
/// avisa antes de correr un programa y Office no corre sus macros. Se pone al guardar lo que mandó otra persona y
/// otra vez al abrirlo con Windows. Si no se puede (un disco que no es NTFS), solo se anota: nunca impide guardar
/// ni abrir. Devuelve si quedó puesta.
pub fn marcar_de_internet(ruta: &Path) -> bool {
    #[cfg(windows)]
    {
        let mut flujo = ruta.as_os_str().to_owned();
        flujo.push(":Zone.Identifier");
        match fs::write(&flujo, "[ZoneTransfer]\r\nZoneId=3\r\n") {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(
                    "No se pudo poner la marca de internet a un archivo recibido ({e}); se abre igual"
                );
                false
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = ruta;
        false
    }
}

/// Caracteres invisibles de formato: la lista es una sola, en [`crate::texto::invisible`] (0.4.3). Los nombres de
/// archivo y los de los adjuntos la usan desde aquí (versión 3.6, hallazgo 9).
pub use crate::texto::invisible;

/// Una ruta relativa guardada en la base (un adjunto, un `.eml`, un archivo de un chat), dentro de `raiz`: la carpeta
/// de datos que se esté usando ([`Carpeta::raiz`], esté donde esté) o la copia en otro disco. Solo si no está vacía
/// y no se sale de ella: nada de «..», letras de disco ni rutas completas. La única revisión de este tipo (0.4.3:
/// antes había cinco y dos dejaban pasar la ruta vacía, que es la carpeta entera).
pub fn dentro(raiz: &Path, ruta: &str) -> Option<PathBuf> {
    let relativa = Path::new(ruta);
    (!ruta.trim().is_empty()
        && relativa
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_))))
    .then(|| raiz.join(relativa))
}

#[cfg(test)]
mod pruebas_dentro {
    use super::dentro;
    use std::path::Path;

    #[test]
    fn solo_rutas_relativas_que_no_se_salen_ni_vacias() {
        let raiz = Path::new("D:/BuildDesk/datos");
        assert_eq!(
            dentro(raiz, "correo/a@b.example/2026-12/x.eml"),
            Some(raiz.join("correo/a@b.example/2026-12/x.eml"))
        );
        for mala in [
            "",
            "   ",
            ".",
            "../fuera.txt",
            "correo/../../fuera.txt",
            "a\\..\\fuera.txt",
            "C:/Windows/x",
            "C:x",
            "/x",
            "\\\\servidor\\c\\x",
        ] {
            assert_eq!(dentro(raiz, mala), None, "«{mala}»");
        }
    }
}

/// Nombre de archivo seguro en Windows: sin caracteres prohibidos ni invisibles, sin nombres reservados,
/// hasta 150 unidades de UTF-16 (Windows cuenta así: 150 emoji serían 300 y no cabrían en un nombre).
/// Si no queda nada usable, `respaldo`.
pub fn nombre_seguro(nombre: &str, respaldo: &str) -> String {
    let limpio: String = nombre
        .chars()
        .filter(|c| !invisible(*c))
        .map(|c| {
            if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let mut largo = 0;
    let limpio: String = limpio
        .trim()
        .trim_matches('.')
        .trim()
        .chars()
        .take_while(|c| {
            largo += c.len_utf16();
            largo <= 150
        })
        .collect();
    // Lo que quedó al final tras cortar: Windows quita puntos y espacios finales y el archivo no se encontraría.
    let limpio = limpio.trim_end_matches(['.', ' ']).to_string();
    let base = limpio.split('.').next().unwrap_or("").trim().to_lowercase();
    let reservado = ["con", "prn", "aux", "nul"].contains(&base.as_str())
        || (base.len() == 4
            && (base.starts_with("com") || base.starts_with("lpt"))
            && base.ends_with(|c: char| c.is_ascii_digit()));
    if limpio.is_empty() || reservado {
        respaldo.to_string()
    } else {
        limpio
    }
}

/// Decide la ruta: la variable si viene (debe ser absoluta); si no, `datos` en la carpeta del programa cuando ya
/// existe o hay un archivo [`PORTATIL`] (la instalación con `instalar.cmd` y las copias de antes, que siguen igual);
/// si no, `<casa>\BuildDesk\datos` (0.4.3 instalador: la copia instalada en `%LOCALAPPDATA%\Programs\BuildDesk`,
/// donde los datos no van junto al programa para que actualizar o desinstalar nunca los toque).
pub fn ruta_de_datos(
    variable: Option<OsString>,
    programa: Option<PathBuf>,
    casa: Option<PathBuf>,
) -> Resultado<PathBuf> {
    if let Some(v) = variable.filter(|v| !v.is_empty()) {
        let ruta = PathBuf::from(v);
        return if ruta.is_absolute() {
            Ok(ruta)
        } else {
            Err(Error::RutaNoAbsoluta(ruta))
        };
    }
    let programa = programa.ok_or(Error::SinCarpetaDelPrograma)?;
    let al_lado = programa.join(NOMBRE);
    let portatil = [PORTATIL, "portatil.txt"]
        .iter()
        .any(|m| programa.join(m).is_file());
    if al_lado.is_dir() || portatil {
        return Ok(al_lado);
    }
    match casa.filter(|c| c.is_absolute()) {
        Some(c) => Ok(c.join(CARPETA_DEL_USUARIO).join(NOMBRE)),
        None => Ok(al_lado),
    }
}

/// 0.4.3 (n.º 885): ¿los datos van junto al programa (`datos\` al lado, también con la marca [`PORTATIL`])? Es la
/// carpeta que comparten las cuentas de Windows del PC (la de `instalar.cmd`); la del instalador, en la carpeta del
/// usuario, es de una sola cuenta. Compara sin mirar mayúsculas, como Windows.
pub fn junto_al_programa(raiz: &Path, programa: Option<&Path>) -> bool {
    let Some(programa) = programa else {
        return false;
    };
    let normal = |p: &Path| {
        p.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_lowercase()
    };
    normal(raiz) == normal(&programa.join(NOMBRE))
}

/// 0.4.3 instalador: la carpeta del usuario de Windows (`USERPROFILE`), donde va `BuildDesk\datos`.
pub fn casa() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .filter(|c| !c.is_empty())
        .map(PathBuf::from)
}

/// Raíces de OneDrive que Windows publica en variables de entorno.
pub fn raices_sincronizadas() -> Vec<(PathBuf, &'static str)> {
    ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .into_iter()
        .filter_map(|v| std::env::var_os(v).filter(|r| !r.is_empty()))
        .map(|r| (PathBuf::from(r), "OneDrive"))
        .collect()
}

/// Se niega si la ruta está dentro de OneDrive, Dropbox, Google Drive o iCloud: por las raíces conocidas o por el
/// nombre de alguna de sus carpetas («OneDrive», «OneDrive - Empresa», «Dropbox», «Dropbox (Personal)»; versión 3.6,
/// n.º 433: «Google Drive», «Mi unidad», «My Drive», «iCloudDrive», «iCloud Drive»).
pub fn revisar_no_sincronizada(ruta: &Path, raices: &[(PathBuf, &str)]) -> Resultado<()> {
    let negar = |servicio: &str| {
        Err(Error::CarpetaSincronizada {
            ruta: ruta.to_path_buf(),
            servicio: servicio.to_string(),
        })
    };
    for parte in ruta.components() {
        let nombre = parte.as_os_str().to_string_lossy().to_lowercase();
        if nombre == "onedrive" || nombre.starts_with("onedrive - ") {
            return negar("OneDrive");
        }
        if nombre == "dropbox" || nombre.starts_with("dropbox (") {
            return negar("Dropbox");
        }
        if ["google drive", "mi unidad", "my drive"].contains(&nombre.as_str()) {
            return negar("Google Drive");
        }
        if nombre == "iclouddrive" || nombre == "icloud drive" {
            return negar("iCloud");
        }
    }
    let texto = normalizar(ruta);
    for (raiz, servicio) in raices {
        let raiz = normalizar(raiz);
        if texto == raiz || texto.starts_with(&format!("{raiz}\\")) {
            return negar(servicio);
        }
    }
    Ok(())
}

/// Versión 3.6 (n.º 406): una copia (la completa `.builddesk` o la semanal a otro disco) lleva la base entera y las
/// claves; no puede ir a una carpeta de OneDrive ni de Dropbox, que la subirían a internet. Devuelve el mensaje
/// para el usuario.
pub fn revisar_copia_no_sincronizada(destino: &Path) -> Result<(), String> {
    match revisar_no_sincronizada(destino, &raices_sincronizadas()) {
        Err(Error::CarpetaSincronizada { servicio, .. }) => Err(format!(
            "la copia no puede ir a {} porque esa carpeta es de {servicio}, que la subiría a internet (la copia \
             lleva la base entera y las claves); guárdela en una memoria USB o un disco externo",
            destino.display()
        )),
        _ => Ok(()),
    }
}

/// Minúsculas, barras de Windows y sin barra final: en Windows las rutas no distinguen mayúsculas.
fn normalizar(ruta: &Path) -> String {
    ruta.to_string_lossy()
        .to_lowercase()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_string()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_variable_manda_sobre_la_carpeta_del_programa() {
        let ruta = ruta_de_datos(
            Some(r"D:\Datos\Tablero".into()),
            Some(r"K:\Proyectos\Tablero\programa".into()),
            Some(r"C:\Users\alguien".into()),
        )
        .unwrap();
        assert_eq!(ruta, PathBuf::from(r"D:\Datos\Tablero"));
    }

    /// 0.4.3 instalador: `datos` junto al programa si ya existe (la instalación de siempre) o con el archivo
    /// «portátil»; si no, la carpeta BuildDesk del usuario de Windows.
    #[test]
    fn sin_variable_datos_al_lado_si_existe_y_si_no_en_la_carpeta_del_usuario() {
        let tmp = ::pruebas::carpeta();
        let (programa, casa) = (tmp.path().join("programa"), tmp.path().join("casa"));
        fs::create_dir_all(&programa).unwrap();
        let ubicar = |v: Option<OsString>| {
            ruta_de_datos(v, Some(programa.clone()), Some(casa.clone())).unwrap()
        };
        let del_usuario = casa.join("BuildDesk").join("datos");
        assert_eq!(ubicar(None), del_usuario, "instalada: sin datos al lado");
        assert_eq!(ubicar(Some("".into())), del_usuario, "variable vacía");
        assert!(!del_usuario.exists(), "no crea nada");
        fs::create_dir(programa.join("datos")).unwrap();
        assert_eq!(ubicar(None), programa.join("datos"), "la de siempre");
        fs::remove_dir(programa.join("datos")).unwrap();
        for marca in ["portatil", "portatil.txt"] {
            fs::write(programa.join(marca), b"").unwrap();
            assert_eq!(ubicar(None), programa.join("datos"), "{marca}");
            fs::remove_file(programa.join(marca)).unwrap();
        }
        // Una carpeta «portatil» no es la marca; sin carpeta del usuario, al lado como antes.
        fs::create_dir(programa.join("portatil")).unwrap();
        assert_eq!(ubicar(None), del_usuario);
        assert_eq!(
            ruta_de_datos(None, Some(programa.clone()), None).unwrap(),
            programa.join("datos")
        );
        assert_eq!(
            ruta_de_datos(None, Some(programa.clone()), Some("relativa".into())).unwrap(),
            programa.join("datos")
        );
    }

    /// N.º 885: las claves son de máquina solo con los datos junto al programa (`datos\` al lado o la marca
    /// «portátil», que da la misma carpeta); en la carpeta del usuario (el instalador) o en otra, de esa cuenta.
    #[test]
    fn claves_de_maquina_solo_con_los_datos_junto_al_programa() {
        let programa = Path::new(r"C:\Programas\BuildDesk");
        assert!(junto_al_programa(&programa.join("datos"), Some(programa)));
        assert!(junto_al_programa(
            Path::new(r"c:\programas\buildDesk\DATOS\"),
            Some(programa)
        ));
        assert!(!junto_al_programa(
            Path::new(r"C:\Users\alguien\BuildDesk\datos"),
            Some(programa)
        ));
        assert!(!junto_al_programa(&programa.join("datos"), None));
        let tmp = ::pruebas::carpeta();
        assert!(Carpeta::en(tmp.path()).unwrap().claves_de_maquina());
        assert!(
            !Carpeta::en(tmp.path())
                .unwrap()
                .con_claves_de_usuario()
                .claves_de_maquina()
        );
    }

    #[test]
    fn la_variable_debe_ser_ruta_completa() {
        let error = ruta_de_datos(Some("datos".into()), None, None).unwrap_err();
        assert!(matches!(error, Error::RutaNoAbsoluta(_)));
        assert!(matches!(
            ruta_de_datos(None, None, Some(r"C:\Users\alguien".into())),
            Err(Error::SinCarpetaDelPrograma)
        ));
    }

    #[test]
    fn se_niega_dentro_de_onedrive_o_dropbox() {
        for (ruta, servicio) in [
            (r"C:\Users\alguien\OneDrive\TableroObras", "OneDrive"),
            (r"C:\Users\alguien\OneDrive - Empresa\Datos", "OneDrive"),
            (r"K:\onedrive\Tablero", "OneDrive"),
            (r"C:\Users\alguien\Dropbox\TableroObras", "Dropbox"),
            (r"C:\Users\alguien\Dropbox (Personal)\T", "Dropbox"),
        ] {
            match revisar_no_sincronizada(Path::new(ruta), &[]) {
                Err(Error::CarpetaSincronizada { servicio: s, .. }) => {
                    assert_eq!(s, servicio, "{ruta}")
                }
                otro => panic!("{ruta} debía negarse y dio {otro:?}"),
            }
        }
    }

    /// Hallazgo 5: lo que mandó otra persona (correo, adjunto, archivo de WhatsApp) queda con la marca de internet;
    /// lo demás, no.
    #[cfg(windows)]
    #[test]
    fn lo_que_mandaron_otros_queda_con_la_marca_de_internet() {
        let tmp = ::pruebas::carpeta();
        let c = Carpeta::en(tmp.path()).unwrap();
        let marca = |r: &str| {
            let mut f = c.raiz().join(r).into_os_string();
            f.push(":Zone.Identifier");
            fs::read_to_string(f).ok()
        };
        for r in [
            "adjuntos/a@b.example/2026-12/factura.pdf",
            "whatsapp/medios/chat/2026-12/x.docm",
            "correo/a@b.example/2026-12/1.eml",
        ] {
            c.escribir(r, b"x").unwrap();
            assert_eq!(
                marca(r).as_deref(),
                Some("[ZoneTransfer]\r\nZoneId=3\r\n"),
                "{r}"
            );
            assert_eq!(
                fs::read(c.raiz().join(r)).unwrap(),
                b"x",
                "el archivo no cambia"
            );
        }
        c.escribir("exportes/x.csv", b"x").unwrap();
        assert_eq!(marca("exportes/x.csv"), None);
        assert!(es_de_otros(r"whatsapp\medios\c\x.jpg") && !es_de_otros("claves/x.bin"));
        // n.º 434: lo copiado a una lista también.
        c.escribir("listas/l1/ab12-cotizacion.xlsm", b"x").unwrap();
        assert!(marca("listas/l1/ab12-cotizacion.xlsm").is_some());
    }

    /// Versión 3.6 (n.º 434): lo guardado antes de la marca (o llegado en una copia completa) se marca una vez.
    #[cfg(windows)]
    #[test]
    fn lo_de_antes_se_marca_una_sola_vez() {
        let tmp = ::pruebas::carpeta();
        let c = Carpeta::en(tmp.path()).unwrap();
        let marcado = |r: &str| {
            let mut f = c.raiz().join(r).into_os_string();
            f.push(":Zone.Identifier");
            fs::metadata(f).is_ok()
        };
        let viejos = [
            "correo/a@b.example/2025-01/1.eml",
            "whatsapp/medios/chat/2025-01/x.docm",
            "listas/l1/ab12-cotizacion.xlsm",
        ];
        for r in viejos.iter().chain(&["exportes/propio.csv"]) {
            let ruta = c.raiz().join(r);
            fs::create_dir_all(ruta.parent().unwrap()).unwrap();
            fs::write(&ruta, b"x").unwrap();
        }
        assert!(viejos.iter().all(|r| !marcado(r)));
        assert_eq!(marcar_lo_de_antes(&c), 3);
        assert!(viejos.iter().all(|r| marcado(r)));
        assert!(!marcado("exportes/propio.csv"), "lo propio no");
        assert_eq!(marcar_lo_de_antes(&c), 0, "una sola vez");
        volver_a_marcar(&c);
        assert_eq!(marcar_lo_de_antes(&c), 3);
    }

    #[test]
    fn una_copia_no_va_a_onedrive_ni_a_dropbox() {
        let e = revisar_copia_no_sincronizada(Path::new(
            r"C:\Users\alguien\OneDrive\Copias\x.builddesk",
        ))
        .unwrap_err();
        assert!(e.contains("OneDrive") && e.contains("memoria USB"), "{e}");
        assert!(revisar_copia_no_sincronizada(Path::new(r"D:\Dropbox (Personal)")).is_err());
        assert!(revisar_copia_no_sincronizada(Path::new(r"E:\Copias")).is_ok());
        // n.º 433: Google Drive (la unidad G: de Google Drive para escritorio) e iCloud.
        for (ruta, servicio) in [
            (r"G:\Mi unidad\Copias", "Google Drive"),
            (r"G:\My Drive", "Google Drive"),
            (r"C:\Users\alguien\Google Drive\Copias", "Google Drive"),
            (r"C:\Users\alguien\iCloudDrive\Copias", "iCloud"),
            (r"C:\Users\alguien\iCloud Drive", "iCloud"),
        ] {
            let e = revisar_copia_no_sincronizada(Path::new(ruta)).unwrap_err();
            assert!(e.contains(servicio), "{ruta}: {e}");
        }
        assert!(revisar_copia_no_sincronizada(Path::new(r"E:\Mi unidad vieja")).is_ok());
    }

    #[test]
    fn se_niega_dentro_de_la_raiz_que_publica_windows() {
        let raices = [(PathBuf::from(r"E:\Nube\Sincronizada"), "OneDrive")];
        assert!(
            revisar_no_sincronizada(Path::new(r"e:\nube\sincronizada\tablero"), &raices).is_err()
        );
        assert!(revisar_no_sincronizada(Path::new(r"E:\Nube\Sincronizada"), &raices).is_err());
        // Un nombre que solo empieza igual no es la misma carpeta.
        assert!(revisar_no_sincronizada(Path::new(r"E:\Nube\SincronizadaNo\T"), &raices).is_ok());
    }

    #[test]
    fn acepta_la_carpeta_del_usuario() {
        assert!(revisar_no_sincronizada(Path::new(r"C:\Users\alguien\TableroObras"), &[]).is_ok());
        // «OneDriveViejo» no es OneDrive.
        assert!(
            revisar_no_sincronizada(Path::new(r"C:\Users\alguien\OneDriveViejo\T"), &[]).is_ok()
        );
    }

    #[test]
    fn crea_todas_las_subcarpetas() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path().join("datos")).unwrap();
        for sub in SUBCARPETAS {
            assert!(carpeta.raiz().join(sub).is_dir(), "falta {sub}");
        }
    }

    #[test]
    fn un_solo_servicio_a_la_vez() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let candado = carpeta.bloquear_servicio().unwrap();
        assert!(matches!(
            carpeta.bloquear_servicio(),
            Err(Error::ServicioYaCorriendo(_))
        ));
        assert!(carpeta.servicio_corriendo());
        // 0.4.3: quien lo tiene quedó anotado, y se lee con el candado tomado.
        let dueno = carpeta.dueno_del_servicio().unwrap();
        assert_eq!(dueno.cuenta, cuenta_de_windows());
        assert_eq!(dueno.pid, std::process::id());
        assert!(!dueno.es_otra_cuenta() && dueno.hora.len() == 19);
        drop(candado);
        assert!(!carpeta.servicio_corriendo());
    }

    /// 0.4.3: lo anotado por otra cuenta de Windows se reconoce; mirar si está corriendo no lo cambia.
    #[test]
    fn quien_tiene_el_candado() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        assert_eq!(carpeta.dueno_del_servicio(), None, "nada anotado");
        let otra = "cuenta=OtraCuentaDePrueba\nhora=2026-12-18 10:00:00\npid=4242\n";
        fs::write(carpeta.raiz().join(QUIEN), otra).unwrap();
        assert!(!carpeta.servicio_corriendo());
        let d = carpeta.dueno_del_servicio().unwrap();
        assert_eq!(
            d,
            Dueno {
                cuenta: "OtraCuentaDePrueba".into(),
                hora: "2026-12-18 10:00:00".into(),
                pid: 4242
            }
        );
        assert!(d.es_otra_cuenta());
        fs::write(carpeta.raiz().join(QUIEN), "hora=x\n").unwrap();
        assert_eq!(carpeta.dueno_del_servicio(), None, "sin cuenta no sirve");
    }

    #[test]
    fn nombres_de_archivo_seguros() {
        assert_eq!(nombre_seguro("acta: 1/2*.pdf", "x"), "acta_ 1_2_.pdf");
        assert_eq!(nombre_seguro("...", "adjunto-1"), "adjunto-1");
        assert_eq!(nombre_seguro("CON.txt", "adjunto-1"), "adjunto-1");
        assert_eq!(nombre_seguro("com3.log", "adjunto-1"), "adjunto-1");
        assert_eq!(nombre_seguro("comité.pdf", "x"), "comité.pdf");
        assert_eq!(nombre_seguro(&"a".repeat(300), "x").len(), 150);
        // Los de dirección no pasan: «factura\u{202E}fdp.exe» se vería como un PDF.
        assert_eq!(
            nombre_seguro("factura\u{202E}fdp.exe", "x"),
            "facturafdp.exe"
        );
        assert_eq!(
            nombre_seguro(
                "\u{200E}a\u{200F}\u{202A}\u{202B}\u{202C}\u{202D}\u{2066}\u{2067}\u{2068}\u{2069}\u{200B}\u{FEFF}b",
                "x"
            ),
            "ab"
        );
        assert_eq!(nombre_seguro("\u{202E}\u{200B}", "x"), "x");
        // Windows cuenta en UTF-16: 150 emoji son 300 unidades y no caben.
        let emoji = nombre_seguro(&"📄".repeat(150), "x");
        assert_eq!(emoji.encode_utf16().count(), 150);
        assert_eq!(
            nombre_seguro(&format!("{}. .x", "a".repeat(148)), "x"),
            "a".repeat(148)
        );
    }

    #[test]
    fn escribe_creando_carpetas() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path().join("datos")).unwrap();
        carpeta.escribir("a/b/c.txt", b"hola").unwrap();
        assert_eq!(
            fs::read(tmp.path().join("datos/a/b/c.txt")).unwrap(),
            b"hola"
        );
    }

    #[test]
    fn limpiar_temporal_borra_solo_lo_viejo() {
        use std::time::{Duration, SystemTime};
        let tmp = ::pruebas::carpeta();
        let c = Carpeta::en(tmp.path()).unwrap();
        fs::create_dir_all(c.temporal().join("copia")).unwrap();
        fs::write(c.temporal().join("copia").join("a"), b"x").unwrap();
        fs::write(c.temporal().join("b.tmp"), b"x").unwrap();
        c.limpiar_temporal();
        assert!(
            c.temporal().join("copia").join("a").exists(),
            "lo de hoy se queda"
        );
        assert!(c.temporal().join("b.tmp").exists());
        c.borrar_temporal_anterior_a(SystemTime::now() + Duration::from_secs(60));
        assert_eq!(fs::read_dir(c.temporal()).unwrap().count(), 0);
    }
}
