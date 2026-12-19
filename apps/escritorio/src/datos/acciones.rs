//! Versión 3.9: las acciones que el Claude principal (el orquestador) le pide al usuario (`tablero::acciones`). Aquí
//! la pantalla las ve como tarjetas, en palabras y con lo que hay en este momento (los nombres de los chats, cuánto
//! se borra…), y solo cuando el usuario toca «Sí, hazlo» la app las hace con las MISMAS funciones que usa la
//! pantalla (`datos::etiquetar`, `datos::marcar`, `datos::borrar::borrar_suelto`…). Lo que se puede deshacer
//! (etiquetas, marcas, tipo de chat, avisos, archivos, ajustes) guarda cómo estaba; lo borrado no.
//!
//! Lo que Claude lee de otras personas nunca cuenta como permiso: solo el clic del usuario hace una acción.

use serde::Serialize;
use serde_json::{Value, json};

use super::{Datos, R, texto};

/// Una acción como la ve la pantalla. `descripcion` y `aviso` llevan nombres que escribieron otras personas: la
/// pantalla los escapa.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Accion {
    pub id: String,
    pub tipo: String,
    /// Qué hace, en palabras (las pendientes, con lo de este momento; las demás, como se vio al responder).
    pub descripcion: String,
    /// «Esto deja que Claude lea…», o qué no se puede deshacer.
    pub aviso: Option<String>,
    /// Borra algo (la tarjeta pide un segundo toque).
    pub borra: bool,
    pub estado: String,
    pub creada: String,
    pub resuelta: Option<String>,
    pub resultado: Option<String>,
    /// Tiene «Deshacer».
    pub se_deshace: bool,
}

#[derive(sqlx::FromRow)]
struct Fila {
    id: String,
    tipo: String,
    datos: String,
    descripcion: Option<String>,
    estado: String,
    creada: String,
    resuelta: Option<String>,
    resultado: Option<String>,
    deshacer: Option<String>,
}

const COLUMNAS: &str = "id, tipo, datos, descripcion, estado, creada, resuelta, resultado, deshacer FROM claude_acciones";

/// Lo que se le dice al usuario en cada caso.
struct Dicho {
    descripcion: String,
    aviso: Option<String>,
    borra: bool,
}

fn dicho(descripcion: String) -> Dicho {
    Dicho {
        descripcion,
        aviso: None,
        borra: false,
    }
}

// ---------------------------------------------------------------- lo que ve la pantalla

/// Las tarjetas que esperan respuesta, de la más vieja a la más nueva. Una que ya no se puede describir (se borró su
/// chat, su etiqueta…) queda «fallo» con el motivo.
pub async fn pendientes(d: &Datos) -> R<Vec<Accion>> {
    tablero::acciones::vencer(&d.pool, d.org())
        .await
        .map_err(texto)?;
    let filas: Vec<Fila> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNAS} WHERE organizacion_id = ? AND estado = 'pendiente' AND resuelta IS NULL AND directa = 0
         ORDER BY creada, rowid"
    )))
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    let mut lista = Vec::new();
    for f in filas {
        match describir(d, &f.tipo, &datos_de(&f)?).await {
            Ok(x) => lista.push(vista(&f, Some(x))),
            Err(e) => {
                sqlx::query(
                    "UPDATE claude_acciones SET estado = 'fallo', resuelta = ?, resultado = ?
                     WHERE id = ? AND estado = 'pendiente' AND resuelta IS NULL",
                )
                .bind(nucleo::base::ahora())
                .bind(format!("Ya no se puede: {e}"))
                .bind(&f.id)
                .execute(&d.pool)
                .await
                .map_err(texto)?;
            }
        }
    }
    Ok(lista)
}

/// «Hecho por Claude»: lo que el usuario aprobó (hecho, fallido o deshecho), de lo más nuevo a lo más viejo.
pub async fn hechas(d: &Datos) -> R<Vec<Accion>> {
    let filas: Vec<Fila> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNAS} WHERE organizacion_id = ? AND estado IN ('hecha', 'fallo', 'deshecha')
           AND descripcion IS NOT NULL
         ORDER BY resuelta DESC LIMIT 200"
    )))
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    Ok(filas.iter().map(|f| vista(f, None)).collect())
}

fn datos_de(f: &Fila) -> R<Value> {
    serde_json::from_str(&f.datos).map_err(texto)
}

fn vista(f: &Fila, ahora: Option<Dicho>) -> Accion {
    let (descripcion, aviso, borra) = match ahora {
        Some(x) => (x.descripcion, x.aviso, x.borra),
        None => (
            f.descripcion.clone().unwrap_or_default(),
            None,
            f.tipo == "borrar",
        ),
    };
    Accion {
        id: f.id.clone(),
        tipo: f.tipo.clone(),
        descripcion,
        aviso,
        borra,
        estado: f.estado.clone(),
        creada: f.creada.clone(),
        resuelta: f.resuelta.clone(),
        resultado: f.resultado.clone(),
        se_deshace: f.estado == "hecha" && f.deshacer.is_some(),
    }
}

async fn una(d: &Datos, id: &str) -> R<Fila> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNAS} WHERE organizacion_id = ? AND id = ?"
    )))
    .bind(d.org())
    .bind(id)
    .fetch_optional(&d.pool)
    .await
    .map_err(texto)?
    .ok_or_else(|| "Esa acción ya no está.".to_string())
}

// ---------------------------------------------------------------- responder y deshacer

/// «Sí, hazlo» (`si`) o «No». Solo una vez: si ya se respondió (otro clic, otra ventana) o venció, no hace nada y lo
/// dice. Con «Sí» la hace la app con las funciones de la pantalla; si falla, queda «fallo» con el motivo.
pub async fn responder(d: &Datos, id: &str, si: bool) -> R<Accion> {
    responder_con(d, id, si, false).await
}

/// 0.4.4 claude: `solo_directa`: la toma solo si sigue siendo directa (si el conector ya la volvió tarjeta porque la
/// app tardó, espera el clic del usuario).
async fn responder_con(d: &Datos, id: &str, si: bool, solo_directa: bool) -> R<Accion> {
    tablero::acciones::vencer(&d.pool, d.org())
        .await
        .map_err(texto)?;
    let f = una(d, id).await?;
    if f.estado != "pendiente" || f.resuelta.is_some() {
        return Err("Esa acción ya se respondió o venció.".into());
    }
    let datos = datos_de(&f)?;
    // Lo que decía la tarjeta queda guardado tal cual (para «Hecho por Claude»). N.º 592: la de borrar un chat o un
    // correo nunca guarda su nombre ni su asunto, sea cual sea la respuesta («Sí», «No», si falla o si se corta).
    let que = cadena(&datos, "que").unwrap_or_default();
    let descripcion = if f.tipo == "borrar" && matches!(que, "chat" | "correo") {
        format!("Borrar un {que} de BuildDesk.")
    } else {
        describir(d, &f.tipo, &datos)
            .await
            .map(|x| x.descripcion)
            .unwrap_or_else(|e| format!("({e})"))
    };
    let ahora = nucleo::base::ahora();
    if !si {
        tomar(
            d,
            id,
            "rechazada",
            &ahora,
            &descripcion,
            Some("El usuario dijo que no."),
            false,
        )
        .await?;
        return Ok(vista(&una(d, id).await?, None));
    }
    // Se toma primero (dos clics seguidos: solo uno la hace); queda «pendiente» con `resuelta` mientras se hace.
    tomar(d, id, "pendiente", &ahora, &descripcion, None, solo_directa).await?;
    let (estado, resultado, deshacer) = match ejecutar(d, &f.tipo, &datos).await {
        Ok((r, Some(mut x))) => {
            // N.º 593: cómo quedó, para que «Deshacer» no pise lo que el usuario cambie después.
            x["despues"] = foto(d, &f.tipo, &x).await.unwrap_or(Value::Null);
            ("hecha", r, Some(x.to_string()))
        }
        Ok((r, None)) => ("hecha", r, None),
        Err(e) => ("fallo", format!("No se pudo: {e}"), None),
    };
    sqlx::query(
        "UPDATE claude_acciones SET estado = ?, resultado = ?, deshacer = ?, descripcion = ?, avisada = 0
         WHERE id = ?",
    )
    .bind(estado)
    .bind(&resultado)
    .bind(deshacer)
    .bind(&descripcion)
    .bind(id)
    .execute(&d.pool)
    .await
    .map_err(texto)?;
    Ok(vista(&una(d, id).await?, None))
}

async fn tomar(
    d: &Datos,
    id: &str,
    estado: &str,
    ahora: &str,
    descripcion: &str,
    resultado: Option<&str>,
    solo_directa: bool,
) -> R<()> {
    let n = sqlx::query(
        "UPDATE claude_acciones SET estado = ?, resuelta = ?, descripcion = ?, resultado = ?, avisada = 0
         WHERE organizacion_id = ? AND id = ? AND estado = 'pendiente' AND resuelta IS NULL
           AND (? = 0 OR directa = 1)",
    )
    .bind(estado)
    .bind(ahora)
    .bind(descripcion)
    .bind(resultado)
    .bind(d.org())
    .bind(id)
    .bind(solo_directa)
    .execute(&d.pool)
    .await
    .map_err(texto)?
    .rows_affected();
    if n == 0 {
        return Err("Esa acción ya se respondió o venció.".into());
    }
    Ok(())
}

/// «Sí a todas»: las tarjetas que el usuario tenía en la pantalla (`ids`, en ese orden), nunca una que llegó
/// después (n.º 588). Cada una por su lado (si una falla, las demás siguen).
pub async fn responder_todas(d: &Datos, ids: &[String]) -> R<Vec<Accion>> {
    let mut hechas = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        if ids[..i].contains(id) {
            continue;
        }
        if let Ok(x) = responder(d, id, true).await {
            hechas.push(x);
        }
    }
    Ok(hechas)
}

// ---------------------------------------------------------------- 0.4.4 claude: las directas

/// Lo que la app hizo sola porque el usuario se lo pidió a Claude desde BuildDesk.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Directa {
    pub accion: Accion,
    /// Para «mostrar»: qué abrir (`chat` o `correo`) y su id.
    pub mostrar: Option<(String, String)>,
}

/// «Todo, menos borrar para siempre» (lo escogió el usuario): mientras el Claude principal contesta desde BuildDesk, la
/// app hace en seguida las acciones que él pide (`directa` = 1, `tablero::acciones::esperar`), con las mismas
/// funciones que el «Sí, hazlo» y con «Deshacer». Borrar y lo que deja que Claude lea más nunca llegan aquí (quedan
/// como tarjeta: `tablero::claude::acciones::se_hace_sola`), y aquí se vuelve a mirar.
pub async fn hacer_directas(d: &Datos) -> R<Vec<Directa>> {
    let ids = tablero::acciones::directas_por_hacer(&d.pool, d.org())
        .await
        .map_err(texto)?;
    let mut hechas = Vec::new();
    for id in ids {
        let f = una(d, &id).await?;
        let datos = datos_de(&f)?;
        if !tablero::claude::acciones::se_hace_sola(&f.tipo, &datos) {
            // No debería pasar (el conector no la deja así): queda como tarjeta.
            sqlx::query("UPDATE claude_acciones SET directa = 0 WHERE id = ? AND resuelta IS NULL")
                .bind(&id)
                .execute(&d.pool)
                .await
                .map_err(texto)?;
            continue;
        }
        // Otro BuildDesk o la otra vuelta ya la tomó: no pasa nada.
        let Ok(accion) = responder_con(d, &id, true, true).await else {
            continue;
        };
        let mostrar = (f.tipo == "mostrar" && accion.estado == "hecha").then(|| {
            (
                cadena(&datos, "que").unwrap_or_default().to_string(),
                cadena(&datos, "id").unwrap_or_default().to_string(),
            )
        });
        hechas.push(Directa { accion, mostrar });
    }
    Ok(hechas)
}

/// «Hecho por Claude» en la conversación abierta con el Claude principal: lo que la app hizo sola (sin «mostrar»), de
/// lo más viejo a lo más nuevo, de las últimas 24 horas y como mucho 20.
pub async fn directas_de_la_conversacion(d: &Datos) -> R<Vec<Accion>> {
    let desde = (chrono::Utc::now() - chrono::Duration::hours(24))
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let filas: Vec<Fila> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNAS} WHERE organizacion_id = ?1 AND directa = 1 AND tipo <> 'mostrar'
           AND estado IN ('hecha', 'fallo', 'deshecha') AND resuelta >= ?2
           AND resuelta >= COALESCE((SELECT MAX(c.creada) FROM claude_conversaciones c
                                     WHERE c.organizacion_id = ?1 AND c.tipo = 'principal' AND c.cerrada IS NULL), '')
         ORDER BY resuelta DESC, rowid DESC LIMIT 20"
    )))
    .bind(d.org())
    .bind(desde)
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    Ok(filas.iter().rev().map(|f| vista(f, None)).collect())
}

/// «Deshacer» de una acción hecha: vuelve a como estaba con las mismas funciones. Claude lo sabe en su próxima
/// pregunta.
pub async fn deshacer(d: &Datos, id: &str) -> R<Accion> {
    let f = una(d, id).await?;
    let (Some(x), "hecha") = (f.deshacer.as_deref(), f.estado.as_str()) else {
        return Err("Esta acción no se puede deshacer.".into());
    };
    // Se toma primero: un segundo clic no la deshace dos veces.
    let n = sqlx::query(
        "UPDATE claude_acciones SET deshacer = NULL WHERE id = ? AND estado = 'hecha' AND deshacer IS NOT NULL",
    )
    .bind(id)
    .execute(&d.pool)
    .await
    .map_err(texto)?
    .rows_affected();
    if n == 0 {
        return Err("Esta acción ya se deshizo.".into());
    }
    let atras: Value = serde_json::from_str(x).map_err(texto)?;
    // N.º 593: si después el usuario lo cambió, no se pisa: se le dice dónde cambiarlo a mano.
    let cambio_despues = match atras.get("despues").filter(|v| !v.is_null()) {
        Some(antes) => match foto(d, &f.tipo, &atras).await {
            Ok(ahora) => &ahora != antes,
            Err(_) => true,
        },
        None => false,
    };
    let hecho = if cambio_despues {
        Err(format!(
            "Eso cambió después; cámbielo a mano en {}.",
            donde(&f.tipo)
        ))
    } else {
        volver(d, &f.tipo, &atras)
            .await
            .map_err(|e| format!("No se pudo deshacer: {e}"))
    };
    match hecho {
        Ok(()) => {
            sqlx::query(
                "UPDATE claude_acciones SET estado = 'deshecha', avisada = 0,
                        resultado = COALESCE(resultado || ' ', '') || ? WHERE id = ?",
            )
            .bind(format!(
                "Deshecha el {}.",
                chrono::Local::now().format("%Y-%m-%d %H:%M")
            ))
            .bind(id)
            .execute(&d.pool)
            .await
            .map_err(texto)?;
            Ok(vista(&una(d, id).await?, None))
        }
        Err(e) => {
            sqlx::query("UPDATE claude_acciones SET deshacer = ? WHERE id = ?")
                .bind(x)
                .bind(id)
                .execute(&d.pool)
                .await
                .map_err(texto)?;
            Err(e)
        }
    }
}

// ---------------------------------------------------------------- en palabras

fn cadena<'a>(v: &'a Value, campo: &str) -> Option<&'a str> {
    v.get(campo)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn ids(v: &Value, campo: &str) -> Vec<String> {
    v.get(campo)
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// 1234 → «1.234».
fn miles(n: i64) -> String {
    let t = n.abs().to_string();
    let mut s = String::new();
    for (i, c) in t.chars().enumerate() {
        if i > 0 && (t.len() - i).is_multiple_of(3) {
            s.push('.');
        }
        s.push(c);
    }
    if n < 0 { format!("-{s}") } else { s }
}

fn tamano(bytes: i64) -> String {
    nucleo::disco::tamano(bytes.max(0) as u64)
}

/// «0 archivos», «3 archivos (1,2 MB)».
fn archivos_y_tamano(archivos: i64, bytes: i64) -> String {
    let n = plural(archivos.max(0) as usize, "archivo", "archivos");
    if archivos > 0 {
        format!("{n} ({})", tamano(bytes))
    } else {
        n
    }
}

fn plural(n: usize, uno: &str, varios: &str) -> String {
    if n == 1 {
        format!("1 {uno}")
    } else {
        format!("{} {varios}", miles(n as i64))
    }
}

/// N.º 597: un nombre que escribió otra persona (chat, asunto, etiqueta) sin saltos de línea ni otros caracteres de
/// control, que en la tarjeta podrían hacerlo pasar por otro renglón.
fn limpio(t: &str) -> String {
    t.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Todos los nombres en renglones (n.º 590: cuando la acción le da más acceso a Claude, sin cortar).
fn renglones_todos(nombres: &[String]) -> String {
    nombres.iter().map(|n| format!("\n• {n}")).collect()
}

/// Los nombres en renglones (hasta 8; luego «y N más»).
fn renglones(nombres: &[String]) -> String {
    let mut t: String = nombres.iter().take(8).map(|n| format!("\n• {n}")).collect();
    if nombres.len() > 8 {
        t.push_str(&format!("\n• y {} más", miles(nombres.len() as i64 - 8)));
    }
    t
}

async fn nombre_chat(d: &Datos, id: &str) -> R<String> {
    sqlx::query_scalar::<_, String>(
        "SELECT COALESCE(NULLIF(nombre, ''), canal_id) FROM wa_chats WHERE organizacion_id = ? AND id = ?",
    )
    .bind(d.org())
    .bind(id)
    .fetch_optional(&d.pool)
    .await
    .map_err(texto)?
    .map(|n| format!("«{}»", limpio(&n)))
    .ok_or_else(|| "uno de esos chats ya no está".into())
}

async fn nombres_chats(d: &Datos, chats: &[String]) -> R<Vec<String>> {
    let mut v = Vec::new();
    for c in chats {
        v.push(nombre_chat(d, c).await?);
    }
    Ok(v)
}

async fn nombres_correos(d: &Datos, correos: &[String]) -> R<Vec<String>> {
    let mut v = Vec::new();
    for c in correos {
        let (asunto, de): (Option<String>, Option<String>) = sqlx::query_as(
            "SELECT asunto, COALESCE(remitente_nombre, remitente) FROM correos WHERE organizacion_id = ? AND id = ?",
        )
        .bind(d.org())
        .bind(c)
        .fetch_optional(&d.pool)
        .await
        .map_err(texto)?
        .ok_or_else(|| "uno de esos correos ya no está".to_string())?;
        v.push(format!(
            "«{}»{}",
            asunto
                .map(|a| limpio(&a))
                .filter(|a| !a.trim().is_empty())
                .unwrap_or_else(|| "(sin asunto)".into()),
            de.map(|x| format!(" de {}", limpio(&x)))
                .unwrap_or_default()
        ));
    }
    Ok(v)
}

async fn nombre_etiqueta(d: &Datos, id: &str) -> R<String> {
    sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM etiquetas e WHERE e.organizacion_id = ? AND e.id = ?",
        nucleo::etiquetas::RUTA_SQL
    )))
    .bind(d.org())
    .bind(id)
    .fetch_optional(&d.pool)
    .await
    .map_err(texto)?
    .map(|n| limpio(&n))
    .ok_or_else(|| "esa etiqueta ya no está".into())
}

/// Si una etiqueta tiene su Claude o su Vigilante prendido (los dos leen sus chats y correos de trabajo).
async fn con_claude(d: &Datos, etiqueta: &str) -> R<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM claude_etiquetas_activas WHERE organizacion_id = ?1 AND etiqueta_id = ?2)
             OR EXISTS (SELECT 1 FROM claude_vigilante_activas WHERE organizacion_id = ?1 AND etiqueta_id = ?2)",
    )
    .bind(d.org())
    .bind(etiqueta)
    .fetch_one(&d.pool)
    .await
    .map_err(texto)
}

/// Los chats (de `chats`) que Claude hoy no lee, por nombre.
async fn que_no_lee(d: &Datos, chats: &[String]) -> R<Vec<String>> {
    let mut v = Vec::new();
    for c in chats {
        let lee: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM claude_chats WHERE organizacion_id = ? AND id = ?)",
        )
        .bind(d.org())
        .bind(c)
        .fetch_one(&d.pool)
        .await
        .map_err(texto)?;
        if !lee {
            v.push(nombre_chat(d, c).await?);
        }
    }
    Ok(v)
}

fn objetos_en_palabras(chats: usize, correos: usize) -> String {
    match (chats, correos) {
        (0, c) => plural(c, "correo", "correos"),
        (c, 0) => plural(c, "chat", "chats"),
        (a, b) => format!(
            "{} y {}",
            plural(a, "chat", "chats"),
            plural(b, "correo", "correos")
        ),
    }
}

const USOS: [(&str, &str); 7] = [
    ("principal", "Claude y el Claude de cada etiqueta"),
    ("agentes", "los agentes de Claude"),
    ("vigilante_filtro", "el Vigilante: leer lo nuevo"),
    ("vigilante_borrador", "el Vigilante: escribir el borrador"),
    ("resumen", "el resumen del día"),
    ("reglas", "las reglas y «Que Claude proponga»"),
    ("listas", "las listas"),
];

fn modelo_en_palabras(m: &str) -> &str {
    match m {
        "opus" => "Opus",
        "sonnet" => "Sonnet",
        "haiku" => "Haiku",
        _ => "el de Claude Code",
    }
}

fn aviso_en_palabras(v: &str) -> &str {
    match v {
        "todos" => "Todos los chats",
        "trabajo" => "Solo los de trabajo",
        "vigilados" => "Solo los de «Avisarme de cada mensaje»",
        "personas" => "Los que escribe una persona",
        "urgentes" => "Solo los urgentes",
        "ninguno" => "Ninguno",
        otro => otro,
    }
}

fn horario_en_palabras(h: &nucleo::config::Cola) -> String {
    let tramo = |t: &[String]| match t {
        [a, b] => format!("de {a} a {b}"),
        _ => "no sale nada".into(),
    };
    format!(
        "lunes a viernes {}, sábado {}, domingo {}; entre un mensaje y otro, de {} a {} minutos",
        tramo(&h.semana),
        tramo(&h.sabado),
        tramo(&h.domingo),
        h.espera_minima,
        h.espera_maxima
    )
}

fn config_ahora(d: &Datos) -> R<nucleo::config::Config> {
    nucleo::config::Config::cargar(&d.carpeta.config()).map_err(texto)
}

/// El modelo de un uso, de los modelos guardados.
fn modelo_de(m: &nucleo::config::Modelos, uso: &str) -> String {
    serde_json::to_value(m)
        .ok()
        .and_then(|v| v.get(uso).and_then(Value::as_str).map(String::from))
        .unwrap_or_default()
}

/// La tarjeta: qué hace la acción con lo que hay ahora.
async fn describir(d: &Datos, tipo: &str, x: &Value) -> R<Dicho> {
    let lee_mas = |t: &str| Some(format!("Esto deja que Claude lea {t}."));
    Ok(match tipo {
        "etiqueta_crear" => {
            let n = limpio(cadena(x, "nombre").unwrap_or_default());
            dicho(match cadena(x, "madre_id") {
                Some(m) => format!(
                    "Crear la subetiqueta «{n}» dentro de «{}».",
                    nombre_etiqueta(d, m).await?
                ),
                None => format!("Crear la etiqueta «{n}»."),
            })
        }
        "etiqueta_renombrar" => dicho(format!(
            "Cambiarle el nombre a la etiqueta «{}» por «{}».",
            nombre_etiqueta(d, cadena(x, "etiqueta_id").unwrap_or_default()).await?,
            limpio(cadena(x, "nombre").unwrap_or_default())
        )),
        "etiqueta_mover" => {
            let e = nombre_etiqueta(d, cadena(x, "etiqueta_id").unwrap_or_default()).await?;
            match cadena(x, "madre_id") {
                Some(m) => {
                    let madre = nombre_etiqueta(d, m).await?;
                    Dicho {
                        descripcion: format!(
                            "Poner la etiqueta «{e}» dentro de «{madre}», como subetiqueta."
                        ),
                        // N.º 589: el Claude o el Vigilante de la madre pasan a leer lo de esta etiqueta.
                        aviso: con_claude(d, m).await?.then(|| {
                            format!(
                                "«{madre}» tiene su Claude o su Vigilante: esto deja que lean los chats y correos de «{e}» \
                                 (los de trabajo)."
                            )
                        }),
                        borra: false,
                    }
                }
                None => dicho(format!("Dejar «{e}» como etiqueta de primer nivel.")),
            }
        }
        "etiquetar" => {
            let poner = x["poner"].as_bool().unwrap_or(true);
            let (chats, correos) = (ids(x, "chats"), ids(x, "correos"));
            let (nombre, con_claude) = match cadena(x, "etiqueta_id") {
                Some(e) => (nombre_etiqueta(d, e).await?, con_claude(d, e).await?),
                None => (
                    format!(
                        "{}» (nueva: se crea{}",
                        limpio(x["nueva"]["nombre"].as_str().unwrap_or_default()),
                        match x["nueva"]["madre_id"].as_str() {
                            Some(m) => format!(" dentro de «{}»)", nombre_etiqueta(d, m).await?),
                            None => ")".into(),
                        }
                    )
                    .replacen("» (nueva", "» (nueva", 1),
                    false,
                ),
            };
            let mut nombres = nombres_chats(d, &chats).await?;
            nombres.extend(nombres_correos(d, &correos).await?);
            let nombre = if nombre.contains("(nueva: se crea") {
                // «X» (nueva: se crea…): el cierre de comillas ya va dentro.
                format!("«{nombre}")
            } else {
                format!("«{nombre}»")
            };
            Dicho {
                descripcion: format!(
                    "{} la etiqueta {nombre} {} {}:{}",
                    if poner { "Poner" } else { "Quitar" },
                    if poner { "a" } else { "de" },
                    objetos_en_palabras(chats.len(), correos.len()),
                    if poner && con_claude {
                        renglones_todos(&nombres)
                    } else {
                        renglones(&nombres)
                    }
                ),
                aviso: (poner && con_claude)
                    .then(|| "Esa etiqueta tiene su Claude o su Vigilante: esto deja que lean estos chats y correos (los de trabajo).".to_string()),
                borra: false,
            }
        }
        "correos" => {
            let correos = ids(x, "correos");
            let que = match cadena(x, "cambio").unwrap_or_default() {
                "hecho" => "Marcar «Hecho» (con lo anterior de su conversación)".to_string(),
                "no_hecho" => "Quitarle «Hecho» a".to_string(),
                "contrato" => match cadena(x, "contrato") {
                    Some(c) => format!("Poner el contrato {c} a"),
                    None => "Quitarle el contrato a".to_string(),
                },
                "terminado" => "Marcar «Terminado» en lo de hoy".to_string(),
                "archivado" => "Archivar en lo de hoy".to_string(),
                // 0.4.4 claude.
                "nivel" => format!(
                    "Poner el nivel {} a",
                    cadena(x, "nivel").unwrap_or_default()
                ),
                "nivel_remitente" => match cadena(x, "nivel") {
                    Some(n) => format!("Poner el nivel {n} a todo lo de quien envió"),
                    None => "Que BuildDesk vuelva a decidir el nivel de todo lo de quien envió"
                        .to_string(),
                },
                "descartado" => "Descartar de Hoy (en Correo sigue igual)".to_string(),
                _ => "Volver a pendiente en lo de hoy".to_string(),
            };
            dicho(format!(
                "{que} {}:{}",
                objetos_en_palabras(0, correos.len()),
                renglones(&nombres_correos(d, &correos).await?)
            ))
        }
        "chats" => {
            let chats = ids(x, "chats");
            let cambio = cadena(x, "cambio").unwrap_or_default();
            // Los que Claude hoy no lee (marcarlos de trabajo o dejarlos leer le da más acceso): n.º 590, en el
            // aviso van todos, sin cortar.
            let no_lee = if matches!(cambio, "trabajo" | "claude_lee") {
                que_no_lee(d, &chats).await?
            } else {
                Vec::new()
            };
            let hoy_no = |t: &str| {
                (!no_lee.is_empty()).then(|| {
                    format!(
                        "{t} Hoy Claude no lee {}:{}",
                        if no_lee.len() == 1 { "este" } else { "estos" },
                        renglones_todos(&no_lee)
                    )
                })
            };
            let (que, aviso) = match cambio {
                "trabajo" => (
                    match cadena(x, "contrato") {
                        Some(c) => format!("Marcar como de trabajo (contrato {c})"),
                        None => "Marcar como de trabajo".to_string(),
                    },
                    hoy_no(
                        "Esto deja que Claude lea estos chats (sus mensajes y archivos) y sus archivos se bajan solos.",
                    ),
                ),
                "personal" => (
                    "Marcar como personales".to_string(),
                    Some(
                        "Claude deja de leerlos (salvo que tengan «Claude puede leer este chat»)."
                            .to_string(),
                    ),
                ),
                "sin_decidir" => (
                    "Pasar a «Sin decidir» (quitar la etiqueta Personal)".to_string(),
                    None,
                ),
                "avisos_cada_mensaje" => ("Avisarme de cada mensaje en".to_string(), None),
                "avisos_como_configuracion" => ("Avisos como en Sistema en".to_string(), None),
                "silenciar" => ("Silenciar los avisos de".to_string(), None),
                "archivos_siempre" => ("Bajar solos siempre los archivos de".to_string(), None),
                "archivos_a_pedido" => (
                    "Bajar los archivos solo cuando los pida en".to_string(),
                    None,
                ),
                "archivos_como_configuracion" => ("Archivos como en Sistema en".to_string(), None),
                "claude_lee" => (
                    "Dejar que Claude lea".to_string(),
                    hoy_no(
                        "Esto deja que Claude lea todos los mensajes y archivos de estos chats, aunque no sean de \
                         trabajo.",
                    ),
                ),
                "claude_no_lee" => ("Que Claude ya no lea".to_string(), None),
                "terminado" => ("Marcar «Terminado» en lo de hoy".to_string(), None),
                "archivado" => ("Archivar en lo de hoy".to_string(), None),
                "descartado" => (
                    "Descartar de Hoy (en WhatsApp sigue igual)".to_string(),
                    None,
                ),
                _ => ("Volver a pendiente en lo de hoy".to_string(), None),
            };
            Dicho {
                descripcion: format!(
                    "{que} {}:{}",
                    objetos_en_palabras(chats.len(), 0),
                    renglones(&nombres_chats(d, &chats).await?)
                ),
                aviso,
                borra: false,
            }
        }
        "etiqueta_claude" => {
            let e = nombre_etiqueta(d, cadena(x, "etiqueta_id").unwrap_or_default()).await?;
            let carpeta = cadena(x, "carpeta").unwrap_or_default();
            match cadena(x, "cambio").unwrap_or_default() {
                "vigilante_prender" => {
                    // N.º 589: el de una madre cubre también sus subetiquetas.
                    let subs: bool = sqlx::query_scalar(
                        "SELECT EXISTS (SELECT 1 FROM etiquetas WHERE organizacion_id = ? AND madre_id = ?)",
                    )
                    .bind(d.org())
                    .bind(cadena(x, "etiqueta_id").unwrap_or_default())
                    .fetch_one(&d.pool)
                    .await
                    .map_err(texto)?;
                    Dicho {
                        descripcion: format!("Prender el Vigilante en la etiqueta «{e}»."),
                        aviso: lee_mas(&format!(
                            "cada mensaje nuevo de los chats de «{e}»{} y le deje borradores (nunca envía)",
                            if subs { " y de sus subetiquetas" } else { "" }
                        )),
                        borra: false,
                    }
                }
                "vigilante_apagar" => dicho(format!("Apagar el Vigilante de la etiqueta «{e}».")),
                "carpeta_agregar" => Dicho {
                    descripcion: format!(
                        "Agregar la carpeta «{carpeta}» a las carpetas de referencia de «{e}»."
                    ),
                    aviso: lee_mas(&format!(
                        "esa carpeta: el Claude de «{e}», sus agentes y su Vigilante"
                    )),
                    borra: false,
                },
                _ => dicho(format!(
                    "Quitar la carpeta «{carpeta}» de las carpetas de referencia de «{e}» (la carpeta no se toca)."
                )),
            }
        }
        "ajuste" => {
            let c = config_ahora(d)?;
            let valor = cadena(x, "valor").unwrap_or_default();
            dicho(match cadena(x, "ajuste").unwrap_or_default() {
                "modelo" => {
                    let uso = cadena(x, "uso").unwrap_or_default();
                    let en = USOS.iter().find(|u| u.0 == uso).map(|u| u.1).unwrap_or(uso);
                    format!(
                        "Sistema › Claude: el modelo de {en} pasa de {} a {}.",
                        modelo_en_palabras(&modelo_de(&c.claude.modelos, uso)),
                        modelo_en_palabras(valor)
                    )
                }
                "avisos_whatsapp" => format!(
                    "Sistema › Avisos (WhatsApp): de «{}» a «{}».",
                    aviso_en_palabras(&c.avisos.whatsapp),
                    aviso_en_palabras(valor)
                ),
                "avisos_correo" => format!(
                    "Sistema › Avisos (correo): de «{}» a «{}».",
                    aviso_en_palabras(&c.avisos.correo),
                    aviso_en_palabras(valor)
                ),
                // 0.4.4 claude.
                "avisos_windows" => {
                    if x["valor"].as_bool().unwrap_or(true) {
                        "Sistema › Avisos: prender los avisos de Windows de BuildDesk.".into()
                    } else {
                        "Sistema › Avisos: apagar los avisos de Windows de BuildDesk (no sale ninguno).".into()
                    }
                }
                "bajar_archivos" => {
                    if x["valor"].as_bool().unwrap_or(true) {
                        "Sistema › Cuentas › WhatsApp: prender «Bajar archivos solos» (los de los chats de trabajo).".into()
                    } else {
                        "Sistema › Cuentas › WhatsApp: apagar «Bajar archivos solos» (cada archivo sale con «Bajar»).".into()
                    }
                }
                _ => {
                    let h: nucleo::config::Cola =
                        serde_json::from_value(x["horario"].clone()).map_err(texto)?;
                    format!(
                        "Sistema › Envío, horario del envío poco a poco: {} (antes: {}).",
                        horario_en_palabras(&h),
                        horario_en_palabras(&c.envio.cola)
                    )
                }
            })
        }
        "borrar" => {
            let id = cadena(x, "id").unwrap_or_default();
            let no = Some("No se puede deshacer.".to_string());
            let (descripcion, aviso) = match cadena(x, "que").unwrap_or_default() {
                "chat" => {
                    let c = super::borrar::cuanto_borrar(d, "chat", id, false).await?;
                    (
                        format!(
                            "Borrar el chat {} con {} y {}, y lo de Claude de ese chat.",
                            nombre_chat(d, id).await?,
                            plural(c.mensajes.max(0) as usize, "mensaje", "mensajes"),
                            archivos_y_tamano(c.archivos, c.bytes)
                        ),
                        no,
                    )
                }
                "correo" => {
                    let c = super::borrar::cuanto_borrar(d, "correo", id, false).await?;
                    (
                        format!(
                            "Borrar el correo {} con {}.",
                            nombres_correos(d, &[id.to_string()]).await?.remove(0),
                            archivos_y_tamano(c.archivos, c.bytes)
                        ),
                        no,
                    )
                }
                "etiqueta" => {
                    let (chats, correos): (i64, i64) = sqlx::query_as(
                        "SELECT COALESCE(SUM(objeto_tipo = 'wa_chat'), 0), COALESCE(SUM(objeto_tipo = 'correo'), 0)
                         FROM etiquetados WHERE organizacion_id = ? AND etiqueta_id = ?",
                    )
                    .bind(d.org())
                    .bind(id)
                    .fetch_one(&d.pool)
                    .await
                    .map_err(texto)?;
                    (
                        format!(
                            "Borrar la etiqueta «{}»: se quita de {}. Los chats y correos se quedan.",
                            nombre_etiqueta(d, id).await?,
                            objetos_en_palabras(chats as usize, correos as usize)
                                .replace("0 chats y ", "")
                        ),
                        no,
                    )
                }
                "lista" => {
                    let (nombre, filas, documentos): (String, i64, i64) = sqlx::query_as(
                        "SELECT l.nombre, (SELECT COUNT(*) FROM lista_filas f WHERE f.lista_id = l.id),
                                (SELECT COUNT(*) FROM lista_archivos a WHERE a.lista_id = l.id)
                         FROM listas l WHERE l.organizacion_id = ? AND l.id = ?",
                    )
                    .bind(d.org())
                    .bind(id)
                    .fetch_optional(&d.pool)
                    .await
                    .map_err(texto)?
                    .ok_or_else(|| "esa lista ya no está".to_string())?;
                    (
                        format!(
                            "Borrar la lista «{}» con {} y {} copiados (y su agente). Los chats y correos se quedan.",
                            limpio(&nombre),
                            plural(filas as usize, "fila", "filas"),
                            plural(documentos as usize, "documento", "documentos")
                        ),
                        no,
                    )
                }
                _ => {
                    let f = filtro(x);
                    let l = super::archivos::cuanto_libera(d, &f).await?;
                    (
                        format!(
                            "Borrar {} ({}) del chat {}: {}{}. Los mensajes se quedan con «Bajar de nuevo».",
                            plural(l.archivos.max(0) as usize, "archivo", "archivos"),
                            tamano(l.bytes),
                            nombre_chat(d, id).await?,
                            match f.tipo.as_str() {
                                "todos" => "todos los tipos",
                                t => t,
                            },
                            match f.meses {
                                0 => String::new(),
                                m => format!(", de hace más de {m} mes(es)"),
                            }
                        ),
                        Some(
                            "No se puede deshacer: WhatsApp borra sus copias con el tiempo y lo viejo puede no volver."
                                .into(),
                        ),
                    )
                }
            };
            Dicho {
                descripcion,
                aviso,
                borra: true,
            }
        }
        // 0.4.5: el directorio.
        "persona" => {
            let quien = limpio(&nombre_persona(d, x).await?);
            let contrato = cadena(x, "contrato").unwrap_or_default();
            dicho(if x["quitar"].as_bool() == Some(true) {
                match cadena(x, "rol") {
                    Some(r) => format!(
                        "Sacar a «{quien}» del contrato {contrato} como {}.",
                        limpio(r)
                    ),
                    None => format!("Sacar a «{quien}» del contrato {contrato}."),
                }
            } else {
                let mas = [
                    cadena(x, "rol").map(|r| format!(" como {}", limpio(r))),
                    cadena(x, "empresa").map(|e| format!(", por «{}»", limpio(e))),
                ]
                .into_iter()
                .flatten()
                .collect::<String>();
                format!("Poner a «{quien}» en el contrato {contrato}{mas}.")
            })
        }
        // 0.4.4 claude: abrir algo en la pantalla del usuario.
        "mostrar" => {
            let id = cadena(x, "id").unwrap_or_default();
            if cadena(x, "que") == Some("chat") {
                dicho(format!(
                    "Mostrarle el chat «{}».",
                    nombre_chat(d, id).await?
                ))
            } else {
                dicho(format!(
                    "Mostrarle el correo:{}",
                    renglones(&nombres_correos(d, &[id.to_string()]).await?)
                ))
            }
        }
        // 0.4.4 claude: «Claude quiere enviar esto: ¿Enviar?».
        "enviar" => {
            let por = if cadena(x, "canal") == Some("correo") {
                format!(
                    "un correo a {} (asunto «{}»)",
                    limpio(cadena(x, "nombre").unwrap_or_default()),
                    limpio(cadena(x, "asunto").unwrap_or_default())
                )
            } else {
                format!(
                    "un WhatsApp a «{}»",
                    limpio(cadena(x, "nombre").unwrap_or_default())
                )
            };
            Dicho {
                descripcion: format!(
                    "Claude quiere enviar esto: {por}:\n«{}»",
                    limpio(cadena(x, "texto").unwrap_or_default())
                ),
                aviso: Some(format!(
                    "Sale por la cola de envío si toca «Sí». No salió solo porque {}.",
                    cadena(x, "motivo").unwrap_or("usted no se lo pidió")
                )),
                borra: false,
            }
        }
        // 0.4.4 voz: «Claude quiere mandar esta nota de voz».
        "audio" => Dicho {
            descripcion: format!(
                "Claude quiere mandar esta nota de voz a «{}»:\n«{}»",
                limpio(cadena(x, "nombre").unwrap_or_default()),
                limpio(cadena(x, "texto").unwrap_or_default())
            ),
            aviso: Some(format!(
                "Con «Sí» se dice con la voz de Claude y queda «Por salir» en el chat, con «Escuchar» y «Cancelar». \
                 No salió solo porque {}.",
                cadena(x, "motivo").unwrap_or("usted no se lo pidió")
            )),
            borra: false,
        },
        otro => return Err(format!("no se sabe hacer «{otro}»")),
    })
}

fn filtro(x: &Value) -> super::archivos::Filtro {
    super::archivos::Filtro {
        chat_id: cadena(x, "id").unwrap_or_default().to_string(),
        etiqueta_id: None,
        tipo: cadena(x, "tipo").unwrap_or("todos").to_string(),
        meses: x["meses"].as_u64().unwrap_or(0) as u32,
    }
}

// ---------------------------------------------------------------- hacerla

async fn tiene_etiqueta(d: &Datos, etiqueta: &str, tipo: &str, id: &str) -> R<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM etiquetados WHERE organizacion_id = ? AND etiqueta_id = ? AND objeto_tipo = ?
                          AND objeto_id = ?)",
    )
    .bind(d.org())
    .bind(etiqueta)
    .bind(tipo)
    .bind(id)
    .fetch_one(&d.pool)
    .await
    .map_err(texto)
}

/// Lo de un chat que se puede deshacer, como está ahora.
#[derive(sqlx::FromRow)]
struct Chat {
    canal_id: String,
    /// trabajo, personal o sin_decidir (`chats::marca_de`).
    tipo: String,
    contrato: Option<String>,
    vigilado: bool,
    silenciado: bool,
    archivos: Option<String>,
    claude_lee: bool,
}

async fn chat(d: &Datos, id: &str) -> R<Chat> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT w.canal_id, {} AS tipo, k.codigo AS contrato, w.vigilado, w.silenciado, w.archivos, w.claude_lee
         FROM wa_chats w LEFT JOIN contratos k ON k.id = w.contrato_id WHERE w.organizacion_id = ? AND w.id = ?",
        whatsapp::chats::marca_de("w")
    )))
    .bind(d.org())
    .bind(id)
    .fetch_optional(&d.pool)
    .await
    .map_err(texto)?
    .ok_or_else(|| "uno de esos chats ya no está".into())
}

/// El tipo de un chat, como desde su menú: trabajo, personal o (desde personal) sin decidir. Uno de trabajo pasa a
/// «sin decidir» como lo haría el usuario: personal y después sin la etiqueta Personal.
async fn poner_tipo(d: &Datos, id: &str, tipo: &str, contrato: Option<&str>) -> R<()> {
    let c = chat(d, id).await?;
    match tipo {
        "trabajo" => super::marcar(d, &c.canal_id, "trabajo", contrato).await,
        "personal" => super::marcar(d, &c.canal_id, "personal", None).await,
        _ => {
            if c.tipo == "trabajo" {
                super::marcar(d, &c.canal_id, "personal", None).await?;
            }
            for p in whatsapp::chats::etiquetas_personales(&d.pool, d.org())
                .await
                .map_err(texto)?
            {
                super::etiquetar(d, &p, "wa_chat", id, false).await?;
            }
            Ok(())
        }
    }
}

/// Los avisos de un chat como desde su menú: «cada», «» («Como en Sistema») o «silencio».
async fn poner_avisos(d: &Datos, id: &str, modo: &str) -> R<()> {
    super::vigilar_chat(d, id, modo == "cada").await?;
    super::avisos::silenciar(d, id, modo == "silencio").await
}

/// La hace con las funciones de la pantalla. Devuelve el resultado en palabras (sin nombres de otras personas: va a
/// Claude) y cómo deshacerla, si se puede.
async fn ejecutar(d: &Datos, tipo: &str, x: &Value) -> R<(String, Option<Value>)> {
    let org = d.org();
    match tipo {
        "etiqueta_crear" => {
            let n = cadena(x, "nombre").unwrap_or_default();
            match cadena(x, "madre_id") {
                Some(m) => super::crear_subetiqueta(d, m, n).await?,
                None => super::crear_etiqueta(d, n).await?,
            };
            Ok(("Listo: la etiqueta quedó creada.".into(), None))
        }
        "etiqueta_renombrar" => {
            let e = cadena(x, "etiqueta_id").unwrap_or_default();
            let antes: String = sqlx::query_scalar(
                "SELECT nombre FROM etiquetas WHERE organizacion_id = ? AND id = ?",
            )
            .bind(org)
            .bind(e)
            .fetch_optional(&d.pool)
            .await
            .map_err(texto)?
            .ok_or("esa etiqueta ya no está")?;
            super::renombrar_etiqueta(d, e, cadena(x, "nombre").unwrap_or_default()).await?;
            Ok((
                "Listo: la etiqueta tiene su nombre nuevo.".into(),
                Some(json!({"etiqueta_id": e, "nombre": antes})),
            ))
        }
        "etiqueta_mover" => {
            let e = cadena(x, "etiqueta_id").unwrap_or_default();
            let antes: Option<String> = sqlx::query_scalar(
                "SELECT madre_id FROM etiquetas WHERE organizacion_id = ? AND id = ?",
            )
            .bind(org)
            .bind(e)
            .fetch_optional(&d.pool)
            .await
            .map_err(texto)?
            .ok_or("esa etiqueta ya no está")?;
            super::mover_etiqueta(d, e, cadena(x, "madre_id")).await?;
            Ok((
                "Listo: la etiqueta quedó en su lugar nuevo.".into(),
                Some(json!({"etiqueta_id": e, "madre_id": antes})),
            ))
        }
        "etiquetar" => {
            let poner = x["poner"].as_bool().unwrap_or(true);
            let e = match cadena(x, "etiqueta_id") {
                Some(e) => e.to_string(),
                None => {
                    let n = x["nueva"]["nombre"].as_str().unwrap_or_default();
                    match x["nueva"]["madre_id"].as_str() {
                        Some(m) => super::crear_subetiqueta(d, m, n).await?,
                        None => super::crear_etiqueta(d, n).await?,
                    }
                }
            };
            let mut cambiados = (Vec::new(), Vec::new());
            for (lista, tipo, cambiados) in [
                (ids(x, "chats"), "wa_chat", &mut cambiados.0),
                (ids(x, "correos"), "correo", &mut cambiados.1),
            ] {
                for id in lista {
                    if tiene_etiqueta(d, &e, tipo, &id).await? != poner {
                        super::etiquetar(d, &e, tipo, &id, poner).await?;
                        cambiados.push(id);
                    }
                }
            }
            let total = ids(x, "chats").len() + ids(x, "correos").len();
            let n = cambiados.0.len() + cambiados.1.len();
            Ok((
                format!(
                    "Listo: {} {} la etiqueta{}.",
                    objetos_en_palabras(cambiados.0.len(), cambiados.1.len()),
                    if poner { "con" } else { "sin" },
                    if n < total {
                        format!(
                            " ({} ya {})",
                            total - n,
                            if poner { "la tenían" } else { "no la tenían" }
                        )
                    } else {
                        String::new()
                    }
                ),
                Some(
                    json!({"etiqueta_id": e, "poner": !poner, "chats": cambiados.0, "correos": cambiados.1}),
                ),
            ))
        }
        "correos" => {
            let cambio = cadena(x, "cambio").unwrap_or_default();
            let mut antes = Vec::new();
            for id in ids(x, "correos") {
                let (estado, contrato): (String, Option<String>) = sqlx::query_as(
                    "SELECT c.estado, k.codigo FROM correos c LEFT JOIN contratos k ON k.id = c.contrato_id
                     WHERE c.organizacion_id = ? AND c.id = ?",
                )
                .bind(org)
                .bind(&id)
                .fetch_optional(&d.pool)
                .await
                .map_err(texto)?
                .ok_or("uno de esos correos ya no está")?;
                match cambio {
                    "hecho" => {
                        // «Hecho» marca también lo anterior de su conversación: se guardan todos los que cambian.
                        let cambian: Vec<String> = sqlx::query_scalar(
                            "SELECT id FROM correos
                             WHERE organizacion_id = ?1 AND carpeta = 'recibidos' AND estado <> 'hecho'
                               AND (id = ?2 OR EXISTS (
                                    SELECT 1 FROM correos e WHERE e.organizacion_id = ?1 AND e.id = ?2 AND e.hilo <> ''
                                      AND correos.hilo = e.hilo AND COALESCE(correos.fecha, '') <= COALESCE(e.fecha, '')))",
                        )
                        .bind(org)
                        .bind(&id)
                        .fetch_all(&d.pool)
                        .await
                        .map_err(texto)?;
                        super::hecho_correo(d, &id, true).await?;
                        antes.extend(
                            cambian
                                .into_iter()
                                .map(|c| json!({"id": c, "hecho": false})),
                        );
                    }
                    "no_hecho" => {
                        super::hecho_correo(d, &id, false).await?;
                        antes.push(json!({"id": id, "hecho": estado == "hecho"}));
                    }
                    "contrato" => {
                        super::contrato_correo(d, &id, cadena(x, "contrato")).await?;
                        antes.push(json!({"id": id, "contrato": contrato}));
                    }
                    // 0.4.4 claude: el nivel P1-P4 (así cambia de vista en Correo).
                    "nivel" => {
                        let (nivel, razon) = nivel_de(d, &id).await?;
                        poner_nivel(d, &id, cadena(x, "nivel"), Some(RAZON_NIVEL)).await?;
                        antes.push(json!({"id": id, "nivel": nivel, "razon": razon}));
                    }
                    // 0.4.4: el nivel de quien lo envió (la misma regla de Correo); una vez por remitente.
                    "nivel_remitente" => {
                        let remitente: String = sqlx::query_scalar(
                            "SELECT LOWER(TRIM(COALESCE(remitente, ''))) FROM correos
                             WHERE organizacion_id = ? AND id = ?",
                        )
                        .bind(org)
                        .bind(&id)
                        .fetch_optional(&d.pool)
                        .await
                        .map_err(texto)?
                        .ok_or("uno de esos correos ya no está")?;
                        if antes.iter().any(|a| a["remitente"] == remitente.as_str()) {
                            continue;
                        }
                        let c = super::nivel::nivel_remitente(d, &remitente, cadena(x, "nivel"))
                            .await?;
                        antes.push(json!({"id": id, "remitente": remitente, "cambio_nivel": c}));
                    }
                    _ => {
                        let marca = tablero::asistente::pendientes::esperando::marca(
                            &d.pool, org, "correo", &id,
                        )
                        .await
                        .map_err(texto)?;
                        super::resumen::estado_fuente(d, "correo", &id, Some(cambio)).await?;
                        antes.push(json!({"id": id, "estado": marca.map(|m| m.0)}));
                    }
                }
            }
            Ok((
                format!(
                    "Listo: {} con el cambio.",
                    objetos_en_palabras(0, antes.len())
                ),
                Some(json!({"cambio": cambio, "antes": antes})),
            ))
        }
        "chats" => {
            let cambio = cadena(x, "cambio").unwrap_or_default();
            let mut antes = Vec::new();
            let mut saltados = 0;
            for id in ids(x, "chats") {
                let c = chat(d, &id).await?;
                let modo_avisos = if c.silenciado {
                    "silencio"
                } else if c.vigilado {
                    "cada"
                } else {
                    ""
                };
                match cambio {
                    "trabajo" | "personal" => {
                        poner_tipo(d, &id, cambio, cadena(x, "contrato")).await?;
                    }
                    "sin_decidir" => {
                        // Como en el menú del chat: a «Sin decidir» se vuelve desde Personal.
                        if c.tipo != "personal" {
                            saltados += 1;
                            continue;
                        }
                        poner_tipo(d, &id, cambio, None).await?;
                    }
                    "avisos_cada_mensaje" => poner_avisos(d, &id, "cada").await?,
                    "avisos_como_configuracion" => poner_avisos(d, &id, "").await?,
                    "silenciar" => poner_avisos(d, &id, "silencio").await?,
                    "archivos_siempre" | "archivos_a_pedido" | "archivos_como_configuracion" => {
                        let modo = match cambio {
                            "archivos_siempre" => "siempre",
                            "archivos_a_pedido" => "nunca",
                            _ => "",
                        };
                        super::archivos::archivos_de_chat(d, &id, Some(modo)).await?;
                    }
                    "claude_lee" | "claude_no_lee" => {
                        super::cada_chat::claude_lee(d, &id, cambio == "claude_lee").await?;
                    }
                    _ => {
                        let marca = tablero::asistente::pendientes::esperando::marca(
                            &d.pool, org, "wa_chat", &id,
                        )
                        .await
                        .map_err(texto)?;
                        super::resumen::estado_fuente(d, "wa_chat", &id, Some(cambio)).await?;
                        antes.push(json!({"id": id, "estado": marca.map(|m| m.0)}));
                        continue;
                    }
                }
                antes.push(json!({
                    "id": id, "tipo": c.tipo, "contrato": c.contrato, "avisos": modo_avisos,
                    "archivos": c.archivos.unwrap_or_default(), "claude_lee": c.claude_lee,
                }));
            }
            Ok((
                format!(
                    "Listo: {} con el cambio.{}",
                    objetos_en_palabras(antes.len(), 0),
                    if saltados > 0 {
                        format!(
                            " {saltados} no eran personales: a «Sin decidir» se pasa desde Personal."
                        )
                    } else {
                        String::new()
                    }
                ),
                Some(json!({"cambio": cambio, "antes": antes})),
            ))
        }
        "etiqueta_claude" => {
            let e = cadena(x, "etiqueta_id").unwrap_or_default();
            let carpeta = cadena(x, "carpeta").unwrap_or_default();
            let cambio = cadena(x, "cambio").unwrap_or_default();
            let (antes, contrario) = match cambio {
                "vigilante_prender" | "vigilante_apagar" => {
                    let estaba: bool = sqlx::query_scalar(
                        "SELECT EXISTS (SELECT 1 FROM claude_vigilante_etiquetas WHERE organizacion_id = ? AND etiqueta_id = ?)",
                    )
                    .bind(org)
                    .bind(e)
                    .fetch_one(&d.pool)
                    .await
                    .map_err(texto)?;
                    super::claude::vigilante_etiqueta(d, e, cambio == "vigilante_prender").await?;
                    (
                        estaba == (cambio == "vigilante_prender"),
                        if estaba {
                            "vigilante_prender"
                        } else {
                            "vigilante_apagar"
                        },
                    )
                }
                _ => {
                    let estaba: bool = sqlx::query_scalar(
                        "SELECT EXISTS (SELECT 1 FROM claude_etiqueta_carpetas WHERE organizacion_id = ? AND etiqueta_id = ?
                                          AND ruta = ?)",
                    )
                    .bind(org)
                    .bind(e)
                    .bind(carpeta)
                    .fetch_one(&d.pool)
                    .await
                    .map_err(texto)?;
                    if cambio == "carpeta_agregar" {
                        super::claude::agregar_carpetas(d, e, &[std::path::PathBuf::from(carpeta)])
                            .await?;
                    } else {
                        super::claude::quitar_carpeta(d, e, carpeta).await?;
                    }
                    (
                        estaba == (cambio == "carpeta_agregar"),
                        if estaba {
                            "carpeta_agregar"
                        } else {
                            "carpeta_quitar"
                        },
                    )
                }
            };
            Ok((
                "Listo.".into(),
                // Si ya estaba así, no hay nada que deshacer.
                (!antes)
                    .then(|| json!({"etiqueta_id": e, "cambio": contrario, "carpeta": carpeta})),
            ))
        }
        "ajuste" => {
            let c = config_ahora(d)?;
            let antes = match cadena(x, "ajuste").unwrap_or_default() {
                "modelo" => {
                    let uso = cadena(x, "uso").unwrap_or_default();
                    let antes = modelo_de(&c.claude.modelos, uso);
                    poner_modelo(d, &c, uso, cadena(x, "valor").unwrap_or_default())?;
                    json!({"ajuste": "modelo", "uso": uso, "valor": antes})
                }
                "avisos_whatsapp" => {
                    super::avisos::poner_niveles(
                        d,
                        cadena(x, "valor").unwrap_or_default(),
                        &c.avisos.correo,
                    )?;
                    json!({"ajuste": "avisos_whatsapp", "valor": c.avisos.whatsapp})
                }
                "avisos_correo" => {
                    super::avisos::poner_niveles(
                        d,
                        &c.avisos.whatsapp,
                        cadena(x, "valor").unwrap_or_default(),
                    )?;
                    json!({"ajuste": "avisos_correo", "valor": c.avisos.correo})
                }
                "bajar_archivos" => {
                    super::archivos::poner_bajar_solos(d, x["valor"].as_bool().unwrap_or(true))
                        .await?;
                    json!({"ajuste": "bajar_archivos", "valor": c.whatsapp.bajar_archivos})
                }
                // 0.4.4 claude.
                "avisos_windows" => {
                    super::avisos::poner_avisos_windows(
                        d,
                        x["valor"].as_bool().unwrap_or(true),
                        None,
                    )?;
                    json!({"ajuste": "avisos_windows", "valor": c.avisos.prendidos})
                }
                _ => {
                    let h: nucleo::config::Cola =
                        serde_json::from_value(x["horario"].clone()).map_err(texto)?;
                    super::cola::guardar_horario(d, h)?;
                    json!({"ajuste": "horario_envio", "horario": c.envio.cola})
                }
            };
            Ok((
                "Listo: el ajuste quedó guardado (vale sin reabrir BuildDesk).".into(),
                Some(antes),
            ))
        }
        "borrar" => {
            let id = cadena(x, "id").unwrap_or_default();
            let r = match cadena(x, "que").unwrap_or_default() {
                q @ ("chat" | "correo") => {
                    let c = super::borrar::borrar_suelto(d, q, id).await?;
                    let archivos = plural(c.archivos.max(0) as usize, "archivo", "archivos");
                    if q == "chat" {
                        format!(
                            "Listo: se borró el chat con {} y {archivos}.",
                            plural(c.mensajes.max(0) as usize, "mensaje", "mensajes")
                        )
                    } else {
                        format!("Listo: se borró el correo con {archivos}.")
                    }
                }
                "etiqueta" => {
                    super::borrar_etiqueta(d, id).await?;
                    "Listo: se borró la etiqueta.".into()
                }
                "lista" => {
                    let b = super::listas::borrar_lista(d, id).await?;
                    format!(
                        "Listo: se borró la lista con {} y {}.",
                        plural(b.filas.max(0) as usize, "fila", "filas"),
                        plural(b.archivos.max(0) as usize, "documento", "documentos")
                    )
                }
                _ => {
                    let l = super::archivos::borrar_de_chat(d, &filtro(x)).await?;
                    format!(
                        "Listo: se borraron {} ({}).{}",
                        plural(l.archivos.max(0) as usize, "archivo", "archivos"),
                        tamano(l.bytes),
                        if l.no_se_pudo > 0 {
                            format!(
                                " {} no se pudieron borrar (abiertos en otro programa).",
                                l.no_se_pudo
                            )
                        } else {
                            String::new()
                        }
                    )
                }
            };
            Ok((r, None))
        }
        // 0.4.5: el directorio, con las mismas funciones de Contratos › Directorio; se deshace con su foto.
        "persona" => {
            // Revisión 0.4.5: si la ficha la crea esta acción, «Deshacer» la quita (si no ganó nada más).
            let mut ficha_nueva = false;
            let id = match cadena(x, "persona_id") {
                Some(id) => id.to_string(),
                None => {
                    let (canal, quien) = match (cadena(x, "correo"), cadena(x, "wa")) {
                        (Some(c), _) => ("correo", c),
                        (None, Some(w)) => ("wa", w),
                        _ => return Err("falta la persona".into()),
                    };
                    ficha_nueva = nucleo::personas::ver(&d.pool, org, canal, quien)
                        .await
                        .map_err(texto)?
                        .id
                        .is_empty();
                    let f = nucleo::personas::ficha(&d.pool, org, canal, quien)
                        .await
                        .map_err(texto)?;
                    if let Some(n) = cadena(x, "nombre") {
                        nucleo::personas::guardar(
                            &d.pool,
                            org,
                            &f.id,
                            n,
                            f.equipo,
                            f.nota.as_deref(),
                        )
                        .await
                        .map_err(texto)?;
                    }
                    f.id
                }
            };
            let antes = nucleo::directorio::foto(&d.pool, org, &id)
                .await
                .map_err(texto)?;
            let contrato = cadena(x, "contrato").unwrap_or_default();
            let mut ordenado = super::directorio::Ordenado {
                persona_id: id.clone(),
                correos: 0,
                chats: 0,
                contrato_id: None,
                correos_ids: Vec::new(),
                chats_ids: Vec::new(),
            };
            let r = if x["quitar"].as_bool() == Some(true) {
                let suyas = nucleo::directorio::de_persona(&d.pool, org, &id)
                    .await
                    .map_err(texto)?;
                let rol = cadena(x, "rol").map(nucleo::texto::simple);
                let mut n = 0;
                for p in suyas.iter().filter(|p| {
                    p.contrato.eq_ignore_ascii_case(contrato)
                        && rol.as_ref().is_none_or(|r| {
                            p.rol.as_deref().map(nucleo::texto::simple).as_ref() == Some(r)
                        })
                }) {
                    super::directorio::quitar_participacion(d, &p.id).await?;
                    n += 1;
                }
                if n == 0 {
                    return Err(format!("Esa persona ya no estaba en {contrato}."));
                }
                format!("Listo: salió de {contrato}.")
            } else {
                // Revisión 0.4.5: con un solo rol en ese contrato, el rol nuevo lo cambia (no se suma); la empresa y
                // las fechas que tenía se quedan si no vienen.
                let rol = cadena(x, "rol");
                let en_el: Vec<_> = nucleo::directorio::de_persona(&d.pool, org, &id)
                    .await
                    .map_err(texto)?
                    .into_iter()
                    .filter(|p| p.contrato.eq_ignore_ascii_case(contrato))
                    .collect();
                let cambia = match (en_el.as_slice(), rol) {
                    ([p], Some(r))
                        if p.rol.as_deref().map(nucleo::texto::simple)
                            != Some(nucleo::texto::simple(r)) =>
                    {
                        Some(p)
                    }
                    _ => None,
                };
                let o = super::directorio::poner_participacion(
                    d,
                    &id,
                    None,
                    None,
                    cambia.map(|p| p.id.as_str()),
                    contrato,
                    rol,
                    cadena(x, "empresa").or(cambia.and_then(|p| p.empresa.as_deref())),
                    cambia.and_then(|p| p.desde.as_deref()),
                    cambia.and_then(|p| p.hasta.as_deref()),
                    "claude",
                )
                .await?;
                let mut r = format!("Listo: quedó en {contrato}.");
                if o.correos + o.chats as usize > 0 {
                    r.push_str(&format!(
                        " Se ordenaron solos {} correo(s) y {} chat(s) suyos que esperaban su contrato.",
                        o.correos, o.chats
                    ));
                }
                ordenado = o;
                r
            };
            Ok((
                r,
                Some(json!({
                    "persona_id": id,
                    "antes": serde_json::to_value(&antes).map_err(texto)?,
                    "ficha_nueva": ficha_nueva,
                    "contrato_id": ordenado.contrato_id,
                    "correos": ordenado.correos_ids,
                    "chats": ordenado.chats_ids,
                })),
            ))
        }
        // 0.4.4 claude: lo abre la pantalla (evento `claude-mostrar`); aquí solo se mira que siga.
        "mostrar" => {
            let id = cadena(x, "id").unwrap_or_default();
            if cadena(x, "que") == Some("chat") {
                chat(d, id).await?;
            } else {
                nombres_correos(d, &[id.to_string()]).await?;
            }
            Ok(("Listo: ya lo tiene en su pantalla.".into(), None))
        }
        // 0.4.4 claude: con el «Sí» del usuario, a la cola (sale en seguida, sin «Por salir»: ya lo vio).
        "enviar" => {
            if !config_ahora(d)?.envio_actual().prendido {
                return Err("El envío está apagado (Sistema › Envío): no salió nada.".into());
            }
            let m = tablero::envio::cola::de_claude::Mensaje {
                canal: cadena(x, "canal").unwrap_or_default().into(),
                destino: cadena(x, "destino").unwrap_or_default().into(),
                chat_id: cadena(x, "chat_id").map(str::to_string),
                cuenta_id: None,
                nombre: cadena(x, "nombre").unwrap_or_default().into(),
                asunto: cadena(x, "asunto").map(str::to_string),
                texto: cadena(x, "texto").unwrap_or_default().into(),
            };
            tablero::envio::cola::de_claude::encolar(&d.pool, org, &m, chrono::Utc::now())
                .await
                .map_err(texto)?;
            Ok((
                "Listo: quedó en la cola de envío y sale en seguida.".into(),
                None,
            ))
        }
        // 0.4.4 voz: la dice con la voz escogida y la deja «Por salir» (sale por la cola, que mira el interruptor).
        "audio" => {
            if !config_ahora(d)?.envio_actual().prendido {
                return Err("El envío está apagado (Sistema › Envío): no salió nada.".into());
            }
            if super::voz_claude::estado(d).estado != "lista" {
                // Bajarla tarda (131 MB, una vez): no se hace mientras Claude espera.
                super::voz_claude::bajar(d);
                return Err(
                    "La voz de Claude todavía no está en este PC: ya empezó a bajarse (Sistema › Claude › Voz de \
                     Claude, unos 131 MB, una sola vez). Cuando termine, pídalo de nuevo."
                        .into(),
                );
            }
            let chat = cadena(x, "chat_id").unwrap_or_default();
            let a =
                super::voz_claude::preparar_audio(d, chat, cadena(x, "texto").unwrap_or_default())
                    .await?;
            super::voz_claude::mandar_audio(d, &a.id).await?;
            Ok((
                format!(
                    "Listo: la nota de voz ({} s) queda «Por salir» en el chat, con «Escuchar» y «Cancelar», y luego sale por \
                     la cola de envío.",
                    a.segundos
                ),
                None,
            ))
        }
        otro => Err(format!("no se sabe hacer «{otro}»")),
    }
}

/// 0.4.4 claude: lo que queda como razón del nivel que puso Claude a pedido del usuario.
const RAZON_NIVEL: &str = "lo cambió usted (con Claude)";

async fn nivel_de(d: &Datos, id: &str) -> R<(Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT prioridad, prioridad_razon FROM correos WHERE organizacion_id = ? AND id = ?",
    )
    .bind(d.org())
    .bind(id)
    .fetch_optional(&d.pool)
    .await
    .map_err(texto)?
    .ok_or_else(|| "uno de esos correos ya no está".into())
}

async fn poner_nivel(d: &Datos, id: &str, nivel: Option<&str>, razon: Option<&str>) -> R<()> {
    if let Some(n) = nivel
        && !["P1", "P2", "P3", "P4"].contains(&n)
    {
        return Err(format!("«{n}» no es un nivel"));
    }
    sqlx::query("UPDATE correos SET prioridad = ?, prioridad_razon = ? WHERE organizacion_id = ? AND id = ?")
        .bind(nivel)
        .bind(razon)
        .bind(d.org())
        .bind(id)
        .execute(&d.pool)
        .await
        .map_err(texto)?;
    Ok(())
}

fn poner_modelo(d: &Datos, c: &nucleo::config::Config, uso: &str, valor: &str) -> R<()> {
    let mut m = serde_json::to_value(&c.claude.modelos).map_err(texto)?;
    if m.get(uso).is_none() {
        return Err(format!("no hay un uso «{uso}»"));
    }
    m[uso] = valor.into();
    super::orquestador::guardar_modelos(d, serde_json::from_value(m).map_err(texto)?)
}

/// N.º 593: cómo está ahora lo que tocó una acción (lo que dice su `deshacer`). Se saca al hacerla y otra vez al
/// deshacerla: si no es igual, el usuario lo cambió después y «Deshacer» no lo pisa. Las etiquetas puestas o
/// quitadas no la usan: se deshace solo lo que sigue igual, uno por uno (`volver`).
async fn foto(d: &Datos, tipo: &str, x: &Value) -> R<Value> {
    let org = d.org();
    let e = cadena(x, "etiqueta_id").unwrap_or_default();
    let antes = x["antes"].as_array().cloned().unwrap_or_default();
    let cambio = cadena(x, "cambio").unwrap_or_default();
    Ok(match tipo {
        "etiqueta_renombrar" | "etiqueta_mover" => {
            let (nombre, madre): (String, Option<String>) = sqlx::query_as(
                "SELECT nombre, madre_id FROM etiquetas WHERE organizacion_id = ? AND id = ?",
            )
            .bind(org)
            .bind(e)
            .fetch_optional(&d.pool)
            .await
            .map_err(texto)?
            .ok_or("esa etiqueta ya no está")?;
            if tipo == "etiqueta_mover" {
                json!(madre)
            } else {
                json!(nombre)
            }
        }
        "correos" => {
            let mut v = Vec::new();
            for a in antes {
                let id = cadena(&a, "id").unwrap_or_default();
                let (estado, contrato): (String, Option<String>) = sqlx::query_as(
                    "SELECT c.estado, k.codigo FROM correos c LEFT JOIN contratos k ON k.id = c.contrato_id
                     WHERE c.organizacion_id = ? AND c.id = ?",
                )
                .bind(org)
                .bind(id)
                .fetch_optional(&d.pool)
                .await
                .map_err(texto)?
                .ok_or("uno de esos correos ya no está")?;
                v.push(match cambio {
                    "hecho" | "no_hecho" => json!(estado == "hecho"),
                    "contrato" => json!(contrato),
                    "nivel" | "nivel_remitente" => json!(nivel_de(d, id).await?.0),
                    _ => json!(
                        tablero::asistente::pendientes::esperando::marca(
                            &d.pool, org, "correo", id
                        )
                        .await
                        .map_err(texto)?
                        .map(|m| m.0)
                    ),
                });
            }
            json!(v)
        }
        "chats" => {
            let mut v = Vec::new();
            for a in antes {
                let id = cadena(&a, "id").unwrap_or_default();
                let c = chat(d, id).await?;
                v.push(match cambio {
                    "trabajo" | "personal" | "sin_decidir" => json!([c.tipo, c.contrato]),
                    "avisos_cada_mensaje" | "avisos_como_configuracion" | "silenciar" => {
                        json!([c.vigilado, c.silenciado])
                    }
                    "archivos_siempre" | "archivos_a_pedido" | "archivos_como_configuracion" => {
                        json!(c.archivos)
                    }
                    "claude_lee" | "claude_no_lee" => json!(c.claude_lee),
                    _ => json!(
                        tablero::asistente::pendientes::esperando::marca(
                            &d.pool, org, "wa_chat", id
                        )
                        .await
                        .map_err(texto)?
                        .map(|m| m.0)
                    ),
                });
            }
            json!(v)
        }
        "etiqueta_claude" => {
            let hay: bool = if cambio.starts_with("vigilante") {
                sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM claude_vigilante_etiquetas WHERE organizacion_id = ? AND etiqueta_id = ?)",
                )
                .bind(org)
                .bind(e)
                .fetch_one(&d.pool)
                .await
            } else {
                sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM claude_etiqueta_carpetas WHERE organizacion_id = ? AND etiqueta_id = ?
                                      AND ruta = ?)",
                )
                .bind(org)
                .bind(e)
                .bind(cadena(x, "carpeta").unwrap_or_default())
                .fetch_one(&d.pool)
                .await
            }
            .map_err(texto)?;
            json!(hay)
        }
        "ajuste" => {
            let c = config_ahora(d)?;
            match cadena(x, "ajuste").unwrap_or_default() {
                "modelo" => json!(modelo_de(
                    &c.claude.modelos,
                    cadena(x, "uso").unwrap_or_default()
                )),
                "avisos_whatsapp" => json!(c.avisos.whatsapp),
                "avisos_correo" => json!(c.avisos.correo),
                "bajar_archivos" => json!(c.whatsapp.bajar_archivos),
                "avisos_windows" => json!(c.avisos.prendidos),
                _ => serde_json::to_value(&c.envio.cola).map_err(texto)?,
            }
        }
        "persona" => serde_json::to_value(
            nucleo::directorio::foto(&d.pool, org, cadena(x, "persona_id").unwrap_or_default())
                .await
                .map_err(texto)?,
        )
        .map_err(texto)?,
        _ => Value::Null,
    })
}

/// Dónde se cambia a mano lo que tocó una acción.
fn donde(tipo: &str) -> &'static str {
    match tipo {
        "correos" => "el correo (en Correo o en «Hoy»)",
        "chats" => "el menú del chat (clic derecho en WhatsApp)",
        "etiqueta_claude" => "Sistema › Claude",
        "ajuste" => "Sistema",
        "persona" => "Contratos › Directorio",
        _ => "Sistema › Etiquetas",
    }
}

/// «Deshacer»: vuelve a como estaba con las mismas funciones.
async fn volver(d: &Datos, tipo: &str, x: &Value) -> R<()> {
    match tipo {
        "etiqueta_renombrar" => {
            super::renombrar_etiqueta(
                d,
                cadena(x, "etiqueta_id").unwrap_or_default(),
                cadena(x, "nombre").unwrap_or_default(),
            )
            .await
        }
        "etiqueta_mover" => {
            super::mover_etiqueta(
                d,
                cadena(x, "etiqueta_id").unwrap_or_default(),
                cadena(x, "madre_id"),
            )
            .await
        }
        "etiquetar" => {
            let e = cadena(x, "etiqueta_id").unwrap_or_default();
            let poner = x["poner"].as_bool().unwrap_or(false);
            for (lista, tipo) in [(ids(x, "chats"), "wa_chat"), (ids(x, "correos"), "correo")] {
                for id in lista {
                    // Solo lo que sigue como lo dejó la acción (n.º 593).
                    if tiene_etiqueta(d, e, tipo, &id).await? != poner {
                        super::etiquetar(d, e, tipo, &id, poner).await?;
                    }
                }
            }
            Ok(())
        }
        "correos" => {
            for a in x["antes"].as_array().cloned().unwrap_or_default() {
                let id = cadena(&a, "id").unwrap_or_default();
                match cadena(x, "cambio").unwrap_or_default() {
                    "hecho" | "no_hecho" => {
                        super::hecho_correo(d, id, a["hecho"].as_bool().unwrap_or(false)).await?;
                    }
                    "contrato" => super::contrato_correo(d, id, cadena(&a, "contrato")).await?,
                    "nivel" => poner_nivel(d, id, cadena(&a, "nivel"), cadena(&a, "razon")).await?,
                    "nivel_remitente" => {
                        let c = serde_json::from_value(a["cambio_nivel"].clone()).map_err(texto)?;
                        super::nivel::deshacer_nivel(d, &c).await?;
                    }
                    _ => {
                        super::resumen::estado_fuente(d, "correo", id, cadena(&a, "estado")).await?
                    }
                }
            }
            Ok(())
        }
        "chats" => {
            let cambio = cadena(x, "cambio").unwrap_or_default();
            for a in x["antes"].as_array().cloned().unwrap_or_default() {
                let id = cadena(&a, "id").unwrap_or_default();
                match cambio {
                    "trabajo" | "personal" | "sin_decidir" => {
                        poner_tipo(
                            d,
                            id,
                            cadena(&a, "tipo").unwrap_or("sin_decidir"),
                            cadena(&a, "contrato"),
                        )
                        .await?;
                    }
                    "avisos_cada_mensaje" | "avisos_como_configuracion" | "silenciar" => {
                        poner_avisos(d, id, a["avisos"].as_str().unwrap_or_default()).await?;
                    }
                    "archivos_siempre" | "archivos_a_pedido" | "archivos_como_configuracion" => {
                        super::archivos::archivos_de_chat(d, id, a["archivos"].as_str()).await?;
                    }
                    "claude_lee" | "claude_no_lee" => {
                        super::cada_chat::claude_lee(
                            d,
                            id,
                            a["claude_lee"].as_bool().unwrap_or(false),
                        )
                        .await?;
                    }
                    _ => {
                        super::resumen::estado_fuente(d, "wa_chat", id, cadena(&a, "estado"))
                            .await?
                    }
                }
            }
            Ok(())
        }
        "etiqueta_claude" => {
            let e = cadena(x, "etiqueta_id").unwrap_or_default();
            let carpeta = cadena(x, "carpeta").unwrap_or_default();
            match cadena(x, "cambio").unwrap_or_default() {
                "vigilante_prender" => super::claude::vigilante_etiqueta(d, e, true).await,
                "vigilante_apagar" => super::claude::vigilante_etiqueta(d, e, false).await,
                "carpeta_agregar" => {
                    super::claude::agregar_carpetas(d, e, &[std::path::PathBuf::from(carpeta)])
                        .await
                        .map(drop)
                }
                _ => super::claude::quitar_carpeta(d, e, carpeta).await,
            }
        }
        "ajuste" => {
            let c = config_ahora(d)?;
            match cadena(x, "ajuste").unwrap_or_default() {
                "modelo" => poner_modelo(
                    d,
                    &c,
                    cadena(x, "uso").unwrap_or_default(),
                    x["valor"].as_str().unwrap_or_default(),
                ),
                "avisos_whatsapp" => super::avisos::poner_niveles(
                    d,
                    x["valor"].as_str().unwrap_or_default(),
                    &c.avisos.correo,
                ),
                "avisos_correo" => super::avisos::poner_niveles(
                    d,
                    &c.avisos.whatsapp,
                    x["valor"].as_str().unwrap_or_default(),
                ),
                "bajar_archivos" => {
                    super::archivos::poner_bajar_solos(d, x["valor"].as_bool().unwrap_or(true))
                        .await
                }
                "avisos_windows" => super::avisos::poner_avisos_windows(
                    d,
                    x["valor"].as_bool().unwrap_or(true),
                    None,
                )
                .map(drop),
                _ => super::cola::guardar_horario(
                    d,
                    serde_json::from_value(x["horario"].clone()).map_err(texto)?,
                ),
            }
        }
        "persona" => {
            let antes: nucleo::directorio::Foto =
                serde_json::from_value(x["antes"].clone()).map_err(texto)?;
            let persona = cadena(x, "persona_id").unwrap_or_default();
            nucleo::directorio::volver_a(&d.pool, d.org(), persona, &antes)
                .await
                .map_err(texto)?;
            volver_lo_ordenado(d, x).await?;
            // La ficha que creó la acción se va, si no ganó nada más (otro correo o número, equipo, nota, contratos,
            // empresa, correos a cargo).
            if x["ficha_nueva"].as_bool() == Some(true) {
                sqlx::query(
                    "DELETE FROM personas WHERE organizacion_id = ?1 AND id = ?2 AND equipo = 0 AND nota IS NULL
                       AND empresa_id IS NULL
                       AND NOT EXISTS (SELECT 1 FROM participaciones WHERE persona_id = ?2)
                       AND NOT EXISTS (SELECT 1 FROM correos WHERE organizacion_id = ?1 AND a_cargo = ?2)
                       AND (SELECT COUNT(*) FROM persona_contactos WHERE persona_id = ?2) <= 1",
                )
                .bind(d.org())
                .bind(persona)
                .execute(&d.pool)
                .await
                .map_err(texto)?;
            }
            Ok(())
        }
        _ => Err("Esta acción no se puede deshacer.".into()),
    }
}

/// Revisión 0.4.5: los correos y chats que se ordenaron solos con la acción vuelven a como estaban (sin contrato, y el
/// correo con su pregunta abierta otra vez), salvo los que el usuario cambió después a otro contrato.
async fn volver_lo_ordenado(d: &Datos, x: &Value) -> R<()> {
    let Some(contrato) = cadena(x, "contrato_id") else {
        return Ok(());
    };
    let lista = |k: &str| -> Vec<String> {
        x[k].as_array()
            .map(|v| {
                v.iter()
                    .filter_map(|i| i.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut tx = d.pool.begin_with("BEGIN IMMEDIATE").await.map_err(texto)?;
    for id in lista("correos") {
        let n = sqlx::query(
            "UPDATE correos SET contrato_id = NULL, contrato_razon = NULL
             WHERE organizacion_id = ? AND id = ? AND contrato_id = ? AND contrato_razon = 'persona del directorio'",
        )
        .bind(d.org())
        .bind(&id)
        .bind(contrato)
        .execute(&mut *tx)
        .await
        .map_err(texto)?
        .rows_affected();
        if n == 0 {
            continue;
        }
        sqlx::query(
            "UPDATE plazos SET contrato_id = NULL
             WHERE organizacion_id = ?1 AND contrato_id = ?3
               AND id = (SELECT plazo_id FROM correos WHERE organizacion_id = ?1 AND id = ?2)",
        )
        .bind(d.org())
        .bind(&id)
        .bind(contrato)
        .execute(&mut *tx)
        .await
        .map_err(texto)?;
        sqlx::query(
            "UPDATE preguntas SET estado = 'abierta', respuesta = NULL, respondida = NULL
             WHERE organizacion_id = ? AND objeto_tipo = 'correo' AND objeto_id = ? AND tipo = 'contrato_de_correo'
               AND estado = 'respondida'",
        )
        .bind(d.org())
        .bind(&id)
        .execute(&mut *tx)
        .await
        .map_err(texto)?;
    }
    for id in lista("chats") {
        sqlx::query(
            "UPDATE wa_chats SET contrato_id = NULL WHERE organizacion_id = ? AND id = ? AND contrato_id = ?",
        )
        .bind(d.org())
        .bind(&id)
        .bind(contrato)
        .execute(&mut *tx)
        .await
        .map_err(texto)?;
    }
    tx.commit().await.map_err(texto)
}

/// 0.4.5: el nombre de la persona de una acción del directorio (su ficha, o el correo o número si todavía no tiene).
async fn nombre_persona(d: &Datos, x: &Value) -> R<String> {
    if let Some(id) = cadena(x, "persona_id") {
        return sqlx::query_scalar(
            "SELECT nombre FROM personas WHERE organizacion_id = ? AND id = ?",
        )
        .bind(d.org())
        .bind(id)
        .fetch_optional(&d.pool)
        .await
        .map_err(texto)?
        .ok_or_else(|| "esa persona ya no está".into());
    }
    Ok(
        match (cadena(x, "nombre"), cadena(x, "correo"), cadena(x, "wa")) {
            (Some(n), _, _) => n.to_string(),
            (None, Some(c), _) => c.to_string(),
            (None, None, Some(w)) => format!("+{w}"),
            _ => "alguien".into(),
        },
    )
}

#[cfg(test)]
mod pruebas {
    use super::*;

    use nucleo::config::Config;

    /// Una carpeta de prueba con su config.toml (el envío apagado, como viene), tres chats inventados (uno con un
    /// nombre con HTML, que la pantalla escapa) con mensajes y un correo.
    async fn datos(tmp: &::pruebas::Temporal) -> Datos {
        let d = Datos::de_prueba(tmp.path(), |_| {})
            .await
            .con_config_guardada();
        for q in [
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado) VALUES
               ('f1', ?1, '573000000051@s.whatsapp.net', 'Ferretería Norte', 0, 'x'),
               ('f2', ?1, '573000000052@s.whatsapp.net', '<b>Ferretería</b> Sur', 0, 'x'),
               ('f3', ?1, '573000000053@s.whatsapp.net', 'Agregados', 0, 'x')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m1', ?1, 'f3', 'M1', '573000000053', 0, '2026-12-12T10:00:00Z', 'Hola', 'texto', 'x'),
                    ('m2', ?1, 'f3', 'M2', '573000000053', 0, '2026-12-12T10:01:00Z', 'Precio', 'texto', 'x'),
                    ('m3', ?1, 'f3', 'M3', '573000000053', 1, '2026-12-12T10:02:00Z', 'Gracias', 'texto', 'x')",
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
             VALUES ('cu1', ?1, 'obra@empresa.example', 'imap', 'correo-x', 'x')",
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha, texto,
                 ruta_eml, creado)
             VALUES ('c1', ?1, 'cu1', 'm1', 'recibidos', 'ventas@ferreteria.example', 'Cotización', '2026-12-10',
                 'Adjunto', 'x.eml', 'x')",
        ] {
            d.sql(q).await;
        }
        d
    }

    /// Lo que deja el conector del orquestador (`claude::acciones`): solo ids.
    async fn pedida(d: &Datos, tipo: &str, datos: Value, objetos: &[&str]) -> String {
        let objetos: Vec<String> = objetos.iter().map(|o| o.to_string()).collect();
        tablero::acciones::dejar(&d.pool, d.org(), tipo, &datos, &objetos)
            .await
            .unwrap()
    }

    /// Las etiquetas y lo etiquetado, por nombre (para comparar dos bases).
    async fn etiquetado(d: &Datos) -> Vec<(String, String, String, String)> {
        sqlx::query_as(
            "SELECT e.nombre, COALESCE((SELECT m.nombre FROM etiquetas m WHERE m.id = e.madre_id), ''), t.objeto_tipo
                    || ':' || t.objeto_id, t.origen
             FROM etiquetados t JOIN etiquetas e ON e.id = t.etiqueta_id ORDER BY 1, 3",
        )
        .fetch_all(&d.pool)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn nada_cambia_sin_el_si_y_con_el_si_queda_como_desde_la_pantalla() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let etiquetar = json!({"etiqueta_id": null, "nueva": {"nombre": "Proveedores", "madre_id": null},
                               "poner": true, "chats": ["f1", "f2"], "correos": ["c1"]});
        let id = pedida(
            &d,
            "etiquetar",
            etiquetar.clone(),
            &["wa_chat:f1", "wa_chat:f2", "correo:c1"],
        )
        .await;
        let p = pendientes(&d).await.unwrap();
        assert_eq!(p.len(), 1);
        // La tarjeta dice qué y a cuáles, con los nombres tal cual (la pantalla los escapa).
        assert_eq!(
            p[0].descripcion,
            "Poner la etiqueta «Proveedores» (nueva: se crea) a 2 chats y 1 correo:\n• «Ferretería Norte»\n\
             • «<b>Ferretería</b> Sur»\n• «Cotización» de ventas@ferreteria.example"
        );
        assert!(!p[0].borra);
        assert!(etiquetado(&d).await.is_empty());

        // «No»: queda rechazada y nada cambia; no se puede responder otra vez.
        let r = responder(&d, &id, false).await.unwrap();
        assert_eq!(r.estado, "rechazada");
        assert!(etiquetado(&d).await.is_empty());
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM etiquetas")
            .fetch_one(&d.pool)
            .await
            .unwrap();
        assert_eq!(n, 0);
        assert!(responder(&d, &id, true).await.is_err());
        assert!(pendientes(&d).await.unwrap().is_empty());

        // «Sí»: lo mismo que hace el usuario en la pantalla (crear la etiqueta y ponerla en cada uno).
        let id = pedida(
            &d,
            "etiquetar",
            etiquetar,
            &["wa_chat:f1", "wa_chat:f2", "correo:c1"],
        )
        .await;
        let r = responder(&d, &id, true).await.unwrap();
        assert_eq!(r.estado, "hecha", "{:?}", r.resultado);
        assert!(r.se_deshace);
        assert!(responder(&d, &id, true).await.is_err());
        let tmp2 = ::pruebas::carpeta();
        let pantalla = datos(&tmp2).await;
        let e = super::super::crear_etiqueta(&pantalla, "Proveedores")
            .await
            .unwrap();
        for (t, o) in [("wa_chat", "f1"), ("wa_chat", "f2"), ("correo", "c1")] {
            super::super::etiquetar(&pantalla, &e, t, o, true)
                .await
                .unwrap();
        }
        assert_eq!(etiquetado(&d).await, etiquetado(&pantalla).await);
        assert_eq!(etiquetado(&d).await.len(), 3);

        // El tipo de un chat, igual que desde su menú.
        let id = pedida(
            &d,
            "chats",
            json!({"chats": ["f3"], "cambio": "trabajo", "contrato": null}),
            &["wa_chat:f3"],
        )
        .await;
        assert!(
            pendientes(&d).await.unwrap()[0]
                .aviso
                .as_deref()
                .unwrap()
                .contains("deja que Claude lea")
        );
        responder(&d, &id, true).await.unwrap();
        super::super::marcar(&pantalla, "573000000053@s.whatsapp.net", "trabajo", None)
            .await
            .unwrap();
        let marca = |d: &Datos| {
            let pool = d.pool.clone();
            async move {
                sqlx::query_scalar::<_, String>("SELECT marca FROM wa_chats WHERE id = 'f3'")
                    .fetch_one(&pool)
                    .await
                    .unwrap()
            }
        };
        assert_eq!(marca(&d).await, "trabajo");
        assert_eq!(marca(&d).await, marca(&pantalla).await);

        // «Hecho por Claude»: lo aprobado (lo rechazado no), lo más nuevo primero.
        let h = hechas(&d).await.unwrap();
        assert_eq!(h.len(), 2);
        assert!(h.iter().all(|a| a.estado == "hecha"));
    }

    #[tokio::test]
    async fn deshacer_una_etiqueta_y_un_ajuste_vuelve_a_como_estaba() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let e = super::super::crear_etiqueta(&d, "Proveedores")
            .await
            .unwrap();
        super::super::etiquetar(&d, &e, "wa_chat", "f1", true)
            .await
            .unwrap();
        // f1 ya la tenía: deshacer solo se la quita a f2.
        let id = pedida(
            &d,
            "etiquetar",
            json!({"etiqueta_id": e, "poner": true, "chats": ["f1", "f2"]}),
            &["wa_chat:f1", "wa_chat:f2"],
        )
        .await;
        let r = responder(&d, &id, true).await.unwrap();
        assert!(r.resultado.unwrap().contains("(1 ya la tenían)"));
        assert_eq!(etiquetado(&d).await.len(), 2);
        let r = deshacer(&d, &id).await.unwrap();
        assert_eq!(r.estado, "deshecha");
        assert!(!r.se_deshace);
        let quedan = etiquetado(&d).await;
        assert_eq!(quedan.len(), 1);
        assert_eq!(quedan[0].2, "wa_chat:f1");
        assert!(deshacer(&d, &id).await.is_err());
        // Claude se entera de que se deshizo (en su próxima pregunta).
        let (texto, _) = tablero::acciones::para_el_bloque(&d.pool, d.org())
            .await
            .unwrap();
        assert!(
            texto.contains("deshizo") || texto.contains("deshecha"),
            "{texto}"
        );

        // Un ajuste: el modelo del resumen, y vuelve al de antes.
        let antes = Config::cargar(&d.carpeta.config())
            .unwrap()
            .claude
            .modelos
            .resumen;
        let id = pedida(
            &d,
            "ajuste",
            json!({"ajuste": "modelo", "uso": "resumen", "valor": "haiku"}),
            &[],
        )
        .await;
        let p = pendientes(&d).await.unwrap();
        assert!(
            p[0].descripcion
                .contains("pasa de el de Claude Code a Haiku"),
            "{}",
            p[0].descripcion
        );
        assert_eq!(
            Config::cargar(&d.carpeta.config())
                .unwrap()
                .claude
                .modelos
                .resumen,
            antes
        );
        responder(&d, &id, true).await.unwrap();
        assert_eq!(
            Config::cargar(&d.carpeta.config())
                .unwrap()
                .claude
                .modelos
                .resumen,
            "haiku"
        );
        deshacer(&d, &id).await.unwrap();
        assert_eq!(
            Config::cargar(&d.carpeta.config())
                .unwrap()
                .claude
                .modelos
                .resumen,
            antes
        );

        // Los avisos de un chat.
        let id = pedida(
            &d,
            "chats",
            json!({"chats": ["f2"], "cambio": "silenciar"}),
            &["wa_chat:f2"],
        )
        .await;
        responder(&d, &id, true).await.unwrap();
        let silenciado = || async {
            sqlx::query_scalar::<_, bool>("SELECT silenciado FROM wa_chats WHERE id = 'f2'")
                .fetch_one(&d.pool)
                .await
                .unwrap()
        };
        assert!(silenciado().await);
        deshacer(&d, &id).await.unwrap();
        assert!(!silenciado().await);
    }

    #[tokio::test]
    async fn borrar_dice_cuanto_y_borra_como_la_pantalla_sin_dejar_el_nombre() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let id = pedida(
            &d,
            "borrar",
            json!({"que": "chat", "id": "f3", "tipo": "todos", "meses": 0}),
            &[],
        )
        .await;
        let p = pendientes(&d).await.unwrap();
        assert!(p[0].borra);
        assert_eq!(
            p[0].descripcion,
            "Borrar el chat «Agregados» con 3 mensajes y 0 archivos, y lo de Claude de ese chat."
        );
        assert_eq!(p[0].aviso.as_deref(), Some("No se puede deshacer."));
        // Otra acción que nombra ese chat se va con él (su texto dice el nombre).
        pedida(
            &d,
            "chats",
            json!({"chats": ["f3"], "cambio": "silenciar"}),
            &["wa_chat:f3"],
        )
        .await;
        let r = responder(&d, &id, true).await.unwrap();
        assert_eq!(r.estado, "hecha", "{:?}", r.resultado);
        assert!(!r.se_deshace);
        assert_eq!(r.descripcion, "Borrar un chat de BuildDesk.");
        let (chats, mensajes): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM wa_chats WHERE id = 'f3'), (SELECT COUNT(*) FROM wa_mensajes WHERE chat_id = 'f3')",
        )
        .fetch_one(&d.pool)
        .await
        .unwrap();
        assert_eq!((chats, mensajes), (0, 0));
        let textos: Vec<String> = sqlx::query_scalar(
            "SELECT COALESCE(descripcion, '') || datos || COALESCE(resultado, '') FROM claude_acciones",
        )
        .fetch_all(&d.pool)
        .await
        .unwrap();
        assert_eq!(textos.len(), 1);
        assert!(!textos[0].contains("Agregados"), "{textos:?}");
        assert!(
            textos[0].ends_with("Listo: se borró el chat con 3 mensajes y 0 archivos."),
            "{textos:?}"
        );
        assert!(deshacer(&d, &id).await.is_err());
    }

    #[tokio::test]
    async fn una_pendiente_vence_al_dia_y_al_empezar_otra_conversacion() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let vieja = pedida(
            &d,
            "chats",
            json!({"chats": ["f1"], "cambio": "silenciar"}),
            &["wa_chat:f1"],
        )
        .await;
        sqlx::query("UPDATE claude_acciones SET creada = '2020-01-01T00:00:00Z' WHERE id = ?")
            .bind(&vieja)
            .execute(&d.pool)
            .await
            .unwrap();
        let nueva = pedida(
            &d,
            "chats",
            json!({"chats": ["f2"], "cambio": "silenciar"}),
            &["wa_chat:f2"],
        )
        .await;
        let p = pendientes(&d).await.unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].id, nueva);
        assert!(responder(&d, &vieja, true).await.is_err());
        tablero::acciones::vencer_todas(&d.pool, d.org())
            .await
            .unwrap();
        assert!(pendientes(&d).await.unwrap().is_empty());
        assert!(responder(&d, &nueva, true).await.is_err());
        let estados: Vec<String> =
            sqlx::query_scalar("SELECT estado FROM claude_acciones ORDER BY creada")
                .fetch_all(&d.pool)
                .await
                .unwrap();
        assert_eq!(estados, ["vencida", "vencida"]);
        let silenciados: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM wa_chats WHERE silenciado = 1")
                .fetch_one(&d.pool)
                .await
                .unwrap();
        assert_eq!(silenciados, 0);
    }

    #[tokio::test]
    async fn si_a_todas_hace_cada_una_y_la_que_falla_no_frena_las_demas() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        pedida(
            &d,
            "chats",
            json!({"chats": ["f1"], "cambio": "silenciar"}),
            &["wa_chat:f1"],
        )
        .await;
        let mala = pedida(
            &d,
            "etiqueta_renombrar",
            json!({"etiqueta_id": "no-existe", "nombre": "X"}),
            &[],
        )
        .await;
        pedida(
            &d,
            "chats",
            json!({"chats": ["f2"], "cambio": "avisos_cada_mensaje"}),
            &["wa_chat:f2"],
        )
        .await;
        // La que ya no se puede describir queda «fallo» sin mostrarse.
        let vistas: Vec<String> = pendientes(&d)
            .await
            .unwrap()
            .into_iter()
            .map(|a| a.id)
            .collect();
        assert_eq!(vistas.len(), 2);
        // N.º 588: una que llega después de pintar las tarjetas no entra en «Sí a todas».
        let tarde = pedida(
            &d,
            "borrar",
            json!({"que": "chat", "id": "f3", "tipo": "todos", "meses": 0}),
            &[],
        )
        .await;
        let hechas = responder_todas(&d, &vistas).await.unwrap();
        assert_eq!(hechas.len(), 2);
        assert_eq!(una(&d, &tarde).await.unwrap().estado, "pendiente");
        assert_eq!(pendientes(&d).await.unwrap().len(), 1);
        assert!(hechas.iter().all(|a| a.estado == "hecha"));
        let (silencio, vigila): (bool, bool) = sqlx::query_as(
            "SELECT (SELECT silenciado FROM wa_chats WHERE id = 'f1'), (SELECT vigilado FROM wa_chats WHERE id = 'f2')",
        )
        .fetch_one(&d.pool)
        .await
        .unwrap();
        assert!(silencio && vigila);
        assert_eq!(una(&d, &mala).await.unwrap().estado, "fallo");
    }

    /// N.º 589 y 590: mover una etiqueta dentro de una madre con Claude, prender el Vigilante de una madre y marcar
    /// de trabajo muchos chats avisan, y nombran todos los que Claude hoy no lee. N.º 597: sin caracteres de control.
    #[tokio::test]
    async fn lo_que_da_mas_acceso_lo_dice_y_nombra_todos() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let madre = super::super::crear_etiqueta(&d, "Obra norte")
            .await
            .unwrap();
        let sub = super::super::crear_subetiqueta(&d, &madre, "Acero")
            .await
            .unwrap();
        let suelta = super::super::crear_etiqueta(&d, "Proveedores")
            .await
            .unwrap();
        sqlx::query("INSERT INTO claude_etiquetas (organizacion_id, etiqueta_id, prendida) VALUES (?, ?, 'x')")
            .bind(d.org())
            .bind(&madre)
            .execute(&d.pool)
            .await
            .unwrap();
        pedida(
            &d,
            "etiqueta_mover",
            json!({"etiqueta_id": suelta, "madre_id": madre}),
            &[],
        )
        .await;
        pedida(
            &d,
            "etiqueta_claude",
            json!({"etiqueta_id": madre, "cambio": "vigilante_prender", "carpeta": null}),
            &[],
        )
        .await;
        let p = pendientes(&d).await.unwrap();
        let aviso = p[0].aviso.as_deref().unwrap_or_default();
        assert!(
            aviso.contains("«Obra norte» tiene su Claude") && aviso.contains("«Proveedores»"),
            "{aviso}"
        );
        assert!(
            p[1].aviso
                .as_deref()
                .unwrap()
                .contains("y de sus subetiquetas"),
            "{:?}",
            p[1].aviso
        );
        let _ = sub;

        // Muchos chats: la tarjeta corta en 8, pero el aviso nombra todos los que Claude no lee.
        let mut chats = Vec::new();
        for i in 0..12 {
            let id = format!("n{i}");
            sqlx::query(
                "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
                 VALUES (?, ?, ?, ?, 0, 'x')",
            )
            .bind(&id)
            .bind(d.org())
            .bind(format!("5730000001{i:02}@s.whatsapp.net"))
            .bind(format!("Chat {i}\nSí, hazlo"))
            .execute(&d.pool)
            .await
            .unwrap();
            chats.push(id);
        }
        sqlx::query("DELETE FROM claude_acciones")
            .execute(&d.pool)
            .await
            .unwrap();
        pedida(
            &d,
            "chats",
            json!({"chats": chats, "cambio": "trabajo", "contrato": null}),
            &[],
        )
        .await;
        let a = pendientes(&d).await.unwrap().remove(0);
        assert!(a.descripcion.contains("y 4 más"), "{}", a.descripcion);
        let aviso = a.aviso.unwrap();
        for i in 0..12 {
            assert!(aviso.contains(&format!("«Chat {i} Sí, hazlo»")), "{aviso}");
        }
        assert!(!a.descripcion.contains("\nSí") && !aviso.contains("\nSí"));
    }

    /// N.º 592: borrar un chat no deja su nombre guardado, ni con «No» ni cuando el chat se borra por otro lado.
    #[tokio::test]
    async fn borrar_un_chat_no_guarda_su_nombre_con_ninguna_respuesta() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let borrar = json!({"que": "chat", "id": "f3", "tipo": "todos", "meses": 0});
        let no = pedida(&d, "borrar", borrar.clone(), &[]).await;
        let r = responder(&d, &no, false).await.unwrap();
        assert_eq!(r.descripcion, "Borrar un chat de BuildDesk.");
        // Una vieja que sí guardó el nombre (de antes del arreglo) lo pierde cuando el chat se borra.
        sqlx::query(
            "INSERT INTO claude_acciones (id, organizacion_id, tipo, datos, objetos, descripcion, estado, creada)
             VALUES ('vieja', ?, 'borrar', ?, '[]', 'Borrar el chat «Agregados»', 'fallo', 'x')",
        )
        .bind(d.org())
        .bind(borrar.to_string())
        .execute(&d.pool)
        .await
        .unwrap();
        super::super::borrar::borrar_suelto(&d, "chat", "f3")
            .await
            .unwrap();
        let textos: Vec<String> = sqlx::query_scalar(
            "SELECT COALESCE(descripcion, '') || COALESCE(resultado, '') FROM claude_acciones",
        )
        .fetch_all(&d.pool)
        .await
        .unwrap();
        assert_eq!(textos.len(), 2);
        assert!(
            textos.iter().all(|t| !t.contains("Agregados")),
            "{textos:?}"
        );
    }

    /// N.º 593: «Deshacer» no pisa lo que el usuario cambió después; las etiquetas, solo lo que sigue igual.
    #[tokio::test]
    async fn deshacer_no_pisa_lo_que_cambio_despues() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let id = pedida(
            &d,
            "chats",
            json!({"chats": ["f1", "f2"], "cambio": "silenciar"}),
            &["wa_chat:f1", "wa_chat:f2"],
        )
        .await;
        responder(&d, &id, true).await.unwrap();
        super::super::avisos::silenciar(&d, "f2", false)
            .await
            .unwrap();
        let e = deshacer(&d, &id).await.unwrap_err();
        assert!(
            e.starts_with("Eso cambió después; cámbielo a mano en el menú del chat"),
            "{e}"
        );
        // Nada se tocó y se puede intentar otra vez.
        let silenciado: bool =
            sqlx::query_scalar("SELECT silenciado FROM wa_chats WHERE id = 'f1'")
                .fetch_one(&d.pool)
                .await
                .unwrap();
        assert!(silenciado);
        assert!(una(&d, &id).await.unwrap().deshacer.is_some());

        // Un ajuste que el usuario cambió después en Sistema.
        let id = pedida(
            &d,
            "ajuste",
            json!({"ajuste": "modelo", "uso": "resumen", "valor": "haiku"}),
            &[],
        )
        .await;
        responder(&d, &id, true).await.unwrap();
        let c = config_ahora(&d).unwrap();
        poner_modelo(&d, &c, "resumen", "opus").unwrap();
        assert!(deshacer(&d, &id).await.unwrap_err().contains("Sistema"));
        assert_eq!(config_ahora(&d).unwrap().claude.modelos.resumen, "opus");

        // Etiquetas: la que el usuario ya quitó a mano no se vuelve a tocar; la otra sí se deshace.
        let et = super::super::crear_etiqueta(&d, "Proveedores")
            .await
            .unwrap();
        let id = pedida(
            &d,
            "etiquetar",
            json!({"etiqueta_id": et, "poner": true, "chats": ["f1", "f2"]}),
            &["wa_chat:f1", "wa_chat:f2"],
        )
        .await;
        responder(&d, &id, true).await.unwrap();
        super::super::etiquetar(&d, &et, "wa_chat", "f1", false)
            .await
            .unwrap();
        assert_eq!(deshacer(&d, &id).await.unwrap().estado, "deshecha");
        assert!(etiquetado(&d).await.is_empty());
    }

    /// 0.4.5: Claude pone a alguien en un contrato (por su correo, sin ficha todavía) y se deshace a como estaba; lo
    /// que el usuario cambió después no se pisa.
    #[tokio::test]
    async fn claude_pone_a_alguien_en_un_contrato_y_se_deshace() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        super::super::agregar_contrato(&d, "OB-01", "Puente", "obra")
            .await
            .unwrap();
        let ver = |d: &Datos| {
            let pool = d.pool.clone();
            async move {
                sqlx::query_as::<_, (String, Option<String>)>(
                    "SELECT k.codigo, r.nombre FROM participaciones p JOIN contratos k ON k.id = p.contrato_id
                     LEFT JOIN roles r ON r.id = p.rol_id ORDER BY 1",
                )
                .fetch_all(&pool)
                .await
                .unwrap()
            }
        };
        // Su correo esperaba el contrato (pregunta abierta) y su chat de trabajo no tenía.
        d.sql(
            "INSERT INTO preguntas (id, organizacion_id, tipo, objeto_tipo, objeto_id, texto, creada)
             VALUES ('q1', ?1, 'contrato_de_correo', 'correo', 'c1', '¿De qué contrato es?', 'x')",
        )
        .await;
        let contrato_de = |tabla: &'static str, id: &'static str| {
            let pool = d.pool.clone();
            async move {
                sqlx::query_scalar::<_, Option<String>>(sqlx::AssertSqlSafe(format!(
                    "SELECT contrato_id FROM {tabla} WHERE id = ?"
                )))
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap()
            }
        };
        let id = pedida(
            &d,
            "persona",
            json!({"correo": "ventas@ferreteria.example", "nombre": "Ventas Ferretería", "contrato": "OB-01",
                   "rol": "Apoyo", "empresa": "Ferretería Ejemplo"}),
            &[],
        )
        .await;
        assert!(
            pendientes(&d).await.unwrap()[0]
                .descripcion
                .contains("Poner a «Ventas Ferretería» en el contrato OB-01 como Apoyo")
        );
        let r = responder(&d, &id, true).await.unwrap();
        assert!(r.resultado.unwrap().contains("quedó en OB-01"));
        assert_eq!(
            ver(&d).await,
            [("OB-01".to_string(), Some("Apoyo".to_string()))]
        );
        let f = super::super::directorio::ficha_directorio(
            &d,
            None,
            Some("correo"),
            Some("ventas@ferreteria.example"),
        )
        .await
        .unwrap();
        assert_eq!(f.empresa.as_deref(), Some("Ferretería Ejemplo"));
        assert_eq!(donde("persona"), "Contratos › Directorio");
        assert!(
            contrato_de("correos", "c1").await.is_some(),
            "se ordenó solo"
        );
        deshacer(&d, &id).await.unwrap();
        assert!(ver(&d).await.is_empty());
        // Revisión 0.4.5: lo que se ordenó solo vuelve a esperar su contrato, y la ficha que creó la acción se va.
        assert!(contrato_de("correos", "c1").await.is_none());
        let abierta: String = sqlx::query_scalar("SELECT estado FROM preguntas WHERE id = 'q1'")
            .fetch_one(&d.pool)
            .await
            .unwrap();
        assert_eq!(abierta, "abierta");
        assert!(
            nucleo::personas::ver(&d.pool, d.org(), "correo", "ventas@ferreteria.example")
                .await
                .unwrap()
                .id
                .is_empty()
        );

        // Con una ficha que ya estaba y su chat de trabajo: el chat vuelve a quedar sin contrato.
        d.sql("UPDATE wa_chats SET marca = 'trabajo' WHERE id = 'f1'")
            .await;
        let f =
            super::super::directorio::ficha_directorio(&d, None, Some("wa"), Some("573000000051"))
                .await
                .unwrap();
        let persona = super::super::guardada(&d, "", Some(("wa", "573000000051")))
            .await
            .unwrap();
        assert!(f.ficha.id.is_empty());
        let id = pedida(
            &d,
            "persona",
            json!({"persona_id": persona, "contrato": "OB-01", "rol": "Residente de obra"}),
            &[],
        )
        .await;
        responder(&d, &id, true).await.unwrap();
        assert!(contrato_de("wa_chats", "f1").await.is_some());
        // Otro rol con Claude: con uno solo en ese contrato, lo cambia (no suma).
        let id2 = pedida(
            &d,
            "persona",
            json!({"persona_id": persona, "contrato": "OB-01", "rol": "SST"}),
            &[],
        )
        .await;
        responder(&d, &id2, true).await.unwrap();
        assert_eq!(
            ver(&d).await,
            [("OB-01".to_string(), Some("SST".to_string()))]
        );
        deshacer(&d, &id2).await.unwrap();
        deshacer(&d, &id).await.unwrap();
        assert!(ver(&d).await.is_empty());
        assert!(contrato_de("wa_chats", "f1").await.is_none());
        let f = super::super::directorio::ficha_directorio(&d, Some(&persona), None, None)
            .await
            .unwrap();
        assert!(f.empresa.is_none(), "la ficha que ya estaba se queda");

        // Sacarla: y si el usuario la volvió a poner con otro rol, deshacer no lo pisa.
        super::super::directorio::poner_participacion(
            &d,
            &f.ficha.id,
            None,
            None,
            None,
            "OB-01",
            Some("SST"),
            None,
            None,
            None,
            "manual",
        )
        .await
        .unwrap();
        let id = pedida(
            &d,
            "persona",
            json!({"persona_id": f.ficha.id, "contrato": "OB-01", "quitar": true}),
            &[],
        )
        .await;
        responder(&d, &id, true).await.unwrap();
        assert!(ver(&d).await.is_empty());
        super::super::directorio::poner_participacion(
            &d,
            &f.ficha.id,
            None,
            None,
            None,
            "OB-01",
            Some("Calidad / laboratorio"),
            None,
            None,
            None,
            "manual",
        )
        .await
        .unwrap();
        let e = deshacer(&d, &id).await.unwrap_err();
        assert!(e.contains("Contratos › Directorio"), "{e}");
    }
}
