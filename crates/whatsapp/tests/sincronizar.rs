//! Chats de trabajo, sin decidir y personales con un canal en memoria. Nada real.

mod comun;

use chrono::TimeDelta;
use comun::{Falso, ORG, banco, con_medio, hace, texto};
use sha2::{Digest, Sha256};
use whatsapp::chats::{self, huella};
use whatsapp::sincronizar::{Resumen, revisar};

const GRUPO: &str = "120000000000000001@g.us";
const MAMA: &str = "573000000049@s.whatsapp.net";
const PROVEEDOR: &str = "573000000042@s.whatsapp.net";
const OTRO_GRUPO: &str = "120000000000000002@g.us";

fn canal() -> Falso {
    let mut c = Falso::default();
    c.chat(
        GRUPO,
        "Obra C001 · Comité",
        vec![
            texto("M-VIEJO", 300, 0, "mensaje de hace casi un año"),
            texto("M1", 3, 5, "Mañana fundida de la placa"),
            con_medio("M2", 3, "image", None),
            con_medio("M3", 2, "document", Some("Acta 7.pdf")),
            con_medio("M4", 1, "sticker", None),
        ],
    );
    c.chat(MAMA, "Mamá", vec![texto("P1", 1, 0, "¿Vienes el domingo?")]);
    c.chat(
        PROVEEDOR,
        "Proveedor concretos",
        vec![texto("V1", 1, 0, "Cotización")],
    );
    c.archivos.insert("M2".into(), b"\xFF\xD8foto".to_vec());
    c.archivos
        .insert("M4".into(), b"RIFF0000WEBPsticker".to_vec());
    c
}

#[tokio::test]
async fn todos_los_chats_se_guardan_y_sus_archivos_quedan_a_pedido() {
    let b = banco().await;
    // Un solo canal para las dos revisiones: armarlo otra vez cambia sus fechas si el reloj pasa de segundo.
    let mut c = canal();
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(
        r,
        Resumen {
            chats_nuevos: 3,
            mensajes: 7,
            ..Resumen::default()
        }
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_chats WHERE marca = 'sin_decidir'")
            .await,
        3
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_adjuntos WHERE a_pedido = 1 AND huella IS NULL AND intentos = 0")
            .await,
        3
    );
    let medios = b.datos.raiz().join("whatsapp/medios");
    assert!(
        !medios.exists() || std::fs::read_dir(&medios).unwrap().next().is_none(),
        "nada bajado"
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_chats WHERE es_grupo = 1")
            .await,
        1
    );
    // Lo que no cambió no se vuelve a leer.
    c.pedidos.clear();
    revisar(&b.destino(), &mut c).await.unwrap();
    assert!(c.pedidos.is_empty(), "{:?}", c.pedidos);
}

#[tokio::test]
async fn trabajo_baja_sus_archivos_y_personal_es_una_etiqueta() {
    let b = banco().await;
    let mut c = canal();
    revisar(&b.destino(), &mut c).await.unwrap();

    let grupo = chats::buscar(&b.pool, ORG, "comité").await.unwrap();
    chats::marcar_trabajo(&b.pool, ORG, &grupo, Some(&b.contrato("C001").await))
        .await
        .unwrap();
    let mama = chats::buscar(&b.pool, ORG, "MAMÁ").await.unwrap();
    chats::marcar_personal(&b.pool, ORG, &mama).await.unwrap();

    let r = revisar(&b.destino(), &mut c).await.unwrap();
    // La foto y el sticker del chat de trabajo se bajaron; el acta ya no estaba.
    assert_eq!(
        r,
        Resumen {
            adjuntos: 2,
            adjuntos_fallidos: 1,
            ..Resumen::default()
        }
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_mensajes WHERE canal_id = 'M-VIEJO'")
            .await,
        1
    );

    let (ruta, huella_foto): (String, String) =
        sqlx::query_as("SELECT ruta, huella FROM wa_adjuntos WHERE tipo = 'image'")
            .fetch_one(&b.pool)
            .await
            .unwrap();
    assert!(
        ruta.starts_with(&format!("whatsapp/medios/{GRUPO}/")),
        "{ruta}"
    );
    assert!(ruta.ends_with("image-M2.jpg"), "{ruta}");
    assert_eq!(
        std::fs::read(b.datos.raiz().join(&ruta)).unwrap(),
        b"\xFF\xD8foto"
    );
    assert_eq!(huella_foto.len(), 64);
    let (nombre, error): (String, Option<String>) =
        sqlx::query_as("SELECT nombre, error FROM wa_adjuntos WHERE tipo = 'document'")
            .fetch_one(&b.pool)
            .await
            .unwrap();
    assert_eq!(nombre, "Acta 7.pdf");
    assert!(error.unwrap().contains("ya no está"));
    // El sticker se baja como foto .webp, para mostrarlo en la app.
    let sticker: String = sqlx::query_scalar("SELECT ruta FROM wa_adjuntos WHERE tipo = 'sticker'")
        .fetch_one(&b.pool)
        .await
        .unwrap();
    assert!(sticker.ends_with("sticker-M4.webp"), "{sticker}");

    // El chat personal sigue con sus mensajes, en su propia lista.
    let marcas = |m: &'static str| {
        let pool = b.pool.clone();
        async move {
            chats::lista(&pool, ORG, Some(m), None)
                .await
                .unwrap()
                .into_iter()
                .map(|c| c.nombre.unwrap())
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(marcas("personal").await, ["Mamá"]);
    assert_eq!(marcas("sin_decidir").await, ["Proveedor concretos"]);
    assert_eq!(marcas("trabajo").await, ["Obra C001 · Comité"]);
    assert_eq!(
        chats::buscar(&b.pool, ORG, "mamá")
            .await
            .unwrap()
            .etiquetas
            .as_deref(),
        Some("Personal")
    );
    // El acta no se reintenta enseguida (sin señal gastaría sus intentos en un minuto): espera un rato.
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(r, Resumen::default());
    // Pasado el rato, la siguiente revisión solo reintenta el acta.
    b.paso_el_tiempo().await;
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(
        r,
        Resumen {
            adjuntos_fallidos: 1,
            ..Resumen::default()
        }
    );
    // Y cada vez espera más: 1 minuto después del primer intento, 5 después del segundo.
    let espera: i64 = sqlx::query_scalar(
        "SELECT CAST((julianday(proximo) - julianday('now')) * 1440 + 0.5 AS INTEGER) FROM wa_adjuntos
         WHERE error IS NOT NULL",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    assert_eq!(espera, 5);
}

#[tokio::test]
async fn un_archivo_a_pedido_se_baja_cuando_se_pide() {
    let b = banco().await;
    let mut c = canal();
    c.mensajes
        .get_mut(MAMA)
        .unwrap()
        .push(con_medio("P2", 0, "image", None));
    c.chats.iter_mut().find(|x| x.id == MAMA).unwrap().ultimo = Some(hace(0, 0));
    c.archivos
        .insert("P2".into(), b"\xFF\xD8foto-familia".to_vec());
    revisar(&b.destino(), &mut c).await.unwrap();
    let mama = chats::buscar(&b.pool, ORG, "mamá").await.unwrap();
    let foto = chats::mensajes(&b.pool, &mama.id, None, 10)
        .await
        .unwrap()
        .pop()
        .unwrap();
    assert!(foto.a_pedido && !foto.bajado);

    chats::pedir_archivo(&b.pool, ORG, foto.adjunto_id.as_deref().unwrap())
        .await
        .unwrap();
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(r.adjuntos, 1);
    let foto = chats::mensajes(&b.pool, &mama.id, None, 10)
        .await
        .unwrap()
        .pop()
        .unwrap();
    assert!(!foto.a_pedido && foto.bajado);
    assert_eq!(
        std::fs::read(b.datos.raiz().join(foto.ruta.unwrap())).unwrap(),
        b"\xFF\xD8foto-familia"
    );
}

#[tokio::test]
async fn el_mismo_archivo_en_dos_grupos_se_guarda_una_vez() {
    let b = banco().await;
    let mut c = Falso::default();
    let bytes = b"%PDF-formato-que-circula".to_vec();
    c.chat(
        GRUPO,
        "Obra C001 · Comité",
        vec![con_medio("A1", 2, "document", Some("Formato.pdf"))],
    );
    // En el otro grupo el canal ya dice qué archivo es: no hace falta bajarlo (no está en el canal).
    let mut reenviado = con_medio("A2", 1, "document", Some("Formato (1).pdf"));
    reenviado.medio.as_mut().unwrap().huella = Some(hex::encode(Sha256::digest(&bytes)));
    c.chat(OTRO_GRUPO, "Obra C001 · Directivos", vec![reenviado]);
    c.archivos.insert("A1".into(), bytes);
    revisar(&b.destino(), &mut c).await.unwrap();
    for g in [GRUPO, OTRO_GRUPO] {
        let chat = chats::buscar(&b.pool, ORG, g).await.unwrap();
        chats::marcar_trabajo(&b.pool, ORG, &chat, None)
            .await
            .unwrap();
    }
    // El reenviado es más nuevo y va primero: en esta vuelta todavía no hay con qué compararlo (y espera su rato).
    revisar(&b.destino(), &mut c).await.unwrap();
    b.paso_el_tiempo().await;
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_adjuntos WHERE huella IS NOT NULL")
            .await,
        2
    );
    assert_eq!(
        b.contar("SELECT COUNT(DISTINCT ruta) FROM wa_adjuntos")
            .await,
        1
    );

    // Y uno nuevo que llega ya marcado de trabajo, tampoco.
    c.mensajes.get_mut(GRUPO).unwrap().push({
        let mut m = con_medio("A3", 0, "document", Some("Formato.pdf"));
        m.medio.as_mut().unwrap().huella =
            Some(hex::encode(Sha256::digest(b"%PDF-formato-que-circula")));
        m
    });
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!((r.mensajes, r.adjuntos_fallidos), (1, 0));
    assert_eq!(
        b.contar("SELECT COUNT(DISTINCT ruta) FROM wa_adjuntos")
            .await,
        1
    );
}

#[tokio::test]
async fn muchos_mensajes_de_otros_chats_se_guardan_por_tandas_y_trabajo_va_primero() {
    let b = banco().await;
    let mut c = Falso::default();
    let muchos: Vec<_> = (0..3005)
        .map(|i| texto(&format!("H{i}"), 30, 0, "hola"))
        .collect();
    c.chat(MAMA, "Mamá", muchos);
    c.chat(
        GRUPO,
        "Obra C001 · Comité",
        vec![texto("M1", 0, 1, "placa")],
    );
    revisar(&b.destino(), &mut c).await.unwrap();
    let grupo = chats::buscar(&b.pool, ORG, GRUPO).await.unwrap();
    chats::marcar_trabajo(&b.pool, ORG, &grupo, None)
        .await
        .unwrap();
    let total = "SELECT COUNT(*) FROM wa_mensajes";
    assert_eq!(b.contar(total).await, 3000, "el tope dejó 6 para después");
    // El chat de trabajo va primero; luego sigue el que quedó cortado (todos con la misma fecha).
    c.mensajes
        .get_mut(GRUPO)
        .unwrap()
        .push(texto("M2", 0, 0, "nuevo"));
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(r.mensajes, 7);
    assert_eq!(b.contar(total).await, 3007);
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(r.mensajes, 0);
}

#[tokio::test]
async fn un_archivo_que_no_se_pudo_bajar_se_reintenta_hasta_cinco_veces() {
    let b = banco().await;
    let mut c = canal();
    revisar(&b.destino(), &mut c).await.unwrap();
    let grupo = chats::buscar(&b.pool, ORG, "comité").await.unwrap();
    chats::marcar_trabajo(&b.pool, ORG, &grupo, None)
        .await
        .unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();
    let acta = "SELECT COUNT(*) FROM wa_adjuntos WHERE tipo = 'document' AND huella IS NOT NULL AND error IS NULL";
    assert_eq!(b.contar(acta).await, 0);

    // El acta vuelve a estar disponible: se baja en la siguiente revisión, en su ruta.
    c.archivos.insert("M3".into(), b"%PDF-acta".to_vec());
    b.paso_el_tiempo().await;
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(
        r,
        Resumen {
            adjuntos: 1,
            ..Resumen::default()
        }
    );
    assert_eq!(b.contar(acta).await, 1);
    let ruta: String = sqlx::query_scalar("SELECT ruta FROM wa_adjuntos WHERE tipo = 'document'")
        .fetch_one(&b.pool)
        .await
        .unwrap();
    assert!(ruta.ends_with("Acta 7.pdf"), "{ruta}");
    assert_eq!(
        std::fs::read(b.datos.raiz().join(ruta)).unwrap(),
        b"%PDF-acta"
    );

    // Uno que nunca vuelve: 5 intentos y se deja.
    c.mensajes
        .get_mut(GRUPO)
        .unwrap()
        .push(con_medio("M9", 0, "video", None));
    for _ in 0..8 {
        revisar(&b.destino(), &mut c).await.unwrap();
        b.paso_el_tiempo().await;
    }
    let intentos: i64 = sqlx::query_scalar("SELECT intentos FROM wa_adjuntos WHERE tipo = 'video'")
        .fetch_one(&b.pool)
        .await
        .unwrap();
    assert_eq!(intentos, 5);
}

#[tokio::test]
async fn solo_lo_nuevo_y_lo_que_llego_tarde() {
    let b = banco().await;
    let mut c = canal();
    revisar(&b.destino(), &mut c).await.unwrap();
    let grupo = chats::buscar(&b.pool, ORG, GRUPO).await.unwrap();
    chats::marcar_trabajo(&b.pool, ORG, &grupo, None)
        .await
        .unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();

    // Llega uno nuevo y otro que el canal entregó tarde (con fecha de hace unas horas antes del último).
    let lista = c.mensajes.get_mut(GRUPO).unwrap();
    lista.push(texto("M5", 0, 1, "nuevo"));
    lista.push(texto("M-TARDE", 1, 3, "llegó tarde"));
    c.pedidos.clear();
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(r.mensajes, 2);
    // Pidió desde el último guardado menos un día, no todo otra vez.
    let (_, desde) = c.pedidos.iter().find(|(chat, _)| chat == GRUPO).unwrap();
    // (Con un segundo de margen: `hace` se vuelve a calcular ahora y el reloj pudo pasar de segundo.)
    let esperado = hace(1, 0) - TimeDelta::days(1);
    assert!(
        (*desde - esperado).num_seconds().abs() <= 1,
        "{desde} / {esperado}"
    );

    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(r.mensajes, 0, "nada duplicado");
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 9);
}

#[tokio::test]
async fn con_el_motor_desconectado_los_mensajes_siguen_y_los_archivos_esperan() {
    let b = banco().await;
    let mut c = canal();
    revisar(&b.destino(), &mut c).await.unwrap();
    let grupo = chats::buscar(&b.pool, ORG, "comit").await.unwrap();
    chats::marcar_trabajo(&b.pool, ORG, &grupo, None)
        .await
        .unwrap();

    c.archivos_despues = true;
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!((r.adjuntos, r.adjuntos_fallidos), (0, 0));
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_adjuntos WHERE error IS NOT NULL OR intentos > 0")
            .await,
        0,
        "no gasta intentos"
    );

    c.archivos_despues = false;
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(r.adjuntos, 2);
}

#[tokio::test]
async fn un_chat_de_trabajo_marcado_personal_pierde_el_contrato_y_no_borra_nada() {
    let b = banco().await;
    let mut c = canal();
    revisar(&b.destino(), &mut c).await.unwrap();
    let grupo = chats::buscar(&b.pool, ORG, "comité").await.unwrap();
    chats::marcar_trabajo(&b.pool, ORG, &grupo, Some(&b.contrato("C001").await))
        .await
        .unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();

    chats::marcar_personal(&b.pool, ORG, &grupo).await.unwrap();
    let grupo = chats::buscar(&b.pool, ORG, "comité").await.unwrap();
    assert_eq!(
        (grupo.marca.as_str(), grupo.contrato.as_deref()),
        ("personal", None)
    );
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 7);
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM auditoria WHERE accion = 'whatsapp_personal' AND detalle IS NOT NULL")
            .await,
        1
    );
    // Otra vez de trabajo: deja de ser personal.
    chats::marcar_trabajo(&b.pool, ORG, &grupo, None)
        .await
        .unwrap();
    let grupo = chats::buscar(&b.pool, ORG, "comité").await.unwrap();
    assert_eq!((grupo.marca.as_str(), grupo.etiquetas), ("trabajo", None));
}

#[tokio::test]
async fn los_chats_que_antes_eran_personales_vuelven_con_su_etiqueta() {
    let b = banco().await;
    sqlx::query("INSERT INTO wa_personales VALUES (?, ?, '2026-01-01')")
        .bind(ORG)
        .bind(huella(MAMA))
        .execute(&b.pool)
        .await
        .unwrap();
    revisar(&b.destino(), &mut canal()).await.unwrap();
    let mama = chats::buscar(&b.pool, ORG, "mamá").await.unwrap();
    assert_eq!((mama.marca.as_str(), mama.mensajes), ("personal", 1));
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_personales").await, 0);
}

#[tokio::test]
async fn buscar_un_chat() {
    let b = banco().await;
    revisar(&b.destino(), &mut canal()).await.unwrap();
    assert_eq!(
        chats::buscar(&b.pool, ORG, "concretos")
            .await
            .unwrap()
            .canal_id,
        PROVEEDOR
    );
    let varios = chats::buscar(&b.pool, ORG, "o")
        .await
        .unwrap_err()
        .to_string();
    assert!(varios.contains("2 chats coinciden"), "{varios}");
    assert!(chats::buscar(&b.pool, ORG, "nadie").await.is_err());
}

#[tokio::test]
async fn un_chat_sin_cambios_no_se_reescribe_y_uno_que_cambia_de_nombre_si() {
    let b = banco().await;
    let mut c = canal();
    revisar(&b.destino(), &mut c).await.unwrap();
    // Cada escritura en un chat que ya existía queda contada aquí.
    for sql in [
        "CREATE TABLE escrituras (canal_id TEXT)",
        "CREATE TRIGGER contar AFTER UPDATE ON wa_chats BEGIN INSERT INTO escrituras VALUES (new.canal_id); END",
    ] {
        sqlx::query(sql).execute(&b.pool).await.unwrap();
    }
    c.chats.iter_mut().find(|x| x.id == GRUPO).unwrap().nombre =
        Some("Obra C001 · Comité técnico".into());
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(r, Resumen::default());
    let escritos: Vec<String> = sqlx::query_scalar("SELECT canal_id FROM escrituras")
        .fetch_all(&b.pool)
        .await
        .unwrap();
    assert_eq!(
        escritos,
        vec![GRUPO.to_string()],
        "solo el chat que cambió de nombre"
    );
    assert!(chats::buscar(&b.pool, ORG, "técnico").await.is_ok());
}

#[tokio::test]
async fn un_chat_con_muchas_fotos_las_baja_por_tandas_sin_frenar_los_mensajes() {
    let b = banco().await;
    let mut c = Falso::default();
    let fotos: Vec<_> = (0..45)
        .map(|i| con_medio(&format!("F{i}"), 1, "image", None))
        .collect();
    for i in 0..45 {
        c.archivos.insert(format!("F{i}"), b"\xFF\xD8foto".to_vec());
    }
    c.chat(GRUPO, "Obra C001 · Fotos", fotos);
    revisar(&b.destino(), &mut c).await.unwrap();
    let grupo = chats::buscar(&b.pool, ORG, GRUPO).await.unwrap();
    chats::marcar_trabajo(&b.pool, ORG, &grupo, None)
        .await
        .unwrap();

    // Primera vuelta de trabajo: solo 30 fotos; las otras 15 quedan pendientes sin error.
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!((r.mensajes, r.adjuntos), (0, 30));
    let pendientes = "SELECT COUNT(*) FROM wa_adjuntos WHERE huella IS NULL AND error IS NULL";
    assert_eq!(b.contar(pendientes).await, 15);
    let lista = chats::mensajes(&b.pool, &grupo.id, None, 100)
        .await
        .unwrap();
    assert_eq!(lista.iter().filter(|m| !m.bajado).count(), 15);

    // La siguiente vuelta baja las que faltaban.
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!((r.mensajes, r.adjuntos), (0, 15));
    assert_eq!(b.contar(pendientes).await, 0);
}

/// Paso 4.6a: con poco espacio en el disco, los mensajes se guardan igual y los archivos esperan (sin gastar
/// intentos ni pedírselos al canal); con espacio otra vez, se bajan solos.
#[tokio::test]
async fn con_poco_espacio_los_mensajes_siguen_y_los_archivos_esperan() {
    let b = banco().await;
    let mut c = canal();
    revisar(&b.destino(), &mut c).await.unwrap();
    let grupo = chats::buscar(&b.pool, ORG, "comit").await.unwrap();
    chats::marcar_trabajo(&b.pool, ORG, &grupo, None)
        .await
        .unwrap();
    nucleo::disco::simular(b.datos.raiz(), Some(nucleo::disco::PARAR - 1));
    // Llega un mensaje nuevo mientras queda poco espacio: se guarda igual.
    c.mensajes
        .get_mut(GRUPO)
        .unwrap()
        .push(texto("M5", 0, 1, "Llegó el concreto"));
    c.pedidos.clear();
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!((r.adjuntos, r.adjuntos_fallidos), (0, 0));
    assert!(
        c.pedidos.iter().any(|(chat, _)| chat == GRUPO),
        "la revisión no se detuvo: pidió los mensajes del grupo"
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_mensajes WHERE canal_id = 'M5'")
            .await,
        1,
        "el mensaje nuevo se guardó"
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_adjuntos WHERE error IS NOT NULL OR intentos > 0")
            .await,
        0,
        "no gasta intentos"
    );
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 8);
    nucleo::disco::simular(b.datos.raiz(), None);
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(r.adjuntos, 2);
}

/// Versión 0.3.6 (n.º 422): un archivo que WhatsApp ya borró (410 o 403) no se vuelve a pedir en cada vuelta; queda
/// para «Pedir a quien lo envió» o «Intentar otra vez». Los demás errores se reintentan con espera creciente.
#[tokio::test]
async fn un_archivo_que_whatsapp_ya_borro_no_se_pide_otra_vez() {
    let b = banco().await;
    let mut c = canal();
    // M2 ya no está en WhatsApp; el acta (M3) falla por otra cosa (como sin señal).
    c.archivos.remove("M2");
    c.vencidos.push("M2".into());
    revisar(&b.destino(), &mut c).await.unwrap();
    let grupo = chats::buscar(&b.pool, ORG, "comité").await.unwrap();
    chats::marcar_trabajo(&b.pool, ORG, &grupo, Some(&b.contrato("C001").await))
        .await
        .unwrap();
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(
        r,
        Resumen {
            adjuntos: 1,
            adjuntos_fallidos: 1,
            adjuntos_vencidos: 1,
            ..Resumen::default()
        }
    );
    let (error, intentos, proximo): (String, i64, Option<String>) = sqlx::query_as(
        "SELECT a.error, a.intentos, a.proximo FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id
         WHERE m.canal_id = 'M2'",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    assert!(error.contains("ya no está en WhatsApp"), "{error}");
    assert_eq!((intentos, proximo), (5, None), "no se reintenta solo");
    // Pasa el tiempo varias veces: el acta se reintenta (con su espera), el vencido nunca.
    for _ in 0..3 {
        b.paso_el_tiempo().await;
        revisar(&b.destino(), &mut c).await.unwrap();
    }
    assert_eq!(c.bajados["M2"], 1, "pedido una sola vez");
    assert_eq!(c.bajados["M3"], 4, "el otro error sí se reintenta");
    // «Pedir a quien lo envió» (o «Intentar otra vez») lo vuelve a la cola, y si WhatsApp lo volvió a subir, baja.
    let id: String = sqlx::query_scalar(
        "SELECT a.id FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id WHERE m.canal_id = 'M2'",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    chats::pedir_archivo(&b.pool, ORG, &id).await.unwrap();
    c.vencidos.clear();
    c.archivos.insert("M2".into(), b"\xFF\xD8foto".to_vec());
    let r = revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!((r.adjuntos, r.adjuntos_vencidos), (1, 0));
}

/// Versión 3.8: un archivo que el usuario mandó desde su celular se guarda y se baja igual que uno que llega de otra
/// persona (en un chat de trabajo, solo; en uno que no, «a pedido», como los demás).
#[tokio::test]
async fn un_archivo_que_manda_el_usuario_se_baja_igual_que_los_que_llegan() {
    let b = banco().await;
    let mut c = Falso::default();
    let mut mio = con_medio("U1", 1, "document", Some("Acta propia.pdf"));
    mio.mio = true;
    mio.remitente_nombre = None;
    c.chat(
        GRUPO,
        "Obra C001 · Comité",
        vec![mio, con_medio("O1", 1, "document", Some("De otro.pdf"))],
    );
    c.archivos.insert("U1".into(), b"%PDF-propio".to_vec());
    c.archivos.insert("O1".into(), b"%PDF-otro".to_vec());
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_adjuntos WHERE a_pedido = 1 AND huella IS NULL")
            .await,
        2,
        "sin decidir: los dos a pedido"
    );
    let grupo = chats::buscar(&b.pool, ORG, "comité").await.unwrap();
    chats::marcar_trabajo(&b.pool, ORG, &grupo, None)
        .await
        .unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();
    let m = chats::mensajes(&b.pool, &grupo.id, None, 10).await.unwrap();
    let propio = m.iter().find(|x| x.mio).unwrap();
    assert!(propio.bajado && !propio.a_pedido, "{propio:?}");
    assert_eq!(
        std::fs::read(b.datos.raiz().join(propio.ruta.as_deref().unwrap())).unwrap(),
        b"%PDF-propio"
    );
    assert!(m.iter().filter(|x| !x.mio).all(|x| x.bajado));
}
