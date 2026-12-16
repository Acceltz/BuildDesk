//! Paso 4.5h: el aviso de «Hoy» de lo que se trajo del conector viejo de WhatsApp, hasta que el usuario toque
//! «Entendido»; o, mientras no se haya podido traer, que no se pudo. shortcut: se borra junto con
//! `whatsapp::conector_viejo` (después del piloto).

use serde::Serialize;
use whatsapp::conector_viejo::{self, Hecho};

use super::{Datos, R, texto};

/// Lo que dice «Hoy» del conector viejo.
#[derive(Debug, Serialize, PartialEq)]
#[serde(tag = "estado", rename_all = "snake_case")]
pub enum Aviso {
    /// Se trajo (lo que se trajo).
    Traido(Hecho),
    /// Se intentó y no se pudo; se intenta otra vez al abrir el Tablero (sin detalles: están en el registro).
    Fallo,
}

/// Lo que se trajo, si todavía no vio el aviso; o que no se pudo, si falló y todavía no sale bien.
pub fn aviso(d: &Datos) -> Option<Aviso> {
    let raiz = d.carpeta.raiz();
    match conector_viejo::hecho(raiz) {
        Some(h) => (!h.aviso_visto).then_some(Aviso::Traido(h)),
        None => conector_viejo::intento(raiz)
            .filter(|i| i.fallo.is_some())
            .map(|_| Aviso::Fallo),
    }
}

/// «Entendido»: el aviso no vuelve a salir.
pub fn visto(d: &Datos) -> R<()> {
    conector_viejo::aviso_visto(d.carpeta.raiz()).map_err(texto)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    #[tokio::test]
    async fn el_aviso_sale_una_vez_hasta_entendido() {
        let tmp = tempfile::tempdir().unwrap();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let config = Config::de_fabrica();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        let d = Datos {
            carpeta,
            config,
            pool,
        };
        // Sin traer nada, no hay aviso (y «Entendido» no rompe nada).
        assert!(aviso(&d).is_none());
        visto(&d).unwrap();
        let whatsapp = d.carpeta.raiz().join("whatsapp");
        std::fs::create_dir_all(&whatsapp).unwrap();
        // Un intento en curso (cortado al cerrar) no avisa nada; uno que falló sí, y «Entendido» no lo quita.
        let intento = whatsapp.join("conector-viejo-intento.toml");
        std::fs::write(&intento, "tope = 4\n").unwrap();
        assert!(aviso(&d).is_none());
        std::fs::write(&intento, "tope = 4\nfallo = '2026-12-16T10:00:05Z'\n").unwrap();
        assert_eq!(aviso(&d), Some(Aviso::Fallo));
        visto(&d).unwrap();
        assert_eq!(aviso(&d), Some(Aviso::Fallo), "sigue hasta que salga bien");
        let marca = whatsapp.join("conector-viejo.toml");
        std::fs::write(
            &marca,
            "carpeta = 'C:\\conector\\store'\nfecha = '2026-12-16T10:00:00Z'\nmensajes = 3\narchivos = 1\n\
             chats_saltados = 0\n",
        )
        .unwrap();
        let Some(Aviso::Traido(h)) = aviso(&d) else {
            panic!("salió bien: lo que se trajo")
        };
        assert_eq!((h.mensajes, h.archivos), (3, 1));
        visto(&d).unwrap();
        assert!(aviso(&d).is_none(), "una vez visto, no vuelve");
        // La marca sigue (es la que dice que ya se trajo).
        assert!(conector_viejo::hecho(d.carpeta.raiz()).is_some());
    }
}
