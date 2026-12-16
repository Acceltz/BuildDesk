//! Pasos 4.5i y versión 3.1: lo que pide la pantalla para borrar una cuenta, un número, un correo o un chat. Lo que
//! se borra y cómo está en `tablero::borrar`. Una cuenta o un número se borran sin reiniciar la app: se le pide al
//! servicio que corre (`tablero::servicio::cuentas`), que para solo lo de esa cuenta.

use tablero::borrar::{self, Cuanto, Entera, Que};
use tablero::servicio::cuentas::Ordenes;

use super::{Datos, R, texto};

/// `tipo`: cuenta_correo, numero, correo o chat. `sin_numero`: con un número, también los chats que no son de
/// ningún número.
fn que<'a>(tipo: &str, id: &'a str, ids: &'a [String], sin_numero: bool) -> R<Que<'a>> {
    Ok(match tipo {
        "cuenta_correo" => Que::CuentaCorreo(id),
        "numero" => Que::Numero { id, sin_numero },
        "correo" => Que::Correos(ids),
        "chat" => Que::Chat(id),
        _ => return Err(format!("no se sabe borrar «{tipo}»")),
    })
}

fn entera(tipo: &str, id: &str, sin_numero: bool) -> R<Entera> {
    Ok(match tipo {
        "cuenta_correo" => Entera::CuentaCorreo(id.into()),
        "numero" => Entera::Numero {
            id: id.into(),
            sin_numero,
        },
        _ => return Err("solo una cuenta de correo o un número de WhatsApp".into()),
    })
}

/// Lo que se borraría (para decirlo antes de confirmar). No borra nada.
pub async fn cuanto_borrar(d: &Datos, tipo: &str, id: &str, sin_numero: bool) -> R<Cuanto> {
    let ids = [id.to_string()];
    borrar::cuanto(
        &d.pool,
        &d.carpeta,
        d.org(),
        que(tipo, id, &ids, sin_numero)?,
    )
    .await
    .map_err(texto)
}

/// ¿Lo escrito es el nombre de la cuenta, y cabe en el disco el respaldo de antes de borrar? (antes de pedírselo
/// al servicio, para no parar nada en vano)
pub async fn confirma(d: &Datos, tipo: &str, id: &str, sin_numero: bool, escrito: &str) -> R<()> {
    let c = cuanto_borrar(d, tipo, id, sin_numero).await?;
    if !borrar::confirma(&c.nombre, escrito) {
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
        que(tipo, id, &ids, false)?,
        None,
    )
    .await
    .map_err(texto)
}

/// Una cuenta o un número entero, sin reiniciar la app: se lo pide al servicio que corre (`ordenes`), que para la
/// lectura de esa cuenta o el motor de ese número, borra y sigue con lo demás. Si el servicio no está andando (se
/// cayó), borra directo: nadie más escribe.
pub async fn borrar_cuenta(
    d: &Datos,
    ordenes: Option<&Ordenes>,
    tipo: &str,
    id: &str,
    sin_numero: bool,
    confirmacion: &str,
) -> R<Cuanto> {
    let que = entera(tipo, id, sin_numero)?;
    confirma(d, tipo, id, sin_numero, confirmacion).await?;
    if let Some(o) = ordenes
        && let Some(hecho) = o.borrar(que.clone(), confirmacion.to_string()).await
    {
        return hecho;
    }
    borrar::hacer(&d.pool, &d.carpeta, d.org(), que.que(), Some(confirmacion))
        .await
        .map_err(texto)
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

        // La cuenta entera. Con el servicio caído (nadie escucha las órdenes), directo.
        let (ordenes, nadie) = Ordenes::nuevas();
        drop(nadie);
        assert!(
            borrar_cuenta(&d, Some(&ordenes), "cuenta_correo", "k", false, "no")
                .await
                .is_err()
        );
        assert!(
            borrar_cuenta(&d, None, "chat", "w", false, "")
                .await
                .is_err()
        );
        let hecho = borrar_cuenta(
            &d,
            Some(&ordenes),
            "cuenta_correo",
            "k",
            false,
            "obra@propia.example",
        )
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
