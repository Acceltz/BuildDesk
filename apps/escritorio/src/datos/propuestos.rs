//! Chats que el Tablero propone como de trabajo, por reglas fijas y sin IA (paso 4.5c). Proponer no cambia nada:
//! el chat sigue «sin decidir» (Claude, «Hoy» y los exportes no lo ven) hasta que el usuario dice «Sí, de trabajo».

use nucleo::propuestos;
use serde::Serialize;
use whatsapp::chats::{self, FilaChat};

use super::{Datos, R, texto};

#[derive(Serialize)]
pub struct ChatPropuesto {
    #[serde(flatten)]
    pub chat: FilaChat,
    pub puntos: i64,
    /// Por qué se propone, una razón por renglón.
    pub razones: String,
    /// El contrato que se propone (código), si se ve uno.
    pub contrato_propuesto: Option<String>,
}

/// La lista «Propuestos» de WhatsApp, de más a menos seguro.
pub async fn chats_propuestos(d: &Datos) -> R<Vec<ChatPropuesto>> {
    let mut sin_decidir = chats::lista(&d.pool, d.org(), Some("sin_decidir"), None)
        .await
        .map_err(texto)?;
    let lista = propuestos::lista(&d.pool, d.org()).await.map_err(texto)?;
    Ok(lista
        .into_iter()
        .filter_map(|p| {
            let i = sin_decidir.iter().position(|c| c.id == p.chat_id)?;
            Some(ChatPropuesto {
                chat: sin_decidir.swap_remove(i),
                puntos: p.puntos,
                razones: p.razones,
                contrato_propuesto: p.contrato,
            })
        })
        .collect())
}

/// «No, personal» (`personal`: queda con la etiqueta Personal y no se vuelve a proponer) o «Más tarde»
/// (`mas_tarde`: se oculta 7 días). «Sí, de trabajo» es marcar el chat (comando `marcar`).
pub async fn responder_propuesto(d: &Datos, canal_id: &str, respuesta: &str) -> R<()> {
    let chat = chats::buscar(&d.pool, d.org(), canal_id)
        .await
        .map_err(texto)?;
    let estado = match respuesta {
        "personal" => {
            chats::marcar_personal(&d.pool, d.org(), &chat)
                .await
                .map_err(texto)?;
            "rechazado"
        }
        "mas_tarde" => "mas_tarde",
        otra => return Err(format!("respuesta «{otra}» no válida")),
    };
    propuestos::resolver(&d.pool, d.org(), &chat.id, estado)
        .await
        .map_err(texto)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    #[tokio::test]
    async fn propuestos_y_sus_respuestas() {
        let tmp = tempfile::tempdir().unwrap();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let config = Config::de_fabrica();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        let d = Datos {
            carpeta,
            config,
            pool,
        };
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
             VALUES ('a', ?1, 'a@g.us', 'Comité de obra', 1, 'sin_decidir', '2026-12-14'),
                    ('b', ?1, 'b@g.us', 'Residentes de obra', 1, 'sin_decidir', '2026-12-14');
             INSERT INTO wa_propuestos (organizacion_id, chat_id, puntos, razones, estado, actualizada)
             VALUES (?1, 'a', 6, 'el nombre dice «obra»', 'propuesto', '2026-12-14'),
                    (?1, 'b', 5, 'el nombre dice «obra»', 'propuesto', '2026-12-14')",
        )
        .bind(d.org())
        .execute(&d.pool)
        .await
        .unwrap();
        let lista = chats_propuestos(&d).await.unwrap();
        assert_eq!(lista.len(), 2);
        assert_eq!((lista[0].chat.id.as_str(), lista[0].puntos), ("a", 6));
        assert_eq!(lista[0].chat.marca, "sin_decidir", "proponer no marca nada");

        responder_propuesto(&d, "a@g.us", "personal").await.unwrap();
        responder_propuesto(&d, "b@g.us", "mas_tarde")
            .await
            .unwrap();
        assert!(responder_propuesto(&d, "b@g.us", "quiza").await.is_err());
        assert!(chats_propuestos(&d).await.unwrap().is_empty());
        let personal = chats::lista(&d.pool, d.org(), Some("personal"), None)
            .await
            .unwrap();
        assert_eq!(personal.len(), 1);
    }
}
