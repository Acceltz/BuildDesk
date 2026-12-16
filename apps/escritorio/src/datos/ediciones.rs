//! Ediciones y borrados «para todos» que llegan por WhatsApp (paso 4.6e, primera parte). El chat muestra el texto
//! nuevo con «editado» (tocándolo se ven todas las versiones) o «eliminado» con lo que decía.

use whatsapp::ediciones::{self, Version};

use super::{Datos, R, texto};

/// Las versiones de un mensaje, de la primera a la que se ve ahora.
pub async fn versiones_mensaje(d: &Datos, mensaje_id: &str) -> R<Vec<Version>> {
    ediciones::versiones(&d.pool, d.org(), mensaje_id)
        .await
        .map_err(texto)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use chrono::{DateTime, Utc};
    use ediciones::{Cambio, Tipo};
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;
    use whatsapp::chats;

    fn a_las(t: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(t).unwrap().to_utc()
    }

    #[tokio::test]
    async fn el_chat_muestra_editado_eliminado_y_reacciones_y_las_versiones_se_ven() {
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
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
             VALUES ('c', ?1, '570000000001@s.whatsapp.net', 'Residente', 0, 'trabajo', '2026-12-14');
             INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m1', ?1, 'c', 'A1', '570000000001', 0, '2026-12-14T10:00:00Z', 'Fundimos el lunes', 'texto', 'x'),
                    ('m2', ?1, 'c', 'A2', '570000000001', 0, '2026-12-14T10:01:00Z', 'Mándeme el acta', 'texto', 'x')",
        )
        .bind(d.org())
        .execute(&d.pool)
        .await
        .unwrap();
        let cambio =
            |id: &str, mensaje: &str, tipo, texto: &str, autor: &str, fecha: &str| Cambio {
                chat: "570000000001@s.whatsapp.net".into(),
                id: id.into(),
                mensaje: mensaje.into(),
                tipo,
                texto: texto.into(),
                autor: autor.into(),
                autor_alterno: None,
                mio: false,
                fecha: a_las(fecha),
            };
        let cambios = [
            cambio(
                "E1",
                "A1",
                Tipo::Editado,
                "Fundimos el martes",
                "570000000001",
                "2026-12-14T10:05:00Z",
            ),
            cambio(
                "B1",
                "A2",
                Tipo::Eliminado,
                "",
                "570000000001",
                "2026-12-14T10:06:00Z",
            ),
            cambio(
                "R1",
                "A1",
                Tipo::Reaccion,
                "👍",
                "570000000001",
                "2026-12-14T10:07:00Z",
            ),
        ];
        ediciones::anotar(&d.pool, d.org(), None, &cambios)
            .await
            .unwrap();
        ediciones::aplicar(&d.pool, d.org()).await.unwrap();

        let lista = chats::mensajes(&d.pool, "c", None, 50).await.unwrap();
        assert_eq!(lista[0].texto, "Fundimos el martes");
        assert_eq!(lista[0].editado.as_deref(), Some("2026-12-14T10:05:00Z"));
        assert_eq!(lista[0].reacciones.as_deref(), Some("👍"));
        assert_eq!(lista[1].texto, "Mándeme el acta", "lo borrado se conserva");
        assert_eq!(lista[1].eliminado.as_deref(), Some("2026-12-14T10:06:00Z"));

        let v = versiones_mensaje(&d, "m1").await.unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(
            (v[0].texto.as_str(), v[0].actual),
            ("Fundimos el lunes", false)
        );
        assert_eq!(
            (v[1].texto.as_str(), v[1].actual),
            ("Fundimos el martes", true)
        );
        assert_eq!(versiones_mensaje(&d, "m2").await.unwrap().len(), 1);
        assert!(versiones_mensaje(&d, "no-existe").await.is_err());
    }
}
