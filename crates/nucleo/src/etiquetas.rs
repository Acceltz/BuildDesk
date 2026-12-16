//! Etiquetas propias (Personal, Bancos, Familia…) para correos y chats, y sus reglas para correos:
//! «si viene de tal correo o dominio, o dice tal palabra → tal etiqueta». Las reglas se aplican a todo lo
//! guardado (se puede repetir sin duplicar); lo que ninguna alcanza se etiqueta a mano.

use sqlx::{FromRow, SqlitePool};

use crate::base::ahora;
use crate::busqueda::consulta_fts;
use crate::{Error, Resultado};

/// La etiqueta que reciben los chats que antes se marcaban «personal» (sin guardar nada).
pub const PERSONAL: &str = "Personal";
const TIPOS_DE_REGLA: [&str; 3] = ["remitente", "dominio", "palabra"];
const OBJETOS: [&str; 2] = ["correo", "wa_chat"];

#[derive(Debug, Clone, PartialEq, FromRow, serde::Serialize)]
pub struct Etiqueta {
    pub id: String,
    pub nombre: String,
    pub correos: i64,
    pub chats: i64,
}

#[derive(Debug, Clone, PartialEq, FromRow, serde::Serialize)]
pub struct ReglaEtiqueta {
    pub id: String,
    pub etiqueta_id: String,
    pub etiqueta: String,
    pub tipo: String,
    pub valor: String,
}

pub async fn lista(pool: &SqlitePool, org: &str) -> Resultado<Vec<Etiqueta>> {
    Ok(sqlx::query_as(
        "SELECT e.id, e.nombre,
                (SELECT COUNT(*) FROM etiquetados x WHERE x.etiqueta_id = e.id AND x.objeto_tipo = 'correo') AS correos,
                (SELECT COUNT(*) FROM etiquetados x WHERE x.etiqueta_id = e.id AND x.objeto_tipo = 'wa_chat') AS chats
         FROM etiquetas e WHERE e.organizacion_id = ? ORDER BY e.nombre COLLATE NOCASE",
    )
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// Crea una etiqueta; si ya existe una con ese nombre (sin importar mayúsculas), devuelve esa.
pub async fn crear(pool: &SqlitePool, org: &str, nombre: &str) -> Resultado<String> {
    let nombre = nombre.trim();
    if nombre.is_empty() {
        return Err(Error::Datos("la etiqueta necesita un nombre".into()));
    }
    let existente: Option<String> = sqlx::query_scalar(
        "SELECT id FROM etiquetas WHERE organizacion_id = ? AND LOWER(nombre) = LOWER(?)",
    )
    .bind(org)
    .bind(nombre)
    .fetch_optional(pool)
    .await?;
    if let Some(id) = existente {
        return Ok(id);
    }
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO etiquetas (id, organizacion_id, nombre, creada) VALUES (?, ?, ?, ?)")
        .bind(&id)
        .bind(org)
        .bind(nombre)
        .bind(ahora())
        .execute(pool)
        .await?;
    Ok(id)
}

/// Borra la etiqueta, sus reglas y a quién la tenía (los correos y chats no se tocan).
pub async fn borrar(pool: &SqlitePool, org: &str, id: &str) -> Resultado<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    for sql in [
        "DELETE FROM etiquetados WHERE organizacion_id = ? AND etiqueta_id = ?",
        "DELETE FROM etiquetas_quitadas WHERE organizacion_id = ? AND etiqueta_id = ?",
        "DELETE FROM etiqueta_reglas WHERE organizacion_id = ? AND etiqueta_id = ?",
        "DELETE FROM etiquetas WHERE organizacion_id = ? AND id = ?",
    ] {
        sqlx::query(sql)
            .bind(org)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn reglas(pool: &SqlitePool, org: &str) -> Resultado<Vec<ReglaEtiqueta>> {
    Ok(sqlx::query_as(
        "SELECT r.id, r.etiqueta_id, e.nombre AS etiqueta, r.tipo, r.valor
         FROM etiqueta_reglas r JOIN etiquetas e ON e.id = r.etiqueta_id
         WHERE r.organizacion_id = ? ORDER BY e.nombre COLLATE NOCASE, r.tipo, r.valor",
    )
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// Agrega una regla y la aplica de una vez a todo lo guardado. Devuelve cuántos correos etiquetó.
pub async fn agregar_regla(
    pool: &SqlitePool,
    org: &str,
    etiqueta_id: &str,
    tipo: &str,
    valor: &str,
) -> Resultado<u64> {
    let valor = valor.trim().trim_start_matches('@');
    if !TIPOS_DE_REGLA.contains(&tipo) {
        return Err(Error::Datos(
            "la regla es por remitente, dominio o palabra".into(),
        ));
    }
    if valor.is_empty() {
        return Err(Error::Datos("falta el valor de la regla".into()));
    }
    sqlx::query(
        "INSERT INTO etiqueta_reglas (id, organizacion_id, etiqueta_id, tipo, valor, creada)
         SELECT ?, ?, id, ?, ?, ? FROM etiquetas WHERE organizacion_id = ? AND id = ?",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(org)
    .bind(tipo)
    .bind(valor)
    .bind(ahora())
    .bind(org)
    .bind(etiqueta_id)
    .execute(pool)
    .await?;
    aplicar(pool, org).await
}

/// Quita una regla y lo que esa etiqueta tenía por reglas; las que quedan se vuelven a aplicar
/// (lo puesto a mano no se toca).
pub async fn borrar_regla(pool: &SqlitePool, org: &str, id: &str) -> Resultado<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query(
        "DELETE FROM etiquetados WHERE organizacion_id = ? AND origen = 'regla'
           AND etiqueta_id = (SELECT etiqueta_id FROM etiqueta_reglas WHERE id = ?)",
    )
    .bind(org)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM etiqueta_reglas WHERE organizacion_id = ? AND id = ?")
        .bind(org)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    aplicar(pool, org).await.map(drop)
}

/// Aplica todas las reglas a todos los correos guardados. Lo que ya tenía la etiqueta no se repite y lo que el
/// usuario le quitó a mano no la vuelve a recibir.
/// Devuelve cuántas etiquetas nuevas puso.
pub async fn aplicar(pool: &SqlitePool, org: &str) -> Resultado<u64> {
    let ahora = ahora();
    let mut puestas = 0;
    // Remitente exacto o dominio (también subdominios), sin importar mayúsculas. En lo enviado se mira a quién iba:
    // lo que el usuario le escribe a un contacto personal también es personal.
    // shortcut: en enviados es «contiene» (familia.example también toca familia.example.co), basta para reglas a mano.
    puestas += sqlx::query(
        "INSERT OR IGNORE INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado)
         SELECT r.organizacion_id, r.etiqueta_id, 'correo', c.id, 'regla', ?
         FROM etiqueta_reglas r JOIN correos c ON c.organizacion_id = r.organizacion_id
         WHERE r.organizacion_id = ? AND (
             (r.tipo = 'remitente' AND LOWER(c.remitente) = LOWER(r.valor))
          OR (r.tipo = 'dominio' AND (LOWER(c.remitente) LIKE '%@' || LOWER(r.valor)
                                   OR LOWER(c.remitente) LIKE '%.' || LOWER(r.valor)))
          OR (c.carpeta = 'enviados' AND r.tipo = 'remitente' AND INSTR(LOWER(c.para), LOWER(r.valor)) > 0)
          OR (c.carpeta = 'enviados' AND r.tipo = 'dominio'
              AND (INSTR(LOWER(c.para), '@' || LOWER(r.valor)) > 0 OR INSTR(LOWER(c.para), '.' || LOWER(r.valor)) > 0)))
           AND NOT EXISTS (SELECT 1 FROM etiquetas_quitadas q WHERE q.etiqueta_id = r.etiqueta_id
                             AND q.objeto_tipo = 'correo' AND q.objeto_id = c.id)",
    )
    .bind(&ahora)
    .bind(org)
    .execute(pool)
    .await?
    .rows_affected();
    // Palabras: con el buscador (sin tildes ni mayúsculas), solo en el asunto o el texto, no en el remitente.
    let palabras: Vec<(String, String)> = sqlx::query_as(
        "SELECT etiqueta_id, valor FROM etiqueta_reglas WHERE organizacion_id = ? AND tipo = 'palabra'",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    for (etiqueta_id, valor) in palabras {
        let Some(consulta) = consulta_fts(&valor, None, false) else {
            continue;
        };
        puestas += sqlx::query(
            "INSERT OR IGNORE INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado)
             SELECT ?, ?, 'correo', b.objeto_id, 'regla', ? FROM busqueda b
             WHERE busqueda MATCH ? AND b.organizacion_id = ? AND b.tipo = 'correo'
               AND NOT EXISTS (SELECT 1 FROM etiquetas_quitadas q WHERE q.etiqueta_id = ?
                                 AND q.objeto_tipo = 'correo' AND q.objeto_id = b.objeto_id)",
        )
        .bind(org)
        .bind(&etiqueta_id)
        .bind(&ahora)
        .bind(format!("{{titulo texto}} : ({consulta})"))
        .bind(org)
        .bind(&etiqueta_id)
        .execute(pool)
        .await?
        .rows_affected();
    }
    Ok(puestas)
}

fn revisar_objeto(objeto_tipo: &str) -> Resultado<()> {
    if OBJETOS.contains(&objeto_tipo) {
        Ok(())
    } else {
        Err(Error::Datos(format!("no se etiqueta un «{objeto_tipo}»")))
    }
}

/// Pone una etiqueta a un correo o un chat (a mano, por regla o por Claude).
pub async fn poner(
    pool: &SqlitePool,
    org: &str,
    etiqueta_id: &str,
    objeto_tipo: &str,
    objeto_id: &str,
    origen: &str,
) -> Resultado<()> {
    revisar_objeto(objeto_tipo)?;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query(
        "DELETE FROM etiquetas_quitadas WHERE organizacion_id = ? AND etiqueta_id = ? AND objeto_tipo = ? AND objeto_id = ?",
    )
    .bind(org)
    .bind(etiqueta_id)
    .bind(objeto_tipo)
    .bind(objeto_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado)
         SELECT ?, id, ?, ?, ?, ? FROM etiquetas WHERE organizacion_id = ? AND id = ?
         ON CONFLICT DO UPDATE SET origen = excluded.origen",
    )
    .bind(org)
    .bind(objeto_tipo)
    .bind(objeto_id)
    .bind(origen)
    .bind(ahora())
    .bind(org)
    .bind(etiqueta_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Quita una etiqueta puesta a un correo o un chat. Queda anotado: una regla no la vuelve a poner.
pub async fn quitar(
    pool: &SqlitePool,
    org: &str,
    etiqueta_id: &str,
    objeto_tipo: &str,
    objeto_id: &str,
) -> Resultado<()> {
    revisar_objeto(objeto_tipo)?;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query(
        "DELETE FROM etiquetados WHERE organizacion_id = ? AND etiqueta_id = ? AND objeto_tipo = ? AND objeto_id = ?",
    )
    .bind(org)
    .bind(etiqueta_id)
    .bind(objeto_tipo)
    .bind(objeto_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT OR IGNORE INTO etiquetas_quitadas (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, quitada)
         SELECT ?, id, ?, ?, ? FROM etiquetas WHERE organizacion_id = ? AND id = ?",
    )
    .bind(org)
    .bind(objeto_tipo)
    .bind(objeto_id)
    .bind(ahora())
    .bind(org)
    .bind(etiqueta_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Las etiquetas de un correo o un chat: (id, nombre).
pub async fn de(
    pool: &SqlitePool,
    org: &str,
    objeto_tipo: &str,
    objeto_id: &str,
) -> Resultado<Vec<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT e.id, e.nombre FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
         WHERE x.organizacion_id = ? AND x.objeto_tipo = ? AND x.objeto_id = ? ORDER BY e.nombre COLLATE NOCASE",
    )
    .bind(org)
    .bind(objeto_tipo)
    .bind(objeto_id)
    .fetch_all(pool)
    .await?)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::base;
    use crate::config::Organizacion;

    const ORG: &str = "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5";

    async fn base_con_correos() -> (tempfile::TempDir, SqlitePool) {
        let tmp = tempfile::tempdir().unwrap();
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
        sqlx::query("INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada) VALUES ('k', ?, 'yo@propia.example', 'gmail', 'k', '2026-01-01')")
            .bind(ORG).execute(&pool).await.unwrap();
        for (id, remitente, asunto, texto) in [
            (
                "c1",
                "Extractos@Banco.example",
                "Su extracto",
                "Adjuntamos su extracto",
            ),
            (
                "c2",
                "avisos@pagos.banco.example",
                "Pago recibido",
                "Gracias por su pago",
            ),
            (
                "c3",
                "tia@familia.example",
                "Cumpleaños",
                "Nos vemos el sábado en la finca",
            ),
            (
                "c4",
                "ing@obra.example",
                "Acta de vecindad",
                "Revisión del acta de vecindad",
            ),
        ] {
            sqlx::query("INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, texto, ruta_eml, fecha, creado) VALUES (?, ?, 'k', ?, 'recibidos', ?, ?, ?, 'x', '2026-12-01T00:00:00Z', '2026-12-01')")
                .bind(id).bind(ORG).bind(id).bind(remitente).bind(asunto).bind(texto)
                .execute(&pool).await.unwrap();
        }
        (tmp, pool)
    }

    async fn con(pool: &SqlitePool, etiqueta: &str) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT x.objeto_id FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
             WHERE e.nombre = ? ORDER BY x.objeto_id",
        )
        .bind(etiqueta)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn en_lo_enviado_la_regla_mira_a_quien_iba() {
        let (_tmp, pool) = base_con_correos().await;
        for (id, para) in [
            ("e1", "Tía <tia@familia.example>"),
            ("e2", "ing@obra.example"),
        ] {
            sqlx::query("INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, para, ruta_eml, fecha, creado) VALUES (?, ?, 'k', ?, 'enviados', 'yo@empresa.example', ?, 'x', '2026-12-02T00:00:00Z', '2026-12-02')")
                .bind(id).bind(ORG).bind(id).bind(para)
                .execute(&pool).await.unwrap();
        }
        let personal = crear(&pool, ORG, "Personal").await.unwrap();
        agregar_regla(&pool, ORG, &personal, "dominio", "familia.example")
            .await
            .unwrap();
        assert_eq!(con(&pool, "Personal").await, ["c3", "e1"]);
    }

    #[tokio::test]
    async fn las_reglas_etiquetan_lo_guardado_sin_repetir() {
        let (_tmp, pool) = base_con_correos().await;
        let banco = crear(&pool, ORG, "Bancos").await.unwrap();
        assert_eq!(
            crear(&pool, ORG, " bancos ").await.unwrap(),
            banco,
            "no se repite"
        );
        let familia = crear(&pool, ORG, "Familia").await.unwrap();

        // Dominio: también el subdominio, sin importar mayúsculas.
        assert_eq!(
            agregar_regla(&pool, ORG, &banco, "dominio", "@banco.example")
                .await
                .unwrap(),
            2
        );
        // Palabra sin tilde encuentra «sábado».
        assert_eq!(
            agregar_regla(&pool, ORG, &familia, "palabra", "sabado")
                .await
                .unwrap(),
            1
        );
        assert_eq!(con(&pool, "Bancos").await, ["c1", "c2"]);
        assert_eq!(con(&pool, "Familia").await, ["c3"]);
        assert_eq!(
            aplicar(&pool, ORG).await.unwrap(),
            0,
            "aplicar otra vez no repite"
        );
        // Una palabra no se busca en el remitente: «obra» no etiqueta lo que llega de ing@obra.example.
        let obra = crear(&pool, ORG, "Obra").await.unwrap();
        assert_eq!(
            agregar_regla(&pool, ORG, &obra, "palabra", "obra")
                .await
                .unwrap(),
            0
        );
        // Lo que el usuario quita a mano no lo vuelve a poner la regla; ponerlo a mano sí vale.
        quitar(&pool, ORG, &banco, "correo", "c1").await.unwrap();
        assert_eq!(aplicar(&pool, ORG).await.unwrap(), 0);
        assert_eq!(con(&pool, "Bancos").await, ["c2"]);
        poner(&pool, ORG, &banco, "correo", "c1", "manual")
            .await
            .unwrap();
        assert_eq!(con(&pool, "Bancos").await, ["c1", "c2"]);

        // A mano: una etiqueta a un chat; quitar la regla no quita lo puesto a mano.
        poner(&pool, ORG, &familia, "wa_chat", "chat-1", "manual")
            .await
            .unwrap();
        let regla = reglas(&pool, ORG)
            .await
            .unwrap()
            .into_iter()
            .find(|r| r.etiqueta == "Familia")
            .unwrap();
        borrar_regla(&pool, ORG, &regla.id).await.unwrap();
        assert_eq!(con(&pool, "Familia").await, ["chat-1"]);
        assert!(
            poner(&pool, ORG, &familia, "otra_cosa", "x", "manual")
                .await
                .is_err()
        );

        let lista = lista(&pool, ORG).await.unwrap();
        let b = lista.iter().find(|e| e.nombre == "Bancos").unwrap();
        assert_eq!((b.correos, b.chats), (2, 0));
        borrar(&pool, ORG, &banco).await.unwrap();
        assert!(con(&pool, "Bancos").await.is_empty());
        assert_eq!(de(&pool, ORG, "wa_chat", "chat-1").await.unwrap().len(), 1);
    }
}
