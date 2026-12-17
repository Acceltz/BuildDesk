//! Versión 3.3 (08-decisiones, n.º 389): el nombre de cada chat de una persona. El motor propio nunca guardaba los
//! nombres de la agenda: solo el nombre del chat que trae el historial, que casi siempre viene vacío, y los chats
//! quedaban sin nombre.
//!
//! Lo que se sabe de cada contacto se anota en `wa_contactos` por número propio (dos números propios con el mismo
//! contacto no se mezclan), con sus dos formas (el número y el identificador interno «@lid»). El nombre del chat,
//! en este orden:
//!
//! 1. el de la ficha de la persona en BuildDesk (Personas), si el usuario le puso un nombre;
//! 2. el de la agenda del celular;
//! 3. el nombre del chat que trae WhatsApp;
//! 4. el que la persona se puso en WhatsApp;
//! 5. su número con formato (+57 300 000 0000); si el chat es «@lid», el número que le corresponde;
//! 6. si no se sabe el número: «Contacto de WhatsApp (…1234)». Nunca vacío ni el identificador crudo.
//!
//! El nombre queda en `wa_motor_chats.nombre` y `wa_chats.nombre`: así lo ven la lista, la cabecera, la búsqueda,
//! los avisos y Claude, sin cambiar nada más. Un nombre de relleno (el número) nunca tapa un nombre de verdad que
//! el chat ya tenía de antes (del conector viejo o de la copia del celular).

use nucleo::base::{SqlitePool, ahora};
use sqlx::SqliteConnection;

use crate::{Resultado, numeros};

/// Lo que se sabe de un contacto por una de las fuentes (la agenda, el historial, un mensaje).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Contacto {
    /// Como lo nombra WhatsApp, sin el aparato: `573000000001@s.whatsapp.net` o `…@lid`.
    pub jid: String,
    /// Su otra forma, si se sabe.
    pub alterno: Option<String>,
    pub agenda: Option<String>,
    pub nombre_chat: Option<String>,
    pub pushname: Option<String>,
}

/// Comienzo del nombre de un contacto del que no se sabe ni el número.
const SIN_NUMERO: &str = "Contacto de WhatsApp";

/// Un texto sin espacios de más; `None` si queda vacío.
pub fn limpio(t: Option<&str>) -> Option<String> {
    t.map(str::trim).filter(|t| !t.is_empty()).map(String::from)
}

/// Es el chat de una persona (no un grupo, un estado ni un chat importado).
pub fn es_persona(jid: &str) -> bool {
    jid.ends_with("@s.whatsapp.net") || jid.ends_with("@lid")
}

/// El número con formato: `+57 300 000 0000` (Colombia), `+1 300 000 0000`; los demás `+` y sus dígitos.
pub fn formato(digitos: &str) -> String {
    let d = digitos;
    let grupos = |r: &str| format!("{} {} {}", &r[..3], &r[3..6], &r[6..]);
    match d.len() {
        12 if d.starts_with("57") => format!("+57 {}", grupos(&d[2..])),
        11 if d.starts_with('1') => format!("+1 {}", grupos(&d[1..])),
        _ => format!("+{d}"),
    }
}

/// Es solo un número (o el nombre de relleno): no es un nombre de verdad.
pub fn de_relleno(nombre: &str) -> bool {
    let n = nombre.trim();
    n.is_empty()
        || n.starts_with(SIN_NUMERO)
        || n.chars()
            .all(|c| c.is_ascii_digit() || " +-().".contains(c))
}

/// Anota lo que se supo de unos contactos de un número propio: lo nuevo que no está vacío reemplaza lo de antes.
pub async fn anotar(
    con: &mut SqliteConnection,
    org: &str,
    propio: &str,
    lista: &[Contacto],
) -> Resultado<()> {
    let ahora = ahora();
    for c in lista.iter().filter(|c| es_persona(&c.jid)) {
        let alterno = c
            .alterno
            .as_deref()
            .filter(|a| es_persona(a) && *a != c.jid);
        sqlx::query(
            "INSERT INTO wa_contactos (organizacion_id, propio, jid, alterno, agenda, nombre_chat, pushname, actualizado)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT DO UPDATE SET
                 alterno = COALESCE(excluded.alterno, wa_contactos.alterno),
                 agenda = COALESCE(excluded.agenda, wa_contactos.agenda),
                 nombre_chat = COALESCE(excluded.nombre_chat, wa_contactos.nombre_chat),
                 pushname = COALESCE(excluded.pushname, wa_contactos.pushname),
                 actualizado = excluded.actualizado",
        )
        .bind(org)
        .bind(propio)
        .bind(&c.jid)
        .bind(alterno)
        .bind(limpio(c.agenda.as_deref()))
        .bind(limpio(c.nombre_chat.as_deref()))
        .bind(limpio(c.pushname.as_deref()))
        .bind(&ahora)
        .execute(&mut *con)
        .await?;
    }
    Ok(())
}

/// El contacto salió de la agenda del celular (lo borraron): se olvida ese nombre.
pub async fn quitar_agenda(
    con: &mut SqliteConnection,
    org: &str,
    propio: &str,
    jid: &str,
) -> Resultado<()> {
    sqlx::query(
        "UPDATE wa_contactos SET agenda = NULL, actualizado = ?4
         WHERE organizacion_id = ?1 AND propio = ?2 AND (jid = ?3 OR alterno = ?3)",
    )
    .bind(org)
    .bind(propio)
    .bind(jid)
    .bind(ahora())
    .execute(&mut *con)
    .await?;
    Ok(())
}

type FilaContacto = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// El nombre de un chat de una persona y si es de verdad (`false`: el número o el relleno). `None` si no es el chat
/// de una persona.
pub async fn nombre(
    con: &mut SqliteConnection,
    org: &str,
    chat: &str,
) -> Resultado<Option<(String, bool)>> {
    let base = numeros::jid_de(chat);
    if !es_persona(base) {
        return Ok(None);
    }
    // Los números propios del chat: lo que se sabe de un contacto por otro número propio no sirve aquí.
    let mut propios: Vec<String> = sqlx::query_scalar(
        "SELECT numero FROM wa_chat_numeros WHERE organizacion_id = ? AND chat_jid = ?",
    )
    .bind(org)
    .bind(chat)
    .fetch_all(&mut *con)
    .await?;
    if let Some((_, p)) = chat.split_once('/') {
        propios.push(p.to_string());
    }
    let de_aqui = |p: &str| p.is_empty() || propios.is_empty() || propios.iter().any(|x| x == p);
    // Sus formas: la del chat y las que se aprendieron (dos vueltas: el número, y desde él, el LID).
    let mut formas = vec![base.to_string()];
    let mut filas: Vec<FilaContacto> = Vec::new();
    for _ in 0..2 {
        let mut nuevas = Vec::new();
        for f in &formas {
            let halladas: Vec<FilaContacto> = sqlx::query_as(
                "SELECT propio, jid, alterno, agenda, nombre_chat, pushname FROM wa_contactos
                 WHERE organizacion_id = ?1 AND (jid = ?2 OR alterno = ?2) ORDER BY propio, jid, actualizado DESC",
            )
            .bind(org)
            .bind(f)
            .fetch_all(&mut *con)
            .await?;
            for h in halladas.into_iter().filter(|h| de_aqui(&h.0)) {
                for forma in std::iter::once(h.1.clone()).chain(h.2.clone()) {
                    if !formas.contains(&forma) && !nuevas.contains(&forma) {
                        nuevas.push(forma);
                    }
                }
                if !filas.iter().any(|x| x.0 == h.0 && x.1 == h.1) {
                    filas.push(h);
                }
            }
        }
        if nuevas.is_empty() {
            break;
        }
        formas.extend(nuevas);
    }
    let telefono = formas
        .iter()
        .find_map(|f| f.strip_suffix("@s.whatsapp.net"))
        .map(String::from);

    // 1. La ficha de la persona (Personas), si el usuario le puso un nombre.
    if let Some(t) = &telefono {
        let ficha: Option<String> = sqlx::query_scalar(
            "SELECT p.nombre FROM persona_contactos c JOIN personas p ON p.id = c.persona_id
             WHERE c.organizacion_id = ? AND c.tipo = 'wa' AND c.valor = ?",
        )
        .bind(org)
        .bind(t)
        .fetch_optional(&mut *con)
        .await?;
        if let Some(n) = ficha.filter(|n| !de_relleno(n)) {
            return Ok(Some((n.trim().to_string(), true)));
        }
    }
    // 2-4. La agenda, el nombre del chat y el que se puso la persona.
    let primero = |de: fn(&FilaContacto) -> &Option<String>| {
        filas
            .iter()
            .find_map(|f| limpio(de(f).as_deref()).filter(|n| !de_relleno(n)))
    };
    if let Some(n) = primero(|f| &f.3)
        .or_else(|| primero(|f| &f.4))
        .or_else(|| primero(|f| &f.5))
    {
        return Ok(Some((n, true)));
    }
    // El que se puso la persona, como llegó en sus mensajes (antes de anotar contactos).
    let de_mensajes: Option<String> = sqlx::query_scalar(
        "SELECT remitente_nombre FROM wa_motor_mensajes
         WHERE organizacion_id = ? AND chat_jid = ? AND mio = 0 AND TRIM(COALESCE(remitente_nombre, '')) <> ''
         ORDER BY fecha DESC LIMIT 1",
    )
    .bind(org)
    .bind(chat)
    .fetch_optional(&mut *con)
    .await?;
    if let Some(n) = limpio(de_mensajes.as_deref()).filter(|n| !de_relleno(n)) {
        return Ok(Some((n, true)));
    }
    // 5-6. El número, o algo legible.
    Ok(Some(match telefono {
        Some(t) => (formato(&t), false),
        None => {
            let usuario = base.split('@').next().unwrap_or_default();
            let cola = &usuario[usuario.len().saturating_sub(4)..];
            (format!("{SIN_NUMERO} (…{cola})"), false)
        }
    }))
}

/// Pone el nombre a estos chats (los que no son de una persona se saltan). Devuelve cuántos cambiaron.
pub async fn poner_nombres(
    con: &mut SqliteConnection,
    org: &str,
    chats: &[String],
) -> Resultado<usize> {
    let mut cambiados = 0;
    for chat in chats {
        let Some((nuevo, de_verdad)) = nombre(con, org, chat).await? else {
            continue;
        };
        // En el buzón el nombre de una persona siempre lo pone esto: se cambia siempre. En BuildDesk, un nombre de
        // relleno no tapa uno de verdad que vino de otra parte (el conector viejo, la copia del celular); sí el que
        // se puso desde aquí (el que tenía el buzón).
        let en_buzon: Option<Option<String>> = sqlx::query_scalar(
            "SELECT nombre FROM wa_motor_chats WHERE organizacion_id = ? AND jid = ? AND es_grupo = 0",
        )
        .bind(org)
        .bind(chat)
        .fetch_optional(&mut *con)
        .await?;
        let puesto_antes = en_buzon.clone().flatten();
        if en_buzon.is_some_and(|antes| antes.as_deref() != Some(nuevo.as_str())) {
            sqlx::query(
                "UPDATE wa_motor_chats SET nombre = ? WHERE organizacion_id = ? AND jid = ?",
            )
            .bind(&nuevo)
            .bind(org)
            .bind(chat)
            .execute(&mut *con)
            .await?;
            cambiados += 1;
        }
        let cambia = |antes: Option<String>| {
            antes.as_deref() != Some(nuevo.as_str())
                && (de_verdad
                    || antes.as_deref().is_none_or(de_relleno)
                    || (antes.is_some() && antes == puesto_antes))
        };
        let en_tablero: Option<Option<String>> = sqlx::query_scalar(
            "SELECT nombre FROM wa_chats WHERE organizacion_id = ? AND canal_id = ? AND es_grupo = 0",
        )
        .bind(org)
        .bind(chat)
        .fetch_optional(&mut *con)
        .await?;
        if en_tablero.is_some_and(cambia) {
            sqlx::query(
                "UPDATE wa_chats SET nombre = ? WHERE organizacion_id = ? AND canal_id = ?",
            )
            .bind(&nuevo)
            .bind(org)
            .bind(chat)
            .execute(&mut *con)
            .await?;
            cambiados += 1;
        }
    }
    Ok(cambiados)
}

// ------------------------------------------------------------------ quien escribe (versión 0.3.6, n.º 421)

/// Un identificador interno de WhatsApp («LID», 14 o 15 dígitos), no un teléfono, cuando no se sabe más de él.
pub fn parece_lid(digitos: &str) -> bool {
    digitos.len() >= 14
}

/// Lo que se muestra de un número de WhatsApp sin nombre: el teléfono con formato, o «Contacto de WhatsApp
/// (…1234)» si es un identificador interno. Lo que no es solo dígitos (un correo, un nombre) sale igual.
pub fn legible(valor: &str) -> String {
    if valor.is_empty() || !valor.chars().all(|c| c.is_ascii_digit()) {
        return valor.to_string();
    }
    if parece_lid(valor) {
        sin_numero(valor)
    } else {
        formato(valor)
    }
}

fn sin_numero(digitos: &str) -> String {
    let cola = &digitos[digitos.len().saturating_sub(4)..];
    format!("{SIN_NUMERO} (…{cola})")
}

/// Versión 0.3.6 (08-decisiones, n.º 421): el nombre de quien escribe en WhatsApp, en UN solo lugar. Lo usa todo lo
/// que muestra un remitente (Personas, las burbujas de los grupos, Hoy, el resumen, lo pendiente, el conector de
/// Claude y lo que leen Haiku y Opus) a través de `wa_mensajes.remitente_nombre`, que [`poner_remitentes`] deja
/// con este nombre. El orden:
///
/// 1. el de la ficha de la persona (Personas), si el usuario le puso un nombre;
/// 2. el de la agenda del celular;
/// 3. el que la persona se puso en WhatsApp;
/// 4. el nombre del chat que trae WhatsApp;
/// 5. el que ya traían sus mensajes (la copia del celular, el conector viejo);
/// 6. su número con formato (+57 300 000 0000); si escribió con su identificador interno («@lid»), el número que
///    le corresponde (`wa_contactos.alterno`, que llena el motor con lo que sabe su sesión);
/// 7. si no se sabe el número: «Contacto de WhatsApp (…1234)». Nunca el identificador crudo.
///
/// El nombre lo pone otra persona: hacia Claude sigue yendo como dato no confiable.
/// jid, alterno, agenda, nombre del chat y el que se puso la persona.
type FilaRemitente = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

#[derive(Debug, Default)]
pub struct Remitentes {
    /// Lo de `wa_contactos`, en un orden fijo (número propio y contacto). Versión 3.6 (n.º 430): antes iba lo más
    /// nuevo primero, y con dos números propios el nombre cambiaba con cada mensaje que llegaba por el otro (y se
    /// reescribían todos sus mensajes cada vez).
    filas: Vec<FilaRemitente>,
    /// Cada forma (jid o alterno) y las filas donde sale.
    por_forma: std::collections::HashMap<String, Vec<usize>>,
    /// El nombre de la ficha de cada número (Personas).
    fichas: std::collections::HashMap<String, String>,
}

impl Remitentes {
    /// Carga de una vez lo que se sabe de los contactos (son cientos: cabe en memoria).
    pub async fn cargar(con: &mut SqliteConnection, org: &str) -> Resultado<Self> {
        let mut r = Remitentes {
            filas: sqlx::query_as(
                "SELECT jid, alterno, agenda, nombre_chat, pushname FROM wa_contactos
                 WHERE organizacion_id = ? ORDER BY propio, jid, actualizado DESC",
            )
            .bind(org)
            .fetch_all(&mut *con)
            .await?,
            ..Default::default()
        };
        for (i, f) in r.filas.iter().enumerate() {
            for forma in std::iter::once(&f.0).chain(f.1.as_ref()) {
                r.por_forma.entry(forma.clone()).or_default().push(i);
            }
        }
        let fichas: Vec<(String, String)> = sqlx::query_as(
            "SELECT c.valor, p.nombre FROM persona_contactos c JOIN personas p ON p.id = c.persona_id
             WHERE c.organizacion_id = ? AND c.tipo = 'wa'",
        )
        .bind(org)
        .fetch_all(&mut *con)
        .await?;
        r.fichas = fichas
            .into_iter()
            .filter(|(_, n)| !de_relleno(n))
            .map(|(v, n)| (v, n.trim().to_string()))
            .collect();
        Ok(r)
    }

    /// Las filas de `wa_contactos` de un remitente (solo dígitos), por sus dos formas y las que se aprendieron (dos
    /// vueltas, como en el nombre de los chats).
    fn suyas(&self, digitos: &str) -> Vec<usize> {
        let mut formas = vec![
            format!("{digitos}@s.whatsapp.net"),
            format!("{digitos}@lid"),
        ];
        let mut filas: Vec<usize> = Vec::new();
        for _ in 0..2 {
            let mut nuevas = Vec::new();
            for f in &formas {
                for &i in self.por_forma.get(f).into_iter().flatten() {
                    if !filas.contains(&i) {
                        filas.push(i);
                    }
                    let fila = &self.filas[i];
                    for forma in std::iter::once(&fila.0).chain(fila.1.as_ref()) {
                        if !formas.contains(forma) && !nuevas.contains(forma) {
                            nuevas.push(forma.clone());
                        }
                    }
                }
            }
            if nuevas.is_empty() {
                break;
            }
            formas.extend(nuevas);
        }
        filas.sort_unstable();
        filas
    }

    /// El teléfono (solo dígitos) de un remitente: el suyo, o el que le corresponde a su identificador interno.
    /// `None` si es un identificador interno del que no se sabe el número.
    pub fn numero(&self, digitos: &str) -> Option<String> {
        let filas = self.suyas(digitos);
        let conocido = filas.iter().find_map(|&i| {
            let f = &self.filas[i];
            std::iter::once(&f.0)
                .chain(f.1.as_ref())
                .find_map(|x| x.strip_suffix("@s.whatsapp.net"))
        });
        if let Some(t) = conocido {
            return Some(t.to_string());
        }
        let lid = self.por_forma.contains_key(&format!("{digitos}@lid")) || parece_lid(digitos);
        (!lid).then(|| digitos.to_string())
    }

    /// El nombre de quien escribió y si es de verdad (`false`: el número o «Contacto de WhatsApp (…1234)»).
    /// `visto`: el nombre que ya traían sus mensajes. `None` si el remitente no es un número (un nombre que vino de
    /// un chat exportado, por ejemplo): ese se deja como está.
    pub fn nombre(&self, remitente: &str, visto: Option<&str>) -> Option<(String, bool)> {
        let d = remitente.split('@').next().unwrap_or_default();
        if d.is_empty() || !d.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let telefono = self.numero(d);
        // 1. La ficha (por su número o, si la abrieron así, por su identificador interno).
        let ficha = telefono
            .as_deref()
            .and_then(|t| self.fichas.get(t))
            .or_else(|| self.fichas.get(d));
        if let Some(n) = ficha {
            return Some((n.clone(), true));
        }
        // 2-4. La agenda, el que se puso y el nombre del chat.
        let filas = self.suyas(d);
        type Campo = fn(&FilaRemitente) -> &Option<String>;
        let campos: [Campo; 3] = [|f| &f.2, |f| &f.4, |f| &f.3];
        for de in campos {
            if let Some(n) = filas
                .iter()
                .find_map(|&i| limpio(de(&self.filas[i]).as_deref()).filter(|n| !de_relleno(n)))
            {
                return Some((n, true));
            }
        }
        // 5. El que ya traían sus mensajes.
        if let Some(n) = limpio(visto).filter(|n| !de_relleno(n)) {
            return Some((n, true));
        }
        // 6-7. El número, o algo legible.
        Some(match telefono {
            Some(t) => (formato(&t), false),
            None => (sin_numero(d), false),
        })
    }
}

/// El nombre de un remitente de WhatsApp (solo dígitos), con [`Remitentes`]. Para uno solo (una ficha que se
/// abre); para muchos, cargar [`Remitentes`] una vez.
pub async fn nombre_remitente(pool: &SqlitePool, org: &str, remitente: &str) -> Resultado<String> {
    let mut con = pool.acquire().await?;
    let r = Remitentes::cargar(&mut con, org).await?;
    let visto: Option<String> = sqlx::query_scalar(
        "SELECT MAX(remitente_nombre) FROM wa_mensajes WHERE organizacion_id = ? AND mio = 0 AND remitente = ?",
    )
    .bind(org)
    .bind(remitente)
    .fetch_one(&mut *con)
    .await?;
    Ok(r.nombre(remitente, visto.as_deref())
        .map_or_else(|| remitente.to_string(), |(n, _)| n))
}

/// Deja `wa_mensajes.remitente_nombre` (lo que escribieron otros) con el nombre de [`Remitentes`]. `solo`: solo
/// estos remitentes (los de lo que acaba de llegar); `None`: todos. Solo escribe donde el nombre cambia, un
/// remitente a la vez (la base no queda tomada mientras calcula). Devuelve cuántos remitentes cambiaron.
pub async fn poner_remitentes(
    pool: &SqlitePool,
    org: &str,
    solo: Option<&[String]>,
) -> Resultado<usize> {
    let mut con = pool.acquire().await?;
    let r = Remitentes::cargar(&mut con, org).await?;
    // Los nombres que tiene hoy cada remitente (del índice de Personas, sin leer los mensajes).
    let mut hoy: std::collections::BTreeMap<String, Vec<Option<String>>> = Default::default();
    let filas: Vec<(String, Option<String>)> = match solo {
        None => {
            sqlx::query_as(
                "SELECT remitente, remitente_nombre FROM wa_mensajes WHERE organizacion_id = ? AND mio = 0
                 GROUP BY remitente, remitente_nombre",
            )
            .bind(org)
            .fetch_all(&mut *con)
            .await?
        }
        Some(lista) => {
            let mut todas = Vec::new();
            for rem in lista {
                let suyas: Vec<(String, Option<String>)> = sqlx::query_as(
                    "SELECT remitente, remitente_nombre FROM wa_mensajes
                     WHERE organizacion_id = ? AND mio = 0 AND remitente = ? GROUP BY remitente_nombre",
                )
                .bind(org)
                .bind(rem)
                .fetch_all(&mut *con)
                .await?;
                todas.extend(suyas);
            }
            todas
        }
    };
    for (rem, nombre) in filas {
        hoy.entry(rem).or_default().push(nombre);
    }
    let mut cambiados = 0;
    for (rem, nombres) in hoy {
        // De varios nombres de verdad que traían sus mensajes, el mismo que antes mostraba Personas (el mayor).
        let visto = nombres
            .iter()
            .flatten()
            .filter(|n| !de_relleno(n))
            .max()
            .cloned();
        let Some((nuevo, _)) = r.nombre(&rem, visto.as_deref()) else {
            continue;
        };
        if nombres.len() == 1 && nombres[0].as_deref() == Some(nuevo.as_str()) {
            continue;
        }
        sqlx::query(
            "UPDATE wa_mensajes SET remitente_nombre = ?1
             WHERE organizacion_id = ?2 AND mio = 0 AND remitente = ?3 AND remitente_nombre IS NOT ?1",
        )
        .bind(&nuevo)
        .bind(org)
        .bind(&rem)
        .execute(&mut *con)
        .await?;
        cambiados += 1;
    }
    Ok(cambiados)
}

/// Los chats de una persona que hay (en el buzón del motor y en BuildDesk).
pub async fn chats_de_personas(pool: &SqlitePool, org: &str) -> Resultado<Vec<String>> {
    let todos: Vec<String> = sqlx::query_scalar(
        "SELECT jid FROM wa_motor_chats WHERE organizacion_id = ?1 AND es_grupo = 0
         UNION SELECT canal_id FROM wa_chats WHERE organizacion_id = ?1 AND es_grupo = 0",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    Ok(todos
        .into_iter()
        .filter(|c| es_persona(numeros::jid_de(c)))
        .collect())
}

/// Pone el nombre a todos los chats de una persona (al conectar, al llegar la agenda, al cambiar una ficha) y, desde
/// la versión 0.3.6, a quien escribió cada mensaje ([`poner_remitentes`]). Cada cambio es corto: no tiene la base
/// tomada mientras calcula. Devuelve cuántos chats y remitentes cambiaron.
pub async fn poner_todos(pool: &SqlitePool, org: &str) -> Resultado<usize> {
    let chats = chats_de_personas(pool, org).await?;
    let mut con = pool.acquire().await?;
    let n = poner_nombres(&mut con, org, &chats).await?;
    drop(con);
    Ok(n + poner_remitentes(pool, org, None).await?)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const ORG: &str = "00000000-0000-4000-8000-000000000001";
    const OBRA: &str = "573000000002";
    const CASA: &str = "573000000003";
    const ANA: &str = "573000000011@s.whatsapp.net";
    const ANA_LID: &str = "100000000000011@lid";

    async fn banco() -> (::pruebas::Temporal, SqlitePool) {
        let tmp = ::pruebas::carpeta();
        let pool = nucleo::base::abrir(&tmp.path().join("tablero.db"))
            .await
            .unwrap();
        sqlx::query("INSERT INTO organizaciones VALUES (?, 'x', '2026-01-01')")
            .bind(ORG)
            .execute(&pool)
            .await
            .unwrap();
        (tmp, pool)
    }

    /// Un chat de una persona en el buzón y en BuildDesk (sin nombre, como quedaron los del usuario), de un número.
    async fn chat(pool: &SqlitePool, jid: &str, propio: &str) {
        for sql in [
            "INSERT INTO wa_motor_chats (organizacion_id, jid, es_grupo) VALUES (?1, ?2, 0)",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, creado) VALUES (?2, ?1, ?2, 0, 'x')",
            "INSERT INTO wa_chat_numeros (organizacion_id, chat_jid, numero) VALUES (?1, ?2, ?3)",
        ] {
            sqlx::query(sql)
                .bind(ORG)
                .bind(jid)
                .bind(propio)
                .execute(pool)
                .await
                .unwrap();
        }
    }

    async fn nombres(pool: &SqlitePool, jid: &str) -> (Option<String>, Option<String>) {
        poner_todos(pool, ORG).await.unwrap();
        let buzon = sqlx::query_scalar("SELECT nombre FROM wa_motor_chats WHERE jid = ?")
            .bind(jid)
            .fetch_one(pool)
            .await
            .unwrap();
        let tablero = sqlx::query_scalar("SELECT nombre FROM wa_chats WHERE canal_id = ?")
            .bind(jid)
            .fetch_one(pool)
            .await
            .unwrap();
        (buzon, tablero)
    }

    async fn anotar_uno(pool: &SqlitePool, propio: &str, c: Contacto) {
        let mut con = pool.acquire().await.unwrap();
        anotar(&mut con, ORG, propio, &[c]).await.unwrap();
    }

    #[test]
    fn el_numero_sale_con_formato_y_se_reconoce_como_relleno() {
        assert_eq!(formato("573000000001"), "+57 300 000 0001");
        assert_eq!(formato("13000000001"), "+1 300 000 0001");
        assert_eq!(formato("34600000001"), "+34600000001");
        for n in [
            "+57 300 000 0001",
            "573000000001",
            "",
            "  ",
            "Contacto de WhatsApp (…0042)",
        ] {
            assert!(de_relleno(n), "{n}");
        }
        assert!(!de_relleno("Ana Ruiz"));
        assert!(!de_relleno("Ing. 2"));
    }

    /// Versión 3.6 (n.º 430): con dos números propios que tienen a la misma persona con distinto nombre, el nombre
    /// no cambia cuando llega algo por el otro número (antes ganaba el último que se tocó).
    #[tokio::test]
    async fn con_dos_numeros_propios_el_nombre_no_baila() {
        let (_tmp, pool) = banco().await;
        chat(&pool, ANA, OBRA).await;
        sqlx::query(
            "INSERT INTO wa_chat_numeros (organizacion_id, chat_jid, numero) VALUES (?, ?, ?)",
        )
        .bind(ORG)
        .bind(ANA)
        .bind(CASA)
        .execute(&pool)
        .await
        .unwrap();
        for (propio, agenda) in [(OBRA, "Ana Ruiz (obra)"), (CASA, "Ana")] {
            anotar_uno(
                &pool,
                propio,
                Contacto {
                    jid: ANA.into(),
                    agenda: Some(agenda.into()),
                    ..Default::default()
                },
            )
            .await;
        }
        let remitente = || async {
            let mut con = pool.acquire().await.unwrap();
            Remitentes::cargar(&mut con, ORG)
                .await
                .unwrap()
                .nombre("573000000011", None)
                .unwrap()
                .0
        };
        let mut vistos = Vec::new();
        // Llega algo por un número y luego por el otro: cada vez se toca `actualizado` de esa fila.
        for propio in [OBRA, CASA, OBRA] {
            sqlx::query(
                "UPDATE wa_contactos SET actualizado = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+' || ?1 || ' seconds')
                 WHERE propio = ?2",
            )
            .bind(vistos.len() as i64 + 1)
            .bind(propio)
            .execute(&pool)
            .await
            .unwrap();
            vistos.push((remitente().await, nombres(&pool, ANA).await.0.unwrap()));
        }
        assert!(vistos.iter().all(|v| *v == vistos[0]), "{vistos:?}");
    }

    #[tokio::test]
    async fn el_orden_es_ficha_agenda_chat_el_suyo_y_el_numero() {
        let (_tmp, pool) = banco().await;
        chat(&pool, ANA, OBRA).await;
        let esperado = |n: &str| (Some(n.to_string()), Some(n.to_string()));
        assert_eq!(nombres(&pool, ANA).await, esperado("+57 300 000 0011"));
        let base = Contacto {
            jid: ANA.into(),
            ..Default::default()
        };
        anotar_uno(
            &pool,
            OBRA,
            Contacto {
                pushname: Some("Anita 👷".into()),
                ..base.clone()
            },
        )
        .await;
        assert_eq!(nombres(&pool, ANA).await, esperado("Anita 👷"));
        anotar_uno(
            &pool,
            OBRA,
            Contacto {
                nombre_chat: Some("Ana (chat)".into()),
                ..base.clone()
            },
        )
        .await;
        assert_eq!(nombres(&pool, ANA).await, esperado("Ana (chat)"));
        anotar_uno(
            &pool,
            OBRA,
            Contacto {
                agenda: Some(" Ana Ruiz Residente ".into()),
                ..base.clone()
            },
        )
        .await;
        assert_eq!(nombres(&pool, ANA).await, esperado("Ana Ruiz Residente"));
        // Lo vacío no borra lo que ya se sabía.
        anotar_uno(
            &pool,
            OBRA,
            Contacto {
                agenda: Some("  ".into()),
                ..base.clone()
            },
        )
        .await;
        assert_eq!(nombres(&pool, ANA).await, esperado("Ana Ruiz Residente"));
        // Una ficha que solo tiene el número no manda; una con nombre sí.
        for (id, nombre) in [("p1", "+573000000011")] {
            sqlx::query(
                "INSERT INTO personas (id, organizacion_id, nombre, creada) VALUES (?, ?, ?, 'x')",
            )
            .bind(id)
            .bind(ORG)
            .bind(nombre)
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO persona_contactos (organizacion_id, persona_id, tipo, valor, origen, creado)
                 VALUES (?, ?, 'wa', '573000000011', 'auto', 'x')",
            )
            .bind(ORG)
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        }
        assert_eq!(nombres(&pool, ANA).await, esperado("Ana Ruiz Residente"));
        sqlx::query("UPDATE personas SET nombre = 'Ingeniera Ana (interventoría)' WHERE id = 'p1'")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            nombres(&pool, ANA).await,
            esperado("Ingeniera Ana (interventoría)")
        );
        // Si la borran de la agenda, queda el nombre del chat.
        sqlx::query("DELETE FROM personas")
            .execute(&pool)
            .await
            .unwrap();
        let mut con = pool.acquire().await.unwrap();
        quitar_agenda(&mut con, ORG, OBRA, ANA).await.unwrap();
        drop(con);
        assert_eq!(nombres(&pool, ANA).await, esperado("Ana (chat)"));
    }

    #[tokio::test]
    async fn un_chat_lid_sale_con_su_numero_y_nunca_vacio() {
        let (_tmp, pool) = banco().await;
        chat(&pool, ANA_LID, OBRA).await;
        let otro = "100000000000042@lid";
        chat(&pool, otro, OBRA).await;
        // Sin saber nada: algo legible, nunca el identificador crudo.
        let (buzon, tablero) = nombres(&pool, otro).await;
        assert_eq!(buzon.as_deref(), Some("Contacto de WhatsApp (…0042)"));
        assert_eq!(tablero, buzon);
        // El LID con su número (de la sesión o del historial): el número con formato.
        anotar_uno(
            &pool,
            OBRA,
            Contacto {
                jid: ANA.into(),
                alterno: Some(ANA_LID.into()),
                ..Default::default()
            },
        )
        .await;
        assert_eq!(
            nombres(&pool, ANA_LID).await.0.as_deref(),
            Some("+57 300 000 0011")
        );
        // La agenda está con el número y el chat con el LID: igual le llega.
        anotar_uno(
            &pool,
            OBRA,
            Contacto {
                jid: ANA.into(),
                agenda: Some("Ana Ruiz".into()),
                ..Default::default()
            },
        )
        .await;
        assert_eq!(nombres(&pool, ANA_LID).await.1.as_deref(), Some("Ana Ruiz"));
        // Y al revés: la agenda con el LID y el chat con el número.
        chat(&pool, "573000000012@s.whatsapp.net", OBRA).await;
        anotar_uno(
            &pool,
            OBRA,
            Contacto {
                jid: "100000000000012@lid".into(),
                alterno: Some("573000000012@s.whatsapp.net".into()),
                agenda: Some("Beto Maestro".into()),
                ..Default::default()
            },
        )
        .await;
        assert_eq!(
            nombres(&pool, "573000000012@s.whatsapp.net")
                .await
                .0
                .as_deref(),
            Some("Beto Maestro")
        );
        let vacios: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM wa_chats WHERE es_grupo = 0 AND TRIM(COALESCE(nombre, '')) = ''",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(vacios, 0, "ningún chat de una persona queda sin nombre");
    }

    #[tokio::test]
    async fn el_numero_no_tapa_un_nombre_que_el_chat_ya_tenia() {
        let (_tmp, pool) = banco().await;
        chat(&pool, ANA, OBRA).await;
        sqlx::query("UPDATE wa_chats SET nombre = 'Ana (del conector viejo)'")
            .execute(&pool)
            .await
            .unwrap();
        let (buzon, tablero) = nombres(&pool, ANA).await;
        assert_eq!(buzon.as_deref(), Some("+57 300 000 0011"));
        assert_eq!(tablero.as_deref(), Some("Ana (del conector viejo)"));
        // Un nombre de verdad sí lo cambia.
        anotar_uno(
            &pool,
            OBRA,
            Contacto {
                jid: ANA.into(),
                agenda: Some("Ana Ruiz".into()),
                ..Default::default()
            },
        )
        .await;
        assert_eq!(nombres(&pool, ANA).await.1.as_deref(), Some("Ana Ruiz"));
        // Los grupos no se tocan.
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
             VALUES ('g', ?, '120363000000000001@g.us', 'Obra · comité', 1, 'x')",
        )
        .bind(ORG)
        .execute(&pool)
        .await
        .unwrap();
        poner_todos(&pool, ORG).await.unwrap();
        let grupo: String = sqlx::query_scalar("SELECT nombre FROM wa_chats WHERE id = 'g'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(grupo, "Obra · comité");
    }

    /// Dos números propios con el mismo contacto: cada chat toma el nombre de la agenda de su número.
    #[tokio::test]
    async fn dos_numeros_propios_no_mezclan_los_nombres() {
        let (_tmp, pool) = banco().await;
        let de_casa = format!("{ANA}/{CASA}");
        chat(&pool, ANA, OBRA).await;
        chat(&pool, &de_casa, CASA).await;
        for (propio, nombre) in [(OBRA, "Ana Ruiz (obra)"), (CASA, "Prima Ana")] {
            anotar_uno(
                &pool,
                propio,
                Contacto {
                    jid: ANA.into(),
                    agenda: Some(nombre.into()),
                    ..Default::default()
                },
            )
            .await;
        }
        assert_eq!(
            nombres(&pool, ANA).await.1.as_deref(),
            Some("Ana Ruiz (obra)")
        );
        assert_eq!(
            nombres(&pool, &de_casa).await.1.as_deref(),
            Some("Prima Ana")
        );
    }

    /// Versión 0.3.6 (n.º 421): quien escribe en un grupo sale con su nombre, nunca con el identificador crudo.
    #[tokio::test]
    async fn quien_escribe_sale_con_su_nombre_y_nunca_con_el_lid_crudo() {
        let (_tmp, pool) = banco().await;
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
             VALUES ('g', ?, '120363000000000001@g.us', 'Obra · comité', 1, 'x')",
        )
        .bind(ORG)
        .execute(&pool)
        .await
        .unwrap();
        // remitente, nombre que traía el mensaje.
        let mensajes = [
            ("100000000000011", None), // Ana con su LID
            ("573000000011", None),    // Ana con su número
            ("100000000000042", None), // un LID del que no se sabe nada
            ("573000000012", None),    // un número sin nombre
            ("573000000013", None),    // Beto: el que se puso y el del chat
            ("573000000014", Some("Carlos (de la copia)")),
            ("Juan Pérez", None), // de un chat exportado: se deja igual
        ];
        for (i, (rem, nombre)) in mensajes.iter().enumerate() {
            sqlx::query(
                "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio,
                     fecha, texto, tipo, creado)
                 VALUES (?1, ?2, 'g', ?1, ?3, ?4, 0, '2026-12-16T10:00:00Z', 'hola', 'texto', 'x')",
            )
            .bind(format!("m{i}"))
            .bind(ORG)
            .bind(rem)
            .bind(nombre)
            .execute(&pool)
            .await
            .unwrap();
        }
        anotar_uno(
            &pool,
            OBRA,
            Contacto {
                jid: ANA.into(),
                alterno: Some(ANA_LID.into()),
                agenda: Some("Ana Ruiz".into()),
                pushname: Some("Anita".into()),
                ..Default::default()
            },
        )
        .await;
        anotar_uno(
            &pool,
            OBRA,
            Contacto {
                jid: "573000000013@s.whatsapp.net".into(),
                nombre_chat: Some("Chat de Beto".into()),
                pushname: Some("Beto Maestro".into()),
                ..Default::default()
            },
        )
        .await;
        let nombre = |rem: &'static str| {
            let pool = pool.clone();
            async move {
                sqlx::query_scalar::<_, Option<String>>(
                    "SELECT remitente_nombre FROM wa_mensajes WHERE remitente = ?",
                )
                .bind(rem)
                .fetch_one(&pool)
                .await
                .unwrap()
            }
        };
        assert!(poner_todos(&pool, ORG).await.unwrap() >= 5);
        assert_eq!(nombre("100000000000011").await.as_deref(), Some("Ana Ruiz"));
        assert_eq!(nombre("573000000011").await.as_deref(), Some("Ana Ruiz"));
        assert_eq!(
            nombre("100000000000042").await.as_deref(),
            Some("Contacto de WhatsApp (…0042)")
        );
        assert_eq!(
            nombre("573000000012").await.as_deref(),
            Some("+57 300 000 0012")
        );
        assert_eq!(
            nombre("573000000013").await.as_deref(),
            Some("Beto Maestro")
        );
        assert_eq!(
            nombre("573000000014").await.as_deref(),
            Some("Carlos (de la copia)")
        );
        assert_eq!(nombre("Juan Pérez").await, None);
        // Otra vuelta no cambia nada (no reescribe la base cada vez).
        assert_eq!(poner_remitentes(&pool, ORG, None).await.unwrap(), 0);

        // La ficha manda: con el número o con el LID, el mismo nombre.
        sqlx::query("INSERT INTO personas (id, organizacion_id, nombre, creada) VALUES ('p1', ?, 'Ing. Ana', 'x')")
            .bind(ORG)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO persona_contactos (organizacion_id, persona_id, tipo, valor, origen, creado)
             VALUES (?, 'p1', 'wa', '573000000011', 'manual', 'x')",
        )
        .bind(ORG)
        .execute(&pool)
        .await
        .unwrap();
        poner_todos(&pool, ORG).await.unwrap();
        assert_eq!(nombre("100000000000011").await.as_deref(), Some("Ing. Ana"));
        assert_eq!(nombre("573000000011").await.as_deref(), Some("Ing. Ana"));
        // Lo que acaba de llegar de uno solo.
        let r = {
            let mut con = pool.acquire().await.unwrap();
            Remitentes::cargar(&mut con, ORG).await.unwrap()
        };
        assert_eq!(r.numero("100000000000011").as_deref(), Some("573000000011"));
        assert_eq!(r.numero("100000000000042"), None);
        assert_eq!(
            nombre_remitente(&pool, ORG, "100000000000042")
                .await
                .unwrap(),
            "Contacto de WhatsApp (…0042)"
        );
        assert_eq!(legible("100000000000042"), "Contacto de WhatsApp (…0042)");
        assert_eq!(legible("573000000012"), "+57 300 000 0012");
        assert_eq!(legible("ana@obra.example"), "ana@obra.example");
    }
}
