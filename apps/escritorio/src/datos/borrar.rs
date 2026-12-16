//! Paso 4.5i: lo que pide la pantalla para restablecer o borrar una cuenta, un número, un correo o un chat. Lo que
//! se borra y cómo está en `tablero::borrar`.

use tablero::borrar::{self, Cuanto, Modo, Que};

use super::{Datos, R, texto};

/// `que`: cuenta_correo, numero, correo o chat.
fn que<'a>(que: &str, id: &'a str, ids: &'a [String]) -> R<Que<'a>> {
    Ok(match que {
        "cuenta_correo" => Que::CuentaCorreo(id),
        "numero" => Que::Numero(id),
        "correo" => Que::Correos(ids),
        "chat" => Que::Chat(id),
        _ => return Err(format!("no se sabe borrar «{que}»")),
    })
}

fn modo(d: &Datos, restablecer: bool) -> Modo {
    if restablecer {
        Modo::Restablecer(d.config.correo.meses_primera_descarga)
    } else {
        Modo::Borrar
    }
}

/// Lo que se borraría (para decirlo antes de confirmar). No borra nada.
pub async fn cuanto_borrar(d: &Datos, tipo: &str, id: &str, restablecer: bool) -> R<Cuanto> {
    let ids = [id.to_string()];
    borrar::cuanto(&d.pool, d.org(), que(tipo, id, &ids)?, modo(d, restablecer))
        .await
        .map_err(texto)
}

/// ¿Lo escrito es el nombre de la cuenta, y cabe en el disco el respaldo de antes de borrar? (antes de detener el
/// servicio, para no detenerlo en vano ni reabrir la app con un error que no se alcanza a ver)
pub async fn confirma(d: &Datos, tipo: &str, id: &str, restablecer: bool, escrito: &str) -> R<()> {
    let c = cuanto_borrar(d, tipo, id, restablecer).await?;
    if escrito.trim().to_lowercase() != c.nombre.trim().to_lowercase() {
        return Err(format!(
            "para confirmar escriba exactamente «{}»; no se borró nada",
            c.nombre
        ));
    }
    nucleo::respaldo::cabe_antes_de_borrar(&d.carpeta, true)
        .map_err(|e| format!("{e}; no se borró nada"))
}

/// Un correo o un chat suelto, con el servicio andando.
pub async fn borrar_suelto(d: &Datos, tipo: &str, id: &str) -> R<Cuanto> {
    if !matches!(tipo, "correo" | "chat") {
        return Err("una cuenta o un número se borran desde Configuración".into());
    }
    let ids = [id.to_string()];
    borrar::hacer(
        &d.pool,
        &d.carpeta,
        d.org(),
        que(tipo, id, &ids)?,
        Modo::Borrar,
        None,
    )
    .await
    .map_err(texto)
}

/// Una cuenta o un número entero. Se llama con el servicio detenido (que cerró la base compartida): abre una
/// conexión propia y la cierra al terminar.
pub async fn borrar_cuenta(
    d: &Datos,
    tipo: &str,
    id: &str,
    restablecer: bool,
    confirmacion: &str,
) -> R<Cuanto> {
    if !matches!(tipo, "cuenta_correo" | "numero") {
        return Err("solo una cuenta de correo o un número de WhatsApp".into());
    }
    let pool = nucleo::base::abrir(&d.carpeta.base())
        .await
        .map_err(texto)?;
    let hecho = borrar::hacer(
        &pool,
        &d.carpeta,
        d.org(),
        que(tipo, id, &[])?,
        modo(d, restablecer),
        Some(confirmacion),
    )
    .await
    .map_err(texto);
    pool.close().await;
    hecho
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    async fn datos(tmp: &std::path::Path) -> Datos {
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
    async fn borrar_desde_la_pantalla() {
        let tmp = tempfile::tempdir().unwrap();
        let d = datos(tmp.path()).await;
        for sql in [
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
             VALUES ('k', ?1, 'obra@propia.example', 'imap', 'k', '2026-12-01')",
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, texto,
                                  ruta_eml, fecha, creado)
             VALUES ('c1', ?1, 'k', 'm1', 'recibidos', 'ing@obra.example', 'Acta', 'Texto', 'correo/k/c1.eml',
                     '2026-12-01T00:00:00Z', '2026-12-01'),
                    ('c2', ?1, 'k', 'm2', 'recibidos', 'ing@obra.example', 'Otra', 'Texto', 'correo/k/c2.eml',
                     '2026-12-02T00:00:00Z', '2026-12-02')",
            "INSERT INTO correo_copias (correo_id, organizacion_id, cuenta_id, carpeta, id_servidor, creada)
             VALUES ('c1', ?1, 'k', 'recibidos', '1', 'x'), ('c2', ?1, 'k', 'recibidos', '2', 'x')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
             VALUES ('w', ?1, '573000000009@s.whatsapp.net', 'Residente', 0, '2026-12-01')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m', ?1, 'w', 'M', '573000000009', 0, '2026-12-03', 'hola', 'texto', '2026-12-03')",
        ] {
            sqlx::query(sql).bind(d.org()).execute(&d.pool).await.unwrap();
        }
        d.carpeta.escribir("correo/k/c1.eml", b"uno").unwrap();
        d.carpeta.escribir("correo/k/c2.eml", b"dos").unwrap();

        let c = cuanto_borrar(&d, "cuenta_correo", "k", false)
            .await
            .unwrap();
        assert_eq!(
            (c.nombre.as_str(), c.correos, c.archivos),
            ("obra@propia.example", 2, 2)
        );
        assert!(
            confirma(&d, "cuenta_correo", "k", false, "otra")
                .await
                .is_err()
        );
        assert!(
            confirma(&d, "cuenta_correo", "k", false, " OBRA@propia.example")
                .await
                .is_ok()
        );
        assert!(cuanto_borrar(&d, "otra_cosa", "k", false).await.is_err());
        assert!(borrar_suelto(&d, "cuenta_correo", "k").await.is_err());

        // Un correo suelto y un chat suelto.
        let hecho = borrar_suelto(&d, "correo", "c1").await.unwrap();
        assert_eq!((hecho.correos, hecho.archivos), (1, 1));
        // Su archivo se borra al arrancar el servicio (o con lo siguiente que se borre entero).
        assert!(d.carpeta.raiz().join("correo/k/c1.eml").exists());
        let hecho = borrar_suelto(&d, "chat", "w").await.unwrap();
        assert_eq!((hecho.chats, hecho.mensajes), (1, 1));

        // Sin espacio para el respaldo de antes, no se detiene nada.
        nucleo::disco::simular(d.carpeta.raiz(), Some(nucleo::disco::PARAR));
        let e = confirma(&d, "cuenta_correo", "k", false, "obra@propia.example")
            .await
            .unwrap_err();
        nucleo::disco::simular(d.carpeta.raiz(), None);
        assert!(e.contains("no hay espacio"), "{e}");

        // La cuenta entera, con una conexión propia (como con el servicio detenido).
        assert!(
            borrar_cuenta(&d, "cuenta_correo", "k", false, "no")
                .await
                .is_err()
        );
        let hecho = borrar_cuenta(&d, "cuenta_correo", "k", false, "obra@propia.example")
            .await
            .unwrap();
        assert_eq!(hecho.correos, 1);
        let quedan: i64 = sqlx::query_scalar(
            "SELECT (SELECT COUNT(*) FROM correos) + (SELECT COUNT(*) FROM cuentas_correo) + (SELECT COUNT(*) FROM wa_chats)",
        )
        .fetch_one(&d.pool)
        .await
        .unwrap();
        assert_eq!(quedan, 0);
        assert!(!d.carpeta.raiz().join("correo").join("k").exists());
        assert!(!d.carpeta.raiz().join("correo/k/c1.eml").exists());
    }
}
