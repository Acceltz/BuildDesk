//! El visor de documentos de la app. Desde la versión 3.8 lo que lee los archivos está en la librería
//! (`tablero::documentos`, que también usa el conector de Claude); aquí quedan los comandos de la pantalla, que solo
//! abren los archivos de `adjuntos\` y `whatsapp\medios\` (la ruta se revisa con [`super::visor::archivo_visible`]).

pub use tablero::documentos::*;

use super::{Datos, R};

/// Comando `ver_documento`.
pub async fn ver_documento(d: &Datos, relativa: &str) -> R<Documento> {
    let ruta = super::visor::archivo_visible(d, relativa)?;
    Ok(ver_ruta(ruta, None).await)
}

/// Comando `ver_en_zip`: un archivo de adentro de un .zip, con el mismo visor.
pub async fn ver_en_zip(d: &Datos, relativa: &str, nombre: &str) -> R<Documento> {
    let ruta = super::visor::archivo_visible(d, relativa)?;
    Ok(ver_ruta(ruta, Some(nombre.to_string())).await)
}

/// Dónde se saca lo de un .zip para verlo (versión 0.3.9): dentro de `datos\temporal`, nunca en la carpeta temporal
/// de Windows. La pantalla puede leerla (`main.rs`) y el visor la acepta (`visor::archivo_visible`).
pub fn carpeta_zip(d: &Datos) -> std::path::PathBuf {
    d.carpeta.temporal().join("visor-zip")
}

/// Comando `sacar_de_zip` (versión 0.3.9, n.º 180): un PDF, video o audio de adentro de un .zip guardado, sacado a
/// [`carpeta_zip`] para verlo con el visor de siempre. Devuelve su ruta relativa a la carpeta de datos.
pub async fn sacar_de_zip(d: &Datos, relativa: &str, nombre: &str) -> R<String> {
    let zip = super::visor::archivo_visible(d, relativa)?;
    let carpeta = carpeta_zip(d);
    let nombre = nombre.to_string();
    let sacado = tokio::task::spawn_blocking(move || {
        tablero::documentos::sacar_de_zip(&zip, &nombre, &carpeta)
    })
    .await
    .map_err(|_| "No se pudo sacar el archivo.".to_string())??;
    let relativa = sacado
        .strip_prefix(d.carpeta.raiz())
        .map_err(|_| "No se pudo sacar el archivo.".to_string())?;
    Ok(relativa.to_string_lossy().replace('\\', "/"))
}

#[cfg(test)]
mod pruebas {
    use std::io::Write;

    use super::*;

    async fn datos(tmp: &::pruebas::Temporal) -> Datos {
        let carpeta = nucleo::carpeta::Carpeta::en(tmp.path()).unwrap();
        let config = nucleo::config::Config::de_fabrica();
        let pool = nucleo::base::abrir(&carpeta.base()).await.unwrap();
        Datos {
            carpeta,
            config,
            pool,
        }
    }

    fn html(d: Documento) -> String {
        match d {
            Documento::Html { html, .. } => html,
            otro => panic!("{otro:?}"),
        }
    }

    fn zip_prueba() -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("notas.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all("Notas de la revisión del andén".as_bytes())
            .unwrap();
        zip.finish().unwrap().into_inner()
    }

    #[tokio::test]
    async fn solo_se_abren_adjuntos_y_archivos_de_whatsapp() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let raiz = d.carpeta.raiz().to_path_buf();
        std::fs::create_dir_all(raiz.join("adjuntos/2026")).unwrap();
        std::fs::create_dir_all(raiz.join("whatsapp/medios")).unwrap();
        std::fs::write(
            raiz.join("adjuntos/2026/informe.txt"),
            "Informe de interventoría",
        )
        .unwrap();
        std::fs::write(raiz.join("whatsapp/medios/ab12cd34_avance.csv"), "a;b").unwrap();
        std::fs::write(raiz.join("entrega.zip"), zip_prueba()).unwrap();
        std::fs::write(tmp.path().join("..").join("fuera-visor.txt"), "fuera").ok();

        let h = html(
            ver_documento(&d, "adjuntos/2026/informe.txt")
                .await
                .unwrap(),
        );
        assert!(h.contains("Informe de interventoría"));
        let h = html(
            ver_documento(&d, "whatsapp\\medios\\ab12cd34_avance.csv")
                .await
                .unwrap(),
        );
        assert!(h.contains("a;b"));
        for malo in [
            "../fuera-visor.txt",
            "adjuntos/../../fuera-visor.txt",
            "entrega.zip",
            "config.toml",
            "adjuntos",
            "adjuntos/no-existe.docx",
            "C:/Windows/win.ini",
        ] {
            assert!(ver_documento(&d, malo).await.is_err(), "{malo}");
            assert!(ver_en_zip(&d, malo, "notas.txt").await.is_err(), "{malo}");
        }
        let _ = std::fs::remove_file(tmp.path().join("..").join("fuera-visor.txt"));

        // Un .zip guardado: la lista y un archivo de adentro, sin sacarlo a disco.
        std::fs::rename(raiz.join("entrega.zip"), raiz.join("adjuntos/entrega.zip")).unwrap();
        assert!(matches!(
            ver_documento(&d, "adjuntos/entrega.zip").await.unwrap(),
            Documento::Lista { .. }
        ));
        let h = html(
            ver_en_zip(&d, "adjuntos/entrega.zip", "notas.txt")
                .await
                .unwrap(),
        );
        assert!(h.contains("revisión del andén"));
        assert!(!raiz.join("adjuntos/notas.txt").exists());

        // Versión 0.3.9: un PDF de adentro del .zip se saca a datos\temporal\visor-zip y el visor lo acepta; lo
        // que no es de ahí, no.
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("actas/acta.pdf", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"%PDF-1.4 acta").unwrap();
        std::fs::write(
            raiz.join("adjuntos/con-pdf.zip"),
            zip.finish().unwrap().into_inner(),
        )
        .unwrap();
        let sacada = sacar_de_zip(&d, "adjuntos/con-pdf.zip", "actas/acta.pdf")
            .await
            .unwrap();
        assert!(sacada.starts_with("temporal/visor-zip/") && sacada.ends_with("/acta.pdf"));
        assert!(super::super::visor::es_pdf(&d, &sacada).unwrap());
        for malo in [
            ("adjuntos/con-pdf.zip", "../acta.pdf"),
            ("config.toml", "actas/acta.pdf"),
            ("temporal/visor-zip", "actas/acta.pdf"),
        ] {
            assert!(sacar_de_zip(&d, malo.0, malo.1).await.is_err(), "{malo:?}");
        }
        std::fs::write(raiz.join("temporal/suelto.pdf"), b"%PDF-1.4").unwrap();
        assert!(super::super::visor::archivo_visible(&d, "temporal/suelto.pdf").is_err());

        // Más de 60 MB: no se lee.
        let grande = std::fs::File::create(raiz.join("adjuntos/enorme.docx")).unwrap();
        grande.set_len(MAX_ARCHIVO + 1).unwrap();
        drop(grande);
        match ver_documento(&d, "adjuntos/enorme.docx").await.unwrap() {
            Documento::NoSePuede { razon } => assert!(razon.contains("muy grande"), "{razon}"),
            otro => panic!("{otro:?}"),
        }
    }

    /// La celda unida hacia abajo no recupera su raya en la última fila (la regla de la última fila pesa más).
    #[test]
    fn la_celda_unida_tambien_en_la_ultima_fila() {
        let css = include_str!("../../ui/documentos.css");
        assert!(
            css.contains(".doc-tabla tbody tr:last-child td.doc-sigue{border-top-style:hidden}")
        );
    }
}
