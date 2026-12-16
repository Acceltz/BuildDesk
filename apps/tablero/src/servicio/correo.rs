//! Turnos del correo: cada cuenta cada pocos minutos, varias a la vez. Una que falla no detiene las
//! demás y se reintenta con espera creciente; una revisión que se cae no deja la cuenta trabada.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::Local;
use correo::cuentas;
use correo::sincronizar::{Entorno, abrir, espera, revisar};
use nucleo::base::SqlitePool;
use nucleo::carpeta::Carpeta;
use nucleo::config::Config;
use tokio::task::{Id, JoinError, JoinSet};
use tokio::time::Instant;
use tracing::error;

#[derive(Default)]
pub struct Turnos {
    proxima: HashMap<String, Instant>,
    /// Tarea → cuenta: si una tarea se cae (pánico), se sabe de qué cuenta era.
    en_curso: HashMap<Id, String>,
    pub tareas: JoinSet<bool>,
}

impl Turnos {
    /// Arranca la revisión de las cuentas a las que les toca, sin pasar del máximo a la vez.
    pub async fn lanzar(&mut self, pool: &SqlitePool, carpeta: &Carpeta, config: &Arc<Config>) {
        let org = config.organizacion.id.clone();
        let lista = match cuentas::lista(pool, &org).await {
            Ok(l) => l,
            Err(e) => {
                error!("no se pudieron leer las cuentas: {e}");
                return;
            }
        };
        let ahora = Instant::now();
        for cuenta in lista.into_iter().filter(|c| c.estado != "pausada") {
            if self.en_curso.len() >= config.correo.cuentas_a_la_vez {
                break;
            }
            let ocupada = self.en_curso.values().any(|id| *id == cuenta.id);
            if ocupada || self.proxima.get(&cuenta.id).is_some_and(|t| *t > ahora) {
                continue;
            }
            let cuenta_id = cuenta.id.clone();
            let (pool, carpeta, config, org) =
                (pool.clone(), carpeta.clone(), config.clone(), org.clone());
            let tarea = self.tareas.spawn(async move {
                match Entorno::cargar(&pool, &carpeta, &org, &config.correo).await {
                    Ok(e) => {
                        let buzon = abrir(&cuenta, &carpeta, &config.correo);
                        revisar(&e, &cuenta, buzon, Local::now().date_naive())
                            .await
                            .is_ok()
                    }
                    Err(e) => {
                        error!("{}: {e}", cuenta.direccion);
                        false
                    }
                }
            });
            self.en_curso.insert(tarea.id(), cuenta_id);
        }
    }

    /// Corta la lectura de **todas** las cuentas y espera a que terminen, antes de borrar una. No basta con la de esa
    /// cuenta: un adjunto igual se guarda una sola vez (por su huella) y otra cuenta que estuviera leyendo podría
    /// apuntar al archivo que se está borrando. Las cortadas vuelven a leer en la próxima vuelta (cada lote se
    /// guarda con su cursor).
    pub async fn parar(&mut self, pool: &SqlitePool, config: &Config) {
        self.tareas.abort_all();
        while let Some(hecha) = self.tareas.join_next_with_id().await {
            self.terminada(hecha, pool, config).await;
        }
    }

    /// Una cuenta borrada: ya no tiene turno.
    pub fn olvidar(&mut self, cuenta_id: &str) {
        self.proxima.remove(cuenta_id);
    }

    /// «Traer ahora»: a todas las cuentas les toca ya (las que están leyendo siguen en lo suyo).
    pub fn ya(&mut self) {
        self.proxima.clear();
    }

    /// Una revisión terminó (bien, mal o caída): cuándo le toca otra vez. Devuelve si terminó bien.
    pub async fn terminada(
        &mut self,
        hecha: Result<(Id, bool), JoinError>,
        pool: &SqlitePool,
        config: &Config,
    ) -> bool {
        let (id, bien, caida) = match hecha {
            Ok((id, bien)) => (id, bien, None),
            Err(e) => (e.id(), false, Some(e)),
        };
        let Some(cuenta_id) = self.en_curso.remove(&id) else {
            return false;
        };
        if caida.as_ref().is_some_and(JoinError::is_cancelled) {
            // Se cortó para borrar una cuenta: le toca otra vez en la próxima vuelta.
            self.proxima.remove(&cuenta_id);
            return false;
        }
        if let Some(e) = caida {
            error!("la revisión de una cuenta se cayó: {e}");
            let _ =
                cuentas::marcar_error(pool, &cuenta_id, "falla interna al leer la cuenta").await;
        }
        let errores = if bien {
            0
        } else {
            cuentas::lista(pool, &config.organizacion.id)
                .await
                .ok()
                .and_then(|l| l.into_iter().find(|c| c.id == cuenta_id))
                .map_or(1, |c| c.errores_seguidos)
        };
        self.proxima.insert(
            cuenta_id,
            Instant::now() + espera(errores, config.correo.minutos_entre_revisiones),
        );
        bien
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Borrar una cuenta corta la lectura de todas (los adjuntos iguales se comparten entre cuentas) y espera a que
    /// paren; las cortadas leen otra vez en la próxima vuelta, sin contar un error.
    #[tokio::test]
    async fn parar_corta_todas_las_cuentas_y_vuelven_en_la_proxima_vuelta() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let pool = nucleo::base::abrir(&carpeta.base()).await.unwrap();
        let config = Config::de_fabrica();
        let mut t = Turnos::default();
        for cuenta in ["cuenta-a", "cuenta-b"] {
            let tarea = t.tareas.spawn(std::future::pending::<bool>());
            t.en_curso.insert(tarea.id(), cuenta.to_string());
            t.proxima.insert(
                cuenta.to_string(),
                Instant::now() + std::time::Duration::from_secs(3600),
            );
        }
        t.parar(&pool, &config).await;
        assert!(t.tareas.is_empty() && t.en_curso.is_empty());
        assert!(
            t.proxima.is_empty(),
            "las dos leen otra vez en la próxima vuelta"
        );
        pool.close().await;
    }
}
