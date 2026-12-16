//! Paso 4.3d: el envío contra servidores de mentira en este PC (SMTP e IMAP en 127.0.0.1, wiremock para
//! Microsoft). Nada sale a internet ni a una cuenta real.

mod comun;

use std::sync::{Arc, Mutex};

use base64::Engine;
use comun::servidor_imap::{CLAVE, estado_con};
use comun::{servidor_imap, servidor_smtp};
use correo::cuentas::Cuenta;
use correo::envio::{Borrador, Responde, enviar};
use correo::microsoft::GraphConfig;
use serde_json::json;
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn cuenta(proveedor: &str, puerto_imap: u16, puerto_smtp: u16) -> Cuenta {
    Cuenta {
        id: "c1".into(),
        direccion: "residente@obra.example".into(),
        proveedor: proveedor.into(),
        servidor: Some("127.0.0.1".into()),
        puerto: Some(puerto_imap.into()),
        usuario: None,
        contrato_id: None,
        clave: "correo-residente".into(),
        estado: "activa".into(),
        ultimo_error: None,
        errores_seguidos: 0,
        ultima_sincronizacion: None,
        smtp: Some(format!("127.0.0.1:{puerto_smtp}")),
    }
}

fn borrador() -> Borrador {
    Borrador {
        para: "Interventoría <interventor@consultor.example>".into(),
        cc: String::new(),
        asunto: "Re: Acta de obra n.º 12".into(),
        texto: "Recibido. La revisión es mañana a las 8 a. m.".into(),
    }
}

#[tokio::test]
async fn hosting_sale_por_smtp_y_deja_la_copia_en_enviados() {
    let recibidos = servidor_smtp::Recibidos::default();
    let smtp = servidor_smtp::servidor(recibidos.clone()).await;
    let imap = estado_con(vec![], vec![]);
    let puerto = servidor_imap::servidor(imap.clone()).await;
    let responde = Responde {
        message_id: "acta12@consultor.example".into(),
        hilo: None,
    };
    let e = enviar(
        &cuenta("imap", puerto, smtp),
        CLAVE,
        None,
        |_| unreachable!(),
        &borrador(),
        Some(&responde),
    )
    .await
    .unwrap();
    assert!(e.copia);

    let r = recibidos.lock().unwrap();
    assert_eq!(r.len(), 1);
    let (sobre, texto) = &r[0];
    assert!(sobre[0].contains("residente@obra.example"), "{sobre:?}");
    assert!(
        sobre[1].contains("interventor@consultor.example"),
        "{sobre:?}"
    );
    assert!(
        texto.contains("In-Reply-To: <acta12@consultor.example>"),
        "{texto}"
    );
    assert!(texto.contains(&e.message_id), "{texto}");

    let i = imap.lock().unwrap();
    let enviados = &i.carpetas["Enviados"].1;
    assert_eq!(enviados.len(), 1, "la copia quedó en Enviados");
    let copia = String::from_utf8_lossy(enviados.values().next().unwrap());
    assert!(copia.contains(&e.message_id));
    assert!(
        i.comandos
            .iter()
            .any(|c| c.contains("APPEND \"Enviados\" (\\Seen)")),
        "{:?}",
        i.comandos
    );
}

#[tokio::test]
async fn gmail_no_pide_la_copia_porque_gmail_la_guarda_solo() {
    let recibidos = servidor_smtp::Recibidos::default();
    let smtp = servidor_smtp::servidor(recibidos.clone()).await;
    let e = enviar(
        &cuenta("gmail", 9, smtp),
        CLAVE,
        None,
        |_| unreachable!(),
        &borrador(),
        None,
    )
    .await
    .unwrap();
    assert!(e.copia);
    assert_eq!(recibidos.lock().unwrap().len(), 1);
    assert!(!recibidos.lock().unwrap()[0].1.contains("In-Reply-To"));
}

fn graph(s: &MockServer) -> GraphConfig {
    GraphConfig {
        client_id: "id-de-prueba".into(),
        inquilino: "organizations".into(),
        url_login: s.uri(),
        url_graph: format!("{}/v1.0", s.uri()),
    }
}

#[tokio::test]
async fn microsoft_envia_por_graph_y_guarda_el_token_nuevo() {
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/organizations/oauth2/v2.0/token"))
        .and(body_string_contains("Mail.Send"))
        .and(body_string_contains("refresh_token=actualizacion-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "acceso-envio", "refresh_token": "actualizacion-2", "token_type": "Bearer"
        })))
        .mount(&s)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1.0/me/sendMail"))
        .and(header("authorization", "Bearer acceso-envio"))
        .and(header("content-type", "text/plain"))
        .respond_with(ResponseTemplate::new(202))
        .expect(1)
        .mount(&s)
        .await;
    let guardado = Arc::new(Mutex::new(None));
    let g = guardado.clone();
    let cfg = graph(&s);
    let e = enviar(
        &cuenta("microsoft", 0, 0),
        "actualizacion-1",
        Some(&cfg),
        move |nuevo| {
            *g.lock().unwrap() = Some(nuevo.to_string());
            Ok(())
        },
        &borrador(),
        None,
    )
    .await
    .unwrap();
    assert_eq!(guardado.lock().unwrap().as_deref(), Some("actualizacion-2"));
    let pedido = &s.received_requests().await.unwrap()[1];
    let mime = base64::engine::general_purpose::STANDARD
        .decode(&pedido.body)
        .unwrap();
    let mime = String::from_utf8(mime).unwrap();
    assert!(mime.contains(&e.message_id), "{mime}");
    assert!(mime.contains("interventor@consultor.example"), "{mime}");
}

#[tokio::test]
async fn microsoft_sin_permiso_de_enviar_dice_que_hay_que_autorizar() {
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/organizations/oauth2/v2.0/token"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({"error": "invalid_grant"})))
        .mount(&s)
        .await;
    let cfg = graph(&s);
    let error = enviar(
        &cuenta("microsoft", 0, 0),
        "actualizacion-1",
        Some(&cfg),
        |_| unreachable!(),
        &borrador(),
        None,
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(error.contains("Autorizar envío"), "{error}");
    assert_eq!(
        s.received_requests().await.unwrap().len(),
        1,
        "no se intentó enviar"
    );
}

#[tokio::test]
async fn agregar_una_cuenta_pide_solo_leer_y_autorizar_pide_enviar() {
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/organizations/oauth2/v2.0/devicecode"))
        .and(body_string_contains("Mail.Send"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "device_code": "dc", "user_code": "ABCD",
            "verification_uri": "https://microsoft.com/devicelogin", "expires_in": 60, "interval": 0
        })))
        .mount(&s)
        .await;
    let http = correo::microsoft::cliente_http();
    let cfg = graph(&s);
    assert!(
        correo::microsoft::pedir_codigo(&http, &cfg, true)
            .await
            .is_ok()
    );
    assert!(
        correo::microsoft::pedir_codigo(&http, &cfg, false)
            .await
            .is_err(),
        "al agregar no se pide Mail.Send"
    );
}
