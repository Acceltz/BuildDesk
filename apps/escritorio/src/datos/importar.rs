//! WhatsApp → «Importar chat exportado» (paso 4.6c): el usuario suelta en la ventana (o escoge) el .txt o .zip que
//! exportó del celular; la pantalla muestra qué trae, él escoge el chat, su número y cuál autor es él, y se importa
//! sin repetir lo que ya estaba. Todo el trabajo está en `whatsapp::importar`.

use std::path::Path;

use whatsapp::exportado::Orden;
use whatsapp::importar::{self, Hecho, Pedido, Vista};
use whatsapp::sincronizar::Destino;

use super::{Datos, R, texto};

fn destino(d: &Datos) -> Destino<'_> {
    Destino {
        pool: &d.pool,
        datos: &d.carpeta,
        org: d.org(),
    }
}

/// Lo que trae el archivo, sin guardar nada.
pub async fn revisar_exportado(d: &Datos, ruta: &str, orden: Option<Orden>) -> R<Vista> {
    let ruta = ruta.trim();
    if ruta.is_empty() {
        return Err("escoja el archivo que exportó de WhatsApp (.txt o .zip)".into());
    }
    importar::revisar(&destino(d), Path::new(ruta), orden)
        .await
        .map_err(texto)
}

/// Importa con lo que escogió el usuario. La hora del celular se toma como la de este PC (si no coincide con lo que
/// ya estaba, se corrige sola).
pub async fn importar_exportado(d: &Datos, pedido: Pedido) -> R<Hecho> {
    importar::importar(&destino(d), &pedido, &chrono::Local)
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
    async fn revisa_importa_y_se_ve_en_la_lista_de_chats() {
        let tmp = tempfile::tempdir().unwrap();
        let d = datos(&tmp.path().join("datos")).await;
        assert!(revisar_exportado(&d, " ", None).await.is_err());
        let ruta = tmp.path().join("Chat de WhatsApp con Maestro de obra.txt");
        std::fs::write(
            &ruta,
            "05/05/26, 07:00 - Maestro de obra: Llegó la mezcladora\n05/05/26, 07:02 - Yo: Bien\n",
        )
        .unwrap();
        let ruta = ruta.display().to_string();
        let v = revisar_exportado(&d, &ruta, None).await.unwrap();
        assert_eq!(
            (v.mensajes, v.orden_dudoso),
            (2, true),
            "05/05: no se sabe si es día/mes"
        );
        assert_eq!(v.yo.as_deref(), Some("Yo"));
        let h = importar_exportado(
            &d,
            Pedido {
                ruta: ruta.clone(),
                orden: Some(Orden::DiaMes),
                yo: v.yo,
                ..Pedido::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(h.resumen.nuevos, 2);
        let chats = super::super::chats(&d, None, None).await.unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(
            (chats[0].nombre.as_deref(), chats[0].mensajes),
            (Some("Maestro de obra"), 2)
        );
        let m = super::super::mensajes(&d, &h.chat_id, None).await.unwrap();
        assert_eq!(m.len(), 2);
        assert!(m[1].mio);
        // Un chat que no existe.
        let otra = Pedido {
            ruta,
            chat_id: Some("no-existe".into()),
            ..Pedido::default()
        };
        assert!(importar_exportado(&d, otra).await.is_err());
    }
}
