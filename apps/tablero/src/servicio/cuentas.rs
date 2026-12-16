//! Versión 3.1: borrar una cuenta de correo, un número de WhatsApp o todo WhatsApp **sin reiniciar la app**. La
//! pantalla le pide al servicio que corre ([`Ordenes::borrar`]); el servicio para lo que se pisaría con el borrado
//! (las lecturas de correo de todas las cuentas, porque los adjuntos iguales se comparten; o la revisión de WhatsApp
//! y el motor de ese número), borra con `crate::borrar` y sigue. Lo cortado vuelve a empezar en la próxima vuelta
//! (cada lote se guarda con su cursor); los otros números de WhatsApp no se detienen.

use std::time::Duration;

use tokio::sync::{mpsc, oneshot};
use tracing::{error, info};
use whatsapp::motor::Panel;

use super::{correo, whatsapp as wa};
use crate::borrar::{self, Cuanto, Entera};
use crate::sesion::Escritor;

/// Un pedido de la pantalla al servicio.
pub struct Orden {
    que: Entera,
    confirmacion: String,
    responder: oneshot::Sender<Result<Cuanto, String>>,
}

/// Por donde la pantalla le pide cosas al servicio que corre.
#[derive(Clone)]
pub struct Ordenes(mpsc::Sender<Orden>);

impl Ordenes {
    /// El que pide y el que escucha (va en `Enlace::ordenes`).
    pub fn nuevas() -> (Ordenes, mpsc::Receiver<Orden>) {
        let (tx, rx) = mpsc::channel(4);
        (Ordenes(tx), rx)
    }

    /// Le pide al servicio que borre y espera lo que borró. `None`: el servicio no está andando (se cayó o se está
    /// cerrando) y no recibió el pedido; quien llama puede borrar directo, porque nadie más escribe.
    pub async fn borrar(
        &self,
        que: Entera,
        confirmacion: String,
    ) -> Option<Result<Cuanto, String>> {
        let (responder, respuesta) = oneshot::channel();
        self.0
            .send(Orden {
                que,
                confirmacion,
                responder,
            })
            .await
            .ok()?;
        Some(respuesta.await.unwrap_or_else(|_| {
            Err(
                "el Tablero se cerró mientras borraba; ábralo otra vez y mire si quedó borrado"
                    .into(),
            )
        }))
    }
}

/// Espera la próxima orden (si no hay por donde llegar, nunca).
pub(super) async fn recibir(ordenes: &mut Option<mpsc::Receiver<Orden>>) -> Option<Orden> {
    match ordenes {
        Some(r) => r.recv().await,
        None => std::future::pending().await,
    }
}

/// Atiende una orden dentro del servicio: para lo de esa cuenta, borra y responde. Devuelve qué hay que poner al
/// día en la pantalla («correo» o «whatsapp»).
pub(super) async fn atender(
    o: Orden,
    s: &Escritor,
    correos: &mut correo::Turnos,
    chats: &mut wa::Turnos,
    motores: &mut wa::Motores,
    panel: &Panel,
) -> &'static str {
    let org = s.org().to_string();
    match &o.que {
        // Todas las lecturas de correo, no solo las de esa cuenta (los adjuntos iguales se comparten).
        Entera::CuentaCorreo(_) => correos.parar(&s.pool, &s.config).await,
        Entera::Numero { id, .. } => {
            chats.parar().await;
            motores.parar(Some(id), panel).await;
        }
        Entera::TodoWhatsapp => {
            chats.parar().await;
            motores.parar(None, panel).await;
        }
    }
    let r = borrar::hacer(
        &s.pool,
        &s.carpeta,
        &org,
        o.que.que(),
        Some(&o.confirmacion),
    )
    .await
    .map_err(|e| format!("{e:#}"));
    match &r {
        Ok(_) => {
            info!("Borrado sin detener el servicio");
            if let Entera::CuentaCorreo(id) = &o.que {
                correos.olvidar(id);
            }
            // La sesión de un motor recién cerrado puede seguir abierta un momento (Windows no deja borrarla): se
            // insiste unos segundos; si no, queda apuntada para la próxima vez que arranque el servicio.
            for _ in 0..10 {
                match borrar::borrar_archivos(&s.pool, &s.carpeta, &org).await {
                    Ok((_, 0)) => break,
                    Ok(_) => tokio::time::sleep(Duration::from_millis(300)).await,
                    Err(e) => {
                        error!("No se pudieron borrar archivos de lo borrado: {e:#}");
                        break;
                    }
                }
            }
        }
        Err(e) => error!("No se pudo borrar: {e}"),
    }
    let _ = o.responder.send(r);
    if o.que.es_whatsapp() {
        "whatsapp"
    } else {
        "correo"
    }
}
