//! Lo que comparten la consola (`tablero`) y la app de escritorio: abrir la carpeta de datos
//! ([`sesion`]), el servicio que lee correo y WhatsApp ([`servicio`]), exportar ([`exportar`]) y enviar
//! ([`envio`], paso 4.3d, apagado hasta que el usuario lo prenda).

/// Versión 3.9: lo que el Claude principal pide hacer en BuildDesk y espera el «sí» del usuario.
pub mod acciones;
pub mod asistente;
pub mod avisos;
pub mod borrar;
pub mod claude;
pub mod copia;
pub mod documentos;
pub mod envio;
pub mod evidencia;
pub mod exportar;
pub mod listas;
pub mod propuestas;
pub mod servicio;
pub mod sesion;
pub mod stickers;
pub mod whisper;
