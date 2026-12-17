//! Paso 4.6c: importar el «Exportar chat» de WhatsApp. El usuario exporta un chat en el celular (con o sin
//! archivos) y suelta en la app el .txt o el .zip.
//!
//! - [`revisar`] lee el archivo y muestra qué trae, sin guardar nada: el formato, cuántos mensajes, quiénes escriben,
//!   a qué chat parece corresponder y cuál de los autores parece ser el usuario.
//! - [`importar`] lo guarda en el chat escogido (o en uno nuevo) con [`crate::juntar`]: lo que ya estaba (por el
//!   motor o por una importación anterior) no se repite. Los archivos del .zip quedan en `whatsapp\medios\` como
//!   los de los chats de trabajo, sin repetir uno que ya esté guardado.
//!
//! El .zip se abre aquí mismo (librería `zip`, sin programas de afuera) y con cuidado: si trae una ruta con «..»,
//! una ruta absoluta o con unidad, o archivos cifrados, no se importa nada; los tamaños tienen tope y se cuenta lo
//! que de verdad sale al descomprimir (un .zip que dice un tamaño y trae más se rechaza). De su contenido solo se
//! sacan el chat y los archivos que el chat nombra, siempre a una ruta que arma el Tablero (con `nombre_seguro`,
//! decisión 144), nunca a la ruta que dice el .zip.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};

use chrono::{NaiveDateTime, TimeZone, Utc};
use nucleo::base::{ahora, auditar};
use nucleo::carpeta::nombre_seguro;
use sha2::{Digest, Sha256};

use crate::exportado::{self, Lectura, Orden, Plataforma, nombre_de_archivo, telefono};
use crate::juntar::{self, Entrante, Guardado, Origen};
use crate::numeros;
use crate::sincronizar::Destino;
use crate::{Error, Resultado};

/// Comienzo del identificador de un chat creado al importar (WhatsApp no lo conoce: no se le puede escribir).
pub const CHAT_IMPORTADO: &str = "importado:";
/// El texto del chat: 40.000 mensajes caben de sobra.
const TOPE_TEXTO: u64 = 256 * 1024 * 1024;
/// Un archivo (WhatsApp deja mandar documentos de hasta 2 GB).
const TOPE_ARCHIVO: u64 = 2 * 1024 * 1024 * 1024;
/// Todo lo que trae el .zip.
const TOPE_TOTAL: u64 = 32 * 1024 * 1024 * 1024;
/// Archivos dentro del .zip (WhatsApp exporta hasta 10.000 mensajes con archivos).
const TOPE_ENTRADAS: usize = 100_000;
/// Lo que debe quedar libre en el disco después de sacar los archivos (para la base, los respaldos y Windows).
const MARGEN_DISCO: u64 = 1024 * 1024 * 1024;
/// Los nombres de archivo que se muestran antes de importar un .txt suelto (los toma de su misma carpeta).
const NOMBRES_A_LA_VISTA: usize = 20;

/// Una importación a la vez: la siguiente espera (así una no borra la carpeta de paso de la otra).
pub(crate) static IMPORTANDO: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn mal(t: impl Into<String>) -> Error {
    Error::Datos(t.into())
}

/// De dónde salen los archivos que nombra el chat.
enum Fuente {
    Nada,
    /// El .zip y, por nombre de archivo, su número de entrada.
    Zip(PathBuf, HashMap<String, usize>),
    /// La carpeta del .txt (si el usuario descomprimió la exportación).
    Carpeta(PathBuf),
}

impl Fuente {
    fn tiene(&self, nombre: &str) -> bool {
        match self {
            Fuente::Nada => false,
            Fuente::Zip(_, nombres) => nombres.contains_key(nombre),
            Fuente::Carpeta(dir) => nombre_simple(nombre) && dir.join(nombre).is_file(),
        }
    }
}

/// Un nombre de archivo sin carpetas ni trucos («..», unidad, caracteres de control).
fn nombre_simple(n: &str) -> bool {
    !n.is_empty()
        && n != "."
        && n != ".."
        && !n.contains(['/', '\\', ':', '\0'])
        && !n.chars().any(char::is_control)
}

/// Una ruta dentro del .zip que no se sale de su carpeta.
fn ruta_segura(n: &str) -> bool {
    !n.is_empty()
        && !n.starts_with(['/', '\\'])
        && !n.contains([':', '\0'])
        && n.split(['/', '\\']).all(|parte| parte != "..")
}

/// La exportación ya leída.
pub struct Abierto {
    pub lectura: Lectura,
    /// El nombre del chat según el nombre del archivo.
    pub nombre: Option<String>,
    /// El nombre del archivo (sin la carpeta).
    pub archivo: String,
    fuente: Fuente,
}

/// Lee un .txt o un .zip exportado. No guarda nada. `orden`: cómo vienen las fechas, si el usuario ya lo dijo.
pub fn abrir(ruta: &Path, orden: Option<Orden>) -> Resultado<Abierto> {
    let archivo = ruta
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let es_zip = archivo.to_lowercase().ends_with(".zip");
    let (texto, fuente) = if es_zip {
        let (texto, nombres) = abrir_zip(ruta)?;
        (texto, Fuente::Zip(ruta.to_path_buf(), nombres))
    } else {
        let f = File::open(ruta).map_err(|e| mal(format!("no se pudo abrir el archivo: {e}")))?;
        let texto = leer_con_tope(f, TOPE_TEXTO)?;
        let carpeta = ruta.parent().map(Path::to_path_buf);
        (texto, carpeta.map_or(Fuente::Nada, Fuente::Carpeta))
    };
    let lectura = exportado::leer(&texto, orden).map_err(mal)?;
    Ok(Abierto {
        lectura,
        nombre: nombre_de_archivo(&archivo),
        archivo,
        fuente,
    })
}

fn leer_con_tope(f: impl Read, tope: u64) -> Resultado<String> {
    let mut bytes = Vec::new();
    f.take(tope + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| mal(format!("no se pudo leer el chat: {e}")))?;
    if bytes.len() as u64 > tope {
        return Err(mal(
            "el chat es demasiado grande para ser una exportación de WhatsApp",
        ));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Revisa el .zip entero antes de sacar nada y devuelve el texto del chat y los archivos que trae.
fn abrir_zip(ruta: &Path) -> Resultado<(String, HashMap<String, usize>)> {
    let f = File::open(ruta).map_err(|e| mal(format!("no se pudo abrir el archivo: {e}")))?;
    let mut z = zip::ZipArchive::new(BufReader::new(f))
        .map_err(|e| mal(format!("el .zip no se pudo abrir (¿está dañado?): {e}")))?;
    if z.len() > TOPE_ENTRADAS {
        return Err(mal(
            "el .zip trae demasiados archivos para ser una exportación de WhatsApp",
        ));
    }
    let mut nombres = HashMap::new();
    let mut textos = Vec::new();
    let mut total = 0u64;
    for i in 0..z.len() {
        let e = z
            .by_index_raw(i)
            .map_err(|e| mal(format!("el .zip está dañado: {e}")))?;
        let nombre = e
            .name()
            .map_err(|e| mal(format!("el .zip está dañado: {e}")))?
            .to_string();
        if !ruta_segura(&nombre) {
            return Err(mal(
                "el .zip trae un archivo con una ruta que se sale de su carpeta: por seguridad no se importa nada",
            ));
        }
        if e.encrypted() {
            return Err(mal(
                "el .zip tiene clave: expórtelo otra vez desde WhatsApp",
            ));
        }
        if e.is_dir() {
            continue;
        }
        total = total.saturating_add(e.size());
        if e.size() > TOPE_ARCHIVO || total > TOPE_TOTAL {
            return Err(mal(
                "el .zip es demasiado grande para ser una exportación de WhatsApp",
            ));
        }
        let base = nombre
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&nombre)
            .to_string();
        if base.to_lowercase().ends_with(".txt") {
            textos.push((i, base.clone(), e.size()));
        }
        // Por el nombre que nombra el chat (que se lee sin las marcas invisibles).
        nombres.entry(exportado::limpiar(&base)).or_insert(i);
    }
    // El chat: «_chat.txt» (iPhone), «Chat de WhatsApp con …txt» (Android) o, si no, el .txt más grande.
    let prioridad = |n: &str| {
        let n = n.to_lowercase();
        if n == "_chat.txt" {
            0
        } else if nombre_de_archivo(&n).is_some() {
            1
        } else {
            2
        }
    };
    let Some(&(i, ..)) = textos
        .iter()
        .min_by_key(|(_, n, tamano)| (prioridad(n), u64::MAX - tamano))
    else {
        return Err(mal(
            "el .zip no trae el chat (.txt): ¿es una exportación de WhatsApp?",
        ));
    };
    let entrada = z
        .by_index(i)
        .map_err(|e| mal(format!("el .zip está dañado: {e}")))?;
    let texto = leer_con_tope(entrada, TOPE_TEXTO)?;
    Ok((texto, nombres))
}

/// Un autor de la exportación y cuántos mensajes escribió.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Autor {
    pub nombre: String,
    pub mensajes: usize,
}

/// Lo que trae el archivo, para que el usuario escoja antes de importar.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Vista {
    pub archivo: String,
    pub nombre: Option<String>,
    pub plataforma: Plataforma,
    pub orden: Orden,
    pub orden_dudoso: bool,
    pub mensajes: usize,
    /// Primera y última fecha (hora del celular), «AAAA-MM-DD HH:MM».
    pub desde: Option<String>,
    pub hasta: Option<String>,
    /// De quien más escribe a quien menos.
    pub autores: Vec<Autor>,
    /// Archivos que el chat nombra y vienen en el .zip (o en la carpeta del .txt).
    pub archivos: usize,
    /// Archivos que el chat nombra pero no vienen.
    pub archivos_faltan: usize,
    /// Con un .txt suelto, los archivos se toman de su misma carpeta: cuáles (los primeros) y cuántos más.
    pub de_la_carpeta: Vec<String>,
    pub de_la_carpeta_mas: usize,
    /// Fotos y archivos que la exportación dejó por fuera («<Multimedia omitido>»).
    pub omitidos: usize,
    pub sistema: usize,
    pub eliminados: usize,
    pub es_grupo: bool,
    /// El chat que parece ser (id de `wa_chats`): mismo número o mismo nombre.
    pub chat_propuesto: Option<String>,
    /// El autor que parece ser el usuario.
    pub yo: Option<String>,
    /// Los números propios vinculados.
    pub numeros: Vec<String>,
}

fn minuto(f: NaiveDateTime) -> String {
    f.format("%Y-%m-%d %H:%M").to_string()
}

/// El número de un chat de una persona (sin el número propio que lleva detrás si hace falta).
fn numero_del_chat(canal_id: &str) -> Option<String> {
    let jid = numeros::jid_de(canal_id);
    let (numero, servidor) = jid.split_once('@')?;
    (servidor == "s.whatsapp.net"
        && !numero.is_empty()
        && numero.chars().all(|c| c.is_ascii_digit()))
    .then(|| numero.to_string())
}

/// Lee el archivo y propone a qué chat va y quién es el usuario. No guarda nada.
pub async fn revisar(d: &Destino<'_>, ruta: &Path, orden: Option<Orden>) -> Resultado<Vista> {
    let ruta = ruta.to_path_buf();
    let a = tokio::task::spawn_blocking(move || abrir(&ruta, orden))
        .await
        .map_err(|e| mal(e.to_string()))??;
    let l = &a.lectura;
    let mut cuenta: HashMap<&str, usize> = HashMap::new();
    for m in &l.mensajes {
        *cuenta.entry(m.autor.as_str()).or_default() += 1;
    }
    let mut autores: Vec<Autor> = cuenta
        .into_iter()
        .map(|(nombre, mensajes)| Autor {
            nombre: nombre.to_string(),
            mensajes,
        })
        .collect();
    autores.sort_by(|x, y| y.mensajes.cmp(&x.mensajes).then(x.nombre.cmp(&y.nombre)));
    let nombrados: Vec<&String> = l
        .mensajes
        .iter()
        .filter_map(|m| m.archivo.as_ref())
        .collect();
    let archivos = nombrados.iter().filter(|n| a.fuente.tiene(n)).count();
    let mut de_la_carpeta: Vec<String> = Vec::new();
    if matches!(a.fuente, Fuente::Carpeta(_)) {
        for n in nombrados.iter().filter(|n| a.fuente.tiene(n)) {
            if !de_la_carpeta.contains(n) {
                de_la_carpeta.push((*n).clone());
            }
        }
    }
    let de_la_carpeta_mas = de_la_carpeta.len().saturating_sub(NOMBRES_A_LA_VISTA);
    de_la_carpeta.truncate(NOMBRES_A_LA_VISTA);

    let propuesto = chat_propuesto(d, a.nombre.as_deref()).await?;
    let es_grupo = match &propuesto {
        Some((_, grupo)) => *grupo,
        None => autores.len() > 2,
    };
    let yo = quien_soy(
        d,
        &a,
        propuesto.as_ref().map(|(id, _)| id.as_str()),
        &autores,
        es_grupo,
    )
    .await?;
    let numeros: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT numero FROM wa_cuentas WHERE organizacion_id = ? AND numero IS NOT NULL ORDER BY numero",
    )
    .bind(d.org)
    .fetch_all(d.pool)
    .await?;
    Ok(Vista {
        archivo: a.archivo.clone(),
        nombre: a.nombre.clone(),
        plataforma: l.plataforma,
        orden: l.orden,
        orden_dudoso: l.orden_dudoso,
        mensajes: l.mensajes.len(),
        desde: l.mensajes.iter().map(|m| m.fecha).min().map(minuto),
        hasta: l.mensajes.iter().map(|m| m.fecha).max().map(minuto),
        autores,
        archivos,
        archivos_faltan: nombrados.len() - archivos,
        de_la_carpeta,
        de_la_carpeta_mas,
        omitidos: l
            .mensajes
            .iter()
            .filter(|m| m.tipo != "texto" && m.archivo.is_none())
            .count(),
        sistema: l.sistema,
        eliminados: l.eliminados,
        es_grupo,
        chat_propuesto: propuesto.map(|(id, _)| id),
        yo,
        numeros,
    })
}

/// El chat que corresponde al nombre de la exportación: el del número (si el nombre es un número), el que tiene ese
/// mismo nombre, o el de la persona con ese nombre en Personas. Devuelve id y si es grupo.
async fn chat_propuesto(
    d: &Destino<'_>,
    nombre: Option<&str>,
) -> Resultado<Option<(String, bool)>> {
    let Some(nombre) = nombre.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    let por_numero = match telefono(nombre) {
        Some(n) => Some(n),
        None => sqlx::query_scalar(
            "SELECT MIN(c.valor) FROM personas p JOIN persona_contactos c ON c.persona_id = p.id
             WHERE p.organizacion_id = ? AND c.tipo = 'wa' AND LOWER(TRIM(p.nombre)) = LOWER(?)
             HAVING COUNT(DISTINCT c.valor) = 1",
        )
        .bind(d.org)
        .bind(nombre)
        .fetch_optional(d.pool)
        .await?
        .flatten(),
    };
    if let Some(n) = por_numero {
        let jid = format!("{n}@s.whatsapp.net");
        let chat: Option<(String, bool)> = sqlx::query_as(
            "SELECT id, es_grupo FROM wa_chats WHERE organizacion_id = ? AND (canal_id = ? OR canal_id LIKE ? || '/%')
             ORDER BY ultimo_mensaje DESC LIMIT 1",
        )
        .bind(d.org)
        .bind(&jid)
        .bind(&jid)
        .fetch_optional(d.pool)
        .await?;
        if chat.is_some() {
            return Ok(chat);
        }
    }
    Ok(sqlx::query_as(
        "SELECT id, es_grupo FROM wa_chats WHERE organizacion_id = ? AND LOWER(TRIM(nombre)) = LOWER(?)
         ORDER BY ultimo_mensaje DESC LIMIT 1",
    )
    .bind(d.org)
    .bind(nombre)
    .fetch_optional(d.pool)
    .await?)
}

/// El autor que parece ser el usuario: el que más mensajes iguales tiene con los propios que ya están en el chat; si
/// no, en un chat de una persona, el que no se llama como el chat.
async fn quien_soy(
    d: &Destino<'_>,
    a: &Abierto,
    chat: Option<&str>,
    autores: &[Autor],
    grupo: bool,
) -> Resultado<Option<String>> {
    if let Some(chat) = chat {
        let propios: HashSet<String> = sqlx::query_scalar::<_, String>(
            "SELECT texto FROM wa_mensajes WHERE chat_id = ? AND mio = 1 AND texto <> ''",
        )
        .bind(chat)
        .fetch_all(d.pool)
        .await?
        .iter()
        .map(|t| juntar::comparable(t))
        .collect();
        let mut votos: HashMap<&str, usize> = HashMap::new();
        for m in &a.lectura.mensajes {
            let t = juntar::comparable(&m.texto);
            if t.chars().count() >= 4 && propios.contains(&t) {
                *votos.entry(m.autor.as_str()).or_default() += 1;
            }
        }
        if let Some((autor, _)) = votos
            .into_iter()
            .max_by_key(|(n, v)| (*v, std::cmp::Reverse(*n)))
        {
            return Ok(Some(autor.to_string()));
        }
    }
    if !grupo
        && autores.len() == 2
        && let Some(nombre) = &a.nombre
    {
        let otros: Vec<&Autor> = autores
            .iter()
            .filter(|x| !x.nombre.eq_ignore_ascii_case(nombre.trim()))
            .collect();
        if let [yo] = otros.as_slice() {
            return Ok(Some(yo.nombre.clone()));
        }
    }
    Ok(None)
}

/// Lo que escogió el usuario.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct Pedido {
    /// El .txt o .zip.
    pub ruta: String,
    pub orden: Option<Orden>,
    /// El chat donde va (id de `wa_chats`); vacío: uno nuevo con `nombre`.
    pub chat_id: Option<String>,
    pub nombre: Option<String>,
    pub es_grupo: bool,
    /// El número propio (solo cifras) por el que se escribió ese chat.
    pub numero: Option<String>,
    /// Cuál de los autores es el usuario (vacío: ninguno).
    pub yo: Option<String>,
}

/// Cómo quedó.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Hecho {
    pub chat_id: String,
    #[serde(flatten)]
    pub resumen: juntar::Resumen,
    pub sistema: usize,
    pub eliminados: usize,
    /// Archivos que el chat nombra pero no venían.
    pub archivos_faltan: usize,
}

/// Importa la exportación en el chat escogido (o en uno nuevo). `zona`: la zona horaria del celular (la de este PC;
/// si no coincide con lo que ya estaba, [`juntar`] lo corrige).
pub async fn importar<Z>(d: &Destino<'_>, p: &Pedido, zona: &Z) -> Resultado<Hecho>
where
    Z: TimeZone,
{
    let _turno = IMPORTANDO.lock().await;
    let ruta = PathBuf::from(&p.ruta);
    let orden = p.orden;
    let a = tokio::task::spawn_blocking(move || abrir(&ruta, orden))
        .await
        .map_err(|e| mal(e.to_string()))??;
    let destino = chat_destino(d, p, &a).await?;
    let resultado = importar_en(d, p, zona, &a, &destino).await;
    if resultado.is_err() && destino.creado {
        // Si no se importó nada, el chat nuevo tampoco queda.
        quitar_chat_vacio(d, &destino).await;
    }
    resultado
}

/// El chat donde va.
struct ChatDestino {
    id: String,
    canal_id: String,
    es_grupo: bool,
    /// El número propio.
    numero: Option<String>,
    /// Se creó en esta importación.
    creado: bool,
    /// Esta importación anotó el número propio del chat (si ya estaba, por ejemplo del motor, no).
    numero_anotado: bool,
}

async fn quitar_chat_vacio(d: &Destino<'_>, c: &ChatDestino) {
    let quitado = sqlx::query(
        "DELETE FROM wa_chats WHERE organizacion_id = ?1 AND id = ?2
             AND NOT EXISTS (SELECT 1 FROM wa_mensajes WHERE chat_id = ?2)",
    )
    .bind(d.org)
    .bind(&c.id)
    .execute(d.pool)
    .await
    .map_or(0, |r| r.rows_affected());
    // Solo el número que anotó esta importación: el que ya estaba (del motor) se queda.
    if quitado > 0
        && c.numero_anotado
        && let Some(n) = &c.numero
    {
        let _ = sqlx::query(
            "DELETE FROM wa_chat_numeros WHERE organizacion_id = ? AND chat_jid = ? AND numero = ?",
        )
        .bind(d.org)
        .bind(&c.canal_id)
        .bind(n)
        .execute(d.pool)
        .await;
    }
}

async fn importar_en<Z>(
    d: &Destino<'_>,
    p: &Pedido,
    zona: &Z,
    a: &Abierto,
    destino: &ChatDestino,
) -> Resultado<Hecho>
where
    Z: TimeZone,
{
    let (chat_id, canal_id, es_grupo, numero) = (
        destino.id.clone(),
        destino.canal_id.clone(),
        destino.es_grupo,
        destino.numero.clone(),
    );
    let mut hecho = Hecho {
        chat_id: chat_id.clone(),
        resumen: juntar::Resumen::default(),
        sistema: a.lectura.sistema,
        eliminados: a.lectura.eliminados,
        archivos_faltan: 0,
    };

    // Quién es quién: el usuario por el autor que escogió; los demás por su número cuando se sabe.
    let yo = p.yo.as_deref().map(str::trim).filter(|y| !y.is_empty());
    // En un chat de una persona con dos autores, uno es el usuario: sin decir cuál, lo suyo quedaría a nombre del
    // otro (y no se podría corregir importando otra vez).
    if !es_grupo && yo.is_none() {
        let autores: HashSet<&str> = a
            .lectura
            .mensajes
            .iter()
            .map(|m| m.autor.as_str())
            .collect();
        if autores.len() >= 2 {
            return Err(mal(
                "escoja cuál de los autores es usted: en un chat de una persona, uno de los dos es usted",
            ));
        }
    }
    let contacto = (!es_grupo).then(|| numero_del_chat(&canal_id)).flatten();
    let por_nombre = numeros_por_nombre(d, &chat_id).await?;

    // La clave de cada mensaje: minuto (hora del celular) + autor + texto + cuántos iguales van antes.
    let mut vistos: HashMap<String, usize> = HashMap::new();
    let mut entrantes = Vec::with_capacity(a.lectura.mensajes.len());
    let mut pedir_archivos = Vec::new();
    for m in &a.lectura.mensajes {
        let contenido = if m.tipo == "texto" {
            juntar::comparable(&m.texto)
        } else {
            "\u{1}archivo".to_string()
        };
        let base = format!("{}\u{1f}{}\u{1f}{}", minuto(m.fecha), m.autor, contenido);
        let n = vistos.entry(base.clone()).or_default();
        let clave = hex::encode(Sha256::digest(format!("{base}\u{1f}{n}").as_bytes()));
        *n += 1;
        let mio = yo.is_some_and(|y| y == m.autor);
        let (remitente, conocido) = if mio {
            (numero.clone().unwrap_or_default(), numero.is_some())
        } else if let Some(t) = telefono(&m.autor) {
            (t, true)
        } else if let Some(c) = &contacto {
            (c.clone(), true)
        } else if let Some(n) = por_nombre.get(&m.autor.to_lowercase()) {
            (n.clone(), true)
        } else {
            (m.autor.clone(), false)
        };
        let fecha = zona
            .from_local_datetime(&m.fecha)
            .earliest()
            .map_or_else(|| m.fecha.and_utc(), |f| f.with_timezone(&Utc));
        if let Some(nombre) = &m.archivo {
            if a.fuente.tiene(nombre) {
                pedir_archivos.push((entrantes.len(), nombre.clone()));
            } else {
                hecho.archivos_faltan += 1;
            }
        }
        entrantes.push(Entrante {
            clave,
            id_whatsapp: None,
            fecha,
            con_segundos: m.con_segundos,
            mio,
            remitente,
            remitente_nombre: (!mio).then(|| m.autor.clone()),
            conocido,
            texto: m.texto.clone(),
            tipo: m.tipo.to_string(),
            editado: m.editado,
            archivo: None,
        });
    }

    // Los archivos: primero a una carpeta de paso (sin la base), después a su lugar sin repetir los que ya están.
    // Lo que quedó de una importación cortada (se cerró la app) se quita antes.
    let medios = d.datos.raiz().join("whatsapp").join("medios");
    limpiar_cortadas(d, &medios).await;
    let paso = medios.join(format!(".importando-{}", uuid::Uuid::new_v4()));
    let puestos = poner_archivos(
        d,
        &a.fuente,
        &paso,
        &canal_id,
        &mut entrantes,
        &pedir_archivos,
    )
    .await;
    let (puestos, resultado) = match puestos {
        Ok(puestos) => {
            let r = juntar::juntar(d.pool, d.org, &chat_id, Origen::Exportacion, entrantes).await;
            (puestos, r)
        }
        Err((puestos, e)) => (puestos, Err(e)),
    };
    // Los archivos que no quedaron ligados a ningún mensaje (su mensaje ya tenía el suyo, o algo falló) se quitan; la
    // carpeta de paso (con la lista de lo puesto) va al final, por si se cierra la app antes.
    quitar_sueltos(d, &puestos).await;
    let _ = std::fs::remove_dir_all(&paso);
    hecho.resumen = resultado?;
    auditar(
        d.pool,
        d.org,
        "usuario",
        "whatsapp_importado",
        Some(&chat_id),
    )
    .await?;
    tracing::info!(
        "WhatsApp: exportación importada ({} nuevos, {} ya estaban, {} juntados, {} archivos)",
        hecho.resumen.nuevos,
        hecho.resumen.ya_estaban,
        hecho.resumen.juntados,
        hecho.resumen.archivos
    );
    Ok(hecho)
}

/// El chat donde va: el escogido o uno nuevo. Devuelve id, identificador del canal, si es grupo y el número propio.
async fn chat_destino(d: &Destino<'_>, p: &Pedido, a: &Abierto) -> Resultado<ChatDestino> {
    let elegido = p.numero.as_deref().map(str::trim).filter(|n| !n.is_empty());
    if let Some(n) = elegido {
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
    if let Some(id) = p.chat_id.as_deref().filter(|c| !c.is_empty()) {
        let (canal_id, es_grupo): (String, bool) = sqlx::query_as(
            "SELECT canal_id, es_grupo FROM wa_chats WHERE organizacion_id = ? AND id = ?",
        )
        .bind(d.org)
        .bind(id)
        .fetch_optional(d.pool)
        .await?
        .ok_or_else(|| mal("ese chat ya no existe"))?;
        // El número propio es el del chat (sin mezclas entre números, decisión 147); en un grupo con varios, el escogido.
        let suyos = numeros::de_chat(d.pool, d.org, &canal_id).await?;
        let numero = match (suyos.as_slice(), elegido) {
            ([], e) => e.map(str::to_string),
            ([uno], _) => Some(uno.clone()),
            (varios, Some(e)) if varios.iter().any(|v| v == e) => Some(e.to_string()),
            _ => return Err(mal("escoja por cuál de sus números escribió en ese grupo")),
        };
        return Ok(ChatDestino {
            id: id.to_string(),
            canal_id,
            es_grupo,
            numero,
            creado: false,
            numero_anotado: false,
        });
    }
    // Uno nuevo: con su número de WhatsApp si el nombre es un número (así el motor lo reconoce después); si no, con
    // un identificador propio.
    let nombre = p
        .nombre
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .or(a.nombre.as_deref())
        .ok_or_else(|| mal("escriba el nombre del chat nuevo"))?
        .to_string();
    let canal_id = match telefono(&nombre).filter(|_| !p.es_grupo) {
        Some(t) => {
            let jid = format!("{t}@s.whatsapp.net");
            numeros::chat_de_persona(d.pool, d.org, elegido, std::slice::from_ref(&jid), &jid)
                .await?
        }
        None => format!("{CHAT_IMPORTADO}{}", uuid::Uuid::new_v4()),
    };
    let id = uuid::Uuid::new_v4().to_string();
    let mut tx = d.pool.begin_with("BEGIN IMMEDIATE").await?;
    let ya: Option<(String, bool)> = sqlx::query_as(
        "SELECT id, es_grupo FROM wa_chats WHERE organizacion_id = ? AND canal_id = ?",
    )
    .bind(d.org)
    .bind(&canal_id)
    .fetch_optional(&mut *tx)
    .await?;
    let creado = ya.is_none();
    let (id, es_grupo) = match ya {
        Some(x) => x,
        None => {
            sqlx::query(
                "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado) VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(&id)
            .bind(d.org)
            .bind(&canal_id)
            .bind(&nombre)
            .bind(p.es_grupo)
            .bind(ahora())
            .execute(&mut *tx)
            .await?;
            (id, p.es_grupo)
        }
    };
    // Como `numeros::anotar`, pero sabiendo si lo anotó esta vez (para quitarlo si la importación falla).
    let mut numero_anotado = false;
    if let Some(n) = elegido {
        numero_anotado = sqlx::query(
            "INSERT OR IGNORE INTO wa_chat_numeros (organizacion_id, chat_jid, numero) VALUES (?, ?, ?)",
        )
        .bind(d.org)
        .bind(&canal_id)
        .bind(n)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            > 0;
    }
    tx.commit().await?;
    Ok(ChatDestino {
        id,
        canal_id,
        es_grupo,
        numero: elegido.map(str::to_string),
        creado,
        numero_anotado,
    })
}

/// Nombre (en minúsculas) → número, de los que ya escribieron en el chat con ese nombre y de Personas, solo cuando
/// el nombre es de un solo número.
async fn numeros_por_nombre(d: &Destino<'_>, chat_id: &str) -> Resultado<HashMap<String, String>> {
    let filas: Vec<(String, String)> = sqlx::query_as(
        "SELECT nombre, MIN(numero) FROM (
             SELECT LOWER(TRIM(remitente_nombre)) AS nombre, remitente AS numero FROM wa_mensajes
             WHERE chat_id = ?1 AND mio = 0 AND remitente_nombre IS NOT NULL AND remitente GLOB '[0-9]*'
             UNION
             SELECT LOWER(TRIM(p.nombre)), c.valor FROM personas p JOIN persona_contactos c ON c.persona_id = p.id
             WHERE p.organizacion_id = ?2 AND c.tipo = 'wa')
         GROUP BY nombre HAVING COUNT(DISTINCT numero) = 1",
    )
    .bind(chat_id)
    .bind(d.org)
    .fetch_all(d.pool)
    .await?;
    Ok(filas.into_iter().collect())
}

/// La lista de lo que una importación puso en su lugar, dentro de su carpeta de paso.
pub(crate) const PUESTOS: &str = "puestos.txt";

/// Quita los archivos puestos que no quedaron ligados a ningún mensaje.
pub(crate) async fn quitar_sueltos(d: &Destino<'_>, puestos: &[String]) {
    for ruta in puestos {
        let usado: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM wa_adjuntos WHERE organizacion_id = ? AND ruta = ?",
        )
        .bind(d.org)
        .bind(ruta)
        .fetch_one(d.pool)
        .await
        .unwrap_or(1);
        if usado == 0 {
            let _ = std::fs::remove_file(d.datos.raiz().join(ruta));
        }
    }
}

/// Lo que quedó de una importación cortada (se cerró la app a mitad): los archivos que alcanzó a poner y no quedaron
/// ligados, y su carpeta de paso. Solo con el turno de importar tomado (si no, sería la de otra en curso).
pub(crate) async fn limpiar_cortadas(d: &Destino<'_>, medios: &Path) {
    for vieja in std::fs::read_dir(medios).into_iter().flatten().flatten() {
        if !vieja
            .file_name()
            .to_string_lossy()
            .starts_with(".importando-")
        {
            continue;
        }
        let lista = std::fs::read_to_string(vieja.path().join(PUESTOS)).unwrap_or_default();
        let puestos: Vec<String> = lista
            .lines()
            .map(str::trim)
            .filter(|r| r.starts_with("whatsapp/medios/") && !r.contains(".."))
            .map(str::to_string)
            .collect();
        quitar_sueltos(d, &puestos).await;
        let _ = std::fs::remove_dir_all(vieja.path());
    }
}

/// Paso 4.5h: los archivos del conector viejo (`pedidos`: nombres de archivo dentro de `carpeta`), puestos como los de
/// una exportación descomprimida. `paso` debe empezar con «.importando-» (lo de una vuelta cortada se quita con
/// [`limpiar_cortadas`]) y se usa con [`IMPORTANDO`] tomado.
pub(crate) async fn poner_de_carpeta(
    d: &Destino<'_>,
    carpeta: &Path,
    paso: &Path,
    canal_id: &str,
    entrantes: &mut [Entrante],
    pedidos: &[(usize, String)],
) -> Result<Vec<String>, (Vec<String>, Error)> {
    let fuente = Fuente::Carpeta(carpeta.to_path_buf());
    poner_archivos(d, &fuente, paso, canal_id, entrantes, pedidos).await
}

/// Saca del .zip (o de la carpeta) los archivos que nombra el chat y los pone en `whatsapp\medios\<chat>\<AAAA-MM>\`
/// como los de los chats de trabajo; uno igual a otro ya guardado (misma huella) no se copia otra vez. Devuelve las
/// rutas que puso (para quitar las que no queden ligadas); con error, también las que alcanzó a poner.
async fn poner_archivos(
    d: &Destino<'_>,
    fuente: &Fuente,
    paso: &Path,
    canal_id: &str,
    entrantes: &mut [Entrante],
    pedidos: &[(usize, String)],
) -> Result<Vec<String>, (Vec<String>, Error)> {
    let mut puestos = Vec::new();
    if pedidos.is_empty() {
        return Ok(puestos);
    }
    let (fuente_zip, carpeta) = match fuente {
        Fuente::Zip(z, nombres) => (Some((z.clone(), nombres.clone())), None),
        Fuente::Carpeta(c) => (None, Some(c.clone())),
        Fuente::Nada => return Ok(puestos),
    };
    let lista = pedidos.to_vec();
    let paso_b = paso.to_path_buf();
    let sacados = tokio::task::spawn_blocking(move || sacar(fuente_zip, carpeta, &paso_b, &lista))
        .await
        .map_err(|e| (Vec::new(), mal(e.to_string())))?
        .map_err(|e| (Vec::new(), e))?;
    let mut por_huella: HashMap<String, String> = HashMap::new();
    for (i, temporal, huella, tamano) in sacados {
        let e = &mut entrantes[i];
        let nombre_original = pedidos
            .iter()
            .find(|(j, _)| *j == i)
            .map(|(_, n)| n.clone())
            .unwrap_or_default();
        let nombre = nombre_seguro(&nombre_original, &format!("{}-{}", e.tipo, &e.clave[..8]));
        let ya = match por_huella.get(&huella) {
            Some(r) => Some(r.clone()),
            None => crate::sincronizar::ya_guardado(d, &huella)
                .await
                .map_err(|x| (puestos.clone(), x))?,
        };
        let ruta = match ya {
            Some(r) => {
                let _ = std::fs::remove_file(&temporal);
                r
            }
            None => {
                let ruta = format!(
                    "whatsapp/medios/{}/{}/{}_{}",
                    nombre_seguro(canal_id, "chat"),
                    e.fecha.format("%Y-%m"),
                    &e.clave[..8],
                    nombre
                );
                let destino = d.datos.raiz().join(&ruta);
                // Primero se anota en la lista de la carpeta de paso: si la app se cierra, la siguiente importación
                // sabe qué quitar.
                let movido = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(paso.join(PUESTOS))
                    .and_then(|mut f| writeln!(f, "{ruta}"))
                    .and_then(|()| destino.parent().map_or(Ok(()), std::fs::create_dir_all))
                    .and_then(|()| std::fs::rename(&temporal, &destino));
                if let Err(x) = movido {
                    return Err((
                        puestos,
                        Error::Archivo {
                            ruta: destino,
                            fuente: x,
                        },
                    ));
                }
                nucleo::carpeta::marcar_de_internet(&destino);
                puestos.push(ruta.clone());
                ruta
            }
        };
        por_huella.insert(huella.clone(), ruta.clone());
        e.archivo = Some(Guardado {
            nombre,
            ruta,
            huella,
            tamano: tamano as i64,
        });
    }
    Ok(puestos)
}

/// Copia cada archivo pedido a la carpeta de paso mientras saca su huella. Devuelve (mensaje, archivo de paso,
/// huella, tamaño). Se cuenta lo que de verdad sale: más de lo que dice el .zip, o más del tope, es un error.
fn sacar(
    zip: Option<(PathBuf, HashMap<String, usize>)>,
    carpeta: Option<PathBuf>,
    paso: &Path,
    pedidos: &[(usize, String)],
) -> Resultado<Vec<(usize, PathBuf, String, u64)>> {
    std::fs::create_dir_all(paso).map_err(|fuente| Error::Archivo {
        ruta: paso.to_path_buf(),
        fuente,
    })?;
    let mut archivo_zip = match &zip {
        Some((ruta, _)) => {
            let f =
                File::open(ruta).map_err(|e| mal(format!("no se pudo abrir el archivo: {e}")))?;
            Some(
                zip::ZipArchive::new(BufReader::new(f))
                    .map_err(|e| mal(format!("el .zip no se pudo abrir: {e}")))?,
            )
        }
        None => None,
    };
    // Antes de sacar nada: ¿cabe en el disco? (cada archivo una vez, por lo que dice el .zip o la carpeta)
    let mut necesario = 0u64;
    let mut contados = HashSet::new();
    for (_, nombre) in pedidos {
        if !contados.insert(nombre.as_str()) {
            continue;
        }
        let tamano = match (&mut archivo_zip, &zip, &carpeta) {
            (Some(z), Some((_, nombres)), _) => nombres
                .get(nombre)
                .and_then(|&k| z.by_index_raw(k).ok().map(|e| e.size())),
            (_, _, Some(dir)) if nombre_simple(nombre) => {
                std::fs::metadata(dir.join(nombre)).ok().map(|m| m.len())
            }
            _ => None,
        };
        necesario = necesario.saturating_add(tamano.unwrap_or(0));
    }
    if !cabe(necesario, libre(paso)) {
        return Err(mal(format!(
            "no hay espacio en el disco para los archivos de la exportación ({} MB, y deben quedar {} MB libres)",
            necesario / (1024 * 1024),
            MARGEN_DISCO / (1024 * 1024)
        )));
    }
    let mut hechos = Vec::new();
    // Un archivo que el chat nombra varias veces se saca una sola vez.
    let mut sacados: HashMap<&str, (PathBuf, String, u64)> = HashMap::new();
    let mut total = 0u64;
    for (n, (i, nombre)) in pedidos.iter().enumerate() {
        if let Some((temporal, huella, tamano)) = sacados.get(nombre.as_str()) {
            hechos.push((*i, temporal.clone(), huella.clone(), *tamano));
            continue;
        }
        let temporal = paso.join(format!("{n}.parte"));
        let (lector, declarado): (Box<dyn Read + '_>, u64) =
            match (&mut archivo_zip, &zip, &carpeta) {
                (Some(z), Some((_, nombres)), _) => {
                    let Some(&k) = nombres.get(nombre) else {
                        continue;
                    };
                    let e = z
                        .by_index(k)
                        .map_err(|e| mal(format!("el .zip está dañado: {e}")))?;
                    let declarado = e.size();
                    (Box::new(e), declarado)
                }
                (_, _, Some(dir)) if nombre_simple(nombre) => {
                    let ruta = dir.join(nombre);
                    let Ok(f) = File::open(&ruta) else { continue };
                    let declarado = f.metadata().map_or(TOPE_ARCHIVO, |m| m.len());
                    (Box::new(f), declarado)
                }
                _ => continue,
            };
        if declarado > TOPE_ARCHIVO {
            return Err(mal("un archivo de la exportación es demasiado grande"));
        }
        let (huella, tamano) = copiar(lector.take(declarado + 1), &temporal)?;
        if tamano > declarado {
            return Err(mal(
                "el .zip trae un archivo más grande de lo que dice: por seguridad no se importa nada",
            ));
        }
        total = total.saturating_add(tamano);
        if total > TOPE_TOTAL {
            return Err(mal(
                "la exportación trae demasiados archivos para ser de WhatsApp",
            ));
        }
        sacados.insert(nombre.as_str(), (temporal.clone(), huella.clone(), tamano));
        hechos.push((*i, temporal, huella, tamano));
    }
    Ok(hechos)
}

/// ¿Caben `necesario` bytes dejando el margen? (si no se sabe cuánto queda libre, sí)
fn cabe(necesario: u64, libre: Option<u64>) -> bool {
    libre.is_none_or(|l| necesario.saturating_add(MARGEN_DISCO) <= l)
}

/// Espacio libre en el disco de `ruta` (o de la primera carpeta de arriba que exista), con lo de `nucleo::disco`
/// (el mismo que vigila el espacio de las descargas; en las pruebas se puede simular).
fn libre(ruta: &Path) -> Option<u64> {
    nucleo::disco::espacio(ruta).map(|(libre, _)| libre)
}

fn copiar(mut lector: impl Read, destino: &Path) -> Resultado<(String, u64)> {
    let error = |fuente| Error::Archivo {
        ruta: destino.to_path_buf(),
        fuente,
    };
    let mut f = File::create(destino).map_err(error)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = lector.read(&mut buf).map_err(|e| {
            if e.kind() == std::io::ErrorKind::InvalidData {
                // La librería también revisa que no salga más de lo que dice el .zip (y la suma de comprobación).
                mal("el .zip trae un archivo más grande de lo que dice o dañado: por seguridad no se importa nada")
            } else {
                mal(format!("no se pudo leer un archivo de la exportación: {e}"))
            }
        })?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        f.write_all(&buf[..n]).map_err(error)?;
        total += n as u64;
    }
    f.flush().map_err(error)?;
    Ok((hex::encode(h.finalize()), total))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn rutas_del_zip() {
        assert!(ruta_segura("_chat.txt"));
        assert!(ruta_segura("carpeta/IMG-1.jpg"));
        assert!(!ruta_segura("../fuera.txt"));
        assert!(!ruta_segura("a/../../fuera.txt"));
        assert!(!ruta_segura("a\\..\\fuera.txt"));
        assert!(!ruta_segura("/raiz.txt"));
        assert!(!ruta_segura("C:/Windows/x.dll"));
        assert!(nombre_simple("IMG-1.jpg"));
        assert!(!nombre_simple("..") && !nombre_simple("a/b") && !nombre_simple("c:x"));
        assert_eq!(
            numero_del_chat("573000000001@s.whatsapp.net/573000000009").as_deref(),
            Some("573000000001")
        );
        assert_eq!(numero_del_chat("120000000000000001@g.us"), None);
        assert_eq!(numero_del_chat("importado:abc"), None);
        assert!(cabe(10, None));
        assert!(cabe(10, Some(MARGEN_DISCO + 10)));
        assert!(!cabe(10, Some(MARGEN_DISCO + 9)));
        assert!(libre(Path::new(".")).is_some_and(|l| l > 0) || cfg!(not(windows)));
    }
}
