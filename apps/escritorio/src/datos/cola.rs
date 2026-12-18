//! Versión 3.8 (paso 4.7e): lo que pide la pantalla de la cola de envío de las listas (Configuración → Envío, «Envío
//! poco a poco»). El trabajo lo hace `tablero::envio::cola`, en el servicio; aquí solo se mira y se dan las órdenes.

use std::collections::BTreeMap;

use chrono::Local;
use nucleo::config::{Cola, Config};
use tablero::envio::cola::{self, EnCola, Encolado, Vista};

use super::{Datos, R};

fn texto(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn en_palabras(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// Cómo va la cola ahora.
pub async fn vista(d: &Datos) -> R<Vista> {
    cola::vista(&d.pool, &d.config, Local::now().fixed_offset())
        .await
        .map_err(en_palabras)
}

/// «Enviar poco a poco» de una lista: pone en la cola sus mensajes aprobados. Devuelve cuántos quedaron y los que no
/// entraron con el porqué (n.º 533).
pub async fn encolar_lista(d: &Datos, lista_id: &str) -> R<Encolado> {
    cola::encolar_lista(&d.pool, &d.config, lista_id)
        .await
        .map_err(en_palabras)
}

/// Cómo está en la cola cada fila de una lista (solo las que pasaron por ella), para mostrarlo en la lista.
pub async fn filas_de_lista(d: &Datos, lista_id: &str) -> R<BTreeMap<String, EnCola>> {
    cola::estado_de_filas(&d.pool, d.org(), lista_id)
        .await
        .map_err(en_palabras)
}

/// El horario y la espera entre mensajes: se guardan sin reabrir BuildDesk (la cola los lee en cada vuelta).
pub fn guardar_horario(d: &Datos, horario: Cola) -> R<()> {
    Config::guardar_cola(&d.carpeta.config(), horario).map_err(texto)
}

pub async fn pausar(d: &Datos) -> R<()> {
    cola::pausar(&d.pool, d.org()).await.map_err(en_palabras)
}

pub async fn seguir(d: &Datos) -> R<()> {
    cola::seguir(&d.pool, d.org()).await.map_err(en_palabras)
}

/// «Cancelar lo que falta»: cuántos se cancelaron.
pub async fn cancelar(d: &Datos) -> R<u64> {
    cola::cancelar_lo_que_falta(&d.pool, d.org())
        .await
        .map_err(en_palabras)
}

/// «Sí salió» de un mensaje en duda.
pub async fn marcar_enviado(d: &Datos, id: &str) -> R<()> {
    cola::marcar_enviado(&d.pool, d.org(), id)
        .await
        .map_err(en_palabras)
}

/// «Volver a la cola» de un mensaje en duda o que falló.
pub async fn volver(d: &Datos, id: &str) -> R<()> {
    cola::volver_a_la_cola(&d.pool, d.org(), id)
        .await
        .map_err(en_palabras)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;

    /// Una carpeta de prueba con su config.toml (el envío apagado, como viene) y una lista inventada con dos filas
    /// aprobadas: una por un chat nuevo de WhatsApp y otra por correo.
    async fn datos(tmp: &::pruebas::Temporal) -> Datos {
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let config = Config::cargar_o_crear(&carpeta.config()).unwrap();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        for q in [
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
             VALUES ('cu1', ?1, 'obra@empresa.example', 'imap', 'correo-x', 'x')",
            "INSERT INTO listas (id, organizacion_id, nombre, etiqueta_id, modelo, columnas, caminos, creada)
             VALUES ('l1', ?1, 'Cotizaciones', 'e', 'cotizacion', '[]', '[]', 'x')",
            "INSERT INTO lista_filas (id, organizacion_id, lista_id, nombre, estado, camino, mensaje, whatsapp,
                                      correos, creada) VALUES
               ('f1', ?1, 'l1', 'Ferretería', 'listo', 'whatsapp', 'Hola', '573000000002', '', 'x1'),
               ('f2', ?1, 'l1', 'Agregados', 'listo', 'correo', 'Hola', NULL, 'compras@agregados.example', 'x2')",
        ] {
            sqlx::query(q)
                .bind(&config.organizacion.id)
                .execute(&pool)
                .await
                .unwrap();
        }
        Datos {
            carpeta,
            config,
            pool,
        }
    }

    async fn estado(d: &Datos, fila: &str) -> (String, String) {
        sqlx::query_as("SELECT id, estado FROM envio_cola WHERE fila_id = ?")
            .bind(fila)
            .fetch_one(&d.pool)
            .await
            .unwrap()
    }

    /// Encolar, ver la cola (apagado: espera y sin hora estimada), pausar, seguir y cancelar lo que falta.
    #[tokio::test]
    async fn encolar_ver_pausar_seguir_y_cancelar() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        assert_eq!(encolar_lista(&d, "l1").await.unwrap().puestas, 2);
        assert_eq!(encolar_lista(&d, "l1").await.unwrap().puestas, 0);
        assert!(encolar_lista(&d, "otra").await.is_err());
        let v = vista(&d).await.unwrap();
        assert!(!v.prendido, "el envío viene apagado");
        assert_eq!((v.faltan, v.siguen.len()), (2, 2));
        assert_eq!(v.siguen[0].nombre, "Ferretería");
        assert_eq!(v.proximo, None);
        pausar(&d).await.unwrap();
        assert_eq!(
            vista(&d).await.unwrap().pausa.as_deref(),
            Some("La pausó usted.")
        );
        seguir(&d).await.unwrap();
        assert_eq!(vista(&d).await.unwrap().pausa, None);
        assert_eq!(cancelar(&d).await.unwrap(), 2);
        let v = vista(&d).await.unwrap();
        assert_eq!((v.faltan, v.ultimos.len()), (0, 2));
        assert_eq!(v.ultimos[0].estado, "cancelado");
    }

    /// El horario se guarda en config.toml y la vista lo muestra enseguida (sin reabrir); uno malo no se guarda.
    #[tokio::test]
    async fn el_horario_se_guarda_sin_reabrir() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        assert_eq!(vista(&d).await.unwrap().horario, Cola::default());
        let nuevo = Cola {
            domingo: vec!["09:00".into(), "10:00".into()],
            espera_minima: 10,
            espera_maxima: 20,
            ..Cola::default()
        };
        guardar_horario(&d, nuevo.clone()).unwrap();
        assert_eq!(vista(&d).await.unwrap().horario, nuevo);
        let malo = Cola {
            espera_minima: 30,
            espera_maxima: 20,
            ..Cola::default()
        };
        assert!(guardar_horario(&d, malo).is_err());
        assert_eq!(vista(&d).await.unwrap().horario, nuevo);
        let c = Config::cargar(&d.carpeta.config()).unwrap();
        assert!(!c.envio.prendido, "el interruptor no se toca");
    }

    /// Lo que quedó en duda: «Sí salió» lo da por enviado (y su fila), «Volver a la cola» lo pone a esperar.
    #[tokio::test]
    async fn lo_dudoso_lo_decide_el_usuario() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        encolar_lista(&d, "l1").await.unwrap();
        sqlx::query("UPDATE envio_cola SET estado = 'enviando'")
            .execute(&d.pool)
            .await
            .unwrap();
        cola::soltar_enviando(&d.pool, d.org()).await.unwrap();
        assert_eq!(vista(&d).await.unwrap().dudosos.len(), 2);
        let (uno, _) = estado(&d, "f1").await;
        let (dos, _) = estado(&d, "f2").await;
        marcar_enviado(&d, &uno).await.unwrap();
        volver(&d, &dos).await.unwrap();
        assert_eq!(estado(&d, "f1").await.1, "enviado");
        assert_eq!(estado(&d, "f2").await.1, "en_cola");
        let fila: String = sqlx::query_scalar("SELECT estado FROM lista_filas WHERE id = 'f1'")
            .fetch_one(&d.pool)
            .await
            .unwrap();
        assert_eq!(fila, "enviado");
        assert!(marcar_enviado(&d, &uno).await.is_err());
        assert!(volver(&d, &uno).await.is_err());
    }

    /// Versión 3.8, al juntar: la lista muestra cómo va cada fila en la cola, y el recordatorio de una fila que no
    /// contestó (vuelve «por aprobar»), una vez aprobado, sale por la misma cola con su texto.
    #[tokio::test]
    async fn la_lista_ve_cada_fila_y_el_recordatorio_sale_por_la_cola() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        assert!(filas_de_lista(&d, "l1").await.unwrap().is_empty());
        encolar_lista(&d, "l1").await.unwrap();
        let filas = filas_de_lista(&d, "l1").await.unwrap();
        assert_eq!(filas.len(), 2);
        assert!(filas.values().all(|f| f.estado == "en_cola"));
        // La de WhatsApp salió hace días y nadie contestó.
        for q in [
            "UPDATE envio_cola SET estado = 'enviado', enviado = '2026-12-01T15:00:00Z' WHERE fila_id = 'f1'",
            "UPDATE lista_filas SET estado = 'enviado', enviado = '2026-12-01T15:00:00Z' WHERE id = 'f1'",
        ] {
            sqlx::query(q).execute(&d.pool).await.unwrap();
        }
        assert_eq!(
            filas_de_lista(&d, "l1").await.unwrap()["f1"].estado,
            "enviado"
        );
        let hoy = chrono::NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
        let cal = nucleo::dias_habiles::Calendario::colombia(2026..=2026);
        let n = tablero::listas::recordatorios(
            &d.pool,
            d.org(),
            "l1",
            &cal,
            hoy,
            &tablero::listas::ChatsPorNumero::leer(&d.pool, d.org())
                .await
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(n, 1);
        assert_eq!(
            encolar_lista(&d, "l1").await.unwrap().puestas,
            0,
            "falta aprobarlo"
        );
        sqlx::query("UPDATE lista_filas SET estado = 'listo' WHERE id = 'f1'")
            .execute(&d.pool)
            .await
            .unwrap();
        assert_eq!(
            encolar_lista(&d, "l1").await.unwrap().puestas,
            1,
            "solo el recordatorio"
        );
        assert_eq!(
            filas_de_lista(&d, "l1").await.unwrap()["f1"].estado,
            "en_cola"
        );
        let texto: String = sqlx::query_scalar(
            "SELECT texto FROM envio_cola WHERE fila_id = 'f1' AND estado = 'en_cola'",
        )
        .fetch_one(&d.pool)
        .await
        .unwrap();
        assert!(texto.contains("Le escribo de nuevo"), "{texto}");
        assert!(filas_de_lista(&d, "otra").await.unwrap().is_empty());
    }
}
