//! 0.4.5 conexión: «Probar» una cuenta guardada contra servidores de mentira en este PC (IMAP y SMTP en 127.0.0.1,
//! wiremock para Microsoft). Entra y sale: no baja ni envía nada.
#![cfg(windows)]

mod comun;

use comun::servidor_imap::{CLAVE, estado_con};
use comun::{banco, servidor_imap, servidor_smtp};
use correo::cuentas::Cuenta;
use correo::microsoft::GraphConfig;
use correo::probar;
use serde_json::json;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn cuenta(proveedor: &str, puerto_imap: u16, smtp: Option<u16>) -> Cuenta {
    Cuenta {
        id: "c1".into(),
        direccion: "residente@obra.example".into(),
        proveedor: proveedor.into(),
        servidor: Some("127.0.0.1".into()),
        puerto: Some(puerto_imap.into()),
        usuario: None,
        contrato_id: None,
        clave: "correo-residente".into(),
        estado: "error".into(),
        ultimo_error: None,
        errores_seguidos: 0,
        ultima_sincronizacion: None,
        smtp: smtp.map(|p| format!("127.0.0.1:{p}")),
    }
}

fn sin_microsoft() -> correo::Resultado<GraphConfig> {
    Err(correo::Error::Config("no se usa".into()))
}

#[tokio::test]
async fn hosting_entra_a_leer_y_a_enviar_sin_bajar_ni_enviar_nada() {
    let b = banco().await;
    let imap = estado_con(vec![], vec![]);
    let puerto = servidor_imap::servidor(imap.clone()).await;
    let recibidos = servidor_smtp::Recibidos::default();
    let smtp = servidor_smtp::servidor(recibidos.clone()).await;
    let c = cuenta("imap", puerto, Some(smtp));

    // Sin la clave guardada se dice qué hacer, sin conectarse.
    let p = probar::cuenta(&c, &b.datos, sin_microsoft()).await;
    assert!(p.leer.unwrap().contains("Volver a conectar"));

    nucleo::claves::guardar(&b.datos, &c.clave, CLAVE).unwrap();
    let p = probar::cuenta(&c, &b.datos, sin_microsoft()).await;
    assert_eq!(
        p,
        probar::Probado {
            leer: None,
            enviar: None,
            enviar_probado: true
        }
    );
    assert!(recibidos.lock().unwrap().is_empty(), "no envió nada");
    let comandos = imap.lock().unwrap().comandos.join("\n");
    assert!(
        !comandos.contains("FETCH") && !comandos.contains("APPEND"),
        "{comandos}"
    );

    // Con la clave mala: lo dice en palabras y no prueba la salida.
    nucleo::claves::guardar(&b.datos, &c.clave, "otra-mala").unwrap();
    let p = probar::cuenta(&c, &b.datos, sin_microsoft()).await;
    assert!(p.leer.unwrap().contains("usuario o la contraseña"));
    assert!(!p.enviar_probado);
}

#[tokio::test]
async fn sin_servidor_dice_que_revise_internet() {
    let b = banco().await;
    // Un puerto donde nadie escucha.
    let libre = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let puerto = libre.local_addr().unwrap().port();
    drop(libre);
    let c = cuenta("imap", puerto, None);
    nucleo::claves::guardar(&b.datos, &c.clave, CLAVE).unwrap();
    let p = probar::cuenta(&c, &b.datos, sin_microsoft()).await;
    assert!(p.leer.unwrap().contains("internet"));
}

#[tokio::test]
async fn microsoft_renueva_el_permiso_guarda_el_nuevo_y_pregunta_quien_es() {
    let b = banco().await;
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/organizations/oauth2/v2.0/token"))
        .and(body_string_contains("refresh_token=actualizacion-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "acceso-2", "refresh_token": "actualizacion-2"
        })))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"mail": "residente@obra.example"})),
        )
        .mount(&s)
        .await;
    let graph = || {
        Ok(GraphConfig {
            client_id: "id-de-prueba".into(),
            inquilino: "organizations".into(),
            url_login: s.uri(),
            url_graph: format!("{}/v1.0", s.uri()),
        })
    };
    let c = cuenta("microsoft", 993, None);
    nucleo::claves::guardar(&b.datos, &c.clave, "actualizacion-1").unwrap();
    let p = probar::cuenta(&c, &b.datos, graph()).await;
    assert_eq!(p, probar::Probado::default());
    assert_eq!(
        nucleo::claves::leer(&b.datos, &c.clave).unwrap(),
        "actualizacion-2"
    );
    // Con el permiso vencido: «Volver a conectar».
    let p = probar::cuenta(&c, &b.datos, graph()).await;
    assert!(p.leer.unwrap().contains("Volver a conectar"));
}
