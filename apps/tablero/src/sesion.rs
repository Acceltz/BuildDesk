//! Abrir la carpeta de datos para escribir (un solo proceso a la vez) o para leer.

use std::fs::File;

use anyhow::{Context, Result, bail};
use chrono::{Datelike, Local};
use nucleo::base::{self, SqlitePool};
use nucleo::carpeta::Carpeta;
use nucleo::config::Config;
use nucleo::dias_habiles;

/// Primer año con festivos cargados: el del correo más viejo que se baja (todo el historial va desde 1990), para que
/// los plazos de correos viejos también se calculen (4.4b, punto 16).
const PRIMER_ANIO: i32 = 1990;

pub struct Escritor {
    pub carpeta: Carpeta,
    pub config: Config,
    pub pool: SqlitePool,
    _candado: File,
}

impl Escritor {
    /// Otra copia del candado: mientras viva, nadie más escribe en la base, aunque el servicio (dueño del
    /// `Escritor`) ya haya terminado.
    pub fn candado(&self) -> std::io::Result<File> {
        self._candado.try_clone()
    }

    pub fn org(&self) -> &str {
        &self.config.organizacion.id
    }

    /// Versión 3.1: el mismo servicio otra vez, con la base que la app ya tiene abierta y su copia del candado
    /// (después de la pausa del final de «Exportar todo», [`crate::servicio::PAUSA`]), sin cerrar el Tablero.
    pub fn retomar(carpeta: Carpeta, config: Config, pool: SqlitePool, candado: File) -> Escritor {
        Escritor {
            carpeta,
            config,
            pool,
            _candado: candado,
        }
    }
}

/// Para todo lo que escribe: toma el candado (si el servicio o la app están abiertos, se niega), crea
/// la carpeta y config.toml si faltan, abre la base con sus migraciones y carga los festivos.
pub async fn escritor(quien: &str) -> Result<Escritor> {
    abrir(Carpeta::preparar()?, quien).await
}

/// Lo mismo que [`escritor`] en una carpeta ya ubicada (las pruebas usan una temporal).
pub async fn abrir(carpeta: Carpeta, quien: &str) -> Result<Escritor> {
    let candado = match carpeta.bloquear_servicio() {
        Ok(c) => c,
        Err(e @ nucleo::Error::ServicioYaCorriendo(_)) if quien != "servicio" => {
            return Err(anyhow::Error::new(e).context(
                "cierre la app de BuildDesk (o el servicio, con Ctrl+C en su ventana) y vuelva a intentar",
            ));
        }
        Err(e) => return Err(e.into()),
    };
    // Versión 3.1: si quedó lista una copia completa por cargar, se pone ahora, antes de que nadie abra la base.
    crate::copia::terminar_pendiente(&carpeta)
        .context("no se pudo terminar de cargar la copia completa")?;
    let config = Config::cargar_o_rehacer(&carpeta).await?;
    // Antes de actualizar la base a esta versión, una copia (4.4b, punto 8).
    nucleo::respaldo::antes_de_actualizar(&carpeta)
        .await
        .context("no se pudo respaldar la base antes de actualizarla")?;
    let pool = base::abrir(&carpeta.base())
        .await
        .context("al abrir tablero.db")?;
    base::asegurar_organizacion(&pool, &config.organizacion).await?;
    let hoy = Local::now().date_naive();
    dias_habiles::guardar_festivos(
        &pool,
        &config.organizacion.id,
        PRIMER_ANIO.min(hoy.year())..=hoy.year() + 1,
    )
    .await?;
    Ok(Escritor {
        carpeta,
        config,
        pool,
        _candado: candado,
    })
}

/// Para el conector de Claude (`builddesk-consola mcp`): lee y solo escribe propuestas, así que corre con la app abierta
/// (no toma el candado). No crea la carpeta: si falta, hay que abrir el Tablero una vez.
pub async fn para_claude() -> Result<crate::claude::Contexto> {
    let carpeta = Carpeta::ubicar()?;
    if !carpeta.base().is_file() {
        bail!("todavía no hay base de datos: abra BuildDesk una vez");
    }
    let config = Config::cargar(&carpeta.config())?;
    // Paso 4.5j: el conector de la conversación de una etiqueta solo ve lo de esa etiqueta.
    let etiqueta = std::env::var("TABLERO_ETIQUETA")
        .ok()
        .map(|e| e.trim().to_string())
        .filter(|e| !e.is_empty());
    // Versión 3.7: un agente del orquestador sin etiqueta solo ve sus chats (`TABLERO_CHATS`, ids con comas).
    let chats: Option<Vec<String>> = std::env::var("TABLERO_CHATS").ok().map(|c| {
        c.split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect()
    });
    // Versión 3.8: el agente de una lista solo ve esa lista (y gana sobre las otras dos).
    let lista = std::env::var("TABLERO_LISTA")
        .ok()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty());
    let pool = match (&lista, &etiqueta, &chats) {
        (Some(l), _, _) => crate::claude::abrir_para_lista(&carpeta.base(), l).await,
        (None, Some(e), _) => crate::claude::abrir_para_etiqueta(&carpeta.base(), e).await,
        (None, None, Some(c)) => crate::claude::abrir_para_chats(&carpeta.base(), c).await,
        (None, None, None) => base::abrir_sin_migrar(&carpeta.base())
            .await
            .map_err(Into::into),
    }
    .context("al abrir tablero.db")?;
    // Las migraciones son de la app; el conector solo trabaja con una base igual a la que conoce.
    let tiene = base::migraciones_aplicadas(&pool).await?;
    let conoce = base::MIGRACIONES.iter().count() as i64;
    if tiene < conoce {
        bail!("la base es de una versión anterior: abra BuildDesk una vez para ponerla al día");
    }
    if tiene > conoce {
        bail!(
            "este builddesk-consola.exe es más viejo que la app: cierre Claude y vuelva a instalar BuildDesk"
        );
    }
    Ok(crate::claude::Contexto {
        org: config.organizacion.id,
        carpeta,
        pool,
        // Versión 3.4: desde qué chat se preguntó (lo pone el panel; solo se anota en lo que Claude propone).
        desde_chat: std::env::var("TABLERO_DESDE_CHAT")
            .ok()
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty()),
        // Versión 3.7: el Claude principal (el orquestador) tiene además sus herramientas; nunca uno tapado.
        orquestador: etiqueta.is_none()
            && chats.is_none()
            && lista.is_none()
            && std::env::var("TABLERO_ORQUESTADOR").is_ok_and(|v| v.trim() == "1"),
        etiqueta: etiqueta.filter(|_| lista.is_none()),
        // Versión 3.8 (n.º 551): el Opus del Vigilante (lo despierta otra persona) no guarda resúmenes de archivos.
        vigilante: std::env::var("TABLERO_VIGILANTE").is_ok_and(|v| v.trim() == "1"),
        lista,
    })
}

pub struct Lector {
    pub carpeta: Carpeta,
    pub config: Config,
    pub pool: SqlitePool,
}

impl Lector {
    pub fn org(&self) -> &str {
        &self.config.organizacion.id
    }
}

/// Para lo que solo lee: no crea nada y funciona con el servicio corriendo.
pub async fn lector() -> Result<Lector> {
    let carpeta = Carpeta::ubicar()?;
    if !carpeta.base().is_file() {
        bail!(
            "todavía no hay base de datos: corra «builddesk-consola servicio» una vez para crearla"
        );
    }
    let config = Config::cargar(&carpeta.config())?;
    let pool = base::abrir_solo_lectura(&carpeta.base()).await?;
    Ok(Lector {
        carpeta,
        config,
        pool,
    })
}
