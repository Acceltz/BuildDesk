//! Paso 4.5i y versión 3.1: borrar cuentas de correo, números de WhatsApp, correos y chats, con datos inventados:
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
use tablero::borrar::{Cuanto, Entera, Que, cuanto, hacer};
use wa::{Falso, ORG, con_medio, texto};
use whatsapp::chats;

struct Banco {
    _tmp: ::pruebas::Temporal,
    carpeta: Carpeta,
    pool: SqlitePool,
}

async fn banco() -> Banco {
    let tmp = ::pruebas::carpeta();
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

    let mut previo = cuanto(&b.pool, &b.carpeta, ORG, Que::CuentaCorreo(&a.id))
        .await
        .unwrap();
    assert!(previo.bytes > 0);
    let bytes = std::mem::take(&mut previo.bytes);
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
        Some("  A@Propia.example "),
    )
    .await
    .unwrap();
    assert_eq!(hecho, Cuanto { bytes, ..previo });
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
         VALUES (?1, 'pa', 'correo', ?2, 'auto', 'x'), (?1, 'pa', 'wa', '573000000087', 'auto', 'x'),
                (?1, 'pe', 'correo', 'otro@equipo.example', 'manual', 'x')",
    )
    .bind(ORG)
    .bind(&remitente)
    .execute(&b.pool)
    .await
    .unwrap();
    b.sql(
        "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
         VALUES ('w77', ?1, '573000000087@s.whatsapp.net', 'Ing. de obra', 0, 'x')",
    )
    .await;
    b.sql(
        "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio, fecha,
                                  texto, tipo, creado)
         VALUES ('m77', ?1, 'w77', 'M77', '573000000087', 'Ing. por WhatsApp', 0, 'x', 'hola', 'texto', 'x')",
    )
    .await;
    let ids = [id];
    hacer(&b.pool, &b.carpeta, ORG, Que::Correos(&ids), None)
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
        "573000000051@s.whatsapp.net",
        "Residente",
        vec![
            texto("R1", 2, 0, "Acta de vecindad"),
            con_medio("R2", 1, "image", None),
        ],
    );
    c.chat(
        "573000000062@s.whatsapp.net",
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
         (?1, '573000000051@s.whatsapp.net', '573000000001'), (?1, '573000000062@s.whatsapp.net', '573000000002')",
        // Lo que el motor del número 1 dejó en su buzón.
        "INSERT INTO wa_motor_chats (organizacion_id, jid, nombre) VALUES (?1, '573000000051@s.whatsapp.net', 'Residente')",
        "INSERT INTO wa_motor_mensajes (organizacion_id, chat_jid, id, remitente, mio, fecha, recibido, cuenta_id)
         VALUES (?1, '573000000051@s.whatsapp.net', 'R1', '573000000051', 0, '2026-12-13T00:00:00Z', 'x', 'n1'),
                (?1, '120000000000000001@g.us', 'G1', '573000000089', 0, '2026-12-13T00:00:00Z', 'x', 'n1')",
        // Lo de Claude del chat del residente.
        "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, creada)
         SELECT 'v1', ?1, id, 'x' FROM wa_chats WHERE canal_id = '573000000051@s.whatsapp.net'",
        "INSERT INTO claude_mensajes (id, organizacion_id, conversacion_id, rol, texto, fecha) VALUES ('cm1', ?1, 'v1', 'usuario', 'hola', 'x')",
        "INSERT INTO claude_notas (organizacion_id, chat_id, como_hablo, actualizada)
         SELECT ?1, id, 'De usted', 'x' FROM wa_chats WHERE canal_id = '573000000051@s.whatsapp.net'",
        "INSERT INTO claude_alertas (id, organizacion_id, chat_jid, mensaje, fecha, motivo, creada)
         VALUES ('al1', ?1, '573000000051@s.whatsapp.net', 'R1', 'x', 'parece una orden', 'x')",
        "INSERT INTO wa_reglas_claude (organizacion_id, chat_jid, instruccion, creada)
         VALUES (?1, '573000000051@s.whatsapp.net', 'Responde que mañana', 'x')",
        "INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, creada)
         SELECT 'pw', ?1, 'wa_chat', id, 'respuesta', 'Listo', 'x' FROM wa_chats WHERE canal_id = '573000000051@s.whatsapp.net'",
        // Versión 3.9: una acción del orquestador por chat (su texto dice el nombre del chat).
        "INSERT INTO claude_acciones (id, organizacion_id, tipo, datos, objetos, descripcion, estado, creada)
         SELECT 'ca-' || id, ?1, 'chats', json_object('chats', json_array(id)), json_array('wa_chat:' || id),
                'Silenciar ' || canal_id, 'hecha', 'x' FROM wa_chats",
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
         (?1, 'p11', 'wa', '573000000051', 'auto', 'x'), (?1, 'p01', 'wa', '573000000041', 'auto', 'x')",
    )
    .await;
    // De las otras ramas de la versión 2: lo que WhatsApp avisó (una edición en cada chat), un mensaje que también
    // vino en un chat exportado y un resumen del día con un punto de cada chat.
    for sql in [
        "INSERT INTO wa_cambios (organizacion_id, chat_canal_id, id, mensaje, tipo, texto, autor, mio, fecha, recibido,
                                 estado)
         VALUES (?1, '573000000051@s.whatsapp.net', 'E1', 'R1', 'editado', 'Acta lista', '573000000051', 0, 'x', 'x',
                 'aplicado'),
                (?1, '120000000000000001@g.us', 'E2', 'G1', 'editado', 'Reunión el sábado', '573000000089', 0, 'x',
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
         WHERE r.canal_id = '573000000051@s.whatsapp.net' AND p.canal_id = '573000000062@s.whatsapp.net'",
    ] {
        b.sql(sql).await;
    }
    let mut previo = cuanto(
        &b.pool,
        &b.carpeta,
        ORG,
        Que::Numero {
            id: "n1",
            sin_numero: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(previo.bytes, 0, "la foto la usa también el otro número");
    previo.bytes = 0;
    assert_eq!(
        previo,
        Cuanto {
            nombre: "Celular de obra".into(),
            chats: 1,
            mensajes: 2,
            archivos: 0, // la foto se queda: la usa también el chat del otro número
            claude: 6, // conversación, nota, alerta, regla, propuesta y un punto del resumen del día
            compartidos: 1,
            ..Cuanto::default()
        }
    );
    hacer(
        &b.pool,
        &b.carpeta,
        ORG,
        Que::Numero {
            id: "n1",
            sin_numero: false,
        },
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
        ["120000000000000001@g.us", "573000000062@s.whatsapp.net"]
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
        "SELECT COUNT(*) FROM wa_motor_mensajes WHERE chat_jid = '573000000051@s.whatsapp.net'",
        "SELECT COUNT(*) FROM wa_motor_mensajes WHERE cuenta_id = 'n1'",
        "SELECT COUNT(*) FROM wa_chat_numeros WHERE numero = '573000000001'",
        "SELECT COUNT(*) FROM busqueda WHERE tipo = 'wa' AND objeto_id NOT IN (SELECT id FROM wa_mensajes)",
        "SELECT COUNT(*) FROM busqueda_chats WHERE chat_id NOT IN (SELECT id FROM wa_chats)",
        "SELECT COUNT(*) FROM wa_cambios WHERE chat_canal_id = '573000000051@s.whatsapp.net'",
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

/// Un chat suelto (el grupo, aunque sea de dos números): se va con su buzón y no vuelve en la próxima revisión del
/// motor.
#[tokio::test]
async fn borrar_un_chat_suelto() {
    let b = banco().await;
    let mut c = canal();
    whatsapp_de_prueba(&b, &mut c).await;
    b.sql(
        "INSERT INTO wa_juntados (organizacion_id, chat_id, origen, clave, mensaje_id, creado)
         SELECT ?1, chat_id, 'exportacion', 'k3', id, 'x' FROM wa_mensajes WHERE canal_id = 'G1'",
    )
    .await;
    let grupo = chats::buscar(&b.pool, ORG, "Comité").await.unwrap();
    let previo = cuanto(&b.pool, &b.carpeta, ORG, Que::Chat(&grupo.id))
        .await
        .unwrap();
    assert_eq!((previo.chats, previo.mensajes), (1, 2));
    hacer(&b.pool, &b.carpeta, ORG, Que::Chat(&grupo.id), None)
        .await
        .unwrap();
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_chats").await, 2);
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_motor_mensajes").await, 1);
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_juntados").await,
        0,
        "se fue con el grupo"
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM wa_chat_numeros WHERE chat_jid LIKE '%g.us'")
            .await,
        0
    );
    // La próxima revisión del buzón del motor no lo vuelve a traer.
    let destino = whatsapp::sincronizar::Destino {
        pool: &b.pool,
        datos: &b.carpeta,
        org: ORG,
    };
    let mut buzon = whatsapp::motor::Buzon::nuevo(b.pool.clone(), ORG.into(), Default::default());
    whatsapp::sincronizar::revisar(&destino, &mut buzon)
        .await
        .unwrap();
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_chats").await, 2);
}

/// 0.4.4 revisión: borrar un chat borra también los .ogg de las notas de voz de Claude preparadas para él (con su
/// texto dicho); las de otro chat se quedan.
#[tokio::test]
async fn borrar_un_chat_borra_sus_notas_de_voz() {
    let b = banco().await;
    let mut c = canal();
    whatsapp_de_prueba(&b, &mut c).await;
    let grupo = chats::buscar(&b.pool, ORG, "Comité").await.unwrap();
    let otro: String =
        sqlx::query_scalar("SELECT id FROM wa_chats WHERE id <> ? ORDER BY id LIMIT 1")
            .bind(&grupo.id)
            .fetch_one(&b.pool)
            .await
            .unwrap();
    for (id, chat) in [("n1", grupo.id.as_str()), ("n2", otro.as_str())] {
        let archivo = format!("voz-claude/audios/{id}.ogg");
        b.carpeta.escribir(&archivo, b"OggS inventado").unwrap();
        sqlx::query(
            "INSERT INTO voz_audios (id, organizacion_id, chat_id, archivo, texto, voz, velocidad, segundos, forma,
                                     creado)
             VALUES (?, ?, ?, ?, 'El acta va el viernes', 0, 1.0, 3, x'00', 'x')",
        )
        .bind(id)
        .bind(ORG)
        .bind(chat)
        .bind(&archivo)
        .execute(&b.pool)
        .await
        .unwrap();
    }
    hacer(&b.pool, &b.carpeta, ORG, Que::Chat(&grupo.id), None)
        .await
        .unwrap();
    let audios = b.carpeta.raiz().join("voz-claude").join("audios");
    assert!(!audios.join("n1.ogg").exists(), "la del chat borrado se va");
    assert!(audios.join("n2.ogg").exists(), "la de otro chat se queda");
    assert_eq!(b.contar("SELECT COUNT(*) FROM voz_audios").await, 1);
}

/// Versión 3.6 (n.º 407): borrar un chat borra también, de la carpeta de Claude Code, las sesiones de los borradores
/// del Vigilante de ese chat (tienen adentro lo que escribieron), además de las del panel; las de otro chat se quedan.
/// Con todo WhatsApp, las de todos.
#[tokio::test]
async fn borrar_un_chat_quita_las_sesiones_de_sus_borradores() {
    let b = banco().await;
    let mut c = canal();
    whatsapp_de_prueba(&b, &mut c).await;
    let claude = b.carpeta.raiz().parent().unwrap().join("claude-code");
    let proyecto = claude
        .join("projects")
        .join("K--datos-claude-vigilante-etiqueta-a");
    std::fs::create_dir_all(&proyecto).unwrap();
    let sesion = |n: u8| format!("00000000-0000-4000-8000-00000000000{n}");
    for n in 1..=4 {
        std::fs::write(proyecto.join(format!("{}.jsonl", sesion(n))), "{}").unwrap();
    }
    b.sql(
        "UPDATE claude_conversaciones SET sesion = '00000000-0000-4000-8000-000000000001' WHERE id = 'v1'",
    )
    .await;
    // Un borrador del Vigilante en el chat del residente (pendiente) y otro ya descartado; uno en el del proveedor.
    b.sql(
        "INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, creada, estado,
                                 automatica, sesion)
         SELECT 'b1', ?1, 'wa_chat', id, 'respuesta', 'Ya voy', 'x', 'pendiente', 1,
                '00000000-0000-4000-8000-000000000002'
         FROM wa_chats WHERE canal_id = '573000000051@s.whatsapp.net'
         UNION ALL
         SELECT 'b2', ?1, 'wa_chat', id, 'respuesta', 'Mañana', 'x', 'descartada', 1,
                '00000000-0000-4000-8000-000000000003'
         FROM wa_chats WHERE canal_id = '573000000051@s.whatsapp.net'
         UNION ALL
         SELECT 'b3', ?1, 'wa_chat', id, 'respuesta', 'Listo', 'x', 'pendiente', 1,
                '00000000-0000-4000-8000-000000000004'
         FROM wa_chats WHERE canal_id = '573000000062@s.whatsapp.net'",
    )
    .await;
    let esta = |n: u8| proyecto.join(format!("{}.jsonl", sesion(n))).exists();
    let residente = chats::buscar(&b.pool, ORG, "Residente").await.unwrap();
    tablero::borrar::hacer_con_claude(
        &b.pool,
        &b.carpeta,
        ORG,
        Que::Chat(&residente.id),
        None,
        Some(&claude),
    )
    .await
    .unwrap();
    assert!(!esta(1), "la del panel");
    assert!(!esta(2), "la del borrador pendiente");
    assert!(!esta(3), "la del borrador descartado");
    assert!(esta(4), "la del otro chat se queda");
    // Todo WhatsApp: también la del otro chat.
    tablero::borrar::hacer_con_claude(
        &b.pool,
        &b.carpeta,
        ORG,
        Que::TodoWhatsapp,
        Some(tablero::borrar::CONFIRMAR_TODO),
        Some(&claude),
    )
    .await
    .unwrap();
    assert!(!esta(4));
}

/// Versión 3.7: borrar un chat lo saca de los agentes del orquestador. El que se queda sin chats ni etiqueta pasa a
/// «terminado» («Se borraron sus chats.»), sin lo hablado, sin su sesión de Claude Code ni su carpeta, y ya no se le
/// puede escribir; el que tiene otro chat o una etiqueta sigue con lo demás. Un archivo ya borrado para liberar
/// espacio (0033) no estorba.
#[tokio::test]
async fn borrar_un_chat_lo_saca_de_sus_agentes() {
    let b = banco().await;
    let mut c = canal();
    whatsapp_de_prueba(&b, &mut c).await;
    let claude = b.carpeta.raiz().parent().unwrap().join("claude-code");
    let proyecto = claude.join("projects").join("K--datos-claude-agentes-a1");
    std::fs::create_dir_all(&proyecto).unwrap();
    let s1 = "00000000-0000-4000-8000-000000000011";
    std::fs::write(proyecto.join(format!("{s1}.jsonl")), "{}").unwrap();
    let carpeta_a1 = b.carpeta.raiz().join("claude-agentes").join("a1");
    std::fs::create_dir_all(&carpeta_a1).unwrap();
    std::fs::write(carpeta_a1.join("notas.md"), "lo del residente").unwrap();
    for sql in [
        "INSERT INTO etiquetas (id, organizacion_id, nombre, creada) VALUES ('et', ?1, 'Obra', 'x')",
        "INSERT INTO claude_agentes (id, organizacion_id, etiqueta_id, chats, tarea, estado, sesion, creado)
         SELECT 'a1', ?1, NULL, json_array(r.id), 'Uno', 'trabajando', '00000000-0000-4000-8000-000000000011', 'x'
         FROM wa_chats r WHERE r.canal_id = '573000000051@s.whatsapp.net'
         UNION ALL
         SELECT 'a2', ?1, NULL, json_array(r.id, p.id), 'Dos', 'espera_usuario', NULL, 'x'
         FROM wa_chats r, wa_chats p WHERE r.canal_id = '573000000051@s.whatsapp.net'
           AND p.canal_id = '573000000062@s.whatsapp.net'
         UNION ALL
         SELECT 'a3', ?1, 'et', json_array(r.id), 'Tres', 'terminado', NULL, 'x'
         FROM wa_chats r WHERE r.canal_id = '573000000051@s.whatsapp.net'",
        "INSERT INTO claude_agentes_mensajes (id, organizacion_id, agente_id, rol, texto, fecha) VALUES
             ('m1', ?1, 'a1', 'claude', 'El residente dice que mañana', 'x'),
             ('m2', ?1, 'a2', 'claude', 'Hablé con los dos', 'x')",
        // Un archivo del residente ya borrado para liberar espacio (la fila se queda sin huella).
        "UPDATE wa_adjuntos SET borrado = 'x', huella = NULL WHERE mensaje_id IN
             (SELECT m.id FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id
              WHERE w.canal_id = '573000000051@s.whatsapp.net')",
    ] {
        b.sql(sql).await;
    }
    let residente = chats::buscar(&b.pool, ORG, "Residente").await.unwrap();
    let proveedor = chats::buscar(&b.pool, ORG, "Proveedor").await.unwrap();
    tablero::borrar::hacer_con_claude(
        &b.pool,
        &b.carpeta,
        ORG,
        Que::Chat(&residente.id),
        None,
        Some(&claude),
    )
    .await
    .unwrap();
    let agente = |id: &'static str| {
        let pool = b.pool.clone();
        async move {
            sqlx::query_as::<_, (String, String, Option<String>, Option<String>)>(
                "SELECT chats, estado, resumen, sesion FROM claude_agentes WHERE id = ?",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let a1 = agente("a1").await;
    assert_eq!(
        (a1.0.as_str(), a1.1.as_str(), a1.2.as_deref(), a1.3),
        ("[]", "terminado", Some(tablero::borrar::SIN_CHATS), None)
    );
    let hablado: Vec<String> =
        sqlx::query_scalar("SELECT texto FROM claude_agentes_mensajes WHERE agente_id = 'a1'")
            .fetch_all(&b.pool)
            .await
            .unwrap();
    assert_eq!(hablado, [tablero::borrar::SIN_CHATS]);
    assert!(!proyecto.join(format!("{s1}.jsonl")).exists(), "su sesión");
    assert!(!carpeta_a1.exists(), "su carpeta");
    let a2 = agente("a2").await;
    assert_eq!(a2.0, format!("[\"{}\"]", proveedor.id));
    assert_eq!(a2.1, "espera_usuario");
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM claude_agentes_mensajes WHERE agente_id = 'a2'")
            .await,
        1
    );
    let a3 = agente("a3").await;
    assert_eq!((a3.0.as_str(), a3.1.as_str()), ("[]", "terminado"));
    assert_eq!(a3.2, None, "con etiqueta sigue siendo el de antes");
    // Al que se quedó sin nada ya no se le escribe; a los otros sí.
    let e = tablero::asistente::agentes::escribir(&b.pool, ORG, "a1", "¿Y?")
        .await
        .unwrap_err();
    assert!(e.to_string().contains("Se borraron"), "{e}");
    tablero::asistente::agentes::escribir(&b.pool, ORG, "a2", "¿Y?")
        .await
        .unwrap();
    tablero::asistente::agentes::escribir(&b.pool, ORG, "a3", "¿Y?")
        .await
        .unwrap();
}

/// Versión 3.6 (n.º 410): un archivo borrado se borra también de la copia semanal a otro disco (en `BuildDesk` y en
/// la `Tablero` de antes), pero la copia no es un espejo: lo que solo está allá se queda. Sin el disco conectado,
/// el borrado de aquí sigue igual.
#[tokio::test]
async fn lo_borrado_no_se_queda_en_la_copia_semanal() {
    let b = banco().await;
    let usb = b.carpeta.raiz().parent().unwrap().join("usb");
    let mut config = nucleo::config::Config::de_fabrica();
    config.respaldo.copia_externa = usb.display().to_string();
    config.guardar(&b.carpeta.config()).unwrap();
    let ruta = "whatsapp/medios/chat/2026-12/foto.jpg";
    b.carpeta.escribir(ruta, b"foto").unwrap();
    for c in ["BuildDesk", "Tablero"] {
        let f = usb.join(c).join(ruta);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, b"foto").unwrap();
    }
    let otro = usb
        .join("BuildDesk")
        .join("whatsapp/medios/chat/2026-12/otra.jpg");
    std::fs::write(&otro, b"otra").unwrap();
    let apuntar = |r: &'static str| {
        let pool = b.pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO archivos_por_borrar (organizacion_id, ruta, desde) VALUES (?, ?, 'x')",
            )
            .bind(ORG)
            .bind(r)
            .execute(&pool)
            .await
            .unwrap();
        }
    };
    apuntar(ruta).await;
    let (borrados, quedan) = tablero::borrar::borrar_archivos(&b.pool, &b.carpeta, ORG)
        .await
        .unwrap();
    assert_eq!((borrados, quedan), (1, 0));
    assert!(!b.carpeta.raiz().join(ruta).exists());
    assert!(!usb.join("BuildDesk").join(ruta).exists());
    assert!(!usb.join("Tablero").join(ruta).exists());
    assert!(
        otro.exists(),
        "no es un espejo: lo que solo está en la copia se queda"
    );
    // Disco desconectado: aquí se borra igual.
    std::fs::remove_dir_all(&usb).unwrap();
    let ruta2 = "correo/a/2026-12/1.eml";
    b.carpeta.escribir(ruta2, b"uno").unwrap();
    apuntar(ruta2).await;
    assert_eq!(
        tablero::borrar::borrar_archivos(&b.pool, &b.carpeta, ORG)
            .await
            .unwrap(),
        (1, 0)
    );
    assert!(!b.carpeta.raiz().join(ruta2).exists());
    assert!(!usb.exists(), "no crea la copia");
    // n.º 427: queda anotado y sale de la copia en cuanto el disco vuelve y se copia (antes se quedaba para siempre).
    assert_eq!(nucleo::respaldo::por_quitar(&b.carpeta), [ruta2]);
    let vieja = usb.join("BuildDesk").join(ruta2);
    std::fs::create_dir_all(vieja.parent().unwrap()).unwrap();
    std::fs::write(&vieja, b"uno").unwrap();
    nucleo::respaldo::copiar_fuera(&b.pool, &b.carpeta, &usb)
        .await
        .unwrap();
    assert!(!vieja.exists(), "lo borrado sale de la copia");
    assert!(!vieja.parent().unwrap().exists(), "sin carpetas vacías");
    assert!(nucleo::respaldo::por_quitar(&b.carpeta).is_empty());
}

/// Versión 3.1: borrar una cuenta mientras el servicio la está leyendo, **sin detenerlo**: el servicio corta la
/// lectura de esa cuenta, borra y sigue leyendo la otra. No queda nada a medias ni vuelve nada de la borrada.
#[tokio::test(flavor = "multi_thread")]
async fn borrar_una_cuenta_mientras_el_servicio_la_lee_sin_detenerlo() {
    let tmp = ::pruebas::carpeta();
    let carpeta = Carpeta::en(tmp.path().join("TableroObras")).unwrap();
    // Muchos correos (inventados a partir de uno), para que la lectura siga cuando se pide borrar.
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
    let puerto_a = servidor(estado_con(muchos, vec![])).await;
    let puerto_b = servidor(estado_con(vec![correo("05-respuesta-html.eml")], vec![])).await;
    let s = tablero::sesion::abrir(carpeta.clone(), "servicio")
        .await
        .unwrap();
    let org = s.org().to_string();
    let mut agregadas = Vec::new();
    for (direccion, puerto) in [
        ("a@propia.example", puerto_a),
        ("b@propia.example", puerto_b),
    ] {
        nucleo::claves::guardar(&carpeta, &cuentas::nombre_clave(direccion), CLAVE).unwrap();
        agregadas.push(
            cuentas::agregar(
                &s.pool,
                &org,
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
            .unwrap(),
        );
    }
    // Un número de WhatsApp sin vincular (el motor viene apagado: no se conecta a nada).
    let numero = whatsapp::cuentas::agregar(&s.pool, &org, "Celular de obra")
        .await
        .unwrap();
    let pool = s.pool.clone();
    let (ordenes, escuchar) = tablero::servicio::cuentas::Ordenes::nuevas();
    let (cerrar, cierre) = tokio::sync::oneshot::channel::<()>();
    let servicio = tokio::spawn(tablero::servicio::correr(
        s,
        async {
            let _ = cierre.await;
            "prueba"
        },
        tablero::servicio::Enlace {
            ordenes: Some(escuchar),
            ..Default::default()
        },
    ));
    let contar = |sql: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(sql)
                .fetch_one(&pool)
                .await
                .unwrap_or(0)
        }
    };
    // Hasta que haya guardado algo de A.
    let a = &agregadas[0];
    let de_a = "SELECT COUNT(*) FROM correos c JOIN cuentas_correo k ON k.id = c.cuenta_id
                WHERE k.direccion = 'a@propia.example'";
    for _ in 0..600 {
        if contar(de_a).await > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(contar(de_a).await > 0, "el servicio no leyó nada");
    // Mal escrito: no se borra nada (y el servicio sigue).
    let mal = ordenes
        .borrar(Entera::CuentaCorreo(a.id.clone()), "otra".into())
        .await
        .expect("el servicio atiende la orden");
    assert!(mal.is_err());
    let hecho = ordenes
        .borrar(
            Entera::CuentaCorreo(a.id.clone()),
            "a@propia.example".into(),
        )
        .await
        .expect("el servicio atiende la orden")
        .unwrap();
    assert!(hecho.correos > 0);
    for sql in [
        "SELECT COUNT(*) FROM correos WHERE message_id LIKE 'peticion-%'",
        "SELECT COUNT(*) FROM correo_copias WHERE cuenta_id NOT IN (SELECT id FROM cuentas_correo)",
        "SELECT COUNT(*) FROM cuentas_correo WHERE direccion = 'a@propia.example'",
        "SELECT COUNT(*) FROM cuentas_carpetas WHERE cuenta_id NOT IN (SELECT id FROM cuentas_correo)",
        "SELECT COUNT(*) FROM busqueda WHERE tipo = 'correo' AND objeto_id NOT IN (SELECT id FROM correos)",
        "SELECT COUNT(*) FROM archivos_por_borrar",
    ] {
        assert_eq!(contar(sql).await, 0, "{sql}");
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        contar("SELECT COUNT(*) FROM correos WHERE message_id LIKE 'peticion-%'").await,
        0,
        "nada de A se escribe después"
    );
    let dir = correo::guardar::carpeta_de_cuenta("a@propia.example");
    assert!(!carpeta.raiz().join("correo").join(&dir).exists());
    assert!(!carpeta.raiz().join("adjuntos").join(&dir).exists());
    assert!(
        !carpeta
            .raiz()
            .join("claves")
            .join(format!("{}.bin", a.clave))
            .exists()
    );
    // B sigue: el servicio la lee como siempre.
    let de_b = "SELECT COUNT(*) FROM correos c JOIN cuentas_correo k ON k.id = c.cuenta_id
                WHERE k.direccion = 'b@propia.example'";
    for _ in 0..600 {
        if contar(de_b).await > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(contar(de_b).await, 1, "la otra cuenta sigue leyendo");
    // Un número, también sin detener nada.
    ordenes
        .borrar(
            Entera::Numero {
                id: numero.clone(),
                sin_numero: false,
            },
            "celular de obra".into(),
        )
        .await
        .expect("el servicio atiende la orden")
        .unwrap();
    assert_eq!(contar("SELECT COUNT(*) FROM wa_cuentas").await, 0);
    assert!(!servicio.is_finished(), "el servicio sigue andando");
    cerrar.send(()).unwrap();
    servicio.await.unwrap().unwrap();
    // Con el servicio cerrado nadie atiende: quien pide sabe que tiene que borrar directo.
    assert!(
        ordenes
            .borrar(Entera::CuentaCorreo("b".into()), "b@propia.example".into())
            .await
            .is_none()
    );
}

// ---------------------------------------------------------------- recorrer TODAS las tablas

type Volcado = std::collections::BTreeMap<String, BTreeSet<String>>;

/// Cada fila de cada tabla de la base como texto (`quote()` de cada columna), por tabla. Se recorren todas: una
/// tabla nueva entra sola. Sin las internas del buscador (sus filas se ven en `busqueda` y `busqueda_chats`), la de
/// migraciones ni la auditoría (que anota qué se borró: el nombre de la cuenta, sin el contenido).
async fn volcado(pool: &SqlitePool) -> Volcado {
    let tablas: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table'
         AND name NOT LIKE 'sqlite_%' AND name NOT IN ('_sqlx_migrations', 'auditoria')
         AND name NOT GLOB 'busqueda_*_*'
         AND name NOT IN ('busqueda_data', 'busqueda_idx', 'busqueda_content', 'busqueda_docsize', 'busqueda_config')
         ORDER BY name",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut todo = Volcado::new();
    for t in tablas {
        let columnas: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?)")
            .bind(&t)
            .fetch_all(pool)
            .await
            .unwrap();
        let sql = format!(
            "SELECT {} FROM \"{t}\"",
            columnas
                .iter()
                .map(|c| format!("quote(\"{c}\")"))
                .collect::<Vec<_>>()
                .join(" || '|' || ")
        );
        let filas: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_all(pool)
            .await
            .unwrap();
        todo.insert(t, filas.into_iter().collect());
    }
    todo
}

/// Las filas (de todas las tablas) que dicen alguna de estas marcas.
fn con_marcas(v: &Volcado, marcas: &[String]) -> BTreeSet<String> {
    v.iter()
        .flat_map(|(t, filas)| {
            filas
                .iter()
                .filter(|f| marcas.iter().any(|m| f.contains(m.as_str())))
                .map(move |f| format!("{t}: {f}"))
        })
        .collect()
}

/// Sin el resumen del día (al borrar pierde los puntos de lo borrado; se mira aparte).
fn sin_resumen(l: BTreeSet<String>) -> BTreeSet<String> {
    l.into_iter()
        .filter(|f| !f.starts_with("claude_resumenes:"))
        .collect()
}

/// Los archivos de la carpeta de datos con su contenido (sin la base, los respaldos ni el registro).
fn archivos_con_contenido(b: &Banco) -> std::collections::BTreeMap<String, Vec<u8>> {
    b.archivos()
        .into_iter()
        .map(|r| {
            let c = std::fs::read(b.carpeta.raiz().join(&r)).unwrap();
            (r, c)
        })
        .collect()
}

async fn columna(b: &Banco, sql: &'static str, valor: &str) -> Vec<String> {
    sqlx::query_scalar(sql)
        .bind(valor)
        .fetch_all(&b.pool)
        .await
        .unwrap()
}

/// Pedido del usuario: «asegurate que el boton de borrar correo funcione por correo y que si borre todo». Dos cuentas
/// (sin correos en común) con lo de cada una en todas partes; al borrar A no queda ninguna fila de ninguna tabla ni
/// ningún archivo de A, y B queda completa e igual.
#[tokio::test]
async fn borrar_una_cuenta_de_correo_no_deja_nada_y_la_otra_queda_igual() {
    let b = banco().await;
    let pa = servidor(estado_con(
        ["01-requerimiento.eml", "03-boletin.eml"]
            .map(correo)
            .to_vec(),
        vec![],
    ))
    .await;
    let pb = servidor(estado_con(
        ["05-respuesta-html.eml", "06-interno.eml"]
            .map(correo)
            .to_vec(),
        vec![],
    ))
    .await;
    let a = b.cuenta("uno@propia.example", pa).await;
    let cb = b.cuenta("dos@propia.example", pb).await;
    b.leer(&a).await;
    b.leer(&cb).await;
    // Lo de cada correo en todas partes: propuesta, pregunta, etiqueta, etiqueta quitada, plazo, teléfono en la
    // firma, ficha juntada sola con su remitente, contrato aprendido del remitente, fila de una lista y un punto del
    // resumen del día.
    for sql in [
        "INSERT INTO etiquetas (id, organizacion_id, nombre, creada) VALUES ('et', ?1, 'Obra', 'x'), ('eq', ?1, 'Otra', 'x')",
        "INSERT INTO contratos (id, organizacion_id, codigo, nombre, lado, creado)
         VALUES ('k1', ?1, 'C900', 'Vía de prueba', 'obra', 'x')",
        "INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, creada)
         SELECT 'p-' || id, ?1, 'correo', id, 'respuesta', 'Listo', 'x' FROM correos",
        "INSERT INTO preguntas (id, organizacion_id, tipo, objeto_tipo, objeto_id, texto, creada)
         SELECT 'q-' || id, ?1, 'contrato', 'correo', id, '¿De qué contrato?', 'x' FROM correos",
        "INSERT OR IGNORE INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado)
         SELECT ?1, 'et', 'correo', id, 'manual', 'x' FROM correos",
        "INSERT OR IGNORE INTO etiquetas_quitadas (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, quitada)
         SELECT ?1, 'eq', 'correo', id, 'x' FROM correos",
        "INSERT INTO plazos (id, organizacion_id, origen_tipo, origen_id, descripcion, desde, dias, tipo_dias, vence,
                             creado)
         SELECT 'pl-' || id, ?1, 'correo', id, 'Responder', '2026-12-01', 10, 'habiles', '2026-12-15', 'x'
         FROM correos",
        "INSERT OR IGNORE INTO telefonos_en_firmas (organizacion_id, numero, remitente, correo_id)
         SELECT ?1, '3000000000', LOWER(remitente), id FROM correos",
        "INSERT INTO personas (id, organizacion_id, nombre, equipo, creada)
         SELECT DISTINCT 'pe-' || hex(LOWER(remitente)), ?1, LOWER(remitente), 0, 'x' FROM correos c
         WHERE NOT EXISTS (SELECT 1 FROM persona_contactos k WHERE k.valor = LOWER(c.remitente))",
        "INSERT INTO persona_contactos (organizacion_id, persona_id, tipo, valor, origen, creado)
         SELECT ?1, p.id, 'correo', p.nombre, 'auto', 'x' FROM personas p WHERE p.id LIKE 'pe-%'",
        "INSERT INTO reglas (id, organizacion_id, tipo, valor, contrato_id, creada)
         SELECT DISTINCT 'r-' || hex(LOWER(remitente)), ?1, 'remitente', LOWER(remitente), 'k1', 'x' FROM correos c
         WHERE NOT EXISTS (SELECT 1 FROM reglas r WHERE r.tipo = 'remitente' AND r.valor = LOWER(c.remitente))",
        "INSERT INTO listas (id, organizacion_id, nombre, etiqueta_id, modelo, columnas, caminos, creada)
         VALUES ('li', ?1, 'Cotizaciones', 'et', 'cotizacion', '[]', '[]', 'x')",
        "INSERT INTO lista_filas (id, organizacion_id, lista_id, nombre, correo_existente, camino, creada)
         SELECT DISTINCT 'lf-' || hex(LOWER(remitente)), ?1, 'li', 'Proveedor', LOWER(remitente), 'correo_existente',
                'x'
         FROM correos",
        // Versión 3.8: un correo de cada fila en la cola de envío, por la cuenta que le escribió.
        "INSERT INTO envio_cola (id, organizacion_id, lista_id, fila_id, canal, destino, cuenta_id, nombre, asunto,
                                 texto, creado)
         SELECT DISTINCT 'ec-' || hex(LOWER(remitente)) || cuenta_id, ?1, 'li', 'lf-' || hex(LOWER(remitente)),
                'correo', LOWER(remitente), cuenta_id, 'Proveedor', 'Cotizaciones', 'Hola', 'x'
         FROM correos",
        "INSERT INTO claude_resumenes (id, organizacion_id, dia, creado, como, estado, resumen, puntos)
         SELECT 'rs', ?1, '2026-12-15', 'x', 'solo', 'hecho', 'Hoy',
                json_group_array(json_object('tipo', 'pedido', 'texto', 'Punto de ' || id, 'quien', '',
                                             'correos', json_array(id), 'chats', json_array()))
         FROM correos",
        // n.º 432: «Ya está» de cada correo.
        "INSERT INTO claude_resumen_estados (organizacion_id, objeto_tipo, objeto_id, estado, fecha)
         SELECT ?1, 'correo', id, 'terminado', 'x' FROM correos",
        // Versión 3.7: «Mostrar siempre las imágenes de este remitente».
        "INSERT OR IGNORE INTO correo_imagenes_permitidas (organizacion_id, remitente, desde)
         SELECT DISTINCT ?1, LOWER(remitente), 'x' FROM correos WHERE remitente IS NOT NULL",
        // Versión 3.9: una acción del orquestador por correo (su texto dice el remitente).
        "INSERT INTO claude_acciones (id, organizacion_id, tipo, datos, objetos, descripcion, estado, creada)
         SELECT 'ca-' || id, ?1, 'correos', json_object('correos', json_array(id)), json_array('correo:' || id),
                'Hecho en el correo de ' || LOWER(remitente), 'hecha', 'x' FROM correos",
    ] {
        b.sql(sql).await;
    }
    let de_a = columna(&b, "SELECT id FROM correos WHERE cuenta_id = ?", &a.id).await;
    let de_b = columna(&b, "SELECT id FROM correos WHERE cuenta_id = ?", &cb.id).await;
    assert_eq!((de_a.len(), de_b.len()), (2, 2));
    let remitentes = "SELECT DISTINCT LOWER(remitente) FROM correos WHERE cuenta_id = ?";
    // Lo que nombra a A (sus correos, su cuenta, su clave, sus remitentes) y lo que nombra a B. Las direcciones no
    // pueden estar dentro de otra («a@propia.example» está dentro de «interventoria@propia.example»).
    let mut marcas_a = de_a.clone();
    marcas_a.extend([a.id.clone(), "uno@propia.example".into(), a.clave.clone()]);
    marcas_a.extend(columna(&b, remitentes, &a.id).await);
    let mut marcas_b = de_b.clone();
    marcas_b.extend([cb.id.clone(), "dos@propia.example".into(), cb.clave.clone()]);
    marcas_b.extend(columna(&b, remitentes, &cb.id).await);
    let antes = volcado(&b.pool).await;
    let archivos_antes = archivos_con_contenido(&b);
    assert!(con_marcas(&antes, &marcas_a).len() > 20);

    let previo = cuanto(&b.pool, &b.carpeta, ORG, Que::CuentaCorreo(&a.id))
        .await
        .unwrap();
    assert_eq!(
        (previo.correos, previo.reglas, previo.compartidos),
        (2, 2, 0)
    );
    hacer(
        &b.pool,
        &b.carpeta,
        ORG,
        Que::CuentaCorreo(&a.id),
        Some("uno@propia.example"),
    )
    .await
    .unwrap();
    let despues = volcado(&b.pool).await;
    let quedan_a = con_marcas(&despues, &marcas_a);
    assert!(
        quedan_a.is_empty(),
        "quedó algo de la cuenta borrada: {quedan_a:#?}"
    );
    // B, igual: cada fila que la nombra sigue tal cual (el resumen del día solo perdió los puntos de A).
    assert_eq!(
        sin_resumen(con_marcas(&despues, &marcas_b)),
        sin_resumen(con_marcas(&antes, &marcas_b))
    );
    let resumen = despues["claude_resumenes"].iter().next().unwrap().clone();
    assert!(de_b.iter().all(|id| resumen.contains(id.as_str())));
    // Lo que no es de ninguna cuenta (etiquetas, contrato, lista) se queda.
    for t in ["etiquetas", "contratos", "listas", "lista_filas"] {
        assert_eq!(antes[t].len(), despues[t].len(), "{t}");
    }
    // Los archivos: ninguno de A (ni su clave); los de B, todos y con el mismo contenido.
    let archivos = archivos_con_contenido(&b);
    let dir_a = correo::guardar::carpeta_de_cuenta("uno@propia.example");
    let de_a_en_disco = |r: &str| r.contains(&dir_a) || r.contains(&a.clave);
    assert!(archivos_antes.keys().filter(|r| de_a_en_disco(r)).count() >= 4);
    let esperados: std::collections::BTreeMap<_, _> = archivos_antes
        .into_iter()
        .filter(|(r, _)| !de_a_en_disco(r))
        .collect();
    assert!(!esperados.is_empty());
    assert_eq!(archivos, esperados);
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM archivos_por_borrar").await,
        0
    );
}

/// Lo mismo con WhatsApp, por número: al borrar el número 1 no queda ninguna fila de ninguna tabla ni ningún archivo
/// de sus chats, y lo del número 2 (y el grupo que comparten) queda igual.
#[tokio::test]
async fn borrar_un_numero_no_deja_nada_y_el_otro_queda_igual() {
    let b = banco().await;
    let mut c = canal();
    // Un PDF propio del chat del residente (la foto es la misma en los dos chats).
    c.mensajes
        .get_mut("573000000051@s.whatsapp.net")
        .unwrap()
        .push(con_medio("R3", 1, "document", Some("acta.pdf")));
    c.archivos.insert("R3".into(), b"%PDF-1.4 acta".to_vec());
    whatsapp_de_prueba(&b, &mut c).await;
    // Lo de cada chat de persona (residente: número 1; proveedor: número 2) en las tablas de WhatsApp y las comunes.
    for sql in [
        "INSERT OR IGNORE INTO etiquetas (id, organizacion_id, nombre, creada) VALUES ('et', ?1, 'Obra', 'x')",
        "INSERT OR IGNORE INTO listas (id, organizacion_id, nombre, etiqueta_id, modelo, columnas, caminos, creada)
         VALUES ('li', ?1, 'Cotizaciones', 'et', 'cotizacion', '[]', '[]', 'x')",
    ] {
        b.sql(sql).await;
    }
    for jid in ["573000000051@s.whatsapp.net", "573000000062@s.whatsapp.net"] {
        let n = &jid[..12];
        for sql in [
            "INSERT INTO wa_cambios (organizacion_id, chat_canal_id, id, mensaje, tipo, texto, autor, mio, fecha,
                                     recibido, estado)
             VALUES (?1, ?2, 'E-' || ?3, 'X', 'editado', 'otro texto', ?3, 0, 'x', 'x', 'aplicado')",
            "INSERT INTO wa_respuestas_auto (organizacion_id, chat_jid, texto, creada)
             VALUES (?1, ?2, 'Ya le respondo', 'x')",
            "INSERT OR IGNORE INTO wa_reglas_claude (organizacion_id, chat_jid, instruccion, creada)
             VALUES (?1, ?2, 'Responde que mañana', 'x')",
            "INSERT INTO wa_reglas_stickers (organizacion_id, chat_jid, nombre, huella, archivo, creado)
             VALUES (?1, ?2, 'listo', 'h-' || ?3, X'52494646', 'x')",
            "INSERT INTO wa_claude_respuestas (id, organizacion_id, chat_jid, decision, fecha)
             VALUES ('cr-' || ?3, ?1, ?2, 'no_responde', 'x')",
            "INSERT INTO claude_alertas (id, organizacion_id, chat_jid, mensaje, fecha, motivo, creada)
             VALUES ('al-' || ?3, ?1, ?2, 'X', 'x', 'parece una orden', 'x')",
            "INSERT INTO wa_historial_pedidos (chat_id, organizacion_id, hasta, estado, creado, actualizado)
             SELECT id, ?1, '2025-01-01', 'trayendo', 'x', 'x' FROM wa_chats WHERE canal_id = ?2",
            "INSERT OR IGNORE INTO wa_propuestos (organizacion_id, chat_id, puntos, razones, actualizada)
             SELECT ?1, id, 5, 'palabras de obra', 'x' FROM wa_chats WHERE canal_id = ?2",
            "INSERT OR IGNORE INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado)
             SELECT ?1, 'et', 'wa_chat', id, 'manual', 'x' FROM wa_chats WHERE canal_id = ?2",
            "INSERT INTO preguntas (id, organizacion_id, tipo, objeto_tipo, objeto_id, texto, creada)
             SELECT 'q-' || ?3, ?1, 'contrato', 'wa_chat', id, '¿De qué contrato?', 'x' FROM wa_chats
             WHERE canal_id = ?2",
            "INSERT INTO wa_juntados (organizacion_id, chat_id, origen, clave, mensaje_id, creado)
             SELECT ?1, m.chat_id, 'exportacion', 'k-' || m.id, m.id, 'x'
             FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id WHERE w.canal_id = ?2",
            "INSERT INTO lista_filas (id, organizacion_id, lista_id, nombre, chat_id, camino, creada)
             SELECT 'lf-' || hex(?3), ?1, 'li', 'Persona', id, 'chat', 'x' FROM wa_chats WHERE canal_id = ?2",
            // Versión 3.8: su mensaje en la cola de envío (al chat) y otro que ya salió a su número (sin el chat).
            "INSERT INTO envio_cola (id, organizacion_id, lista_id, fila_id, canal, destino, chat_id, nombre, texto,
                                     creado)
             SELECT 'ec-' || hex(?3), ?1, 'li', 'lf-' || hex(?3), 'whatsapp', ?2, id, 'Persona', 'Hola', 'x'
             FROM wa_chats WHERE canal_id = ?2",
            "INSERT INTO envio_cola (id, organizacion_id, lista_id, fila_id, canal, destino, nombre, texto, estado,
                                     creado)
             VALUES ('en-' || hex(?3), ?1, 'li', 'lf-' || hex(?3), 'whatsapp', ?2, 'Persona', 'Hola', 'enviado', 'x')",
            "INSERT OR IGNORE INTO wa_motor_chats (organizacion_id, jid, nombre) VALUES (?1, ?2, 'x')",
            // n.º 432: «Ya está» del chat.
            "INSERT INTO claude_resumen_estados (organizacion_id, objeto_tipo, objeto_id, estado, fecha)
             SELECT ?1, 'wa_chat', id, 'archivado', 'x' FROM wa_chats WHERE canal_id = ?2",
            // Versión 3.7: un agente del orquestador con solo este chat, lo hablado con él (dice el chat) y lo de la
            // 0033 (silenciado, archivos «nunca»).
            "INSERT INTO claude_agentes (id, organizacion_id, chats, tarea, estado, sesion, creado)
             SELECT 'ag-' || hex(?3), ?1, json_array(id), 'Revisar el chat', 'espera_usuario',
                    '00000000-0000-4000-8000-' || substr('000000000000' || hex(?3), -12), 'x'
             FROM wa_chats WHERE canal_id = ?2",
            "INSERT INTO claude_agentes_mensajes (id, organizacion_id, agente_id, rol, texto, fecha)
             SELECT 'am-' || hex(?3), ?1, 'ag-' || hex(?3), 'claude', 'Leí el chat ' || id || ' de ' || ?3, 'x'
             FROM wa_chats WHERE canal_id = ?2",
            "UPDATE wa_chats SET silenciado = 1, archivos = 'nunca' WHERE canal_id = ?2",
        ] {
            sqlx::query(sql)
                .bind(ORG)
                .bind(jid)
                .bind(n)
                .execute(&b.pool)
                .await
                .unwrap();
        }
    }
    // Lo que solo está en el buzón del número 1 (todavía no pasó a los chats).
    b.sql(
        "INSERT INTO wa_motor_mensajes (organizacion_id, chat_jid, id, remitente, mio, fecha, recibido, cuenta_id)
         VALUES (?1, '573000000073@s.whatsapp.net', 'S1', '573000000073', 0, '2026-12-13T00:00:00Z', 'x', 'n1')",
    )
    .await;
    // Versión 3.3: la foto de perfil de cada chat (en la carpeta de su número) y el nombre de la agenda de cada número.
    b.sql(
        "INSERT INTO wa_fotos (organizacion_id, cuenta_id, jid, archivo, revisada) VALUES
             (?1, 'n1', '573000000051@s.whatsapp.net', 'r.jpg', 'x'),
             (?1, 'n2', '573000000062@s.whatsapp.net', 'p.jpg', 'x')",
    )
    .await;
    b.sql(
        "INSERT INTO wa_contactos (organizacion_id, propio, jid, agenda, actualizado) VALUES
             (?1, '573000000001', '573000000051@s.whatsapp.net', 'Residente', 'x'),
             (?1, '573000000002', '573000000062@s.whatsapp.net', 'Proveedor', 'x')",
    )
    .await;
    for (cuenta, archivo) in [("n1", "r.jpg"), ("n2", "p.jpg")] {
        let dir = whatsapp::motor::fotos::carpeta_de(&b.carpeta, cuenta);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(archivo), b"JPEG").unwrap();
    }
    let foto_1 = "whatsapp/fotos/n1/r.jpg".to_string();
    let residente = chats::buscar(&b.pool, ORG, "Residente").await.unwrap();
    let proveedor = chats::buscar(&b.pool, ORG, "Proveedor").await.unwrap();
    let de_chat = "SELECT id FROM wa_mensajes WHERE chat_id = ?";
    let mensajes_1 = columna(&b, de_chat, &residente.id).await;
    let mut marcas_1 = mensajes_1.clone();
    marcas_1.extend([
        residente.id.clone(),
        "573000000051".into(),
        "573000000073".into(),
        "'n1'".into(),
        "573000000001".into(),
    ]);
    let mut marcas_2 = columna(&b, de_chat, &proveedor.id).await;
    marcas_2.extend([proveedor.id.clone(), "573000000062".into(), "'n2'".into()]);
    let antes = volcado(&b.pool).await;
    let archivos_antes = archivos_con_contenido(&b);
    let pdf: String = sqlx::query_scalar(
        "SELECT a.ruta FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id WHERE m.canal_id = 'R3'",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    let foto: String = sqlx::query_scalar(
        "SELECT a.ruta FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id WHERE m.canal_id = 'V2'",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    assert!(archivos_antes.contains_key(&pdf));
    let sesion_1 = whatsapp::motor::sesion(&b.carpeta, "n1")
        .strip_prefix(b.carpeta.raiz())
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    assert!(archivos_antes.contains_key(&sesion_1));
    assert!(archivos_antes.contains_key(&foto_1));

    let n1 = Que::Numero {
        id: "n1",
        sin_numero: false,
    };
    let previo = cuanto(&b.pool, &b.carpeta, ORG, n1).await.unwrap();
    assert_eq!(
        previo.archivos, 2,
        "el PDF y su foto de perfil; la foto del chat la usa también el número 2"
    );
    assert_eq!(
        previo.bytes,
        (b"%PDF-1.4 acta".len() + b"JPEG".len()) as i64
    );
    assert!(!previo.ultimo);
    hacer(&b.pool, &b.carpeta, ORG, n1, Some("Celular de obra"))
        .await
        .unwrap();
    let despues = volcado(&b.pool).await;
    // El grupo es de los dos números: se queda (con lo que el número 1 dejó en el buzón, que ya no es de él). La
    // foto del proveedor puede estar guardada en la carpeta del residente (llegó primero ahí): esa fila se queda.
    let quedan: BTreeSet<String> = con_marcas(&despues, &marcas_1)
        .into_iter()
        .filter(|f| !f.contains("120000000000000001"))
        .filter(|f| !(f.contains(&foto) && !mensajes_1.iter().any(|m| f.contains(m.as_str()))))
        .collect();
    assert!(
        quedan.is_empty(),
        "quedó algo del número borrado: {quedan:#?}"
    );
    // Lo del número 2, igual (el resumen del día solo perdió el punto del chat borrado).
    assert_eq!(
        sin_resumen(con_marcas(&despues, &marcas_2)),
        sin_resumen(con_marcas(&antes, &marcas_2))
    );
    // El agente del chat borrado se queda, terminado y sin chats; el del otro, igual.
    let agentes: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT chats, estado, COALESCE(resumen, '') FROM claude_agentes ORDER BY estado DESC",
    )
    .fetch_all(&b.pool)
    .await
    .unwrap();
    assert_eq!(agentes.len(), 2);
    assert_eq!(
        (
            agentes[0].0.as_str(),
            agentes[0].1.as_str(),
            agentes[0].2.as_str()
        ),
        ("[]", "terminado", tablero::borrar::SIN_CHATS)
    );
    assert_eq!(agentes[1].1, "espera_usuario");
    // Archivos: sin el PDF ni la sesión del número 1; todo lo demás, igual.
    let esperados: std::collections::BTreeMap<_, _> = archivos_antes
        .into_iter()
        .filter(|(r, _)| *r != pdf && !r.starts_with(&sesion_1) && *r != foto_1)
        .collect();
    assert!(
        esperados.contains_key("whatsapp/fotos/n2/p.jpg"),
        "la foto del otro número se queda"
    );
    assert_eq!(archivos_con_contenido(&b), esperados);
    assert!(esperados.contains_key(&foto));
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM archivos_por_borrar").await,
        0
    );
}

/// Los chats que no son de ningún número (los del conector viejo, como en la base del usuario): con varios números
/// se cuentan y se borran solo si se pide; con el último número se borra todo WhatsApp, también ellos.
#[tokio::test]
async fn los_chats_sin_numero_se_borran_con_el_ultimo_o_si_se_pide() {
    let b = banco().await;
    let mut c = canal();
    whatsapp_de_prueba(&b, &mut c).await;
    // Dos chats del conector viejo, sin número.
    let mut viejo = Falso::default();
    viejo.chat(
        "573000000084@s.whatsapp.net",
        "Topógrafo",
        vec![
            texto("T1", 3, 0, "Levantamiento"),
            con_medio("T2", 3, "image", None),
        ],
    );
    viejo.chat(
        "573000000085@s.whatsapp.net",
        "Laboratorio",
        vec![texto("L1", 3, 0, "Cilindros")],
    );
    viejo
        .archivos
        .insert("T2".into(), b"\xFF\xD8foto-vieja".to_vec());
    let destino = whatsapp::sincronizar::Destino {
        pool: &b.pool,
        datos: &b.carpeta,
        org: ORG,
    };
    whatsapp::sincronizar::revisar(&destino, &mut viejo)
        .await
        .unwrap();
    let topografo = chats::buscar(&b.pool, ORG, "Topógrafo").await.unwrap();
    chats::marcar_trabajo(&b.pool, ORG, &topografo, None)
        .await
        .unwrap();
    whatsapp::sincronizar::revisar(&destino, &mut viejo)
        .await
        .unwrap();
    assert_eq!(
        b.contar(
            "SELECT COUNT(*) FROM wa_chat_numeros WHERE chat_jid IN
             ('573000000084@s.whatsapp.net', '573000000085@s.whatsapp.net')"
        )
        .await,
        0
    );
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_chats").await, 5);

    // Con dos números: se cuentan, y sin la casilla se quedan.
    let n1 = |sin_numero| Que::Numero {
        id: "n1",
        sin_numero,
    };
    let sin = cuanto(&b.pool, &b.carpeta, ORG, n1(false)).await.unwrap();
    assert_eq!((sin.chats, sin.sin_numero, sin.ultimo), (1, 2, false));
    let con = cuanto(&b.pool, &b.carpeta, ORG, n1(true)).await.unwrap();
    assert_eq!((con.chats, con.mensajes), (3, 5));
    assert!(con.archivos >= 1 && con.bytes > sin.bytes);
    hacer(&b.pool, &b.carpeta, ORG, n1(false), Some("Celular de obra"))
        .await
        .unwrap();
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_chats").await, 4);

    // Con el último número: todo WhatsApp, también los dos sin número.
    let ultimo = Que::Numero {
        id: "n2",
        sin_numero: false,
    };
    let todo = cuanto(&b.pool, &b.carpeta, ORG, ultimo).await.unwrap();
    assert!(todo.ultimo);
    assert_eq!((todo.chats, todo.sin_numero), (4, 2));
    hacer(&b.pool, &b.carpeta, ORG, ultimo, Some("personal"))
        .await
        .unwrap();
    whatsapp_vacio(&b).await;
}

/// Después de borrar todo WhatsApp (en una base sin correos): toda tabla de la base está vacía salvo las pocas que no
/// son de WhatsApp, y no queda ningún archivo de WhatsApp. Se recorren TODAS las tablas: una nueva entra sola.
async fn whatsapp_vacio(b: &Banco) {
    const SE_QUEDAN: &[&str] = &[
        "organizaciones",
        "festivos",
        "etiquetas",
        "listas",
        "lista_filas",             // la fila se queda, sin el chat (abajo)
        "claude_resumenes",        // la fila del día se queda, sin los puntos de los chats (abajo)
        "claude_agentes",          // versión 3.7: terminado y sin chats (abajo)
        "claude_agentes_mensajes", // solo «Se borraron sus chats.» (abajo)
    ];
    let v = volcado(&b.pool).await;
    for (tabla, filas) in &v {
        if !SE_QUEDAN.contains(&tabla.as_str()) {
            assert!(filas.is_empty(), "{tabla} quedó con {filas:?}");
        }
    }
    for f in &v["lista_filas"] {
        assert!(f.contains("|NULL|NULL|"), "sin chat ni camino: {f}");
    }
    for f in &v["claude_resumenes"] {
        assert!(f.contains("'[]'"), "sin puntos: {f}");
    }
    for f in &v["claude_agentes"] {
        assert!(
            f.contains("|'[]'|") && f.contains("'terminado'"),
            "sin chats: {f}"
        );
    }
    for f in &v["claude_agentes_mensajes"] {
        assert!(f.contains(tablero::borrar::SIN_CHATS), "{f}");
    }
    let archivos: Vec<String> = b
        .archivos()
        .into_iter()
        .filter(|r| r.starts_with("whatsapp/"))
        .collect();
    assert!(archivos.is_empty(), "{archivos:?}");
}

/// `builddesk-consola whatsapp borrar-todo` (la función de librería, la misma del botón): todos los números y todo WhatsApp,
/// con respaldo antes; `[whatsapp] motor` sigue como estaba.
#[tokio::test]
async fn borrar_todo_whatsapp() {
    let b = banco().await;
    let mut c = canal();
    whatsapp_de_prueba(&b, &mut c).await;
    for sql in [
        "INSERT INTO wa_personales (organizacion_id, huella, creado) VALUES (?1, 'h', 'x')",
        "INSERT INTO wa_cambios (organizacion_id, chat_canal_id, id, mensaje, tipo, texto, autor, mio, fecha, recibido)
         VALUES (?1, 'suelto@s.whatsapp.net', 'E9', 'X', 'editado', 'x', 'x', 0, 'x', 'x')",
        "INSERT INTO wa_cuentas (id, organizacion_id, nombre, creada) VALUES ('n3', ?1, 'Sin vincular', 'x')",
        // Versión 3.7: un agente con todos los chats y lo hablado con él.
        "INSERT INTO claude_agentes (id, organizacion_id, chats, tarea, estado, creado)
         SELECT 'ag', ?1, json_group_array(id), 'Revisar todo', 'en_fila', 'x' FROM wa_chats",
        "INSERT INTO claude_agentes_mensajes (id, organizacion_id, agente_id, rol, texto, fecha)
         SELECT 'am', ?1, 'ag', 'claude', 'Leí ' || group_concat(id), 'x' FROM wa_chats",
        // n.º 432: «Ya está» de los chats y uno que quedó suelto.
        "INSERT INTO claude_resumen_estados (organizacion_id, objeto_tipo, objeto_id, estado, fecha)
         SELECT ?1, 'wa_chat', id, 'terminado', 'x' FROM wa_chats
         UNION ALL SELECT ?1, 'wa_chat', 'chat-que-ya-no-esta', 'archivado', 'x'",
    ] {
        b.sql(sql).await;
    }
    std::fs::write(
        whatsapp::motor::sesion(&b.carpeta, "numero-que-ya-no-esta"),
        b"llaves de mentira",
    )
    .unwrap();
    let mut config = nucleo::config::Config::de_fabrica();
    config.organizacion.id = ORG.into();
    config.whatsapp.motor = true;
    config.guardar(&b.carpeta.config()).unwrap();
    // Mal escrito, nada.
    assert!(
        tablero::borrar::todo_whatsapp(&b.pool, &b.carpeta, ORG, "borrar todo")
            .await
            .is_err()
    );
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_cuentas").await, 3);
    let hecho = tablero::borrar::todo_whatsapp(&b.pool, &b.carpeta, ORG, "BORRAR")
        .await
        .unwrap();
    assert_eq!((hecho.chats, hecho.mensajes), (3, 6));
    whatsapp_vacio(&b).await;
    // Los textos borrados tampoco quedan en el archivo de la base (ni en las páginas libres ni en la búsqueda).
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&b.pool)
        .await
        .unwrap();
    let crudo = std::fs::read(b.carpeta.base()).unwrap();
    for texto in ["vecindad", "Reuni", "Cotizaci"] {
        assert!(
            !crudo.windows(texto.len()).any(|w| w == texto.as_bytes()),
            "«{texto}» sigue en el archivo de la base"
        );
    }
    let config = nucleo::config::Config::cargar(&b.carpeta.config()).unwrap();
    assert!(
        config.whatsapp.motor,
        "el motor sigue prendido: la pantalla pide «Agregar número»"
    );
    assert!(
        std::fs::read_dir(b.carpeta.respaldos())
            .unwrap()
            .flatten()
            .any(|e| e
                .file_name()
                .to_string_lossy()
                .starts_with("antes-de-borrar-"))
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM auditoria WHERE accion = 'whatsapp_borrado_todo'")
            .await,
        1
    );
}

/// Versión 3.1: cuánto tarda borrar un número y después el último, en una base más grande que la del usuario
/// (2.000 chats, 600.000 mensajes con su búsqueda, 20.000 archivos apuntados). Se corre a mano:
///
/// ```text
/// cargo test -p tablero --release --test borrar medir -- --ignored --nocapture
/// ```
#[tokio::test]
#[ignore = "prueba de tiempos: se corre a mano"]
async fn medir_borrar_numeros() {
    let b = banco().await;
    let t = std::time::Instant::now();
    for sql in [
        "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada) VALUES
         ('n1', ?1, 'Obra', '573000000001', 'x'), ('n2', ?1, 'Personal', '573000000002', 'x')",
        "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 1999)
         INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
         SELECT 'c' || i, ?1, '5701' || printf('%08d', i) || '@s.whatsapp.net', 'Chat ' || i, 0, 'x' FROM n",
        // Uno de cada 10 del número 2, uno de cada 5 sin número (del conector viejo), los demás del número 1.
        "INSERT INTO wa_chat_numeros (organizacion_id, chat_jid, numero)
         SELECT ?1, canal_id, CASE WHEN CAST(substr(id, 2) AS INTEGER) % 10 = 0 THEN '573000000002'
                                   ELSE '573000000001' END
         FROM wa_chats WHERE CAST(substr(id, 2) AS INTEGER) % 5 <> 1",
        "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 599999)
         INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
         SELECT 'm' || i, ?1, 'c' || (i % 2000), 'M' || i, '573000000041', 0, '2026-12-01T00:00:00Z',
                'mensaje de obra número ' || i || ' sobre el acta y la cotización', 'texto', 'x' FROM n",
        "INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, ruta, intentos, a_pedido)
         SELECT 'a' || substr(id, 2), ?1, id, 'foto.jpg', 'image',
                'whatsapp/medios/x/' || id || '.jpg', 0, 0
         FROM wa_mensajes WHERE CAST(substr(id, 2) AS INTEGER) % 30 = 0",
    ] {
        b.sql(sql).await;
    }
    eprintln!("Base hecha en {:.1} s", t.elapsed().as_secs_f64());
    let n1 = Que::Numero {
        id: "n1",
        sin_numero: false,
    };
    let t = std::time::Instant::now();
    let c = cuanto(&b.pool, &b.carpeta, ORG, n1).await.unwrap();
    eprintln!(
        "Contar un número ({} chats, {} mensajes, {} sin número): {:.3} s",
        c.chats,
        c.mensajes,
        c.sin_numero,
        t.elapsed().as_secs_f64()
    );
    let t = std::time::Instant::now();
    hacer(&b.pool, &b.carpeta, ORG, n1, Some("Obra"))
        .await
        .unwrap();
    eprintln!(
        "Borrar un número (con su respaldo): {:.3} s",
        t.elapsed().as_secs_f64()
    );
    let ultimo = Que::Numero {
        id: "n2",
        sin_numero: false,
    };
    let t = std::time::Instant::now();
    let c = hacer(&b.pool, &b.carpeta, ORG, ultimo, Some("Personal"))
        .await
        .unwrap();
    eprintln!(
        "Borrar el último ({} chats, {} mensajes, con su respaldo): {:.3} s",
        c.chats,
        c.mensajes,
        t.elapsed().as_secs_f64()
    );
    whatsapp_vacio(&b).await;
}
