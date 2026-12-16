//! Paso 4.5e: el visor de archivos (solo ver) y paso 4.5f: cómo van los audios pasados a texto (Configuración).
//!
//! Las fotos, PDF, videos y audios los muestra la pantalla directo de su carpeta (protocolo `asset` de Tauri, que
//! solo deja leer `adjuntos\` y `whatsapp\medios\`). Aquí va lo que la pantalla no puede leer sola: el texto de un
//! .txt o .csv, siempre por una ruta revisada.

use std::io::Read;
use std::path::PathBuf;

use serde::Serialize;

use super::{Datos, R, texto};

/// Lo más que se muestra de un archivo de texto (uno más grande se abre con Windows).
const MAXIMO: u64 = 2 * 1024 * 1024;

/// Un archivo de los que se pueden ver (adjuntos del correo y archivos de WhatsApp), solo si de verdad está dentro de
/// esas carpetas: la ruta se resuelve (`..`, enlaces) y se compara con ellas. Nunca la base, las claves ni config.
pub fn archivo_visible(d: &Datos, relativa: &str) -> R<PathBuf> {
    let raiz = d.carpeta.raiz();
    let real = raiz
        .join(relativa)
        .canonicalize()
        .map_err(|_| format!("no se encontró el archivo {relativa}"))?;
    let permitida = [raiz.join("adjuntos"), raiz.join("whatsapp").join("medios")]
        .iter()
        .filter_map(|c| c.canonicalize().ok())
        .any(|c| real.starts_with(c));
    if !permitida || !real.is_file() {
        return Err("ese archivo no se puede mostrar".into());
    }
    Ok(real)
}

#[derive(Debug, Serialize)]
pub struct TextoArchivo {
    pub texto: String,
    /// Era más largo: se muestra el principio.
    pub recortado: bool,
}

/// El texto de un .txt o .csv tal cual (lo que no sea UTF-8 se intenta como Windows-1252, como lo guarda Excel).
pub fn texto_archivo(d: &Datos, relativa: &str) -> R<TextoArchivo> {
    let ruta = archivo_visible(d, relativa)?;
    let mut bytes = Vec::new();
    let archivo = std::fs::File::open(&ruta).map_err(texto)?;
    let largo = archivo.metadata().map_err(texto)?.len();
    archivo
        .take(MAXIMO)
        .read_to_end(&mut bytes)
        .map_err(texto)?;
    let texto = match String::from_utf8(bytes) {
        Ok(t) => t.trim_start_matches('\u{feff}').to_string(),
        // Latín-1 / Windows-1252 (las tildes de un CSV de Excel); los pocos signos distintos quedan parecidos.
        Err(e) => e.into_bytes().iter().map(|&b| b as char).collect(),
    };
    Ok(TextoArchivo {
        texto,
        recortado: largo > MAXIMO,
    })
}

/// Configuración → Audios a texto: si Whisper está junto al programa y cuántos audios de trabajo van.
#[derive(Debug, Serialize, PartialEq)]
pub struct EstadoAudios {
    pub instalado: bool,
    pub hechos: i64,
    pub pendientes: i64,
    pub fallidos: i64,
}

pub async fn estado_audios(d: &Datos, instalado: bool) -> R<EstadoAudios> {
    let (hechos, pendientes, fallidos): (i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(m.transcripcion_estado = 'hecha'), 0),
                COALESCE(SUM(m.transcripcion_estado IS NULL AND a.huella IS NOT NULL), 0),
                COALESCE(SUM(m.transcripcion_estado = 'fallo'), 0)
         FROM wa_mensajes m JOIN wa_adjuntos a ON a.mensaje_id = m.id
         WHERE m.organizacion_id = ?1 AND m.tipo = 'audio'
           AND m.chat_id IN (SELECT id FROM claude_chats WHERE organizacion_id = ?1)",
    )
    .bind(d.org())
    .fetch_one(&d.pool)
    .await
    .map_err(texto)?;
    Ok(EstadoAudios {
        instalado,
        hechos,
        pendientes,
        fallidos,
    })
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
        config.guardar(&carpeta.config()).unwrap();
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
    async fn el_visor_solo_lee_adjuntos_y_archivos_de_whatsapp() {
        let tmp = tempfile::tempdir().unwrap();
        let d = datos(tmp.path()).await;
        let raiz = d.carpeta.raiz();
        let acta = raiz.join("adjuntos/obra@empresa.example/2026-12");
        std::fs::create_dir_all(&acta).unwrap();
        std::fs::write(acta.join("cantidades.csv"), "ítem;cantidad\nconcreto;12\n").unwrap();
        // Un CSV guardado por Excel (Windows-1252): «ñ» es 0xF1.
        std::fs::write(acta.join("viejo.csv"), b"a\xf1o;2026\n").unwrap();
        let wa = raiz.join("whatsapp/medios/g1/2026-12");
        std::fs::create_dir_all(&wa).unwrap();
        std::fs::write(wa.join("nota.txt"), "\u{feff}Listo el vaciado").unwrap();

        let t = texto_archivo(&d, "adjuntos/obra@empresa.example/2026-12/cantidades.csv").unwrap();
        assert_eq!(t.texto, "ítem;cantidad\nconcreto;12\n");
        assert!(!t.recortado);
        let t = texto_archivo(&d, "adjuntos/obra@empresa.example/2026-12/viejo.csv").unwrap();
        assert_eq!(t.texto, "año;2026\n");
        let t = texto_archivo(&d, "whatsapp/medios/g1/2026-12/nota.txt").unwrap();
        assert_eq!(t.texto, "Listo el vaciado");

        // Lo demás de la carpeta de datos no se muestra, ni con rodeos.
        for fuera in [
            "config.toml",
            "tablero.db",
            "adjuntos/../config.toml",
            "whatsapp/medios/../../config.toml",
            "adjuntos",
            "no-existe.txt",
        ] {
            assert!(texto_archivo(&d, fuera).is_err(), "{fuera}");
        }
        let afuera = tmp.path().parent().unwrap().join("fuera-del-visor.txt");
        std::fs::write(&afuera, "x").unwrap();
        assert!(texto_archivo(&d, afuera.to_str().unwrap()).is_err());
        let _ = std::fs::remove_file(afuera);

        // Uno muy grande: se muestra el principio.
        std::fs::write(wa.join("grande.txt"), vec![b'a'; MAXIMO as usize + 10]).unwrap();
        let t = texto_archivo(&d, "whatsapp/medios/g1/2026-12/grande.txt").unwrap();
        assert!(t.recortado && t.texto.len() == MAXIMO as usize);
    }

    #[tokio::test]
    async fn cuenta_los_audios_de_los_chats_de_trabajo() {
        let tmp = tempfile::tempdir().unwrap();
        let d = datos(tmp.path()).await;
        assert_eq!(
            estado_audios(&d, false).await.unwrap(),
            EstadoAudios {
                instalado: false,
                hechos: 0,
                pendientes: 0,
                fallidos: 0
            }
        );
        for sql in [
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
             VALUES ('obra', ?1, 'g1@g.us', 'Obra', 1, 'trabajo', 'x'),
                    ('casa', ?1, 'g2@g.us', 'Casa', 1, 'sin_decidir', 'x')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                 creado, transcripcion, transcripcion_estado) VALUES
             ('a1', ?1, 'obra', 'A1', '573000000001', 0, '2026-12-01', '', 'audio', 'x', 'listo', 'hecha'),
             ('a2', ?1, 'obra', 'A2', '573000000001', 0, '2026-12-02', '', 'audio', 'x', NULL, 'fallo'),
             ('a3', ?1, 'obra', 'A3', '573000000001', 0, '2026-12-03', '', 'audio', 'x', NULL, NULL),
             ('a4', ?1, 'obra', 'A4', '573000000001', 0, '2026-12-04', '', 'audio', 'x', NULL, NULL),
             ('c1', ?1, 'casa', 'C1', '573000000002', 0, '2026-12-05', '', 'audio', 'x', NULL, NULL)",
            // a4 sin bajar todavía: no cuenta como pendiente.
            "INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, ruta, huella) VALUES
             ('x1', ?1, 'a1', 'a', 'audio', 'r', 'h1'), ('x2', ?1, 'a2', 'a', 'audio', 'r', 'h2'),
             ('x3', ?1, 'a3', 'a', 'audio', 'r', 'h3'), ('x4', ?1, 'a4', 'a', 'audio', 'r', NULL),
             ('y1', ?1, 'c1', 'a', 'audio', 'r', 'h5')",
        ] {
            sqlx::query(sql).bind(d.org()).execute(&d.pool).await.unwrap();
        }
        assert_eq!(
            estado_audios(&d, true).await.unwrap(),
            EstadoAudios {
                instalado: true,
                hechos: 1,
                pendientes: 1,
                fallidos: 1
            }
        );
    }
}
