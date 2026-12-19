//! Comandos de la sección «Claude» (paso 4.5j). Lo que hacen está en `datos::claude`, con sus pruebas.

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::Pedido;
use crate::datos::{self, R, claude::SeccionClaude};
use tablero::asistente::pendientes::Pendiente;
use tablero::asistente::{Charla, MensajeClaude};

#[tauri::command(rename_all = "snake_case")]
pub async fn claude_seccion(e: Pedido<'_>) -> R<SeccionClaude> {
    datos::claude::seccion(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn claude_mensajes(
    e: Pedido<'_>,
    ambito: String,
    chat_id: Option<String>,
) -> R<Vec<MensajeClaude>> {
    datos::claude::mensajes(e.datos()?, &ambito, chat_id.as_deref()).await
}

/// Lo que va haciendo Claude, como en el panel de cada chat: `chat_id` es el chat desde donde se preguntó o, si se
/// preguntó en la sección Claude, la conversación (`principal`, `etiqueta:<id>`).
#[derive(Clone, Serialize)]
struct Paso {
    chat_id: String,
    texto: String,
    /// 0.4.4 claude: cuántos pasos lleva (el contador de «Pensando…»).
    pasos: u32,
}

#[tauri::command(rename_all = "snake_case")]
pub async fn claude_preguntar(
    app: AppHandle,
    e: Pedido<'_>,
    ambito: String,
    chat_id: Option<String>,
    pregunta: String,
    pantalla: Option<datos::orquestador::Pantalla>,
) -> R<Charla> {
    let id = chat_id.clone().unwrap_or_else(|| ambito.clone());
    // 0.4.4 claude: para avisar de lo que la app hace mientras Claude contesta.
    let avisar = app.clone();
    // 0.4.4 claude: lo seguido del mismo tipo se junta («Leyendo 3 archivos») y cada paso cuenta.
    let progreso = std::sync::Mutex::new(tablero::asistente::progreso::Progreso::default());
    let paso = move |texto: String| {
        let (texto, pasos) = match progreso.lock() {
            Ok(mut p) => (p.sumar(&texto), p.pasos),
            Err(_) => (texto, 0),
        };
        let _ = app.emit(
            "claude-paso",
            Paso {
                chat_id: id.clone(),
                texto,
                pasos,
            },
        );
    };
    let d = e.datos()?;
    // Versión 3.7: desde la barra lateral, lo que el usuario está mirando.
    let pantalla = match &pantalla {
        Some(p) => Some(datos::orquestador::pantalla(d, p).await?),
        None => None,
    };
    let respuesta = datos::claude::preguntar_con(
        d,
        &ambito,
        chat_id.as_deref(),
        pantalla.as_deref(),
        &pregunta,
        &paso,
    );
    if ambito != "principal" {
        return respuesta.await;
    }
    // 0.4.4 claude: «Todo, menos borrar para siempre». Mientras el Claude principal contesta, lo que pide se hace en
    // seguida (`datos::acciones::hacer_directas`) y la pantalla lo muestra («claude-hecho»; «mostrar» abre lo pedido).
    tokio::pin!(respuesta);
    let mut pulso = tokio::time::interval(std::time::Duration::from_millis(250));
    loop {
        tokio::select! {
            r = &mut respuesta => {
                // Lo último que pidió justo al terminar.
                hacer_y_avisar(&avisar, d).await;
                return r;
            }
            _ = pulso.tick() => hacer_y_avisar(&avisar, d).await,
        }
    }
}

/// 0.4.4 claude: hace las acciones directas que esperan y se lo dice a la pantalla.
async fn hacer_y_avisar(app: &AppHandle, d: &datos::Datos) {
    match datos::acciones::hacer_directas(d).await {
        Ok(hechas) => {
            for h in hechas {
                let _ = app.emit("claude-hecho", h);
            }
        }
        Err(e) => tracing::warn!("Claude: no se pudieron hacer sus acciones: {e}"),
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn claude_otra(e: Pedido<'_>, ambito: String) -> R<usize> {
    datos::claude::otra(e.datos()?, &ambito).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn claude_etiqueta(e: Pedido<'_>, etiqueta_id: String, prender: bool) -> R<()> {
    datos::claude::prender_etiqueta(e.datos()?, &etiqueta_id, prender).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn claude_de_chat(
    e: Pedido<'_>,
    chat_id: String,
) -> R<Vec<tablero::asistente::fijas::EtiquetaClaude>> {
    datos::claude::de_chat(e.datos()?, &chat_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn claude_pendientes(e: Pedido<'_>) -> R<Vec<Pendiente>> {
    datos::claude::pendientes(e.datos()?).await
}

/// «Abrir en terminal».
#[tauri::command(rename_all = "snake_case")]
pub async fn claude_terminal(e: Pedido<'_>, ambito: String) -> R<()> {
    datos::claude::abrir_terminal(e.datos()?, &ambito).await
}

/// Versión 3.4: el Vigilante de Claude (la barra de abajo, la sección Claude y Sistema › Claude).
#[tauri::command(rename_all = "snake_case")]
pub async fn vigilante_barra(e: Pedido<'_>) -> R<tablero::asistente::vigilante::Barra> {
    datos::claude::barra_vigilante(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn vigilante_poner(e: Pedido<'_>, prendido: Option<bool>, avisar: Option<bool>) -> R<()> {
    datos::claude::poner_vigilante(e.datos()?, prendido, avisar).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn vigilante_etiqueta(e: Pedido<'_>, etiqueta_id: String, prender: bool) -> R<()> {
    datos::claude::vigilante_etiqueta(e.datos()?, &etiqueta_id, prender).await
}

/// Versión 3.5 (n.º 401): «Abrir en terminal» en un borrador del Vigilante (su sesión, de solo lectura).
#[tauri::command(rename_all = "snake_case")]
pub async fn claude_terminal_borrador(e: Pedido<'_>, propuesta: String) -> R<()> {
    datos::claude::abrir_terminal_borrador(e.datos()?, &propuesta).await
}

/// Versión 3.5 (n.º 402): «Agregar carpeta…» a una etiqueta o subetiqueta, con la ventana de Windows para escoger
/// carpetas (fuera del hilo de la ventana). Devuelve cuántas se agregaron (0 si canceló).
#[tauri::command(rename_all = "snake_case")]
pub async fn claude_agregar_carpetas(e: Pedido<'_>, etiqueta_id: String) -> R<usize> {
    let d = e.datos()?;
    let rutas = tauri::async_runtime::spawn_blocking(|| {
        #[cfg(windows)]
        {
            crate::elegir::carpetas_de_etiqueta()
        }
        #[cfg(not(windows))]
        {
            Vec::<std::path::PathBuf>::new()
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    datos::claude::agregar_carpetas(d, &etiqueta_id, &rutas).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn claude_quitar_carpeta(e: Pedido<'_>, etiqueta_id: String, ruta: String) -> R<()> {
    datos::claude::quitar_carpeta(e.datos()?, &etiqueta_id, &ruta).await
}
