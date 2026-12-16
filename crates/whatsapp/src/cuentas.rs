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

/// Agrega un número: el motor lo arranca solo y muestra su QR en Configuración.
pub async fn agregar(pool: &SqlitePool, org: &str, nombre: &str) -> Resultado<String> {
    let nombre = nombre.trim();
    let nombre = if nombre.is_empty() {
        "WhatsApp"
    } else {
        nombre
    };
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

/// Quita un número: su motor se cierra y se borra su sesión. Lo que ya llegó se queda guardado.
pub async fn quitar(pool: &SqlitePool, org: &str, id: &str) -> Resultado<()> {
    sqlx::query("DELETE FROM wa_cuentas WHERE organizacion_id = ? AND id = ?")
        .bind(org)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[tokio::test]
    async fn agregar_y_quitar_numeros() {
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
        let obra = agregar(&pool, org, " Celular de obra ").await.unwrap();
        agregar(&pool, org, "").await.unwrap();
        let nombres: Vec<String> = lista(&pool, org)
            .await
            .unwrap()
            .into_iter()
            .map(|n| n.nombre)
            .collect();
        assert_eq!(nombres.len(), 2);
        assert!(
            nombres.contains(&"Celular de obra".to_string())
                && nombres.contains(&"WhatsApp".to_string())
        );
        quitar(&pool, org, &obra).await.unwrap();
        assert_eq!(lista(&pool, org).await.unwrap().len(), 1);
    }
}
