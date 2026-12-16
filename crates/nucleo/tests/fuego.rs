//! Pruebas de fuego del núcleo: buscador con lo que sea, config.toml dañado, muchos escribiendo a la vez,
//! respaldo mientras se escribe, candado y días hábiles. Carpetas temporales y datos inventados.

use std::time::Duration;

use chrono::{Datelike, NaiveDate, Weekday};
use nucleo::base;
use nucleo::busqueda::{buscar, consulta_fts};
use nucleo::carpeta::{Carpeta, nombre_seguro};
use nucleo::config::{Config, Organizacion};
use nucleo::dias_habiles::{Calendario, festivos_colombia, pascua};
use nucleo::{Error, etiquetas, respaldo};
use sqlx::SqlitePool;

const ORG: &str = "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5";

async fn base_con_datos(ruta: &std::path::Path) -> SqlitePool {
    let pool = base::abrir(ruta).await.unwrap();
    base::asegurar_organizacion(
        &pool,
        &Organizacion {
            id: ORG.into(),
            nombre: "Prueba".into(),
        },
    )
    .await
    .unwrap();
    for sql in [
        "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
         VALUES ('k', ?1, 'yo@propia.example', 'gmail', 'k', '2026-01-01')",
        "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, texto, ruta_eml,
             fecha, creado)
         VALUES ('c1', ?1, 'k', 'm1', 'recibidos', 'ing@obra.example', 'Acta de vecindad', 'Revisión del acta 7',
             'x', '2026-12-01T00:00:00Z', '2026-12-01')",
        "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
         VALUES ('w1', ?1, 'g@g.us', 'Obra · comité', 1, '2026-12-01')",
        "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
         VALUES ('m1', ?1, 'w1', 'M1', '570000', 0, '2026-12-02T00:00:00Z', 'Fundida la placa 👷 «ok» NEAR', 'texto',
             '2026-12-02')",
    ] {
        sqlx::query(sql).bind(ORG).execute(&pool).await.unwrap();
    }
    pool
}

/// Lo que puede escribir alguien en el buscador (o en una regla de palabra): nunca error, nunca una orden de FTS5.
fn consultas_raras() -> Vec<String> {
    let mut lista: Vec<String> = [
        "",
        " ",
        "\t\n",
        "\"",
        "\"\"",
        "'",
        "*",
        "**",
        "-",
        "--acta",
        "-acta",
        "+acta",
        "^acta",
        "acta*",
        "*acta",
        "acta OR placa",
        "OR",
        "AND",
        "NOT",
        "NEAR",
        "NEAR(acta placa)",
        "NEAR(acta placa, 2)",
        "acta NOT placa",
        "(acta",
        "acta)",
        "()",
        "(",
        ")",
        "{texto}: acta",
        "texto:acta",
        "texto : acta",
        "quien:570000",
        ":",
        "acta:",
        ":acta",
        "a:b:c",
        "\"acta",
        "acta\"",
        "\"acta\" OR \"placa\"",
        "[acta]",
        "acta;DROP TABLE x",
        "'; DELETE FROM busqueda; --",
        "acta\0placa",
        "\0",
        "👷",
        "👷🏽‍♀️",
        "🇨🇴",
        "مرحبا",
        "\u{202E}acta",
        "ACTA",
        "revision",
        "revisión",
        "REVISIÓN",
        "Ñandú",
        "a",
        "7",
        "%",
        "_",
        "\\",
        "acta\\",
        "acta/placa",
        "acta-placa",
        "acta.placa",
        "acta,placa",
        "€",
        "\u{FEFF}acta",
        "acta\u{200B}",
        "NEAR/2",
        "^",
        "acta^",
        "{titulo texto}",
        "{titulo texto} : (\"x\")",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    lista.push("acta ".repeat(200));
    lista.push("x".repeat(1000));
    lista.push("\"".repeat(1000));
    lista.push("(".repeat(500));
    lista
}

#[tokio::test]
async fn el_buscador_nunca_falla_ni_se_deja_mandar() {
    let tmp = tempfile::tempdir().unwrap();
    let pool = base_con_datos(&tmp.path().join("tablero.db")).await;
    for q in consultas_raras() {
        let r = buscar(&pool, ORG, &q, None, 50).await;
        assert!(r.is_ok(), "texto {q:?}: {r:?}");
        let r = buscar(&pool, ORG, "", Some(&q), 50).await;
        assert!(r.is_ok(), "quien {q:?}: {r:?}");
        let r = buscar(&pool, ORG, &q, Some(&q), 50).await;
        assert!(r.is_ok(), "los dos {q:?}: {r:?}");
    }
    // Las palabras de FTS5 se buscan como palabras, no como órdenes.
    assert_eq!(buscar(&pool, ORG, "NEAR", None, 50).await.unwrap().len(), 1);
    assert_eq!(
        buscar(&pool, ORG, "acta OR placa", None, 50)
            .await
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        buscar(&pool, ORG, "-acta", None, 50).await.unwrap().len(),
        1
    );
    // Sin tildes ni mayúsculas, en los dos sentidos.
    for q in ["revision", "REVISIÓN", "revisión"] {
        assert_eq!(
            buscar(&pool, ORG, q, None, 50).await.unwrap().len(),
            1,
            "{q}"
        );
    }
    // Nada se borró.
    let filas: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM busqueda")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(filas, 2);
}

#[tokio::test]
async fn una_regla_de_palabra_rara_no_rompe_las_etiquetas() {
    let tmp = tempfile::tempdir().unwrap();
    let pool = base_con_datos(&tmp.path().join("tablero.db")).await;
    let etiqueta = etiquetas::crear(&pool, ORG, "Rara").await.unwrap();
    for q in consultas_raras() {
        let r = etiquetas::agregar_regla(&pool, ORG, &etiqueta, "palabra", &q).await;
        assert!(
            r.is_ok() || matches!(r, Err(Error::Datos(_))),
            "{q:?}: {r:?}"
        );
    }
    assert!(etiquetas::aplicar(&pool, ORG).await.is_ok());
}

#[test]
fn la_consulta_de_fts_siempre_queda_entre_comillas() {
    for q in consultas_raras() {
        for prefijo in [true, false] {
            if let Some(c) = consulta_fts(&q, Some(&q), prefijo) {
                // Fuera de las comillas solo quedan espacios, «*» y la columna «quien :».
                let mut dentro = false;
                let mut fuera = String::new();
                for ch in c.chars() {
                    if ch == '"' {
                        dentro = !dentro;
                    } else if !dentro {
                        fuera.push(ch);
                    }
                }
                assert!(!dentro, "comillas sin cerrar en {c:?}");
                let resto = fuera.replace("quien :", "").replace(['*', ' '], "");
                assert!(resto.is_empty(), "{q:?} dio {c:?}");
            }
        }
    }
}

#[test]
fn config_danado_o_raro() {
    let tmp = tempfile::tempdir().unwrap();
    let ruta = tmp.path().join("config.toml");
    let bueno = format!("[organizacion]\nid = \"{ORG}\"\nnombre = \"Prueba\"\n");

    // Con BOM (el Bloc de notas viejo), con CRLF y con claves que no conoce: se lee igual.
    for texto in [
        format!("\u{FEFF}{bueno}"),
        bueno.replace('\n', "\r\n"),
        format!("{bueno}[futuro]\nalgo = 1\n[whatsapp]\nopcion_nueva = true\n"),
    ] {
        std::fs::write(&ruta, &texto).unwrap();
        let c = Config::cargar(&ruta);
        assert!(c.is_ok(), "{texto:?}: {c:?}");
        assert_eq!(c.unwrap().organizacion.id, ORG);
    }

    // Vacío, cortado a la mitad, binario o con tipos malos: error claro, sin pánico.
    let medio = &bueno[..bueno.len() / 2];
    for malo in [
        String::new(),
        medio.to_string(),
        "\0\0\0\0".to_string(),
        format!("{bueno}[respaldo]\nhora = \"dos\"\n"),
        format!("{bueno}[respaldo]\nhora = -1\n"),
        format!("{bueno}[organizacion]\nid = \"{ORG}\"\n"),
    ] {
        std::fs::write(&ruta, &malo).unwrap();
        assert!(
            matches!(Config::cargar(&ruta), Err(Error::Config(_))),
            "{malo:?}"
        );
    }
    std::fs::write(&ruta, [0xFFu8, 0xFE, 0x00]).unwrap();
    assert!(Config::cargar(&ruta).is_err(), "no es UTF-8");

    // La carpeta no existe: error, no pánico.
    let falta = tmp.path().join("no-existe").join("config.toml");
    assert!(matches!(
        Config::cargar_o_crear(&falta),
        Err(Error::Archivo { .. })
    ));
}

#[tokio::test]
async fn muchos_escribiendo_a_la_vez_desde_dos_procesos_no_dan_base_ocupada() {
    let tmp = tempfile::tempdir().unwrap();
    let ruta = tmp.path().join("tablero.db");
    // Dos pools: la app (el servicio) y el conector de Claude, como dos procesos.
    let app = base_con_datos(&ruta).await;
    let claude = base::abrir_sin_migrar(&ruta).await.unwrap();
    let mut tareas = tokio::task::JoinSet::new();
    for i in 0..200 {
        let pool = if i % 2 == 0 {
            app.clone()
        } else {
            claude.clone()
        };
        tareas.spawn(async move {
            let mut tx = pool.begin().await?;
            sqlx::query(
                "INSERT INTO auditoria (id, organizacion_id, fecha, actor, accion) VALUES (?, ?, ?, 'prueba', 'x')",
            )
            .bind(uuid_simple(i))
            .bind(ORG)
            .bind(base::ahora())
            .execute(&mut *tx)
            .await?;
            // Leer y volver a escribir dentro de la misma transacción.
            let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM auditoria")
                .fetch_one(&mut *tx)
                .await?;
            sqlx::query("UPDATE organizaciones SET nombre = ? WHERE id = ?")
                .bind(format!("Prueba {n}"))
                .bind(ORG)
                .execute(&mut *tx)
                .await?;
            tokio::time::sleep(Duration::from_millis(2)).await;
            tx.commit().await?;
            Ok::<_, sqlx::Error>(())
        });
    }
    let mut errores = Vec::new();
    while let Some(r) = tareas.join_next().await {
        if let Err(e) = r.unwrap() {
            errores.push(e.to_string());
        }
    }
    assert!(
        errores.is_empty(),
        "{} errores: {:?}",
        errores.len(),
        errores.first()
    );
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM auditoria WHERE actor = 'prueba'")
        .fetch_one(&app)
        .await
        .unwrap();
    assert_eq!(n, 200);
    claude.close().await;
    app.close().await;
}

fn uuid_simple(i: i32) -> String {
    format!("00000000-0000-4000-8000-{i:012}")
}

#[tokio::test]
async fn el_respaldo_mientras_otro_escribe_sale_completo_y_legible() {
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = Carpeta::en(tmp.path().join("datos")).unwrap();
    let pool = base_con_datos(&carpeta.base()).await;
    let escritor = base::abrir_sin_migrar(&carpeta.base()).await.unwrap();
    let escribe = tokio::spawn({
        let escritor = escritor.clone();
        async move {
            for i in 0..300 {
                base::auditar(&escritor, ORG, "prueba", &format!("a{i}"), None)
                    .await
                    .unwrap();
            }
        }
    });
    let dia = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
    for _ in 0..5 {
        let ruta = respaldo::respaldar(&pool, &carpeta, dia, 14).await.unwrap();
        let copia = base::abrir_solo_lectura(&ruta).await.unwrap();
        let bien: String = sqlx::query_scalar("PRAGMA integrity_check")
            .fetch_one(&copia)
            .await
            .unwrap();
        assert_eq!(bien, "ok");
        copia.close().await;
    }
    escribe.await.unwrap();
    // Un temporal viejo de un respaldo cortado (se fue la luz) no estorba.
    std::fs::write(
        carpeta
            .respaldos()
            .join("2026-12-15")
            .join("tablero.db.nuevo"),
        b"a medias",
    )
    .unwrap();
    respaldo::respaldar(&pool, &carpeta, dia, 14).await.unwrap();
    escritor.close().await;
    pool.close().await;
}

#[test]
fn el_candado_vale_entre_dos_aperturas_de_la_misma_carpeta() {
    let tmp = tempfile::tempdir().unwrap();
    let app = Carpeta::en(tmp.path()).unwrap();
    let cli = Carpeta::en(tmp.path()).unwrap();
    let candado = app.bloquear_servicio().unwrap();
    assert!(matches!(
        cli.bloquear_servicio(),
        Err(Error::ServicioYaCorriendo(_))
    ));
    assert!(cli.servicio_corriendo());
    // Mirar no suelta el candado de otro.
    assert!(cli.servicio_corriendo());
    drop(candado);
    let _otro = cli.bloquear_servicio().unwrap();
    assert!(app.servicio_corriendo());
}

#[test]
fn nombres_de_archivo_que_windows_no_aceptaria_se_pueden_escribir() {
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = Carpeta::en(tmp.path()).unwrap();
    for (i, nombre) in [
        "📄".repeat(150),
        "a".repeat(400),
        "ñ".repeat(200),
        format!("{}.pdf", "👷🏽‍♀️".repeat(40)),
        "CON".into(),
        "lpt1.txt".into(),
        "acta: 1/2*?.pdf".into(),
        "factura\u{202E}fdp.exe".into(),
        " . . ".into(),
        format!("{}. ", "b".repeat(149)),
    ]
    .iter()
    .enumerate()
    {
        let seguro = nombre_seguro(nombre, "respaldo");
        assert!(seguro.encode_utf16().count() <= 150, "{nombre:?}");
        assert!(!seguro.ends_with(['.', ' ']), "{seguro:?}");
        carpeta
            .escribir(&format!("prueba/{i}_{seguro}"), b"x")
            .unwrap_or_else(|e| panic!("{nombre:?} -> {seguro:?}: {e}"));
        assert!(tmp.path().join(format!("prueba/{i}_{seguro}")).is_file());
    }
}

/// Calendario oficial de festivos de Colombia (Ley 51 de 1983): Pascua y los que se pasan al lunes.
#[test]
fn festivos_de_colombia_2025_a_2030() {
    for (anio, domingo) in [
        (2025, "2025-04-20"),
        (2026, "2026-04-05"),
        (2027, "2027-03-28"),
        (2028, "2028-04-16"),
        (2029, "2029-04-01"),
        (2030, "2030-04-21"),
    ] {
        let p: NaiveDate = domingo.parse().unwrap();
        assert_eq!(pascua(anio), p, "{anio}");
        let dias: Vec<NaiveDate> = festivos_colombia(anio)
            .into_iter()
            .map(|(d, _)| d)
            .collect();
        let d = |dias: i64| p + chrono::TimeDelta::days(dias);
        for esperado in [d(-3), d(-2), d(43), d(64), d(71)] {
            assert!(dias.contains(&esperado), "{anio}: falta {esperado}");
        }
        for (d, nombre) in festivos_colombia(anio) {
            assert_eq!(d.year(), anio, "{nombre}");
            let fijo = [
                "Año Nuevo",
                "Día del Trabajo",
                "Independencia",
                "Batalla de Boyacá",
                "Inmaculada Concepción",
                "Navidad",
                "Jueves Santo",
                "Viernes Santo",
            ];
            if !fijo.contains(&nombre.as_str()) {
                assert_eq!(d.weekday(), Weekday::Mon, "{anio} {nombre} {d}");
            }
        }
    }
    // 2025: San Pedro (29 de junio, domingo) y Sagrado Corazón caen el mismo lunes 30.
    let junio_30: NaiveDate = "2025-06-30".parse().unwrap();
    assert_eq!(
        festivos_colombia(2025)
            .iter()
            .filter(|(d, _)| *d == junio_30)
            .count(),
        2
    );
    // 2027: Reyes (miércoles 6) pasa al lunes 11; 2029: Año Nuevo es lunes y no se mueve.
    assert!(
        festivos_colombia(2027)
            .iter()
            .any(|(d, _)| d.to_string() == "2027-01-11")
    );
    assert!(
        festivos_colombia(2029)
            .iter()
            .any(|(d, _)| d.to_string() == "2029-01-01")
    );
}

#[test]
fn plazos_que_cruzan_el_fin_de_anio() {
    let d = |t: &str| -> NaiveDate { t.parse().unwrap() };
    let cal = Calendario::colombia(2026..=2027);
    // Jueves 24: viernes 25 festivo, lunes 28 a jueves 31 (4), viernes 1 festivo, lunes 4 de enero (5).
    assert_eq!(
        cal.sumar_habiles(d("2026-12-24"), 5).unwrap(),
        d("2027-01-04")
    );
    assert_eq!(
        cal.habiles_entre(d("2026-12-24"), d("2027-01-04")).unwrap(),
        5
    );
    assert_eq!(
        cal.habiles_entre(d("2027-01-04"), d("2026-12-24")).unwrap(),
        -5
    );
    assert_eq!(
        cal.sumar_habiles(d("2026-12-31"), 0).unwrap(),
        d("2026-12-31")
    );
    // Sin festivos del año siguiente: error, nunca un plazo equivocado.
    let corto = Calendario::colombia(2026..=2026);
    assert!(matches!(
        corto.sumar_habiles(d("2026-12-24"), 5),
        Err(Error::SinFestivos(2027))
    ));
}

#[cfg(windows)]
#[test]
fn claves_vacias_o_largas() {
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = Carpeta::en(tmp.path()).unwrap();
    for secreto in ["", "ñ", &"x".repeat(100_000), "con\0nulo"] {
        nucleo::claves::guardar(&carpeta, "prueba-1", secreto).unwrap();
        assert_eq!(nucleo::claves::leer(&carpeta, "prueba-1").unwrap(), secreto);
    }
    // Un archivo dañado usa la anterior; si las dos están dañadas, error, no pánico.
    std::fs::write(carpeta.claves().join("prueba-1.bin"), b"").unwrap();
    assert_eq!(
        nucleo::claves::leer(&carpeta, "prueba-1").unwrap(),
        "x".repeat(100_000)
    );
    std::fs::write(carpeta.claves().join("prueba-1.bin.anterior"), b"").unwrap();
    assert!(nucleo::claves::leer(&carpeta, "prueba-1").is_err());
    assert!(nucleo::claves::leer(&carpeta, "no-existe").is_err());
}
