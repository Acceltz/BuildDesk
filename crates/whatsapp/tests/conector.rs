//! El lector del conector contra una carpeta `store` de mentira (mismas tablas que el conector real,
//! datos inventados) y su API de descargas con wiremock.

mod comun;

use std::path::Path;

use chrono::{DateTime, Utc};
use comun::store::store;
use serde_json::json;
use sha2::{Digest, Sha256};
use whatsapp::Canal;
use whatsapp::conector::Conector;
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn huella(ruta: &Path) -> String {
    hex::encode(Sha256::digest(std::fs::read(ruta).unwrap()))
}

fn utc(texto: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(texto)
        .unwrap()
        .with_timezone(&Utc)
}

#[tokio::test]
async fn lee_chats_y_mensajes_sin_tocar_el_conector() {
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = tmp.path().join("store");
    std::fs::create_dir(&carpeta).unwrap();
    store(&carpeta, "2026-12-14", "2026-12-01").await;
    let antes = (
        huella(&carpeta.join("messages.db")),
        huella(&carpeta.join("whatsapp.db")),
    );

    let mut c = Conector::abrir(&carpeta, "http://127.0.0.1:9/api")
        .await
        .unwrap();
    let mut chats = c.chats().await.unwrap();
    chats.sort_by(|a, b| a.id.cmp(&b.id));
    // Sin estados ni canales; el chat sin nombre toma el del contacto.
    assert_eq!(chats.len(), 2);
    assert_eq!(chats[0].nombre.as_deref(), Some("Obra C001"));
    assert!(chats[0].es_grupo);
    assert_eq!(chats[0].ultimo, Some(utc("2026-12-14T14:30:00Z")));
    assert_eq!(chats[1].nombre.as_deref(), Some("Residente de obra"));
    assert!(!chats[1].es_grupo);

    let lista = c
        .mensajes("120000000000000001@g.us", utc("2026-12-10T00:00:00Z"))
        .await
        .unwrap();
    // El viejo queda fuera por fecha; la reacción no es un mensaje.
    let ids: Vec<&str> = lista.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["A2", "A3"]);
    // Remitente por su LID: el nombre sale del número que le corresponde.
    assert_eq!(lista[0].remitente_nombre.as_deref(), Some("Ingeniera"));
    assert_eq!(lista[0].fecha, utc("2026-12-14T14:00:00Z"));
    let acta = &lista[1];
    assert!(acta.mio);
    assert_eq!(acta.citado.as_deref(), Some("A2"));
    let medio = acta.medio.as_ref().unwrap();
    assert_eq!(
        (medio.tipo.as_str(), medio.nombre.as_deref(), medio.tamano),
        ("document", Some("Acta 7.pdf"), Some(1234))
    );

    drop(c);
    let despues = (
        huella(&carpeta.join("messages.db")),
        huella(&carpeta.join("whatsapp.db")),
    );
    assert_eq!(antes, despues, "las bases del conector quedan iguales");
}

#[tokio::test]
async fn baja_archivos_por_la_api_del_conector() {
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = tmp.path().join("store");
    std::fs::create_dir_all(carpeta.join("chat")).unwrap();
    store(&carpeta, "2026-12-14", "2026-12-01").await;
    std::fs::write(carpeta.join("chat/acta.pdf"), b"%PDF-acta").unwrap();

    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/download"))
        .and(header("authorization", "Bearer token-de-prueba"))
        .and(body_json(
            json!({"chat_jid": "120000000000000001@g.us", "message_id": "A3"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "success": true, "message": "ok", "path": carpeta.join("chat/acta.pdf")
        })))
        .mount(&s)
        .await;
    // Ruta relativa a la carpeta del conector (la que contiene `store`).
    Mock::given(method("POST"))
        .and(path("/api/download"))
        .and(body_json(
            json!({"chat_jid": "120000000000000001@g.us", "message_id": "A5"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "success": true, "path": "store/chat/acta.pdf"
        })))
        .mount(&s)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/download"))
        .and(body_json(
            json!({"chat_jid": "120000000000000001@g.us", "message_id": "A9"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "success": false, "message": "media expired"
        })))
        .mount(&s)
        .await;

    let mut c = Conector::abrir(&carpeta, &format!("{}/api/", s.uri()))
        .await
        .unwrap();
    assert_eq!(
        c.medio("120000000000000001@g.us", "A3").await.unwrap(),
        b"%PDF-acta"
    );
    assert_eq!(
        c.medio("120000000000000001@g.us", "A5").await.unwrap(),
        b"%PDF-acta"
    );
    let error = c.medio("120000000000000001@g.us", "A9").await.unwrap_err();
    assert!(
        matches!(error, whatsapp::Error::Canal(_)) && error.to_string().contains("media expired"),
        "{error}"
    );
}

#[tokio::test]
async fn conector_apagado_o_mal_configurado() {
    let tmp = tempfile::tempdir().unwrap();
    // Carpeta sin las bases: mensaje claro.
    let error = Conector::abrir(tmp.path(), "http://127.0.0.1:9/api")
        .await
        .err()
        .unwrap();
    assert!(error.to_string().contains("carpeta_conector"), "{error}");

    let carpeta = tmp.path().join("store");
    std::fs::create_dir(&carpeta).unwrap();
    store(&carpeta, "2026-12-14", "2026-12-01").await;
    // Nadie escucha en el puerto 9: «no contesta», para reintentar después.
    let mut c = Conector::abrir(&carpeta, "http://127.0.0.1:9/api")
        .await
        .unwrap();
    let error = c.medio("120000000000000001@g.us", "A3").await.unwrap_err();
    assert!(matches!(error, whatsapp::Error::SinConexion(_)), "{error}");
    assert!(!error.to_string().contains("token-de-prueba"));
}

#[tokio::test]
async fn apagado_si_no_hay_carpeta_en_config() {
    let config = nucleo::config::Whatsapp::default();
    assert!(whatsapp::abrir(&config).await.unwrap().is_none());
}
