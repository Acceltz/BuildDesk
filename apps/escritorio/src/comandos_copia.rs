//! Comandos de la copia completa (versión 3.1). Lo que hacen está en `datos::copia` y `tablero::copia`, con sus
//! pruebas.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use tablero::copia::Exportada;
use tablero::sesion::Escritor;
use tauri::AppHandle;

use crate::datos::{self, R};
use crate::{Estado, Pedido, detener_servicio};

/// Dónde guardar la copia (la ventana de Windows de «Guardar como»); `None` si canceló.
#[tauri::command(rename_all = "snake_case")]
pub async fn copia_destino() -> R<Option<String>> {
    #[cfg(windows)]
    {
        let nombre = datos::copia::nombre_sugerido();
        let ruta =
            tauri::async_runtime::spawn_blocking(move || crate::elegir::guardar_copia(&nombre))
                .await
                .map_err(|e| e.to_string())?;
        Ok(ruta.map(|r| r.display().to_string()))
    }
    #[cfg(not(windows))]
    Err("solo en Windows".into())
}

/// La copia que se quiere cargar (la ventana de Windows para escoger un archivo); `None` si canceló.
#[tauri::command(rename_all = "snake_case")]
pub async fn copia_elegir() -> R<Option<String>> {
    #[cfg(windows)]
    {
        let ruta = tauri::async_runtime::spawn_blocking(crate::elegir::copia_completa)
            .await
            .map_err(|e| e.to_string())?;
        Ok(ruta.map(|r| r.display().to_string()))
    }
    #[cfg(not(windows))]
    Err("solo en Windows".into())
}

/// Lo que dice «Borrar» si se pide mientras se carga una copia completa.
pub const COPIANDO: &str = "Se está haciendo la copia completa";
/// Lo mismo mientras se exporta (aparte, para que al cerrar el Tablero se sepa que es una exportación: [`dejar_exportar`]).
pub const EXPORTANDO: &str = "Se está exportando la copia completa";

/// ¿Se está exportando la copia completa?
pub fn exportando(e: &Estado) -> bool {
    *e.ocupado.lock().unwrap_or_else(|x| x.into_inner()) == Some(EXPORTANDO)
}

/// Al cerrar el Tablero mientras exporta: la copia se deja sin terminar (se borra el archivo a medias) y se espera a
/// que «Exportar todo» suelte. Si el servicio estaba en la pausa del final, para entonces ya volvió a arrancar, y el
/// cierre sigue como siempre (respaldo final y `cerrado_bien`).
pub async fn dejar_exportar(e: &Estado) {
    if !exportando(e) {
        return;
    }
    crate::vida::anotar(
        "Se cierra BuildDesk mientras exporta la copia completa: se deja sin terminar.",
    );
    while exportando(e) {
        datos::copia::cancelar();
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tauri::command(rename_all = "snake_case")]
pub fn copia_avance() -> tablero::copia::VistaAvance {
    datos::copia::avance()
}

/// Lo que deja «Exportar todo»: la copia (o por qué no se hizo) y, si el servicio no pudo volver a arrancar, el
/// porqué (la pantalla ofrece «Reintentar»).
#[derive(Debug, Serialize)]
pub struct Exportado {
    copia: Option<Exportada>,
    error: Option<String>,
    servicio: Option<String>,
}

/// «Exportar todo (copia completa)»: copia los archivos con el servicio andando; para el tramo final (la base, las
/// sesiones de WhatsApp y las claves) lo pone en pausa y después lo vuelve a arrancar aquí mismo. El Tablero no se
/// cierra (el usuario: «Al desvincular una cuenta la aplicacion se reinicia, no tiene sentido»).
#[tauri::command(rename_all = "snake_case")]
pub async fn copia_exportar(app: AppHandle, e: Pedido<'_>, destino: String) -> R<Exportado> {
    let d = e.datos()?;
    let _turno = e.tomar(EXPORTANDO)?;
    exportar_sin_cerrar(&e, &destino, || {
        reanudar(&e, |e, s| crate::lanzar(&app, e, s, d))
    })
    .await
}

/// «Reintentar» si el servicio no volvió a arrancar después de la copia (sin cerrar el Tablero).
#[tauri::command(rename_all = "snake_case")]
pub async fn copia_reanudar(app: AppHandle, e: Pedido<'_>) -> R<()> {
    let d = e.datos()?;
    let r = reanudar(&e, |e, s| crate::lanzar(&app, e, s, d)).await;
    if let Err(error) = &r {
        crate::vida::anotar(&format!(
            "«Reintentar» no pudo arrancar el servicio otra vez: {error}"
        ));
    }
    r
}

/// «Exportar todo» sin la ventana (lo que prueban las pruebas): no puede cerrar ni reabrir el Tablero. Si el
/// servicio se puso en pausa, pase lo que pase con la copia, se vuelve a arrancar con `reanudar`.
async fn exportar_sin_cerrar<F, Fut>(e: &Estado, destino: &str, reanudar: F) -> R<Exportado>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = R<()>>,
{
    let d = e.datos()?;
    let parado = AtomicBool::new(false);
    let p = &parado;
    let hecho = datos::copia::exportar(d, destino, move || async move {
        p.store(true, Ordering::SeqCst);
        pausar(e).await;
    })
    .await;
    let servicio = if parado.load(Ordering::SeqCst) {
        reanudar().await.err()
    } else {
        None
    };
    if let Some(error) = &servicio {
        // También en app.log: el registro del servicio puede no estar escribiendo si no arrancó.
        crate::vida::anotar(&format!(
            "El servicio no volvió a arrancar después de la copia completa: {error}"
        ));
    }
    let (copia, error) = match hecho {
        Ok(x) => (Some(x), None),
        Err(x) => (None, Some(x)),
    };
    Ok(Exportado {
        copia,
        error,
        servicio,
    })
}

/// Detiene el servicio en orden (los motores de WhatsApp guardan su sesión) sin respaldo final ni cerrar la base
/// (`tablero::servicio::PAUSA`), y espera a que termine. No es un cierre de la app: no toca `cerrado_bien`.
async fn pausar(e: &Estado) {
    let pendiente = e.servicio.lock().unwrap().take();
    if let Some((cerrar, tarea)) = pendiente {
        let _ = cerrar.send(tablero::servicio::PAUSA);
        let _ = tarea.await;
    }
}

/// Vuelve a arrancar el servicio con la base que la pantalla ya tiene abierta y la copia del candado de la app.
/// `lanzar` lo corre (en la app, `crate::lanzar`). Si se cae enseguida, se dice.
async fn reanudar(e: &Estado, lanzar: impl FnOnce(&Estado, Escritor)) -> R<()> {
    {
        // Andando es solo si su tarea no terminó: una que se cayó sigue guardada aquí y hay que arrancarla otra vez.
        let mut s = e.servicio.lock().unwrap();
        if s.as_ref().is_some_and(|(_, t)| !t.inner().is_finished()) {
            return Ok(());
        }
        *s = None;
    }
    let d = e.datos()?;
    let candado = e
        .candado
        .lock()
        .unwrap()
        .as_ref()
        .ok_or("la carpeta de datos ya no está tomada por la app")?
        .try_clone()
        .map_err(|x| format!("no se pudo tomar la carpeta de datos: {x}"))?;
    *e.caido.lock().unwrap() = None;
    lanzar(
        e,
        Escritor::retomar(d.carpeta.clone(), d.config.clone(), d.pool.clone(), candado),
    );
    // Si no puede arrancar (por ejemplo, la base no responde), se cae enseguida.
    tokio::time::sleep(Duration::from_secs(2)).await;
    match e.caido.lock().unwrap().clone() {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

#[tauri::command(rename_all = "snake_case")]
pub fn copia_revisar(ruta: String) -> R<tablero::copia::Vista> {
    datos::copia::revisar(&ruta)
}

/// «Cargar esta copia»: la arma al lado sin tocar nada (si falla, todo sigue igual y el Tablero no se cierra); si
/// quedó lista, detiene el servicio y el Tablero se vuelve a abrir con ella (Windows no deja mover carpetas con
/// archivos abiertos; la pantalla lo dice antes).
#[tauri::command(rename_all = "snake_case")]
pub async fn copia_cargar(app: AppHandle, e: Pedido<'_>, ruta: String) -> R<tablero::copia::Vista> {
    let _turno = e.tomar(COPIANDO)?;
    let vista = datos::copia::preparar(e.datos()?, &ruta).await?;
    detener_servicio(&e).await;
    app.request_restart();
    Ok(vista)
}

#[cfg(test)]
mod pruebas {
    use std::sync::{Arc, Mutex, OnceLock};

    use tokio::sync::{Notify, oneshot};

    use super::*;
    use crate::datos::Datos;

    /// Lo que hace `crate::lanzar`, sin la ventana: corre el servicio y lo deja en `e.servicio`.
    fn correr_aqui(e: &Estado, escritor: Escritor) {
        let (cerrar, cierre) = oneshot::channel::<&'static str>();
        let caido = e.caido.clone();
        let tarea = tauri::async_runtime::spawn(async move {
            let cierre = async { cierre.await.unwrap_or("app cerrada") };
            let r = tablero::servicio::correr(escritor, cierre, Default::default()).await;
            if let Err(x) = r {
                *caido.lock().unwrap() = Some(format!("{x:#}"));
            }
        });
        *e.servicio.lock().unwrap() = Some((cerrar, tarea));
    }

    async fn auditadas(d: &Datos, accion: &str) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM auditoria WHERE actor = 'servicio' AND accion = ?")
            .bind(accion)
            .fetch_one(&d.pool)
            .await
            .unwrap()
    }

    /// Lo que tiene la app abierta, sin la ventana: la carpeta de datos (con un correo) y el servicio andando.
    async fn con_servicio(raiz: &std::path::Path) -> Estado {
        let carpeta = nucleo::carpeta::Carpeta::en(raiz).unwrap();
        let escritor = tablero::sesion::abrir(carpeta.clone(), "servicio")
            .await
            .unwrap();
        let e = Estado {
            datos: OnceLock::new(),
            registro: None,
            caido: Arc::default(),
            anterior: Mutex::new(None),
            servicio: Mutex::new(None),
            candado: Mutex::new(Some(escritor.candado().unwrap())),
            cerrado_bien: Default::default(),
            ahora: Arc::new(Notify::new()),
            motor: Arc::default(),
            ordenes: Mutex::new(None),
            ocupado: Mutex::new(None),
            otra_cuenta: Default::default(),
        };
        let _ = e.datos.set(Ok(Datos {
            carpeta: escritor.carpeta.clone(),
            config: escritor.config.clone(),
            pool: escritor.pool.clone(),
        }));
        escribir_correo(&carpeta.raiz().join("correo/inventado/uno.eml"));
        correr_aqui(&e, escritor);
        tokio::time::sleep(Duration::from_millis(500)).await;
        e
    }

    /// Exportar todo no cierra el Tablero: `exportar_sin_cerrar` no recibe la app (no puede pedir
    /// `request_restart`), el servicio se pone en pausa solo para el tramo final y después sigue corriendo con la
    /// misma base que usa la pantalla.
    #[test]
    fn exportar_no_cierra_el_tablero_y_el_servicio_sigue() {
        tauri::async_runtime::block_on(async {
            let _una = datos::copia::UNA_COPIA.lock().await;
            let tmp = ::pruebas::carpeta();
            let e = con_servicio(&tmp.path().join("datos")).await;
            let d = e.datos().unwrap();

            // Borrar una cuenta y la copia completa no van a la vez: el segundo se niega y dice por qué.
            {
                let _borrando = e.tomar(crate::comandos_borrar::BORRANDO).unwrap();
                let error = e.tomar(COPIANDO).err().unwrap();
                assert!(error.contains("Se está borrando"), "{error}");
            }
            let copiando = e.tomar(COPIANDO).unwrap();
            let error = e.tomar(crate::comandos_borrar::BORRANDO).err().unwrap();
            assert!(
                error.contains("copia completa") && error.contains("espere"),
                "{error}"
            );
            drop(copiando);

            let destino = tmp.path().join("usb").join("copia");
            std::fs::create_dir_all(destino.parent().unwrap()).unwrap();
            let hecho =
                exportar_sin_cerrar(&e, destino.to_str().unwrap(), || reanudar(&e, correr_aqui))
                    .await
                    .unwrap();
            assert!(hecho.error.is_none(), "{hecho:?}");
            assert!(hecho.servicio.is_none(), "{hecho:?}");
            assert!(tmp.path().join("usb").join("copia.builddesk").is_file());

            // El servicio sigue: arrancó otra vez (dos «inicio», una sola pausa) y no se ha caído.
            assert!(e.caido.lock().unwrap().is_none());
            assert!(e.servicio.lock().unwrap().is_some());
            assert!(!d.pool.is_closed(), "la pantalla sigue con su base abierta");
            assert_eq!(auditadas(d, "inicio").await, 2);
            assert_eq!(auditadas(d, "cierre").await, 1);
            // La pantalla sigue leyendo (los correos y el inicio) con la misma base.
            crate::datos::inicio(d).await.unwrap();
            e.ahora.notify_one();
            tokio::time::sleep(Duration::from_millis(500)).await;
            assert!(e.caido.lock().unwrap().is_none());

            // «Reintentar» con el servicio andando no arranca otro.
            reanudar(&e, |_, _| panic!("ya estaba andando"))
                .await
                .unwrap();

            // «Reintentar» con un servicio cuya tarea ya terminó (se cayó) sí lo arranca otra vez.
            pausar(&e).await;
            let (muerto, _) = oneshot::channel::<&'static str>();
            let terminada = tauri::async_runtime::spawn(async {});
            while !terminada.inner().is_finished() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            *e.servicio.lock().unwrap() = Some((muerto, terminada));
            reanudar(&e, correr_aqui).await.unwrap();
            assert!(
                e.servicio
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_some_and(|(_, t)| !t.inner().is_finished())
            );
            assert_eq!(auditadas(d, "inicio").await, 3);

            // Al cerrar la app, el cierre de siempre: respaldo final y la base se cierra.
            detener_servicio(&e).await;
            assert!(e.cerrado_bien.load(Ordering::SeqCst));
            assert!(d.pool.is_closed());
        });
    }

    /// Cerrar el Tablero mientras exporta: la copia se deja sin terminar (no queda el archivo a medias) y el cierre
    /// es el de siempre (respaldo final, `cerrado_bien`), aunque el servicio estuviera en la pausa del final.
    #[test]
    fn cerrar_mientras_exporta_deja_la_copia_sin_terminar_y_cierra_bien() {
        tauri::async_runtime::block_on(async {
            let _una = datos::copia::UNA_COPIA.lock().await;
            let tmp = ::pruebas::carpeta();
            let e = con_servicio(&tmp.path().join("datos")).await;
            let d = e.datos().unwrap();
            let usb = tmp.path().join("usb");
            std::fs::create_dir_all(&usb).unwrap();
            let destino = usb.join("copia");
            // Lo que hace `copia_exportar`: toma el turno y exporta; mientras tanto cierran la ventana.
            let turno = e.tomar(EXPORTANDO).unwrap();
            assert!(exportando(&e));
            let exportar = async {
                let r = exportar_sin_cerrar(&e, destino.to_str().unwrap(), || {
                    reanudar(&e, correr_aqui)
                })
                .await
                .unwrap();
                drop(turno);
                r
            };
            let (hecho, ()) = tokio::join!(exportar, detener_servicio(&e));
            assert!(
                hecho
                    .error
                    .as_deref()
                    .is_some_and(|x| x.contains("sin terminar")),
                "{hecho:?}"
            );
            assert_eq!(std::fs::read_dir(&usb).unwrap().count(), 0, "nada a medias");
            assert!(!exportando(&e));
            assert!(e.servicio.lock().unwrap().is_none());
            assert!(e.cerrado_bien.load(Ordering::SeqCst));
            assert!(d.pool.is_closed());
        });
    }

    fn escribir_correo(ruta: &std::path::Path) {
        std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        std::fs::write(ruta, "From: alguien@obra.example\r\n\r\nhola").unwrap();
    }
}
