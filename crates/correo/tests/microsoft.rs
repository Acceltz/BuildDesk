//! Microsoft 365 contra un servidor de mentira (wiremock): inicio de sesión con código, renovación del
//! token, consulta delta por páginas y descarga del original. Sin cuentas reales.

mod comun;

use std::sync::{Arc, Mutex};

use chrono::NaiveDate;
use comun::{banco, correo};
use correo::microsoft::{
    GraphBuzon, GraphConfig, cliente_http, esperar_inicio, pedir_codigo, quien_soy,
};
use correo::sincronizar::{Resumen, sincronizar};
use serde_json::json;
use wiremock::matchers::{body_string_contains, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn cfg(s: &MockServer) -> GraphConfig {
    GraphConfig {
        client_id: "id-de-prueba".into(),
        inquilino: "organizations".into(),
        url_login: s.uri(),
        url_graph: format!("{}/v1.0", s.uri()),
    }
}

fn hoy() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 15).unwrap()
}

#[tokio::test]
async fn inicio_de_sesion_con_codigo_de_dispositivo() {
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/organizations/oauth2/v2.0/devicecode"))
        .and(body_string_contains("Mail.Read"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "device_code": "dc-1", "user_code": "ABCD-EFGH",
            "verification_uri": "https://microsoft.com/devicelogin", "expires_in": 60, "interval": 0
        })))
        .mount(&s)
        .await;
    // La primera vez «todavía no»; la segunda, los tokens.
    Mock::given(method("POST"))
        .and(path("/organizations/oauth2/v2.0/token"))
        .and(body_string_contains("device_code=dc-1"))
        .respond_with(
            ResponseTemplate::new(400).set_body_json(json!({"error": "authorization_pending"})),
        )
        .up_to_n_times(1)
        .mount(&s)
        .await;
    Mock::given(method("POST"))
        .and(path("/organizations/oauth2/v2.0/token"))
        .and(body_string_contains("device_code=dc-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "acceso-1", "refresh_token": "actualizacion-1", "token_type": "Bearer"
        })))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me"))
        .and(header("authorization", "Bearer acceso-1"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"mail": "Obra@Propia.example"})),
        )
        .mount(&s)
        .await;

    let http = cliente_http();
    let c = cfg(&s);
    let codigo = pedir_codigo(&http, &c, false).await.unwrap();
    assert_eq!(codigo.user_code, "ABCD-EFGH");
    let t = esperar_inicio(&http, &c, &codigo).await.unwrap();
    assert_eq!(t.refresh_token.as_deref(), Some("actualizacion-1"));
    assert!(
        !format!("{t:?}").contains("acceso-1"),
        "los tokens no salen en registros"
    );
    assert_eq!(
        quien_soy(&http, &c, &t.access_token).await.unwrap(),
        "obra@propia.example"
    );
}

#[tokio::test]
async fn inicio_cancelado() {
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/organizations/oauth2/v2.0/devicecode"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "device_code": "dc-2", "user_code": "X", "verification_uri": "https://microsoft.com/devicelogin",
            "expires_in": 60, "interval": 0
        })))
        .mount(&s)
        .await;
    Mock::given(method("POST"))
        .and(path("/organizations/oauth2/v2.0/token"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({"error": "access_denied"})))
        .mount(&s)
        .await;
    let http = cliente_http();
    let codigo = pedir_codigo(&http, &cfg(&s), false).await.unwrap();
    assert!(matches!(
        esperar_inicio(&http, &cfg(&s), &codigo).await,
        Err(correo::Error::Autenticacion(_))
    ));
}

/// Tokens: el de actualización se renueva y el nuevo se entrega para guardarlo cifrado.
async fn tokens(s: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/organizations/oauth2/v2.0/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(body_string_contains("refresh_token=actualizacion-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "acceso-2", "refresh_token": "actualizacion-2"
        })))
        .mount(s)
        .await;
}

async fn originales(s: &MockServer) {
    for (id, archivo) in [
        ("AAM1", "01-requerimiento.eml"),
        ("AAM2", "02-peticion.eml"),
        ("AAM3", "06-interno.eml"),
    ] {
        Mock::given(method("GET"))
            .and(path(format!("/v1.0/me/messages/{id}/$value")))
            .and(header("authorization", "Bearer acceso-2"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(correo(archivo)))
            .mount(s)
            .await;
    }
}

#[tokio::test]
async fn delta_por_paginas_luego_solo_lo_nuevo() {
    let s = MockServer::start().await;
    tokens(&s).await;
    originales(&s).await;
    let base = format!("{}/v1.0", s.uri());
    // Recibidos: dos páginas (la segunda con un borrado que se ignora) y el enlace delta.
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailFolders/inbox/messages/delta"))
        .and(query_param(
            "$filter",
            "receivedDateTime ge 1990-01-01T00:00:00Z",
        ))
        .and(header("prefer", "odata.maxpagesize=25"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [{"id": "AAM1", "webLink": "https://outlook.office365.com/owa/?ItemID=AAM1"}],
            "@odata.nextLink": format!("{base}/pagina-2")
        })))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/pagina-2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [{"id": "AAM2"}, {"id": "AAM9", "@removed": {"reason": "deleted"}}],
            "@odata.deltaLink": format!("{base}/delta-recibidos-1")
        })))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailFolders/sentitems/messages/delta"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [{"id": "AAM3"}], "@odata.deltaLink": format!("{base}/delta-enviados-1")
        })))
        .mount(&s)
        .await;

    let b = banco().await;
    let cuenta = b
        .cuenta("obra@propia.example", "microsoft", Some("C001"))
        .await;
    let e = b.entorno().await;
    let guardado = Arc::new(Mutex::new(String::new()));
    let g = guardado.clone();
    let buzon = || {
        let g = g.clone();
        GraphBuzon::nuevo(
            cfg(&s),
            "actualizacion-1".into(),
            Box::new(move |nuevo: &str| {
                *g.lock().unwrap() = nuevo.to_string();
                Ok(())
            }),
        )
    };
    let r = sincronizar(&e, &cuenta, &mut buzon(), hoy()).await.unwrap();
    assert_eq!(
        r,
        Resumen {
            nuevos: 3,
            copias: 0,
            ya_estaban: 0
        }
    );
    assert_eq!(
        *guardado.lock().unwrap(),
        "actualizacion-2",
        "el token nuevo se entrega para guardarlo"
    );
    let (enlace,): (String,) =
        sqlx::query_as("SELECT enlace_web FROM correos WHERE message_id = 'req14@entidad.example'")
            .fetch_one(&b.pool)
            .await
            .unwrap();
    assert_eq!(enlace, "https://outlook.office365.com/owa/?ItemID=AAM1");

    // La segunda vez se usa el enlace delta: solo lo nuevo (nada).
    Mock::given(method("GET"))
        .and(path("/v1.0/delta-recibidos-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [], "@odata.deltaLink": format!("{base}/delta-recibidos-2")
        })))
        .mount(&s)
        .await;
    // El de enviados venció (410): se vuelve a leer desde el principio sin duplicar.
    Mock::given(method("GET"))
        .and(path("/v1.0/delta-enviados-1"))
        .respond_with(ResponseTemplate::new(410))
        .mount(&s)
        .await;
    let r = sincronizar(&e, &cuenta, &mut buzon(), hoy()).await.unwrap();
    assert_eq!(
        r,
        Resumen {
            nuevos: 0,
            copias: 0,
            ya_estaban: 1
        }
    );
    let c = correo::cuentas::cursor(&b.pool, &cuenta.id, correo::CarpetaCorreo::Recibidos)
        .await
        .unwrap();
    assert_eq!(c.enlace, Some(format!("{base}/delta-recibidos-2")));
}

#[tokio::test]
async fn sin_permiso_o_con_limite_de_consultas_da_error_claro() {
    let s = MockServer::start().await;
    tokens(&s).await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailFolders/inbox/messages/delta"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&s)
        .await;
    let b = banco().await;
    let cuenta = b
        .cuenta("obra@propia.example", "microsoft", Some("C001"))
        .await;
    let e = b.entorno().await;
    let mut buzon = GraphBuzon::nuevo(cfg(&s), "actualizacion-1".into(), Box::new(|_| Ok(())));
    let error = sincronizar(&e, &cuenta, &mut buzon, hoy())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("pidió esperar"), "{error}");
}

#[tokio::test]
async fn token_vencido_pide_volver_a_agregar() {
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/organizations/oauth2/v2.0/token"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({"error": "invalid_grant"})))
        .mount(&s)
        .await;
    let b = banco().await;
    let cuenta = b
        .cuenta("obra@propia.example", "microsoft", Some("C001"))
        .await;
    let e = b.entorno().await;
    let mut buzon = GraphBuzon::nuevo(cfg(&s), "viejo".into(), Box::new(|_| Ok(())));
    let error = sincronizar(&e, &cuenta, &mut buzon, hoy())
        .await
        .unwrap_err();
    assert!(matches!(error, correo::Error::Autenticacion(_)));
    assert!(
        error.to_string().contains("Volver a iniciar sesión"),
        "{error}"
    );
}

/// Lo ya guardado no se vuelve a bajar (Microsoft lo lista otra vez al marcarlo leído en Outlook), y un correo que
/// falla dos veces con Microsoft respondiendo se deja pasar, anotado (4.4b, puntos 4 y 16).
#[tokio::test]
async fn lo_guardado_no_se_baja_otra_vez_y_el_que_falla_no_para_la_cuenta() {
    let s = MockServer::start().await;
    tokens(&s).await;
    originales(&s).await;
    let base = format!("{}/v1.0", s.uri());
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailFolders/inbox/messages/delta"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [{"id": "AAM1", "internetMessageId": "<req14@entidad.example>"}],
            "@odata.deltaLink": format!("{base}/delta-1")
        })))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/delta-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [
                {"id": "AAM1", "internetMessageId": "<req14@entidad.example>"},
                {"id": "AAMX", "internetMessageId": "<roto@entidad.example>"},
                {"id": "AAM2"}
            ],
            "@odata.deltaLink": format!("{base}/delta-2")
        })))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailFolders/sentitems/messages/delta"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [], "@odata.deltaLink": format!("{base}/delta-enviados")
        })))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/delta-enviados"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [], "@odata.deltaLink": format!("{base}/delta-enviados")
        })))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages/AAMX/$value"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&s)
        .await;
    let b = banco().await;
    let cuenta = b
        .cuenta("obra@propia.example", "microsoft", Some("C001"))
        .await;
    let e = b.entorno().await;
    let buzon = || GraphBuzon::nuevo(cfg(&s), "actualizacion-1".into(), Box::new(|_| Ok(())));
    let r = sincronizar(&e, &cuenta, &mut buzon(), hoy()).await.unwrap();
    assert_eq!(r.nuevos, 1);
    let r = sincronizar(&e, &cuenta, &mut buzon(), hoy()).await.unwrap();
    assert_eq!(
        r,
        Resumen {
            nuevos: 1,
            copias: 0,
            ya_estaban: 0
        },
        "AAM2 bajó: por eso AAMX se deja pasar"
    );
    let bajadas = |id: &'static str| {
        let s = &s;
        async move {
            s.received_requests()
                .await
                .unwrap()
                .iter()
                .filter(|p| p.url.path() == format!("/v1.0/me/messages/{id}/$value"))
                .count()
        }
    };
    assert_eq!(
        bajadas("AAM1").await,
        1,
        "el ya guardado no se baja otra vez"
    );
    assert_eq!(bajadas("AAMX").await, 2, "dos intentos");
    let anotado: String =
        sqlx::query_scalar("SELECT detalle FROM auditoria WHERE accion = 'correo_saltado'")
            .fetch_one(&b.pool)
            .await
            .unwrap();
    assert_eq!(anotado, "obra@propia.example recibidos AAMX");
    let c = correo::cuentas::cursor(&b.pool, &cuenta.id, correo::CarpetaCorreo::Recibidos)
        .await
        .unwrap();
    assert_eq!(
        c.enlace,
        Some(format!("{base}/delta-2")),
        "la cuenta siguió"
    );
}

/// «Espere» (429 o 503 sin un Retry-After corto) es Microsoft, no el correo: la página no avanza y nada se salta,
/// aunque otro correo sí haya bajado y /me responda bien.
#[tokio::test]
async fn microsoft_pide_esperar_y_no_se_salta_nada() {
    let s = MockServer::start().await;
    tokens(&s).await;
    originales(&s).await;
    let base = format!("{}/v1.0", s.uri());
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailFolders/inbox/messages/delta"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [{"id": "AAM1"}, {"id": "AAMY"}],
            "@odata.deltaLink": format!("{base}/delta-1")
        })))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages/AAMY/$value"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "yo"})))
        .mount(&s)
        .await;
    let b = banco().await;
    let cuenta = b
        .cuenta("obra@propia.example", "microsoft", Some("C001"))
        .await;
    let e = b.entorno().await;
    let mut buzon = GraphBuzon::nuevo(cfg(&s), "actualizacion-1".into(), Box::new(|_| Ok(())));
    let error = sincronizar(&e, &cuenta, &mut buzon, hoy())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("pidió esperar"), "{error}");
    let c = correo::cuentas::cursor(&b.pool, &cuenta.id, correo::CarpetaCorreo::Recibidos)
        .await
        .unwrap();
    assert_eq!(c.enlace, None, "la página se repite en la próxima revisión");
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM auditoria WHERE accion = 'correo_saltado'")
            .await,
        0
    );
}

#[test]
fn sin_registro_en_entra_explica_que_falta() {
    let error = GraphConfig::de(&nucleo::config::Microsoft::default()).unwrap_err();
    assert!(error.to_string().contains("Microsoft Entra"), "{error}");
}
