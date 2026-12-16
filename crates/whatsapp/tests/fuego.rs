//! Pruebas de fuego de la revisión de WhatsApp: canales que entregan de más, repetido, cortado o raro.
//! Canal en memoria y carpeta temporal; nada real.

mod comun;

use chrono::{DateTime, TimeDelta, Utc};
use comun::{Falso, ORG, banco, con_medio, hace, texto};
use whatsapp::chats;
use whatsapp::sincronizar::revisar;
use whatsapp::{Canal, Chat, Error, Mensaje, Resultado};

const GRUPO: &str = "120000000000000001@g.us";
const OTRO: &str = "120000000000000002@g.us";
const PERSONA: &str = "570000000002@s.whatsapp.net";

/// Un canal que no cumple del todo el contrato: entrega mensajes de antes de `desde` (como el conector cuando el
/// PC cambió de zona horaria y compara fechas como texto), repite mensajes en la misma lista y puede fallar en un
/// chat dado.
#[derive(Default)]
struct Torpe {
    falso: Falso,
    holgura: TimeDelta,
    repetir: bool,
    falla_en: Option<String>,
}

impl Canal for Torpe {
    async fn chats(&mut self) -> Resultado<Vec<Chat>> {
        self.falso.chats().await
    }

    async fn mensajes(&mut self, chat: &str, desde: DateTime<Utc>) -> Resultado<Vec<Mensaje>> {
        if self.falla_en.as_deref() == Some(chat) {
            return Err(Error::Canal("falla inventada en la prueba".into()));
        }
        let mut lista = self.falso.mensajes(chat, desde - self.holgura).await?;
        if self.repetir {
            lista.extend(lista.clone());
            lista.sort_by_key(|m| m.fecha);
        }
        Ok(lista)
    }

    async fn medio(&mut self, chat: &str, mensaje: &str) -> Resultado<Vec<u8>> {
        self.falso.medio(chat, mensaje).await
    }
}

async fn trabajo(b: &comun::Banco, chat: &str) {
    let fila = chats::buscar(&b.pool, ORG, chat).await.unwrap();
    chats::marcar_trabajo(&b.pool, ORG, &fila, None)
        .await
        .unwrap();
}

#[tokio::test]
async fn un_canal_que_entrega_de_mas_no_duplica_ni_corta_la_revision() {
    let b = banco().await;
    let mut c = Torpe {
        holgura: TimeDelta::days(3),
        ..Torpe::default()
    };
    c.falso.chat(
        GRUPO,
        "Obra",
        vec![texto("A", 5, 0, "uno"), texto("B", 4, 0, "dos")],
    );
    c.falso
        .chat(PERSONA, "Proveedor", vec![texto("P", 4, 0, "hola")]);
    revisar(&b.destino(), &mut c).await.unwrap();
    trabajo(&b, GRUPO).await;
    // Algo nuevo en los dos: la relectura pide desde ayer y el canal entrega también lo de hace días.
    c.falso
        .mensajes
        .get_mut(GRUPO)
        .unwrap()
        .push(texto("C", 0, 1, "tres"));
    c.falso
        .mensajes
        .get_mut(PERSONA)
        .unwrap()
        .push(texto("Q", 0, 1, "otra"));
    for chat in c.falso.chats.iter_mut() {
        chat.ultimo = Some(hace(0, 1));
    }
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(r.mensajes, 2);
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(r.mensajes, 0);
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 5);
    // Cerrada la base, la carpeta temporal se puede borrar (en Windows, abierta no).
    b.pool.close().await;
}

#[tokio::test]
async fn el_mismo_mensaje_dos_veces_en_la_misma_tanda_queda_una_vez() {
    let b = banco().await;
    let mut c = Torpe {
        repetir: true,
        ..Torpe::default()
    };
    c.falso.chat(
        GRUPO,
        "Obra",
        vec![texto("A", 1, 0, "uno"), con_medio("F", 1, "image", None)],
    );
    c.falso
        .archivos
        .insert("F".into(), b"\xFF\xD8foto".to_vec());
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(r.mensajes, 2);
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 2);
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_adjuntos").await, 1);
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM busqueda WHERE tipo = 'wa'")
            .await,
        2
    );
    // Cerrada la base, la carpeta temporal se puede borrar (en Windows, abierta no).
    b.pool.close().await;
}

#[tokio::test]
async fn un_chat_que_falla_corta_la_revision_y_al_volver_no_falta_ni_sobra_nada() {
    let b = banco().await;
    let mut c = Torpe::default();
    // ORDER BY ultimo_mensaje DESC: el que falla va en medio.
    c.falso
        .chat(GRUPO, "Obra", vec![texto("G1", 0, 1, "nuevo")]);
    c.falso
        .chat(PERSONA, "Proveedor", vec![texto("P1", 1, 0, "medio")]);
    c.falso
        .chat(OTRO, "Otra obra", vec![texto("O1", 2, 0, "viejo")]);
    c.falla_en = Some(PERSONA.into());
    assert!(revisar(&b.destino(), &mut c).await.is_err());
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_mensajes WHERE canal_id = 'G1'")
            .await,
        1,
        "lo de antes del error quedó"
    );
    c.falla_en = None;
    revisar(&b.destino(), &mut c).await.unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 3);
    // Cerrada la base, la carpeta temporal se puede borrar (en Windows, abierta no).
    b.pool.close().await;
}

#[tokio::test]
async fn una_revision_cortada_por_el_conector_sigue_donde_iba_sin_repetir() {
    let b = banco().await;
    let mut c = Falso::default();
    c.chat(GRUPO, "Obra", Vec::new());
    revisar(&b.destino(), &mut c).await.unwrap();
    trabajo(&b, GRUPO).await;
    let mut lista: Vec<Mensaje> = (0..20)
        .map(|i| texto(&format!("T{i}"), 2, 20 - i, "texto"))
        .collect();
    lista.push(con_medio("F1", 1, "image", None));
    lista.extend((0..20).map(|i| texto(&format!("U{i}"), 0, 20 - i, "después")));
    c.mensajes.insert(GRUPO.into(), lista);
    // Se corta al bajar la foto (el conector se apagó).
    c.apagado_para_archivos = true;
    assert!(matches!(
        revisar(&b.destino(), &mut c).await,
        Err(Error::SinConexion(_))
    ));
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 20);
    c.apagado_para_archivos = false;
    c.archivos.insert("F1".into(), b"\xFF\xD8foto".to_vec());
    revisar(&b.destino(), &mut c).await.unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 41);
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_adjuntos WHERE huella IS NOT NULL")
            .await,
        1
    );
    // Cerrada la base, la carpeta temporal se puede borrar (en Windows, abierta no).
    b.pool.close().await;
}

#[tokio::test]
async fn mensajes_con_la_misma_fecha_que_llegan_tarde_se_guardan() {
    let b = banco().await;
    let mut c = Falso::default();
    let fecha = hace(1, 0);
    let mismo = |id: &str| Mensaje {
        fecha,
        ..texto(id, 0, 0, id)
    };
    c.chat(PERSONA, "Proveedor", vec![mismo("A"), mismo("B")]);
    revisar(&b.destino(), &mut c).await.unwrap();
    // Llega tarde uno con la misma fecha exacta que lo último leído (el canal no cambia su «último»).
    c.mensajes.get_mut(PERSONA).unwrap().push(mismo("C"));
    revisar(&b.destino(), &mut c).await.unwrap();
    // Y luego algo nuevo: a más tardar ahí entra el que había llegado tarde.
    c.mensajes
        .get_mut(PERSONA)
        .unwrap()
        .push(texto("D", 0, 0, "nuevo"));
    c.chats[0].ultimo = Some(hace(0, 0));
    revisar(&b.destino(), &mut c).await.unwrap();
    let ids: Vec<String> = sqlx::query_scalar("SELECT canal_id FROM wa_mensajes ORDER BY canal_id")
        .fetch_all(&b.pool)
        .await
        .unwrap();
    assert_eq!(ids, ["A", "B", "C", "D"]);
    // Cerrada la base, la carpeta temporal se puede borrar (en Windows, abierta no).
    b.pool.close().await;
}

fn medio(id: &str, tipo: &str, nombre: Option<&str>) -> Mensaje {
    con_medio(id, 1, tipo, nombre)
}

#[tokio::test]
async fn contenido_raro_se_guarda_tal_cual_y_los_nombres_de_archivo_no_rompen_nada() {
    let b = banco().await;
    let mut c = Falso::default();
    let largo = "obra ".repeat(14_000);
    let raros = [
        ("VACIO", String::new()),
        ("LARGO", largo.clone()),
        ("EMOJI", "👷🏽‍♀️ listo 👨‍👩‍👧‍👦 🇨🇴".into()),
        ("RTL", "مرحبا \u{202E}fdp.exe".into()),
        ("NUL", "antes\0después".into()),
    ];
    let mut lista: Vec<Mensaje> = raros.iter().map(|(id, t)| texto(id, 1, 0, t)).collect();
    let nombres = [
        ("N1", "../../../fuera.pdf"),
        ("N2", "..\\..\\fuera.pdf"),
        ("N3", "CON"),
        ("N4", "acta: 1/2 *final*?.pdf"),
        ("N5", "nul.txt"),
        ("N6", "   "),
        ("N7", "C:\\Windows\\system32\\x.dll"),
        ("N8", "archivo.pdf."),
        ("N9", "\u{202E}fdp.exe"),
    ];
    for (id, n) in nombres {
        lista.push(medio(id, "document", Some(n)));
        c.archivos
            .insert(id.into(), format!("contenido {id}").into_bytes());
    }
    // 150 emoji: 300 unidades de UTF-16, más de lo que Windows deja en un nombre.
    lista.push(medio("LARGO-EMOJI", "document", Some(&"📄".repeat(150))));
    c.archivos
        .insert("LARGO-EMOJI".into(), b"emoji largo".to_vec());
    lista.push(medio("CERO", "image", None));
    c.archivos.insert("CERO".into(), Vec::new());
    lista.push(medio("NO-ESTA", "audio", None));
    lista.push(medio("RARO", "location", None));
    c.chat(GRUPO, "Comité", lista);
    revisar(&b.destino(), &mut c).await.unwrap();
    trabajo(&b, GRUPO).await;
    revisar(&b.destino(), &mut c).await.unwrap();

    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 18);
    for (id, t) in &raros {
        let guardado: String =
            sqlx::query_scalar("SELECT texto FROM wa_mensajes WHERE canal_id = ?")
                .bind(id)
                .fetch_one(&b.pool)
                .await
                .unwrap();
        assert_eq!(&guardado, t, "{id}");
    }
    // Todos los archivos quedaron dentro de whatsapp/medios del chat, con un nombre que Windows acepta.
    let medios = b.datos.raiz().join("whatsapp").join("medios");
    let filas: Vec<(String, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT ruta, huella, error FROM wa_adjuntos")
            .fetch_all(&b.pool)
            .await
            .unwrap();
    assert_eq!(filas.len(), 12, "la ubicación no es un archivo");
    for (ruta, huella, error) in &filas {
        let completa = b.datos.raiz().join(ruta);
        assert!(
            completa.starts_with(&medios)
                && !std::path::Path::new(ruta)
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir)),
            "{ruta}"
        );
        if huella.is_some() {
            assert!(completa.is_file(), "{ruta}");
            assert!(
                std::fs::canonicalize(&completa)
                    .unwrap()
                    .starts_with(std::fs::canonicalize(&medios).unwrap()),
                "{ruta}"
            );
        } else {
            assert!(error.is_some(), "{ruta}");
        }
    }
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_adjuntos WHERE huella IS NOT NULL")
            .await,
        11,
        "todos menos el que ya no está"
    );
    // Ningún nombre en disco ni en la base lleva caracteres invisibles o de dirección (RLO: «\u{202E}fdp.exe» se vería
    // como «exe.pdf»).
    let invisible = |c: char| matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}');
    let mut pendientes = vec![medios.clone()];
    while let Some(dir) = pendientes.pop() {
        for e in std::fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            let nombre = e.file_name().to_string_lossy().into_owned();
            assert!(!nombre.chars().any(invisible), "{nombre:?}");
            if e.path().is_dir() {
                pendientes.push(e.path());
            }
        }
    }
    let nombres: Vec<String> = sqlx::query_scalar("SELECT nombre || ruta FROM wa_adjuntos")
        .fetch_all(&b.pool)
        .await
        .unwrap();
    assert!(
        nombres.iter().all(|n| !n.chars().any(invisible)),
        "{nombres:?}"
    );
    // El de 0 bytes queda guardado vacío.
    let cero: String = sqlx::query_scalar(
        "SELECT a.ruta FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id WHERE m.canal_id = 'CERO'",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    assert_eq!(std::fs::read(b.datos.raiz().join(cero)).unwrap().len(), 0);
    // El buscador encuentra el texto largo y el que tiene emoji, sin errores.
    let r = nucleo::busqueda::buscar(&b.pool, ORG, "listo", None, 10)
        .await
        .unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(
        nucleo::busqueda::buscar(&b.pool, ORG, "obra", None, 10)
            .await
            .unwrap()
            .len(),
        1,
        "el texto largo"
    );
    // Cerrada la base, la carpeta temporal se puede borrar (en Windows, abierta no).
    b.pool.close().await;
}

#[tokio::test]
async fn si_no_se_puede_escribir_un_archivo_el_mensaje_y_los_demas_chats_siguen() {
    let b = banco().await;
    let mut c = Falso::default();
    c.chat(
        GRUPO,
        "Obra",
        vec![
            texto("A", 1, 2, "antes"),
            medio("F", "image", None),
            texto("B", 0, 1, "después"),
        ],
    );
    c.chat(PERSONA, "Proveedor", vec![texto("P", 0, 2, "hola")]);
    c.archivos.insert("F".into(), b"\xFF\xD8foto".to_vec());
    revisar(&b.destino(), &mut c).await.unwrap();
    sqlx::query("DELETE FROM wa_adjuntos")
        .execute(&b.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM wa_mensajes")
        .execute(&b.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE wa_chats SET leido_hasta = NULL")
        .execute(&b.pool)
        .await
        .unwrap();
    trabajo(&b, GRUPO).await;
    // Donde iría la carpeta del chat hay un archivo: no se puede crear (como un antivirus o un disco lleno).
    let medios = b.datos.raiz().join("whatsapp/medios");
    std::fs::create_dir_all(&medios).unwrap();
    std::fs::write(medios.join(GRUPO), b"estorbo").unwrap();

    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 4);
    let (huella, error, intentos): (Option<String>, Option<String>, i64) =
        sqlx::query_as("SELECT huella, error, intentos FROM wa_adjuntos")
            .fetch_one(&b.pool)
            .await
            .unwrap();
    assert!(huella.is_none() && error.is_some(), "queda para reintentar");
    assert_eq!(intentos, 1);
    // Se quita el estorbo: pasado el rato de espera, la revisión siguiente lo baja.
    std::fs::remove_file(medios.join(GRUPO)).unwrap();
    b.paso_el_tiempo().await;
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(r.adjuntos, 1);
    // Cerrada la base, la carpeta temporal se puede borrar (en Windows, abierta no).
    b.pool.close().await;
}

#[tokio::test]
async fn un_chat_que_pasa_a_trabajo_y_vuelve_baja_lo_suyo_una_vez() {
    let b = banco().await;
    let mut c = Falso::default();
    c.chat(PERSONA, "Proveedor", vec![medio("F", "image", None)]);
    c.archivos.insert("F".into(), b"\xFF\xD8foto".to_vec());
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_adjuntos WHERE a_pedido = 1")
            .await,
        1
    );
    trabajo(&b, PERSONA).await;
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!((r.mensajes, r.adjuntos), (0, 1));
    let fila = chats::buscar(&b.pool, ORG, PERSONA).await.unwrap();
    chats::marcar_personal(&b.pool, ORG, &fila).await.unwrap();
    // Uno nuevo ya no se baja solo; lo de antes sigue ahí.
    c.mensajes
        .get_mut(PERSONA)
        .unwrap()
        .push(con_medio("G", 0, "image", None));
    c.chats[0].ultimo = Some(hace(0, 0));
    c.archivos.insert("G".into(), b"\xFF\xD8otra".to_vec());
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!((r.mensajes, r.adjuntos), (1, 0));
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_adjuntos WHERE huella IS NOT NULL")
            .await,
        1
    );
    // Cerrada la base, la carpeta temporal se puede borrar (en Windows, abierta no).
    b.pool.close().await;
}

#[tokio::test]
async fn muchos_chats_y_mensajes_en_una_revision() {
    let b = banco().await;
    let mut c = Falso::default();
    for chat in 0..300 {
        let lista = (0..10)
            .map(|i| texto(&format!("M{chat}-{i}"), 2, i, "mensaje"))
            .collect();
        c.chat(
            &format!("5700000{chat:05}@s.whatsapp.net"),
            &format!("Chat {chat}"),
            lista,
        );
    }
    let inicio = std::time::Instant::now();
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!((r.chats_nuevos, r.mensajes), (300, 3000));
    // La siguiente, sin nada nuevo, no lee ningún chat.
    c.pedidos.clear();
    revisar(&b.destino(), &mut c).await.unwrap();
    assert!(c.pedidos.is_empty(), "{:?}", c.pedidos.first());
    assert!(
        inicio.elapsed() < std::time::Duration::from_secs(60),
        "{:?}",
        inicio.elapsed()
    );
    // Cerrada la base, la carpeta temporal se puede borrar (en Windows, abierta no).
    b.pool.close().await;
}
