//! Comandos del aviso del paso 4.5h (lo que se trajo del conector viejo de WhatsApp). Lo que hacen está en
//! `datos::conector_viejo`, con su prueba. shortcut: se borran con `whatsapp::conector_viejo`.

use crate::Pedido;
use crate::datos::{self, R};

/// Para «Hoy»: lo que se trajo, si el usuario todavía no vio el aviso, o que no se pudo traer.
#[tauri::command(rename_all = "snake_case")]
pub fn aviso_conector_viejo(e: Pedido<'_>) -> R<Option<datos::conector_viejo::Aviso>> {
    Ok(datos::conector_viejo::aviso(e.datos()?))
}

/// «Entendido».
#[tauri::command(rename_all = "snake_case")]
pub fn conector_viejo_visto(e: Pedido<'_>) -> R<()> {
    datos::conector_viejo::visto(e.datos()?)
}
