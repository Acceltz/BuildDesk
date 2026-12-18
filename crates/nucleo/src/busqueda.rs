//! Buscador de texto en todos los correos y mensajes guardados (tabla `busqueda`, FTS5 de SQLite, que se
//! llena sola al guardar). Sin importar tildes ni mayúsculas; cada palabra cuenta también como comienzo
//! («acta» encuentra «actas»).

use sqlx::{FromRow, SqlitePool};

use crate::Resultado;

/// Marcas del pedazo de texto donde está lo encontrado (la pantalla las vuelve resaltado).
pub const DESDE: char = '\u{1}';
pub const HASTA: char = '\u{2}';

#[derive(Debug, Clone, PartialEq, FromRow, serde::Serialize)]
pub struct Hallazgo {
    /// correo o wa.
    pub tipo: String,
    /// id en correos o en wa_mensajes.
    pub objeto_id: String,
    /// El chat del mensaje (solo WhatsApp).
    pub chat_id: Option<String>,
    pub fecha: Option<String>,
    pub quien: String,
    pub titulo: String,
    pub fragmento: String,
}

/// Arma la consulta de FTS5 con lo que escribió el usuario: cada palabra entre comillas (así ningún
/// signo se toma como orden) y, si `prefijo`, también como comienzo de palabra. `quien` busca solo en
/// remitente o número y nombre. `None` si no queda nada que buscar.
pub fn consulta_fts(texto: &str, quien: Option<&str>, prefijo: bool) -> Option<String> {
    consulta_fts_de(texto, quien, &[], prefijo)
}

/// Como [`consulta_fts`], y `quien` vale también por cualquiera de `otros` (versión 3.6, n.º 429: el número y el
/// identificador interno de WhatsApp de la misma persona).
pub fn consulta_fts_de(
    texto: &str,
    quien: Option<&str>,
    otros: &[String],
    prefijo: bool,
) -> Option<String> {
    // FTS5 corta la consulta en un carácter nulo («unterminated string»): los de control cuentan como espacio.
    let sin_control = |t: &str| -> String {
        t.chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect()
    };
    let (texto, quien) = (sin_control(texto), quien.map(sin_control));
    let (texto, quien) = (texto.as_str(), quien.as_deref());
    let frase = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut partes: Vec<String> = texto
        .split_whitespace()
        .filter(|p| p.chars().any(char::is_alphanumeric))
        .map(|p| {
            if prefijo {
                format!("{}*", frase(p))
            } else {
                frase(p)
            }
        })
        .collect();
    // Una regla de varias palabras («acta de vecindad») busca esas palabras seguidas.
    if !prefijo && partes.len() > 1 {
        partes = vec![frase(texto.trim())];
    }
    if let Some(q) = quien.map(str::trim).filter(|q| !q.is_empty()) {
        let otros: Vec<String> = otros
            .iter()
            .map(|o| sin_control(o).trim().to_string())
            .filter(|o| !o.is_empty() && o != q)
            .collect();
        if otros.is_empty() {
            partes.push(format!("quien : {}", frase(q)));
        } else {
            let todos: Vec<String> = std::iter::once(frase(q))
                .chain(otros.iter().map(|o| frase(o)))
                .collect();
            // 0.3.9: con palabras antes, el «AND» va escrito: FTS5 no acepta «"acta"* quien : (… OR …)» (daba
            // «syntax error» al buscar palabras de alguien con más de un número o código).
            let y = if partes.is_empty() { "" } else { "AND " };
            partes.push(format!("{y}quien : ({})", todos.join(" OR ")));
        }
    }
    (!partes.is_empty()).then(|| partes.join(" "))
}

/// Lo más reciente primero. Si no se pide «de quién», primero los chats cuyo nombre coincide (hasta 20; abren el
/// chat), y después los correos y mensajes.
///
/// Paso 4.6a: con una base grande una palabra común aparece en cientos de miles de filas. Primero se ordenan solo
/// los números de fila por fecha y se toman los `limite` más recientes; el pedazo de texto resaltado se calcula
/// después, solo para esos. La fecha sale de `busqueda_filas` (migración 0020), sin leer el texto de cada fila
/// encontrada (antes, de 1,5 s a más de 40 s con una palabra común); una fila que no esté allí se lee aparte. Los
/// mensajes de WhatsApp muestran el nombre de hoy de su chat y, si cambió, el de hoy de quien lo escribió (0.3.9).
pub async fn buscar(
    pool: &SqlitePool,
    org: &str,
    texto: &str,
    quien: Option<&str>,
    limite: i64,
) -> Resultado<Vec<Hallazgo>> {
    buscar_de(pool, org, texto, quien, &[], limite).await
}

/// Como [`buscar`], con `quien` o cualquiera de `otros` (ver [`consulta_fts_de`]).
pub async fn buscar_de(
    pool: &SqlitePool,
    org: &str,
    texto: &str,
    quien: Option<&str>,
    otros: &[String],
    limite: i64,
) -> Resultado<Vec<Hallazgo>> {
    // 0.3.9 (n.º 421): «De quién» con un nombre vale también por los remitentes que hoy tienen ese nombre aunque
    // entraron con su número o su código (LID).
    let mut otros = otros.to_vec();
    if let Some(q) = quien.map(str::trim)
        && !q.is_empty()
        && !q.chars().all(|c| c.is_ascii_digit())
    {
        otros.extend(remitentes_con_nombre(pool, org, q).await?);
    }
    let Some(consulta) = consulta_fts_de(texto, quien, &otros, true) else {
        return Ok(Vec::new());
    };
    let mut lista: Vec<Hallazgo> = Vec::new();
    if quien.is_none_or(|q| q.trim().is_empty())
        && let Some(nombres) = consulta_fts(texto, None, true)
    {
        lista = sqlx::query_as(
            "SELECT 'wa' AS tipo, '' AS objeto_id, w.id AS chat_id, NULL AS fecha,
                    CASE WHEN w.es_grupo = 1 THEN 'Grupo' ELSE 'Chat' END AS quien,
                    COALESCE(w.nombre, w.canal_id) AS titulo,
                    highlight(busqueda_chats, 2, char(1), char(2)) AS fragmento
             FROM busqueda_chats JOIN wa_chats w ON w.id = busqueda_chats.chat_id
             WHERE busqueda_chats MATCH ? AND busqueda_chats.organizacion_id = ?
             ORDER BY w.ultimo_mensaje DESC LIMIT ?",
        )
        .bind(nombres)
        .bind(org)
        .bind(limite.min(20))
        .fetch_all(pool)
        .await?;
    }
    let resto = (limite - lista.len() as i64).max(1);
    let mut mensajes = mensajes_de(pool, org, &consulta, resto).await?;
    // Versión 0.3.9 (n.º 421): el buscador guarda quién escribió como era el día que llegó el mensaje. Lo que entró
    // con el código raro de WhatsApp (LID) no tiene el nombre que la persona tiene hoy: se buscan también los
    // mensajes de los remitentes cuyo nombre de hoy tiene todas las palabras buscadas.
    if quien.is_none_or(|q| q.trim().is_empty()) {
        let suyos = remitentes_con_nombre(pool, org, texto).await?;
        if let Some((primero, otros)) = suyos.split_first()
            && let Some(de_ellos) = consulta_fts_de("", Some(primero), otros, false)
        {
            let ya: std::collections::HashSet<(String, String)> = mensajes
                .iter()
                .map(|m| (m.tipo.clone(), m.objeto_id.clone()))
                .collect();
            let mas = mensajes_de(pool, org, &de_ellos, resto).await?;
            mensajes.extend(
                mas.into_iter()
                    .filter(|m| !ya.contains(&(m.tipo.clone(), m.objeto_id.clone()))),
            );
            mensajes.sort_by(|a, b| b.fecha.cmp(&a.fecha));
            mensajes.truncate(resto as usize);
        }
    }
    lista.append(&mut mensajes);
    Ok(lista)
}

/// Lo más reciente que encuentra `consulta` (de FTS5), hasta `limite`. Ver [`buscar`].
async fn mensajes_de(
    pool: &SqlitePool,
    org: &str,
    consulta: &str,
    limite: i64,
) -> Resultado<Vec<Hallazgo>> {
    Ok(sqlx::query_as(
        "SELECT b.tipo, b.objeto_id, m.chat_id, b.fecha,
                CASE WHEN m.remitente_nombre IS NOT NULL AND INSTR(b.quien, m.remitente_nombre) = 0
                     THEN m.remitente_nombre ELSE b.quien END AS quien,
                CASE WHEN b.tipo = 'wa' THEN COALESCE(w.nombre, w.canal_id, b.titulo) ELSE b.titulo END AS titulo,
                snippet(busqueda, 6, char(1), char(2), '…', 16) AS fragmento
         FROM (SELECT h.r AS fila,
                      COALESCE(f.fecha, (SELECT x.fecha FROM busqueda x WHERE x.rowid = h.r)) AS fecha
               FROM (SELECT rowid AS r FROM busqueda WHERE busqueda MATCH ?1) h
               LEFT JOIN busqueda_filas f ON f.fila = h.r
               WHERE COALESCE(f.organizacion_id, (SELECT x.organizacion_id FROM busqueda x WHERE x.rowid = h.r)) = ?2
               ORDER BY 2 DESC LIMIT ?3) h
         JOIN busqueda b ON b.rowid = h.fila
         LEFT JOIN wa_mensajes m ON b.tipo = 'wa' AND m.id = b.objeto_id
         LEFT JOIN wa_chats w ON w.id = m.chat_id
         WHERE busqueda MATCH ?1
         ORDER BY b.fecha DESC",
    )
    .bind(consulta)
    .bind(org)
    .bind(limite)
    .fetch_all(pool)
    .await?)
}

/// Cuántos remitentes se buscan por su nombre de hoy, como mucho (una consulta del buscador no debe crecer sin fin).
const MAX_REMITENTES: usize = 50;

/// N.º 421: los remitentes de WhatsApp (su número o su código, como quedaron en el buscador) cuyo nombre de hoy
/// (`wa_mensajes.remitente_nombre`, que `whatsapp::contactos::poner_remitentes` tiene al día) tiene cada palabra de
/// `texto` como comienzo de alguna de sus palabras, sin importar tildes ni mayúsculas (como el buscador). Lee el
/// índice `wa_mensajes_personas`, no los mensajes.
pub async fn remitentes_con_nombre(
    pool: &SqlitePool,
    org: &str,
    texto: &str,
) -> Resultado<Vec<String>> {
    let buscadas: Vec<String> = texto
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| !p.is_empty())
        .map(plano)
        .collect();
    if buscadas.is_empty() {
        return Ok(Vec::new());
    }
    let filas: Vec<(String, String)> = sqlx::query_as(
        "SELECT remitente, remitente_nombre FROM wa_mensajes
         WHERE organizacion_id = ? AND mio = 0 AND remitente_nombre IS NOT NULL AND remitente <> ''
         GROUP BY remitente, remitente_nombre",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    let mut suyos: Vec<String> = Vec::new();
    for (remitente, nombre) in filas {
        let palabras: Vec<String> = nombre
            .split(|c: char| !c.is_alphanumeric())
            .filter(|p| !p.is_empty())
            .map(plano)
            .collect();
        let cabe = buscadas
            .iter()
            .all(|b| palabras.iter().any(|p| p.starts_with(b.as_str())));
        if cabe && !suyos.contains(&remitente) {
            suyos.push(remitente);
            if suyos.len() >= MAX_REMITENTES {
                break;
            }
        }
    }
    Ok(suyos)
}

/// Minúsculas y sin tildes (como `remove_diacritics` del buscador, para el español). También para comparar nombres
/// (las acciones del orquestador, n.º 594).
pub fn plano(t: &str) -> String {
    t.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            otro => otro,
        })
        .collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::base;
    use crate::config::Organizacion;

    const ORG: &str = "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5";

    #[test]
    fn lo_que_escribe_el_usuario_nunca_rompe_la_consulta() {
        assert_eq!(
            consulta_fts("acta \"7\" -", None, true).unwrap(),
            "\"acta\"* \"\"\"7\"\"\"*"
        );
        assert_eq!(consulta_fts("  ", None, true), None);
        assert_eq!(
            consulta_fts("acta de vecindad", None, false).unwrap(),
            "\"acta de vecindad\""
        );
        assert_eq!(
            consulta_fts("", Some("tia@familia.example"), true).unwrap(),
            "quien : \"tia@familia.example\""
        );
        assert_eq!(
            consulta_fts_de("acta", Some("57300"), &["9900".into()], true).unwrap(),
            "\"acta\"* AND quien : (\"57300\" OR \"9900\")"
        );
    }

    #[tokio::test]
    async fn encuentra_correos_y_mensajes_sin_tildes_ni_mayusculas() {
        let tmp = ::pruebas::carpeta();
        let pool = base::abrir(&tmp.path().join("tablero.db")).await.unwrap();
        base::asegurar_organizacion(
            &pool,
            &Organizacion {
                id: ORG.into(),
                nombre: "Prueba".into(),
            },
        )
        .await
        .unwrap();
        for sql in [
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada) VALUES ('k', ?1, 'yo@propia.example', 'gmail', 'k', '2026-01-01')",
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, remitente_nombre, asunto, texto, ruta_eml, fecha, creado) VALUES ('c1', ?1, 'k', 'm1', 'recibidos', 'ing@obra.example', 'Ingeniera', 'Acta de vecindad', 'Revisión del acta', 'x', '2026-12-01T00:00:00Z', '2026-12-01')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado) VALUES ('w1', ?1, 'g@g.us', 'Obra · comité', 1, '2026-12-01')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio, fecha, texto, tipo, creado) VALUES ('m1', ?1, 'w1', 'M1', '570000', 'Residente', 0, '2026-12-02T00:00:00Z', 'Las ACTAS quedan para el viernes', 'texto', '2026-12-02')",
        ] {
            sqlx::query(sql).bind(ORG).execute(&pool).await.unwrap();
        }
        let r = buscar(&pool, ORG, "acta", None, 50).await.unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(
            (r[0].tipo.as_str(), r[0].chat_id.as_deref()),
            ("wa", Some("w1"))
        );
        assert_eq!(r[0].titulo, "Obra · comité");
        assert!(
            r[0].fragmento.contains("\u{1}ACTAS\u{2}"),
            "{}",
            r[0].fragmento
        );
        assert_eq!(r[1].tipo, "correo");
        assert_eq!(
            buscar(&pool, ORG, "revision", None, 50)
                .await
                .unwrap()
                .len(),
            1
        );
        // Solo de una persona.
        let r = buscar(&pool, ORG, "acta", Some("ing@obra.example"), 50)
            .await
            .unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(buscar(&pool, ORG, "\"", None, 50).await.unwrap().len(), 0);
    }

    /// Versión 0.3.9 (n.º 421): lo que entró con el código raro (LID), antes de saber el nombre, se encuentra por el
    /// nombre de hoy de esa persona, sin tildes ni mayúsculas, y sale con ese nombre; otra persona no.
    #[tokio::test]
    async fn el_nombre_de_hoy_encuentra_lo_que_entro_con_el_lid() {
        let tmp = ::pruebas::carpeta();
        let pool = base::abrir(&tmp.path().join("tablero.db")).await.unwrap();
        base::asegurar_organizacion(
            &pool,
            &Organizacion {
                id: ORG.into(),
                nombre: "Prueba".into(),
            },
        )
        .await
        .unwrap();
        for sql in [
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado) VALUES ('w1', ?1, 'g@g.us', 'Obra', 1, '2026-12-01')",
            // Entró con el LID y sin nombre (así quedó en el buscador).
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio, fecha, texto, tipo, creado) VALUES ('m1', ?1, 'w1', 'M1', '99000000000001', 'Contacto de WhatsApp (…0001)', 0, '2026-12-02T00:00:00Z', 'Mañana llega el concreto', 'texto', '2026-12-02')",
            // Otra persona, con otro nombre.
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio, fecha, texto, tipo, creado) VALUES ('m2', ?1, 'w1', 'M2', '573000000044', 'Pedro Gómez', 0, '2026-12-03T00:00:00Z', 'Listo', 'texto', '2026-12-03')",
            // Después se supo su nombre (lo que hace `poner_remitentes`).
            "UPDATE wa_mensajes SET remitente_nombre = 'Ángela Pérez' WHERE remitente = '99000000000001'",
        ] {
            sqlx::query(sql).bind(ORG).execute(&pool).await.unwrap();
        }
        for buscado in ["angela", "Ángela pér", "PEREZ"] {
            let r = buscar(&pool, ORG, buscado, None, 50).await.unwrap();
            assert_eq!(r.len(), 1, "{buscado}: {r:?}");
            assert_eq!(r[0].objeto_id, "m1");
            assert_eq!(r[0].quien, "Ángela Pérez");
        }
        // Una palabra que no está en su nombre ni en el texto no trae nada.
        assert!(
            buscar(&pool, ORG, "angela gomez", None, 50)
                .await
                .unwrap()
                .is_empty()
        );
        // Lo de siempre sigue igual: el texto y el nombre que ya estaba en el buscador.
        assert_eq!(
            buscar(&pool, ORG, "concreto", None, 50).await.unwrap()[0].objeto_id,
            "m1"
        );
        // «De quién» con el nombre de hoy también lo encuentra (con o sin palabras).
        for (texto, quien) in [("", "Ángela Pérez"), ("concreto", "angela")] {
            let r = buscar(&pool, ORG, texto, Some(quien), 50).await.unwrap();
            assert_eq!(r.len(), 1, "{quien}: {r:?}");
            assert_eq!(r[0].objeto_id, "m1");
        }
        assert!(
            buscar(&pool, ORG, "listo", Some("angela"), 50)
                .await
                .unwrap()
                .is_empty()
        );
        let r = buscar(&pool, ORG, "pedro", None, 50).await.unwrap();
        assert_eq!((r.len(), r[0].objeto_id.as_str()), (1, "m2"));
        assert_eq!(r[0].quien, "573000000044 Pedro Gómez");
    }
}
