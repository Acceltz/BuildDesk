//! Lo que falta en el correo (paso 4.3c): responder «¿de qué contrato es?» y marcar correos hechos.
//! Solo cambia la base del Tablero: en Gmail u Outlook el correo sigue igual.

use nucleo::base::{SqlitePool, ahora};
use nucleo::contratos::Contrato;
use sqlx::FromRow;

use crate::Resultado;

/// Las preguntas de contrato abiertas de un remitente (solo de lo de trabajo).
#[derive(Debug, Clone, PartialEq, FromRow, serde::Serialize)]
pub struct DeRemitente {
    /// En minúsculas; vacío si el correo no traía remitente.
    pub remitente: String,
    pub nombre: Option<String>,
    pub correos: i64,
    /// El asunto y la fecha del más reciente, para reconocerlo.
    pub asunto: Option<String>,
    pub fecha: Option<String>,
}

/// Las preguntas «¿de qué contrato es?» abiertas, juntas por remitente (los que más tienen primero). Solo lo de
/// trabajo: lo que tiene Personal no pregunta (vista `claude_correos`).
pub async fn por_remitente(pool: &SqlitePool, org: &str) -> Resultado<Vec<DeRemitente>> {
    // SQLite: con MAX(c.fecha), el asunto y el nombre salen de esa misma fila (el más reciente).
    Ok(sqlx::query_as(
        "SELECT LOWER(COALESCE(c.remitente, '')) AS remitente, c.remitente_nombre AS nombre, COUNT(*) AS correos,
                c.asunto, MAX(c.fecha) AS fecha
         FROM preguntas p
         JOIN claude_correos c ON c.organizacion_id = p.organizacion_id AND c.id = p.objeto_id
         WHERE p.organizacion_id = ? AND p.estado = 'abierta' AND p.tipo = 'contrato_de_correo'
           AND p.objeto_tipo = 'correo'
         GROUP BY 1
         ORDER BY correos DESC, fecha DESC",
    )
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// Cuántos correos preguntan de qué contrato son (lo mismo que suma `por_remitente`, sin armar la lista).
pub async fn cuantas(pool: &SqlitePool, org: &str) -> Resultado<i64> {
    Ok(sqlx::query_scalar(
        "SELECT COUNT(*) FROM preguntas p
         JOIN claude_correos c ON c.organizacion_id = p.organizacion_id AND c.id = p.objeto_id
         WHERE p.organizacion_id = ? AND p.estado = 'abierta' AND p.tipo = 'contrato_de_correo'
           AND p.objeto_tipo = 'correo'",
    )
    .bind(org)
    .fetch_one(pool)
    .await?)
}

/// A qué correos se les pone el contrato.
#[derive(Debug, Clone, Copy)]
pub enum Cuales<'a> {
    /// Uno solo (tenga o no pregunta).
    Correo(&'a str),
    /// Los que preguntan, de ese remitente.
    Remitente(&'a str),
}

/// Pone el contrato (`None`: ninguno) a esos correos y responde su pregunta (o la descarta, si es ninguno).
/// `aprender`, con un remitente y un contrato: sus próximos correos van solos a ese contrato (la regla del
/// remitente; si ya tenía una con otro contrato, se cambia). Devuelve cuántos correos se tocaron.
pub async fn poner_contrato(
    pool: &SqlitePool,
    org: &str,
    cuales: Cuales<'_>,
    contrato: Option<&Contrato>,
    razon: &str,
    aprender: bool,
) -> Resultado<usize> {
    // IMMEDIATE: lee y después escribe; así espera al servicio en vez de fallar con «ocupado».
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let ids: Vec<String> = match cuales {
        Cuales::Correo(id) => vec![id.to_owned()],
        Cuales::Remitente(r) => {
            sqlx::query_scalar(
                "SELECT p.objeto_id FROM preguntas p
                 JOIN claude_correos c ON c.organizacion_id = p.organizacion_id AND c.id = p.objeto_id
                 WHERE p.organizacion_id = ? AND p.estado = 'abierta' AND p.tipo = 'contrato_de_correo'
                   AND p.objeto_tipo = 'correo' AND LOWER(COALESCE(c.remitente, '')) = LOWER(?)",
            )
            .bind(org)
            .bind(r.trim())
            .fetch_all(&mut *tx)
            .await?
        }
    };
    let (contrato_id, codigo) = (contrato.map(|c| &c.id), contrato.map(|c| &c.codigo));
    for id in &ids {
        sqlx::query(
            "UPDATE correos SET contrato_id = ?, contrato_razon = ? WHERE organizacion_id = ? AND id = ?",
        )
        .bind(contrato_id)
        .bind(contrato.map(|_| razon))
        .bind(org)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        // Su plazo (si arrancó uno) queda con el mismo contrato.
        sqlx::query(
            "UPDATE plazos SET contrato_id = ?1
             WHERE organizacion_id = ?2 AND id = (SELECT plazo_id FROM correos WHERE organizacion_id = ?2 AND id = ?3)",
        )
        .bind(contrato_id)
        .bind(org)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE preguntas SET estado = ?, respuesta = ?, respondida = ?
             WHERE organizacion_id = ? AND objeto_tipo = 'correo' AND objeto_id = ? AND estado = 'abierta'
               AND tipo = 'contrato_de_correo'",
        )
        .bind(if contrato.is_some() {
            "respondida"
        } else {
            "descartada"
        })
        .bind(codigo)
        .bind(ahora())
        .bind(org)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    if let (true, Cuales::Remitente(r), Some(c)) = (aprender, cuales, contrato) {
        let r = r.trim().to_lowercase();
        if !r.is_empty() {
            let cambiada = sqlx::query(
                "UPDATE reglas SET contrato_id = ? WHERE organizacion_id = ? AND tipo = 'remitente' AND valor = ?
                   AND activa = 1 AND contrato_id IS NOT NULL",
            )
            .bind(&c.id)
            .bind(org)
            .bind(&r)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if cambiada == 0 {
                sqlx::query(
                    "INSERT INTO reglas (id, organizacion_id, tipo, valor, contrato_id, creada)
                     VALUES (?, ?, 'remitente', ?, ?, ?)",
                )
                .bind(uuid::Uuid::new_v4().to_string())
                .bind(org)
                .bind(&r)
                .bind(&c.id)
                .bind(ahora())
                .execute(&mut *tx)
                .await?;
            }
        }
    }
    tx.commit().await?;
    Ok(ids.len())
}

/// Marca un correo recibido como hecho, y con él los anteriores de su conversación (lo que llegue después
/// queda pendiente); `false` lo devuelve a pendientes (solo ese). Devuelve cuántos cambiaron.
pub async fn marcar_hecho(pool: &SqlitePool, org: &str, id: &str, hecho: bool) -> Resultado<u64> {
    let consulta = if hecho {
        "UPDATE correos SET estado = 'hecho'
         WHERE organizacion_id = ?1 AND carpeta = 'recibidos' AND estado <> 'hecho'
           AND (id = ?2 OR EXISTS (
                SELECT 1 FROM correos e WHERE e.organizacion_id = ?1 AND e.id = ?2 AND e.hilo <> ''
                  AND correos.hilo = e.hilo AND COALESCE(correos.fecha, '') <= COALESCE(e.fecha, '')))"
    } else {
        "UPDATE correos SET estado = 'leido'
         WHERE organizacion_id = ?1 AND id = ?2 AND carpeta = 'recibidos' AND estado = 'hecho'"
    };
    Ok(sqlx::query(consulta)
        .bind(org)
        .bind(id)
        .execute(pool)
        .await?
        .rows_affected())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::config::Organizacion;

    const ORG: &str = "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5";

    async fn base_con_correos(tmp: &tempfile::TempDir) -> SqlitePool {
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
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('k', ?1, 'yo@propia.example', 'gmail', 'k', '2026-01-01')",
            "INSERT INTO contratos (id, organizacion_id, codigo, nombre, lado, creado)
                 VALUES ('c7', ?1, 'C007', 'Vía', 'obra', '2026-01-01')",
            // Ana: dos correos que preguntan y la respuesta de ella en la misma conversación.
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, remitente_nombre,
                 asunto, ruta_eml, hilo, fecha, creado) VALUES
                 ('a1', ?1, 'k', 'm1', 'recibidos', 'Ana@Obra.example', 'Ana', 'Acta', 'x', 'h1', '2026-12-01', 'x'),
                 ('a2', ?1, 'k', 'm2', 'recibidos', 'ana@obra.example', 'Ana Ruiz', 'Informe', 'x', 'h2', '2026-12-03', 'x'),
                 ('a3', ?1, 'k', 'm3', 'recibidos', 'ana@obra.example', 'Ana Ruiz', 'Re: Acta', 'x', 'h1', '2026-12-02', 'x'),
                 ('a4', ?1, 'k', 'm4', 'recibidos', 'ana@obra.example', 'Ana Ruiz', 'Re: Acta', 'x', 'h1', '2026-12-05', 'x'),
                 ('t1', ?1, 'k', 'm5', 'recibidos', 'tia@familia.example', 'Tía', 'Hola', 'x', 'h3', '2026-12-04', 'x'),
                 ('a5', ?1, 'k', 'm7', 'recibidos', 'ana@obra.example', 'Ana Ruiz', 'Fotos del paseo', 'x', 'h5', '2026-12-04', 'x'),
                 ('e1', ?1, 'k', 'm6', 'enviados', 'yo@propia.example', 'Yo', 'Re: Acta', 'x', 'h1', '2026-12-02', 'x')",
            "INSERT INTO preguntas (id, organizacion_id, tipo, objeto_tipo, objeto_id, texto, creada) VALUES
                 ('q1', ?1, 'contrato_de_correo', 'correo', 'a1', '¿De qué contrato?', 'x'),
                 ('q2', ?1, 'contrato_de_correo', 'correo', 'a2', '¿De qué contrato?', 'x'),
                 ('q3', ?1, 'contrato_de_correo', 'correo', 't1', '¿De qué contrato?', 'x'),
                 ('q5', ?1, 'contrato_de_correo', 'correo', 'a5', '¿De qué contrato?', 'x')",
            "INSERT INTO plazos (id, organizacion_id, origen_tipo, origen_id, descripcion, desde, dias, tipo_dias, vence, creado)
                 VALUES ('pl1', ?1, 'correo', 'a2', 'Responder', '2026-12-03', 15, 'habiles', '2026-12-24', 'x')",
            "UPDATE correos SET plazo_id = 'pl1' WHERE id = 'a2'",
            // Lo de la tía es personal: no se pregunta en pantalla.
            "INSERT INTO etiquetas (id, organizacion_id, nombre, creada) VALUES ('per', ?1, 'Personal', 'x')",
            "INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado)
                 VALUES (?1, 'per', 'correo', 't1', 'manual', 'x'), (?1, 'per', 'correo', 'a5', 'manual', 'x')",
        ] {
            sqlx::query(sql).bind(ORG).execute(&pool).await.unwrap();
        }
        pool
    }

    async fn uno(pool: &SqlitePool, sql: &'static str) -> Option<String> {
        sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
    }

    #[tokio::test]
    async fn se_responde_por_remitente_y_aprende_para_los_proximos() {
        let tmp = tempfile::tempdir().unwrap();
        let pool = base_con_correos(&tmp).await;
        let grupos = por_remitente(&pool, ORG).await.unwrap();
        assert_eq!(
            grupos,
            [DeRemitente {
                remitente: "ana@obra.example".into(),
                nombre: Some("Ana Ruiz".into()),
                correos: 2,
                asunto: Some("Informe".into()),
                fecha: Some("2026-12-03".into()),
            }],
            "mayúsculas juntas, lo personal no sale"
        );
        assert_eq!(cuantas(&pool, ORG).await.unwrap(), 2, "igual que la lista");

        let c7 = nucleo::contratos::por_codigo(&pool, ORG, "C007")
            .await
            .unwrap()
            .unwrap();
        let n = poner_contrato(
            &pool,
            ORG,
            Cuales::Remitente("ANA@obra.example"),
            Some(&c7),
            "lo escogió usted",
            true,
        )
        .await
        .unwrap();
        assert_eq!(n, 2);
        assert_eq!(
            uno(
                &pool,
                "SELECT GROUP_CONCAT(id) FROM (SELECT id FROM correos WHERE contrato_id = 'c7' ORDER BY id)"
            )
            .await
            .as_deref(),
            Some("a1,a2"),
            "solo los que preguntaban, y no el personal de ella"
        );
        assert_eq!(
            uno(&pool, "SELECT estado FROM preguntas WHERE id = 'q5'")
                .await
                .as_deref(),
            Some("abierta")
        );
        assert_eq!(
            uno(&pool, "SELECT contrato_id FROM plazos WHERE id = 'pl1'")
                .await
                .as_deref(),
            Some("c7"),
            "el plazo sigue al correo"
        );
        assert_eq!(
            uno(&pool, "SELECT GROUP_CONCAT(estado || respuesta) FROM (SELECT * FROM preguntas WHERE id IN ('q1','q2') ORDER BY id)").await.as_deref(),
            Some("respondidaC007,respondidaC007")
        );
        assert!(por_remitente(&pool, ORG).await.unwrap().is_empty());
        assert_eq!(cuantas(&pool, ORG).await.unwrap(), 0);
        let regla = crate::cuentas::reglas_activas(&pool, ORG).await.unwrap();
        assert_eq!(regla.len(), 1);
        assert_eq!(
            (
                regla[0].tipo.as_str(),
                regla[0].valor.as_str(),
                regla[0].contrato_id.as_deref()
            ),
            ("remitente", "ana@obra.example", Some("c7"))
        );

        // Aprender otra vez con otro contrato cambia la regla, no deja dos.
        sqlx::query("INSERT INTO contratos (id, organizacion_id, codigo, nombre, lado, creado) VALUES ('c8', ?, 'C008', 'Puente', 'obra', 'x')")
            .bind(ORG)
            .execute(&pool)
            .await
            .unwrap();
        let c8 = nucleo::contratos::por_codigo(&pool, ORG, "C008")
            .await
            .unwrap()
            .unwrap();
        poner_contrato(
            &pool,
            ORG,
            Cuales::Remitente("ana@obra.example"),
            Some(&c8),
            "x",
            true,
        )
        .await
        .unwrap();
        let regla = crate::cuentas::reglas_activas(&pool, ORG).await.unwrap();
        assert_eq!(
            (regla.len(), regla[0].contrato_id.as_deref()),
            (1, Some("c8"))
        );

        // «Ninguno» a un solo correo: le quita el contrato y descarta su pregunta.
        poner_contrato(&pool, ORG, Cuales::Correo("t1"), None, "x", true)
            .await
            .unwrap();
        assert_eq!(
            uno(&pool, "SELECT estado FROM preguntas WHERE id = 'q3'")
                .await
                .as_deref(),
            Some("descartada")
        );
    }

    #[tokio::test]
    async fn hecho_se_lleva_lo_anterior_de_la_conversacion_y_se_deshace_uno() {
        let tmp = tempfile::tempdir().unwrap();
        let pool = base_con_correos(&tmp).await;
        // a3 es del 2: se lleva a1 (del 1), no a4 (llegó después) ni lo enviado.
        assert_eq!(marcar_hecho(&pool, ORG, "a3", true).await.unwrap(), 2);
        let estados = || async {
            uno(
                &pool,
                "SELECT GROUP_CONCAT(id || '=' || estado) FROM (SELECT id, estado FROM correos ORDER BY id)",
            )
            .await
            .unwrap()
        };
        assert_eq!(
            estados().await,
            "a1=hecho,a2=nuevo,a3=hecho,a4=nuevo,a5=nuevo,e1=nuevo,t1=nuevo"
        );
        assert_eq!(marcar_hecho(&pool, ORG, "a3", true).await.unwrap(), 0);
        assert_eq!(marcar_hecho(&pool, ORG, "e1", true).await.unwrap(), 0);
        assert_eq!(marcar_hecho(&pool, ORG, "a1", false).await.unwrap(), 1);
        assert_eq!(
            estados().await,
            "a1=leido,a2=nuevo,a3=hecho,a4=nuevo,a5=nuevo,e1=nuevo,t1=nuevo"
        );
    }
}
