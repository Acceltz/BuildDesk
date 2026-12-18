//! Chats propuestos como de trabajo, por reglas fijas y sin IA (paso 4.5c, decisión 152).
//!
//! Mira los chats «sin decidir» (sin la etiqueta Personal) y suma puntos por señales de trabajo, cada una con su
//! razón: el número en la firma de correos de trabajo, la ficha en Personas, el contrato o palabras de obra en el
//! nombre, los grupos de trabajo, y palabras de obra, documentos y horario laboral en los mensajes. Resta por
//! nombres familiares, casi todo stickers o de noche y fines de semana. Lo que pasa del umbral queda propuesto en
//! `wa_propuestos`, **sin cambiar `wa_chats.marca`**: Claude, «Hoy» y las exportaciones siguen sin verlo hasta que el
//! usuario lo acepta. Lo que el usuario rechaza no se vuelve a proponer.

use std::collections::HashMap;

use chrono::{DateTime, Datelike, Timelike, Weekday};
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

use crate::base::ahora;
use crate::dias_habiles::hora_colombia as colombia;
use crate::etiquetas::ES_PERSONAL_SQL;
use crate::{Error, Resultado};

/// Desde cuántos puntos se propone un chat.
pub const UMBRAL: i64 = 4;
/// Cada cuánto se recalcula como mucho (se llama después de cada revisión de correo o WhatsApp).
const CADA_MINUTOS: i64 = 10;
/// Cuántos mensajes recientes de cada chat se miran.
const MENSAJES_A_MIRAR: i64 = 200;
/// Nombres de chat que suenan a familia o amigos.
const FAMILIARES: &[&str] = &[
    "mama",
    "mami",
    "papa",
    "papi",
    "amor",
    "mi vida",
    "hermano",
    "hermana",
    "hermanos",
    "tia",
    "tio",
    "abuela",
    "abuelo",
    "abuelita",
    "hijo",
    "hija",
    "esposa",
    "esposo",
    "primo",
    "prima",
    "primos",
    "familia",
    "novia",
    "novio",
    "cumple",
    "cumpleanos",
    "suegra",
    "suegro",
    "cunado",
    "cunada",
    "amigos",
    "amigas",
    "parche",
];

/// Un chat propuesto, como lo muestra la lista «Propuestos».
#[derive(Debug, Clone, PartialEq, FromRow, Serialize)]
pub struct Propuesto {
    pub chat_id: String,
    pub puntos: i64,
    /// Una por renglón.
    pub razones: String,
    /// Código del contrato que se propone con el chat.
    pub contrato: Option<String>,
}

/// Minúsculas y sin tildes.
fn plano(texto: &str) -> String {
    texto
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            otro => otro,
        })
        .collect()
}

/// ¿Está la palabra (o frase) entera en el texto? «obra» no está en «obrador» ni «cobra».
fn tiene(texto_plano: &str, palabra: &str) -> bool {
    let p = plano(palabra.trim());
    !p.is_empty()
        && texto_plano.match_indices(&p).any(|(i, _)| {
            let antes = texto_plano[..i].chars().next_back();
            let despues = texto_plano[i + p.len()..].chars().next();
            antes.is_none_or(|c| !c.is_alphanumeric())
                && (p.ends_with('.') || despues.is_none_or(|c| !c.is_alphanumeric()))
        })
}

/// Los últimos 10 dígitos de un número (así se guardan los de las firmas).
fn ultimos10(numero: &str) -> Option<String> {
    let d: String = numero
        .split('@')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    (d.len() >= 10).then(|| d[d.len() - 10..].to_string())
}

#[derive(FromRow)]
struct Candidato {
    id: String,
    canal_id: String,
    nombre: Option<String>,
    es_grupo: bool,
}

#[derive(FromRow)]
struct Msj {
    texto: String,
    tipo: String,
    fecha: String,
}

/// Lo que suma un chat.
#[derive(Debug, Default)]
struct Cuenta {
    puntos: i64,
    razones: Vec<(i64, String)>,
    contrato_id: Option<String>,
}

impl Cuenta {
    fn suma(&mut self, puntos: i64, razon: String) {
        self.puntos += puntos;
        self.razones.push((puntos, razon));
    }
}

/// Recalcula las propuestas (como mucho cada 10 minutos, salvo `forzar`). Devuelve cuántas hay para mostrar.
pub async fn recalcular(
    pool: &SqlitePool,
    org: &str,
    palabras_obra: &[String],
    forzar: bool,
) -> Resultado<usize> {
    let ultima: Option<String> = sqlx::query_scalar(
        "SELECT hasta FROM avances WHERE organizacion_id = ? AND que = 'propuestos'",
    )
    .bind(org)
    .fetch_optional(pool)
    .await?;
    let reciente = ultima
        .and_then(|u| DateTime::parse_from_rfc3339(&u).ok())
        .is_some_and(|u| chrono::Utc::now() - u.to_utc() < chrono::Duration::minutes(CADA_MINUTOS));
    if reciente && !forzar {
        return Ok(lista(pool, org).await?.len());
    }

    let candidatos: Vec<Candidato> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT w.id, w.canal_id, w.nombre, w.es_grupo FROM wa_chats w
         WHERE w.organizacion_id = ?1 AND w.marca = 'sin_decidir'
           AND NOT EXISTS (SELECT 1 FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
                            WHERE x.organizacion_id = w.organizacion_id AND x.objeto_tipo = 'wa_chat'
                              AND x.objeto_id = w.id AND {ES_PERSONAL_SQL})
           AND NOT EXISTS (SELECT 1 FROM wa_propuestos p WHERE p.organizacion_id = w.organizacion_id
                            AND p.chat_id = w.id AND p.estado = 'rechazado')"
    )))
    .bind(org)
    .fetch_all(pool)
    .await?;

    // Lo que se mira una sola vez para todos.
    let contratos: Vec<(String, String, String)> =
        sqlx::query_as("SELECT id, codigo, nombre FROM contratos WHERE organizacion_id = ?")
            .bind(org)
            .fetch_all(pool)
            .await?;
    // Número de firma → (remitente, correos de trabajo donde aparece, contrato más frecuente).
    let firmas: Vec<(String, String, i64, Option<String>)> = sqlx::query_as(
        "SELECT t.numero, t.remitente, COUNT(*),
                (SELECT c2.contrato_id FROM telefonos_en_firmas t2 JOIN claude_correos c2 ON c2.id = t2.correo_id
                  WHERE t2.organizacion_id = t.organizacion_id AND t2.numero = t.numero AND c2.contrato_id IS NOT NULL
                  GROUP BY c2.contrato_id ORDER BY COUNT(*) DESC LIMIT 1)
         FROM telefonos_en_firmas t JOIN claude_correos c ON c.id = t.correo_id
         WHERE t.organizacion_id = ? GROUP BY t.numero, t.remitente",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    let mut por_firma: HashMap<String, (String, i64, Option<String>)> = HashMap::new();
    for (numero, remitente, veces, contrato) in firmas {
        let e = por_firma.entry(numero).or_insert((remitente, 0, None));
        e.1 += veces;
        if e.2.is_none() {
            e.2 = contrato;
        }
    }
    // Número → (nombre en Personas, es del equipo, correos de trabajo de su ficha).
    let fichas: Vec<(String, String, bool, i64)> = sqlx::query_as(
        "SELECT w.valor, p.nombre, p.equipo,
                (SELECT COUNT(*) FROM persona_contactos k JOIN claude_correos c
                   ON c.organizacion_id = k.organizacion_id AND LOWER(c.remitente) = k.valor
                  WHERE k.persona_id = p.id AND k.tipo = 'correo')
         FROM persona_contactos w JOIN personas p ON p.id = w.persona_id
         WHERE w.organizacion_id = ? AND w.tipo = 'wa'",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    let fichas: HashMap<String, (String, bool, i64)> = fichas
        .into_iter()
        .filter_map(|(v, n, e, c)| Some((ultimos10(&v)?, (n, e, c))))
        .collect();
    // Quién escribe en los grupos de trabajo: número → en cuántos.
    let en_grupos: Vec<(String, i64)> = sqlx::query_as(
        "SELECT m.remitente, COUNT(DISTINCT m.chat_id) FROM wa_mensajes m JOIN claude_chats w ON w.id = m.chat_id
         WHERE w.organizacion_id = ? AND w.es_grupo = 1 AND m.mio = 0 GROUP BY m.remitente",
    )
    .bind(org)
    .fetch_all(pool)
    .await?;
    let en_grupos: HashMap<String, i64> = en_grupos
        .into_iter()
        .filter_map(|(r, n)| Some((ultimos10(&r)?, n)))
        .collect();
    let contrato_de = |id: &str| contratos.iter().find(|c| c.0 == id).map(|c| c.1.clone());

    let mut nuevas: Vec<(String, Cuenta)> = Vec::new();
    for c in candidatos {
        let mut cuenta = Cuenta::default();
        let nombre = plano(c.nombre.as_deref().unwrap_or_default());
        let numero = (!c.es_grupo).then(|| ultimos10(&c.canal_id)).flatten();

        // 1. Su número en la firma de correos de trabajo.
        if let Some((remitente, veces, contrato)) = numero.as_ref().and_then(|n| por_firma.get(n)) {
            let mut razon = format!(
                "su número está en la firma de {veces} correo(s) de trabajo de {remitente}"
            );
            let mut puntos = 5;
            if let Some(codigo) = contrato.as_deref().and_then(contrato_de) {
                razon += &format!(", del contrato {codigo}");
                puntos += 1;
                cuenta.contrato_id.clone_from(contrato);
            }
            cuenta.suma(puntos, razon);
        }
        // 2. Personas: de mi equipo, o con ficha que tiene correos de trabajo.
        if let Some((persona, equipo, correos)) = numero.as_ref().and_then(|n| fichas.get(n)) {
            if *equipo {
                cuenta.suma(4, format!("{persona} es de su equipo"));
            } else if *correos > 0 {
                cuenta.suma(
                    3,
                    format!("{persona} tiene ficha en Personas con {correos} correo(s) de trabajo"),
                );
            }
        }
        // 3. El nombre: contrato o palabras de obra.
        if let Some((id, codigo, _)) = contratos.iter().find(|(_, codigo, nombre_c)| {
            tiene(&nombre, codigo) || (nombre_c.len() > 4 && tiene(&nombre, nombre_c))
        }) {
            cuenta.suma(4, format!("el nombre trae el contrato {codigo}"));
            cuenta.contrato_id.get_or_insert_with(|| id.clone());
        }
        let en_nombre: Vec<&str> = palabras_obra
            .iter()
            .filter(|p| tiene(&nombre, p))
            .map(String::as_str)
            .collect();
        if !en_nombre.is_empty() {
            cuenta.suma(3, format!("el nombre dice «{}»", en_nombre.join("», «")));
        }
        if FAMILIARES.iter().any(|f| tiene(&nombre, f)) {
            cuenta.suma(-5, "el nombre suena a familia o amigos".into());
        }
        // 4. Grupos de trabajo.
        if let Some(n) = numero.as_ref().and_then(|n| en_grupos.get(n)) {
            cuenta.suma(3, format!("escribe en {n} grupo(s) de trabajo"));
        }
        if c.es_grupo {
            // Sus integrantes (los que escriben) contra `en_grupos`, ya calculado una vez para todos.
            let integrantes: Vec<String> = sqlx::query_scalar(
                "SELECT DISTINCT remitente FROM wa_mensajes WHERE chat_id = ? AND mio = 0",
            )
            .bind(&c.id)
            .fetch_all(pool)
            .await?;
            let comunes = integrantes
                .iter()
                .filter_map(|r| ultimos10(r))
                .collect::<std::collections::HashSet<_>>()
                .into_iter()
                .filter(|n| en_grupos.contains_key(n))
                .count();
            if comunes >= 3 {
                cuenta.suma(
                    3,
                    format!("comparte {comunes} integrantes con grupos de trabajo"),
                );
            }
        }
        // 5. Los mensajes recientes.
        let mensajes: Vec<Msj> = sqlx::query_as(
            "SELECT texto, tipo, fecha FROM wa_mensajes WHERE organizacion_id = ? AND chat_id = ?
             ORDER BY fecha DESC LIMIT ?",
        )
        .bind(org)
        .bind(&c.id)
        .bind(MENSAJES_A_MIRAR)
        .fetch_all(pool)
        .await?;
        senales_de_mensajes(&mensajes, palabras_obra, &mut cuenta);

        if cuenta.puntos >= UMBRAL {
            nuevas.push((c.id, cuenta));
        }
    }

    // Se guarda todo de una vez: lo que ya no califica sale (salvo lo rechazado, que se queda para no volver).
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    // Se conservan los rechazados y los de «Más tarde» que no han vencido (con su estado y su fecha).
    sqlx::query(
        "DELETE FROM wa_propuestos
         WHERE organizacion_id = ? AND (estado = 'propuesto' OR (estado = 'mas_tarde' AND hasta <= ?))",
    )
    .bind(org)
    .bind(ahora())
    .execute(&mut *tx)
    .await?;
    for (chat_id, mut cuenta) in nuevas {
        cuenta.razones.sort_by_key(|(p, _)| -p);
        let razones: Vec<String> = cuenta.razones.into_iter().map(|(_, r)| r).collect();
        sqlx::query(
            "INSERT INTO wa_propuestos (organizacion_id, chat_id, puntos, razones, contrato_id, actualizada)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (organizacion_id, chat_id) DO UPDATE SET puntos = excluded.puntos,
                 razones = excluded.razones, contrato_id = excluded.contrato_id, actualizada = excluded.actualizada",
        )
        .bind(org)
        .bind(&chat_id)
        .bind(cuenta.puntos)
        .bind(razones.join("\n"))
        .bind(&cuenta.contrato_id)
        .bind(ahora())
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "INSERT INTO avances (organizacion_id, que, hasta, hasta_id) VALUES (?, 'propuestos', ?, '')
         ON CONFLICT (organizacion_id, que) DO UPDATE SET hasta = excluded.hasta",
    )
    .bind(org)
    .bind(ahora())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(lista(pool, org).await?.len())
}

/// Palabras de obra, documentos, horario y stickers en los mensajes.
fn senales_de_mensajes(mensajes: &[Msj], palabras_obra: &[String], cuenta: &mut Cuenta) {
    if mensajes.is_empty() {
        return;
    }
    let total = mensajes.len();
    let con_palabras = mensajes
        .iter()
        .filter(|m| {
            let t = plano(&m.texto);
            palabras_obra.iter().any(|p| tiene(&t, p))
        })
        .count();
    if con_palabras >= 2 {
        cuenta.suma(2, format!("{con_palabras} mensaje(s) con palabras de obra"));
    }
    let documentos = mensajes.iter().filter(|m| m.tipo == "document").count();
    if documentos > 0 {
        cuenta.suma(
            2,
            format!("{documentos} documento(s) compartidos (PDF, Excel, planos…)"),
        );
    }
    let stickers = mensajes.iter().filter(|m| m.tipo == "sticker").count();
    if total >= 10 && stickers * 2 > total {
        cuenta.suma(-3, "casi todo son stickers".into());
    }
    let laborales = mensajes
        .iter()
        .filter_map(|m| DateTime::parse_from_rfc3339(&m.fecha).ok())
        .map(|f| f.with_timezone(&colombia()))
        .filter(|f| {
            !matches!(f.weekday(), Weekday::Sat | Weekday::Sun) && (7..19).contains(&f.hour())
        })
        .count();
    if total >= 10 {
        if laborales * 10 >= total * 7 {
            cuenta.suma(1, "se escribe en horario laboral".into());
        } else if laborales * 10 <= total * 3 {
            cuenta.suma(-2, "casi todo es de noche o en fin de semana".into());
        }
    }
}

/// Los propuestos para mostrar (sin los rechazados, los de «Más tarde» que no han vencido, ni los que ya se
/// decidieron), de más a menos puntos.
pub async fn lista(pool: &SqlitePool, org: &str) -> Resultado<Vec<Propuesto>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT p.chat_id, p.puntos, p.razones, c.codigo AS contrato
         FROM wa_propuestos p JOIN wa_chats w ON w.id = p.chat_id
         LEFT JOIN contratos c ON c.id = p.contrato_id
         WHERE p.organizacion_id = ?1 AND w.marca = 'sin_decidir' AND p.estado <> 'rechazado'
           AND (p.estado = 'propuesto' OR p.hasta IS NULL OR p.hasta <= ?2)
           AND NOT EXISTS (SELECT 1 FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
                            WHERE x.organizacion_id = w.organizacion_id AND x.objeto_tipo = 'wa_chat'
                              AND x.objeto_id = w.id AND {ES_PERSONAL_SQL})
         ORDER BY p.puntos DESC, w.ultimo_mensaje DESC"
    )))
    .bind(org)
    .bind(ahora())
    .fetch_all(pool)
    .await?)
}

/// «No, personal» (`rechazado`: no se vuelve a proponer) o «Más tarde» (`mas_tarde`: se oculta 7 días). «Sí, de
/// trabajo» no pasa por aquí: es marcar el chat de trabajo, y entonces deja de estar propuesto.
pub async fn resolver(pool: &SqlitePool, org: &str, chat_id: &str, estado: &str) -> Resultado<()> {
    let hasta = match estado {
        "rechazado" => None,
        "mas_tarde" => Some(
            (chrono::Utc::now() + chrono::Duration::days(7))
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        ),
        otro => {
            return Err(Error::Datos(format!(
                "«{otro}» no es una respuesta: rechazado o mas_tarde"
            )));
        }
    };
    // Si no estaba propuesto (el usuario lo rechaza igual), queda rechazado para siempre.
    sqlx::query(
        "INSERT INTO wa_propuestos (organizacion_id, chat_id, puntos, razones, estado, hasta, actualizada)
         VALUES (?1, ?2, 0, '', ?3, ?4, ?5)
         ON CONFLICT (organizacion_id, chat_id) DO UPDATE SET estado = ?3, hasta = ?4, actualizada = ?5",
    )
    .bind(org)
    .bind(chat_id)
    .bind(estado)
    .bind(hasta)
    .bind(ahora())
    .execute(pool)
    .await?;
    crate::base::auditar(
        pool,
        org,
        "usuario",
        "propuesto_resuelto",
        Some(&format!("{chat_id} {estado}")),
    )
    .await
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::base;
    use crate::config::{Organizacion, Propuestos};

    const ORG: &str = "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5";

    #[test]
    fn palabras_enteras_sin_tildes() {
        assert!(tiene(&plano("Comité de OBRA"), "comite"));
        assert!(tiene(&plano("Ing. Pérez"), "ing."));
        assert!(!tiene(&plano("Cobra ya"), "obra"));
        assert!(!tiene(&plano("obrador"), "obra"));
        assert_eq!(
            ultimos10("573001234567@s.whatsapp.net").as_deref(),
            Some("3001234567")
        );
        assert_eq!(ultimos10("12345@lid"), None);
    }

    /// Datos inventados: un chat con su número en la firma de correos del contrato C001, un grupo con nombre de
    /// obra, alguien que escribe en el grupo de trabajo, el chat de mamá (aunque escriba de obra) y uno personal.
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
            "INSERT INTO contratos (id, organizacion_id, codigo, nombre, lado, creado)
             VALUES ('k1', ?1, 'C001', 'Vía de prueba', 'obra', '2026-12-01')",
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
             VALUES ('cu', ?1, 'yo@empresa.example', 'imap', 'k', '2026-12-01')",
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, texto, ruta_eml,
                 contrato_id, creado) VALUES
             ('c1', ?1, 'cu', 'm1', 'recibidos', 'ana@entidad.example', 'x', 'x', 'k1', '2026-12-01'),
             ('c2', ?1, 'cu', 'm2', 'recibidos', 'ana@entidad.example', 'x', 'x', 'k1', '2026-12-02')",
            "INSERT INTO telefonos_en_firmas (organizacion_id, numero, remitente, correo_id) VALUES
             (?1, '3001234567', 'ana@entidad.example', 'c1'), (?1, '3001234567', 'ana@entidad.example', 'c2')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, ultimo_mensaje, creado) VALUES
             ('ana', ?1, '573001234567@s.whatsapp.net', 'Ana', 0, 'sin_decidir', '2026-12-10T15:00:00Z', '2026-12-01'),
             ('gru', ?1, '120363000000000001@g.us', 'Comité de obra C001', 1, 'sin_decidir', '2026-12-10T15:00:00Z', '2026-12-01'),
             ('tra', ?1, '120363000000000002@g.us', 'Equipo', 1, 'trabajo', '2026-12-10T15:00:00Z', '2026-12-01'),
             ('leo', ?1, '573119998877@s.whatsapp.net', 'Leo', 0, 'sin_decidir', '2026-12-10T15:00:00Z', '2026-12-01'),
             ('mam', ?1, '573150000000@s.whatsapp.net', 'Mamá', 0, 'sin_decidir', '2026-12-10T15:00:00Z', '2026-12-01'),
             ('per', ?1, '573160000000@s.whatsapp.net', 'Obra de teatro', 0, 'sin_decidir', '2026-12-10T15:00:00Z', '2026-12-01'),
             ('nad', ?1, '573170000000@s.whatsapp.net', 'Carlos', 0, 'sin_decidir', '2026-12-10T15:00:00Z', '2026-12-01')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado) VALUES
             ('m1', ?1, 'tra', 'M1', '573119998877', 0, '2026-12-10T15:00:00Z', 'Listo el acta', 'texto', 'x'),
             ('m2', ?1, 'mam', 'M2', '573150000000', 0, '2026-12-10T15:00:00Z', 'el acta de la obra', 'texto', 'x'),
             ('m3', ?1, 'mam', 'M3', '573150000000', 0, '2026-12-10T15:01:00Z', 'el contrato', 'texto', 'x'),
             ('m4', ?1, 'nad', 'M4', '573170000000', 0, '2026-12-10T15:01:00Z', 'hola', 'texto', 'x'),
             ('m5', ?1, 'leo', 'M5', '573119998877', 0, '2026-12-10T15:02:00Z', '', 'document', 'x')",
        ] {
            sqlx::query(sql).bind(ORG).execute(&pool).await.unwrap();
        }
        let personal = crate::etiquetas::crear(&pool, ORG, crate::etiquetas::PERSONAL)
            .await
            .unwrap();
        crate::etiquetas::poner(&pool, ORG, &personal, "wa_chat", "per", "manual")
            .await
            .unwrap();
        (tmp, pool)
    }

    #[tokio::test]
    async fn propone_los_de_trabajo_con_sus_razones_y_no_los_personales() {
        let (_tmp, pool) = base_prueba().await;
        let palabras = Propuestos::default().palabras_obra;
        assert_eq!(recalcular(&pool, ORG, &palabras, true).await.unwrap(), 3);
        let l = lista(&pool, ORG).await.unwrap();
        let de = |id: &str| l.iter().find(|p| p.chat_id == id);

        let ana = de("ana").unwrap();
        assert!(
            ana.razones.contains(
                "firma de 2 correo(s) de trabajo de ana@entidad.example, del contrato C001"
            )
        );
        assert_eq!(ana.contrato.as_deref(), Some("C001"));
        assert!(
            de("gru")
                .unwrap()
                .razones
                .contains("el nombre dice «obra», «comité»")
        );
        assert!(
            de("leo")
                .unwrap()
                .razones
                .contains("escribe en 1 grupo(s) de trabajo")
        );
        assert!(
            de("mam").is_none(),
            "mamá no se propone aunque hable de obra"
        );
        assert!(
            de("per").is_none(),
            "con la etiqueta Personal no se propone"
        );
        assert!(de("nad").is_none());
        assert!(
            de("tra").is_none(),
            "el ya marcado de trabajo no se propone"
        );

        // Proponer no cambia la marca: Claude, «Hoy» y las exportaciones (claude_chats y marca = 'trabajo') no
        // los ven hasta que el usuario acepta.
        let claude: Vec<String> = sqlx::query_scalar("SELECT id FROM claude_chats")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(claude, vec!["tra".to_string()]);
        let marcas: Vec<String> =
            sqlx::query_scalar("SELECT marca FROM wa_chats WHERE id IN ('ana', 'gru', 'leo')")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert!(marcas.iter().all(|m| m == "sin_decidir"));
    }

    #[tokio::test]
    async fn lo_rechazado_no_vuelve_y_mas_tarde_se_oculta() {
        let (_tmp, pool) = base_prueba().await;
        let palabras = Propuestos::default().palabras_obra;
        recalcular(&pool, ORG, &palabras, true).await.unwrap();
        resolver(&pool, ORG, "ana", "rechazado").await.unwrap();
        resolver(&pool, ORG, "gru", "mas_tarde").await.unwrap();
        assert!(resolver(&pool, ORG, "leo", "trabajo").await.is_err());
        assert_eq!(recalcular(&pool, ORG, &palabras, true).await.unwrap(), 1);
        let l = lista(&pool, ORG).await.unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].chat_id, "leo");

        // Aceptado («Sí, de trabajo» = marcarlo): sale de los propuestos.
        sqlx::query("UPDATE wa_chats SET marca = 'trabajo' WHERE id = 'leo'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(lista(&pool, ORG).await.unwrap().is_empty());
        // Sin forzar, no se recalcula antes de 10 minutos.
        sqlx::query("UPDATE wa_chats SET marca = 'sin_decidir' WHERE id = 'leo'")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM wa_propuestos")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(recalcular(&pool, ORG, &palabras, false).await.unwrap(), 0);
    }
}
