//! Versión 3.8 (n.º 552): los documentos de una lista (cotizaciones viejas, hojas de vida, listados), que se copian a
//! `datos\listas\<lista>\` para que la lista no dependa de la carpeta original. Lo usan la pantalla («Agregar
//! carpetas…», «Que Claude busque») y el orquestador (`agregar_a_lista` con `documentos`, `archivos` o
//! `correos`); antes vivía solo en la pantalla y se pasó aquí tal cual. Leerlos (Claude saca las filas) sigue en la
//! pantalla (`escritorio::datos::listas::leer_documentos`): el orquestador deja el pedido en `listas.leer_pedido` y la
//! app lo lee ([`pedir_lectura`]).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use nucleo::base::{self, SqlitePool};
use serde::Serialize;

use crate::documentos::leer::sirve;

/// Lo más de documentos en una lista.
pub const MAX_ARCHIVOS: i64 = 500;
/// Lo más que pesa cada documento.
pub const MAX_ARCHIVO: u64 = 60 * 1024 * 1024;
/// Lo más de documentos que el orquestador agrega de una vez (n.º 552).
pub const MAX_DEL_ORQUESTADOR: usize = 200;
/// Lo más de entradas (archivos y carpetas) que se miran al recorrer una carpeta que nombró el orquestador: una
/// carpeta muy grande (todo un disco) no se recorre entera.
pub const MAX_RECORRIDO: usize = 20_000;

#[derive(Debug, Serialize, Default, PartialEq)]
pub struct Agregados {
    pub copiados: usize,
    /// Archivos que no se leen (otras extensiones), muy grandes o que pasan el tope.
    pub saltados: usize,
}

/// Copia a la lista los documentos de estas carpetas (con sus subcarpetas) o archivos. `tope`: lo más de documentos
/// que sirven que se toman de una vez (el orquestador, [`MAX_DEL_ORQUESTADOR`]; la pantalla, sin tope más que el de
/// la lista).
pub async fn agregar_archivos(
    pool: &SqlitePool,
    raiz: &Path,
    org: &str,
    lista: &str,
    rutas: &[PathBuf],
    tope: Option<usize>,
) -> Result<Agregados> {
    let ya: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM lista_archivos WHERE lista_id = ?")
        .bind(lista)
        .fetch_one(pool)
        .await?;
    let mut hallados: Vec<(PathBuf, String)> = Vec::new();
    let mut mirados = 0usize;
    for r in rutas {
        if r.is_dir() {
            let carpeta = r
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| r.display().to_string());
            let mut pendientes = vec![r.clone()];
            while let Some(dir) = pendientes.pop() {
                for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    mirados += 1;
                    if tope.is_some() && mirados > MAX_RECORRIDO {
                        break;
                    }
                    let p = e.path();
                    if p.is_dir() {
                        pendientes.push(p);
                    } else {
                        hallados.push((p, format!("la carpeta «{carpeta}»")));
                    }
                }
            }
        } else if r.is_file() {
            hallados.push((r.clone(), "un archivo escogido".into()));
        } else {
            bail!("No se encontró {}.", r.display());
        }
    }
    hallados.sort();
    if nucleo::disco::poco_para_bajar(raiz) {
        bail!("Queda muy poco espacio en el disco: libere espacio antes de agregar documentos.");
    }
    let mut hecho = Agregados::default();
    for (p, de_donde) in hallados {
        let nombre = p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let tamano = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(u64::MAX);
        if !sirve(&nombre)
            || nombre.starts_with("~$")
            || tamano > MAX_ARCHIVO
            || ya + hecho.copiados as i64 >= MAX_ARCHIVOS
            || tope.is_some_and(|t| hecho.copiados >= t)
        {
            hecho.saltados += 1;
            continue;
        }
        let fecha = std::fs::metadata(&p)
            .and_then(|m| m.modified())
            .ok()
            .map(|t| {
                chrono::DateTime::<chrono::Utc>::from(t)
                    .format("%Y-%m-%d")
                    .to_string()
            });
        copiar(
            pool,
            raiz,
            org,
            lista,
            &p,
            &nombre,
            &de_donde,
            fecha.as_deref(),
        )
        .await?;
        hecho.copiados += 1;
    }
    Ok(hecho)
}

/// Copia un archivo a `listas\<lista>\` y lo anota.
#[allow(clippy::too_many_arguments)]
pub async fn copiar(
    pool: &SqlitePool,
    raiz: &Path,
    org: &str,
    lista: &str,
    origen: &Path,
    nombre: &str,
    de_donde: &str,
    fecha: Option<&str>,
) -> Result<()> {
    let id = uuid::Uuid::new_v4().to_string();
    let relativa = format!(
        "listas/{lista}/{}-{}",
        &id[..8],
        nucleo::carpeta::nombre_seguro(nombre, "archivo")
    );
    let destino = raiz.join(&relativa);
    if let Some(p) = destino.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::copy(origen, &destino).with_context(|| format!("No se pudo copiar «{nombre}»"))?;
    // n.º 434: viene de un correo o de un chat (lo mandó otra persona).
    nucleo::carpeta::marcar_de_internet(&destino);
    let r = sqlx::query(
        "INSERT INTO lista_archivos (id, organizacion_id, lista_id, nombre, ruta, de_donde, fecha, creado)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(org)
    .bind(lista)
    .bind(nombre)
    .bind(&relativa)
    .bind(de_donde)
    .bind(fecha)
    .bind(base::ahora())
    .execute(pool)
    .await;
    if let Err(e) = r {
        let _ = std::fs::remove_file(&destino);
        return Err(e.into());
    }
    Ok(())
}

/// Una ruta de la base dentro de la carpeta de datos (nada de «..» ni rutas completas).
pub fn dentro(raiz: &Path, ruta: &str) -> Option<PathBuf> {
    let p = Path::new(ruta);
    p.components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
        .then(|| raiz.join(p))
}

/// N.º 552: una carpeta o un archivo del PC que el orquestador quiere agregar a una lista. Debe existir y no puede
/// ser, tener adentro ni estar dentro del programa, de los datos de BuildDesk ni del código (lo que ninguna
/// conversación de Claude escribe, `asistente::programa`). Devuelve la ruta completa.
pub fn ruta_para_lista(programa: &Path, datos: &Path, ruta: &str) -> Result<PathBuf> {
    let r = std::fs::canonicalize(ruta.trim())
        .with_context(|| format!("No encontré «{}».", ruta.trim()))?;
    crate::asistente::programa::fuera_de_buildesk(programa, datos, &r).map_err(|_| {
        anyhow::anyhow!(
            "«{}» es o tiene adentro el programa, el código o los datos de BuildDesk: de ahí no se toman documentos.",
            ruta.trim()
        )
    })?;
    let texto = r.display().to_string();
    Ok(texto.strip_prefix(r"\\?\").map(PathBuf::from).unwrap_or(r))
}

/// N.º 552: los archivos de WhatsApp (ids de `archivos_del_chat`) y los adjuntos de unos correos (ids de correos)
/// que el orquestador escogió, siempre por las vistas de lo que Claude puede leer. Los que no están en el PC o no
/// se leen se saltan.
pub async fn agregar_de_chats_y_correos(
    pool: &SqlitePool,
    raiz: &Path,
    org: &str,
    lista: &str,
    archivos: &[String],
    correos: &[String],
) -> Result<Agregados> {
    #[derive(sqlx::FromRow)]
    struct Uno {
        nombre: String,
        ruta: String,
        fecha: Option<String>,
        quien: String,
        tipo: String,
    }
    let ya: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM lista_archivos WHERE lista_id = ?")
        .bind(lista)
        .fetch_one(pool)
        .await?;
    let mut hallados: Vec<Uno> = Vec::new();
    let mut hecho = Agregados::default();
    for id in archivos.iter().take(MAX_DEL_ORQUESTADOR) {
        let uno: Option<Uno> = sqlx::query_as(
            "SELECT a.nombre, a.ruta, m.fecha, COALESCE(m.remitente_nombre, m.remitente, '') AS quien, 'wa' AS tipo
             FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id JOIN claude_chats w ON w.id = m.chat_id
             WHERE a.id = ? AND a.organizacion_id = ? AND a.huella IS NOT NULL",
        )
        .bind(id)
        .bind(org)
        .fetch_optional(pool)
        .await?;
        match uno {
            Some(u) => hallados.push(u),
            None => hecho.saltados += 1,
        }
    }
    for id in correos.iter().take(MAX_DEL_ORQUESTADOR) {
        let de_este: Vec<Uno> = sqlx::query_as(
            "SELECT a.nombre, a.ruta, c.fecha, COALESCE(c.remitente_nombre, c.remitente, '') AS quien,
                    'correo' AS tipo
             FROM adjuntos a JOIN claude_correos c ON c.id = a.correo_id
             WHERE c.id = ? AND a.organizacion_id = ?",
        )
        .bind(id)
        .bind(org)
        .fetch_all(pool)
        .await?;
        if de_este.is_empty() {
            hecho.saltados += 1;
        }
        hallados.extend(de_este);
    }
    if nucleo::disco::poco_para_bajar(raiz) {
        bail!("Queda muy poco espacio en el disco: libere espacio antes de agregar documentos.");
    }
    for u in hallados {
        let Some(origen) = dentro(raiz, &u.ruta).filter(|p| p.is_file()) else {
            hecho.saltados += 1;
            continue;
        };
        if !sirve(&u.nombre)
            || std::fs::metadata(&origen).map_or(true, |m| m.len() > MAX_ARCHIVO)
            || ya + hecho.copiados as i64 >= MAX_ARCHIVOS
            || hecho.copiados >= MAX_DEL_ORQUESTADOR
        {
            hecho.saltados += 1;
            continue;
        }
        let de_donde = format!(
            "un adjunto {} de «{}»",
            if u.tipo == "correo" {
                "de un correo"
            } else {
                "de WhatsApp"
            },
            crate::asistente::nombre_seguro(&u.quien)
        );
        let fecha: Option<String> = u.fecha.as_deref().map(|f| f.chars().take(10).collect());
        copiar(
            pool,
            raiz,
            org,
            lista,
            &origen,
            &u.nombre,
            &de_donde,
            fecha.as_deref(),
        )
        .await?;
        hecho.copiados += 1;
    }
    Ok(hecho)
}

/// N.º 552: deja pedido que la app lea los documentos que faltan de la lista (lo hace la app, que es la que llama a
/// Claude para sacar las filas; el conector nunca llama a Claude).
pub async fn pedir_lectura(pool: &SqlitePool, org: &str, lista: &str) -> Result<()> {
    sqlx::query(
        "UPDATE listas SET leer_pedido = ?, leer_resultado = NULL WHERE id = ? AND organizacion_id = ?",
    )
    .bind(base::ahora())
    .bind(lista)
    .bind(org)
    .execute(pool)
    .await?;
    Ok(())
}

/// Las listas con lectura pedida por el orquestador.
pub async fn lecturas_pedidas(pool: &SqlitePool, org: &str) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM listas WHERE organizacion_id = ? AND leer_pedido IS NOT NULL ORDER BY leer_pedido",
    )
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// La lectura pedida terminó (bien o mal): lo que pasó queda para que el orquestador lo vea con `listas`.
pub async fn lectura_hecha(pool: &SqlitePool, lista: &str, resultado: &str) -> Result<()> {
    sqlx::query("UPDATE listas SET leer_pedido = NULL, leer_resultado = ? WHERE id = ?")
        .bind(resultado)
        .bind(lista)
        .execute(pool)
        .await?;
    Ok(())
}
