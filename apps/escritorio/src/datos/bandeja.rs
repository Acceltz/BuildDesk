//! Versión 0.4.0: Correo › Bandeja como en el prototipo del usuario. La lista con las vistas de arriba («Todo»,
//! «Urgentes», «Piden algo», «Con plazo», «Sin contrato»…), los niveles P1 a P4 que se escogen con casillas, los
//! días hábiles que le quedan a cada plazo y los números de cada vista, nivel y cuenta (lo que falta por hacer).
//! La lista sale de `correo::consultas::correos`, la misma de siempre.

use std::collections::BTreeMap;

use chrono::Local;
use correo::consultas::{self, FilaCorreo, Filtro, Hechos};
use nucleo::dias_habiles::{Calendario, dia_de};
use serde::{Deserialize, Serialize};

use super::{Datos, R, texto};

/// Las vistas de arriba de la lista, en orden. `todo` no filtra nada.
pub const VISTAS: [&str; 8] = [
    "todo",
    "personas",
    "p1",
    "pide",
    "plazo",
    "sin_contrato",
    "notif",
    "enviados",
];
const NIVELES: [&str; 4] = ["P1", "P2", "P3", "P4"];

#[derive(Debug, Default, Deserialize)]
pub struct FiltroBandeja {
    #[serde(default)]
    pub vista: Option<String>,
    /// Los niveles escogidos (ausente: todos; vacío: ninguno; lo enviado pasa siempre).
    #[serde(default)]
    pub niveles: Option<Vec<String>>,
    #[serde(default)]
    pub cuenta: Option<String>,
    #[serde(default)]
    pub contrato: Option<String>,
    #[serde(default)]
    pub etiqueta: Option<String>,
    #[serde(default)]
    pub a_cargo: Option<String>,
    /// «solo» los hechos, «por_hacer» (solo lo recibido sin hacer), «fuera» (todo menos lo recibido hecho: «Mostrar
    /// hechos» apagado) o todos (ausente u otra palabra).
    #[serde(default)]
    pub hechos: Option<String>,
    #[serde(default)]
    pub limite: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct FilaBandeja {
    #[serde(flatten)]
    pub fila: FilaCorreo,
    /// Días hábiles que le quedan al plazo (0 hoy, negativo vencido); `None` sin plazo o sin calendario.
    pub habiles: Option<i64>,
}

#[derive(Debug, Default, Serialize)]
pub struct Conteos {
    /// Por vista (sin «enviados»), con el contrato y la cuenta escogidos.
    pub vistas: BTreeMap<String, i64>,
    /// Por nivel, con el contrato y la cuenta escogidos.
    pub niveles: BTreeMap<String, i64>,
    /// Por cuenta (su dirección), con el contrato escogido.
    pub cuentas: BTreeMap<String, i64>,
}

#[derive(Debug, Serialize)]
pub struct Bandeja {
    pub correos: Vec<FilaBandeja>,
    /// Lo recibido que falta por hacer (sin los hechos), para los números de la izquierda y de arriba.
    pub conteos: Conteos,
}

fn nada(x: Option<String>) -> Option<String> {
    x.filter(|v| !v.trim().is_empty())
}

/// El filtro de la consulta de siempre a partir de lo escogido en la pantalla.
fn filtro(f: FiltroBandeja) -> Filtro {
    let vista = nada(f.vista).unwrap_or_default();
    let (mut prioridad, mut origen, mut otra) = (None, None, None);
    match vista.as_str() {
        "personas" => origen = Some("persona".to_string()),
        "notif" => origen = Some("automatico".to_string()),
        "p1" => prioridad = Some("P1".to_string()),
        "pide" => prioridad = Some("P2".to_string()),
        "plazo" | "sin_contrato" | "enviados" => otra = Some(vista),
        _ => {}
    }
    // Solo P1 a P4; con los cuatro es lo mismo que no filtrar. Ninguno: una palabra que no es nivel (sale solo
    // lo enviado, que no tiene nivel).
    let prioridades = f.niveles.map(|n| {
        let validos: Vec<&str> = NIVELES
            .into_iter()
            .filter(|x| n.iter().any(|y| y.trim().eq_ignore_ascii_case(x)))
            .collect();
        if validos.is_empty() {
            "NINGUNO".to_string()
        } else {
            validos.join(",")
        }
    });
    Filtro {
        contrato: nada(f.contrato),
        cuenta: nada(f.cuenta),
        prioridad,
        origen,
        etiqueta: nada(f.etiqueta),
        a_cargo: nada(f.a_cargo),
        hechos: match f.hechos.as_deref() {
            Some("solo") => Hechos::Solo,
            Some("por_hacer") => Hechos::PorHacer,
            Some("fuera") => Hechos::Fuera,
            _ => Hechos::Todos,
        },
        para_hoy: None,
        prioridades: prioridades.filter(|p| p != "P1,P2,P3,P4"),
        vista: otra,
        limite: f.limite.unwrap_or(300).clamp(1, 100_000),
    }
}

/// La bandeja: la lista con lo escogido y los números.
pub async fn bandeja(d: &Datos, f: FiltroBandeja) -> R<Bandeja> {
    let (contrato, cuenta) = (nada(f.contrato.clone()), nada(f.cuenta.clone()));
    let filas = consultas::correos(&d.pool, d.org(), &filtro(f))
        .await
        .map_err(texto)?;
    let hoy = Local::now().date_naive();
    let calendario = if filas.iter().any(|x| x.vence.is_some()) {
        Some(Calendario::para_mostrar(&d.pool, d.org()).await)
    } else {
        None
    };
    let correos = filas
        .into_iter()
        .map(|fila| {
            // La misma cuenta de Hoy (`Calendario::habiles`, n.º 658).
            let habiles = fila
                .vence
                .as_deref()
                .and_then(dia_de)
                .zip(calendario.as_ref())
                .and_then(|(v, cal)| cal.habiles(hoy, v));
            FilaBandeja { fila, habiles }
        })
        .collect();
    let conteos = conteos(d, contrato.as_deref(), cuenta.as_deref()).await?;
    Ok(Bandeja { correos, conteos })
}

/// Cuánto falta por hacer (recibido y sin «Hecho») en cada vista, nivel y cuenta. Las mismas condiciones de la
/// consulta de la lista.
async fn conteos(d: &Datos, contrato: Option<&str>, cuenta: Option<&str>) -> R<Conteos> {
    type Grupo = (String, Option<String>, String, bool, bool, i64);
    // Las condiciones son las de la lista (`correo::sql_…!`, versión 0.4.1).
    let grupos: Vec<Grupo> = sqlx::query_as(concat!(
        "SELECT cu.direccion, c.prioridad, c.origen, ",
        correo::sql_pregunta_abierta!(),
        " AS sin, ",
        correo::sql_plazo_vigente!(),
        " AS con_plazo, COUNT(*)
         FROM correos c
            JOIN cuentas_correo cu ON cu.id = c.cuenta_id
            LEFT JOIN contratos ct ON ct.id = c.contrato_id
            LEFT JOIN plazos p ON p.id = c.plazo_id
         WHERE c.organizacion_id = ? AND ",
        correo::sql_por_hacer!(),
        "
           AND (? IS NULL OR UPPER(ct.codigo) = UPPER(?))
         GROUP BY 1, 2, 3, 4, 5"
    ))
    .bind(d.org())
    .bind(contrato)
    .bind(contrato)
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    let mut c = Conteos::default();
    for v in VISTAS.iter().filter(|v| **v != "enviados") {
        c.vistas.insert(v.to_string(), 0);
    }
    for n in NIVELES {
        c.niveles.insert(n.to_string(), 0);
    }
    for (direccion, prioridad, origen, sin, con_plazo, n) in grupos {
        *c.cuentas.entry(direccion.clone()).or_default() += n;
        if cuenta.is_some_and(|x| !x.eq_ignore_ascii_case(&direccion)) {
            continue;
        }
        let p = prioridad.as_deref().unwrap_or("");
        if let Some(x) = c.niveles.get_mut(p) {
            *x += n;
        }
        for (vista, entra) in [
            ("todo", true),
            ("personas", origen == "persona"),
            ("p1", p == "P1"),
            ("pide", p == "P2"),
            ("plazo", con_plazo),
            ("sin_contrato", sin),
            ("notif", origen == "automatico"),
        ] {
            if entra {
                *c.vistas.entry(vista.to_string()).or_default() += n;
            }
        }
    }
    Ok(c)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ids(b: &Bandeja) -> Vec<&str> {
        b.correos.iter().map(|x| x.fila.id.as_str()).collect()
    }

    #[tokio::test]
    async fn la_bandeja_filtra_por_vista_y_nivel_y_cuenta_lo_pendiente() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(tmp.path(), |_| {}).await;
        let en_diez = (Local::now().date_naive() + chrono::TimeDelta::days(10)).to_string();
        for sql in [
            "INSERT INTO contratos (id, organizacion_id, codigo, nombre, lado, creado)
             VALUES ('k1', ?1, 'OB-01', 'Puente', 'obra', 'x'), ('k2', ?1, 'IN-02', 'Vía', 'interventoria', 'x')",
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
             VALUES ('q1', ?1, 'obra@propia.example', 'imap', 'x', 'x'), ('q2', ?1, 'int@propia.example', 'imap', 'x', 'x')",
            "INSERT INTO plazos (id, organizacion_id, origen_tipo, descripcion, desde, dias, tipo_dias, vence, creado)
             VALUES ('pl', ?1, 'correo', 'Responder', '2026-01-01', 5, 'habiles', ?2, 'x')",
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha, ruta_eml,
                                  contrato_id, prioridad, origen, estado, plazo_id, creado)
             VALUES ('a', ?1, 'q1', 'ma', 'recibidos', 'x@e.example', 'Urgente', '2026-12-10T10:00:00Z', 'a.eml', 'k1', 'P1', 'persona', 'nuevo', 'pl', 'x'),
                    ('b', ?1, 'q1', 'mb', 'recibidos', 'x@e.example', 'Pide', '2026-12-10T09:00:00Z', 'b.eml', 'k2', 'P2', 'persona', 'leido', NULL, 'x'),
                    ('c', ?1, 'q2', 'mc', 'recibidos', 'n@e.example', 'Aviso', '2026-12-10T08:00:00Z', 'c.eml', NULL, 'P3', 'automatico', 'nuevo', NULL, 'x'),
                    ('e', ?1, 'q2', 'me', 'recibidos', 'b@e.example', 'Boletín', '2026-12-10T07:00:00Z', 'e.eml', NULL, 'P4', 'boletin', 'nuevo', NULL, 'x'),
                    ('h', ?1, 'q1', 'mh', 'recibidos', 'x@e.example', 'Ya hecho', '2026-12-10T06:00:00Z', 'h.eml', 'k1', 'P1', 'persona', 'hecho', NULL, 'x'),
                    ('s', ?1, 'q1', 'ms', 'enviados', 'obra@propia.example', 'Respuesta', '2026-12-10T05:00:00Z', 's.eml', 'k1', NULL, 'persona', 'leido', NULL, 'x')",
            "INSERT INTO preguntas (id, organizacion_id, tipo, objeto_tipo, objeto_id, texto, creada)
             VALUES ('pq', ?1, 'contrato_de_correo', 'correo', 'c', '¿De qué contrato es?', 'x')",
        ] {
            sqlx::query(sql)
                .bind(d.org())
                .bind(&en_diez)
                .execute(&d.pool)
                .await
                .unwrap();
        }
        let ver = |f: FiltroBandeja| bandeja(&d, f);
        let todo = ver(FiltroBandeja::default()).await.unwrap();
        assert_eq!(ids(&todo), ["a", "b", "c", "e", "h", "s"]);
        // Los días hábiles que quedan: más de cero y menos de diez (hay un fin de semana en medio).
        let h = todo.correos[0].habiles.unwrap();
        assert!((5..=8).contains(&h), "{h}");
        assert_eq!(todo.correos[1].habiles, None);

        let vista = |v: &str| FiltroBandeja {
            vista: Some(v.into()),
            ..Default::default()
        };
        assert_eq!(ids(&ver(vista("p1")).await.unwrap()), ["a", "h"]);
        assert_eq!(ids(&ver(vista("pide")).await.unwrap()), ["b"]);
        assert_eq!(ids(&ver(vista("plazo")).await.unwrap()), ["a"]);
        assert_eq!(ids(&ver(vista("sin_contrato")).await.unwrap()), ["c"]);
        assert_eq!(ids(&ver(vista("notif")).await.unwrap()), ["c"]);
        assert_eq!(ids(&ver(vista("enviados")).await.unwrap()), ["s"]);
        assert_eq!(
            ids(&ver(vista("personas")).await.unwrap()),
            ["a", "b", "h", "s"]
        );
        assert_eq!(ids(&ver(vista("otra-cosa")).await.unwrap()).len(), 6);

        // Los niveles: lo enviado (sin nivel) pasa siempre; ninguno escogido deja solo lo enviado.
        let niveles = |n: &[&str]| FiltroBandeja {
            niveles: Some(n.iter().map(|x| x.to_string()).collect()),
            ..Default::default()
        };
        assert_eq!(
            ids(&ver(niveles(&["P1", "p3"])).await.unwrap()),
            ["a", "c", "h", "s"]
        );
        assert_eq!(ids(&ver(niveles(&[])).await.unwrap()), ["s"]);
        assert_eq!(
            ids(&ver(niveles(&["P1", "P2", "P3", "P4"])).await.unwrap()).len(),
            6
        );
        assert_eq!(ids(&ver(niveles(&["x' OR 1=1 --"])).await.unwrap()), ["s"]);
        // «Mostrar hechos» apagado: sin lo recibido hecho, pero con lo enviado; «Por hacer», solo lo recibido.
        let hechos = |h: &str| FiltroBandeja {
            hechos: Some(h.into()),
            ..Default::default()
        };
        assert_eq!(
            ids(&ver(hechos("fuera")).await.unwrap()),
            ["a", "b", "c", "e", "s"]
        );
        assert_eq!(
            ids(&ver(hechos("por_hacer")).await.unwrap()),
            ["a", "b", "c", "e"]
        );
        assert_eq!(ids(&ver(hechos("solo")).await.unwrap()), ["h"]);

        // Con contrato y cuenta.
        let f = FiltroBandeja {
            contrato: Some("ob-01".into()),
            cuenta: Some("obra@propia.example".into()),
            ..Default::default()
        };
        assert_eq!(ids(&ver(f).await.unwrap()), ["a", "h", "s"]);

        // Los números: solo lo recibido que falta por hacer.
        let c = &todo.conteos;
        assert_eq!(c.vistas["todo"], 4);
        assert_eq!(
            (c.vistas["p1"], c.vistas["pide"], c.vistas["plazo"]),
            (1, 1, 1)
        );
        assert_eq!(
            (
                c.vistas["sin_contrato"],
                c.vistas["notif"],
                c.vistas["personas"]
            ),
            (1, 1, 2)
        );
        assert!(!c.vistas.contains_key("enviados"));
        assert_eq!(
            c.niveles.values().copied().collect::<Vec<_>>(),
            [1, 1, 1, 1]
        );
        assert_eq!(c.cuentas["obra@propia.example"], 2);
        assert_eq!(c.cuentas["int@propia.example"], 2);
        // Con un contrato: los números son de ese contrato; con una cuenta, las vistas son de esa cuenta.
        let k = ver(FiltroBandeja {
            contrato: Some("IN-02".into()),
            ..Default::default()
        })
        .await
        .unwrap();
        assert_eq!((k.conteos.vistas["todo"], k.conteos.vistas["pide"]), (1, 1));
        assert_eq!(k.conteos.cuentas.get("int@propia.example"), None);
        let q = ver(FiltroBandeja {
            cuenta: Some("int@propia.example".into()),
            ..Default::default()
        })
        .await
        .unwrap();
        assert_eq!(q.conteos.vistas["todo"], 2);
        assert_eq!(
            q.conteos.cuentas["obra@propia.example"], 2,
            "las cuentas no se filtran por cuenta"
        );

        // Versión 0.4.1: cada número es lo que lista su vista, su nivel o su cuenta con «Por hacer».
        for contrato in [None, Some("IN-02"), Some("OB-01")] {
            let con = |f: FiltroBandeja| FiltroBandeja {
                contrato: contrato.map(String::from),
                hechos: Some("por_hacer".into()),
                ..f
            };
            let c = ver(con(FiltroBandeja::default())).await.unwrap().conteos;
            let cuantos = |f| async { ver(con(f)).await.unwrap().correos.len() as i64 };
            for (v, n) in &c.vistas {
                assert_eq!(cuantos(vista(v)).await, *n, "vista {v}, {contrato:?}");
            }
            for (p, n) in &c.niveles {
                assert_eq!(cuantos(niveles(&[p])).await, *n, "nivel {p}, {contrato:?}");
            }
            for (cuenta, n) in &c.cuentas {
                let f = FiltroBandeja {
                    cuenta: Some(cuenta.clone()),
                    ..Default::default()
                };
                assert_eq!(cuantos(f).await, *n, "cuenta {cuenta}, {contrato:?}");
            }
        }
    }
}
