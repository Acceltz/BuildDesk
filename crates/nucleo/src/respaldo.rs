//! Respaldo diario de `tablero.db` (copia en caliente de SQLite) en `respaldos\<AAAA-MM-DD>\tablero.db`, con su config.toml.
//! Se guardan los más recientes (14 por defecto); un respaldo cuenta solo si quedó completo (tiene tablero.db).
//! También: el respaldo antes de actualizar la base, recuperar uno desde la app y la copia a otro disco (paso 4.4c).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{Days, Local, NaiveDate, NaiveDateTime, NaiveTime};
use serde::Serialize;
use sqlx::SqlitePool;

use crate::carpeta::Carpeta;
use crate::{Error, Resultado, archivo, base};

const FORMATO: &str = "%Y-%m-%d";
/// Carpeta del respaldo que se hace antes de una actualización de la base (seguida del número de migraciones que
/// tenía); se guardan las dos más recientes.
const ANTES_DE_ACTUALIZAR: &str = "antes-de-actualizar-";
/// Carpeta donde queda la base que se cambió al recuperar un respaldo (por si acaso).
const ANTES_DE_RECUPERAR: &str = "antes-de-recuperar-";
/// Carpeta del respaldo que se hace justo antes de borrar o restablecer algo (paso 4.5i); se guardan las dos más
/// recientes de cada clase (las de días anteriores siguen en los respaldos diarios): las de un correo o chat suelto
/// (`antes-de-borrar-<fecha>`) y, aparte, las de una cuenta o número entero (`antes-de-borrar-cuenta-<fecha>`), para
/// que dos borrados sueltos no se lleven la de antes de borrar una cuenta.
const ANTES_DE_BORRAR: &str = "antes-de-borrar-";
const ANTES_DE_BORRAR_CUENTA: &str = "antes-de-borrar-cuenta-";
/// Lo que la copia a otro disco anota de su última vez (en `respaldos\`).
const ESTADO_COPIA: &str = "copia-externa.txt";
/// Versión 3.6 (n.º 427): lo borrado en BuildDesk que falta quitar de la copia en otro disco (el disco no estaba
/// conectado al borrar). Una ruta relativa por línea; se vacía al empezar la próxima copia.
const POR_QUITAR: &str = "copia-por-quitar.txt";

fn archivo_del_dia(carpeta: &Carpeta, dia: NaiveDate) -> PathBuf {
    carpeta
        .respaldos()
        .join(dia.format(FORMATO).to_string())
        .join("tablero.db")
}

/// Un respaldo cuenta solo si tiene su tablero.db (se pone de último, ya completo).
fn completo(dir: &Path) -> bool {
    dir.join("tablero.db").is_file()
}

/// ¿Ya hay respaldo de ese día?
pub fn existe(carpeta: &Carpeta, dia: NaiveDate) -> bool {
    archivo_del_dia(carpeta, dia).is_file()
}

/// El día del respaldo completo más reciente.
pub fn ultimo(carpeta: &Carpeta) -> Option<NaiveDate> {
    fs::read_dir(carpeta.respaldos())
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| completo(&e.path()))
        .filter_map(|e| NaiveDate::parse_from_str(&e.file_name().to_string_lossy(), FORMATO).ok())
        .max()
}

/// Copia la base a la carpeta del día con su config.toml (si ya había una de ese día, la reemplaza por la más
/// reciente) y borra los respaldos más viejos que excedan `conservar`. Si falla, no deja nada que parezca un
/// respaldo: ni cuenta como el de hoy ni como uno de los que se guardan.
pub async fn respaldar(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    dia: NaiveDate,
    conservar: usize,
) -> Resultado<PathBuf> {
    let destino = archivo_del_dia(carpeta, dia);
    let dir = destino
        .parent()
        .expect("tiene carpeta del día")
        .to_path_buf();
    // Revisada antes de contarla: la copia página por página pasa tal cual una página dañada, y la poda de
    // después borraría los respaldos buenos de antes.
    let r = copiar_base(pool, carpeta, &dir, true).await;
    if r.is_err() && !completo(&dir) {
        let _ = fs::remove_dir_all(&dir);
    }
    r?;
    podar(&carpeta.respaldos(), conservar)?;
    Ok(destino)
}

/// ¿La copia pasa `PRAGMA quick_check`? (la estructura de cada tabla e índice, sin comparar índices con tablas)
async fn revisada(ruta: &Path) -> Resultado<()> {
    let pool = base::abrir_solo_lectura(ruta).await?;
    let r: Result<Vec<String>, _> = sqlx::query_scalar("PRAGMA quick_check")
        .fetch_all(&pool)
        .await;
    pool.close().await;
    match r {
        Ok(l) if l.len() == 1 && l[0] == "ok" => Ok(()),
        Ok(l) => Err(Error::Datos(format!(
            "la copia de la base salió dañada (la base tiene un daño: {})",
            l.first().map(String::as_str).unwrap_or("sin detalle")
        ))),
        Err(e) => Err(Error::Datos(format!(
            "la copia de la base salió dañada (la base tiene un daño: {e})"
        ))),
    }
}

/// Copia la base a `dir\tablero.db` (por un temporal), con config.toml al lado. Con `revisar`, la copia tiene que
/// pasar `quick_check` antes de quedar como `tablero.db`.
async fn copiar_base(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    dir: &Path,
    revisar: bool,
) -> Resultado<()> {
    fs::create_dir_all(dir).map_err(archivo(dir))?;
    // Primero a un temporal y luego se cambia: nunca queda un tablero.db a medias.
    let temporal = dir.join("tablero.db.nuevo");
    if temporal.exists() {
        fs::remove_file(&temporal).map_err(archivo(&temporal))?;
    }
    // El archivo de la base que tiene abierta `pool` (la copia se hace con una conexión aparte).
    let origen: String =
        sqlx::query_scalar("SELECT file FROM pragma_database_list WHERE name = 'main'")
            .fetch_one(pool)
            .await?;
    let destino = temporal.clone();
    let copiada =
        tokio::task::spawn_blocking(move || copia_en_caliente(Path::new(&origen), &destino))
            .await
            .map_err(|e| Error::Datos(format!("la copia de la base se cayó: {e}")))?;
    let copiada = match copiada {
        Ok(()) if revisar => revisada(&temporal).await,
        otro => otro,
    };
    if let Err(e) = copiada {
        let _ = fs::remove_file(&temporal);
        return Err(e);
    }
    if carpeta.config().is_file() {
        let config = dir.join("config.toml");
        fs::copy(carpeta.config(), &config).map_err(archivo(&config))?;
    }
    let destino = dir.join("tablero.db");
    fs::rename(&temporal, &destino).map_err(archivo(&destino))
}

/// Copia en caliente de SQLite (`sqlite3_backup`, página por página, en una sola lectura): la copia es la base tal
/// como estaba en un instante, aunque el servicio siga escribiendo. Paso 4.6a: `VACUUM INTO` rehacía cada tabla e
/// índice y con una base de 1,5 GB tardaba cerca de un minuto (también al cerrar la app); así tarda lo que tarda
/// copiar el archivo. La copia queda en modo normal (sin WAL), lista para abrirse sola o para recuperarse.
pub fn copia_en_caliente(origen: &Path, destino: &Path) -> Resultado<()> {
    use libsqlite3_sys as ffi;
    use std::ffi::{CStr, CString};

    let texto = |r: &Path| {
        CString::new(r.to_string_lossy().into_owned())
            .map_err(|_| Error::Datos(format!("ruta no válida: {}", r.display())))
    };
    let (de, a) = (texto(origen)?, texto(destino)?);
    /// Una conexión propia que se cierra siempre.
    struct Con(*mut ffi::sqlite3);
    impl Drop for Con {
        fn drop(&mut self) {
            // SAFETY: el puntero salió de sqlite3_open_v2 (o es nulo, que sqlite3_close acepta) y se cierra una vez.
            unsafe { ffi::sqlite3_close(self.0) };
        }
    }
    let abrir = |ruta: &CString, banderas: i32| -> Resultado<Con> {
        let mut db = std::ptr::null_mut();
        // SAFETY: ruta termina en cero; `db` recibe la conexión (también si falla, para poder cerrarla).
        let r = unsafe { ffi::sqlite3_open_v2(ruta.as_ptr(), &mut db, banderas, std::ptr::null()) };
        let con = Con(db);
        if r != ffi::SQLITE_OK {
            return Err(Error::Datos(format!(
                "no se pudo abrir la base para copiarla ({r})"
            )));
        }
        Ok(con)
    };
    let error = |con: &Con| -> String {
        // SAFETY: la conexión está abierta; sqlite3_errmsg devuelve un texto que vive mientras ella.
        unsafe { CStr::from_ptr(ffi::sqlite3_errmsg(con.0)) }
            .to_string_lossy()
            .into_owned()
    };
    let fuente = abrir(&de, ffi::SQLITE_OPEN_READONLY)?;
    let copia = abrir(&a, ffi::SQLITE_OPEN_READWRITE | ffi::SQLITE_OPEN_CREATE)?;
    let main = c"main";
    // SAFETY: las dos conexiones están abiertas y son distintas; los nombres terminan en cero.
    let b = unsafe { ffi::sqlite3_backup_init(copia.0, main.as_ptr(), fuente.0, main.as_ptr()) };
    if b.is_null() {
        return Err(Error::Datos(format!(
            "no se pudo empezar la copia: {}",
            error(&copia)
        )));
    }
    // SAFETY: `b` es válido hasta sqlite3_backup_finish, que se llama una sola vez.
    let paso = unsafe { ffi::sqlite3_backup_step(b, -1) };
    // SAFETY: igual que arriba.
    let fin = unsafe { ffi::sqlite3_backup_finish(b) };
    if paso != ffi::SQLITE_DONE || fin != ffi::SQLITE_OK {
        return Err(Error::Datos(format!(
            "la copia de la base falló: {}",
            error(&copia)
        )));
    }
    // SAFETY: la conexión está abierta y la orden termina en cero.
    let r = unsafe {
        ffi::sqlite3_exec(
            copia.0,
            c"PRAGMA journal_mode = DELETE".as_ptr(),
            None,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if r != ffi::SQLITE_OK {
        return Err(Error::Datos(format!(
            "la copia quedó sin cerrar bien: {}",
            error(&copia)
        )));
    }
    Ok(())
}

/// Deja solo los `conservar` respaldos completos más recientes y borra los que quedaron a medias. Solo toca
/// carpetas con nombre de fecha.
pub fn podar(respaldos: &Path, conservar: usize) -> Resultado<Vec<PathBuf>> {
    let mut dias: Vec<(NaiveDate, PathBuf)> = fs::read_dir(respaldos)
        .map_err(archivo(respaldos))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let fecha =
                NaiveDate::parse_from_str(&e.file_name().to_string_lossy(), FORMATO).ok()?;
            Some((fecha, e.path()))
        })
        .collect();
    dias.sort_by_key(|a| std::cmp::Reverse(a.0));
    let (completos, a_medias): (Vec<_>, Vec<_>) = dias.into_iter().partition(|(_, r)| completo(r));
    let mut borrados = Vec::new();
    for (_, ruta) in completos.into_iter().skip(conservar).chain(a_medias) {
        fs::remove_dir_all(&ruta).map_err(archivo(&ruta))?;
        borrados.push(ruta);
    }
    Ok(borrados)
}

/// Próxima vez que toca el respaldo diario a la `hora` dada, después de `ahora` (hora local).
pub fn proximo(ahora: NaiveDateTime, hora: u32) -> NaiveDateTime {
    let a_la_hora = NaiveTime::from_hms_opt(hora, 0, 0).expect("hora de 0 a 23");
    let hoy = ahora.date().and_time(a_la_hora);
    if hoy > ahora {
        hoy
    } else {
        ahora
            .date()
            .checked_add_days(Days::new(1))
            .expect("fecha en rango")
            .and_time(a_la_hora)
    }
}

/// ¿Se pasó la hora del respaldo de hoy sin hacerlo? (el PC estaba suspendido a las 2 a. m.)
pub fn atrasado(carpeta: &Carpeta, ahora: NaiveDateTime, hora: u32) -> bool {
    ahora.time() >= NaiveTime::from_hms_opt(hora, 0, 0).expect("hora de 0 a 23")
        && !existe(carpeta, ahora.date())
}

/// Antes de actualizar la base (migraciones nuevas), una copia en `respaldos\antes-de-actualizar-NNNN` (NNNN: las
/// migraciones que tenía). No hace nada si no hay base o si no hay nada que actualizar; si esa copia ya existe (un
/// intento anterior), no se reemplaza: es la de antes de empezar.
pub async fn antes_de_actualizar(carpeta: &Carpeta) -> Resultado<Option<PathBuf>> {
    if !carpeta.base().is_file() {
        return Ok(None);
    }
    let pool = base::abrir_sin_migrar(&carpeta.base()).await?;
    let tiene = base::migraciones_aplicadas(&pool).await.unwrap_or(0);
    let conoce = base::MIGRACIONES.iter().count() as i64;
    let mut hecho = None;
    if tiene > 0 && tiene < conoce {
        let dir = carpeta
            .respaldos()
            .join(format!("{ANTES_DE_ACTUALIZAR}{tiene:04}"));
        if !completo(&dir) {
            copiar_base(&pool, carpeta, &dir, false).await?;
        }
        hecho = Some(dir.join("tablero.db"));
    }
    pool.close().await;
    if hecho.is_some() {
        podar_nombres(&carpeta.respaldos(), ANTES_DE_ACTUALIZAR, None, 2)?;
    }
    Ok(hecho)
}

/// El prefijo y lo que se salta al podar, según sea una cuenta o número entero o algo suelto.
fn clase_antes_de_borrar(entera: bool) -> (&'static str, Option<&'static str>) {
    if entera {
        (ANTES_DE_BORRAR_CUENTA, None)
    } else {
        (ANTES_DE_BORRAR, Some(ANTES_DE_BORRAR_CUENTA))
    }
}

/// ¿Cabe la copia de antes de borrar? Necesita lo que ocupa la base (con su `-wal`) y que después queden libres los
/// `disco::PARAR` con que se siguen guardando los mensajes. Las de antes que sobran (se guarda una sola más la
/// nueva) se borran antes de mirar. Si no cabe, error que dice qué hacer.
pub fn cabe_antes_de_borrar(carpeta: &Carpeta, entera: bool) -> Resultado<()> {
    let (prefijo, saltar) = clase_antes_de_borrar(entera);
    if carpeta.respaldos().is_dir() {
        podar_nombres(&carpeta.respaldos(), prefijo, saltar, 1)?;
    }
    let base = carpeta.base();
    let ocupa: u64 = [base.clone(), base.with_extension("db-wal")]
        .iter()
        .filter_map(|r| fs::metadata(r).ok())
        .map(|m| m.len())
        .sum();
    if let Some((libre, _)) = crate::disco::espacio(carpeta.raiz())
        && libre < ocupa + crate::disco::PARAR
    {
        return Err(Error::Datos(format!(
            "no hay espacio en el disco para el respaldo de antes de borrar (necesita unos {} MB libres y hay {} MB); \
             borre respaldos viejos en Sistema › Espacio y respaldos › Respaldos o libere espacio en el disco",
            (ocupa + crate::disco::PARAR) / 1_048_576,
            libre / 1_048_576
        )));
    }
    Ok(())
}

/// Paso 4.5i: un respaldo justo antes de borrar o restablecer algo, en `respaldos\antes-de-borrar-<fecha y hora>`
/// (`antes-de-borrar-cuenta-…` si es una cuenta o número entero). Se recupera como cualquier otro, con «Recuperar
/// este». Si falla (o no cabe en el disco), no se borra nada.
pub async fn antes_de_borrar(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    entera: bool,
) -> Resultado<PathBuf> {
    if let Err(e) = cabe_antes_de_borrar(carpeta, entera) {
        // Con poco disco, borrar un correo o un chat suelto es justo lo que libera espacio. Si ya hay respaldo diario
        // de hoy (completo y revisado al hacerlo), ese sirve de respaldo de antes: se pierde a lo sumo lo que llegó
        // desde entonces de lo que se borra. Una cuenta o un número entero siempre necesitan su copia.
        let hoy = Local::now().date_naive();
        if !entera && existe(carpeta, hoy) {
            tracing::warn!("{e}; se borra con el respaldo diario de hoy como respaldo de antes");
            return Ok(archivo_del_dia(carpeta, hoy));
        }
        return Err(e);
    }
    let (prefijo, saltar) = clase_antes_de_borrar(entera);
    // Con milésimas: dos seguidos (o uno justo después de podar) no repiten nombre y se ordenan bien.
    let fecha = Local::now().format("%Y-%m-%d-%H%M%S-%3f").to_string();
    let mut dir = carpeta.respaldos().join(format!("{prefijo}{fecha}"));
    // Dos en la misma milésima: el segundo lleva un número.
    let mut n = 2;
    while dir.exists() {
        dir = dir.with_file_name(format!("{prefijo}{fecha}-{n}"));
        n += 1;
    }
    let r = copiar_base(pool, carpeta, &dir, false).await;
    if r.is_err() {
        let _ = fs::remove_dir_all(&dir);
    }
    r.map_err(|e| {
        Error::Datos(format!(
            "no se pudo hacer el respaldo de antes de borrar: {e}"
        ))
    })?;
    if let Err(e) = podar_nombres(&carpeta.respaldos(), prefijo, saltar, 2) {
        tracing::warn!("No se pudieron borrar respaldos de antes de borrar viejos: {e}");
    }
    Ok(dir.join("tablero.db"))
}

/// «Borrar» un respaldo (Sistema › Espacio y respaldos), para liberar espacio. Nunca el único completo ni el más reciente
/// que está sano (el más nuevo que pasa `quick_check`); uno a medias sí.
pub async fn borrar(carpeta: &Carpeta, nombre: &str, aun_asi: bool) -> Resultado<()> {
    let todos = lista(carpeta)?;
    let Some(escogido) = todos.iter().find(|c| c.nombre == nombre) else {
        return Err(Error::Datos(format!("no hay un respaldo «{nombre}»")));
    };
    // Versión 3.6 (hallazgo 19): el único completo y el sano más reciente se cuidan, pero el usuario los puede borrar
    // si lo confirma (`aun_asi`).
    if escogido.completo && !aun_asi {
        let completos: Vec<&Copia> = todos.iter().filter(|c| c.completo).collect();
        if completos.len() <= 1 {
            return Err(Error::RespaldoProtegido {
                codigo: "ultimo_completo",
                mensaje: "es el único respaldo completo".into(),
            });
        }
        // La lista va del más nuevo al más viejo.
        for c in completos {
            if revisada(&carpeta.respaldos().join(&c.nombre).join("tablero.db"))
                .await
                .is_ok()
            {
                if c.nombre == nombre {
                    return Err(Error::RespaldoProtegido {
                        codigo: "mas_reciente_sano",
                        mensaje: "es el respaldo sano más reciente".into(),
                    });
                }
                break;
            }
        }
    }
    let dir = carpeta.respaldos().join(&escogido.nombre);
    fs::remove_dir_all(&dir).map_err(archivo(&dir))
}

/// Deja las `conservar` carpetas más recientes (por nombre) que empiezan con `prefijo` (y no con `saltar`).
fn podar_nombres(
    respaldos: &Path,
    prefijo: &str,
    saltar: Option<&str>,
    conservar: usize,
) -> Resultado<()> {
    let mut lista: Vec<PathBuf> = fs::read_dir(respaldos)
        .map_err(archivo(respaldos))?
        .filter_map(|e| e.ok())
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.starts_with(prefijo) && saltar.is_none_or(|s| !n.starts_with(s))
        })
        .map(|e| e.path())
        .collect();
    lista.sort();
    lista.reverse();
    for ruta in lista.into_iter().skip(conservar) {
        fs::remove_dir_all(&ruta).map_err(archivo(&ruta))?;
    }
    Ok(())
}

/// Un respaldo, como lo muestra Sistema › Espacio y respaldos.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Copia {
    /// Nombre de su carpeta en `respaldos\` (la fecha, o «antes-de-…»).
    pub nombre: String,
    /// Fecha y hora local en que se hizo.
    pub hecho: Option<String>,
    pub tamano: u64,
    /// Tiene su tablero.db: se puede recuperar.
    pub completo: bool,
    /// Trae también config.toml.
    pub con_config: bool,
}

/// Todos los respaldos, del más reciente al más viejo.
pub fn lista(carpeta: &Carpeta) -> Resultado<Vec<Copia>> {
    let dir = carpeta.respaldos();
    let mut copias: Vec<(SystemTime, Copia)> = Vec::new();
    for e in fs::read_dir(&dir)
        .map_err(archivo(&dir))?
        .filter_map(|e| e.ok())
    {
        let ruta = e.path();
        if !ruta.is_dir() {
            continue;
        }
        let db = fs::metadata(ruta.join("tablero.db")).ok();
        let cuando = db
            .as_ref()
            .and_then(|m| m.modified().ok())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        copias.push((
            cuando,
            Copia {
                nombre: e.file_name().to_string_lossy().into_owned(),
                hecho: db.is_some().then(|| {
                    chrono::DateTime::<Local>::from(cuando)
                        .format("%Y-%m-%d %H:%M")
                        .to_string()
                }),
                tamano: db.as_ref().map_or(0, |m| m.len()),
                completo: db.is_some(),
                con_config: ruta.join("config.toml").is_file(),
            },
        ));
    }
    copias.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.nombre.cmp(&a.1.nombre)));
    Ok(copias.into_iter().map(|(_, c)| c).collect())
}

/// ¿La base de ese archivo está sana? (`PRAGMA integrity_check`)
pub async fn sana(ruta: &Path) -> bool {
    let Ok(pool) = base::abrir_solo_lectura(ruta).await else {
        return false;
    };
    let bien: Result<String, _> = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(&pool)
        .await;
    pool.close().await;
    bien.is_ok_and(|b| b == "ok")
}

/// Pone la base del respaldo `nombre` en lugar de la actual. Solo con el servicio cerrado (nadie con la base
/// abierta). La actual queda aparte en `respaldos\antes-de-recuperar-<fecha y hora>` (por si acaso); si la escogida
/// no está sana, no se cambia nada. Devuelve dónde quedó la de antes.
pub async fn recuperar(carpeta: &Carpeta, nombre: &str) -> Resultado<PathBuf> {
    let escogido = lista(carpeta)?
        .into_iter()
        .find(|c| c.nombre == nombre && c.completo)
        .ok_or_else(|| Error::Datos(format!("no hay un respaldo completo «{nombre}»")))?;
    let origen = carpeta
        .respaldos()
        .join(&escogido.nombre)
        .join("tablero.db");
    if !sana(&origen).await {
        return Err(Error::Datos(format!(
            "el respaldo «{nombre}» está dañado (no pasó la revisión): se deja la base como estaba"
        )));
    }
    let aparte = carpeta.respaldos().join(format!(
        "{ANTES_DE_RECUPERAR}{}",
        Local::now().format("%Y-%m-%d-%H%M%S")
    ));
    fs::create_dir_all(&aparte).map_err(archivo(&aparte))?;
    let base = carpeta.base();
    let mover = |de: &Path, a: &Path| -> Resultado<()> {
        for sufijo in ["", "-wal", "-shm"] {
            let desde = PathBuf::from(format!("{}{sufijo}", de.display()));
            if desde.exists() {
                let hasta = PathBuf::from(format!("{}{sufijo}", a.display()));
                fs::rename(&desde, &hasta).map_err(archivo(&hasta))?;
            }
        }
        Ok(())
    };
    let guardada = aparte.join("tablero.db");
    mover(&base, &guardada)?;
    let temporal = base.with_extension("db.recuperando");
    let puesta = fs::copy(&origen, &temporal)
        .map_err(archivo(&temporal))
        .and_then(|_| fs::rename(&temporal, &base).map_err(archivo(&base)));
    if puesta.is_err() || !sana(&base).await {
        // Se deja todo como estaba.
        let _ = fs::remove_file(&temporal);
        let _ = fs::remove_file(&base);
        mover(&guardada, &base)?;
        let _ = fs::remove_dir(&aparte);
        puesta?;
        return Err(Error::Datos(
            "la base recuperada no pasó la revisión: se deja la de antes".into(),
        ));
    }
    if carpeta.config().is_file() {
        let _ = fs::copy(carpeta.config(), aparte.join("config.toml"));
    }
    // Como «antes-de-actualizar»: las 2 últimas bases apartadas bastan.
    if let Err(e) = podar_nombres(&carpeta.respaldos(), ANTES_DE_RECUPERAR, None, 2) {
        tracing::warn!("No se pudieron borrar bases apartadas viejas: {e}");
    }
    Ok(guardada)
}

/// Lo que dejó la última copia a otro disco.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct EstadoCopia {
    /// Cuándo salió bien la última vez (hora local, «AAAA-MM-DD HH:MM»).
    pub ultima: Option<String>,
    /// Por qué no se pudo la última vez que se intentó (el disco no estaba conectado…).
    pub error: Option<String>,
}

pub fn estado_copia(carpeta: &Carpeta) -> EstadoCopia {
    let texto = fs::read_to_string(carpeta.respaldos().join(ESTADO_COPIA)).unwrap_or_default();
    let dato = |clave: &str| {
        texto
            .lines()
            .find_map(|l| l.strip_prefix(clave))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    EstadoCopia {
        ultima: dato("ultima:"),
        error: dato("error:"),
    }
}

fn anotar_copia(carpeta: &Carpeta, e: &EstadoCopia) {
    let texto = format!(
        "ultima: {}\nerror: {}\n",
        e.ultima.as_deref().unwrap_or(""),
        e.error.as_deref().unwrap_or("").replace('\n', " ")
    );
    let _ = fs::write(carpeta.respaldos().join(ESTADO_COPIA), texto);
}

/// Anota archivos borrados que no se pudieron quitar de la copia en otro disco: se quitan al empezar la próxima.
pub fn anotar_por_quitar(carpeta: &Carpeta, rutas: &[String]) {
    use std::io::Write;
    if rutas.is_empty() {
        return;
    }
    let _ = fs::create_dir_all(carpeta.respaldos());
    let r = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(carpeta.respaldos().join(POR_QUITAR))
        .and_then(|mut f| {
            f.write_all(
                rutas
                    .iter()
                    .map(|r| format!("{r}\n"))
                    .collect::<String>()
                    .as_bytes(),
            )
        });
    if let Err(e) = r {
        tracing::warn!("No se pudo anotar lo que falta quitar de la copia en otro disco: {e}");
    }
}

/// Lo anotado por [`anotar_por_quitar`].
pub fn por_quitar(carpeta: &Carpeta) -> Vec<String> {
    fs::read_to_string(carpeta.respaldos().join(POR_QUITAR))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// Quita de la copia (`raiz`, la carpeta `BuildDesk` del otro disco) lo anotado; deja anotado solo lo que no se pudo
/// (un archivo abierto). Solo rutas relativas sin `..` (la lista la escribe BuildDesk, pero igual se revisa).
fn quitar_lo_anotado(carpeta: &Carpeta, raiz: &Path) {
    let lista = por_quitar(carpeta);
    if lista.is_empty() {
        return;
    }
    let mut quedan = Vec::new();
    for ruta in lista {
        let relativa = Path::new(&ruta);
        if !relativa
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            continue;
        }
        let archivo = raiz.join(relativa);
        match fs::remove_file(&archivo) {
            Ok(()) => {
                // Las carpetas que quedan vacías (la del chat, la del mes), sin pasar de la copia.
                let mut dir = archivo.parent();
                while let Some(d) = dir {
                    if d == raiz || !d.starts_with(raiz) || fs::remove_dir(d).is_err() {
                        break;
                    }
                    dir = d.parent();
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => quedan.push(ruta),
        }
    }
    let ruta = carpeta.respaldos().join(POR_QUITAR);
    let _ = if quedan.is_empty() {
        fs::remove_file(ruta)
    } else {
        fs::write(
            ruta,
            quedan.iter().map(|r| format!("{r}\n")).collect::<String>(),
        )
    };
}

/// ¿Toca la copia semanal? (nunca se hizo, o la última buena fue hace 7 días o más)
pub fn toca_copia(carpeta: &Carpeta, ahora: NaiveDateTime) -> bool {
    estado_copia(carpeta)
        .ultima
        .and_then(|u| NaiveDateTime::parse_from_str(&u, "%Y-%m-%d %H:%M").ok())
        .is_none_or(|u| ahora - u >= chrono::Duration::days(7))
}

/// Cuántos archivos se copiaron a otro disco.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Copiado {
    pub nuevos: usize,
    pub ya_estaban: usize,
}

/// Copia a otro disco o a una memoria USB (`destino`, la carpeta que escogió el usuario), dentro de
/// `destino\BuildDesk` ([`carpeta_externa`]): la base (copia al momento), config.toml y las claves cifradas (sin la clave
/// de Windows no sirven), más los archivos de los correos y de los chats que falten (los que ya están no se vuelven
/// a copiar). Si el disco no está conectado, no crea nada y lo dice. Anota cómo le fue (lo muestra «Hoy»).
pub async fn copiar_fuera(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    destino: &Path,
) -> Resultado<Copiado> {
    // Una a la vez por carpeta de datos: «Copiar ahora» mientras corre la semanal no empieza otra encima.
    static COPIANDO: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    struct Suelta(PathBuf);
    impl Drop for Suelta {
        fn drop(&mut self) {
            if let Ok(mut l) = COPIANDO.lock() {
                l.retain(|r| *r != self.0);
            }
        }
    }
    {
        let mut l = COPIANDO.lock().unwrap_or_else(|e| e.into_inner());
        if l.iter().any(|r| r == carpeta.raiz()) {
            return Err(Error::Datos(
                "ya se está haciendo una copia a otro disco; espere a que termine".into(),
            ));
        }
        l.push(carpeta.raiz().to_path_buf());
    }
    let _suelta = Suelta(carpeta.raiz().to_path_buf());
    let r = copiar_fuera_sin_anotar(pool, carpeta, destino).await;
    let mut e = estado_copia(carpeta);
    match &r {
        Ok(_) => {
            e.ultima = Some(Local::now().format("%Y-%m-%d %H:%M").to_string());
            e.error = None;
        }
        Err(error) => e.error = Some(error.to_string()),
    }
    anotar_copia(carpeta, &e);
    r
}

async fn copiar_fuera_sin_anotar(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    destino: &Path,
) -> Resultado<Copiado> {
    if !destino.is_absolute() {
        return Err(Error::Datos(format!(
            "«{}» no es una carpeta completa (por ejemplo E:\\Copias)",
            destino.display()
        )));
    }
    // Versión 3.6 (n.º 406): ni en OneDrive ni en Dropbox (la subirían a internet con la base y las claves).
    crate::carpeta::revisar_copia_no_sincronizada(destino).map_err(Error::Datos)?;
    // Si falta la carpeta de arriba, el disco no está conectado: no se crea nada.
    if !destino.is_dir() && !destino.parent().is_some_and(Path::is_dir) {
        return Err(Error::Datos(format!(
            "{} no está conectado",
            destino.display()
        )));
    }
    // Antes de cambiarle el nombre a la carpeta de antes: ni la nueva ni la vieja pueden tener o estar dentro de
    // la carpeta de datos.
    for c in [CARPETA_EXTERNA, CARPETA_EXTERNA_VIEJA] {
        let raiz = destino.join(c);
        if raiz.starts_with(carpeta.raiz()) || carpeta.raiz().starts_with(&raiz) {
            return Err(Error::Datos(
                "la copia debe ir a otro disco, no dentro de la carpeta de datos".into(),
            ));
        }
    }
    let raiz = carpeta_externa(destino);
    // n.º 427: primero se quita lo que se borró aquí mientras el disco no estaba (después se copia lo que falta: si
    // volvió un archivo con la misma ruta, se copia el de ahora).
    if raiz.is_dir() {
        quitar_lo_anotado(carpeta, &raiz);
    }
    copiar_base(pool, carpeta, &raiz, false).await?;
    let (origen, raiz) = (carpeta.raiz().to_path_buf(), raiz.clone());
    tokio::task::spawn_blocking(move || {
        let mut c = Copiado::default();
        // Las claves se reemplazan siempre (cambian al renovar Microsoft); lo demás, solo lo que falta.
        copiar_arbol(&origen.join("claves"), &raiz.join("claves"), true, &mut c)?;
        for sub in ["correo", "adjuntos", "whatsapp/medios"] {
            copiar_arbol(&origen.join(sub), &raiz.join(sub), false, &mut c)?;
        }
        Ok(c)
    })
    .await
    .map_err(|e| Error::Datos(format!("la copia se cortó: {e}")))?
}

/// La carpeta de la copia externa dentro de `destino` (versión 3.2): `BuildDesk`. Si solo está la de antes del
/// cambio de nombre (`Tablero`), se le cambia el nombre y se sigue llenando (lo que ya tiene no se copia otra vez); si
/// no se puede (algo la tiene abierta), se sigue usando esa y se intenta la próxima vez.
pub fn carpeta_externa(destino: &Path) -> PathBuf {
    let nueva = destino.join(CARPETA_EXTERNA);
    let vieja = destino.join(CARPETA_EXTERNA_VIEJA);
    if !nueva.exists() && vieja.is_dir() && fs::rename(&vieja, &nueva).is_err() {
        return vieja;
    }
    nueva
}

/// El nombre de la carpeta de la copia externa, y el de antes de la versión 3.2.
pub const CARPETA_EXTERNA: &str = "BuildDesk";
pub const CARPETA_EXTERNA_VIEJA: &str = "Tablero";

/// Copia los archivos de `de` a `a` (con sus carpetas). Un archivo que ya está con el mismo tamaño no se copia
/// otra vez, salvo con `siempre`. Cada uno se escribe aparte y se cambia de nombre: nunca queda uno a medias.
fn copiar_arbol(de: &Path, a: &Path, siempre: bool, c: &mut Copiado) -> Resultado<()> {
    let Ok(entradas) = fs::read_dir(de) else {
        return Ok(());
    };
    fs::create_dir_all(a).map_err(archivo(a))?;
    for e in entradas.filter_map(|e| e.ok()) {
        let (desde, hasta) = (e.path(), a.join(e.file_name()));
        if desde.is_dir() {
            copiar_arbol(&desde, &hasta, siempre, c)?;
            continue;
        }
        let largo = e.metadata().map_err(archivo(&desde))?.len();
        if !siempre && fs::metadata(&hasta).is_ok_and(|m| m.len() == largo) {
            c.ya_estaban += 1;
            continue;
        }
        let temporal = a.join(format!("{}.copiando", e.file_name().to_string_lossy()));
        fs::copy(&desde, &temporal).map_err(archivo(&temporal))?;
        fs::rename(&temporal, &hasta).map_err(archivo(&hasta))?;
        c.nuevos += 1;
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::base;

    fn d(texto: &str) -> NaiveDate {
        texto.parse().unwrap()
    }

    #[tokio::test]
    async fn el_respaldo_tiene_los_datos_y_se_reemplaza_el_mismo_dia() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        let org = crate::config::Organizacion {
            id: "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5".into(),
            nombre: "Antes".into(),
        };
        base::asegurar_organizacion(&pool, &org).await.unwrap();
        fs::write(carpeta.config(), "config de prueba").unwrap();

        let dia = d("2026-12-14");
        assert!(!existe(&carpeta, dia));
        assert_eq!(ultimo(&carpeta), None);
        respaldar(&pool, &carpeta, d("2026-12-01"), 14)
            .await
            .unwrap();
        let ruta = respaldar(&pool, &carpeta, dia, 14).await.unwrap();
        assert!(existe(&carpeta, dia));
        assert_eq!(ultimo(&carpeta), Some(dia));
        assert_eq!(
            fs::read_to_string(ruta.with_file_name("config.toml")).unwrap(),
            "config de prueba",
            "cada respaldo lleva su config.toml"
        );

        // Un cambio después y otro respaldo el mismo día: queda el más reciente.
        base::asegurar_organizacion(
            &pool,
            &crate::config::Organizacion {
                nombre: "Después".into(),
                ..org
            },
        )
        .await
        .unwrap();
        respaldar(&pool, &carpeta, dia, 14).await.unwrap();

        let copia = base::abrir_solo_lectura(&ruta).await.unwrap();
        let nombre: String = sqlx::query_scalar("SELECT nombre FROM organizaciones")
            .fetch_one(&copia)
            .await
            .unwrap();
        assert_eq!(nombre, "Después");
        assert!(!ruta.with_file_name("tablero.db.nuevo").exists());

        let l = lista(&carpeta).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].nombre, "2026-12-14");
        assert!(l.iter().all(|c| c.completo && c.con_config && c.tamano > 0));
    }

    /// Paso 4.6a: la copia en caliente queda sana y completa aunque se esté escribiendo en la base al mismo tiempo,
    /// sin `-wal` (se puede recuperar tal cual); la de antes de borrar guarda solo las dos más recientes.
    #[tokio::test(flavor = "multi_thread")]
    async fn la_copia_en_caliente_sale_sana_mientras_se_escribe() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        let org = crate::config::Organizacion {
            id: "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5".into(),
            nombre: "Prueba".into(),
        };
        base::asegurar_organizacion(&pool, &org).await.unwrap();
        let escritor = {
            let pool = pool.clone();
            let org = org.id.clone();
            tokio::spawn(async move {
                for i in 0..400 {
                    base::auditar(
                        &pool,
                        &org,
                        "prueba",
                        "escribe",
                        Some(&"x".repeat(2000 + i)),
                    )
                    .await
                    .unwrap();
                }
            })
        };
        let mut rutas = Vec::new();
        for _ in 0..3 {
            rutas.push(antes_de_borrar(&pool, &carpeta, false).await.unwrap());
        }
        escritor.await.unwrap();
        for r in &rutas[1..] {
            assert!(sana(r).await, "{r:?}");
            assert!(!r.with_file_name("tablero.db-wal").exists());
        }
        assert!(!rutas[0].exists(), "solo quedan las dos más recientes");
        let copia = SqlitePool::connect(&format!("sqlite:{}?mode=ro", rutas[2].display()))
            .await
            .unwrap();
        let modo: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(&copia)
            .await
            .unwrap();
        assert_eq!(modo, "delete");
    }

    /// Revisión: con una página dañada en la base, el respaldo diario falla (no lo cuenta como bueno) y no poda los
    /// respaldos buenos de antes.
    #[tokio::test]
    async fn una_base_danada_no_cuenta_como_respaldo_ni_borra_los_buenos() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        sqlx::query("CREATE TABLE relleno (x TEXT)")
            .execute(&pool)
            .await
            .unwrap();
        for _ in 0..400 {
            sqlx::query("INSERT INTO relleno (x) VALUES (?)")
                .bind("x".repeat(500))
                .execute(&pool)
                .await
                .unwrap();
        }
        respaldar(&pool, &carpeta, d("2026-12-01"), 2)
            .await
            .unwrap();
        respaldar(&pool, &carpeta, d("2026-12-02"), 2)
            .await
            .unwrap();
        let (raiz, pagina): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT rootpage FROM sqlite_master WHERE name = 'relleno'), (SELECT page_size FROM pragma_page_size)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        pool.close().await;
        // La página de arriba de la tabla queda con un tipo que no existe.
        let mut bytes = fs::read(carpeta.base()).unwrap();
        bytes[((raiz - 1) * pagina) as usize] = 0x01;
        fs::write(carpeta.base(), bytes).unwrap();

        let pool = base::abrir_sin_migrar(&carpeta.base()).await.unwrap();
        let r = respaldar(&pool, &carpeta, d("2026-12-03"), 2).await;
        pool.close().await;
        assert!(r.is_err(), "{r:?}");
        assert!(!existe(&carpeta, d("2026-12-03")));
        assert!(
            existe(&carpeta, d("2026-12-01")) && existe(&carpeta, d("2026-12-02")),
            "los buenos de antes se quedan"
        );
    }

    /// Revisión: dos borrados sueltos no se llevan el respaldo de antes de borrar una cuenta, y sin espacio para la
    /// copia no se hace (ni se borra nada).
    #[tokio::test]
    async fn lo_suelto_no_se_lleva_el_de_antes_de_borrar_una_cuenta_y_sin_espacio_no_se_copia() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        let cuenta = antes_de_borrar(&pool, &carpeta, true).await.unwrap();
        for _ in 0..3 {
            antes_de_borrar(&pool, &carpeta, false).await.unwrap();
        }
        assert!(cuenta.is_file(), "la de la cuenta se queda");
        let sueltos = || {
            fs::read_dir(carpeta.respaldos())
                .unwrap()
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| {
                    n.starts_with(ANTES_DE_BORRAR) && !n.starts_with(ANTES_DE_BORRAR_CUENTA)
                })
                .count()
        };
        assert_eq!(sueltos(), 2);
        assert!(
            lista(&carpeta)
                .unwrap()
                .iter()
                .any(|c| c.nombre.starts_with("antes-de-borrar-cuenta-") && c.completo)
        );

        crate::disco::simular(carpeta.raiz(), Some(crate::disco::PARAR));
        let e = antes_de_borrar(&pool, &carpeta, false).await.unwrap_err();
        assert!(e.to_string().contains("no hay espacio"), "{e}");
        assert_eq!(
            sueltos(),
            1,
            "antes de mirar se deja una sola de las de antes"
        );
        assert!(cuenta.is_file());
        // Con el respaldo diario de hoy, lo suelto sigue (sin copia nueva); una cuenta entera, no.
        crate::disco::simular(carpeta.raiz(), None);
        let hoy = Local::now().date_naive();
        respaldar(&pool, &carpeta, hoy, 14).await.unwrap();
        crate::disco::simular(carpeta.raiz(), Some(crate::disco::PARAR));
        assert_eq!(
            antes_de_borrar(&pool, &carpeta, false).await.unwrap(),
            archivo_del_dia(&carpeta, hoy)
        );
        assert!(antes_de_borrar(&pool, &carpeta, true).await.is_err());
        crate::disco::simular(carpeta.raiz(), None);
        pool.close().await;
    }

    /// «Borrar» un respaldo: nunca el único completo ni el más reciente sano.
    #[tokio::test]
    async fn borrar_un_respaldo_deja_siempre_el_mas_reciente_sano() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        respaldar(&pool, &carpeta, d("2026-12-01"), 14)
            .await
            .unwrap();
        assert!(
            matches!(
                borrar(&carpeta, "2026-12-01", false).await,
                Err(Error::RespaldoProtegido {
                    codigo: "ultimo_completo",
                    ..
                })
            ),
            "el único"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
        respaldar(&pool, &carpeta, d("2026-12-02"), 14)
            .await
            .unwrap();
        pool.close().await;
        // El más nuevo está dañado: el sano más reciente es el de antes, que no se borra; el dañado sí.
        fs::write(
            carpeta.respaldos().join("2026-12-02").join("tablero.db"),
            b"esto no es una base",
        )
        .unwrap();
        let e = borrar(&carpeta, "2026-12-01", false).await.unwrap_err();
        assert!(
            matches!(
                e,
                Error::RespaldoProtegido {
                    codigo: "mas_reciente_sano",
                    ..
                }
            ),
            "{e}"
        );
        borrar(&carpeta, "2026-12-02", false).await.unwrap();
        assert!(!carpeta.respaldos().join("2026-12-02").exists());
        assert!(existe(&carpeta, d("2026-12-01")));
        assert!(borrar(&carpeta, "no-existe", true).await.is_err());
        // Hallazgo 19: con «aun así» se borra también el único.
        borrar(&carpeta, "2026-12-01", true).await.unwrap();
        assert!(!existe(&carpeta, d("2026-12-01")));
    }

    #[tokio::test]
    async fn un_respaldo_que_falla_no_cuenta_como_hecho() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        pool.close().await; // la base cerrada: la copia falla
        let dia = d("2026-12-15");
        assert!(respaldar(&pool, &carpeta, dia, 14).await.is_err());
        assert!(!existe(&carpeta, dia));
        assert_eq!(ultimo(&carpeta), None);
        assert!(
            !carpeta.respaldos().join("2026-12-15").exists(),
            "no queda una carpeta vacía que cuente como uno de los 14"
        );
    }

    #[test]
    fn se_guardan_los_14_completos_mas_recientes_y_se_borran_los_a_medias() {
        let tmp = ::pruebas::carpeta();
        let respaldos = tmp.path();
        for i in 0..20u64 {
            let dia = d("2026-12-01").checked_add_days(Days::new(i)).unwrap();
            let dir = respaldos.join(dia.format(FORMATO).to_string());
            fs::create_dir(&dir).unwrap();
            // El más nuevo quedó a medias (falló): no cuenta como uno de los 14.
            if i < 19 {
                fs::write(dir.join("tablero.db"), b"x").unwrap();
            }
        }
        fs::create_dir(respaldos.join("no-es-fecha")).unwrap();

        let borrados = podar(respaldos, 14).unwrap();
        assert_eq!(borrados.len(), 6);
        assert!(
            !respaldos.join("2026-12-20").exists(),
            "el fallido se borra"
        );
        assert!(!respaldos.join("2026-12-05").exists());
        assert!(respaldos.join("2026-12-06").exists());
        assert!(respaldos.join("2026-12-19").exists());
        assert!(
            respaldos.join("no-es-fecha").exists(),
            "lo que no es respaldo no se toca"
        );
    }

    #[test]
    fn proximo_respaldo_a_las_dos() {
        let t = |s: &str| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap();
        assert_eq!(proximo(t("2026-12-14 01:30"), 2), t("2026-12-14 02:00"));
        assert_eq!(proximo(t("2026-12-14 02:00"), 2), t("2026-12-15 02:00"));
        assert_eq!(proximo(t("2026-12-31 23:00"), 2), t("2027-01-01 02:00"));
    }

    #[test]
    fn el_respaldo_diario_atrasado_se_hace_al_despertar() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let t = |s: &str| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap();
        assert!(!atrasado(&carpeta, t("2026-12-15 01:59"), 2));
        assert!(atrasado(&carpeta, t("2026-12-15 07:10"), 2));
        let dir = carpeta.respaldos().join("2026-12-15");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("tablero.db"), b"x").unwrap();
        assert!(!atrasado(&carpeta, t("2026-12-15 07:10"), 2));
    }

    #[tokio::test]
    async fn antes_de_actualizar_la_base_queda_una_copia() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        assert_eq!(antes_de_actualizar(&carpeta).await.unwrap(), None);
        // Una base de una versión anterior (le faltan migraciones).
        let pool = base::abrir_sin_migrar(&carpeta.base()).await.unwrap();
        base::MIGRACIONES.run_to(5, &pool).await.unwrap();
        pool.close().await;
        let copia = antes_de_actualizar(&carpeta).await.unwrap().unwrap();
        assert!(copia.ends_with("antes-de-actualizar-0005/tablero.db"));
        let vieja = base::abrir_solo_lectura(&copia).await.unwrap();
        assert_eq!(base::migraciones_aplicadas(&vieja).await.unwrap(), 5);
        vieja.close().await;
        // Al día: nada que copiar.
        base::abrir(&carpeta.base()).await.unwrap().close().await;
        assert_eq!(antes_de_actualizar(&carpeta).await.unwrap(), None);
    }

    #[tokio::test]
    async fn recuperar_un_respaldo_de_verdad_deja_todo_como_estaba_ese_dia() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        let org = "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5";
        base::asegurar_organizacion(
            &pool,
            &crate::config::Organizacion {
                id: org.into(),
                nombre: "Prueba".into(),
            },
        )
        .await
        .unwrap();
        for i in 0..50 {
            base::auditar(&pool, org, "prueba", &format!("antes {i}"), None)
                .await
                .unwrap();
        }
        let foto: Vec<String> = sqlx::query_scalar("SELECT accion FROM auditoria ORDER BY accion")
            .fetch_all(&pool)
            .await
            .unwrap();
        respaldar(&pool, &carpeta, d("2026-12-14"), 14)
            .await
            .unwrap();
        // Después del respaldo pasan cosas (que se pierden al recuperar, pero quedan aparte).
        base::auditar(&pool, org, "prueba", "después", None)
            .await
            .unwrap();
        pool.close().await;

        assert!(recuperar(&carpeta, "no-existe").await.is_err());
        assert!(recuperar(&carpeta, "../2026-12-14").await.is_err());
        // Dos bases apartadas de recuperaciones anteriores: tras esta quedan solo las 2 últimas.
        for viejo in ["2026-01-01-080000", "2026-06-01-080000"] {
            fs::create_dir_all(
                carpeta
                    .respaldos()
                    .join(format!("{ANTES_DE_RECUPERAR}{viejo}")),
            )
            .unwrap();
        }
        let aparte = recuperar(&carpeta, "2026-12-14").await.unwrap();
        let apartadas: Vec<String> = fs::read_dir(carpeta.respaldos())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(ANTES_DE_RECUPERAR))
            .collect();
        assert_eq!(apartadas.len(), 2, "{apartadas:?}");
        assert!(!apartadas.iter().any(|n| n.ends_with("2026-01-01-080000")));

        let pool = base::abrir(&carpeta.base()).await.unwrap();
        let ahora: Vec<String> = sqlx::query_scalar("SELECT accion FROM auditoria ORDER BY accion")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(ahora, foto, "la base recuperada tiene lo mismo que ese día");
        pool.close().await;
        let antes = base::abrir_solo_lectura(&aparte).await.unwrap();
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM auditoria WHERE accion = 'después'")
            .fetch_one(&antes)
            .await
            .unwrap();
        assert_eq!(n, 1, "la base de antes de recuperar quedó aparte, completa");
        antes.close().await;
    }

    #[tokio::test]
    async fn un_respaldo_danado_no_se_recupera() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        base::abrir(&carpeta.base()).await.unwrap().close().await;
        let dir = carpeta.respaldos().join("2026-12-14");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("tablero.db"), b"esto no es una base").unwrap();
        let antes = fs::read(carpeta.base()).unwrap();
        assert!(recuperar(&carpeta, "2026-12-14").await.is_err());
        assert_eq!(
            fs::read(carpeta.base()).unwrap(),
            antes,
            "la base no cambió"
        );
    }

    #[tokio::test]
    async fn la_copia_a_otro_disco_lleva_todo_y_solo_copia_lo_nuevo() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path().join("datos")).unwrap();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        fs::write(carpeta.config(), "config").unwrap();
        carpeta.escribir("claves/correo-a.bin", b"cifrada").unwrap();
        carpeta.escribir("correo/a/2026-12/1.eml", b"uno").unwrap();
        carpeta
            .escribir("whatsapp/medios/chat/2026-12/foto.jpg", b"foto")
            .unwrap();
        carpeta
            .escribir("whatsapp/motor/sesion.db", b"llaves")
            .unwrap();

        // Disco no conectado: no se crea nada y queda anotado.
        let usb = tmp.path().join("usb");
        let no_esta = usb.join("no-conectado").join("Copias");
        assert!(copiar_fuera(&pool, &carpeta, &no_esta).await.is_err());
        assert!(!no_esta.exists());
        assert!(
            estado_copia(&carpeta)
                .error
                .unwrap()
                .contains("no está conectado")
        );
        assert!(toca_copia(&carpeta, Local::now().naive_local()));

        fs::create_dir(&usb).unwrap();
        let c = copiar_fuera(&pool, &carpeta, &usb).await.unwrap();
        assert_eq!(c.nuevos, 3);
        let raiz = usb.join("BuildDesk");
        assert!(sana(&raiz.join("tablero.db")).await);
        assert_eq!(fs::read(raiz.join("config.toml")).unwrap(), b"config");
        assert_eq!(
            fs::read(raiz.join("claves/correo-a.bin")).unwrap(),
            b"cifrada"
        );
        assert_eq!(
            fs::read(raiz.join("whatsapp/medios/chat/2026-12/foto.jpg")).unwrap(),
            b"foto"
        );
        assert!(
            !raiz.join("whatsapp/motor").exists(),
            "las sesiones de WhatsApp no salen"
        );
        let e = estado_copia(&carpeta);
        assert!(e.ultima.is_some() && e.error.is_none());
        assert!(!toca_copia(&carpeta, Local::now().naive_local()));

        carpeta.escribir("correo/a/2026-12/2.eml", b"dos").unwrap();
        let c = copiar_fuera(&pool, &carpeta, &usb).await.unwrap();
        assert_eq!(
            (c.nuevos, c.ya_estaban),
            (2, 2),
            "la clave y el correo nuevo"
        );

        // Dos a la vez («Copiar ahora» con la semanal corriendo): la segunda no empieza.
        let (a, b) = tokio::join!(
            copiar_fuera(&pool, &carpeta, &usb),
            copiar_fuera(&pool, &carpeta, &usb)
        );
        assert!(a.is_ok());
        assert!(b.unwrap_err().to_string().contains("ya se está haciendo"));
        assert!(
            copiar_fuera(&pool, &carpeta, &usb).await.is_ok(),
            "y después sí"
        );

        // Nunca dentro de la carpeta de datos.
        assert!(copiar_fuera(&pool, &carpeta, carpeta.raiz()).await.is_err());

        // N.º 406: ni a OneDrive ni a Dropbox, aunque la carpeta exista: no se copia nada y queda anotado.
        for nube in ["OneDrive", "Dropbox"] {
            let destino = tmp.path().join(nube).join("Copias");
            fs::create_dir_all(&destino).unwrap();
            let e = copiar_fuera(&pool, &carpeta, &destino)
                .await
                .unwrap_err()
                .to_string();
            assert!(e.contains(nube) && e.contains("memoria USB"), "{e}");
            assert!(!destino.join("BuildDesk").exists());
            assert!(estado_copia(&carpeta).error.unwrap().contains(nube));
        }
        pool.close().await;
    }

    /// Versión 3.2: la copia que ya estaba en `Tablero` (antes del nombre BuildDesk) pasa a `BuildDesk` y se sigue
    /// llenando sin copiar otra vez lo que ya tenía; nunca se mueve una carpeta `Tablero` que tiene adentro los datos.
    #[tokio::test]
    async fn la_copia_externa_de_antes_pasa_a_builddesk() {
        let tmp = ::pruebas::carpeta();
        let usb = tmp.path().join("usb");
        let carpeta = Carpeta::en(tmp.path().join("pc").join("Tablero").join("datos")).unwrap();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        fs::write(carpeta.config(), "config").unwrap();
        carpeta.escribir("correo/a/2026-12/1.eml", b"uno").unwrap();
        let vieja = usb.join("Tablero");
        fs::create_dir_all(vieja.join("correo/a/2026-12")).unwrap();
        fs::write(vieja.join("correo/a/2026-12/1.eml"), b"uno").unwrap();

        let c = copiar_fuera(&pool, &carpeta, &usb).await.unwrap();
        assert_eq!(c.ya_estaban, 1, "lo de antes no se copia otra vez");
        assert!(!vieja.exists());
        assert_eq!(
            fs::read(usb.join("BuildDesk/correo/a/2026-12/1.eml")).unwrap(),
            b"uno"
        );
        assert_eq!(carpeta_externa(&usb), usb.join("BuildDesk"));

        // La carpeta de los datos se llama «Tablero» y la copia apunta a la de arriba: no se toca.
        let arriba = tmp.path().join("pc");
        assert!(copiar_fuera(&pool, &carpeta, &arriba).await.is_err());
        assert!(carpeta.base().exists() && !arriba.join("BuildDesk").exists());
        pool.close().await;
    }
}
