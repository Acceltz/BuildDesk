//! El lector IMAP contra un servidor IMAP de mentira en este PC (sin cuentas reales).

mod comun;

use chrono::NaiveDate;
use comun::servidor_imap::{CLAVE, Compartido, servidor};
use comun::{banco, correo};
use correo::imap::{ImapBuzon, ImapConfig, probar};
use correo::sincronizar::{Resumen, sincronizar};

fn config(puerto: u16, clave: &str) -> ImapConfig {
    ImapConfig {
        servidor: "127.0.0.1".into(),
        puerto,
        usuario: "obra@propia.example".into(),
        clave: clave.into(),
        tls: false,
    }
}

fn hoy() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 15).unwrap()
}

fn estado_con(recibidos: &[&str], enviados: &[&str]) -> Compartido {
    let leer = |lista: &[&str]| lista.iter().map(|n| correo(n)).collect();
    comun::servidor_imap::estado_con(leer(recibidos), leer(enviados))
}

/// «Volver a iniciar sesión» (4.4b, punto 3): la contraseña cambiada se prueba, se guarda y la cuenta queda sin
/// error; una mala no se guarda.
#[cfg(windows)]
#[tokio::test]
async fn volver_a_iniciar_sesion_con_la_clave_nueva() {
    let puerto = servidor(estado_con(&[], &[])).await;
    let b = banco().await;
    let cuenta = correo::cuentas::agregar(
        &b.pool,
        comun::ORG,
        &correo::cuentas::Nueva {
            direccion: "obra@propia.example",
            proveedor: "imap",
            servidor: Some("127.0.0.1"),
            puerto: Some(puerto),
            usuario: None,
            contrato_id: None,
        },
    )
    .await
    .unwrap();
    correo::cuentas::marcar_error(&b.pool, &cuenta.id, "clave vencida")
        .await
        .unwrap();
    let d = correo::alta::Destino {
        pool: &b.pool,
        carpeta: &b.datos,
        org: comun::ORG,
    };
    assert!(
        correo::alta::nueva_clave_imap(&d, &cuenta, "otra-mala")
            .await
            .is_err()
    );
    assert!(nucleo::claves::leer(&b.datos, &cuenta.clave).is_err());
    correo::alta::nueva_clave_imap(&d, &cuenta, CLAVE)
        .await
        .unwrap();
    assert_eq!(
        nucleo::claves::leer(&b.datos, &cuenta.clave).unwrap(),
        CLAVE
    );
    let c = correo::cuentas::por_direccion(&b.pool, comun::ORG, "obra@propia.example")
        .await
        .unwrap()
        .unwrap();
    assert_eq!((c.estado.as_str(), c.errores_seguidos), ("activa", 0));
}

#[tokio::test]
async fn lee_lo_archivado_de_gmail_sin_repetir_y_lo_propio_queda_como_enviado() {
    let estado = estado_con(&["01-requerimiento.eml"], &[]);
    {
        let mut e = estado.lock().unwrap();
        let todos = [
            (10, correo("02-peticion.eml")),
            (11, correo("06-interno.eml")),
        ];
        e.carpetas
            .insert("Todos".into(), (9, todos.into_iter().collect()));
    }
    let puerto = servidor(estado.clone()).await;
    let b = banco().await;
    // 06-interno lo escribió esta misma cuenta y luego lo archivó: es enviado, no recibido.
    let cuenta = b
        .cuenta("interventoria@propia.example", "imap", Some("C001"))
        .await;
    let e = b.entorno().await;
    let r = sincronizar(
        &e,
        &cuenta,
        &mut ImapBuzon::nuevo(config(puerto, CLAVE)),
        hoy(),
    )
    .await
    .unwrap();
    assert_eq!(r.nuevos, 3);
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM correos WHERE carpeta = 'recibidos'")
            .await,
        2
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM correos WHERE carpeta = 'enviados'")
            .await,
        1
    );
    assert_eq!(
        b.contar(
            "SELECT COUNT(*) FROM cuentas_carpetas WHERE carpeta = 'archivo' AND ultimo_uid = 11"
        )
        .await,
        1
    );
    let comandos = estado.lock().unwrap().comandos.join("\n");
    assert!(
        comandos
            .contains("UID SEARCH X-GM-RAW \"-in:inbox -in:sent -in:drafts\" SINCE 01-Jan-1990"),
        "{comandos}"
    );
}

#[tokio::test]
async fn baja_recibidos_y_enviados_luego_solo_lo_nuevo() {
    let estado = estado_con(
        &["01-requerimiento.eml", "02-peticion.eml"],
        &["06-interno.eml"],
    );
    let puerto = servidor(estado.clone()).await;
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", Some("C001")).await;
    let e = b.entorno().await;

    let r = sincronizar(
        &e,
        &cuenta,
        &mut ImapBuzon::nuevo(config(puerto, CLAVE)),
        hoy(),
    )
    .await
    .unwrap();
    assert_eq!(
        r,
        Resumen {
            nuevos: 3,
            copias: 0,
            ya_estaban: 0
        }
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM correos WHERE carpeta = 'enviados'")
            .await,
        1
    );

    // Llega uno nuevo: solo se baja ese.
    estado
        .lock()
        .unwrap()
        .carpetas
        .get_mut("INBOX")
        .unwrap()
        .1
        .insert(20, correo("05-respuesta-html.eml"));
    let r = sincronizar(
        &e,
        &cuenta,
        &mut ImapBuzon::nuevo(config(puerto, CLAVE)),
        hoy(),
    )
    .await
    .unwrap();
    assert_eq!(
        r,
        Resumen {
            nuevos: 1,
            copias: 0,
            ya_estaban: 0
        }
    );

    // Sin nada nuevo no baja nada (aunque «UID 21:*» devuelva el último).
    let r = sincronizar(
        &e,
        &cuenta,
        &mut ImapBuzon::nuevo(config(puerto, CLAVE)),
        hoy(),
    )
    .await
    .unwrap();
    assert_eq!(r, Resumen::default());

    // Solo lectura: abre con EXAMINE y pide con BODY.PEEK (no marca nada como leído); por defecto busca todo el historial.
    let comandos = estado.lock().unwrap().comandos.join("\n");
    assert!(!comandos.contains("SELECT "), "{comandos}");
    assert!(!comandos.to_uppercase().contains("STORE"), "{comandos}");
    assert!(comandos.contains("BODY.PEEK[]"));
    assert!(
        comandos.contains("UID SEARCH SINCE 01-Jan-1990"),
        "{comandos}"
    );
}

#[tokio::test]
async fn muchos_correos_van_por_lotes_y_sin_duplicar_si_cambia_uidvalidity() {
    // 30 correos distintos (más que un lote de 25).
    let estado = estado_con(&[], &[]);
    {
        let mut e = estado.lock().unwrap();
        let inbox = &mut e.carpetas.get_mut("INBOX").unwrap().1;
        for i in 1..=30u32 {
            let c = format!(
                "From: a@x.example\r\nTo: obra@propia.example\r\nSubject: Informe {i}\r\n\
                 Date: Mon, 14 Dec 2026 09:00:00 -0500\r\nMessage-ID: <informe-{i}@x.example>\r\n\r\nInventado\r\n"
            );
            inbox.insert(i, c.into_bytes());
        }
    }
    let puerto = servidor(estado.clone()).await;
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", Some("C001")).await;
    let e = b.entorno().await;
    let r = sincronizar(
        &e,
        &cuenta,
        &mut ImapBuzon::nuevo(config(puerto, CLAVE)),
        hoy(),
    )
    .await
    .unwrap();
    assert_eq!(r.nuevos, 30);
    let fetches = estado
        .lock()
        .unwrap()
        .comandos
        .iter()
        .filter(|c| c.contains("UID FETCH"))
        .count();
    assert_eq!(fetches, 2, "un lote de 25 y otro de 5");

    // El servidor renumera la carpeta (otro uidvalidity): se cuadra sin duplicar.
    estado.lock().unwrap().carpetas.get_mut("INBOX").unwrap().0 = 8;
    let r = sincronizar(
        &e,
        &cuenta,
        &mut ImapBuzon::nuevo(config(puerto, CLAVE)),
        hoy(),
    )
    .await
    .unwrap();
    assert_eq!(
        r,
        Resumen {
            nuevos: 0,
            copias: 0,
            ya_estaban: 30
        }
    );
    assert_eq!(b.contar("SELECT COUNT(*) FROM correos").await, 30);
}

#[tokio::test]
async fn clave_equivocada_da_error_de_autenticacion() {
    let estado = estado_con(&["01-requerimiento.eml"], &[]);
    let puerto = servidor(estado).await;
    let error = probar(&config(puerto, "otra-clave")).await.unwrap_err();
    assert!(
        matches!(error, correo::Error::Autenticacion(_)),
        "{error:?}"
    );
    assert!(probar(&config(puerto, CLAVE)).await.is_ok());
}

#[tokio::test]
async fn sin_cifrar_solo_en_este_pc() {
    let mut c = config(993, CLAVE);
    c.servidor = "imap.ejemplo.invalid".into();
    let error = probar(&c).await.unwrap_err();
    assert!(matches!(error, correo::Error::Config(_)), "{error:?}");
}

#[test]
fn la_clave_no_sale_en_los_registros() {
    let texto = format!("{:?}", config(1, CLAVE));
    assert!(!texto.contains(CLAVE), "{texto}");
}
