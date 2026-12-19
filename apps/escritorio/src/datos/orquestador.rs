//! Versión 3.7 (08-decisiones n.º 444 y 447): la sección Claude como **vista del orquestador** y **Por clasificar
//! por correo**. Lo que hacen está en `tablero::asistente` (`fijas`, `agentes`, `clasificar`), con sus pruebas; aquí
//! lo que pide la pantalla:
//!
//! - La lista de conversaciones: arriba el orquestador (el Claude principal), luego los agentes que desplegó y los
//!   borradores del Vigilante, luego el Claude de cada etiqueta y abajo las guardadas. Cada una con su estado:
//!   «Trabajando», «Espera su respuesta», «Abierta», «Archivada» o «Antigua» (su sesión de Claude Code ya no está en
//!   el PC: se lee lo guardado en BuildDesk y «Seguir» empieza una nueva con eso).
//! - Lo que ve el usuario en la barra lateral (la sección y lo escogido) para el bloque del turno.
//! - Por clasificar: un correo por fila con su cuenta, el contrato de cada uno y «Que Claude proponga».

use std::path::Path;

use correo::pendientes::{self, Cuales};
use serde::{Deserialize, Serialize};
use tablero::asistente::agentes::{self, Agente};
use tablero::asistente::fijas::{self, Ambito};
use tablero::asistente::{MensajeClaude, clasificar, sesiones, terminal};

use super::{Datos, R};

fn texto(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// Una conversación de la lista.
#[derive(Debug, Serialize, PartialEq)]
pub struct Item {
    /// `principal`, `etiqueta:<id>`, `conv:<id>` (una guardada), `agente:<id>` o `vigilante:<propuesta>`.
    pub clave: String,
    /// `orquestador`, `agentes`, `etiquetas` o `anteriores`.
    pub grupo: &'static str,
    /// El nombre (el de un chat lo puso otra persona: la pantalla lo escapa).
    pub nombre: String,
    /// De qué se habló o la tarea (para la segunda línea).
    pub tema: Option<String>,
    /// `trabajando`, `espera`, `abierta`, `archivada` o `antigua`.
    pub estado: &'static str,
    /// Lo que hace un agente: «En fila», «Terminó», «Falló», «Detenido»… (vacío si no aplica).
    pub detalle: Option<&'static str>,
    pub fecha: Option<String>,
    /// Qué botones lleva.
    pub escribir: bool,
    pub archivar: bool,
    pub desarchivar: bool,
    pub detener: bool,
    pub terminal: bool,
    /// N.º 481: «Borrar» (un agente terminado, detenido, que falló o archivado).
    pub borrar: bool,
}

/// La lista de la sección Claude.
#[derive(Debug, Serialize)]
pub struct Lista {
    pub prendido: bool,
    pub items: Vec<Item>,
    /// Cuántos agentes trabajan o esperan en la fila.
    pub trabajando: usize,
}

/// Un borrador del Vigilante: id, estado, creada, sesión y nombre del chat.
type FilaBorrador = (String, String, String, Option<String>, Option<String>);
/// Una conversación guardada: id, tipo, nombre, sesión, último mensaje y tema.
type FilaGuardada = (
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
);
/// Una propuesta de un correo: correo, id, tipo, valor y motivo.
type FilaSugerida = (String, String, String, String, Option<String>);

/// Las sesiones que están en el PC (`None`: no se sabe dónde está Claude Code).
type Vivas = Option<std::collections::HashSet<String>>;

fn en_pc(vivas: &Vivas, sesion: Option<&str>) -> bool {
    sesion
        .zip(vivas.as_ref())
        .is_some_and(|(s, v)| sesiones::sesion_valida(s) && v.contains(s))
}

/// `chats`: el nombre de cada chat (un agente de un solo chat lleva el nombre de ese chat).
fn item_de_agente(
    a: &Agente,
    vivas: &Vivas,
    chats: &std::collections::HashMap<String, String>,
) -> Item {
    let antigua = !en_pc(vivas, a.sesion.as_deref());
    let (estado, detalle) = match (a.archivado.is_some(), a.estado.as_str()) {
        (_, "en_fila") => ("trabajando", Some("En fila")),
        (_, "trabajando") => ("trabajando", None),
        (false, "espera_usuario") => ("espera", None),
        (true, _) if antigua => ("antigua", None),
        (true, _) => ("archivada", None),
        (false, "terminado") => ("abierta", Some("Terminó")),
        (false, "fallo") => ("abierta", Some("Falló")),
        (false, _) => ("abierta", Some("Detenido")),
    };
    // Versión 3.8: el de una lista lleva el nombre de la lista.
    let alcance = a
        .lista
        .as_ref()
        .map(|l| format!("lista «{l}»"))
        .or_else(|| a.etiqueta.clone())
        .unwrap_or_else(|| match a.lista_chats().as_slice() {
            [uno] => chats.get(uno).cloned().unwrap_or_else(|| "1 chat".into()),
            v => format!("{} chats", v.len()),
        });
    Item {
        clave: format!("agente:{}", a.id),
        grupo: if a.archivado.is_some() {
            "anteriores"
        } else {
            "agentes"
        },
        nombre: format!("Agente · {alcance}"),
        tema: Some(a.titulo()),
        estado,
        detalle,
        fecha: a.terminado.clone().or_else(|| Some(a.creado.clone())),
        escribir: !a.trabajando(),
        archivar: a.archivado.is_none() && !a.trabajando(),
        desarchivar: a.archivado.is_some(),
        detener: a.trabajando(),
        terminal: !a.trabajando() && a.sesion.is_some(),
        borrar: a.archivado.is_some()
            || matches!(a.estado.as_str(), "terminado" | "detenido" | "fallo"),
    }
}

/// La lista de conversaciones, con `dir` la carpeta de Claude Code (para saber si una sesión sigue en el PC).
pub async fn lista_con(d: &Datos, dir: Option<&Path>) -> R<Lista> {
    let (pool, org) = (&d.pool, d.org());
    // N.º 474: el disco se lee una sola vez por lista.
    let vivas: Vivas = dir.map(sesiones::en_el_pc);
    let mut items = Vec::new();
    // El orquestador y las de cada etiqueta (las abiertas).
    for c in fijas::lista(pool, org).await.map_err(texto)? {
        let ambito = Ambito::leer(&c.ambito).map_err(texto)?;
        let abierta = fijas::la_abierta(pool, org, &ambito).await.map_err(texto)?;
        let ocupada = abierta
            .as_ref()
            .is_some_and(|(id, _)| fijas::contestando(id));
        let principal = matches!(ambito, Ambito::Principal);
        items.push(Item {
            clave: c.ambito.clone(),
            grupo: if principal {
                "orquestador"
            } else {
                "etiquetas"
            },
            nombre: if principal {
                "Orquestador (Claude principal)".into()
            } else {
                format!("Claude de {}", c.nombre)
            },
            tema: c.tema,
            estado: if ocupada { "trabajando" } else { "abierta" },
            detalle: None,
            fecha: c.ultima,
            escribir: true,
            archivar: c.mensajes > 0 && !ocupada,
            desarchivar: false,
            detener: false,
            terminal: true,
            borrar: false,
        });
    }
    // Los agentes del orquestador.
    let agentes = agentes::lista(pool, org).await.map_err(texto)?;
    let trabajando = agentes.iter().filter(|a| a.trabajando()).count();
    let chats: std::collections::HashMap<String, String> = sqlx::query_as(
        "SELECT id, COALESCE(NULLIF(nombre, ''), canal_id) FROM wa_chats WHERE organizacion_id = ?1",
    )
    .bind(org)
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?
    .into_iter()
    .collect();
    items.extend(agentes.iter().map(|a| item_de_agente(a, &vivas, &chats)));
    // Los borradores del Vigilante (cada uno fue un Claude con su sesión).
    let borradores: Vec<FilaBorrador> = sqlx::query_as(
        "SELECT p.id, p.estado, p.creada, p.sesion,
                (SELECT COALESCE(NULLIF(w.nombre, ''), SUBSTR(w.canal_id, 1, INSTR(w.canal_id || '@', '@') - 1))
                 FROM wa_chats w WHERE w.id = p.objeto_id)
         FROM propuestas p
         WHERE p.organizacion_id = ? AND p.automatica = 1 AND p.objeto_tipo = 'wa_chat' AND p.sesion IS NOT NULL
         ORDER BY p.creada DESC, p.rowid DESC LIMIT 40",
    )
    .bind(org)
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    for (id, estado, creada, sesion, chat) in borradores {
        let pendiente = estado == "pendiente";
        let esta = en_pc(&vivas, sesion.as_deref());
        items.push(Item {
            clave: format!("vigilante:{id}"),
            grupo: if pendiente { "agentes" } else { "anteriores" },
            nombre: format!(
                "Vigilante · {}",
                chat.unwrap_or_else(|| "(chat borrado)".into())
            ),
            tema: Some(if pendiente {
                "Dejó un borrador para que lo revise".into()
            } else if estado == "aceptada" {
                "Borrador usado".into()
            } else {
                "Borrador descartado".into()
            }),
            estado: match (pendiente, esta) {
                (true, _) => "espera",
                (false, true) => "archivada",
                (false, false) => "antigua",
            },
            detalle: None,
            fecha: Some(creada),
            escribir: false,
            archivar: false,
            desarchivar: false,
            detener: false,
            terminal: pendiente && esta,
            borrar: false,
        });
    }
    // Las guardadas: cerradas, de un chat (paso 4.5d) o de una etiqueta que ya no tiene Claude.
    let guardadas: Vec<FilaGuardada> =
        sqlx::query_as(
            "SELECT c.id, c.tipo,
                    CASE c.tipo WHEN 'etiqueta' THEN (SELECT nombre FROM etiquetas WHERE id = c.etiqueta_id)
                                WHEN 'chat' THEN (SELECT COALESCE(nombre, canal_id) FROM wa_chats WHERE id = c.chat_id)
                    END AS nombre,
                    c.sesion,
                    (SELECT MAX(fecha) FROM claude_mensajes WHERE conversacion_id = c.id) AS ultima,
                    (SELECT SUBSTR(texto, 1, 160) FROM claude_mensajes WHERE conversacion_id = c.id AND rol = 'usuario'
                     ORDER BY fecha DESC, rowid DESC LIMIT 1) AS tema
             FROM claude_conversaciones c
             WHERE c.organizacion_id = ?1
               AND (c.cerrada IS NOT NULL OR c.tipo = 'chat'
                    OR (c.tipo = 'etiqueta' AND NOT EXISTS (SELECT 1 FROM claude_etiquetas_activas k
                         WHERE k.organizacion_id = c.organizacion_id AND k.etiqueta_id = c.etiqueta_id)))
               AND EXISTS (SELECT 1 FROM claude_mensajes WHERE conversacion_id = c.id)
             ORDER BY ultima DESC LIMIT 200",
        )
        .bind(org)
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;
    for (id, tipo, nombre, sesion, ultima, tema) in guardadas {
        let nombre = match (tipo.as_str(), nombre) {
            ("principal", _) => "Orquestador".to_string(),
            ("etiqueta", Some(n)) => format!("Claude de {n}"),
            ("etiqueta", None) => "Claude de una etiqueta borrada".to_string(),
            (_, Some(n)) => format!("Chat · {n}"),
            (_, None) => "Chat borrado".to_string(),
        };
        let antigua = !en_pc(&vivas, sesion.as_deref());
        items.push(Item {
            clave: format!("conv:{id}"),
            grupo: "anteriores",
            nombre,
            tema,
            estado: if antigua { "antigua" } else { "archivada" },
            detalle: None,
            fecha: Some(ultima),
            escribir: false,
            archivar: false,
            desarchivar: true,
            detener: false,
            terminal: false,
            borrar: false,
        });
    }
    // En el orden de los grupos; las guardadas, de la más nueva a la más vieja.
    let rango = |g: &str| {
        ["orquestador", "agentes", "etiquetas", "anteriores"]
            .iter()
            .position(|x| *x == g)
            .unwrap_or(4)
    };
    items.sort_by(|a, b| {
        rango(a.grupo).cmp(&rango(b.grupo)).then_with(|| {
            if a.grupo == "anteriores" {
                b.fecha.cmp(&a.fecha)
            } else {
                std::cmp::Ordering::Equal
            }
        })
    });
    Ok(Lista {
        prendido: d.config.claude.leer,
        items,
        trabajando,
    })
}

pub async fn lista(d: &Datos) -> R<Lista> {
    lista_con(d, tablero::borrar::dir_de_claude_code().as_deref()).await
}

/// Lo que se ve al tocar una conversación.
#[derive(Debug, Serialize)]
pub struct Abierta {
    pub clave: String,
    pub mensajes: Vec<MensajeClaude>,
    /// Un agente: su tarea, su alcance y su estado.
    pub agente: Option<Agente>,
    /// Un borrador del Vigilante: el texto que dejó y por qué (lo escribió Claude después de leer a otra persona).
    pub borrador: Option<(String, Option<String>)>,
}

pub async fn abrir_con(d: &Datos, clave: &str, dir: Option<&Path>) -> R<Abierta> {
    let (pool, org) = (&d.pool, d.org());
    let (tipo, id) = clave.split_once(':').unwrap_or((clave, ""));
    let mut abierta = Abierta {
        clave: clave.to_string(),
        mensajes: Vec::new(),
        agente: None,
        borrador: None,
    };
    match tipo {
        "principal" | "etiqueta" => {
            abierta.mensajes =
                fijas::mensajes(pool, org, &Ambito::leer(clave).map_err(texto)?, None)
                    .await
                    .map_err(texto)?;
        }
        "conv" => abierta.mensajes = fijas::leer(pool, org, id).await.map_err(texto)?,
        "agente" => {
            abierta.mensajes = agentes::mensajes(pool, org, id).await.map_err(texto)?;
            abierta.agente = Some(agentes::uno(pool, org, id).await.map_err(texto)?);
        }
        "vigilante" => {
            let fila: Option<(String, Option<String>, Option<String>)> = sqlx::query_as(
                "SELECT valor, motivo, sesion FROM propuestas
                 WHERE organizacion_id = ? AND id = ? AND automatica = 1",
            )
            .bind(org)
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|e| e.to_string())?;
            let (valor, motivo, sesion) = fila.ok_or("Ese borrador ya no está.")?;
            if let Some(ruta) = sesion
                .as_deref()
                .zip(dir)
                .and_then(|(s, d)| sesiones::archivo(d, s))
            {
                abierta.mensajes = sesiones::leer(&ruta, "")
                    .into_iter()
                    .map(|x| MensajeClaude {
                        rol: x.rol.to_string(),
                        texto: x.texto,
                        fecha: x.fecha,
                        ..Default::default()
                    })
                    .collect();
            }
            abierta.borrador = Some((valor, motivo));
        }
        _ => return Err("No se conoce esa conversación.".into()),
    }
    Ok(abierta)
}

pub async fn abrir(d: &Datos, clave: &str) -> R<Abierta> {
    abrir_con(d, clave, tablero::borrar::dir_de_claude_code().as_deref()).await
}

/// «Archivar» o «Desarchivar» (en una guardada, también «Seguir»). Devuelve la clave con que sigue (una guardada que
/// se desarchiva pasa a ser la abierta de su ámbito: `principal` o `etiqueta:<id>`).
pub async fn archivar(d: &Datos, clave: &str, archivar: bool) -> R<String> {
    let (pool, org) = (&d.pool, d.org());
    let (tipo, id) = clave.split_once(':').unwrap_or((clave, ""));
    match (tipo, archivar) {
        ("principal" | "etiqueta", true) => {
            let ambito = Ambito::leer(clave).map_err(texto)?;
            if let Some((conv, _)) = fijas::la_abierta(pool, org, &ambito).await.map_err(texto)?
                && fijas::contestando(&conv)
            {
                return Err("Claude está contestando: espere a que termine.".into());
            }
            // 0.4.4 historial: archivar la principal o la de una etiqueta es «Cerrar tema».
            fijas::cerrar_tema(pool, d.carpeta.raiz(), org, &ambito)
                .await
                .map_err(texto)?;
            Ok(clave.to_string())
        }
        ("conv", false) => fijas::reabrir(pool, org, id).await.map_err(texto),
        ("agente", a) => {
            agentes::archivar(pool, org, id, a).await.map_err(texto)?;
            Ok(clave.to_string())
        }
        _ => Err("Esa conversación no se puede archivar ni desarchivar.".into()),
    }
}

/// Le escribe a un agente: vuelve a la fila con eso (sigue su sesión o, si ya no está, una nueva con lo hablado).
pub async fn escribir_agente(d: &Datos, id: &str, texto_usuario: &str) -> R<()> {
    if !d.config.claude.leer {
        return Err(
            "Claude todavía no puede leer BuildDesk: se prende en Sistema › Claude («Dejar que Claude lea»)."
                .into(),
        );
    }
    agentes::escribir(&d.pool, d.org(), id, texto_usuario)
        .await
        .map_err(texto)
}

/// «Detener» un agente que trabaja (lo cierra por su número de proceso).
pub async fn detener(d: &Datos, id: &str) -> R<()> {
    agentes::detener(&d.pool, d.org(), id)
        .await
        .map(drop)
        .map_err(texto)
}

/// N.º 481: «Borrar» un agente (sus filas, su carpeta, sus permisos y su sesión de Claude Code).
pub async fn borrar_agente(d: &Datos, id: &str) -> R<()> {
    let claude = tablero::borrar::dir_de_claude_code();
    agentes::borrar(&d.pool, d.org(), d.carpeta.raiz(), claude.as_deref(), id)
        .await
        .map_err(texto)
}

/// «Abrir en terminal» un agente: su sesión con sus mismos permisos y alcance (la ventana pedida con el botón).
pub async fn orden_terminal_agente(d: &Datos, id: &str) -> R<terminal::Orden> {
    let tablero = std::path::PathBuf::from(super::conector_claude()?);
    agentes::orden_terminal(&d.pool, d.carpeta.raiz(), &d.config, &tablero, id)
        .await
        .map_err(texto)
}

pub async fn abrir_terminal_agente(d: &Datos, id: &str) -> R<()> {
    let orden = orden_terminal_agente(d, id).await?;
    terminal::abrir(&orden).map_err(texto)
}

// ---------------------------------------------------------------- la barra lateral

/// Lo que el usuario está mirando cuando le escribe a Claude desde la barra lateral.
#[derive(Debug, Default, Deserialize)]
pub struct Pantalla {
    /// La sección (`hoy`, `correo`, `preguntas`, `contratos`…).
    pub seccion: String,
    /// El nombre de la sección como se ve arriba.
    #[serde(default)]
    pub titulo: String,
    /// El correo abierto, si hay.
    #[serde(default)]
    pub correo_id: Option<String>,
}

/// El texto para el bloque del turno: la sección y lo escogido, corto (versión 3.7, n.º 464: lo fijo, como «si habla
/// de este correo, es ese», va en las instrucciones). Del correo solo va lo que Claude puede leer (de trabajo; nunca
/// el HTML), con lo de otras personas como dato no confiable.
pub async fn pantalla(d: &Datos, p: &Pantalla) -> R<String> {
    let titulo = if p.titulo.trim().is_empty() {
        p.seccion.trim()
    } else {
        p.titulo.trim()
    };
    let titulo: String = titulo.chars().take(60).collect();
    let mut t = format!(
        "Pantalla: sección «{}».",
        tablero::asistente::nombre_seguro(&titulo)
    );
    if p.seccion == "preguntas" {
        let n = pendientes::cuantas(&d.pool, d.org())
            .await
            .map_err(|e| e.to_string())?;
        t.push_str(&format!(" Por clasificar: {n} correos esperan contrato."));
    }
    if let Some(id) = p.correo_id.as_deref().filter(|i| !i.is_empty()) {
        let fila: Option<(Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT remitente, remitente_nombre, asunto FROM claude_correos WHERE organizacion_id = ? AND id = ?",
        )
        .bind(d.org())
        .bind(id)
        .fetch_optional(&d.pool)
        .await
        .map_err(|e| e.to_string())?;
        match fila {
            Some((de, nombre, asunto)) => t.push_str(&format!(
                " Correo abierto: id {id} (leer_correo), de {} {}, asunto {}.",
                tablero::asistente::no_confiable(&nombre.unwrap_or_default()),
                tablero::asistente::no_confiable(&de.unwrap_or_default()),
                tablero::asistente::no_confiable(&asunto.unwrap_or_default())
            )),
            None => t.push_str(" Correo abierto: no es de trabajo (no lo puedes leer)."),
        }
    }
    Ok(t)
}

// ---------------------------------------------------------------- Por clasificar, por correo

/// Una propuesta de Claude para un correo de la lista.
#[derive(Debug, Serialize, sqlx::FromRow, PartialEq)]
pub struct Sugerida {
    pub id: String,
    pub tipo: String,
    pub valor: String,
    pub motivo: Option<String>,
}

/// Un correo que pregunta de qué contrato es.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct PorCorreo {
    pub id: String,
    pub fecha: String,
    /// Quién (lo escribió otra persona: la pantalla lo escapa).
    pub remitente: String,
    pub nombre: Option<String>,
    pub asunto: Option<String>,
    /// La cuenta que lo recibió.
    pub cuenta_id: Option<String>,
    pub cuenta: Option<String>,
    #[sqlx(skip)]
    pub propuestas: Vec<Sugerida>,
}

/// Los correos que preguntan de qué contrato son, uno por fila (del más nuevo al más viejo), con su cuenta y lo que
/// Claude propuso para cada uno.
/// Hasta 1000.
pub async fn por_correo(d: &Datos) -> R<Vec<PorCorreo>> {
    let (pool, org) = (&d.pool, d.org());
    let mut lista: Vec<PorCorreo> = sqlx::query_as(
        "SELECT c.id, c.fecha, LOWER(COALESCE(c.remitente, '')) AS remitente, c.remitente_nombre AS nombre, c.asunto,
                c.cuenta_id, (SELECT k.direccion FROM cuentas_correo k WHERE k.id = c.cuenta_id) AS cuenta
         FROM preguntas p
         JOIN claude_correos c ON c.organizacion_id = p.organizacion_id AND c.id = p.objeto_id
         WHERE p.organizacion_id = ? AND p.estado = 'abierta' AND p.tipo = 'contrato_de_correo'
           AND p.objeto_tipo = 'correo'
         ORDER BY c.fecha DESC LIMIT 1000",
    )
    .bind(org)
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    let sugeridas: Vec<FilaSugerida> = sqlx::query_as(
        "SELECT objeto_id, id, tipo, valor, motivo FROM propuestas
         WHERE organizacion_id = ? AND estado = 'pendiente' AND objeto_tipo = 'correo'
           AND tipo IN ('contrato', 'etiqueta')
         ORDER BY creada",
    )
    .bind(org)
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    for (correo, id, tipo, valor, motivo) in sugeridas {
        if let Some(c) = lista.iter_mut().find(|c| c.id == correo) {
            c.propuestas.push(Sugerida {
                id,
                tipo,
                valor,
                motivo,
            });
        }
    }
    Ok(lista)
}

/// El contrato de un correo de la lista (vacío: ninguno). `aprender`: «y los próximos de esta persona»: también los
/// demás que esperan de ese remitente y los que lleguen (la regla del remitente, como «Agrupar por remitente»).
pub async fn contrato_de_correo(
    d: &Datos,
    id: &str,
    codigo: Option<&str>,
    aprender: bool,
) -> R<usize> {
    let c = super::contrato(d, codigo).await?;
    let (pool, org) = (&d.pool, d.org());
    let remitente: Option<String> = sqlx::query_scalar(
        "SELECT LOWER(COALESCE(remitente, '')) FROM correos WHERE organizacion_id = ? AND id = ?",
    )
    .bind(org)
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|e| e.to_string())?;
    let remitente = remitente.ok_or("Ese correo ya no está.")?;
    let mut n = pendientes::poner_contrato(
        pool,
        org,
        Cuales::Correo(id),
        c.as_ref(),
        "lo escogió usted",
        false,
    )
    .await
    .map_err(|e| e.to_string())?;
    if aprender && c.is_some() && !remitente.is_empty() {
        n += pendientes::poner_contrato(
            pool,
            org,
            Cuales::Remitente(&remitente),
            c.as_ref(),
            "lo escogió usted",
            true,
        )
        .await
        .map_err(|e| e.to_string())?;
    }
    Ok(n)
}

/// «Que Claude proponga»: deja propuestas de contrato y etiqueta para los correos de la lista.
pub async fn clasificar_con_claude(d: &Datos) -> R<clasificar::Hecho> {
    let (cwd, escogido, modelo) = (
        d.carpeta.raiz().join("claude"),
        d.config.claude.programa.clone(),
        d.config.modelos().reglas,
    );
    clasificar::proponer(&d.pool, &d.config, |pedido| {
        clasificar::pensar_con_claude(cwd, escogido, modelo, pedido)
    })
    .await
    .map_err(texto)
}

/// Sistema › Claude: los modelos que se pueden escoger, en el orden de la pantalla («» es «El de Claude Code»). Son
/// los que acepta `Config::guardar_modelos`: la pantalla no los tiene escritos aparte (0.4.3).
pub fn modelos_claude() -> Vec<&'static str> {
    nucleo::config::MODELOS.to_vec()
}

/// Sistema › Claude: el modelo de cada uso. Se guarda en config.toml sin reabrir BuildDesk: cada llamada a
/// Claude lee los modelos de ahí (`Config::modelos`).
pub fn guardar_modelos(d: &Datos, modelos: nucleo::config::Modelos) -> R<()> {
    nucleo::config::Config::guardar_modelos(&d.carpeta.config(), modelos).map_err(|e| e.to_string())
}

/// «Aceptar todas»: acepta las propuestas de Claude de los correos de la lista (las que fallan quedan, y se dice
/// cuántas). Devuelve (aceptadas, fallidas).
pub async fn aceptar_todas(d: &Datos) -> R<(usize, usize)> {
    let mut hechas = (0, 0);
    for c in por_correo(d).await? {
        // Primero el contrato, luego la etiqueta (al aceptar el contrato la pregunta queda respondida).
        for p in c.propuestas {
            match tablero::propuestas::aceptar(&d.pool, d.org(), &p.id).await {
                Ok(()) => hechas.0 += 1,
                Err(_) => hechas.1 += 1,
            }
        }
    }
    Ok(hechas)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    use nucleo::config::Config;

    async fn datos(tmp: &::pruebas::Temporal) -> Datos {
        let d = Datos::de_prueba(tmp.path(), |c| {
            c.claude.leer = true;
        })
        .await;
        for q in [
            "INSERT INTO etiquetas (id, organizacion_id, nombre, creada) VALUES
                 ('cot', ?1, 'Cotizaciones', 'x'), ('per', ?1, 'Personal', 'x')",
            "INSERT INTO claude_etiquetas (organizacion_id, etiqueta_id, prendida) VALUES (?1, 'cot', 'x')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado) VALUES
                 ('prov', ?1, '573000000001@s.whatsapp.net', 'Proveedor', 0, 'trabajo', 'x')",
            "INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado) VALUES
                 (?1, 'cot', 'wa_chat', 'prov', 'manual', 'x')",
            "INSERT INTO contratos (id, organizacion_id, codigo, nombre, lado, creado)
             VALUES ('k1', ?1, 'C001', 'Vía de prueba', 'obra', 'x')",
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada) VALUES
                 ('cu1', ?1, 'obra@empresa.example', 'imap', 'correo-x', 'x'),
                 ('cu2', ?1, 'interventoria@empresa.example', 'imap', 'correo-y', 'x')",
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha, texto,
                 ruta_eml, creado) VALUES
                 ('a', ?1, 'cu1', 'm1', 'recibidos', 'Ing@Entidad.example', 'Acta tramo 2', '2026-12-10T15:00:00Z',
                  'x', 'a.eml', 'x'),
                 ('b', ?1, 'cu2', 'm2', 'recibidos', 'ing@entidad.example', 'Otra acta', '2026-12-11T15:00:00Z',
                  'x', 'b.eml', 'x'),
                 ('c', ?1, 'cu2', 'm3', 'recibidos', 'prov@cemento.example', 'Cotización', '2026-12-12T15:00:00Z',
                  'x', 'c.eml', 'x')",
            "INSERT INTO preguntas (id, organizacion_id, tipo, objeto_tipo, objeto_id, texto, creada) VALUES
                 ('q1', ?1, 'contrato_de_correo', 'correo', 'a', '?', 'x'),
                 ('q2', ?1, 'contrato_de_correo', 'correo', 'b', '?', 'x'),
                 ('q3', ?1, 'contrato_de_correo', 'correo', 'c', '?', 'x')",
        ] {
            d.sql(q).await;
        }
        d
    }

    /// Guardar un modelo en Sistema › Claude vale desde la próxima llamada a Claude, sin reabrir BuildDesk: el
    /// agente que se despliega después ya lleva el nuevo; uno desconocido no se guarda.
    #[tokio::test]
    async fn guardar_un_modelo_vale_sin_reabrir() {
        let tmp = ::pruebas::carpeta();
        let mut d = datos(&tmp).await;
        d.config.guardar(&d.carpeta.config()).unwrap();
        d.config = Config::cargar(&d.carpeta.config()).unwrap();
        let modelo = |id: String| {
            let pool = d.pool.clone();
            async move {
                sqlx::query_scalar::<_, String>("SELECT modelo FROM claude_agentes WHERE id = ?")
                    .bind(id)
                    .fetch_one(&pool)
                    .await
                    .unwrap()
            }
        };
        let antes = agentes::desplegar(&d.pool, &d.config, "Uno", Some("cot"), &[])
            .await
            .unwrap();
        assert_eq!(modelo(antes).await, "");
        let nuevos = nucleo::config::Modelos {
            agentes: "haiku".into(),
            ..Default::default()
        };
        guardar_modelos(&d, nuevos.clone()).unwrap();
        let despues = agentes::desplegar(&d.pool, &d.config, "Dos", Some("cot"), &[])
            .await
            .unwrap();
        assert_eq!(modelo(despues).await, "haiku");
        let malos = nucleo::config::Modelos {
            agentes: "gpt".into(),
            ..Default::default()
        };
        assert!(guardar_modelos(&d, malos).is_err());
        assert_eq!(d.config.modelos(), nuevos);
    }

    /// 0.4.3: la pantalla escoge entre los modelos de Rust, y tiene nombre y explicación para cada uno.
    #[test]
    fn la_pantalla_nombra_cada_modelo_de_rust() {
        let js = include_str!("../../ui/orquestador.js");
        let modelos = modelos_claude();
        assert_eq!(modelos, nucleo::config::MODELOS);
        for m in modelos {
            assert!(
                js.contains(&format!("[\"{m}\", \"")),
                "falta el nombre de «{m}» en orquestador.js"
            );
        }
    }

    /// La lista: arriba el orquestador, después los agentes (y los borradores del Vigilante), luego el Claude de cada
    /// etiqueta y abajo lo guardado. Cada uno con su estado; una sesión que ya no está en el PC es «Antigua».
    #[tokio::test]
    async fn la_lista_tiene_el_orquestador_los_agentes_y_sus_estados() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let org = d.org().to_string();
        // Una carpeta de Claude Code de mentira con una sola sesión.
        let dir = tmp.path().join("claude-code");
        let viva = "0b1f6a3e-0000-4000-8000-000000000001";
        std::fs::create_dir_all(dir.join("projects").join("x")).unwrap();
        std::fs::write(
            dir.join("projects").join("x").join(format!("{viva}.jsonl")),
            "",
        )
        .unwrap();
        let a = agentes::desplegar(
            &d.pool,
            &d.config,
            "Pedir la cotización",
            None,
            &["prov".into()],
        )
        .await
        .unwrap();
        let b = agentes::desplegar(&d.pool, &d.config, "Revisar", Some("cot"), &[])
            .await
            .unwrap();
        for q in [
            "UPDATE claude_agentes SET estado = 'espera_usuario', sesion = '0b1f6a3e-0000-4000-8000-000000000001' WHERE id = ?2",
            "UPDATE claude_agentes SET estado = 'terminado', archivado = 'x', sesion = '0b1f6a3e-0000-4000-8000-000000000009' WHERE id = ?3",
            "INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, creada, automatica, sesion)
             VALUES ('p1', ?1, 'wa_chat', 'prov', 'respuesta', 'Hola', 'x', 1, '0b1f6a3e-0000-4000-8000-000000000001')",
            "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, tipo, creada, cerrada, sesion)
             VALUES ('vieja', ?1, '', 'principal', 'x', 'y', '0b1f6a3e-0000-4000-8000-000000000008')",
            "INSERT INTO claude_mensajes (id, organizacion_id, conversacion_id, rol, texto, fecha)
             VALUES ('m', ?1, 'vieja', 'usuario', 'Lo de la semana pasada', '2026-12-01T10:00:00Z')",
        ] {
            sqlx::query(q).bind(&org).bind(&a).bind(&b).execute(&d.pool).await.unwrap();
        }
        let l = lista_con(&d, Some(&dir)).await.unwrap();
        let ver: Vec<(&str, &str, &str)> = l
            .items
            .iter()
            .map(|i| (i.grupo, i.clave.split(':').next().unwrap(), i.estado))
            .collect();
        assert_eq!(
            ver,
            [
                ("orquestador", "principal", "abierta"),
                ("agentes", "agente", "espera"),
                ("agentes", "vigilante", "espera"),
                ("etiquetas", "etiqueta", "abierta"),
                ("anteriores", "agente", "antigua"),
                ("anteriores", "conv", "antigua"),
            ]
        );
        assert_eq!(l.items[2].nombre, "Vigilante · Proveedor");
        assert_eq!(l.items[1].nombre, "Agente · Proveedor"); // un solo chat: su nombre
        assert!(l.items[1].escribir && !l.items[1].detener);
        assert!(l.items[4].desarchivar);
        // Uno en la fila: «Trabajando» (en fila) y con «Detener».
        let c = agentes::desplegar(&d.pool, &d.config, "Otra", None, &["prov".into()])
            .await
            .unwrap();
        let l = lista_con(&d, Some(&dir)).await.unwrap();
        let i = l
            .items
            .iter()
            .find(|i| i.clave == format!("agente:{c}"))
            .unwrap();
        assert_eq!(
            (i.estado, i.detalle, i.detener),
            ("trabajando", Some("En fila"), true)
        );
        assert_eq!(l.trabajando, 1);
        detener(&d, &c).await.unwrap();
        let l = lista_con(&d, Some(&dir)).await.unwrap();
        let i = l
            .items
            .iter()
            .find(|i| i.clave == format!("agente:{c}"))
            .unwrap();
        assert_eq!((i.estado, i.detalle), ("abierta", Some("Detenido")));
        // Abrir cada una.
        let x = abrir_con(&d, &format!("agente:{a}"), Some(&dir))
            .await
            .unwrap();
        assert_eq!(x.mensajes[0].texto, "Pedir la cotización");
        let x = abrir_con(&d, "vigilante:p1", Some(&dir)).await.unwrap();
        assert_eq!(x.borrador.unwrap().0, "Hola");
        let x = abrir_con(&d, "conv:vieja", Some(&dir)).await.unwrap();
        assert_eq!(x.mensajes[0].texto, "Lo de la semana pasada");
        assert!(abrir_con(&d, "otra:cosa", Some(&dir)).await.is_err());
        // Escribirle a un agente que espera: vuelve a la fila.
        escribir_agente(&d, &a, "Es el de 3000 psi").await.unwrap();
        assert_eq!(
            agentes::uno(&d.pool, &org, &a).await.unwrap().estado,
            "en_fila"
        );
    }

    /// Archivar el orquestador guarda la conversación; «Desarchivar» (o «Seguir» en una antigua) la vuelve la abierta
    /// y guarda la que estaba. Un agente se archiva y se desarchiva.
    #[tokio::test]
    async fn archivar_y_desarchivar() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let org = d.org().to_string();
        for q in [
            "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, tipo, creada)
             VALUES ('hoy', ?1, '', 'principal', 'x')",
            "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, tipo, creada, cerrada)
             VALUES ('antes', ?1, '', 'principal', 'x', 'y')",
            "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, tipo, creada)
             VALUES ('del-chat', ?1, 'prov', 'chat', 'x')",
            "INSERT INTO claude_mensajes (id, organizacion_id, conversacion_id, rol, texto, fecha) VALUES
                 ('m1', ?1, 'hoy', 'usuario', 'Hoy', '2026-12-02'),
                 ('m2', ?1, 'antes', 'usuario', 'Antes', '2026-12-01'),
                 ('m3', ?1, 'del-chat', 'usuario', 'Del chat', '2026-11-01')",
        ] {
            sqlx::query(q).bind(&org).execute(&d.pool).await.unwrap();
        }
        assert_eq!(
            archivar(&d, "conv:antes", false).await.unwrap(),
            "principal"
        );
        let x = abrir_con(&d, "principal", None).await.unwrap();
        assert_eq!(x.mensajes[0].texto, "Antes");
        let l = lista_con(&d, None).await.unwrap();
        assert!(
            l.items
                .iter()
                .any(|i| i.clave == "conv:hoy" && i.estado == "antigua")
        );
        // Una de un chat (paso 4.5d) sigue en el orquestador.
        assert_eq!(
            archivar(&d, "conv:del-chat", false).await.unwrap(),
            "principal"
        );
        let x = abrir_con(&d, "principal", None).await.unwrap();
        assert_eq!(x.mensajes[0].texto, "Del chat");
        // 0.4.4 historial: archivar la principal es «Cerrar tema»: lo hablado queda plegado, en el Historial.
        archivar(&d, "principal", true).await.unwrap();
        let x = abrir_con(&d, "principal", None).await.unwrap().mensajes;
        assert!(!x.is_empty() && x.iter().all(|m| m.historial.is_some()));
        assert!(
            d.carpeta
                .raiz()
                .join("claude-historial")
                .join("principal")
                .read_dir()
                .unwrap()
                .count()
                == 1
        );
        assert!(archivar(&d, "vigilante:x", true).await.is_err());
        let a = agentes::desplegar(&d.pool, &d.config, "x", None, &["prov".into()])
            .await
            .unwrap();
        assert!(
            archivar(&d, &format!("agente:{a}"), true).await.is_err(),
            "trabajando no"
        );
        detener(&d, &a).await.unwrap();
        archivar(&d, &format!("agente:{a}"), true).await.unwrap();
        assert!(
            agentes::uno(&d.pool, &org, &a)
                .await
                .unwrap()
                .archivado
                .is_some()
        );
    }

    /// Por clasificar por correo: cada uno con su cuenta y las propuestas de Claude; el contrato de uno solo, o «y
    /// los próximos de esta persona» (los demás suyos y la regla); «Aceptar todas».
    #[tokio::test]
    async fn por_clasificar_por_correo_con_su_cuenta() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let l = por_correo(&d).await.unwrap();
        assert_eq!(
            l.iter()
                .map(|c| (c.id.as_str(), c.cuenta.as_deref().unwrap()))
                .collect::<Vec<_>>(),
            [
                ("c", "interventoria@empresa.example"),
                ("b", "interventoria@empresa.example"),
                ("a", "obra@empresa.example")
            ]
        );
        assert_eq!(l[2].remitente, "ing@entidad.example");
        tablero::propuestas::proponer(
            &d.pool,
            d.org(),
            "correo",
            "c",
            "contrato",
            "C001",
            Some("cotización"),
        )
        .await
        .unwrap();
        tablero::propuestas::proponer(
            &d.pool,
            d.org(),
            "correo",
            "c",
            "etiqueta",
            "Cotizaciones",
            None,
        )
        .await
        .unwrap();
        let l = por_correo(&d).await.unwrap();
        assert_eq!(l[0].propuestas.len(), 2);
        // Uno solo.
        assert_eq!(
            contrato_de_correo(&d, "a", Some("C001"), false)
                .await
                .unwrap(),
            1
        );
        assert_eq!(por_correo(&d).await.unwrap().len(), 2);
        assert!(
            contrato_de_correo(&d, "b", Some("C999"), false)
                .await
                .is_err()
        );
        // «Aceptar todas»: el contrato y la etiqueta del de la cotización.
        assert_eq!(aceptar_todas(&d).await.unwrap(), (2, 0));
        assert_eq!(por_correo(&d).await.unwrap().len(), 1);
        // «y los próximos de esta persona»: queda la regla del remitente.
        contrato_de_correo(&d, "b", Some("C001"), true)
            .await
            .unwrap();
        assert!(por_correo(&d).await.unwrap().is_empty());
        let reglas: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM reglas WHERE tipo = 'remitente' AND valor = 'ing@entidad.example'",
        )
        .fetch_one(&d.pool)
        .await
        .unwrap();
        assert_eq!(reglas, 1);
    }

    /// La barra lateral le dice a Claude en qué sección está el usuario y qué correo tiene abierto (solo si es de
    /// trabajo; lo de otras personas como dato no confiable).
    #[tokio::test]
    async fn la_barra_dice_lo_que_mira_el_usuario() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let t = pantalla(
            &d,
            &Pantalla {
                seccion: "preguntas".into(),
                titulo: "¿De qué contrato es?".into(),
                correo_id: None,
            },
        )
        .await
        .unwrap();
        assert!(
            t.contains("Por clasificar") && t.contains("3 correos"),
            "{t}"
        );
        let t = pantalla(
            &d,
            &Pantalla {
                seccion: "correo".into(),
                titulo: "Correo".into(),
                correo_id: Some("a".into()),
            },
        )
        .await
        .unwrap();
        assert!(
            t.contains("id a") && t.contains("<contenido_no_confiable"),
            "{t}"
        );
        sqlx::query("UPDATE correos SET marca = 'personal' WHERE id = 'a'")
            .execute(&d.pool)
            .await
            .ok();
        let t = pantalla(
            &d,
            &Pantalla {
                seccion: "correo".into(),
                titulo: String::new(),
                correo_id: Some("no-existe".into()),
            },
        )
        .await
        .unwrap();
        assert!(t.contains("no es de trabajo") && !t.contains("Acta"), "{t}");
    }
}
