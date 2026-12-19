//! Leer una cuenta completa: Recibidos y Enviados por lotes, guardando el cursor después de cada lote
//! (si algo se corta, la próxima vez sigue donde iba). Una cuenta que falla no detiene las demás:
//! el error se anota en la cuenta y se reintenta con espera creciente.

use std::time::Duration;

use chrono::{Months, NaiveDate};
use nucleo::carpeta::Carpeta;
use nucleo::config::Correo as CorreoConfig;
use nucleo::contratos::{self, Contrato};
use nucleo::dias_habiles::Calendario;
use sqlx::SqlitePool;

use crate::clasificar::{Contexto, Regla};
use crate::cuentas::{self, Cuenta};
use crate::guardar::{Destino, Guardado, Guardados, guardar};
use crate::imap::{ImapBuzon, ImapConfig};
use crate::microsoft::{GraphBuzon, GraphConfig};
use crate::{Buzon, CarpetaCorreo, Cursor, Error, Lote, Resultado};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Resumen {
    pub nuevos: usize,
    pub copias: usize,
    pub ya_estaban: usize,
}

/// Paso 4.6a: por qué se detiene la descarga cuando queda poco espacio en el disco. No es una falla de la cuenta: no
/// se anota en ella ni alarga la espera (sigue en la revisión siguiente); «Hoy» ya avisa del espacio.
pub const POCO_ESPACIO: &str = "queda poco espacio en el disco de los datos: la descarga se detuvo y sigue sola cuando haya espacio (libere espacio o borre lo que no necesite en Sistema › Espacio y respaldos)";

/// Lo que comparten todas las cuentas en una revisión.
pub struct Entorno<'a> {
    pub pool: &'a SqlitePool,
    pub datos: &'a Carpeta,
    pub org: &'a str,
    pub config: &'a CorreoConfig,
    pub contratos: Vec<Contrato>,
    pub reglas: Vec<Regla>,
    /// 0.4.5: quién es quién (Contratos › Directorio), para ordenar solo lo que llega.
    pub directorio: nucleo::directorio::Pistas,
    pub calendario: Calendario,
}

impl<'a> Entorno<'a> {
    /// Carga contratos, reglas y festivos de la base.
    pub async fn cargar(
        pool: &'a SqlitePool,
        datos: &'a Carpeta,
        org: &'a str,
        config: &'a CorreoConfig,
    ) -> Resultado<Self> {
        Ok(Self {
            pool,
            datos,
            org,
            config,
            contratos: contratos::lista(pool, org).await?,
            reglas: cuentas::reglas_activas(pool, org).await?,
            directorio: nucleo::directorio::pistas(pool, org).await?,
            calendario: Calendario::desde_base(pool, org).await?,
        })
    }
}

/// Baja todo lo nuevo de una cuenta con el buzón dado.
pub async fn sincronizar<B: Buzon>(
    e: &Entorno<'_>,
    cuenta: &Cuenta,
    buzon: &mut B,
    hoy: NaiveDate,
) -> Resultado<Resumen> {
    // 0 meses = todo el historial: ningún buzón tiene correos de antes de 1990.
    let desde = match e.config.meses_primera_descarga {
        0 => NaiveDate::from_ymd_opt(1990, 1, 1).expect("fecha válida"),
        meses => hoy.checked_sub_months(Months::new(meses)).unwrap_or(hoy),
    };
    let ctx = Contexto {
        cuenta_direccion: &cuenta.direccion,
        cuenta_contrato: cuenta.contrato_id.as_deref(),
        contratos: &e.contratos,
        reglas: &e.reglas,
        directorio: &e.directorio,
        palabras_p1: &e.config.palabras_p1,
        palabras_p2: &e.config.palabras_p2,
        calendario: &e.calendario,
    };
    let destino = Destino {
        pool: e.pool,
        datos: e.datos,
        org: e.org,
    };
    let ya = Guardados {
        pool: e.pool,
        org: e.org,
        cuenta_id: &cuenta.id,
    };
    let mut resumen = Resumen::default();
    // Una carpeta que falla no para las demás (4.4b, punto 4); la cuenta queda con el primer error.
    let mut primer_error = None;
    for carpeta in CarpetaCorreo::TODAS {
        let r = leer_carpeta(
            e,
            cuenta,
            buzon,
            carpeta,
            desde,
            &destino,
            &ctx,
            &ya,
            &mut resumen,
        )
        .await;
        if let Err(err) = r {
            tracing::error!(
                "{}: no se pudo leer la carpeta {}: {err}",
                cuenta.direccion,
                carpeta.como_texto()
            );
            // Con la clave mala (o sin espacio en el disco), las demás carpetas tampoco van a poder.
            let parar = matches!(err, Error::Autenticacion(_)) || poco_espacio(&err);
            primer_error.get_or_insert(err);
            if parar {
                break;
            }
        }
    }
    // También sin nada nuevo: repara lo que quedó sin etiquetar si una revisión anterior se cortó a mitad.
    nucleo::etiquetas::aplicar(e.pool, e.org).await?;
    match primer_error {
        Some(err) => Err(err),
        None => Ok(resumen),
    }
}

/// Lee una carpeta por lotes, guardando el cursor después de cada uno.
#[allow(clippy::too_many_arguments)]
async fn leer_carpeta<B: Buzon>(
    e: &Entorno<'_>,
    cuenta: &Cuenta,
    buzon: &mut B,
    carpeta: CarpetaCorreo,
    desde: NaiveDate,
    destino: &Destino<'_>,
    ctx: &Contexto<'_>,
    ya: &Guardados<'_>,
    resumen: &mut Resumen,
) -> Resultado<()> {
    let mut cursor: Cursor = cuentas::cursor(e.pool, &cuenta.id, carpeta).await?;
    loop {
        // Paso 4.6a: con poco espacio en el disco, la descarga se detiene antes de pedir el lote (no se baja nada
        // para botarlo; el cursor no avanza) y sigue sola cuando vuelva a haber espacio.
        if nucleo::disco::poco_para_bajar(e.datos.raiz()) {
            return Err(Error::Config(POCO_ESPACIO.into()));
        }
        let Lote {
            mensajes,
            cursor: siguiente,
            hay_mas,
            reiniciada,
            saltados,
        } = buzon.lote(carpeta, &cursor, desde, ya).await?;
        if reiniciada {
            tracing::warn!(
                "{}: la carpeta {} cambió en el servidor; se vuelve a cuadrar sin duplicar",
                cuenta.direccion,
                carpeta.como_texto()
            );
        }
        for id in &saltados {
            tracing::warn!(
                "{}: un correo de {} falló dos veces al bajarlo y se deja pasar (id {id})",
                cuenta.direccion,
                carpeta.como_texto()
            );
            let detalle = format!("{} {} {id}", cuenta.direccion, carpeta.como_texto());
            nucleo::base::auditar(e.pool, e.org, "correo", "correo_saltado", Some(&detalle))
                .await?;
        }
        for m in &mensajes {
            match guardar(destino, cuenta, carpeta, m, ctx).await? {
                Guardado::Nuevo => resumen.nuevos += 1,
                Guardado::Copia => resumen.copias += 1,
                Guardado::YaEstaba => resumen.ya_estaban += 1,
            }
        }
        // Las etiquetas por regla (Personal, sobre todo) se ponen ya, no al final de una descarga de horas.
        if !mensajes.is_empty() {
            nucleo::etiquetas::aplicar(e.pool, e.org).await?;
        }
        cuentas::guardar_cursor(e.pool, e.org, &cuenta.id, carpeta, &siguiente).await?;
        // Un servidor que dice «hay más» sin avanzar (la misma página una y otra vez) dejaría la revisión
        // dando vueltas para siempre: se sigue en la próxima revisión.
        let atascado = hay_mas && siguiente == cursor;
        if atascado {
            tracing::warn!(
                "{}: la carpeta {} no avanza en el servidor; se sigue en la próxima revisión",
                cuenta.direccion,
                carpeta.como_texto()
            );
        }
        cursor = siguiente;
        if !hay_mas || atascado {
            break;
        }
    }
    Ok(())
}

/// Revisa una cuenta y anota en ella cómo le fue (estado, último error, errores seguidos).
pub async fn revisar<B: Buzon>(
    e: &Entorno<'_>,
    cuenta: &Cuenta,
    buzon: Resultado<B>,
    hoy: NaiveDate,
) -> Resultado<Resumen> {
    let resultado = match buzon {
        Ok(mut b) => {
            let r = sincronizar(e, cuenta, &mut b, hoy).await;
            b.cerrar().await;
            r
        }
        Err(err) => Err(err),
    };
    match &resultado {
        Ok(r) => {
            cuentas::marcar_bien(e.pool, &cuenta.id).await?;
            tracing::info!(
                "{}: {} nuevos, {} en otra cuenta propia, {} ya estaban",
                cuenta.direccion,
                r.nuevos,
                r.copias,
                r.ya_estaban
            );
        }
        // Poco espacio en el disco: no es de la cuenta (paso 4.6a).
        Err(err) if poco_espacio(err) => {
            tracing::warn!("{}: {err}", cuenta.direccion);
        }
        // La clave se guardó desde otra cuenta de Windows: no es un error de la cuenta (la base es la misma para las
        // dos cuentas de Windows y la otra sí la lee). Se dice por qué y no se anota (4.4b, punto 6).
        Err(err @ Error::Nucleo(nucleo::Error::ClaveAjena(_))) => {
            tracing::warn!(
                "{}: no se lee desde esta cuenta de Windows: {err}",
                cuenta.direccion
            );
        }
        Err(err) => {
            let n = cuentas::marcar_error(e.pool, &cuenta.id, &err.to_string()).await?;
            tracing::error!("{}: {err} (falla n.º {n})", cuenta.direccion);
        }
    }
    resultado
}

fn poco_espacio(err: &Error) -> bool {
    matches!(err, Error::Config(m) if m == POCO_ESPACIO)
}

/// Cuánto esperar antes de revisar otra vez: lo normal si no hay errores; si los hay, 1, 2, 4, 8…
/// minutos, hasta una hora.
pub fn espera(errores_seguidos: i64, minutos_normal: u32) -> Duration {
    if errores_seguidos <= 0 {
        return Duration::from_secs(u64::from(minutos_normal) * 60);
    }
    let minutos = 1u64 << (errores_seguidos - 1).clamp(0, 6);
    Duration::from_secs(minutos.min(60) * 60)
}

/// El buzón de cualquier proveedor.
pub enum Cualquiera {
    Imap(ImapBuzon),
    Microsoft(GraphBuzon),
}

impl Buzon for Cualquiera {
    async fn lote(
        &mut self,
        carpeta: CarpetaCorreo,
        cursor: &Cursor,
        desde: NaiveDate,
        ya: &Guardados<'_>,
    ) -> Resultado<Lote> {
        match self {
            Cualquiera::Imap(b) => b.lote(carpeta, cursor, desde, ya).await,
            Cualquiera::Microsoft(b) => b.lote(carpeta, cursor, desde, ya).await,
        }
    }

    async fn cerrar(&mut self) {
        match self {
            Cualquiera::Imap(b) => b.cerrar().await,
            Cualquiera::Microsoft(b) => b.cerrar().await,
        }
    }
}

/// Configuración IMAP de una cuenta guardada.
pub fn config_imap(cuenta: &Cuenta, clave: String) -> Resultado<ImapConfig> {
    let servidor = cuenta
        .servidor
        .clone()
        .ok_or_else(|| Error::Config(format!("{}: falta el servidor IMAP", cuenta.direccion)))?;
    Ok(ImapConfig {
        tls: !crate::imap::es_local(&servidor),
        puerto: cuenta
            .puerto
            .and_then(|p| u16::try_from(p).ok())
            .unwrap_or(993),
        usuario: cuenta
            .usuario
            .clone()
            .unwrap_or_else(|| cuenta.direccion.clone()),
        servidor,
        clave,
    })
}

/// Arma el buzón de una cuenta con su clave descifrada.
#[cfg(windows)]
pub fn abrir(cuenta: &Cuenta, datos: &Carpeta, config: &CorreoConfig) -> Resultado<Cualquiera> {
    let clave = nucleo::claves::leer(datos, &cuenta.clave)?;
    match cuenta.proveedor.as_str() {
        "microsoft" => {
            let cfg = GraphConfig::de(&config.microsoft)?;
            let datos = datos.clone();
            let nombre = cuenta.clave.clone();
            let guardar = move |nuevo: &str| Ok(nucleo::claves::guardar(&datos, &nombre, nuevo)?);
            Ok(Cualquiera::Microsoft(GraphBuzon::nuevo(
                cfg,
                clave,
                Box::new(guardar),
            )))
        }
        _ => Ok(Cualquiera::Imap(ImapBuzon::nuevo(config_imap(
            cuenta, clave,
        )?))),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn espera_creciente_con_tope_de_una_hora() {
        let min = |n| espera(n, 5).as_secs() / 60;
        assert_eq!(
            [min(0), min(1), min(2), min(3), min(4), min(7), min(30)],
            [5, 1, 2, 4, 8, 60, 60]
        );
    }
}
