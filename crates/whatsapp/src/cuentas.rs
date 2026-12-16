//! Los números de WhatsApp del motor propio (como las cuentas de correo, pueden ser varios).

use chrono::Utc;
use nucleo::base::SqlitePool;
use serde::Serialize;

use crate::Resultado;

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
pub struct Numero {
    pub id: String,
    pub nombre: String,
    /// Se sabe al vincularlo.
    pub numero: Option<String>,
}

pub async fn lista(pool: &SqlitePool, org: &str) -> Resultado<Vec<Numero>> {
    Ok(sqlx::query_as(
        "SELECT id, nombre, numero FROM wa_cuentas WHERE organizacion_id = ? ORDER BY creada, nombre",
    )
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// Agrega un número con el nombre que le pone el usuario (no puede quedar vacío; el Tablero nunca lo inventa): el
/// motor lo arranca solo y muestra su QR en Configuración.
pub async fn agregar(pool: &SqlitePool, org: &str, nombre: &str) -> Resultado<String> {
    let nombre = nombre.trim();
    if nombre.is_empty() {
        return Err(crate::Error::Datos(
            "escriba cómo se llama este número (por ejemplo «Celular de obra»)".into(),
        ));
    }
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO wa_cuentas (id, organizacion_id, nombre, creada) VALUES (?, ?, ?, ?)")
        .bind(&id)
        .bind(org)
        .bind(nombre)
        .bind(Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .execute(pool)
        .await?;
    Ok(id)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[tokio::test]
    async fn agregar_numeros_siempre_con_su_nombre() {
        let tmp = tempfile::tempdir().unwrap();
        let pool = nucleo::base::abrir(&tmp.path().join("tablero.db"))
            .await
            .unwrap();
        let org = "00000000-0000-4000-8000-000000000001";
        sqlx::query("INSERT INTO organizaciones VALUES (?, 'x', '2026-01-01')")
            .bind(org)
            .execute(&pool)
            .await
            .unwrap();
        agregar(&pool, org, " Celular de obra ").await.unwrap();
        agregar(&pool, org, "Personal").await.unwrap();
        // Sin nombre no se agrega: el Tablero no le pone uno solo.
        assert!(agregar(&pool, org, "  ").await.is_err());
        let nombres: Vec<String> = lista(&pool, org)
            .await
            .unwrap()
            .into_iter()
            .map(|n| n.nombre)
            .collect();
        assert_eq!(nombres.len(), 2);
        assert!(
            nombres.contains(&"Celular de obra".to_string())
                && nombres.contains(&"Personal".to_string())
        );
    }
}
