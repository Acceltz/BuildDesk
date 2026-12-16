//! Paso 4.5h: lo que le falte al Tablero del conector viejo de WhatsApp (el puente «whatsapp-mcp», ya apagado) se
//! trae **una sola vez**, al arrancar el servicio, y después el conector deja de existir para el Tablero.
//!
//! - Se hace solo si config.toml todavía tiene `[whatsapp] carpeta_conector` (la carpeta `store` del conector, con
//!   su `messages.db`) y no se hizo antes (la marca `datos\whatsapp\conector-viejo.toml`).
//! - Nunca se escribe en la carpeta del conector: `messages.db` (con su `-wal` y `-shm`) se copia a
//!   `datos\whatsapp\.conector-viejo\` y se lee esa copia; los nombres de los contactos se leen de su `whatsapp.db`
//!   en modo «inmutable» de SQLite (sin bloqueos ni archivos nuevos). No se baja nada de internet.
//! - Primero se lee todo; antes de guardar nada se hace un respaldo «antes de borrar». Lo que falta se guarda con
//!   [`crate::juntar`] (origen `conector`, sin repetir lo que ya estaba) y los archivos que el conector alcanzó a
//!   bajar (`store\<chat>\<archivo>`) se copian como los de una exportación, sin repetir uno ya guardado.
//! - Al terminar bien: la marca (con cuántos se trajeron, para el aviso de «Hoy»), la auditoría y config.toml sin
//!   las líneas del conector. Si algo falla, la config se queda como estaba y se intenta en la próxima arrancada
//!   (lo que alcanzó a entrar no se repite). Mientras no termine bien, `datos\whatsapp\conector-viejo-intento.toml`
//!   guarda hasta dónde llegaban los mensajes antes del primer intento (para contar todo lo que entró), el único
//!   respaldo que se hace aunque se reintente y si falló (para que «Hoy» lo diga).
//!
//! shortcut: este archivo (y lo que lo llama: el servicio, el aviso de «Hoy», el permiso de Claude y el campo
//! `carpeta_conector` de la config) se borra cuando el usuario quite las carpetas del conector viejo, después del
//! piloto (paso 4.5h).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use nucleo::base::{ahora, auditar};
use nucleo::carpeta::Carpeta;
use nucleo::config::Config;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

use crate::importar;
use crate::juntar::{self, Entrante, Origen};
use crate::numeros;
use crate::sincronizar::Destino;
use crate::{Error, Resultado};

/// La marca de que ya se trajo (en `datos\whatsapp\`).
const MARCA: &str = "conector-viejo.toml";
/// Un intento que todavía no termina bien (en `datos\whatsapp\`).
const INTENTO: &str = "conector-viejo-intento.toml";
/// Donde se copia `messages.db` para leerla (en `datos\whatsapp\`).
const COPIA: &str = ".conector-viejo";
/// Los medios que tienen archivo.
const CON_ARCHIVO: &[&str] = &["image", "video", "audio", "document", "sticker"];

/// Lo que se trajo. Es también la marca de que ya se hizo.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Hecho {
    /// La carpeta `store` del conector (para que Claude no la lea mientras siga en el PC).
    pub carpeta: String,
    pub fecha: String,
    /// Mensajes que faltaban y se guardaron.
    pub mensajes: usize,
    /// Archivos que faltaban y quedaron ligados a su mensaje.
    pub archivos: usize,
    /// Chats que el Tablero ya no tiene (el usuario borró chats o números) y por eso no se trajeron.
    pub chats_saltados: usize,
    /// El usuario ya vio el aviso de «Hoy».
    #[serde(default)]
    pub aviso_visto: bool,
}

/// Un intento de traerlo que todavía no termina bien.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Intento {
    /// El último mensaje que había (`rowid`) antes de guardar nada: lo que entró después se cuenta en el aviso,
    /// aunque fuera en otro intento.
    #[serde(default)]
    pub tope: i64,
    /// El respaldo de antes del primero. Uno solo aunque se reintente (los «antes de borrar» guardan solo 2).
    #[serde(default)]
    pub respaldo: Option<String>,
    /// Archivos que quedaron ligados en intentos anteriores (chats completos).
    #[serde(default)]
    pub archivos: usize,
    /// Cuándo falló el último: «Hoy» avisa que no se pudo hasta que salga bien.
    #[serde(default)]
    pub fallo: Option<String>,
}

fn ruta_marca(datos: &Path) -> PathBuf {
    datos.join("whatsapp").join(MARCA)
}

fn ruta_intento(datos: &Path) -> PathBuf {
    datos.join("whatsapp").join(INTENTO)
}

fn leer_toml<T: serde::de::DeserializeOwned>(ruta: &Path) -> Option<T> {
    toml::from_str(&std::fs::read_to_string(ruta).ok()?).ok()
}

/// Lo que se trajo, si ya se hizo.
pub fn hecho(datos: &Path) -> Option<Hecho> {
    leer_toml(&ruta_marca(datos))
}

/// El intento que no ha terminado bien, si hay uno.
pub fn intento(datos: &Path) -> Option<Intento> {
    leer_toml(&ruta_intento(datos))
}

/// La carpeta del conector viejo que ya se trajo (sigue en el PC hasta que el usuario la quite).
pub fn carpeta_traida(datos: &Path) -> Option<PathBuf> {
    hecho(datos)
        .map(|h| h.carpeta)
        .filter(|c| !c.trim().is_empty())
        .map(PathBuf::from)
}

/// Escribe `valor` en `ruta` de una sola vez (a un `.nuevo` y luego se cambia el nombre).
fn escribir_toml(ruta: &Path, encabezado: &str, valor: &impl Serialize) -> Resultado<()> {
    let nuevo = ruta.with_extension("toml.nuevo");
    let texto = format!(
        "# {encabezado}\n{}",
        toml::to_string(valor).map_err(|e| Error::Datos(e.to_string()))?
    );
    let error = |ruta: &Path| {
        let ruta = ruta.to_path_buf();
        move |fuente| Error::Archivo { ruta, fuente }
    };
    if let Some(padre) = ruta.parent() {
        std::fs::create_dir_all(padre).map_err(error(padre))?;
    }
    std::fs::write(&nuevo, texto).map_err(error(&nuevo))?;
    std::fs::rename(&nuevo, ruta).map_err(error(ruta))
}

fn escribir_marca(datos: &Path, h: &Hecho) -> Resultado<()> {
    escribir_toml(
        &ruta_marca(datos),
        "Paso 4.5h: lo que faltaba del conector viejo de WhatsApp ya se trajo. No lo borre.",
        h,
    )
}

fn escribir_intento(datos: &Path, i: &Intento) -> Resultado<()> {
    escribir_toml(
        &ruta_intento(datos),
        "Paso 4.5h: traer lo que faltaba del conector viejo de WhatsApp todavía no termina bien. No lo borre.",
        i,
    )
}

/// «Entendido» en el aviso de «Hoy».
pub fn aviso_visto(datos: &Path) -> Resultado<()> {
    let Some(mut h) = hecho(datos) else {
        return Ok(());
    };
    h.aviso_visto = true;
    escribir_marca(datos, &h)
}

/// Al arrancar el servicio. `Ok(None)`: no había nada que hacer (o ya estaba hecho). `Err`: no se pudo; la config
/// queda como estaba y se intenta en la próxima arrancada.
pub async fn al_arrancar(d: &Destino<'_>) -> Resultado<Option<Hecho>> {
    let raiz = d.datos.raiz();
    // Lo que haya quedado de una lectura cortada (se cerró la app mientras se leía la copia).
    let _ = std::fs::remove_dir_all(raiz.join("whatsapp").join(COPIA));
    let ruta_config = d.datos.config();
    let config = Config::cargar(&ruta_config)?;
    let carpeta = config.whatsapp.carpeta_conector.trim().to_string();
    if carpeta.is_empty() {
        return Ok(None);
    }
    if hecho(raiz).is_none() {
        let store = PathBuf::from(&carpeta);
        let mut intento = intento(raiz).unwrap_or_default();
        let mut h = match traer(d, &store, &mut intento).await {
            Ok(h) => h,
            Err(e) => {
                intento.fallo = Some(ahora());
                if let Err(e) = escribir_intento(raiz, &intento) {
                    tracing::warn!(
                        "WhatsApp: no se pudo anotar que falló traer el conector viejo: {e}"
                    );
                }
                return Err(e);
            }
        };
        // Todo lo que entró desde el primer intento, aunque una vez anterior se haya cortado a mitad.
        let mensajes: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT m.id) FROM wa_juntados j JOIN wa_mensajes m ON m.id = j.mensaje_id
             WHERE j.organizacion_id = ? AND j.origen = 'conector' AND m.rowid > ?",
        )
        .bind(d.org)
        .bind(intento.tope)
        .fetch_one(d.pool)
        .await?;
        h.mensajes = usize::try_from(mensajes).unwrap_or_default();
        h.archivos = intento.archivos;
        h.carpeta = carpeta;
        escribir_marca(raiz, &h)?;
        let _ = std::fs::remove_file(ruta_intento(raiz));
        auditar(
            d.pool,
            d.org,
            "servicio",
            "whatsapp_conector_viejo_traido",
            Some(&format!(
                "{} mensajes, {} archivos, {} chats que ya no estaban",
                h.mensajes, h.archivos, h.chats_saltados
            )),
        )
        .await?;
        tracing::info!(
            "WhatsApp: del conector viejo se trajeron {} mensajes y {} archivos que faltaban ({} chats que ya no \
             están en el Tablero no se trajeron)",
            h.mensajes,
            h.archivos,
            h.chats_saltados
        );
        quitar_de_la_config(&ruta_config)?;
        return Ok(Some(h));
    }
    // Ya se había traído (la config volvió a tener la línea): solo se quita otra vez.
    quitar_de_la_config(&ruta_config)?;
    Ok(None)
}

/// config.toml sin las líneas del conector (se vuelve a leer: puede haber cambiado desde que arrancó el servicio).
fn quitar_de_la_config(ruta: &Path) -> Resultado<()> {
    let mut c = Config::cargar(ruta)?;
    c.whatsapp.carpeta_conector.clear();
    c.guardar(ruta)?;
    Ok(())
}

/// Un mensaje del conector.
struct Fila {
    id: String,
    chat: String,
    remitente: String,
    texto: String,
    fecha: DateTime<Utc>,
    mio: bool,
    tipo: String,
    archivo: Option<String>,
}

/// Un chat del conector con sus mensajes.
struct ChatViejo {
    jid: String,
    nombre: Option<String>,
    mensajes: Vec<Fila>,
}

/// Lo leído del conector: chats con mensajes, nombres (número → nombre) y LID → número.
struct Leido {
    chats: Vec<ChatViejo>,
    nombres: HashMap<String, String>,
    lids: HashMap<String, String>,
}

/// El conector guarda la hora local del PC como texto: «2026-12-14 09:30:00-05:00».
fn fecha_conector(texto: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_str(texto, "%Y-%m-%d %H:%M:%S%.f%:z")
        .or_else(|_| DateTime::parse_from_rfc3339(texto))
        .ok()
        .map(|f| f.with_timezone(&Utc))
}

/// «573001234567@s.whatsapp.net» → «573001234567».
fn usuario(jid: &str) -> &str {
    jid.split('@').next().unwrap_or(jid)
}

fn mal(t: impl Into<String>) -> Error {
    Error::Canal(format!("el conector viejo de WhatsApp: {}", t.into()))
}

/// Copia `messages.db` (y su diario) a `datos\whatsapp\.conector-viejo` y la lee entera. La copia se quita al final,
/// salga bien o mal.
async fn leer(datos: &Carpeta, store: &Path) -> Resultado<Leido> {
    let original = store.join("messages.db");
    if !original.is_file() {
        return Err(mal(format!(
            "no se encontró {}; se intenta otra vez la próxima vez que abra el Tablero",
            original.display()
        )));
    }
    let copia = datos.raiz().join("whatsapp").join(COPIA);
    let _ = std::fs::remove_dir_all(&copia);
    std::fs::create_dir_all(&copia).map_err(|fuente| Error::Archivo {
        ruta: copia.clone(),
        fuente,
    })?;
    let r = leer_copia(&original, &copia).await;
    let _ = std::fs::remove_dir_all(&copia);
    let chats = r?;
    let (nombres, lids) = contactos(&store.join("whatsapp.db")).await;
    Ok(Leido {
        chats,
        nombres,
        lids,
    })
}

async fn leer_copia(original: &Path, copia: &Path) -> Resultado<Vec<ChatViejo>> {
    for extra in ["", "-wal", "-shm"] {
        let de = PathBuf::from(format!("{}{extra}", original.display()));
        if extra.is_empty() || de.is_file() {
            let a = copia.join(format!("messages.db{extra}"));
            std::fs::copy(&de, &a).map_err(|fuente| Error::Archivo { ruta: a, fuente })?;
        }
    }
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(SqliteConnectOptions::new().filename(copia.join("messages.db")))
        .await
        .map_err(|e| mal(format!("no se pudo abrir su base: {e}")))?;
    let r = leer_base(&pool).await;
    pool.close().await;
    r
}

async fn leer_base(pool: &SqlitePool) -> Resultado<Vec<ChatViejo>> {
    let malo = |e: sqlx::Error| mal(format!("no se pudo leer su base: {e}"));
    let nombres: HashMap<String, Option<String>> = sqlx::query_as(
        "SELECT jid, name FROM chats WHERE jid NOT LIKE '%@broadcast' AND jid NOT LIKE '%@newsletter'",
    )
    .fetch_all(pool)
    .await
    .map_err(malo)?
    .into_iter()
    .collect();
    // Lo mismo que leía el conector: sin reacciones, estados ni canales.
    let filas = sqlx::query(
        "SELECT id, chat_jid, COALESCE(sender, '') AS sender, COALESCE(content, '') AS content,
                CAST(timestamp AS TEXT) AS fecha, COALESCE(is_from_me, 0) AS mio,
                COALESCE(media_type, '') AS media_type, filename
         FROM messages
         WHERE COALESCE(media_type, '') <> 'reaction'
           AND chat_jid NOT LIKE '%@broadcast' AND chat_jid NOT LIKE '%@newsletter'
         ORDER BY chat_jid, timestamp, id",
    )
    .fetch_all(pool)
    .await
    .map_err(malo)?;
    let mut chats: Vec<ChatViejo> = Vec::new();
    let mut sin_fecha = 0;
    for f in filas {
        let fecha: Option<String> = f.try_get("fecha").map_err(malo)?;
        let Some(fecha) = fecha.as_deref().and_then(fecha_conector) else {
            sin_fecha += 1;
            continue;
        };
        let chat: String = f.try_get("chat_jid").map_err(malo)?;
        let tipo: String = f.try_get("media_type").map_err(malo)?;
        let fila = Fila {
            id: f.try_get("id").map_err(malo)?,
            remitente: f.try_get("sender").map_err(malo)?,
            texto: f.try_get("content").map_err(malo)?,
            fecha,
            mio: f.try_get("mio").map_err(malo)?,
            tipo: if tipo.is_empty() {
                "texto".into()
            } else {
                tipo
            },
            archivo: f
                .try_get::<Option<String>, _>("filename")
                .map_err(malo)?
                .filter(|n| !n.trim().is_empty()),
            chat,
        };
        if chats.last().is_none_or(|c| c.jid != fila.chat) {
            chats.push(ChatViejo {
                jid: fila.chat.clone(),
                nombre: nombres
                    .get(&fila.chat)
                    .cloned()
                    .flatten()
                    .filter(|n| !n.trim().is_empty()),
                mensajes: Vec::new(),
            });
        }
        chats.last_mut().expect("recién puesto").mensajes.push(fila);
    }
    if sin_fecha > 0 {
        tracing::warn!("WhatsApp: {sin_fecha} mensajes del conector viejo sin fecha se saltan");
    }
    Ok(chats)
}

/// Número → nombre y LID → número, de los contactos del conector. Se abre «inmutable»: SQLite no escribe nada ni crea
/// archivos en su carpeta. Si no se puede, sin nombres (no es grave).
async fn contactos(ruta: &Path) -> (HashMap<String, String>, HashMap<String, String>) {
    if !ruta.is_file() {
        return Default::default();
    }
    let opciones = SqliteConnectOptions::new()
        .filename(ruta)
        .read_only(true)
        .immutable(true);
    let Ok(pool) = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opciones)
        .await
    else {
        tracing::warn!("WhatsApp: no se pudieron leer los contactos del conector viejo");
        return Default::default();
    };
    let filas: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT their_jid, COALESCE(NULLIF(full_name, ''), NULLIF(push_name, ''), NULLIF(business_name, ''),
                NULLIF(first_name, '')) FROM whatsmeow_contacts",
    )
    .fetch_all(&pool)
    .await
    .unwrap_or_default();
    let mut nombres: HashMap<String, String> = filas
        .into_iter()
        .filter_map(|(jid, n)| n.map(|n| (usuario(&jid).to_string(), n)))
        .collect();
    let pares: Vec<(String, String)> = sqlx::query_as("SELECT lid, pn FROM whatsmeow_lid_map")
        .fetch_all(&pool)
        .await
        .unwrap_or_default();
    pool.close().await;
    let lids: HashMap<String, String> = pares
        .into_iter()
        .map(|(l, n)| (usuario(&l).to_string(), usuario(&n).to_string()))
        .collect();
    for (lid, numero) in &lids {
        if let Some(n) = nombres.get(numero).cloned() {
            nombres.entry(lid.clone()).or_insert(n);
        }
    }
    (nombres, lids)
}

/// Lee el conector y guarda lo que falta. Devuelve cuánto se trajo (sin la carpeta; los mensajes y archivos los
/// cuenta [`al_arrancar`] con `intento`, que suma los intentos anteriores).
async fn traer(d: &Destino<'_>, store: &Path, intento: &mut Intento) -> Resultado<Hecho> {
    let leido = leer(d.datos, store).await?;
    // Todo leído: antes de escribir nada, el respaldo (si no se puede, no se trae nada). Uno solo: si un intento
    // anterior ya lo hizo, no se hace otro (cada uno borraría uno de los «antes de borrar» del usuario).
    if intento.respaldo.is_none() {
        intento.tope = sqlx::query_scalar("SELECT COALESCE(MAX(rowid), 0) FROM wa_mensajes")
            .fetch_one(d.pool)
            .await?;
        let r = nucleo::respaldo::antes_de_borrar(d.pool, d.datos, false).await?;
        intento.respaldo = Some(r.display().to_string());
        escribir_intento(d.datos.raiz(), intento)?;
    }

    let _turno = importar::IMPORTANDO.lock().await;
    let medios = d.datos.raiz().join("whatsapp").join("medios");
    importar::limpiar_cortadas(d, &medios).await;
    let paso = medios.join(format!(".importando-{}", uuid::Uuid::new_v4()));
    let mut puestos = Vec::new();
    let r = traer_chats(d, store, &leido, &paso, &mut puestos, intento).await;
    // Los archivos que no quedaron ligados (su mensaje ya tenía el suyo, o algo falló) se quitan.
    importar::quitar_sueltos(d, &puestos).await;
    let _ = std::fs::remove_dir_all(&paso);
    r
}

async fn traer_chats(
    d: &Destino<'_>,
    store: &Path,
    leido: &Leido,
    paso: &Path,
    puestos: &mut Vec<String>,
    intento: &mut Intento,
) -> Resultado<Hecho> {
    let mut hecho = Hecho {
        fecha: ahora(),
        ..Hecho::default()
    };
    // Mientras el Tablero leía el conector, todos sus chats quedaban en wa_chats: uno que falta es porque el usuario
    // lo borró (o el número entero). Si alguna vez borró algo, no se crean chats: se volvería a traer lo borrado. Y
    // un chat que el motor creó después del primer borrado puede ser uno borrado que volvió (la persona escribió
    // otra vez): tampoco se le trae nada (la auditoría no dice cuál chat se borró).
    let primer_borrado: Option<String> = sqlx::query_scalar(
        "SELECT MIN(fecha) FROM auditoria WHERE organizacion_id = ?
             AND accion IN ('chat_borrado', 'numero_whatsapp_borrado', 'whatsapp_borrado_todo')",
    )
    .bind(d.org)
    .fetch_one(d.pool)
    .await?;
    // Como la migración 0013: con un solo número vinculado, los chats son suyos; con varios, quedan sin número
    // hasta que uno reciba algo de ellos.
    let numeros: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT numero FROM wa_cuentas WHERE organizacion_id = ? AND numero IS NOT NULL",
    )
    .bind(d.org)
    .fetch_all(d.pool)
    .await?;
    let propio = (numeros.len() == 1).then(|| numeros[0].clone());
    for chat in &leido.chats {
        let Some((chat_id, canal_id)) =
            chat_del_tablero(d, chat, leido, propio.as_deref(), primer_borrado.as_deref()).await?
        else {
            hecho.chats_saltados += 1;
            continue;
        };
        let (mut entrantes, pedidos) = entrantes(d, store, chat, leido, &chat_id).await?;
        let r = importar::poner_de_carpeta(
            d,
            &store.join(&chat.jid),
            paso,
            &canal_id,
            &mut entrantes,
            &pedidos,
        )
        .await;
        let nuevos = match r {
            Ok(p) => p,
            Err((p, e)) => {
                puestos.extend(p);
                return Err(e);
            }
        };
        puestos.extend(nuevos);
        // El nombre del archivo, el que tenía en WhatsApp (en la carpeta del conector va con otro).
        for (e, f) in entrantes.iter_mut().zip(&chat.mensajes) {
            if let (Some(a), Some(n)) = (&mut e.archivo, &f.archivo) {
                a.nombre = nucleo::carpeta::nombre_seguro(n, &a.nombre);
            }
        }
        let r = juntar::juntar(d.pool, d.org, &chat_id, Origen::Conector, entrantes).await?;
        if r.archivos > 0 {
            // Se anota chat por chat: si después se corta o falla, el aviso igual los cuenta.
            intento.archivos += r.archivos;
            escribir_intento(d.datos.raiz(), intento)?;
        }
    }
    Ok(hecho)
}

/// El chat del Tablero donde van los mensajes de `chat`: el mismo identificador, o (de una persona) el que el motor
/// ya tiene con su otra forma (número o LID). Si no está: uno nuevo si el usuario nunca borró chats ni números
/// (`primer_borrado` vacío). Con borrados: `None` si no está o si se creó desde el primer borrado.
async fn chat_del_tablero(
    d: &Destino<'_>,
    chat: &ChatViejo,
    leido: &Leido,
    propio: Option<&str>,
    primer_borrado: Option<&str>,
) -> Resultado<Option<(String, String)>> {
    let es_grupo = chat.jid.ends_with("@g.us");
    let canal_id = if es_grupo || !chat.jid.contains('@') {
        chat.jid.clone()
    } else {
        // De una persona: «número@s.whatsapp.net» o «lid@lid»; la forma nueva, el número cuando se sabe.
        let u = usuario(&chat.jid);
        let (numero, lid) = if chat.jid.ends_with("@lid") {
            (leido.lids.get(u).cloned(), Some(u.to_string()))
        } else {
            let lid = leido
                .lids
                .iter()
                .find(|(_, n)| n.as_str() == u)
                .map(|(l, _)| l.clone());
            (Some(u.to_string()), lid)
        };
        let mut formas = vec![chat.jid.clone()];
        formas.extend(numero.as_ref().map(|n| format!("{n}@s.whatsapp.net")));
        formas.extend(lid.map(|l| format!("{l}@lid")));
        formas.dedup();
        let nueva = numero.map_or_else(|| chat.jid.clone(), |n| format!("{n}@s.whatsapp.net"));
        numeros::chat_de_persona(d.pool, d.org, propio, &formas, &nueva).await?
    };
    let ya: Option<(String, String)> = sqlx::query_as(
        "SELECT id, creado FROM wa_chats WHERE organizacion_id = ? AND canal_id = ?",
    )
    .bind(d.org)
    .bind(&canal_id)
    .fetch_optional(d.pool)
    .await?;
    if let Some((id, creado)) = ya {
        // Las dos fechas salen de `ahora()` (ISO 8601 en UTC): se comparan como texto.
        if primer_borrado.is_some_and(|b| creado.as_str() >= b) {
            return Ok(None);
        }
        return Ok(Some((id, canal_id)));
    }
    if primer_borrado.is_some() {
        return Ok(None);
    }
    let nombre = chat
        .nombre
        .clone()
        .or_else(|| leido.nombres.get(usuario(&chat.jid)).cloned());
    let id = uuid::Uuid::new_v4().to_string();
    let mut tx = d.pool.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query(
        "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(d.org)
    .bind(&canal_id)
    .bind(&nombre)
    .bind(es_grupo)
    .bind(ahora())
    .execute(&mut *tx)
    .await?;
    if let Some(p) = propio {
        numeros::anotar(&mut *tx, d.org, &canal_id, p).await?;
    }
    tx.commit().await?;
    Ok(Some((id, canal_id)))
}

/// Un nombre de carpeta o de archivo sin trucos (sin otras carpetas, «..» ni unidad).
fn simple(n: &str) -> bool {
    !n.is_empty() && n != "." && n != ".." && !n.contains(['/', '\\', ':', '\0'])
}

/// Los mensajes de `chat` como los recibe [`juntar`], y los archivos que hay que copiar: los que el conector bajó
/// (`store\<chat>\…`, con el nombre que guardó o uno que lleva el id del mensaje) y el Tablero no tiene ya.
async fn entrantes(
    d: &Destino<'_>,
    store: &Path,
    chat: &ChatViejo,
    leido: &Leido,
    chat_id: &str,
) -> Resultado<(Vec<Entrante>, Vec<(usize, String)>)> {
    let con_archivo: HashSet<String> = sqlx::query_scalar(
        "SELECT m.canal_id FROM wa_mensajes m WHERE m.chat_id = ?
             AND EXISTS (SELECT 1 FROM wa_adjuntos a WHERE a.mensaje_id = m.id AND a.huella IS NOT NULL)",
    )
    .bind(chat_id)
    .fetch_all(d.pool)
    .await?
    .into_iter()
    .collect();
    let en_disco: Vec<String> = if simple(&chat.jid) {
        std::fs::read_dir(store.join(&chat.jid))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter_map(|e| e.file_name().into_string().ok())
            .collect()
    } else {
        Vec::new()
    };
    // Un nombre que se repite en el chat («Acta.pdf» cada semana) no dice cuál de ellos es el del disco.
    let mut veces: HashMap<&str, usize> = HashMap::new();
    for f in &chat.mensajes {
        if let Some(n) = &f.archivo {
            *veces.entry(n.as_str()).or_default() += 1;
        }
    }
    let mut lista = Vec::with_capacity(chat.mensajes.len());
    let mut pedidos = Vec::new();
    for f in &chat.mensajes {
        // La clave es el id de WhatsApp (al menos 8 letras o cifras: con eso se nombra el archivo copiado).
        let clave = if f.id.is_ascii() && f.id.len() >= 8 {
            f.id.clone()
        } else {
            hex::encode(Sha256::digest(f.id.as_bytes()))
        };
        let u = usuario(&f.remitente);
        let remitente = leido.lids.get(u).cloned().unwrap_or_else(|| u.to_string());
        if CON_ARCHIVO.contains(&f.tipo.as_str()) && !con_archivo.contains(&f.id) {
            // Primero el que lleva el id del mensaje; por el nombre guardado, solo si ese nombre es único en el chat.
            let por_id = (f.id.len() >= 8)
                .then(|| en_disco.iter().find(|n| n.contains(f.id.as_str())))
                .flatten();
            let por_nombre = f
                .archivo
                .as_ref()
                .filter(|n| veces.get(n.as_str()) == Some(&1) && en_disco.contains(n));
            if let Some(n) = por_id.or(por_nombre).filter(|n| simple(n)) {
                pedidos.push((lista.len(), n.clone()));
            }
        }
        lista.push(Entrante {
            clave,
            id_whatsapp: Some(f.id.clone()),
            fecha: f.fecha,
            con_segundos: true,
            mio: f.mio,
            conocido: !remitente.is_empty() && remitente.chars().all(|c| c.is_ascii_digit()),
            remitente_nombre: (!f.mio)
                .then(|| {
                    leido
                        .nombres
                        .get(u)
                        .or_else(|| leido.nombres.get(&remitente))
                        .cloned()
                })
                .flatten(),
            remitente,
            texto: f.texto.clone(),
            tipo: f.tipo.clone(),
            editado: false,
            archivo: None,
        });
    }
    Ok((lista, pedidos))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_las_fechas_del_conector() {
        let f = fecha_conector("2026-12-14 09:30:00-05:00").unwrap();
        assert_eq!(f.to_rfc3339(), "2026-12-14T14:30:00+00:00");
        assert!(fecha_conector("2026-12-14 09:30:00.5-05:00").is_some());
        assert!(fecha_conector("ayer").is_none());
    }

    #[test]
    fn nombres_sin_trucos() {
        assert!(simple("573000000001@s.whatsapp.net"));
        assert!(simple("image_20261201_090000_3EB0AAAA.jpg"));
        for malo in ["", ".", "..", "a/b", r"a\b", "C:x"] {
            assert!(!simple(malo), "{malo}");
        }
    }
}
