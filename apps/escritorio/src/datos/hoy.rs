//! Versión 0.4.0: la tabla de pendientes de «Hoy» (como la del prototipo). Junta lo mismo que `datos::hoy` y le suma
//! los días hábiles que faltan para cada plazo (sin sábados, domingos ni festivos de Colombia), contados aquí con el
//! calendario del núcleo para que la pantalla no tenga que saber de festivos.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, NaiveDate};
use nucleo::dias_habiles::Calendario;
use serde::Serialize;
use sqlx::SqlitePool;

use super::{Datos, Hoy, R, texto};

/// Más allá de esto (unos diez años) no se cuenta: no es un plazo de verdad.
const DIAS_MAXIMOS: i64 = 3660;

#[derive(Serialize)]
pub struct HoyTabla {
    #[serde(flatten)]
    pub hoy: Hoy,
    /// Para cada fecha de plazo (AAAA-MM-DD), los días hábiles desde hoy: 0 vence hoy, negativo ya venció.
    pub habiles: BTreeMap<String, i64>,
}

/// Lo de «Hoy» con los días hábiles de cada plazo.
pub async fn hoy_tabla(d: &Datos) -> R<HoyTabla> {
    let hoy = super::hoy(d).await?;
    let fechas = hoy
        .correos
        .iter()
        .filter_map(|c| c.vence.as_deref()?.get(..10)?.parse().ok())
        .collect();
    let habiles =
        habiles_desde(&d.pool, d.org(), chrono::Local::now().date_naive(), fechas).await?;
    Ok(HoyTabla { hoy, habiles })
}

/// Días hábiles de `desde` a cada fecha, con los festivos guardados en la base; si a la base le falta el año (una
/// carpeta nueva, o un plazo del año que viene antes de que el servicio lo cargue), con los que dice la ley.
pub async fn habiles_desde(
    pool: &SqlitePool,
    org: &str,
    desde: NaiveDate,
    fechas: BTreeSet<NaiveDate>,
) -> R<BTreeMap<String, i64>> {
    let base = Calendario::desde_base(pool, org).await.map_err(texto)?;
    let mut lista = BTreeMap::new();
    for f in fechas {
        if (f - desde).num_days().abs() > DIAS_MAXIMOS {
            continue;
        }
        let n = match base.habiles_entre(desde, f) {
            Ok(n) => n,
            Err(_) => {
                let (a, b) = (desde.year().min(f.year()), desde.year().max(f.year()));
                Calendario::colombia(a..=b)
                    .habiles_entre(desde, f)
                    .map_err(texto)?
            }
        };
        lista.insert(f.to_string(), n);
    }
    Ok(lista)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    async fn datos(tmp: &::pruebas::Temporal) -> Datos {
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let config = Config::de_fabrica();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        Datos {
            carpeta,
            config,
            pool,
        }
    }

    fn dia(t: &str) -> NaiveDate {
        t.parse().unwrap()
    }

    /// Viernes 4 de diciembre de 2026: el lunes 7 es hábil, el martes 8 es festivo (Inmaculada Concepción), el
    /// miércoles 9 es hábil. Con o sin los festivos en la base, la cuenta es la misma; lo vencido sale negativo.
    #[tokio::test]
    async fn cuenta_dias_habiles_sin_fines_de_semana_ni_festivos() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let fechas: BTreeSet<NaiveDate> = [
            "2026-12-04",
            "2026-12-07",
            "2026-12-09",
            "2026-12-01",
            "2027-01-12",
            "9999-01-01",
        ]
        .into_iter()
        .map(dia)
        .collect();
        let esperado = |m: &BTreeMap<String, i64>| {
            assert_eq!(m["2026-12-04"], 0, "vence hoy");
            assert_eq!(m["2026-12-07"], 1, "sábado y domingo no cuentan");
            assert_eq!(m["2026-12-09"], 2, "el 8 de diciembre es festivo");
            assert_eq!(
                m["2026-12-01"], -3,
                "venció el martes: 2, 3 y 4 de diciembre"
            );
            // Del 7 dic al 12 ene hay 27 días de lunes a viernes; 8 y 25 dic, 1 ene y 11 ene (Reyes, pasado al
            // lunes) son festivos.
            assert_eq!(m["2027-01-12"], 23);
            assert!(
                !m.contains_key("9999-01-01"),
                "una fecha absurda no se cuenta"
            );
        };
        // Sin festivos en la base (carpeta nueva): con los de la ley.
        esperado(
            &habiles_desde(&d.pool, d.org(), dia("2026-12-04"), fechas.clone())
                .await
                .unwrap(),
        );
        // Con los de la base (los carga el servicio por año).
        nucleo::dias_habiles::guardar_festivos(&d.pool, d.org(), 2026..=2027)
            .await
            .unwrap();
        esperado(
            &habiles_desde(&d.pool, d.org(), dia("2026-12-04"), fechas)
                .await
                .unwrap(),
        );
    }

    /// La tabla trae lo de siempre de «Hoy» y los días hábiles de cada plazo de un correo.
    #[tokio::test]
    async fn la_tabla_de_hoy_trae_los_dias_habiles_de_cada_plazo() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let hoy = chrono::Local::now().date_naive();
        let vence = hoy.to_string();
        sqlx::query(
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?, 'obra@empresa.example', 'imap', 'correo-x', 'x');
             INSERT INTO plazos (id, organizacion_id, origen_tipo, origen_id, descripcion, desde, dias, tipo_dias,
                 vence, creado) VALUES ('pl1', ?1, 'correo', 'c1', 'Responder', ?2, 0, 'habiles', ?2, 'x');
             INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha,
                 ruta_eml, prioridad, origen, estado, plazo_id, creado)
                 VALUES ('c1', ?1, 'cu1', 'c1', 'recibidos', 'a@x.example', 'Asunto', ?3, 'x', 'P2', 'persona',
                         'nuevo', 'pl1', 'x')",
        )
        .bind(d.org())
        .bind(&vence)
        .bind(chrono::Utc::now().to_rfc3339())
        .execute(&d.pool)
        .await
        .unwrap();
        let t = hoy_tabla(&d).await.unwrap();
        assert_eq!(t.hoy.correos.len(), 1);
        assert_eq!(t.hoy.correos[0].vence.as_deref(), Some(vence.as_str()));
        assert_eq!(t.habiles.get(&vence), Some(&0), "vence hoy: 0 días hábiles");
        let json = serde_json::to_value(&t).unwrap();
        assert!(
            json["correos"].is_array()
                && json["chats"].is_array()
                && json["a_cargo"].is_array()
                && json["habiles"].is_object()
        );
    }
}
