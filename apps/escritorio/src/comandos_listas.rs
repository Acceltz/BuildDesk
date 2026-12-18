//! Comandos de la pantalla «Listas» (paso 4.7d). Lo que hacen está en `datos::listas`, con sus pruebas. Lo que pide
//! Claude va por `tablero::asistente::listas::pensar` (sin herramientas; nunca envía).

use std::path::PathBuf;

use serde_json::Value;
use tablero::asistente::listas::{Pedido, pensar};

use crate::Pedido as Estado;
use crate::datos::listas::{
    self as l, Agregados, Aprobado, Borrada, Cambios, Leido, Lista, ListaCorta, Modelo,
};
use crate::datos::{Datos, R};

/// Claude Code del PC, con la carpeta de Claude como lugar de trabajo.
fn claude(
    d: &Datos,
) -> impl Fn(Pedido) -> std::pin::Pin<Box<dyn Future<Output = anyhow::Result<Value>> + Send>> {
    let cwd = d.carpeta.raiz().join("claude");
    let escogido = d.config.claude.programa.clone();
    let modelo = d.config.modelos().listas;
    move |p| Box::pin(pensar(cwd.clone(), escogido.clone(), modelo.clone(), p))
}

/// Versión 3.8 (n.º 552): lee lo que el orquestador pidió leer (la app lo mira cada pocos segundos).
pub async fn leer_lo_pedido(d: &Datos) {
    if let Err(e) = l::leer_pedidas(d, &claude(d)).await {
        tracing::warn!("Listas: no se pudo leer lo que pidió el Claude principal: {e}");
    }
}

#[tauri::command(rename_all = "snake_case")]
pub fn modelos_lista() -> Vec<Modelo> {
    l::modelos()
}

#[tauri::command(rename_all = "snake_case")]
pub async fn listas(e: Estado<'_>) -> R<Vec<ListaCorta>> {
    l::listas(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn crear_lista(
    e: Estado<'_>,
    nombre: String,
    para_que: String,
    etiqueta: String,
    modelo: String,
    columnas: Vec<String>,
) -> R<String> {
    l::crear_lista(
        e.datos()?,
        &nombre,
        &para_que,
        &etiqueta,
        &modelo,
        &columnas,
    )
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ver_lista(e: Estado<'_>, id: String) -> R<Lista> {
    l::ver_lista(e.datos()?, &id).await
}

/// «Agregar carpetas…» o «Agregar archivos…»: la ventana de Windows para escoger (fuera del hilo de la ventana).
#[tauri::command(rename_all = "snake_case")]
pub async fn agregar_a_lista(e: Estado<'_>, id: String, carpetas: bool) -> R<Agregados> {
    let d = e.datos()?;
    let rutas: Vec<PathBuf> = tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        {
            crate::elegir::para_lista(carpetas)
        }
        #[cfg(not(windows))]
        {
            let _ = carpetas;
            Vec::new()
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    if rutas.is_empty() {
        return Ok(Agregados::default());
    }
    l::agregar_archivos(d, &id, &rutas).await
}

/// Versión 3.8 (n.º 554): «Sale desde» de la lista.
#[tauri::command(rename_all = "snake_case")]
pub async fn sale_desde_lista(e: Estado<'_>, id: String, numero: String) -> R<()> {
    l::sale_desde(e.datos()?, &id, &numero).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn agregar_etiqueta_lista(e: Estado<'_>, id: String, etiqueta: String) -> R<usize> {
    l::agregar_etiqueta(e.datos()?, &id, &etiqueta).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn buscar_adjuntos_lista(e: Estado<'_>, id: String, palabras: String) -> R<Agregados> {
    let d = e.datos()?;
    l::buscar_adjuntos(d, &id, &palabras, &claude(d)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn leer_lista(e: Estado<'_>, id: String) -> R<Leido> {
    let d = e.datos()?;
    l::leer_documentos(d, &id, &claude(d)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn guardar_fila_lista(
    e: Estado<'_>,
    id: String,
    fila: String,
    cambios: Cambios,
) -> R<String> {
    l::guardar_fila(e.datos()?, &id, &fila, cambios).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn quitar_fila_lista(e: Estado<'_>, fila: String) -> R<()> {
    l::quitar_fila(e.datos()?, &fila).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn juntar_filas_lista(e: Estado<'_>, id: String, filas: Vec<String>) -> R<String> {
    l::juntar_filas(e.datos()?, &id, &filas).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn escoger_fila_lista(e: Estado<'_>, fila: String, escribirle: bool) -> R<()> {
    l::escoger_fila(e.datos()?, &fila, escribirle).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn revisada_lista(e: Estado<'_>, id: String, si: bool) -> R<()> {
    l::marcar_revisada(e.datos()?, &id, si, &e.motor).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn buscar_otra_vez_lista(e: Estado<'_>, id: String) -> R<()> {
    l::buscar_existentes(e.datos()?, &id, &e.motor).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn caminos_lista(e: Estado<'_>, id: String, orden: Vec<String>) -> R<()> {
    l::poner_caminos(e.datos()?, &id, &orden).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn camino_fila_lista(e: Estado<'_>, fila: String, camino: String) -> R<()> {
    l::camino_fila(e.datos()?, &fila, &camino).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn mensaje_base_lista(e: Estado<'_>, id: String, quien: String, base: String) -> R<()> {
    l::poner_mensaje_base(e.datos()?, &id, &quien, &base).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn base_claude_lista(e: Estado<'_>, id: String) -> R<String> {
    let d = e.datos()?;
    l::base_con_claude(d, &id, &claude(d)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn adaptar_lista(e: Estado<'_>, id: String) -> R<usize> {
    let d = e.datos()?;
    l::adaptar_mensajes(d, &id, &claude(d)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn editar_mensaje_lista(e: Estado<'_>, fila: String, texto: String) -> R<()> {
    l::editar_mensaje(e.datos()?, &fila, &texto).await
}

/// Versión 3.8 (n.º 536): `vistos` es `{fila: el texto que se le mostró al usuario}`.
#[tauri::command(rename_all = "snake_case")]
pub async fn aprobar_lista(
    e: Estado<'_>,
    id: String,
    vistos: std::collections::BTreeMap<String, String>,
) -> R<Aprobado> {
    l::aprobar(e.datos()?, &id, &vistos).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn enviado_lista(e: Estado<'_>, fila: String) -> R<()> {
    l::enviado_a_mano(e.datos()?, &fila).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn respuestas_lista(e: Estado<'_>, id: String) -> R<usize> {
    let d = e.datos()?;
    l::leer_respuestas(d, &id, &claude(d)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn cuadro_lista(e: Estado<'_>, id: String) -> R<String> {
    l::exportar_cuadro(e.datos()?, &id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn borrar_lista(e: Estado<'_>, id: String) -> R<Borrada> {
    l::borrar_lista(e.datos()?, &id).await
}
