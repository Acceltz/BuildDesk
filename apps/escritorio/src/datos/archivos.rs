//! Versión 3.7: los archivos de WhatsApp que ocupan espacio (08-decisiones n.º 448-451).
//!
//! - «Bajar archivos solos»: el interruptor general (config.toml, `[whatsapp] bajar_archivos`, viene prendido) y el
//!   de cada chat («Como lo general», «Siempre» o «Nunca», `wa_chats.archivos`). Se cambian sin reabrir BuildDesk: el
//!   servicio lee el general en cada vuelta.
//! - «Ver qué ocupa»: cuánto ocupa cada chat en archivos (un archivo que está en varios chats se guarda una vez y se
//!   cuenta una vez, aparte) y «Borrar archivos de este chat», por tipo y por antigüedad.
//! - Borrar quita solo el archivo, y solo si ningún otro mensaje ni correo lo usa. El mensaje y su ficha se quedan con
//!   «Bajar de nuevo» (`wa_adjuntos.borrado`); el texto de un audio ya pasado a texto se queda (está en el mensaje).
//!   La copia semanal a otro disco no se toca: es el respaldo de lo que se borra aquí para liberar espacio.

use serde::{Deserialize, Serialize};

use super::{Datos, R};

fn texto(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

/// Lo que ocupa un chat en archivos que son solo suyos.
#[derive(Debug, Serialize, PartialEq)]
pub struct DeChat {
    pub chat_id: String,
    pub nombre: String,
    pub archivos: i64,
    pub bytes: i64,
}

/// «Ver qué ocupa», por chat: de mayor a menor. Los archivos que están en varios chats van aparte, una vez.
#[derive(Debug, Serialize, PartialEq)]
pub struct PorChat {
    pub chats: Vec<DeChat>,
    pub compartidos_archivos: i64,
    pub compartidos_bytes: i64,
}

pub async fn por_chat(d: &Datos) -> R<PorChat> {
    // Cada archivo (ruta) una vez: en qué chat está y en cuántos.
    let filas: Vec<(String, Option<String>, String, bool, i64, i64)> = sqlx::query_as(
        "WITH f AS (
             SELECT a.ruta, MAX(COALESCE(a.tamano, 0)) AS tamano, MIN(m.chat_id) AS chat,
                    COUNT(DISTINCT m.chat_id) > 1 AS varios
             FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id
             WHERE a.organizacion_id = ? AND a.huella IS NOT NULL GROUP BY a.ruta)
         SELECT f.chat, w.nombre, w.canal_id, f.varios, COUNT(*), SUM(f.tamano)
         FROM f JOIN wa_chats w ON w.id = f.chat GROUP BY f.chat, f.varios",
    )
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    let mut r = PorChat {
        chats: Vec::new(),
        compartidos_archivos: 0,
        compartidos_bytes: 0,
    };
    for (chat_id, nombre, canal_id, varios, archivos, bytes) in filas {
        if varios {
            r.compartidos_archivos += archivos;
            r.compartidos_bytes += bytes;
        } else {
            r.chats.push(DeChat {
                chat_id,
                nombre: nombre
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| canal_id.split('@').next().unwrap_or_default().to_string()),
                archivos,
                bytes,
            });
        }
    }
    r.chats
        .sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.nombre.cmp(&b.nombre)));
    Ok(r)
}

/// Qué archivos de un chat (o, desde la 0.3.9, de una etiqueta) borrar.
#[derive(Debug, Clone, Deserialize)]
pub struct Filtro {
    #[serde(default)]
    pub chat_id: String,
    /// Versión 0.3.9 (n.º 106): en vez de un chat, los chats de WhatsApp de esta etiqueta y de sus subetiquetas
    /// («Borrar lo viejo» de Sistema › Espacio y respaldos). Solo archivos, nunca mensajes.
    #[serde(default)]
    pub etiqueta_id: Option<String>,
    /// «todos», «fotos», «videos», «audios» o «documentos».
    pub tipo: String,
    /// Solo los de mensajes de hace más de estos meses (1, 3 o 6); 0: todos.
    pub meses: u32,
}

/// Lo que se libera (o se liberó): archivos de la carpeta y su tamaño, y en cuántos mensajes.
#[derive(Debug, Serialize, PartialEq, Default)]
pub struct Libera {
    pub archivos: i64,
    pub bytes: i64,
    pub mensajes: i64,
    /// Archivos que no se pudieron borrar (abiertos en otro programa): quedan como estaban.
    pub no_se_pudo: i64,
}

fn tipos(tipo: &str) -> R<&'static [&'static str]> {
    // Los nombres de cada tipo, como llegan del motor, de un chat exportado o del celular (igual que en `espacio`).
    // «todos»: sin filtro (también lo que no es de ningún tipo conocido).
    Ok(match tipo {
        "todos" => &[],
        "fotos" => &["image", "imagen", "foto", "sticker"],
        "videos" => &["video", "gif"],
        "audios" => &["audio", "ptt", "nota_de_voz"],
        "documentos" => &["document", "documento"],
        _ => return Err("tipo de archivo: todos, fotos, videos, audios o documentos".into()),
    })
}

/// Los archivos del filtro que se pueden borrar: id de cada fila y ruta. Solo las rutas que ningún otro mensaje
/// (fuera de lo escogido) ni correo usa.
async fn escoger(
    c: &mut sqlx::SqliteConnection,
    d: &Datos,
    f: &Filtro,
) -> R<Vec<(String, String, i64)>> {
    let tipos = tipos(&f.tipo)?;
    let hasta = if f.meses == 0 {
        "9999".to_string()
    } else {
        let antes = chrono::Utc::now()
            .checked_sub_months(chrono::Months::new(f.meses))
            .ok_or("antigüedad fuera de rango")?;
        antes.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    };
    let por_tipo = if tipos.is_empty() {
        String::new()
    } else {
        let lugares: Vec<String> = (0..tipos.len()).map(|i| format!("?{}", i + 4)).collect();
        format!("AND a.tipo IN ({})", lugares.join(", "))
    };
    // De un chat, o (0.3.9) de los chats de una etiqueta y sus subetiquetas.
    let (de_donde, cual) = match f.etiqueta_id.as_deref().filter(|e| !e.is_empty()) {
        Some(e) => (
            "m.chat_id IN (SELECT t.objeto_id FROM etiquetados_con_madre t
                           WHERE t.organizacion_id = a.organizacion_id AND t.objeto_tipo = 'wa_chat'
                             AND t.etiqueta_id = ?2)",
            e,
        ),
        None if !f.chat_id.is_empty() => ("m.chat_id = ?2", f.chat_id.as_str()),
        None => return Err("falta el chat o la etiqueta".into()),
    };
    let sql = format!(
        "WITH esc AS (
             SELECT a.id, a.ruta, COALESCE(a.tamano, 0) AS tamano FROM wa_adjuntos a
             JOIN wa_mensajes m ON m.id = a.mensaje_id
             WHERE a.organizacion_id = ?1 AND {de_donde} AND a.huella IS NOT NULL AND m.fecha < ?3
               {por_tipo})
         SELECT e.id, e.ruta, e.tamano FROM esc e
         WHERE NOT EXISTS (SELECT 1 FROM wa_adjuntos o WHERE o.ruta = e.ruta AND o.huella IS NOT NULL
                             AND o.id NOT IN (SELECT id FROM esc))
           AND NOT EXISTS (SELECT 1 FROM adjuntos j WHERE j.ruta = e.ruta)
           AND NOT EXISTS (SELECT 1 FROM correos c WHERE c.ruta_eml = e.ruta)"
    );
    let mut q = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(d.org())
        .bind(cual)
        .bind(hasta);
    for t in tipos {
        q = q.bind(*t);
    }
    q.fetch_all(&mut *c).await.map_err(texto)
}

fn sumar(filas: &[(String, String, i64)]) -> Libera {
    let mut rutas = std::collections::BTreeMap::new();
    for (_, ruta, tamano) in filas {
        let t = rutas.entry(ruta.as_str()).or_insert(0);
        *t = (*t).max(*tamano);
    }
    Libera {
        archivos: rutas.len() as i64,
        bytes: rutas.values().sum(),
        mensajes: filas.len() as i64,
        no_se_pudo: 0,
    }
}

/// Cuánto se liberaría (para la confirmación).
pub async fn cuanto_libera(d: &Datos, f: &Filtro) -> R<Libera> {
    let mut c = d.pool.acquire().await.map_err(texto)?;
    Ok(sumar(&escoger(&mut c, d, f).await?))
}

/// Borra los archivos del filtro que nadie más usa; sus mensajes quedan con «Bajar de nuevo».
pub async fn borrar_de_chat(d: &Datos, f: &Filtro) -> R<Libera> {
    // Se marcan primero (con la base tomada, para que el servicio no reuse ese archivo mientras tanto) y se borran
    // después; si un archivo no se puede borrar, sus filas vuelven a como estaban.
    let mut tx = d.pool.begin_with("BEGIN IMMEDIATE").await.map_err(texto)?;
    let filas = escoger(&mut tx, d, f).await?;
    let mut antes = Vec::new();
    let ahora = nucleo::base::ahora();
    for (id, _, _) in &filas {
        let huella: Option<String> =
            sqlx::query_scalar("SELECT huella FROM wa_adjuntos WHERE id = ?")
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(texto)?;
        sqlx::query(
            "UPDATE wa_adjuntos SET huella = NULL, borrado = ?, a_pedido = 1, error = NULL, intentos = 0,
                 proximo = NULL, pedido_a_mano = 0
             WHERE id = ?",
        )
        .bind(&ahora)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(texto)?;
        // Versión 3.8: lo que Claude sacó y resumió de ese archivo se va con él.
        sqlx::query("DELETE FROM claude_archivos WHERE adjunto_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(texto)?;
        antes.push((id.clone(), huella));
    }
    tx.commit().await.map_err(texto)?;
    let mut hecho = sumar(&filas);
    let mut fallidas = std::collections::BTreeSet::new();
    let rutas: std::collections::BTreeSet<&str> =
        filas.iter().map(|(_, r, _)| r.as_str()).collect();
    for ruta in &rutas {
        let Some(archivo) = nucleo::carpeta::dentro(d.carpeta.raiz(), ruta) else {
            continue;
        };
        match std::fs::remove_file(&archivo) {
            Ok(()) => tablero::borrar::quitar_vacias(d.carpeta.raiz(), &archivo),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                tracing::warn!(
                    "No se pudo borrar un archivo de WhatsApp para liberar espacio: {e}"
                );
                fallidas.insert(*ruta);
            }
        }
    }
    // N.º 451 (y 882): la copia semanal NO se toca: es el respaldo de lo que se borra para liberar espacio (WhatsApp
    // puede no volver a dar las fotos viejas). Solo borrar un chat o una cuenta la limpia.
    if !fallidas.is_empty() {
        let mut volver = 0;
        let mut bytes = 0;
        let mut vistas = std::collections::BTreeSet::new();
        for ((id, ruta, tamano), (_, huella)) in filas.iter().zip(&antes) {
            if !fallidas.contains(ruta.as_str()) {
                continue;
            }
            sqlx::query(
                "UPDATE wa_adjuntos SET huella = ?, borrado = NULL, a_pedido = 0 WHERE id = ? AND huella IS NULL",
            )
            .bind(huella)
            .bind(id)
            .execute(&d.pool)
            .await
            .map_err(texto)?;
            volver += 1;
            if vistas.insert(ruta.as_str()) {
                bytes += tamano;
            }
        }
        hecho.mensajes -= volver;
        hecho.archivos -= fallidas.len() as i64;
        hecho.bytes -= bytes;
        hecho.no_se_pudo = fallidas.len() as i64;
    }
    Ok(hecho)
}

/// «Bajar archivos solos» general: se guarda en config.toml (sin reabrir) y lo pendiente se pone al día.
pub async fn poner_bajar_solos(d: &Datos, prendido: bool) -> R<()> {
    let ruta = d.carpeta.config();
    let mut c = nucleo::config::Config::cargar(&ruta).map_err(texto)?;
    c.whatsapp.bajar_archivos = prendido;
    c.guardar(&ruta).map_err(texto)?;
    whatsapp::chats::poner_al_dia_archivos(&d.pool, d.org(), None, prendido)
        .await
        .map_err(texto)
}

/// El «Bajar archivos solos» general como está en config.toml (el de la app puede ser de cuando se abrió).
pub fn bajar_solos(d: &Datos) -> bool {
    nucleo::config::Config::cargar(&d.carpeta.config())
        .map(|c| c.whatsapp.bajar_archivos)
        .unwrap_or(d.config.whatsapp.bajar_archivos)
}

/// «Bajar archivos solos» de un chat: «siempre», «nunca» o vacío («Como lo general»).
pub async fn archivos_de_chat(d: &Datos, chat_id: &str, modo: Option<&str>) -> R<()> {
    let modo = modo.filter(|m| !m.is_empty());
    whatsapp::chats::archivos_de_chat(&d.pool, d.org(), chat_id, modo, bajar_solos(d))
        .await
        .map_err(texto)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    use nucleo::config::Config;

    /// Dos chats; una foto vieja solo del chat A, otra que está en A y en B (reenviada), un audio pasado a texto y
    /// un documento nuevo de A.
    async fn con_archivos(d: &Datos) {
        for (ruta, bytes) in [
            ("whatsapp/medios/a/2026-01/foto.jpg", &b"foto vieja"[..]),
            ("whatsapp/medios/a/2026-01/comun.jpg", b"reenviada"),
            ("whatsapp/medios/a/2026-01/nota.ogg", b"audio"),
            ("whatsapp/medios/a/2026-12/acta.pdf", b"pdf"),
        ] {
            d.carpeta.escribir(ruta, bytes).unwrap();
        }
        d.sql("INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado) VALUES
                ('A', ?1, 'a@g.us', 'Comité de obra', 1, 'trabajo', 'x'),
                ('B', ?1, 'b@g.us', 'Interventoría', 1, 'trabajo', 'x')").await;
        d.sql("INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                    creado, transcripcion, transcripcion_estado) VALUES
                ('m1', ?1, 'A', 'M1', '57', 0, '2026-01-10T10:00:00Z', '', 'image', 'x', NULL, NULL),
                ('m2', ?1, 'A', 'M2', '57', 0, '2026-01-10T10:01:00Z', '', 'image', 'x', NULL, NULL),
                ('m3', ?1, 'B', 'M3', '57', 0, '2026-01-11T10:00:00Z', '', 'image', 'x', NULL, NULL),
                ('m4', ?1, 'A', 'M4', '57', 0, '2026-01-12T10:00:00Z', '', 'audio', 'x', 'Llegó el concreto', 'hecha'),
                ('m5', ?1, 'A', 'M5', '57', 0, '2999-01-01T10:00:00Z', '', 'document', 'x', NULL, NULL)").await;
        d.sql("INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, tamano, ruta, huella) VALUES
                ('a1', ?1, 'm1', 'foto.jpg', 'image', 10, 'whatsapp/medios/a/2026-01/foto.jpg', 'h1'),
                ('a2', ?1, 'm2', 'comun.jpg', 'image', 9, 'whatsapp/medios/a/2026-01/comun.jpg', 'h2'),
                ('a3', ?1, 'm3', 'comun.jpg', 'image', 9, 'whatsapp/medios/a/2026-01/comun.jpg', 'h2'),
                ('a4', ?1, 'm4', 'nota.ogg', 'audio', 5, 'whatsapp/medios/a/2026-01/nota.ogg', 'h4'),
                ('a5', ?1, 'm5', 'acta.pdf', 'document', 3, 'whatsapp/medios/a/2026-12/acta.pdf', 'h5')").await;
    }

    #[tokio::test]
    async fn cada_chat_con_lo_suyo_y_lo_compartido_una_vez() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(tmp.path(), |_| {})
            .await
            .con_config_guardada();
        con_archivos(&d).await;
        let r = por_chat(&d).await.unwrap();
        assert_eq!(
            r.chats,
            [DeChat {
                chat_id: "A".into(),
                nombre: "Comité de obra".into(),
                archivos: 3,
                bytes: 18
            }]
        );
        assert_eq!((r.compartidos_archivos, r.compartidos_bytes), (1, 9));
    }

    #[tokio::test]
    /// N.º 451 y 882: «Borrar archivos» de un chat libera espacio en el PC, pero la copia semanal se queda entera (es
    /// el respaldo de lo borrado; WhatsApp puede no volver a dar las fotos viejas).
    async fn borrar_archivos_de_un_chat_no_toca_la_copia_semanal() {
        let tmp = ::pruebas::carpeta();
        let usb = ::pruebas::carpeta();
        let copia = usb.path().join(nucleo::respaldo::CARPETA_EXTERNA);
        let externa = usb.path().display().to_string();
        let d = Datos::de_prueba(tmp.path(), |c| c.respaldo.copia_externa = externa)
            .await
            .con_config_guardada();
        con_archivos(&d).await;
        for r in [
            "whatsapp/medios/a/2026-01/foto.jpg",
            "whatsapp/medios/a/2026-01/comun.jpg",
        ] {
            std::fs::create_dir_all(copia.join(r).parent().unwrap()).unwrap();
            std::fs::write(copia.join(r), b"copia").unwrap();
        }
        let fotos = Filtro {
            chat_id: "A".into(),
            tipo: "fotos".into(),
            meses: 1,
            etiqueta_id: None,
        };
        borrar_de_chat(&d, &fotos).await.unwrap();
        assert!(
            !d.carpeta
                .raiz()
                .join("whatsapp/medios/a/2026-01/foto.jpg")
                .exists(),
            "en el PC sí se borra"
        );
        for r in [
            "whatsapp/medios/a/2026-01/foto.jpg",
            "whatsapp/medios/a/2026-01/comun.jpg",
        ] {
            assert_eq!(std::fs::read(copia.join(r)).unwrap(), b"copia", "{r}");
        }
        assert!(
            !d.carpeta.respaldos().join("copia-por-quitar.txt").exists(),
            "ni queda anotado para quitarse después"
        );
    }

    #[tokio::test]
    async fn borrar_no_toca_lo_que_otro_usa_y_bajar_de_nuevo_lo_deja_pendiente() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(tmp.path(), |_| {})
            .await
            .con_config_guardada();
        con_archivos(&d).await;
        let raiz = d.carpeta.raiz().to_path_buf();
        // Fotos de hace más de 1 mes del chat A: solo la que no está en B.
        let fotos = Filtro {
            chat_id: "A".into(),
            tipo: "fotos".into(),
            meses: 1,
            etiqueta_id: None,
        };
        d.sql(
            "INSERT INTO claude_archivos (adjunto_id, organizacion_id, resumen) VALUES
                 ('a1', ?1, 'Foto vieja del andén'), ('a2', ?1, 'Foto del andén')",
        )
        .await;
        let antes = cuanto_libera(&d, &fotos).await.unwrap();
        assert_eq!((antes.archivos, antes.bytes, antes.mensajes), (1, 10, 1));
        assert_eq!(borrar_de_chat(&d, &fotos).await.unwrap(), antes);
        // Versión 3.8: lo que Claude leyó y resumió del archivo borrado se va con él; lo del que se queda, no.
        let resumidos: Vec<String> = sqlx::query_scalar("SELECT adjunto_id FROM claude_archivos")
            .fetch_all(&d.pool)
            .await
            .unwrap();
        assert_eq!(resumidos, ["a2"]);
        assert!(!raiz.join("whatsapp/medios/a/2026-01/foto.jpg").exists());
        assert!(
            raiz.join("whatsapp/medios/a/2026-01/comun.jpg").exists(),
            "la que también está en otro chat se queda"
        );
        // El mensaje y su ficha se quedan, sin el archivo y con «Bajar de nuevo»; nada se vuelve a bajar solo aunque
        // el chat sea de trabajo.
        let m = whatsapp::chats::mensajes(&d.pool, "A", None, 50)
            .await
            .unwrap();
        let foto = m.iter().find(|x| x.id == "m1").unwrap();
        assert!(foto.borrado && !foto.bajado && foto.a_pedido, "{foto:?}");
        let cola = || async {
            sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(format!(
                "SELECT x.id FROM ({}) x",
                whatsapp::sincronizar::SQL_COLA
            )))
            .bind(d.org())
            .bind(5)
            .bind("2999-12-31T00:00:00Z")
            .bind(50)
            .bind(true)
            .fetch_all(&d.pool)
            .await
            .unwrap()
        };
        assert!(cola().await.is_empty(), "lo borrado no vuelve solo");
        // «Bajar de nuevo»: queda pendiente otra vez.
        whatsapp::chats::pedir_archivo(&d.pool, d.org(), "a1")
            .await
            .unwrap();
        assert_eq!(cola().await, ["a1"]);
        let m = whatsapp::chats::mensajes(&d.pool, "A", None, 50)
            .await
            .unwrap();
        assert!(!m.iter().find(|x| x.id == "m1").unwrap().borrado);

        // Todo lo de A de cualquier fecha: la compartida sigue sin borrarse; el audio pasado a texto conserva su texto.
        let todo = Filtro {
            chat_id: "A".into(),
            tipo: "todos".into(),
            meses: 0,
            etiqueta_id: None,
        };
        let r = borrar_de_chat(&d, &todo).await.unwrap();
        assert_eq!((r.archivos, r.bytes), (2, 8));
        assert!(raiz.join("whatsapp/medios/a/2026-01/comun.jpg").exists());
        assert!(
            !raiz.join("whatsapp/medios/a/2026-12").exists(),
            "la carpeta vacía del mes se quita"
        );
        let texto: String =
            sqlx::query_scalar("SELECT transcripcion FROM wa_mensajes WHERE id = 'm4'")
                .fetch_one(&d.pool)
                .await
                .unwrap();
        assert_eq!(texto, "Llegó el concreto");
        // Lo que un correo usa tampoco se borra.
        d.sql(
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu', ?1, 'o@x.example', 'imap', 'c', 'x')",
        )
        .await;
        d.sql("INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, ruta_eml, creado)
                 VALUES ('co', ?1, 'cu', 'mid', 'recibidos', 'x.eml', 'x')").await;
        d.sql("INSERT INTO adjuntos (id, organizacion_id, correo_id, nombre, tamano, ruta, huella)
                 VALUES ('j', ?1, 'co', 'comun.jpg', 9, 'whatsapp/medios/a/2026-01/comun.jpg', 'h2')").await;
        d.sql("DELETE FROM wa_adjuntos WHERE id = 'a3'").await;
        let b = Filtro {
            chat_id: "A".into(),
            tipo: "fotos".into(),
            meses: 0,
            etiqueta_id: None,
        };
        assert_eq!(cuanto_libera(&d, &b).await.unwrap().archivos, 0);
        assert!(tipos("otros").is_err());
    }

    /// Versión 0.3.9 (n.º 106): «Borrar lo viejo» de una etiqueta: los archivos de más de N meses de sus chats y de
    /// los de sus subetiquetas, nunca los mensajes, con «Bajar de nuevo»; lo de otra etiqueta y lo que otro chat usa
    /// se quedan.
    #[tokio::test]
    async fn borrar_lo_viejo_de_una_etiqueta_solo_quita_archivos() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(tmp.path(), |_| {})
            .await
            .con_config_guardada();
        con_archivos(&d).await;
        let raiz = d.carpeta.raiz().to_path_buf();
        d.carpeta
            .escribir("whatsapp/medios/c/2026-01/plano.pdf", b"plano viejo")
            .unwrap();
        d.sql("INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado) VALUES
                 ('C', ?1, 'c@g.us', 'Proveedor', 0, 'trabajo', 'x')").await;
        d.sql("INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                     creado) VALUES ('m6', ?1, 'C', 'M6', '57', 0, '2026-01-05T10:00:00Z', 'el plano', 'document', 'x')").await;
        d.sql("INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, tamano, ruta, huella) VALUES
                 ('a6', ?1, 'm6', 'plano.pdf', 'document', 11, 'whatsapp/medios/c/2026-01/plano.pdf', 'h6')").await;
        // «Obra» con el chat A, su subetiqueta «Obra › Planos» con C; «Otra» con B.
        d.sql(
            "INSERT INTO etiquetas (id, organizacion_id, nombre, creada, madre_id) VALUES
                 ('obra', ?1, 'Obra', 'x', NULL), ('planos', ?1, 'Planos', 'x', 'obra'),
                 ('otra', ?1, 'Otra', 'x', NULL)",
        )
        .await;
        d.sql("INSERT INTO etiquetados (etiqueta_id, organizacion_id, objeto_tipo, objeto_id, origen, creado) VALUES
                 ('obra', ?1, 'wa_chat', 'A', 'manual', 'x'), ('planos', ?1, 'wa_chat', 'C', 'manual', 'x'),
                 ('otra', ?1, 'wa_chat', 'B', 'manual', 'x')").await;
        let viejo = |etiqueta: &str| Filtro {
            chat_id: String::new(),
            etiqueta_id: Some(etiqueta.into()),
            tipo: "todos".into(),
            meses: 3,
        };
        // De «Obra»: la foto y el audio viejos de A y el plano de C; no la foto reenviada (está en B) ni el acta
        // nueva.
        let antes = cuanto_libera(&d, &viejo("obra")).await.unwrap();
        assert_eq!((antes.archivos, antes.bytes, antes.mensajes), (3, 26, 3));
        let mensajes = || async {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM wa_mensajes")
                .fetch_one(&d.pool)
                .await
                .unwrap()
        };
        let cuantos = mensajes().await;
        assert_eq!(borrar_de_chat(&d, &viejo("obra")).await.unwrap(), antes);
        assert_eq!(mensajes().await, cuantos, "los mensajes nunca se borran");
        for (ruta, queda) in [
            ("whatsapp/medios/a/2026-01/foto.jpg", false),
            ("whatsapp/medios/a/2026-01/nota.ogg", false),
            ("whatsapp/medios/c/2026-01/plano.pdf", false),
            ("whatsapp/medios/a/2026-01/comun.jpg", true),
            ("whatsapp/medios/a/2026-12/acta.pdf", true),
        ] {
            assert_eq!(raiz.join(ruta).exists(), queda, "{ruta}");
        }
        let m = whatsapp::chats::mensajes(&d.pool, "C", None, 50)
            .await
            .unwrap();
        assert!(m[0].borrado && m[0].a_pedido, "con «Bajar de nuevo»");
        // Ya no queda nada viejo; la otra etiqueta no se tocó; sin chat ni etiqueta, error.
        assert_eq!(cuanto_libera(&d, &viejo("obra")).await.unwrap().archivos, 0);
        assert!(raiz.join("whatsapp/medios/a/2026-01/comun.jpg").exists());
        assert_eq!(
            cuanto_libera(&d, &viejo("no-existe"))
                .await
                .unwrap()
                .archivos,
            0
        );
        let mut nada = viejo("obra");
        nada.etiqueta_id = None;
        assert!(cuanto_libera(&d, &nada).await.is_err());
    }

    #[tokio::test]
    async fn el_interruptor_general_y_el_de_cada_chat() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(tmp.path(), |_| {})
            .await
            .con_config_guardada();
        assert!(bajar_solos(&d), "viene prendido");
        d.sql("INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, marca, creado) VALUES
                 ('T', ?1, 't@g.us', 1, 'trabajo', 'x'), ('P', ?1, 'p@g.us', 1, 'sin_decidir', 'x')").await;
        d.sql("INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                     creado) VALUES
                 ('mt', ?1, 'T', 'MT', '57', 0, '2026-12-01T10:00:00Z', '', 'image', 'x'),
                 ('mp', ?1, 'P', 'MP', '57', 0, '2026-12-01T10:00:00Z', '', 'image', 'x')").await;
        d.sql("INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, ruta, intentos, a_pedido)
                 VALUES ('at', ?1, 'mt', 'f.jpg', 'image', 'whatsapp/medios/t/f.jpg', 0, 0),
                        ('ap', ?1, 'mp', 'g.jpg', 'image', 'whatsapp/medios/p/g.jpg', 0, 1)").await;
        let cola = |general: bool| {
            let d = d.clone();
            async move {
                sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(format!(
                    "SELECT x.id FROM ({}) x ORDER BY x.id",
                    whatsapp::sincronizar::SQL_COLA
                )))
                .bind(d.org())
                .bind(5)
                .bind("2999-12-31T00:00:00Z")
                .bind(50)
                .bind(general)
                .fetch_all(&d.pool)
                .await
                .unwrap()
            }
        };
        assert_eq!(cola(true).await, ["at"], "solo el chat de trabajo");
        // Apagado el general: nada se baja solo, y lo pendiente queda con «Bajar».
        poner_bajar_solos(&d, false).await.unwrap();
        assert!(!bajar_solos(&d));
        assert!(
            !Config::cargar(&d.carpeta.config())
                .unwrap()
                .whatsapp
                .bajar_archivos
        );
        assert!(cola(false).await.is_empty());
        let a_pedido = |id: &'static str| {
            let d = d.clone();
            async move {
                sqlx::query_scalar::<_, bool>("SELECT a_pedido FROM wa_adjuntos WHERE id = ?")
                    .bind(id)
                    .fetch_one(&d.pool)
                    .await
                    .unwrap()
            }
        };
        assert!(a_pedido("at").await);
        // «Siempre» en el chat que no es de trabajo: se baja aunque el general esté apagado.
        archivos_de_chat(&d, "P", Some("siempre")).await.unwrap();
        assert_eq!(cola(false).await, ["ap"]);
        assert!(!a_pedido("ap").await);
        // «Nunca» en el de trabajo con el general prendido: no se baja.
        poner_bajar_solos(&d, true).await.unwrap();
        archivos_de_chat(&d, "T", Some("nunca")).await.unwrap();
        assert_eq!(cola(true).await, ["ap"]);
        // «Como lo general» otra vez.
        archivos_de_chat(&d, "T", Some("")).await.unwrap();
        assert_eq!(cola(true).await, ["ap", "at"]);
        assert!(archivos_de_chat(&d, "T", Some("a veces")).await.is_err());
        let chats = whatsapp::chats::lista(&d.pool, d.org(), None, None)
            .await
            .unwrap();
        let p = chats.iter().find(|c| c.id == "P").unwrap();
        assert_eq!(p.archivos.as_deref(), Some("siempre"));
        // N.º 478: cambiar el general no deshace un «Bajar» pedido a mano ni toca un chat con su propio ajuste.
        archivos_de_chat(&d, "P", Some("")).await.unwrap();
        assert!(a_pedido("ap").await);
        whatsapp::chats::pedir_archivo(&d.pool, d.org(), "ap")
            .await
            .unwrap();
        archivos_de_chat(&d, "T", Some("siempre")).await.unwrap();
        poner_bajar_solos(&d, false).await.unwrap();
        assert!(!a_pedido("ap").await, "lo pidió a mano");
        assert!(!a_pedido("at").await, "su chat dice «Siempre»");
        assert_eq!(cola(false).await, ["ap", "at"]);
        poner_bajar_solos(&d, true).await.unwrap();
        archivos_de_chat(&d, "P", Some("nunca")).await.unwrap();
        assert!(
            !a_pedido("ap").await,
            "tampoco lo deshace el ajuste del chat"
        );
    }
}
