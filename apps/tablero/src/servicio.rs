//! El servicio: el único que escribe en la base mientras corre (lo corren `tablero servicio` y la app
//! de escritorio). Lleva los turnos del correo ([`correo`]) y de WhatsApp ([`whatsapp`]), y hace el
//! respaldo diario y el del cierre.

mod correo;
pub mod cuentas;
mod respaldos;
pub mod whatsapp;

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use chrono::Local;
use nucleo::base::{self, SqlitePool};
use nucleo::carpeta::Carpeta;
use nucleo::config::Config;
use nucleo::{registro, respaldo};
use tokio::sync::Notify;
use tracing::{error, info};

use crate::sesion::Escritor;

/// Versión 3.1: el porqué del cierre cuando es solo una pausa (el tramo final de «Exportar todo»). Se cierra en
/// orden (los motores de WhatsApp guardan su sesión) pero sin respaldo final y sin cerrar la base, que la pantalla
/// sigue usando; después la app lo vuelve a arrancar con [`Escritor::retomar`].
pub const PAUSA: &str = "pausa para la copia completa";

/// Cada cuánto se mira si a alguna cuenta o a WhatsApp le toca.
const PULSO: Duration = Duration::from_secs(5);

/// Lo que la app le pide al servicio y lo que el servicio le cuenta a la app. La consola no usa nada.
#[derive(Default)]
pub struct Enlace {
    /// «Traer ahora»: revisa ya todas las cuentas y WhatsApp, sin esperar su turno.
    pub ahora: Arc<Notify>,
    /// Se llama con «correo» o «whatsapp» cuando llegó algo, para que la pantalla se ponga al día.
    pub aviso: Option<Box<dyn Fn(&'static str) + Send + Sync>>,
    /// Cómo va el motor propio de cada número de WhatsApp (el QR para vincular), para Configuración.
    pub motor: Arc<::whatsapp::motor::Panel>,
    /// Versión 3.1: lo que la pantalla le pide al servicio (borrar una cuenta o un número sin reiniciar la app).
    pub ordenes: Option<tokio::sync::mpsc::Receiver<cuentas::Orden>>,
}

/// Corre hasta que termina `cierre` (que dice por qué se cerró); entonces hace el respaldo final.
pub async fn correr(
    s: Escritor,
    cierre: impl Future<Output = &'static str>,
    enlace: Enlace,
) -> Result<()> {
    let avisar = |que| {
        if let Some(a) = &enlace.aviso {
            a(que)
        }
    };
    let _registro = registro::iniciar(&s.carpeta, &s.config.registro)?;
    info!("Carpeta de datos: {}", s.carpeta.raiz().display());
    let org = s.org().to_string();
    let mut ordenes = enlace.ordenes;
    base::auditar(&s.pool, &org, "servicio", "inicio", None).await?;

    // Se escucha el cierre una sola vez, desde ya, para no perder un Ctrl+C entre vueltas ni mientras arranca.
    tokio::pin!(cierre);

    // Si el PC estaba apagado a la hora del respaldo, se hace al arrancar (se termina aunque pidan cerrar: un
    // respaldo a medias no sirve).
    if !respaldo::existe(&s.carpeta, Local::now().date_naive()) {
        hacer_respaldo(&s.pool, &s.carpeta, &s.config).await;
    }
    // Paso 4.5i: los archivos de lo borrado que no se pudieron borrar la vez anterior.
    if let Err(e) = crate::borrar::borrar_archivos(&s.pool, &s.carpeta, &org).await {
        error!("No se pudieron borrar archivos pendientes: {e:#}");
    }
    // Paso 4.5h: lo que faltaba del conector viejo de WhatsApp, una sola vez (antes de que arranque el motor).
    tokio::select! {
        _ = whatsapp::conector_viejo(&s.pool, &s.carpeta, &org) => {}
        senal = &mut cierre => {
            info!("Cerrando ({senal}) mientras arrancaba");
            return terminar(&s, &org, senal).await;
        }
    }

    let config = Arc::new(s.config.clone());
    let mut correos = correo::Turnos::default();
    let mut chats = whatsapp::Turnos::default();
    // El motor propio de WhatsApp, si está prendido: uno por número, mientras corre el servicio. Los números los
    // agrega el usuario en Configuración, siempre con el nombre que él escoge (nunca se crea uno solo).
    let buzon = config.whatsapp.motor.then(|| {
        ::whatsapp::motor::Buzon::nuevo(s.pool.clone(), org.clone(), enlace.motor.clone())
    });
    let mut motores = whatsapp::Motores::default();
    let mut fuera_de_hora = respaldos::Turno::default();
    let mut proponiendo = None;
    // Paso 4.5f: los audios de trabajo a texto, por detrás y uno a la vez (si Whisper está junto al programa).
    let mut audios = crate::whisper::Turno::default();
    // Paso 4.7b: el resumen del día de Claude, una vez en la mañana.
    let mut manana = crate::asistente::resumen::Manana::default();
    if let Some(b) = &buzon {
        motores
            .al_dia(&s.pool, &s.carpeta, b, &org, &enlace.motor)
            .await;
    }
    // Paso 4.6b: el historial de un año que el usuario pidió en un chat, por detrás y de a una tanda.
    let historial = buzon.as_ref().map(|_| {
        let (pool, org, panel) = (s.pool.clone(), org.clone(), enlace.motor.clone());
        tokio::spawn(::whatsapp::motor::historial::trabajar(pool, org, panel))
    });
    let mut pulso = tokio::time::interval(PULSO);

    // Lo ya guardado también se junta (la primera vez lee las firmas de todo el correo).
    tokio::select! {
        _ = unir_personas(&s.pool, &org) => {}
        senal = &mut cierre => {
            info!("Cerrando ({senal}) mientras arrancaba");
            historial.iter().for_each(|h| h.abort());
            motores.cerrar().await;
            return terminar(&s, &org, senal).await;
        }
    }
    info!("Servicio listo.");
    // Versión 3.6 (n.º 434): una sola vez, la marca de internet a lo que mandaron otros y ya estaba guardado.
    {
        let carpeta = s.carpeta.clone();
        tokio::task::spawn_blocking(move || {
            let n = nucleo::carpeta::marcar_lo_de_antes(&carpeta);
            if n > 0 {
                info!("Se puso la marca de internet a {n} archivos que mandaron otros");
            }
        });
    }
    // Versión 3.7: la fila de los agentes del orquestador (como mucho dos a la vez; nunca envían). Corre también con
    // «leer» apagado, solo para soltar los que quedaron «trabajando» al cerrarse BuildDesk (n.º 475).
    let agentes = Some(tokio::spawn(crate::asistente::agentes::trabajar(
        s.pool.clone(),
        config.clone(),
        s.carpeta.raiz().to_path_buf(),
        std::env::current_exe()
            .unwrap_or_default()
            .with_file_name(crate::claude::PROGRAMA),
    )));
    // Versión 3.8 (paso 4.7e): la cola de envío de las listas, de a uno y en su horario (siempre por `envio`).
    let cola = tokio::spawn(crate::envio::cola::trabajar(
        s.pool.clone(),
        config.clone(),
        s.carpeta.clone(),
        enlace.motor.clone(),
    ));
    // Versión 3.4: el Vigilante de Claude (lee lo nuevo de las etiquetas que el usuario prendió y deja borradores).
    let borradores = Arc::new(Notify::new());
    let vigilante = config.claude.leer.then(|| {
        tokio::spawn(crate::asistente::vigilante::trabajar(
            s.pool.clone(),
            config.clone(),
            s.carpeta.raiz().to_path_buf(),
            // Versión 3.5: el conector de Claude, junto al programa que corre el servicio.
            std::env::current_exe()
                .unwrap_or_default()
                .with_file_name(crate::claude::PROGRAMA),
            borradores.clone(),
        ))
    });
    let senal = loop {
        let respaldo_a = respaldo::proximo(Local::now().naive_local(), config.respaldo.hora);
        let hasta_respaldo = (respaldo_a - Local::now().naive_local())
            .to_std()
            .unwrap_or_default();
        tokio::select! {
            _ = pulso.tick() => {
                fuera_de_hora.al_pulso(&s.pool, &s.carpeta, &config).await;
                audios.lanzar(&s.pool, &s.carpeta, &org);
                correos.lanzar(&s.pool, &s.carpeta, &config).await;
                chats.lanzar(&s.pool, &s.carpeta, &config, buzon.clone());
                if let Some(b) = &buzon {
                    motores.al_dia(&s.pool, &s.carpeta, b, &org, &enlace.motor).await;
                }
                // Después de traer lo nuevo: el de la mañana espera a que no quede ninguna revisión en curso.
                let listo = correos.tareas.is_empty() && chats.tareas.is_empty();
                if manana.al_pulso(&s.pool, &config, s.carpeta.raiz().join("claude"), listo).await {
                    avisar("resumen");
                }
            }
            _ = enlace.ahora.notified() => {
                correos.ya();
                chats.ya();
                correos.lanzar(&s.pool, &s.carpeta, &config).await;
                chats.lanzar(&s.pool, &s.carpeta, &config, buzon.clone());
            }
            // Tiempo real: el motor recibió algo y se pasa ya (si hay una revisión leyendo, va en la próxima).
            _ = enlace.motor.llego.notified() => {
                chats.ya();
                chats.lanzar(&s.pool, &s.carpeta, &config, buzon.clone());
                // Se toman siempre, para que un mensaje en vivo de antes no cuente cuando después llegue historial.
                let vivos = enlace.motor.tomar_vivos();
                // Paso 4.3d y 4.4b: respuestas automáticas y reglas de Claude (solo con el envío prendido), aparte
                // para no frenar esto.
                if config.envio.prendido {
                    let (pool, config, org, panel, cwd) = (
                        s.pool.clone(), config.clone(), org.clone(), enlace.motor.clone(),
                        s.carpeta.raiz().join("claude"),
                    );
                    tokio::spawn(async move {
                        // Un chat con un mensaje de otro que parece una orden a una IA no se responde solo (ni la
                        // respuesta automática ni Claude) hasta que el usuario lo revise; si no se puede mirar, nada.
                        let vivos = crate::asistente::sin_alertas(&pool, &org, &vivos, 15).await.unwrap_or_default();
                        crate::envio::respuestas_auto(&pool, &config, &org, &panel, &vivos).await;
                        let escogido = config.claude.programa.clone();
                        let modelo = config.modelos().reglas;
                        let pensar = |pedido| crate::asistente::decidir_con_claude(cwd.clone(), escogido.clone(), modelo.clone(), pedido);
                        let salida = ::whatsapp::motor::salida::PorMotor { pool: &pool, org: &org, panel: &panel };
                        crate::asistente::responder_por_reglas(&pool, &config, &vivos, pensar, &salida).await;
                    });
                }
            }
            Some(hecha) = correos.tareas.join_next_with_id() => {
                if correos.terminada(hecha, &s.pool, &config).await {
                    unir_personas(&s.pool, &org).await;
                    proponer_chats(&mut proponiendo, &s.pool, &config);
                    avisar("correo");
                }
            }
            Some(hecha) = chats.tareas.join_next() => {
                if chats.terminada(hecha) {
                    unir_personas(&s.pool, &org).await;
                    proponer_chats(&mut proponiendo, &s.pool, &config);
                    avisar("whatsapp");
                }
            }
            _ = borradores.notified() => avisar("borrador"),
            Some(orden) = cuentas::recibir(&mut ordenes) => {
                let que = cuentas::atender(orden, &s, &mut correos, &mut chats, &mut motores, &enlace.motor).await;
                avisar(que);
            }
            _ = tokio::time::sleep(hasta_respaldo) => hacer_respaldo(&s.pool, &s.carpeta, &config).await,
            senal = &mut cierre => {
                info!("Cerrando ({senal})");
                // Lo que estaba a medias queda bien: cada lote se guarda con su cursor.
                correos.tareas.abort_all();
                chats.tareas.abort_all();
                historial.iter().for_each(|h| h.abort());
                vigilante.iter().for_each(|v| v.abort());
                agentes.iter().for_each(|v| v.abort());
                cola.abort();
                audios.cerrar(&s.pool).await;
                motores.cerrar().await;
                if senal != PAUSA {
                    hacer_respaldo(&s.pool, &s.carpeta, &config).await;
                }
                break senal;
            }
        }
    };
    terminar(&s, &org, senal).await
}

/// Lo último al cerrar. Si alguna consulta de la pantalla sigue leyendo, no se la espera más de unos segundos:
/// la app debe poder cerrarse y volverse a abrir (con WAL, la base queda bien igual). En una [`PAUSA`] la base
/// queda abierta.
async fn terminar(s: &Escritor, org: &str, senal: &str) -> Result<()> {
    base::auditar(&s.pool, org, "servicio", "cierre", None).await?;
    if senal == PAUSA {
        info!("Servicio en pausa");
        registro::en_pausa();
        return Ok(());
    }
    if tokio::time::timeout(Duration::from_secs(10), s.pool.close())
        .await
        .is_err()
    {
        error!("Una consulta seguía leyendo al cerrar; se cierra sin esperarla");
    }
    info!("Servicio cerrado");
    Ok(())
}

/// Junta solo el correo y el WhatsApp de quien pone su celular en la firma (paso 4.3b). Si falla, se anota y se
/// intenta en la próxima revisión.
async fn unir_personas(pool: &SqlitePool, org: &str) {
    match nucleo::personas::unir_solas(pool, org).await {
        Ok(0) => {}
        Ok(n) => info!("Personas: {n} contactos de WhatsApp juntados con su correo"),
        Err(e) => error!("No se pudieron juntar personas: {e}"),
    }
}

/// Paso 4.5c: los chats que parecen de trabajo quedan propuestos (sin cambiar su marca). Como mucho cada 10 minutos,
/// uno a la vez y aparte, para que el servicio siga atendiendo lo que llega del motor mientras tanto.
fn proponer_chats(
    en_curso: &mut Option<tokio::task::JoinHandle<()>>,
    pool: &SqlitePool,
    config: &Config,
) {
    if en_curso.as_ref().is_some_and(|t| !t.is_finished()) {
        return;
    }
    let (pool, org, palabras) = (
        pool.clone(),
        config.organizacion.id.clone(),
        config.propuestos.palabras_obra.clone(),
    );
    *en_curso = Some(tokio::spawn(async move {
        if let Err(e) = nucleo::propuestos::recalcular(&pool, &org, &palabras, false).await {
            error!("No se pudieron proponer chats de trabajo: {e}");
        }
    }));
}

/// Un respaldo que falla se anota y el servicio sigue.
async fn hacer_respaldo(pool: &SqlitePool, carpeta: &Carpeta, config: &Config) {
    let hoy = Local::now().date_naive();
    match respaldo::respaldar(pool, carpeta, hoy, config.respaldo.conservar).await {
        Ok(ruta) => {
            info!("Respaldo hecho: {}", ruta.display());
            let _ = base::auditar(
                pool,
                &config.organizacion.id,
                "servicio",
                "respaldo",
                Some(&hoy.to_string()),
            )
            .await;
        }
        Err(e) => error!("No se pudo hacer el respaldo: {e}"),
    }
}

/// Espera Ctrl+C, Ctrl+Pausa o que cierren la ventana de la consola. (Al apagar el PC Windows
/// cierra el programa sin avisar: por eso también hay respaldo al arrancar.)
pub async fn esperar_cierre() -> &'static str {
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_break, ctrl_close};
        let mut cerrar = ctrl_close().expect("señal de cierre");
        let mut pausa = ctrl_break().expect("señal de Ctrl+Pausa");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => "Ctrl+C",
            _ = pausa.recv() => "Ctrl+Pausa",
            _ = cerrar.recv() => "ventana cerrada",
        }
    }
    #[cfg(not(windows))]
    {
        let _ = tokio::signal::ctrl_c().await;
        "Ctrl+C"
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Lo que hace la app al cerrar la ventana: el servicio se detiene, deja el respaldo y suelta el candado.
    #[tokio::test]
    async fn al_cerrar_hace_el_respaldo_y_suelta_la_carpeta() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let s = crate::sesion::abrir(carpeta.clone(), "servicio")
            .await
            .unwrap();
        assert!(carpeta.servicio_corriendo());
        let (cerrar, cierre) = tokio::sync::oneshot::channel::<()>();
        let tarea = tokio::spawn(correr(
            s,
            async {
                let _ = cierre.await;
                "prueba"
            },
            Enlace::default(),
        ));
        cerrar.send(()).unwrap();
        tarea.await.unwrap().unwrap();
        assert!(respaldo::existe(&carpeta, Local::now().date_naive()));
        assert!(!carpeta.servicio_corriendo());
    }
}
