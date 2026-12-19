//! Lo que comparten la consola (`builddesk-consola.exe`) y la app de escritorio: abrir la carpeta de datos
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
/// 0.4.4 voz: la voz de Claude (notas de voz de WhatsApp).
pub mod voz_claude;
pub mod whisper;

/// Versión 0.4.1: lo que repetían las pruebas de este paquete (una base vacía en una carpeta de `::pruebas`).
#[cfg(test)]
pub(crate) mod prueba {
    use nucleo::base::{self, SqlitePool};
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    /// Una carpeta de prueba con la base vacía y la configuración de fábrica, que `ajustar` puede cambiar antes
    /// (p. ej. `|c| c.claude.leer = true`). Nada real.
    pub async fn base(
        ajustar: impl FnOnce(&mut Config),
    ) -> (::pruebas::Temporal, Carpeta, SqlitePool, Config) {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let mut config = Config::de_fabrica();
        ajustar(&mut config);
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        (tmp, carpeta, pool, config)
    }

    /// Una consulta de prueba; su primer parámetro (`?` o `?1`) es la organización.
    pub async fn sql(pool: &SqlitePool, org: &str, consulta: &'static str) {
        sqlx::query(consulta).bind(org).execute(pool).await.unwrap();
    }
}
