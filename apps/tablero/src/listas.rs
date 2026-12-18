//! Paso 4.7d y versión 3.8: lo de las listas que usan a la vez la pantalla (`escritorio::datos::listas`), el conector
//! de Claude (las herramientas del orquestador y las del agente de una lista) y la fila de agentes (que despierta al
//! agente de una lista cuando llegan respuestas). Antes de la 3.8 todo esto vivía en la pantalla; se pasó aquí tal
//! cual para no repetirlo.

use std::collections::BTreeSet;

use anyhow::{Result, bail};
use chrono::{Datelike, Local, NaiveDate};
use nucleo::base::SqlitePool;
use nucleo::dias_habiles::Calendario;
use serde_json::{Map, Value, json};
use sqlx::FromRow;

use crate::asistente::{no_confiable, nombre_seguro};

pub mod documentos;

/// Días hábiles sin respuesta para proponer recordatorio.
pub const DIAS_RECORDATORIO: i64 = 3;
/// Lo más de cosas que se cotizan en una lista «por cosas» (cada una lleva precio y plazo en el cuadro).
pub const MAX_COSAS: usize = 20;
/// Lo de la etiqueta Personal nunca entra a una lista (ni va a Claude).
pub const PERSONAL_NO: &str =
    "Una lista no puede usar la etiqueta Personal: lo personal no pasa por Claude.";

pub fn es_personal(nombre: &str) -> bool {
    nombre
        .trim()
        .eq_ignore_ascii_case(nucleo::etiquetas::PERSONAL)
}

macro_rules! cols_fila {
    () => {
        "id, nombre, contacto, telefonos, correos, origen, datos, dudoso, estado, chat_id, correo_existente, \
         persona_id, whatsapp, camino, camino_propio, mensaje, enviado, respuesta"
    };
}

#[derive(Debug, Clone, FromRow)]
pub struct Fila {
    pub id: String,
    pub nombre: String,
    pub contacto: String,
    pub telefonos: String,
    pub correos: String,
    pub origen: String,
    pub datos: String,
    pub dudoso: Option<String>,
    pub estado: String,
    pub chat_id: Option<String>,
    pub correo_existente: Option<String>,
    pub persona_id: Option<String>,
    pub whatsapp: Option<String>,
    pub camino: Option<String>,
    pub camino_propio: bool,
    pub mensaje: Option<String>,
    pub enviado: Option<String>,
    pub respuesta: Option<String>,
}

pub fn partes(t: &str) -> Vec<String> {
    t.split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(String::from)
        .collect()
}

impl Fila {
    pub fn telefonos(&self) -> Vec<String> {
        partes(&self.telefonos)
    }
    /// El número al que sale su camino «whatsapp» ([`numero_whatsapp`]).
    pub fn numero_whatsapp(&self) -> Option<String> {
        numero_whatsapp(self.whatsapp.as_deref(), &self.telefonos)
    }
    pub fn correos(&self) -> Vec<String> {
        partes(&self.correos)
    }
    pub fn datos(&self) -> Map<String, Value> {
        serde_json::from_str(&self.datos).unwrap_or_default()
    }
}

/// Versión 3.8 (n.º 533): el número al que sale el camino «whatsapp» de una fila, solo dígitos. El que se miró que
/// tiene WhatsApp; si nunca se miró (`whatsapp` sin valor), como mucho un celular de Colombia (12 dígitos que empiezan
/// por 573, la regla con que se mira). Si se miró y no tiene (`Some("")`), o solo hay fijos o números raros, ninguno:
/// nunca se adivina (un fijo «601 234 5678» saldría a Malasia, +60).
pub fn numero_whatsapp(whatsapp: Option<&str>, telefonos: &str) -> Option<String> {
    let digitos = |t: &str| -> String { t.chars().filter(char::is_ascii_digit).collect() };
    match whatsapp {
        Some(w) => Some(digitos(w)).filter(|n| !n.is_empty()),
        None => partes(telefonos)
            .iter()
            .map(|t| digitos(t))
            .find(|t| t.len() == 12 && t.starts_with("573")),
    }
}

/// Minúsculas y sin tildes, para comparar nombres.
pub fn simple(t: &str) -> String {
    t.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            c => c,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------------------------------------------------------------- filas nuevas y juntar repetidas

/// Una fila por guardar (de Claude, de una etiqueta) o una que ya está (con su id).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Nueva {
    pub id: Option<String>,
    pub nombre: String,
    pub contacto: String,
    pub telefonos: Vec<String>,
    pub correos: Vec<String>,
    pub origen: Vec<String>,
    pub datos: Map<String, Value>,
    pub dudoso: Vec<String>,
    pub chat_id: Option<String>,
    pub correo_existente: Option<String>,
    pub cambio: bool,
}

impl From<Fila> for Nueva {
    fn from(f: Fila) -> Self {
        Nueva {
            nombre: f.nombre.clone(),
            contacto: f.contacto.clone(),
            telefonos: f.telefonos(),
            correos: f.correos(),
            origen: partes(&f.origen),
            datos: f.datos(),
            dudoso: f.dudoso.clone().into_iter().collect(),
            chat_id: f.chat_id.clone(),
            correo_existente: f.correo_existente.clone(),
            id: Some(f.id),
            cambio: false,
        }
    }
}

/// Un teléfono como se guarda: solo dígitos; un celular de Colombia (10 dígitos que empiezan por 3) con el 57.
pub fn telefono(t: &str) -> Option<String> {
    let d: String = t.chars().filter(char::is_ascii_digit).collect();
    match d.len() {
        10 if d.starts_with('3') => Some(format!("57{d}")),
        7..=13 => Some(d),
        _ => None,
    }
}

pub fn correo(t: &str) -> Option<String> {
    let c = t
        .trim()
        .trim_matches(|c| "<>.,;:".contains(c))
        .to_lowercase();
    let (antes, despues) = c.split_once('@')?;
    (!antes.is_empty()
        && despues.contains('.')
        && !despues.starts_with('.')
        && !c.contains(char::is_whitespace))
    .then_some(c)
}

pub fn ultimos10(t: &str) -> &str {
    &t[t.len().saturating_sub(10)..]
}

pub fn nit(datos: &Map<String, Value>) -> Option<String> {
    datos
        .iter()
        .find(|(k, _)| simple(k).contains("nit"))
        .and_then(|(_, v)| v.as_str())
        .map(|v| {
            // Sin el dígito de verificación («900.123.456-7»).
            let sin_dv = v.split('-').next().unwrap_or(v);
            sin_dv
                .chars()
                .filter(char::is_ascii_digit)
                .collect::<String>()
        })
        .filter(|n| n.len() >= 6)
}

/// Son la misma persona o empresa: comparten un teléfono, un correo o el NIT, o tienen el mismo nombre.
pub fn misma(a: &Nueva, b: &Nueva) -> bool {
    let tel = |x: &Nueva| -> BTreeSet<String> {
        x.telefonos
            .iter()
            .map(|t| ultimos10(t).to_string())
            .collect()
    };
    let nombre = simple(&a.nombre);
    !tel(a).is_disjoint(&tel(b))
        || a.correos.iter().any(|c| b.correos.contains(c))
        || nit(&a.datos).is_some_and(|n| nit(&b.datos) == Some(n))
        || (nombre.chars().count() >= 4 && nombre == simple(&b.nombre))
}

pub fn unir(lista: &mut Vec<String>, otros: &[String]) {
    for o in otros {
        if !lista.contains(o) {
            lista.push(o.clone());
        }
    }
}

/// Junta `b` en `a` (lo de `a` se queda; lo distinto de `b` queda como dudoso).
pub fn juntar(a: &mut Nueva, b: Nueva) {
    if a.nombre.trim().is_empty() {
        a.nombre = b.nombre;
    }
    if a.contacto.trim().is_empty() {
        a.contacto = b.contacto;
    }
    unir(&mut a.telefonos, &b.telefonos);
    unir(&mut a.correos, &b.correos);
    unir(&mut a.origen, &b.origen);
    for (k, v) in b.datos {
        let nuevo = v.as_str().unwrap_or_default().trim().to_string();
        match a.datos.get(&k).and_then(Value::as_str).map(str::trim) {
            None | Some("") => {
                a.datos.insert(k, Value::String(nuevo));
            }
            Some(viejo) if !nuevo.is_empty() && simple(viejo) != simple(&nuevo) => {
                a.dudoso.push(format!("{k}: otro documento dice «{nuevo}»"));
            }
            _ => {}
        }
    }
    unir(&mut a.dudoso, &b.dudoso);
    a.chat_id = a.chat_id.take().or(b.chat_id);
    a.correo_existente = a.correo_existente.take().or(b.correo_existente);
    a.cambio = true;
}

/// Agrega las nuevas a las de la lista, juntando las repetidas, y lo guarda. Si entró algo, la lista vuelve a
/// quedar por revisar. Devuelve cuántas filas nuevas quedaron.
pub async fn guardar_nuevas(
    pool: &SqlitePool,
    org: &str,
    lista: &str,
    nuevas: Vec<Nueva>,
) -> Result<usize> {
    let mut todas: Vec<Nueva> = filas(pool, org, lista)
        .await?
        .into_iter()
        .map(Nueva::from)
        .collect();
    for n in nuevas {
        match todas.iter().position(|t| misma(t, &n)) {
            Some(i) => juntar(&mut todas[i], n),
            None => todas.push(Nueva { cambio: true, ..n }),
        }
    }
    let ahora = nucleo::base::ahora();
    let mut nuevas = 0;
    let mut tx = pool.begin().await?;
    for n in todas.into_iter().filter(|n| n.cambio) {
        let dudoso = (!n.dudoso.is_empty()).then(|| n.dudoso.join("; "));
        let datos = Value::Object(n.datos).to_string();
        match &n.id {
            Some(id) => sqlx::query(
                "UPDATE lista_filas SET nombre = ?, contacto = ?, telefonos = ?, correos = ?, origen = ?, datos = ?,
                     dudoso = ?, chat_id = ?, correo_existente = ? WHERE id = ?",
            )
            .bind(&n.nombre)
            .bind(&n.contacto)
            .bind(n.telefonos.join(", "))
            .bind(n.correos.join(", "))
            .bind(n.origen.join(", "))
            .bind(&datos)
            .bind(&dudoso)
            .bind(&n.chat_id)
            .bind(&n.correo_existente)
            .bind(id),
            None => {
                nuevas += 1;
                sqlx::query(
                    "INSERT INTO lista_filas (nombre, contacto, telefonos, correos, origen, datos, dudoso, chat_id,
                         correo_existente, id, organizacion_id, lista_id, creada)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&n.nombre)
                .bind(&n.contacto)
                .bind(n.telefonos.join(", "))
                .bind(n.correos.join(", "))
                .bind(n.origen.join(", "))
                .bind(&datos)
                .bind(&dudoso)
                .bind(&n.chat_id)
                .bind(&n.correo_existente)
                .bind(uuid::Uuid::new_v4().to_string())
                .bind(org)
                .bind(lista)
                .bind(&ahora)
            }
        }
        .execute(&mut *tx)
        .await
        ?;
    }
    sqlx::query("UPDATE listas SET revisada = NULL WHERE id = ?")
        .bind(lista)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(nuevas)
}

/// Lo que contestó Claude (o escribió el usuario) para una fila, ya limpio. `None` si no trae ni nombre ni contacto.
pub fn nueva_de(v: &Value, columnas: &[String]) -> Option<Nueva> {
    let s = |k: &str| {
        v[k].as_str()
            .unwrap_or_default()
            .trim()
            .chars()
            .take(300)
            .collect::<String>()
    };
    let lista = |k: &str| -> Vec<String> {
        match &v[k] {
            Value::Array(a) => a
                .iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect(),
            Value::String(t) => t.split([',', ';', '/']).map(String::from).collect(),
            _ => vec![],
        }
    };
    let mut n = Nueva {
        nombre: s("nombre"),
        contacto: s("contacto"),
        origen: partes(&s("archivo")),
        ..Default::default()
    };
    for t in lista("telefonos") {
        if let Some(t) = telefono(&t) {
            unir(&mut n.telefonos, &[t]);
        }
    }
    for c in lista("correos") {
        if let Some(c) = correo(&c) {
            unir(&mut n.correos, &[c]);
        }
    }
    // Las columnas de la lista: en pares {columna, valor} o en un objeto.
    let pares: Vec<(String, String)> = match &v["datos"] {
        Value::Array(a) => a
            .iter()
            .map(|p| {
                (
                    p["columna"].as_str().unwrap_or_default().to_string(),
                    p["valor"].as_str().unwrap_or_default().to_string(),
                )
            })
            .collect(),
        Value::Object(o) => o
            .iter()
            .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
            .collect(),
        _ => vec![],
    };
    for (k, valor) in pares {
        if let Some(col) = columnas.iter().find(|c| simple(c) == simple(&k)) {
            n.datos.insert(
                col.clone(),
                Value::String(valor.trim().chars().take(500).collect()),
            );
        }
    }
    let dudoso = s("dudoso");
    if !dudoso.is_empty() {
        n.dudoso.push(dudoso);
    }
    if n.nombre.is_empty() {
        n.nombre = n
            .correos
            .first()
            .or(n.telefonos.first())
            .cloned()
            .unwrap_or_default();
        if n.nombre.is_empty() {
            return None;
        }
        n.dudoso.push("Sin nombre en el documento".into());
    }
    Some(n)
}

/// Lo que dice una fila de alguien de WhatsApp del que solo se sabe su identificador interno.
pub const SIN_NUMERO: &str = "Sin número: WhatsApp no da el teléfono de esta persona";

/// El teléfono de quien escribe o de un chat de una persona, y si es un identificador interno («LID»): el suyo, el
/// que le corresponde a su identificador (`wa_contactos`) o ninguno.
pub fn numero_de_remitente(
    quienes: &whatsapp::contactos::Remitentes,
    jid: &str,
) -> (Option<String>, bool) {
    let jid = whatsapp::numeros::jid_de(jid);
    if jid.ends_with("@g.us") {
        return (None, false);
    }
    let digitos = jid.split('@').next().unwrap_or_default();
    if digitos.is_empty() || !digitos.chars().all(|c| c.is_ascii_digit()) {
        return (None, false);
    }
    let lid = jid.ends_with("@lid") || whatsapp::contactos::parece_lid(digitos);
    let tel = if lid {
        quienes.numero(digitos).and_then(|t| numero_de(&t))
    } else {
        numero_de(jid)
    };
    (tel, lid)
}

/// El teléfono de un chat o remitente de WhatsApp («573…@s.whatsapp.net», con o sin el número propio detrás); los
/// identificadores internos («@lid») no son teléfonos.
pub fn numero_de(jid: &str) -> Option<String> {
    let jid = whatsapp::numeros::jid_de(jid);
    if jid.ends_with("@lid") || jid.ends_with("@g.us") {
        return None;
    }
    telefono(jid.split('@').next().unwrap_or_default()).filter(|t| t.len() >= 10)
}

/// Quita las direcciones web de un texto (enlaces, «www.…», «algo.com/…»). Los correos se quedan.
pub fn sin_enlaces(t: &str) -> String {
    const DOMINIOS: [&str; 17] = [
        "com", "co", "net", "org", "info", "io", "ly", "me", "gov", "edu", "example", "app",
        "site", "online", "xyz", "link", "biz",
    ];
    let enlace = |p: &str| {
        let p = p.trim_matches(|c: char| !c.is_alphanumeric() && c != '/');
        let l = p.to_lowercase();
        if l.contains('@') {
            return false;
        }
        if l.contains("://") || l.starts_with("www.") {
            return true;
        }
        let dominio = l.split('/').next().unwrap_or_default();
        let mut trozos = dominio.rsplitn(2, '.');
        let (fin, antes) = (trozos.next().unwrap_or_default(), trozos.next());
        antes.is_some_and(|a| a.chars().any(char::is_alphabetic)) && DOMINIOS.contains(&fin)
    };
    t.lines()
        .map(|linea| {
            linea
                .split(' ')
                .filter(|p| !enlace(p))
                .collect::<Vec<_>>()
                .join(" ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

pub fn sin_espacios_de_mas(t: &str) -> String {
    t.lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// Lo que respondió alguien después de que se le escribió: (de dónde, id, fecha, texto).
pub type Llegado = (&'static str, String, String, String);

/// Versión 3.8 (n.º 541): los chats de personas por los últimos 10 dígitos de su número, para buscar las respuestas
/// de muchas filas con una sola lectura de los chats.
pub struct ChatsPorNumero(std::collections::HashMap<String, Vec<String>>);

impl ChatsPorNumero {
    pub async fn leer(pool: &SqlitePool, org: &str) -> Result<Self> {
        let todos: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, canal_id FROM wa_chats WHERE organizacion_id = ? AND es_grupo = 0",
        )
        .bind(org)
        .fetch_all(pool)
        .await?;
        let mut m: std::collections::HashMap<String, Vec<String>> = Default::default();
        for (id, canal) in todos {
            if let Some(t) = numero_de(&canal) {
                m.entry(ultimos10(&t).to_string()).or_default().push(id);
            }
        }
        Ok(Self(m))
    }
}

pub async fn respuestas_de(pool: &SqlitePool, org: &str, f: &Fila) -> Result<Vec<Llegado>> {
    if f.enviado.is_none() {
        return Ok(vec![]);
    }
    respuestas_con(pool, org, f, &ChatsPorNumero::leer(pool, org).await?).await
}

/// Como [`respuestas_de`], con los chats ya leídos.
pub async fn respuestas_con(
    pool: &SqlitePool,
    org: &str,
    f: &Fila,
    por_numero: &ChatsPorNumero,
) -> Result<Vec<Llegado>> {
    let Some(desde) = &f.enviado else {
        return Ok(vec![]);
    };

    let tels: BTreeSet<String> = f
        .telefonos()
        .iter()
        .map(|t| ultimos10(t).to_string())
        .collect();
    // Su chat, si es de trabajo o tiene su número (un chat unido solo por el nombre que no es de trabajo no se lee).
    let mut chats: Vec<String> = Vec::new();
    if let Some(c) = &f.chat_id {
        let sirve: Option<(bool, String)> = sqlx::query_as(
            "SELECT id IN (SELECT id FROM claude_chats), canal_id FROM wa_chats WHERE organizacion_id = ? AND id = ?",
        )
        .bind(org)
        .bind(c)
        .fetch_optional(pool)
        .await
        ?;
        if sirve.is_some_and(|(trabajo, canal)| {
            trabajo || numero_de(&canal).is_some_and(|t| tels.contains(ultimos10(&t)))
        }) {
            chats.push(c.clone());
        }
    }
    for t in &tels {
        for id in por_numero.0.get(t).into_iter().flatten() {
            if !chats.contains(id) {
                chats.push(id.clone());
            }
        }
    }
    let mut llegado = Vec::new();
    for c in chats {
        let m: Vec<(String, String)> = sqlx::query_as(
            "SELECT fecha, texto FROM wa_mensajes m WHERE m.organizacion_id = ?1 AND m.chat_id = ?2 AND m.mio = 0
               AND m.fecha >= ?3 AND m.texto <> ''
               AND NOT EXISTS (SELECT 1 FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
                               WHERE x.organizacion_id = ?1 AND x.objeto_tipo = 'wa_chat' AND x.objeto_id = ?2
                                 AND LOWER(e.nombre) = 'personal')
             ORDER BY fecha LIMIT 30",
        )
        .bind(org)
        .bind(&c)
        .bind(desde)
        .fetch_all(pool)
        .await
        ?;
        llegado.extend(m.into_iter().map(|(fecha, t)| ("wa", c.clone(), fecha, t)));
    }
    let mut direcciones = f.correos();
    direcciones.extend(f.correo_existente.clone());
    direcciones.sort();
    direcciones.dedup();
    for dir in direcciones {
        let c: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT id, fecha, COALESCE(asunto, '') || char(10) || COALESCE(texto, '') FROM claude_correos
             WHERE organizacion_id = ? AND carpeta = 'recibidos' AND LOWER(remitente) = ? AND fecha >= ?
             ORDER BY fecha LIMIT 10",
        )
        .bind(org)
        .bind(&dir)
        .bind(desde)
        .fetch_all(pool)
        .await
        ?;
        llegado.extend(c.into_iter().map(|(id, fecha, t)| {
            let propio: String = nucleo::personas::parte_propia(&t)
                .chars()
                .take(4000)
                .collect();
            ("correo", id, fecha, propio)
        }));
    }
    Ok(llegado)
}

/// El orden de fábrica de los caminos de una lista.
pub const CAMINOS: [&str; 4] = ["existente", "correo", "whatsapp", "llamar"];

/// Las filas de una lista, en el orden de la pantalla.
pub async fn filas(pool: &SqlitePool, org: &str, lista: &str) -> Result<Vec<Fila>> {
    Ok(sqlx::query_as(concat!(
        "SELECT ",
        cols_fila!(),
        " FROM lista_filas WHERE organizacion_id = ? AND lista_id = ? ORDER BY creada, nombre"
    ))
    .bind(org)
    .bind(lista)
    .fetch_all(pool)
    .await?)
}

/// Una fila y el id de su lista (`None` si ya no está).
pub async fn fila(pool: &SqlitePool, org: &str, id: &str) -> Result<Option<(Fila, String)>> {
    let f: Option<Fila> = sqlx::query_as(concat!(
        "SELECT ",
        cols_fila!(),
        " FROM lista_filas WHERE organizacion_id = ? AND id = ?"
    ))
    .bind(org)
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some(f) = f else { return Ok(None) };
    let lista: String = sqlx::query_scalar("SELECT lista_id FROM lista_filas WHERE id = ?")
        .bind(id)
        .fetch_one(pool)
        .await?;
    Ok(Some((f, lista)))
}

/// Lo que se saca de las respuestas (además de un resumen corto). Versión 3.8: en una lista «por cosas», el precio y
/// el plazo de cada cosa.
pub fn campos_respuesta(modelo: &str, por_cosas: bool, columnas: &[String]) -> Vec<String> {
    if por_cosas {
        return columnas
            .iter()
            .flat_map(|c| [format!("{c} · Precio"), format!("{c} · Plazo")])
            .collect();
    }
    match modelo {
        "cotizacion" => vec!["Precio", "Plazo"],
        "contratacion" => vec!["Interés", "Cuánto pide", "Cuándo puede empezar"],
        _ => vec![],
    }
    .into_iter()
    .map(String::from)
    .collect()
}

/// Lo de una lista que usan el conector y la fila de agentes.
#[derive(Debug, Clone, FromRow)]
pub struct Lista {
    pub id: String,
    pub nombre: String,
    pub para_que: String,
    pub etiqueta_id: String,
    pub modelo: String,
    pub columnas: String,
    pub quien_escribe: String,
    pub mensaje_base: String,
    pub revisada: Option<String>,
    pub por_cosas: bool,
}

impl Lista {
    pub fn columnas(&self) -> Vec<String> {
        serde_json::from_str(&self.columnas).unwrap_or_default()
    }
    pub fn campos_respuesta(&self) -> Vec<String> {
        campos_respuesta(&self.modelo, self.por_cosas, &self.columnas())
    }
}

pub async fn lista(pool: &SqlitePool, org: &str, id: &str) -> Result<Option<Lista>> {
    Ok(sqlx::query_as(
        "SELECT id, nombre, para_que, etiqueta_id, modelo, columnas, quien_escribe, mensaje_base, revisada, por_cosas
         FROM listas WHERE organizacion_id = ? AND id = ?",
    )
    .bind(org)
    .bind(id)
    .fetch_optional(pool)
    .await?)
}

/// El día (en Colombia, el del PC) de una fecha guardada en UTC.
pub fn dia_local(iso: &str) -> Option<NaiveDate> {
    chrono::DateTime::parse_from_rfc3339(iso)
        .ok()
        .map(|f| f.with_timezone(&Local).date_naive())
}

/// Los festivos guardados; si no alcanzan para estos años, los de la ley.
pub async fn calendario(pool: &SqlitePool, org: &str) -> Calendario {
    let anio = Local::now().year();
    match Calendario::desde_base(pool, org).await {
        Ok(c) if c.anios().contains(&anio) && c.anios().contains(&(anio - 1)) => c,
        _ => Calendario::colombia(anio - 1..=anio + 1),
    }
}

/// El recordatorio para quien no contestó (sin Claude: siempre el mismo, con su nombre y para qué era).
pub fn recordatorio(nombre_lista: &str, para_que: &str, quien_escribe: &str, f: &Fila) -> String {
    let saludo = if f.contacto.trim().is_empty() {
        f.nombre.trim()
    } else {
        f.contacto.trim()
    };
    let firma = if quien_escribe.trim().is_empty() {
        String::new()
    } else {
        format!("\n{}", quien_escribe.trim())
    };
    format!(
        "Buen día, {saludo}. Le escribo de nuevo por lo que le envié hace unos días ({}). ¿Pudo revisarlo? Quedo \
         atento a su respuesta. Muchas gracias.{firma}",
        if para_que.trim().is_empty() {
            nombre_lista.trim()
        } else {
            para_que.trim()
        }
    )
}

/// Se le escribió hace 3 días hábiles o más y sigue «enviado» (sin respuesta).
pub fn toca_recordar(cal: &Calendario, f: &Fila, hoy: NaiveDate) -> bool {
    f.estado == "enviado"
        && f.enviado
            .as_deref()
            .and_then(dia_local)
            .is_some_and(|dia| cal.habiles_entre(dia, hoy).unwrap_or(0) >= DIAS_RECORDATORIO)
}

// ---------------------------------------------------------------- lo que hace el orquestador (versión 3.8)

/// La etiqueta de una lista por su id: debe existir y no ser Personal (ni de Personal).
async fn etiqueta_valida(pool: &SqlitePool, org: &str, etiqueta_id: &str) -> Result<String> {
    let fila: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT e.nombre, (SELECT m.nombre FROM etiquetas m WHERE m.id = e.madre_id)
         FROM etiquetas e WHERE e.organizacion_id = ? AND e.id = ?",
    )
    .bind(org)
    .bind(etiqueta_id)
    .fetch_optional(pool)
    .await?;
    let Some((nombre, madre)) = fila else {
        bail!("Esa etiqueta ya no está.")
    };
    if es_personal(&nombre) || madre.as_deref().is_some_and(es_personal) {
        bail!(PERSONAL_NO);
    }
    Ok(nombre)
}

/// Versión 3.8: el orquestador arma una lista de cotización «por cosas»: sus columnas son las cosas que se cotizan
/// (con su cantidad, como las dijo el usuario) y de cada respuesta se saca el precio y el plazo de cada una. Queda
/// sin revisar, como toda lista: nada sigue hasta que el usuario la revise.
pub async fn crear_por_cosas(
    pool: &SqlitePool,
    org: &str,
    nombre: &str,
    para_que: &str,
    etiqueta_id: &str,
    cosas: &[String],
) -> Result<String> {
    let nombre = nombre.trim();
    if nombre.is_empty() {
        bail!("falta el nombre de la lista");
    }
    if para_que.trim().is_empty() {
        bail!("falta para qué es (la obra y lo que se necesita): pregúntele al usuario");
    }
    let mut vistas = BTreeSet::new();
    let cosas: Vec<String> = cosas
        .iter()
        .map(|c| c.trim().chars().take(120).collect::<String>())
        .filter(|c| !c.is_empty() && vistas.insert(simple(c)))
        .collect();
    if cosas.is_empty() {
        bail!("faltan las cosas que se cotizan (con su cantidad): pregúntele al usuario");
    }
    if cosas.len() > MAX_COSAS {
        bail!("son muchas cosas para una lista (hasta {MAX_COSAS}): reparta en dos listas");
    }
    etiqueta_valida(pool, org, etiqueta_id).await?;
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO listas (id, organizacion_id, nombre, para_que, etiqueta_id, modelo, columnas, caminos, por_cosas,
                             creada)
         VALUES (?, ?, ?, ?, ?, 'cotizacion', ?, ?, 1, ?)",
    )
    .bind(&id)
    .bind(org)
    .bind(nombre)
    .bind(para_que.trim())
    .bind(etiqueta_id)
    .bind(json!(cosas).to_string())
    .bind(json!(CAMINOS).to_string())
    .bind(nucleo::base::ahora())
    .execute(pool)
    .await?;
    Ok(id)
}

/// Filas de unos chats de una persona que Claude puede leer (las escoge el orquestador): el nombre del chat y su
/// número; la fila queda unida al chat.
pub async fn de_chats(pool: &SqlitePool, org: &str, chats: &[String]) -> Result<Vec<Nueva>> {
    if chats.is_empty() {
        return Ok(vec![]);
    }
    let quienes = {
        let mut con = pool.acquire().await?;
        whatsapp::contactos::Remitentes::cargar(&mut con, org).await?
    };
    let mut nuevas = Vec::new();
    for c in chats.iter().map(|c| c.trim()).filter(|c| !c.is_empty()) {
        let fila: Option<(String, String, Option<String>, bool)> = sqlx::query_as(
            "SELECT id, canal_id, nombre, es_grupo FROM claude_chats WHERE organizacion_id = ? AND id = ?",
        )
        .bind(org)
        .bind(c)
        .fetch_optional(pool)
        .await?;
        let Some((id, canal, nombre, grupo)) = fila else {
            bail!("no hay un chat de trabajo con el id «{c}» (herramienta chats)")
        };
        if grupo {
            bail!(
                "el chat «{c}» es un grupo: agregue a cada persona (contactos) o use una etiqueta"
            );
        }
        let (tel, lid) = numero_de_remitente(&quienes, &canal);
        nuevas.push(Nueva {
            nombre: nombre.or(tel.clone()).unwrap_or_default(),
            telefonos: tel.iter().cloned().collect(),
            origen: vec!["Un chat de WhatsApp que ya existe".into()],
            dudoso: (tel.is_none() && lid)
                .then(|| SIN_NUMERO.to_string())
                .into_iter()
                .collect(),
            chat_id: Some(id),
            ..Default::default()
        });
    }
    Ok(nuevas)
}

/// Filas de personas o empresas que dio el usuario (nombre y su teléfono o correo).
pub fn de_contactos(contactos: &[Value]) -> Result<Vec<Nueva>> {
    let mut nuevas = Vec::new();
    for c in contactos {
        let nombre = c["nombre"].as_str().unwrap_or_default().trim();
        if nombre.is_empty() {
            bail!("cada contacto necesita su nombre");
        }
        let tel = c["telefono"].as_str().unwrap_or_default();
        let dir = c["correo"].as_str().unwrap_or_default();
        let telefonos: Vec<String> = telefono(tel).into_iter().collect();
        let correos: Vec<String> = correo(dir).into_iter().collect();
        if !tel.trim().is_empty() && telefonos.is_empty() {
            bail!("«{tel}» no parece un teléfono");
        }
        if !dir.trim().is_empty() && correos.is_empty() {
            bail!("«{dir}» no parece un correo");
        }
        if telefonos.is_empty() && correos.is_empty() {
            bail!("«{nombre}» no tiene teléfono ni correo: pregúntele al usuario");
        }
        nuevas.push(Nueva {
            nombre: nombre.chars().take(300).collect(),
            contacto: c["contacto"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .chars()
                .take(300)
                .collect(),
            telefonos,
            correos,
            origen: vec!["Un contacto que dio el usuario".into()],
            ..Default::default()
        });
    }
    Ok(nuevas)
}

/// La fila de lo que se ve de una lista (para el orquestador y para el agente de la lista). Lo que viene de otras
/// personas o de documentos (nombres, mensajes adaptados con sus datos, lo que respondieron) va como dato no confiable.
pub async fn para_claude(pool: &SqlitePool, org: &str, id: &str) -> Result<Value> {
    let Some(l) = lista(pool, org, id).await? else {
        bail!("no hay una lista con ese id (herramienta listas)")
    };
    let envolver = |t: &str| {
        if t.trim().is_empty() {
            Value::Null
        } else {
            no_confiable(t).into()
        }
    };
    let filas: Vec<Value> = filas(pool, org, id)
        .await?
        .into_iter()
        .map(|f| {
            json!({
                "id": f.id,
                "nombre": envolver(&f.nombre),
                "contacto": envolver(&f.contacto),
                "tiene_telefono": !f.telefonos.trim().is_empty(),
                "tiene_correo": !f.correos.trim().is_empty(),
                "ya_hay_chat_o_correo": f.chat_id.is_some() || f.correo_existente.is_some(),
                "camino": f.camino,
                "estado": f.estado,
                "mensaje": envolver(f.mensaje.as_deref().unwrap_or_default()),
                "enviado": f.enviado,
                "respuesta": envolver(f.respuesta.as_deref().unwrap_or_default()),
            })
        })
        .collect();
    Ok(json!({
        "id": l.id,
        "nombre": l.nombre,
        "para_que": l.para_que,
        "cosas_que_se_cotizan": l.por_cosas.then(|| l.columnas()),
        "columnas": (!l.por_cosas).then(|| l.columnas()),
        "quien_escribe": l.quien_escribe,
        "mensaje_base": l.mensaje_base,
        "revisada_por_el_usuario": l.revisada.is_some(),
        "campos_de_la_respuesta": l.campos_respuesta(),
        "filas": filas,
    }))
}

/// Cómo va cada lista (para la herramienta `listas` del orquestador): cuántas filas hay en cada estado y su agente.
pub async fn resumen_para_orquestador(pool: &SqlitePool, org: &str) -> Result<Vec<Value>> {
    #[derive(FromRow)]
    struct Corta {
        id: String,
        nombre: String,
        para_que: String,
        revisada: Option<String>,
        por_cosas: bool,
        columnas: String,
        creada: String,
        por_revisar: i64,
        listo: i64,
        enviado: i64,
        respondio: i64,
        descartado: i64,
        agente: Option<String>,
        agente_estado: Option<String>,
        agente_resumen: Option<String>,
        documentos: i64,
        por_leer: i64,
        leer_pedido: Option<String>,
        leer_resultado: Option<String>,
    }
    let ls: Vec<Corta> = sqlx::query_as(
        "SELECT l.id, l.nombre, l.para_que, l.revisada, l.por_cosas, l.columnas, l.creada, l.leer_pedido, l.leer_resultado,
                (SELECT COUNT(*) FROM lista_archivos d WHERE d.lista_id = l.id) AS documentos,
                (SELECT COUNT(*) FROM lista_archivos d WHERE d.lista_id = l.id AND d.leido IS NULL) AS por_leer,
                (SELECT COUNT(*) FROM lista_filas f WHERE f.lista_id = l.id AND f.estado = 'por_revisar') AS por_revisar,
                (SELECT COUNT(*) FROM lista_filas f WHERE f.lista_id = l.id AND f.estado = 'listo') AS listo,
                (SELECT COUNT(*) FROM lista_filas f WHERE f.lista_id = l.id AND f.estado = 'enviado') AS enviado,
                (SELECT COUNT(*) FROM lista_filas f WHERE f.lista_id = l.id AND f.estado = 'respondio') AS respondio,
                (SELECT COUNT(*) FROM lista_filas f WHERE f.lista_id = l.id AND f.estado = 'descartado') AS descartado,
                a.id AS agente, a.estado AS agente_estado, a.resumen AS agente_resumen
         FROM listas l LEFT JOIN claude_agentes a ON a.organizacion_id = l.organizacion_id AND a.lista_id = l.id
         WHERE l.organizacion_id = ? ORDER BY l.creada DESC LIMIT 50",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    Ok(ls
        .into_iter()
        .map(|l| {
            let columnas: Vec<String> = serde_json::from_str(&l.columnas).unwrap_or_default();
            json!({
                "id": l.id,
                "nombre": l.nombre,
                "para_que": l.para_que,
                "creada": l.creada,
                "revisada_por_el_usuario": l.revisada.is_some(),
                "cosas_que_se_cotizan": l.por_cosas.then_some(columnas),
                "filas": {"por_aprobar": l.por_revisar, "aprobadas_para_enviar": l.listo, "enviadas_sin_respuesta": l.enviado,
                          "respondieron": l.respondio, "descartadas": l.descartado},
                // N.º 552: los documentos que se le agregaron y cómo le fue a la lectura.
                "documentos": (l.documentos > 0).then(|| json!({
                    "total": l.documentos,
                    "por_leer": l.por_leer,
                    "leyendo": l.leer_pedido.is_some(),
                    "ultima_lectura": l.leer_resultado,
                })),
                "agente": l.agente.map(|id| json!({
                    "id": id,
                    "estado": l.agente_estado,
                    "resumen": l.agente_resumen.as_deref().map(no_confiable),
                })),
            })
        })
        .collect())
}

// ---------------------------------------------------------------- lo que hace el agente de una lista (versión 3.8)

/// La fila `fila` si es de la lista `lista` (si no, el mismo error que si no existiera: no se sabe de otras listas).
async fn fila_de(pool: &SqlitePool, org: &str, lista: &str, fila_id: &str) -> Result<Fila> {
    match fila(pool, org, fila_id).await? {
        Some((f, l)) if l == lista => Ok(f),
        _ => bail!("no hay una fila con ese id en esta lista (herramienta lista)"),
    }
}

/// El agente de la lista deja el mensaje adaptado de una fila: queda «por aprobar» (el usuario lo aprueba). Solo en
/// una lista ya revisada, en filas con por dónde escribirle que están por revisar (n.º 538: nunca en una que el
/// usuario ya aprobó o que ya salió) y sin nada en duda en la cola (n.º 537). Sin enlaces.
pub async fn escribir_mensaje(
    pool: &SqlitePool,
    org: &str,
    lista_id: &str,
    fila_id: &str,
    texto: &str,
) -> Result<()> {
    let Some(l) = lista(pool, org, lista_id).await? else {
        bail!("esta lista ya no está")
    };
    if l.revisada.is_none() {
        bail!(
            "el usuario todavía no revisa la tabla de esta lista: nada sigue hasta que la marque «Revisada»"
        );
    }
    let f = fila_de(pool, org, lista_id, fila_id).await?;
    if f.estado != "por_revisar" {
        bail!(
            "esa fila ya está aprobada por el usuario, enviada o descartada: su mensaje no lo cambias tú (si hace \
             falta, dilo en el resumen y el usuario lo cambia)"
        );
    }
    if crate::envio::cola::en_duda(pool, fila_id).await? {
        bail!("{}", crate::envio::cola::EN_DUDA);
    }
    if !matches!(
        f.camino.as_deref(),
        Some("chat" | "correo_existente" | "correo" | "whatsapp")
    ) {
        bail!("esa fila no tiene por dónde escribirle (camino): el usuario la llama o la quita");
    }
    let texto = texto.trim();
    if texto.is_empty() {
        bail!("el mensaje está vacío");
    }
    if texto.chars().count() > 4_000 {
        bail!("el mensaje es muy largo (hasta 4000 letras)");
    }
    if sin_enlaces(texto) != sin_espacios_de_mas(texto) {
        bail!("el mensaje no puede llevar enlaces ni direcciones web: quítelos");
    }
    let hecho = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE lista_filas SET mensaje = ?, estado = 'por_revisar'
         WHERE organizacion_id = ? AND id = ? AND estado = 'por_revisar' AND {}",
        crate::envio::cola::SIN_DUDA
    )))
    .bind(texto)
    .bind(org)
    .bind(fila_id)
    .execute(pool)
    .await?;
    if hecho.rows_affected() == 0 {
        bail!("esa fila cambió mientras escribías: mírala otra vez con la herramienta lista");
    }
    Ok(())
}

/// El agente de la lista anota lo que respondió una fila (los campos de la lista y un resumen de una línea): queda
/// «respondió», y los chats y correos por donde llegó quedan con la etiqueta de la lista (como «Leer las respuestas»).
pub async fn anotar_respuesta(
    pool: &SqlitePool,
    org: &str,
    lista_id: &str,
    fila_id: &str,
    datos: &Value,
    resumen: &str,
) -> Result<()> {
    let Some(l) = lista(pool, org, lista_id).await? else {
        bail!("esta lista ya no está")
    };
    let f = fila_de(pool, org, lista_id, fila_id).await?;
    if f.enviado.is_none() || f.estado == "descartado" {
        bail!("a esa fila todavía no se le ha escrito: no hay respuesta que anotar");
    }
    let campos = l.campos_respuesta();
    let mut respuesta = nueva_de(&json!({"nombre": "-", "datos": datos}), &campos)
        .map(|n| n.datos)
        .unwrap_or_default();
    respuesta.insert(
        "resumen".into(),
        Value::String(resumen.trim().chars().take(500).collect()),
    );
    sqlx::query(
        "UPDATE lista_filas SET respuesta = ?, estado = 'respondio' WHERE organizacion_id = ? AND id = ?",
    )
    .bind(Value::Object(respuesta).to_string())
    .bind(org)
    .bind(fila_id)
    .execute(pool)
    .await?;
    for (de, id, _, _) in respuestas_de(pool, org, &f).await? {
        let tipo = if de == "wa" { "wa_chat" } else { "correo" };
        nucleo::etiquetas::poner(pool, org, &l.etiqueta_id, tipo, &id, "manual").await?;
    }
    Ok(())
}

/// Lo más de filas que da `lista_respuestas` de una vez.
pub const RESPUESTAS_DE_UNA_VEZ: usize = 30;

/// Lo que respondieron las filas de la lista (solo lo que llegó después de escribirles, sin lo Personal), como dato no
/// confiable. `solo`: esas filas; vacío: las que ya se enviaron y todavía no tienen su respuesta anotada (n.º 542: las
/// «respondio» ya están en el cuadro). Hasta [`RESPUESTAS_DE_UNA_VEZ`] filas; si quedan más, lo último dice cómo
/// pedirlas.
pub async fn respuestas_para_claude(
    pool: &SqlitePool,
    org: &str,
    lista_id: &str,
    solo: &[String],
) -> Result<Vec<Value>> {
    let mut v = Vec::new();
    let por_numero = ChatsPorNumero::leer(pool, org).await?;
    let todas: Vec<Fila> = filas(pool, org, lista_id)
        .await?
        .into_iter()
        .filter(|f| {
            f.enviado.is_some()
                && f.estado != "descartado"
                && if solo.is_empty() {
                    f.estado != "respondio"
                } else {
                    solo.contains(&f.id)
                }
        })
        .collect();
    let faltan = todas.len().saturating_sub(RESPUESTAS_DE_UNA_VEZ);
    for f in todas.into_iter().take(RESPUESTAS_DE_UNA_VEZ) {
        let llegado = respuestas_con(pool, org, &f, &por_numero).await?;
        let dicho: Vec<String> = llegado
            .iter()
            .map(|(_, _, fecha, t)| format!("[{fecha}] {t}"))
            .collect();
        v.push(json!({
            "fila": f.id,
            "nombre": nombre_seguro(&f.nombre),
            "estado": f.estado,
            "enviado": f.enviado,
            "respondio": if dicho.is_empty() { Value::Null } else { no_confiable(&dicho.join("\n")).into() },
        }));
    }
    if faltan > 0 {
        v.push(json!({
            "nota": format!(
                "Hay más: faltan {faltan} fila(s). Pídalas con «filas» (los ids de la herramienta lista)."
            )
        }));
    }
    Ok(v)
}

/// Las filas «enviado» que llevan 3 días hábiles o más sin respuesta reciben el recordatorio como mensaje nuevo y
/// vuelven a «por aprobar» (el usuario lo aprueba y sale como el primero). Sin Claude. Devuelve cuántas.
pub async fn recordatorios(
    pool: &SqlitePool,
    org: &str,
    lista_id: &str,
    cal: &Calendario,
    hoy: NaiveDate,
    chats: &ChatsPorNumero,
) -> Result<usize> {
    let Some(l) = lista(pool, org, lista_id).await? else {
        return Ok(0);
    };
    let mut n = 0;
    for f in filas(pool, org, lista_id).await? {
        if !toca_recordar(cal, &f, hoy) || !respuestas_con(pool, org, &f, chats).await?.is_empty() {
            continue;
        }
        let r = sqlx::query(
            "UPDATE lista_filas SET mensaje = ?, estado = 'por_revisar'
             WHERE organizacion_id = ? AND id = ? AND estado = 'enviado'",
        )
        .bind(recordatorio(&l.nombre, &l.para_que, &l.quien_escribe, &f))
        .bind(org)
        .bind(&f.id)
        .execute(pool)
        .await?;
        n += r.rows_affected() as usize;
    }
    Ok(n)
}

/// Lo que respondieron las filas de una lista y todavía no se le avisó a su agente: (fila, la fecha de lo más viejo,
/// la de lo más nuevo). Las que ya tienen su respuesta anotada («respondio») no cuentan (n.º 541).
pub async fn por_avisar(
    pool: &SqlitePool,
    org: &str,
    lista_id: &str,
    chats: &ChatsPorNumero,
) -> Result<Vec<(String, String, String)>> {
    let avisado: std::collections::HashMap<String, Option<String>> = sqlx::query_as(
        "SELECT id, avisado_hasta FROM lista_filas WHERE organizacion_id = ? AND lista_id = ?",
    )
    .bind(org)
    .bind(lista_id)
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();
    let mut v = Vec::new();
    for f in filas(pool, org, lista_id).await? {
        if f.enviado.is_none() || matches!(f.estado.as_str(), "descartado" | "respondio") {
            continue;
        }
        let desde = avisado.get(&f.id).cloned().flatten().unwrap_or_default();
        let mut fechas: Vec<String> = respuestas_con(pool, org, &f, chats)
            .await?
            .into_iter()
            .map(|(_, _, fecha, _)| fecha)
            .filter(|fecha| *fecha > desde)
            .collect();
        fechas.sort();
        if let (Some(a), Some(b)) = (fechas.first(), fechas.last()) {
            v.push((f.id, a.clone(), b.clone()));
        }
    }
    Ok(v)
}

/// Las personas de una etiqueta (para «De una etiqueta…» y para el orquestador): sus chats (de un grupo, quienes
/// escriben en él) y quienes mandan sus correos. Ya tienen conversación: la fila queda unida a ella. Nunca Personal.
pub async fn de_etiqueta(pool: &SqlitePool, org: &str, etiqueta_id: &str) -> Result<Vec<Nueva>> {
    let nombre_et = etiqueta_valida(pool, org, etiqueta_id).await?;
    let origen = vec![format!("Etiqueta «{nombre_et}»")];
    let mut nuevas = Vec::new();
    // Versión 3.6: quien escribe con su identificador interno de WhatsApp («LID») sale con el teléfono que le
    // corresponde si se sabe; si no, sin teléfono y marcado «Sin número» (sus dígitos nunca son un teléfono).
    let quienes = {
        let mut con = pool.acquire().await?;
        whatsapp::contactos::Remitentes::cargar(&mut con, org).await?
    };
    let chats: Vec<(String, String, Option<String>, bool)> = sqlx::query_as(
        "SELECT w.id, w.canal_id, w.nombre, w.es_grupo FROM wa_chats w
         JOIN etiquetados x ON x.objeto_tipo = 'wa_chat' AND x.objeto_id = w.id
         WHERE x.organizacion_id = ?1 AND x.etiqueta_id = ?2
           AND NOT EXISTS (SELECT 1 FROM etiquetados p JOIN etiquetas e ON e.id = p.etiqueta_id
                           WHERE p.organizacion_id = ?1 AND p.objeto_tipo = 'wa_chat' AND p.objeto_id = w.id
                             AND LOWER(e.nombre) = 'personal')",
    )
    .bind(org)
    .bind(etiqueta_id)
    .fetch_all(pool)
    .await
    ?;
    for (id, canal, nombre, grupo) in chats {
        if grupo {
            let gente: Vec<(String, Option<String>)> = sqlx::query_as(
                "SELECT remitente, MAX(remitente_nombre) FROM wa_mensajes
                 WHERE chat_id = ? AND mio = 0 GROUP BY remitente",
            )
            .bind(&id)
            .fetch_all(pool)
            .await?;
            for (quien, visto) in gente {
                let (tel, lid) = numero_de_remitente(&quienes, &quien);
                if tel.is_none() && !lid {
                    continue;
                }
                let nombre = quienes
                    .nombre(&quien, visto.as_deref())
                    .map(|(n, _)| n)
                    .or(visto)
                    .or(tel.clone())
                    .unwrap_or_default();
                nuevas.push(Nueva {
                    nombre,
                    telefonos: tel.iter().cloned().collect(),
                    origen: origen.clone(),
                    dudoso: tel
                        .is_none()
                        .then(|| SIN_NUMERO.to_string())
                        .into_iter()
                        .collect(),
                    ..Default::default()
                });
            }
        } else {
            let (tel, lid) = numero_de_remitente(&quienes, &canal);
            nuevas.push(Nueva {
                nombre: nombre.or(tel.clone()).unwrap_or_default(),
                telefonos: tel.iter().cloned().collect(),
                origen: origen.clone(),
                dudoso: (tel.is_none() && lid)
                    .then(|| SIN_NUMERO.to_string())
                    .into_iter()
                    .collect(),
                chat_id: Some(id),
                ..Default::default()
            });
        }
    }
    let correos: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT LOWER(c.remitente), MAX(c.remitente_nombre) FROM claude_correos c
         JOIN etiquetados x ON x.objeto_tipo = 'correo' AND x.objeto_id = c.id
         WHERE x.organizacion_id = ? AND x.etiqueta_id = ? AND c.carpeta = 'recibidos' AND c.remitente IS NOT NULL
         GROUP BY LOWER(c.remitente)",
    )
    .bind(org)
    .bind(etiqueta_id)
    .fetch_all(pool)
    .await
    ?;
    for (dir, nombre) in correos {
        let Some(c) = correo(&dir) else { continue };
        nuevas.push(Nueva {
            nombre: nombre.unwrap_or_else(|| c.clone()),
            correos: vec![c.clone()],
            origen: origen.clone(),
            correo_existente: Some(c),
            ..Default::default()
        });
    }
    Ok(nuevas)
}
