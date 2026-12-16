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

/// Un archivo de los que se pueden ver (adjuntos del correo, archivos de WhatsApp, los correos originales .eml de
/// `correo` y los PDF de evidencia sueltos en `exportes`), solo si de verdad está dentro de esas carpetas: la ruta se
/// resuelve (`..`, enlaces) y se compara con ellas. Nunca la base, las claves ni config. Es la única revisión de ruta
/// del visor (también la usa el de documentos de oficina).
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
    let con_extension = |e: &str| real.extension().is_some_and(|x| x.eq_ignore_ascii_case(e));
    let correo_original = con_extension("eml")
        && raiz
            .join("correo")
            .canonicalize()
            .is_ok_and(|c| real.starts_with(c));
    let pdf_de_evidencia = real
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("pdf"))
        && raiz
            .join("exportes")
            .canonicalize()
            .is_ok_and(|c| real.parent() == Some(c.as_path()));
    if !(permitida || correo_original || pdf_de_evidencia) || !real.is_file() {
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

/// Si un «.pdf» de verdad es un PDF (empieza con `%PDF-`). Uno que por dentro es una página web no se muestra: el
/// protocolo de archivos lo serviría como página y su JavaScript correría dentro del visor.
pub fn es_pdf(d: &Datos, relativa: &str) -> R<bool> {
    let ruta = archivo_visible(d, relativa)?;
    let mut inicio = [0u8; 5];
    let archivo = std::fs::File::open(&ruta).map_err(texto)?;
    Ok(archivo.take(5).read_exact(&mut inicio).is_ok() && &inicio == b"%PDF-")
}

/// El texto de un .txt o .csv tal cual: UTF-8, UTF-16 con su marca («Texto Unicode» de Excel) o, si no, Windows-1252
/// (como guarda Excel un CSV).
pub fn texto_archivo(d: &Datos, relativa: &str) -> R<TextoArchivo> {
    let ruta = archivo_visible(d, relativa)?;
    let mut bytes = Vec::new();
    let archivo = std::fs::File::open(&ruta).map_err(texto)?;
    let largo = archivo.metadata().map_err(texto)?.len();
    archivo
        .take(MAXIMO)
        .read_to_end(&mut bytes)
        .map_err(texto)?;
    let recortado = largo > MAXIMO;
    Ok(TextoArchivo {
        texto: decodificar(bytes, recortado),
        recortado,
    })
}

fn decodificar(bytes: Vec<u8>, recortado: bool) -> String {
    let utf16 = |a_numero: fn([u8; 2]) -> u16| {
        let unidades = bytes[2..].as_chunks::<2>().0.iter().map(|&p| a_numero(p));
        char::decode_utf16(unidades)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect::<String>()
    };
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return utf16(u16::from_le_bytes);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return utf16(u16::from_be_bytes);
    }
    match String::from_utf8(bytes) {
        Ok(t) => t.trim_start_matches('\u{feff}').to_string(),
        // El corte de los 2 MB cayó en medio de una letra (á, ñ): se deja hasta la última entera.
        Err(e) if recortado && e.utf8_error().error_len().is_none() => {
            let hasta = e.utf8_error().valid_up_to();
            let mut b = e.into_bytes();
            b.truncate(hasta);
            String::from_utf8(b)
                .unwrap_or_default()
                .trim_start_matches('\u{feff}')
                .to_string()
        }
        Err(e) => e.into_bytes().iter().map(|&b| windows_1252(b)).collect(),
    }
}

/// Un byte de Windows-1252 (€, comillas, rayas en 0x80-0x9F; lo demás igual que Latín-1). Lo usan también los
/// documentos viejos del visor de oficina (.doc, .ppt, .rtf).
pub(crate) fn windows_1252(b: u8) -> char {
    const ALTOS: [char; 32] = [
        '€', '\u{FFFD}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{FFFD}', 'Ž',
        '\u{FFFD}', '\u{FFFD}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ',
        '\u{FFFD}', 'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9F => ALTOS[(b - 0x80) as usize],
        _ => b as char,
    }
}

/// Configuración → Audios a texto: si Whisper está junto al programa y cuántos audios de trabajo van.
#[derive(Debug, Serialize, PartialEq)]
pub struct EstadoAudios {
    pub instalado: bool,
    /// El modelo está pero no cargó (incompleto o dañado).
    pub danado: bool,
    /// El procesador no tiene las instrucciones que pide Whisper (AVX2): no se pasa nada a texto.
    pub procesador: bool,
    pub hechos: i64,
    pub pendientes: i64,
    pub fallidos: i64,
}

pub async fn estado_audios(
    d: &Datos,
    instalado: bool,
    danado: bool,
    procesador: bool,
) -> R<EstadoAudios> {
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
        danado,
        procesador,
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
        std::fs::write(acta.join("viejo.csv"), b"a\xf1o;2026 \x80 \x96 \x93x\x94\n").unwrap();
        // «Texto Unicode» de Excel (UTF-16 con su marca).
        let unicode: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("Ítem\tValor".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        std::fs::write(acta.join("unicode.txt"), unicode).unwrap();
        // Un «PDF» que por dentro es una página web, y uno de verdad.
        std::fs::write(acta.join("factura.pdf"), "<html><script>alert(1)</script>").unwrap();
        std::fs::write(acta.join("acta.pdf"), "%PDF-1.7\n%...").unwrap();
        std::fs::write(acta.join("corto.pdf"), "%PD").unwrap();
        let wa = raiz.join("whatsapp/medios/g1/2026-12");
        std::fs::create_dir_all(&wa).unwrap();
        std::fs::write(wa.join("nota.txt"), "\u{feff}Listo el vaciado").unwrap();

        let t = texto_archivo(&d, "adjuntos/obra@empresa.example/2026-12/cantidades.csv").unwrap();
        assert_eq!(t.texto, "ítem;cantidad\nconcreto;12\n");
        assert!(!t.recortado);
        let t = texto_archivo(&d, "adjuntos/obra@empresa.example/2026-12/viejo.csv").unwrap();
        assert_eq!(t.texto, "año;2026 € – “x”\n");
        let t = texto_archivo(&d, "adjuntos/obra@empresa.example/2026-12/unicode.txt").unwrap();
        assert_eq!(t.texto, "Ítem\tValor");
        let pdf =
            |n: &str| es_pdf(&d, &format!("adjuntos/obra@empresa.example/2026-12/{n}")).unwrap();
        assert!(pdf("acta.pdf"));
        assert!(!pdf("factura.pdf"));
        assert!(!pdf("corto.pdf"));
        assert!(es_pdf(&d, "config.toml").is_err());
        // Los PDF de evidencia sueltos en `exportes` sí; lo de las carpetas de exportación a CSV, no.
        let exportes = raiz.join("exportes");
        std::fs::create_dir_all(exportes.join("2026-12-16 correo")).unwrap();
        std::fs::write(exportes.join("2026-12-16 chat Obra.pdf"), "%PDF-1.7\n%...").unwrap();
        std::fs::write(exportes.join("2026-12-16 correo/correos.csv"), "a;b").unwrap();
        std::fs::write(exportes.join("2026-12-16 correo/acta.pdf"), "%PDF-1.7").unwrap();
        assert!(es_pdf(&d, "exportes/2026-12-16 chat Obra.pdf").unwrap());
        assert!(es_pdf(&d, "exportes/2026-12-16 correo/acta.pdf").is_err());
        assert!(texto_archivo(&d, "exportes/2026-12-16 correo/correos.csv").is_err());
        // Los correos originales (.eml) se ven dentro; lo demás de `correo`, no.
        let correo = raiz.join("correo/obra@empresa.example/2026-12");
        std::fs::create_dir_all(&correo).unwrap();
        std::fs::write(
            correo.join("2026-12-16_ab.eml"),
            "Subject: Acta\r\n\r\nHola",
        )
        .unwrap();
        std::fs::write(correo.join("otro.txt"), "x").unwrap();
        assert!(
            archivo_visible(&d, "correo/obra@empresa.example/2026-12/2026-12-16_ab.eml").is_ok()
        );
        assert!(archivo_visible(&d, "correo/obra@empresa.example/2026-12/otro.txt").is_err());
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
        // Uno grande en UTF-8 cuyo corte cae en medio de una «ñ»: sigue en UTF-8 (sin «Ã±»).
        let mut grande = vec![b'a'; MAXIMO as usize - 1];
        grande.extend("ñ y más".as_bytes());
        std::fs::write(wa.join("tildes.txt"), grande).unwrap();
        let t = texto_archivo(&d, "whatsapp/medios/g1/2026-12/tildes.txt").unwrap();
        assert!(t.recortado && t.texto.len() == MAXIMO as usize - 1 && !t.texto.contains('Ã'));
    }

    #[tokio::test]
    async fn cuenta_los_audios_de_los_chats_de_trabajo() {
        let tmp = tempfile::tempdir().unwrap();
        let d = datos(tmp.path()).await;
        assert_eq!(
            estado_audios(&d, false, false, true).await.unwrap(),
            EstadoAudios {
                instalado: false,
                danado: false,
                procesador: true,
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
            estado_audios(&d, true, false, true).await.unwrap(),
            EstadoAudios {
                instalado: true,
                danado: false,
                procesador: true,
                hechos: 1,
                pendientes: 1,
                fallidos: 1
            }
        );
    }
}
