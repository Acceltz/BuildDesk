//! Tope diario común para todo Claude (paso 4.5i): cada vez que el Tablero le pregunta a Claude (el panel, las reglas,
//! el resumen del día, las listas) cuenta una consulta, y al llegar a `[claude] tope_dia` (150 de fábrica) Claude
//! espera al otro día. Las reglas ya anotan cada consulta en `wa_claude_respuestas` y se suman de ahí; su tope de 60
//! sigue, dentro de este. Lo que el usuario hable con Claude en la terminal o en Claude Desktop no pasa por el
//! Tablero y no se cuenta.

use anyhow::{Result, bail};
use nucleo::base::SqlitePool;
use nucleo::config::Config;
use serde::Serialize;

/// Para qué se le pregunta a Claude.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Uso {
    Panel,
    Resumen,
    Lista,
}

impl Uso {
    fn texto(self) -> &'static str {
        match self {
            Uso::Panel => "panel",
            Uso::Resumen => "resumen",
            Uso::Lista => "lista",
        }
    }
}

/// Lo que se muestra: «hoy: 23 de 150».
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Cuenta {
    pub hoy: i64,
    pub tope: i64,
    pub lleno: bool,
}

/// Las consultas de hoy (día del PC), sumando las de las reglas.
const USADAS: &str = "SELECT (SELECT COUNT(*) FROM claude_consultas WHERE organizacion_id = ?1 AND fecha >= ?2)
                           + (SELECT COUNT(*) FROM wa_claude_respuestas WHERE organizacion_id = ?1 AND fecha >= ?2)";

/// Las consultas de hoy y el tope.
pub async fn de_hoy(pool: &SqlitePool, config: &Config) -> Result<Cuenta> {
    let hoy: i64 = sqlx::query_scalar(USADAS)
        .bind(&config.organizacion.id)
        .bind(super::medianoche_utc())
        .fetch_one(pool)
        .await?;
    let tope = config.claude.tope_dia;
    Ok(Cuenta {
        hoy,
        tope,
        lleno: hoy >= tope,
    })
}

/// La única forma de contar una consulta a Claude: si todavía cabe en el tope de hoy, la anota y sigue; si no, no
/// anota nada y devuelve el aviso para el usuario. Se llama justo antes de preguntarle a Claude.
pub async fn contar(pool: &SqlitePool, config: &Config, uso: Uso) -> Result<()> {
    let org = config.organizacion.id.as_str();
    // Una a la vez (en la base): dos consultas al mismo tiempo no se pasan del tope.
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let hoy: i64 = sqlx::query_scalar(USADAS)
        .bind(org)
        .bind(super::medianoche_utc())
        .fetch_one(&mut *tx)
        .await?;
    let tope = config.claude.tope_dia;
    if hoy >= tope {
        bail!(
            "Claude ya hizo las {tope} consultas de hoy (el tope de Configuración → Claude). Sigue mañana; si lo \
             necesita hoy, suba el tope allí."
        );
    }
    sqlx::query(
        "INSERT INTO claude_consultas (id, organizacion_id, fecha, uso) VALUES (?, ?, ?, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(org)
    .bind(super::ahora())
    .bind(uso.texto())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::carpeta::Carpeta;

    #[tokio::test]
    async fn el_tope_comun_frena_a_todos_y_al_otro_dia_vuelve_a_contar() {
        let tmp = tempfile::tempdir().unwrap();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let mut config = Config::de_fabrica();
        assert_eq!(config.claude.tope_dia, 150, "de fábrica");
        config.claude.tope_dia = 3;
        let pool = nucleo::base::abrir(&carpeta.base()).await.unwrap();
        nucleo::base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        for uso in [Uso::Panel, Uso::Lista] {
            contar(&pool, &config, uso).await.unwrap();
        }
        // Una consulta de una regla (queda anotada como siempre) también cuenta.
        super::super::anotar(
            &pool,
            &config.organizacion.id,
            "x@s.whatsapp.net",
            "no_responde",
            None,
            "x",
        )
        .await;
        assert_eq!(
            de_hoy(&pool, &config).await.unwrap(),
            Cuenta {
                hoy: 3,
                tope: 3,
                lleno: true
            }
        );
        // Lleno: nadie más pregunta (tampoco el resumen) y no se anota de más.
        let e = contar(&pool, &config, Uso::Resumen).await.unwrap_err();
        assert!(e.to_string().contains("Sigue mañana"), "{e}");
        assert_eq!(de_hoy(&pool, &config).await.unwrap().hoy, 3);
        // Al otro día vuelve a contar desde cero.
        for q in [
            "UPDATE claude_consultas SET fecha = '2000-01-01T00:00:00Z'",
            "UPDATE wa_claude_respuestas SET fecha = '2000-01-01T00:00:00Z'",
        ] {
            sqlx::query(q).execute(&pool).await.unwrap();
        }
        contar(&pool, &config, Uso::Resumen).await.unwrap();
        assert_eq!(de_hoy(&pool, &config).await.unwrap().hoy, 1);
    }
}
