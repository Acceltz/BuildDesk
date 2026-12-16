//! Paso 4.5i: borrar y restablecer cuentas de correo, números de WhatsApp, correos y chats, con datos inventados:
//! IMAP de mentira en 127.0.0.1 (`crates/correo/tests/comun`) y un canal de WhatsApp en memoria. Nada real.
#![cfg(windows)]

#[path = "../../../crates/correo/tests/comun/servidor_imap.rs"]
mod servidor_imap;
#[path = "../../../crates/whatsapp/tests/comun/mod.rs"]
mod wa;

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use chrono::NaiveDate;
use correo::cuentas::{self, Cuenta, Nueva};
use correo::sincronizar::{Entorno, abrir, revisar};
use nucleo::base::SqlitePool;
use nucleo::carpeta::Carpeta;
use nucleo::config::{Correo as CorreoConfig, Organizacion};
use servidor_imap::{CLAVE, estado_con, servidor};
use tablero::borrar::{Cuanto, Modo, Que, cuanto, hacer};
use wa::{Falso, ORG, con_medio, texto};
use whatsapp::chats;

struct Banco {
    _tmp: tempfile::TempDir,
    carpeta: Carpeta,
    pool: SqlitePool,
}

async fn banco() -> Banco {
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = Carpeta::en(tmp.path().join("TableroObras")).unwrap();
    let pool = nucleo::base::abrir(&carpeta.base()).await.unwrap();
    nucleo::base::asegurar_organizacion(
        &pool,
        &Organizacion {
            id: ORG.into(),
            nombre: "Prueba".into(),
        },
    )
    .await
    .unwrap();
    nucleo::dias_habiles::guardar_festivos(&pool, ORG, 2026..=2027)
        .await
        .unwrap();
    Banco {
        _tmp: tmp,
        carpeta,
        pool,
    }
}

impl Banco {
    async fn contar(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    async fn sql(&self, sql: &'static str) {
        sqlx::query(sql)
            .bind(ORG)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    /// Todos los archivos de la carpeta de datos (sin la base, los respaldos ni el registro).
    fn archivos(&self) -> BTreeSet<String> {
        fn recorrer(raiz: &Path, dir: &Path, lista: &mut BTreeSet<String>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    recorrer(raiz, &p, lista);
                } else {
                    lista.insert(
                        p.strip_prefix(raiz)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        let mut lista = BTreeSet::new();
        for sub in ["correo", "adjuntos", "claves", "whatsapp"] {
            recorrer(
                self.carpeta.raiz(),
                &self.carpeta.raiz().join(sub),
                &mut lista,
            );
        }
        lista
    }

    async fn cuenta(&self, direccion: &str, puerto: u16) -> Cuenta {
        nucleo::claves::guardar(&self.carpeta, &cuentas::nombre_clave(direccion), CLAVE).unwrap();
        cuentas::agregar(
            &self.pool,
            ORG,
            &Nueva {
                direccion,
                proveedor: "imap",
                servidor: Some("127.0.0.1"),
                puerto: Some(puerto),
                usuario: None,
                contrato_id: None,
            },
        )
        .await
        .unwrap()
    }

    async fn leer(&self, cuenta: &Cuenta) {
        let config = CorreoConfig::default();
        let e = Entorno::cargar(&self.pool, &self.carpeta, ORG, &config)
            .await
            .unwrap();
        let hoy = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        revisar(&e, cuenta, abrir(cuenta, &self.carpeta, &config), hoy)
            .await
            .unwrap();
    }

    /// (Message-ID, cuenta) de cada copia guardada.
    async fn copias(&self) -> BTreeSet<(String, String)> {
        sqlx::query_as::<_, (String, String)>(
            "SELECT c.message_id, k.cuenta_id FROM correos c JOIN correo_copias k ON k.correo_id = c.id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
        .into_iter()
        .collect()
    }
}

fn correo(nombre: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/correo/tests/correos")
            .join(nombre),
    )
    .unwrap()
}

/// Dos cuentas propias: A recibió 01, 02 y 03; B recibió 02 (el mismo correo) y 05.
async fn dos_cuentas(b: &Banco) -> (Cuenta, Cuenta) {
    let pa = servidor(estado_con(
        ["01-requerimiento.eml", "02-peticion.eml", "03-boletin.eml"]
            .map(correo)
            .to_vec(),
        vec![],
    ))
    .await;
    let pb = servidor(estado_con(
        ["02-peticion.eml", "05-respuesta-html.eml"]
            .map(correo)
            .to_vec(),
        vec![],
    ))
    .await;
    let a = b.cuenta("a@propia.example", pa).await;
    let cb = b.cuenta("b@propia.example", pb).await;
    b.leer(&a).await;
    b.leer(&cb).await;
    (a, cb)
}

#[tokio::test]
async fn borrar_una_cuenta_de_correo_deja_lo_compartido_y_no_toca_la_otra() {
    let b = banco().await;
    let (a, cb) = dos_cuentas(&b).await;
    assert_eq!(b.contar("SELECT COUNT(*) FROM correos").await, 4);
    // Lo de Claude y del usuario sobre un correo de A.
    b.sql(
        "INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, creada)
         SELECT 'p1', ?1, 'correo', id, 'respuesta', 'Listo', '2026-12-15' FROM correos
         WHERE message_id = 'req14@entidad.example'",
    )
    .await;
    let antes = b.archivos();
    let dir_a = correo::guardar::carpeta_de_cuenta("a@propia.example");
    let dir_b = correo::guardar::carpeta_de_cuenta("b@propia.example");
    let otra_antes: Vec<String> = antes
        .iter()
        .filter(|r| r.contains(&dir_b))
        .cloned()
        .collect();
    assert!(!otra_antes.is_empty());

    let previo = cuanto(&b.pool, ORG, Que::CuentaCorreo(&a.id), Modo::Borrar)
        .await
        .unwrap();
    assert_eq!(
        previo,
        Cuanto {
            nombre: "a@propia.example".into(),
            correos: 2,
            archivos: 3, // dos .eml y el PDF del requerimiento
            claude: 1,
            compartidos: 1,
            ..Cuanto::default()
        }
    );
    // Sin escribir bien el nombre de la cuenta no se borra nada.
    assert!(
        hacer(
            &b.pool,
            &b.carpeta,
            ORG,
            Que::CuentaCorreo(&a.id),
            Modo::Borrar,
            Some("a@propia")
        )
        .await
        .is_err()
    );
    assert_eq!(b.contar("SELECT COUNT(*) FROM correos").await, 4);

    let hecho = hacer(
        &b.pool,
        &b.carpeta,
        ORG,
        Que::CuentaCorreo(&a.id),
        Modo::Borrar,
        Some("  A@Propia.example "),
    )
    .await
    .unwrap();
    assert_eq!(hecho, previo);
    // En la base: nada de A; el correo compartido queda de B, con sus datos.
    assert_eq!(b.contar("SELECT COUNT(*) FROM cuentas_correo").await, 1);
    assert_eq!(b.contar("SELECT COUNT(*) FROM correos").await, 2);
    let de_b: Vec<(String, String)> =
        sqlx::query_as("SELECT message_id, cuenta_id FROM correos ORDER BY message_id")
            .fetch_all(&b.pool)
            .await
            .unwrap();
    assert!(de_b.iter().all(|(_, c)| *c == cb.id), "{de_b:?}");
    for sql in [
        "SELECT COUNT(*) FROM correo_copias WHERE cuenta_id NOT IN (SELECT id FROM cuentas_correo)",
        "SELECT COUNT(*) FROM cuentas_carpetas WHERE cuenta_id NOT IN (SELECT id FROM cuentas_correo)",
        "SELECT COUNT(*) FROM adjuntos WHERE correo_id NOT IN (SELECT id FROM correos)",
        "SELECT COUNT(*) FROM propuestas",
        "SELECT COUNT(*) FROM preguntas WHERE objeto_id NOT IN (SELECT id FROM correos)",
        "SELECT COUNT(*) FROM plazos WHERE origen_id NOT IN (SELECT id FROM correos)",
        "SELECT COUNT(*) FROM busqueda WHERE tipo = 'correo' AND objeto_id NOT IN (SELECT id FROM correos)",
        "SELECT COUNT(*) FROM archivos_por_borrar",
    ] {
        assert_eq!(b.contar(sql).await, 0, "{sql}");
    }
    // En la carpeta: sin sus archivos ni su clave; los de B y el .eml compartido siguen.
    let despues = b.archivos();
    // El .eml del compartido se guardó en la carpeta de A (llegó primero ahí) y se queda: B lo usa.
    let compartido: String = sqlx::query_scalar(
        "SELECT ruta_eml FROM correos WHERE message_id = 'peticion-001@correo.example'",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    assert!(
        despues
            .iter()
            .all(|r| !r.contains(&dir_a) || *r == compartido),
        "{despues:?}"
    );
    for r in &otra_antes {
        assert!(despues.contains(r), "falta {r}");
    }
    assert!(b.carpeta.raiz().join(&compartido).is_file());
    assert_eq!(despues.len(), antes.len() - 4, "3 archivos y la clave");
    // El respaldo de justo antes, y la auditoría sin el contenido.
    assert!(
        std::fs::read_dir(b.carpeta.respaldos())
            .unwrap()
            .flatten()
            .any(|e| e
                .file_name()
                .to_string_lossy()
                .starts_with("antes-de-borrar-"))
    );
    let detalle: String =
        sqlx::query_scalar("SELECT detalle FROM auditoria WHERE accion = 'cuenta_correo_borrada'")
            .fetch_one(&b.pool)
            .await
            .unwrap();
    assert!(
        detalle.contains("2 correos") && !detalle.contains("Requerimiento"),
        "{detalle}"
    );
}

#[tokio::test]
async fn restablecer_una_cuenta_de_correo_la_vuelve_a_llenar_igual() {
    let b = banco().await;
    let (a, _) = dos_cuentas(&b).await;
    let (copias, archivos) = (b.copias().await, b.archivos());
    let hecho = hacer(
        &b.pool,
        &b.carpeta,
        ORG,
        Que::CuentaCorreo(&a.id),
        Modo::Restablecer(0),
        Some("a@propia.example"),
    )
    .await
    .unwrap();
    assert_eq!((hecho.correos, hecho.compartidos), (2, 1));
    assert_eq!(b.contar("SELECT COUNT(*) FROM correos").await, 2);
    assert_eq!(b.contar("SELECT COUNT(*) FROM cuentas_carpetas WHERE cuenta_id IN (SELECT id FROM cuentas_correo WHERE direccion LIKE 'a@%')").await, 0);
    assert!(
        b.carpeta
            .raiz()
            .join("claves")
            .join(format!("{}.bin", a.clave))
            .is_file(),
        "la clave se queda"
    );
    b.leer(&a).await;
    assert_eq!(b.copias().await, copias);
    assert_eq!(b.archivos(), archivos);

    // Con la primera descarga limitada (3 meses), lo más viejo no volvería: se queda con su archivo y su copia.
    b.sql(
        "UPDATE correos SET fecha = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-2 years')
         WHERE message_id = 'boletin-77@tienda.example'",
    )
    .await;
    b.sql(
        "UPDATE correos SET fecha = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 day')
         WHERE message_id = 'req14@entidad.example'",
    )
    .await;
    let previo = cuanto(&b.pool, ORG, Que::CuentaCorreo(&a.id), Modo::Restablecer(3))
        .await
        .unwrap();
    let hecho = hacer(
        &b.pool,
        &b.carpeta,
        ORG,
        Que::CuentaCorreo(&a.id),
        Modo::Restablecer(3),
        Some("a@propia.example"),
    )
    .await
    .unwrap();
    assert_eq!(hecho, previo);
    assert_eq!(hecho.correos, 1, "solo el de la ventana");
    let quedan: BTreeSet<String> = sqlx::query_scalar("SELECT message_id FROM correos")
        .fetch_all(&b.pool)
        .await
        .unwrap()
        .into_iter()
        .collect();
    assert!(quedan.contains("boletin-77@tienda.example"), "{quedan:?}");
    assert!(!quedan.contains("req14@entidad.example"));
    b.leer(&a).await;
    assert_eq!(b.copias().await, copias, "sin repetir el viejo");
    assert_eq!(b.archivos(), archivos);
}

/// Revisión: un correo borrado suelto no vuelve aunque la cuenta se lea otra vez desde el principio («Reintentar»
/// los saltados), y su contacto juntado solo se va con él.
#[tokio::test]
async fn un_correo_borrado_suelto_no_vuelve_al_releer_la_cuenta() {
    let b = banco().await;
    let (a, _) = dos_cuentas(&b).await;
    let id: String =
        sqlx::query_scalar("SELECT id FROM correos WHERE message_id = 'req14@entidad.example'")
            .fetch_one(&b.pool)
            .await
            .unwrap();
    let remitente: String = sqlx::query_scalar("SELECT LOWER(remitente) FROM correos WHERE id = ?")
        .bind(&id)
        .fetch_one(&b.pool)
        .await
        .unwrap();
    // Una ficha que el Tablero juntó sola con ese remitente y su WhatsApp (con el nombre sacado del correo), y una
    // del equipo, que no se toca.
    for (persona, equipo) in [("pa", 0), ("pe", 1)] {
        sqlx::query(
            "INSERT INTO personas (id, organizacion_id, nombre, equipo, creada)
             SELECT ?, ?, COALESCE(remitente_nombre, LOWER(remitente)), ?, 'x' FROM correos WHERE id = ?",
        )
        .bind(persona)
        .bind(ORG)
        .bind(equipo)
        .bind(&id)
        .execute(&b.pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO persona_contactos (organizacion_id, persona_id, tipo, valor, origen, creado)
         VALUES (?1, 'pa', 'correo', ?2, 'auto', 'x'), (?1, 'pa', 'wa', '570000000077', 'auto', 'x'),
                (?1, 'pe', 'correo', 'otro@equipo.example', 'manual', 'x')",
    )
    .bind(ORG)
    .bind(&remitente)
    .execute(&b.pool)
    .await
    .unwrap();
    b.sql(
        "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
         VALUES ('w77', ?1, '570000000077@s.whatsapp.net', 'Ing. de obra', 0, 'x')",
    )
    .await;
    b.sql(
        "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio, fecha,
                                  texto, tipo, creado)
         VALUES ('m77', ?1, 'w77', 'M77', '570000000077', 'Ing. por WhatsApp', 0, 'x', 'hola', 'texto', 'x')",
    )
    .await;
    let ids = [id];
    hacer(
        &b.pool,
        &b.carpeta,
        ORG,
        Que::Correos(&ids),
        Modo::Borrar,
        None,
    )
    .await
    .unwrap();
    assert_eq!(b.contar("SELECT COUNT(*) FROM correos_borrados").await, 1);
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM correos_borrados WHERE huella LIKE '%req14%'")
            .await,
        0,
        "solo la huella, nada legible"
    );
    // La ficha mixta se queda por su WhatsApp, sin el correo borrado y con el nombre que da su WhatsApp; la del
    // equipo, igual.
    let fichas: Vec<(String, String)> =
        sqlx::query_as("SELECT id, nombre FROM personas ORDER BY id")
            .fetch_all(&b.pool)
            .await
            .unwrap();
    assert_eq!(
        fichas[0],
        ("pa".to_string(), "Ing. por WhatsApp".to_string())
    );
    assert_eq!(fichas.len(), 2);
    assert_ne!(fichas[1].1, "Ing. por WhatsApp", "la del equipo no se toca");
    let contactos: Vec<(String, String)> =
        sqlx::query_as("SELECT persona_id, tipo FROM persona_contactos ORDER BY persona_id, tipo")
            .fetch_all(&b.pool)
            .await
            .unwrap();
    assert_eq!(
        contactos,
        [
            ("pa".to_string(), "wa".to_string()),
            ("pe".to_string(), "correo".to_string())
        ]
    );
    // Lo suelto deja sus archivos apuntados para cuando arranque el servicio.
    assert!(b.contar("SELECT COUNT(*) FROM archivos_por_borrar").await > 0);
    let (borrados, quedan) = tablero::borrar::borrar_archivos(&b.pool, &b.carpeta, ORG)
        .await
        .unwrap();
    assert_eq!((borrados, quedan), (2, 0), "el .eml y el PDF");

    cuentas::reintentar_saltados(&b.pool, ORG, &a)
        .await
        .unwrap();
    b.leer(&a).await;
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM correos WHERE message_id = 'req14@entidad.example'")
            .await,
        0,
        "no vuelve"
    );
    assert_eq!(b.contar("SELECT COUNT(*) FROM correos").await, 3);
}

/// El canal en memoria: un grupo con los dos números propios, un chat de cada número (con la misma foto) y lo que
/// el motor dejó en su buzón.
fn canal() -> Falso {
    let mut c = Falso::default();
    c.chat(
        "120000000000000001@g.us",
        "Comité de obra",
        vec![
            texto("G1", 2, 0, "Reunión el viernes"),
            texto("G2", 1, 0, "Listo"),
        ],
    );
    c.chat(
        "570000000011@s.whatsapp.net",
        "Residente",
        vec![
            texto("R1", 2, 0, "Acta de vecindad"),
            con_medio("R2", 1, "image", None),
        ],
    );
    c.chat(
        "570000000022@s.whatsapp.net",
        "Proveedor",
        vec![
            texto("V1", 2, 0, "Cotización"),
            con_medio("V2", 1, "image", None),
        ],
    );
    c.archivos
        .insert("R2".into(), b"\xFF\xD8la-misma-foto".to_vec());
    c.archivos
        .insert("V2".into(), b"\xFF\xD8la-misma-foto".to_vec());
    c
}

async fn whatsapp_de_prueba(b: &Banco, c: &mut Falso) {
    let destino = whatsapp::sincronizar::Destino {
        pool: &b.pool,
        datos: &b.carpeta,
        org: ORG,
    };
    whatsapp::sincronizar::revisar(&destino, c).await.unwrap();
    for sql in [
        "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada) VALUES
         ('n1', ?1, 'Celular de obra', '573000000001', '2026-12-01'),
         ('n2', ?1, 'Personal', '573000000002', '2026-12-01')",
        "INSERT INTO wa_chat_numeros (organizacion_id, chat_jid, numero) VALUES
         (?1, '120000000000000001@g.us', '573000000001'), (?1, '120000000000000001@g.us', '573000000002'),
         (?1, '570000000011@s.whatsapp.net', '573000000001'), (?1, '570000000022@s.whatsapp.net', '573000000002')",
        // Lo que el motor del número 1 dejó en su buzón.
        "INSERT INTO wa_motor_chats (organizacion_id, jid, nombre) VALUES (?1, '570000000011@s.whatsapp.net', 'Residente')",
        "INSERT INTO wa_motor_mensajes (organizacion_id, chat_jid, id, remitente, mio, fecha, recibido, cuenta_id)
         VALUES (?1, '570000000011@s.whatsapp.net', 'R1', '570000000011', 0, '2026-12-13T00:00:00Z', 'x', 'n1'),
                (?1, '120000000000000001@g.us', 'G1', '570000000099', 0, '2026-12-13T00:00:00Z', 'x', 'n1')",
        // Lo de Claude del chat del residente.
        "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, creada)
         SELECT 'v1', ?1, id, 'x' FROM wa_chats WHERE canal_id = '570000000011@s.whatsapp.net'",
        "INSERT INTO claude_mensajes (id, organizacion_id, conversacion_id, rol, texto, fecha) VALUES ('cm1', ?1, 'v1', 'usuario', 'hola', 'x')",
        "INSERT INTO claude_notas (organizacion_id, chat_id, como_hablo, actualizada)
         SELECT ?1, id, 'De usted', 'x' FROM wa_chats WHERE canal_id = '570000000011@s.whatsapp.net'",
        "INSERT INTO claude_alertas (id, organizacion_id, chat_jid, mensaje, fecha, motivo, creada)
         VALUES ('al1', ?1, '570000000011@s.whatsapp.net', 'R1', 'x', 'parece una orden', 'x')",
        "INSERT INTO wa_reglas_claude (organizacion_id, chat_jid, instruccion, creada)
         VALUES (?1, '570000000011@s.whatsapp.net', 'Responde que mañana', 'x')",
        "INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, creada)
         SELECT 'pw', ?1, 'wa_chat', id, 'respuesta', 'Listo', 'x' FROM wa_chats WHERE canal_id = '570000000011@s.whatsapp.net'",
    ] {
        b.sql(sql).await;
    }
    for nombre in ["Residente", "Proveedor"] {
        let chat = chats::buscar(&b.pool, ORG, nombre).await.unwrap();
        chats::marcar_trabajo(&b.pool, ORG, &chat, None)
            .await
            .unwrap();
    }
    whatsapp::sincronizar::revisar(&destino, c).await.unwrap();
    // Las sesiones de los dos números (llaves de mentira).
    for n in ["n1", "n2"] {
        let s = whatsapp::motor::sesion(&b.carpeta, n);
        std::fs::create_dir_all(s.parent().unwrap()).unwrap();
        std::fs::write(s, b"llaves de mentira").unwrap();
    }
}

#[tokio::test]
async fn borrar_un_numero_quita_sus_chats_y_lo_de_claude_y_deja_el_grupo_compartido() {
    let b = banco().await;
    let mut c = canal();
    whatsapp_de_prueba(&b, &mut c).await;
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_adjuntos WHERE huella IS NOT NULL")
            .await,
        2
    );
    let foto: String = sqlx::query_scalar("SELECT DISTINCT ruta FROM wa_adjuntos")
        .fetch_one(&b.pool)
        .await
        .unwrap();

    // Fichas juntadas solas: la del residente (su chat se borra) y la de quien escribe también en el grupo, que se
    // queda.
    b.sql(
        "INSERT INTO personas (id, organizacion_id, nombre, equipo, creada) VALUES
         ('p11', ?1, 'Residente', 0, 'x'), ('p01', ?1, 'Del grupo', 0, 'x')",
    )
    .await;
    b.sql(
        "INSERT INTO persona_contactos (organizacion_id, persona_id, tipo, valor, origen, creado) VALUES
         (?1, 'p11', 'wa', '570000000011', 'auto', 'x'), (?1, 'p01', 'wa', '570000000001', 'auto', 'x')",
    )
    .await;
    // De las otras ramas de la versión 2: lo que WhatsApp avisó (una edición en cada chat), un mensaje que también
    // vino en un chat exportado y un resumen del día con un punto de cada chat.
    for sql in [
        "INSERT INTO wa_cambios (organizacion_id, chat_canal_id, id, mensaje, tipo, texto, autor, mio, fecha, recibido,
                                 estado)
         VALUES (?1, '570000000011@s.whatsapp.net', 'E1', 'R1', 'editado', 'Acta lista', '570000000011', 0, 'x', 'x',
                 'aplicado'),
                (?1, '120000000000000001@g.us', 'E2', 'G1', 'editado', 'Reunión el sábado', '570000000099', 0, 'x',
                 'x', 'aplicado')",
        "INSERT INTO wa_juntados (organizacion_id, chat_id, origen, clave, mensaje_id, creado)
         SELECT ?1, chat_id, 'exportacion', 'k1', id, 'x' FROM wa_mensajes WHERE canal_id = 'R1'",
        "INSERT INTO claude_resumenes (id, organizacion_id, dia, creado, como, estado, resumen, puntos)
         SELECT 'r1', ?1, '2026-12-15', 'x', 'solo', 'hecho', 'Hoy',
                json_array(json_object('tipo', 'pedido', 'texto', 'El acta del residente', 'quien', '',
                                       'correos', json_array(), 'chats', json_array(r.id)),
                           json_object('tipo', 'nuevo', 'texto', 'La cotización', 'quien', '',
                                       'correos', json_array(), 'chats', json_array(p.id)))
         FROM wa_chats r, wa_chats p
         WHERE r.canal_id = '570000000011@s.whatsapp.net' AND p.canal_id = '570000000022@s.whatsapp.net'",
    ] {
        b.sql(sql).await;
    }
    let previo = cuanto(&b.pool, ORG, Que::Numero("n1"), Modo::Borrar)
        .await
        .unwrap();
    assert_eq!(
        previo,
        Cuanto {
            nombre: "Celular de obra".into(),
            chats: 1,
            mensajes: 2,
            archivos: 1,
            claude: 6, // conversación, nota, alerta, regla, propuesta y un punto del resumen del día
            compartidos: 1,
            ..Cuanto::default()
        }
    );
    hacer(
        &b.pool,
        &b.carpeta,
        ORG,
        Que::Numero("n1"),
        Modo::Borrar,
        Some("celular de obra"),
    )
    .await
    .unwrap();

    let canales: Vec<String> =
        sqlx::query_scalar("SELECT canal_id FROM wa_chats ORDER BY canal_id")
            .fetch_all(&b.pool)
            .await
            .unwrap();
    assert_eq!(
        canales,
        ["120000000000000001@g.us", "570000000022@s.whatsapp.net"]
    );
    for sql in [
        "SELECT COUNT(*) FROM wa_cuentas WHERE id = 'n1'",
        "SELECT COUNT(*) FROM wa_mensajes WHERE chat_id NOT IN (SELECT id FROM wa_chats)",
        "SELECT COUNT(*) FROM claude_conversaciones",
        "SELECT COUNT(*) FROM claude_mensajes",
        "SELECT COUNT(*) FROM claude_notas",
        "SELECT COUNT(*) FROM claude_alertas",
        "SELECT COUNT(*) FROM wa_reglas_claude",
        "SELECT COUNT(*) FROM propuestas",
        "SELECT COUNT(*) FROM wa_motor_chats",
        "SELECT COUNT(*) FROM wa_motor_mensajes WHERE chat_jid = '570000000011@s.whatsapp.net'",
        "SELECT COUNT(*) FROM wa_motor_mensajes WHERE cuenta_id = 'n1'",
        "SELECT COUNT(*) FROM wa_chat_numeros WHERE numero = '573000000001'",
        "SELECT COUNT(*) FROM busqueda WHERE tipo = 'wa' AND objeto_id NOT IN (SELECT id FROM wa_mensajes)",
        "SELECT COUNT(*) FROM busqueda_chats WHERE chat_id NOT IN (SELECT id FROM wa_chats)",
        "SELECT COUNT(*) FROM wa_cambios WHERE chat_canal_id = '570000000011@s.whatsapp.net'",
        "SELECT COUNT(*) FROM wa_juntados", // en cascada, con su mensaje
    ] {
        assert_eq!(b.contar(sql).await, 0, "{sql}");
    }
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_cambios").await,
        1,
        "la del grupo se queda"
    );
    let puntos: String = sqlx::query_scalar("SELECT puntos FROM claude_resumenes WHERE id = 'r1'")
        .fetch_one(&b.pool)
        .await
        .unwrap();
    assert!(
        puntos.contains("La cotización") && !puntos.contains("residente"),
        "solo se va el punto del chat borrado: {puntos}"
    );
    let personas: Vec<String> = sqlx::query_scalar("SELECT id FROM personas")
        .fetch_all(&b.pool)
        .await
        .unwrap();
    assert_eq!(personas, ["p01"], "la del residente se fue con su chat");
    // El grupo sigue entero (con sus mensajes) y ahora es solo del otro número.
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 4);
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_motor_mensajes").await, 1);
    // La foto la usa también el chat del otro número: se queda. La sesión del número borrado, no.
    assert!(b.carpeta.raiz().join(&foto).is_file());
    assert!(!whatsapp::motor::sesion(&b.carpeta, "n1").exists());
    assert!(whatsapp::motor::sesion(&b.carpeta, "n2").exists());
}

#[tokio::test]
async fn restablecer_un_numero_lo_vuelve_a_llenar_igual_y_borrar_un_chat_suelto() {
    let b = banco().await;
    let mut c = canal();
    whatsapp_de_prueba(&b, &mut c).await;
    let mensajes = || async {
        sqlx::query_as::<_, (String, String, String)>(
            "SELECT w.canal_id, m.canal_id, m.texto FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id ORDER BY 1, 2",
        )
        .fetch_all(&b.pool)
        .await
        .unwrap()
    };
    // Un mensaje que llegó primero en un chat exportado y después también por el motor (está en el buzón), y otro
    // del motor que también vino en una exportación: ninguno se toca al restablecer. Y una edición ya aplicada.
    for sql in [
        "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado,
                                  origen)
         SELECT 'x3', ?1, id, 'R3', '570000000011', 0, '2026-12-12T00:00:00Z', 'Vino en el chat exportado', 'texto',
                'x', 'exportacion'
         FROM wa_chats WHERE canal_id = '570000000011@s.whatsapp.net'",
        "INSERT INTO wa_motor_mensajes (organizacion_id, chat_jid, id, remitente, mio, fecha, recibido, cuenta_id)
         VALUES (?1, '570000000011@s.whatsapp.net', 'R3', '570000000011', 0, '2026-12-12T00:00:00Z', 'x', 'n1')",
        "INSERT INTO wa_juntados (organizacion_id, chat_id, origen, clave, mensaje_id, creado)
         SELECT ?1, chat_id, 'exportacion', 'k3', id, 'x' FROM wa_mensajes WHERE canal_id = 'G1'",
        "INSERT INTO wa_cambios (organizacion_id, chat_canal_id, id, mensaje, tipo, texto, autor, mio, fecha, recibido,
                                 estado)
         VALUES (?1, '570000000011@s.whatsapp.net', 'E1', 'R1', 'editado', 'Acta lista', '570000000011', 0, 'x', 'x',
                 'aplicado')",
    ] {
        b.sql(sql).await;
    }
    let (antes, archivos) = (mensajes().await, b.archivos());
    let r2 = || async {
        sqlx::query_as::<_, (String, String, Option<String>)>(
            "SELECT m.id, m.texto, a.huella FROM wa_mensajes m JOIN wa_adjuntos a ON a.mensaje_id = m.id
             WHERE m.canal_id = 'R2'",
        )
        .fetch_one(&b.pool)
        .await
        .unwrap()
    };
    let r2_antes = r2().await;
    let hecho = hacer(
        &b.pool,
        &b.carpeta,
        ORG,
        Que::Numero("n1"),
        Modo::Restablecer(0),
        Some("Celular de obra"),
    )
    .await
    .unwrap();
    // Del chat del residente, solo R1 está en el buzón del motor. R2 (con su foto) no está: es como lo que trajo el
    // conector viejo; la revisión no lo volvería a traer, así que se queda tal cual.
    assert_eq!((hecho.chats, hecho.mensajes, hecho.claude), (1, 1, 0));
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 6);
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_mensajes WHERE id = 'x3' AND origen = 'exportacion'")
            .await,
        1,
        "lo importado no se toca, aunque esté en el buzón"
    );
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_juntados").await, 1);
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_cambios WHERE id = 'E1' AND estado = 'pendiente'")
            .await,
        1,
        "la edición se vuelve a aplicar al mensaje que vuelve"
    );
    assert_eq!(r2().await, r2_antes);
    // Lo de Claude, la marca y la sesión se quedan.
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM claude_conversaciones").await,
        1
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_chats WHERE marca = 'trabajo'")
            .await,
        2
    );
    assert!(whatsapp::motor::sesion(&b.carpeta, "n1").exists());
    let destino = whatsapp::sincronizar::Destino {
        pool: &b.pool,
        datos: &b.carpeta,
        org: ORG,
    };
    // Lo vuelve a llenar el buzón del motor de verdad (lo que hace el servicio): vuelve R1 y R2 sigue.
    let mut buzon = whatsapp::motor::Buzon::nuevo(b.pool.clone(), ORG.into(), Default::default());
    whatsapp::sincronizar::revisar(&destino, &mut buzon)
        .await
        .unwrap();
    let ids = |l: Vec<(String, String, String)>| {
        l.into_iter()
            .map(|(chat, m, _)| (chat, m))
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(mensajes().await), ids(antes.clone()));
    assert_eq!(r2().await, r2_antes);
    assert_eq!(b.archivos(), archivos);
    // Y con el canal de mentira (que trae todo) tampoco se repite nada.
    whatsapp::sincronizar::revisar(&destino, &mut c)
        .await
        .unwrap();
    assert_eq!(ids(mensajes().await), ids(antes));

    // Un chat suelto (el grupo, aunque sea de dos números): se va con su buzón y no vuelve en la próxima revisión del
    // motor (con un canal que ya no lo trae).
    let grupo = chats::buscar(&b.pool, ORG, "Comité").await.unwrap();
    let previo = cuanto(&b.pool, ORG, Que::Chat(&grupo.id), Modo::Borrar)
        .await
        .unwrap();
    assert_eq!((previo.chats, previo.mensajes), (1, 2));
    hacer(
        &b.pool,
        &b.carpeta,
        ORG,
        Que::Chat(&grupo.id),
        Modo::Borrar,
        None,
    )
    .await
    .unwrap();
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_chats").await, 2);
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_motor_mensajes").await, 2);
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_juntados").await,
        0,
        "se fue con el grupo (en cascada)"
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_chat_numeros WHERE chat_jid LIKE '%g.us'")
            .await,
        0
    );
    // Correos sueltos: solo se borran (no se restablecen).
    assert!(
        hacer(
            &b.pool,
            &b.carpeta,
            ORG,
            Que::Chat(&grupo.id),
            Modo::Restablecer(0),
            None
        )
        .await
        .is_err()
    );
}

/// Borrar una cuenta mientras el servicio la está leyendo: la app detiene el servicio (que corta la lectura y hace
/// su respaldo), borra con otra conexión y se reabre. No queda nada a medias ni vuelve nada de la cuenta borrada.
#[tokio::test(flavor = "multi_thread")]
async fn borrar_una_cuenta_mientras_el_servicio_la_lee() {
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = Carpeta::en(tmp.path().join("TableroObras")).unwrap();
    // Muchos correos (inventados a partir de uno), para que la lectura siga cuando se pide cerrar.
    let base = String::from_utf8(correo("02-peticion.eml")).unwrap();
    let muchos: Vec<Vec<u8>> = (0..400)
        .map(|i| {
            base.replace(
                "peticion-001@correo.example",
                &format!("peticion-{i:03}@correo.example"),
            )
            .into_bytes()
        })
        .collect();
    let puerto = servidor(estado_con(muchos, vec![])).await;
    let s = tablero::sesion::abrir(carpeta.clone(), "servicio")
        .await
        .unwrap();
    let org = s.org().to_string();
    nucleo::claves::guardar(&carpeta, &cuentas::nombre_clave("a@propia.example"), CLAVE).unwrap();
    let cuenta = cuentas::agregar(
        &s.pool,
        &org,
        &Nueva {
            direccion: "a@propia.example",
            proveedor: "imap",
            servidor: Some("127.0.0.1"),
            puerto: Some(puerto),
            usuario: None,
            contrato_id: None,
        },
    )
    .await
    .unwrap();
    let pool = s.pool.clone();
    let (cerrar, cierre) = tokio::sync::oneshot::channel::<()>();
    let servicio = tokio::spawn(tablero::servicio::correr(
        s,
        async {
            let _ = cierre.await;
            "prueba"
        },
        tablero::servicio::Enlace::default(),
    ));
    // Hasta que haya guardado algo.
    let mut guardados = 0;
    for _ in 0..600 {
        guardados = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM correos")
            .fetch_one(&pool)
            .await
            .unwrap_or(0);
        if guardados > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(guardados > 0, "el servicio no leyó nada");
    cerrar.send(()).unwrap();
    servicio.await.unwrap().unwrap();

    let pool = nucleo::base::abrir(&carpeta.base()).await.unwrap();
    hacer(
        &pool,
        &carpeta,
        &org,
        Que::CuentaCorreo(&cuenta.id),
        Modo::Borrar,
        Some("a@propia.example"),
    )
    .await
    .unwrap();
    for sql in [
        "SELECT COUNT(*) FROM correos",
        "SELECT COUNT(*) FROM correo_copias",
        "SELECT COUNT(*) FROM cuentas_correo",
        "SELECT COUNT(*) FROM cuentas_carpetas",
        "SELECT COUNT(*) FROM busqueda WHERE tipo = 'correo'",
        "SELECT COUNT(*) FROM archivos_por_borrar",
    ] {
        let n: i64 = sqlx::query_scalar(sql).fetch_one(&pool).await.unwrap();
        assert_eq!(n, 0, "{sql}");
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM correos")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 0, "nada escribe después");
    let dir = correo::guardar::carpeta_de_cuenta("a@propia.example");
    assert!(!carpeta.raiz().join("correo").join(&dir).exists());
    assert!(!carpeta.raiz().join("adjuntos").join(&dir).exists());
    assert!(
        !carpeta
            .raiz()
            .join("claves")
            .join(format!("{}.bin", cuenta.clave))
            .exists()
    );
}
