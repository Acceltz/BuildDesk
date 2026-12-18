//! Versión 0.4.3: BuildDesk desde dos cuentas de Windows del mismo PC (la carpeta de datos es la misma).
//!
//! Solo uno escribe en la base a la vez (el candado del servicio, `Carpeta::bloquear_servicio`). Quien lo tiene anota
//! su cuenta de Windows (`Carpeta::dueno_del_servicio`), y así al abrir:
//! - **Abierto en la otra cuenta de Windows:** la pantalla de la clave dice «BuildDesk ya está abierto en la cuenta de
//!   Windows "X". Ciérrelo allá y vuelva a intentar», con «Intentar de nuevo» ([`Espera`]). No se espera ni se abre
//!   nada más; nunca dos servicios sobre la misma base.
//! - **Abierto en esta misma cuenta:** se trae al frente la ventana que ya está abierta y este se cierra
//!   ([`traer_al_frente`]). Si no tiene ventana (la vez anterior se está cerrando, o es el servicio de consola), se
//!   espera como siempre (`vida::esperar_candado`).

use std::sync::Mutex;

use nucleo::carpeta::Carpeta;
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

/// El error de [`abrir`] cuando el candado lo tiene otra cuenta de Windows (no se espera: se le dice al usuario).
#[derive(Debug)]
pub struct EnOtraCuenta(pub String);

impl std::fmt::Display for EnOtraCuenta {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&tablero::sesion::en_otra_cuenta(&self.0))
    }
}

impl std::error::Error for EnOtraCuenta {}

/// Abre la carpeta para el servicio; si la tiene la otra cuenta de Windows, [`EnOtraCuenta`].
pub async fn abrir(carpeta: Carpeta) -> anyhow::Result<tablero::sesion::Escritor> {
    let r = tablero::sesion::abrir(carpeta.clone(), "servicio").await;
    match &r {
        Err(e)
            if matches!(
                e.downcast_ref::<nucleo::Error>(),
                Some(nucleo::Error::ServicioYaCorriendo(_))
            ) =>
        {
            match carpeta.dueno_del_servicio().filter(|d| d.es_otra_cuenta()) {
                Some(d) => Err(EnOtraCuenta(d.cuenta).into()),
                None => r,
            }
        }
        _ => r,
    }
}

/// ¿El error es [`EnOtraCuenta`]? Devuelve la cuenta.
pub fn cual<T>(r: &anyhow::Result<T>) -> Option<String> {
    r.as_ref()
        .err()?
        .downcast_ref::<EnOtraCuenta>()
        .map(|e| e.0.clone())
}

/// Mientras BuildDesk está abierto en la otra cuenta: cuál es, y el «Intentar de nuevo» de la pantalla.
#[derive(Default)]
pub struct Espera {
    cuenta: Mutex<Option<String>>,
    reintentar: Notify,
}

impl Espera {
    /// La cuenta de Windows que lo tiene abierto, si se está esperando.
    pub fn cuenta(&self) -> Option<String> {
        self.cuenta
            .lock()
            .unwrap_or_else(|x| x.into_inner())
            .clone()
    }

    /// Avisa a la pantalla (`otra-cuenta`) y espera el «Intentar de nuevo».
    pub async fn esperar(&self, app: &AppHandle, cuenta: String) {
        crate::vida::anotar(&format!(
            "BuildDesk ya está abierto en otra cuenta de Windows ({cuenta}): se espera «Intentar de nuevo»."
        ));
        *self.cuenta.lock().unwrap_or_else(|x| x.into_inner()) = Some(cuenta);
        let _ = app.emit("otra-cuenta", ());
        self.reintentar.notified().await;
        *self.cuenta.lock().unwrap_or_else(|x| x.into_inner()) = None;
    }

    /// «Intentar de nuevo» (si no se estaba esperando, queda para la próxima vez que se espere: no pasa nada).
    pub fn reintentar(&self) {
        if self.cuenta().is_some() {
            self.reintentar.notify_one();
        }
    }
}

/// Al empezar `main`: si BuildDesk ya está abierto en esta misma cuenta de Windows con su ventana, la trae al frente
/// y dice `true` (este se cierra sin abrir otra ventana).
#[cfg(windows)]
pub fn traer_al_frente(carpeta: &Carpeta) -> bool {
    if !carpeta.servicio_corriendo() {
        return false;
    }
    let Some(d) = carpeta.dueno_del_servicio() else {
        return false;
    };
    if d.es_otra_cuenta() || d.pid == 0 || d.pid == std::process::id() {
        return false;
    }
    // Lo abrió el BuildDesk que se está cerrando para reabrirse («Guardar y reabrir», «Actualizar»): se espera a que
    // suelte la carpeta, nunca se trae su ventana.
    if ventana::padre() == Some(d.pid) {
        return false;
    }
    let traida = ventana::traer(d.pid);
    if traida {
        crate::vida::anotar(
            "BuildDesk ya estaba abierto en esta cuenta de Windows: se trajo su ventana al frente y este se cierra.",
        );
    }
    traida
}

#[cfg(windows)]
mod ventana {
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        SW_RESTORE, SetForegroundWindow, ShowWindow,
    };
    use windows::core::BOOL;

    struct Busca {
        pid: u32,
        hallada: Option<HWND>,
    }

    unsafe extern "system" fn mirar(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` apunta a la `Busca` de `traer`, viva durante `EnumWindows`.
        let busca = unsafe { &mut *(lparam.0 as *mut Busca) };
        let mut pid = 0u32;
        // SAFETY: `hwnd` lo da Windows; `pid` vive durante la llamada.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        // SAFETY: ídem.
        let visible = unsafe { IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 };
        if pid == busca.pid && visible {
            busca.hallada = Some(hwnd);
            return false.into();
        }
        true.into()
    }

    /// El número del proceso que abrió a este (si Windows lo dice).
    pub fn padre() -> Option<u32> {
        let yo = std::process::id();
        // SAFETY: la foto de los procesos se cierra al final; `e` lleva su tamaño, como pide Windows.
        unsafe {
            let foto = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
            let mut e = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut padre = None;
            let mut hay = Process32FirstW(foto, &mut e).is_ok();
            while hay {
                if e.th32ProcessID == yo {
                    padre = Some(e.th32ParentProcessID);
                    break;
                }
                hay = Process32NextW(foto, &mut e).is_ok();
            }
            let _ = CloseHandle(foto);
            padre
        }
    }

    /// Trae al frente la ventana visible (con título) del proceso `pid`, si la tiene. Solo ve las ventanas de esta
    /// sesión de Windows.
    pub fn traer(pid: u32) -> bool {
        let mut busca = Busca { pid, hallada: None };
        // SAFETY: la `Busca` vive durante toda la llamada; `mirar` solo la usa mientras dura.
        let _ = unsafe { EnumWindows(Some(mirar), LPARAM(&mut busca as *mut Busca as isize)) };
        let Some(hwnd) = busca.hallada else {
            return false;
        };
        // SAFETY: la ventana es de otro BuildDesk de esta sesión; si se cerró entretanto, Windows solo no hace nada.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
        true
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Con el candado tomado por «otra cuenta de Windows» (un archivo de prueba), abrir no espera: dice cuál es. Con
    /// el candado de esta misma cuenta, el error de siempre (y se espera como antes).
    #[tokio::test]
    async fn abierto_en_la_otra_cuenta_lo_dice_sin_esperar() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let candado = carpeta.bloquear_servicio().unwrap();
        let r = abrir(carpeta.clone()).await;
        assert_eq!(cual(&r), None, "de esta misma cuenta");
        std::fs::write(
            carpeta.raiz().join(nucleo::carpeta::QUIEN),
            "cuenta=OtraCuentaDePrueba\nhora=2026-12-18 10:00:00\npid=4242\n",
        )
        .unwrap();
        let r = abrir(carpeta.clone()).await;
        assert_eq!(cual(&r).as_deref(), Some("OtraCuentaDePrueba"));
        let texto = format!("{:#}", r.err().unwrap());
        assert!(
            texto.contains("cuenta de Windows «OtraCuentaDePrueba»")
                && texto.contains("Ciérrelo allá"),
            "{texto}"
        );
        // Ya cerrado allá: abre (y anota que ahora lo tiene esta cuenta).
        drop(candado);
        let escritor = abrir(carpeta.clone()).await.unwrap();
        assert!(!carpeta.dueno_del_servicio().unwrap().es_otra_cuenta());
        escritor.pool.close().await;
    }

    /// Sin ventana de ese proceso no se trae nada (y nunca a sí mismo).
    #[cfg(windows)]
    #[test]
    fn sin_ventana_no_trae_nada() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        assert!(!traer_al_frente(&carpeta), "nadie lo tiene");
        let _candado = carpeta.bloquear_servicio().unwrap();
        assert!(!traer_al_frente(&carpeta), "lo tiene este mismo proceso");
        assert!(!ventana::traer(u32::MAX - 1), "un proceso que no existe");
        // El que abrió a esta prueba (cargo) existe y no es ella misma.
        assert!(ventana::padre().is_some_and(|p| p != std::process::id() && p != 0));
    }
}
