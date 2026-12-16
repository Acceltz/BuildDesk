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
use tokio::task::{AbortHandle, Id, JoinError, JoinSet};
use tokio::time::Instant;
use tracing::error;

#[derive(Default)]
pub struct Turnos {
    proxima: HashMap<String, Instant>,
    /// Tarea → cuenta: si una tarea se cae (pánico), se sabe de qué cuenta era.
    en_curso: HashMap<Id, String>,
    /// Para cortar la lectura de una cuenta que se va a borrar.
    cortar: HashMap<Id, AbortHandle>,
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
            self.cortar.insert(tarea.id(), tarea);
        }
    }

    /// Corta la lectura de una cuenta (si está leyendo) y espera a que termine, antes de borrarla. Las otras cuentas
    /// siguen; si alguna termina mientras tanto, se anota como siempre.
    pub async fn parar(&mut self, cuenta_id: &str, pool: &SqlitePool, config: &Config) {
        let suyas: Vec<Id> = self
            .en_curso
            .iter()
            .filter(|(_, c)| *c == cuenta_id)
            .map(|(id, _)| *id)
            .collect();
        for id in &suyas {
            if let Some(h) = self.cortar.get(id) {
                h.abort();
            }
        }
        while suyas.iter().any(|id| self.en_curso.contains_key(id)) {
            let Some(hecha) = self.tareas.join_next_with_id().await else {
                break;
            };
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
        self.cortar.remove(&id);
        let Some(cuenta_id) = self.en_curso.remove(&id) else {
            return false;
        };
        if let Some(e) = caida.filter(|e| !e.is_cancelled()) {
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
