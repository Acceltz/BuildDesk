//! Paso 4.7b: el resumen del día de Claude en «Hoy». Lo hace `tablero::asistente::resumen` (solo lo de trabajo, sin
//! herramientas, respuesta JSON revisada); aquí lo que pide la pantalla: verlo (hoy o un día anterior), «Actualizar»
//! y la fila de un correo de un punto para abrirlo.

use correo::consultas::FilaCorreo;
use std::future::Future;
use tablero::asistente::resumen::{self, Como, Vista};

use super::{Datos, R};

pub async fn resumen_dia(d: &Datos, dia: Option<&str>) -> R<Vista> {
    resumen::ver(&d.pool, &d.config, dia)
        .await
        .map_err(|e| format!("{e:#}"))
}

/// «Actualizar»: hace otro resumen ya (con el Claude del PC) y lo devuelve.
pub async fn actualizar_resumen(d: &Datos) -> R<Vista> {
    let (cwd, escogido) = (
        d.carpeta.raiz().join("claude"),
        d.config.claude.programa.clone(),
    );
    actualizar_con(d, |pedido| {
        resumen::pensar_con_claude(cwd, escogido, pedido)
    })
    .await
}

async fn actualizar_con<P, F>(d: &Datos, pensar: P) -> R<Vista>
where
    P: FnOnce(String) -> F,
    F: Future<Output = anyhow::Result<serde_json::Value>>,
{
    resumen::hacer(&d.pool, &d.config, Como::Boton, pensar)
        .await
        .map_err(|e| format!("{e:#}"))?;
    resumen_dia(d, None).await
}

/// La fila de un correo de un punto, para abrirlo en el panel de «Hoy». Solo si sigue siendo de trabajo.
pub async fn correo_del_resumen(d: &Datos, id: &str) -> R<FilaCorreo> {
    sqlx::query_as(
        "SELECT c.id, c.fecha, c.carpeta, cu.direccion AS cuenta, ct.codigo AS contrato, c.contrato_razon,
                c.prioridad, c.prioridad_razon, c.origen, c.remitente, c.remitente_nombre, c.asunto,
                SUBSTR(c.texto, 1, 200) AS inicio, p.vence,
                (SELECT COUNT(*) FROM adjuntos a WHERE a.correo_id = c.id) AS adjuntos,
                c.enlace_web, c.ruta_eml,
                (SELECT GROUP_CONCAT(e.nombre, ', ') FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
                  WHERE x.organizacion_id = c.organizacion_id AND x.objeto_tipo = 'correo'
                    AND x.objeto_id = c.id) AS etiquetas,
                (SELECT nombre FROM personas WHERE id = c.a_cargo) AS a_cargo, c.estado,
                EXISTS (SELECT 1 FROM preguntas q WHERE q.organizacion_id = c.organizacion_id
                          AND q.objeto_tipo = 'correo' AND q.objeto_id = c.id AND q.estado = 'abierta') AS pregunta
         FROM claude_correos c
         JOIN cuentas_correo cu ON cu.id = c.cuenta_id
         LEFT JOIN contratos ct ON ct.id = c.contrato_id
         LEFT JOIN plazos p ON p.id = c.plazo_id
         WHERE c.organizacion_id = ? AND c.id = ?",
    )
    .bind(d.org())
    .bind(id)
    .fetch_optional(&d.pool)
    .await
    .map_err(|e| e.to_string())?
    .ok_or_else(|| "Ese correo ya no está (o ya no es de trabajo).".to_string())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;
    use serde_json::json;

    #[tokio::test]
    async fn actualizar_y_abrir_lo_de_cada_punto() {
        let tmp = tempfile::tempdir().unwrap();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let mut config = Config::de_fabrica();
        config.claude.leer = true;
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        let d = Datos {
            carpeta,
            config,
            pool,
        };
        let hace = (chrono::Utc::now() - chrono::TimeDelta::hours(2)).to_rfc3339();
        sqlx::query(
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?1, 'obra@empresa.example', 'imap', 'correo-x', '2026-12-14T00:00:00Z');
             INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha, texto,
                 ruta_eml, hilo, prioridad, origen, estado, creado)
             VALUES ('acta', ?1, 'cu1', 'm1', 'recibidos', 'ing@entidad.example', 'Acta 7', ?2, 'Envíe el acta',
                 'x', 'h1', 'P1', 'persona', 'nuevo', 'x')",
        )
        .bind(d.org())
        .bind(&hace)
        .execute(&d.pool)
        .await
        .unwrap();
        assert!(resumen_dia(&d, None).await.unwrap().resumen.is_none());
        let v = actualizar_con(&d, |p| async move {
            assert!(p.contains("id: acta"));
            Ok(json!({"resumen": "Piden el acta.", "puntos": [
                {"tipo": "pedido", "texto": "Enviar el acta 7.", "quien": "Entidad", "correos": ["acta"], "chats": []}
            ]}))
        })
        .await
        .unwrap();
        let r = v.resumen.unwrap();
        assert_eq!(r.puntos[0].fuentes[0].id, "acta");
        let fila = correo_del_resumen(&d, "acta").await.unwrap();
        assert_eq!(fila.asunto.as_deref(), Some("Acta 7"));
        assert!(correo_del_resumen(&d, "otro").await.is_err());
    }
}
