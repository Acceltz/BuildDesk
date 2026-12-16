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

/// Lo que dice «Borrar» si se pide mientras se hace la copia completa.
pub const COPIANDO: &str = "Se está haciendo la copia completa";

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
    let _turno = e.tomar(COPIANDO)?;
    exportar_sin_cerrar(&e, &destino, || {
        reanudar(&e, |e, s| crate::lanzar(&app, e, s, d))
    })
    .await
}

/// «Reintentar» si el servicio no volvió a arrancar después de la copia (sin cerrar el Tablero).
#[tauri::command(rename_all = "snake_case")]
pub async fn copia_reanudar(app: AppHandle, e: Pedido<'_>) -> R<()> {
    let d = e.datos()?;
    reanudar(&e, |e, s| crate::lanzar(&app, e, s, d)).await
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
        tracing::error!("El servicio no volvió a arrancar después de la copia completa: {error}");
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
    if e.servicio.lock().unwrap().is_some() {
        return Ok(());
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

    /// Exportar todo no cierra el Tablero: `exportar_sin_cerrar` no recibe la app (no puede pedir
    /// `request_restart`), el servicio se pone en pausa solo para el tramo final y después sigue corriendo con la
    /// misma base que usa la pantalla.
    #[test]
    fn exportar_no_cierra_el_tablero_y_el_servicio_sigue() {
        tauri::async_runtime::block_on(async {
            let tmp = ::pruebas::carpeta();
            let carpeta = nucleo::carpeta::Carpeta::en(tmp.path().join("datos")).unwrap();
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
            };
            let _ = e.datos.set(Ok(Datos {
                carpeta: escritor.carpeta.clone(),
                config: escritor.config.clone(),
                pool: escritor.pool.clone(),
            }));
            let d = e.datos().unwrap();
            escribir_correo(&carpeta.raiz().join("correo/inventado/uno.eml"));
            correr_aqui(&e, escritor);
            tokio::time::sleep(Duration::from_millis(500)).await;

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
            assert!(tmp.path().join("usb").join("copia.tablero").is_file());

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

            // Al cerrar la app, el cierre de siempre: respaldo final y la base se cierra.
            detener_servicio(&e).await;
            assert!(e.cerrado_bien.load(Ordering::SeqCst));
            assert!(d.pool.is_closed());
        });
    }

    fn escribir_correo(ruta: &std::path::Path) {
        std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        std::fs::write(ruta, "From: alguien@obra.example\r\n\r\nhola").unwrap();
    }
}
