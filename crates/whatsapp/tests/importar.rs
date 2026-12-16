//! Paso 4.6c: importar el «Exportar chat» de WhatsApp. Exportaciones inventadas (Android y iPhone, español e
//! inglés, con y sin archivos), escritas aquí mismo en una carpeta temporal. Nada real.

mod comun;

use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset, TimeDelta, Utc};
use comun::{Banco, Falso, ORG, banco, con_medio, hace, texto};
use whatsapp::Mensaje;
use whatsapp::importar::{Pedido, importar, revisar};
use whatsapp::sincronizar::revisar as sincronizar;

/// La hora de Colombia (la del PC en las pruebas).
fn colombia() -> FixedOffset {
    FixedOffset::west_opt(5 * 3600).unwrap()
}

/// Una foto de 1×1 punto (PNG de verdad); `variante` la cambia para que sea otro archivo.
fn foto(variante: u8) -> Vec<u8> {
    let mut png = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8,
        0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    png.push(variante);
    png
}

/// Renglón de Android en español: «15/12/26, 10:31 - Autor: texto» con la hora del celular.
fn android(f: DateTime<Utc>, zona: FixedOffset, autor: &str, texto: &str) -> String {
    format!(
        "{} - {autor}: {texto}\n",
        f.with_timezone(&zona).format("%d/%m/%y, %H:%M")
    )
}

fn escribir(dir: &Path, nombre: &str, contenido: &str) -> PathBuf {
    let ruta = dir.join(nombre);
    std::fs::write(&ruta, contenido).unwrap();
    ruta
}

fn zip(dir: &Path, nombre: &str, archivos: &[(&str, &[u8])]) -> PathBuf {
    let ruta = dir.join(nombre);
    let mut z = zip::ZipWriter::new(std::fs::File::create(&ruta).unwrap());
    for (n, bytes) in archivos {
        z.start_file(*n, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(bytes).unwrap();
    }
    z.finish().unwrap();
    ruta
}

fn pedido(ruta: &Path) -> Pedido {
    Pedido {
        ruta: ruta.display().to_string(),
        ..Pedido::default()
    }
}

async fn mensajes_de(
    b: &Banco,
    chat_id: &str,
) -> Vec<(String, String, bool, String, String, String)> {
    sqlx::query_as(
        "SELECT canal_id, remitente, mio, texto, tipo, origen FROM wa_mensajes WHERE chat_id = ? ORDER BY fecha, rowid",
    )
    .bind(chat_id)
    .fetch_all(&b.pool)
    .await
    .unwrap()
}

async fn chat_de(b: &Banco, canal: &str) -> String {
    sqlx::query_scalar("SELECT id FROM wa_chats WHERE canal_id = ?")
        .bind(canal)
        .fetch_one(&b.pool)
        .await
        .unwrap()
}

fn archivos_en(dir: &Path) -> usize {
    if !dir.exists() {
        return 0;
    }
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            if e.file_type().unwrap().is_dir() {
                archivos_en(&e.path())
            } else {
                1
            }
        })
        .sum()
}

#[tokio::test]
async fn android_en_espanol_entra_completo_y_otra_vez_no_repite_nada() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let t = "15/12/26, 09:05 - Los mensajes y las llamadas están cifrados de extremo a extremo. Toca para obtener más información.\n\
             15/12/26, 09:06 - Residente: Buenos días, mañana fundimos la placa\n\
             del segundo piso\n\
             15/12/26, 09:07 - Yo Prueba: Perfecto\n\
             15/12/26, 09:07 - Yo Prueba: ok\n\
             15/12/26, 09:07 - Yo Prueba: ok\n\
             15/12/26, 09:08 - Residente: <Multimedia omitido>\n\
             15/12/26, 09:09 - Residente: Se eliminó este mensaje\n\
             15/12/26, 09:10 - Residente: Quedó a las 7 <Se editó este mensaje.>\n";
    let ruta = escribir(tmp.path(), "Chat de WhatsApp con Residente.txt", t);

    let v = revisar(&b.destino(), &ruta, None).await.unwrap();
    assert_eq!(v.nombre.as_deref(), Some("Residente"));
    assert_eq!(
        (v.mensajes, v.sistema, v.eliminados, v.omitidos),
        (6, 1, 1, 1)
    );
    assert_eq!(v.autores[0].nombre, "Residente");
    assert_eq!(
        v.yo.as_deref(),
        Some("Yo Prueba"),
        "en un chat de una persona, el otro autor"
    );
    assert!(v.chat_propuesto.is_none() && !v.es_grupo);

    let p = Pedido {
        yo: v.yo.clone(),
        ..pedido(&ruta)
    };
    let h = importar(&b.destino(), &p, &colombia()).await.unwrap();
    assert_eq!(
        (
            h.resumen.nuevos,
            h.resumen.ya_estaban,
            h.sistema,
            h.eliminados
        ),
        (6, 0, 1, 1)
    );
    let m = mensajes_de(&b, &h.chat_id).await;
    assert_eq!(m.len(), 6);
    assert_eq!(
        m[0].3,
        "Buenos días, mañana fundimos la placa\ndel segundo piso"
    );
    assert!(m[0].0.starts_with("exportacion:") && m[0].5 == "exportacion");
    assert!(m[1].2 && m[2].2 && m[3].2, "los del usuario quedan propios");
    assert_eq!((m[4].4.as_str(), m[4].3.as_str()), ("medio", ""));
    assert_eq!(m[5].3, "Quedó a las 7");
    // «<Se editó este mensaje.>» queda marcado (con la hora del mensaje: la exportación no dice cuándo se editó).
    let editados: Vec<(String, String)> = sqlx::query_as(
        "SELECT texto, fecha FROM wa_mensajes WHERE chat_id = ? AND editado IS NOT NULL AND editado = fecha",
    )
    .bind(&h.chat_id)
    .fetch_all(&b.pool)
    .await
    .unwrap();
    assert_eq!(
        editados,
        [(
            "Quedó a las 7".to_string(),
            "2026-12-15T14:10:00Z".to_string()
        )]
    );
    // La hora de Colombia queda en UTC.
    let fecha: String = sqlx::query_scalar("SELECT MIN(fecha) FROM wa_mensajes WHERE chat_id = ?")
        .bind(&h.chat_id)
        .fetch_one(&b.pool)
        .await
        .unwrap();
    assert_eq!(fecha, "2026-12-15T14:06:00Z");
    // El chat nuevo no tiene dirección de WhatsApp: no se le puede escribir.
    let canal: String = sqlx::query_scalar("SELECT canal_id FROM wa_chats WHERE id = ?")
        .bind(&h.chat_id)
        .fetch_one(&b.pool)
        .await
        .unwrap();
    assert!(canal.starts_with("importado:"));

    // Otra vez el mismo archivo, ahora sobre el chat que quedó: nada nuevo.
    let v = revisar(&b.destino(), &ruta, None).await.unwrap();
    assert_eq!(v.chat_propuesto.as_deref(), Some(h.chat_id.as_str()));
    let p = Pedido {
        chat_id: Some(h.chat_id.clone()),
        yo: v.yo.clone(),
        ..pedido(&ruta)
    };
    let h2 = importar(&b.destino(), &p, &colombia()).await.unwrap();
    assert_eq!(
        (
            h2.resumen.nuevos,
            h2.resumen.ya_estaban,
            h2.resumen.juntados
        ),
        (0, 6, 0)
    );
    assert_eq!(mensajes_de(&b, &h.chat_id).await.len(), 6);
    // Y queda en el buscador.
    let hallados = nucleo::busqueda::buscar(&b.pool, ORG, "fundimos", None, 10)
        .await
        .unwrap();
    assert_eq!(hallados.len(), 1);
}

#[tokio::test]
async fn zip_de_android_con_fotos_sin_repetir_archivos() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let t = "15/12/2026, 10:31\u{202F}a.\u{202F}m. - +57 300 0000003: IMG-20261215-WA0001.jpg (archivo adjunto)\n\
             Vaciado columna C4\n\
             15/12/2026, 10:32\u{202F}a.\u{202F}m. - +57 300 0000003: IMG-20261215-WA0002.jpg (archivo adjunto)\n\
             15/12/2026, 10:33\u{202F}a.\u{202F}m. - +57 300 0000003: Acta 7.pdf (archivo adjunto)\n\
             15/12/2026, 10:34\u{202F}a.\u{202F}m. - +57 300 0000003: PTT-20261215-WA0003.opus (archivo adjunto)\n";
    let ruta = zip(
        tmp.path(),
        "WhatsApp Chat with +57 300 0000003.zip",
        &[
            ("Chat de WhatsApp con +57 300 0000003.txt", t.as_bytes()),
            ("IMG-20261215-WA0001.jpg", &foto(1)),
            // La misma foto reenviada: un solo archivo en la carpeta.
            ("IMG-20261215-WA0002.jpg", &foto(1)),
            ("Acta 7.pdf", b"%PDF-1.4 acta inventada"),
        ],
    );
    let v = revisar(&b.destino(), &ruta, None).await.unwrap();
    assert_eq!(
        (v.archivos, v.archivos_faltan),
        (3, 1),
        "el audio no venía en el .zip"
    );
    let h = importar(&b.destino(), &pedido(&ruta), &colombia())
        .await
        .unwrap();
    assert_eq!(
        (h.resumen.nuevos, h.resumen.archivos, h.archivos_faltan),
        (4, 3, 1)
    );
    // El chat nuevo de un número queda con su dirección de WhatsApp (el motor lo reconoce después).
    let chat = chat_de(&b, "573000000003@s.whatsapp.net").await;
    assert_eq!(chat, h.chat_id);
    let m = mensajes_de(&b, &chat).await;
    assert_eq!(m[0].1, "573000000003");
    assert_eq!(
        (m[0].3.as_str(), m[0].4.as_str()),
        ("Vaciado columna C4", "image")
    );
    assert_eq!((m[2].4.as_str(), m[3].4.as_str()), ("document", "audio"));
    let medios = b.datos.raiz().join("whatsapp/medios");
    assert_eq!(
        archivos_en(&medios),
        2,
        "foto (una vez) y acta; sin carpeta de paso"
    );
    let rutas: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT ruta, huella FROM wa_adjuntos ORDER BY nombre")
            .fetch_all(&b.pool)
            .await
            .unwrap();
    assert_eq!(rutas.len(), 3);
    assert!(
        rutas
            .iter()
            .all(|(r, h)| h.is_some() && b.datos.raiz().join(r).is_file())
    );
    assert!(
        rutas[0]
            .0
            .starts_with("whatsapp/medios/573000000003@s.whatsapp.net/2026-12/")
    );

    // Otra vez: nada nuevo ni archivos de más.
    let p = Pedido {
        chat_id: Some(chat.clone()),
        ..pedido(&ruta)
    };
    let h = importar(&b.destino(), &p, &colombia()).await.unwrap();
    assert_eq!(
        (h.resumen.nuevos, h.resumen.ya_estaban, h.resumen.archivos),
        (0, 4, 0)
    );
    assert_eq!(archivos_en(&medios), 2);
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_adjuntos").await, 3);
}

#[tokio::test]
async fn sin_archivos_primero_y_con_archivos_despues_completa_las_fotos() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let sin = "15/12/26, 10:31 - Maestro: <Multimedia omitido>\n15/12/26, 10:32 - Maestro: listo\n";
    let con = "15/12/26, 10:31 - Maestro: IMG-20261215-WA0001.jpg (archivo adjunto)\n15/12/26, 10:32 - Maestro: listo\n";
    let r1 = escribir(tmp.path(), "Chat de WhatsApp con Maestro.txt", sin);
    let h = importar(&b.destino(), &pedido(&r1), &colombia())
        .await
        .unwrap();
    assert_eq!(h.resumen.nuevos, 2);
    let r2 = zip(
        tmp.path(),
        "Chat de WhatsApp con Maestro.zip",
        &[
            ("Chat de WhatsApp con Maestro.txt", con.as_bytes()),
            ("IMG-20261215-WA0001.jpg", &foto(2)),
        ],
    );
    let p = Pedido {
        chat_id: Some(h.chat_id.clone()),
        ..pedido(&r2)
    };
    let h2 = importar(&b.destino(), &p, &colombia()).await.unwrap();
    assert_eq!(
        (
            h2.resumen.nuevos,
            h2.resumen.ya_estaban,
            h2.resumen.archivos
        ),
        (0, 2, 1)
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_adjuntos WHERE huella IS NOT NULL")
            .await,
        1
    );
    // Lo que era «<Multimedia omitido>» ya se sabe qué es: se ve como foto.
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_mensajes WHERE tipo = 'image'")
            .await,
        1
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_adjuntos WHERE tipo = 'image'")
            .await,
        1
    );
}

#[tokio::test]
async fn iphone_en_espanol_y_en_ingles_con_archivos() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let es = "[15/12/26, 10:31:59] Obra C001 · Comité: \u{200E}Los mensajes y las llamadas están cifrados de extremo a extremo.\n\
              [15/12/26, 10:32:01] Residente: \u{200E}<adjunto: 00000012-PHOTO-2026-12-15-10-32-01.jpg>\n\
              [15/12/26, 10:33:00] ~\u{202F}Maestro: Vamos con\n\
              la segunda losa\n\
              [15/12/26, 10:34:00] Residente: \u{200E}audio omitido\n\
              [15/12/26, 10:35:00] Interventor Prueba: Recibido\n";
    let ruta = zip(
        tmp.path(),
        "WhatsApp Chat - Obra C001 · Comité.zip",
        &[
            ("_chat.txt", es.as_bytes()),
            ("00000012-PHOTO-2026-12-15-10-32-01.jpg", &foto(3)),
        ],
    );
    let v = revisar(&b.destino(), &ruta, None).await.unwrap();
    assert_eq!(v.nombre.as_deref(), Some("Obra C001 · Comité"));
    assert!(v.es_grupo, "tres autores");
    assert_eq!((v.mensajes, v.sistema, v.archivos), (4, 1, 1));
    let p = Pedido {
        es_grupo: true,
        yo: Some("Interventor Prueba".into()),
        ..pedido(&ruta)
    };
    let h = importar(&b.destino(), &p, &colombia()).await.unwrap();
    assert_eq!((h.resumen.nuevos, h.resumen.archivos), (4, 1));
    let m = mensajes_de(&b, &h.chat_id).await;
    assert_eq!(m[1].1, "Maestro", "sin número conocido queda el nombre");
    assert_eq!(m[1].3, "Vamos con\nla segunda losa");
    assert_eq!(m[2].4, "audio");
    assert!(m[3].2);
    let fecha: String = sqlx::query_scalar("SELECT MIN(fecha) FROM wa_mensajes WHERE chat_id = ?")
        .bind(&h.chat_id)
        .fetch_one(&b.pool)
        .await
        .unwrap();
    assert_eq!(fecha, "2026-12-15T15:32:01Z", "el iPhone trae los segundos");

    let en = "[12/15/26, 9:00:05\u{202F}PM] John Doe: \u{200E}<attached: 00000020-VIDEO-2026-12-15-21-00-05.mp4>\n\
              [12/15/26, 9:01:00\u{202F}PM] John Doe: \u{200E}This message was deleted.\n\
              [12/15/26, 9:02:00\u{202F}PM] Me Test: See you <This message was edited>\n";
    let ruta = zip(
        tmp.path(),
        "WhatsApp Chat - John Doe.zip",
        &[
            ("_chat.txt", en.as_bytes()),
            ("00000020-VIDEO-2026-12-15-21-00-05.mp4", b"video inventado"),
        ],
    );
    let v = revisar(&b.destino(), &ruta, None).await.unwrap();
    assert_eq!(v.yo.as_deref(), Some("Me Test"));
    let p = Pedido {
        yo: v.yo,
        ..pedido(&ruta)
    };
    let h = importar(&b.destino(), &p, &colombia()).await.unwrap();
    assert_eq!(
        (h.resumen.nuevos, h.eliminados, h.resumen.archivos),
        (2, 1, 1)
    );
    let m = mensajes_de(&b, &h.chat_id).await;
    assert_eq!(
        (m[0].4.as_str(), m[1].3.as_str(), m[1].2),
        ("video", "See you", true)
    );
}

#[tokio::test]
async fn sobre_un_chat_con_mensajes_del_motor_no_repite_nada() {
    let b = banco().await;
    const PROVEEDOR: &str = "573000000002@s.whatsapp.net";
    let mut c = Falso::default();
    let mut mio = texto("M2", 2, 0, "Gracias, la reviso hoy");
    mio.mio = true;
    mio.remitente = "573000000009".into();
    mio.remitente_nombre = None;
    mio.fecha = hace(2, 0) + TimeDelta::seconds(5);
    let mut foto_motor = con_medio("M3", 1, "image", None);
    foto_motor.texto = "Despacho de hoy".into();
    let motor: Vec<Mensaje> = vec![
        texto("M1", 2, 1, "Le envío la cotización del concreto"),
        mio,
        foto_motor,
    ];
    c.chat(PROVEEDOR, "Proveedor concretos", motor.clone());
    sincronizar(&b.destino(), &mut c).await.unwrap();
    let chat = chat_de(&b, PROVEEDOR).await;
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_adjuntos WHERE huella IS NULL AND a_pedido = 1")
            .await,
        1
    );

    // La exportación trae lo mismo (sin segundos, en hora de Colombia), más mensajes viejos, y la foto.
    let z = colombia();
    let viejo = hace(20, 0);
    let mut t = String::new();
    t += &android(
        viejo,
        z,
        "Proveedor concretos",
        "Buenas, ¿qué resistencia necesita?",
    );
    t += &android(viejo + TimeDelta::minutes(3), z, "Yo Prueba", "3000 psi");
    t += &android(
        motor[0].fecha,
        z,
        "Proveedor concretos",
        "Le envío la cotización del concreto",
    );
    t += &android(motor[1].fecha, z, "Yo Prueba", "Gracias, la reviso hoy");
    t += &android(
        motor[2].fecha,
        z,
        "Proveedor concretos",
        "IMG-20261214-WA0001.jpg (archivo adjunto)\nDespacho de hoy",
    );
    let tmp = tempfile::tempdir().unwrap();
    let ruta = zip(
        tmp.path(),
        "WhatsApp Chat with Proveedor concretos.zip",
        &[
            ("WhatsApp Chat with Proveedor concretos.txt", t.as_bytes()),
            ("IMG-20261214-WA0001.jpg", &foto(4)),
        ],
    );
    let v = revisar(&b.destino(), &ruta, None).await.unwrap();
    assert_eq!(
        v.chat_propuesto.as_deref(),
        Some(chat.as_str()),
        "mismo nombre"
    );
    assert_eq!(
        v.yo.as_deref(),
        Some("Yo Prueba"),
        "escribió lo mismo que lo propio del chat"
    );
    let p = Pedido {
        chat_id: v.chat_propuesto.clone(),
        yo: v.yo.clone(),
        ..pedido(&ruta)
    };
    let h = importar(&b.destino(), &p, &z).await.unwrap();
    assert_eq!(
        (h.resumen.nuevos, h.resumen.juntados, h.resumen.archivos),
        (2, 3, 1)
    );
    let m = mensajes_de(&b, &chat).await;
    assert_eq!(m.len(), 5);
    let ids: Vec<&str> = m.iter().map(|x| x.0.as_str()).collect();
    assert!(ids.contains(&"M1") && ids.contains(&"M2") && ids.contains(&"M3"));
    assert_eq!(
        m[0].1, "573000000002",
        "lo viejo del contacto, con su número"
    );
    // La foto del motor, que estaba «a pedido», quedó con la de la exportación.
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_adjuntos WHERE huella IS NOT NULL AND a_pedido = 0")
            .await,
        1
    );
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_adjuntos").await, 1);
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_juntados").await, 5);

    // El motor vuelve a leer: nada se repite.
    sincronizar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(mensajes_de(&b, &chat).await.len(), 5);
    let h = importar(&b.destino(), &p, &z).await.unwrap();
    assert_eq!((h.resumen.nuevos, h.resumen.ya_estaban), (0, 5));
}

#[tokio::test]
async fn el_celular_en_otra_zona_horaria_se_corrige() {
    let b = banco().await;
    const OBRA: &str = "573000000005@s.whatsapp.net";
    let mut c = Falso::default();
    c.chat(
        OBRA,
        "Almacenista",
        vec![
            texto("A1", 3, 2, "Llegaron 40 bultos de cemento"),
            texto("A2", 3, 1, "Faltan las varillas de media"),
            texto("A3", 3, 0, "Mañana llega el resto"),
        ],
    );
    sincronizar(&b.destino(), &mut c).await.unwrap();
    // El celular estaba en UTC-8 y el PC en Colombia (UTC-5): la exportación queda 3 horas antes.
    let celular = FixedOffset::west_opt(8 * 3600).unwrap();
    let mut t = String::new();
    for m in &c.mensajes[OBRA] {
        t += &android(m.fecha, celular, "Almacenista", &m.texto);
    }
    let tmp = tempfile::tempdir().unwrap();
    let ruta = escribir(tmp.path(), "Chat de WhatsApp con Almacenista.txt", &t);
    let p = Pedido {
        chat_id: Some(chat_de(&b, OBRA).await),
        ..pedido(&ruta)
    };
    let h = importar(&b.destino(), &p, &colombia()).await.unwrap();
    assert_eq!(
        (h.resumen.nuevos, h.resumen.juntados, h.resumen.zona_minutos),
        (0, 3, 180)
    );
}

#[tokio::test]
async fn lo_que_llega_despues_por_el_motor_toma_lo_importado() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let cuando = hace(1, 0);
    let t = android(
        cuando,
        colombia(),
        "+57 300 0000006",
        "Ya salió la volqueta",
    ) + &android(
        cuando + TimeDelta::minutes(1),
        colombia(),
        "+57 300 0000006",
        "IMG-1.jpg (archivo adjunto)",
    );
    let ruta = escribir(tmp.path(), "Chat de WhatsApp con +57 300 0000006.txt", &t);
    escribir(tmp.path(), "IMG-1.jpg", "foto de la volqueta");
    // Con un .txt suelto se dice qué archivos se toman de su carpeta.
    let v = revisar(&b.destino(), &ruta, None).await.unwrap();
    assert_eq!(
        (v.de_la_carpeta, v.de_la_carpeta_mas),
        (vec!["IMG-1.jpg".to_string()], 0)
    );
    let h = importar(&b.destino(), &pedido(&ruta), &colombia())
        .await
        .unwrap();
    assert_eq!(
        (h.resumen.nuevos, h.resumen.archivos),
        (2, 1),
        "la foto, de la carpeta del .txt"
    );

    // El motor trae el mismo mensaje (con su id y sus segundos) y uno nuevo.
    const CHAT: &str = "573000000006@s.whatsapp.net";
    let mut del_motor = texto("REAL1", 1, 0, "Ya salió la volqueta");
    del_motor.remitente = "573000000006".into();
    del_motor.fecha = cuando + TimeDelta::seconds(40);
    let mut foto_motor = con_medio("REAL2", 1, "image", Some("foto.jpg"));
    foto_motor.fecha = cuando + TimeDelta::minutes(1) + TimeDelta::seconds(10);
    let mut c = Falso::default();
    c.chat(
        CHAT,
        "Volquetero",
        vec![
            del_motor,
            foto_motor,
            texto("REAL3", 0, 1, "Llegué a la obra"),
        ],
    );
    sincronizar(&b.destino(), &mut c).await.unwrap();
    let m = mensajes_de(&b, &h.chat_id).await;
    assert_eq!(m.len(), 3, "{m:?}");
    assert_eq!(
        m.iter()
            .map(|x| (x.0.as_str(), x.5.as_str()))
            .collect::<Vec<_>>(),
        [
            ("REAL1", "exportacion"),
            ("REAL2", "exportacion"),
            ("REAL3", "motor")
        ]
    );
    // La foto ya estaba: no queda otra para bajar.
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_adjuntos").await, 1);
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_juntados WHERE origen = 'motor'")
            .await,
        2
    );
}

#[tokio::test]
async fn en_un_grupo_los_nombres_se_vuelven_numeros_cuando_se_puede() {
    let b = banco().await;
    const GRUPO: &str = "120000000000000005@g.us";
    let mut c = Falso::default();
    let mut del_maestro = texto("G2", 2, 0, "Se necesita más formaleta");
    del_maestro.remitente = "570000000004".into();
    del_maestro.remitente_nombre = Some("Pepe".into());
    c.chat(
        GRUPO,
        "Obra C001",
        vec![
            texto("G1", 2, 1, "Arrancamos el muro de contención"),
            del_maestro,
        ],
    );
    sincronizar(&b.destino(), &mut c).await.unwrap();
    // Personas: «Topógrafo» tiene su número.
    sqlx::query("INSERT INTO personas (id, organizacion_id, nombre, creada) VALUES ('p1', ?, 'Topógrafo', '2026-12-15')")
        .bind(ORG)
        .execute(&b.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO persona_contactos (organizacion_id, persona_id, tipo, valor, origen, creado)
         VALUES (?, 'p1', 'wa', '570000000007', 'manual', '2026-12-15')",
    )
    .bind(ORG)
    .execute(&b.pool)
    .await
    .unwrap();
    let z = colombia();
    let m = &c.mensajes[GRUPO];
    let mut t = android(
        m[0].fecha,
        z,
        "Ing. Residente",
        "Arrancamos el muro de contención",
    );
    t += &android(m[1].fecha, z, "Maestro Pepe", "Se necesita más formaleta");
    t += &android(
        m[1].fecha + TimeDelta::minutes(5),
        z,
        "Ing. Residente",
        "Pidan 20 tableros",
    );
    t += &android(
        m[1].fecha + TimeDelta::minutes(6),
        z,
        "Topógrafo",
        "Mañana replanteo",
    );
    t += &android(
        m[1].fecha + TimeDelta::minutes(7),
        z,
        "Desconocido",
        "Saludos",
    );
    let tmp = tempfile::tempdir().unwrap();
    let ruta = escribir(tmp.path(), "Chat de WhatsApp con Obra C001.txt", &t);
    let chat = chat_de(&b, GRUPO).await;
    let p = Pedido {
        chat_id: Some(chat.clone()),
        ..pedido(&ruta)
    };
    let h = importar(&b.destino(), &p, &z).await.unwrap();
    assert_eq!((h.resumen.nuevos, h.resumen.juntados), (3, 2));
    let quienes: Vec<String> = mensajes_de(&b, &chat)
        .await
        .into_iter()
        .map(|x| x.1)
        .collect();
    assert_eq!(
        quienes,
        [
            "570000000001",
            "570000000004",
            "570000000001",
            "570000000007",
            "Desconocido"
        ]
    );
}

#[tokio::test]
async fn un_zip_que_se_sale_de_su_carpeta_se_rechaza_sin_tocar_nada() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let t = "15/12/26, 10:31 - Alguien: IMG-1.jpg (archivo adjunto)\n";
    for malo in ["../IMG-1.jpg", "a/../../fuera.txt", "/raiz.jpg"] {
        let ruta = zip(
            tmp.path(),
            "malo.zip",
            &[("_chat.txt", t.as_bytes()), (malo, &foto(9))],
        );
        let e = revisar(&b.destino(), &ruta, None).await.unwrap_err();
        assert!(
            e.to_string().contains("se sale de su carpeta"),
            "{malo}: {e}"
        );
        assert!(
            importar(&b.destino(), &pedido(&ruta), &colombia())
                .await
                .is_err()
        );
    }
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_chats").await, 0);
    assert_eq!(archivos_en(&b.datos.raiz().join("whatsapp")), 0);
    assert!(!tmp.path().parent().unwrap().join("fuera.txt").exists());
    // Ni un .zip roto ni un archivo que no es un chat.
    let roto = escribir(tmp.path(), "roto.zip", "esto no es un zip");
    assert!(revisar(&b.destino(), &roto, None).await.is_err());
    let otro = escribir(tmp.path(), "notas.txt", "lista de compras\nhuevos\n");
    assert!(revisar(&b.destino(), &otro, None).await.is_err());
}

#[tokio::test]
async fn nombres_de_archivo_raros_quedan_seguros() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    // Un nombre con el carácter que voltea el texto (decisión 144) y otro con caracteres que Windows no acepta.
    let raro = "factura\u{202E}fdp.exe";
    let t = format!(
        "15/12/26, 10:31 - Alguien: {raro} (archivo adjunto)\n15/12/26, 10:32 - Alguien: a?b*.pdf (archivo adjunto)\n"
    );
    let ruta = zip(
        tmp.path(),
        "Chat de WhatsApp con Alguien.zip",
        &[
            ("_chat.txt", t.as_bytes()),
            (raro, b"uno"),
            ("a?b*.pdf", b"dos"),
        ],
    );
    let h = importar(&b.destino(), &pedido(&ruta), &colombia())
        .await
        .unwrap();
    assert_eq!(h.resumen.archivos, 2);
    let rutas: Vec<String> = sqlx::query_scalar("SELECT ruta FROM wa_adjuntos")
        .fetch_all(&b.pool)
        .await
        .unwrap();
    for r in &rutas {
        assert!(
            !r.contains('\u{202E}') && !r.contains('?') && !r.contains('*'),
            "{r}"
        );
        assert!(b.datos.raiz().join(r).is_file());
    }
}

#[tokio::test]
async fn la_migracion_anota_el_origen_y_borra_en_cascada() {
    let b = banco().await;
    let mut c = Falso::default();
    c.chat(
        "573000000008@s.whatsapp.net",
        "Alguien",
        vec![texto("X1", 1, 0, "hola")],
    );
    sincronizar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_mensajes WHERE origen = 'motor'")
            .await,
        1
    );
    let mal = sqlx::query("UPDATE wa_mensajes SET origen = 'otro'")
        .execute(&b.pool)
        .await;
    assert!(mal.is_err(), "solo motor, exportacion o cable");
    let tmp = tempfile::tempdir().unwrap();
    let ruta = escribir(tmp.path(), "x.txt", "15/12/26, 10:31 - Alguien: chao\n");
    let p = Pedido {
        chat_id: Some(chat_de(&b, "573000000008@s.whatsapp.net").await),
        ..pedido(&ruta)
    };
    importar(&b.destino(), &p, &colombia()).await.unwrap();
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_juntados").await, 1);
    // Quien borre mensajes (paso 4.5i) no tropieza con lo juntado.
    sqlx::query("DELETE FROM wa_mensajes WHERE origen = 'exportacion'")
        .execute(&b.pool)
        .await
        .unwrap();
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_juntados").await, 0);
}

#[tokio::test]
async fn lo_importado_no_avisa_como_nuevo_en_un_chat_vigilado() {
    let b = banco().await;
    const CHAT: &str = "573000000010@s.whatsapp.net";
    let mut c = Falso::default();
    c.chat(CHAT, "Residente", vec![texto("V1", 0, 3, "Buenas")]);
    sincronizar(&b.destino(), &mut c).await.unwrap();
    let chat = chat_de(&b, CHAT).await;
    whatsapp::chats::vigilar(&b.pool, ORG, &chat, true)
        .await
        .unwrap();
    // Mientras tanto llega algo a otro chat.
    c.chat(
        "573000000020@s.whatsapp.net",
        "Otro",
        vec![texto("O1", 0, 1, "De otro chat")],
    );
    sincronizar(&b.destino(), &mut c).await.unwrap();
    c.chats.remove(1);
    let tmp = tempfile::tempdir().unwrap();
    let t = android(
        hace(0, 2),
        colombia(),
        "Residente",
        "Esto vino en la exportación",
    );
    let ruta = escribir(tmp.path(), "x.txt", &t);
    let p = Pedido {
        chat_id: Some(chat),
        ..pedido(&ruta)
    };
    assert_eq!(
        importar(&b.destino(), &p, &colombia())
            .await
            .unwrap()
            .resumen
            .nuevos,
        1
    );
    assert!(
        whatsapp::chats::avisos(&b.pool, ORG)
            .await
            .unwrap()
            .is_empty()
    );
    // Lo que llega después por el motor sí avisa.
    c.chat(CHAT, "Residente", vec![texto("V2", 0, 0, "¿Ya vio?")]);
    c.chats.remove(0);
    sincronizar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(
        whatsapp::chats::avisos(&b.pool, ORG).await.unwrap().len(),
        1
    );
}

/// El comienzo de un minuto de hace un día (las exportaciones de Android no traen segundos).
fn minuto_de_ayer() -> DateTime<Utc> {
    let t = hace(1, 0).timestamp();
    DateTime::from_timestamp(t - t.rem_euclid(60), 0).unwrap()
}

fn huella(bytes: &[u8]) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(bytes))
}

/// La huella del archivo de cada mensaje (por su id de WhatsApp o el que le puso la importación).
async fn huellas(b: &Banco, chat_id: &str) -> Vec<(String, Option<String>)> {
    sqlx::query_as(
        "SELECT m.canal_id, a.huella FROM wa_mensajes m LEFT JOIN wa_adjuntos a ON a.mensaje_id = m.id
         WHERE m.chat_id = ? ORDER BY m.fecha, m.rowid",
    )
    .bind(chat_id)
    .fetch_all(&b.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn un_mensaje_que_el_motor_no_tiene_no_se_lleva_la_pareja_del_siguiente() {
    let b = banco().await;
    const CHAT: &str = "573000000011@s.whatsapp.net";
    let t0 = minuto_de_ayer();
    // El historial del motor empieza en «Gracias».
    let mut gracias = texto("R1", 0, 0, "Gracias");
    gracias.fecha = t0 + TimeDelta::seconds(130);
    let mut c = Falso::default();
    c.chat(CHAT, "Residente", vec![gracias]);
    sincronizar(&b.destino(), &mut c).await.unwrap();
    let chat = chat_de(&b, CHAT).await;
    let t = android(
        t0 + TimeDelta::minutes(1),
        colombia(),
        "Residente",
        "Mañana vaciamos",
    ) + &android(
        t0 + TimeDelta::minutes(2),
        colombia(),
        "Residente",
        "Gracias",
    );
    let tmp = tempfile::tempdir().unwrap();
    let ruta = escribir(tmp.path(), "Chat de WhatsApp con Residente.txt", &t);
    let p = Pedido {
        chat_id: Some(chat.clone()),
        ..pedido(&ruta)
    };
    let h = importar(&b.destino(), &p, &colombia()).await.unwrap();
    assert_eq!((h.resumen.nuevos, h.resumen.juntados), (1, 1));
    let textos: Vec<String> = mensajes_de(&b, &chat)
        .await
        .into_iter()
        .map(|m| m.3)
        .collect();
    assert_eq!(textos, ["Mañana vaciamos", "Gracias"]);
}

#[tokio::test]
async fn varias_fotos_en_el_mismo_minuto_quedan_cada_una_en_su_mensaje() {
    let b = banco().await;
    let t0 = minuto_de_ayer();
    // Chat de una persona: tres fotos sin descripción en un minuto, sin bajar (no es de trabajo).
    const CHAT: &str = "573000000012@s.whatsapp.net";
    let mut motor = Vec::new();
    for (id, s) in [("P1", 5), ("P2", 20), ("P3", 45)] {
        let mut m = con_medio(id, 0, "image", None);
        m.fecha = t0 + TimeDelta::seconds(s);
        motor.push(m);
    }
    // Grupo: la foto de Pepe se borró para todos; solo queda la de Juan.
    const GRUPO: &str = "120000000000000013@g.us";
    let mut de_juan = con_medio("GJ", 0, "image", None);
    de_juan.fecha = t0 + TimeDelta::seconds(40);
    de_juan.remitente = "570000000005".into();
    let mut c = Falso::default();
    c.chat(CHAT, "Residente", motor);
    c.chat(GRUPO, "Obra C013", vec![de_juan]);
    sincronizar(&b.destino(), &mut c).await.unwrap();

    let tmp = tempfile::tempdir().unwrap();
    let mut t = String::new();
    for n in 1..=3 {
        t += &android(
            t0,
            colombia(),
            "Residente",
            &format!("IMG-20261215-WA000{n}.jpg (archivo adjunto)"),
        );
    }
    let (f1, f2, f3) = (foto(11), foto(12), foto(13));
    let ruta = zip(
        tmp.path(),
        "Chat de WhatsApp con Residente.zip",
        &[
            ("Chat de WhatsApp con Residente.txt", t.as_bytes()),
            ("IMG-20261215-WA0001.jpg", &f1),
            ("IMG-20261215-WA0002.jpg", &f2),
            ("IMG-20261215-WA0003.jpg", &f3),
        ],
    );
    let chat = chat_de(&b, CHAT).await;
    let p = Pedido {
        chat_id: Some(chat.clone()),
        ..pedido(&ruta)
    };
    let h = importar(&b.destino(), &p, &colombia()).await.unwrap();
    assert_eq!((h.resumen.juntados, h.resumen.archivos), (3, 3));
    assert_eq!(
        huellas(&b, &chat).await,
        [
            ("P1".to_string(), Some(huella(&f1))),
            ("P2".to_string(), Some(huella(&f2))),
            ("P3".to_string(), Some(huella(&f3))),
        ]
    );

    let t = android(
        t0,
        colombia(),
        "+57 000 0000004",
        "IMG-A.jpg (archivo adjunto)",
    ) + &android(
        t0,
        colombia(),
        "+57 000 0000005",
        "IMG-B.jpg (archivo adjunto)",
    );
    let (fa, fb) = (foto(21), foto(22));
    let ruta = zip(
        tmp.path(),
        "Chat de WhatsApp con Obra C013.zip",
        &[
            ("Chat de WhatsApp con Obra C013.txt", t.as_bytes()),
            ("IMG-A.jpg", &fa),
            ("IMG-B.jpg", &fb),
        ],
    );
    let grupo = chat_de(&b, GRUPO).await;
    let p = Pedido {
        chat_id: Some(grupo.clone()),
        ..pedido(&ruta)
    };
    let h = importar(&b.destino(), &p, &colombia()).await.unwrap();
    assert_eq!((h.resumen.nuevos, h.resumen.juntados), (1, 1));
    let m = huellas(&b, &grupo).await;
    assert!(m.contains(&("GJ".to_string(), Some(huella(&fb)))), "{m:?}");
    assert_eq!(m.len(), 2);
}

#[tokio::test]
async fn lo_omitido_y_las_menciones_que_trae_despues_el_motor_no_se_repiten() {
    let b = banco().await;
    let t0 = minuto_de_ayer();
    let t = android(t0, colombia(), "+57 300 0000014", "<Multimedia omitido>")
        + &android(
            t0 + TimeDelta::minutes(1),
            colombia(),
            "+57 300 0000014",
            "@Juan Pérez revisa el acta",
        );
    let tmp = tempfile::tempdir().unwrap();
    let ruta = escribir(tmp.path(), "Chat de WhatsApp con +57 300 0000014.txt", &t);
    let h = importar(&b.destino(), &pedido(&ruta), &colombia())
        .await
        .unwrap();
    assert_eq!(h.resumen.nuevos, 2);

    // El motor trae la foto (con su descripción) y la mención con el número.
    let mut foto_motor = con_medio("F1", 0, "image", None);
    foto_motor.texto = "Fisura viga eje 3".into();
    foto_motor.remitente = "573000000014".into();
    foto_motor.fecha = t0 + TimeDelta::seconds(20);
    let mut mencion = texto("F2", 0, 0, "@570000000001 revisa el acta");
    mencion.remitente = "573000000014".into();
    mencion.fecha = t0 + TimeDelta::seconds(65);
    let mut c = Falso::default();
    c.chat(
        "573000000014@s.whatsapp.net",
        "Maestro",
        vec![foto_motor, mencion],
    );
    sincronizar(&b.destino(), &mut c).await.unwrap();
    let m = mensajes_de(&b, &h.chat_id).await;
    assert_eq!(m.len(), 2, "{m:?}");
    assert_eq!(
        (m[0].0.as_str(), m[0].3.as_str(), m[0].4.as_str()),
        ("F1", "Fisura viga eje 3", "image")
    );
    assert_eq!(m[1].0, "F2");
    // La descripción que llegó después también se busca.
    let r = nucleo::busqueda::buscar(&b.pool, ORG, "fisura", None, 10)
        .await
        .unwrap();
    assert_eq!(r.len(), 1);
}

#[tokio::test]
async fn en_un_grupo_el_motor_no_toma_la_foto_importada_de_otra_persona() {
    let b = banco().await;
    const GRUPO: &str = "120000000000000015@g.us";
    let mut c = Falso::default();
    c.chat(GRUPO, "Obra C015", vec![texto("G0", 2, 0, "Buenos días")]);
    sincronizar(&b.destino(), &mut c).await.unwrap();
    let grupo = chat_de(&b, GRUPO).await;
    let t0 = minuto_de_ayer();
    let t = android(
        t0,
        colombia(),
        "+57 000 0000004",
        "IMG-A.jpg (archivo adjunto)",
    ) + &android(
        t0,
        colombia(),
        "+57 000 0000005",
        "IMG-B.jpg (archivo adjunto)",
    );
    let (fa, fb) = (foto(31), foto(32));
    let tmp = tempfile::tempdir().unwrap();
    let ruta = zip(
        tmp.path(),
        "Chat de WhatsApp con Obra C015.zip",
        &[
            ("Chat de WhatsApp con Obra C015.txt", t.as_bytes()),
            ("IMG-A.jpg", &fa),
            ("IMG-B.jpg", &fb),
        ],
    );
    let p = Pedido {
        chat_id: Some(grupo.clone()),
        ..pedido(&ruta)
    };
    assert_eq!(
        importar(&b.destino(), &p, &colombia())
            .await
            .unwrap()
            .resumen
            .nuevos,
        2
    );
    // La de Pepe se borró para todos: el motor solo trae la de Juan.
    let mut de_juan = con_medio("GB", 0, "image", None);
    de_juan.remitente = "570000000005".into();
    de_juan.fecha = t0 + TimeDelta::seconds(40);
    c.chat(GRUPO, "Obra C015", vec![de_juan]);
    c.chats.remove(0);
    sincronizar(&b.destino(), &mut c).await.unwrap();
    let m = huellas(&b, &grupo).await;
    assert_eq!(m.len(), 3, "{m:?}");
    assert!(m.contains(&("GB".to_string(), Some(huella(&fb)))), "{m:?}");
    let quien: String = sqlx::query_scalar(
        "SELECT remitente FROM wa_mensajes WHERE chat_id = ? AND canal_id = 'GB'",
    )
    .bind(&grupo)
    .fetch_one(&b.pool)
    .await
    .unwrap();
    assert_eq!(quien, "570000000005");
}

#[tokio::test]
async fn en_un_chat_de_una_persona_hay_que_decir_cual_es_usted() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let t = "15/12/26, 10:31 - Juan: hola\n15/12/26, 10:32 - Ing. Pérez: buenas\n";
    let ruta = escribir(tmp.path(), "obra.txt", t);
    let p = Pedido {
        nombre: Some("Obra".into()),
        ..pedido(&ruta)
    };
    let e = importar(&b.destino(), &p, &colombia()).await.unwrap_err();
    assert!(e.to_string().contains("cuál de los autores"), "{e}");
    // No queda un chat vacío.
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_chats").await, 0);
    // En un grupo sí se puede no ser ninguno.
    let p = Pedido {
        es_grupo: true,
        ..p
    };
    assert_eq!(
        importar(&b.destino(), &p, &colombia())
            .await
            .unwrap()
            .resumen
            .nuevos,
        2
    );
}

#[tokio::test]
async fn un_archivo_nombrado_muchas_veces_se_saca_y_se_guarda_una_vez() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let t = "15/12/26, 10:31 - Alguien: IMG-1.jpg (archivo adjunto)\n\
             15/12/26, 10:32 - Alguien: IMG-1.jpg (archivo adjunto)\n\
             15/12/26, 10:33 - Alguien: IMG-1.jpg (archivo adjunto)\n";
    let ruta = zip(
        tmp.path(),
        "Chat de WhatsApp con Alguien.zip",
        &[("_chat.txt", t.as_bytes()), ("IMG-1.jpg", &foto(41))],
    );
    let h = importar(&b.destino(), &pedido(&ruta), &colombia())
        .await
        .unwrap();
    assert_eq!((h.resumen.nuevos, h.resumen.archivos), (3, 3));
    assert_eq!(
        b.contar("SELECT COUNT(DISTINCT ruta) FROM wa_adjuntos")
            .await,
        1
    );
    assert_eq!(
        archivos_en(&b.datos.raiz().join("whatsapp").join("medios")),
        1
    );
}

/// Cambia bytes de las cabeceras de una entrada del .zip (la local y la del directorio central).
fn cambiar_zip(ruta: &Path, nombre: &str, local: impl Fn(&mut [u8]), central: impl Fn(&mut [u8])) {
    let mut z = std::fs::read(ruta).unwrap();
    let n = nombre.as_bytes();
    let u16_en = |z: &[u8], i: usize| u16::from_le_bytes([z[i], z[i + 1]]) as usize;
    let mut i = 0;
    while i + 46 < z.len() {
        if z[i..i + 4] == [0x50, 0x4B, 0x03, 0x04]
            && z[i + 30..].starts_with(n)
            && u16_en(&z, i + 26) == n.len()
        {
            local(&mut z[i..i + 30]);
        }
        if z[i..i + 4] == [0x50, 0x4B, 0x01, 0x02]
            && z[i + 46..].starts_with(n)
            && u16_en(&z, i + 28) == n.len()
        {
            central(&mut z[i..i + 46]);
        }
        i += 1;
    }
    std::fs::write(ruta, z).unwrap();
}

#[tokio::test]
async fn un_zip_que_miente_su_tamano_o_tiene_clave_no_entra() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let t = "15/12/26, 10:31 - Alguien: IMG-1.jpg (archivo adjunto)\n";
    let armar = |nombre: &str| {
        let ruta = tmp.path().join(nombre);
        let mut z = zip::ZipWriter::new(std::fs::File::create(&ruta).unwrap());
        let sin_comprimir = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        z.start_file("_chat.txt", sin_comprimir).unwrap();
        z.write_all(t.as_bytes()).unwrap();
        z.start_file("IMG-1.jpg", sin_comprimir).unwrap();
        z.write_all(&foto(51)).unwrap();
        z.finish().unwrap();
        ruta
    };
    // Dice que la foto mide 1 byte (y trae más).
    let mentiroso = armar("Chat de WhatsApp con Alguien.zip");
    cambiar_zip(
        &mentiroso,
        "IMG-1.jpg",
        |h| h[22..26].copy_from_slice(&1u32.to_le_bytes()),
        |h| h[24..28].copy_from_slice(&1u32.to_le_bytes()),
    );
    let e = importar(&b.destino(), &pedido(&mentiroso), &colombia())
        .await
        .unwrap_err();
    assert!(e.to_string().contains("más grande de lo que dice"), "{e}");
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 0);
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_chats").await,
        0,
        "el chat nuevo no queda vacío"
    );
    assert_eq!(archivos_en(&b.datos.raiz().join("whatsapp")), 0);

    // Con clave.
    let con_clave = armar("con clave.zip");
    cambiar_zip(&con_clave, "IMG-1.jpg", |h| h[6] |= 1, |h| h[8] |= 1);
    let e = revisar(&b.destino(), &con_clave, None).await.unwrap_err();
    assert!(e.to_string().contains("tiene clave"), "{e}");
}

#[tokio::test]
async fn lo_que_dejo_una_importacion_cortada_se_quita() {
    let b = banco().await;
    // Como si la app se hubiera cerrado a mitad: la carpeta de paso con su lista, y un archivo ya puesto que no
    // quedó en ningún mensaje.
    let medios = b.datos.raiz().join("whatsapp").join("medios");
    let paso = medios.join(".importando-viejo");
    std::fs::create_dir_all(&paso).unwrap();
    let suelto = "whatsapp/medios/x/2026-12/abc_suelto.jpg";
    std::fs::create_dir_all(medios.join("x").join("2026-12")).unwrap();
    std::fs::write(b.datos.raiz().join(suelto), b"suelto").unwrap();
    std::fs::write(
        paso.join("puestos.txt"),
        format!("{suelto}\n../../fuera.txt\n"),
    )
    .unwrap();
    std::fs::write(paso.join("3.parte"), b"a medias").unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let ruta = escribir(
        tmp.path(),
        "Chat de WhatsApp con Alguien.txt",
        "15/12/26, 10:31 - Alguien: hola\n",
    );
    importar(&b.destino(), &pedido(&ruta), &colombia())
        .await
        .unwrap();
    assert!(!paso.exists());
    assert!(!b.datos.raiz().join(suelto).exists());
}

#[tokio::test]
async fn dos_importaciones_a_la_vez_van_una_tras_otra() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let mut rutas = Vec::new();
    for (n, quien) in ["Uno", "Dos"].iter().enumerate() {
        let t = format!("15/12/26, 10:31 - {quien}: IMG-{n}.jpg (archivo adjunto)\n");
        let nombre_img = format!("IMG-{n}.jpg");
        rutas.push(zip(
            tmp.path(),
            &format!("Chat de WhatsApp con {quien}.zip"),
            &[
                ("_chat.txt", t.as_bytes()),
                (nombre_img.as_str(), &foto(60 + n as u8)),
            ],
        ));
    }
    let d = b.destino();
    let (p1, p2) = (pedido(&rutas[0]), pedido(&rutas[1]));
    let z = colombia();
    let (a, c) = tokio::join!(importar(&d, &p1, &z), importar(&d, &p2, &z));
    assert_eq!(a.unwrap().resumen.archivos, 1);
    assert_eq!(c.unwrap().resumen.archivos, 1);
    assert_eq!(
        archivos_en(&b.datos.raiz().join("whatsapp").join("medios")),
        2
    );
}

#[tokio::test]
async fn el_motor_no_baja_otra_vez_una_foto_que_ya_se_importo() {
    let b = banco().await;
    const CHAT: &str = "573000000016@s.whatsapp.net";
    let mut c = Falso::default();
    c.chat(CHAT, "Residente", vec![texto("T0", 2, 0, "Buenas")]);
    sincronizar(&b.destino(), &mut c).await.unwrap();
    let chat = chat_de(&b, CHAT).await;
    sqlx::query("UPDATE wa_chats SET marca = 'trabajo' WHERE id = ?")
        .bind(&chat)
        .execute(&b.pool)
        .await
        .unwrap();
    let t0 = minuto_de_ayer();
    let tmp = tempfile::tempdir().unwrap();
    let ruta = zip(
        tmp.path(),
        "Chat de WhatsApp con Residente.zip",
        &[
            (
                "_chat.txt",
                android(t0, colombia(), "Residente", "IMG-9.jpg (archivo adjunto)").as_bytes(),
            ),
            ("IMG-9.jpg", &foto(70)),
        ],
    );
    let p = Pedido {
        chat_id: Some(chat.clone()),
        ..pedido(&ruta)
    };
    importar(&b.destino(), &p, &colombia()).await.unwrap();
    // El celular la tiene recomprimida (otros bytes).
    let mut del_motor = con_medio("F9", 0, "image", Some("IMG-9.jpg"));
    del_motor.fecha = t0 + TimeDelta::seconds(10);
    c.archivos.insert("F9".into(), foto(71));
    c.chat(CHAT, "Residente", vec![del_motor]);
    c.chats.remove(0);
    sincronizar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(mensajes_de(&b, &chat).await.len(), 2);
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_adjuntos").await, 1);
    assert_eq!(
        archivos_en(&b.datos.raiz().join("whatsapp").join("medios")),
        1
    );
}

#[tokio::test]
async fn en_el_borde_de_dos_tandas_tampoco_se_lleva_la_pareja_del_siguiente() {
    let b = banco().await;
    const CHAT: &str = "573000000021@s.whatsapp.net";
    let t0 = minuto_de_ayer();
    let mut gracias = texto("R1", 0, 0, "Gracias");
    gracias.fecha = t0 + TimeDelta::seconds(130);
    let mut c = Falso::default();
    c.chat(CHAT, "Residente", vec![gracias]);
    sincronizar(&b.destino(), &mut c).await.unwrap();
    let chat = chat_de(&b, CHAT).await;
    // Mil mensajes seguidos, uno por minuto (sin un hueco donde cortar): la tanda se corta a la fuerza justo
    // después de «Mañana vaciamos».
    let mut t = String::new();
    for n in (1..=999).rev() {
        t += &android(
            t0 - TimeDelta::minutes(n),
            colombia(),
            "Residente",
            &format!("Avance {n}"),
        );
    }
    t += &android(
        t0 + TimeDelta::minutes(1),
        colombia(),
        "Residente",
        "Mañana vaciamos",
    );
    t += &android(
        t0 + TimeDelta::minutes(2),
        colombia(),
        "Residente",
        "Gracias",
    );
    let tmp = tempfile::tempdir().unwrap();
    let ruta = escribir(tmp.path(), "Chat de WhatsApp con Residente.txt", &t);
    let p = Pedido {
        chat_id: Some(chat.clone()),
        ..pedido(&ruta)
    };
    let h = importar(&b.destino(), &p, &colombia()).await.unwrap();
    assert_eq!((h.resumen.nuevos, h.resumen.juntados), (1000, 1));
    let textos: Vec<String> = mensajes_de(&b, &chat)
        .await
        .into_iter()
        .map(|m| m.3)
        .collect();
    assert_eq!(textos.len(), 1001);
    assert_eq!(&textos[999..], ["Mañana vaciamos", "Gracias"]);
}

/// Un grupo que ya trajo el motor, para importar en él.
async fn grupo_del_motor(b: &Banco, c: &mut Falso, jid: &str) -> String {
    c.chat(jid, "Obra", vec![texto("G0", 2, 0, "Buenos días")]);
    sincronizar(&b.destino(), c).await.unwrap();
    chat_de(b, jid).await
}

#[tokio::test]
async fn en_un_grupo_con_nombres_la_mencion_se_adopta() {
    let b = banco().await;
    const GRUPO: &str = "120000000000000022@g.us";
    let mut c = Falso::default();
    let grupo = grupo_del_motor(&b, &mut c, GRUPO).await;
    let t0 = minuto_de_ayer();
    let t = android(t0, colombia(), "Juan Pérez", "@Pepe Gómez revisa el acta");
    let tmp = tempfile::tempdir().unwrap();
    let ruta = escribir(tmp.path(), "Chat de WhatsApp con Obra.txt", &t);
    let p = Pedido {
        chat_id: Some(grupo.clone()),
        ..pedido(&ruta)
    };
    importar(&b.destino(), &p, &colombia()).await.unwrap();
    let mut mencion = texto("M1", 0, 0, "@570000000004 revisa el acta");
    mencion.remitente = "570000000005".into();
    mencion.remitente_nombre = Some("Juanito".into());
    mencion.fecha = t0 + TimeDelta::seconds(5);
    c.chat(GRUPO, "Obra", vec![mencion]);
    c.chats.remove(0);
    sincronizar(&b.destino(), &mut c).await.unwrap();
    let m = mensajes_de(&b, &grupo).await;
    assert_eq!(m.len(), 2, "{m:?}");
    assert_eq!((m[1].0.as_str(), m[1].1.as_str()), ("M1", "570000000005"));
}

#[tokio::test]
async fn en_un_grupo_con_nombres_la_foto_va_a_su_autor_o_a_ninguno() {
    let b = banco().await;
    let t0 = minuto_de_ayer();
    let tmp = tempfile::tempdir().unwrap();
    let t = android(t0, colombia(), "Pepe", "IMG-A.jpg (archivo adjunto)")
        + &android(t0, colombia(), "Juan", "IMG-B.jpg (archivo adjunto)");
    let (fa, fb) = (foto(81), foto(82));
    let ruta = zip(
        tmp.path(),
        "Chat de WhatsApp con Obra.zip",
        &[
            ("Chat de WhatsApp con Obra.txt", t.as_bytes()),
            ("IMG-A.jpg", &fa),
            ("IMG-B.jpg", &fb),
        ],
    );
    // Llega la de Juan: con el nombre con que viene se sabe cuál es.
    // Si llega con un nombre que no dice nada, no se puede saber: queda aparte (repetida, nunca con otro autor).
    for (jid, nombre, adopta) in [
        ("120000000000000023@g.us", "Juan", true),
        ("120000000000000024@g.us", "J.", false),
    ] {
        let mut c = Falso::default();
        let grupo = grupo_del_motor(&b, &mut c, jid).await;
        let p = Pedido {
            chat_id: Some(grupo.clone()),
            ..pedido(&ruta)
        };
        importar(&b.destino(), &p, &colombia()).await.unwrap();
        let mut de_juan = con_medio("GB", 0, "image", None);
        de_juan.remitente = "570000000005".into();
        de_juan.remitente_nombre = Some(nombre.into());
        de_juan.fecha = t0 + TimeDelta::seconds(40);
        c.chat(jid, "Obra", vec![de_juan]);
        c.chats.remove(0);
        sincronizar(&b.destino(), &mut c).await.unwrap();
        let m = huellas(&b, &grupo).await;
        let de_pepe: Vec<_> = m
            .iter()
            .filter(|x| x.1.as_deref() == Some(huella(&fa).as_str()))
            .collect();
        assert!(de_pepe.iter().all(|x| x.0 != "GB"), "{nombre}: {m:?}");
        if adopta {
            assert_eq!(m.len(), 3, "{m:?}");
            assert!(m.contains(&("GB".to_string(), Some(huella(&fb)))), "{m:?}");
        } else {
            assert_eq!(m.len(), 4, "{m:?}");
        }
    }
}

#[tokio::test]
async fn si_falla_no_quita_el_numero_que_ya_tenia_el_chat() {
    let b = banco().await;
    const JID: &str = "573000000030@s.whatsapp.net";
    // El motor ya conoce ese chat y por cuál número propio va.
    for sql in [
        "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada) VALUES ('c1', ?, 'Celular', '573000000009', '2026-12-15')",
        "INSERT INTO wa_motor_chats (organizacion_id, jid, nombre) VALUES (?, '573000000030@s.whatsapp.net', 'Maestro')",
        "INSERT INTO wa_chat_numeros (organizacion_id, chat_jid, numero) VALUES (?, '573000000030@s.whatsapp.net', '573000000009')",
    ] {
        sqlx::query(sql).bind(ORG).execute(&b.pool).await.unwrap();
    }
    let tmp = tempfile::tempdir().unwrap();
    let ruta = zip(
        tmp.path(),
        "Chat de WhatsApp con +57 300 0000030.zip",
        &[
            (
                "_chat.txt",
                b"15/12/26, 10:31 - +57 300 0000030: IMG-1.jpg (archivo adjunto)\n",
            ),
            ("IMG-1.jpg", &foto(90)),
        ],
    );
    cambiar_zip(
        &ruta,
        "IMG-1.jpg",
        |h| h[22..26].copy_from_slice(&1u32.to_le_bytes()),
        |h| h[24..28].copy_from_slice(&1u32.to_le_bytes()),
    );
    let p = Pedido {
        numero: Some("573000000009".into()),
        ..pedido(&ruta)
    };
    assert!(importar(&b.destino(), &p, &colombia()).await.is_err());
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_chats").await, 0);
    let numeros: Vec<String> = sqlx::query_scalar("SELECT chat_jid FROM wa_chat_numeros")
        .fetch_all(&b.pool)
        .await
        .unwrap();
    assert_eq!(numeros, [JID]);
}
