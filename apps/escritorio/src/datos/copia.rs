//! Versión 3.1, Configuración → Exportar: «Exportar todo (copia completa)» y «Cargar una copia completa». Lo que
//! hacen está en `tablero::copia`; aquí va lo que pide la pantalla (y el avance, que consulta cada medio segundo).

use std::path::Path;
use std::sync::{Arc, LazyLock};

use tablero::copia::{self, Avance, Exportada, Vista, VistaAvance};

use super::{Datos, R};

/// El avance de la copia que se está haciendo (una a la vez).
static AVANCE: LazyLock<Arc<Avance>> = LazyLock::new(|| Arc::new(Avance::default()));

pub fn avance() -> VistaAvance {
    AVANCE.vista()
}

/// Se cierra el Tablero: la copia que se está haciendo se deja sin terminar (y sin el archivo a medias).
pub fn cancelar() {
    AVANCE.cancelar();
}

/// Las pruebas que exportan o cancelan van de a una (el avance es uno solo para todo el programa).
#[cfg(test)]
pub static UNA_COPIA: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// El nombre que se propone al guardar: «BuildDesk AAAA-MM-DD.builddesk».
pub fn nombre_sugerido() -> String {
    format!(
        "BuildDesk {}.{}",
        chrono::Local::now().format("%Y-%m-%d"),
        copia::EXTENSION
    )
}

/// «Exportar todo (copia completa)». `quieto` pone el servicio en pausa (lo llama la copia cuando ya copió los archivos).
pub async fn exportar<F, Fut>(d: &Datos, destino: &str, quieto: F) -> R<Exportada>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = ()>,
{
    copia::exportar(
        &d.carpeta,
        Path::new(destino.trim()),
        AVANCE.clone(),
        quieto,
    )
    .await
    .map_err(|e| format!("{e:#}"))
}

/// Qué trae la copia escogida (sin cambiar nada).
pub fn revisar(ruta: &str) -> R<Vista> {
    copia::revisar(Path::new(ruta.trim())).map_err(|e| format!("{e:#}"))
}

/// Arma la copia al lado de los datos (sin tocar nada); se pone al volver a abrir el Tablero.
pub async fn preparar(d: &Datos, ruta: &str) -> R<Vista> {
    copia::preparar_carga(&d.carpeta, Path::new(ruta.trim()), AVANCE.clone())
        .await
        .map_err(|e| format!("{e:#}"))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    async fn datos(raiz: &Path) -> Datos {
        let carpeta = Carpeta::en(raiz).unwrap();
        let config = Config::de_fabrica();
        config.guardar(&carpeta.config()).unwrap();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        Datos {
            carpeta,
            config,
            pool,
        }
    }

    #[tokio::test]
    async fn exportar_revisar_y_preparar_desde_la_pantalla() {
        let _una = UNA_COPIA.lock().await;
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp.path().join("pc1")).await;
        assert!(nombre_sugerido().starts_with("BuildDesk "));
        assert!(nombre_sugerido().ends_with(".builddesk"));
        // Sin escoger dónde: no se hace nada.
        assert!(exportar(&d, "", || async {}).await.is_err());
        let destino = tmp.path().join("BuildDesk prueba.builddesk");
        let pool = d.pool.clone();
        let hecha = exportar(&d, destino.to_str().unwrap(), || async move {
            pool.close().await
        })
        .await
        .unwrap();
        assert!(hecha.tamano > 0 && avance().hecho > 0);
        let v = revisar(&hecha.archivo).unwrap();
        assert!(v.problema.is_none() && v.manifiesto.sesiones == 0);
        assert!(revisar(tmp.path().join("no-hay.builddesk").to_str().unwrap()).is_err());

        let otra = datos(&tmp.path().join("pc2")).await;
        preparar(&otra, &hecha.archivo).await.unwrap();
        // Una segunda vez, mientras la primera espera a que se abra de nuevo el Tablero, no.
        assert!(preparar(&otra, &hecha.archivo).await.is_err());
    }
}
