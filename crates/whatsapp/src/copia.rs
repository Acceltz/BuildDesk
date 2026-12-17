//! Paso 4.6d: sacar el historial de la copia de seguridad del celular (Android).
//!
//! - [`abrir`] trae del celular (por cable o de una carpeta copiada a mano, ver [`crate::celular`]) la copia más
//!   nueva (`Databases/msgstore.db.crypt15`), la abre con la clave de 64 dígitos ([`crate::cifrado`]) en una
//!   carpeta temporal de este PC y la lee solo para mirar. La clave no se guarda en ningún lado.
//! - [`Copia::chats`] muestra sus chats: nombre, cuántos mensajes, desde y hasta cuándo, y si ya está en el Tablero.
//! - [`Copia::traer`] guarda los chats escogidos con [`crate::juntar`] (sin repetir lo que ya llegó por el motor o por
//!   «Exportar chat»), con autores, citas y fechas exactas, en el número del celular de donde vino, y trae solo los
//!   archivos de esos chats (sin repetir uno ya guardado). Va por tandas: se puede detener y seguir, y volver a
//!   importar no repite nada.
//! - [`Copia::cerrar`] borra la carpeta temporal (la base descifrada). Lo que quede de una vez que se cerró la app a
//!   mitad lo borra [`limpiar_restos`].
//!
//! La base del celular es la de WhatsApp para Android de 2022 en adelante (tablas `message`, `chat`, `jid`,
//! `message_media`, `message_quoted`, `message_edit_info`, `jid_map`). Solo se leen las columnas que se conocen;
//! si falta una tabla opcional se sigue sin ella, y lo que no es texto ni archivo (avisos del sistema, llamadas,
//! ubicaciones, encuestas…) se salta y se cuenta.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine;
use chrono::{DateTime, Utc};
use nucleo::base::{ahora, auditar};
use nucleo::carpeta::nombre_seguro;
use sha2::{Digest, Sha256};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

use crate::celular::Celular;
use crate::cifrado::{self, Clave, ErrorCopia};
use crate::importar::{self, PUESTOS};
use crate::juntar::{self, Entrante, Guardado, Origen};
use crate::numeros;
use crate::sincronizar::{Destino, iso, ya_guardado};
use crate::{Error, Resultado};

/// Mensajes que se guardan de una vez (cada tanda trae sus archivos y se junta; entre tandas se puede detener).
const TANDA: usize = 500;
/// Una tanda se corta donde hay un hueco de estos segundos (como en `juntar`), o a la fuerza en `4 × TANDA`.
const HUECO: i64 = 181;
/// Lo que debe quedar libre en el disco además de lo que se descifra o se trae (lo mismo que en las descargas).
const MARGEN: u64 = nucleo::disco::PARAR;

fn mal(t: impl Into<String>) -> Error {
    Error::Datos(t.into())
}

fn de_copia(e: ErrorCopia) -> Error {
    Error::Datos(e.to_string())
}

/// Lo que se sabe de la base del celular (qué tablas y columnas opcionales tiene).
#[derive(Debug, Default)]
struct Esquema {
    media: bool,
    media_tamano: bool,
    media_huella: bool,
    media_nombre: bool,
    media_descripcion: bool,
    citas: bool,
    ediciones: bool,
}

/// Un contacto o grupo de la base del celular.
#[derive(Debug, Clone)]
struct Jid {
    usuario: String,
    servidor: String,
}

/// La copia abierta. Mientras existe, la base descifrada está en una carpeta temporal de este PC.
pub struct Copia {
    carpeta: PathBuf,
    pool: SqlitePool,
    jids: HashMap<i64, Jid>,
    /// `jid_map`: el número de teléfono de un identificador interno («lid»).
    lid_a_telefono: HashMap<i64, i64>,
    /// Lo contrario: el «lid» de una fila de teléfono.
    telefono_a_lid: HashMap<i64, i64>,
    esquema: Esquema,
    /// El nombre del archivo que se abrió (p. ej. `msgstore.db.crypt15`).
    pub archivo: String,
}

impl Drop for Copia {
    fn drop(&mut self) {
        // Por si no se llamó `cerrar`: lo que se pueda (en Windows, con la base abierta, queda para `limpiar_restos`).
        let _ = std::fs::remove_dir_all(&self.carpeta);
    }
}

/// Borra lo que haya quedado en `temporal` de una copia anterior (la app se cerró con la copia abierta).
pub fn limpiar_restos(temporal: &Path) {
    for e in std::fs::read_dir(temporal).into_iter().flatten().flatten() {
        let _ = std::fs::remove_dir_all(e.path());
    }
}

/// La copia más nueva de las que hay en `Databases`: `msgstore.db.crypt15` (la de siempre) o, si no está, la de
/// fecha más reciente (`msgstore-AAAA-MM-DD.1.db.crypt15`).
fn la_mas_nueva(lista: &[(String, u64)]) -> Resultado<(String, u64)> {
    let crypt15: Vec<&(String, u64)> = lista
        .iter()
        .filter(|(n, _)| n.starts_with("msgstore") && n.ends_with(".crypt15"))
        .collect();
    if let Some(x) = crypt15.iter().find(|(n, _)| n == "msgstore.db.crypt15") {
        return Ok((*x).clone());
    }
    if let Some(x) = crypt15.iter().max_by(|a, b| a.0.cmp(&b.0)) {
        return Ok((*x).clone());
    }
    if lista
        .iter()
        .any(|(n, _)| n.starts_with("msgstore") && n.contains(".crypt"))
    {
        return Err(de_copia(ErrorCopia::OtroTipo));
    }
    Err(mal(
        "En esa carpeta no está la copia de WhatsApp (Databases\\msgstore.db.crypt15): escoja la carpeta WhatsApp que copió del celular",
    ))
}

/// Trae la copia más nueva del celular, la abre con la clave en una carpeta nueva dentro de `temporal` y la deja
/// lista para mirar. La clave se borra de la memoria al terminar.
pub async fn abrir(celular: Arc<dyn Celular>, clave: Clave, temporal: &Path) -> Resultado<Copia> {
    let c = celular.clone();
    let lista = tokio::task::spawn_blocking(move || c.listar("Databases"))
        .await
        .map_err(|e| mal(e.to_string()))?
        .map_err(|_| {
            mal("En esa carpeta no está la copia de WhatsApp (falta la carpeta Databases): escoja la carpeta WhatsApp que copió del celular")
        })?;
    let (archivo, tamano) = la_mas_nueva(&lista)?;
    // Lo descifrado ocupa más que la copia (va comprimida): se pide el triple, y el margen de siempre.
    if let Some((libre, _)) = nucleo::disco::espacio(temporal)
        && libre < tamano.saturating_mul(4).saturating_add(MARGEN)
    {
        return Err(mal(format!(
            "No hay espacio en el disco para abrir la copia: se necesitan unos {} MB libres",
            (tamano.saturating_mul(4).saturating_add(MARGEN)) / (1024 * 1024)
        )));
    }
    let carpeta = temporal.join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&carpeta).map_err(|fuente| Error::Archivo {
        ruta: carpeta.clone(),
        fuente,
    })?;
    match abrir_en(celular, clave, &carpeta, &archivo).await {
        Ok((pool, jids, lid_a_telefono, esquema)) => Ok(Copia {
            carpeta,
            pool,
            jids,
            telefono_a_lid: lid_a_telefono.iter().map(|(l, t)| (*t, *l)).collect(),
            lid_a_telefono,
            esquema,
            archivo,
        }),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&carpeta);
            Err(e)
        }
    }
}

type Abierta = (SqlitePool, HashMap<i64, Jid>, HashMap<i64, i64>, Esquema);

async fn abrir_en(
    celular: Arc<dyn Celular>,
    clave: Clave,
    carpeta: &Path,
    archivo: &str,
) -> Resultado<Abierta> {
    let cifrada = carpeta.join("copia.crypt15");
    let base = carpeta.join("msgstore.db");
    let (c, r, b) = (
        cifrada.clone(),
        format!("Databases/{archivo}"),
        base.clone(),
    );
    tokio::task::spawn_blocking(move || {
        celular
            .traer(&r, &c)
            .map_err(|e| mal(format!("No se pudo traer la copia del celular: {e}")))?;
        let hecho = cifrado::descifrar(&c, &b, &clave).map_err(de_copia);
        drop(clave);
        let _ = std::fs::remove_file(&c);
        hecho
    })
    .await
    .map_err(|e| mal(e.to_string()))??;

    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(&base)
                .read_only(true)
                .immutable(true),
        )
        .await?;
    match leer_esquema(&pool).await {
        Ok((jids, lids, esquema)) => Ok((pool, jids, lids, esquema)),
        Err(e) => {
            pool.close().await;
            Err(e)
        }
    }
}

async fn columnas(pool: &SqlitePool, tabla: &str) -> Resultado<HashSet<String>> {
    Ok(
        sqlx::query_scalar::<_, String>("SELECT name FROM pragma_table_info(?)")
            .bind(tabla)
            .fetch_all(pool)
            .await?
            .into_iter()
            .collect(),
    )
}

fn tiene(c: &HashSet<String>, nombres: &[&str]) -> bool {
    nombres.iter().all(|n| c.contains(*n))
}

async fn leer_esquema(
    pool: &SqlitePool,
) -> Resultado<(HashMap<i64, Jid>, HashMap<i64, i64>, Esquema)> {
    let message = columnas(pool, "message").await?;
    let chat = columnas(pool, "chat").await?;
    let jid = columnas(pool, "jid").await?;
    if !tiene(
        &message,
        &[
            "_id",
            "chat_row_id",
            "from_me",
            "key_id",
            "sender_jid_row_id",
            "timestamp",
            "message_type",
            "text_data",
        ],
    ) || !tiene(&chat, &["_id", "jid_row_id", "subject"])
        || !tiene(&jid, &["_id", "user", "server"])
    {
        return Err(mal(
            "Esta copia es de una versión de WhatsApp que BuildDesk todavía no sabe leer",
        ));
    }
    let media = columnas(pool, "message_media").await?;
    let citas = columnas(pool, "message_quoted").await?;
    let ediciones = columnas(pool, "message_edit_info").await?;
    let mapa = columnas(pool, "jid_map").await?;
    let esquema = Esquema {
        media: tiene(&media, &["message_row_id", "file_path"]),
        media_tamano: media.contains("file_size"),
        media_huella: media.contains("file_hash"),
        media_nombre: media.contains("media_name"),
        media_descripcion: media.contains("media_caption"),
        citas: tiene(&citas, &["message_row_id", "key_id"]),
        ediciones: ediciones.contains("message_row_id"),
    };
    let jids = sqlx::query_as::<_, (i64, Option<String>, Option<String>)>(
        "SELECT _id, user, server FROM jid",
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|(id, u, s)| {
        (
            id,
            Jid {
                usuario: u.unwrap_or_default(),
                servidor: s.unwrap_or_default(),
            },
        )
    })
    .collect();
    let lids = if tiene(&mapa, &["lid_row_id", "jid_row_id"]) {
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT lid_row_id, jid_row_id FROM jid_map WHERE jid_row_id IS NOT NULL",
        )
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect()
    } else {
        HashMap::new()
    };
    Ok((jids, lids, esquema))
}

/// Un chat de la copia, para que el usuario escoja.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ChatCopia {
    /// El número del chat en la copia (para pedir que se traiga).
    pub id: i64,
    pub nombre: String,
    pub es_grupo: bool,
    /// El número de la persona (en un chat de una persona, si se sabe).
    pub numero: Option<String>,
    /// Mensajes que se pueden guardar (texto y archivos).
    pub mensajes: i64,
    /// Primer y último mensaje (ISO 8601, UTC).
    pub desde: Option<String>,
    pub hasta: Option<String>,
    /// El chat del Tablero donde iría, si ya existe, y cuántos mensajes tiene.
    pub en_tablero: Option<String>,
    pub en_tablero_mensajes: i64,
}

/// Tipos de mensaje de la base de WhatsApp Android que se guardan (los mismos que cuenta [`Copia::chats`]).
fn tipo_de(t: i64) -> Option<&'static str> {
    Some(match t {
        0 => "texto",
        1 => "image",
        2 => "audio",
        3 | 13 => "video",
        9 => "document",
        20 => "sticker",
        _ => return None,
    })
}
/// Aviso del sistema (entró, salió, cambió el nombre…) y mensaje eliminado.
const SISTEMA: i64 = 7;
const ELIMINADO: i64 = 15;

fn fecha_ms(ms: i64) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(ms).unwrap_or(DateTime::UNIX_EPOCH)
}

/// Cómo se llama un chat de la copia en WhatsApp y en el Tablero.
struct Destinado {
    /// El chat como lo conoce WhatsApp (`…@s.whatsapp.net`, `…@g.us`, `…@lid`).
    jid: String,
    es_grupo: bool,
    /// El teléfono de la persona (chat de una persona).
    numero: Option<String>,
    /// La otra forma del mismo chat (`<lid>@lid`, si se conoce): el Tablero puede tenerlo guardado así.
    otra: Option<String>,
}

impl Copia {
    /// El teléfono (o identificador interno) de una fila de `jid`: (usuario, es teléfono).
    fn persona(&self, fila: i64) -> Option<(String, bool)> {
        let j = self.jids.get(&fila)?;
        if j.servidor == "lid"
            && let Some(t) = self
                .lid_a_telefono
                .get(&fila)
                .and_then(|t| self.jids.get(t))
            && t.servidor == "s.whatsapp.net"
        {
            return Some((t.usuario.clone(), true));
        }
        (!j.usuario.is_empty()).then(|| (j.usuario.clone(), j.servidor == "s.whatsapp.net"))
    }

    /// El chat de WhatsApp de una fila de `jid` (sin difusiones, estados ni canales).
    fn destinado(&self, fila: i64) -> Option<Destinado> {
        let j = self.jids.get(&fila)?;
        if j.usuario.is_empty() {
            return None;
        }
        match j.servidor.as_str() {
            "g.us" => Some(Destinado {
                jid: format!("{}@g.us", j.usuario),
                es_grupo: true,
                numero: None,
                otra: None,
            }),
            "s.whatsapp.net" | "lid" => {
                let (usuario, telefono) = self.persona(fila)?;
                Some(if telefono {
                    let lid = if j.servidor == "lid" {
                        Some(fila)
                    } else {
                        self.telefono_a_lid.get(&fila).copied()
                    };
                    Destinado {
                        jid: format!("{usuario}@s.whatsapp.net"),
                        es_grupo: false,
                        numero: Some(usuario),
                        otra: lid
                            .and_then(|l| self.jids.get(&l))
                            .filter(|l| l.servidor == "lid" && !l.usuario.is_empty())
                            .map(|l| format!("{}@lid", l.usuario)),
                    }
                } else {
                    Destinado {
                        jid: format!("{usuario}@lid"),
                        es_grupo: false,
                        numero: None,
                        otra: None,
                    }
                })
            }
            _ => None,
        }
    }

    /// El identificador del chat en el Tablero (`wa_chats.canal_id`) para el número propio `propio`.
    async fn canal_en_tablero(
        &self,
        d: &Destino<'_>,
        x: &Destinado,
        propio: Option<&str>,
    ) -> Resultado<String> {
        if x.es_grupo {
            return Ok(x.jid.clone());
        }
        // Las dos formas (número y «lid»): un chat guardado de cualquiera de las dos no se repite. Uno nuevo queda
        // con el número.
        let formas: Vec<String> = std::iter::once(x.jid.clone())
            .chain(x.otra.clone())
            .collect();
        numeros::chat_de_persona(d.pool, d.org, propio, &formas, &x.jid).await
    }

    /// Los chats de la copia (los que tienen algo que guardar), del más reciente al más viejo.
    pub async fn chats(&self, d: &Destino<'_>, propio: Option<&str>) -> Resultado<Vec<ChatCopia>> {
        let filas: Vec<(i64, i64, Option<String>, i64, i64, i64)> = sqlx::query_as(
            "SELECT c._id, c.jid_row_id, c.subject, COUNT(*), MIN(m.timestamp), MAX(m.timestamp)
             FROM chat c JOIN message m ON m.chat_row_id = c._id
             WHERE m.message_type IN (0, 1, 2, 3, 9, 13, 20) AND m.timestamp > 0 AND m.key_id IS NOT NULL
               AND m.key_id <> '-1'
             GROUP BY c._id ORDER BY MAX(m.timestamp) DESC",
        )
        .fetch_all(&self.pool)
        .await?;
        let nombres = nombres_conocidos(d).await?;
        let mut lista = Vec::with_capacity(filas.len());
        for (id, jid_fila, asunto, mensajes, desde, hasta) in filas {
            let Some(x) = self.destinado(jid_fila) else {
                continue;
            };
            let canal = self.canal_en_tablero(d, &x, propio).await?;
            let ya: Option<(String, Option<String>, i64)> = sqlx::query_as(
                "SELECT w.id, w.nombre, (SELECT COUNT(*) FROM wa_mensajes m WHERE m.chat_id = w.id)
                 FROM wa_chats w WHERE w.organizacion_id = ? AND w.canal_id = ?",
            )
            .bind(d.org)
            .bind(&canal)
            .fetch_optional(d.pool)
            .await?;
            let nombre =
                nombre_del_chat(&x, asunto, ya.as_ref().and_then(|y| y.1.clone()), &nombres);
            lista.push(ChatCopia {
                id,
                nombre,
                es_grupo: x.es_grupo,
                numero: x.numero.clone(),
                mensajes,
                desde: Some(iso(fecha_ms(desde))),
                hasta: Some(iso(fecha_ms(hasta))),
                en_tablero_mensajes: ya.as_ref().map_or(0, |y| y.2),
                en_tablero: ya.map(|y| y.0),
            });
        }
        Ok(lista)
    }

    /// Cierra la base de la copia y borra la carpeta temporal.
    pub async fn cerrar(self) {
        self.pool.close().await;
        let _ = std::fs::remove_dir_all(&self.carpeta);
    }

    /// Lo mismo, aunque otro todavía la tenga (al cerrar la app, con chats guardándose): lo que siga usándola
    /// falla y para.
    pub async fn soltar(&self) {
        self.pool.close().await;
        let _ = std::fs::remove_dir_all(&self.carpeta);
    }
}

fn nombre_del_chat(
    x: &Destinado,
    asunto: Option<String>,
    en_tablero: Option<String>,
    nombres: &HashMap<String, String>,
) -> String {
    let limpio = |t: Option<String>| t.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    limpio(en_tablero)
        .or_else(|| limpio(asunto).filter(|_| x.es_grupo))
        .or_else(|| x.numero.as_ref().and_then(|n| nombres.get(n).cloned()))
        .unwrap_or_else(|| match &x.numero {
            Some(n) => format!("+{n}"),
            None if x.es_grupo => "Grupo sin nombre".into(),
            None => x.jid.split('@').next().unwrap_or_default().to_string(),
        })
}

/// Número → nombre, de Personas y de lo que ya escribió cada uno en WhatsApp (el nombre más reciente).
async fn nombres_conocidos(d: &Destino<'_>) -> Resultado<HashMap<String, String>> {
    let mut mapa: HashMap<String, String> = sqlx::query_as::<_, (String, String)>(
        "SELECT remitente, remitente_nombre FROM wa_mensajes
         WHERE organizacion_id = ? AND mio = 0 AND remitente_nombre IS NOT NULL AND TRIM(remitente_nombre) <> ''
           AND remitente GLOB '[0-9]*'
         GROUP BY remitente HAVING fecha = MAX(fecha)",
    )
    .bind(d.org)
    .fetch_all(d.pool)
    .await?
    .into_iter()
    .collect();
    for (numero, nombre) in sqlx::query_as::<_, (String, String)>(
        "SELECT c.valor, p.nombre FROM personas p JOIN persona_contactos c ON c.persona_id = p.id
         WHERE p.organizacion_id = ? AND c.tipo = 'wa'",
    )
    .bind(d.org)
    .fetch_all(d.pool)
    .await?
    {
        mapa.insert(numero, nombre);
    }
    Ok(mapa)
}

/// Lo que escogió el usuario.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct Pedido {
    /// Los chats de la copia (`ChatCopia::id`).
    pub chats: Vec<i64>,
    /// El número propio del celular de donde vino la copia (solo cifras).
    pub numero: Option<String>,
}

/// Lo que va quedando (se suma de todos los chats).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct Totales {
    pub chats_nuevos: usize,
    pub nuevos: usize,
    pub ya_estaban: usize,
    pub juntados: usize,
    /// Fotos y archivos ligados a su mensaje.
    pub archivos: usize,
    /// De esos, los que se trajeron del celular (los demás ya estaban guardados).
    pub traidos: usize,
    /// Archivos que el mensaje nombra pero no están en el celular (o en la carpeta).
    pub archivos_faltan: usize,
    /// Avisos del sistema y mensajes eliminados: no se guardan.
    pub sistema: usize,
    pub eliminados: usize,
    /// Lo que no es texto ni archivo (llamadas, ubicaciones, contactos, encuestas…): se salta.
    pub otros: usize,
}

/// Cómo va (lo mira la pantalla).
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Avance {
    /// «trabajando», «detenido», «listo» o «error» (vacío: no ha empezado).
    pub estado: String,
    /// El chat en que va (desde 1) y cuántos son.
    pub chat: usize,
    pub chats: usize,
    pub nombre: String,
    /// Mensajes del chat en que va: cuántos ya y cuántos son.
    pub mensajes: usize,
    pub mensajes_chat: usize,
    pub totales: Totales,
    pub error: Option<String>,
}

fn poner(avance: &Mutex<Avance>, f: impl FnOnce(&mut Avance)) {
    f(&mut avance.lock().unwrap_or_else(|e| e.into_inner()));
}

/// Un mensaje de la copia, ya leído.
struct Leido {
    entrante: Entrante,
    /// La ruta del archivo en el celular (relativa a la carpeta de WhatsApp) y su tamaño y huella, si los dice.
    archivo: Option<(String, Option<u64>, Option<String>)>,
    /// El id de WhatsApp del mensaje al que responde.
    citado: Option<String>,
}

/// La ruta del archivo dentro de la carpeta de WhatsApp: las copias viejas guardan la ruta entera
/// (`/storage/emulated/0/WhatsApp/Media/…`), las nuevas desde `Media/`.
fn ruta_en_celular(p: &str) -> Option<String> {
    let p = p.replace('\\', "/");
    let desde = if p.starts_with("Media/") {
        0
    } else {
        p.find("/Media/")? + 1
    };
    let r = &p[desde..];
    (!r.split('/').any(|x| x == ".." || x.is_empty())).then(|| r.to_string())
}

/// La huella que guarda WhatsApp (SHA-256 en base64) como la del Tablero (hexadecimal).
fn huella_de_whatsapp(b64: &str) -> Option<String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .ok()?;
    (bytes.len() == 32).then(|| hex::encode(bytes))
}

/// Las tandas: de al menos `TANDA` mensajes, cortadas donde hay un hueco (o a la fuerza en `4 × TANDA`).
fn tandas(l: &[Leido]) -> Vec<std::ops::Range<usize>> {
    let mut v = Vec::new();
    let mut inicio = 0;
    for i in 1..l.len() {
        let n = i - inicio;
        let hueco = (l[i].entrante.fecha - l[i - 1].entrante.fecha).num_seconds() >= HUECO;
        if (n >= TANDA && hueco) || n >= 4 * TANDA {
            v.push(inicio..i);
            inicio = i;
        }
    }
    if inicio < l.len() {
        v.push(inicio..l.len());
    }
    v
}

/// El chat del Tablero donde va (lo crea si no está) y lo deja anotado en el número propio. Devuelve id, canal_id y
/// si se creó.
async fn chat_destino(
    d: &Destino<'_>,
    canal_id: &str,
    nombre: &str,
    es_grupo: bool,
    propio: Option<&str>,
) -> Resultado<(String, bool)> {
    let mut tx = d.pool.begin_with("BEGIN IMMEDIATE").await?;
    let ya: Option<String> =
        sqlx::query_scalar("SELECT id FROM wa_chats WHERE organizacion_id = ? AND canal_id = ?")
            .bind(d.org)
            .bind(canal_id)
            .fetch_optional(&mut *tx)
            .await?;
    let creado = ya.is_none();
    let id = match ya {
        Some(id) => id,
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            sqlx::query(
                "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado) VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(&id)
            .bind(d.org)
            .bind(canal_id)
            .bind(nombre)
            .bind(es_grupo)
            .bind(ahora())
            .execute(&mut *tx)
            .await?;
            id
        }
    };
    if let Some(n) = propio {
        numeros::anotar(&mut *tx, d.org, canal_id, n).await?;
    }
    tx.commit().await?;
    Ok((id, creado))
}

impl Copia {
    /// Los mensajes de un chat de la copia, del más viejo al más nuevo, ya como los guarda el Tablero.
    async fn leer(
        &self,
        chat: i64,
        x: &Destinado,
        propio: Option<&str>,
        nombres: &HashMap<String, String>,
        totales: &mut Totales,
    ) -> Resultado<Vec<Leido>> {
        let e = &self.esquema;
        let si = |b: bool, t: &str| if b { t.to_string() } else { "NULL".to_string() };
        let sql = format!(
            "SELECT m._id, m.key_id, m.from_me, m.timestamp, {}, m.message_type, m.sender_jid_row_id,
                    {}, {}, {}, {}, {}, {}
             FROM message m {} {}
             WHERE m.chat_row_id = ? ORDER BY m.timestamp, m._id",
            // La descripción de una foto va en `text_data`; algunas versiones la dejan en `message_media`.
            if e.media && e.media_descripcion {
                "COALESCE(m.text_data, mm.media_caption)"
            } else {
                "m.text_data"
            },
            si(e.media, "mm.file_path"),
            si(e.media && e.media_tamano, "mm.file_size"),
            si(e.media && e.media_huella, "mm.file_hash"),
            si(e.media && e.media_nombre, "mm.media_name"),
            si(e.citas, "q.key_id"),
            if e.ediciones {
                "EXISTS (SELECT 1 FROM message_edit_info x WHERE x.message_row_id = m._id)"
            } else {
                "0"
            },
            if e.media {
                "LEFT JOIN message_media mm ON mm.message_row_id = m._id"
            } else {
                ""
            },
            if e.citas {
                "LEFT JOIN message_quoted q ON q.message_row_id = m._id"
            } else {
                ""
            },
        );
        // Solo se arma con nombres de columnas fijos de aquí (nada que venga de afuera).
        let filas = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(chat)
            .fetch_all(&self.pool)
            .await?;
        let mut lista = Vec::with_capacity(filas.len());
        for f in filas {
            let key_id: Option<String> = f.try_get(1)?;
            let mio: i64 = f.try_get::<Option<i64>, _>(2)?.unwrap_or(0);
            let ms: i64 = f.try_get::<Option<i64>, _>(3)?.unwrap_or(0);
            let texto: Option<String> = f.try_get(4)?;
            let tipo_wa: i64 = f.try_get::<Option<i64>, _>(5)?.unwrap_or(-1);
            let remitente_fila: Option<i64> = f.try_get(6)?;
            let Some(key_id) = key_id.filter(|k| !k.is_empty() && k != "-1") else {
                continue;
            };
            if ms <= 0 {
                continue;
            }
            let Some(tipo) = tipo_de(tipo_wa) else {
                match tipo_wa {
                    SISTEMA => totales.sistema += 1,
                    ELIMINADO => totales.eliminados += 1,
                    _ => totales.otros += 1,
                }
                continue;
            };
            let texto = texto.unwrap_or_default();
            if tipo == "texto" && texto.trim().is_empty() {
                totales.otros += 1;
                continue;
            }
            let mio = mio != 0;
            let (remitente, conocido) = if mio {
                (propio.unwrap_or_default().to_string(), propio.is_some())
            } else if !x.es_grupo {
                match &x.numero {
                    Some(n) => (n.clone(), true),
                    None => (
                        x.jid.split('@').next().unwrap_or_default().to_string(),
                        false,
                    ),
                }
            } else {
                remitente_fila
                    .filter(|r| *r > 0)
                    .and_then(|r| self.persona(r))
                    .unwrap_or_default()
            };
            let remitente_nombre = (!mio).then(|| nombres.get(&remitente).cloned()).flatten();
            let ruta: Option<String> = f.try_get(7)?;
            let tamano: Option<i64> = f.try_get(8)?;
            let huella: Option<String> = f.try_get(9)?;
            let citado: Option<String> = f.try_get(11)?;
            let editado: i64 = f.try_get::<Option<i64>, _>(12)?.unwrap_or(0);
            let archivo = if tipo == "texto" {
                None
            } else {
                Some((
                    ruta.as_deref()
                        .and_then(ruta_en_celular)
                        .unwrap_or_default(),
                    tamano.and_then(|t| u64::try_from(t).ok()),
                    huella.as_deref().and_then(huella_de_whatsapp),
                ))
            };
            lista.push(Leido {
                entrante: Entrante {
                    clave: format!("{}:{key_id}", u8::from(mio)),
                    id_whatsapp: Some(key_id),
                    fecha: fecha_ms(ms),
                    con_segundos: true,
                    mio,
                    remitente,
                    remitente_nombre,
                    conocido,
                    texto,
                    tipo: tipo.to_string(),
                    editado: editado != 0,
                    archivo: None,
                },
                archivo,
                citado: citado.filter(|c| !c.is_empty() && c != "-1"),
            });
        }
        Ok(lista)
    }

    /// Guarda los chats escogidos y trae sus archivos. Se detiene entre tandas si `parar` se prende (lo que ya se
    /// guardó queda; al volver a llamar sigue sin repetir). `avance` dice cómo va. Devuelve lo hecho y si terminó
    /// (`false`: se detuvo).
    pub async fn traer(
        &self,
        d: &Destino<'_>,
        celular: Arc<dyn Celular>,
        pedido: &Pedido,
        avance: &Mutex<Avance>,
        parar: &AtomicBool,
    ) -> Resultado<(Totales, bool)> {
        let _turno = importar::IMPORTANDO.lock().await;
        let medios = d.datos.raiz().join("whatsapp").join("medios");
        importar::limpiar_cortadas(d, &medios).await;
        let paso = medios.join(format!(".importando-{}", uuid::Uuid::new_v4()));
        let r = self
            .traer_en(d, celular, pedido, avance, parar, &paso)
            .await;
        let _ = std::fs::remove_dir_all(&paso);
        r
    }

    async fn traer_en(
        &self,
        d: &Destino<'_>,
        celular: Arc<dyn Celular>,
        pedido: &Pedido,
        avance: &Mutex<Avance>,
        parar: &AtomicBool,
        paso: &Path,
    ) -> Resultado<(Totales, bool)> {
        let propio = pedido
            .numero
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty());
        if let Some(n) = propio {
            let vinculado: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM wa_cuentas WHERE organizacion_id = ? AND numero = ?",
            )
            .bind(d.org)
            .bind(n)
            .fetch_one(d.pool)
            .await?;
            if vinculado == 0 {
                return Err(mal("ese número no es uno de sus números de WhatsApp"));
            }
        }
        let todos = self.chats(d, propio).await?;
        let escogidos: Vec<&ChatCopia> = pedido
            .chats
            .iter()
            .filter_map(|id| todos.iter().find(|c| c.id == *id))
            .collect();
        if escogidos.is_empty() {
            return Err(mal("Escoja al menos un chat"));
        }
        let nombres = nombres_conocidos(d).await?;
        let mut totales = Totales::default();
        poner(avance, |a| {
            a.chats = escogidos.len();
            a.totales = totales;
        });
        for (n, c) in escogidos.iter().enumerate() {
            let jid_fila: i64 = sqlx::query_scalar("SELECT jid_row_id FROM chat WHERE _id = ?")
                .bind(c.id)
                .fetch_one(&self.pool)
                .await?;
            let Some(x) = self.destinado(jid_fila) else {
                continue;
            };
            let canal_id = self.canal_en_tablero(d, &x, propio).await?;
            let mut leidos = self.leer(c.id, &x, propio, &nombres, &mut totales).await?;
            poner(avance, |a| {
                a.chat = n + 1;
                a.nombre = c.nombre.clone();
                a.mensajes = 0;
                a.mensajes_chat = leidos.len();
                a.totales = totales;
            });
            if leidos.is_empty() {
                continue;
            }
            let (chat_id, creado) =
                chat_destino(d, &canal_id, &c.nombre, x.es_grupo, propio).await?;
            totales.chats_nuevos += usize::from(creado);
            let mut hechos = 0;
            for rango in tandas(&leidos) {
                if parar.load(Ordering::SeqCst) {
                    poner(avance, |a| a.totales = totales);
                    return Ok((totales, false));
                }
                let tanda = &mut leidos[rango];
                let puestos =
                    poner_archivos(d, &celular, paso, &chat_id, &canal_id, tanda, &mut totales)
                        .await;
                let (puestos, r) = match puestos {
                    Ok(p) => {
                        let entrantes = tanda.iter().map(|l| l.entrante.clone()).collect();
                        (
                            p,
                            juntar::juntar(d.pool, d.org, &chat_id, Origen::Cable, entrantes).await,
                        )
                    }
                    Err((p, e)) => (p, Err(e)),
                };
                importar::quitar_sueltos(d, &puestos).await;
                let r = r?;
                totales.nuevos += r.nuevos;
                totales.ya_estaban += r.ya_estaban;
                totales.juntados += r.juntados;
                totales.archivos += r.archivos;
                poner_citas(d, &chat_id, tanda).await?;
                hechos += tanda.len();
                poner(avance, |a| {
                    a.mensajes = hechos;
                    a.totales = totales;
                });
            }
            auditar(
                d.pool,
                d.org,
                "usuario",
                "whatsapp_celular_importado",
                Some(&chat_id),
            )
            .await?;
        }
        tracing::info!(
            "WhatsApp: copia del celular importada ({} chats, {} nuevos, {} ya estaban, {} juntados, {} archivos)",
            escogidos.len(),
            totales.nuevos,
            totales.ya_estaban,
            totales.juntados,
            totales.archivos
        );
        Ok((totales, true))
    }
}

/// Después de juntar: a cada mensaje (nuevo o que ya estaba sin cita) se le pone el mensaje al que responde.
async fn poner_citas(d: &Destino<'_>, chat_id: &str, tanda: &[Leido]) -> Resultado<()> {
    if tanda.iter().all(|l| l.citado.is_none()) {
        return Ok(());
    }
    let mut tx = d.pool.begin_with("BEGIN IMMEDIATE").await?;
    for l in tanda {
        let Some(citado) = &l.citado else { continue };
        sqlx::query(
            "UPDATE wa_mensajes SET citado = ?1 WHERE citado IS NULL AND id =
                 (SELECT mensaje_id FROM wa_juntados WHERE chat_id = ?2 AND origen = ?3 AND clave = ?4)",
        )
        .bind(citado)
        .bind(chat_id)
        .bind(Origen::Cable.como_texto())
        .bind(&l.entrante.clave)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// ¿El mensaje ya tiene su archivo en el Tablero? (lo trajo el motor, o una vez anterior de esta misma copia)
async fn ya_tiene_archivo(d: &Destino<'_>, chat_id: &str, e: &Entrante) -> Resultado<bool> {
    Ok(sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM wa_mensajes m JOIN wa_adjuntos a ON a.mensaje_id = m.id
         WHERE m.chat_id = ?1 AND a.huella IS NOT NULL
           AND (m.canal_id = ?2 OR m.id IN (SELECT mensaje_id FROM wa_juntados
                                            WHERE chat_id = ?1 AND origen = ?3 AND clave = ?4))",
    )
    .bind(chat_id)
    .bind(e.id_whatsapp.as_deref().unwrap_or_default())
    .bind(Origen::Cable.como_texto())
    .bind(&e.clave)
    .fetch_one(d.pool)
    .await?
        > 0)
}

fn huella_de(ruta: &Path) -> std::io::Result<(String, u64)> {
    let mut f = std::fs::File::open(ruta)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut total = 0u64;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        total += n as u64;
    }
    Ok((hex::encode(h.finalize()), total))
}

/// Los archivos de una tanda: los que ya están guardados (misma huella) no se traen; los demás se traen del celular
/// a la carpeta de paso y de ahí a `whatsapp\medios\<chat>\<AAAA-MM>\`. Devuelve las rutas que puso (para quitar
/// las que no queden ligadas); con error, también las que alcanzó a poner.
async fn poner_archivos(
    d: &Destino<'_>,
    celular: &Arc<dyn Celular>,
    paso: &Path,
    chat_id: &str,
    canal_id: &str,
    tanda: &mut [Leido],
    totales: &mut Totales,
) -> Result<Vec<String>, (Vec<String>, Error)> {
    let mut puestos: Vec<String> = Vec::new();
    for (i, l) in tanda.iter_mut().enumerate() {
        let Some((ruta_celular, tamano, huella_wa)) = l.archivo.clone() else {
            continue;
        };
        let e = &mut l.entrante;
        let r: Resultado<()> = async {
            if ya_tiene_archivo(d, chat_id, e).await? {
                return Ok(());
            }
            if ruta_celular.is_empty() {
                totales.archivos_faltan += 1;
                return Ok(());
            }
            let original = ruta_celular.rsplit('/').next().unwrap_or_default();
            let nombre = nombre_seguro(original, &format!("{}-{}", e.tipo, i));
            // Ya guardado (el mismo archivo reenviado a otro chat, o bajado por el motor): no se trae.
            if let Some(h) = &huella_wa
                && let Some(r) = ya_guardado(d, h).await?
            {
                let tamano = std::fs::metadata(d.datos.raiz().join(&r)).map_or(0, |m| m.len());
                e.archivo = Some(Guardado {
                    nombre,
                    ruta: r,
                    huella: h.clone(),
                    tamano: tamano as i64,
                });
                return Ok(());
            }
            if let Some((libre, _)) = nucleo::disco::espacio(d.datos.raiz())
                && libre < tamano.unwrap_or(0).saturating_add(MARGEN)
            {
                return Err(mal(
                    "Se detuvo porque queda poco espacio en el disco: libere espacio y toque «Seguir» (lo que ya entró no se repite)",
                ));
            }
            std::fs::create_dir_all(paso).map_err(|fuente| Error::Archivo {
                ruta: paso.to_path_buf(),
                fuente,
            })?;
            let temporal = paso.join(format!("{}.parte", uuid::Uuid::new_v4()));
            let (c, rc, t) = (celular.clone(), ruta_celular.clone(), temporal.clone());
            let traido = tokio::task::spawn_blocking(move || {
                c.traer(&rc, &t)?;
                huella_de(&t)
            })
            .await
            .map_err(|x| mal(x.to_string()))?;
            let (huella, tamano) = match traido {
                Ok(x) => x,
                // No está, o la base del celular trae una ruta que no puede ser («:», «\\», un nulo, «*»…): se cuenta
                // como que falta y se sigue (si no, la importación se detendría ahí cada vez).
                Err(x)
                    if matches!(
                        x.kind(),
                        std::io::ErrorKind::NotFound
                            | std::io::ErrorKind::InvalidInput
                            | std::io::ErrorKind::InvalidFilename
                    ) =>
                {
                    let _ = std::fs::remove_file(&temporal);
                    totales.archivos_faltan += 1;
                    return Ok(());
                }
                Err(x) => {
                    let _ = std::fs::remove_file(&temporal);
                    return Err(mal(format!("No se pudo traer un archivo del celular: {x}")));
                }
            };
            let ruta = match ya_guardado(d, &huella).await? {
                Some(r) => {
                    let _ = std::fs::remove_file(&temporal);
                    r
                }
                None => {
                    let ruta = format!(
                        "whatsapp/medios/{}/{}/{}_{}",
                        nombre_seguro(canal_id, "chat"),
                        e.fecha.format("%Y-%m"),
                        &hex::encode(Sha256::digest(e.clave.as_bytes()))[..8],
                        nombre
                    );
                    let destino = d.datos.raiz().join(&ruta);
                    // Primero se anota en la lista de la carpeta de paso: si la app se cierra, la siguiente
                    // importación sabe qué quitar si no quedó en ningún mensaje.
                    use std::io::Write;
                    std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(paso.join(PUESTOS))
                        .and_then(|mut f| writeln!(f, "{ruta}"))
                        .and_then(|()| destino.parent().map_or(Ok(()), std::fs::create_dir_all))
                        .and_then(|()| std::fs::rename(&temporal, &destino))
                        .map_err(|fuente| Error::Archivo {
                            ruta: destino.clone(),
                            fuente,
                        })?;
                    nucleo::carpeta::marcar_de_internet(&destino);
                    puestos.push(ruta.clone());
                    totales.traidos += 1;
                    ruta
                }
            };
            e.archivo = Some(Guardado {
                nombre,
                ruta,
                huella,
                tamano: tamano as i64,
            });
            Ok(())
        }
        .await;
        if let Err(x) = r {
            return Err((puestos, x));
        }
    }
    Ok(puestos)
}

/// Para las pruebas (aquí y en la app): una base como la de WhatsApp Android, con las tablas y columnas que se leen
/// y algunas más (nombres tomados de las bases reales; solo para armar copias inventadas).
#[doc(hidden)]
pub mod de_prueba {
    pub const ESQUEMA: &str = "
        CREATE TABLE jid (_id INTEGER PRIMARY KEY AUTOINCREMENT, user TEXT NOT NULL, server TEXT NOT NULL,
            agent INTEGER, device INTEGER, type INTEGER, raw_string TEXT);
        CREATE TABLE jid_map (lid_row_id INTEGER PRIMARY KEY, jid_row_id INTEGER, sort_id INTEGER);
        CREATE TABLE chat (_id INTEGER PRIMARY KEY AUTOINCREMENT, jid_row_id INTEGER UNIQUE, hidden INTEGER,
            subject TEXT, created_timestamp INTEGER, sort_timestamp INTEGER);
        CREATE TABLE message (_id INTEGER PRIMARY KEY AUTOINCREMENT, chat_row_id INTEGER NOT NULL,
            from_me INTEGER NOT NULL, key_id TEXT NOT NULL, sender_jid_row_id INTEGER, status INTEGER,
            broadcast INTEGER, recipient_count INTEGER, origination_flags INTEGER, origin INTEGER,
            timestamp INTEGER, received_timestamp INTEGER, receipt_server_timestamp INTEGER, message_type INTEGER,
            text_data TEXT, starred INTEGER, lookup_tables INTEGER, sort_id INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE message_media (message_row_id INTEGER PRIMARY KEY, chat_row_id INTEGER, transferred INTEGER,
            file_path TEXT, file_size INTEGER, media_key BLOB, width INTEGER, height INTEGER, direct_path TEXT,
            message_url TEXT, mime_type TEXT, file_length INTEGER, media_name TEXT, file_hash TEXT,
            media_duration INTEGER, page_count INTEGER, enc_file_hash TEXT, media_caption TEXT);
        CREATE TABLE message_quoted (message_row_id INTEGER PRIMARY KEY, chat_row_id INTEGER,
            parent_message_chat_row_id INTEGER, from_me INTEGER, sender_jid_row_id INTEGER, key_id TEXT,
            timestamp INTEGER, message_type INTEGER, origin INTEGER, text_data TEXT, lookup_tables INTEGER);
        CREATE TABLE message_edit_info (message_row_id INTEGER PRIMARY KEY, original_key_id TEXT NOT NULL,
            edited_timestamp INTEGER NOT NULL, sender_timestamp INTEGER NOT NULL);";
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn rutas_y_huellas_del_celular() {
        assert_eq!(
            ruta_en_celular("Media/WhatsApp Images/IMG-1.jpg").as_deref(),
            Some("Media/WhatsApp Images/IMG-1.jpg")
        );
        assert_eq!(
            ruta_en_celular(
                "/storage/emulated/0/WhatsApp/Media/WhatsApp Voice Notes/202651/PTT-1.opus"
            )
            .as_deref(),
            Some("Media/WhatsApp Voice Notes/202651/PTT-1.opus")
        );
        assert_eq!(ruta_en_celular("Media/../../fuera"), None);
        assert_eq!(ruta_en_celular("otra/cosa.jpg"), None);
        let h = Sha256::digest(b"foto");
        let b64 = base64::engine::general_purpose::STANDARD.encode(h);
        assert_eq!(huella_de_whatsapp(&b64), Some(hex::encode(h)));
        assert_eq!(huella_de_whatsapp("no es base64!"), None);
    }

    #[test]
    fn la_copia_mas_nueva() {
        let l = |n: &[&str]| n.iter().map(|x| (x.to_string(), 1u64)).collect::<Vec<_>>();
        assert_eq!(
            la_mas_nueva(&l(&[
                "msgstore-2026-12-14.1.db.crypt15",
                "msgstore.db.crypt15"
            ]))
            .unwrap()
            .0,
            "msgstore.db.crypt15"
        );
        assert_eq!(
            la_mas_nueva(&l(&[
                "msgstore-2026-12-14.1.db.crypt15",
                "msgstore-2026-12-15.1.db.crypt15"
            ]))
            .unwrap()
            .0,
            "msgstore-2026-12-15.1.db.crypt15"
        );
        assert!(
            la_mas_nueva(&l(&["msgstore.db.crypt14"]))
                .unwrap_err()
                .to_string()
                .contains("64 dígitos")
        );
        assert!(la_mas_nueva(&l(&["wa.db.crypt15"])).is_err());
    }
}
