//! Versión 3.3 (08-decisiones, n.º 392): las fotos de perfil de los chats (personas y grupos), la versión chica.
//!
//! Se bajan despacio y en segundo plano, una cada [`PAUSA`], mientras el número está conectado: solo las que no se
//! han pedido o que se pidieron hace más de [`VIGENCIA`] (o que WhatsApp avisó que cambiaron, `PictureUpdate`). Una
//! foto que no existe o es privada queda anotada sin archivo y no se vuelve a pedir en cada arranque. Si WhatsApp pide
//! esperar (429), se para hasta la próxima conexión. Quedan en `datos\whatsapp\fotos\<número>\`; Claude no las lee
//! (`whatsapp/**` es privado) y la copia completa no las lleva: se vuelven a bajar.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::Utc;
use nucleo::carpeta::{Carpeta, nombre_seguro};
use tracing::{info, warn};
use whatsapp_rust::http::HttpRequest;
use whatsapp_rust::prelude::*;
use whatsapp_rust::{
    ErrorChainExt, Jid, ProfilePictureLookup, ProfilePictureRequest, ProfilePictureTarget,
    ProfilePictureType,
};

use super::Buzon;
use crate::{Error, Resultado, numeros};

/// Entre una foto y la siguiente: así no se ve como un programa que lo pide todo de una.
pub const PAUSA: std::time::Duration = std::time::Duration::from_secs(5);

/// Cada cuánto se vuelve a mirar una foto (o si ya tiene).
pub const VIGENCIA: chrono::TimeDelta = chrono::TimeDelta::days(7);

/// La carpeta de las fotos de todos los números.
pub fn carpeta(datos: &Carpeta) -> PathBuf {
    datos.raiz().join("whatsapp").join("fotos")
}

/// La carpeta de las fotos de un número (fila de `wa_cuentas`).
pub fn carpeta_de(datos: &Carpeta, cuenta_id: &str) -> PathBuf {
    carpeta(datos).join(nombre_seguro(cuenta_id, "numero"))
}

/// El nombre del archivo de la foto de un chat.
pub fn archivo_de(jid: &str) -> String {
    format!("{}.jpg", nombre_seguro(jid, "chat"))
}

fn iso(f: chrono::DateTime<Utc>) -> String {
    f.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// El próximo chat de este número cuya foto hay que pedir (el más reciente primero).
pub async fn siguiente(
    pool: &nucleo::base::SqlitePool,
    org: &str,
    cuenta_id: &str,
    propio: &str,
) -> Resultado<Option<String>> {
    let vencida = iso(Utc::now() - VIGENCIA);
    let chat: Option<String> = sqlx::query_scalar(
        "SELECT b.jid FROM (
             SELECT DISTINCT CASE WHEN INSTR(n.chat_jid, '/') > 0
                                  THEN SUBSTR(n.chat_jid, 1, INSTR(n.chat_jid, '/') - 1)
                                  ELSE n.chat_jid END AS jid,
                    (SELECT MAX(m.ultimo) FROM wa_motor_chats m
                      WHERE m.organizacion_id = n.organizacion_id AND m.jid = n.chat_jid) AS ultimo
             FROM wa_chat_numeros n WHERE n.organizacion_id = ?1 AND n.numero = ?2) b
         LEFT JOIN wa_fotos f ON f.organizacion_id = ?1 AND f.cuenta_id = ?3 AND f.jid = b.jid
         WHERE (b.jid LIKE '%@s.whatsapp.net' OR b.jid LIKE '%@lid' OR b.jid LIKE '%@g.us')
           AND (f.jid IS NULL OR f.revisada < ?4)
         ORDER BY b.ultimo IS NULL, b.ultimo DESC LIMIT 1",
    )
    .bind(org)
    .bind(propio)
    .bind(cuenta_id)
    .bind(&vencida)
    .fetch_optional(pool)
    .await?;
    Ok(chat)
}

/// Anota lo que se supo de la foto de un chat. `archivo`: `Some(None)` no tiene o es privada; `None` se deja el
/// que estaba (no cambió, o no se pudo pedir).
async fn anotar(
    pool: &nucleo::base::SqlitePool,
    org: &str,
    cuenta_id: &str,
    jid: &str,
    archivo: Option<Option<&str>>,
    foto_id: Option<&str>,
) -> Resultado<()> {
    let cambia = archivo.is_some();
    sqlx::query(
        "INSERT INTO wa_fotos (organizacion_id, cuenta_id, jid, archivo, foto_id, revisada) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT DO UPDATE SET
             archivo = CASE WHEN ?7 THEN excluded.archivo ELSE wa_fotos.archivo END,
             foto_id = CASE WHEN ?7 THEN excluded.foto_id ELSE wa_fotos.foto_id END,
             revisada = excluded.revisada",
    )
    .bind(org)
    .bind(cuenta_id)
    .bind(jid)
    .bind(archivo.flatten())
    .bind(foto_id)
    .bind(iso(Utc::now()))
    .bind(cambia)
    .execute(pool)
    .await?;
    Ok(())
}

/// WhatsApp avisó que cambió la foto de un chat: se vuelve a pedir en la próxima vuelta.
pub async fn cambio(b: &Buzon, cuenta_id: &str, jid: &Jid, cliente: &Arc<Client>) {
    let mut formas = vec![jid.to_non_ad_string()];
    match cliente.get_lid_pn_entry(jid).await {
        Ok(Some(e)) if jid.server.is_lid_family() => {
            formas.push(format!("{}@s.whatsapp.net", e.phone_number))
        }
        Ok(Some(e)) => formas.push(format!("{}@lid", e.lid)),
        _ => {}
    }
    for f in formas {
        if let Err(e) = sqlx::query(
            "UPDATE wa_fotos SET revisada = '' WHERE organizacion_id = ? AND cuenta_id = ? AND jid = ?",
        )
        .bind(&b.org)
        .bind(cuenta_id)
        .bind(&f)
        .execute(&b.pool)
        .await
        {
            warn!("WhatsApp: no se pudo anotar el cambio de una foto: {e}");
        }
    }
    arrancar(b, cuenta_id, cliente);
}

/// Empieza a bajar las fotos que falten de este número, si no se están bajando ya.
pub(super) fn arrancar(b: &Buzon, cuenta_id: &str, cliente: &Arc<Client>) {
    let tablilla = b.panel.tablilla(cuenta_id);
    let Some(dir) = tablilla.dir_fotos() else {
        return;
    };
    if tablilla
        .bajando_fotos
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }
    let (b, cuenta, cliente) = (b.clone(), cuenta_id.to_string(), cliente.clone());
    tokio::spawn(async move {
        if let Err(e) = bajar(&b, &cuenta, &cliente, &dir).await {
            warn!("WhatsApp: se pararon las fotos de perfil: {e}");
        }
        b.panel
            .tablilla(&cuenta)
            .bajando_fotos
            .store(false, std::sync::atomic::Ordering::SeqCst);
    });
}

/// Lo que pasó al pedir una foto.
enum Pedido {
    Lista,
    /// Se cortó la conexión o WhatsApp pidió esperar: se sigue en la próxima conexión.
    Parar,
}

async fn bajar(b: &Buzon, cuenta: &str, cliente: &Arc<Client>, dir: &Path) -> Resultado<()> {
    let tablilla = b.panel.tablilla(cuenta);
    let Some(propio) = super::numero_propio(&b.pool, &b.org, cuenta).await else {
        return Ok(());
    };
    faltantes(b, cuenta, dir).await?;
    let mut bajadas = 0;
    loop {
        tokio::time::sleep(PAUSA).await;
        let sigue = tablilla.cliente().is_some_and(|c| Arc::ptr_eq(&c, cliente));
        if !sigue {
            break;
        }
        let Some(jid) = siguiente(&b.pool, &b.org, cuenta, &propio).await? else {
            break;
        };
        match pedir(b, cuenta, cliente, dir, &jid).await? {
            Pedido::Lista => bajadas += 1,
            Pedido::Parar => break,
        }
    }
    if bajadas > 0 {
        info!("WhatsApp: se revisaron {bajadas} fotos de perfil");
    }
    Ok(())
}

/// Las fotos anotadas cuyo archivo ya no está (la copia completa no las lleva, o se borraron a mano) se vuelven a
/// pedir.
pub async fn faltantes(b: &Buzon, cuenta: &str, dir: &Path) -> Resultado<usize> {
    let anotadas: Vec<(String, String)> = sqlx::query_as(
        "SELECT jid, archivo FROM wa_fotos WHERE organizacion_id = ? AND cuenta_id = ? AND archivo IS NOT NULL",
    )
    .bind(&b.org)
    .bind(cuenta)
    .fetch_all(&b.pool)
    .await?;
    let mut n = 0;
    for (jid, archivo) in anotadas {
        if !dir.join(&archivo).is_file() {
            sqlx::query(
                "UPDATE wa_fotos SET archivo = NULL, foto_id = NULL, revisada = ''
                 WHERE organizacion_id = ? AND cuenta_id = ? AND jid = ?",
            )
            .bind(&b.org)
            .bind(cuenta)
            .bind(&jid)
            .execute(&b.pool)
            .await?;
            n += 1;
        }
    }
    Ok(n)
}

/// Pide la foto chica de un chat y la guarda.
async fn pedir(
    b: &Buzon,
    cuenta: &str,
    cliente: &Client,
    dir: &Path,
    chat: &str,
) -> Resultado<Pedido> {
    let base = numeros::jid_de(chat);
    let Ok(jid) = base.parse::<Jid>() else {
        anotar(&b.pool, &b.org, cuenta, base, Some(None), None).await?;
        return Ok(Pedido::Lista);
    };
    let destino = if jid.server.as_str() == "g.us" {
        ProfilePictureTarget::Group(&jid)
    } else {
        ProfilePictureTarget::Contact(&jid)
    };
    let archivo = archivo_de(base);
    let ruta = dir.join(&archivo);
    let antes: Option<Option<String>> = sqlx::query_scalar(
        "SELECT foto_id FROM wa_fotos WHERE organizacion_id = ? AND cuenta_id = ? AND jid = ? AND archivo IS NOT NULL",
    )
    .bind(&b.org)
    .bind(cuenta)
    .bind(base)
    .fetch_optional(&b.pool)
    .await?;
    // Solo se puede responder «no cambió» si la foto sigue en el disco.
    let antes = antes.flatten().filter(|_| ruta.is_file());
    let pedido = ProfilePictureRequest::new(destino, ProfilePictureType::Preview)
        .existing_id(antes.as_deref())
        .timeout(Some(std::time::Duration::from_secs(20)));
    match cliente.pictures().lookup(pedido).await {
        Ok(ProfilePictureLookup::Found(p)) => {
            let r = cliente
                .http_client()
                .execute(HttpRequest::get(&p.url))
                .await;
            match r {
                Ok(r) if r.status_code == 200 && !r.body.is_empty() => {
                    std::fs::create_dir_all(dir).map_err(|fuente| Error::Archivo {
                        ruta: dir.to_path_buf(),
                        fuente,
                    })?;
                    // Primero a un archivo aparte y luego en su lugar: la pantalla nunca lee una foto a medias.
                    let parcial = ruta.with_extension("parcial");
                    std::fs::write(&parcial, &r.body)
                        .and_then(|()| std::fs::rename(&parcial, &ruta))
                        .map_err(|fuente| Error::Archivo {
                            ruta: ruta.clone(),
                            fuente,
                        })?;
                    anotar(
                        &b.pool,
                        &b.org,
                        cuenta,
                        base,
                        Some(Some(&archivo)),
                        Some(&p.id),
                    )
                    .await?;
                }
                // La dirección de la foto no sirvió: se intenta en la próxima vuelta.
                _ => anotar(&b.pool, &b.org, cuenta, base, None, None).await?,
            }
            Ok(Pedido::Lista)
        }
        Ok(ProfilePictureLookup::Unchanged) => {
            anotar(&b.pool, &b.org, cuenta, base, None, None).await?;
            Ok(Pedido::Lista)
        }
        // No tiene foto o es privada (404, 401, 403): se anota para no pedirla en cada arranque.
        Ok(_) => {
            let _ = std::fs::remove_file(&ruta);
            anotar(&b.pool, &b.org, cuenta, base, Some(None), None).await?;
            Ok(Pedido::Lista)
        }
        Err(e) => {
            let esperar = e.server_rejection().is_some_and(|r| r.code == 429);
            if esperar || e.is_transport_unavailable() || e.is_timeout() || !cliente.is_logged_in()
            {
                warn!("WhatsApp: las fotos de perfil siguen en la próxima conexión: {e}");
                return Ok(Pedido::Parar);
            }
            // Otro error con esta foto: se salta hasta la próxima revisión.
            anotar(&b.pool, &b.org, cuenta, base, None, None).await?;
            Ok(Pedido::Lista)
        }
    }
}
