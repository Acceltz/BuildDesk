//! Versión 0.4.3: el uso de tokens de Claude Code de esta cuenta de Windows (pedido del usuario: «haz que buildesk
//! también monitoree el uso de tokens»).
//!
//! - **De dónde:** los `.jsonl` que Claude Code guarda en `.claude\projects\` (lo de la terminal y lo de BuildDesk,
//!   también sus subagentes). Solo se sacan números: fecha, modelo, tokens de entrada, salida, escritura y lectura de
//!   caché, la sesión y el nombre corto de la carpeta; **nunca el texto**. Cada mensaje se cuenta una vez
//!   (`message.id:requestId`) y de cada archivo se lee solo lo nuevo, con un tope por pasada.
//! - Lo de `claude -p` sin sesión (reglas, listas, resumen, «Que Claude proponga» y el filtro del Vigilante) no deja
//!   `.jsonl`: se toma el `modelUsage` de su resultado ([`anotar_resultado`]).
//! - **El límite semanal del plan:** Claude Code lo dice en el evento `rate_limit_event` de `stream-json` (la parte
//!   usada de la ventana `seven_day` y cuándo se renueva). Se guarda el último con su hora ([`anotar_evento`]). No se
//!   leen credenciales ni se llama a ninguna API.
//! - Cada uso queda con la cuenta de Claude con que se hizo (la del evento «session-owner» del archivo o, si no lo
//!   tiene, la conectada al leerlo).
//! - Claude Desktop (el chat) no se puede contar, y lo de la otra cuenta de Windows solo se ve cuando BuildDesk se
//!   abre allá.

use super::precios::{self, Tokens};
use anyhow::{Context, Result};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, SecondsFormat, TimeZone, Utc};
use nucleo::base::SqlitePool;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

/// Lo más que se lee en una pasada (lo que falte se lee en la siguiente).
pub const TOPE_PASADA: u64 = 256 * 1024 * 1024;
/// Una línea de un .jsonl más larga que esto no se lee (se salta).
const LINEA_MAXIMA: u64 = 32 * 1024 * 1024;
/// Cada cuánto se mira si hay algo nuevo (solo se lee si algo cambió).
pub const CADA: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// Un mensaje de Claude: solo números.
#[derive(Debug, Clone, PartialEq)]
pub struct Fila {
    pub id: String,
    pub fecha: String,
    pub modelo: String,
    pub tokens: Tokens,
    pub sesion: String,
    pub carpeta: String,
    pub tipo: &'static str,
    pub cuenta: Option<String>,
}

/// Quién gastó, por la carpeta donde corrió Claude Code: lo de BuildDesk por su tipo y lo demás es la terminal (con
/// el nombre corto de la carpeta, nunca la ruta).
pub fn tipo_de(cwd: &str) -> (&'static str, String) {
    let partes: Vec<&str> = cwd.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
    let corta = partes.last().copied().unwrap_or_default().to_string();
    for (i, p) in partes.iter().enumerate() {
        let siguiente = partes.get(i + 1).copied().unwrap_or_default();
        let tipo = match p.to_ascii_lowercase().as_str() {
            "claude-fijas" if siguiente.eq_ignore_ascii_case("principal") => "orquestador",
            "claude-fijas" => "etiqueta",
            "claude-agentes" => "agente",
            "claude-vigilante" => "vigilante",
            _ => continue,
        };
        return (tipo, corta);
    }
    ("terminal", corta)
}

// ---------------------------------------------------------------- lo que dice Claude Code mientras corre

/// Lo último que Claude Code dijo del límite semanal.
#[derive(Debug, Clone, PartialEq)]
pub struct Limite {
    /// La parte usada, de 0 a 1.
    pub uso: f64,
    pub renueva: Option<String>,
    pub estado: String,
    pub visto: String,
}

static LIMITE: Mutex<Option<Limite>> = Mutex::new(None);
static SUELTOS: Mutex<Vec<Fila>> = Mutex::new(Vec::new());
static SIN_CUPO: Mutex<Option<DateTime<Utc>>> = Mutex::new(None);

fn hora(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Un evento de `stream-json` (lo llama `programa::correr` con cada línea): guarda el límite semanal si viene.
pub fn anotar_evento(evento: &Value) {
    if evento["type"] != "rate_limit_event" {
        return;
    }
    let info = &evento["rate_limit_info"];
    let semana = &info["unifiedWindows"]["seven_day"];
    let (uso, renueva, estado) = if semana.is_object() {
        (
            semana["utilization"].as_f64(),
            semana["resetsAt"].as_i64(),
            semana["status"].as_str(),
        )
    } else if info["rateLimitType"] == "seven_day" {
        (
            info["utilization"].as_f64(),
            info["resetsAt"].as_i64(),
            info["status"].as_str(),
        )
    } else {
        return;
    };
    let Some(uso) = uso else {
        return;
    };
    *LIMITE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Limite {
        uso: uso.clamp(0.0, 1.0),
        renueva: renueva
            .and_then(|s| Utc.timestamp_opt(s, 0).single())
            .map(hora),
        estado: estado.unwrap_or("allowed").to_string(),
        visto: hora(Utc::now()),
    });
}

/// Claude avisó que se acabó el cupo (lo llama `errores::simple`): el pie se pone rojo un rato.
pub fn avisar_sin_cupo() {
    *SIN_CUPO.lock().unwrap_or_else(|e| e.into_inner()) = Some(Utc::now());
}

/// El resultado de un `claude -p` sin sesión (no deja .jsonl): su `modelUsage`, una fila por modelo.
pub fn anotar_resultado(tipo: &'static str, r: &Value) {
    let filas = de_resultado(tipo, r, Utc::now());
    if !filas.is_empty() {
        SUELTOS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend(filas);
    }
}

fn de_resultado(tipo: &'static str, r: &Value, cuando: DateTime<Utc>) -> Vec<Fila> {
    let Some(modelos) = r["modelUsage"].as_object() else {
        return Vec::new();
    };
    let sesion = r["session_id"]
        .as_str()
        .or(r["uuid"].as_str())
        .map(String::from)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let n = |v: &Value, k: &str| v[k].as_i64().unwrap_or(0).max(0);
    modelos
        .iter()
        .map(|(modelo, u)| Fila {
            id: format!("{sesion}:resultado:{modelo}"),
            fecha: hora(cuando),
            modelo: modelo.clone(),
            tokens: Tokens {
                entrada: n(u, "inputTokens"),
                salida: n(u, "outputTokens"),
                escritura: n(u, "cacheCreationInputTokens"),
                escritura_1h: n(u, "cacheCreationEphemeral1hInputTokens"),
                lectura: n(u, "cacheReadInputTokens"),
            },
            sesion: sesion.clone(),
            carpeta: String::new(),
            tipo,
            cuenta: None,
        })
        .filter(|f| f.tokens.total() > 0)
        .collect()
}

/// Pasa a la base lo que dijo Claude Code mientras corría (el límite semanal y el uso sin sesión), con la cuenta de
/// Claude de ahora.
pub async fn guardar_suelto(pool: &SqlitePool, org: &str, cuenta: Option<&str>) -> Result<()> {
    let limite = LIMITE.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let (Some(l), Some(c)) = (&limite, cuenta) {
        sqlx::query(
            "UPDATE claude_cuentas SET limite_uso = ?, limite_renueva = ?, limite_estado = ?, limite_visto = ?
             WHERE organizacion_id = ? AND id = ?",
        )
        .bind(l.uso)
        .bind(&l.renueva)
        .bind(&l.estado)
        .bind(&l.visto)
        .bind(org)
        .bind(c)
        .execute(pool)
        .await?;
    }
    let sueltas: Vec<Fila> =
        std::mem::take(&mut *SUELTOS.lock().unwrap_or_else(|e| e.into_inner()));
    if !sueltas.is_empty() {
        guardar_filas(pool, org, &sueltas, cuenta).await?;
    }
    Ok(())
}

// ---------------------------------------------------------------- leer los .jsonl

#[derive(Deserialize)]
struct Linea {
    #[serde(rename = "type")]
    tipo: Option<String>,
    timestamp: Option<String>,
    #[serde(rename = "requestId")]
    pedido: Option<String>,
    #[serde(rename = "sessionId")]
    sesion: Option<String>,
    cwd: Option<String>,
    message: Option<Mensaje>,
    #[serde(rename = "accountUuid")]
    cuenta: Option<String>,
}

#[derive(Deserialize)]
struct Mensaje {
    id: Option<String>,
    model: Option<String>,
    usage: Option<Usado>,
}

#[derive(Deserialize)]
struct Usado {
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    cache_creation_input_tokens: Option<i64>,
    cache_read_input_tokens: Option<i64>,
    cache_creation: Option<Escritura>,
}

#[derive(Deserialize)]
struct Escritura {
    ephemeral_1h_input_tokens: Option<i64>,
}

/// Lo que se saca de una línea: un mensaje con su uso o la cuenta dueña de la sesión.
#[derive(Debug, PartialEq)]
enum Sacado {
    Mensaje(Fila),
    Dueno(String),
}

/// Una línea de un .jsonl. Antes de leerla como JSON se mira si puede servir (casi todas son texto).
fn sacar(linea: &str, corte: &str) -> Option<Sacado> {
    let dueno = linea.contains("\"session-owner\"");
    if !dueno && !linea.contains("\"usage\"") {
        return None;
    }
    let l: Linea = serde_json::from_str(linea).ok()?;
    match l.tipo.as_deref() {
        Some("session-owner") => return l.cuenta.filter(|c| !c.is_empty()).map(Sacado::Dueno),
        Some("assistant") => {}
        _ => return None,
    }
    let m = l.message?;
    let modelo = m.model.unwrap_or_default();
    if modelo.is_empty() || modelo.starts_with('<') {
        return None; // «<synthetic>»: lo escribe Claude Code, no es de Claude.
    }
    let fecha = DateTime::parse_from_rfc3339(l.timestamp.as_deref()?)
        .ok()?
        .with_timezone(&Utc);
    let fecha = hora(fecha);
    if fecha.as_str() < corte {
        return None;
    }
    let u = m.usage?;
    let n = |x: Option<i64>| x.unwrap_or(0).max(0);
    let tokens = Tokens {
        entrada: n(u.input_tokens),
        salida: n(u.output_tokens),
        escritura: n(u.cache_creation_input_tokens),
        escritura_1h: n(u.cache_creation.and_then(|c| c.ephemeral_1h_input_tokens)),
        lectura: n(u.cache_read_input_tokens),
    };
    if tokens.total() == 0 {
        return None;
    }
    let mid = m.id?;
    let id = match l.pedido {
        Some(p) if !p.is_empty() => format!("{mid}:{p}"),
        _ => mid,
    };
    let (tipo, carpeta) = tipo_de(l.cwd.as_deref().unwrap_or_default());
    Some(Sacado::Mensaje(Fila {
        id,
        fecha,
        modelo,
        tokens,
        sesion: l.sesion.unwrap_or_default(),
        carpeta,
        tipo,
        cuenta: None,
    }))
}

/// Hasta dónde se leyó un archivo.
#[derive(Debug, Clone, Default, PartialEq, sqlx::FromRow)]
pub struct Leido {
    pub ruta: String,
    pub leido: i64,
    pub tamano: i64,
    pub modificado: String,
    pub cuenta: Option<String>,
}

/// Los .jsonl de `projects` (también los de los subagentes), con su tamaño y cuándo cambiaron.
fn recorrer(dir: &Path, hondo: usize, l: &mut Vec<(PathBuf, u64, SystemTime)>) {
    let Ok(entradas) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entradas.flatten() {
        let Ok(tipo) = e.file_type() else {
            continue;
        };
        let p = e.path();
        if tipo.is_dir() && hondo > 0 {
            recorrer(&p, hondo - 1, l);
        } else if tipo.is_file()
            && p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("jsonl"))
            && let Ok(m) = e.metadata()
        {
            l.push((p, m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
        }
    }
}

/// Lo leído en una pasada.
#[derive(Debug, Default)]
pub struct Cambios {
    pub filas: Vec<Fila>,
    pub archivos: Vec<Leido>,
    /// Quedó algo sin leer por el tope.
    pub falta: bool,
    pub bytes: u64,
}

fn modificado(t: SystemTime) -> String {
    hora(DateTime::<Utc>::from(t))
}

/// Lee lo nuevo de los .jsonl de `projects` (lo de antes de `corte` no se cuenta; un archivo que no cambió desde
/// `corte` y no se conocía ni se abre). Sin la base: corre aparte (`spawn_blocking`).
pub fn leer_cambios(
    projects: &Path,
    conocidos: &HashMap<String, Leido>,
    corte: DateTime<Utc>,
    tope: u64,
) -> Cambios {
    let mut archivos = Vec::new();
    recorrer(projects, 5, &mut archivos);
    let corte_texto = hora(corte);
    let mut c = Cambios::default();
    for (ruta, largo, cambio) in archivos {
        let clave = ruta.to_string_lossy().to_string();
        let antes = conocidos.get(&clave);
        let mod_texto = modificado(cambio);
        match antes {
            Some(a)
                if a.tamano as u64 == largo
                    && a.modificado == mod_texto
                    && a.leido as u64 == largo =>
            {
                continue;
            }
            None if DateTime::<Utc>::from(cambio) < corte => continue,
            _ => {}
        }
        if c.bytes >= tope {
            c.falta = true;
            break;
        }
        // Si el archivo se achicó, se escribió de nuevo: se lee desde el principio.
        let mut desde = antes.map_or(0, |a| a.leido.max(0) as u64);
        if desde > largo {
            desde = 0;
        }
        let mut cuenta = antes.and_then(|a| a.cuenta.clone());
        let hasta = largo.min(desde + (tope - c.bytes).max(LINEA_MAXIMA));
        let Ok(trozo) = leer_trozo(&ruta, desde, hasta) else {
            continue;
        };
        c.bytes += trozo.len() as u64;
        // Solo líneas completas: la última puede estar a medio escribir.
        let fin = match trozo.iter().rposition(|b| *b == b'\n') {
            Some(i) => i + 1,
            None if trozo.len() as u64 >= LINEA_MAXIMA => trozo.len(),
            None => 0,
        };
        let mut nuevas = Vec::new();
        for linea in String::from_utf8_lossy(&trozo[..fin]).lines() {
            match sacar(linea, &corte_texto) {
                Some(Sacado::Mensaje(f)) => nuevas.push(f),
                Some(Sacado::Dueno(d)) => cuenta = Some(d),
                None => {}
            }
        }
        for f in &mut nuevas {
            f.cuenta = cuenta.clone();
        }
        c.filas.extend(nuevas);
        let leido = desde + fin as u64;
        if leido < largo {
            c.falta |= hasta < largo;
        }
        c.archivos.push(Leido {
            ruta: clave,
            leido: leido as i64,
            tamano: largo as i64,
            modificado: mod_texto,
            cuenta,
        });
    }
    c
}

fn leer_trozo(ruta: &Path, desde: u64, hasta: u64) -> std::io::Result<Vec<u8>> {
    let mut f = std::fs::File::open(ruta)?;
    f.seek(SeekFrom::Start(desde))?;
    let mut v = Vec::with_capacity((hasta - desde) as usize);
    f.take(hasta - desde).read_to_end(&mut v)?;
    Ok(v)
}

/// 0.4.4 historial: se cuenta todo lo que Claude Code tenga en el PC, sin corte (pedido del usuario: «me gustaria
/// ver hacia atras lo que me he gastado»). Antes solo desde el primero del mes o hace 31 días.
const SIN_CORTE: DateTime<Utc> = DateTime::<Utc>::MIN_UTC;

async fn guardar_filas(
    pool: &SqlitePool,
    org: &str,
    filas: &[Fila],
    cuenta_de_ahora: Option<&str>,
) -> Result<()> {
    let mut tx = pool.begin().await?;
    for f in filas {
        // El mismo mensaje puede venir en varias líneas (una por parte de la respuesta): se queda lo mayor.
        sqlx::query(
            "INSERT INTO claude_uso (id, organizacion_id, fecha, modelo, entrada, salida, cache_escritura,
                 cache_escritura_1h, cache_lectura, sesion, carpeta, tipo, cuenta)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT DO UPDATE SET entrada = MAX(entrada, excluded.entrada),
                 salida = MAX(salida, excluded.salida),
                 cache_escritura = MAX(cache_escritura, excluded.cache_escritura),
                 cache_escritura_1h = MAX(cache_escritura_1h, excluded.cache_escritura_1h),
                 cache_lectura = MAX(cache_lectura, excluded.cache_lectura)",
        )
        .bind(&f.id)
        .bind(org)
        .bind(&f.fecha)
        .bind(&f.modelo)
        .bind(f.tokens.entrada)
        .bind(f.tokens.salida)
        .bind(f.tokens.escritura)
        .bind(f.tokens.escritura_1h)
        .bind(f.tokens.lectura)
        .bind(&f.sesion)
        .bind(&f.carpeta)
        .bind(f.tipo)
        .bind(f.cuenta.as_deref().or(cuenta_de_ahora))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

static PASANDO: AtomicBool = AtomicBool::new(false);
static ULTIMA_PASADA: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// Cómo fue una pasada.
#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct Pasada {
    pub mensajes: usize,
    pub bytes: u64,
    pub falta: bool,
}

/// Lee lo nuevo de `dir` (la carpeta `.claude`) y lo guarda. Si ya hay una pasada corriendo, no hace nada.
pub async fn pasar(
    pool: &SqlitePool,
    org: &str,
    dir: &Path,
    cuenta_de_ahora: Option<&str>,
    tope: u64,
) -> Result<Pasada> {
    if PASANDO.swap(true, Ordering::SeqCst) {
        return Ok(Pasada::default());
    }
    struct Soltar;
    impl Drop for Soltar {
        fn drop(&mut self) {
            PASANDO.store(false, Ordering::SeqCst);
        }
    }
    let _soltar = Soltar;
    let conocidos: HashMap<String, Leido> = sqlx::query_as::<_, Leido>(
        "SELECT ruta, leido, tamano, modificado, cuenta FROM claude_uso_archivos WHERE organizacion_id = ?",
    )
    .bind(org)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|l| (l.ruta.clone(), l))
    .collect();
    let projects = dir.join("projects");
    let c =
        tokio::task::spawn_blocking(move || leer_cambios(&projects, &conocidos, SIN_CORTE, tope))
            .await?;
    guardar_filas(pool, org, &c.filas, cuenta_de_ahora).await?;
    let mut tx = pool.begin().await?;
    for a in &c.archivos {
        sqlx::query(
            "INSERT INTO claude_uso_archivos (organizacion_id, ruta, leido, tamano, modificado, cuenta)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT DO UPDATE SET leido = excluded.leido, tamano = excluded.tamano,
                 modificado = excluded.modificado, cuenta = COALESCE(excluded.cuenta, cuenta)",
        )
        .bind(org)
        .bind(&a.ruta)
        .bind(a.leido)
        .bind(a.tamano)
        .bind(&a.modificado)
        .bind(&a.cuenta)
        .execute(&mut *tx)
        .await?;
    }
    // 0.4.4 historial: lo guardado no se borra nunca (antes, a los 100 días): Claude Code borra sus .jsonl viejos
    // (a los 30 días, de fábrica), pero aquí queda.
    tx.commit().await?;
    *ULTIMA_PASADA.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
    Ok(Pasada {
        mensajes: c.filas.len(),
        bytes: c.bytes,
        falta: c.falta,
    })
}

/// Lee todo lo nuevo (varias pasadas si hace falta, hasta `veces`) con la cuenta de ahora. Sin carpeta de Claude
/// Code, nada.
pub async fn poner_al_dia(pool: &SqlitePool, org: &str, veces: usize) -> Result<Pasada> {
    let cuenta = super::cuenta::mirar(pool, org).await?.map(|c| c.id);
    guardar_suelto(pool, org, cuenta.as_deref()).await?;
    let Some(lugar) = super::cuenta::lugar() else {
        return Ok(Pasada::default());
    };
    let mut total = Pasada::default();
    for _ in 0..veces.max(1) {
        let p = pasar(pool, org, &lugar.dir, cuenta.as_deref(), TOPE_PASADA).await?;
        total.mensajes += p.mensajes;
        total.bytes += p.bytes;
        total.falta = p.falta;
        if !p.falta {
            break;
        }
    }
    Ok(total)
}

/// ¿Hace menos de `segundos` que se leyó?
pub fn leido_hace_poco(segundos: u64) -> bool {
    ULTIMA_PASADA
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some_and(|t| t.elapsed().as_secs() < segundos)
}

/// Mientras BuildDesk está abierto: al abrir y cada [`CADA`] mira la cuenta y lee lo nuevo (si nada cambió, solo
/// mira el tamaño de los archivos).
pub async fn vigilar(pool: SqlitePool, org: String) {
    tokio::time::sleep(std::time::Duration::from_secs(20)).await;
    loop {
        let empezo = std::time::Instant::now();
        match poner_al_dia(&pool, &org, 8).await {
            Ok(p) if p.mensajes > 0 || p.bytes > 0 => tracing::info!(
                "Claude: uso de tokens al día ({} mensajes nuevos, {} KB leídos en {} ms)",
                p.mensajes,
                p.bytes / 1024,
                empezo.elapsed().as_millis()
            ),
            Ok(_) => {}
            Err(e) => tracing::warn!("Claude: no se pudo leer el uso de tokens: {e:#}"),
        }
        tokio::time::sleep(CADA).await;
    }
}

// ---------------------------------------------------------------- lo que ve la pantalla

/// Una suma de tokens con lo que equivaldría en dólares.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Suma {
    pub entrada: i64,
    pub salida: i64,
    pub escritura: i64,
    pub lectura: i64,
    pub total: i64,
    pub usd: f64,
    /// Tokens de modelos sin precio conocido (no entran en `usd`).
    pub sin_precio: i64,
}

impl Suma {
    fn sumar(&mut self, modelo: &str, grande: bool, t: &Tokens) {
        self.entrada += t.entrada;
        self.salida += t.salida;
        self.escritura += t.escritura;
        self.lectura += t.lectura;
        self.total += t.total();
        match precios::costo(modelo, grande, t) {
            Some(c) => self.usd += c,
            None => self.sin_precio += t.total(),
        }
    }
}

/// Un grupo con su suma («quién gastó» o un modelo).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Grupo {
    /// El tipo (orquestador, etiqueta, agente, vigilante, lista, reglas, resumen, clasificar, terminal) o el modelo.
    pub clave: String,
    /// Solo en la terminal: el nombre corto de la carpeta.
    pub carpeta: String,
    #[serde(flatten)]
    pub suma: Suma,
}

/// Un periodo del panel: hoy, 7 días o el mes.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Periodo {
    pub suma: Suma,
    pub quien: Vec<Grupo>,
    pub modelos: Vec<Grupo>,
}

/// Un día de las barras.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Dia {
    pub fecha: String,
    pub total: i64,
    pub usd: f64,
}

/// El panel de Sistema › Costos y plazos.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Panel {
    pub hoy: Periodo,
    pub semana: Periodo,
    pub mes: Periodo,
    /// Los últimos 30 días, del más viejo al de hoy.
    pub dias: Vec<Dia>,
    /// 0.4.4 historial: todo lo guardado, mes por mes, del más nuevo al más viejo.
    pub meses: Vec<Mes>,
    pub precios_fecha: &'static str,
}

/// 0.4.4 historial: lo de un mes de todo el historial («2026-11»).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Mes {
    pub mes: String,
    #[serde(flatten)]
    pub suma: Suma,
}

/// 0.4.4 historial: un mes escogido: sus días (todos, del 1 al último, o hasta hoy si es el de ahora) y quién gastó.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DetalleMes {
    pub mes: String,
    pub dias: Vec<Dia>,
    #[serde(flatten)]
    pub periodo: Periodo,
}

/// Lo de un periodo mientras se suma: el total, por quién (tipo y carpeta) y por modelo.
type Sumas = (
    Suma,
    BTreeMap<(String, String), Suma>,
    BTreeMap<String, Suma>,
);
/// El límite semanal guardado de una cuenta: uso, renovación, cuándo se supo y estado.
type LimiteGuardado = (Option<f64>, Option<String>, Option<String>, Option<String>);

#[derive(sqlx::FromRow)]
struct Agrupado {
    dia: String,
    tipo: String,
    carpeta: String,
    modelo: String,
    grande: bool,
    entrada: i64,
    salida: i64,
    escritura: i64,
    escritura_1h: i64,
    lectura: i64,
}

impl Agrupado {
    fn tokens(&self) -> Tokens {
        Tokens {
            entrada: self.entrada,
            salida: self.salida,
            escritura: self.escritura,
            escritura_1h: self.escritura_1h,
            lectura: self.lectura,
        }
    }
}

/// El comienzo de un día del PC, en UTC como en la base.
fn inicio_utc(dia: NaiveDate) -> String {
    Local
        .from_local_datetime(&dia.and_hms_opt(0, 0, 0).unwrap_or_default())
        .earliest()
        .map(|d| hora(d.with_timezone(&Utc)))
        .unwrap_or_default()
}

/// Lo guardado de una cuenta (`None`: todas) desde el día `desde` (`None`: desde siempre) y antes del día `hasta`,
/// sumado por día del PC, quién y modelo.
async fn agrupado(
    pool: &SqlitePool,
    org: &str,
    cuenta: Option<&str>,
    desde: Option<NaiveDate>,
    hasta: Option<NaiveDate>,
) -> Result<Vec<Agrupado>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT date(fecha, 'localtime') AS dia, tipo,
                CASE WHEN tipo = 'terminal' THEN carpeta ELSE '' END AS carpeta, modelo,
                (modelo LIKE 'claude-haiku-5-5%' AND entrada + cache_escritura + cache_lectura > {lim}) AS grande,
                SUM(entrada) AS entrada, SUM(salida) AS salida, SUM(cache_escritura) AS escritura,
                SUM(cache_escritura_1h) AS escritura_1h, SUM(cache_lectura) AS lectura
         FROM claude_uso WHERE organizacion_id = ?1 AND (?2 IS NULL OR fecha >= ?2) AND (?3 IS NULL OR fecha < ?3)
           AND (?4 IS NULL OR cuenta = ?4)
         GROUP BY dia, tipo, 3, modelo, grande",
        lim = precios::HAIKU_55_LIMITE
    )))
    .bind(org)
    .bind(desde.map(inicio_utc))
    .bind(hasta.map(inicio_utc))
    .bind(cuenta)
    .fetch_all(pool)
    .await?)
}

/// Suma una fila en un periodo: el total, por quién y por modelo.
fn sumar_en(p: &mut Sumas, f: &Agrupado) {
    let t = f.tokens();
    let (suma, quien, modelos) = p;
    suma.sumar(&f.modelo, f.grande, &t);
    quien
        .entry((f.tipo.clone(), f.carpeta.clone()))
        .or_default()
        .sumar(&f.modelo, f.grande, &t);
    modelos
        .entry(precios::base(&f.modelo).to_string())
        .or_default()
        .sumar(&f.modelo, f.grande, &t);
}

/// Un periodo ya sumado, con quién y modelos del que más gastó al que menos.
fn periodo((suma, quien, modelos): Sumas) -> Periodo {
    let ordenar = |mut v: Vec<Grupo>| {
        v.sort_by(|a, b| b.suma.total.cmp(&a.suma.total).then(a.clave.cmp(&b.clave)));
        v
    };
    Periodo {
        suma,
        quien: ordenar(
            quien
                .into_iter()
                .map(|((clave, carpeta), suma)| Grupo {
                    clave,
                    carpeta,
                    suma,
                })
                .collect(),
        ),
        modelos: ordenar(
            modelos
                .into_iter()
                .map(|(clave, suma)| Grupo {
                    clave,
                    carpeta: String::new(),
                    suma,
                })
                .collect(),
        ),
    }
}

/// Los días de `dias` (sumados) de `desde` a `hasta` (los dos incluidos), con cero los que no tienen nada.
fn barras(dias: &BTreeMap<String, Suma>, desde: NaiveDate, hasta: NaiveDate) -> Vec<Dia> {
    desde
        .iter_days()
        .take_while(|d| *d <= hasta)
        .map(|d| {
            let fecha = d.to_string();
            let s = dias.get(&fecha).cloned().unwrap_or_default();
            Dia {
                fecha,
                total: s.total,
                usd: s.usd,
            }
        })
        .collect()
}

/// El panel de una cuenta de Claude (`None`: todas), con `hoy` como el día de hoy del PC.
pub async fn panel(
    pool: &SqlitePool,
    org: &str,
    cuenta: Option<&str>,
    hoy: NaiveDate,
) -> Result<Panel> {
    let primero = NaiveDate::from_ymd_opt(hoy.year(), hoy.month(), 1).unwrap_or(hoy);
    let (hoy_t, semana_t, mes_t) = (
        hoy.to_string(),
        (hoy - Duration::days(6)).to_string(),
        primero.to_string(),
    );
    let desde_barras = hoy - Duration::days(29);
    let barras_t = desde_barras.to_string();
    let mut periodos: [Sumas; 3] = Default::default();
    let mut dias: BTreeMap<String, Suma> = BTreeMap::new();
    let mut meses: BTreeMap<String, Suma> = BTreeMap::new();
    // 0.4.4 historial: todo lo guardado (para los meses); lo de los últimos días sale de las mismas filas.
    for f in &agrupado(pool, org, cuenta, None, None).await? {
        let t = f.tokens();
        meses
            .entry(f.dia.get(..7).unwrap_or_default().to_string())
            .or_default()
            .sumar(&f.modelo, f.grande, &t);
        if f.dia < barras_t && f.dia < mes_t {
            continue;
        }
        dias.entry(f.dia.clone())
            .or_default()
            .sumar(&f.modelo, f.grande, &t);
        for (i, desde) in [&hoy_t, &semana_t, &mes_t].into_iter().enumerate() {
            if f.dia.as_str() < desde.as_str() || f.dia.as_str() > hoy_t.as_str() {
                continue;
            }
            sumar_en(&mut periodos[i], f);
        }
    }
    let [hoy_p, semana_p, mes_p] = periodos.map(periodo);
    Ok(Panel {
        hoy: hoy_p,
        semana: semana_p,
        mes: mes_p,
        dias: barras(&dias, desde_barras, hoy),
        meses: meses
            .into_iter()
            .rev()
            .map(|(mes, suma)| Mes { mes, suma })
            .collect(),
        precios_fecha: precios::FECHA,
    })
}

/// 0.4.4 historial: un mes de todo el historial (`mes` = «AAAA-MM») de una cuenta (`None`: todas): sus días y quién
/// gastó. El mes de ahora llega hasta `hoy`.
pub async fn mes(
    pool: &SqlitePool,
    org: &str,
    cuenta: Option<&str>,
    mes: &str,
    hoy: NaiveDate,
) -> Result<DetalleMes> {
    let primero = NaiveDate::parse_from_str(&format!("{}-01", mes.trim()), "%Y-%m-%d")
        .ok()
        .filter(|d| d.year() >= 2000)
        .context("Ese mes no se entiende (va como 2026-11).")?;
    let siguiente = primero
        .checked_add_months(chrono::Months::new(1))
        .context("Ese mes no se entiende.")?;
    let ultimo = (siguiente - Duration::days(1)).min(hoy.max(primero));
    let mut total: Sumas = Default::default();
    let mut dias: BTreeMap<String, Suma> = BTreeMap::new();
    for f in &agrupado(pool, org, cuenta, Some(primero), Some(siguiente)).await? {
        dias.entry(f.dia.clone())
            .or_default()
            .sumar(&f.modelo, f.grande, &f.tokens());
        sumar_en(&mut total, f);
    }
    Ok(DetalleMes {
        mes: primero.format("%Y-%m").to_string(),
        dias: barras(&dias, primero, ultimo),
        periodo: periodo(total),
    })
}

/// Lo de hoy de una cuenta (la sección Claude: «Hoy: X tokens (≈ US$ Y)»).
pub async fn de_hoy(pool: &SqlitePool, org: &str, cuenta: Option<&str>) -> Result<Suma> {
    Ok(panel(pool, org, cuenta, Local::now().date_naive())
        .await?
        .hoy
        .suma)
}

/// La línea «Claude» del pie del menú.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Pie {
    /// El nombre propio de la cuenta de ahora (va en el `title`).
    pub nombre: String,
    /// La parte usada del límite semanal del plan (0 a 100), si Claude Code la dijo y sigue valiendo.
    pub porcentaje: Option<f64>,
    pub renueva: Option<String>,
    /// Cuándo se supo el porcentaje.
    pub visto: Option<String>,
    /// Si no hay porcentaje: los tokens de esta semana (de lunes a hoy) de la cuenta de ahora.
    pub semana: Suma,
    /// Claude avisó que se acabó el cupo (hace menos de 5 horas) o el límite dice «rejected».
    pub sin_cupo: bool,
}

/// El lunes de la semana de `hoy`.
pub fn lunes(hoy: NaiveDate) -> NaiveDate {
    hoy - Duration::days(hoy.weekday().num_days_from_monday() as i64)
}

/// La línea del pie para la cuenta `cuenta` (`None`: no hay cuenta conocida) a la hora `ahora`.
pub async fn pie(
    pool: &SqlitePool,
    org: &str,
    cuenta: Option<&str>,
    nombre: String,
    ahora: DateTime<Local>,
) -> Result<Pie> {
    let limite: Option<LimiteGuardado> =
        match cuenta {
            Some(c) => sqlx::query_as(
                "SELECT limite_uso, limite_renueva, limite_visto, limite_estado FROM claude_cuentas
                 WHERE organizacion_id = ? AND id = ?",
            )
            .bind(org)
            .bind(c)
            .fetch_optional(pool)
            .await?,
            None => None,
        };
    let ahora_utc = hora(ahora.with_timezone(&Utc));
    // Vale mientras no haya pasado la renovación (y si no la dijo, por un día).
    let vigente = limite.as_ref().and_then(|(uso, renueva, visto, estado)| {
        let uso = (*uso)?;
        let vale = match renueva {
            Some(r) => r.as_str() > ahora_utc.as_str(),
            None => visto
                .as_deref()
                .is_some_and(|v| v > hora(ahora.with_timezone(&Utc) - Duration::days(1)).as_str()),
        };
        vale.then(|| (uso, renueva.clone(), visto.clone(), estado.clone()))
    });
    let semana_desde = lunes(ahora.date_naive());
    let desde_utc = Local
        .from_local_datetime(&semana_desde.and_hms_opt(0, 0, 0).unwrap_or_default())
        .earliest()
        .map(|d| hora(d.with_timezone(&Utc)))
        .unwrap_or_default();
    let filas: Vec<(String, bool, i64, i64, i64, i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT modelo, (modelo LIKE 'claude-haiku-5-5%' AND entrada + cache_escritura + cache_lectura > {lim}),
                SUM(entrada), SUM(salida), SUM(cache_escritura), SUM(cache_escritura_1h), SUM(cache_lectura)
         FROM claude_uso WHERE organizacion_id = ?1 AND fecha >= ?2 AND cuenta IS ?3 GROUP BY 1, 2",
        lim = precios::HAIKU_55_LIMITE
    )))
    .bind(org)
    .bind(desde_utc)
    .bind(cuenta)
    .fetch_all(pool)
    .await?;
    let mut semana = Suma::default();
    for (modelo, grande, entrada, salida, escritura, escritura_1h, lectura) in filas {
        semana.sumar(
            &modelo,
            grande,
            &Tokens {
                entrada,
                salida,
                escritura,
                escritura_1h,
                lectura,
            },
        );
    }
    let avisado = SIN_CUPO
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some_and(|t| ahora.with_timezone(&Utc) - t < Duration::hours(5));
    let rechazado = vigente
        .as_ref()
        .is_some_and(|(_, _, _, e)| e.as_deref() == Some("rejected"));
    Ok(Pie {
        nombre,
        porcentaje: vigente.as_ref().map(|(u, ..)| (u * 1000.0).round() / 10.0),
        renueva: vigente.as_ref().and_then(|(_, r, ..)| r.clone()),
        visto: vigente.as_ref().and_then(|(_, _, v, _)| v.clone()),
        semana,
        sin_cupo: avisado || rechazado,
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::prueba::base;
    use serde_json::json;

    fn linea_asistente(id: &str, pedido: &str, cwd: &str, fecha: &str, salida: i64) -> String {
        json!({
            "type": "assistant", "timestamp": fecha, "requestId": pedido, "sessionId": "s1", "cwd": cwd,
            "message": {"id": id, "model": "claude-opus-5-5", "content": [{"type": "text", "text": "NO SE GUARDA"}],
                "usage": {"input_tokens": 10, "output_tokens": salida, "cache_creation_input_tokens": 100,
                    "cache_read_input_tokens": 1000, "cache_creation": {"ephemeral_1h_input_tokens": 100}}}
        })
        .to_string()
    }

    #[test]
    fn quien_gasto_sale_de_la_carpeta_sin_la_ruta() {
        assert_eq!(
            tipo_de(r"D:\x\datos\claude-fijas\principal"),
            ("orquestador", "principal".into())
        );
        assert_eq!(
            tipo_de("/d/x/datos/claude-fijas/etiqueta-obra").0,
            "etiqueta"
        );
        assert_eq!(tipo_de(r"D:\x\datos\claude-agentes\abc").0, "agente");
        assert_eq!(tipo_de(r"D:\x\datos\claude-vigilante\obra").0, "vigilante");
        assert_eq!(
            tipo_de(r"D:\Proyectos\Mi obra"),
            ("terminal", "Mi obra".into())
        );
    }

    /// Solo números, cada mensaje una vez, solo lo nuevo de cada archivo (también los subagentes) y, desde la 0.4.4,
    /// también lo más viejo (sin corte). El texto de la conversación no llega a la base.
    #[tokio::test]
    async fn lee_solo_lo_nuevo_y_cuenta_cada_mensaje_una_vez() {
        let (tmp, _, pool, config) = base(|_| {}).await;
        let org = config.organizacion.id.as_str();
        let dir = tmp.path().join("casa").join(".claude");
        let proyecto = dir.join("projects").join("D--Proyectos-Obra");
        std::fs::create_dir_all(proyecto.join("s1").join("subagents")).unwrap();
        let hoy = hora(Utc::now());
        let viejo = "2000-01-01T00:00:00Z";
        let principal = proyecto.join("s1.jsonl");
        std::fs::write(
            &principal,
            [
                json!({"type": "user", "message": {"role": "user", "content": "con \"usage\" en el texto"},
                       "timestamp": hoy, "cwd": "D:\\Proyectos\\Obra"})
                .to_string(),
                linea_asistente("m1", "r1", r"D:\Proyectos\Obra", &hoy, 5),
                // La misma respuesta en otra línea (otra parte): se cuenta una vez, con lo mayor.
                linea_asistente("m1", "r1", r"D:\Proyectos\Obra", &hoy, 50),
                linea_asistente("m0", "r0", r"D:\Proyectos\Obra", viejo, 5),
                json!({"type": "assistant", "timestamp": hoy, "message": {"id": "x", "model": "<synthetic>",
                       "usage": {"input_tokens": 0, "output_tokens": 0}}})
                .to_string(),
                json!({"type": "session-owner", "accountUuid": "cuenta-del-archivo", "sessionId": "s1"})
                    .to_string(),
            ]
            .join("\n")
                + "\n",
        )
        .unwrap();
        std::fs::write(
            proyecto.join("s1").join("subagents").join("agent-1.jsonl"),
            linea_asistente("m2", "r2", r"D:\datos\claude-agentes\a1", &hoy, 7) + "\n",
        )
        .unwrap();
        let p = pasar(&pool, org, &dir, Some("cuenta-de-ahora"), TOPE_PASADA)
            .await
            .unwrap();
        assert_eq!(p.mensajes, 4, "{p:?}");
        assert!(!p.falta);
        let filas: Vec<(String, i64, String, String, Option<String>)> =
            sqlx::query_as("SELECT id, salida, tipo, carpeta, cuenta FROM claude_uso ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            filas,
            [
                (
                    "m0:r0".into(),
                    5,
                    "terminal".into(),
                    "Obra".into(),
                    Some("cuenta-del-archivo".into())
                ),
                (
                    "m1:r1".into(),
                    50,
                    "terminal".into(),
                    "Obra".into(),
                    Some("cuenta-del-archivo".into())
                ),
                (
                    "m2:r2".into(),
                    7,
                    "agente".into(),
                    "a1".into(),
                    Some("cuenta-de-ahora".into())
                ),
            ]
        );
        // Ningún texto ni ruta completa en la base.
        let todo: String = sqlx::query_scalar(
            "SELECT group_concat(id || modelo || sesion || carpeta || tipo, '|') FROM claude_uso",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(
            !todo.contains("NO SE GUARDA") && !todo.contains("Proyectos"),
            "{todo}"
        );
        // Otra pasada sin cambios no lee nada; una línea nueva (y una a medio escribir) solo lo nuevo.
        let p = pasar(&pool, org, &dir, None, TOPE_PASADA).await.unwrap();
        assert_eq!((p.mensajes, p.bytes), (0, 0));
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&principal)
            .unwrap();
        use std::io::Write;
        writeln!(
            f,
            "{}",
            linea_asistente("m3", "r3", r"D:\Proyectos\Obra", &hoy, 1)
        )
        .unwrap();
        write!(f, "{{\"type\":\"assistant\",\"usage").unwrap();
        drop(f);
        let p = pasar(&pool, org, &dir, None, TOPE_PASADA).await.unwrap();
        assert_eq!(p.mensajes, 1);
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM claude_uso")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(n, 4);
    }

    /// 0.4.4 historial: lo guardado no se pierde aunque Claude Code borre sus .jsonl viejos (a los 30 días, de
    /// fábrica): el resumen por mes de todo el historial, los días de un mes escogido y quién gastó en él.
    #[tokio::test]
    async fn lo_guardado_se_sigue_viendo_aunque_claude_code_borre_sus_archivos() {
        let (tmp, _, pool, config) = base(|_| {}).await;
        let org = config.organizacion.id.as_str();
        let dir = tmp.path().join("casa").join(".claude");
        let proyecto = dir.join("projects").join("D--Proyectos-Obra");
        std::fs::create_dir_all(&proyecto).unwrap();
        let hoy = Local::now().date_naive();
        let hace = hoy - Duration::days(200);
        let a_las_doce = |d: NaiveDate| {
            hora(
                Local
                    .from_local_datetime(&d.and_hms_opt(12, 0, 0).unwrap())
                    .earliest()
                    .unwrap()
                    .with_timezone(&Utc),
            )
        };
        let viejo = proyecto.join("vieja.jsonl");
        std::fs::write(
            &viejo,
            [
                linea_asistente("v1", "r1", r"D:\Proyectos\Obra", &a_las_doce(hace), 40),
                linea_asistente(
                    "v2",
                    "r2",
                    r"D:\x\datos\claude-fijas\principal",
                    &a_las_doce(hace),
                    60,
                ),
            ]
            .join("\n")
                + "\n",
        )
        .unwrap();
        std::fs::write(
            proyecto.join("nueva.jsonl"),
            linea_asistente("n1", "r3", r"D:\Proyectos\Obra", &a_las_doce(hoy), 7) + "\n",
        )
        .unwrap();
        pasar(&pool, org, &dir, None, TOPE_PASADA).await.unwrap();
        // Claude Code borra el archivo viejo; la próxima pasada no borra nada de la base.
        std::fs::remove_file(&viejo).unwrap();
        pasar(&pool, org, &dir, None, TOPE_PASADA).await.unwrap();
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM claude_uso")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(n, 3);
        let p = panel(&pool, org, None, hoy).await.unwrap();
        let mes_viejo = hace.format("%Y-%m").to_string();
        let meses: Vec<(&str, i64)> = p
            .meses
            .iter()
            .map(|m| (m.mes.as_str(), m.suma.salida))
            .collect();
        assert_eq!(
            meses,
            [
                (hoy.format("%Y-%m").to_string().as_str(), 7),
                (mes_viejo.as_str(), 100)
            ],
            "del más nuevo al más viejo"
        );
        let m = mes(&pool, org, None, &mes_viejo, hoy).await.unwrap();
        assert_eq!(m.periodo.suma.salida, 100);
        assert_eq!(
            m.dias.iter().map(|d| d.total).sum::<i64>(),
            m.periodo.suma.total
        );
        assert_eq!(m.dias[0].fecha, format!("{mes_viejo}-01"));
        assert!(
            m.dias
                .iter()
                .any(|d| d.fecha == hace.to_string() && d.total > 0)
        );
        let quien: Vec<&str> = m.periodo.quien.iter().map(|g| g.clave.as_str()).collect();
        assert_eq!(quien, ["orquestador", "terminal"]);
        // El mes de ahora llega hasta hoy.
        let ahora = mes(&pool, org, None, &hoy.format("%Y-%m").to_string(), hoy)
            .await
            .unwrap();
        assert_eq!(ahora.dias.last().unwrap().fecha, hoy.to_string());
    }

    /// Lo de `claude -p` sin sesión, el límite semanal del evento y el aviso de cupo llegan a la base y al pie.
    #[tokio::test]
    async fn el_pie_con_el_porcentaje_o_con_los_tokens_de_la_semana() {
        let (_tmp, _, pool, config) = base(|_| {}).await;
        let org = config.organizacion.id.as_str();
        let c = super::super::cuenta::CuentaClaude {
            id: "u1".into(),
            correo: "u1@correo.example".into(),
            organizacion: String::new(),
        };
        super::super::cuenta::anotar(&pool, org, &c, "oficina")
            .await
            .unwrap();
        let ahora = Local::now();
        // Sin porcentaje: los tokens de la semana.
        let filas = de_resultado(
            "reglas",
            &json!({"session_id": "s9", "modelUsage": {"claude-haiku-5-5": {"inputTokens": 3, "outputTokens": 4,
                "cacheReadInputTokens": 0, "cacheCreationInputTokens": 0}}}),
            Utc::now(),
        );
        assert_eq!(filas.len(), 1);
        SUELTOS.lock().unwrap().extend(filas);
        guardar_suelto(&pool, org, Some("u1")).await.unwrap();
        let p = pie(&pool, org, Some("u1"), "Oficina".into(), ahora)
            .await
            .unwrap();
        assert_eq!((p.porcentaje, p.semana.total), (None, 7));
        // Claude Code dijo el límite semanal.
        let renueva = (Utc::now() + Duration::days(2)).timestamp();
        anotar_evento(
            &json!({"type": "rate_limit_event", "rate_limit_info": {"status": "allowed",
            "unifiedWindows": {"seven_day": {"utilization": 0.461, "resetsAt": renueva, "status": "allowed"}}}}),
        );
        guardar_suelto(&pool, org, Some("u1")).await.unwrap();
        let p = pie(&pool, org, Some("u1"), "Oficina".into(), ahora)
            .await
            .unwrap();
        assert_eq!(p.porcentaje, Some(46.1));
        assert!(p.renueva.is_some());
        // Ya pasó la renovación: el porcentaje ya no vale.
        let despues = ahora + Duration::days(3);
        let p = pie(&pool, org, Some("u1"), "Oficina".into(), despues)
            .await
            .unwrap();
        assert_eq!(p.porcentaje, None);
    }

    /// El panel: hoy, 7 días y el mes, las barras de 30 días, quién gastó (BuildDesk por tipo; la terminal por
    /// carpeta), por modelo y por cuenta; un modelo desconocido sale sin precio.
    #[tokio::test]
    async fn el_panel_por_periodo_quien_modelo_y_cuenta() {
        let (_tmp, _, pool, config) = base(|_| {}).await;
        let org = config.organizacion.id.as_str();
        let hoy = Local::now().date_naive();
        let a_utc = |d: NaiveDate| {
            hora(
                Local
                    .from_local_datetime(&d.and_hms_opt(12, 0, 0).unwrap())
                    .earliest()
                    .unwrap()
                    .with_timezone(&Utc),
            )
        };
        let fila = |id: &str,
                    dia: NaiveDate,
                    modelo: &str,
                    tipo: &'static str,
                    carpeta: &str,
                    cuenta: &str| Fila {
            id: id.into(),
            fecha: a_utc(dia),
            modelo: modelo.into(),
            tokens: Tokens {
                entrada: 1_000_000,
                salida: 0,
                escritura: 0,
                escritura_1h: 0,
                lectura: 0,
            },
            sesion: String::new(),
            carpeta: carpeta.into(),
            tipo,
            cuenta: Some(cuenta.into()),
        };
        guardar_filas(
            &pool,
            org,
            &[
                fila("1", hoy, "claude-opus-5-5", "orquestador", "principal", "a"),
                fila("2", hoy, "claude-opus-5-5", "terminal", "Obra", "a"),
                fila(
                    "3",
                    hoy - Duration::days(3),
                    "modelo-raro",
                    "terminal",
                    "Obra",
                    "b",
                ),
                fila(
                    "4",
                    hoy - Duration::days(20),
                    "claude-sonnet-5-5",
                    "agente",
                    "x",
                    "a",
                ),
            ],
            None,
        )
        .await
        .unwrap();
        let p = panel(&pool, org, None, hoy).await.unwrap();
        assert_eq!(p.hoy.suma.total, 2_000_000);
        assert!((p.hoy.suma.usd - 8.0).abs() < 1e-9);
        assert_eq!(p.semana.suma.total, 3_000_000);
        assert_eq!(p.semana.suma.sin_precio, 1_000_000);
        assert_eq!(p.dias.len(), 30);
        assert_eq!(p.dias.last().unwrap().total, 2_000_000);
        let quien: Vec<(String, String)> = p
            .hoy
            .quien
            .iter()
            .map(|g| (g.clave.clone(), g.carpeta.clone()))
            .collect();
        assert!(quien.contains(&("orquestador".into(), String::new())));
        assert!(quien.contains(&("terminal".into(), "Obra".into())));
        assert_eq!(p.hoy.modelos.len(), 1);
        let b = panel(&pool, org, Some("b"), hoy).await.unwrap();
        assert_eq!((b.hoy.suma.total, b.semana.suma.total), (0, 1_000_000));
        assert_eq!(
            lunes(NaiveDate::from_ymd_opt(2026, 12, 18).unwrap()).to_string(),
            "2026-12-14"
        );
    }
}
