//! Prueba del ejecutable completo. Siempre con TABLERO_DATOS en una carpeta temporal.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

fn tablero(datos: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_tablero"));
    c.env("TABLERO_DATOS", datos);
    c
}

/// El servicio de una prueba: se cierra aunque la prueba falle (si no, queda corriendo y la prueba no termina).
struct Servicio(Child);

impl Drop for Servicio {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Arranca `tablero servicio` y espera a que diga «Servicio listo».
fn arrancar_servicio(datos: &Path) -> Servicio {
    let mut hijo = tablero(datos)
        .arg("servicio")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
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
    if rx.recv_timeout(Duration::from_secs(60)).is_err() {
        let _ = hijo.kill();
        let salida = hijo.wait_with_output().unwrap();
        panic!(
            "el servicio no arrancó: {}",
            String::from_utf8_lossy(&salida.stderr)
        );
    }
    Servicio(hijo)
}

fn texto(salida: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&salida.stdout),
        String::from_utf8_lossy(&salida.stderr)
    )
}

#[test]
fn el_servicio_arranca_y_crea_la_carpeta_completa() {
    let tmp = tempfile::tempdir().unwrap();
    let datos = tmp.path().join("TableroObras");
    let _servicio = arrancar_servicio(&datos);

    for sub in [
        "claves",
        "correo",
        "adjuntos",
        "whatsapp",
        "whatsapp/medios",
        "respaldos",
        "registro",
    ] {
        assert!(datos.join(sub).is_dir(), "falta la subcarpeta {sub}");
    }
    assert!(datos.join("config.toml").is_file());
    assert!(datos.join("tablero.db").is_file());
    let hoy = chrono::Local::now()
        .date_naive()
        .format("%Y-%m-%d")
        .to_string();
    assert!(
        datos
            .join("respaldos")
            .join(&hoy)
            .join("tablero.db")
            .is_file(),
        "falta el respaldo de arranque"
    );
    assert!(
        std::fs::read_dir(datos.join("registro"))
            .unwrap()
            .next()
            .is_some(),
        "falta el registro del día"
    );

    // Un segundo servicio con la misma carpeta se niega.
    let segundo = tablero(&datos).arg("servicio").output().unwrap();
    assert!(!segundo.status.success());
    assert!(
        texto(&segundo).contains("Ya está abierta la app del Tablero o corriendo el servicio"),
        "{}",
        texto(&segundo)
    );

    // «estado» lee mientras el servicio corre.
    let estado = tablero(&datos).arg("estado").output().unwrap();
    let dice = texto(&estado);
    assert!(estado.status.success(), "{dice}");
    assert!(dice.contains("Servicio: corriendo"), "{dice}");
    assert!(
        dice.contains(&format!(
            "{} migraciones aplicadas",
            nucleo::base::MIGRACIONES.iter().count()
        )),
        "{dice}"
    );
    assert!(dice.contains("2026, 2027"), "{dice}");
    assert!(dice.contains(&format!("Último respaldo: {hoy}")), "{dice}");
}

#[test]
fn se_niega_a_usar_una_carpeta_de_onedrive() {
    let tmp = tempfile::tempdir().unwrap();
    let datos = tmp.path().join("OneDrive").join("TableroObras");
    let salida = tablero(&datos).arg("servicio").output().unwrap();
    assert!(!salida.status.success());
    assert!(texto(&salida).contains("OneDrive"), "{}", texto(&salida));
    assert!(!datos.exists(), "no debía crear nada");
}

#[test]
fn estado_sin_base_no_crea_nada() {
    let tmp = tempfile::tempdir().unwrap();
    let datos = tmp.path().join("TableroObras");
    let salida = tablero(&datos).arg("estado").output().unwrap();
    assert!(salida.status.success(), "{}", texto(&salida));
    assert!(texto(&salida).contains("Todavía no hay base"));
    assert!(!datos.exists());
}
