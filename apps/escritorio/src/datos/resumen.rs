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
    let modelo = d.config.claude.modelos.resumen.clone();
    actualizar_con(d, |pedido| {
        resumen::pensar_con_claude(cwd, escogido, modelo, pedido)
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
    correo::consultas::de_trabajo(&d.pool, d.org(), id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Ese correo ya no está (o ya no es de trabajo).".to_string())
}

/// Versión 3.6 (n.º 418 y 419): marca un correo (`correo`) o un chat (`wa_chat`) como `terminado` o `archivado`, o lo
/// deja pendiente otra vez (`None`). Un correo terminado queda hecho, como con el botón «Hecho».
pub async fn estado_fuente(
    d: &Datos,
    objeto_tipo: &str,
    objeto_id: &str,
    estado: Option<&str>,
) -> R<()> {
    tablero::asistente::pendientes::esperando::marcar(
        &d.pool,
        d.org(),
        objeto_tipo,
        objeto_id,
        estado.filter(|e| *e != "pendiente"),
    )
    .await
    .map_err(|e| format!("{e:#}"))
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
        let tmp = ::pruebas::carpeta();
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
