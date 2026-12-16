//! Guardado y sincronización con un buzón falso y correos inventados.

mod comun;

use chrono::NaiveDate;
use comun::{Falso, banco, correo};
use correo::cuentas;
use correo::sincronizar::{Resumen, revisar, sincronizar};

fn hoy() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 15).unwrap()
}

fn todos() -> Vec<Vec<u8>> {
    [
        "01-requerimiento.eml",
        "02-peticion.eml",
        "03-boletin.eml",
        "04-sin-id.eml",
        "05-respuesta-html.eml",
    ]
    .into_iter()
    .map(correo)
    .collect()
}

#[tokio::test]
async fn primera_descarga_guarda_eml_adjuntos_y_campos() {
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", None).await;
    let e = b.entorno().await;
    let r = sincronizar(&e, &cuenta, &mut Falso::con(todos()), hoy())
        .await
        .unwrap();
    assert_eq!(
        r,
        Resumen {
            nuevos: 5,
            copias: 0,
            ya_estaban: 0
        }
    );

    // El .eml de cada correo está en correo\<cuenta>\<AAAA-MM>\ y es igual al original.
    let filas: Vec<(String, String)> =
        sqlx::query_as("SELECT message_id, ruta_eml FROM correos ORDER BY fecha")
            .fetch_all(&b.pool)
            .await
            .unwrap();
    assert_eq!(filas.len(), 5);
    for (_, ruta) in &filas {
        assert!(
            ruta.starts_with("correo/obra@propia.example/2026-12/"),
            "{ruta}"
        );
        assert!(b.datos.raiz().join(ruta).is_file(), "falta {ruta}");
    }
    let (ruta,): (String,) =
        sqlx::query_as("SELECT ruta_eml FROM correos WHERE message_id = 'req14@entidad.example'")
            .fetch_one(&b.pool)
            .await
            .unwrap();
    assert_eq!(
        std::fs::read(b.datos.raiz().join(ruta)).unwrap(),
        correo("01-requerimiento.eml")
    );

    // Adjuntos: el PDF del requerimiento y la imagen de la respuesta.
    let adj: Vec<(String, i64, String, String)> =
        sqlx::query_as("SELECT nombre, tamano, ruta, huella FROM adjuntos ORDER BY nombre")
            .fetch_all(&b.pool)
            .await
            .unwrap();
    assert_eq!(adj.len(), 2);
    let (nombre, tamano, ruta, huella) = &adj[0];
    assert_eq!(nombre, "Requerimiento 14.pdf");
    assert!(ruta.starts_with("adjuntos/obra@propia.example/2026-12/"));
    let contenido = std::fs::read(b.datos.raiz().join(ruta)).unwrap();
    assert_eq!(contenido.len() as i64, *tamano);
    assert!(contenido.starts_with(b"%PDF"));
    assert_eq!(huella, &correo::lectura::huella(&contenido));

    // El correo sin Message-ID quedó con uno sacado de su contenido.
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM correos WHERE message_id LIKE 'sin-id-%'")
            .await,
        1
    );
    // El texto del correo en HTML quedó en texto plano.
    let (texto,): (String,) = sqlx::query_as(
        "SELECT texto FROM correos WHERE message_id = 're-comite@contratista.example'",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    assert!(texto.contains("Confirmo asistencia"), "{texto}");
    let (hilo,): (String,) = sqlx::query_as(
        "SELECT hilo FROM correos WHERE message_id = 're-comite@contratista.example'",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    assert_eq!(hilo, "comite@propia.example");
}

#[tokio::test]
async fn contrato_prioridad_plazos_y_preguntas() {
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", None).await;
    let e = b.entorno().await;
    sincronizar(&e, &cuenta, &mut Falso::con(todos()), hoy())
        .await
        .unwrap();

    let fila = |id: &'static str| {
        let pool = b.pool.clone();
        async move {
            sqlx::query_as::<
                _,
                (
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                ),
            >(
                "SELECT c.codigo, correos.contrato_razon, correos.prioridad, p.vence
                 FROM correos LEFT JOIN contratos c ON c.id = correos.contrato_id
                 LEFT JOIN plazos p ON p.id = correos.plazo_id WHERE message_id = ?",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    // Código del contrato en el asunto, P1, plazo de 3 días hábiles.
    let (contrato, razon, prioridad, vence) = fila("req14@entidad.example").await;
    assert_eq!(contrato.as_deref(), Some("C001"));
    assert_eq!(razon.as_deref(), Some("código C001 en el asunto"));
    assert_eq!(prioridad.as_deref(), Some("P1"));
    assert_eq!(vence.as_deref(), Some("2026-12-17"));
    // Derecho de petición (copia de un documento): 10 días hábiles desde el viernes 11 dic.
    let (contrato, _, prioridad, vence) = fila("peticion-001@correo.example").await;
    assert_eq!((contrato, prioridad.as_deref()), (None, Some("P1")));
    assert_eq!(vence.as_deref(), Some("2026-12-28"));
    // Boletín: P4.
    assert_eq!(
        fila("boletin-77@tienda.example").await.2.as_deref(),
        Some("P4")
    );

    // Los plazos quedan por revisar hasta que una persona los confirme.
    assert_eq!(
        b.contar(
            "SELECT COUNT(*) FROM plazos WHERE estado = 'por_revisar' AND origen_tipo = 'correo'"
        )
        .await,
        2
    );
    // Sin contrato (4 de 5): una pregunta por cada uno, salvo el boletín (no es de ningún contrato).
    assert_eq!(b.contar("SELECT COUNT(*) FROM preguntas WHERE tipo = 'contrato_de_correo' AND estado = 'abierta'").await, 3);
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM correos WHERE origen = 'boletin'")
            .await,
        1
    );
}

#[tokio::test]
async fn la_segunda_vez_solo_baja_lo_nuevo_y_no_duplica() {
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", Some("C001")).await;
    let e = b.entorno().await;
    let mut buzon = Falso::con(todos()[..3].to_vec());
    sincronizar(&e, &cuenta, &mut buzon, hoy()).await.unwrap();

    buzon.recibidos = todos();
    let r = sincronizar(&e, &cuenta, &mut buzon, hoy()).await.unwrap();
    assert_eq!(
        r,
        Resumen {
            nuevos: 2,
            copias: 0,
            ya_estaban: 0
        },
        "solo los dos nuevos"
    );
    assert_eq!(b.contar("SELECT COUNT(*) FROM correos").await, 5);

    // Con la cuenta con contrato, no quedan preguntas.
    assert_eq!(b.contar("SELECT COUNT(*) FROM preguntas").await, 0);
    let c = cuentas::cursor(&b.pool, &cuenta.id, correo::CarpetaCorreo::Recibidos)
        .await
        .unwrap();
    assert_eq!((c.uidvalidity, c.ultimo_uid), (Some(1), Some(5)));
}

#[tokio::test]
async fn si_cambia_uidvalidity_se_cuadra_sin_duplicar() {
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", Some("C001")).await;
    let e = b.entorno().await;
    let mut buzon = Falso::con(todos());
    sincronizar(&e, &cuenta, &mut buzon, hoy()).await.unwrap();

    buzon.uidvalidity = 2;
    let r = sincronizar(&e, &cuenta, &mut buzon, hoy()).await.unwrap();
    assert_eq!(
        r,
        Resumen {
            nuevos: 0,
            copias: 0,
            ya_estaban: 5
        }
    );
    assert_eq!(b.contar("SELECT COUNT(*) FROM correos").await, 5);
    assert_eq!(b.contar("SELECT COUNT(*) FROM adjuntos").await, 2);
    let c = cuentas::cursor(&b.pool, &cuenta.id, correo::CarpetaCorreo::Recibidos)
        .await
        .unwrap();
    assert_eq!(c.uidvalidity, Some(2));
}

#[tokio::test]
async fn el_mismo_correo_en_dos_cuentas_propias_se_guarda_una_vez() {
    let b = banco().await;
    let interventoria = b
        .cuenta("interventoria@propia.example", "imap", Some("C002"))
        .await;
    let obra = b.cuenta("obra@propia.example", "imap", Some("C001")).await;
    let e = b.entorno().await;

    // Salió de la interventoría (Enviados) …
    let mut salida = Falso::con(vec![]);
    salida.enviados = vec![correo("06-interno.eml")];
    sincronizar(&e, &interventoria, &mut salida, hoy())
        .await
        .unwrap();
    let (prioridad, estado): (Option<String>, String) =
        sqlx::query_as("SELECT prioridad, estado FROM correos")
            .fetch_one(&b.pool)
            .await
            .unwrap();
    assert_eq!((prioridad, estado.as_str()), (None, "hecho"));

    // … y llegó a la obra (Recibidos): una sola fila, ahora con el nivel y el plazo del lado que lo recibe.
    let r = sincronizar(
        &e,
        &obra,
        &mut Falso::con(vec![correo("06-interno.eml")]),
        hoy(),
    )
    .await
    .unwrap();
    assert_eq!(
        r,
        Resumen {
            nuevos: 0,
            copias: 1,
            ya_estaban: 0
        }
    );
    assert_eq!(b.contar("SELECT COUNT(*) FROM correos").await, 1);
    assert_eq!(b.contar("SELECT COUNT(*) FROM correo_copias").await, 2);
    let (cuenta_id, carpeta, codigo, prioridad, vence): (String, String, String, String, String) =
        sqlx::query_as(
            "SELECT correos.cuenta_id, carpeta, c.codigo, prioridad, p.vence FROM correos
         JOIN contratos c ON c.id = correos.contrato_id JOIN plazos p ON p.id = correos.plazo_id",
        )
        .fetch_one(&b.pool)
        .await
        .unwrap();
    assert_eq!(cuenta_id, obra.id);
    assert_eq!(
        (carpeta.as_str(), codigo.as_str(), prioridad.as_str()),
        ("recibidos", "C001", "P2")
    );
    assert_eq!(vence, "2026-12-21");
}

#[tokio::test]
async fn una_carpeta_que_falla_no_para_las_demas_y_la_clave_ajena_no_es_error() {
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", None).await;
    let e = b.entorno().await;
    let mut f = Falso::con(todos());
    f.enviados = vec![correo("06-interno.eml")];
    f.falla_en = Some(correo::CarpetaCorreo::Recibidos);
    assert!(sincronizar(&e, &cuenta, &mut f, hoy()).await.is_err());
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM correos WHERE carpeta = 'enviados'")
            .await,
        1,
        "Enviados se leyó aunque Recibidos falló"
    );

    // La clave se guardó desde otra cuenta de Windows: se dice por qué, pero la cuenta no queda con error.
    let ajena: correo::Resultado<Falso> = Err(correo::Error::Nucleo(nucleo::Error::ClaveAjena(
        "correo-obra@propia.example".into(),
    )));
    let error = revisar(&e, &cuenta, ajena, hoy()).await.unwrap_err();
    assert!(
        error.to_string().contains("otra cuenta de Windows"),
        "{error}"
    );
    let c = cuentas::por_direccion(&b.pool, comun::ORG, "obra@propia.example")
        .await
        .unwrap()
        .unwrap();
    assert_eq!((c.estado.as_str(), c.errores_seguidos), ("activa", 0));
}

#[tokio::test]
async fn una_cuenta_que_falla_anota_el_error_y_no_detiene_las_demas() {
    let b = banco().await;
    let mala = b.cuenta("mala@propia.example", "imap", Some("C001")).await;
    let buena = b.cuenta("obra@propia.example", "imap", Some("C001")).await;
    let e = b.entorno().await;

    let mut caido = Falso::con(todos());
    caido.falla = true;
    assert!(revisar(&e, &mala, Ok(caido), hoy()).await.is_err());
    let falla_otra = Falso {
        falla: true,
        ..Falso::con(vec![])
    };
    assert!(revisar(&e, &mala, Ok(falla_otra), hoy()).await.is_err());
    assert!(
        revisar(&e, &buena, Ok(Falso::con(todos())), hoy())
            .await
            .is_ok()
    );

    let mala = cuentas::por_direccion(&b.pool, comun::ORG, "mala@propia.example")
        .await
        .unwrap()
        .unwrap();
    assert_eq!((mala.estado.as_str(), mala.errores_seguidos), ("error", 2));
    assert!(
        mala.ultimo_error
            .as_deref()
            .unwrap()
            .contains("servidor de prueba apagado")
    );
    let buena = cuentas::por_direccion(&b.pool, comun::ORG, "obra@propia.example")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (buena.estado.as_str(), buena.errores_seguidos),
        ("activa", 0)
    );
    assert!(buena.ultima_sincronizacion.is_some());

    // Cuando vuelve a funcionar, se limpia el error.
    assert!(
        revisar(&e, &mala, Ok(Falso::con(vec![])), hoy())
            .await
            .is_ok()
    );
    let mala = cuentas::por_direccion(&b.pool, comun::ORG, "mala@propia.example")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            mala.estado.as_str(),
            mala.errores_seguidos,
            mala.ultimo_error
        ),
        ("activa", 0, None)
    );
}

#[tokio::test]
async fn enlace_de_gmail_por_message_id() {
    let b = banco().await;
    let cuenta = b.cuenta("obra@gmail.example", "gmail", Some("C001")).await;
    let e = b.entorno().await;
    sincronizar(
        &e,
        &cuenta,
        &mut Falso::con(vec![correo("01-requerimiento.eml")]),
        hoy(),
    )
    .await
    .unwrap();
    let (enlace,): (String,) = sqlx::query_as("SELECT enlace_web FROM correos")
        .fetch_one(&b.pool)
        .await
        .unwrap();
    assert_eq!(
        enlace,
        "https://mail.google.com/mail/u/obra@gmail.example/#search/rfc822msgid%3Areq14%40entidad%2Eexample"
    );
}

#[tokio::test]
async fn el_mismo_adjunto_en_dos_correos_se_guarda_una_vez_y_las_reglas_etiquetan_lo_nuevo() {
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", None).await;
    let e = b.entorno().await;
    let banco_id = nucleo::etiquetas::crear(&b.pool, comun::ORG, "Entidad")
        .await
        .unwrap();
    nucleo::etiquetas::agregar_regla(&b.pool, comun::ORG, &banco_id, "dominio", "entidad.example")
        .await
        .unwrap();
    // El mismo requerimiento reenviado con otro Message-ID: otro correo, el mismo PDF.
    let otro = String::from_utf8(correo("01-requerimiento.eml"))
        .unwrap()
        .replace("req14@entidad.example", "req14-reenvio@entidad.example")
        .into_bytes();
    sincronizar(
        &e,
        &cuenta,
        &mut Falso::con(vec![correo("01-requerimiento.eml"), otro]),
        hoy(),
    )
    .await
    .unwrap();
    assert_eq!(b.contar("SELECT COUNT(*) FROM adjuntos").await, 2);
    assert_eq!(
        b.contar("SELECT COUNT(DISTINCT ruta) FROM adjuntos").await,
        1
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM etiquetados WHERE objeto_tipo = 'correo'")
            .await,
        2
    );
}

/// Paso 4.6a: con poco espacio en el disco, la descarga se detiene sin mover el cursor y sigue sola después.
#[tokio::test]
async fn con_poco_espacio_la_descarga_se_detiene_y_sigue_despues() {
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", None).await;
    let e = b.entorno().await;
    nucleo::disco::simular(b.datos.raiz(), Some(nucleo::disco::PARAR - 1));
    let error = revisar(&e, &cuenta, Ok(Falso::con(todos())), hoy())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("poco espacio"), "{error}");
    assert_eq!(b.contar("SELECT COUNT(*) FROM correos").await, 0);
    // No es una falla de la cuenta: ni se anota ni alarga la espera de la próxima revisión.
    let (estado, errores): (String, i64) =
        sqlx::query_as("SELECT estado, errores_seguidos FROM cuentas_correo")
            .fetch_one(&b.pool)
            .await
            .unwrap();
    assert_eq!((estado.as_str(), errores), ("activa", 0));
    nucleo::disco::simular(b.datos.raiz(), None);
    revisar(&e, &cuenta, Ok(Falso::con(todos())), hoy())
        .await
        .unwrap();
    // El cursor no pasó de largo: llegan todos.
    assert_eq!(b.contar("SELECT COUNT(*) FROM correos").await, 5);
}
