//! Paso 4.5a: cada número propio con sus chats, sin mezclas.
//!
//! - El chat de una persona es «ese contacto en ese número mío». Si a la misma persona le escriben dos números
//!   propios, son dos chats: el primero se queda con su identificador de siempre (`…@s.whatsapp.net`) y el otro
//!   lleva detrás `/` y el número propio (`…@s.whatsapp.net/573000000002`). Lo que va antes de `/` es el chat
//!   para WhatsApp ([`jid_de`]); todo lo demás del Tablero usa el identificador entero, así nada se cruza.
//! - Un grupo es uno solo aunque estén varios números propios; cada uno queda anotado en `wa_chat_numeros`.
//! - Todo lo que sale va por el número del chat ([`para_enviar`]); en un grupo con varios, el que escoja el usuario.

use nucleo::base::SqlitePool;

use crate::{Error, Resultado};

/// El chat tal como lo conoce WhatsApp (sin el número propio que se le pone detrás para no mezclar).
pub fn jid_de(chat: &str) -> &str {
    chat.split_once('/').map_or(chat, |(jid, _)| jid)
}

/// El teléfono (solo dígitos) del chat o remitente de una persona: «573…@s.whatsapp.net», con o sin el número propio
/// detrás («/573…») o el aparato («573…:12@…»), o los dígitos solos. Los grupos, los identificadores internos
/// («@lid») y lo importado sin número no son teléfonos. La única regla (0.4.3: había tres).
pub fn telefono_de(jid: &str) -> Option<String> {
    let jid = jid_de(jid.trim());
    let usuario = match jid.split_once('@') {
        Some((usuario, "s.whatsapp.net" | "c.us")) => usuario,
        Some(_) => return None,
        None => jid,
    };
    let usuario = usuario.split_once(':').map_or(usuario, |(u, _)| u);
    (!usuario.is_empty() && usuario.chars().all(|c| c.is_ascii_digit()))
        .then(|| usuario.to_string())
}

#[cfg(test)]
#[test]
fn el_telefono_sale_igual_de_cualquier_forma_del_chat() {
    let t = |j| telefono_de(j);
    assert_eq!(
        t("573000000001@s.whatsapp.net").as_deref(),
        Some("573000000001")
    );
    assert_eq!(
        t("573000000001@s.whatsapp.net/573000000009").as_deref(),
        Some("573000000001")
    );
    assert_eq!(
        t("573000000001:12@s.whatsapp.net").as_deref(),
        Some("573000000001")
    );
    assert_eq!(t("573000000001").as_deref(), Some("573000000001"));
    for no in [
        "100000000000001@lid",
        "120000000000000001@g.us",
        "importado:abc",
        "",
        "@s.whatsapp.net",
    ] {
        assert_eq!(t(no), None, "«{no}»");
    }
}

/// Los números propios (teléfonos, solo dígitos) que están en un chat.
pub async fn de_chat(pool: &SqlitePool, org: &str, chat: &str) -> Resultado<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT numero FROM wa_chat_numeros WHERE organizacion_id = ? AND chat_jid = ? ORDER BY numero",
    )
    .bind(org)
    .bind(chat)
    .fetch_all(pool)
    .await?)
}

/// Anota que un número propio está en un chat (lo recibió o escribió en él).
pub async fn anotar<'e, E: sqlx::SqliteExecutor<'e>>(
    ejecutor: E,
    org: &str,
    chat: &str,
    numero: &str,
) -> Resultado<()> {
    sqlx::query("INSERT OR IGNORE INTO wa_chat_numeros (organizacion_id, chat_jid, numero) VALUES (?, ?, ?)")
        .bind(org)
        .bind(chat)
        .bind(numero)
        .execute(ejecutor)
        .await?;
    Ok(())
}

async fn conocido(pool: &SqlitePool, org: &str, chat: &str) -> bool {
    sqlx::query_scalar::<_, i64>(
        "SELECT (SELECT COUNT(*) FROM wa_chats WHERE organizacion_id = ?1 AND canal_id = ?2)
              + (SELECT COUNT(*) FROM wa_motor_chats WHERE organizacion_id = ?1 AND jid = ?2)",
    )
    .bind(org)
    .bind(chat)
    .fetch_one(pool)
    .await
    .unwrap_or(0)
        > 0
}

/// El chat de una persona para el número propio `propio`. `formas`: como puede estar ya guardado (el conector
/// guardaba unos con el número y otros con el identificador interno «@lid»); `nueva`: la forma para un chat nuevo.
/// Se usa el chat que ya es de ese número, o uno que todavía no es de nadie (del conector viejo); si la forma
/// nueva ya es de otro número propio, se le pone detrás este número. Sin saber el número propio (no debería
/// pasar): la forma que ya existe.
pub async fn chat_de_persona(
    pool: &SqlitePool,
    org: &str,
    propio: Option<&str>,
    formas: &[String],
    nueva: &str,
) -> Resultado<String> {
    let suyo = |duenos: &[String]| {
        propio.is_none_or(|p| duenos.is_empty() || duenos.iter().any(|d| d == p))
    };
    for forma in formas {
        let mut claves = vec![forma.clone()];
        claves.extend(propio.map(|p| format!("{forma}/{p}")));
        for clave in claves {
            if conocido(pool, org, &clave).await && suyo(&de_chat(pool, org, &clave).await?) {
                return Ok(clave);
            }
        }
    }
    Ok(match propio {
        Some(p) if !suyo(&de_chat(pool, org, nueva).await?) => format!("{nueva}/{p}"),
        _ => nueva.to_string(),
    })
}

/// Por cuál número propio sale lo que se escriba en un chat: el suyo; en un grupo con varios, `elegido` (que
/// debe ser uno de ellos). Un chat que no es de ningún número (del conector viejo) sale por el único número
/// vinculado, si hay uno solo, y queda suyo. Nunca por otro número.
pub async fn para_enviar(
    pool: &SqlitePool,
    org: &str,
    chat: &str,
    elegido: Option<&str>,
) -> Resultado<String> {
    let duenos = de_chat(pool, org, chat).await?;
    if let Some(e) = elegido.map(str::trim).filter(|e| !e.is_empty()) {
        if duenos.iter().any(|d| d == e) {
            return Ok(e.to_string());
        }
        // Versión 3.8 (n.º 554): un chat nuevo (de ninguno de sus números) sale desde el número que escogió el
        // usuario, si está vinculado; desde ahí el chat queda de ese número.
        if duenos.is_empty() {
            let vinculado: Option<String> = sqlx::query_scalar(
                "SELECT numero FROM wa_cuentas WHERE organizacion_id = ? AND numero = ? LIMIT 1",
            )
            .bind(org)
            .bind(e)
            .fetch_optional(pool)
            .await?;
            if vinculado.is_some() {
                anotar(pool, org, chat, e).await?;
                return Ok(e.to_string());
            }
        }
        return Err(Error::Canal(
            "ese número no está en este chat: escoja otro".into(),
        ));
    }
    match duenos.as_slice() {
        [uno] => Ok(uno.clone()),
        [] => {
            let vinculados: Vec<String> = sqlx::query_scalar(
                "SELECT DISTINCT numero FROM wa_cuentas WHERE organizacion_id = ? AND numero IS NOT NULL",
            )
            .bind(org)
            .fetch_all(pool)
            .await?;
            match vinculados.as_slice() {
                [uno] => {
                    anotar(pool, org, chat, uno).await?;
                    Ok(uno.clone())
                }
                [] => Err(Error::Canal(
                    "no hay ningún número de WhatsApp vinculado: mire Sistema › Cuentas › WhatsApp".into(),
                )),
                _ => Err(Error::Canal(
                    "este chat todavía no es de ninguno de sus números: no se sabe desde cuál enviarlo".into(),
                )),
            }
        }
        _ => Err(Error::Canal(
            "en este chat están varios de sus números: escoja desde cuál enviarlo".into(),
        )),
    }
}

/// La fila de `wa_cuentas` de un teléfono propio (si se quitó y se volvió a agregar, la de ahora).
pub async fn cuentas_de(pool: &SqlitePool, org: &str, numero: &str) -> Resultado<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM wa_cuentas WHERE organizacion_id = ? AND numero = ? ORDER BY creada DESC",
    )
    .bind(org)
    .bind(numero)
    .fetch_all(pool)
    .await?)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    async fn banco() -> (::pruebas::Temporal, SqlitePool, String) {
        let tmp = ::pruebas::carpeta();
        let pool = nucleo::base::abrir(&tmp.path().join("tablero.db"))
            .await
            .unwrap();
        let org = "00000000-0000-4000-8000-000000000001".to_string();
        sqlx::query("INSERT INTO organizaciones VALUES (?, 'x', '2026-01-01')")
            .bind(&org)
            .execute(&pool)
            .await
            .unwrap();
        (tmp, pool, org)
    }

    #[test]
    fn el_chat_para_whatsapp_va_sin_el_numero_propio() {
        assert_eq!(
            jid_de("573000000001@s.whatsapp.net/573000000002"),
            "573000000001@s.whatsapp.net"
        );
        assert_eq!(jid_de("120363000000000001@g.us"), "120363000000000001@g.us");
    }

    #[tokio::test]
    async fn la_misma_persona_en_dos_numeros_son_dos_chats() {
        let (_tmp, pool, org) = banco().await;
        let ana = "573000000001@s.whatsapp.net".to_string();
        let formas = [ana.clone()];
        // Del conector viejo: no es de nadie; el primer número que recibe algo de ella se queda con él.
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, creado) VALUES ('w1', ?, ?, 0, 'x')",
        )
        .bind(&org)
        .bind(&ana)
        .execute(&pool)
        .await
        .unwrap();
        let obra = "573000000002";
        let personal = "573000000003";
        assert_eq!(
            chat_de_persona(&pool, &org, Some(obra), &formas, &ana)
                .await
                .unwrap(),
            ana
        );
        anotar(&pool, &org, &ana, obra).await.unwrap();
        // El otro número propio: un chat aparte, siempre el mismo.
        let otro = chat_de_persona(&pool, &org, Some(personal), &formas, &ana)
            .await
            .unwrap();
        assert_eq!(otro, format!("{ana}/{personal}"));
        sqlx::query("INSERT INTO wa_motor_chats (organizacion_id, jid, es_grupo) VALUES (?, ?, 0)")
            .bind(&org)
            .bind(&otro)
            .execute(&pool)
            .await
            .unwrap();
        anotar(&pool, &org, &otro, personal).await.unwrap();
        for _ in 0..2 {
            assert_eq!(
                chat_de_persona(&pool, &org, Some(personal), &formas, &ana)
                    .await
                    .unwrap(),
                otro
            );
            assert_eq!(
                chat_de_persona(&pool, &org, Some(obra), &formas, &ana)
                    .await
                    .unwrap(),
                ana
            );
        }
        // Cada uno sale por su número, nunca por el otro.
        assert_eq!(para_enviar(&pool, &org, &ana, None).await.unwrap(), obra);
        assert_eq!(
            para_enviar(&pool, &org, &otro, None).await.unwrap(),
            personal
        );
        assert!(
            para_enviar(&pool, &org, &ana, Some(personal))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn en_un_grupo_con_dos_numeros_se_escoge_y_sin_numero_sale_por_el_unico() {
        let (_tmp, pool, org) = banco().await;
        let grupo = "120363000000000001@g.us";
        anotar(&pool, &org, grupo, "573000000002").await.unwrap();
        anotar(&pool, &org, grupo, "573000000003").await.unwrap();
        let e = para_enviar(&pool, &org, grupo, None).await.unwrap_err();
        assert!(e.to_string().contains("escoja"), "{e}");
        assert_eq!(
            para_enviar(&pool, &org, grupo, Some("573000000003"))
                .await
                .unwrap(),
            "573000000003"
        );

        // Un chat del conector viejo, sin número: sin números vinculados no sale; con uno solo, sale por él.
        let viejo = "573000000009@s.whatsapp.net";
        assert!(para_enviar(&pool, &org, viejo, None).await.is_err());
        sqlx::query(
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
             VALUES ('c1', ?, 'Obra', '573000000002', '2026-01-01')",
        )
        .bind(&org)
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            para_enviar(&pool, &org, viejo, None).await.unwrap(),
            "573000000002"
        );
        assert_eq!(de_chat(&pool, &org, viejo).await.unwrap(), ["573000000002"]);
        // Quitado y vuelto a agregar: el número de teléfono es el mismo; sale por la fila nueva.
        sqlx::query("DELETE FROM wa_cuentas")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
             VALUES ('c2', ?, 'Obra', '573000000002', '2026-02-01')",
        )
        .bind(&org)
        .execute(&pool)
        .await
        .unwrap();
        let numero = para_enviar(&pool, &org, viejo, None).await.unwrap();
        assert_eq!(cuentas_de(&pool, &org, &numero).await.unwrap(), ["c2"]);
    }

    /// Versión 3.8 (n.º 554): con dos números vinculados, un chat nuevo sale desde el escogido (y queda de ese
    /// número); sin escoger no se sabe; un número que no está vinculado no sirve.
    #[tokio::test]
    async fn un_chat_nuevo_sale_desde_el_numero_escogido() {
        let (_tmp, pool, org) = banco().await;
        sqlx::query(
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
             VALUES ('c1', ?1, 'Obra', '573000000002', 'x'), ('c2', ?1, 'Oficina', '573000000003', 'x')",
        )
        .bind(&org)
        .execute(&pool)
        .await
        .unwrap();
        let nuevo = "573000000009@s.whatsapp.net";
        assert!(para_enviar(&pool, &org, nuevo, None).await.is_err());
        assert!(
            para_enviar(&pool, &org, nuevo, Some("573000000077"))
                .await
                .is_err()
        );
        assert_eq!(
            para_enviar(&pool, &org, nuevo, Some("573000000003"))
                .await
                .unwrap(),
            "573000000003"
        );
        assert_eq!(de_chat(&pool, &org, nuevo).await.unwrap(), ["573000000003"]);
        assert_eq!(
            para_enviar(&pool, &org, nuevo, None).await.unwrap(),
            "573000000003"
        );
    }

    /// La migración 0013 deja cada chat guardado con su número, sin perder nada.
    #[tokio::test]
    async fn la_migracion_deja_lo_guardado_en_su_numero() {
        for (cuentas, esperado) in [
            // Un solo número vinculado: todos los chats son suyos (también los del conector viejo).
            (
                vec![("c1", Some("573000000002"))],
                vec![
                    ("120363000000000001@g.us", "573000000002"),
                    ("573000000001@s.whatsapp.net", "573000000002"),
                    ("573000000009@s.whatsapp.net", "573000000002"),
                ],
            ),
            // Varios: cada chat, de los que recibieron algo en él; el del conector queda sin número.
            (
                vec![("c1", Some("573000000002")), ("c2", Some("573000000003"))],
                vec![
                    ("120363000000000001@g.us", "573000000002"),
                    ("120363000000000001@g.us", "573000000003"),
                    ("573000000001@s.whatsapp.net", "573000000002"),
                ],
            ),
            // Uno vinculado y otro agregado sin vincular todavía: igual que con uno solo.
            (
                vec![("c1", Some("573000000002")), ("c2", None)],
                vec![
                    ("120363000000000001@g.us", "573000000002"),
                    ("573000000001@s.whatsapp.net", "573000000002"),
                    ("573000000009@s.whatsapp.net", "573000000002"),
                ],
            ),
            // Sin número vinculado (solo el conector): sin número hasta que alguno reciba algo.
            (vec![("c1", None)], vec![]),
        ] {
            let tmp = ::pruebas::carpeta();
            let pool = nucleo::base::abrir_sin_migrar(&tmp.path().join("tablero.db"))
                .await
                .unwrap();
            nucleo::base::MIGRACIONES.run_to(12, &pool).await.unwrap();
            let org = "00000000-0000-4000-8000-000000000001";
            sqlx::query("INSERT INTO organizaciones VALUES (?, 'x', '2026-01-01')")
                .bind(org)
                .execute(&pool)
                .await
                .unwrap();
            for (id, numero) in &cuentas {
                sqlx::query(
                    "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada) VALUES (?, ?, 'x', ?, 'x')",
                )
                .bind(id)
                .bind(org)
                .bind(numero)
                .execute(&pool)
                .await
                .unwrap();
            }
            for q in [
                "INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, creado) VALUES
                     ('w1', ?1, '573000000009@s.whatsapp.net', 0, 'x'),
                     ('w2', ?1, '573000000001@s.whatsapp.net', 0, 'x')",
                "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                     creado) VALUES ('m1', ?1, 'w1', 'M1', '573000000009', 0, '2026-01-01', 'hola', 'texto', 'x')",
                "INSERT INTO wa_motor_chats (organizacion_id, jid, es_grupo) VALUES
                     (?1, '573000000001@s.whatsapp.net', 0), (?1, '120363000000000001@g.us', 1)",
                "INSERT INTO wa_motor_mensajes (organizacion_id, chat_jid, id, remitente, mio, fecha, recibido, cuenta_id)
                 VALUES (?1, '573000000001@s.whatsapp.net', 'A', '573000000001', 0, 'x', 'x', 'c1'),
                        (?1, '120363000000000001@g.us', 'G', '573000000001', 0, 'x', 'x', 'c1'),
                        (?1, '120363000000000001@g.us', 'H', '573000000001', 0, 'x', 'x', 'c2')",
            ] {
                sqlx::query(q).bind(org).execute(&pool).await.unwrap();
            }
            nucleo::base::MIGRACIONES.run(&pool).await.unwrap();
            let hay: Vec<(String, String)> = sqlx::query_as(
                "SELECT chat_jid, numero FROM wa_chat_numeros ORDER BY chat_jid, numero",
            )
            .fetch_all(&pool)
            .await
            .unwrap();
            let esperado: Vec<(String, String)> = esperado
                .into_iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect();
            assert_eq!(hay, esperado, "{cuentas:?}");
            // Nada guardado se pierde ni cambia de chat.
            let mensajes: i64 = sqlx::query_scalar(
                "SELECT (SELECT COUNT(*) FROM wa_mensajes) + (SELECT COUNT(*) FROM wa_motor_mensajes)",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(mensajes, 4);
            pool.close().await;
        }
    }
}
