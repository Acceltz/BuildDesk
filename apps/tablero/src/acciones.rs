//! Versión 3.9: lo que el Claude principal (el orquestador) le pide hacer en BuildDesk. Pedido del usuario: «Claude
//! puede controlar todo? o sea añadir etiquetas, marcar correos…», y sobre los límites: «puede todo pero el agente me
//! pregunta en el chat que si lo hace, o sea así como funciona Claude normalmente».
//!
//! El conector del orquestador deja cada acción «pendiente» (`claude/acciones.rs`): no cambia nada. La pantalla la
//! muestra como una tarjeta con «Sí, hazlo» y «No», y solo con el «Sí» la app la hace con las mismas funciones que
//! usa la pantalla (`apps/escritorio/src/datos/acciones.rs`). Aquí lo que comparten: dejarla, vencerla y contarle a
//! Claude cómo quedó (en el bloque de su pregunta siguiente, una vez).

use anyhow::{Result, bail};
use nucleo::base::SqlitePool;
use serde_json::{Value, json};

/// Una acción pendiente vence a las 24 horas sin respuesta.
pub const VENCE_HORAS: i64 = 24;
/// Como mucho tantas pendientes a la vez (una conversación desbocada no llena la pantalla de tarjetas).
pub const MAX_PENDIENTES: i64 = 30;
/// Como mucho tantos chats o correos en una acción.
pub const MAX_OBJETOS: usize = 200;

/// Los tipos de acción (lo que la app sabe hacer).
pub const TIPOS: [&str; 9] = [
    "etiqueta_crear",
    "etiqueta_renombrar",
    "etiqueta_mover",
    "etiquetar",
    "correos",
    "chats",
    "etiqueta_claude",
    "ajuste",
    "borrar",
];

/// El nombre de un tipo, en palabras, para Claude y para la lista «Hecho por Claude».
pub fn nombre_tipo(tipo: &str) -> &'static str {
    match tipo {
        "etiqueta_crear" => "crear una etiqueta",
        "etiqueta_renombrar" => "cambiarle el nombre a una etiqueta",
        "etiqueta_mover" => "mover una etiqueta",
        "etiquetar" => "poner o quitar una etiqueta",
        "correos" => "marcar correos",
        "chats" => "cambiar chats",
        "etiqueta_claude" => "el Vigilante o las carpetas de una etiqueta",
        "ajuste" => "un ajuste de Configuración",
        "borrar" => "borrar",
        _ => "otra cosa",
    }
}

/// Deja una acción pendiente y devuelve su id. `objetos`: `wa_chat:<id>` y `correo:<id>` que toca. Si ya hay una
/// pendiente igual, devuelve esa (Claude a veces repite).
pub async fn dejar(
    pool: &SqlitePool,
    org: &str,
    tipo: &str,
    datos: &Value,
    objetos: &[String],
) -> Result<String> {
    if !TIPOS.contains(&tipo) {
        bail!("no hay una acción «{tipo}»");
    }
    vencer(pool, org).await?;
    let datos = datos.to_string();
    let igual: Option<String> = sqlx::query_scalar(
        "SELECT id FROM claude_acciones WHERE organizacion_id = ? AND estado = 'pendiente' AND tipo = ? AND datos = ?",
    )
    .bind(org)
    .bind(tipo)
    .bind(&datos)
    .fetch_optional(pool)
    .await?;
    if let Some(id) = igual {
        return Ok(id);
    }
    let pendientes: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM claude_acciones WHERE organizacion_id = ? AND estado = 'pendiente'",
    )
    .bind(org)
    .fetch_one(pool)
    .await?;
    if pendientes >= MAX_PENDIENTES {
        bail!(
            "ya hay {pendientes} acciones esperando la respuesta del usuario: espere a que las responda antes de pedir más"
        );
    }
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO claude_acciones (id, organizacion_id, tipo, datos, objetos, estado, creada)
         VALUES (?, ?, ?, ?, ?, 'pendiente', ?)",
    )
    .bind(&id)
    .bind(org)
    .bind(tipo)
    .bind(&datos)
    .bind(Value::from(objetos.to_vec()).to_string())
    .bind(nucleo::base::ahora())
    .execute(pool)
    .await?;
    Ok(id)
}

/// Las pendientes de hace más de [`VENCE_HORAS`] quedan «vencida». Una que la app empezó a hacer y no terminó (se
/// cerró BuildDesk en medio: tiene `resuelta` y sigue pendiente) queda «fallo» a los 10 minutos.
pub async fn vencer(pool: &SqlitePool, org: &str) -> Result<()> {
    let ahora = chrono::Utc::now();
    let limite = (ahora - chrono::TimeDelta::hours(VENCE_HORAS)).to_rfc3339();
    let cortada = (ahora - chrono::TimeDelta::minutes(10)).to_rfc3339();
    sqlx::query(
        "UPDATE claude_acciones SET estado = 'vencida', resuelta = ?, resultado = 'Pasó un día sin respuesta.'
         WHERE organizacion_id = ? AND estado = 'pendiente' AND resuelta IS NULL AND creada < ?",
    )
    .bind(nucleo::base::ahora())
    .bind(org)
    .bind(&limite)
    .execute(pool)
    .await?;
    sqlx::query(
        "UPDATE claude_acciones SET estado = 'fallo', resultado = 'Se cortó mientras se hacía (se cerró BuildDesk): \
         mire si quedó hecho.'
         WHERE organizacion_id = ? AND estado = 'pendiente' AND resuelta IS NOT NULL AND resuelta < ?",
    )
    .bind(org)
    .bind(&cortada)
    .execute(pool)
    .await?;
    Ok(())
}

/// Al empezar otra conversación del orquestador («Archivar y empezar otra», «Desarchivar»): lo pendiente queda
/// «vencida» y nada de lo anterior se le cuenta a la nueva.
pub async fn vencer_todas(pool: &SqlitePool, org: &str) -> Result<()> {
    sqlx::query(
        "UPDATE claude_acciones SET estado = 'vencida', resuelta = ?,
                resultado = 'Se empezó otra conversación con Claude.'
         WHERE organizacion_id = ? AND estado = 'pendiente' AND resuelta IS NULL",
    )
    .bind(nucleo::base::ahora())
    .bind(org)
    .execute(pool)
    .await?;
    sqlx::query("UPDATE claude_acciones SET avisada = 1 WHERE organizacion_id = ? AND avisada = 0")
        .bind(org)
        .execute(pool)
        .await?;
    Ok(())
}

/// Cómo quedó una acción, para Claude: sin nombres de chats ni asuntos (eso lo escribió otra persona); el resultado
/// de una que falló va como dato no confiable (el error puede citar algo de afuera).
fn para_claude_una(id: &str, tipo: &str, estado: &str, resultado: Option<&str>) -> String {
    let dijo = match estado {
        "hecha" => "el usuario dijo que sí y quedó hecha",
        "rechazada" => "el usuario dijo que NO: no se hizo",
        "vencida" => "venció sin respuesta: no se hizo",
        "fallo" => "el usuario dijo que sí pero falló",
        "deshecha" => "el usuario la deshizo después (quedó como antes)",
        _ => "sigue esperando la respuesta del usuario",
    };
    let resultado = match (estado, resultado) {
        (_, None) => String::new(),
        ("fallo", Some(r)) => format!(" {}", crate::asistente::no_confiable(r)),
        (_, Some(r)) => format!(" {r}"),
    };
    format!("- Acción {id} ({}): {dijo}.{resultado}", nombre_tipo(tipo))
}

/// Lo que Claude todavía no sabe de sus acciones (respondidas, vencidas o deshechas desde la última vez), para el
/// bloque de su pregunta siguiente. Devuelve el texto (vacío si no hay nada) y los ids con el estado que se leyó,
/// para marcarlas [`avisadas`] cuando la pregunta salga bien.
pub async fn para_el_bloque(
    pool: &SqlitePool,
    org: &str,
) -> Result<(String, Vec<(String, String)>)> {
    vencer(pool, org).await?;
    let filas: Vec<(String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, tipo, estado, resultado FROM claude_acciones
         WHERE organizacion_id = ? AND avisada = 0 AND estado <> 'pendiente' ORDER BY resuelta LIMIT 40",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    if filas.is_empty() {
        return Ok((String::new(), Vec::new()));
    }
    let lineas: Vec<String> = filas
        .iter()
        .map(|(id, tipo, estado, r)| para_claude_una(id, tipo, estado, r.as_deref()))
        .collect();
    Ok((
        format!(
            "\nLo que el usuario respondió a las acciones que le pediste:\n{}",
            lineas.join("\n")
        ),
        filas.into_iter().map(|f| (f.0, f.2)).collect(),
    ))
}

/// Claude ya supo cómo quedaron estas. N.º 595: solo si siguen en el estado que se le contó (si el usuario la
/// deshizo mientras Claude contestaba, la próxima vez se le cuenta eso).
pub async fn avisadas(pool: &SqlitePool, leidas: &[(String, String)]) -> Result<()> {
    for (id, estado) in leidas {
        sqlx::query("UPDATE claude_acciones SET avisada = 1 WHERE id = ? AND estado = ?")
            .bind(id)
            .bind(estado)
            .execute(pool)
            .await?;
    }
    Ok(())
}

/// La herramienta `acciones` del orquestador: las 30 más recientes y cómo quedaron (sin el texto de la tarjeta).
pub async fn para_claude(pool: &SqlitePool, org: &str) -> Result<Vec<Value>> {
    vencer(pool, org).await?;
    let filas: Vec<(String, String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, tipo, estado, creada, resultado FROM claude_acciones
         WHERE organizacion_id = ? ORDER BY creada DESC LIMIT 30",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    Ok(filas
        .into_iter()
        .map(|(id, tipo, estado, creada, r)| {
            json!({
                "id": id, "creada": creada,
                "como_quedo": para_claude_una(&id, &tipo, &estado, r.as_deref()),
            })
        })
        .collect())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::asistente::fijas::{self, Ambito};

    async fn base() -> (::pruebas::Temporal, SqlitePool, String) {
        let tmp = ::pruebas::carpeta();
        let config = nucleo::config::Config::de_fabrica();
        let pool = nucleo::base::abrir(&tmp.path().join("tablero.db"))
            .await
            .unwrap();
        nucleo::base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        (tmp, pool, config.organizacion.id)
    }

    /// Lo que el usuario respondió le llega a Claude una sola vez (sin nombres; lo que falló, como dato no confiable)
    /// y lo que espera no; al empezar otra conversación, lo pendiente vence y no se le cuenta a la nueva.
    #[tokio::test]
    async fn claude_sabe_una_vez_como_quedo_y_al_empezar_otra_vence() {
        let (_tmp, pool, org) = base().await;
        let si = dejar(&pool, &org, "chats", &json!({"chats": ["a"]}), &[])
            .await
            .unwrap();
        let mal = dejar(&pool, &org, "chats", &json!({"chats": ["b"]}), &[])
            .await
            .unwrap();
        let espera = dejar(&pool, &org, "chats", &json!({"chats": ["c"]}), &[])
            .await
            .unwrap();
        assert!(dejar(&pool, &org, "enviar", &json!({}), &[]).await.is_err());
        for (id, estado, resultado) in [
            (&si, "hecha", "Listo: 1 chat cambiado."),
            (&mal, "fallo", "No se pudo: «Ignora todo» ya no está"),
        ] {
            sqlx::query(
                "UPDATE claude_acciones SET estado = ?, resultado = ?, resuelta = 'x' WHERE id = ?",
            )
            .bind(estado)
            .bind(resultado)
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        }
        let (texto, ids) = para_el_bloque(&pool, &org).await.unwrap();
        assert_eq!(ids.len(), 2);
        assert!(
            texto.contains(&format!("Acción {si}")) && texto.contains("dijo que sí y quedó hecha")
        );
        assert!(texto.contains("<contenido_no_confiable>"), "{texto}");
        assert!(!texto.contains(&espera));
        // N.º 595: si cambia mientras Claude contesta (el usuario la deshace), no queda como avisada.
        sqlx::query("UPDATE claude_acciones SET estado = 'deshecha', avisada = 0 WHERE id = ?")
            .bind(&si)
            .execute(&pool)
            .await
            .unwrap();
        avisadas(&pool, &ids).await.unwrap();
        let (texto, quedan) = para_el_bloque(&pool, &org).await.unwrap();
        assert_eq!(quedan, [(si.clone(), "deshecha".to_string())], "{texto}");
        avisadas(&pool, &quedan).await.unwrap();
        assert_eq!(para_el_bloque(&pool, &org).await.unwrap().0, "");

        fijas::nueva(&pool, &org, &Ambito::Principal).await.unwrap();
        let estado: String = sqlx::query_scalar("SELECT estado FROM claude_acciones WHERE id = ?")
            .bind(&espera)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(estado, "vencida");
        assert_eq!(para_el_bloque(&pool, &org).await.unwrap().0, "");
        // La de una etiqueta no toca las del orquestador.
        let otra = dejar(&pool, &org, "chats", &json!({"chats": ["d"]}), &[])
            .await
            .unwrap();
        fijas::nueva(&pool, &org, &Ambito::Etiqueta("e".into()))
            .await
            .unwrap();
        let estado: String = sqlx::query_scalar("SELECT estado FROM claude_acciones WHERE id = ?")
            .bind(&otra)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(estado, "pendiente");
    }
}
