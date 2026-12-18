//! Los comandos de WhatsApp de punta a punta: TABLERO_DATOS en una carpeta temporal y chats inventados, guardados
//! por un canal en memoria. Nada real.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use whatsapp::{Canal, Chat, Medio, Mensaje, Resultado};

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

/// Arranca `builddesk-consola servicio`, espera «Servicio listo» y lo cierra.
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

/// Un canal en memoria con un grupo de obra y el chat de una persona.
struct EnMemoria;

const GRUPO: &str = "120000000000000001@g.us";
const PERSONA: &str = "573000000002@s.whatsapp.net";

fn mensaje(id: &str, quien: &str, nombre: &str, mio: bool, horas: i64, texto: &str) -> Mensaje {
    Mensaje {
        id: id.into(),
        remitente: quien.into(),
        remitente_nombre: Some(nombre.into()),
        mio,
        fecha: hace(horas),
        texto: texto.into(),
        medio: None,
        citado: None,
    }
}

fn hace(horas: i64) -> DateTime<Utc> {
    Utc::now() - TimeDelta::hours(horas)
}

impl Canal for EnMemoria {
    async fn chats(&mut self) -> Resultado<Vec<Chat>> {
        Ok(vec![
            Chat {
                id: GRUPO.into(),
                nombre: Some("Obra C001".into()),
                es_grupo: true,
                ultimo: Some(hace(1)),
            },
            Chat {
                id: PERSONA.into(),
                nombre: Some("Residente de obra".into()),
                es_grupo: false,
                ultimo: Some(hace(2)),
            },
        ])
    }

    async fn mensajes(&mut self, chat: &str, desde: DateTime<Utc>) -> Resultado<Vec<Mensaje>> {
        let lista = if chat == GRUPO {
            vec![
                mensaje(
                    "G1",
                    "573000000003",
                    "Ingeniera",
                    false,
                    3,
                    "Ya llegó el concreto",
                ),
                Mensaje {
                    medio: Some(Medio {
                        tipo: "document".into(),
                        nombre: Some("Acta 7.pdf".into()),
                        tamano: Some(4),
                        huella: None,
                    }),
                    ..mensaje("G2", "573000000001", "Yo", true, 1, "Mando el acta")
                },
            ]
        } else {
            vec![mensaje(
                "P1",
                "573000000002",
                "Resi",
                false,
                2,
                "Listo, lo espero",
            )]
        };
        Ok(lista.into_iter().filter(|m| m.fecha >= desde).collect())
    }

    async fn medio(&mut self, _chat: &str, _mensaje: &str) -> Resultado<Vec<u8>> {
        Err(whatsapp::Error::Despues("sin archivos en la prueba".into()))
    }
}

/// Guarda los chats del canal en memoria en la base de `datos` (como lo haría el motor).
async fn guardar_chats(datos: &Path) {
    let carpeta = nucleo::carpeta::Carpeta::en(datos).unwrap();
    let config = nucleo::config::Config::cargar(&carpeta.config()).unwrap();
    let pool = nucleo::base::abrir(&carpeta.base()).await.unwrap();
    let destino = whatsapp::sincronizar::Destino {
        pool: &pool,
        datos: &carpeta,
        org: &config.organizacion.id,
    };
    whatsapp::sincronizar::revisar(&destino, &mut EnMemoria)
        .await
        .unwrap();
    pool.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn los_chats_se_marcan_de_trabajo_y_se_borran_por_la_consola() {
    let tmp = ::pruebas::carpeta();
    let datos = tmp.path().join("TableroObras");

    let d = datos.clone();
    tokio::task::spawn_blocking(move || {
        bien(tablero(
            &d,
            &[
                "contrato", "agregar", "--codigo", "C001", "--nombre", "Vía", "--lado", "obra",
            ],
        ));
        let estado = bien(tablero(&d, &["estado"]));
        assert!(estado.contains("WhatsApp: apagado"), "{estado}");
        assert!(
            estado.contains(&format!(
                "{} migraciones aplicadas",
                nucleo::base::MIGRACIONES.iter().count()
            )),
            "{estado}"
        );
        let apagado = tablero(&d, &["whatsapp", "revisar"]);
        assert!(
            !apagado.status.success() && texto(&apagado).contains("whatsapp.motor"),
            "{}",
            texto(&apagado)
        );

        // Versión 0.3.9: un config.toml de antes, con las dos líneas del conector viejo (ya borrado), abre sin error.
        let config = d.join("config.toml");
        let texto_config = std::fs::read_to_string(&config).unwrap();
        std::fs::write(
            &config,
            texto_config.replace(
                "[whatsapp]\n",
                "[whatsapp]\ncarpeta_conector = 'C:\\conector\\store'\nurl_conector = \"http://127.0.0.1:8080/api\"\n",
            ),
        )
        .unwrap();
        arrancar_y_cerrar_el_servicio(&d);
    })
    .await
    .unwrap();

    guardar_chats(&datos).await;

    tokio::task::spawn_blocking(move || {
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
        assert!(m.contains("yo: Mando el acta"), "{m}");
        let estado = bien(tablero(&datos, &["estado"]));
        assert!(estado.contains("WhatsApp: apagado"), "{estado}");

        // Arrancar el servicio no cambia lo guardado.
        arrancar_y_cerrar_el_servicio(&datos);
        let m2 = bien(tablero(
            &datos,
            &["whatsapp", "mensajes", "--chat", "obra c001"],
        ));
        assert_eq!(m, m2);

        // Versión 3.1: `builddesk-consola whatsapp borrar-todo`. Sin escribir «BORRAR» no borra nada.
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
        // Al arrancar otra vez, no vuelve nada.
        arrancar_y_cerrar_el_servicio(&datos);
        let lista = bien(tablero(&datos, &["whatsapp", "chats"]));
        assert!(!lista.contains("Obra C001"), "{lista}");
        assert!(
            std::fs::read_dir(datos.join("respaldos"))
                .unwrap()
                .flatten()
                .any(|e| e
                    .file_name()
                    .to_string_lossy()
                    .starts_with("antes-de-borrar-"))
        );
    })
    .await
    .unwrap();
}
