//! Las consultas del Tablero a Claude (paso 4.5j): cada vez que le pregunta (el panel, las reglas, el resumen del día,
//! las listas y el Vigilante) queda una cuenta, solo para mostrar «hoy: N consultas». Desde la versión 3.4 no hay
//! tope del día (08-decisiones, n.º 397): Claude nunca espera al otro día. Las reglas ya anotan cada consulta en
//! `wa_claude_respuestas` y se suman de ahí. Lo que el usuario hable con Claude en la terminal o en Claude Desktop no
//! pasa por el Tablero y no se cuenta.

use anyhow::Result;
use nucleo::base::SqlitePool;
use nucleo::config::Config;
use serde::Serialize;

/// Para qué se le pregunta a Claude.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Uso {
    Panel,
    Resumen,
    Lista,
    /// Versión 3.4: el Vigilante lee lo nuevo de un chat (Haiku).
    Vigilante,
    /// Versión 3.4: el Vigilante escribe un borrador (Opus).
    Borrador,
    /// Versión 3.7: un turno de un agente del orquestador.
    Agente,
    /// Versión 3.7: «Que Claude proponga» en Por clasificar.
    Clasificar,
}

impl Uso {
    fn texto(self) -> &'static str {
        match self {
            Uso::Panel => "panel",
            Uso::Resumen => "resumen",
            Uso::Lista => "lista",
            Uso::Vigilante => "vigilante",
            Uso::Borrador => "borrador",
            Uso::Agente => "agente",
            Uso::Clasificar => "clasificar",
        }
    }
}

/// Lo que se muestra: «hoy: 23 consultas».
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Cuenta {
    pub hoy: i64,
}

/// Las consultas de hoy (día del PC), sumando las de las reglas.
const USADAS: &str = "SELECT (SELECT COUNT(*) FROM claude_consultas WHERE organizacion_id = ?1 AND fecha >= ?2)
                           + (SELECT COUNT(*) FROM wa_claude_respuestas WHERE organizacion_id = ?1 AND fecha >= ?2)";

/// Las consultas de hoy.
pub async fn de_hoy(pool: &SqlitePool, config: &Config) -> Result<Cuenta> {
    let hoy: i64 = sqlx::query_scalar(USADAS)
        .bind(&config.organizacion.id)
        .bind(super::medianoche_utc())
        .fetch_one(pool)
        .await?;
    Ok(Cuenta { hoy })
}

/// Anota una consulta a Claude (solo para la cuenta del día). Se llama justo antes de preguntarle.
pub async fn contar(pool: &SqlitePool, config: &Config, uso: Uso) -> Result<()> {
    sqlx::query(
        "INSERT INTO claude_consultas (id, organizacion_id, fecha, uso) VALUES (?, ?, ?, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(&config.organizacion.id)
    .bind(super::ahora())
    .bind(uso.texto())
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::carpeta::Carpeta;

    /// Sin tope (n.º 397): se cuentan todas, también las de las reglas, y al otro día la cuenta vuelve a cero.
    #[tokio::test]
    async fn se_cuentan_todas_sin_tope_y_al_otro_dia_vuelve_a_cero() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let config = Config::de_fabrica();
        let pool = nucleo::base::abrir(&carpeta.base()).await.unwrap();
        nucleo::base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        for _ in 0..200 {
            contar(&pool, &config, Uso::Panel).await.unwrap();
        }
        for uso in [Uso::Lista, Uso::Resumen, Uso::Vigilante, Uso::Borrador] {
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
        assert_eq!(de_hoy(&pool, &config).await.unwrap(), Cuenta { hoy: 205 });
        for q in [
            "UPDATE claude_consultas SET fecha = '2000-01-01T00:00:00Z'",
            "UPDATE wa_claude_respuestas SET fecha = '2000-01-01T00:00:00Z'",
        ] {
            sqlx::query(q).execute(&pool).await.unwrap();
        }
        assert_eq!(de_hoy(&pool, &config).await.unwrap().hoy, 0);
    }
}
