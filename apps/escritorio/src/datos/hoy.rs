//! Versión 0.4.0: la tabla de pendientes de «Hoy» (como la del prototipo). Junta lo mismo que `datos::hoy` y le suma
//! los días hábiles que faltan para cada plazo (sin sábados, domingos ni festivos de Colombia), contados aquí con el
//! calendario del núcleo para que la pantalla no tenga que saber de festivos.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use nucleo::dias_habiles::{Calendario, dia_de};
use serde::Serialize;
use sqlx::SqlitePool;
use tablero::asistente::pendientes::esperando;

use super::{Datos, Hoy, R};

#[derive(Serialize)]
pub struct HoyTabla {
    #[serde(flatten)]
    pub hoy: Hoy,
    /// Para cada fecha de plazo (AAAA-MM-DD), los días hábiles desde hoy: 0 vence hoy, negativo ya venció.
    pub habiles: BTreeMap<String, i64>,
    /// 0.4.4 hoy: lo descartado que sigue fuera de Hoy (para verlo y devolverlo).
    pub descartados: Vec<Descartado>,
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
    let descartados = descartados(d).await?;
    Ok(HoyTabla {
        hoy,
        habiles,
        descartados,
    })
}

// ---------------------------------------------------------------- 0.4.4 hoy: «Descartar»

/// Cuántos días atrás se muestra lo descartado (lo de antes ya no saldría en Hoy de todos modos).
const DIAS_DESCARTADOS: i64 = 30;

/// Un correo o un chat descartado de Hoy.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Descartado {
    /// `correo` o `wa_chat`.
    pub objeto_tipo: String,
    pub objeto_id: String,
    /// Asunto o nombre del chat (lo escribió otra persona: la pantalla lo escapa).
    pub titulo: Option<String>,
    /// Quién escribió el correo (vacío en un chat).
    pub quien: Option<String>,
    /// Cuándo se descartó (UTC).
    pub fecha: String,
}

fn tipo_valido(objeto_tipo: &str) -> R<()> {
    match objeto_tipo {
        "correo" | "wa_chat" => Ok(()),
        _ => Err("solo se descartan correos y chats".into()),
    }
}

/// «Descartar» en Hoy (pedido del usuario): saca el correo o el chat de Hoy sin contarlo como hecho; en Correo y en
/// WhatsApp sigue igual. Un chat vuelve solo cuando otra persona escribe algo que pide respuesta (un mensaje nuevo
/// pide atención); un correo nuevo, aunque sea de la misma conversación, es otra fila. Es la marca `descartado`
/// (migración 0045), la misma tabla de «Ya está» y del resumen del día. Para Claude también.
pub async fn descartar(d: &Datos, objeto_tipo: &str, objeto_id: &str) -> R<()> {
    tipo_valido(objeto_tipo)?;
    super::resumen::estado_fuente(d, objeto_tipo, objeto_id, Some("descartado")).await
}

/// «Deshacer» o «Devolver a Hoy»: quita la marca de descartado. Si el correo o el chat tiene otra marca (lo terminó
/// o lo archivó después), no la toca. Devuelve si volvió.
pub async fn deshacer_descarte(d: &Datos, objeto_tipo: &str, objeto_id: &str) -> R<bool> {
    tipo_valido(objeto_tipo)?;
    let marca = esperando::marca(&d.pool, d.org(), objeto_tipo, objeto_id)
        .await
        .map_err(|e| format!("{e:#}"))?;
    if marca.is_none_or(|(estado, _)| estado != "descartado") {
        return Ok(false);
    }
    super::resumen::estado_fuente(d, objeto_tipo, objeto_id, None).await?;
    Ok(true)
}

/// Lo descartado de los últimos días que sigue fuera de Hoy: sin los chats a los que ya les escribieron algo nuevo
/// (esos volvieron solos) ni lo que ya no está. Lo más nuevo primero.
pub async fn descartados(d: &Datos) -> R<Vec<Descartado>> {
    let desde = (chrono::Utc::now() - chrono::TimeDelta::days(DIAS_DESCARTADOS)).to_rfc3339();
    let lista: Vec<Descartado> = sqlx::query_as(
        "SELECT e.objeto_tipo, e.objeto_id, COALESCE(c.asunto, w.nombre, w.canal_id) AS titulo,
                COALESCE(c.remitente_nombre, c.remitente) AS quien, e.fecha
         FROM claude_resumen_estados e
         LEFT JOIN correos c ON e.objeto_tipo = 'correo' AND c.organizacion_id = e.organizacion_id
                            AND c.id = e.objeto_id
         LEFT JOIN wa_chats w ON e.objeto_tipo = 'wa_chat' AND w.organizacion_id = e.organizacion_id
                             AND w.id = e.objeto_id
         WHERE e.organizacion_id = ? AND e.estado = 'descartado' AND e.fecha >= ?
           AND (c.id IS NOT NULL OR w.id IS NOT NULL)
         ORDER BY e.fecha DESC LIMIT 50",
    )
    .bind(d.org())
    .bind(&desde)
    .fetch_all(&d.pool)
    .await
    .map_err(|e| e.to_string())?;
    let propios = esperando::Propios::leer(&d.pool, d.org())
        .await
        .map_err(|e| format!("{e:#}"))?;
    let mut siguen = Vec::with_capacity(lista.len());
    for x in lista {
        if x.objeto_tipo == "wa_chat"
            && esperando::estado_chat(&d.pool, d.org(), &x.objeto_id, &propios)
                .await
                .map_err(|e| format!("{e:#}"))?
                .is_none()
        {
            continue; // le escribieron algo nuevo: ya volvió a Hoy
        }
        siguen.push(x);
    }
    Ok(siguen)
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

    /// 0.4.4 hoy («Descartar»): sale de Hoy sin contar como hecho (en Correo sigue por hacer), se ve en lo descartado,
    /// «Deshacer» lo devuelve y no quita otra marca; un chat descartado vuelve solo cuando le escriben algo que pide
    /// respuesta, y entonces ya no sale entre lo descartado.
    #[tokio::test]
    async fn descartar_saca_de_hoy_sin_hacerlo_y_se_deshace() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        let hace = |min: i64| (chrono::Utc::now() - chrono::TimeDelta::minutes(min)).to_rfc3339();
        sqlx::query(
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?1, 'obra@empresa.example', 'imap', 'correo-x', 'x');
             INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha,
                 ruta_eml, hilo, prioridad, origen, estado, creado)
                 VALUES ('c1', ?1, 'cu1', 'c1', 'recibidos', 'a@x.example', 'Acta 7', ?2, 'x', 'h1', 'P1',
                         'persona', 'nuevo', 'x');
             INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, ultimo_mensaje, creado)
                 VALUES ('w1', ?1, '573000000041@s.whatsapp.net', 'Proveedor', 0, 'trabajo', ?2, 'x');
             INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                 creado) VALUES ('m1', ?1, 'w1', 'm1', '573000000041', 0, ?2, '¿Cuándo manda el plano?', 'texto', 'x')",
        )
        .bind(d.org())
        .bind(hace(30))
        .execute(&d.pool)
        .await
        .unwrap();
        let en_hoy = || async {
            let t = hoy_tabla(&d).await.unwrap();
            (
                t.hoy.correos.len() + t.hoy.chats.len(),
                t.descartados
                    .iter()
                    .map(|x| x.objeto_id.clone())
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(en_hoy().await, (2, vec![]));

        descartar(&d, "correo", "c1").await.unwrap();
        descartar(&d, "wa_chat", "w1").await.unwrap();
        let (n, mut fuera) = en_hoy().await;
        fuera.sort();
        assert_eq!((n, fuera), (0, vec!["c1".to_string(), "w1".to_string()]));
        let t = hoy_tabla(&d).await.unwrap();
        let c = t.descartados.iter().find(|x| x.objeto_id == "c1").unwrap();
        assert_eq!(
            (c.titulo.as_deref(), c.quien.as_deref()),
            (Some("Acta 7"), Some("a@x.example"))
        );
        // No cuenta como hecho: en Correo sigue por hacer.
        let estado: String = sqlx::query_scalar("SELECT estado FROM correos WHERE id = 'c1'")
            .fetch_one(&d.pool)
            .await
            .unwrap();
        assert_eq!(estado, "nuevo");

        // Deshacer lo devuelve; deshacer otra vez no hace nada.
        assert!(deshacer_descarte(&d, "correo", "c1").await.unwrap());
        assert!(!deshacer_descarte(&d, "correo", "c1").await.unwrap());
        assert_eq!(en_hoy().await, (1, vec!["w1".to_string()]));
        // Deshacer no quita un «Terminado».
        super::super::resumen::estado_fuente(&d, "correo", "c1", Some("terminado"))
            .await
            .unwrap();
        assert!(!deshacer_descarte(&d, "correo", "c1").await.unwrap());
        assert_eq!(
            esperando::estado_correo(&d.pool, d.org(), "c1")
                .await
                .unwrap()
                .as_deref(),
            Some("terminado")
        );

        // Al chat le escriben algo que pide respuesta: vuelve a Hoy y ya no está entre lo descartado.
        sqlx::query(
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                 creado) VALUES ('m2', ?, 'w1', 'm2', '573000000041', 0, ?, '¿Lo recibió?', 'texto', 'x')",
        )
        .bind(d.org())
        .bind((chrono::Utc::now() + chrono::TimeDelta::seconds(5)).to_rfc3339())
        .execute(&d.pool)
        .await
        .unwrap();
        assert_eq!(en_hoy().await, (1, vec![]));

        // Solo correos y chats; lo que no existe da error.
        assert!(descartar(&d, "persona", "x").await.is_err());
        assert!(descartar(&d, "correo", "no-existe").await.is_err());
        assert!(deshacer_descarte(&d, "propuesta", "x").await.is_err());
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
