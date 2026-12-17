//! Los comandos de WhatsApp de punta a punta: TABLERO_DATOS en una carpeta temporal y una carpeta del conector viejo
//! inventada, de la que el servicio trae lo que falta al arrancar (paso 4.5h). Nada real.

#[path = "../../../crates/whatsapp/tests/comun/store.rs"]
mod store;

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

fn tablero(datos: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_builddesk-consola"))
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

/// Arranca `tablero servicio`, espera «Servicio listo» (lo del conector viejo se trae antes) y lo cierra.
fn arrancar_y_cerrar_el_servicio(datos: &Path) {
    let mut hijo = Command::new(env!("CARGO_BIN_EXE_builddesk-consola"))
        .env("TABLERO_DATOS", datos)
        .arg("servicio")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let salida = hijo.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for linea in BufReader::new(salida).lines().map_while(Result::ok) {
            if linea.contains("Servicio listo") {
                let _ = tx.send(());
            }
        }
    });
    let listo = rx.recv_timeout(Duration::from_secs(120)).is_ok();
    let _ = hijo.kill();
    let _ = hijo.wait();
    assert!(listo, "el servicio no arrancó");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lo_del_conector_viejo_llega_al_arrancar_y_se_marca_de_trabajo() {
    let tmp = ::pruebas::carpeta();
    let carpeta_conector = tmp.path().join("conector").join("store");
    store::store(&carpeta_conector).await;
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
            !apagado.status.success() && texto(&apagado).contains("whatsapp.motor"),
            "{}",
            texto(&apagado)
        );

        // config.toml como lo tenía el usuario: con las dos líneas del conector viejo.
        let config = datos.join("config.toml");
        let texto_config = std::fs::read_to_string(&config).unwrap();
        let carpeta_toml = carpeta_conector.display().to_string().replace('\\', "\\\\");
        std::fs::write(
            &config,
            texto_config.replace(
                "[whatsapp]\n",
                &format!(
                    "[whatsapp]\ncarpeta_conector = \"{carpeta_toml}\"\nurl_conector = \"http://127.0.0.1:8080/api\"\n"
                ),
            ),
        )
        .unwrap();

        arrancar_y_cerrar_el_servicio(&datos);
        let texto_config = std::fs::read_to_string(&config).unwrap();
        assert!(
            !texto_config.contains("carpeta_conector") && !texto_config.contains("url_conector"),
            "{texto_config}"
        );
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

        let m = bien(tablero(
            &datos,
            &["whatsapp", "mensajes", "--chat", "obra c001"],
        ));
        assert!(m.contains("Ingeniera: Ya llegó el concreto"), "{m}");
        assert!(
            m.contains("yo: ") && m.contains("[document] Acta 7.pdf →"),
            "{m}"
        );
        let estado = bien(tablero(&datos, &["estado"]));
        assert!(estado.contains("WhatsApp: apagado"), "{estado}");

        // Otra arrancada no trae nada otra vez.
        arrancar_y_cerrar_el_servicio(&datos);
        let m2 = bien(tablero(
            &datos,
            &["whatsapp", "mensajes", "--chat", "obra c001"],
        ));
        assert_eq!(m, m2);

        // Versión 3.1: `tablero whatsapp borrar-todo`. Sin escribir «BORRAR» no borra nada.
        let no = tablero(&datos, &["whatsapp", "borrar-todo"]);
        assert!(!no.status.success(), "{}", texto(&no));
        assert!(texto(&no).contains("no se borró nada"), "{}", texto(&no));
        assert!(bien(tablero(&datos, &["whatsapp", "chats"])).contains("Obra C001"));
        let r = bien(tablero(&datos, &["whatsapp", "borrar-todo", "--si"]));
        assert!(r.contains("Listo: se borraron"), "{r}");
        let lista = bien(tablero(&datos, &["whatsapp", "chats"]));
        assert!(
            !lista.contains("Obra C001") && !lista.contains("Residente"),
            "{lista}"
        );
        // Al arrancar otra vez, el conector viejo no vuelve a traer nada.
        arrancar_y_cerrar_el_servicio(&datos);
        let lista = bien(tablero(&datos, &["whatsapp", "chats"]));
        assert!(!lista.contains("Obra C001"), "{lista}");
        assert!(
            std::fs::read_dir(datos.join("respaldos"))
                .unwrap()
                .flatten()
                .any(|e| e.file_name().to_string_lossy().starts_with("antes-de-borrar-"))
        );
    })
    .await
    .unwrap();
}
