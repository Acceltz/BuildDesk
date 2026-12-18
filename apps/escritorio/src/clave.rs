//! Versión 0.4.2 (paso 4.8): la clave para abrir BuildDesk (decisiones 712-732 de `08-decisiones.md`).
//!
//! - Se pide **solo al abrir** (no hay bloqueo por inactividad). Protege la pantalla: **no cifra los datos**.
//! - Se guarda solo su **huella** (argon2id con sal, formato PHC) en la base (`clave_abrir`, migración 0041).
//! - **El bloqueo está en Rust:** mientras no se escriba, todo comando de la pantalla devuelve «Bloqueado» salvo los
//!   de la clave ([`SIN_CLAVE`]). Se revisa en un solo sitio, [`revisar`], que envuelve a todos los comandos
//!   registrados en `main.rs` (`todo_comando_registrado_pasa_por_la_revision_de_la_clave` lo comprueba).
//! - Tras 5 intentos equivocados seguidos hay que esperar 30 s, y la espera crece ([`espera`]).
//! - **Si la olvida, se recupera con Windows** (Windows Hello o la clave de su cuenta, [`ConWindows`]): entra y pone
//!   otra, o la quita. No se pierde nada.
//! - El servicio (correo y WhatsApp) corre igual aunque falte la clave; los avisos de Windows salen sin texto ni
//!   nombres ([`AVISO_BLOQUEADO`]).
//! - La consola y el conector de Claude (`builddesk-consola.exe`) no piden clave: no pasan por aquí.

#[cfg(windows)]
pub mod con_windows;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::Serialize;
use tauri::Runtime;
use tauri::ipc::Invoke;

use crate::datos::{Datos, R};

/// Lo que devuelve un comando mientras falta la clave.
pub const BLOQUEADO: &str = "Bloqueado";

/// Los únicos comandos que funcionan sin la clave: saber si hay clave, escribirla y recuperarla con Windows. Ninguno
/// da ni cambia datos.
pub const SIN_CLAVE: &[&str] = &[
    "clave_estado",
    "clave_abrir",
    "clave_con_windows",
    // 0.4.3: «Intentar de nuevo» cuando BuildDesk está abierto en la otra cuenta de Windows (todavía no hay datos).
    "reintentar_abrir",
];

/// El aviso de Windows mientras falta la clave: ni el chat, ni quién escribió, ni el texto.
pub const AVISO_BLOQUEADO: (&str, &str) = ("BuildDesk", "Llegó algo nuevo");

/// Lo más corta que puede ser una clave.
const MINIMO: usize = 4;
/// Intentos equivocados seguidos antes de hacer esperar.
const INTENTOS: i64 = 5;
/// Cuánto vale «Confirmar con Windows» para poner otra clave o quitarla.
const RECUPERADA_VALE: Duration = Duration::from_secs(10 * 60);
/// Cuánto dura «reabrir sin pedir la clave» (al guardar en Sistema o al tocar «Actualizar» BuildDesk se reabre solo;
/// antes hace su respaldo final, que puede tardar unos minutos).
const REABRIR_SEGUNDOS: i64 = 600;

/// La pantalla ya escribió la clave (o no hay clave). Uno por proceso: BuildDesk tiene una sola ventana.
static ABIERTA: AtomicBool = AtomicBool::new(false);
/// Cuándo confirmó Windows que es el usuario (para poner otra clave o quitarla sin la de antes).
static RECUPERADA: Mutex<Option<Instant>> = Mutex::new(None);
/// Versión 0.4.2, arreglo de la revisión (n.º 772): la variable de entorno con la que el BuildDesk que se reabre solo
/// trae el valor al azar de «reabrir sin pedir la clave» (en la base queda solo su sha256, `reabrir_huella`).
pub const VARIABLE_REABRIR: &str = "TABLERO_REABRIR";
/// El valor que trajo este proceso al abrir (lo toma [`tomar_del_entorno`], lo primero de `main`); se gasta al abrir.
static TRAIDO: Mutex<Option<String>> = Mutex::new(None);
/// Los intentos van de a uno (dos a la vez no se saltan la cuenta de fallidos).
static UNO_A_LA_VEZ: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub fn abierta() -> bool {
    ABIERTA.load(Ordering::SeqCst)
}

pub fn marcar_abierta() {
    ABIERTA.store(true, Ordering::SeqCst);
}

/// ¿Puede correr `comando` así? Con la clave escrita, todos; sin ella, solo los de [`SIN_CLAVE`].
pub fn permitido(comando: &str, abierta: bool) -> bool {
    abierta || SIN_CLAVE.contains(&comando)
}

/// La revisión de cada comando de la pantalla, antes de llegar a él: envuelve al `generate_handler!` de `main.rs`.
pub fn revisar<R: Runtime>(pedido: Invoke<R>, todos: &dyn Fn(Invoke<R>) -> bool) -> bool {
    if permitido(pedido.message.command(), abierta()) {
        todos(pedido)
    } else {
        pedido.resolver.reject(BLOQUEADO);
        true
    }
}

/// El título y el texto de un aviso de Windows: sin la clave, solo «BuildDesk: llegó algo nuevo» y sin foto.
pub fn aviso<'a>(
    bloqueado: bool,
    titulo: &'a str,
    texto: &'a str,
    foto: Option<&'a std::path::Path>,
) -> (&'a str, &'a str, Option<&'a std::path::Path>) {
    if bloqueado {
        (AVISO_BLOQUEADO.0, AVISO_BLOQUEADO.1, None)
    } else {
        (titulo, texto, foto)
    }
}

// ---------------------------------------------------------------- la huella

/// La huella de una clave: argon2id con una sal al azar, en el formato PHC (`$argon2id$v=19$…`).
pub fn huella(clave: &str) -> R<String> {
    use argon2::password_hash::PasswordHasher;
    argon2::Argon2::default()
        .hash_password(clave.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| format!("No se pudo guardar la clave: {e}"))
}

/// ¿La clave es la de esa huella?
pub fn verifica(clave: &str, huella: &str) -> bool {
    use argon2::password_hash::PasswordVerifier;
    use argon2::password_hash::phc::PasswordHash;
    PasswordHash::new(huella).is_ok_and(|h| {
        argon2::Argon2::default()
            .verify_password(clave.as_bytes(), &h)
            .is_ok()
    })
}

/// La espera tras `fallidos` intentos equivocados seguidos: nada hasta 4; 30 s al quinto y el doble con cada uno
/// más, hasta una hora.
pub fn espera(fallidos: i64) -> Duration {
    if fallidos < INTENTOS {
        return Duration::ZERO;
    }
    let veces = (fallidos - INTENTOS).min(7) as u32;
    Duration::from_secs((30u64 << veces).min(3600))
}

/// Lo que falta de la espera, contado desde el último intento equivocado.
fn falta(fallidos: i64, ultimo_fallo: Option<&str>, ahora: DateTime<Utc>) -> Duration {
    let Some(desde) = ultimo_fallo.and_then(|f| DateTime::parse_from_rfc3339(f).ok()) else {
        return Duration::ZERO;
    };
    let pasado = (ahora - desde.with_timezone(&Utc))
        .to_std()
        .unwrap_or(Duration::ZERO);
    espera(fallidos).saturating_sub(pasado)
}

fn segundos(d: Duration) -> u64 {
    d.as_secs() + u64::from(d.subsec_nanos() > 0)
}

fn valida(nueva: &str) -> R<()> {
    if nueva.chars().count() < MINIMO {
        return Err(format!(
            "La clave debe tener al menos {MINIMO} letras o números."
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------- en la base

#[derive(Default, sqlx::FromRow)]
struct Fila {
    huella: Option<String>,
    fallidos: i64,
    ultimo_fallo: Option<String>,
    preguntada: bool,
    reabrir_hasta: Option<String>,
    reabrir_huella: Option<String>,
}

fn org(d: &Datos) -> &str {
    &d.config.organizacion.id
}

async fn leer(d: &Datos) -> R<Fila> {
    Ok(sqlx::query_as(
        "SELECT huella, fallidos, ultimo_fallo, preguntada, reabrir_hasta, reabrir_huella FROM clave_abrir
         WHERE organizacion_id = ?",
    )
    .bind(org(d))
    .fetch_optional(&d.pool)
    .await
    .map_err(|e| e.to_string())?
    .unwrap_or_default())
}

/// Cambia la fila (la crea si no estaba). En `sql` (un `UPDATE clave_abrir SET … WHERE organizacion_id = ?1`),
/// `?2` es `valor` y `?3` la hora de ahora; cada uno se usa solo si hace falta.
async fn cambiar(d: &Datos, sql: &'static str, valor: Option<&str>) -> R<()> {
    sqlx::query("INSERT OR IGNORE INTO clave_abrir (organizacion_id) VALUES (?)")
        .bind(org(d))
        .execute(&d.pool)
        .await
        .map_err(|e| e.to_string())?;
    let mut q = sqlx::query(sql).bind(org(d));
    if sql.contains("?2") || sql.contains("?3") {
        q = q.bind(valor);
    }
    if sql.contains("?3") {
        q = q.bind(nucleo::base::ahora());
    }
    q.execute(&d.pool).await.map_err(|e| e.to_string())?;
    Ok(())
}

async fn auditar(d: &Datos, accion: &str) {
    if let Err(e) = nucleo::base::auditar(&d.pool, org(d), "usuario", accion, None).await {
        tracing::warn!("Clave: no se pudo anotar en el registro ({accion}): {e}");
    }
}

/// Lo que la pantalla de la clave necesita saber.
#[derive(Debug, Serialize, PartialEq)]
pub struct Estado {
    /// BuildDesk todavía está abriendo la carpeta (no se sabe si hay clave).
    pub abriendo: bool,
    /// No se pudo abrir la carpeta: el porqué.
    pub error: Option<String>,
    pub hay_clave: bool,
    /// Ya se escribió (o no hay clave): la pantalla de siempre puede abrir.
    pub abierta: bool,
    /// Segundos que faltan para poder intentar otra vez.
    pub espera: u64,
    /// Mostrar una vez «Ponga una clave para abrir BuildDesk».
    pub preguntar: bool,
    /// 0.4.3: BuildDesk está abierto en esta otra cuenta de Windows (se espera «Intentar de nuevo»).
    pub otra_cuenta: Option<String>,
}

impl Estado {
    pub fn sin_datos(abriendo: bool, error: Option<String>) -> Estado {
        Estado {
            abriendo,
            error,
            hay_clave: false,
            abierta: false,
            espera: 0,
            preguntar: false,
            otra_cuenta: None,
        }
    }

    /// 0.4.3: abierto en la otra cuenta de Windows.
    pub fn en_otra_cuenta(cuenta: String) -> Estado {
        Estado {
            otra_cuenta: Some(cuenta),
            ..Estado::sin_datos(false, None)
        }
    }
}

pub async fn estado(d: &Datos, abierta: bool) -> R<Estado> {
    estado_a(d, abierta, Utc::now()).await
}

/// [`estado`] a una hora dada (las pruebas la fijan para no depender de lo ocupado que esté el PC).
async fn estado_a(d: &Datos, abierta: bool, ahora: DateTime<Utc>) -> R<Estado> {
    let f = leer(d).await?;
    let hay_clave = f.huella.is_some();
    Ok(Estado {
        abriendo: false,
        error: None,
        hay_clave,
        abierta,
        espera: segundos(falta(f.fallidos, f.ultimo_fallo.as_deref(), ahora)),
        preguntar: abierta && !hay_clave && !f.preguntada,
        otra_cuenta: None,
    })
}

/// N.º 772: lo primero de `main`: toma el valor de «reabrir sin pedir la clave» que trajo este proceso y lo borra de
/// sus variables, para que nada de lo que BuildDesk abre (Claude Code, la consola) lo herede.
///
/// # Safety
/// Sin otros hilos todavía (cambia las variables de entorno del proceso).
pub unsafe fn tomar_del_entorno() {
    if let Some(v) = std::env::var_os(VARIABLE_REABRIR) {
        // SAFETY: lo dice quien llama (todavía no hay otros hilos).
        unsafe { std::env::remove_var(VARIABLE_REABRIR) };
        *TRAIDO.lock().unwrap_or_else(|e| e.into_inner()) = v.into_string().ok();
    }
}

/// La huella (sha256 en hex) del valor de reabrir: en la base nunca va el valor.
fn huella_reabrir(valor: &str) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(valor.as_bytes()))
}

/// Al abrir la carpeta: ¿se abre sin pedir la clave? Sí si no hay clave, o si BuildDesk se reabrió solo hace poco
/// con la clave ya escrita (al guardar en Sistema o al tocar «Actualizar»), una sola vez y solo **el BuildDesk que se
/// reabrió**: el que trae en su variable el valor cuya huella quedó en la base (n.º 772). Otro que se abra en esos
/// minutos (a mano, o desde otra cuenta de Windows) la pide.
pub async fn al_abrir(d: &Datos) -> R<bool> {
    let traido = TRAIDO.lock().unwrap_or_else(|e| e.into_inner()).take();
    al_abrir_con(d, traido.as_deref()).await
}

async fn al_abrir_con(d: &Datos, traido: Option<&str>) -> R<bool> {
    let f = leer(d).await?;
    if f.huella.is_none() {
        return Ok(true);
    }
    let Some(hasta) = f.reabrir_hasta else {
        return Ok(false);
    };
    // La marca se gasta al abrir, sirva o no.
    sqlx::query(
        "UPDATE clave_abrir SET reabrir_hasta = NULL, reabrir_huella = NULL WHERE organizacion_id = ?",
    )
    .bind(org(d))
    .execute(&d.pool)
    .await
    .map_err(|e| e.to_string())?;
    let a_tiempo =
        DateTime::parse_from_rfc3339(&hasta).is_ok_and(|h| h.with_timezone(&Utc) > Utc::now());
    let es_este = match (traido, f.reabrir_huella.as_deref()) {
        (Some(t), Some(h)) => huella_reabrir(t) == h,
        _ => false,
    };
    if a_tiempo && !es_este {
        tracing::warn!(
            "Clave: había una marca de reabrir, pero no es de este BuildDesk: se pide la clave."
        );
    }
    Ok(a_tiempo && es_este)
}

/// BuildDesk se va a reabrir solo (al guardar en Sistema o al tocar «Actualizar») con la clave ya escrita: deja la
/// marca para no volver a pedirla y devuelve el valor al azar que debe llevar el BuildDesk que se reabre en la
/// variable [`VARIABLE_REABRIR`] (n.º 772). `None` si la clave no está escrita (no hay nada que saltarse).
pub async fn reabrir_sin_pedir(d: &Datos) -> R<Option<String>> {
    if !abierta() {
        return Ok(None);
    }
    marcar_reabrir(d).await.map(Some)
}

async fn marcar_reabrir(d: &Datos) -> R<String> {
    let valor = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let hasta = (Utc::now() + chrono::Duration::seconds(REABRIR_SEGUNDOS))
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    sqlx::query("INSERT OR IGNORE INTO clave_abrir (organizacion_id) VALUES (?)")
        .bind(org(d))
        .execute(&d.pool)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query(
        "UPDATE clave_abrir SET reabrir_hasta = ?2, reabrir_huella = ?3 WHERE organizacion_id = ?1",
    )
    .bind(org(d))
    .bind(&hasta)
    .bind(huella_reabrir(&valor))
    .execute(&d.pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(valor)
}

/// Revisa una clave contra la guardada, contando los intentos equivocados y con su espera. Sin clave guardada, vale.
pub async fn probar(d: &Datos, clave: &str) -> R<()> {
    let _turno = UNO_A_LA_VEZ.lock().await;
    let f = leer(d).await?;
    let Some(guardada) = f.huella else {
        return Ok(());
    };
    let falta = falta(f.fallidos, f.ultimo_fallo.as_deref(), Utc::now());
    if !falta.is_zero() {
        return Err(format!(
            "Demasiados intentos. Espere {} segundos y vuelva a intentarlo.",
            segundos(falta)
        ));
    }
    let clave = zeroize::Zeroizing::new(clave.to_string());
    let bien = tauri::async_runtime::spawn_blocking(move || verifica(&clave, &guardada))
        .await
        .map_err(|e| e.to_string())?;
    if bien {
        if f.fallidos > 0 {
            cambiar(
                d,
                "UPDATE clave_abrir SET fallidos = 0, ultimo_fallo = NULL
                 WHERE organizacion_id = ?1",
                None,
            )
            .await?;
        }
        return Ok(());
    }
    cambiar(
        d,
        "UPDATE clave_abrir SET fallidos = fallidos + 1, ultimo_fallo = ?3
         WHERE organizacion_id = ?1",
        None,
    )
    .await?;
    let fallidos = f.fallidos + 1;
    if fallidos == INTENTOS {
        auditar(d, "clave_espera").await;
    }
    let espera = espera(fallidos);
    Err(if espera.is_zero() {
        "Esa no es la clave.".to_string()
    } else {
        format!(
            "Esa no es la clave. Demasiados intentos: espere {} segundos y vuelva a intentarlo.",
            espera.as_secs()
        )
    })
}

/// Pone una clave o la cambia. Si ya había una, pide la de ahora (`actual`), salvo que Windows acabe de confirmar
/// que es el usuario (`recuperada`).
pub async fn poner(d: &Datos, nueva: &str, actual: Option<&str>, recuperada: bool) -> R<()> {
    valida(nueva)?;
    let habia = leer(d).await?.huella.is_some();
    if habia && !recuperada {
        probar(d, actual.ok_or("Escriba la clave de ahora.")?).await?;
    }
    let nueva = zeroize::Zeroizing::new(nueva.to_string());
    let h = tauri::async_runtime::spawn_blocking(move || huella(&nueva))
        .await
        .map_err(|e| e.to_string())??;
    cambiar(
        d,
        "UPDATE clave_abrir SET huella = ?2, fallidos = 0, ultimo_fallo = NULL, preguntada = 1, cambiada = ?3
         WHERE organizacion_id = ?1",
        Some(&h),
    )
    .await?;
    auditar(
        d,
        if habia {
            "clave_cambiada"
        } else {
            "clave_puesta"
        },
    )
    .await;
    Ok(())
}

/// Quita la clave (BuildDesk abre sin pedirla). Pide la de ahora o que Windows acabe de confirmar.
pub async fn quitar(d: &Datos, actual: Option<&str>, recuperada: bool) -> R<()> {
    if leer(d).await?.huella.is_none() {
        return Ok(());
    }
    if !recuperada {
        probar(d, actual.ok_or("Escriba la clave de ahora.")?).await?;
    }
    cambiar(
        d,
        "UPDATE clave_abrir SET huella = NULL, fallidos = 0, ultimo_fallo = NULL, preguntada = 1,
             reabrir_hasta = NULL, reabrir_huella = NULL, cambiada = ?3
         WHERE organizacion_id = ?1",
        None,
    )
    .await?;
    auditar(d, "clave_quitada").await;
    Ok(())
}

/// «Ahora no» a «Ponga una clave para abrir BuildDesk»: no vuelve a salir (se puede poner en Sistema).
pub async fn ahora_no(d: &Datos) -> R<()> {
    cambiar(
        d,
        "UPDATE clave_abrir SET preguntada = 1 WHERE organizacion_id = ?1",
        None,
    )
    .await
}

// ---------------------------------------------------------------- recuperar con Windows

/// Que Windows confirme que quien está frente al PC es el usuario de esta cuenta (Windows Hello: PIN, huella o
/// cara; si no está configurado, la clave de su cuenta de Windows). BuildDesk nunca ve ni guarda lo que se escribe
/// ahí (ver [`con_windows`]). Las pruebas usan uno de mentira; el de verdad lo prueba el usuario a mano.
pub trait ConWindows: Send + 'static {
    /// `Ok(true)` si Windows confirmó; `Ok(false)` si se canceló o no confirmó.
    fn confirmar(&self) -> R<bool>;
}

/// Pide la confirmación de Windows (es una ventana del sistema que aparece solo al tocar el enlace). Si confirma,
/// los intentos equivocados vuelven a cero y queda anotado.
pub async fn recuperar(d: &Datos, windows: impl ConWindows) -> R<bool> {
    let si = tauri::async_runtime::spawn_blocking(move || windows.confirmar())
        .await
        .map_err(|e| e.to_string())??;
    if si {
        cambiar(
            d,
            "UPDATE clave_abrir SET fallidos = 0, ultimo_fallo = NULL
             WHERE organizacion_id = ?1",
            None,
        )
        .await?;
        auditar(d, "clave_windows").await;
    }
    Ok(si)
}

/// Windows confirmó: por un rato se puede poner otra clave o quitarla sin la de antes.
pub fn marcar_recuperada() {
    *RECUPERADA.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
}

/// ¿Confirmó Windows hace poco? Se gasta al usarla: devuelve cuándo confirmó, para devolverla
/// ([`devolver_recuperada`]) si lo que se intentó falla.
pub fn tomar_recuperada() -> Option<Instant> {
    RECUPERADA
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .filter(|t| t.elapsed() < RECUPERADA_VALE)
}

/// N.º 781: lo que se intentó con la confirmación de Windows falló (una clave muy corta…): vale para intentar otra
/// vez, pero con la hora de la confirmación de antes. Un fallo no vuelve a empezar los 10 minutos.
pub fn devolver_recuperada(desde: Instant) {
    *RECUPERADA.lock().unwrap_or_else(|e| e.into_inner()) = Some(desde);
}

#[cfg(test)]
mod pruebas {
    use super::*;

    async fn datos(tmp: &::pruebas::Temporal) -> Datos {
        Datos::de_prueba(tmp.path(), |_| {}).await
    }

    #[test]
    fn la_huella_no_es_la_clave_y_la_verifica() {
        let h = huella("puente-2026").unwrap();
        assert!(h.starts_with("$argon2id$v=19$"), "{h}");
        assert!(!h.contains("puente-2026"));
        assert!(verifica("puente-2026", &h));
        assert!(!verifica("puente-2025", &h));
        assert!(!verifica("", &h));
        assert!(!verifica("puente-2026", "no es una huella"));
        // Con sal: la misma clave da otra huella cada vez, y las dos la verifican.
        let otra = huella("puente-2026").unwrap();
        assert_ne!(h, otra);
        assert!(verifica("puente-2026", &otra));
    }

    #[test]
    fn la_espera_empieza_al_quinto_intento_y_crece() {
        for n in 0..5 {
            assert_eq!(espera(n), Duration::ZERO, "{n}");
        }
        assert_eq!(espera(5), Duration::from_secs(30));
        assert_eq!(espera(6), Duration::from_secs(60));
        assert_eq!(espera(7), Duration::from_secs(120));
        assert_eq!(espera(11), Duration::from_secs(1920));
        assert_eq!(espera(12), Duration::from_secs(3600));
        assert_eq!(espera(1000), Duration::from_secs(3600));
        let ahora = Utc::now();
        let hace = |s: i64| (ahora - chrono::Duration::seconds(s)).to_rfc3339();
        assert_eq!(falta(5, Some(&hace(10)), ahora), Duration::from_secs(20));
        assert_eq!(falta(5, Some(&hace(40)), ahora), Duration::ZERO);
        assert_eq!(falta(4, Some(&hace(0)), ahora), Duration::ZERO);
        assert_eq!(falta(9, None, ahora), Duration::ZERO);
    }

    #[test]
    fn sin_la_clave_todo_comando_dice_bloqueado_menos_los_de_la_clave() {
        assert!(permitido("inicio", true));
        assert!(!permitido("inicio", false));
        for c in SIN_CLAVE {
            assert!(permitido(c, false), "{c}");
        }
        assert!(!permitido("clave_poner", false));
        assert!(!permitido("clave_quitar", false));
        assert!(!permitido("", false));
        assert!(!permitido("Clave_estado", false));
    }

    /// Los comandos que registra `main.rs`, sacados de su `generate_handler![…]` (el nombre sin el módulo).
    fn registrados(main: &str) -> Vec<String> {
        let desde = main
            .find("tauri::generate_handler![")
            .expect("main.rs no registra comandos");
        let lista = &main[desde + "tauri::generate_handler![".len()..];
        let lista = &lista[..lista.find(']').unwrap()];
        lista
            .lines()
            .map(|l| l.split("//").next().unwrap().trim().trim_end_matches(','))
            .filter(|l| !l.is_empty())
            .map(|l| l.rsplit("::").next().unwrap().to_string())
            .collect()
    }

    /// Todo comando que registra `main.rs` pasa por la revisión de la clave (una sola envoltura, `con_clave`, que llama
    /// a [`revisar`]) y, sin la clave, dice «Bloqueado»; solo los tres de la clave funcionan sin ella. Un comando
    /// nuevo queda bloqueado solo; si alguien registra comandos por otro lado, esta prueba falla.
    #[test]
    fn todo_comando_registrado_pasa_por_la_revision_de_la_clave() {
        let main = include_str!("main.rs");
        assert_eq!(
            main.matches(".invoke_handler(").count(),
            1,
            "un solo invoke_handler"
        );
        assert_eq!(
            main.matches("generate_handler!").count(),
            1,
            "una sola lista de comandos"
        );
        assert!(
            main.contains(".invoke_handler(con_clave(tauri::generate_handler!["),
            "la lista de comandos va dentro de con_clave"
        );
        assert!(main.contains("move |pedido| clave::revisar(pedido, &todos)"));
        // Ningún otro archivo registra comandos (un plugin con los suyos se saltaría la revisión).
        for (archivo, texto) in [
            ("comandos_visor.rs", include_str!("comandos_visor.rs")),
            ("comandos_clave.rs", include_str!("comandos_clave.rs")),
        ] {
            assert!(!texto.contains("invoke_handler"), "{archivo}");
        }
        let todos = registrados(main);
        assert!(todos.len() > 200, "{}", todos.len());
        assert!(todos.iter().any(|c| c == "inicio") && todos.iter().any(|c| c == "borrar_lista"));
        let mut sin_clave = Vec::new();
        for c in &todos {
            assert!(permitido(c, true), "{c}");
            if permitido(c, false) {
                sin_clave.push(c.as_str());
            }
        }
        sin_clave.sort_unstable();
        assert_eq!(
            sin_clave,
            [
                "clave_abrir",
                "clave_con_windows",
                "clave_estado",
                "reintentar_abrir"
            ]
        );
        // Y los cuatro viven en comandos_clave.rs (ninguno da ni cambia otros datos; 0.4.3: «Intentar de nuevo» solo
        // vuelve a intentar abrir la carpeta).
        for c in SIN_CLAVE {
            assert!(
                include_str!("comandos_clave.rs").contains(&format!("pub async fn {c}(")),
                "{c}"
            );
        }
    }

    #[test]
    fn el_aviso_sin_la_clave_no_dice_nada_de_nadie() {
        let foto = std::path::Path::new(r"C:\Datos de prueba\whatsapp\fotos\ana.jpg");
        assert_eq!(
            aviso(true, "Comité de obra", "Ana: llegó el concreto", Some(foto)),
            ("BuildDesk", "Llegó algo nuevo", None)
        );
        assert_eq!(
            aviso(
                false,
                "Comité de obra",
                "Ana: llegó el concreto",
                Some(foto)
            ),
            ("Comité de obra", "Ana: llegó el concreto", Some(foto))
        );
    }

    #[tokio::test]
    async fn poner_cambiar_y_quitar_la_clave() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        // Sin clave: abre solo y pregunta una vez si se quiere poner.
        assert!(al_abrir(&d).await.unwrap());
        let e = estado(&d, true).await.unwrap();
        assert!(!e.hay_clave && e.preguntar);
        ahora_no(&d).await.unwrap();
        assert!(!estado(&d, true).await.unwrap().preguntar);
        assert!(probar(&d, "lo que sea").await.is_ok());

        assert!(poner(&d, "abc", None, false).await.is_err(), "muy corta");
        poner(&d, "puente-2026", None, false).await.unwrap();
        let guardada: String = sqlx::query_scalar("SELECT huella FROM clave_abrir")
            .fetch_one(&d.pool)
            .await
            .unwrap();
        assert!(guardada.starts_with("$argon2id$") && !guardada.contains("puente"));
        assert!(!al_abrir(&d).await.unwrap(), "con clave, la pide");
        assert!(estado(&d, false).await.unwrap().hay_clave);
        probar(&d, "puente-2026").await.unwrap();
        assert_eq!(probar(&d, "otra").await.unwrap_err(), "Esa no es la clave.");

        // Cambiarla pide la de ahora.
        assert!(poner(&d, "via-rural", None, false).await.is_err());
        assert!(poner(&d, "via-rural", Some("mala"), false).await.is_err());
        poner(&d, "via-rural", Some("puente-2026"), false)
            .await
            .unwrap();
        probar(&d, "via-rural").await.unwrap();
        assert!(probar(&d, "puente-2026").await.is_err());

        // Quitarla también.
        assert!(quitar(&d, Some("puente-2026"), false).await.is_err());
        quitar(&d, Some("via-rural"), false).await.unwrap();
        assert!(al_abrir(&d).await.unwrap());
        let e = estado(&d, true).await.unwrap();
        assert!(!e.hay_clave && !e.preguntar, "ya se preguntó");

        let anotado: Vec<String> = sqlx::query_scalar(
            "SELECT accion FROM auditoria WHERE accion LIKE 'clave_%' ORDER BY rowid",
        )
        .fetch_all(&d.pool)
        .await
        .unwrap();
        assert_eq!(anotado, ["clave_puesta", "clave_cambiada", "clave_quitada"]);
    }

    #[tokio::test]
    async fn tras_cinco_intentos_hay_que_esperar_aunque_acierte() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        poner(&d, "puente-2026", None, false).await.unwrap();
        for _ in 0..4 {
            assert_eq!(probar(&d, "mala").await.unwrap_err(), "Esa no es la clave.");
        }
        assert!(
            probar(&d, "mala")
                .await
                .unwrap_err()
                .contains("espere 30 segundos")
        );
        // Durante la espera ni la buena entra (no se puede adivinar rápido).
        let e = probar(&d, "puente-2026").await.unwrap_err();
        assert!(e.starts_with("Demasiados intentos. Espere "), "{e}");
        // Lo que falta, con un reloj de mentira (la hora del último intento y un poco después): no depende de lo
        // ocupado que esté el PC mientras corre la prueba.
        let fallo: String = sqlx::query_scalar("SELECT ultimo_fallo FROM clave_abrir")
            .fetch_one(&d.pool)
            .await
            .unwrap();
        let fallo = DateTime::parse_from_rfc3339(&fallo)
            .unwrap()
            .with_timezone(&Utc);
        let espera_a = |s: i64| {
            let d = &d;
            async move {
                estado_a(d, false, fallo + chrono::Duration::milliseconds(s))
                    .await
                    .unwrap()
                    .espera
            }
        };
        assert_eq!(espera_a(0).await, 30);
        assert_eq!(espera_a(1_500).await, 29, "medio segundo cuenta como uno");
        assert_eq!(espera_a(29_999).await, 1);
        assert_eq!(espera_a(30_000).await, 0);
        // Con el reloj de verdad, todavía falta algo (la espera es de 30 s; la prueba tarda mucho menos).
        let espera = estado(&d, false).await.unwrap().espera;
        assert!((1..=30).contains(&espera), "{espera}");
        // Pasada la espera (el último intento fue hace 31 s), entra y la cuenta vuelve a cero.
        sqlx::query("UPDATE clave_abrir SET ultimo_fallo = ?")
            .bind((Utc::now() - chrono::Duration::seconds(31)).to_rfc3339())
            .execute(&d.pool)
            .await
            .unwrap();
        probar(&d, "puente-2026").await.unwrap();
        let fallidos: i64 = sqlx::query_scalar("SELECT fallidos FROM clave_abrir")
            .fetch_one(&d.pool)
            .await
            .unwrap();
        assert_eq!(fallidos, 0);
        // Con la cuenta en 5, uno más equivocado ya pide el doble.
        sqlx::query("UPDATE clave_abrir SET fallidos = 5, ultimo_fallo = ?")
            .bind((Utc::now() - chrono::Duration::seconds(31)).to_rfc3339())
            .execute(&d.pool)
            .await
            .unwrap();
        assert!(
            probar(&d, "mala")
                .await
                .unwrap_err()
                .contains("espere 60 segundos")
        );
    }

    /// Windows de mentira: dice lo que se le pida y cuenta las veces que lo llamaron.
    struct WindowsDeMentira(bool, std::sync::Arc<std::sync::atomic::AtomicUsize>);

    impl ConWindows for WindowsDeMentira {
        fn confirmar(&self) -> R<bool> {
            self.1.fetch_add(1, Ordering::SeqCst);
            Ok(self.0)
        }
    }

    #[tokio::test]
    async fn se_recupera_con_windows_sin_la_clave_de_antes() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        poner(&d, "puente-2026", None, false).await.unwrap();
        for _ in 0..6 {
            let _ = probar(&d, "mala").await;
        }
        let veces = std::sync::Arc::default();
        // Windows no confirma (canceló): nada cambia.
        assert!(
            !recuperar(&d, WindowsDeMentira(false, std::sync::Arc::clone(&veces)))
                .await
                .unwrap()
        );
        assert!(estado(&d, false).await.unwrap().espera > 0);
        // Windows confirma: se acaba la espera y se pone otra sin la de antes.
        assert!(
            recuperar(&d, WindowsDeMentira(true, std::sync::Arc::clone(&veces)))
                .await
                .unwrap()
        );
        assert_eq!(veces.load(Ordering::SeqCst), 2);
        assert_eq!(estado(&d, false).await.unwrap().espera, 0);
        poner(&d, "nueva-clave", None, true).await.unwrap();
        probar(&d, "nueva-clave").await.unwrap();
        // O se quita, también sin la de antes.
        quitar(&d, None, true).await.unwrap();
        assert!(al_abrir(&d).await.unwrap());
        let anotado: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM auditoria WHERE accion = 'clave_windows'")
                .fetch_one(&d.pool)
                .await
                .unwrap();
        assert_eq!(anotado, 1);
    }

    #[test]
    fn lo_confirmado_por_windows_vale_una_vez() {
        marcar_recuperada();
        let t = tomar_recuperada().expect("recién confirmada");
        assert!(tomar_recuperada().is_none());
        // N.º 781: si lo que se intentó falla, vuelve con su hora de antes (no con la de ahora)...
        devolver_recuperada(t);
        assert_eq!(tomar_recuperada(), Some(t));
        // ...así que una confirmación de hace más de 10 minutos ya no vale aunque se devuelva.
        devolver_recuperada(Instant::now() - RECUPERADA_VALE - Duration::from_secs(1));
        assert!(tomar_recuperada().is_none());
    }

    #[tokio::test]
    async fn al_reabrirse_solo_no_la_pide_una_vez() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        poner(&d, "puente-2026", None, false).await.unwrap();
        let valor = marcar_reabrir(&d).await.unwrap();
        // En la base queda solo la huella del valor, nunca el valor.
        let (hasta, huella): (Option<String>, Option<String>) =
            sqlx::query_as("SELECT reabrir_hasta, reabrir_huella FROM clave_abrir")
                .fetch_one(&d.pool)
                .await
                .unwrap();
        assert!(hasta.is_some());
        assert_eq!(huella.as_deref(), Some(huella_reabrir(&valor).as_str()));
        assert!(!huella.unwrap().contains(&valor));
        // El BuildDesk que se reabrió (trae el valor) entra sin la clave, una sola vez.
        assert!(al_abrir_con(&d, Some(&valor)).await.unwrap());
        assert!(
            !al_abrir_con(&d, Some(&valor)).await.unwrap(),
            "una sola vez"
        );
        // N.º 772: otro BuildDesk que se abre en esos minutos (sin el valor, o con otro) la pide, y la marca se borra.
        for otro in [None, Some("otro-valor")] {
            let valor = marcar_reabrir(&d).await.unwrap();
            assert!(!al_abrir_con(&d, otro).await.unwrap(), "{otro:?}");
            assert!(
                !al_abrir_con(&d, Some(&valor)).await.unwrap(),
                "la marca se borró aunque no sirvió"
            );
        }
        // Vencida, tampoco.
        let valor = marcar_reabrir(&d).await.unwrap();
        sqlx::query("UPDATE clave_abrir SET reabrir_hasta = ?")
            .bind((Utc::now() - chrono::Duration::seconds(1)).to_rfc3339())
            .execute(&d.pool)
            .await
            .unwrap();
        assert!(!al_abrir_con(&d, Some(&valor)).await.unwrap());
        // Una marca de antes del arreglo (sin huella) no abre nada.
        sqlx::query("UPDATE clave_abrir SET reabrir_hasta = ?, reabrir_huella = NULL")
            .bind((Utc::now() + chrono::Duration::seconds(60)).to_rfc3339())
            .execute(&d.pool)
            .await
            .unwrap();
        assert!(!al_abrir_con(&d, Some("x")).await.unwrap());
    }
}
