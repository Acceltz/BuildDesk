//! Días hábiles colombianos: sin sábados, domingos ni festivos.
//!
//! Los festivos salen de la Ley 51 de 1983 («Ley Emiliani»): unos son fijos, otros se pasan al
//! lunes siguiente y otros dependen de la Pascua. El servicio los calcula por año y los guarda en
//! la tabla `festivos`; el conteo se hace con lo que hay en la base.

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use chrono::{Datelike, Days, FixedOffset, NaiveDate, Weekday};
use sqlx::SqlitePool;

use crate::{Error, Resultado};

/// Hora de Colombia (UTC−5 todo el año, sin horario de verano).
pub fn hora_colombia() -> FixedOffset {
    FixedOffset::west_opt(5 * 3600).expect("UTC-5")
}

/// Domingo de Pascua (algoritmo gregoriano anónimo, «Meeus/Jones/Butcher»).
pub fn pascua(anio: i32) -> NaiveDate {
    let a = anio % 19;
    let b = anio / 100;
    let c = anio % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let mes = (h + l - 7 * m + 114) / 31;
    let dia = (h + l - 7 * m + 114) % 31 + 1;
    fecha(anio, mes as u32, dia as u32)
}

fn fecha(anio: i32, mes: u32, dia: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(anio, mes, dia).expect("fecha válida")
}

fn mas(d: NaiveDate, dias: u64) -> NaiveDate {
    d.checked_add_days(Days::new(dias))
        .expect("fecha dentro de rango")
}

fn menos(d: NaiveDate, dias: u64) -> NaiveDate {
    d.checked_sub_days(Days::new(dias))
        .expect("fecha dentro de rango")
}

/// El mismo día si es lunes; si no, el lunes siguiente.
fn al_lunes(d: NaiveDate) -> NaiveDate {
    let faltan = (7 - d.weekday().num_days_from_monday()) % 7;
    mas(d, faltan as u64)
}

/// Festivos de Colombia de un año, en orden, con su nombre.
pub fn festivos_colombia(anio: i32) -> Vec<(NaiveDate, String)> {
    let p = pascua(anio);
    let fijos = [
        (fecha(anio, 1, 1), "Año Nuevo"),
        (fecha(anio, 5, 1), "Día del Trabajo"),
        (fecha(anio, 7, 20), "Independencia"),
        (fecha(anio, 8, 7), "Batalla de Boyacá"),
        (fecha(anio, 12, 8), "Inmaculada Concepción"),
        (fecha(anio, 12, 25), "Navidad"),
        (menos(p, 3), "Jueves Santo"),
        (menos(p, 2), "Viernes Santo"),
    ];
    let al_lunes_siguiente = [
        (fecha(anio, 1, 6), "Reyes Magos"),
        (fecha(anio, 3, 19), "San José"),
        (fecha(anio, 6, 29), "San Pedro y San Pablo"),
        (fecha(anio, 8, 15), "Asunción"),
        (fecha(anio, 10, 12), "Día de la Raza"),
        (fecha(anio, 11, 1), "Todos los Santos"),
        (fecha(anio, 11, 11), "Independencia de Cartagena"),
        (mas(p, 39), "Ascensión"),
        (mas(p, 60), "Corpus Christi"),
        (mas(p, 68), "Sagrado Corazón"),
    ];
    let mut lista: Vec<(NaiveDate, String)> =
        fijos.iter().map(|(d, n)| (*d, n.to_string())).collect();
    for (original, nombre) in al_lunes_siguiente {
        let dia = al_lunes(original);
        let nombre = if dia == original {
            nombre.to_string()
        } else {
            format!("{nombre} (trasladado)")
        };
        lista.push((dia, nombre));
    }
    lista.sort();
    lista
}

/// Guarda en la base los festivos de esos años (no duplica si ya estaban).
pub async fn guardar_festivos(
    pool: &SqlitePool,
    organizacion_id: &str,
    anios: RangeInclusive<i32>,
) -> Resultado<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    for anio in anios {
        for (dia, nombre) in festivos_colombia(anio) {
            sqlx::query(
                "INSERT INTO festivos (organizacion_id, fecha, nombre) VALUES (?, ?, ?)
                 ON CONFLICT (organizacion_id, fecha) DO NOTHING",
            )
            .bind(organizacion_id)
            .bind(dia.to_string())
            .bind(nombre)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Más allá de esto (unos diez años) [`Calendario::habiles`] no cuenta: no es un plazo de verdad.
pub const DIAS_MAXIMOS: i64 = 3660;

/// El día de un `vence` guardado (los 10 primeros caracteres, AAAA-MM-DD): igual en Hoy, Correo y el resumen.
pub fn dia_de(vence: &str) -> Option<NaiveDate> {
    vence.get(..10)?.parse().ok()
}

/// Calendario de días hábiles. Solo cuenta en años con festivos cargados: fuera de ellos da error
/// en vez de un plazo equivocado.
#[derive(Debug, Clone)]
pub struct Calendario {
    festivos: BTreeSet<NaiveDate>,
    anios: BTreeSet<i32>,
}

impl Calendario {
    /// Con los festivos calculados por la ley (para pruebas y cálculos sin base).
    pub fn colombia(anios: RangeInclusive<i32>) -> Self {
        let festivos = anios
            .clone()
            .flat_map(festivos_colombia)
            .map(|(d, _)| d)
            .collect();
        Self {
            festivos,
            anios: anios.collect(),
        }
    }

    /// Con los festivos de la base; si no se puede leer, vacío ([`Calendario::habiles`] cuenta entonces con la ley).
    /// Para lo que se muestra (Hoy, Correo, las listas, el resumen), que nunca falla por el calendario.
    pub async fn para_mostrar(pool: &SqlitePool, organizacion_id: &str) -> Self {
        Self::desde_base(pool, organizacion_id)
            .await
            .unwrap_or_else(|_| Self {
                festivos: BTreeSet::new(),
                anios: BTreeSet::new(),
            })
    }

    /// Con los festivos guardados en la base para la organización.
    pub async fn desde_base(pool: &SqlitePool, organizacion_id: &str) -> Resultado<Self> {
        let filas: Vec<String> =
            sqlx::query_scalar("SELECT fecha FROM festivos WHERE organizacion_id = ?")
                .bind(organizacion_id)
                .fetch_all(pool)
                .await?;
        let festivos: BTreeSet<NaiveDate> = filas.iter().filter_map(|f| f.parse().ok()).collect();
        let anios = festivos.iter().map(|d| d.year()).collect();
        Ok(Self { festivos, anios })
    }

    /// Años que el calendario puede contar.
    pub fn anios(&self) -> &BTreeSet<i32> {
        &self.anios
    }

    pub fn es_festivo(&self, dia: NaiveDate) -> Resultado<bool> {
        if !self.anios.contains(&dia.year()) {
            return Err(Error::SinFestivos(dia.year()));
        }
        Ok(self.festivos.contains(&dia))
    }

    pub fn es_habil(&self, dia: NaiveDate) -> Resultado<bool> {
        let fin_de_semana = matches!(dia.weekday(), Weekday::Sat | Weekday::Sun);
        Ok(!fin_de_semana && !self.es_festivo(dia)?)
    }

    /// Fecha en que vence un plazo de `dias` hábiles que empieza a contar el día siguiente a `desde`.
    pub fn sumar_habiles(&self, desde: NaiveDate, dias: u32) -> Resultado<NaiveDate> {
        let mut dia = desde;
        let mut faltan = dias;
        while faltan > 0 {
            dia = mas(dia, 1);
            if self.es_habil(dia)? {
                faltan -= 1;
            }
        }
        Ok(dia)
    }

    /// Versión 0.4.1: los días hábiles que se muestran, una sola cuenta para Hoy, Correo, las listas y el resumen.
    /// Con los festivos de este calendario y, si le falta algún año (una carpeta nueva, un plazo a dos años, o el
    /// año que viene antes de que el servicio lo cargue), con los que dice la ley. `None` si las fechas están a más
    /// de [`DIAS_MAXIMOS`]: no es un plazo de verdad.
    pub fn habiles(&self, desde: NaiveDate, hasta: NaiveDate) -> Option<i64> {
        if (hasta - desde).num_days().abs() > DIAS_MAXIMOS {
            return None;
        }
        self.habiles_entre(desde, hasta).ok().or_else(|| {
            let (a, b) = (
                desde.year().min(hasta.year()),
                desde.year().max(hasta.year()),
            );
            Self::colombia(a..=b).habiles_entre(desde, hasta).ok()
        })
    }

    /// Días hábiles desde `desde` (sin contarlo) hasta `hasta` (contándolo). Negativo si `hasta`
    /// ya pasó: así se muestran los días de vencido.
    pub fn habiles_entre(&self, desde: NaiveDate, hasta: NaiveDate) -> Resultado<i64> {
        let (inicio, fin, signo) = if hasta >= desde {
            (desde, hasta, 1)
        } else {
            (hasta, desde, -1)
        };
        let mut n = 0;
        let mut dia = inicio;
        while dia < fin {
            dia = mas(dia, 1);
            if self.es_habil(dia)? {
                n += 1;
            }
        }
        Ok(n * signo)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn d(texto: &str) -> NaiveDate {
        texto.parse().unwrap()
    }

    #[test]
    fn pascua_de_anios_conocidos() {
        for (anio, esperada) in [
            (2024, "2024-03-31"),
            (2025, "2025-04-20"),
            (2026, "2026-04-05"),
            (2027, "2027-03-28"),
            (2028, "2028-04-16"),
        ] {
            assert_eq!(pascua(anio), d(esperada), "{anio}");
        }
    }

    /// Calendario oficial de festivos de Colombia 2026 (18 días).
    #[test]
    fn festivos_2026() {
        let esperados = [
            "2026-01-01",
            "2026-01-12",
            "2026-03-23",
            "2026-04-02",
            "2026-04-03",
            "2026-05-01",
            "2026-05-18",
            "2026-06-08",
            "2026-06-15",
            "2026-06-29",
            "2026-07-20",
            "2026-08-07",
            "2026-08-17",
            "2026-10-12",
            "2026-11-02",
            "2026-11-16",
            "2026-12-08",
            "2026-12-25",
        ];
        let obtenidos: Vec<String> = festivos_colombia(2026)
            .iter()
            .map(|(f, _)| f.to_string())
            .collect();
        assert_eq!(obtenidos, esperados);
    }

    /// Calendario oficial de festivos de Colombia 2027 (18 días); los del prototipo coinciden.
    #[test]
    fn festivos_2027() {
        let esperados = [
            "2027-01-01",
            "2027-01-11",
            "2027-03-22",
            "2027-03-25",
            "2027-03-26",
            "2027-05-01",
            "2027-05-10",
            "2027-05-31",
            "2027-06-07",
            "2027-07-05",
            "2027-07-20",
            "2027-08-07",
            "2027-08-16",
            "2027-10-18",
            "2027-11-01",
            "2027-11-15",
            "2027-12-08",
            "2027-12-25",
        ];
        let obtenidos: Vec<String> = festivos_colombia(2027)
            .iter()
            .map(|(f, _)| f.to_string())
            .collect();
        assert_eq!(obtenidos, esperados);
    }

    #[test]
    fn nombres_de_los_trasladados() {
        let f = festivos_colombia(2027);
        let nombre = |dia: &str| f.iter().find(|(x, _)| *x == d(dia)).unwrap().1.clone();
        assert_eq!(nombre("2027-01-11"), "Reyes Magos (trasladado)");
        assert_eq!(nombre("2027-11-01"), "Todos los Santos"); // cae lunes: no se traslada
        assert_eq!(nombre("2027-05-10"), "Ascensión (trasladado)");
    }

    /// Los cinco casos del prototipo (Sistema › Servidor y mantenimiento).
    #[test]
    fn casos_del_prototipo() {
        let cal = Calendario::colombia(2026..=2027);
        for (caso, desde, dias, vence) in [
            (
                "Petición recibida el lunes 14 dic 2026, 15 días hábiles",
                "2026-12-14",
                15,
                "2027-01-06",
            ),
            (
                "Petición recibida el viernes 11 dic 2026 (cruza el 25 y el 1)",
                "2026-12-11",
                15,
                "2027-01-05",
            ),
            (
                "Documentos recibidos el 14 dic 2026, 10 días hábiles",
                "2026-12-14",
                10,
                "2026-12-29",
            ),
            (
                "Requerimiento del 14 dic 2026, 3 días hábiles",
                "2026-12-14",
                3,
                "2026-12-17",
            ),
            (
                "Consulta del 1 mar 2027, 30 días hábiles (Semana Santa)",
                "2027-03-01",
                30,
                "2027-04-15",
            ),
        ] {
            assert_eq!(
                cal.sumar_habiles(d(desde), dias).unwrap(),
                d(vence),
                "{caso}"
            );
        }
    }

    #[test]
    fn recibido_en_fin_de_semana_cuenta_desde_el_lunes() {
        let cal = Calendario::colombia(2026..=2027);
        // Sábado 12 dic 2026: el primer día hábil es el lunes 14.
        assert_eq!(
            cal.sumar_habiles(d("2026-12-12"), 1).unwrap(),
            d("2026-12-14")
        );
        assert_eq!(
            cal.sumar_habiles(d("2026-12-12"), 0).unwrap(),
            d("2026-12-12")
        );
    }

    #[test]
    fn dias_entre_fechas_y_vencidos() {
        let cal = Calendario::colombia(2026..=2027);
        assert_eq!(
            cal.habiles_entre(d("2026-12-14"), d("2027-01-06")).unwrap(),
            15
        );
        assert_eq!(
            cal.habiles_entre(d("2026-12-14"), d("2026-12-14")).unwrap(),
            0
        );
        assert_eq!(
            cal.habiles_entre(d("2026-12-17"), d("2026-12-14")).unwrap(),
            -3
        );
        // Del jueves 24 dic al lunes 28: el 25 es festivo, sábado y domingo no cuentan.
        assert_eq!(
            cal.habiles_entre(d("2026-12-24"), d("2026-12-28")).unwrap(),
            1
        );
    }

    /// Versión 0.4.1: lo que se muestra cuenta también fuera de los años cargados (con los festivos de la ley), igual
    /// con un calendario vacío; a más de diez años no da número.
    #[test]
    fn lo_que_se_muestra_cuenta_con_la_ley_si_falta_el_anio() {
        let corto = Calendario::colombia(2026..=2026);
        let vacio = Calendario {
            festivos: BTreeSet::new(),
            anios: BTreeSet::new(),
        };
        let largo = Calendario::colombia(2026..=2028);
        let (hoy, en_dos) = (d("2026-12-14"), d("2028-12-14"));
        let esperado = largo.habiles_entre(hoy, en_dos).unwrap();
        assert!(corto.habiles_entre(hoy, en_dos).is_err());
        assert_eq!(corto.habiles(hoy, en_dos), Some(esperado));
        assert_eq!(vacio.habiles(hoy, en_dos), Some(esperado));
        assert_eq!(corto.habiles(hoy, d("2026-12-17")), Some(3));
        assert_eq!(corto.habiles(hoy, d("9999-01-01")), None);
        assert_eq!(dia_de("2026-12-15T10:00:00Z"), Some(d("2026-12-15")));
        assert_eq!(dia_de("2026-12-15"), Some(d("2026-12-15")));
        assert_eq!(dia_de("mañana"), None);
    }

    #[test]
    fn fuera_de_los_anios_cargados_da_error() {
        let cal = Calendario::colombia(2026..=2027);
        assert!(matches!(
            cal.sumar_habiles(d("2027-12-20"), 15),
            Err(Error::SinFestivos(2028))
        ));
        assert!(matches!(
            cal.es_habil(d("2025-06-02")),
            Err(Error::SinFestivos(2025))
        ));
    }

    #[tokio::test]
    async fn la_base_guarda_y_devuelve_los_mismos_festivos() {
        let tmp = ::pruebas::carpeta();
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
        guardar_festivos(&pool, &org.id, 2026..=2027).await.unwrap();
        guardar_festivos(&pool, &org.id, 2026..=2027).await.unwrap(); // dos veces no duplica

        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM festivos")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(n, 36);

        let cal = Calendario::desde_base(&pool, &org.id).await.unwrap();
        assert_eq!(
            cal.anios().iter().copied().collect::<Vec<_>>(),
            vec![2026, 2027]
        );
        assert_eq!(
            cal.sumar_habiles(d("2027-03-01"), 30).unwrap(),
            d("2027-04-15")
        );
    }
}
