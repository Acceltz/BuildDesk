//! Paso 4.6a: cuánto ocupa cada cosa y cuánto queda en el disco de los datos.

use std::collections::BTreeMap;

use nucleo::disco::Disco;
use serde::Serialize;

use super::{Datos, R, texto};

/// Lo que ocupan los archivos de WhatsApp de un tipo (fotos, videos…).
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct DeTipo {
    pub tipo: String,
    pub archivos: u64,
    pub bytes: u64,
}

/// Cómo se llama cada tipo en la pantalla.
fn nombre(tipo: &str) -> &'static str {
    match tipo {
        "image" | "imagen" | "foto" => "Fotos",
        "video" | "gif" => "Videos",
        "audio" | "ptt" | "nota_de_voz" => "Audios y notas de voz",
        "document" | "documento" => "Documentos",
        "sticker" => "Stickers",
        _ => "Otros",
    }
}

/// Los archivos de WhatsApp guardados, por tipo (un archivo repetido cuenta una vez). El tamaño sale de la base
/// (`tamano` se escribe junto con `huella` al guardar el archivo): no se recorre el disco, que la pantalla de Espacio
/// ya mide aparte.
pub async fn whatsapp_por_tipo(d: &Datos) -> R<Vec<DeTipo>> {
    let filas: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT tipo, COUNT(*), COALESCE(SUM(tamano), 0) FROM (
             SELECT ruta, MIN(tipo) AS tipo, MAX(tamano) AS tamano FROM wa_adjuntos
             WHERE organizacion_id = ? AND huella IS NOT NULL GROUP BY ruta)
         GROUP BY tipo",
    )
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    let mut suma: BTreeMap<&'static str, (u64, u64)> = BTreeMap::new();
    for (tipo, archivos, bytes) in filas {
        let t = suma.entry(nombre(&tipo)).or_default();
        t.0 += archivos.max(0) as u64;
        t.1 += bytes.max(0) as u64;
    }
    let mut lista: Vec<DeTipo> = suma
        .into_iter()
        .map(|(tipo, (archivos, bytes))| DeTipo {
            tipo: tipo.into(),
            archivos,
            bytes,
        })
        .collect();
    lista.sort_by_key(|t| std::cmp::Reverse(t.bytes));
    Ok(lista)
}

/// Cuánto queda en el disco de la carpeta de datos (para el aviso de «Hoy» y Configuración).
pub fn disco(d: &Datos) -> Disco {
    nucleo::disco::estado(d.carpeta.raiz())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    #[tokio::test]
    async fn whatsapp_por_tipo_y_aviso_de_poco_espacio() {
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
        for sql in [
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, creado) VALUES ('w', ?1, 'g@g.us', 1, 'x')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m1', ?1, 'w', 'M1', '57', 0, 'x', '', 'image', 'x'), ('m2', ?1, 'w', 'M2', '57', 0, 'x', '', 'image', 'x'),
                    ('m3', ?1, 'w', 'M3', '57', 0, 'x', '', 'audio', 'x'), ('m4', ?1, 'w', 'M4', '57', 0, 'x', '', 'video', 'x')",
            // La misma foto en dos mensajes cuenta una vez; el video sin bajar no cuenta.
            "INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, ruta, huella, tamano) VALUES
             ('a1', ?1, 'm1', 'f.jpg', 'image', 'whatsapp/medios/w/f.jpg', 'h1', 5),
             ('a2', ?1, 'm2', 'f.jpg', 'image', 'whatsapp/medios/w/f.jpg', 'h1', 5),
             ('a3', ?1, 'm3', 'n.ogg', 'audio', 'whatsapp/medios/w/n.ogg', 'h2', 2),
             ('a4', ?1, 'm4', 'v.mp4', 'video', 'whatsapp/medios/w/v.mp4', NULL, 900)",
        ] {
            sqlx::query(sql).bind(d.org()).execute(&d.pool).await.unwrap();
        }
        assert_eq!(
            whatsapp_por_tipo(&d).await.unwrap(),
            [
                DeTipo {
                    tipo: "Fotos".into(),
                    archivos: 1,
                    bytes: 5
                },
                DeTipo {
                    tipo: "Audios y notas de voz".into(),
                    archivos: 1,
                    bytes: 2
                }
            ]
        );
        // El aviso, con una función de mentira que dice cuánto queda.
        nucleo::disco::simular(d.carpeta.raiz(), Some(nucleo::disco::PARAR - 1));
        let x = disco(&d);
        assert!(x.aviso && x.parado, "{x:?}");
        nucleo::disco::simular(d.carpeta.raiz(), Some(nucleo::disco::AVISO + 1));
        let x = disco(&d);
        assert!(!x.aviso && !x.parado);
        nucleo::disco::simular(d.carpeta.raiz(), None);
    }
}
