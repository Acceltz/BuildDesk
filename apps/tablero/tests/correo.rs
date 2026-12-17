//! Los comandos de correo de punta a punta: TABLERO_DATOS en una carpeta temporal y un servidor IMAP de
//! mentira en este PC. Nada real.

#[path = "../../../crates/correo/tests/comun/servidor_imap.rs"]
mod servidor_imap;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use servidor_imap::{CLAVE, estado_con, servidor};

fn correo(nombre: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/correo/tests/correos")
            .join(nombre),
    )
    .unwrap()
}

fn tablero(datos: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_builddesk-consola"))
        .env("TABLERO_DATOS", datos)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

/// Con la contraseña por la entrada estándar (como si se escribiera).
fn tablero_con_clave(datos: &Path, args: &[&str], clave: &str) -> Output {
    let mut hijo = Command::new(env!("CARGO_BIN_EXE_builddesk-consola"))
        .env("TABLERO_DATOS", datos)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(hijo.stdin.take().unwrap(), "{clave}").unwrap();
    hijo.wait_with_output().unwrap()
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
async fn agregar_cuenta_leer_y_listar() {
    let estado = estado_con(
        vec![correo("01-requerimiento.eml"), correo("03-boletin.eml")],
        vec![],
    );
    let puerto = servidor(estado.clone()).await.to_string();
    let tmp = ::pruebas::carpeta();
    let datos = tmp.path().join("TableroObras");

    tokio::task::spawn_blocking(move || {
        bien(tablero(
            &datos,
            &[
                "contrato",
                "agregar",
                "--codigo",
                "C001",
                "--nombre",
                "Vía de prueba",
                "--lado",
                "obra",
            ],
        ));
        assert!(bien(tablero(&datos, &["contrato", "lista"])).contains("C001"));

        let agregar = [
            "correo",
            "agregar",
            "--direccion",
            "obra@propia.example",
            "--tipo",
            "imap",
            "--servidor",
            "127.0.0.1",
            "--puerto",
            &puerto,
            "--contrato",
            "C001",
        ];
        // Clave equivocada: no se guarda nada.
        let mala = tablero_con_clave(&datos, &agregar, "otra-clave");
        assert!(!mala.status.success());
        assert!(texto(&mala).contains("no aceptó"), "{}", texto(&mala));
        assert!(bien(tablero(&datos, &["correo", "cuentas"])).contains("No hay cuentas"));

        let t = bien(tablero_con_clave(&datos, &agregar, CLAVE));
        assert!(t.contains("Conexión correcta"), "{t}");
        // La clave quedó cifrada: el archivo existe y no tiene la clave en texto claro.
        let cifrada =
            std::fs::read(datos.join("claves").join("correo-obra@propia.example.bin")).unwrap();
        assert!(!cifrada.windows(CLAVE.len()).any(|w| w == CLAVE.as_bytes()));

        let t = bien(tablero(&datos, &["correo", "revisar"]));
        assert!(t.contains("2 nuevos"), "{t}");

        let lista = bien(tablero(&datos, &["correo", "lista"]));
        assert!(lista.contains("P1 (dice «requerimiento»)"), "{lista}");
        assert!(lista.contains("P4 (boletín o lista de correo)"), "{lista}");
        assert!(lista.contains("vence 2026-12-17 (por revisar)"), "{lista}");
        assert!(lista.contains("1 adjunto(s)"), "{lista}");
        let p1 = bien(tablero(&datos, &["correo", "lista", "--prioridad", "p1"]));
        assert!(!p1.contains("Ofertas"), "{p1}");

        let cuentas = bien(tablero(&datos, &["correo", "cuentas"]));
        assert!(
            cuentas.contains("obra@propia.example  [imap]  contrato C001  activa  2 correos"),
            "{cuentas}"
        );

        bien(tablero(
            &datos,
            &[
                "regla",
                "agregar",
                "--tipo",
                "dominio",
                "--valor",
                "tienda.example",
                "--prioridad",
                "p4",
            ],
        ));
        assert!(bien(tablero(&datos, &["regla", "lista"])).contains("prioridad P4"));
        assert!(bien(tablero(&datos, &["preguntas"])).contains("No hay preguntas"));
        let estado = bien(tablero(&datos, &["estado"]));
        assert!(
            estado.contains(&format!(
                "{} migraciones aplicadas",
                nucleo::base::MIGRACIONES.iter().count()
            )) && estado.contains("Cuentas de correo: 1 (0 con error)"),
            "{estado}"
        );
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn el_servicio_lee_las_cuentas_y_los_comandos_que_escriben_esperan() {
    let estado = estado_con(vec![correo("02-peticion.eml")], vec![]);
    let puerto = servidor(estado.clone()).await.to_string();
    let tmp = ::pruebas::carpeta();
    let datos = tmp.path().join("TableroObras");

    tokio::task::spawn_blocking(move || {
        let agregar = [
            "correo",
            "agregar",
            "--direccion",
            "obra@propia.example",
            "--tipo",
            "imap",
            "--servidor",
            "127.0.0.1",
            "--puerto",
            &puerto,
        ];
        bien(tablero_con_clave(&datos, &agregar, CLAVE));

        let mut servicio = Command::new(env!("CARGO_BIN_EXE_builddesk-consola"))
            .env("TABLERO_DATOS", &datos)
            .arg("servicio")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let salida = servicio.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for linea in BufReader::new(salida).lines().map_while(Result::ok) {
                if linea.contains("obra@propia.example: 1 nuevos") {
                    let _ = tx.send(());
                }
            }
        });
        let leyo = rx.recv_timeout(Duration::from_secs(60)).is_ok();

        // Con el servicio corriendo, lo que escribe se niega con un mensaje claro; lo que lee, funciona.
        let otro = tablero(
            &datos,
            &[
                "contrato", "agregar", "--codigo", "C009", "--nombre", "x", "--lado", "obra",
            ],
        );
        let preguntas = tablero(&datos, &["preguntas"]);
        servicio.kill().unwrap();
        servicio.wait().unwrap();

        assert!(leyo, "el servicio no leyó la cuenta");
        assert!(!otro.status.success());
        assert!(
            texto(&otro).contains("cierre la app de BuildDesk"),
            "{}",
            texto(&otro)
        );
        // Sin contrato en la cuenta: queda la pregunta de qué contrato es.
        assert!(bien(preguntas).contains("¿De qué contrato es el correo «Derecho de peticion»"));
    })
    .await
    .unwrap();
}
