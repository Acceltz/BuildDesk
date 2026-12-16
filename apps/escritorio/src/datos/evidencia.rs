//! Paso 4.7a: «Sacar PDF» de un chat de trabajo (todo o entre dos fechas). Lo arma `tablero::evidencia`; aquí solo
//! se leen las fechas que escribió el usuario.

use chrono::NaiveDate;
use tablero::evidencia::{self, Evidencia};

use super::{Datos, R};

/// Una fecha del formulario (AAAA-MM-DD); vacía: sin límite.
fn fecha(texto: Option<&str>, cual: &str) -> R<Option<NaiveDate>> {
    match texto.map(str::trim).filter(|t| !t.is_empty()) {
        None => Ok(None),
        Some(t) => t
            .parse()
            .map(Some)
            .map_err(|_| format!("La fecha «{cual}» no se entiende: {t}")),
    }
}

pub async fn pdf_chat(
    d: &Datos,
    chat_id: &str,
    desde: Option<&str>,
    hasta: Option<&str>,
) -> R<Evidencia> {
    let (desde, hasta) = (fecha(desde, "desde")?, fecha(hasta, "hasta")?);
    evidencia::exportar_chat(&d.pool, &d.carpeta, d.org(), chat_id, desde, hasta)
        .await
        .map_err(|e| format!("{e:#}"))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    #[tokio::test]
    async fn sacar_pdf_de_un_chat_de_trabajo_y_no_de_uno_sin_decidir() {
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
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado) VALUES
                 ('w1', ?1, '573000000002@s.whatsapp.net', 'Inspectora', 0, 'trabajo', 'x'),
                 ('w2', ?1, '573000000003@s.whatsapp.net', 'Vecino', 0, 'sin_decidir', 'x');
             INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m1', ?1, 'w1', 'x1', '573000000002', 0, '2026-12-14T13:05:00Z', 'Hola, ingeniero', 'texto', 'x'),
                    ('m2', ?1, 'w2', 'x2', '573000000003', 0, '2026-12-14T13:05:00Z', 'Hola', 'texto', 'x')",
        )
        .bind(d.org())
        .execute(&d.pool)
        .await
        .unwrap();
        let e = pdf_chat(&d, "w1", Some("2026-12-14"), Some(""))
            .await
            .unwrap();
        assert_eq!(e.mensajes, 1);
        // Se abre con «Abrir» (la misma ruta que acepta el comando `abrir`).
        assert!(super::super::archivo(&d, &e.ruta).is_ok());
        assert!(
            pdf_chat(&d, "w2", None, None)
                .await
                .unwrap_err()
                .contains("trabajo")
        );
        assert!(
            pdf_chat(&d, "w1", Some("14/12/2026"), None)
                .await
                .unwrap_err()
                .contains("desde")
        );
    }
}
