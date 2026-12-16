//! `tablero whatsapp …`. Marcar y revisar escriben (servicio cerrado); listar solo lee.

use anyhow::{Context, Result, bail};
use nucleo::contratos;
use whatsapp::chats;

use super::{fecha_local, preguntar};
use tablero::servicio::whatsapp::una_revision;
use tablero::sesion::{escritor, lector};

pub async fn chats(marca: Option<&str>, limite: usize) -> Result<()> {
    if let Some(m) = marca.filter(|m| !["sin_decidir", "trabajo", "personal"].contains(m)) {
        bail!("marca «{m}»: sin_decidir, trabajo o personal");
    }
    let l = lector().await?;
    let lista = chats::lista(&l.pool, l.org(), marca, None).await?;
    if lista.is_empty() {
        println!("No hay chats. El servicio los trae por el motor propio (vincúlelo en la app).");
    }
    for c in lista.iter().take(limite) {
        let marca = match (c.marca.as_str(), &c.contrato) {
            ("trabajo", Some(k)) => format!("trabajo {k}"),
            ("trabajo", None) => "trabajo".into(),
            ("personal", _) => "personal".into(),
            _ => "sin decidir".into(),
        };
        println!(
            "{}  {:<14} {}{}  ({})",
            fecha_local(c.ultimo_mensaje.as_deref()),
            marca,
            c.nombre.as_deref().unwrap_or("(sin nombre)"),
            if c.es_grupo { " [grupo]" } else { "" },
            c.canal_id
        );
    }
    if lista.len() > limite {
        println!("… y {} más (use --limite)", lista.len() - limite);
    }
    Ok(())
}

pub async fn marcar(chat: &str, trabajo: bool, contrato: Option<&str>) -> Result<()> {
    let s = escritor("comando").await?;
    let fila = chats::buscar(&s.pool, s.org(), chat).await?;
    let nombre = fila.nombre.clone().unwrap_or_else(|| fila.canal_id.clone());
    if trabajo {
        let contrato_id = match contrato {
            Some(c) => Some(
                contratos::por_codigo(&s.pool, s.org(), c)
                    .await?
                    .with_context(|| format!("no existe el contrato {c}"))?
                    .id,
            ),
            None => None,
        };
        chats::marcar_trabajo(&s.pool, s.org(), &fila, contrato_id.as_deref()).await?;
        println!(
            "«{nombre}» es de trabajo{}. Con la próxima revisión se bajan sus fotos y archivos.",
            contrato
                .map(|c| format!(" (contrato {})", c.to_uppercase()))
                .unwrap_or_default()
        );
    } else {
        chats::marcar_personal(&s.pool, s.org(), &fila).await?;
        println!(
            "«{nombre}» es personal: tiene la etiqueta Personal y sus archivos se bajan solo si se piden."
        );
    }
    Ok(())
}

pub async fn revisar() -> Result<()> {
    let s = escritor("comando").await?;
    // La consola lee lo que ya está en el buzón del motor (el motor corre dentro del servicio).
    match una_revision(&s.pool, &s.carpeta, &s.config, None).await? {
        None => bail!("WhatsApp está apagado: falta whatsapp.motor = true en config.toml"),
        Some(r) => println!(
            "{} chats nuevos, {} mensajes, {} archivos ({} no se pudieron bajar)",
            r.chats_nuevos, r.mensajes, r.adjuntos, r.adjuntos_fallidos
        ),
    }
    Ok(())
}

pub async fn mensajes(chat: &str, limite: i64) -> Result<()> {
    let l = lector().await?;
    let fila = chats::buscar(&l.pool, l.org(), chat).await?;
    let lista = chats::mensajes(&l.pool, &fila.id, None, limite).await?;
    if lista.is_empty() {
        println!("Todavía no hay mensajes guardados de este chat.");
    }
    for m in lista {
        let quien = if m.mio {
            "yo".to_string()
        } else {
            m.remitente_nombre.unwrap_or(m.remitente)
        };
        let texto: String = m.texto.chars().take(300).collect();
        println!("{}  {quien}: {texto}", fecha_local(Some(&m.fecha)));
        match (m.adjunto, m.ruta, m.error) {
            (Some(n), _, Some(e)) => println!("    [{}] {n} (no se pudo bajar: {e})", m.tipo),
            (Some(n), Some(r), None) => println!(
                "    [{}] {n} → {}",
                m.tipo,
                l.carpeta.raiz().join(r).display()
            ),
            _ if m.tipo == "sticker" => println!("    [sticker]"),
            _ => {}
        }
    }
    Ok(())
}

/// `tablero whatsapp borrar-todo`: dice qué se borra, pide escribir BORRAR (salvo con `--si`) y borra todo WhatsApp
/// por `tablero::borrar::todo_whatsapp`, la misma función del botón «Borrar» del último número.
pub async fn borrar_todo(si: bool) -> Result<()> {
    use tablero::borrar::{CONFIRMAR_TODO, Que, cuanto, todo_whatsapp};
    let s = escritor("comando").await?;
    let c = cuanto(&s.pool, &s.carpeta, s.org(), Que::TodoWhatsapp).await?;
    let numeros = whatsapp::cuentas::lista(&s.pool, s.org()).await?.len();
    println!(
        "Se borra todo WhatsApp: {numeros} número(s), {} chats ({} sin número), {} mensajes, {} archivos ({:.1} MB), \
         {} cosas de Claude. Antes se hace un respaldo de la base (Configuración → Respaldos, «Antes de borrar»); \
         fuera de ese respaldo no se puede deshacer, y los archivos borrados no van en él.",
        c.chats,
        c.sin_numero,
        c.mensajes,
        c.archivos,
        c.bytes as f64 / 1_048_576.0,
        c.claude
    );
    let escrito = if si {
        CONFIRMAR_TODO.to_string()
    } else {
        preguntar(&format!("Para confirmar escriba {CONFIRMAR_TODO}: "))?
    };
    if escrito.trim() != CONFIRMAR_TODO {
        bail!("no se borró nada");
    }
    let hecho = todo_whatsapp(&s.pool, &s.carpeta, s.org(), CONFIRMAR_TODO).await?;
    println!(
        "Listo: se borraron {} chats, {} mensajes y {} archivos ({:.1} MB). Al abrir el Tablero, WhatsApp queda vacío: \
         agregue un número en Configuración → WhatsApp. Quite también el Tablero de «Dispositivos vinculados» en el \
         celular.",
        hecho.chats,
        hecho.mensajes,
        hecho.archivos,
        hecho.bytes as f64 / 1_048_576.0
    );
    Ok(())
}
