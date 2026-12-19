//! Personas (paso 4.3b): una ficha que junta las direcciones de correo y los números de WhatsApp de alguien, con
//! su nota y si es del equipo (a quien se le ponen correos a cargo). El Tablero junta solo lo seguro: el número de
//! celular que un remitente pone en la firma de sus correos y que también escribe por WhatsApp. Lo dudoso lo
//! junta el usuario, o lo propone Claude y el usuario acepta (08-decisiones, n.º 122-127).

use std::collections::HashMap;

use sqlx::{FromRow, SqlitePool};

use crate::base::ahora;
use crate::{Error, Resultado};

/// De a cuántos correos se leen las firmas.
const TANDA: i64 = 500;
/// Cuántas líneas del final de lo que escribió el remitente se toman como su firma.
const LINEAS_DE_FIRMA: usize = 8;
/// En cuántos correos distintos debe estar el número en la firma de un remitente para juntarlo solo.
const FIRMAS_SEGURAS: i64 = 2;

#[derive(Debug, Clone, PartialEq, FromRow, serde::Serialize)]
pub struct Contacto {
    /// correo o wa.
    pub tipo: String,
    pub valor: String,
    /// auto, manual o claude.
    pub origen: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Ficha {
    pub id: String,
    pub nombre: String,
    pub equipo: bool,
    pub nota: Option<String>,
    /// Cuántos correos tiene a cargo.
    pub a_cargo: i64,
    pub contactos: Vec<Contacto>,
}

#[derive(Debug, Clone, PartialEq, FromRow, serde::Serialize)]
pub struct DelEquipo {
    pub id: String,
    pub nombre: String,
}

/// Un contacto como se guarda: el correo en minúsculas, el número solo con sus dígitos.
pub fn normalizar(tipo: &str, valor: &str) -> Resultado<String> {
    let limpio = match tipo {
        "correo" => valor.trim().to_lowercase(),
        "wa" => valor
            .split('@')
            .next()
            .unwrap_or_default()
            .chars()
            .filter(char::is_ascii_digit)
            .collect(),
        _ => return Err(Error::Datos("el contacto es correo o wa".into())),
    };
    if limpio.is_empty() {
        return Err(Error::Datos("el contacto está vacío".into()));
    }
    Ok(limpio)
}

/// El texto que escribió el remitente, sin lo que cita de otros correos (allí van las firmas de los demás).
pub fn parte_propia(texto: &str) -> &str {
    let lineas: Vec<&str> = texto.split_inclusive('\n').collect();
    let encabezado = |l: &str| {
        let l = l.trim().to_lowercase();
        ["de:", "from:", "enviado:", "sent:"]
            .iter()
            .any(|e| l.starts_with(e))
            || [
                "mensaje original",
                "original message",
                "forwarded",
                "reenviado",
            ]
            .iter()
            .any(|e| l.contains(e))
    };
    let mut fin = 0;
    for (n, linea) in lineas.iter().enumerate() {
        let l = linea.trim().to_lowercase();
        // Una raya corta solo si abre un correo citado (muchas firmas empiezan con una raya).
        let raya = (l.starts_with("-----") || l.starts_with("_____"))
            && lineas[n..lineas.len().min(n + 3)]
                .iter()
                .any(|x| encabezado(x));
        let cita = l.starts_with('>')
            || l.starts_with("de:")
            || l.starts_with("from:")
            || raya
            || (l.ends_with("escribió:") || l.ends_with("wrote:"));
        if cita {
            break;
        }
        fin += linea.len();
    }
    &texto[..fin]
}

/// La firma: las últimas líneas con texto de lo que escribió el remitente (un número en medio del texto suele
/// ser de otra persona: «llame al residente al 310…»).
pub fn firma(texto: &str) -> String {
    let lineas: Vec<&str> = parte_propia(texto)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .collect();
    lineas[lineas.len().saturating_sub(LINEAS_DE_FIRMA)..].join("\n")
}

/// Los números de teléfono de un texto (los últimos 10 dígitos de cada uno): grupos de dígitos separados por un
/// espacio, guion, punto, paréntesis o «+» (hasta dos seguidos), de 10 a 13 dígitos en total.
pub fn telefonos(texto: &str) -> Vec<String> {
    let mut hallados = Vec::new();
    let mut digitos = String::new();
    let mut separadores = 0;
    let mut cerrar = |digitos: &mut String| {
        if (10..=13).contains(&digitos.len()) {
            let ultimos = digitos[digitos.len() - 10..].to_string();
            if !hallados.contains(&ultimos) {
                hallados.push(ultimos);
            }
        }
        digitos.clear();
    };
    for c in texto.chars() {
        if c.is_ascii_digit() {
            digitos.push(c);
            separadores = 0;
        } else if " -.()+".contains(c) {
            // «(601) 555» lleva dos seguidos; tres («1234 - 310») ya separan dos números.
            separadores += 1;
            if separadores > 2 {
                cerrar(&mut digitos);
            }
        } else {
            cerrar(&mut digitos);
            separadores = 0;
        }
    }
    cerrar(&mut digitos);
    hallados
}

fn ultimos10(numero: &str) -> Option<&str> {
    (numero.len() >= 10).then(|| &numero[numero.len() - 10..])
}

pub async fn de_contacto(
    pool: &SqlitePool,
    org: &str,
    tipo: &str,
    valor: &str,
) -> Resultado<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT persona_id FROM persona_contactos WHERE organizacion_id = ? AND tipo = ? AND valor = ?",
    )
    .bind(org)
    .bind(tipo)
    .bind(normalizar(tipo, valor)?)
    .fetch_optional(pool)
    .await?)
}

/// Una persona nueva (sin contactos: alguien del equipo que no escribe, por ejemplo).
pub async fn crear(pool: &SqlitePool, org: &str, nombre: &str, equipo: bool) -> Resultado<String> {
    let nombre = nombre.trim();
    if nombre.is_empty() {
        return Err(Error::Datos("la persona necesita un nombre".into()));
    }
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO personas (id, organizacion_id, nombre, equipo, creada) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(org)
    .bind(nombre)
    .bind(equipo)
    .bind(ahora())
    .execute(pool)
    .await?;
    Ok(id)
}

pub async fn por_id(pool: &SqlitePool, org: &str, id: &str) -> Resultado<Ficha> {
    let (nombre, equipo, nota, a_cargo): (String, bool, Option<String>, i64) = sqlx::query_as(
        "SELECT nombre, equipo, nota, (SELECT COUNT(*) FROM correos WHERE a_cargo = personas.id)
         FROM personas WHERE organizacion_id = ? AND id = ?",
    )
    .bind(org)
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| Error::Datos("esa persona ya no está".into()))?;
    let contactos = sqlx::query_as(
        "SELECT tipo, valor, origen FROM persona_contactos WHERE organizacion_id = ? AND persona_id = ?
         ORDER BY tipo, valor",
    )
    .bind(org)
    .bind(id)
    .fetch_all(pool)
    .await?;
    Ok(Ficha {
        id: id.into(),
        nombre,
        equipo,
        nota,
        a_cargo,
        contactos,
    })
}

/// La ficha de quien tiene ese correo o número; si todavía no tiene, se le crea con el nombre que se le conoce.
pub async fn ficha(pool: &SqlitePool, org: &str, tipo: &str, valor: &str) -> Resultado<Ficha> {
    if let Some(id) = de_contacto(pool, org, tipo, valor).await? {
        return por_id(pool, org, &id).await;
    }
    let valor = normalizar(tipo, valor)?;
    let nombre = nombre_conocido(pool, org, tipo, &valor).await?;
    match crear_con(pool, org, &nombre, &[(tipo, &valor)], "manual").await {
        Ok(id) => por_id(pool, org, &id).await,
        // Otro (el servicio) le hizo ficha en ese momento: se usa esa.
        Err(e) => match de_contacto(pool, org, tipo, &valor).await? {
            Some(id) => por_id(pool, org, &id).await,
            None => Err(e),
        },
    }
}

/// Para mirar: la ficha de quien tiene ese correo o número, o una sin guardar (id vacío) si todavía no tiene.
/// Mirar no crea nada: así no le quita al Tablero la posibilidad de juntarla sola después.
pub async fn ver(pool: &SqlitePool, org: &str, tipo: &str, valor: &str) -> Resultado<Ficha> {
    if let Some(id) = de_contacto(pool, org, tipo, valor).await? {
        return por_id(pool, org, &id).await;
    }
    let valor = normalizar(tipo, valor)?;
    Ok(Ficha {
        id: String::new(),
        nombre: nombre_conocido(pool, org, tipo, &valor).await?,
        equipo: false,
        nota: None,
        a_cargo: 0,
        contactos: vec![Contacto {
            tipo: tipo.into(),
            valor,
            origen: "manual".into(),
        }],
    })
}

/// Una persona con sus contactos (ya normalizados), todo o nada.
async fn crear_con(
    pool: &SqlitePool,
    org: &str,
    nombre: &str,
    contactos: &[(&str, &str)],
    origen: &str,
) -> Resultado<String> {
    let id = uuid::Uuid::new_v4().to_string();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query(
        "INSERT INTO personas (id, organizacion_id, nombre, equipo, creada) VALUES (?, ?, ?, 0, ?)",
    )
    .bind(&id)
    .bind(org)
    .bind(nombre)
    .bind(ahora())
    .execute(&mut *tx)
    .await?;
    for (tipo, valor) in contactos {
        sqlx::query(
            "INSERT INTO persona_contactos (organizacion_id, persona_id, tipo, valor, origen, creado)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(org)
        .bind(&id)
        .bind(tipo)
        .bind(valor)
        .bind(origen)
        .bind(ahora())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(id)
}

/// El nombre con que aparece un correo o número en lo guardado (o el mismo correo o número).
async fn nombre_conocido(
    pool: &SqlitePool,
    org: &str,
    tipo: &str,
    valor: &str,
) -> Resultado<String> {
    let nombre: Option<String> = if tipo == "correo" {
        sqlx::query_scalar(
            "SELECT MAX(remitente_nombre) FROM correos WHERE organizacion_id = ? AND LOWER(remitente) = ?",
        )
    } else {
        sqlx::query_scalar(
            "SELECT MAX(remitente_nombre) FROM wa_mensajes WHERE organizacion_id = ? AND remitente = ?",
        )
    }
    .bind(org)
    .bind(valor)
    .fetch_one(pool)
    .await?;
    Ok(nombre
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| {
            if tipo == "wa" {
                format!("+{valor}")
            } else {
                valor.to_string()
            }
        }))
}

async fn agregar_contacto(
    pool: &SqlitePool,
    org: &str,
    persona: &str,
    tipo: &str,
    valor: &str,
    origen: &str,
) -> Resultado<()> {
    sqlx::query(
        "INSERT INTO persona_contactos (organizacion_id, persona_id, tipo, valor, origen, creado)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(org)
    .bind(persona)
    .bind(tipo)
    .bind(valor)
    .bind(origen)
    .bind(ahora())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn guardar(
    pool: &SqlitePool,
    org: &str,
    id: &str,
    nombre: &str,
    equipo: bool,
    nota: Option<&str>,
) -> Resultado<()> {
    let nombre = nombre.trim();
    if nombre.is_empty() {
        return Err(Error::Datos("la persona necesita un nombre".into()));
    }
    let nota = nota.map(str::trim).filter(|n| !n.is_empty());
    sqlx::query(
        "UPDATE personas SET nombre = ?, equipo = ?, nota = ? WHERE organizacion_id = ? AND id = ?",
    )
    .bind(nombre)
    .bind(equipo)
    .bind(nota)
    .bind(org)
    .bind(id)
    .execute(pool)
    .await?;
    if !equipo {
        // Quien deja el equipo deja de tener correos a cargo.
        sqlx::query("UPDATE correos SET a_cargo = NULL WHERE organizacion_id = ? AND a_cargo = ?")
            .bind(org)
            .bind(id)
            .execute(pool)
            .await?;
    }
    Ok(())
}

/// Junta un correo o número a una persona. Si ya era de otra, las dos quedan como una sola (con todo lo de las
/// dos: contactos, correos a cargo y notas).
pub async fn juntar(
    pool: &SqlitePool,
    org: &str,
    persona: &str,
    tipo: &str,
    valor: &str,
    origen: &str,
) -> Resultado<()> {
    por_id(pool, org, persona).await?;
    let valor = normalizar(tipo, valor)?;
    match de_contacto(pool, org, tipo, &valor).await? {
        None => agregar_contacto(pool, org, persona, tipo, &valor, origen).await,
        Some(otra) if otra == persona => Ok(()),
        Some(otra) => unir(pool, org, persona, &otra).await,
    }
}

/// `otra` pasa a ser parte de `persona` y desaparece.
async fn unir(pool: &SqlitePool, org: &str, persona: &str, otra: &str) -> Resultado<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query(
        "UPDATE persona_contactos SET persona_id = ? WHERE organizacion_id = ? AND persona_id = ?",
    )
    .bind(persona)
    .bind(org)
    .bind(otra)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE correos SET a_cargo = ? WHERE organizacion_id = ? AND a_cargo = ?")
        .bind(persona)
        .bind(org)
        .bind(otra)
        .execute(&mut *tx)
        .await?;
    // 0.4.5: sus contratos en el directorio pasan a la que queda (si no, se irían con ella).
    sqlx::query(
        "UPDATE participaciones SET persona_id = ? WHERE organizacion_id = ? AND persona_id = ?",
    )
    .bind(persona)
    .bind(org)
    .bind(otra)
    .execute(&mut *tx)
    .await?;
    // Revisión 0.4.5: si las dos estaban en el mismo contrato con el mismo rol, queda una sola: la que tiene más datos
    // (empresa, desde, hasta); a iguales, la más vieja.
    sqlx::query(
        "DELETE FROM participaciones AS p WHERE p.organizacion_id = ?1 AND p.persona_id = ?2 AND EXISTS (
             SELECT 1 FROM participaciones o
             WHERE o.organizacion_id = p.organizacion_id AND o.persona_id = p.persona_id
               AND o.contrato_id = p.contrato_id AND COALESCE(o.rol_id, '') = COALESCE(p.rol_id, '') AND o.id <> p.id
               AND ((o.empresa_id IS NOT NULL) + (o.desde IS NOT NULL) + (o.hasta IS NOT NULL)
                        > (p.empresa_id IS NOT NULL) + (p.desde IS NOT NULL) + (p.hasta IS NOT NULL)
                    OR ((o.empresa_id IS NOT NULL) + (o.desde IS NOT NULL) + (o.hasta IS NOT NULL)
                            = (p.empresa_id IS NOT NULL) + (p.desde IS NOT NULL) + (p.hasta IS NOT NULL)
                        AND (o.creada < p.creada OR (o.creada = p.creada AND o.id < p.id)))))",
    )
    .bind(org)
    .bind(persona)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE personas SET
             empresa_id = COALESCE(empresa_id, (SELECT empresa_id FROM personas WHERE id = ?2)),
             equipo = MAX(equipo, (SELECT equipo FROM personas WHERE id = ?2)),
             nota = CASE WHEN (SELECT nota FROM personas WHERE id = ?2) IS NULL THEN nota
                         WHEN nota IS NULL THEN (SELECT nota FROM personas WHERE id = ?2)
                         ELSE nota || char(10) || (SELECT nota FROM personas WHERE id = ?2) END
         WHERE organizacion_id = ?3 AND id = ?1",
    )
    .bind(persona)
    .bind(otra)
    .bind(org)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM personas WHERE organizacion_id = ? AND id = ?")
        .bind(org)
        .bind(otra)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Saca un correo o número de su persona: queda con una ficha propia (así el Tablero no lo vuelve a juntar solo).
pub async fn separar(pool: &SqlitePool, org: &str, tipo: &str, valor: &str) -> Resultado<String> {
    let valor = normalizar(tipo, valor)?;
    let Some(antes) = de_contacto(pool, org, tipo, &valor).await? else {
        return Err(Error::Datos("ese contacto no tiene ficha".into()));
    };
    let id = crear(
        pool,
        org,
        &nombre_conocido(pool, org, tipo, &valor).await?,
        false,
    )
    .await?;
    sqlx::query(
        "UPDATE persona_contactos SET persona_id = ?, origen = 'manual'
         WHERE organizacion_id = ? AND tipo = ? AND valor = ?",
    )
    .bind(&id)
    .bind(org)
    .bind(tipo)
    .bind(&valor)
    .execute(pool)
    .await?;
    // Una ficha que se quedó sin nada (sin contactos, fuera del equipo, sin nota y, desde la 0.4.5, sin empresa ni
    // contratos en el directorio) sobra.
    sqlx::query(
        "DELETE FROM personas WHERE organizacion_id = ? AND id = ? AND equipo = 0 AND nota IS NULL
           AND empresa_id IS NULL
           AND NOT EXISTS (SELECT 1 FROM persona_contactos WHERE persona_id = personas.id)
           AND NOT EXISTS (SELECT 1 FROM participaciones WHERE persona_id = personas.id)",
    )
    .bind(org)
    .bind(&antes)
    .execute(pool)
    .await?;
    Ok(id)
}

/// Las personas del equipo (a quienes se les ponen correos a cargo).
pub async fn equipo(pool: &SqlitePool, org: &str) -> Resultado<Vec<DelEquipo>> {
    Ok(sqlx::query_as(
        "SELECT id, nombre FROM personas WHERE organizacion_id = ? AND equipo = 1 ORDER BY nombre COLLATE NOCASE",
    )
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// Pone (o quita, con `None`) a alguien del equipo a cargo de un correo.
pub async fn a_cargo(
    pool: &SqlitePool,
    org: &str,
    correo: &str,
    persona: Option<&str>,
) -> Resultado<()> {
    if let Some(p) = persona
        && !por_id(pool, org, p).await?.equipo
    {
        return Err(Error::Datos(
            "solo se le ponen correos a alguien del equipo".into(),
        ));
    }
    sqlx::query("UPDATE correos SET a_cargo = ? WHERE organizacion_id = ? AND id = ?")
        .bind(persona)
        .bind(org)
        .bind(correo)
        .execute(pool)
        .await?;
    Ok(())
}

/// Junta solo lo seguro: lee las firmas de los correos nuevos y junta un remitente con su WhatsApp cuando el número
/// está en la firma de al menos dos de sus correos, es el de alguien que escribe por WhatsApp y ningún otro
/// remitente lo tiene. No toca lo que ya tiene dueño en los dos lados (eso lo decide el usuario). Devuelve cuántos
/// juntó.
pub async fn unir_solas(pool: &SqlitePool, org: &str) -> Resultado<u64> {
    leer_firmas(pool, org).await?;
    // numero → [(remitente, en cuántos correos)]
    let mut firmas: HashMap<String, Vec<(String, i64)>> = HashMap::new();
    let filas: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT numero, remitente, COUNT(*) FROM telefonos_en_firmas WHERE organizacion_id = ?
         GROUP BY numero, remitente",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    for (numero, remitente, veces) in filas {
        firmas.entry(numero).or_default().push((remitente, veces));
    }
    if firmas.is_empty() {
        return Ok(0);
    }
    let numeros: Vec<String> = sqlx::query_scalar(
        "SELECT remitente FROM wa_mensajes WHERE organizacion_id = ?1 AND mio = 0 AND remitente IS NOT NULL
         UNION SELECT canal_id FROM wa_chats WHERE organizacion_id = ?1 AND es_grupo = 0",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    let mut juntados = 0;
    for numero in numeros {
        let Ok(numero) = normalizar("wa", &numero) else {
            continue;
        };
        let Some([(remitente, veces)]) = ultimos10(&numero)
            .and_then(|k| firmas.get(k))
            .map(Vec::as_slice)
        else {
            continue;
        };
        if *veces < FIRMAS_SEGURAS {
            continue;
        }
        let de_correo = de_contacto(pool, org, "correo", remitente).await?;
        let de_wa = de_contacto(pool, org, "wa", &numero).await?;
        match (de_correo, de_wa) {
            (Some(_), Some(_)) => continue,
            (Some(p), None) => agregar_contacto(pool, org, &p, "wa", &numero, "auto").await?,
            (None, Some(p)) => agregar_contacto(pool, org, &p, "correo", remitente, "auto").await?,
            (None, None) => {
                let nombre = nombre_conocido(pool, org, "correo", remitente).await?;
                let contactos = [("correo", remitente.as_str()), ("wa", numero.as_str())];
                crear_con(pool, org, &nombre, &contactos, "auto").await?;
            }
        }
        juntados += 1;
    }
    Ok(juntados)
}

/// Anota los números de las firmas de los correos de personas guardados desde la última vez.
async fn leer_firmas(pool: &SqlitePool, org: &str) -> Resultado<()> {
    // Se empieza dos minutos antes de lo ya leído: un correo guardado en el mismo segundo con un id menor no se
    // pierde, y releer no repite nada (un número por correo).
    let (mut hasta, mut hasta_id): (String, String) = sqlx::query_as(
        "SELECT COALESCE(strftime('%Y-%m-%dT%H:%M:%SZ', hasta, '-2 minutes'), ''), ''
         FROM avances WHERE organizacion_id = ? AND que = 'firmas'",
    )
    .bind(org)
    .fetch_optional(pool)
    .await?
    .unwrap_or_default();
    loop {
        let tanda: Vec<(String, String, String, Option<String>)> = sqlx::query_as(
            "SELECT id, creado, LOWER(remitente), texto FROM correos
             WHERE organizacion_id = ?1 AND (creado, id) > (?2, ?3)
               AND carpeta = 'recibidos' AND origen = 'persona' AND remitente IS NOT NULL
             ORDER BY creado, id LIMIT ?4",
        )
        .bind(org)
        .bind(&hasta)
        .bind(&hasta_id)
        .bind(TANDA)
        .fetch_all(pool)
        .await?;
        let Some((ultimo_id, ultimo, _, _)) = tanda.last() else {
            break;
        };
        (hasta, hasta_id) = (ultimo.clone(), ultimo_id.clone());
        let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
        for (correo, _, remitente, texto) in &tanda {
            for numero in telefonos(&firma(texto.as_deref().unwrap_or_default())) {
                sqlx::query(
                    "INSERT OR IGNORE INTO telefonos_en_firmas (organizacion_id, numero, remitente, correo_id)
                     VALUES (?, ?, ?, ?)",
                )
                .bind(org)
                .bind(numero)
                .bind(remitente)
                .bind(correo)
                .execute(&mut *tx)
                .await?;
            }
        }
        sqlx::query(
            "INSERT INTO avances (organizacion_id, que, hasta, hasta_id) VALUES (?, 'firmas', ?, ?)
             ON CONFLICT (organizacion_id, que) DO UPDATE SET hasta = excluded.hasta, hasta_id = excluded.hasta_id",
        )
        .bind(org)
        .bind(&hasta)
        .bind(&hasta_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        if (tanda.len() as i64) < TANDA {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::base;
    use crate::config::Organizacion;

    const ORG: &str = "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5";

    #[test]
    fn los_telefonos_de_una_firma() {
        let firma = "Cordialmente,\nIng. Ana Ruiz\nCel. +57 300 123 4567 · Tel. (601) 555-1234 - 310.765.4321\nNIT 12345";
        assert_eq!(telefonos(firma), ["3001234567", "6015551234", "3107654321"]);
        assert!(telefonos("Radicado 2026-12-14 del contrato 45").is_empty());
        assert!(
            telefonos("referencia 12345678901234567890").is_empty(),
            "muy largo"
        );
    }

    #[test]
    fn lo_citado_no_es_del_remitente() {
        let texto = "Recibido.\nAna 3001234567\n\nEl lun, 14 dic 2026, Pedro <p@x.example> escribió:\n> Pedro 3119998877";
        assert_eq!(telefonos(parte_propia(texto)), ["3001234567"]);
        assert_eq!(parte_propia("De: alguien\nhola"), "");
        let reenviado = "Mire esto.\n\n-----Mensaje original-----\nDe: Pedro\nPedro 3119998877";
        assert_eq!(parte_propia(reenviado).trim(), "Mire esto.");
        let raya = "Saludos.\n__________________\nIng. Ana Ruiz\nCel. 300 123 4567\n\n________________________________\nDe: Pedro\n> 3119998877";
        assert_eq!(
            telefonos(&firma(raya)),
            ["3001234567"],
            "una raya de firma no corta; la de un correo citado sí"
        );
        let largo = "Coordine con el residente al 310 111 2233.\nl2\nl3\nl4\nl5\nl6\nl7\nl8\nAna Ruiz\nCel. 300 123 4567";
        assert_eq!(
            telefonos(&firma(largo)),
            ["3001234567"],
            "un número en medio del texto no es de la firma"
        );
    }

    async fn base_prueba() -> (::pruebas::Temporal, SqlitePool) {
        let tmp = ::pruebas::carpeta();
        let pool = base::abrir(&tmp.path().join("tablero.db")).await.unwrap();
        base::asegurar_organizacion(
            &pool,
            &Organizacion {
                id: ORG.into(),
                nombre: "Prueba".into(),
            },
        )
        .await
        .unwrap();
        for sql in [
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
             VALUES ('k', ?1, 'yo@empresa.example', 'imap', 'k', '2026-12-01')",
            // Ana pone su celular en la firma; Pedro lo cita en su respuesta (no cuenta) y pone el suyo, que
            // también pone Luis (dudoso: no se junta solo).
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, remitente_nombre,
                 texto, ruta_eml, fecha, creado) VALUES
             ('c1', ?1, 'k', 'm1', 'recibidos', 'Ana@Entidad.example', 'Ana Ruiz',
                 'Adjunto el acta.\nAna Ruiz\nCel. 300 123 4567', 'x', '2026-12-01', '2026-12-01T10:00:00Z'),
             ('c0', ?1, 'k', 'm0', 'recibidos', 'ana@entidad.example', 'Ana Ruiz',
                 'Buenos días.\nAna Ruiz\nCel. 300 123 4567', 'x', '2026-11-30', '2026-12-01T10:00:00Z'),
             ('c2', ?1, 'k', 'm2', 'recibidos', 'pedro@obra.example', 'Pedro',
                 'Ok.\nPedro 311 999 8877\n\nEl lun, Ana escribió:\n> Ana Ruiz\n> Cel. 300 123 4567', 'x',
                 '2026-12-02', '2026-12-01T10:00:00Z'),
             ('c3', ?1, 'k', 'm3', 'recibidos', 'luis@obra.example', 'Luis', 'Luis, cel 3119998877', 'x',
                 '2026-12-03', '2026-12-02T10:00:00Z'),
             ('c4', ?1, 'k', 'm4', 'recibidos', 'eva@obra.example', 'Eva', 'Eva\nCel. 315 222 3344', 'x',
                 '2026-12-03', '2026-12-02T10:00:00Z')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado) VALUES
             ('g', ?1, '120363000000000001@g.us', 'Obra', 1, '2026-12-01'),
             ('d', ?1, '573001234567@s.whatsapp.net', 'Ana', 0, '2026-12-01')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio, fecha,
                 texto, tipo, creado) VALUES
             ('w1', ?1, 'g', 'W1', '573119998877', 'Pedro', 0, '2026-12-03', 'Listo', 'texto', '2026-12-03'),
             ('w2', ?1, 'g', 'W2', '573152223344', 'Eva', 0, '2026-12-03', 'Ok', 'texto', '2026-12-03')",
        ] {
            sqlx::query(sql).bind(ORG).execute(&pool).await.unwrap();
        }
        (tmp, pool)
    }

    #[tokio::test]
    async fn junta_solo_lo_seguro_y_respeta_lo_que_separa_el_usuario() {
        let (_tmp, pool) = base_prueba().await;
        assert_eq!(unir_solas(&pool, ORG).await.unwrap(), 1, "solo Ana");
        let ana = de_contacto(&pool, ORG, "correo", "ana@entidad.example")
            .await
            .unwrap()
            .unwrap();
        let ficha = por_id(&pool, ORG, &ana).await.unwrap();
        assert_eq!(ficha.nombre, "Ana Ruiz");
        assert_eq!(
            ficha
                .contactos
                .iter()
                .map(|c| c.valor.as_str())
                .collect::<Vec<_>>(),
            ["ana@entidad.example", "573001234567"]
        );
        assert_eq!(
            de_contacto(&pool, ORG, "wa", "573119998877").await.unwrap(),
            None,
            "el número de Pedro también está en la firma de Luis: no se junta solo"
        );
        assert_eq!(
            de_contacto(&pool, ORG, "wa", "573152223344").await.unwrap(),
            None,
            "el de Eva está en un solo correo: no basta"
        );
        // Mirar una ficha no crea nada (sigue pudiendo juntarse sola).
        let vista = ver(&pool, ORG, "correo", "eva@obra.example").await.unwrap();
        assert_eq!((vista.id.as_str(), vista.nombre.as_str()), ("", "Eva"));
        sqlx::query(
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, texto, ruta_eml,
                 fecha, creado)
             VALUES ('c5', ?, 'k', 'm5', 'recibidos', 'eva@obra.example', 'Eva\nCel. 315 222 3344', 'x',
                 '2026-12-04', '2026-12-04T10:00:00Z')",
        )
        .bind(ORG)
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            unir_solas(&pool, ORG).await.unwrap(),
            1,
            "Eva, con su segundo correo"
        );
        assert!(
            de_contacto(&pool, ORG, "wa", "573152223344")
                .await
                .unwrap()
                .is_some()
        );
        // Otra vez no repite nada; lo que el usuario separa no se vuelve a juntar.
        assert_eq!(unir_solas(&pool, ORG).await.unwrap(), 0);
        separar(&pool, ORG, "wa", "573001234567@s.whatsapp.net")
            .await
            .unwrap();
        assert_eq!(unir_solas(&pool, ORG).await.unwrap(), 0);
        assert_ne!(
            de_contacto(&pool, ORG, "wa", "573001234567").await.unwrap(),
            Some(ana)
        );
    }

    #[tokio::test]
    async fn juntar_dos_fichas_las_vuelve_una_con_todo() {
        let (_tmp, pool) = base_prueba().await;
        let pedro = ficha(&pool, ORG, "correo", "pedro@obra.example")
            .await
            .unwrap();
        assert_eq!(pedro.nombre, "Pedro");
        let del_wa = ficha(&pool, ORG, "wa", "573119998877").await.unwrap();
        guardar(
            &pool,
            ORG,
            &del_wa.id,
            "Pedro Gómez",
            true,
            Some("Residente"),
        )
        .await
        .unwrap();
        a_cargo(&pool, ORG, "c1", Some(&del_wa.id)).await.unwrap();
        assert!(
            a_cargo(&pool, ORG, "c1", Some(&pedro.id)).await.is_err(),
            "solo a alguien del equipo"
        );

        juntar(&pool, ORG, &pedro.id, "wa", "573119998877", "manual")
            .await
            .unwrap();
        let junto = por_id(&pool, ORG, &pedro.id).await.unwrap();
        assert_eq!(junto.contactos.len(), 2);
        assert!(junto.equipo);
        assert_eq!(junto.nota.as_deref(), Some("Residente"));
        assert!(
            por_id(&pool, ORG, &del_wa.id).await.is_err(),
            "la otra ficha ya no está"
        );
        let cargo: Option<String> =
            sqlx::query_scalar("SELECT a_cargo FROM correos WHERE id = 'c1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            cargo,
            Some(pedro.id.clone()),
            "el correo a cargo pasa a la ficha que queda"
        );
        assert_eq!(equipo(&pool, ORG).await.unwrap().len(), 1);

        // Sale del equipo: deja de tener correos a cargo.
        guardar(&pool, ORG, &pedro.id, "Pedro Gómez", false, None)
            .await
            .unwrap();
        let cargo: Option<String> =
            sqlx::query_scalar("SELECT a_cargo FROM correos WHERE id = 'c1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(cargo, None);
    }
}
