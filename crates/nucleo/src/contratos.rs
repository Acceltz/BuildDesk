//! Contratos: código (C001), nombre y lado (obra o interventoría). Se llenan a mano por ahora.

use sqlx::{FromRow, SqlitePool};

use crate::base::ahora;
use crate::{Error, Resultado};

#[derive(Debug, Clone, PartialEq, FromRow, serde::Serialize)]
pub struct Contrato {
    pub id: String,
    pub codigo: String,
    pub nombre: String,
    pub lado: String,
}

/// Agrega un contrato. El lado es «obra» o «interventoria».
pub async fn agregar(
    pool: &SqlitePool,
    organizacion_id: &str,
    codigo: &str,
    nombre: &str,
    lado: &str,
) -> Resultado<Contrato> {
    let codigo = codigo.trim();
    if codigo.is_empty() || codigo.contains(char::is_whitespace) {
        return Err(Error::Datos(
            "el código del contrato no puede estar vacío ni tener espacios".into(),
        ));
    }
    if !["obra", "interventoria"].contains(&lado) {
        return Err(Error::Datos("el lado es «obra» o «interventoria»".into()));
    }
    if por_codigo(pool, organizacion_id, codigo).await?.is_some() {
        return Err(Error::Datos(format!("ya existe el contrato {codigo}")));
    }
    let contrato = Contrato {
        id: uuid::Uuid::new_v4().to_string(),
        codigo: codigo.to_string(),
        nombre: nombre.trim().to_string(),
        lado: lado.to_string(),
    };
    sqlx::query(
        "INSERT INTO contratos (id, organizacion_id, codigo, nombre, lado, creado) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&contrato.id)
    .bind(organizacion_id)
    .bind(&contrato.codigo)
    .bind(&contrato.nombre)
    .bind(&contrato.lado)
    .bind(ahora())
    .execute(pool)
    .await?;
    Ok(contrato)
}

pub async fn lista(pool: &SqlitePool, organizacion_id: &str) -> Resultado<Vec<Contrato>> {
    Ok(sqlx::query_as(
        "SELECT id, codigo, nombre, lado FROM contratos WHERE organizacion_id = ? ORDER BY codigo",
    )
    .bind(organizacion_id)
    .fetch_all(pool)
    .await?)
}

/// Busca por código sin importar mayúsculas.
pub async fn por_codigo(
    pool: &SqlitePool,
    organizacion_id: &str,
    codigo: &str,
) -> Resultado<Option<Contrato>> {
    Ok(sqlx::query_as(
        "SELECT id, codigo, nombre, lado FROM contratos WHERE organizacion_id = ? AND UPPER(codigo) = UPPER(?)",
    )
    .bind(organizacion_id)
    .bind(codigo.trim())
    .fetch_optional(pool)
    .await?)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[tokio::test]
    async fn agregar_buscar_y_no_repetir() {
        let tmp = tempfile::tempdir().unwrap();
        let pool = crate::base::abrir(&tmp.path().join("tablero.db"))
            .await
            .unwrap();
        let org = crate::config::Organizacion {
            id: "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5".into(),
            nombre: "Prueba".into(),
        };
        crate::base::asegurar_organizacion(&pool, &org)
            .await
            .unwrap();

        let c = agregar(&pool, &org.id, "C001", "Vía de prueba", "obra")
            .await
            .unwrap();
        assert_eq!(
            por_codigo(&pool, &org.id, "c001").await.unwrap(),
            Some(c.clone())
        );
        assert!(
            agregar(&pool, &org.id, "c001", "Otro", "obra")
                .await
                .is_err()
        );
        assert!(
            agregar(&pool, &org.id, "C 2", "Otro", "obra")
                .await
                .is_err()
        );
        assert!(
            agregar(&pool, &org.id, "C002", "Otro", "lado")
                .await
                .is_err()
        );
        assert_eq!(lista(&pool, &org.id).await.unwrap(), vec![c]);
    }
}
