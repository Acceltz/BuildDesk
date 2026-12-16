//! Paso 4.5h: traer una sola vez lo que le faltaba al Tablero del conector viejo. Con una carpeta `store` inventada
//! (`comun/store.rs`) y la carpeta de datos en un temporal: nunca el conector ni la base de verdad.

mod comun;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use comun::store::{ACTA_G4, FOTO_G2, GRUPO, PERSONA, PROPIO, agregar, store};
use comun::{Banco, ORG, banco};
use sha2::{Digest, Sha256};
use whatsapp::conector_viejo::{al_arrancar, hecho, intento};

fn huella(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

/// Todo lo que hay en una carpeta (ruta relativa → huella), para ver que nada cambió.
fn foto(dir: &Path) -> BTreeMap<PathBuf, String> {
    let mut v = BTreeMap::new();
    let mut pila = vec![dir.to_path_buf()];
    while let Some(d) = pila.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                pila.push(p);
            } else {
                let rel = p.strip_prefix(dir).unwrap().to_path_buf();
                v.insert(rel, huella(&std::fs::read(&p).unwrap()));
            }
        }
    }
    v
}

/// config.toml como lo tenía el usuario antes: con las dos líneas del conector.
fn config_vieja(b: &Banco, carpeta: &Path) {
    std::fs::write(
        b.datos.config(),
        format!(
            "[organizacion]\nid = \"{ORG}\"\nnombre = \"Prueba\"\n\n[whatsapp]\ncarpeta_conector = '{}'\n\
             url_conector = \"http://127.0.0.1:8080/api\"\nmotor = true\n",
            carpeta.display()
        ),
    )
    .unwrap();
}

fn config_texto(b: &Banco) -> String {
    std::fs::read_to_string(b.datos.config()).unwrap()
}

/// Los respaldos de antes de borrar que hay.
fn respaldos(b: &Banco) -> Vec<PathBuf> {
    std::fs::read_dir(b.datos.respaldos())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("antes-de-borrar")
        })
        .collect()
}

async fn sql(b: &Banco, consulta: &str) {
    sqlx::query(sqlx::AssertSqlSafe(consulta.to_string()))
        .bind(ORG)
        .execute(&b.pool)
        .await
        .unwrap();
}

/// El Tablero como quedó cuando dejó de leer el conector: los dos chats, 4 de los 7 mensajes, la foto G2 sin bajar y
/// el acta G4 ya guardada.
async fn tablero_con_lo_de_antes(b: &Banco) {
    sql(
        b,
        &format!(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado) VALUES
                 ('g', ?1, '{GRUPO}', 'Obra C001', 1, 'trabajo', '2026-11-30T00:00:00Z'),
                 ('p', ?1, '{PERSONA}', 'Residente de obra', 0, 'sin_decidir', '2026-11-30T00:00:00Z')"
        ),
    )
    .await;
    sql(
        b,
        "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio, fecha,
             texto, tipo, creado) VALUES
             ('m1', ?1, 'g', '3EB0G1000000000001', '573000000002', 'Residente de obra', 0, '2026-12-01T13:00:00Z',
              'Buenos días', 'texto', '2026-11-30T00:00:00Z'),
             ('m2', ?1, 'g', '3EB0G2000000000002', '573000000003', 'Ingeniera', 0, '2026-12-01T13:10:00Z', '',
              'image', '2026-11-30T00:00:00Z'),
             ('m4', ?1, 'g', '3EB0G4000000000004', '573000000001', NULL, 1, '2026-12-01T13:30:00Z', '',
              'document', '2026-11-30T00:00:00Z'),
             ('m5', ?1, 'p', '3EB0P1000000000001', '573000000002', 'Residente de obra', 0, '2026-12-02T14:00:00Z',
              'Hola ingeniero', 'texto', '2026-11-30T00:00:00Z')",
    )
    .await;
    let acta = "whatsapp/medios/g/2026-12/acta.pdf";
    let ruta = b.datos.raiz().join(acta);
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    std::fs::write(&ruta, ACTA_G4).unwrap();
    sql(
        b,
        &format!(
            "INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, tamano, ruta, huella, error,
                 intentos) VALUES
                 ('a2', ?1, 'm2', 'foto.jpg', 'image', NULL, 'whatsapp/medios/g/2026-12/foto.jpg', NULL,
                  'el conector no contesta', 5),
                 ('a4', ?1, 'm4', 'Acta 7.pdf', 'document', {}, '{acta}', '{}', NULL, 1)",
            ACTA_G4.len(),
            huella(ACTA_G4)
        ),
    )
    .await;
}

#[tokio::test]
async fn trae_los_3_mensajes_y_el_archivo_que_faltaban_una_sola_vez() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = tmp.path().join("whatsapp-bridge").join("store");
    store(&carpeta).await;
    tablero_con_lo_de_antes(&b).await;
    config_vieja(&b, &carpeta);
    let conector_antes = foto(tmp.path());

    let h = al_arrancar(&b.destino()).await.unwrap().expect("se trajo");
    assert_eq!(
        (h.mensajes, h.archivos, h.chats_saltados),
        (3, 1, 0),
        "G3, P2 y P3; y la foto G2"
    );
    assert_eq!(h.carpeta, carpeta.display().to_string());

    // Nada repetido: los 7 del conector una vez cada uno (sin la reacción, el estado ni el canal).
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 7);
    assert_eq!(
        b.contar("SELECT COUNT(DISTINCT canal_id) FROM wa_mensajes")
            .await,
        7
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_juntados WHERE origen = 'conector'")
            .await,
        7
    );
    // En el grupo, quien escribió por su LID queda con su número y su nombre; en el chat de la persona, lo mío.
    let (quien, nombre, texto): (String, Option<String>, String) = sqlx::query_as(
        "SELECT remitente, remitente_nombre, texto FROM wa_mensajes WHERE canal_id = '3EB0G3000000000003'
             AND chat_id = 'g'",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    assert_eq!(
        (quien.as_str(), nombre.as_deref(), texto.as_str()),
        ("573000000003", Some("Ingeniera"), "Ya llegó el concreto")
    );
    let (mio, origen): (bool, String) = sqlx::query_as(
        "SELECT mio, origen FROM wa_mensajes WHERE canal_id = '3EB0P2000000000002' AND chat_id = 'p'",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    assert!(mio);
    assert_eq!(
        origen, "motor",
        "tiene su id de WhatsApp, como lo que trajo antes"
    );
    // La foto que faltaba quedó en su mensaje, copiada a la carpeta del Tablero; el acta no se copió otra vez.
    let (ruta, h2): (String, Option<String>) =
        sqlx::query_as("SELECT ruta, huella FROM wa_adjuntos WHERE id = 'a2'")
            .fetch_one(&b.pool)
            .await
            .unwrap();
    assert_eq!(h2.as_deref(), Some(huella(FOTO_G2).as_str()));
    assert!(ruta.starts_with("whatsapp/medios/"));
    assert_eq!(std::fs::read(b.datos.raiz().join(&ruta)).unwrap(), FOTO_G2);
    let medios = foto(&b.datos.raiz().join("whatsapp").join("medios"));
    assert_eq!(medios.len(), 2, "el acta y la foto: {medios:?}");
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_adjuntos").await, 2);
    // Ni copia de la base ni carpetas de paso sobrando.
    assert!(
        !b.datos
            .raiz()
            .join("whatsapp")
            .join(".conector-viejo")
            .exists()
    );

    // El respaldo se hizo antes: tiene el Tablero como estaba.
    let r = respaldos(&b);
    assert_eq!(r.len(), 1);
    let copia = nucleo::base::abrir_solo_lectura(&r[0].join("tablero.db"))
        .await
        .unwrap();
    let antes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM wa_mensajes")
        .fetch_one(&copia)
        .await
        .unwrap();
    copia.close().await;
    assert_eq!(antes, 4);

    // config.toml ya no tiene las líneas del conector y se sigue leyendo (con lo demás igual).
    let texto = config_texto(&b);
    assert!(
        !texto.contains("carpeta_conector") && !texto.contains("url_conector"),
        "{texto}"
    );
    let config = nucleo::config::Config::cargar(&b.datos.config()).unwrap();
    assert!(config.whatsapp.motor);
    // Queda la marca, con lo que dice el aviso de «Hoy», y la auditoría (sin textos).
    assert_eq!(hecho(b.datos.raiz()).unwrap(), h);
    let detalle: String = sqlx::query_scalar(
        "SELECT detalle FROM auditoria WHERE accion = 'whatsapp_conector_viejo_traido'",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    assert!(detalle.starts_with("3 mensajes, 1 archivos"), "{detalle}");
    // Del conector no se tocó nada (ni un -wal o -shm nuevo).
    assert_eq!(foto(tmp.path()), conector_antes);

    // La segunda arrancada no hace nada.
    assert!(al_arrancar(&b.destino()).await.unwrap().is_none());
    // Ni aunque la config vuelva a tener la línea (la pantalla guardó la de antes): solo se quita otra vez.
    config_vieja(&b, &carpeta);
    assert!(al_arrancar(&b.destino()).await.unwrap().is_none());
    assert!(!config_texto(&b).contains("carpeta_conector"));
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 7);
    assert_eq!(respaldos(&b).len(), 1, "sin otro respaldo");
    assert_eq!(foto(tmp.path()), conector_antes);

    // Como si la app se hubiera cerrado justo antes de escribir la marca: la vuelta siguiente junta todo otra vez
    // con lo que ya entró y no repite ni un mensaje ni un archivo.
    std::fs::remove_file(b.datos.raiz().join("whatsapp").join("conector-viejo.toml")).unwrap();
    config_vieja(&b, &carpeta);
    let h = al_arrancar(&b.destino())
        .await
        .unwrap()
        .expect("otra vuelta");
    assert_eq!((h.mensajes, h.archivos), (0, 0));
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 7);
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_adjuntos").await, 2);
    assert_eq!(
        foto(&b.datos.raiz().join("whatsapp").join("medios")).len(),
        2
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_juntados WHERE origen = 'conector'")
            .await,
        7
    );
    assert_eq!(
        respaldos(&b).len(),
        2,
        "esta vuelta empezó de cero: su respaldo"
    );
}

#[tokio::test]
async fn sin_la_carpeta_o_con_la_base_danada_no_cambia_nada_y_se_intenta_despues() {
    let b = banco().await;
    tablero_con_lo_de_antes(&b).await;
    let tmp = tempfile::tempdir().unwrap();

    // Una copia que quedó de una lectura cortada (se cerró la app mientras se leía) se quita al arrancar, aunque
    // ya no haya conector en la config.
    let copia = b.datos.raiz().join("whatsapp").join(".conector-viejo");
    std::fs::create_dir_all(&copia).unwrap();
    std::fs::write(copia.join("messages.db"), b"copia vieja").unwrap();
    config_vieja(&b, Path::new(""));
    assert!(al_arrancar(&b.destino()).await.unwrap().is_none());
    assert!(!copia.exists());

    // La carpeta no existe.
    let no_hay = tmp.path().join("no-existe").join("store");
    config_vieja(&b, &no_hay);
    let config = config_texto(&b);
    assert!(al_arrancar(&b.destino()).await.is_err());
    // Queda anotado que falló (para que «Hoy» lo diga).
    assert!(intento(b.datos.raiz()).unwrap().fallo.is_some());
    assert_eq!(
        config_texto(&b),
        config,
        "la config se queda para la próxima"
    );

    // La base está dañada.
    let danada = tmp.path().join("store");
    std::fs::create_dir_all(&danada).unwrap();
    std::fs::write(danada.join("messages.db"), b"esto no es una base de SQLite").unwrap();
    config_vieja(&b, &danada);
    let config = config_texto(&b);
    let conector_antes = foto(&danada);
    assert!(al_arrancar(&b.destino()).await.is_err());
    assert_eq!(config_texto(&b), config);
    assert_eq!(foto(&danada), conector_antes);

    // Nada cambió en el Tablero: ni mensajes, ni marca, ni respaldo, ni copias sueltas.
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 4);
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_juntados").await, 0);
    assert!(hecho(b.datos.raiz()).is_none());
    assert!(respaldos(&b).is_empty());
    assert!(
        !b.datos
            .raiz()
            .join("whatsapp")
            .join(".conector-viejo")
            .exists()
    );

    // Arreglado (la carpeta buena), la próxima arrancada sí trae lo que falta.
    store(&tmp.path().join("bien")).await;
    config_vieja(&b, &tmp.path().join("bien"));
    let h = al_arrancar(&b.destino()).await.unwrap().unwrap();
    assert_eq!((h.mensajes, h.archivos), (3, 1));
    assert!(
        intento(b.datos.raiz()).is_none(),
        "salió bien: sin aviso de fallo"
    );
}

/// Si el Tablero no tiene los chats y el usuario nunca borró nada, se crean (con el número propio, como la migración
/// 0013 con un solo número). Si alguna vez borró chats o números, no se crean (se volvería a traer lo borrado).
#[tokio::test]
async fn los_chats_que_faltan_se_crean_solo_si_el_usuario_nunca_borro_chats() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = tmp.path().join("store");
    store(&carpeta).await;
    sql(
        &b,
        &format!(
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
             VALUES ('c1', ?1, 'Mi WhatsApp', '{PROPIO}', 'x')"
        ),
    )
    .await;
    config_vieja(&b, &carpeta);
    let h = al_arrancar(&b.destino()).await.unwrap().unwrap();
    assert_eq!((h.mensajes, h.archivos, h.chats_saltados), (7, 2, 0));
    let chats: Vec<(String, Option<String>, bool)> =
        sqlx::query_as("SELECT canal_id, nombre, es_grupo FROM wa_chats ORDER BY canal_id")
            .fetch_all(&b.pool)
            .await
            .unwrap();
    assert_eq!(
        chats,
        [
            (GRUPO.to_string(), Some("Obra C001".to_string()), true),
            (
                PERSONA.to_string(),
                Some("Residente de obra".to_string()),
                false
            ),
        ]
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_chat_numeros WHERE numero = '573000000001'")
            .await,
        2
    );
    let (nombre, tipo): (String, String) = sqlx::query_as(
        "SELECT a.nombre, a.tipo FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id
         WHERE m.canal_id = '3EB0G4000000000004'",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    assert_eq!(
        (nombre.as_str(), tipo.as_str()),
        ("Acta 7.pdf", "document"),
        "con el nombre que tenía en WhatsApp"
    );

    // Otro Tablero donde el usuario ya borró un chat: no se crea ninguno.
    let otro = banco().await;
    sqlx::query(
        "INSERT INTO auditoria (id, organizacion_id, fecha, actor, accion, detalle)
         VALUES ('x', ?, 'x', 'usuario', 'chat_borrado', '')",
    )
    .bind(ORG)
    .execute(&otro.pool)
    .await
    .unwrap();
    config_vieja(&otro, &carpeta);
    let h = al_arrancar(&otro.destino()).await.unwrap().unwrap();
    assert_eq!((h.mensajes, h.chats_saltados), (0, 2));
    assert_eq!(otro.contar("SELECT COUNT(*) FROM wa_chats").await, 0);
    assert!(!config_texto(&otro).contains("carpeta_conector"));
}

/// Una consulta sin parámetros sobre la base del Tablero.
async fn sql_sin_org(b: &Banco, consulta: &str) {
    sqlx::query(sqlx::AssertSqlSafe(consulta.to_string()))
        .execute(&b.pool)
        .await
        .unwrap();
}

/// Las huellas de los archivos de un mensaje (por su id de WhatsApp).
async fn huellas(b: &Banco, canal_id: &str) -> Vec<Option<String>> {
    sqlx::query_scalar(
        "SELECT a.huella FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id WHERE m.canal_id = ?",
    )
    .bind(canal_id)
    .fetch_all(&b.pool)
    .await
    .unwrap()
}

/// N.º 1 y 3 de la revisión: dos fotos mías sin descripción en el mismo minuto y el Tablero tiene solo la segunda
/// (con su id). La primera entra sola: no se pega a la segunda, nada choca y cada foto queda en su mensaje.
#[tokio::test]
async fn dos_fotos_del_mismo_minuto_quedan_cada_una_en_su_mensaje() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = tmp.path().join("store");
    store(&carpeta).await;
    agregar(
        &carpeta,
        &[
            (
                "3EB0F1000000000001",
                GRUPO,
                PROPIO,
                "",
                "2026-12-03 10:00:00-05:00",
                true,
                "image",
                None,
            ),
            (
                "3EB0F2000000000002",
                GRUPO,
                PROPIO,
                "",
                "2026-12-03 10:00:20-05:00",
                true,
                "image",
                None,
            ),
        ],
    )
    .await;
    let g = carpeta.join(GRUPO);
    std::fs::write(
        g.join("image_20261203_100000_3EB0F1000000000001.jpg"),
        b"foto F1",
    )
    .unwrap();
    std::fs::write(
        g.join("image_20261203_100020_3EB0F2000000000002.jpg"),
        b"foto F2",
    )
    .unwrap();
    tablero_con_lo_de_antes(&b).await;
    sql(
        &b,
        "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
         VALUES ('f2', ?1, 'g', '3EB0F2000000000002', '573000000001', 1, '2026-12-03T15:00:20Z', '', 'image',
                 '2026-12-03T15:00:21Z')",
    )
    .await;
    config_vieja(&b, &carpeta);

    let h = al_arrancar(&b.destino())
        .await
        .unwrap()
        .expect("sin choque");
    assert_eq!(h.mensajes, 4, "G3, P2, P3 y la foto F1");
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 9);
    assert_eq!(
        b.contar("SELECT COUNT(DISTINCT canal_id) FROM wa_mensajes")
            .await,
        9
    );
    assert_eq!(
        huellas(&b, "3EB0F1000000000001").await,
        [Some(huella(b"foto F1"))]
    );
    assert_eq!(
        huellas(&b, "3EB0F2000000000002").await,
        [Some(huella(b"foto F2"))]
    );
}

/// N.º 1 de la revisión (regla 4): el Tablero tiene, solo por el motor, otro mensaje de la misma persona 60 s
/// después (con otro id). El que falta entra como nuevo y el otro no cambia.
#[tokio::test]
async fn un_mensaje_que_falta_no_se_pega_al_de_un_minuto_despues_de_la_misma_persona() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = tmp.path().join("store");
    store(&carpeta).await;
    agregar(
        &carpeta,
        &[(
            "3EB0Q1000000000001",
            GRUPO,
            "573000000002",
            "Revisen el acta",
            "2026-12-04 11:00:00-05:00",
            false,
            "",
            None,
        )],
    )
    .await;
    tablero_con_lo_de_antes(&b).await;
    sql(
        &b,
        "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
         VALUES ('q2', ?1, 'g', '3EB0Q2000000000002', '573000000002', 0, '2026-12-04T16:01:00Z', 'Mañana paso',
                 'texto', '2026-12-04T16:01:01Z')",
    )
    .await;
    config_vieja(&b, &carpeta);

    let h = al_arrancar(&b.destino()).await.unwrap().unwrap();
    assert_eq!(h.mensajes, 4, "G3, P2, P3 y Q1");
    let q1: String =
        sqlx::query_scalar("SELECT texto FROM wa_mensajes WHERE canal_id = '3EB0Q1000000000001'")
            .fetch_one(&b.pool)
            .await
            .unwrap();
    assert_eq!(q1, "Revisen el acta");
    let q2: String = sqlx::query_scalar("SELECT texto FROM wa_mensajes WHERE id = 'q2'")
        .fetch_one(&b.pool)
        .await
        .unwrap();
    assert_eq!(q2, "Mañana paso");
}

/// N.º 2 de la revisión: el usuario borró el chat de una persona y el motor lo volvió a crear cuando ella escribió
/// otra vez. Lo que el conector tenía de ese chat no vuelve; el grupo, creado antes del borrado, sí se completa.
#[tokio::test]
async fn un_chat_borrado_que_volvio_no_recupera_lo_borrado() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = tmp.path().join("store");
    store(&carpeta).await;
    tablero_con_lo_de_antes(&b).await;
    sql(
        &b,
        "INSERT INTO auditoria (id, organizacion_id, fecha, actor, accion, detalle)
         VALUES ('b1', ?1, '2026-12-10T00:00:00Z', 'usuario', 'chat_borrado', '')",
    )
    .await;
    sql_sin_org(&b, "DELETE FROM wa_mensajes WHERE chat_id = 'p'").await;
    sql_sin_org(
        &b,
        "UPDATE wa_chats SET creado = '2026-12-11T00:00:00Z' WHERE id = 'p'",
    )
    .await;
    sql(
        &b,
        "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
         VALUES ('n1', ?1, 'p', '3EB0P9000000000009', '573000000002', 0, '2026-12-11T14:00:00Z', 'Hola otra vez',
                 'texto', '2026-12-11T14:00:01Z')",
    )
    .await;
    config_vieja(&b, &carpeta);

    let h = al_arrancar(&b.destino()).await.unwrap().unwrap();
    assert_eq!((h.mensajes, h.chats_saltados), (1, 1), "solo G3, del grupo");
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_mensajes WHERE chat_id = 'p'")
            .await,
        1,
        "solo lo que llegó después del borrado"
    );
}

/// N.º 4 y 5 de la revisión: dos documentos del chat con el mismo nombre y un solo archivo con ese nombre en la
/// carpeta del conector (el último que se bajó). Ninguno se liga por el nombre; el que tiene un archivo con su id,
/// ese sí.
#[tokio::test]
async fn dos_documentos_con_el_mismo_nombre_no_se_llevan_el_mismo_archivo() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = tmp.path().join("store");
    store(&carpeta).await;
    agregar(
        &carpeta,
        &[
            (
                "3EB0D1000000000001",
                GRUPO,
                "573000000002",
                "",
                "2026-12-05 08:00:00-05:00",
                false,
                "document",
                Some("Informe semanal.pdf"),
            ),
            (
                "3EB0D2000000000002",
                GRUPO,
                "573000000002",
                "",
                "2026-12-12 08:00:00-05:00",
                false,
                "document",
                Some("Informe semanal.pdf"),
            ),
        ],
    )
    .await;
    let g = carpeta.join(GRUPO);
    std::fs::write(g.join("Informe semanal.pdf"), b"%PDF-semana 2").unwrap();
    std::fs::write(
        g.join("document_20261212_080000_3EB0D2000000000002"),
        b"%PDF-D2 por su id",
    )
    .unwrap();
    tablero_con_lo_de_antes(&b).await;
    config_vieja(&b, &carpeta);

    al_arrancar(&b.destino()).await.unwrap().unwrap();
    assert!(
        huellas(&b, "3EB0D1000000000001")
            .await
            .iter()
            .all(Option::is_none),
        "el de la semana 1 no queda con el informe de otra semana"
    );
    assert_eq!(
        huellas(&b, "3EB0D2000000000002").await,
        [Some(huella(b"%PDF-D2 por su id"))]
    );
}

/// N.º 6, 8 y 12 de la revisión: si falla después de leer, se hace un solo respaldo aunque se reintente y queda
/// anotado que falló; cuando por fin sale bien, el aviso cuenta también lo que entró en los intentos que fallaron.
#[tokio::test]
async fn si_falla_a_mitad_un_solo_respaldo_y_el_aviso_cuenta_todo() {
    let b = banco().await;
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = tmp.path().join("store");
    store(&carpeta).await;
    tablero_con_lo_de_antes(&b).await;
    config_vieja(&b, &carpeta);
    // Una falla inventada al guardar en el chat de la persona (el grupo va antes y sí alcanza a entrar).
    sql_sin_org(
        &b,
        "CREATE TRIGGER falla_inventada BEFORE INSERT ON wa_mensajes WHEN NEW.chat_id = 'p'
         BEGIN SELECT RAISE(ABORT, 'falla inventada en la prueba'); END",
    )
    .await;
    for _ in 0..2 {
        assert!(al_arrancar(&b.destino()).await.is_err());
    }
    assert_eq!(respaldos(&b).len(), 1, "uno solo aunque se reintente");
    let i = intento(b.datos.raiz()).unwrap();
    assert!(i.fallo.is_some());
    assert_eq!(i.archivos, 1, "la foto G2 del grupo ya entró");
    assert!(config_texto(&b).contains("carpeta_conector"));
    assert!(hecho(b.datos.raiz()).is_none());
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_mensajes WHERE chat_id = 'g'")
            .await,
        4,
        "G3 ya entró"
    );

    sql_sin_org(&b, "DROP TRIGGER falla_inventada").await;
    let h = al_arrancar(&b.destino()).await.unwrap().unwrap();
    assert_eq!(
        (h.mensajes, h.archivos),
        (3, 1),
        "G3 (del intento que falló), P2 y P3; y la foto"
    );
    assert_eq!(respaldos(&b).len(), 1);
    assert!(intento(b.datos.raiz()).is_none());
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 7);
}
