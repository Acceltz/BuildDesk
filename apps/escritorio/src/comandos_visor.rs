//! Comandos de la pantalla de la versión 2: el visor (paso 4.5e) y los audios a texto (paso 4.5f). Lo que hacen está
//! en `datos::visor`, con sus pruebas.

use crate::Pedido;
use crate::datos::{self, R};

/// El texto de un .txt o .csv para el visor (solo de los adjuntos y los archivos de WhatsApp).
#[tauri::command(rename_all = "snake_case")]
pub fn texto_archivo(e: Pedido<'_>, relativa: String) -> R<datos::visor::TextoArchivo> {
    datos::visor::texto_archivo(e.datos()?, &relativa)
}

/// Si un «.pdf» de verdad es un PDF, antes de mostrarlo en el visor.
#[tauri::command(rename_all = "snake_case")]
pub fn es_pdf(e: Pedido<'_>, relativa: String) -> R<bool> {
    datos::visor::es_pdf(e.datos()?, &relativa)
}

/// Sistema › Avisos («Visor y audios a texto»): si está el modelo de Whisper y cuántos audios van. 0.4.3
/// instalador: además, cómo va la bajada del modelo (`modelo`).
#[tauri::command(rename_all = "snake_case")]
pub async fn audios_a_texto(e: Pedido<'_>) -> R<AudiosYModelo> {
    use tablero::whisper;
    let d = e.datos()?;
    let ubicado = whisper::ubicar(d.carpeta.raiz());
    let audios = datos::visor::estado_audios(
        d,
        ubicado.is_some(),
        whisper::MODELO_MALO.load(std::sync::atomic::Ordering::Relaxed),
        whisper::procesador_sirve(),
    )
    .await?;
    Ok(AudiosYModelo {
        audios,
        modelo: crate::voz::vista(),
        carpeta_modelo: ubicado.as_ref().and_then(|w| carpeta_del_modelo(&w.modelo)),
    })
}

/// N.º 888: la carpeta donde está de verdad el modelo (junto al programa o en los datos), para decirla tal cual si
/// hay que borrarlo.
fn carpeta_del_modelo(modelo: &std::path::Path) -> Option<String> {
    modelo.parent().map(|c| c.display().to_string())
}

/// 0.4.3 instalador: lo de siempre y la bajada del modelo de voz.
#[derive(serde::Serialize)]
pub struct AudiosYModelo {
    #[serde(flatten)]
    pub audios: datos::visor::EstadoAudios,
    pub modelo: crate::voz::Vista,
    /// La carpeta del modelo que se usa (`None` si no está).
    pub carpeta_modelo: Option<String>,
}

/// La ventana del Tablero solo navega dentro de la app. Si algo de un archivo ajeno (un PDF o una página dentro del
/// visor) intenta llevarla a otra página, no se va.
pub fn solo_la_app<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("solo-la-app")
        .on_navigation(|_, url| es_de_la_app(url))
        .build()
}

fn es_de_la_app(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" => true,
        "http" | "https" => url.host_str() == Some("tauri.localhost"),
        _ => false,
    }
}

#[cfg(test)]
mod pruebas {
    /// N.º 888: el aviso de «modelo dañado» dice la carpeta donde está de verdad: la de los datos o la de junto al
    /// programa.
    #[test]
    fn el_modelo_danado_dice_su_carpeta() {
        let tmp = ::pruebas::carpeta();
        for carpeta in [
            tablero::whisper::carpeta_bajada(tmp.path()),
            tmp.path().join("programa").join("whisper"),
        ] {
            std::fs::create_dir_all(&carpeta).unwrap();
            std::fs::write(carpeta.join(tablero::whisper::MODELO), b"x").unwrap();
            let w = tablero::whisper::en(&carpeta).unwrap();
            assert_eq!(
                super::carpeta_del_modelo(&w.modelo).as_deref(),
                Some(carpeta.display().to_string().as_str())
            );
        }
    }

    #[test]
    fn la_ventana_solo_va_a_paginas_de_la_app() {
        for (url, vale) in [
            ("http://tauri.localhost/index.html", true),
            ("tauri://localhost/", true),
            ("http://asset.localhost/C%3A/datos/adjuntos/x.pdf", false),
            ("https://ejemplo.example/entrar", false),
            ("file:///C:/Windows/win.ini", false),
            ("javascript:alert(1)", false),
        ] {
            assert_eq!(super::es_de_la_app(&url.parse().unwrap()), vale, "{url}");
        }
    }
}
