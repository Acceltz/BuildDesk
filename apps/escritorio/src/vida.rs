//! La vida de la app (paso 4.4b, puntos 5, 13, 14, 15 y 17): un registro propio de la app (`registro\app.log`) con
//! cada apertura y cierre, cada falla (panic), y lo que hace Windows (bloqueo y cambio de sesión, suspender y volver,
//! cambio de pantallas, cerrar sesión o apagar); el aviso si la vez anterior no se cerró bien; esperar a que la vez
//! anterior termine de cerrarse antes de abrir; y el tamaño de la ventana según la pantalla.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

static REGISTRO: OnceLock<PathBuf> = OnceLock::new();

/// Anota una línea en `registro\app.log` (y en el registro del servicio). Se escribe de una vez, sin búfer: sirve
/// aunque la app se caiga justo después.
pub fn anotar(texto: &str) {
    tracing::info!("{texto}");
    let Some(archivo) = REGISTRO.get() else {
        return;
    };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(archivo) {
        let ahora = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(f, "{ahora} [pid {}] {texto}", std::process::id());
    }
}

/// Empieza el registro de la app en `<datos>\registro` y anota las fallas (panic) antes de que la app se caiga.
pub fn empezar(registro: &Path) {
    let _ = fs::create_dir_all(registro);
    let _ = REGISTRO.set(registro.join("app.log"));
    let antes = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let hilo = std::thread::current();
        anotar(&format!(
            "FALLA (panic) en el hilo «{}»: {info}",
            hilo.name().unwrap_or("sin nombre")
        ));
        tracing::error!("Falla (panic): {info}");
        antes(info);
    }));
    anotar(&format!(
        "La app abre (versión {}).",
        env!("CARGO_PKG_VERSION")
    ));
}

/// La marca de «la app está abierta»: se pone al abrir y se quita al cerrar bien. Si al abrir ya está, la vez
/// anterior no terminó (se cortó la luz, Windows la cerró a la fuerza o falló). Solo se mira con el candado del
/// servicio ya tomado: entonces la vez anterior seguro ya no corre.
pub fn marcar_abierta(registro: &Path) -> Option<String> {
    let marca = registro.join("app.abierta");
    let antes = fs::read_to_string(&marca).ok();
    let _ = fs::write(
        &marca,
        format!(
            "{} pid {}",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
            std::process::id()
        ),
    );
    let antes = antes?;
    let aviso = format!(
        "La vez anterior el Tablero no se cerró bien (abierto desde {}): se apagó el PC, Windows lo cerró a la \
         fuerza o falló. Lo que pasó quedó en registro\\app.log.",
        antes.split(" pid").next().unwrap_or("").trim()
    );
    anotar(&aviso);
    Some(aviso)
}

/// Un aviso para la próxima vez que se abra la app (un borrado que falló después de detener el servicio: la app se
/// reabre enseguida y el error no se alcanza a ver). Se muestra una vez.
pub fn avisar_al_abrir(registro: &Path, texto: &str) {
    anotar(texto);
    let _ = fs::write(registro.join("aviso-al-abrir.txt"), texto);
}

/// El aviso que dejó la vez anterior (y se quita).
pub fn tomar_aviso(registro: &Path) -> Option<String> {
    let archivo = registro.join("aviso-al-abrir.txt");
    let texto = fs::read_to_string(&archivo).ok()?;
    let _ = fs::remove_file(&archivo);
    Some(texto).filter(|t| !t.trim().is_empty())
}

/// Cierre bien hecho: se quita la marca.
pub fn marcar_cerrada(registro: &Path) {
    let _ = fs::remove_file(registro.join("app.abierta"));
    anotar("La app se cerró bien (servicio detenido y respaldo hecho).");
}

/// Abre la carpeta; si la vez anterior todavía se está cerrando (guardando su respaldo), espera a que suelte el
/// candado, hasta `limite`. Si no lo suelta, es que otra ventana o el servicio de consola siguen abiertos.
pub async fn esperar_candado<T, F, Fut>(mut abrir: F, limite: Duration) -> anyhow::Result<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<T>>,
{
    let empezo = Instant::now();
    let mut avisado = false;
    loop {
        match abrir().await {
            Err(e)
                if matches!(
                    e.downcast_ref::<nucleo::Error>(),
                    Some(nucleo::Error::ServicioYaCorriendo(_))
                ) && empezo.elapsed() < limite =>
            {
                if !avisado {
                    anotar(
                        "La carpeta sigue tomada (la vez anterior se está cerrando): se espera.",
                    );
                    avisado = true;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            otro => return otro,
        }
    }
}

/// El tamaño de la ventana (en puntos, como la pide Tauri) para un área de trabajo de `ancho` × `alto` píxeles con
/// esa escala (1.25 = 125 %): la de siempre (1360 × 860) si cabe; si no, lo que quepa, sin bajar del mínimo.
pub fn medida(ancho: u32, alto: u32, escala: f64) -> (f64, f64) {
    let (ancho, alto) = (f64::from(ancho) / escala, f64::from(alto) / escala);
    (
        (ancho * 0.96).min(1360.0).max(960.0_f64.min(ancho)),
        (alto * 0.94).min(860.0).max(540.0_f64.min(alto)),
    )
}

/// Pone la ventana del tamaño de la pantalla donde abre, la centra y la muestra (viene escondida para que no se
/// vea saltar).
pub fn acomodar(ventana: &tauri::WebviewWindow) {
    if let Ok(Some(m)) = ventana.current_monitor() {
        let area = m.work_area().size;
        let (ancho, alto) = medida(area.width, area.height, m.scale_factor());
        let _ = ventana.set_size(tauri::LogicalSize::new(ancho, alto));
        let _ = ventana.center();
    }
    let _ = ventana.show();
}

#[cfg(windows)]
pub use windows_vida::{escuchar_windows, guardando, listo_para_apagar};

#[cfg(windows)]
mod windows_vida {
    use super::anotar;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::RemoteDesktop::{
        NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
    };
    use windows::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{
        WM_DISPLAYCHANGE, WM_ENDSESSION, WM_POWERBROADCAST, WM_QUERYENDSESSION,
        WM_WTSSESSION_CHANGE,
    };
    use windows::core::w;

    static VENTANA: AtomicIsize = AtomicIsize::new(0);

    /// Escucha en la ventana principal lo que hace Windows y lo anota.
    pub fn escuchar_windows(ventana: &tauri::WebviewWindow) {
        let Ok(hwnd) = ventana.hwnd() else {
            return anotar("No se pudo escuchar a Windows (sin ventana).");
        };
        VENTANA.store(hwnd.0 as isize, Ordering::SeqCst);
        // SAFETY: la ventana existe; la función de escucha vive todo el programa.
        unsafe {
            let _ = SetWindowSubclass(hwnd_de(hwnd.0 as isize), Some(escucha), 1, 0);
            let _ =
                WTSRegisterSessionNotification(hwnd_de(hwnd.0 as isize), NOTIFY_FOR_THIS_SESSION);
        }
    }

    fn hwnd_de(n: isize) -> HWND {
        HWND(n as *mut _)
    }

    /// Mientras el servicio guarda el respaldo final, Windows muestra este porqué si se apaga o se cierra sesión.
    pub fn guardando() {
        let n = VENTANA.load(Ordering::SeqCst);
        if n != 0 {
            // SAFETY: la ventana es la principal de esta app.
            let _ = unsafe {
                ShutdownBlockReasonCreate(
                    hwnd_de(n),
                    w!("El Tablero está guardando el respaldo final. Espere unos segundos."),
                )
            };
        }
    }

    pub fn listo_para_apagar() {
        let n = VENTANA.load(Ordering::SeqCst);
        if n != 0 {
            // SAFETY: ídem.
            let _ = unsafe { ShutdownBlockReasonDestroy(hwnd_de(n)) };
        }
    }

    fn sesion(codigo: usize) -> &'static str {
        match codigo {
            1 => "se conectó la consola (alguien volvió a esta cuenta)",
            2 => "se desconectó la consola (cambiaron a otra cuenta de Windows)",
            3 => "se conectó por escritorio remoto",
            4 => "se desconectó el escritorio remoto",
            5 => "entró el usuario",
            6 => "salió el usuario (cerró sesión)",
            7 => "se bloqueó la sesión",
            8 => "se desbloqueó la sesión",
            _ => "otro cambio de sesión",
        }
    }

    unsafe extern "system" fn escucha(
        hwnd: HWND,
        mensaje: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _dato: usize,
    ) -> LRESULT {
        match mensaje {
            WM_WTSSESSION_CHANGE => anotar(&format!("Windows: {}.", sesion(wparam.0))),
            WM_POWERBROADCAST => match wparam.0 {
                4 => anotar("Windows: el PC se va a suspender."),
                7 | 0x12 => anotar("Windows: el PC volvió de la suspensión."),
                _ => {}
            },
            WM_DISPLAYCHANGE => anotar(&format!(
                "Windows: cambió la pantalla ({} × {}).",
                lparam.0 & 0xFFFF,
                (lparam.0 >> 16) & 0xFFFF
            )),
            WM_QUERYENDSESSION => {
                anotar(
                    "Windows pide cerrar (apagar o cerrar sesión): se guarda el respaldo final antes.",
                );
                guardando();
            }
            WM_ENDSESSION if wparam.0 != 0 => {
                anotar("Windows cierra la sesión o apaga: la app se cierra.")
            }
            _ => {}
        }
        // SAFETY: se pasa el mensaje tal cual a la ventana (lo de siempre).
        unsafe { DefSubclassProc(hwnd, mensaje, wparam, lparam) }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_ventana_cabe_en_la_pantalla() {
        // 1920 × 1040 libres al 100 %: la de siempre.
        assert_eq!(medida(1920, 1040, 1.0), (1360.0, 860.0));
        // 1920 × 1040 al 125 % son 1536 × 832 puntos: no caben 860 de alto.
        let (ancho, alto) = medida(1920, 1040, 1.25);
        assert_eq!(ancho, 1360.0);
        assert!((540.0..=832.0 * 0.94 + 0.01).contains(&alto), "{alto}");
        // 1366 × 728 libres al 125 % (portátil común): 1093 × 582 puntos; cabe.
        let (ancho, alto) = medida(1366, 728, 1.25);
        assert!(
            ancho <= 1093.0 && (540.0..=583.0).contains(&alto),
            "{ancho} {alto}"
        );
        // 1366 × 728 al 100 %: lo que quepa.
        let (ancho, alto) = medida(1366, 728, 1.0);
        assert!(ancho <= 1366.0 && alto <= 728.0, "{ancho} {alto}");
        // Una pantalla más chica que el mínimo: la pantalla entera, no más.
        let (ancho, alto) = medida(800, 600, 1.0);
        assert!(ancho <= 800.0 && alto <= 600.0);
    }

    #[test]
    fn se_avisa_si_la_vez_anterior_no_se_cerro_bien() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(marcar_abierta(tmp.path()).is_none(), "primera vez");
        marcar_cerrada(tmp.path());
        assert!(marcar_abierta(tmp.path()).is_none(), "se cerró bien");
        // Esta vez no se cierra bien: la siguiente avisa.
        assert!(
            marcar_abierta(tmp.path())
                .unwrap()
                .contains("no se cerró bien")
        );
    }

    /// Si el servicio termina (o se cae) con la app abierta, la app sigue con el candado: otra no abre la base.
    #[tokio::test]
    async fn el_candado_sigue_con_la_app_aunque_el_servicio_termine() {
        let tmp = tempfile::tempdir().unwrap();
        let carpeta = nucleo::carpeta::Carpeta::en(tmp.path()).unwrap();
        let servicio = tablero::sesion::abrir(carpeta.clone(), "servicio")
            .await
            .unwrap();
        let de_la_app = servicio.candado().unwrap();
        drop(servicio);
        let otra = tablero::sesion::abrir(carpeta.clone(), "servicio").await;
        assert!(otra.is_err(), "la app todavía lo tiene");
        drop(de_la_app);
        assert!(tablero::sesion::abrir(carpeta, "servicio").await.is_ok());
    }

    #[tokio::test]
    async fn al_reabrir_se_espera_a_que_la_vez_anterior_suelte_la_carpeta() {
        let tmp = tempfile::tempdir().unwrap();
        let carpeta = nucleo::carpeta::Carpeta::en(tmp.path()).unwrap();
        let anterior = tablero::sesion::abrir(carpeta.clone(), "servicio")
            .await
            .unwrap();
        // La vez anterior termina de cerrarse en un segundo.
        let soltar = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(1)).await;
            drop(anterior);
        });
        let abrir = || tablero::sesion::abrir(carpeta.clone(), "servicio");
        let nueva = esperar_candado(abrir, Duration::from_secs(20)).await;
        assert!(nueva.is_ok(), "se abrió al soltarla");
        soltar.await.unwrap();
        // Si nunca la suelta, al rato se dice que ya está abierta.
        let abrir = || tablero::sesion::abrir(carpeta.clone(), "servicio");
        let error = esperar_candado(abrir, Duration::from_millis(600))
            .await
            .err()
            .unwrap();
        assert!(
            format!("{error:#}").contains("Ya está abierta"),
            "{error:#}"
        );
    }
}
