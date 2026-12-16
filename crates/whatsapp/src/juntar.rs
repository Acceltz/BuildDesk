//! Juntar sin repetir los mensajes que llegan por caminos distintos (paso 4.6c; lo usan también 4.6b y 4.6d).
//!
//! Un mensaje puede llegar por el motor (en vivo o con el historial del celular), por una exportación del chat o por
//! el celular conectado por cable. Cada uno se guarda una sola vez en `wa_mensajes` (con `origen`, por dónde llegó
//! primero) y cada camino deja en `wa_juntados` la clave con que lo entregó. Así:
//!
//! - Lo que ya entregó un camino con esa misma clave no se vuelve a guardar (importar dos veces no repite nada).
//! - Lo que trae otro camino se empareja con lo que ya estaba (ver [`juntar`]): la exportación no trae el id de
//!   WhatsApp ni los segundos, así que se compara por chat, quién (propio o de otro), minuto y texto.
//! - Si el motor trae después un mensaje que ya había llegado por la exportación, lo toma ([`adoptar`]): le pone su
//!   id de WhatsApp y su hora exacta en vez de guardarlo otra vez.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, TimeDelta, Utc};
use nucleo::base::ahora;
use sqlx::{SqliteConnection, SqlitePool};

use crate::exportado::limpiar;
use crate::sincronizar::iso;
use crate::{Mensaje, Resultado};

/// Por dónde llegó un mensaje que no es del motor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origen {
    Exportacion,
    Cable,
    /// El conector viejo (paso 4.5h): lo que le faltaba al Tablero, traído una sola vez.
    Conector,
}

impl Origen {
    /// Como queda en `wa_juntados.origen`.
    pub fn como_texto(self) -> &'static str {
        match self {
            Origen::Exportacion => "exportacion",
            Origen::Cable => "cable",
            Origen::Conector => "conector",
        }
    }

    /// Como queda en `wa_mensajes.origen`: lo del conector viejo, como todo lo que trajo antes, es «motor» (tiene su
    /// id de WhatsApp de verdad; migraciones 0019 y 0022).
    fn del_mensaje(self) -> &'static str {
        match self {
            Origen::Conector => "motor",
            otro => otro.como_texto(),
        }
    }
}

/// Un archivo ya puesto en la carpeta de datos (`whatsapp\medios\…`), listo para ligarlo a su mensaje.
#[derive(Debug, Clone, PartialEq)]
pub struct Guardado {
    pub nombre: String,
    pub ruta: String,
    pub huella: String,
    pub tamano: i64,
}

/// Un mensaje que trae un camino que no es el motor.
#[derive(Debug, Clone, PartialEq)]
pub struct Entrante {
    /// Única dentro del chat y del camino, y la misma cada vez que el camino entrega ese mensaje.
    pub clave: String,
    /// El id de WhatsApp, si el camino lo sabe (el celular por cable): se empareja exacto.
    pub id_whatsapp: Option<String>,
    pub fecha: DateTime<Utc>,
    /// Si la hora trae segundos (si no, es el comienzo del minuto).
    pub con_segundos: bool,
    pub mio: bool,
    /// El número (solo cifras) o, si no se sabe, el nombre con que viene.
    pub remitente: String,
    pub remitente_nombre: Option<String>,
    /// `remitente` es un número de verdad.
    pub conocido: bool,
    pub texto: String,
    /// texto, image, video, audio, document, sticker o «medio» (archivo omitido sin tipo).
    pub tipo: String,
    /// «<Se editó este mensaje.>»: la exportación dice que se editó, pero no cuándo ni qué decía antes. Un mensaje
    /// nuevo queda con `wa_mensajes.editado` = su propia hora (así se sabe que no se conoce la hora de la edición).
    pub editado: bool,
    pub archivo: Option<Guardado>,
}

/// Lo que pasó al juntar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct Resumen {
    /// Guardados por primera vez.
    pub nuevos: usize,
    /// Ya los había entregado este mismo camino (importados antes).
    pub ya_estaban: usize,
    /// Ya estaban por otro camino (el motor u otra exportación): no se repiten.
    pub juntados: usize,
    /// Archivos ligados a su mensaje (nuevos o que le faltaban a uno que ya estaba).
    pub archivos: usize,
    /// Cuánto se corrió la hora para que coincidiera con lo que ya estaba (el celular en otra zona horaria).
    pub zona_minutos: i64,
}

/// Mensajes que se juntan por tanda, cada tanda en su propia transacción (así el servicio no espera mucho).
const TANDA: usize = 500;
/// Segundos entre dos mensajes seguidos para poder cortar ahí la tanda: ninguna regla mira tan lejos (un minuto
/// antes y dos después, o 90 segundos con segundos), así que una tanda no toca lo de la otra.
const HUECO: i64 = 181;

/// Las tandas: de al menos `TANDA` mensajes, cortadas donde hay un hueco; si no aparece ninguno, a las `2 × TANDA`
/// (cortada «forzada»).
fn tandas(e: &[Entrante]) -> Vec<(&[Entrante], bool)> {
    let mut v = Vec::new();
    let mut inicio = 0;
    for i in 1..e.len() {
        let n = i - inicio;
        let hueco = (e[i].fecha - e[i - 1].fecha).num_seconds() >= HUECO;
        if (n >= TANDA && hueco) || n >= 2 * TANDA {
            v.push((&e[inicio..i], !hueco));
            inicio = i;
        }
    }
    if inicio < e.len() {
        v.push((&e[inicio..], false));
    }
    v
}

fn de_iso(t: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(t).map_or(DateTime::UNIX_EPOCH, |f| f.with_timezone(&Utc))
}

/// El texto para comparar: sin marcas invisibles ni espacios de más.
pub fn comparable(t: &str) -> String {
    limpiar(t).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// ¿La hora `f` (exacta, del motor) cae en la hora `t` que trae el otro camino? Sin segundos, `t` es el comienzo
/// del minuto; se deja un minuto de holgura a cada lado por relojes y redondeos.
fn cerca(t: DateTime<Utc>, con_segundos: bool, f: DateTime<Utc>) -> bool {
    let d = (f - t).num_seconds();
    if con_segundos {
        d.abs() <= 90
    } else {
        (-60..120).contains(&d)
    }
}

/// Un mensaje que ya está en el chat.
#[derive(Debug, Clone, sqlx::FromRow)]
struct Existente {
    id: String,
    canal_id: String,
    fecha: String,
    mio: bool,
    remitente: String,
    remitente_nombre: Option<String>,
    texto: String,
    tipo: String,
    /// Su archivo: id del adjunto y si ya está en la carpeta.
    adjunto: Option<String>,
    bajado: bool,
}

async fn existentes(
    con: &mut SqliteConnection,
    chat_id: &str,
    desde: DateTime<Utc>,
    hasta: DateTime<Utc>,
) -> Resultado<Vec<Existente>> {
    Ok(sqlx::query_as(
        "SELECT m.id, m.canal_id, m.fecha, m.mio, m.remitente, m.remitente_nombre, m.texto, m.tipo,
                (SELECT a.id FROM wa_adjuntos a WHERE a.mensaje_id = m.id LIMIT 1) AS adjunto,
                EXISTS (SELECT 1 FROM wa_adjuntos a WHERE a.mensaje_id = m.id AND a.huella IS NOT NULL) AS bajado
         FROM wa_mensajes m WHERE m.chat_id = ? AND m.fecha >= ? AND m.fecha <= ? ORDER BY m.fecha",
    )
    .bind(chat_id)
    .bind(iso(desde))
    .bind(iso(hasta))
    .fetch_all(con)
    .await?)
}

/// ¿Es el mismo mensaje por su contenido? Mismo lado (propio o de otro) y mismo texto; un archivo con un archivo
/// (el texto de la exportación puede venir vacío: Android no guarda la descripción de lo omitido).
fn mismo_contenido(e: &Entrante, x: &Existente) -> bool {
    if e.mio != x.mio {
        return false;
    }
    let (a, b) = (comparable(&e.texto), comparable(&x.texto));
    if e.tipo == "texto" || x.tipo == "texto" {
        return e.tipo == x.tipo && !a.is_empty() && a == b;
    }
    let tipo_igual =
        e.tipo == "medio" || e.tipo == x.tipo || (e.tipo == "video" && x.tipo == "image");
    tipo_igual && (a.is_empty() || a == b)
}

/// ¿Puede ser de la misma persona? En un chat de una persona, todo lo que no es propio es de ella; en un grupo, el
/// mismo número o el mismo nombre.
fn misma_persona(e: &Entrante, x: &Existente, grupo: bool) -> bool {
    if e.mio != x.mio {
        return false;
    }
    if e.mio || !grupo {
        return true;
    }
    (e.conocido && e.remitente == x.remitente)
        || x.remitente_nombre
            .as_deref()
            .zip(e.remitente_nombre.as_deref())
            .is_some_and(|(a, b)| a.trim().eq_ignore_ascii_case(b.trim()))
}

/// Paso 4.6d: dos mensajes con su id de WhatsApp (el del celular y el del motor) son el mismo solo si el id es el
/// mismo (regla 2); por contenido (reglas 3 y 4) solo se empareja con lo que llegó sin id (una exportación, con
/// «:» en `canal_id`). Así dos «ok» del mismo minuto nunca se vuelven uno.
fn sin_otro_id(e: &Entrante, x: &Existente) -> bool {
    e.id_whatsapp.is_none() || x.canal_id.contains(':')
}

/// Un número de WhatsApp (solo cifras), no un nombre.
fn es_numero(t: &str) -> bool {
    !t.is_empty() && t.chars().all(|c| c.is_ascii_digit())
}

/// En un grupo, dos mensajes de otros con números distintos son de personas distintas. (En un chat de una persona
/// no se mira: el motor puede traer su número interno «lid» en vez del de teléfono.)
fn otro_numero(grupo: bool, mio: bool, a: &str, b: &str) -> bool {
    grupo && !mio && es_numero(a) && es_numero(b) && a != b
}

/// La hora de lo que trae el otro camino, como la compararía con la del motor (mitad del minuto si no hay segundos).
fn medio_minuto(e: &Entrante) -> DateTime<Utc> {
    if e.con_segundos {
        e.fecha
    } else {
        e.fecha + TimeDelta::seconds(30)
    }
}

/// Si el celular estaba en otra zona horaria que este PC, todo queda corrido unas horas: se mira cuánto corre la hora
/// de los mensajes con el mismo texto (de 15 en 15 minutos, hasta 14 horas) y se toma lo que más se repite, solo si
/// lo hacen al menos dos mensajes y más que sin correr nada.
fn zona(entrantes: &[Entrante], ya: &[Existente]) -> i64 {
    let mut por_texto: HashMap<String, Vec<&Existente>> = HashMap::new();
    for x in ya {
        let t = comparable(&x.texto);
        if t.chars().count() >= 4 {
            por_texto.entry(t).or_default().push(x);
        }
    }
    let mut cuantos: HashMap<String, usize> = HashMap::new();
    for e in entrantes {
        *cuantos.entry(comparable(&e.texto)).or_default() += 1;
    }
    let mut votos: HashMap<i64, usize> = HashMap::new();
    for e in entrantes {
        let t = comparable(&e.texto);
        if t.chars().count() < 4 || cuantos[&t] > 1 {
            continue;
        }
        for x in por_texto.get(&t).into_iter().flatten() {
            if x.mio != e.mio {
                continue;
            }
            let d = (de_iso(&x.fecha) - medio_minuto(e)).num_seconds();
            let cuartos = (d as f64 / 900.0).round() as i64;
            if cuartos.abs() <= 14 * 4 {
                *votos.entry(cuartos * 15).or_default() += 1;
            }
        }
    }
    let cero = votos.get(&0).copied().unwrap_or(0);
    votos
        .into_iter()
        .filter(|(m, v)| *m != 0 && *v >= 2 && *v > cero)
        .max_by_key(|(m, v)| (*v, -m.abs()))
        .map_or(0, |(m, _)| m)
}

/// Junta los mensajes que trae `origen` en el chat `chat_id` (id de `wa_chats`), sin repetir nada: lo que ya entregó
/// este camino se salta, lo que ya estaba por otro camino se anota como juntado, y solo lo demás se guarda.
///
/// Cómo se empareja (decisión del paso 4.6c), en este orden:
/// 1. Misma clave de este camino: ya estaba.
/// 2. Mismo id de WhatsApp (si el camino lo trae).
/// 3. Mismo lado (propio o de otro), mismo minuto (con un minuto de holgura) y mismo texto (o archivo con archivo).
/// 4. Un mensaje editado o con el texto distinto (menciones, descripciones): si en ese minuto hay uno solo de esa
///    persona en cada lado, son el mismo.
///
/// Antes se corrige la zona horaria si hace falta ([`zona`]). Si un mensaje que ya estaba no tiene su archivo y este
/// camino lo trae, se le pone.
pub async fn juntar(
    pool: &SqlitePool,
    org: &str,
    chat_id: &str,
    origen: Origen,
    mut entrantes: Vec<Entrante>,
) -> Resultado<Resumen> {
    let mut resumen = Resumen::default();
    if entrantes.is_empty() {
        return Ok(resumen);
    }
    entrantes.sort_by_key(|e| e.fecha);
    let grupo: bool =
        sqlx::query_scalar("SELECT es_grupo FROM wa_chats WHERE id = ? AND organizacion_id = ?")
            .bind(chat_id)
            .bind(org)
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| crate::Error::Datos("ese chat no existe".into()))?;

    // 1. La zona horaria, y los nombres que ya se saben por mensajes iguales (solo lectura).
    let margen = TimeDelta::hours(15);
    let (primero, ultimo) = (entrantes[0].fecha, entrantes[entrantes.len() - 1].fecha);
    let antes = existentes(
        &mut *pool.acquire().await?,
        chat_id,
        primero - margen,
        ultimo + margen,
    )
    .await?;
    resumen.zona_minutos = zona(&entrantes, &antes);
    if resumen.zona_minutos != 0 {
        for e in &mut entrantes {
            e.fecha += TimeDelta::minutes(resumen.zona_minutos);
        }
    }
    if grupo {
        aprender_nombres(&mut entrantes, &antes);
    }

    // 2. Por tandas, cada una en su transacción: lo que llegó por el motor mientras tanto también se ve.
    let mut usados: HashSet<String> = HashSet::new();
    // Cuántos de cada persona hay en cada minuto (para la regla 4).
    let mut por_minuto: HashMap<(bool, String, i64), usize> = HashMap::new();
    for e in &entrantes {
        *por_minuto.entry(llave_minuto(e)).or_default() += 1;
    }
    for (tanda, forzada) in tandas(&entrantes) {
        let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
        // Si la tanda se cortó sin un hueco, la regla 4 no toma lo que viene después de su último minuto: eso le toca
        // a la tanda siguiente (si no, un mensaje que el motor no tiene se llevaría la pareja del siguiente).
        let limite = forzada.then(|| tanda[tanda.len() - 1].fecha + TimeDelta::minutes(1));
        let desde = tanda[0].fecha - TimeDelta::minutes(3);
        let hasta = tanda[tanda.len() - 1].fecha + TimeDelta::minutes(3);
        let ya = existentes(&mut tx, chat_id, desde, hasta).await?;
        // Lo importado no avisa como «mensaje nuevo» de un chat vigilado: lo de antes de esta tanda sí, si faltaba.
        let tope: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(rowid), 0) FROM wa_mensajes")
            .fetch_one(&mut *tx)
            .await?;
        // Primera vuelta: lo que ya entregó este camino (1), el mismo id (2) y el mismo contenido (3), para toda la
        // tanda. La regla 4 va después, con lo que quedó libre: así no se lleva la pareja de un mensaje que viene
        // un minuto más tarde con el mismo texto.
        let mut parejas: Vec<Option<Pareja>> = Vec::with_capacity(tanda.len());
        for e in tanda {
            let previo: Option<String> = sqlx::query_scalar(
                "SELECT mensaje_id FROM wa_juntados WHERE chat_id = ? AND origen = ? AND clave = ?",
            )
            .bind(chat_id)
            .bind(origen.como_texto())
            .bind(&e.clave)
            .fetch_optional(&mut *tx)
            .await?;
            if let Some(id) = previo {
                usados.insert(id.clone());
                parejas.push(Some(Pareja::Previo(id)));
                continue;
            }
            let k = e
                .id_whatsapp
                .as_ref()
                .and_then(|id| {
                    ya.iter()
                        .position(|x| !usados.contains(&x.id) && &x.canal_id == id)
                })
                .or_else(|| {
                    ya.iter()
                        .enumerate()
                        .filter(|(_, x)| {
                            !usados.contains(&x.id)
                                && sin_otro_id(e, x)
                                && cerca(e.fecha, e.con_segundos, de_iso(&x.fecha))
                                && mismo_contenido(e, x)
                                && !(e.conocido
                                    && otro_numero(grupo, e.mio, &e.remitente, &x.remitente))
                        })
                        .min_by_key(|(_, x)| preferencia(e, x, grupo))
                        .map(|(k, _)| k)
                });
            if let Some(k) = k {
                usados.insert(ya[k].id.clone());
            }
            parejas.push(k.map(Pareja::Juntado));
        }
        // Segunda vuelta, regla 4: un mensaje editado o con el texto distinto (menciones), si en ese minuto hay uno
        // solo de esa persona en cada lado.
        for (e, pareja) in tanda.iter().zip(parejas.iter_mut()) {
            if pareja.is_some() || por_minuto[&llave_minuto(e)] != 1 {
                continue;
            }
            let mut otros = ya.iter().enumerate().filter(|(_, x)| {
                !usados.contains(&x.id)
                    && sin_otro_id(e, x)
                    && limite.is_none_or(|l| de_iso(&x.fecha) < l)
                    && cerca(e.fecha, e.con_segundos, de_iso(&x.fecha))
                    && misma_persona(e, x, grupo)
                    && (x.tipo == "texto") == (e.tipo == "texto")
            });
            let unico = match (otros.next(), otros.next()) {
                (Some((k, _)), None) => Some(k),
                _ => None,
            };
            if let Some(k) = unico {
                usados.insert(ya[k].id.clone());
                *pareja = Some(Pareja::Juntado(k));
            }
        }
        // Y se guarda.
        for (e, pareja) in tanda.iter().zip(parejas) {
            let mensaje_id = match pareja {
                Some(Pareja::Previo(id)) => {
                    resumen.ya_estaban += 1;
                    if let Some(x) = ya.iter().find(|x| x.id == id) {
                        resumen.archivos += completar(&mut tx, org, x, e).await?;
                    }
                    id
                }
                Some(Pareja::Juntado(k)) => {
                    resumen.juntados += 1;
                    resumen.archivos += completar(&mut tx, org, &ya[k], e).await?;
                    ya[k].id.clone()
                }
                None => {
                    let id = guardar(&mut tx, org, chat_id, origen, e).await?;
                    resumen.nuevos += 1;
                    resumen.archivos += usize::from(e.archivo.is_some());
                    id
                }
            };
            usados.insert(mensaje_id.clone());
            sqlx::query(
                "INSERT OR IGNORE INTO wa_juntados (organizacion_id, chat_id, origen, clave, mensaje_id, creado)
                 VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(org)
            .bind(chat_id)
            .bind(origen.como_texto())
            .bind(&e.clave)
            .bind(&mensaje_id)
            .bind(ahora())
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "UPDATE wa_chats SET ultimo_mensaje = MAX(COALESCE(ultimo_mensaje, ''), ?) WHERE id = ?",
        )
        .bind(iso(tanda[tanda.len() - 1].fecha))
        .bind(chat_id)
        .execute(&mut *tx)
        .await?;
        // Si en este chat no había nada de otro por avisar hasta antes de esta tanda, lo de la tanda queda como ya
        // avisado (lo que llegue después por el motor avisa como siempre).
        sqlx::query(
            "UPDATE wa_chats SET avisado_hasta = (SELECT COALESCE(MAX(rowid), 0) FROM wa_mensajes)
             WHERE id = ?1 AND vigilado = 1 AND avisado_hasta IS NOT NULL AND NOT EXISTS (
                 SELECT 1 FROM wa_mensajes m WHERE m.chat_id = ?1 AND m.mio = 0
                     AND m.rowid > wa_chats.avisado_hasta AND m.rowid <= ?2)",
        )
        .bind(chat_id)
        .bind(tope)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
    }
    Ok(resumen)
}

/// Con qué quedó emparejado un mensaje de la tanda.
enum Pareja {
    /// Ya lo había entregado este camino (regla 1): el id del mensaje.
    Previo(String),
    /// Ya estaba por otro camino: su lugar en `ya`.
    Juntado(usize),
}

/// Entre varios que coinciden por contenido (regla 3), cuál se toma: primero el de la misma persona; sin segundos,
/// después lo que cae dentro del mismo minuto y en orden de hora (varias fotos sin descripción en un minuto quedan
/// cada una en su mensaje, en el orden en que se mandaron); con segundos, el más cercano.
fn preferencia(e: &Entrante, x: &Existente, grupo: bool) -> (bool, bool, i64) {
    let f = de_iso(&x.fecha);
    let otra = !misma_persona(e, x, grupo);
    if e.con_segundos {
        return (otra, false, (f - e.fecha).num_seconds().abs());
    }
    let dentro = e.fecha <= f && f < e.fecha + TimeDelta::minutes(1);
    if dentro {
        (otra, false, f.timestamp())
    } else {
        (otra, true, (f - medio_minuto(e)).num_seconds().abs())
    }
}

fn llave_minuto(e: &Entrante) -> (bool, String, i64) {
    (
        e.mio,
        e.remitente.clone(),
        e.fecha.timestamp().div_euclid(60),
    )
}

/// En un grupo, el nombre con que el usuario tiene guardado a alguien se vuelve su número cuando un mensaje con el
/// mismo texto y minuto ya llegó por el motor (siempre el mismo número para ese nombre).
fn aprender_nombres(entrantes: &mut [Entrante], ya: &[Existente]) {
    let mut por_texto: HashMap<String, Vec<&Existente>> = HashMap::new();
    for x in ya.iter().filter(|x| !x.mio && x.tipo == "texto") {
        if x.remitente.chars().all(|c| c.is_ascii_digit()) {
            por_texto.entry(comparable(&x.texto)).or_default().push(x);
        }
    }
    let mut numeros: HashMap<String, HashSet<String>> = HashMap::new();
    for e in entrantes
        .iter()
        .filter(|e| !e.mio && !e.conocido && e.tipo == "texto")
    {
        for x in por_texto.get(&comparable(&e.texto)).into_iter().flatten() {
            if cerca(e.fecha, e.con_segundos, de_iso(&x.fecha)) && mismo_contenido(e, x) {
                numeros
                    .entry(e.remitente.clone())
                    .or_default()
                    .insert(x.remitente.clone());
            }
        }
    }
    for e in entrantes.iter_mut().filter(|e| !e.mio && !e.conocido) {
        if let Some(uno) = numeros.get(&e.remitente).filter(|n| n.len() == 1) {
            e.remitente = uno.iter().next().cloned().unwrap_or_default();
            e.conocido = true;
        }
    }
}

/// Guarda un mensaje nuevo (y su archivo, ya puesto en la carpeta). Devuelve su id.
async fn guardar(
    con: &mut SqliteConnection,
    org: &str,
    chat_id: &str,
    origen: Origen,
    e: &Entrante,
) -> Resultado<String> {
    let id = uuid::Uuid::new_v4().to_string();
    let canal_id = e
        .id_whatsapp
        .clone()
        .unwrap_or_else(|| format!("{}:{}", origen.como_texto(), e.clave));
    sqlx::query(
        "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio, fecha,
             texto, tipo, creado, origen, editado)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(org)
    .bind(chat_id)
    .bind(canal_id)
    .bind(&e.remitente)
    .bind(&e.remitente_nombre)
    .bind(e.mio)
    .bind(iso(e.fecha))
    .bind(&e.texto)
    .bind(&e.tipo)
    .bind(ahora())
    .bind(origen.del_mensaje())
    .bind(e.editado.then(|| iso(e.fecha)))
    .execute(&mut *con)
    .await?;
    if let Some(a) = &e.archivo {
        poner_adjunto(con, org, &id, a, &e.tipo).await?;
    }
    Ok(id)
}

async fn poner_adjunto(
    con: &mut SqliteConnection,
    org: &str,
    mensaje_id: &str,
    a: &Guardado,
    tipo: &str,
) -> Resultado<()> {
    sqlx::query(
        "INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, tamano, ruta, huella, intentos,
             a_pedido, huella_canal)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1, 0, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(org)
    .bind(mensaje_id)
    .bind(&a.nombre)
    .bind(if tipo == "medio" { "document" } else { tipo })
    .bind(a.tamano)
    .bind(&a.ruta)
    .bind(&a.huella)
    .bind(&a.huella)
    .execute(&mut *con)
    .await?;
    Ok(())
}

/// Si el mensaje que ya estaba no tiene su archivo (o no se pudo bajar) y este camino lo trae, se lo pone. Devuelve
/// 1 si se puso.
async fn completar(
    con: &mut SqliteConnection,
    org: &str,
    x: &Existente,
    e: &Entrante,
) -> Resultado<usize> {
    let Some(a) = &e.archivo else {
        return Ok(0);
    };
    if x.bajado {
        return Ok(0);
    }
    // Lo que estaba vino de una exportación «sin archivos» («<Multimedia omitido>», sin tipo): ahora se sabe cuál es
    // (así la foto se ve como foto y el audio se puede pasar a texto).
    let mut tipo = x.tipo.as_str();
    if tipo == "medio" && e.tipo != "medio" {
        sqlx::query("UPDATE wa_mensajes SET tipo = ? WHERE id = ? AND tipo = 'medio'")
            .bind(&e.tipo)
            .bind(&x.id)
            .execute(&mut *con)
            .await?;
        tipo = &e.tipo;
    }
    match &x.adjunto {
        // Un archivo que no se pudo bajar (o vencido en WhatsApp): queda el de la exportación.
        Some(adjunto) => {
            sqlx::query(
                "UPDATE wa_adjuntos SET huella = ?, tamano = ?, ruta = ?, error = NULL, a_pedido = 0, proximo = NULL
                 WHERE id = ? AND huella IS NULL",
            )
            .bind(&a.huella)
            .bind(a.tamano)
            .bind(&a.ruta)
            .bind(adjunto)
            .execute(&mut *con)
            .await?;
        }
        None => poner_adjunto(con, org, &x.id, a, tipo).await?,
    }
    Ok(1)
}

/// Paso 4.6c, el otro sentido: llega por el motor un mensaje que ya estaba porque se importó antes (de una
/// exportación o del celular por cable). En vez de guardarlo otra vez, el que estaba toma su id de WhatsApp, su
/// hora exacta, su número y lo que le faltaba (el tipo de un «<Multimedia omitido>», la descripción que Android no
/// exporta), y queda anotado que también vino por el motor. Devuelve el id del que estaba y si ya tiene archivo. Se
/// llama dentro de la transacción de `sincronizar`, antes de guardar.
pub async fn adoptar(
    con: &mut SqliteConnection,
    chat_id: &str,
    m: &Mensaje,
) -> Resultado<Option<(String, bool)>> {
    let Some(x) = adoptable(con, chat_id, m).await? else {
        return Ok(None);
    };
    sqlx::query(
        "UPDATE wa_mensajes SET canal_id = ?, fecha = ?, remitente = ?,
             remitente_nombre = COALESCE(?, remitente_nombre), citado = COALESCE(?, citado),
             tipo = CASE WHEN tipo = 'medio' THEN ? ELSE tipo END,
             texto = CASE WHEN texto = '' THEN ? ELSE texto END
         WHERE id = ?",
    )
    .bind(&m.id)
    .bind(iso(m.fecha))
    .bind(&m.remitente)
    .bind(&m.remitente_nombre)
    .bind(&m.citado)
    .bind(tipo_del_motor(m))
    .bind(&m.texto)
    .bind(&x.id)
    .execute(&mut *con)
    .await?;
    if x.texto.is_empty() && !m.texto.is_empty() {
        // El buscador se llena al guardar: la descripción que llega ahora también se busca (con lo que dice el
        // audio, si ya se pasó a texto; la fila se encuentra por `busqueda_filas`, sin recorrer el buscador).
        sqlx::query(
            "UPDATE busqueda SET texto = (SELECT TRIM(COALESCE(m.texto, '') || ' ' || COALESCE(m.transcripcion, ''))
                                          FROM wa_mensajes m WHERE m.id = ?1)
             WHERE rowid IN (SELECT fila FROM busqueda_filas WHERE tipo = 'wa' AND objeto_id = ?1)",
        )
            .bind(&x.id)
            .execute(&mut *con)
            .await?;
    }
    sqlx::query(
        "INSERT OR IGNORE INTO wa_juntados (organizacion_id, chat_id, origen, clave, mensaje_id, creado)
         SELECT organizacion_id, chat_id, 'motor', ?, id, ? FROM wa_mensajes WHERE id = ?",
    )
    .bind(&m.id)
    .bind(ahora())
    .bind(&x.id)
    .execute(&mut *con)
    .await?;
    Ok(Some((x.id, x.adjunto.is_some())))
}

/// ¿Lo que trae el motor ya está importado y con su archivo? (así no se baja otra vez). Solo lee.
pub(crate) async fn importado_con_archivo(
    con: &mut SqliteConnection,
    chat_id: &str,
    m: &Mensaje,
) -> Resultado<bool> {
    Ok(adoptable(con, chat_id, m)
        .await?
        .is_some_and(|x| x.adjunto.is_some()))
}

fn tipo_del_motor(m: &Mensaje) -> &str {
    m.medio.as_ref().map_or("texto", |x| x.tipo.as_str())
}

/// El mensaje importado que es este del motor, si hay uno: del mismo lado, de la misma persona (en un grupo, si lo
/// importado ya tiene número, el mismo), con el mismo contenido (comparado como en [`juntar`]: lo importado es lo que
/// puede venir sin tipo o sin descripción) y, entre varios, el más cercano en hora y en el orden en que se importó.
/// Una mención («@Juan Pérez» en la exportación, «@57300…» en el motor) cuenta si es el único candidato.
async fn adoptable(
    con: &mut SqliteConnection,
    chat_id: &str,
    m: &Mensaje,
) -> Resultado<Option<Existente>> {
    // Lo importado guarda el comienzo del minuto: puede estar hasta dos minutos antes y uno después.
    let candidatos: Vec<Existente> = sqlx::query_as(
        "SELECT m.id, m.canal_id, m.fecha, m.mio, m.remitente, m.remitente_nombre, m.texto, m.tipo,
                (SELECT a.id FROM wa_adjuntos a WHERE a.mensaje_id = m.id LIMIT 1) AS adjunto,
                EXISTS (SELECT 1 FROM wa_adjuntos a WHERE a.mensaje_id = m.id AND a.huella IS NOT NULL) AS bajado
         FROM wa_mensajes m
         WHERE m.chat_id = ? AND m.mio = ? AND m.fecha >= ? AND m.fecha <= ? AND INSTR(m.canal_id, ':') > 0
         ORDER BY m.fecha, m.rowid",
    )
    .bind(chat_id)
    .bind(m.mio)
    .bind(iso(m.fecha - TimeDelta::seconds(120)))
    .bind(iso(m.fecha + TimeDelta::seconds(60)))
    .fetch_all(&mut *con)
    .await?;
    if candidatos.is_empty() {
        return Ok(None);
    }
    let grupo: bool = sqlx::query_scalar("SELECT es_grupo FROM wa_chats WHERE id = ?")
        .bind(chat_id)
        .fetch_optional(&mut *con)
        .await?
        .unwrap_or(false);
    let motor = Existente {
        id: m.id.clone(),
        canal_id: m.id.clone(),
        fecha: iso(m.fecha),
        mio: m.mio,
        remitente: m.remitente.clone(),
        remitente_nombre: m.remitente_nombre.clone(),
        texto: m.texto.clone(),
        tipo: tipo_del_motor(m).to_string(),
        adjunto: None,
        bajado: false,
    };
    let mut posibles: Vec<(Existente, Entrante, Quien)> = Vec::new();
    for x in candidatos {
        let quien = quien_es(con, chat_id, grupo, &x, m).await?;
        if quien == Quien::Otra {
            continue;
        }
        let como_entrante = Entrante {
            clave: String::new(),
            id_whatsapp: None,
            fecha: de_iso(&x.fecha),
            con_segundos: de_iso(&x.fecha).timestamp() % 60 != 0,
            mio: x.mio,
            remitente: x.remitente.clone(),
            remitente_nombre: x.remitente_nombre.clone(),
            conocido: es_numero(&x.remitente),
            texto: x.texto.clone(),
            tipo: x.tipo.clone(),
            editado: false,
            archivo: None,
        };
        posibles.push((x, como_entrante, quien));
    }
    let cercania = |e: &Entrante| (medio_minuto(e) - m.fecha).num_seconds().abs();
    let iguales: Vec<&(Existente, Entrante, Quien)> = posibles
        .iter()
        .filter(|(_, e, _)| mismo_contenido(e, &motor))
        .collect();
    if let Some(x) = escoger(&iguales, &cercania) {
        return Ok(Some(x));
    }
    // Una mención: solo si es el único mensaje con mención de esa persona en esos minutos.
    if motor.tipo != "texto" || !m.texto.contains('@') {
        return Ok(None);
    }
    let con_mencion: Vec<&(Existente, Entrante, Quien)> = posibles
        .iter()
        .filter(|(x, _, _)| {
            x.tipo == "texto" && x.texto.contains('@') && sin_menciones_en_orden(&m.texto, &x.texto)
        })
        .collect();
    let mut misma: Vec<&&(Existente, Entrante, Quien)> = con_mencion
        .iter()
        .filter(|(_, _, q)| *q == Quien::Misma)
        .collect();
    if misma.is_empty() {
        misma = con_mencion.iter().collect();
    }
    Ok(match misma.as_slice() {
        [(x, _, _)] => Some(x.clone()),
        _ => None,
    })
}

/// Si lo importado es de quien envió lo del motor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quien {
    /// La misma persona (o no hace falta mirar: lo propio, o un chat de una persona).
    Misma,
    /// No se sabe: lo importado trae un nombre que no se ha visto con ningún número.
    NoSe,
    /// Otra persona: otro número, o un nombre que ya se sabe de otro número.
    Otra,
}

/// En un grupo: el número; si lo importado trae un nombre, lo que se sabe de ese nombre en el chat y en Personas, o
/// que sea el mismo nombre con que llega lo del motor.
async fn quien_es(
    con: &mut SqliteConnection,
    chat_id: &str,
    grupo: bool,
    x: &Existente,
    m: &Mensaje,
) -> Resultado<Quien> {
    if !grupo || m.mio {
        return Ok(Quien::Misma);
    }
    if es_numero(&x.remitente) {
        return Ok(if !es_numero(&m.remitente) {
            Quien::NoSe
        } else if x.remitente == m.remitente {
            Quien::Misma
        } else {
            Quien::Otra
        });
    }
    let nombre = x.remitente_nombre.as_deref().unwrap_or(&x.remitente);
    let (misma, otra): (bool, bool) = sqlx::query_as(
        "SELECT
             LOWER(TRIM(?3)) = LOWER(TRIM(COALESCE(?4, '')))
             OR EXISTS (SELECT 1 FROM wa_mensajes WHERE chat_id = ?1 AND remitente = ?2
                        AND LOWER(TRIM(remitente_nombre)) = LOWER(TRIM(?3)))
             OR EXISTS (SELECT 1 FROM personas p JOIN persona_contactos c ON c.persona_id = p.id
                        WHERE p.organizacion_id = (SELECT organizacion_id FROM wa_chats WHERE id = ?1)
                          AND c.tipo = 'wa' AND c.valor = ?2 AND LOWER(TRIM(p.nombre)) = LOWER(TRIM(?3))),
             EXISTS (SELECT 1 FROM wa_mensajes WHERE chat_id = ?1 AND mio = 0 AND remitente GLOB '[0-9]*'
                        AND remitente <> ?2 AND LOWER(TRIM(remitente_nombre)) = LOWER(TRIM(?3)))
             OR EXISTS (SELECT 1 FROM personas p JOIN persona_contactos c ON c.persona_id = p.id
                        WHERE p.organizacion_id = (SELECT organizacion_id FROM wa_chats WHERE id = ?1)
                          AND c.tipo = 'wa' AND c.valor <> ?2 AND LOWER(TRIM(p.nombre)) = LOWER(TRIM(?3)))",
    )
    .bind(chat_id)
    .bind(&m.remitente)
    .bind(nombre)
    .bind(&m.remitente_nombre)
    .fetch_one(&mut *con)
    .await?;
    Ok(if misma {
        Quien::Misma
    } else if otra {
        Quien::Otra
    } else {
        Quien::NoSe
    })
}

/// Entre los importados que coinciden: los de la misma persona, el más cercano. Si solo hay de los que no se sabe,
/// el más cercano solo si todos son del mismo nombre; con nombres distintos no se puede saber cuál es, y mejor queda
/// repetido que con el autor cambiado.
fn escoger(
    candidatos: &[&(Existente, Entrante, Quien)],
    cercania: &impl Fn(&Entrante) -> i64,
) -> Option<Existente> {
    let mas_cerca = |lista: Vec<&&(Existente, Entrante, Quien)>| {
        lista
            .into_iter()
            .min_by_key(|(_, e, _)| cercania(e))
            .map(|(x, _, _)| x.clone())
    };
    let misma: Vec<_> = candidatos
        .iter()
        .filter(|(_, _, q)| *q == Quien::Misma)
        .collect();
    if !misma.is_empty() {
        return mas_cerca(misma);
    }
    let no_se: Vec<_> = candidatos.iter().collect();
    let nombre = |x: &Existente| {
        x.remitente_nombre
            .as_deref()
            .unwrap_or(&x.remitente)
            .trim()
            .to_lowercase()
    };
    let primero = no_se.first().map(|(x, _, _)| nombre(x))?;
    if no_se.iter().all(|(x, _, _)| nombre(x) == primero) {
        mas_cerca(no_se)
    } else {
        None
    }
}

/// ¿Las palabras de `motor` sin sus menciones («@57300…») salen, en el mismo orden, en `importado`? (ahí la mención
/// trae el nombre, que puede tener varias palabras).
fn sin_menciones_en_orden(motor: &str, importado: &str) -> bool {
    let limpio = |t: &str| {
        comparable(t)
            .to_lowercase()
            .split(' ')
            .filter(|p| !p.starts_with('@') && !p.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let (a, b) = (limpio(motor), limpio(importado));
    let mut resto = b.iter();
    !a.is_empty() && b.len() <= a.len() + 6 && a.iter().all(|p| resto.any(|q| q == p))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn e(texto: &str, segundos: i64) -> Entrante {
        Entrante {
            clave: texto.into(),
            id_whatsapp: None,
            fecha: DateTime::UNIX_EPOCH + TimeDelta::seconds(segundos),
            con_segundos: false,
            mio: false,
            remitente: "Residente".into(),
            remitente_nombre: Some("Residente".into()),
            conocido: false,
            texto: texto.into(),
            tipo: "texto".into(),
            editado: false,
            archivo: None,
        }
    }

    fn x(texto: &str, segundos: i64) -> Existente {
        Existente {
            id: texto.into(),
            canal_id: "ID".into(),
            fecha: iso(DateTime::UNIX_EPOCH + TimeDelta::seconds(segundos)),
            mio: false,
            remitente: "573000000001".into(),
            remitente_nombre: None,
            texto: texto.into(),
            tipo: "texto".into(),
            adjunto: None,
            bajado: false,
        }
    }

    #[test]
    fn la_hora_sin_segundos_cae_en_su_minuto() {
        let t = DateTime::UNIX_EPOCH + TimeDelta::minutes(100);
        assert!(cerca(t, false, t + TimeDelta::seconds(59)));
        assert!(cerca(t, false, t - TimeDelta::seconds(30)));
        assert!(!cerca(t, false, t + TimeDelta::seconds(180)));
        assert!(cerca(t, true, t + TimeDelta::seconds(80)));
    }

    #[test]
    fn la_zona_se_corrige_solo_con_varios_mensajes_que_coinciden() {
        let horas = 3600;
        let entrantes = vec![
            e("Vaciado de la placa", 0),
            e("Llegó el acero", 600),
            e("ok", 700),
        ];
        // Los del motor quedaron 5 horas después (el celular en otra zona que el PC).
        let ya = vec![
            x("Vaciado de la placa", 5 * horas + 20),
            x("Llegó el acero", 5 * horas + 610),
        ];
        assert_eq!(zona(&entrantes, &ya), 300);
        // Uno solo no basta.
        assert_eq!(zona(&entrantes, &ya[..1]), 0);
        // Si la mayoría ya coincide, no se corre nada.
        let ya = vec![
            x("Vaciado de la placa", 20),
            x("Llegó el acero", 610),
            x("Vaciado de la placa", 5 * horas),
        ];
        assert_eq!(zona(&entrantes, &ya), 0);
    }

    #[test]
    fn mismo_contenido_con_marcas_y_archivos() {
        assert!(mismo_contenido(
            &e("Hola\u{200E}  equipo", 0),
            &x("Hola equipo", 0)
        ));
        assert!(!mismo_contenido(&e("Hola", 0), &x("Chao", 0)));
        let mut foto = e("", 0);
        foto.tipo = "medio".into();
        let mut del_motor = x("Foto del vaciado", 0);
        del_motor.tipo = "image".into();
        assert!(
            mismo_contenido(&foto, &del_motor),
            "Android omite la descripción"
        );
        assert!(!mismo_contenido(&foto, &x("", 0)));
    }
}
