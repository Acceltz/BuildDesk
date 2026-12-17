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
                 WHERE organizacion_id = ?1 AND (jid = ?2 OR alterno = ?2) ORDER BY actualizado DESC",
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

/// Pone el nombre a todos los chats de una persona (al conectar, al llegar la agenda, al cambiar una ficha).
/// Cada cambio es corto: no tiene la base tomada mientras calcula.
pub async fn poner_todos(pool: &SqlitePool, org: &str) -> Resultado<usize> {
    let chats = chats_de_personas(pool, org).await?;
    let mut con = pool.acquire().await?;
    poner_nombres(&mut con, org, &chats).await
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
}
