//! Versión 3.7: cuándo sale un aviso de Windows por lo que llega (08-decisiones n.º 452-456). La regla
//! está en `datos::avisos` (probada sin mostrar nada); aquí se junta con la ventana: qué chat está abierto, si la
//! ventana está al frente, los mensajes seguidos de un chat en un solo aviso, y qué se abre al tocarlo.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use tauri::{AppHandle, Emitter, Manager};
use whatsapp::motor::Panel;

use crate::datos::Datos;
use crate::datos::avisos::{self as regla, MarcaCorreo, Rafagas};

/// Lo que hay que recordar entre un aviso y otro.
#[derive(Default)]
struct Estado {
    rafagas: Rafagas,
    /// Hasta dónde se miró el correo (se pone al abrir BuildDesk).
    correo: Option<MarcaCorreo>,
    /// Mensajes en vivo que todavía no estaban guardados (y cuántas veces se buscaron).
    faltan: Vec<(String, String, u8)>,
    /// El chat que el usuario tiene abierto en la pantalla.
    abierto: Option<String>,
}

static ESTADO: Mutex<Option<Estado>> = Mutex::new(None);

fn con<T>(f: impl FnOnce(&mut Estado) -> T) -> T {
    let mut e = ESTADO.lock().unwrap_or_else(|x| x.into_inner());
    f(e.get_or_insert_with(Estado::default))
}

/// Al abrir BuildDesk: desde ahora avisa el correo (nada de lo que ya estaba).
pub async fn preparar(d: &Datos) {
    match regla::marca_correo(d).await {
        Ok(m) => con(|e| e.correo = Some(m)),
        Err(e) => tracing::warn!("Avisos: no se pudo leer hasta dónde va el correo: {e}"),
    }
}

/// La pantalla dice qué chat tiene abierto (o ninguno).
pub fn chat_abierto(chat_id: Option<String>) {
    con(|e| e.abierto = chat_id.filter(|c| !c.is_empty()));
}

/// La ventana de BuildDesk está al frente (visible, sin minimizar y con el foco).
fn al_frente(app: &AppHandle) -> bool {
    app.get_webview_window("main").is_some_and(|v| {
        v.is_focused().unwrap_or(false)
            && v.is_visible().unwrap_or(false)
            && !v.is_minimized().unwrap_or(false)
    })
}

/// Trae la ventana al frente y le pide a la pantalla que abra algo (`abrir-chat` o `abrir-correo`).
fn al_tocar(
    app: &AppHandle,
    evento: &'static str,
    id: String,
) -> impl Fn() + Send + Sync + 'static {
    let app = app.clone();
    move || {
        if let Some(v) = app.get_webview_window("main") {
            let _ = v.unminimize();
            let _ = v.show();
            let _ = v.set_focus();
        }
        // N.º 775: sin la clave escrita, el aviso solo trae la ventana (con la clave): no abre el chat ni el correo
        // detrás de ella.
        si_esta_abierta(crate::clave::abierta(), || {
            let _ = app.emit(evento, &id);
        });
    }
}

/// Lo que se pide a la pantalla al tocar un aviso pasa solo con la clave ya escrita (n.º 775).
fn si_esta_abierta(abierta: bool, pedir: impl FnOnce()) {
    if abierta {
        pedir();
    }
}

#[cfg(windows)]
fn mostrar(
    titulo: &str,
    texto: &str,
    foto: Option<&std::path::Path>,
    etiqueta: (&str, &str),
    tocar: impl Fn() + Send + Sync + 'static,
) {
    if let Err(e) = crate::avisos::mostrar_con(titulo, texto, foto, Some(etiqueta), tocar) {
        tracing::error!("No se pudo mostrar un aviso de Windows: {e}");
    }
}

#[cfg(not(windows))]
fn mostrar(
    _: &str,
    _: &str,
    _: Option<&std::path::Path>,
    _: (&str, &str),
    _: impl Fn() + Send + Sync + 'static,
) {
}

/// Llegó algo (`que`: «whatsapp» o «correo»): los avisos de lo nuevo que toca avisar.
pub async fn al_llegar(app: AppHandle, d: Datos, panel: Arc<Panel>, que: &'static str) {
    let (nivel_wa, nivel_correo) = regla::niveles(&d);
    if que == "whatsapp" {
        whatsapp(&app, &d, &panel, nivel_wa).await;
    } else if que == "correo" {
        correo(&app, &d, nivel_correo).await;
    }
}

async fn whatsapp(app: &AppHandle, d: &Datos, panel: &Panel, nivel: regla::NivelWhatsapp) {
    let mut vivos: Vec<(String, String)> = panel.tomar_para_avisar();
    let antes = con(|e| std::mem::take(&mut e.faltan));
    let intentos: std::collections::HashMap<(String, String), u8> = antes
        .into_iter()
        .map(|(c, m, n)| {
            vivos.push((c.clone(), m.clone()));
            ((c, m), n)
        })
        .collect();
    if vivos.is_empty() {
        return;
    }
    let (llegados, faltan) = match regla::whatsapp_llegados(d, &vivos, nivel).await {
        Ok(r) => r,
        Err(e) => return tracing::error!("Avisos: no se pudo leer lo que llegó: {e}"),
    };
    // Lo que todavía no se guardó se busca otra vez en las próximas vueltas (5 como mucho). Se agrega a lo que otra
    // vuelta haya dejado mientras tanto (n.º 476: con `=` se perdía).
    con(|e| {
        e.faltan.extend(faltan.into_iter().filter_map(|k| {
            let n = intentos.get(&k).copied().unwrap_or(0) + 1;
            (n < 5).then_some((k.0, k.1, n))
        }))
    });
    let frente = al_frente(app);
    let abierto = con(|e| e.abierto.clone());
    // Por chat: cuántos llegaron ahora y el último.
    let mut por_chat: Vec<(regla::Llegado, u32)> = Vec::new();
    for l in llegados {
        match por_chat.iter_mut().find(|(x, _)| x.chat_id == l.chat_id) {
            Some((x, n)) => {
                *x = l;
                *n += 1;
            }
            None => por_chat.push((l, 1)),
        }
    }
    for (l, n) in por_chat {
        let viendo = frente && abierto.as_deref() == Some(l.chat_id.as_str());
        if !regla::avisa_whatsapp(nivel, l.de_chat, viendo) {
            continue;
        }
        let total = con(|e| e.rafagas.sumar(&l.chat_id, n, Instant::now()));
        let titulo = if total > 1 {
            format!("{} · {total} mensajes nuevos", l.chat)
        } else {
            l.chat.clone()
        };
        let texto = if l.es_grupo {
            format!("{}: {}", l.quien, l.texto)
        } else {
            l.texto.clone()
        };
        mostrar(
            &titulo,
            &texto,
            l.foto.as_deref(),
            (tablero::avisos::WHATSAPP, &l.chat_id),
            al_tocar(app, "abrir-chat", l.chat_id.clone()),
        );
    }
}

async fn correo(app: &AppHandle, d: &Datos, nivel: regla::NivelCorreo) {
    let Some(mut marca) = con(|e| e.correo.take()) else {
        return;
    };
    let nuevos = regla::correos_nuevos(d, &mut marca).await;
    con(|e| e.correo = Some(marca));
    let nuevos = match nuevos {
        Ok(n) => n,
        Err(e) => return tracing::error!("Avisos: no se pudo leer el correo nuevo: {e}"),
    };
    for c in nuevos {
        if !regla::avisa_correo(nivel, &c.origen, c.prioridad.as_deref()) {
            continue;
        }
        let foto = regla::foto_de_correo(d, &c.remitente).await.ok().flatten();
        let titulo = if c.prioridad.as_deref() == Some("P1") {
            format!("URGENTE · {}", c.quien)
        } else {
            c.quien.clone()
        };
        mostrar(
            &titulo,
            &c.asunto,
            foto.as_deref(),
            (tablero::avisos::CORREO, &c.id),
            al_tocar(app, "abrir-correo", c.id.clone()),
        );
    }
}

/// «Probar un aviso» (Sistema › Avisos): uno con texto de ejemplo y la foto de perfil más reciente que haya,
/// para ver cómo se ve y que Windows los deja salir.
pub async fn probar(app: &AppHandle, d: &Datos) -> Result<bool, String> {
    let foto = regla::alguna_foto(d).await?;
    let hay = foto.is_some();
    mostrar(
        "BuildDesk · así se ve un aviso",
        "Ejemplo: Residente de obra: Llegó el concreto al frente 2",
        foto.as_deref(),
        ("prueba", "prueba"),
        al_tocar(app, "abrir-avisos", String::new()),
    );
    Ok(hay)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// N.º 775: tocar un aviso mientras falta la clave no le pide a la pantalla abrir el chat o el correo.
    #[test]
    fn sin_la_clave_tocar_un_aviso_no_abre_el_chat() {
        let mut pedido = false;
        si_esta_abierta(false, || pedido = true);
        assert!(!pedido);
        si_esta_abierta(true, || pedido = true);
        assert!(pedido);
        let fuente = include_str!("avisar.rs");
        let tocar = &fuente
            [fuente.find("fn al_tocar(").unwrap()..fuente.find("fn si_esta_abierta(").unwrap()];
        assert!(tocar.contains("si_esta_abierta(crate::clave::abierta(), ||"));
        assert_eq!(
            tocar.matches("app.emit(").count(),
            1,
            "el único emit va dentro"
        );
    }
}
