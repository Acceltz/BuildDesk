//! Versión 0.4.0: la tabla de pendientes de «Hoy» (como la del prototipo). Junta lo mismo que `datos::hoy` y le suma
//! los días hábiles que faltan para cada plazo (sin sábados, domingos ni festivos de Colombia), contados aquí con el
//! calendario del núcleo para que la pantalla no tenga que saber de festivos.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use nucleo::dias_habiles::{Calendario, dia_de};
use serde::Serialize;
use sqlx::SqlitePool;

use super::{Datos, Hoy, R};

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
        .filter_map(|c| dia_de(c.vence.as_deref()?))
        .collect();
    let habiles =
        habiles_desde(&d.pool, d.org(), chrono::Local::now().date_naive(), fechas).await?;
    Ok(HoyTabla { hoy, habiles })
}

/// Días hábiles de `desde` a cada fecha (`Calendario::habiles`, la misma cuenta de Correo, las listas y el resumen:
/// con los festivos de la base y, si le falta el año, con los que dice la ley). Una fecha absurda no sale.
pub async fn habiles_desde(
    pool: &SqlitePool,
    org: &str,
    desde: NaiveDate,
    fechas: BTreeSet<NaiveDate>,
) -> R<BTreeMap<String, i64>> {
    let cal = Calendario::para_mostrar(pool, org).await;
    Ok(fechas
        .into_iter()
        .filter_map(|f| Some((f.to_string(), cal.habiles(desde, f)?)))
        .collect())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn dia(t: &str) -> NaiveDate {
        t.parse().unwrap()
    }

    /// Viernes 4 de diciembre de 2026: el lunes 7 es hábil, el martes 8 es festivo (Inmaculada Concepción), el
    /// miércoles 9 es hábil. Con o sin los festivos en la base, la cuenta es la misma; lo vencido sale negativo.
    #[tokio::test]
    async fn cuenta_dias_habiles_sin_fines_de_semana_ni_festivos() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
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
        let d = Datos::de_prueba(&tmp, |_| {}).await;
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

    /// Versión 0.4.1 (n.º 658, «Restan»): el mismo plazo da el mismo número en Hoy y en Correo, también a dos años
    /// (sin esos festivos en la base) y con la hora pegada a la fecha.
    #[tokio::test]
    async fn hoy_y_correo_cuentan_igual_los_dias_habiles() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        let hoy = chrono::Local::now().date_naive();
        nucleo::dias_habiles::guardar_festivos(
            &d.pool,
            d.org(),
            chrono::Datelike::year(&hoy)..=chrono::Datelike::year(&hoy),
        )
        .await
        .unwrap();
        let cerca = (hoy + chrono::Days::new(9)).to_string();
        let lejos = format!("{}T00:00:00", hoy + chrono::Days::new(730));
        sqlx::query(
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?1, 'obra@empresa.example', 'imap', 'correo-x', 'x');
             INSERT INTO plazos (id, organizacion_id, origen_tipo, origen_id, descripcion, desde, dias, tipo_dias,
                 vence, creado) VALUES ('pl1', ?1, 'correo', 'c1', 'Responder', 'x', 0, 'habiles', ?2, 'x'),
                                       ('pl2', ?1, 'correo', 'c2', 'Responder', 'x', 0, 'habiles', ?3, 'x');
             INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha,
                 ruta_eml, prioridad, origen, estado, plazo_id, creado)
                 VALUES ('c1', ?1, 'cu1', 'c1', 'recibidos', 'a@x.example', 'Uno', ?4, 'x', 'P1', 'persona',
                         'nuevo', 'pl1', 'x'),
                        ('c2', ?1, 'cu1', 'c2', 'recibidos', 'b@x.example', 'Dos', ?4, 'x', 'P1', 'persona',
                         'nuevo', 'pl2', 'x')",
        )
        .bind(d.org())
        .bind(&cerca)
        .bind(&lejos)
        .bind(chrono::Utc::now().to_rfc3339())
        .execute(&d.pool)
        .await
        .unwrap();
        let t = hoy_tabla(&d).await.unwrap();
        let b = super::super::bandeja::bandeja(
            &d,
            serde_json::from_value(serde_json::json!({})).unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(t.hoy.correos.len(), 2);
        assert_eq!(b.correos.len(), 2);
        for c in &b.correos {
            let vence = c.fila.vence.as_deref().unwrap();
            let en_hoy = t.habiles.get(&vence[..10]).copied();
            assert!(en_hoy.is_some(), "{vence}: Hoy da número");
            assert_eq!(c.habiles, en_hoy, "{vence}: Correo y Hoy dicen lo mismo");
        }
        // A dos años: unos 500 días hábiles (con los festivos de la ley para los años que no están en la base).
        let a_dos = t.habiles[&lejos[..10]];
        assert!((480..=530).contains(&a_dos), "{a_dos}");
    }
}
