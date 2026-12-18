//! Versión 3.8 (paso 4.7e): comandos de la cola de envío de las listas. Lo que hacen está en `datos::cola`, con sus
//! pruebas.

use crate::Pedido;
use crate::datos::R;
use crate::datos::cola;
use tablero::envio::cola::{EnCola, Encolado, Vista};

#[tauri::command(rename_all = "snake_case")]
pub async fn cola_vista(e: Pedido<'_>) -> R<Vista> {
    cola::vista(e.datos()?).await
}

/// Para las listas: pone en la cola los mensajes aprobados de una lista (`{ listaId }`); devuelve cuántos quedaron
/// (`puestas`) y los que no entraron (`fuera`: nombre y porqué).
#[tauri::command]
pub async fn cola_encolar_lista(e: Pedido<'_>, lista_id: String) -> R<Encolado> {
    cola::encolar_lista(e.datos()?, &lista_id).await
}

/// Para las listas: cómo está en la cola cada fila de una lista (`{ listaId }`): «En cola», «Enviando», «¿Salió?»…
#[tauri::command]
pub async fn cola_filas_lista(
    e: Pedido<'_>,
    lista_id: String,
) -> R<std::collections::BTreeMap<String, EnCola>> {
    cola::filas_de_lista(e.datos()?, &lista_id).await
}

#[tauri::command(rename_all = "snake_case")]
pub fn cola_guardar_horario(e: Pedido<'_>, horario: nucleo::config::Cola) -> R<()> {
    cola::guardar_horario(e.datos()?, horario)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn cola_pausar(e: Pedido<'_>) -> R<()> {
    cola::pausar(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn cola_seguir(e: Pedido<'_>) -> R<()> {
    cola::seguir(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn cola_cancelar(e: Pedido<'_>) -> R<u64> {
    cola::cancelar(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn cola_marcar_enviado(e: Pedido<'_>, id: String) -> R<()> {
    cola::marcar_enviado(e.datos()?, &id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn cola_volver(e: Pedido<'_>, id: String) -> R<()> {
    cola::volver(e.datos()?, &id).await
}
