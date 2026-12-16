//! Los comandos de WhatsApp de punta a punta: TABLERO_DATOS en una carpeta temporal y un conector de
//! mentira (sus bases con chats inventados y su API de descargas con wiremock). Nada real.

#[path = "../../../crates/whatsapp/tests/comun/store.rs"]
mod store;

use std::path::Path;
use std::process::{Command, Output, Stdio};

use chrono::{Days, Local};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn tablero(datos: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tablero"))
        .env("TABLERO_DATOS", datos)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn texto(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn bien(o: Output) -> String {
    let t = texto(&o);
    assert!(o.status.success(), "{t}");
    t
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn marcar_un_grupo_de_trabajo_y_leer_sus_mensajes() {
    let tmp = tempfile::tempdir().unwrap();
    let carpeta_conector = tmp.path().join("conector").join("store");
    std::fs::create_dir_all(&carpeta_conector).unwrap();
    let hoy = Local::now().date_naive();
    let viejo = hoy.checked_sub_days(Days::new(13)).unwrap();
    store::store(&carpeta_conector, &hoy.to_string(), &viejo.to_string()).await;
    std::fs::write(carpeta_conector.join("acta.pdf"), b"%PDF-acta").unwrap();

    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/download"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "success": true, "path": carpeta_conector.join("acta.pdf")
        })))
        .mount(&s)
        .await;
    let url = format!("{}/api", s.uri());
    let datos = tmp.path().join("TableroObras");

    tokio::task::spawn_blocking(move || {
        bien(tablero(
            &datos,
            &[
                "contrato", "agregar", "--codigo", "C001", "--nombre", "Vía", "--lado", "obra",
            ],
        ));
        let estado = bien(tablero(&datos, &["estado"]));
        assert!(estado.contains("WhatsApp: apagado"), "{estado}");
        assert!(
            estado.contains(&format!(
                "{} migraciones aplicadas",
                nucleo::base::MIGRACIONES.iter().count()
            )),
            "{estado}"
        );
        let apagado = tablero(&datos, &["whatsapp", "revisar"]);
        assert!(
            texto(&apagado).contains("carpeta_conector"),
            "{}",
            texto(&apagado)
        );

        // Se le dice al Tablero dónde está el conector (en config.toml, como lo haría el usuario).
        let config = datos.join("config.toml");
        let texto_config = std::fs::read_to_string(&config).unwrap();
        let carpeta_toml = carpeta_conector.display().to_string().replace('\\', "\\\\");
        std::fs::write(
            &config,
            texto_config
                .replace(
                    "carpeta_conector = \"\"",
                    &format!("carpeta_conector = \"{carpeta_toml}\""),
                )
                .replace("http://127.0.0.1:8080/api", &url),
        )
        .unwrap();

        let r = bien(tablero(&datos, &["whatsapp", "revisar"]));
        assert!(r.contains("2 chats nuevos, 3 mensajes, 0 archivos"), "{r}");
        let lista = bien(tablero(&datos, &["whatsapp", "chats"]));
        assert!(
            lista.contains("sin decidir") && lista.contains("Obra C001 [grupo]"),
            "{lista}"
        );
        assert!(lista.contains("Residente de obra"), "{lista}");

        let r = bien(tablero(
            &datos,
            &[
                "whatsapp",
                "marcar",
                "--chat",
                "obra c001",
                "--trabajo",
                "--contrato",
                "c001",
            ],
        ));
        assert!(r.contains("es de trabajo (contrato C001)"), "{r}");
        let r = bien(tablero(
            &datos,
            &["whatsapp", "marcar", "--chat", "residente", "--personal"],
        ));
        assert!(r.contains("es personal"), "{r}");

        let r = bien(tablero(&datos, &["whatsapp", "revisar"]));
        assert!(r.contains("0 chats nuevos, 0 mensajes, 1 archivos"), "{r}");
        let m = bien(tablero(
            &datos,
            &["whatsapp", "mensajes", "--chat", "obra c001"],
        ));
        assert!(m.contains("Ingeniera: Buenos días"), "{m}");
        assert!(
            m.contains("yo: ") && m.contains("[document] Acta 7.pdf"),
            "{m}"
        );
        assert!(bien(tablero(&datos, &["whatsapp", "chats"])).contains("trabajo C001"));
        assert!(
            bien(tablero(
                &datos,
                &["whatsapp", "chats", "--marca", "personal"]
            ))
            .contains("Residente")
        );
        let estado = bien(tablero(&datos, &["estado"]));
        assert!(
            estado.contains("WhatsApp: 1 chats de trabajo, 1 personales, 0 sin decidir"),
            "{estado}"
        );
    })
    .await
    .unwrap();
}
