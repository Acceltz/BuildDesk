//! Respaldos del servicio fuera de su hora: el diario que se pasó (el PC estaba suspendido a las 2 a. m.) y la copia
//! semanal a otro disco o memoria USB (paso 4.4c). Lo de cada pulso; el diario a su hora sigue en el servicio.

use std::path::PathBuf;
use std::time::Duration;

use chrono::Local;
use nucleo::base::SqlitePool;
use nucleo::carpeta::Carpeta;
use nucleo::config::Config;
use nucleo::respaldo;
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tracing::{info, warn};

/// Un respaldo o una copia que falló se vuelve a intentar después de esto, no en cada pulso.
const REINTENTO: Duration = Duration::from_secs(60 * 60);

#[derive(Default)]
pub struct Turno {
    diario: Option<Instant>,
    copia: Option<Instant>,
    copiando: Option<JoinHandle<()>>,
}

impl Turno {
    /// En cada pulso: el diario atrasado y, si toca, la copia semanal (aparte, para no frenar el servicio).
    pub async fn al_pulso(&mut self, pool: &SqlitePool, carpeta: &Carpeta, config: &Config) {
        let ahora = Local::now().naive_local();
        let espero = |t: Option<Instant>| t.is_some_and(|t| t.elapsed() < REINTENTO);
        if respaldo::atrasado(carpeta, ahora, config.respaldo.hora) && !espero(self.diario) {
            self.diario = Some(Instant::now());
            info!(
                "El respaldo diario no se hizo a su hora (el PC estaba apagado o suspendido): se hace ahora"
            );
            super::hacer_respaldo(pool, carpeta, config).await;
        }
        let destino = config.respaldo.copia_externa.trim();
        if destino.is_empty()
            || self.copiando.as_ref().is_some_and(|t| !t.is_finished())
            || espero(self.copia)
            || !respaldo::toca_copia(carpeta, ahora)
        {
            return;
        }
        self.copia = Some(Instant::now());
        let (pool, carpeta, destino) = (pool.clone(), carpeta.clone(), PathBuf::from(destino));
        self.copiando = Some(tokio::spawn(async move {
            match respaldo::copiar_fuera(&pool, &carpeta, &destino).await {
                Ok(c) => info!(
                    "Copia semanal en {}: {} archivos nuevos",
                    destino.display(),
                    c.nuevos
                ),
                Err(e) => warn!("No se pudo hacer la copia semanal: {e}"),
            }
        }));
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;

    /// El diario que se pasó se hace en el primer pulso (y una sola vez), y la copia semanal sale sola.
    #[tokio::test]
    async fn el_respaldo_atrasado_y_la_copia_se_hacen_en_el_pulso() {
        let tmp = tempfile::tempdir().unwrap();
        let carpeta = Carpeta::en(tmp.path().join("datos")).unwrap();
        let mut config = Config::de_fabrica();
        config.respaldo.hora = 0; // a esta hora de hoy ya debió hacerse
        let usb = tmp.path().join("usb");
        std::fs::create_dir(&usb).unwrap();
        config.respaldo.copia_externa = usb.display().to_string();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        let mut turno = Turno::default();
        turno.al_pulso(&pool, &carpeta, &config).await;
        assert!(respaldo::existe(&carpeta, Local::now().date_naive()));
        turno.copiando.take().unwrap().await.unwrap();
        assert!(usb.join("Tablero").join("tablero.db").exists());
        // El pulso siguiente no repite nada.
        turno.al_pulso(&pool, &carpeta, &config).await;
        assert!(turno.copiando.is_none());
    }
}
