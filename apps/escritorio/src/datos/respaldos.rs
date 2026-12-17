//! Configuración → Respaldos (paso 4.4c): la lista de respaldos, recuperar uno y la copia a otro disco.

use std::path::Path;

use nucleo::respaldo::{self, Copia, Copiado, EstadoCopia};
use serde::Serialize;

use super::{Datos, R, texto};

/// Los respaldos guardados, del más nuevo al más viejo.
pub fn respaldos(d: &Datos) -> R<Vec<Copia>> {
    respaldo::lista(&d.carpeta).map_err(texto)
}

/// Pone ese respaldo en lugar de la base. Se llama con el servicio detenido (la base cerrada); la de hoy queda
/// aparte, en `respaldos\antes-de-recuperar-…`, por si acaso.
pub async fn recuperar_respaldo(d: &Datos, nombre: &str) -> R<String> {
    respaldo::recuperar(&d.carpeta, nombre)
        .await
        .map(|aparte| aparte.display().to_string())
        .map_err(texto)
}

/// Cómo le fue a «Borrar» un respaldo: borrado, o cuidado (`protegido`: `ultimo_completo` o `mas_reciente_sano`) y la
/// pantalla pregunta si se borra de todos modos.
#[derive(Debug, Serialize, PartialEq)]
pub struct Borrado {
    pub borrado: bool,
    pub protegido: Option<&'static str>,
}

/// «Borrar» un respaldo, para liberar espacio. El único completo y el más reciente sano solo con `aun_asi`
/// (hallazgo 19: el usuario lo confirma después de leer el aviso).
pub async fn borrar_respaldo(d: &Datos, nombre: &str, aun_asi: bool) -> R<Borrado> {
    match respaldo::borrar(&d.carpeta, nombre, aun_asi).await {
        Ok(()) => Ok(Borrado {
            borrado: true,
            protegido: None,
        }),
        Err(nucleo::Error::RespaldoProtegido { codigo, .. }) => Ok(Borrado {
            borrado: false,
            protegido: Some(codigo),
        }),
        Err(e) => Err(texto(e)),
    }
}

/// Cómo va la copia a otro disco (para Configuración y para el aviso de «Hoy»).
#[derive(Serialize)]
pub struct CopiaExterna {
    /// La carpeta escogida; vacía: sin copia.
    pub carpeta: String,
    #[serde(flatten)]
    pub estado: EstadoCopia,
}

pub fn copia_externa(d: &Datos) -> CopiaExterna {
    CopiaExterna {
        carpeta: d.config.respaldo.copia_externa.clone(),
        estado: respaldo::estado_copia(&d.carpeta),
    }
}

/// Botón «Copiar ahora»: a la carpeta escrita (que puede no estar guardada todavía en config.toml).
pub async fn copiar_ahora(d: &Datos, carpeta: &str) -> R<Copiado> {
    let carpeta = carpeta.trim();
    if carpeta.is_empty() {
        return Err("escriba primero la carpeta del otro disco o de la memoria USB".into());
    }
    respaldo::copiar_fuera(&d.pool, &d.carpeta, Path::new(carpeta))
        .await
        .map_err(texto)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    async fn datos(tmp: &Path) -> Datos {
        let carpeta = Carpeta::en(tmp).unwrap();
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
    async fn borrar_un_respaldo_desde_la_pantalla() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp.path().join("datos")).await;
        for dia in [12, 13] {
            let dia = chrono::NaiveDate::from_ymd_opt(2026, 12, dia).unwrap();
            respaldo::respaldar(&d.pool, &d.carpeta, dia, 14)
                .await
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let cuidado = |codigo| Borrado {
            borrado: false,
            protegido: Some(codigo),
        };
        assert_eq!(
            borrar_respaldo(&d, "2026-12-13", false).await.unwrap(),
            cuidado("mas_reciente_sano")
        );
        assert!(
            borrar_respaldo(&d, "2026-12-12", false)
                .await
                .unwrap()
                .borrado
        );
        assert_eq!(
            respaldos(&d)
                .unwrap()
                .iter()
                .map(|c| c.nombre.as_str())
                .collect::<Vec<_>>(),
            ["2026-12-13"]
        );
        assert_eq!(
            borrar_respaldo(&d, "2026-12-13", false).await.unwrap(),
            cuidado("ultimo_completo")
        );
        assert!(
            respaldos(&d).unwrap().len() == 1,
            "sin «aun así» no se borra"
        );
        // Hallazgo 19: con «aun así» (el usuario confirmó el aviso) se borra.
        assert!(
            borrar_respaldo(&d, "2026-12-13", true)
                .await
                .unwrap()
                .borrado
        );
        assert!(respaldos(&d).unwrap().is_empty());
        assert!(borrar_respaldo(&d, "no-existe", true).await.is_err());
    }

    #[tokio::test]
    async fn lista_recupera_y_copia_afuera() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp.path().join("datos")).await;
        assert!(respaldos(&d).unwrap().is_empty());
        let dia = chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        respaldo::respaldar(&d.pool, &d.carpeta, dia, 14)
            .await
            .unwrap();
        let lista = respaldos(&d).unwrap();
        assert_eq!(lista.len(), 1);
        assert!(lista[0].completo && lista[0].con_config);
        // Recuperar es con la base cerrada (el servicio detenido).
        d.pool.close().await;
        let aparte = recuperar_respaldo(&d, &lista[0].nombre).await.unwrap();
        assert!(Path::new(&aparte).ends_with("tablero.db") && Path::new(&aparte).exists());
        assert!(recuperar_respaldo(&d, "no-existe").await.is_err());

        let d = datos(&tmp.path().join("datos")).await;
        assert!(copiar_ahora(&d, " ").await.is_err());
        let usb = tmp.path().join("usb");
        std::fs::create_dir(&usb).unwrap();
        copiar_ahora(&d, usb.to_str().unwrap()).await.unwrap();
        assert!(usb.join("BuildDesk").join("tablero.db").exists());
        assert!(copia_externa(&d).estado.ultima.is_some());
        // Un disco que no está: no falla en silencio, queda anotado para «Hoy».
        let falta = tmp.path().join("no-esta").join("Copias");
        assert!(copiar_ahora(&d, falta.to_str().unwrap()).await.is_err());
        assert!(
            copia_externa(&d)
                .estado
                .error
                .unwrap()
                .contains("no está conectado")
        );
    }
}
