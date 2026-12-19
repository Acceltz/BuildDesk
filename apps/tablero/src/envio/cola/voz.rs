//! 0.4.4 voz: las notas de voz de Claude («un modelo de voz para claude en caso de que yo quiera que le mandes un audio
//! a alguien»). Salen solo por la cola de envío (`envio_cola`, migración 0048, `origen` = 'voz', sin lista ni fila) y
//! por `envio::por_cola_nota`, que mira el interruptor:
//!
//! - [`guardar`] deja la nota preparada (el .ogg en `datos\voz-claude\audios` y su fila en `voz_audios`).
//! - [`encolar`] la pone en la cola «Por salir» un rato ([`por_salir_hasta`]: un minuto más lo que dura), para que el
//!   usuario la escuche y, si quiere, la cancele ([`cancelar`]). Sale por la misma regla de enviar de Claude: solo si
//!   el usuario se lo pidió (eso lo mira quien la pone en la cola, no la cola).
//! - [`una`] la manda cuando le toca: antes que lo de las listas y sin su horario ni su espera al azar (el usuario la
//!   pidió ahora), pero respeta la pausa de la cola y el interruptor. Nunca sale dos veces (se aparta «enviando»).

use std::path::Path;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Duration, Utc};
use nucleo::base::{self, SqlitePool};
use nucleo::config::Config;
use serde::Serialize;
use tracing::{error, info};

use super::{Canales, Vuelta, fecha, frenar, freno, leer_fecha, quiza_salio};
use crate::voz_claude::{self, Nota};

/// Lo que se guarda de una nota preparada sin mandar: después de esto se borra (si no está en la cola).
const DIAS_SIN_MANDAR: i64 = 7;

/// Una nota preparada.
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
pub struct Audio {
    pub id: String,
    pub chat_id: String,
    /// La ruta del .ogg dentro de `datos` («voz-claude/audios/<id>.ogg»), para escucharla.
    pub archivo: String,
    pub texto: String,
    pub voz: i64,
    pub segundos: i64,
}

/// Hasta cuándo queda «Por salir» una nota de `segundos`: un minuto más lo que dura (para escucharla entera).
pub fn por_salir_hasta(ahora: DateTime<Utc>, segundos: u32) -> DateTime<Utc> {
    ahora + Duration::seconds(60 + i64::from(segundos))
}

/// Guarda la nota preparada para el chat `chat_id`: el archivo y su fila. De paso borra las que se prepararon hace más
/// de [`DIAS_SIN_MANDAR`] días y no están esperando en la cola, y los archivos que ya no tienen fila.
#[allow(clippy::too_many_arguments)]
pub async fn guardar(
    pool: &SqlitePool,
    datos: &Path,
    org: &str,
    chat_id: &str,
    texto: &str,
    voz: u8,
    velocidad: f32,
    nota: &Nota,
) -> Result<Audio> {
    let existe: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM wa_chats WHERE organizacion_id = ? AND id = ?)",
    )
    .bind(org)
    .bind(chat_id)
    .fetch_one(pool)
    .await?;
    if !existe {
        bail!("Ese chat de WhatsApp ya no está en BuildDesk.");
    }
    limpiar(pool, datos, org).await;
    let id = uuid::Uuid::new_v4().to_string();
    let archivo = format!("{}/{}/{id}.ogg", voz_claude::CARPETA, voz_claude::AUDIOS);
    let ruta = nucleo::carpeta::dentro(datos, &archivo).context("ruta de la nota")?;
    std::fs::create_dir_all(ruta.parent().context("ruta de la nota")?)?;
    std::fs::write(&ruta, &nota.ogg).context("no se pudo guardar la nota de voz")?;
    let texto = voz_claude::limpio(texto);
    let r = sqlx::query(
        "INSERT INTO voz_audios (id, organizacion_id, chat_id, archivo, texto, voz, velocidad, segundos, forma, creado)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(org)
    .bind(chat_id)
    .bind(&archivo)
    .bind(&texto)
    .bind(i64::from(voz))
    .bind(f64::from(velocidad))
    .bind(i64::from(nota.segundos))
    .bind(&nota.forma)
    .bind(base::ahora())
    .execute(pool)
    .await;
    if let Err(e) = r {
        let _ = std::fs::remove_file(&ruta);
        return Err(e.into());
    }
    Ok(Audio {
        id,
        chat_id: chat_id.to_string(),
        archivo,
        texto,
        voz: i64::from(voz),
        segundos: i64::from(nota.segundos),
    })
}

/// Borra lo viejo que nunca salió (ni espera en la cola) y los archivos sin fila. Si algo falla, no importa: se
/// vuelve a intentar con la próxima nota.
async fn limpiar(pool: &SqlitePool, datos: &Path, org: &str) {
    let hace = fecha(Utc::now() - Duration::days(DIAS_SIN_MANDAR));
    let _ = sqlx::query(
        "DELETE FROM voz_audios WHERE organizacion_id = ? AND creado < ?
           AND NOT EXISTS (SELECT 1 FROM envio_cola c WHERE c.audio_id = voz_audios.id
                           AND c.estado IN ('en_cola', 'enviando', 'dudoso'))",
    )
    .bind(org)
    .bind(&hace)
    .execute(pool)
    .await;
    let Ok(guardados) = sqlx::query_scalar::<_, String>("SELECT archivo FROM voz_audios")
        .fetch_all(pool)
        .await
    else {
        return;
    };
    let dir = voz_claude::carpeta(datos).join(voz_claude::AUDIOS);
    let Ok(leer) = std::fs::read_dir(&dir) else {
        return;
    };
    for e in leer.flatten() {
        let nombre = e.file_name().to_string_lossy().to_string();
        let archivo = format!("{}/{}/{nombre}", voz_claude::CARPETA, voz_claude::AUDIOS);
        if !guardados.contains(&archivo) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Pone en la cola la nota `audio_id` para su chat: queda «Por salir» hasta `sale`. Devuelve el id en la cola. No la
/// pone dos veces.
pub async fn encolar(
    pool: &SqlitePool,
    org: &str,
    audio_id: &str,
    sale: DateTime<Utc>,
) -> Result<String> {
    let fila: Option<(String, String, Option<String>, String)> = sqlx::query_as(
        "SELECT a.chat_id, w.canal_id, w.nombre, a.texto FROM voz_audios a
         JOIN wa_chats w ON w.organizacion_id = a.organizacion_id AND w.id = a.chat_id
         WHERE a.organizacion_id = ? AND a.id = ?",
    )
    .bind(org)
    .bind(audio_id)
    .fetch_optional(pool)
    .await?;
    let Some((chat_id, jid, nombre, texto)) = fila else {
        bail!("Esa nota de voz ya no está (o su chat se borró).");
    };
    // 0.4.4 revisión: la misma nota (mismo chat y mismo texto) no sale dos veces, aunque sea otra preparada.
    let repetida: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM envio_cola
                        WHERE organizacion_id = ? AND origen = 'voz' AND chat_id = ? AND texto = ?
                          AND (estado IN ('en_cola', 'enviando')
                               OR (estado IN ('enviado', 'dudoso') AND COALESCE(enviado, intentado, creado) >= ?)))",
    )
    .bind(org)
    .bind(&chat_id)
    .bind(&texto)
    .bind(fecha(Utc::now() - super::de_claude::REPETIDO))
    .fetch_one(pool)
    .await?;
    if repetida {
        bail!(
            "Esa misma nota de voz a ese chat ya está en la cola o ya salió hace un momento: no la repita. Dígale al \
             usuario que ya va (o que ya salió)."
        );
    }
    let id = uuid::Uuid::new_v4().to_string();
    let puesta = sqlx::query(
        "INSERT INTO envio_cola (id, organizacion_id, origen, canal, destino, chat_id, nombre, texto, estado, creado,
                                 sale, audio_id)
         SELECT ?, ?, 'voz', 'whatsapp', ?, ?, ?, ?, 'en_cola', ?, ?, ?
         WHERE NOT EXISTS (SELECT 1 FROM envio_cola WHERE audio_id = ? AND estado IN ('en_cola', 'enviando', 'dudoso'))",
    )
    .bind(&id)
    .bind(org)
    .bind(&jid)
    .bind(&chat_id)
    .bind(nombre.as_deref().unwrap_or(jid.split('@').next().unwrap_or_default()))
    .bind(&texto)
    .bind(base::ahora())
    .bind(fecha(sale))
    .bind(audio_id)
    .bind(audio_id)
    .execute(pool)
    .await?
    .rows_affected();
    if puesta == 0 {
        bail!("Esa nota de voz ya está en la cola.");
    }
    let _ = base::auditar(
        pool,
        org,
        "claude",
        "voz_claude_en_cola",
        Some(&format!(
            "Nota de voz de Claude en la cola, a pedido del usuario ({id})."
        )),
    )
    .await;
    Ok(id)
}

/// Una nota en la cola, para la pantalla («Por salir», con «Escuchar» y «Cancelar»).
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
pub struct EnCola {
    pub id: String,
    pub chat_id: Option<String>,
    pub nombre: String,
    pub texto: String,
    /// en_cola, enviando, dudoso, enviado, fallo o cancelado.
    pub estado: String,
    /// Cuándo sale (UTC).
    pub sale: Option<String>,
    /// La ruta del .ogg dentro de `datos` (vacía si la nota ya no está).
    pub archivo: String,
    pub segundos: i64,
    pub error: Option<String>,
    pub enviado: Option<String>,
    pub creado: String,
}

/// Las notas de la cola: lo que espera o se está mandando y lo de las últimas `horas`; de un chat o de todos.
pub async fn en_cola(
    pool: &SqlitePool,
    org: &str,
    chat_id: Option<&str>,
    horas: i64,
) -> Result<Vec<EnCola>> {
    Ok(sqlx::query_as(
        "SELECT c.id, c.chat_id, c.nombre, c.texto, c.estado, c.sale, COALESCE(a.archivo, '') AS archivo,
                COALESCE(a.segundos, 0) AS segundos, c.error, c.enviado, c.creado
         FROM envio_cola c LEFT JOIN voz_audios a ON a.id = c.audio_id
         WHERE c.organizacion_id = ?1 AND c.origen = 'voz' AND (?2 IS NULL OR c.chat_id = ?2)
           AND (c.estado IN ('en_cola', 'enviando', 'dudoso') OR c.creado >= ?3)
         ORDER BY c.creado DESC, c.rowid DESC LIMIT 30",
    )
    .bind(org)
    .bind(chat_id)
    .bind(fecha(Utc::now() - Duration::hours(horas)))
    .fetch_all(pool)
    .await?)
}

/// «Cancelar» de una nota: solo si todavía espera (la que ya se está mandando, no).
pub async fn cancelar(pool: &SqlitePool, org: &str, id: &str) -> Result<()> {
    let n = sqlx::query(
        "UPDATE envio_cola SET estado = 'cancelado', error = 'Lo canceló usted.'
         WHERE organizacion_id = ? AND id = ? AND origen = 'voz' AND estado = 'en_cola'",
    )
    .bind(org)
    .bind(id)
    .execute(pool)
    .await?
    .rows_affected();
    if n == 0 {
        bail!("Esa nota de voz ya salió, se está enviando o ya se canceló.");
    }
    let _ = base::auditar(pool, org, "usuario", "voz_claude_cancelada", Some(id)).await;
    Ok(())
}

/// Cuándo le toca a la próxima nota que espera (para que la cola no duerma de más).
pub async fn proxima(pool: &SqlitePool, org: &str) -> Result<Option<DateTime<Utc>>> {
    let s: Option<String> = sqlx::query_scalar(
        "SELECT MIN(COALESCE(sale, creado)) FROM envio_cola
         WHERE organizacion_id = ? AND origen = 'voz' AND estado = 'en_cola'",
    )
    .bind(org)
    .fetch_one(pool)
    .await?;
    Ok(s.as_deref().and_then(leer_fecha))
}

#[derive(sqlx::FromRow)]
struct Turno {
    id: String,
    destino: String,
    archivo: Option<String>,
    segundos: Option<i64>,
    forma: Option<Vec<u8>>,
}

/// Si a una nota ya le toca (`sale` pasó), la manda (una sola). `None`: no hay ninguna a la que le toque. La pausa la
/// mira quien llama ([`super::una_vuelta`]).
pub async fn una<C: Canales>(
    pool: &SqlitePool,
    config: &Config,
    canales: &C,
    ahora: DateTime<Utc>,
) -> Result<Option<Vuelta>> {
    let org = config.organizacion.id.as_str();
    let turno: Option<Turno> = sqlx::query_as(
        "SELECT c.id, c.destino, a.archivo, a.segundos, a.forma
         FROM envio_cola c LEFT JOIN voz_audios a ON a.id = c.audio_id
         WHERE c.organizacion_id = ? AND c.origen = 'voz' AND c.estado = 'en_cola' AND COALESCE(c.sale, c.creado) <= ?
         ORDER BY COALESCE(c.sale, c.creado), c.rowid LIMIT 1",
    )
    .bind(org)
    .bind(fecha(ahora))
    .fetch_optional(pool)
    .await?;
    let Some(t) = turno else {
        return Ok(None);
    };
    let (Some(archivo), Some(segundos), Some(forma)) = (t.archivo, t.segundos, t.forma) else {
        sqlx::query(
            "UPDATE envio_cola SET estado = 'cancelado', error = 'No salió: la nota de voz ya no está.'
             WHERE id = ? AND estado = 'en_cola'",
        )
        .bind(&t.id)
        .execute(pool)
        .await?;
        return Ok(Some(Vuelta::Cancelado(t.id)));
    };
    if !config.envio_actual().prendido {
        return Ok(Some(Vuelta::Apagado));
    }
    if let Some(motivo) = canales.aviso_whatsapp(&t.destino, None).await {
        frenar(pool, org, &motivo).await?;
        return Ok(Some(Vuelta::Frenada(motivo)));
    }
    let apartado = sqlx::query(
        "UPDATE envio_cola SET estado = 'enviando', intentos = intentos + 1, intentado = ?
         WHERE id = ? AND estado = 'en_cola'",
    )
    .bind(fecha(ahora))
    .bind(&t.id)
    .execute(pool)
    .await?
    .rows_affected();
    if apartado != 1 {
        return Ok(Some(Vuelta::Vacia));
    }
    let r = canales
        .whatsapp_nota(config, &t.destino, &archivo, segundos.max(0) as u32, &forma)
        .await;
    match r {
        Ok(()) => {
            sqlx::query(
                "UPDATE envio_cola SET estado = 'enviado', enviado = ?, error = NULL WHERE id = ?",
            )
            .bind(fecha(ahora))
            .bind(&t.id)
            .execute(pool)
            .await?;
            info!("Cola de envío: salió una nota de voz de Claude");
            Ok(Some(Vuelta::Salio(t.id)))
        }
        Err(e) => {
            let texto = format!("{e:#}");
            if let Some(motivo) = freno("whatsapp", &texto) {
                sqlx::query("UPDATE envio_cola SET estado = 'en_cola', error = ? WHERE id = ?")
                    .bind(&texto)
                    .bind(&t.id)
                    .execute(pool)
                    .await?;
                frenar(pool, org, motivo).await?;
                return Ok(Some(Vuelta::Frenada(motivo.to_string())));
            }
            let estado = if quiza_salio(&texto) {
                "dudoso"
            } else {
                "fallo"
            };
            sqlx::query("UPDATE envio_cola SET estado = ?, error = ? WHERE id = ?")
                .bind(estado)
                .bind(&texto)
                .bind(&t.id)
                .execute(pool)
                .await?;
            error!("Cola de envío: una nota de voz de Claude no salió");
            Ok(Some(Vuelta::NoSalio(t.id)))
        }
    }
}

/// Lee la nota guardada en `datos` para mandarla.
pub fn leer(datos: &Path, archivo: &str, segundos: u32, forma: &[u8]) -> Result<Nota> {
    let ruta =
        nucleo::carpeta::dentro(datos, archivo).context("la nota de voz no está en BuildDesk")?;
    let ogg = std::fs::read(&ruta).context("la nota de voz ya no está en el PC")?;
    Ok(Nota {
        ogg,
        segundos,
        forma: forma.to_vec(),
    })
}

#[cfg(test)]
mod pruebas {
    use super::super::una_vuelta;
    use super::*;
    use chrono::{FixedOffset, TimeZone};
    use correo::envio::Borrador;
    use whatsapp::motor::salida::{Hecho, Mentira};

    /// Los canales de estas pruebas: la nota sale por `envio::por_cola_nota` con la salida de mentira (nada sale de
    /// este PC); texto y correo no se usan.
    struct Prueba {
        pool: SqlitePool,
        datos: std::path::PathBuf,
        salida: Mentira,
    }

    impl Canales for Prueba {
        async fn aviso_whatsapp(&self, _: &str, _: Option<&str>) -> Option<String> {
            None
        }
        async fn whatsapp(&self, _: &Config, _: &str, _: &str, _: Option<&str>) -> Result<()> {
            bail!("en estas pruebas solo salen notas de voz")
        }
        async fn correo(&self, _: &Config, _: &str, _: &Borrador) -> Result<()> {
            bail!("en estas pruebas solo salen notas de voz")
        }
        async fn whatsapp_nota(
            &self,
            config: &Config,
            jid: &str,
            archivo: &str,
            segundos: u32,
            forma: &[u8],
        ) -> Result<()> {
            let nota = leer(&self.datos, archivo, segundos, forma)?;
            crate::envio::por_cola_nota(&self.pool, config, &self.salida, jid, &nota).await?;
            Ok(())
        }
    }

    fn nota() -> Nota {
        Nota {
            ogg: b"OggS de mentira".to_vec(),
            segundos: 4,
            forma: vec![50; 64],
        }
    }

    async fn base() -> (::pruebas::Temporal, Prueba, Config) {
        let (tmp, _, pool, config) = crate::prueba::base(|c| {
            c.envio.prendido = true;
            c.whatsapp.motor = true;
        })
        .await;
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
             VALUES ('w1', ?1, '573000000001@s.whatsapp.net', 'Ferretería', 0, 'x')",
        )
        .bind(&config.organizacion.id)
        .execute(&pool)
        .await
        .unwrap();
        let p = Prueba {
            pool,
            datos: tmp.path().to_path_buf(),
            salida: Mentira::default(),
        };
        (tmp, p, config)
    }

    /// Preparar, poner en la cola «Por salir», cancelar y mandar: sale una sola vez, como nota de voz, solo cuando le
    /// toca, por la salida de mentira.
    #[tokio::test]
    async fn la_nota_sale_por_la_cola_cuando_le_toca_y_una_sola_vez() {
        let (tmp, p, config) = base().await;
        let (pool, org) = (&p.pool, config.organizacion.id.clone());
        let a = guardar(
            pool,
            tmp.path(),
            &org,
            "w1",
            " Buenos  días ",
            0,
            1.0,
            &nota(),
        )
        .await
        .unwrap();
        assert_eq!((a.texto.as_str(), a.segundos), ("Buenos días", 4));
        assert_eq!(
            std::fs::read(tmp.path().join(&a.archivo)).unwrap(),
            nota().ogg
        );
        assert!(
            guardar(pool, tmp.path(), &org, "otro", "x", 0, 1.0, &nota())
                .await
                .is_err()
        );

        let ahora = Utc.with_ymd_and_hms(2026, 12, 18, 10, 0, 0).unwrap();
        let sale = por_salir_hasta(ahora, 4);
        assert_eq!(sale, ahora + Duration::seconds(64));
        let id = encolar(pool, &org, &a.id, sale).await.unwrap();
        assert!(
            encolar(pool, &org, &a.id, sale).await.is_err(),
            "no dos veces"
        );
        let lista = en_cola(pool, &org, Some("w1"), 24).await.unwrap();
        assert_eq!(lista.len(), 1);
        assert_eq!(
            (
                lista[0].estado.as_str(),
                lista[0].archivo.as_str(),
                lista[0].nombre.as_str()
            ),
            ("en_cola", a.archivo.as_str(), "Ferretería")
        );
        assert!(
            en_cola(pool, &org, Some("otro"), 24)
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(proxima(pool, &org).await.unwrap(), Some(sale));

        // Todavía «Por salir»: no sale.
        assert_eq!(una(pool, &config, &p, ahora).await.unwrap(), None);
        // Le tocó: sale como nota de voz, con su archivo.
        let v = una(pool, &config, &p, sale).await.unwrap();
        assert_eq!(v, Some(Vuelta::Salio(id.clone())));
        assert_eq!(
            p.salida.hechos(),
            [Hecho::NotaDeVoz {
                chat: "573000000001@s.whatsapp.net".into(),
                ogg: nota().ogg,
                segundos: 4,
            }]
        );
        assert_eq!(
            una(pool, &config, &p, sale).await.unwrap(),
            None,
            "una sola vez"
        );
        assert!(cancelar(pool, &org, &id).await.is_err(), "ya salió");

        // Otra, cancelada antes de salir: no sale nunca.
        let b = guardar(pool, tmp.path(), &org, "w1", "Otra", 5, 1.2, &nota())
            .await
            .unwrap();
        let id_b = encolar(pool, &org, &b.id, sale).await.unwrap();
        cancelar(pool, &org, &id_b).await.unwrap();
        assert_eq!(
            una(pool, &config, &p, sale + Duration::hours(1))
                .await
                .unwrap(),
            None
        );
        assert_eq!(p.salida.hechos().len(), 1);
    }

    /// Con el envío apagado espera (no sale ni se pierde); la pausa de la cola también la frena; y por la vuelta de
    /// siempre sale aunque no haya nada de las listas.
    #[tokio::test]
    async fn respeta_el_interruptor_y_la_pausa() {
        let (tmp, p, mut config) = base().await;
        let (pool, org) = (&p.pool, config.organizacion.id.clone());
        let a = guardar(pool, tmp.path(), &org, "w1", "Hola", 0, 1.0, &nota())
            .await
            .unwrap();
        let ahora = Utc::now();
        let id = encolar(pool, &org, &a.id, ahora).await.unwrap();
        config.envio.prendido = false;
        assert_eq!(
            una(pool, &config, &p, ahora).await.unwrap(),
            Some(Vuelta::Apagado)
        );
        assert!(p.salida.hechos().is_empty());
        config.envio.prendido = true;
        super::super::pausar(pool, &org).await.unwrap();
        let local = FixedOffset::west_opt(5 * 3600).unwrap();
        assert_eq!(
            una_vuelta(pool, &config, &p, ahora.with_timezone(&local))
                .await
                .unwrap(),
            Vuelta::EnPausa
        );
        super::super::seguir(pool, &org).await.unwrap();
        assert_eq!(
            una_vuelta(pool, &config, &p, ahora.with_timezone(&local))
                .await
                .unwrap(),
            Vuelta::Salio(id)
        );
        assert_eq!(p.salida.hechos().len(), 1);
        // La pantalla de la cola la muestra (sin lista).
        let v = super::super::vista(pool, &config, ahora.with_timezone(&local))
            .await
            .unwrap();
        assert_eq!(v.ultimos.len(), 1);
        assert_eq!(v.ultimos[0].lista, "Nota de voz de Claude");
    }

    /// 0.4.4 revisión: la misma nota (mismo chat y mismo texto) no sale dos veces aunque se haya preparado otra vez;
    /// otro texto sí.
    #[tokio::test]
    async fn la_misma_nota_no_sale_dos_veces() {
        let (tmp, p, config) = base().await;
        let (pool, org) = (&p.pool, config.organizacion.id.clone());
        let sale = Utc::now() + Duration::seconds(60);
        let a = guardar(pool, tmp.path(), &org, "w1", "Hola", 0, 1.0, &nota())
            .await
            .unwrap();
        let b = guardar(pool, tmp.path(), &org, "w1", " Hola ", 3, 1.0, &nota())
            .await
            .unwrap();
        let c = guardar(pool, tmp.path(), &org, "w1", "Chao", 0, 1.0, &nota())
            .await
            .unwrap();
        encolar(pool, &org, &a.id, sale).await.unwrap();
        let e = encolar(pool, &org, &b.id, sale)
            .await
            .unwrap_err()
            .to_string();
        assert!(e.contains("no la repita"), "{e}");
        encolar(pool, &org, &c.id, sale).await.unwrap();
    }

    /// Si la nota ya no está (se borró el chat), lo que esperaba se cancela solo y no sale nada.
    #[tokio::test]
    async fn sin_la_nota_no_sale_nada() {
        let (tmp, p, config) = base().await;
        let (pool, org) = (&p.pool, config.organizacion.id.clone());
        let a = guardar(pool, tmp.path(), &org, "w1", "Hola", 0, 1.0, &nota())
            .await
            .unwrap();
        let ahora = Utc::now();
        let id = encolar(pool, &org, &a.id, ahora).await.unwrap();
        sqlx::query("DELETE FROM wa_chats")
            .execute(pool)
            .await
            .unwrap();
        assert_eq!(
            una(pool, &config, &p, ahora).await.unwrap(),
            Some(Vuelta::Cancelado(id))
        );
        assert!(p.salida.hechos().is_empty());
        // Un archivo sin fila se borra al preparar la próxima.
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, creado)
             VALUES ('w2', ?1, '573000000002@s.whatsapp.net', 0, 'x')",
        )
        .bind(&org)
        .execute(pool)
        .await
        .unwrap();
        assert!(tmp.path().join(&a.archivo).exists());
        guardar(pool, tmp.path(), &org, "w2", "Otra", 0, 1.0, &nota())
            .await
            .unwrap();
        assert!(!tmp.path().join(&a.archivo).exists());
    }
}
