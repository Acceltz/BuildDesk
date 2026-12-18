//! Versión 3.7: los avisos de Windows de lo que llega (08-decisiones n.º 452-456).
//!
//! Un aviso por cada mensaje de WhatsApp o correo **nuevo** de otra persona, en el momento: nunca el historial, lo
//! importado ni la primera descarga. De WhatsApp solo avisa lo que el motor anotó como llegado en vivo
//! (`motor::Panel::tomar_para_avisar`); del correo, lo que entra a la base después de abrir BuildDesk, de una cuenta
//! que ya terminó su primera lectura, con fecha de los últimos dos días.
//!
//! La regla de qué avisa ([`avisa_whatsapp`], [`avisa_correo`] y [`Rafagas`]) es pura: se prueba sin mostrar nada.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::Serialize;
use whatsapp::motor::fotos;

use super::{Datos, R};

fn texto(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

/// Mensajes seguidos del mismo chat con menos de esto entre uno y otro salen en un solo aviso.
pub const RAFAGA: Duration = Duration::from_secs(20);
/// Un mensaje que llega «en vivo» pero se escribió hace más de esto (el celular estuvo apagado, el PC dormido) no avisa.
pub const VIEJO: chrono::TimeDelta = chrono::TimeDelta::minutes(30);

/// Qué chats de WhatsApp avisan (Sistema › Avisos; `[avisos] whatsapp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NivelWhatsapp {
    Todos,
    /// Los de trabajo y los vigilados.
    Trabajo,
    Vigilados,
    Ninguno,
}

impl NivelWhatsapp {
    pub fn de(texto: &str) -> Self {
        match texto {
            "todos" => Self::Todos,
            "vigilados" => Self::Vigilados,
            "ninguno" => Self::Ninguno,
            // Versión 3.7 (n.º 467): si no se dice otra cosa, solo los de trabajo (y los vigilados).
            _ => Self::Trabajo,
        }
    }
}

/// Qué correos avisan (`[avisos] correo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NivelCorreo {
    /// Lo que escribe una persona (nunca los automáticos ni los boletines).
    Personas,
    /// Solo los urgentes (P1).
    Urgentes,
    Ninguno,
}

impl NivelCorreo {
    pub fn de(texto: &str) -> Self {
        match texto {
            "urgentes" => Self::Urgentes,
            "ninguno" => Self::Ninguno,
            _ => Self::Personas,
        }
    }
}

/// Lo que importa de un chat para saber si avisa.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DelChat {
    pub trabajo: bool,
    pub vigilado: bool,
    pub silenciado: bool,
}

/// ¿Avisa un mensaje nuevo de otro en este chat? `abierto_al_frente`: el usuario tiene ese chat abierto y la ventana
/// de BuildDesk al frente (ya lo está viendo).
pub fn avisa_whatsapp(nivel: NivelWhatsapp, chat: DelChat, abierto_al_frente: bool) -> bool {
    if chat.silenciado || abierto_al_frente {
        return false;
    }
    match nivel {
        NivelWhatsapp::Todos => true,
        NivelWhatsapp::Trabajo => chat.trabajo || chat.vigilado,
        NivelWhatsapp::Vigilados => chat.vigilado,
        NivelWhatsapp::Ninguno => false,
    }
}

/// ¿Avisa un correo nuevo? `origen`: persona, automatico o boletin; `prioridad`: P1…P4.
pub fn avisa_correo(nivel: NivelCorreo, origen: &str, prioridad: Option<&str>) -> bool {
    if origen != "persona" {
        return false;
    }
    match nivel {
        NivelCorreo::Personas => true,
        NivelCorreo::Urgentes => prioridad == Some("P1"),
        NivelCorreo::Ninguno => false,
    }
}

/// Junta los mensajes seguidos de un mismo chat en un aviso: «3 mensajes nuevos». El aviso nuevo reemplaza al de
/// antes del mismo chat en la esquina de Windows.
#[derive(Debug, Default)]
pub struct Rafagas(HashMap<String, (Instant, u32)>);

impl Rafagas {
    /// Suma `n` mensajes de `chat` llegados a las `ahora` y devuelve cuántos lleva la ráfaga: si el anterior llegó
    /// hace más de [`RAFAGA`], empieza otra.
    pub fn sumar(&mut self, chat: &str, n: u32, ahora: Instant) -> u32 {
        self.0
            .retain(|_, (cuando, _)| ahora.saturating_duration_since(*cuando) <= RAFAGA);
        let e = self.0.entry(chat.to_string()).or_insert((ahora, 0));
        e.0 = ahora;
        e.1 += n;
        e.1
    }
}

/// Un mensaje de WhatsApp que llegó en vivo, con lo necesario para su aviso.
#[derive(Debug, Clone, PartialEq)]
pub struct Llegado {
    pub chat_id: String,
    /// El nombre del chat o del grupo.
    pub chat: String,
    pub es_grupo: bool,
    pub de_chat: DelChat,
    /// Quién escribió (el nombre de la 0.3.6; nunca un LID).
    pub quien: String,
    /// La primera línea del mensaje (o qué archivo es).
    pub texto: String,
    /// La foto de perfil de quien escribió o, si no, la del grupo.
    pub foto: Option<PathBuf>,
}

/// La primera línea de un mensaje, corta; si no tiene texto, qué es.
pub fn primera_linea(texto: &str, tipo: &str) -> String {
    let linea = texto
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    if linea.is_empty() {
        return match tipo {
            "image" => "Foto",
            "video" | "gif" => "Video",
            "audio" | "ptt" => "Audio",
            "sticker" => "Sticker",
            "document" => "Documento",
            _ => "Mensaje",
        }
        .to_string();
    }
    let mut corto: String = linea.chars().take(120).collect();
    if linea.chars().count() > 120 {
        corto.push('…');
    }
    corto
}

type FilaLlegado = (
    String,
    Option<String>,
    String,
    bool,
    bool,
    bool,
    bool,
    String,
    Option<String>,
    String,
    String,
    bool,
    String,
);

/// Busca en la base los mensajes que el motor anotó como llegados en vivo (chat y mensaje del buzón). Devuelve los
/// que ya están guardados y son de otra persona, y aparte los que todavía no se han guardado (se vuelven a buscar en
/// la próxima vuelta). Versión 3.7 (n.º 480): lo que no avisa por el nivel (`nivel`) o porque el chat está silenciado
/// se deja antes de buscar el nombre y la foto.
pub async fn whatsapp_llegados(
    d: &Datos,
    vivos: &[(String, String)],
    nivel: NivelWhatsapp,
) -> R<(Vec<Llegado>, Vec<(String, String)>)> {
    let ahora = chrono::Utc::now();
    let (mut llegados, mut faltan) = (Vec::new(), Vec::new());
    for (jid, id) in vivos {
        let fila: Option<FilaLlegado> = sqlx::query_as(
            "SELECT w.id, w.nombre, w.canal_id, w.es_grupo, w.marca = 'trabajo', w.vigilado, w.silenciado,
                    m.remitente, m.remitente_nombre, m.texto, m.tipo, m.mio, m.fecha
             FROM wa_chats w JOIN wa_mensajes m ON m.chat_id = w.id AND m.canal_id = ?3
             WHERE w.organizacion_id = ?1 AND w.canal_id = ?2",
        )
        .bind(d.org())
        .bind(jid)
        .bind(id)
        .fetch_optional(&d.pool)
        .await
        .map_err(texto)?;
        let Some((
            chat_id,
            nombre,
            canal_id,
            es_grupo,
            trabajo,
            vigilado,
            silenciado,
            remitente,
            remitente_nombre,
            texto_m,
            tipo,
            mio,
            fecha,
        )) = fila
        else {
            faltan.push((jid.clone(), id.clone()));
            continue;
        };
        let reciente =
            chrono::DateTime::parse_from_rfc3339(&fecha).is_ok_and(|f| ahora - f.to_utc() <= VIEJO);
        let de_chat = DelChat {
            trabajo,
            vigilado,
            silenciado,
        };
        if mio || !reciente || !avisa_whatsapp(nivel, de_chat, false) {
            continue;
        }
        let chat = nombre
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "WhatsApp".to_string());
        // El nombre de la 0.3.6 (n.º 421): ya puesto en el mensaje o, si todavía no, calculado ahora; nunca un LID.
        let quien = if !es_grupo {
            chat.clone()
        } else if let Some(n) = remitente_nombre.filter(|n| !n.trim().is_empty()) {
            whatsapp::contactos::legible(&n)
        } else {
            let n = whatsapp::contactos::nombre_remitente(&d.pool, d.org(), &remitente)
                .await
                .unwrap_or_else(|_| remitente.clone());
            whatsapp::contactos::legible(&n)
        };

        let mut candidatos = Vec::new();
        if es_grupo {
            candidatos.extend(jids_de_numero(d, &remitente).await?);
        }
        candidatos.push(whatsapp::numeros::jid_de(&canal_id).to_string());
        let foto = foto_de(d, &candidatos).await?;
        llegados.push(Llegado {
            chat_id,
            chat,
            es_grupo,
            de_chat,
            quien,
            texto: primera_linea(&texto_m, &tipo),
            foto,
        });
    }
    Ok((llegados, faltan))
}

/// Las dos formas de un número para WhatsApp (vacío si no tiene dígitos).
fn formas_de_numero(numero: &str) -> Vec<String> {
    let digitos: String = numero.chars().filter(char::is_ascii_digit).collect();
    if digitos.is_empty() {
        return Vec::new();
    }
    vec![
        format!("{digitos}@s.whatsapp.net"),
        format!("{digitos}@lid"),
    ]
}

/// Las formas con que WhatsApp nombra a alguien (su número y su identificador interno, si se sabe la pareja).
async fn jids_de_numero(d: &Datos, numero: &str) -> R<Vec<String>> {
    let formas = formas_de_numero(numero);
    if formas.is_empty() {
        return Ok(Vec::new());
    }
    let mut todas: Vec<String> = formas.clone();
    let otras: Vec<String> = sqlx::query_scalar(
        "SELECT alterno FROM wa_contactos WHERE organizacion_id = ?1 AND jid IN (?2, ?3) AND alterno IS NOT NULL
         UNION SELECT jid FROM wa_contactos WHERE organizacion_id = ?1 AND alterno IN (?2, ?3)",
    )
    .bind(d.org())
    .bind(&formas[0])
    .bind(&formas[1])
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    for o in otras {
        if !todas.contains(&o) {
            todas.push(o);
        }
    }
    Ok(todas)
}

/// La foto de perfil guardada del primero de estos chats que tenga una (la ruta completa, dentro de
/// `datos\whatsapp\fotos`).
async fn foto_de(d: &Datos, jids: &[String]) -> R<Option<PathBuf>> {
    let raiz = fotos::carpeta(&d.carpeta).canonicalize().ok();
    for jid in jids {
        let filas: Vec<(String, String)> = sqlx::query_as(
            "SELECT cuenta_id, archivo FROM wa_fotos
             WHERE organizacion_id = ? AND jid = ? AND archivo IS NOT NULL ORDER BY revisada DESC",
        )
        .bind(d.org())
        .bind(jid)
        .fetch_all(&d.pool)
        .await
        .map_err(texto)?;
        for (cuenta, archivo) in filas {
            if archivo.contains(['/', '\\', ':']) || archivo == ".." {
                continue;
            }
            let Ok(ruta) = fotos::carpeta_de(&d.carpeta, &cuenta)
                .join(&archivo)
                .canonicalize()
            else {
                continue;
            };
            if raiz.as_ref().is_some_and(|r| ruta.starts_with(r)) && ruta.is_file() {
                // Sin el «\\?\» de la ruta canónica: Windows no lo entiende en el aviso.
                return Ok(Some(fotos::carpeta_de(&d.carpeta, &cuenta).join(archivo)));
            }
        }
    }
    Ok(None)
}

/// Para «Probar un aviso»: la foto de perfil guardada más reciente, si hay alguna.
pub async fn alguna_foto(d: &Datos) -> R<Option<PathBuf>> {
    let jids: Vec<String> = sqlx::query_scalar(
        "SELECT jid FROM wa_fotos WHERE organizacion_id = ? AND archivo IS NOT NULL ORDER BY revisada DESC LIMIT 20",
    )
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    foto_de(d, &jids).await
}

/// Los números de WhatsApp (como chat) de la ficha de Personas que tiene este correo.
async fn jids_de_correo(d: &Datos, correo: &str) -> R<Vec<String>> {
    let numeros: Vec<String> = sqlx::query_scalar(
        "SELECT w.valor FROM persona_contactos c JOIN persona_contactos w
             ON w.persona_id = c.persona_id AND w.organizacion_id = c.organizacion_id AND w.tipo = 'wa'
         WHERE c.organizacion_id = ? AND c.tipo = 'correo' AND c.valor = ?",
    )
    .bind(d.org())
    .bind(correo.trim().to_lowercase())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    let mut jids = Vec::new();
    for n in numeros {
        jids.extend(jids_de_numero(d, &n).await?);
    }
    Ok(jids)
}

/// La foto de quien envía un correo: la de WhatsApp de su ficha de Personas, si tiene. Nunca de afuera (Gravatar ni
/// nada): los correos de sus contactos no salen del PC.
pub async fn foto_de_correo(d: &Datos, correo: &str) -> R<Option<PathBuf>> {
    let jids = jids_de_correo(d, correo).await?;
    foto_de(d, &jids).await
}

/// Para la lista de correos: de cada remitente que tiene foto, el chat de WhatsApp de esa foto (la pantalla la pide
/// con `foto_chat`, como la de los chats).
/// Versión 3.7 (n.º 480): tres consultas para toda la lista (antes, varias por cada remitente): los números de cada
/// correo, las otras formas de esos números y cuáles tienen foto. El orden es el de [`foto_de_correo`].
pub async fn fotos_remitentes(d: &Datos, correos: &[String]) -> R<HashMap<String, String>> {
    let mut r = HashMap::new();
    let unicos: HashSet<String> = correos
        .iter()
        .map(|c| c.trim().to_lowercase())
        .filter(|c| !c.is_empty())
        .take(500)
        .collect();
    if unicos.is_empty() {
        return Ok(r);
    }
    let lista = |v: Vec<&String>| serde_json::to_string(&v).unwrap_or_default();
    let numeros: Vec<(String, String)> = sqlx::query_as(
        "SELECT c.valor, w.valor FROM persona_contactos c JOIN persona_contactos w
             ON w.persona_id = c.persona_id AND w.organizacion_id = c.organizacion_id AND w.tipo = 'wa'
         WHERE c.organizacion_id = ? AND c.tipo = 'correo' AND c.valor IN (SELECT value FROM json_each(?))",
    )
    .bind(d.org())
    .bind(lista(unicos.iter().collect()))
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    let todas: Vec<String> = numeros
        .iter()
        .flat_map(|(_, n)| formas_de_numero(n))
        .collect();
    let pares: Vec<(String, String)> = sqlx::query_as(
        "SELECT jid, alterno FROM wa_contactos WHERE organizacion_id = ?1 AND alterno IS NOT NULL
           AND (jid IN (SELECT value FROM json_each(?2)) OR alterno IN (SELECT value FROM json_each(?2)))",
    )
    .bind(d.org())
    .bind(lista(todas.iter().collect()))
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    let mut candidatos: Vec<(String, Vec<String>)> = Vec::new();
    for (correo, n) in &numeros {
        let f = formas_de_numero(n);
        let mut jids = f.clone();
        for (jid, alterno) in &pares {
            let otro = if f.contains(jid) {
                alterno
            } else if f.contains(alterno) {
                jid
            } else {
                continue;
            };
            if !jids.contains(otro) {
                jids.push(otro.clone());
            }
        }
        candidatos.push((correo.clone(), jids));
    }
    let buscar: Vec<&String> = candidatos.iter().flat_map(|(_, j)| j).collect();
    let con_foto: HashSet<String> = sqlx::query_scalar(
        "SELECT DISTINCT jid FROM wa_fotos WHERE organizacion_id = ? AND archivo IS NOT NULL
           AND jid IN (SELECT value FROM json_each(?))",
    )
    .bind(d.org())
    .bind(lista(buscar))
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?
    .into_iter()
    .collect();
    for (correo, jids) in candidatos {
        if r.contains_key(&correo) {
            continue;
        }
        if let Some(j) = jids.into_iter().find(|j| con_foto.contains(j)) {
            r.insert(correo, j);
        }
    }
    Ok(r)
}

/// Hasta dónde se miró el correo para avisar: lo que entre después y las cuentas que ya terminaron su primera lectura.
#[derive(Debug, Clone, Default)]
pub struct MarcaCorreo {
    hasta: i64,
    cuentas: HashSet<String>,
}

async fn cuentas_leidas(d: &Datos) -> R<HashSet<String>> {
    let lista: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM cuentas_correo WHERE organizacion_id = ? AND ultima_sincronizacion IS NOT NULL",
    )
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    Ok(lista.into_iter().collect())
}

/// Al abrir: desde aquí avisa (nada de lo que ya estaba).
pub async fn marca_correo(d: &Datos) -> R<MarcaCorreo> {
    let hasta: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(rowid), 0) FROM correos")
        .fetch_one(&d.pool)
        .await
        .map_err(texto)?;
    Ok(MarcaCorreo {
        hasta,
        cuentas: cuentas_leidas(d).await?,
    })
}

/// Un correo nuevo para avisar.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CorreoNuevo {
    pub id: String,
    pub quien: String,
    pub remitente: String,
    pub asunto: String,
    pub origen: String,
    pub prioridad: Option<String>,
}

/// Los correos recibidos que entraron desde la última vez (de otras personas, no de una cuenta propia), solo de las
/// cuentas que ya habían terminado su primera lectura y con fecha de los últimos dos días.
pub async fn correos_nuevos(d: &Datos, marca: &mut MarcaCorreo) -> R<Vec<CorreoNuevo>> {
    type Fila = (
        i64,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        Option<String>,
        Option<String>,
    );
    let filas: Vec<Fila> = sqlx::query_as(
        "SELECT c.rowid, c.id, c.cuenta_id, c.remitente_nombre, c.remitente, c.asunto, c.origen, c.prioridad, c.fecha
         FROM correos c
         WHERE c.organizacion_id = ? AND c.rowid > ? AND c.carpeta = 'recibidos'
           AND NOT EXISTS (SELECT 1 FROM cuentas_correo k
                           WHERE k.organizacion_id = c.organizacion_id AND LOWER(k.direccion) = LOWER(c.remitente))
         ORDER BY c.rowid",
    )
    .bind(d.org())
    .bind(marca.hasta)
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    let desde = chrono::Utc::now() - chrono::TimeDelta::days(2);
    let mut nuevos = Vec::new();
    for (rowid, id, cuenta, nombre, remitente, asunto, origen, prioridad, fecha) in filas {
        marca.hasta = marca.hasta.max(rowid);
        let reciente = fecha
            .as_deref()
            .and_then(|f| chrono::DateTime::parse_from_rfc3339(f).ok())
            .is_some_and(|f| f.to_utc() >= desde);
        if !marca.cuentas.contains(&cuenta) || !reciente {
            continue;
        }
        let remitente = remitente.unwrap_or_default();
        nuevos.push(CorreoNuevo {
            id,
            quien: nombre
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| remitente.clone()),
            remitente,
            asunto: asunto
                .filter(|a| !a.trim().is_empty())
                .unwrap_or_else(|| "(sin asunto)".into()),
            origen,
            prioridad,
        });
    }
    // Una cuenta que termina ahora su primera lectura avisa desde la próxima vez (lo de esta vuelta es historial).
    marca.cuentas = cuentas_leidas(d).await?;
    Ok(nuevos)
}

/// «Silenciar avisos» de un chat (o quitarlo).
pub async fn silenciar(d: &Datos, chat_id: &str, si: bool) -> R<()> {
    whatsapp::chats::silenciar(&d.pool, d.org(), chat_id, si)
        .await
        .map_err(texto)
}

/// Sistema › Avisos: se guarda en config.toml sin reabrir BuildDesk (los avisos leen el archivo).
pub fn poner_niveles(d: &Datos, whatsapp: &str, correo: &str) -> R<()> {
    let ruta = d.carpeta.config();
    let mut c = nucleo::config::Config::cargar(&ruta).map_err(texto)?;
    c.avisos.whatsapp = whatsapp.to_string();
    c.avisos.correo = correo.to_string();
    c.guardar(&ruta).map_err(texto)
}

/// 0.4.3: cómo está el interruptor «Avisos de Windows» (Sistema › Avisos y la campanita del pie del menú).
#[derive(Debug, Serialize, PartialEq)]
pub struct AvisosWindows {
    /// Apagados ahora: no sale ningún aviso de Windows.
    pub apagados: bool,
    /// Si es por un rato («Silenciar por…»), hasta cuándo («AAAA-MM-DDTHH:MM:SS», hora del PC).
    pub hasta: Option<String>,
}

pub fn avisos_windows(d: &Datos) -> AvisosWindows {
    avisos_windows_a(d, chrono::Local::now().naive_local())
}

fn avisos_windows_a(d: &Datos, ahora: chrono::NaiveDateTime) -> AvisosWindows {
    let a = nucleo::config::Config::cargar(&d.carpeta.config())
        .map(|c| c.avisos)
        .unwrap_or_else(|_| d.config.avisos.clone());
    let apagados = a.apagados_a(ahora);
    AvisosWindows {
        apagados,
        hasta: a
            .hasta()
            .filter(|_| apagados)
            .map(|h| h.format(nucleo::config::HORA_SILENCIO).to_string()),
    }
}

/// 0.4.3: el interruptor «Avisos de Windows». Apagarlo con `por`: «hora» (1 hora), «manana» (hasta las 7:00 que
/// vienen) o «siempre» / nada (hasta que los vuelva a prender). Se guarda en config.toml sin reabrir BuildDesk.
pub fn poner_avisos_windows(d: &Datos, prendidos: bool, por: Option<&str>) -> R<AvisosWindows> {
    poner_avisos_windows_a(d, prendidos, por, chrono::Local::now().naive_local())
}

fn poner_avisos_windows_a(
    d: &Datos,
    prendidos: bool,
    por: Option<&str>,
    ahora: chrono::NaiveDateTime,
) -> R<AvisosWindows> {
    let hasta = match (prendidos, por.unwrap_or("siempre")) {
        (true, _) | (false, "siempre") => None,
        (false, "hora") => Some(ahora + chrono::TimeDelta::hours(1)),
        (false, "manana") => {
            let siete = ahora.date().and_hms_opt(7, 0, 0).ok_or("hora no válida")?;
            Some(if ahora < siete {
                siete
            } else {
                siete + chrono::TimeDelta::days(1)
            })
        }
        (false, otro) => return Err(format!("«{otro}» no es un tiempo para silenciar")),
    };
    let ruta = d.carpeta.config();
    let mut c = nucleo::config::Config::cargar(&ruta).map_err(texto)?;
    c.avisos.prendidos = prendidos;
    c.avisos.silencio_hasta = hasta.map_or(String::new(), |h| {
        h.format(nucleo::config::HORA_SILENCIO).to_string()
    });
    c.guardar(&ruta).map_err(texto)?;
    Ok(avisos_windows_a(d, ahora))
}

/// Los niveles como están en config.toml ahora.
pub fn niveles(d: &Datos) -> (NivelWhatsapp, NivelCorreo) {
    let a = nucleo::config::Config::cargar(&d.carpeta.config())
        .map(|c| c.avisos)
        .unwrap_or_else(|_| d.config.avisos.clone());
    (NivelWhatsapp::de(&a.whatsapp), NivelCorreo::de(&a.correo))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const T: DelChat = DelChat {
        trabajo: true,
        vigilado: false,
        silenciado: false,
    };
    const P: DelChat = DelChat {
        trabajo: false,
        vigilado: false,
        silenciado: false,
    };
    const V: DelChat = DelChat {
        trabajo: false,
        vigilado: true,
        silenciado: false,
    };

    #[test]
    fn que_avisa_segun_el_nivel_el_silencio_y_el_chat_abierto() {
        use NivelWhatsapp::*;
        for (nivel, trabajo, personal, vigilado) in [
            (Todos, true, true, true),
            (Trabajo, true, false, true),
            (Vigilados, false, false, true),
            (Ninguno, false, false, false),
        ] {
            assert_eq!(
                avisa_whatsapp(nivel, T, false),
                trabajo,
                "{nivel:?} trabajo"
            );
            assert_eq!(
                avisa_whatsapp(nivel, P, false),
                personal,
                "{nivel:?} personal"
            );
            assert_eq!(
                avisa_whatsapp(nivel, V, false),
                vigilado,
                "{nivel:?} vigilado"
            );
        }
        let silenciado = DelChat {
            silenciado: true,
            ..V
        };
        assert!(
            !avisa_whatsapp(Todos, silenciado, false),
            "silenciado nunca"
        );
        assert!(!avisa_whatsapp(Todos, T, true), "lo está viendo");
        // N.º 467: lo que no se entiende (o falta) es «solo los de trabajo», como viene.
        assert_eq!(NivelWhatsapp::de("raro"), Trabajo);
        assert_eq!(NivelWhatsapp::de("todos"), Todos);
        assert_eq!(
            NivelWhatsapp::de(&nucleo::config::Avisos::default().whatsapp),
            Trabajo
        );
    }

    #[test]
    fn que_correos_avisan() {
        use NivelCorreo::*;
        assert!(avisa_correo(Personas, "persona", Some("P3")));
        assert!(
            !avisa_correo(Personas, "automatico", Some("P1")),
            "los automáticos nunca"
        );
        assert!(!avisa_correo(Personas, "boletin", None));
        assert!(avisa_correo(Urgentes, "persona", Some("P1")));
        assert!(!avisa_correo(Urgentes, "persona", Some("P2")));
        assert!(!avisa_correo(Ninguno, "persona", Some("P1")));
        assert_eq!(NivelCorreo::de("urgentes"), Urgentes);
    }

    #[test]
    fn mensajes_seguidos_del_mismo_chat_en_un_aviso() {
        let mut r = Rafagas::default();
        let t0 = Instant::now();
        assert_eq!(r.sumar("a", 1, t0), 1);
        assert_eq!(r.sumar("a", 1, t0 + Duration::from_secs(8)), 2);
        assert_eq!(
            r.sumar("b", 1, t0 + Duration::from_secs(9)),
            1,
            "otro chat, otro aviso"
        );
        assert_eq!(
            r.sumar("a", 1, t0 + Duration::from_secs(25)),
            3,
            "cuenta desde el último"
        );
        assert_eq!(
            r.sumar("a", 2, t0 + Duration::from_secs(60)),
            2,
            "pasados 20 s empieza otro"
        );
    }

    #[test]
    fn la_primera_linea_o_que_es() {
        assert_eq!(
            primera_linea("\n  Hola ing.\nsegunda", "texto"),
            "Hola ing."
        );
        assert_eq!(primera_linea("", "image"), "Foto");
        assert_eq!(
            primera_linea(&"x".repeat(200), "texto").chars().count(),
            121
        );
    }

    #[tokio::test]
    async fn lo_llegado_en_vivo_con_quien_y_su_foto() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(tmp.path(), |_| {})
            .await
            .con_config_guardada();
        let ahora = chrono::Utc::now();
        let iso = |m: i64| {
            (ahora - chrono::TimeDelta::minutes(m))
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
        };
        d.sql("INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, vigilado, creado) VALUES
                 ('g', ?1, '120000000001@g.us', 'Comité de obra', 1, 'trabajo', 0, 'x')").await;
        for (id, mio, fecha, texto) in [
            ("M1", 0, iso(1), "Se cayó el muro\nmás detalles"),
            ("M2", 1, iso(1), "mío"),
            ("M3", 0, iso(90), "viejo"),
        ] {
            sqlx::query(
                "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio,
                     fecha, texto, tipo, creado) VALUES (?, ?, 'g', ?, '573000000001', 'Residente', ?, ?, ?, 'texto', 'x')",
            )
            .bind(id.to_lowercase())
            .bind(d.org())
            .bind(id)
            .bind(mio)
            .bind(fecha)
            .bind(texto)
            .execute(&d.pool)
            .await
            .unwrap();
        }
        // La foto de quien escribió (por su identificador interno, que la agenda junta con su número).
        let dir = fotos::carpeta_de(&d.carpeta, "n1");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("res.jpg"), b"\xFF\xD8foto").unwrap();
        d.sql(
            "INSERT INTO wa_contactos (organizacion_id, propio, jid, alterno, actualizado)
                 VALUES (?1, '57', '573000000001@s.whatsapp.net', '99887766@lid', 'x')",
        )
        .await;
        d.sql(
            "INSERT INTO wa_fotos (organizacion_id, cuenta_id, jid, archivo, revisada)
                 VALUES (?1, 'n1', '99887766@lid', 'res.jpg', 'x')",
        )
        .await;
        let vivos = [
            ("120000000001@g.us".to_string(), "M1".to_string()),
            ("120000000001@g.us".to_string(), "M2".to_string()),
            ("120000000001@g.us".to_string(), "M3".to_string()),
            ("120000000001@g.us".to_string(), "TODAVIA".to_string()),
        ];
        // N.º 480: con un nivel que no avisa (o el chat silenciado) no se busca ni el nombre ni la foto.
        let (nada, _) = whatsapp_llegados(&d, &vivos, NivelWhatsapp::Vigilados)
            .await
            .unwrap();
        assert!(nada.is_empty(), "no está vigilado");
        d.sql("UPDATE wa_chats SET silenciado = 1 WHERE id = 'g'")
            .await;
        let (nada, _) = whatsapp_llegados(&d, &vivos, NivelWhatsapp::Todos)
            .await
            .unwrap();
        assert!(nada.is_empty(), "silenciado");
        d.sql("UPDATE wa_chats SET silenciado = 0 WHERE id = 'g'")
            .await;
        let (llegados, faltan) = whatsapp_llegados(&d, &vivos, NivelWhatsapp::Trabajo)
            .await
            .unwrap();
        assert_eq!(llegados.len(), 1, "lo mío y lo viejo no avisan");
        let l = &llegados[0];
        assert_eq!(
            (l.chat.as_str(), l.quien.as_str(), l.texto.as_str()),
            ("Comité de obra", "Residente", "Se cayó el muro")
        );
        assert!(l.de_chat.trabajo && !l.de_chat.vigilado);
        assert_eq!(l.foto.as_deref(), Some(dir.join("res.jpg").as_path()));
        assert_eq!(
            faltan,
            [vivos[3].clone()],
            "lo que no se ha guardado espera"
        );
    }

    #[tokio::test]
    async fn correo_nuevo_avisa_pero_no_la_primera_lectura_ni_lo_de_antes() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(tmp.path(), |_| {})
            .await
            .con_config_guardada();
        d.sql("INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada, ultima_sincronizacion)
                 VALUES ('vieja', ?1, 'obra@contratista.example', 'imap', 'c', 'x', '2026-12-01T00:00:00Z'),
                        ('nueva', ?1, 'otra@contratista.example', 'imap', 'c', 'x', NULL)").await;
        let hoy = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let poner = |id: &'static str, cuenta: &'static str, de: &'static str, fecha: String| {
            let d = d.clone();
            async move {
                sqlx::query(
                    "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, remitente_nombre,
                         asunto, fecha, ruta_eml, creado, origen, prioridad)
                     VALUES (?, ?, ?, ?, 'recibidos', ?, 'Ana', 'Acta 7', ?, 'x.eml', 'x', 'persona', 'P2')",
                )
                .bind(id)
                .bind(d.org())
                .bind(cuenta)
                .bind(id)
                .bind(de)
                .bind(fecha)
                .execute(&d.pool)
                .await
                .unwrap();
            }
        };
        poner("antes", "vieja", "ana@entidad.example", hoy.clone()).await;
        let mut marca = marca_correo(&d).await.unwrap();
        poner("nuevo", "vieja", "ana@entidad.example", hoy.clone()).await;
        poner("primera", "nueva", "ana@entidad.example", hoy.clone()).await;
        poner(
            "viejo",
            "vieja",
            "ana@entidad.example",
            "2020-01-01T00:00:00Z".into(),
        )
        .await;
        poner("propio", "vieja", "OTRA@contratista.example", hoy.clone()).await;
        let n = correos_nuevos(&d, &mut marca).await.unwrap();
        assert_eq!(n.len(), 1, "{n:?}");
        assert_eq!((n[0].id.as_str(), n[0].quien.as_str()), ("nuevo", "Ana"));
        assert!(
            correos_nuevos(&d, &mut marca).await.unwrap().is_empty(),
            "una vez"
        );

        // La foto del remitente: la de WhatsApp de su ficha de Personas.
        assert_eq!(
            foto_de_correo(&d, "ana@entidad.example").await.unwrap(),
            None
        );
        d.sql("INSERT INTO personas (id, organizacion_id, nombre, creada) VALUES ('p', ?1, 'Ana', 'x')").await;
        d.sql("INSERT INTO persona_contactos (organizacion_id, persona_id, tipo, valor, origen, creado) VALUES
                 (?1, 'p', 'correo', 'ana@entidad.example', 'manual', 'x'), (?1, 'p', 'wa', '573000000002', 'manual', 'x')").await;
        let dir = fotos::carpeta_de(&d.carpeta, "n1");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ana.jpg"), b"\xFF\xD8").unwrap();
        d.sql(
            "INSERT INTO wa_fotos (organizacion_id, cuenta_id, jid, archivo, revisada)
                 VALUES (?1, 'n1', '573000000002@s.whatsapp.net', 'ana.jpg', 'x')",
        )
        .await;
        assert_eq!(
            foto_de_correo(&d, "Ana@Entidad.example").await.unwrap(),
            Some(dir.join("ana.jpg"))
        );
        let f = fotos_remitentes(&d, &["ana@entidad.example".into(), "x@y.example".into()])
            .await
            .unwrap();
        assert_eq!(f.len(), 1);
        assert_eq!(f["ana@entidad.example"], "573000000002@s.whatsapp.net");
        // N.º 480: también por la otra forma del número (la que junta la agenda), igual que `foto_de_correo`.
        d.sql("INSERT INTO personas (id, organizacion_id, nombre, creada) VALUES ('q', ?1, 'Beto', 'x')").await;
        d.sql("INSERT INTO persona_contactos (organizacion_id, persona_id, tipo, valor, origen, creado) VALUES
                 (?1, 'q', 'correo', 'beto@obra.example', 'manual', 'x'), (?1, 'q', 'wa', '573000000003', 'manual', 'x')").await;
        d.sql(
            "INSERT INTO wa_contactos (organizacion_id, propio, jid, alterno, actualizado)
                 VALUES (?1, '57', '573000000003@s.whatsapp.net', '55443322@lid', 'x')",
        )
        .await;
        std::fs::write(dir.join("beto.jpg"), b"\xFF\xD8").unwrap();
        d.sql(
            "INSERT INTO wa_fotos (organizacion_id, cuenta_id, jid, archivo, revisada)
                 VALUES (?1, 'n1', '55443322@lid', 'beto.jpg', 'x')",
        )
        .await;
        let f = fotos_remitentes(
            &d,
            &["beto@obra.example".into(), "ana@entidad.example".into()],
        )
        .await
        .unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!(f["beto@obra.example"], "55443322@lid");
    }

    #[tokio::test]
    async fn los_niveles_se_guardan_sin_reabrir() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(tmp.path(), |_| {})
            .await
            .con_config_guardada();
        // N.º 467: así viene, solo los de trabajo.
        assert_eq!(niveles(&d), (NivelWhatsapp::Trabajo, NivelCorreo::Personas));
        poner_niveles(&d, "vigilados", "urgentes").unwrap();
        assert_eq!(
            niveles(&d),
            (NivelWhatsapp::Vigilados, NivelCorreo::Urgentes)
        );
        assert!(poner_niveles(&d, "a veces", "urgentes").is_err());
        d.sql("INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, creado) VALUES ('c', ?1, 'c@g.us', 1, 'x')").await;
        silenciar(&d, "c", true).await.unwrap();
        let chats = whatsapp::chats::lista(&d.pool, d.org(), None, None)
            .await
            .unwrap();
        assert!(chats[0].silenciado);
    }

    /// 0.4.3: el interruptor «Avisos de Windows» y «Silenciar por…» (1 hora, hasta mañana a las 7:00 o hasta que
    /// los vuelva a prender) se guardan en config.toml, y a su hora se vuelven a prender solos.
    #[tokio::test]
    async fn el_interruptor_y_silenciar_por() {
        let hora = |t: &str| {
            chrono::NaiveDateTime::parse_from_str(t, nucleo::config::HORA_SILENCIO).unwrap()
        };
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(tmp.path(), |_| {})
            .await
            .con_config_guardada();
        let tarde = hora("2026-12-18T15:40:00");
        let prendidos = AvisosWindows {
            apagados: false,
            hasta: None,
        };
        assert_eq!(avisos_windows_a(&d, tarde), prendidos, "así viene");
        let r = poner_avisos_windows_a(&d, false, Some("hora"), tarde).unwrap();
        assert_eq!(r.hasta.as_deref(), Some("2026-12-18T16:40:00"));
        assert!(r.apagados);
        assert_eq!(
            avisos_windows_a(&d, hora("2026-12-18T16:40:00")),
            prendidos,
            "pasada la hora se prenden solos"
        );
        let r = poner_avisos_windows_a(&d, false, Some("manana"), tarde).unwrap();
        assert_eq!(r.hasta.as_deref(), Some("2026-12-19T07:00:00"));
        let madrugada = hora("2026-12-19T02:00:00");
        let r = poner_avisos_windows_a(&d, false, Some("manana"), madrugada).unwrap();
        assert_eq!(
            r.hasta.as_deref(),
            Some("2026-12-19T07:00:00"),
            "las 7 que vienen"
        );
        let r = poner_avisos_windows_a(&d, false, None, tarde).unwrap();
        assert_eq!(
            r,
            AvisosWindows {
                apagados: true,
                hasta: None
            }
        );
        assert!(avisos_windows_a(&d, hora("2030-01-01T00:00:00")).apagados);
        assert!(poner_avisos_windows_a(&d, false, Some("un rato"), tarde).is_err());
        assert_eq!(
            poner_avisos_windows_a(&d, true, None, tarde).unwrap(),
            prendidos
        );
        // Lo demás de Sistema › Avisos se queda.
        poner_niveles(&d, "todos", "ninguno").unwrap();
        poner_avisos_windows_a(&d, false, None, tarde).unwrap();
        assert_eq!(niveles(&d), (NivelWhatsapp::Todos, NivelCorreo::Ninguno));
    }
}
