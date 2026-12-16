//! «Traer 1 año más de historial» en un chat (paso 4.6b). El trabajo lo hace el servicio
//! (`whatsapp::motor::historial`); aquí, lo que pide la pantalla: empezar (o sumar otro año), ver cómo va y detener.

use whatsapp::motor::Panel;
use whatsapp::motor::historial::{self, Vista};

use super::{Datos, R, texto};

/// Cómo va el historial pedido de un chat (`None`: nunca se pidió).
pub async fn historial_anio(d: &Datos, chat_id: &str) -> R<Option<Vista>> {
    historial::ver(&d.pool, d.org(), chat_id)
        .await
        .map_err(texto)
}

/// El botón. Con el motor apagado o el número sin conectar lo dice y no deja nada.
pub async fn traer_anio(d: &Datos, panel: &Panel, chat_id: &str) -> R<Vista> {
    if !d.config.whatsapp.motor {
        return Err(
            "para traer historial hay que prender el motor propio de WhatsApp en Configuración → WhatsApp"
                .into(),
        );
    }
    historial::empezar(&d.pool, d.org(), panel, chat_id)
        .await
        .map_err(texto)
}

/// «Detener»: lo que ya llegó se queda.
pub async fn detener_anio(d: &Datos, chat_id: &str) -> R<()> {
    historial::detener(&d.pool, d.org(), chat_id)
        .await
        .map(drop)
        .map_err(texto)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    async fn datos(tmp: &std::path::Path, motor: bool) -> Datos {
        let carpeta = Carpeta::en(tmp).unwrap();
        let mut config = Config::de_fabrica();
        config.whatsapp.motor = motor;
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        let org = config.organizacion.id.clone();
        for q in [
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
             VALUES ('w1', ?1, '573000000001@s.whatsapp.net', 'Ana', 0, 'trabajo', '2026-01-01')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m1', ?1, 'w1', 'ABC', '573000000001', 0, '2026-06-01T12:00:00Z', 'hola', 'texto', '2026-06-01')",
        ] {
            sqlx::query(q).bind(&org).execute(&pool).await.unwrap();
        }
        Datos {
            carpeta,
            config,
            pool,
        }
    }

    #[tokio::test]
    async fn sin_motor_el_boton_lo_dice_y_no_deja_nada() {
        let tmp = tempfile::tempdir().unwrap();
        let panel = Panel::default();
        // Motor apagado.
        let d = datos(tmp.path(), false).await;
        let e = traer_anio(&d, &panel, "w1").await.unwrap_err();
        assert!(e.contains("prender el motor"), "{e}");
        // Motor prendido pero ningún número conectado.
        let d = Datos {
            config: {
                let mut c = d.config.clone();
                c.whatsapp.motor = true;
                c
            },
            ..d
        };
        let e = traer_anio(&d, &panel, "w1").await.unwrap_err();
        assert!(e.contains("no está conectado"), "{e}");
        assert_eq!(historial_anio(&d, "w1").await.unwrap(), None);
        detener_anio(&d, "w1").await.unwrap();
        d.pool.close().await;
    }

    #[tokio::test]
    async fn se_ve_como_va_y_se_puede_detener() {
        let tmp = tempfile::tempdir().unwrap();
        let d = datos(tmp.path(), true).await;
        // Como lo deja el botón con el número conectado (en las pruebas nunca se conecta).
        sqlx::query(
            "INSERT INTO wa_historial_pedidos (chat_id, organizacion_id, hasta, estado, tandas, pedido_en, creado,
                 actualizado)
             VALUES ('w1', ?, '2025-06-01T12:00:00Z', 'trayendo', 2, '2026-12-16T10:00:00Z', 'x', 'x')",
        )
        .bind(d.org())
        .execute(&d.pool)
        .await
        .unwrap();
        let v = historial_anio(&d, "w1").await.unwrap().unwrap();
        assert_eq!(
            (v.estado.as_str(), v.tandas, v.esperando, v.llego.as_deref()),
            ("trayendo", 2, true, Some("2026-06-01T12:00:00Z"))
        );
        detener_anio(&d, "w1").await.unwrap();
        let v = historial_anio(&d, "w1").await.unwrap().unwrap();
        assert_eq!((v.estado.as_str(), v.esperando), ("detenido", false));
        d.pool.close().await;
    }
}
