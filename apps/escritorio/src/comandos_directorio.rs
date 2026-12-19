//! Versión 0.4.5: los comandos de Contratos › Directorio y de «¿Quién es?». Lo que hacen está en
//! `datos::directorio`, con sus pruebas.

use crate::Pedido;
use crate::datos::directorio::{self as d, EnContrato, Ordenado};
use crate::datos::R;

fn de_quien(de: &Option<(String, String)>) -> Option<(&str, &str)> {
    de.as_ref().map(|(c, q)| (c.as_str(), q.as_str()))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn directorio(e: Pedido<'_>) -> R<d::Directorio> {
    d::directorio(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ficha_directorio(
    e: Pedido<'_>,
    id: Option<String>,
    canal: Option<String>,
    quien: Option<String>,
) -> R<d::FichaDirectorio> {
    d::ficha_directorio(
        e.datos()?,
        id.as_deref().filter(|x| !x.is_empty()),
        canal.as_deref(),
        quien.as_deref(),
    )
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn persona_empresa(
    e: Pedido<'_>,
    id: String,
    de: Option<(String, String)>,
    empresa: Option<String>,
) -> R<String> {
    d::persona_empresa(e.datos()?, &id, de_quien(&de), empresa.as_deref()).await
}

#[allow(clippy::too_many_arguments)]
#[tauri::command(rename_all = "snake_case")]
pub async fn poner_participacion(
    e: Pedido<'_>,
    persona_id: String,
    de: Option<(String, String)>,
    nombre: Option<String>,
    id: Option<String>,
    contrato: String,
    rol: Option<String>,
    empresa: Option<String>,
    desde: Option<String>,
    hasta: Option<String>,
) -> R<Ordenado> {
    d::poner_participacion(
        e.datos()?,
        &persona_id,
        de_quien(&de),
        nombre.as_deref(),
        id.as_deref(),
        &contrato,
        rol.as_deref(),
        empresa.as_deref(),
        desde.as_deref(),
        hasta.as_deref(),
        "manual",
    )
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn quitar_participacion(e: Pedido<'_>, id: String) -> R<()> {
    d::quitar_participacion(e.datos()?, &id).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn guardar_empresa(
    e: Pedido<'_>,
    id: Option<String>,
    nombre: String,
    nit: Option<String>,
    tipo: String,
) -> R<String> {
    d::guardar_empresa(e.datos()?, id.as_deref(), &nombre, nit.as_deref(), &tipo).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn dominio_empresa(
    e: Pedido<'_>,
    empresa_id: String,
    dominio: String,
    poner: bool,
) -> R<()> {
    d::dominio_empresa(e.datos()?, &empresa_id, &dominio, poner).await
}

#[allow(clippy::too_many_arguments)]
#[tauri::command(rename_all = "snake_case")]
pub async fn quien_es(
    e: Pedido<'_>,
    canal: String,
    quien: String,
    persona_id: Option<String>,
    nombre: Option<String>,
    empresa: Option<String>,
    dominio: bool,
    contratos: Vec<EnContrato>,
) -> R<Ordenado> {
    d::quien_es(
        e.datos()?,
        &canal,
        &quien,
        persona_id.as_deref(),
        nombre.as_deref(),
        empresa.as_deref(),
        dominio,
        &contratos,
    )
    .await
}
