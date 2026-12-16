//! Paso 4.6d: la copia de seguridad del celular (crypt15). Una copia INVENTADA armada aquí mismo: una base con las
//! tablas de WhatsApp Android, cifrada con una clave de 64 dígitos inventada, en una carpeta como la del celular.
//! Nada real.

mod comun;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use base64::Engine;
use comun::{Banco, ORG, banco};
use sha2::{Digest, Sha256};
use whatsapp::celular::{Carpeta, Celular};
use whatsapp::cifrado::{CLAVE_MALA, Clave, cifrar};
use whatsapp::copia::{self, Avance, Copia, Pedido, de_prueba};

/// Una clave inventada (la escribe el usuario como la muestra WhatsApp, en grupos de 4).
const CLAVE: &str =
    "8f3a 11c0 9b2e 4d7f 0a6c e1b5 3392 77de c4f0 2b8a 9e61 05d3 b7c9 4ea2 6f18 d03b";
const PROPIO: &str = "573000000009";
/// 2026-12-01 13:00:00 UTC (08:00 en Colombia).
const T: i64 = 1_796_130_000_000;

fn foto(n: u8) -> Vec<u8> {
    let mut v = b"\x89PNG\r\n\x1a\n foto inventada ".to_vec();
    v.push(n);
    v
}

/// La carpeta «WhatsApp» del celular, copiada al PC: la copia cifrada y las fotos (menos una, que «falta»).
async fn celular(dir: &Path) -> PathBuf {
    celular_con(dir, "").await
}

/// Igual, con `extra` (SQL) agregado a la base del celular.
async fn celular_con(dir: &Path, extra: &str) -> PathBuf {
    let wa = dir.join("WhatsApp");
    std::fs::create_dir_all(wa.join("Databases")).unwrap();
    std::fs::create_dir_all(wa.join("Media/WhatsApp Images/Sent")).unwrap();
    std::fs::write(
        wa.join("Media/WhatsApp Images/IMG-20261201-WA0001.jpg"),
        foto(1),
    )
    .unwrap();
    std::fs::write(
        wa.join("Media/WhatsApp Images/IMG-20261201-WA0002.jpg"),
        foto(2),
    )
    .unwrap();

    let ruta = dir.join("msgstore-armado.db");
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(&ruta)
                .create_if_missing(true),
        )
        .await
        .unwrap();
    sqlx::raw_sql(de_prueba::ESQUEMA)
        .execute(&pool)
        .await
        .unwrap();
    let h2 = base64::engine::general_purpose::STANDARD.encode(Sha256::digest(foto(2)));
    let s = |seg: i64| T + seg * 1000;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO jid (_id, user, server, raw_string) VALUES
             (1, '573000000001', 's.whatsapp.net', '573000000001@s.whatsapp.net'),
             (2, '120363000000000001', 'g.us', '120363000000000001@g.us'),
             (3, '573000000002', 's.whatsapp.net', '573000000002@s.whatsapp.net'),
             (4, '111111111111111', 'lid', '111111111111111@lid'),
             (5, 'status', 'broadcast', 'status@broadcast');
         INSERT INTO jid_map (lid_row_id, jid_row_id) VALUES (4, 3);
         INSERT INTO chat (_id, jid_row_id, subject) VALUES (1, 1, NULL), (2, 2, 'Obra Calle 10'), (3, 5, NULL);
         INSERT INTO message (_id, chat_row_id, from_me, key_id, sender_jid_row_id, timestamp, message_type, text_data) VALUES
             (1, 1, 0, '-1', 0, 0, 0, NULL),
             (10, 1, 0, 'A1', 0, {}, 0, 'Buenos días, mañana fundimos la placa'),
             (11, 1, 1, 'A2', 0, {}, 0, 'Perfecto'),
             (12, 1, 1, 'A3', 0, {}, 0, 'ok'),
             (13, 1, 1, 'A4', 0, {}, 0, 'ok'),
             (14, 1, 0, 'A5', 0, {}, 1, 'Foto del acero'),
             (15, 1, 0, 'A6', 0, {}, 1, NULL),
             (16, 1, 1, 'A7', 0, {}, 0, 'Recibido'),
             (17, 1, 0, 'A8', 0, {}, 15, NULL),
             (18, 1, 0, 'A9', 0, {}, 7, NULL),
             (19, 1, 0, 'A10', 0, {}, 0, 'Quedó a las 7'),
             (20, 1, 0, 'A11', 0, {}, 5, NULL),
             (30, 2, 0, 'G1', 3, {}, 0, 'Llegó el concreto'),
             (31, 2, 0, 'G2', 4, {}, 1, NULL),
             (32, 2, 1, 'G3', 0, {}, 0, 'Gracias'),
             (40, 3, 0, 'S1', 1, {}, 0, 'Estado de alguien');
         INSERT INTO message_media (message_row_id, chat_row_id, file_path, file_size, mime_type, file_hash) VALUES
             (14, 1, 'Media/WhatsApp Images/IMG-20261201-WA0001.jpg', 20, 'image/jpeg', NULL),
             (15, 1, 'Media/WhatsApp Images/IMG-20261201-WA0099.jpg', 20, 'image/jpeg', NULL),
             (31, 2, '/storage/emulated/0/WhatsApp/Media/WhatsApp Images/IMG-20261201-WA0002.jpg', 20, 'image/jpeg', '{h2}');
         INSERT INTO message_quoted (message_row_id, chat_row_id, key_id, from_me) VALUES (16, 1, 'A5', 0);
         INSERT INTO message_edit_info (message_row_id, original_key_id, edited_timestamp, sender_timestamp)
             VALUES (19, 'A10', {}, {});",
        s(0),
        s(60),
        s(61),
        s(62),
        s(120),
        s(180),
        s(240),
        s(300),
        s(360),
        s(400),
        s(460),
        s(3600),
        s(3660),
        s(3720),
        s(3800),
        s(420),
        s(420),
    )))
    .execute(&pool)
    .await
    .unwrap();
    if !extra.is_empty() {
        sqlx::raw_sql(sqlx::AssertSqlSafe(extra.to_string()))
            .execute(&pool)
            .await
            .unwrap();
    }
    pool.close().await;
    let base = std::fs::read(&ruta).unwrap();
    std::fs::remove_file(&ruta).unwrap();
    let cifrada = cifrar(&base, &Clave::de_texto(CLAVE).unwrap(), [0x42; 16], 150);
    std::fs::write(wa.join("Databases/msgstore.db.crypt15"), cifrada).unwrap();
    // Una copia vieja del día anterior (no es la que se abre).
    std::fs::write(
        wa.join("Databases/msgstore-2026-11-30.1.db.crypt15"),
        b"vieja",
    )
    .unwrap();
    wa
}

struct Prueba {
    b: Banco,
    _dir: tempfile::TempDir,
    temporal: PathBuf,
    celular: Arc<dyn Celular>,
}

async fn preparar() -> Prueba {
    preparar_con("").await
}

async fn preparar_con(extra: &str) -> Prueba {
    let b = banco().await;
    sqlx::query(
        "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada) VALUES ('c1', ?, 'Obra', ?, 'x')",
    )
    .bind(ORG)
    .bind(PROPIO)
    .execute(&b.pool)
    .await
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let wa = celular_con(dir.path(), extra).await;
    let temporal = dir.path().join("temporal");
    std::fs::create_dir_all(&temporal).unwrap();
    Prueba {
        b,
        _dir: dir,
        temporal,
        celular: Arc::new(Carpeta(wa)),
    }
}

impl Prueba {
    async fn abrir(&self) -> Copia {
        copia::abrir(
            self.celular.clone(),
            Clave::de_texto(CLAVE).unwrap(),
            &self.temporal,
        )
        .await
        .unwrap()
    }

    fn pedido(&self, chats: &[i64]) -> Pedido {
        Pedido {
            chats: chats.to_vec(),
            numero: Some(PROPIO.into()),
        }
    }

    async fn traer(&self, c: &Copia, chats: &[i64]) -> (copia::Totales, bool) {
        let avance = Mutex::new(Avance::default());
        c.traer(
            &self.b.destino(),
            self.celular.clone(),
            &self.pedido(chats),
            &avance,
            &AtomicBool::new(false),
        )
        .await
        .unwrap()
    }

    fn temporal_vacio(&self) -> bool {
        std::fs::read_dir(&self.temporal).unwrap().next().is_none()
    }
}

async fn mensajes(
    b: &Banco,
    canal: &str,
) -> Vec<(String, bool, String, String, String, Option<String>)> {
    sqlx::query_as(
        "SELECT m.canal_id, m.mio, m.remitente, m.texto, m.origen, m.citado FROM wa_mensajes m
         JOIN wa_chats w ON w.id = m.chat_id WHERE w.canal_id = ? ORDER BY m.fecha, m.rowid",
    )
    .bind(canal)
    .fetch_all(&b.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn clave_mala_no_abre_y_la_buena_muestra_los_chats() {
    let p = preparar().await;
    let mala = Clave::de_bytes([7; 32]);
    let e = copia::abrir(p.celular.clone(), mala, &p.temporal)
        .await
        .err()
        .unwrap();
    assert_eq!(e.to_string(), CLAVE_MALA, "sin más detalle");
    assert!(p.temporal_vacio(), "con la clave mala no queda nada");

    let c = p.abrir().await;
    assert_eq!(c.archivo, "msgstore.db.crypt15", "la más nueva");
    let chats = c.chats(&p.b.destino(), Some(PROPIO)).await.unwrap();
    assert_eq!(chats.len(), 2, "sin estados ni difusiones");
    let grupo = chats.iter().find(|x| x.es_grupo).unwrap();
    assert_eq!(
        (grupo.nombre.as_str(), grupo.mensajes),
        ("Obra Calle 10", 3)
    );
    let persona = chats.iter().find(|x| !x.es_grupo).unwrap();
    // Texto y fotos (los eliminados, avisos y ubicaciones no cuentan).
    assert_eq!(persona.mensajes, 8);
    assert_eq!(persona.nombre, "+573000000001");
    assert_eq!(persona.desde.as_deref(), Some("2026-12-01T13:00:00Z"));
    assert!(persona.en_tablero.is_none());
    assert!(
        !p.temporal_vacio(),
        "mientras está abierta, la base va en la carpeta temporal"
    );
    c.cerrar().await;
    assert!(p.temporal_vacio(), "al cerrar se borra");
}

#[tokio::test]
async fn los_escogidos_entran_completos_y_otra_vez_no_se_repite_nada() {
    let p = preparar().await;
    let c = p.abrir().await;
    let (t, terminado) = p.traer(&c, &[1, 2]).await;
    assert!(terminado);
    assert_eq!(t.chats_nuevos, 2);
    assert_eq!(t.nuevos, 11);
    assert_eq!((t.eliminados, t.sistema, t.otros), (1, 1, 1));
    assert_eq!((t.archivos, t.traidos, t.archivos_faltan), (2, 2, 1));

    let uno = mensajes(&p.b, "573000000001@s.whatsapp.net").await;
    let ids: Vec<&str> = uno.iter().map(|m| m.0.as_str()).collect();
    assert_eq!(
        ids,
        ["A1", "A2", "A3", "A4", "A5", "A6", "A7", "A10"],
        "los dos «ok» del mismo minuto quedan"
    );
    assert!(uno.iter().all(|m| m.4 == "cable"));
    assert_eq!(
        (uno[1].1, uno[1].2.as_str()),
        (true, PROPIO),
        "lo propio, con el número del celular"
    );
    assert_eq!(uno[0].2, "573000000001");
    assert_eq!(uno[6].5.as_deref(), Some("A5"), "la cita");
    assert_eq!(uno[4].3, "Foto del acero");
    let editado: Option<String> =
        sqlx::query_scalar("SELECT editado FROM wa_mensajes WHERE canal_id = 'A10'")
            .fetch_one(&p.b.pool)
            .await
            .unwrap();
    assert!(editado.is_some());
    let fecha: String = sqlx::query_scalar("SELECT fecha FROM wa_mensajes WHERE canal_id = 'A3'")
        .fetch_one(&p.b.pool)
        .await
        .unwrap();
    assert_eq!(fecha, "2026-12-01T13:01:01Z", "con segundos");

    let grupo = mensajes(&p.b, "120363000000000001@g.us").await;
    assert_eq!(grupo.len(), 3);
    assert_eq!(grupo[1].2, "573000000002", "el «lid» se vuelve su número");
    // Las fotos quedaron en la carpeta de datos; la que falta, sin archivo.
    let rutas: Vec<(String, String)> = sqlx::query_as(
        "SELECT m.canal_id, a.ruta FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id ORDER BY m.canal_id",
    )
    .fetch_all(&p.b.pool)
    .await
    .unwrap();
    assert_eq!(rutas.len(), 2);
    for (_, r) in &rutas {
        assert!(p.b.datos.raiz().join(r).is_file());
    }
    let numeros: i64 =
        p.b.contar("SELECT COUNT(*) FROM wa_chat_numeros WHERE numero = '573000000009'")
            .await;
    assert_eq!(numeros, 2, "los dos chats quedan en el número del celular");

    // Otra vez: nada nuevo, nada traído.
    let (t, _) = p.traer(&c, &[1, 2]).await;
    assert_eq!(
        (t.nuevos, t.ya_estaban, t.traidos, t.chats_nuevos),
        (0, 11, 0, 0)
    );
    assert_eq!(p.b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 11);
    assert_eq!(p.b.contar("SELECT COUNT(*) FROM wa_adjuntos").await, 2);
    let chats = c.chats(&p.b.destino(), Some(PROPIO)).await.unwrap();
    assert!(chats.iter().all(|x| x.en_tablero.is_some()));
    assert_eq!(chats.iter().map(|x| x.en_tablero_mensajes).sum::<i64>(), 11);
    // Sin la carpeta de paso.
    let medios = p.b.datos.raiz().join("whatsapp/medios");
    assert!(
        std::fs::read_dir(&medios)
            .unwrap()
            .flatten()
            .all(|e| !e.file_name().to_string_lossy().starts_with('.'))
    );
    c.cerrar().await;
}

#[tokio::test]
async fn lo_que_ya_llego_por_el_motor_o_por_exportar_chat_no_se_repite() {
    let p = preparar().await;
    sqlx::query(
        "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
             VALUES ('w1', ?1, '573000000001@s.whatsapp.net', 'Residente', 0, 'x');
         INSERT INTO wa_chat_numeros (organizacion_id, chat_jid, numero) VALUES (?1, '573000000001@s.whatsapp.net', ?2);
         -- Por el motor: el mismo id de WhatsApp.
         INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio, fecha, texto,
                                  tipo, creado, origen)
             VALUES ('m1', ?1, 'w1', 'A1', '573000000001', 'Residente', 0, '2026-12-01T13:00:00Z',
                     'Buenos días, mañana fundimos la placa', 'texto', 'x', 'motor'),
         -- Por «Exportar chat»: sin id y sin segundos.
                    ('m2', ?1, 'w1', 'exportacion:abc', ?2, NULL, 1, '2026-12-01T13:01:00Z', 'Perfecto', 'texto', 'x',
                     'exportacion'),
         -- Otro «ok» del motor con su propio id: NO es ninguno de los dos del celular.
                    ('m3', ?1, 'w1', 'OTRO', ?2, NULL, 1, '2026-12-01T13:01:01Z', 'ok', 'texto', 'x', 'motor')",
    )
    .bind(ORG)
    .bind(PROPIO)
    .execute(&p.b.pool)
    .await
    .unwrap();
    let c = p.abrir().await;
    let chats = c.chats(&p.b.destino(), Some(PROPIO)).await.unwrap();
    let persona = chats.iter().find(|x| !x.es_grupo).unwrap();
    assert_eq!(persona.en_tablero.as_deref(), Some("w1"));
    assert_eq!(
        persona.nombre, "Residente",
        "el nombre que ya tenía en el Tablero"
    );
    let (t, _) = p.traer(&c, &[persona.id]).await;
    assert_eq!((t.nuevos, t.juntados, t.chats_nuevos), (6, 2, 0));
    let uno = mensajes(&p.b, "573000000001@s.whatsapp.net").await;
    assert_eq!(uno.len(), 9, "3 que estaban + 6 nuevos");
    assert_eq!(uno.iter().filter(|m| m.3 == "ok").count(), 3);
    assert_eq!(uno.iter().filter(|m| m.3 == "Perfecto").count(), 1);
    c.cerrar().await;
}

#[tokio::test]
async fn se_detiene_y_sigue_sin_repetir() {
    let p = preparar().await;
    let c = p.abrir().await;
    // Detenido antes de empezar: no entra nada.
    let avance = Mutex::new(Avance::default());
    let (t, terminado) = c
        .traer(
            &p.b.destino(),
            p.celular.clone(),
            &p.pedido(&[1, 2]),
            &avance,
            &AtomicBool::new(true),
        )
        .await
        .unwrap();
    assert!(!terminado);
    assert_eq!(t.nuevos, 0);
    // Sin espacio en el disco: se detiene antes de traer la foto, con su aviso.
    nucleo::disco::simular(p.b.datos.raiz(), Some(1024));
    let e = c
        .traer(
            &p.b.destino(),
            p.celular.clone(),
            &p.pedido(&[1]),
            &avance,
            &AtomicBool::new(false),
        )
        .await
        .unwrap_err();
    assert!(e.to_string().contains("poco espacio"));
    nucleo::disco::simular(p.b.datos.raiz(), None);
    assert_eq!(p.b.contar("SELECT COUNT(*) FROM wa_adjuntos").await, 0);
    // Sigue: todo entra una vez.
    let (t, terminado) = p.traer(&c, &[1, 2]).await;
    assert!(terminado);
    assert_eq!(t.nuevos + t.ya_estaban, 11);
    assert_eq!(p.b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 11);
    assert_eq!(p.b.contar("SELECT COUNT(*) FROM wa_adjuntos").await, 2);
    let a = avance.lock().unwrap().clone();
    assert_eq!(a.chats, 1, "el avance es del último pedido que lo usó");
    c.cerrar().await;
}

#[tokio::test]
async fn un_chat_guardado_con_su_lid_no_se_repite_y_las_rutas_raras_cuentan_como_que_faltan() {
    // Un chat con 573000000002 (que WhatsApp también conoce por su «lid» 111111111111111): un texto y tres fotos
    // con rutas que no pueden ser en el PC.
    let p = preparar_con(&format!(
        "INSERT INTO chat (_id, jid_row_id, subject) VALUES (4, 3, NULL);
         INSERT INTO message (_id, chat_row_id, from_me, key_id, sender_jid_row_id, timestamp, message_type, text_data)
             VALUES (50, 4, 0, 'L1', 0, {t0}, 0, 'Hola desde el lid'),
                    (51, 4, 0, 'L2', 0, {t1}, 1, NULL),
                    (52, 4, 0, 'L3', 0, {t2}, 1, NULL),
                    (53, 4, 0, 'L4', 0, {t3}, 1, NULL),
                    (54, 4, 1, 'L5', 0, {t4}, 0, 'Recibido');
         INSERT INTO message_media (message_row_id, chat_row_id, file_path, file_size, mime_type, file_hash) VALUES
             (51, 4, 'Media/WhatsApp Images/IMG:raro.jpg', 20, 'image/jpeg', NULL),
             (52, 4, 'Media/WhatsApp Images/IMG' || char(0) || 'nulo.jpg', 20, 'image/jpeg', NULL),
             (53, 4, 'Media/WhatsApp Images/IMG*estrella.jpg', 20, 'image/jpeg', NULL);",
        t0 = T + 7_200_000,
        t1 = T + 7_201_000,
        t2 = T + 7_202_000,
        t3 = T + 7_203_000,
        t4 = T + 7_204_000,
    ))
    .await;
    // El motor ya lo guardó con el «lid» (así llegan algunos chats nuevos).
    sqlx::query(
        "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
             VALUES ('w9', ?1, '111111111111111@lid', 'Almacenista', 0, 'x');
         INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio, fecha, texto,
                                  tipo, creado, origen)
             VALUES ('m9', ?1, 'w9', 'L1', '111111111111111', 'Almacenista', 0, '2026-12-01T15:00:00Z',
                     'Hola desde el lid', 'texto', 'x', 'motor')",
    )
    .bind(ORG)
    .execute(&p.b.pool)
    .await
    .unwrap();
    let c = p.abrir().await;
    let chats = c.chats(&p.b.destino(), Some(PROPIO)).await.unwrap();
    let x = chats.iter().find(|x| x.id == 4).unwrap();
    assert_eq!(x.en_tablero.as_deref(), Some("w9"), "es el mismo chat");
    assert_eq!(x.numero.as_deref(), Some("573000000002"));

    let (t, terminado) = p.traer(&c, &[4]).await;
    assert!(terminado, "las rutas raras no detienen la importación");
    assert_eq!(t.chats_nuevos, 0);
    assert_eq!((t.nuevos, t.ya_estaban + t.juntados), (4, 1));
    assert_eq!((t.archivos_faltan, t.traidos), (3, 0));
    assert_eq!(
        p.b.contar("SELECT COUNT(*) FROM wa_chats WHERE canal_id LIKE '%573000000002%'")
            .await,
        0,
        "no se crea otro chat con el número"
    );
    assert_eq!(mensajes(&p.b, "111111111111111@lid").await.len(), 5);
    assert_eq!(p.b.contar("SELECT COUNT(*) FROM wa_adjuntos").await, 0);
    c.cerrar().await;
}

/// Todo lo que hay en una carpeta, archivo por archivo.
fn todo(dir: &Path, v: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.path().is_dir() {
            todo(&e.path(), v);
        } else {
            v.push(e.path());
        }
    }
}

#[tokio::test]
async fn la_clave_no_queda_en_ningun_archivo() {
    let p = preparar().await;
    let c = p.abrir().await;
    p.traer(&c, &[1, 2]).await;
    c.cerrar().await;
    let p_pool = p.b.pool.clone();
    p_pool.close().await;
    let hex: String = CLAVE.split_whitespace().collect();
    let bytes = ::hex::decode(&hex).unwrap();
    let mut archivos = Vec::new();
    todo(p.b.datos.raiz(), &mut archivos);
    todo(&p.temporal, &mut archivos);
    assert!(!archivos.is_empty());
    for a in archivos {
        let contenido = std::fs::read(&a).unwrap();
        let texto = String::from_utf8_lossy(&contenido).to_lowercase();
        assert!(!texto.contains(&hex), "la clave quedó en {}", a.display());
        assert!(
            !texto.contains(&CLAVE.to_lowercase()),
            "la clave quedó en {}",
            a.display()
        );
        assert!(
            !contenido.windows(32).any(|w| w == bytes.as_slice()),
            "la clave quedó en {}",
            a.display()
        );
    }
}

/// Para probar la ventana a mano (no corre sola): deja en la carpeta `TABLERO_COPIA_DE_PRUEBA` una carpeta WhatsApp
/// inventada, con la copia cifrada con la clave de arriba.
/// `TABLERO_COPIA_DE_PRUEBA=<carpeta temporal> cargo test -p whatsapp --test copia -- --ignored`
#[tokio::test]
#[ignore]
async fn armar_copia_para_probar_a_mano() {
    let dir = std::env::var("TABLERO_COPIA_DE_PRUEBA").expect("falta TABLERO_COPIA_DE_PRUEBA");
    std::fs::create_dir_all(&dir).unwrap();
    println!("{}", celular(Path::new(&dir)).await.display());
}
