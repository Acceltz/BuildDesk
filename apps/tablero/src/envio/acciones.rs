//! Paso 4.6e, segunda parte: mandar stickers, editar y borrar «para todos» lo propio y reaccionar, del usuario y de
//! Claude por una regla. Todo detrás del mismo interruptor (APAGADO) y anotado en la auditoría; lo que sale queda en
//! la base como lo que llega (`wa_cambios`: editado, eliminado, reacción), así la pantalla y Claude lo ven igual.
//! Claude solo manda los stickers que el usuario dejó en la regla y solo corrige lo que él mismo mandó por ella.

use chrono::DateTime;
use sha2::{Digest, Sha256};
use whatsapp::ediciones::{self, Cambio, Tipo};
use whatsapp::motor::salida::{Forma, Salida, Salio};

use super::*;

/// WhatsApp deja editar lo propio hasta 15 minutos después de mandarlo...
pub const MINUTOS_EDITAR: i64 = 15;
/// ...y borrarlo para todos hasta 2 días después.
pub const DIAS_BORRAR: i64 = 2;
/// Las reacciones que se pueden mandar («» quita la que se puso).
pub const EMOJIS: [&str; 6] = ["👍", "❤️", "😂", "😮", "🙏", "✅"];
/// Un sticker de WhatsApp pesa poco; más que esto no es un sticker.
const STICKER_MAXIMO: usize = 1024 * 1024;

/// El mensaje al que se le hace algo, como lo conoce WhatsApp.
#[derive(Debug, sqlx::FromRow)]
struct Objetivo {
    jid: String,
    canal_id: String,
    mio: bool,
    remitente: String,
    fecha: String,
    tipo: String,
    texto: String,
    eliminado: bool,
}

/// Por el id del Tablero (lo que toca el usuario en la pantalla).
async fn objetivo_de_pantalla(pool: &SqlitePool, org: &str, mensaje_id: &str) -> Result<Objetivo> {
    let (jid, canal_id): (String, String) = sqlx::query_as(
        "SELECT w.canal_id, m.canal_id FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id
         WHERE m.organizacion_id = ? AND m.id = ?",
    )
    .bind(org)
    .bind(mensaje_id)
    .fetch_optional(pool)
    .await?
    .context("ese mensaje ya no está guardado")?;
    objetivo(pool, org, &jid, &canal_id).await
}

/// Por el chat y el id en WhatsApp: lo guardado en el chat o, si todavía no ha pasado, lo del buzón del motor.
async fn objetivo(pool: &SqlitePool, org: &str, jid: &str, canal_id: &str) -> Result<Objetivo> {
    // Borrado: marcado en el mensaje o con un aviso que todavía no se aplica.
    let o: Objetivo = sqlx::query_as(
        "SELECT ?2 AS jid, ?3 AS canal_id, mio, remitente, fecha, tipo, texto,
                eliminado OR EXISTS (SELECT 1 FROM wa_cambios c WHERE c.organizacion_id = ?1 AND c.chat_canal_id = ?2
                                     AND c.mensaje = ?3 AND c.tipo = 'eliminado' AND c.estado <> 'ignorado')
                    AS eliminado
         FROM (SELECT m.mio, m.remitente, m.fecha, m.tipo, m.texto, m.eliminado IS NOT NULL AS eliminado, 1 AS o
               FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id
               WHERE w.organizacion_id = ?1 AND w.canal_id = ?2 AND m.canal_id = ?3
               UNION ALL
               SELECT mio, remitente, fecha, COALESCE(medio_tipo, 'texto'), COALESCE(texto, ''), 0, 2
               FROM wa_motor_mensajes WHERE organizacion_id = ?1 AND chat_jid = ?2 AND id = ?3)
         ORDER BY o LIMIT 1",
    )
    .bind(org)
    .bind(jid)
    .bind(canal_id)
    .fetch_optional(pool)
    .await?
    .context("ese mensaje ya no está guardado")?;
    // Lo que vino de una exportación o de la copia del celular no siempre tiene el id de WhatsApp.
    if o.canal_id.contains(':') || jid.starts_with(whatsapp::importar::CHAT_IMPORTADO) {
        bail!("Ese mensaje vino de un chat exportado: WhatsApp no lo reconoce para cambiarlo.");
    }
    Ok(o)
}

/// Si pasó menos de `limite` desde `fecha`.
fn dentro_de(fecha: &str, limite: Duration) -> bool {
    DateTime::parse_from_rfc3339(fecha).is_ok_and(|f| Utc::now() - f.to_utc() <= limite)
}

fn puede_editar(o: &Objetivo) -> Result<()> {
    if !o.mio {
        bail!("Solo se puede editar lo que usted mandó.");
    }
    if o.eliminado {
        bail!("Ese mensaje ya se borró para todos.");
    }
    if o.tipo != "texto" {
        bail!("Solo se pueden editar mensajes de texto.");
    }
    if !dentro_de(&o.fecha, Duration::minutes(MINUTOS_EDITAR)) {
        bail!(
            "WhatsApp solo deja editar un mensaje hasta {MINUTOS_EDITAR} minutos después de mandarlo."
        );
    }
    Ok(())
}

/// El porqué de [`puede_editar`] en pocas palabras fijas, para la auditoría.
fn por_que_no_edita(o: &Objetivo) -> &'static str {
    if !o.mio {
        "no es suyo"
    } else if o.eliminado {
        "ya se borró"
    } else if o.tipo != "texto" {
        "no es texto"
    } else {
        "pasaron 15 min"
    }
}

fn texto_nuevo<'a>(o: &Objetivo, texto: &'a str) -> Result<&'a str> {
    let texto = texto.trim();
    if texto.is_empty() {
        bail!("El texto nuevo está vacío (para quitarlo, bórrelo para todos).");
    }
    if texto.chars().count() > LARGO_MAXIMO {
        bail!("El mensaje es muy largo (hasta {LARGO_MAXIMO} letras).");
    }
    if texto == o.texto.trim() {
        bail!("El texto nuevo es igual al que ya tiene.");
    }
    Ok(texto)
}

fn listo_para_salir(config: &Config) -> Result<()> {
    permitido(config)?;
    if !config.whatsapp.motor {
        bail!(
            "Para enviar, WhatsApp debe ir por el motor propio del Tablero (Configuración → WhatsApp)."
        );
    }
    Ok(())
}

/// Lo que salió, a `wa_cambios` como si hubiera llegado (y aplicado ya): el chat lo muestra igual que lo que llega.
async fn como_lo_que_llega(
    pool: &SqlitePool,
    org: &str,
    o: &Objetivo,
    s: &Salio,
    tipo: Tipo,
    texto: &str,
) {
    let c = Cambio {
        chat: o.jid.clone(),
        id: s.id.clone(),
        mensaje: o.canal_id.clone(),
        tipo,
        texto: texto.to_string(),
        autor: s.numero.clone(),
        autor_alterno: None,
        mio: true,
        fecha: Utc::now(),
    };
    let r = match ediciones::anotar(pool, org, Some(&s.numero), &[c]).await {
        Ok(()) => ediciones::aplicar(pool, org).await,
        Err(e) => Err(e),
    };
    // Ya salió: si anotarlo falla, igual salió (la próxima revisión lo aplica si quedó anotado).
    if let Err(e) = r {
        warn!(
            "Salió un {}, pero no se pudo anotar en el chat: {e}",
            tipo.nombre()
        );
    }
}

/// Un .webp: empieza con «RIFF....WEBP».
fn es_webp(b: &[u8]) -> bool {
    b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP"
}

fn huella(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

// ---------------------------------------------------------------- lo que hace el usuario

/// Manda un sticker (.webp) a un chat, por su número (en un grupo con varios, `desde`).
pub async fn sticker<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    org: &str,
    salida: &S,
    chat_id: &str,
    webp: &[u8],
    desde: Option<&str>,
) -> Result<()> {
    listo_para_salir(config)?;
    if !es_webp(webp) || webp.len() > STICKER_MAXIMO {
        bail!("Eso no es un sticker (.webp de hasta 1 MB).");
    }
    let (jid, _) = chat(pool, org, chat_id).await?;
    salida.sticker(&jid, webp, desde).await?;
    anotar(
        pool,
        org,
        "usuario",
        "sticker_enviado",
        &format!("{chat_id} {}", huella(webp)),
    )
    .await;
    Ok(())
}

/// Manda un «GIF» (video corto en bucle, con su sonido si lo tiene) a un chat.
#[allow(clippy::too_many_arguments)]
pub async fn gif<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    org: &str,
    salida: &S,
    chat_id: &str,
    mp4: &[u8],
    forma: Forma,
    desde: Option<&str>,
) -> Result<()> {
    listo_para_salir(config)?;
    if mp4.is_empty() || mp4.len() > crate::stickers::GIF_MAXIMO {
        bail!("El GIF está vacío o es muy pesado (hasta 16 MB).");
    }
    let (jid, _) = chat(pool, org, chat_id).await?;
    salida.gif(&jid, mp4, forma, desde).await?;
    anotar(
        pool,
        org,
        "usuario",
        "gif_enviado",
        &format!("{chat_id} {}", huella(mp4)),
    )
    .await;
    Ok(())
}

/// Edita un mensaje de texto que mandó el usuario (hasta 15 minutos después).
pub async fn editar<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    org: &str,
    salida: &S,
    mensaje_id: &str,
    texto: &str,
) -> Result<()> {
    listo_para_salir(config)?;
    let o = objetivo_de_pantalla(pool, org, mensaje_id).await?;
    puede_editar(&o)?;
    let texto = texto_nuevo(&o, texto)?;
    let s = salida
        .editar(&o.jid, &o.canal_id, texto, &o.remitente)
        .await?;
    como_lo_que_llega(pool, org, &o, &s, Tipo::Editado, texto).await;
    anotar(pool, org, "usuario", "mensaje_editado", mensaje_id).await;
    Ok(())
}

/// Borra para todos un mensaje que mandó el usuario (hasta 2 días después). En el Tablero se conserva marcado.
pub async fn borrar<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    org: &str,
    salida: &S,
    mensaje_id: &str,
) -> Result<()> {
    listo_para_salir(config)?;
    let o = objetivo_de_pantalla(pool, org, mensaje_id).await?;
    if !o.mio {
        bail!("Solo se puede borrar para todos lo que usted mandó.");
    }
    if o.eliminado {
        bail!("Ese mensaje ya se borró para todos.");
    }
    if !dentro_de(&o.fecha, Duration::days(DIAS_BORRAR)) {
        bail!("WhatsApp solo deja borrar para todos hasta {DIAS_BORRAR} días después de mandarlo.");
    }
    let s = salida.borrar(&o.jid, &o.canal_id, &o.remitente).await?;
    como_lo_que_llega(pool, org, &o, &s, Tipo::Eliminado, "").await;
    anotar(
        pool,
        org,
        "usuario",
        "mensaje_borrado_para_todos",
        mensaje_id,
    )
    .await;
    Ok(())
}

/// Reacciona a un mensaje (de cualquiera) con uno de [`EMOJIS`]; vacío quita la reacción.
pub async fn reaccionar<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    org: &str,
    salida: &S,
    mensaje_id: &str,
    emoji: &str,
    desde: Option<&str>,
) -> Result<()> {
    listo_para_salir(config)?;
    if !emoji.is_empty() && !EMOJIS.contains(&emoji) {
        bail!("Esa reacción no está en la lista.");
    }
    let o = objetivo_de_pantalla(pool, org, mensaje_id).await?;
    if o.eliminado {
        bail!("Ese mensaje se borró para todos.");
    }
    let s = salida
        .reaccionar(&o.jid, &o.canal_id, o.mio, emoji, desde)
        .await?;
    como_lo_que_llega(pool, org, &o, &s, Tipo::Reaccion, emoji).await;
    anotar(pool, org, "usuario", "reaccion_enviada", mensaje_id).await;
    Ok(())
}

// ---------------------------------------------------------------- lo que hace Claude por una regla

/// El sticker que Claude escogió por su nombre, solo si el usuario lo dejó en la regla de ese chat.
pub async fn sticker_permitido(
    pool: &SqlitePool,
    org: &str,
    jid: &str,
    nombre: &str,
) -> Result<Vec<u8>> {
    let fila: Option<(String, Vec<u8>)> = sqlx::query_as(
        "SELECT huella, archivo FROM wa_reglas_stickers
         WHERE organizacion_id = ? AND chat_jid = ? AND LOWER(nombre) = LOWER(?)",
    )
    .bind(org)
    .bind(jid)
    .bind(nombre.trim())
    .fetch_optional(pool)
    .await?;
    match fila {
        Some((h, archivo)) if huella(&archivo) == h => Ok(archivo),
        Some(_) => bail!("el sticker «{nombre}» quedó dañado en la base"),
        None => bail!("el sticker «{nombre}» no está entre los que usted permitió en esta regla"),
    }
}

/// Manda un sticker de los permitidos en la regla del chat.
pub async fn sticker_por_regla<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    salida: &S,
    jid: &str,
    nombre: &str,
) -> Result<Salio> {
    listo_para_salir(config)?;
    let org = config.organizacion.id.as_str();
    let webp = match sticker_permitido(pool, org, jid, nombre).await {
        Ok(w) => w,
        Err(e) => {
            anotar(
                pool,
                org,
                "claude",
                "rechazado_por_envio",
                &format!("{jid} sticker no permitido"),
            )
            .await;
            return Err(e);
        }
    };
    let s = salida.sticker(jid, &webp, None).await?;
    anotar(
        pool,
        org,
        "claude",
        "sticker_por_regla",
        &format!("{jid} {}", s.id),
    )
    .await;
    Ok(s)
}

/// Claude corrige un mensaje que él mismo mandó por la regla de ese chat, dentro de los 15 minutos. Nunca lo que
/// escribió el usuario ni lo de otros. La auditoría (que no se borra) guarda solo el chat y el id del mensaje, nunca
/// el texto: lo de antes y lo de ahora queda en `wa_cambios` y `wa_claude_respuestas`, que se borran con el chat.
/// Devuelve lo que salió.
pub async fn corregir_por_regla<S: Salida>(
    pool: &SqlitePool,
    config: &Config,
    salida: &S,
    jid: &str,
    canal_id: &str,
    texto: &str,
) -> Result<Salio> {
    listo_para_salir(config)?;
    let org = config.organizacion.id.as_str();
    // Cada rechazo con su tipo fijo: a la auditoría no va nada que haya escrito Claude (ni el id que dio).
    let revisar = async {
        let suyo: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM wa_claude_respuestas
                            WHERE organizacion_id = ? AND chat_jid = ? AND mensaje = ? AND decision = 'enviada')",
        )
        .bind(org)
        .bind(jid)
        .bind(canal_id)
        .fetch_one(pool)
        .await
        .map_err(|e| ("no se pudo revisar", e.into()))?;
        if !suyo {
            return Err((
                "no es suyo",
                anyhow::anyhow!("Claude solo puede corregir lo que él mismo mandó por esta regla"),
            ));
        }
        let o = objetivo(pool, org, jid, canal_id)
            .await
            .map_err(|e| ("no se encontró", e))?;
        puede_editar(&o).map_err(|e| (por_que_no_edita(&o), e))?;
        let nuevo = texto_nuevo(&o, texto)
            .map_err(|e| ("texto nuevo no sirve", e))?
            .to_string();
        Ok::<_, (&str, anyhow::Error)>((o, nuevo))
    };
    let (o, nuevo) = match revisar.await {
        Ok(x) => x,
        Err((tipo, e)) => {
            anotar(
                pool,
                org,
                "claude",
                "rechazado_por_envio",
                &format!("{jid} corregir: {tipo}"),
            )
            .await;
            return Err(e);
        }
    };
    let s = salida.editar(jid, canal_id, &nuevo, &o.remitente).await?;
    como_lo_que_llega(pool, org, &o, &s, Tipo::Editado, &nuevo).await;
    anotar(
        pool,
        org,
        "claude",
        "correccion_por_regla",
        &format!("{jid} {canal_id}"),
    )
    .await;
    Ok(s)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use whatsapp::motor::salida::{Hecho, Mentira};

    const CHAT: &str = "573000000001@s.whatsapp.net";
    const PROPIO: &str = "573000000099";

    fn hace_min(m: i64) -> String {
        (Utc::now() - Duration::minutes(m)).to_rfc3339_opts(SecondsFormat::Secs, true)
    }

    /// Un chat de trabajo con mensajes propios de hace 14 y 16 minutos, de hace un día y de hace 2 días y 1 minuto,
    /// y uno de la otra persona. El envío se prende solo en esta copia de la configuración (canal de mentira).
    async fn base(prendido: bool) -> (tempfile::TempDir, SqlitePool, Config) {
        let tmp = tempfile::tempdir().unwrap();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let mut config = Config::de_fabrica();
        config.envio.prendido = prendido;
        config.whatsapp.motor = true;
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        let org = config.organizacion.id.clone();
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
             VALUES ('c1', ?, ?, 'Residente', 0, 'trabajo', 'x')",
        )
        .bind(&org)
        .bind(CHAT)
        .execute(&pool)
        .await
        .unwrap();
        for (id, mio, min, texto) in [
            ("m14", true, 14, "Fundimos el lunes"),
            ("m16", true, 16, "Mañana a las 7"),
            ("d1", true, 24 * 60, "Le mando el acta"),
            ("d2", true, 2 * 24 * 60 + 1, "Va la cotización"),
            ("otro", false, 1, "¿Cómo va el acta?"),
            ("cl", true, 5, "El acta va el viernes."),
        ] {
            sqlx::query(
                "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                     creado) VALUES (?, ?, 'c1', ?, ?, ?, ?, ?, 'texto', 'x')",
            )
            .bind(id)
            .bind(&org)
            .bind(format!("W{id}"))
            .bind(if mio { PROPIO } else { "573000000001" })
            .bind(mio)
            .bind(hace_min(min))
            .bind(texto)
            .execute(&pool)
            .await
            .unwrap();
        }
        (tmp, pool, config)
    }

    async fn auditoria(pool: &SqlitePool) -> Vec<(String, String, String)> {
        sqlx::query_as(
            "SELECT actor, accion, COALESCE(detalle, '') FROM auditoria ORDER BY fecha, rowid",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    async fn mensaje(pool: &SqlitePool, id: &str) -> (String, Option<String>, Option<String>) {
        sqlx::query_as("SELECT texto, editado, eliminado FROM wa_mensajes WHERE id = ?")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    fn webp_inventado() -> Vec<u8> {
        let mut b = b"RIFF\x10\0\0\0WEBPVP8L".to_vec();
        b.extend([7; 20]);
        b
    }

    #[tokio::test]
    async fn con_el_envio_apagado_nada_sale() {
        let (_tmp, pool, config) = base(false).await;
        let org = config.organizacion.id.clone();
        let s = Mentira::default();
        let errores = [
            sticker(&pool, &config, &org, &s, "c1", &webp_inventado(), None).await,
            gif(
                &pool,
                &config,
                &org,
                &s,
                "c1",
                b"mp4",
                Forma::default(),
                None,
            )
            .await,
            editar(&pool, &config, &org, &s, "m14", "Fundimos el martes").await,
            borrar(&pool, &config, &org, &s, "d1").await,
            reaccionar(&pool, &config, &org, &s, "otro", "👍", None).await,
            sticker_por_regla(&pool, &config, &s, CHAT, "gracias")
                .await
                .map(|_| ()),
            corregir_por_regla(&pool, &config, &s, CHAT, "Wcl", "El acta va el jueves.")
                .await
                .map(|_| ()),
        ];
        for e in errores {
            let e = e.unwrap_err().to_string();
            assert!(
                e.contains("apagado") && e.contains("Configuración → Envío"),
                "{e}"
            );
        }
        assert!(s.hechos().is_empty(), "nada salió");
        assert!(auditoria(&pool).await.is_empty());
        assert_eq!(mensaje(&pool, "m14").await.0, "Fundimos el lunes");
    }

    #[tokio::test]
    async fn el_usuario_edita_hasta_15_minutos_borra_hasta_2_dias_y_reacciona() {
        let (_tmp, pool, config) = base(true).await;
        let org = config.organizacion.id.clone();
        let s = Mentira::default();

        // Editar: a los 14 minutos sí, a los 16 no; lo de otros nunca.
        editar(&pool, &config, &org, &s, "m14", " Fundimos el martes ")
            .await
            .unwrap();
        let e = editar(&pool, &config, &org, &s, "m16", "Mañana a las 8")
            .await
            .unwrap_err();
        assert!(e.to_string().contains("15 minutos"), "{e}");
        let e = editar(&pool, &config, &org, &s, "otro", "x")
            .await
            .unwrap_err();
        assert!(e.to_string().contains("usted mandó"), "{e}");
        assert!(
            editar(&pool, &config, &org, &s, "m14", "Fundimos el martes")
                .await
                .is_err(),
            "igual al que ya tiene"
        );
        // Queda como lo que llega: el texto nuevo, con «editado» y el de antes guardado.
        let (texto, editado, _) = mensaje(&pool, "m14").await;
        assert_eq!(texto, "Fundimos el martes");
        assert!(editado.is_some());
        let versiones = ediciones::versiones(&pool, &org, "m14").await.unwrap();
        assert_eq!(versiones[0].texto, "Fundimos el lunes");

        // Borrar para todos: a 1 día sí, a 2 días y 1 minuto no; lo de otros nunca.
        borrar(&pool, &config, &org, &s, "d1").await.unwrap();
        let e = borrar(&pool, &config, &org, &s, "d2").await.unwrap_err();
        assert!(e.to_string().contains("2 días"), "{e}");
        assert!(borrar(&pool, &config, &org, &s, "otro").await.is_err());
        let (texto, _, eliminado) = mensaje(&pool, "d1").await;
        assert!(eliminado.is_some());
        assert_eq!(texto, "Le mando el acta", "lo borrado se conserva");
        assert!(
            borrar(&pool, &config, &org, &s, "d1").await.is_err(),
            "ya se borró"
        );
        assert!(
            editar(&pool, &config, &org, &s, "d1", "otra cosa")
                .await
                .is_err(),
            "ni se edita"
        );

        // Reaccionar: a lo de otro, con uno de la lista; queda en el chat como las reacciones que llegan.
        reaccionar(&pool, &config, &org, &s, "otro", "👍", None)
            .await
            .unwrap();
        assert!(
            reaccionar(&pool, &config, &org, &s, "otro", "💣", None)
                .await
                .is_err()
        );
        assert!(
            reaccionar(&pool, &config, &org, &s, "d1", "👍", None)
                .await
                .is_err()
        );
        let lista = whatsapp::chats::mensajes(&pool, "c1", None, 50)
            .await
            .unwrap();
        let otro = lista.iter().find(|m| m.id == "otro").unwrap();
        assert_eq!(otro.reacciones.as_deref(), Some("👍"));

        // El sticker sale con el archivo tal cual; lo que no es .webp no sale.
        sticker(&pool, &config, &org, &s, "c1", &webp_inventado(), None)
            .await
            .unwrap();
        assert!(
            sticker(&pool, &config, &org, &s, "c1", b"no es webp", None)
                .await
                .is_err()
        );
        let forma = Forma {
            ancho: 480,
            alto: 270,
            segundos: 3,
        };
        gif(&pool, &config, &org, &s, "c1", b"un mp4", forma, None)
            .await
            .unwrap();

        assert_eq!(
            s.hechos(),
            [
                Hecho::Editar {
                    chat: CHAT.into(),
                    mensaje: "Wm14".into(),
                    texto: "Fundimos el martes".into()
                },
                Hecho::Borrar {
                    chat: CHAT.into(),
                    mensaje: "Wd1".into()
                },
                Hecho::Reaccion {
                    chat: CHAT.into(),
                    mensaje: "Wotro".into(),
                    emoji: "👍".into()
                },
                Hecho::Sticker {
                    chat: CHAT.into(),
                    webp: webp_inventado()
                },
                Hecho::Gif {
                    chat: CHAT.into(),
                    mp4: b"un mp4".to_vec(),
                    forma
                },
            ]
        );
        let acciones: Vec<String> = auditoria(&pool).await.into_iter().map(|a| a.1).collect();
        assert_eq!(
            acciones,
            [
                "mensaje_editado",
                "mensaje_borrado_para_todos",
                "reaccion_enviada",
                "sticker_enviado",
                "gif_enviado"
            ]
        );
    }

    #[tokio::test]
    async fn claude_solo_corrige_lo_suyo_y_solo_manda_stickers_permitidos() {
        let (_tmp, pool, config) = base(true).await;
        let org = config.organizacion.id.clone();
        let s = Mentira::default();
        // «cl» lo mandó Claude por la regla; «m14» lo escribió el usuario; «otro», la otra persona.
        sqlx::query(
            "INSERT INTO wa_claude_respuestas (id, organizacion_id, chat_jid, decision, texto, motivo, fecha, mensaje)
             VALUES ('r1', ?, ?, 'enviada', 'El acta va el viernes.', '', 'x', 'Wcl')",
        )
        .bind(&org)
        .bind(CHAT)
        .execute(&pool)
        .await
        .unwrap();
        for id in ["Wm14", "Wotro", "Wm16"] {
            let e = corregir_por_regla(&pool, &config, &s, CHAT, id, "Otra cosa")
                .await
                .unwrap_err();
            assert!(e.to_string().contains("él mismo mandó"), "{id}: {e}");
        }
        corregir_por_regla(&pool, &config, &s, CHAT, "Wcl", "El acta va el jueves.")
            .await
            .unwrap();
        assert_eq!(mensaje(&pool, "cl").await.0, "El acta va el jueves.");
        // Pasados los 15 minutos ya no.
        sqlx::query("UPDATE wa_mensajes SET fecha = ? WHERE id = 'cl'")
            .bind(hace_min(16))
            .execute(&pool)
            .await
            .unwrap();
        let e = corregir_por_regla(&pool, &config, &s, CHAT, "Wcl", "El acta va el lunes.")
            .await
            .unwrap_err();
        assert!(e.to_string().contains("15 minutos"), "{e}");

        // Stickers: solo los que el usuario dejó en la regla, con su archivo tal cual.
        let e = sticker_por_regla(&pool, &config, &s, CHAT, "gracias")
            .await
            .unwrap_err();
        assert!(
            e.to_string()
                .contains("no está entre los que usted permitió"),
            "{e}"
        );
        let w = webp_inventado();
        sqlx::query(
            "INSERT INTO wa_reglas_stickers (organizacion_id, chat_jid, nombre, huella, archivo, creado)
             VALUES (?, ?, 'Gracias', ?, ?, 'x')",
        )
        .bind(&org)
        .bind(CHAT)
        .bind(huella(&w))
        .bind(&w)
        .execute(&pool)
        .await
        .unwrap();
        sticker_por_regla(&pool, &config, &s, CHAT, " gracias ")
            .await
            .unwrap();
        assert!(
            sticker_por_regla(&pool, &config, &s, "573000000002@s.whatsapp.net", "gracias")
                .await
                .is_err(),
            "de otro chat no"
        );

        assert_eq!(
            s.hechos(),
            [
                Hecho::Editar {
                    chat: CHAT.into(),
                    mensaje: "Wcl".into(),
                    texto: "El acta va el jueves.".into()
                },
                Hecho::Sticker {
                    chat: CHAT.into(),
                    webp: w
                },
            ],
            "nada de lo rechazado salió"
        );
        let a = auditoria(&pool).await;
        assert_eq!(a.iter().filter(|x| x.1 == "rechazado_por_envio").count(), 6);
        assert!(a.iter().all(|x| x.0 == "claude"));
        let correccion = a.iter().find(|x| x.1 == "correccion_por_regla").unwrap();
        assert_eq!(correccion.2, format!("{CHAT} Wcl"));
        // La auditoría no se borra nunca: no lleva texto de mensajes ni nada que haya escrito Claude (el nombre del
        // sticker o el id que dio). Lo de antes y lo de ahora queda en wa_cambios, que se borra con el chat.
        for x in &a {
            for prohibido in [
                "acta",
                "Otra cosa",
                "gracias",
                "Wm14",
                "Wotro",
                "Wm16",
                "antes",
            ] {
                assert!(!x.2.contains(prohibido), "{}: {}", x.1, x.2);
            }
        }
        let rechazos: Vec<&str> = a
            .iter()
            .filter(|x| x.1 == "rechazado_por_envio")
            .map(|x| x.2.as_str())
            .collect();
        assert_eq!(
            rechazos
                .iter()
                .filter(|d| d.ends_with("corregir: no es suyo"))
                .count(),
            3
        );
        assert!(
            rechazos
                .iter()
                .any(|d| d.ends_with("corregir: pasaron 15 min"))
        );
        assert!(rechazos.iter().any(|d| d.ends_with("sticker no permitido")));
        assert!(a.iter().any(|x| x.1 == "sticker_por_regla"));
    }
}
