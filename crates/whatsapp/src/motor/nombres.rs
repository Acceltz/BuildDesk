//! Versión 3.3 (08-decisiones, n.º 389): lo que manda WhatsApp sobre los contactos, para el nombre de cada chat
//! ([`crate::contactos`]): la agenda del celular (`ContactUpdate`, en vivo y al repasarla), y del historial los
//! nombres que se pusieron las personas, los contactos de la agenda que vienen dentro, el nombre de cada chat y los
//! pares número ↔ «@lid». Solo se lee: nada de esto le manda un mensaje a nadie.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use tracing::{info, warn};
use whatsapp_rust::prelude::*;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{Jid, WAPatchName};

use super::{Buzon, numero_propio};
use crate::contactos::{self, Contacto, es_persona, limpio};
use crate::{Resultado, numeros};

/// Un cambio de la agenda del celular, en espera de anotarse.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Agenda {
    Poner(Contacto),
    /// Lo borraron de la agenda.
    Quitar(String),
}

/// Lo que se espera antes de anotar los cambios de la agenda juntos (al repasarla llegan miles seguidos).
const ESPERA: std::time::Duration = std::time::Duration::from_millis(800);

/// Si pasó un día sin que llegara ningún nombre de la agenda, se vuelve a repasar.
const REPASO_DE_NUEVO: chrono::TimeDelta = chrono::TimeDelta::days(1);

/// El identificador sin el aparato (`…:12@s.whatsapp.net` → `…@s.whatsapp.net`).
pub(super) fn jid_limpio(s: &str) -> Option<String> {
    s.parse::<Jid>().ok().map(|j| j.to_non_ad_string())
}

/// Un contacto de la agenda como lo manda WhatsApp.
pub(super) fn de_agenda(jid: &Jid, a: &wa::sync_action_value::ContactAction) -> Contacto {
    let otro = if jid.server.is_lid_family() {
        a.pn_jid.as_deref()
    } else {
        a.lid_jid.as_deref()
    };
    Contacto {
        jid: jid.to_non_ad_string(),
        alterno: otro.and_then(jid_limpio),
        agenda: limpio(a.full_name.as_deref()).or_else(|| limpio(a.first_name.as_deref())),
        ..Default::default()
    }
}

/// Lo que trae una tanda del historial sobre los contactos.
pub(super) fn del_historial(h: &wa::HistorySync) -> Vec<Contacto> {
    let mut otra: HashMap<String, String> = HashMap::new();
    let mut lista = Vec::new();
    for m in &h.phone_number_to_lid_mappings {
        let pn = m.pn_jid.as_deref().and_then(jid_limpio);
        let lid = m.lid_jid.as_deref().and_then(jid_limpio);
        if let (Some(pn), Some(lid)) = (pn, lid) {
            otra.insert(pn.clone(), lid.clone());
            otra.insert(lid.clone(), pn.clone());
            lista.push(Contacto {
                jid: pn,
                alterno: Some(lid),
                ..Default::default()
            });
        }
    }
    let alterno = |jid: &str, dado: Option<&str>| {
        dado.and_then(jid_limpio)
            .filter(|d| d != jid)
            .or_else(|| otra.get(jid).cloned())
    };
    for c in &h.conversations {
        let Some(jid) = jid_limpio(&c.id).filter(|j| es_persona(j)) else {
            continue;
        };
        let dado = if jid.ends_with("@lid") {
            c.pn_jid.as_deref()
        } else {
            c.lid_jid.as_deref()
        };
        lista.push(Contacto {
            alterno: alterno(&jid, dado),
            nombre_chat: limpio(c.name.as_deref()).or_else(|| limpio(c.display_name.as_deref())),
            jid,
            ..Default::default()
        });
    }
    for p in &h.pushnames {
        let Some(jid) = p.id.as_deref().and_then(jid_limpio) else {
            continue;
        };
        lista.push(Contacto {
            alterno: alterno(&jid, None),
            pushname: limpio(p.pushname.as_deref()),
            jid,
            ..Default::default()
        });
    }
    for i in &h.inline_contacts {
        let pn = i.pn_jid.as_deref().and_then(jid_limpio);
        let lid = i.lid_jid.as_deref().and_then(jid_limpio);
        let Some(jid) = pn.clone().or(lid.clone()) else {
            continue;
        };
        lista.push(Contacto {
            alterno: if pn.is_some() { lid } else { None }.or_else(|| alterno(&jid, None)),
            agenda: limpio(i.full_name.as_deref()).or_else(|| limpio(i.first_name.as_deref())),
            jid,
            ..Default::default()
        });
    }
    lista
}

/// Anota en el buzón lo que trajo el historial sobre los contactos y les pone el nombre a los chats.
pub(super) async fn anotar_del_historial(
    b: &Buzon,
    propio: Option<&str>,
    h: &wa::HistorySync,
) -> Resultado<()> {
    let lista = del_historial(h);
    if lista.is_empty() {
        return Ok(());
    }
    let mut tx = b.pool.begin_with("BEGIN IMMEDIATE").await?;
    contactos::anotar(&mut tx, &b.org, propio.unwrap_or_default(), &lista).await?;
    tx.commit().await?;
    Ok(())
}

/// Un cambio de la agenda: se junta con los que llegan seguidos y se anotan juntos poco después.
pub(super) fn anotar_agenda(b: &Buzon, cuenta: &str, cambio: Agenda) {
    let tablilla = b.panel.tablilla(cuenta);
    let primero = {
        let mut espera = tablilla.agenda.lock().unwrap_or_else(|e| e.into_inner());
        espera.push(cambio);
        espera.len() == 1
    };
    if primero {
        let (b, cuenta) = (b.clone(), cuenta.to_string());
        tokio::spawn(async move {
            tokio::time::sleep(ESPERA).await;
            if let Err(e) = vaciar_agenda(&b, &cuenta).await {
                warn!("WhatsApp: no se pudieron anotar los nombres de la agenda: {e}");
            }
        });
    }
}

/// Anota los cambios de la agenda en espera y pone los nombres. Devuelve cuántos chats cambiaron de nombre.
pub(super) async fn vaciar_agenda(b: &Buzon, cuenta: &str) -> Resultado<usize> {
    let lote = std::mem::take(
        &mut *b
            .panel
            .tablilla(cuenta)
            .agenda
            .lock()
            .unwrap_or_else(|e| e.into_inner()),
    );
    if lote.is_empty() {
        return Ok(0);
    }
    let propio = numero_propio(&b.pool, &b.org, cuenta)
        .await
        .unwrap_or_default();
    {
        let _turno = b.panel.anotando.lock().await;
        let mut tx = b.pool.begin_with("BEGIN IMMEDIATE").await?;
        for c in &lote {
            match c {
                Agenda::Poner(c) => {
                    contactos::anotar(&mut tx, &b.org, &propio, std::slice::from_ref(c)).await?
                }
                Agenda::Quitar(jid) => {
                    contactos::quitar_agenda(&mut tx, &b.org, &propio, jid).await?
                }
            }
        }
        tx.commit().await?;
    }
    let n = contactos::poner_todos(&b.pool, &b.org).await?;
    info!(
        "WhatsApp: llegaron {} cambios de la agenda del celular; {n} nombres de chats cambiaron",
        lote.len()
    );
    if n > 0 {
        b.panel.llego.notify_one();
    }
    Ok(n)
}

/// Al conectar un número: a los chats «@lid» se les busca su número en la sesión (sin preguntarle a nadie), se
/// ponen los nombres y, si faltan nombres de la agenda, se repasa la agenda una vez (en segundo plano).
pub(super) fn al_conectar(b: &Buzon, cuenta: &str, cliente: &Arc<Client>) {
    let (b, cuenta, cliente) = (b.clone(), cuenta.to_string(), cliente.clone());
    tokio::spawn(async move {
        if let Err(e) = numeros_de_lids(&b, &cuenta, &cliente).await {
            warn!("WhatsApp: no se pudieron buscar los números de los chats: {e}");
        }
        if let Err(e) = numeros_de_remitentes(&b, &cuenta, &cliente).await {
            warn!("WhatsApp: no se pudieron buscar los números de quienes escriben: {e}");
        }
        match contactos::poner_todos(&b.pool, &b.org).await {
            Ok(n) if n > 0 => b.panel.llego.notify_one(),
            Ok(_) => {}
            Err(e) => warn!("WhatsApp: no se pudieron poner los nombres de los chats: {e}"),
        }
        repasar_si_falta(&b, &cuenta, &cliente).await;
    });
}

/// Los chats «@lid» de este número con su número de teléfono, si la sesión lo sabe.
pub(super) async fn numeros_de_lids(b: &Buzon, cuenta: &str, cliente: &Client) -> Resultado<usize> {
    let Some(propio) = numero_propio(&b.pool, &b.org, cuenta).await else {
        return Ok(0);
    };
    let chats: Vec<String> = sqlx::query_scalar(
        "SELECT chat_jid FROM wa_chat_numeros WHERE organizacion_id = ? AND numero = ?",
    )
    .bind(&b.org)
    .bind(&propio)
    .fetch_all(&b.pool)
    .await?;
    let mut hallados = Vec::new();
    for chat in chats {
        let lid = numeros::jid_de(&chat);
        if !lid.ends_with("@lid") {
            continue;
        }
        let Ok(jid) = lid.parse::<Jid>() else {
            continue;
        };
        if let Ok(Some(e)) = cliente.get_lid_pn_entry(&jid).await {
            hallados.push(Contacto {
                jid: format!("{}@s.whatsapp.net", e.phone_number),
                alterno: Some(lid.to_string()),
                ..Default::default()
            });
        }
    }
    if !hallados.is_empty() {
        let mut tx = b.pool.begin_with("BEGIN IMMEDIATE").await?;
        contactos::anotar(&mut tx, &b.org, &propio, &hallados).await?;
        tx.commit().await?;
    }
    Ok(hallados.len())
}

/// Versión 0.3.6 (n.º 421): quienes escribieron con su identificador interno («@lid») y su número, para ponerles
/// nombre. Primero lo que ya dicen los mensajes del buzón (el LID con que llegó, el número que la sesión le sabía
/// entonces y el nombre que se puso, si no se sabía); después, a los que siguen sin número, se les busca en la sesión
/// (solo se lee lo que la sesión ya sabe, por la librería: no se le pregunta nada a nadie). Devuelve cuántos anotó.
pub(super) async fn numeros_de_remitentes(
    b: &Buzon,
    cuenta: &str,
    cliente: &Client,
) -> Resultado<usize> {
    let propio = numero_propio(&b.pool, &b.org, cuenta)
        .await
        .unwrap_or_default();
    let mut hallados = Vec::new();
    // remitente (el número si se sabía), remitente_jid, el nombre que se puso (el más nuevo).
    let del_buzon: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT remitente, remitente_jid, SUBSTR(ultimo, INSTR(ultimo, CHAR(31)) + 1) FROM (
             SELECT remitente, remitente_jid,
                    MAX(CASE WHEN TRIM(COALESCE(remitente_nombre, '')) <> ''
                             THEN fecha || CHAR(31) || remitente_nombre END) AS ultimo
             FROM wa_motor_mensajes
             WHERE organizacion_id = ? AND cuenta_id = ? AND mio = 0 AND remitente_jid IS NOT NULL
               AND remitente <> ''
             GROUP BY remitente, remitente_jid)",
    )
    .bind(&b.org)
    .bind(cuenta)
    .fetch_all(&b.pool)
    .await?;
    let con_pushname: std::collections::HashSet<String> = sqlx::query_scalar(
        "SELECT jid FROM wa_contactos WHERE organizacion_id = ? AND propio = ? AND pushname IS NOT NULL",
    )
    .bind(&b.org)
    .bind(&propio)
    .fetch_all(&b.pool)
    .await?
    .into_iter()
    .collect();
    for (remitente, jid, pushname) in del_buzon {
        let Some(jid) = jid_limpio(&jid).filter(|j| es_persona(j)) else {
            continue;
        };
        let numero = !jid.starts_with(&format!("{remitente}@"));
        // El que se puso no tapa uno más nuevo que ya se sabía.
        let pushname = limpio(pushname.as_deref()).filter(|_| !con_pushname.contains(&jid));
        if numero || pushname.is_some() {
            hallados.push(Contacto {
                alterno: numero.then(|| format!("{remitente}@s.whatsapp.net")),
                pushname,
                jid,
                ..Default::default()
            });
        }
    }
    // Los que siguen sin su otra forma: se busca su número en la sesión.
    let con_par: std::collections::HashSet<String> = sqlx::query_as::<_, (String, String)>(
        "SELECT jid, alterno FROM wa_contactos WHERE organizacion_id = ? AND alterno IS NOT NULL",
    )
    .bind(&b.org)
    .fetch_all(&b.pool)
    .await?
    .into_iter()
    .flat_map(|(a, b)| [a, b])
    .chain(
        hallados
            .iter()
            .filter(|c| c.alterno.is_some())
            .map(|c| c.jid.clone()),
    )
    .collect();
    let remitentes: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT remitente FROM wa_mensajes WHERE organizacion_id = ? AND mio = 0",
    )
    .bind(&b.org)
    .fetch_all(&b.pool)
    .await?;
    for r in remitentes {
        if r.is_empty() || !r.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let lid = format!("{r}@lid");
        if con_par.contains(&lid) || con_par.contains(&format!("{r}@s.whatsapp.net")) {
            continue;
        }
        if let Ok(Some(e)) = cliente.get_lid_pn_entry(&Jid::lid(&r)).await {
            hallados.push(Contacto {
                jid: format!("{}@s.whatsapp.net", e.phone_number),
                alterno: Some(lid),
                ..Default::default()
            });
        }
    }
    if !hallados.is_empty() {
        let mut tx = b.pool.begin_with("BEGIN IMMEDIATE").await?;
        contactos::anotar(&mut tx, &b.org, &propio, &hallados).await?;
        tx.commit().await?;
    }
    Ok(hallados.len())
}

/// Si hay que repasar la agenda de este número: tiene chats de una persona sin nombre de la agenda y nunca se
/// repasó, o se repasó hace más de un día y no llegó ningún nombre.
pub(super) async fn falta_repasar(b: &Buzon, cuenta: &str) -> Resultado<bool> {
    let Some(propio) = numero_propio(&b.pool, &b.org, cuenta).await else {
        return Ok(false);
    };
    let (repasada, con_agenda, sin_agenda): (Option<String>, i64, i64) = sqlx::query_as(
        "SELECT (SELECT contactos_repasados FROM wa_cuentas WHERE organizacion_id = ?1 AND id = ?3),
                (SELECT COUNT(*) FROM wa_contactos WHERE organizacion_id = ?1 AND propio = ?2 AND agenda IS NOT NULL),
                (SELECT COUNT(*) FROM wa_chat_numeros n
                  WHERE n.organizacion_id = ?1 AND n.numero = ?2
                    AND (n.chat_jid LIKE '%@s.whatsapp.net%' OR n.chat_jid LIKE '%@lid%')
                    AND NOT EXISTS (SELECT 1 FROM wa_contactos c
                         WHERE c.organizacion_id = ?1 AND c.propio = ?2 AND c.agenda IS NOT NULL
                           AND (CASE WHEN INSTR(n.chat_jid, '/') > 0
                                     THEN SUBSTR(n.chat_jid, 1, INSTR(n.chat_jid, '/') - 1)
                                     ELSE n.chat_jid END) IN (c.jid, c.alterno)))",
    )
    .bind(&b.org)
    .bind(&propio)
    .bind(cuenta)
    .fetch_one(&b.pool)
    .await?;
    Ok(decidir_repaso(repasada.as_deref(), con_agenda, sin_agenda))
}

/// La regla de [`falta_repasar`], aparte para probarla.
pub(super) fn decidir_repaso(repasada: Option<&str>, con_agenda: i64, sin_agenda: i64) -> bool {
    if sin_agenda == 0 {
        return false;
    }
    match repasada {
        None => true,
        Some(f) => {
            con_agenda == 0
                && chrono::DateTime::parse_from_rfc3339(f)
                    .map_or(true, |f| Utc::now() - f.to_utc() > REPASO_DE_NUEVO)
        }
    }
}

/// Repasa la colección de la agenda desde el principio (`critical_unblock_low`, donde van los contactos): vuelven
/// a llegar todos como `ContactUpdate` y se anotan como cualquiera. Una vez por sesión; queda anotado cuando
/// terminó bien.
async fn repasar_si_falta(b: &Buzon, cuenta: &str, cliente: &Client) {
    let tablilla = b.panel.tablilla(cuenta);
    match falta_repasar(b, cuenta).await {
        Ok(true) => {}
        Ok(false) => return,
        Err(e) => {
            warn!("WhatsApp: no se pudo ver si falta repasar la agenda: {e}");
            return;
        }
    }
    if tablilla
        .repaso
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }
    info!("WhatsApp: se repasa la agenda del celular para traer los nombres de los contactos");
    match cliente
        .resync_app_state_collection(WAPatchName::CriticalUnblockLow)
        .await
    {
        Ok(r) if r.all_synced() => {
            let ahora = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
            if let Err(e) = sqlx::query(
                "UPDATE wa_cuentas SET contactos_repasados = ? WHERE organizacion_id = ? AND id = ?",
            )
            .bind(ahora)
            .bind(&b.org)
            .bind(cuenta)
            .execute(&b.pool)
            .await
            {
                warn!("WhatsApp: no se pudo anotar el repaso de la agenda: {e}");
            }
            info!("WhatsApp: se repasó la agenda del celular");
        }
        Ok(_) => {
            warn!("WhatsApp: el repaso de la agenda no terminó; se intenta en la próxima conexión");
            tablilla
                .repaso
                .store(false, std::sync::atomic::Ordering::SeqCst);
        }
        Err(e) => {
            warn!("WhatsApp: no se pudo repasar la agenda; se intenta en la próxima conexión: {e}");
            tablilla
                .repaso
                .store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }
}
