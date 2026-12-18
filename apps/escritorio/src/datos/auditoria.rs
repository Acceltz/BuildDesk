//! Versión 0.4.0: Sistema › Registro (antes Auditoría). Lo que ya anota BuildDesk en la tabla `auditoria` (que solo se agrega: nadie
//! la cambia ni la borra), lo más nuevo primero, para mirarlo. Solo se lee.

use serde::Serialize;
use sqlx::FromRow;

use super::{Datos, R};

#[derive(Debug, Serialize, FromRow)]
pub struct LineaAuditoria {
    pub fecha: String,
    /// servicio, usuario, claude, correo, tablero…
    pub actor: String,
    pub accion: String,
    pub detalle: Option<String>,
}

/// Las últimas líneas (500 si no se dice; hasta 5000).
pub async fn auditoria(d: &Datos, limite: Option<i64>) -> R<Vec<LineaAuditoria>> {
    sqlx::query_as(
        "SELECT fecha, actor, accion, detalle FROM auditoria WHERE organizacion_id = ?
         ORDER BY fecha DESC, rowid DESC LIMIT ?",
    )
    .bind(d.org())
    .bind(limite.unwrap_or(500).clamp(1, 5000))
    .fetch_all(&d.pool)
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    #[tokio::test]
    async fn la_auditoria_se_lee_de_la_mas_nueva_a_la_mas_vieja() {
        // En el mismo segundo, por el orden en que se anotaron.
        let tmp = ::pruebas::carpeta();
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
        assert!(auditoria(&d, None).await.unwrap().is_empty());
        for (actor, accion) in [
            ("servicio", "inicio"),
            ("usuario", "lista_borrada"),
            ("claude", "pidio_archivo"),
        ] {
            base::auditar(&d.pool, d.org(), actor, accion, Some("x"))
                .await
                .unwrap();
        }
        let todo = auditoria(&d, None).await.unwrap();
        assert_eq!(
            todo.iter().map(|l| l.accion.as_str()).collect::<Vec<_>>(),
            ["pidio_archivo", "lista_borrada", "inicio"]
        );
        assert_eq!(todo[0].actor, "claude");
        assert_eq!(auditoria(&d, Some(1)).await.unwrap().len(), 1);
        assert_eq!(
            auditoria(&d, Some(0)).await.unwrap().len(),
            1,
            "al menos una"
        );
    }
}
