//! Prueba de carga (n.º 145 y paso 4.6a): una base grande con datos inventados (150.000 correos, 2.000 chats con
//! 600.000 mensajes) y lo que tarda cada pantalla con ella. Solo se corre a mano, en una carpeta temporal:
//!
//! ```text
//! cargo test -p escritorio --release carga -- --ignored --nocapture
//! ```
//!
//! Con `TABLERO_CARGA` apuntando a una carpeta vacía, la base queda ahí y la próxima vez se vuelve a medir sin
//! generarla (la carpeta lleva la marca `carga.marca`; una carpeta con otra cosa adentro no se usa nunca).

use std::time::{Duration, Instant};

use super::*;
use nucleo::base;

/// Cuánto se inventa.
struct Tamano {
    correos: usize,
    chats: usize,
    mensajes: usize,
    /// Mensajes del chat más grande.
    grande: usize,
    /// Un archivo cada tantos mensajes.
    cada_adjunto: usize,
    /// Versión 3.1: los archivos de los chats que no son de trabajo quedan «a pedido» (sin bajar), y algunos de
    /// trabajo no se pudieron bajar las 5 veces, como en la base del usuario.
    pendientes: bool,
}

/// La grande: 150.000 correos, 2.000 chats con 600.000 mensajes (abrir un chat de 50.000 mensajes, n.º 145).
const GRANDE: Tamano = Tamano {
    correos: 150_000,
    chats: 2_000,
    mensajes: 600_000,
    grande: 50_000,
    cada_adjunto: 25,
    pendientes: false,
};

/// Versión 3.1 («se nota demasiado lag»): del tamaño de la del usuario (463 chats, 38.000 mensajes), con sus
/// archivos a pedido.
const USUARIO: Tamano = Tamano {
    correos: 30_000,
    chats: 463,
    mensajes: 38_000,
    grande: 4_000,
    cada_adjunto: 6,
    pendientes: true,
};
const MARCA: &str = "carga.marca";

/// Azar fijo (xorshift): la misma base cada vez.
struct Azar(u64);

impl Azar {
    fn sig(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn hasta(&mut self, n: usize) -> usize {
        (self.sig() % n as u64) as usize
    }
    /// Pocos muy repetidos y muchos raros, como las palabras de verdad.
    fn sesgado(&mut self, n: usize) -> usize {
        let u = (self.sig() >> 11) as f64 / (1u64 << 53) as f64;
        ((n as f64) * u * u * u) as usize
    }
}

fn vocabulario() -> Vec<String> {
    let mut v: Vec<String> = "obra acta contrato interventoría cronograma pago avance de la el en que y para \
        con por informe comité vecindad residente concreto vía andén alcaldía plazo prórroga adición póliza \
        ensayo cilindros asfalto licencia ambiental señalización predio entrega recibo factura anticipo \
        supervisor diseño planos pendiente urgente reunión mañana viernes revisión aprobación oficio radicado"
        .split_whitespace()
        .map(String::from)
        .collect();
    let silabas = [
        "ba", "ca", "da", "fe", "ga", "li", "mo", "nu", "pa", "que", "ra", "se", "ta", "vi", "zo",
        "tri", "pla", "cre", "dro", "glo",
    ];
    for a in silabas {
        for b in silabas {
            v.push(format!("{a}{b}"));
            for c in silabas {
                v.push(format!("{a}{b}{c}"));
            }
        }
    }
    v
}

fn texto(az: &mut Azar, voc: &[String], palabras: usize) -> String {
    let mut t = String::with_capacity(palabras * 8);
    for i in 0..palabras {
        if i > 0 {
            t.push(' ');
        }
        t.push_str(&voc[az.sesgado(voc.len())]);
    }
    t
}

fn fecha(az: &mut Azar) -> String {
    // Cinco años hacia atrás desde el 2026-12-01.
    let base = chrono::DateTime::parse_from_rfc3339("2026-12-01T00:00:00Z").unwrap();
    let segundos = az.hasta(5 * 365 * 24 * 3600) as i64;
    (base - chrono::TimeDelta::seconds(segundos))
        .with_timezone(&chrono::Utc)
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Llena la base con todo inventado. Tarda unos minutos.
async fn generar(d: &Datos, t: &Tamano) {
    let org = d.org().to_string();
    let voc = vocabulario();
    let mut az = Azar(0x9E37_79B9_7F4A_7C15);
    for (codigo, lado) in [
        ("C001", "obra"),
        ("C002", "interventoria"),
        ("C003", "obra"),
    ] {
        contratos::agregar(&d.pool, &org, codigo, &format!("Contrato {codigo}"), lado)
            .await
            .unwrap();
    }
    let contratos: Vec<String> = sqlx::query_scalar("SELECT id FROM contratos")
        .fetch_all(&d.pool)
        .await
        .unwrap();
    let cuentas = [
        "obra@propia.example",
        "interventoria@propia.example",
        "personal@propia.example",
    ];
    for (i, c) in cuentas.iter().enumerate() {
        sqlx::query(
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
             VALUES (?, ?, ?, 'imap', ?, '2026-01-01')",
        )
        .bind(format!("cuenta{i}"))
        .bind(&org)
        .bind(c)
        .bind(format!("correo-{c}"))
        .execute(&d.pool)
        .await
        .unwrap();
    }
    let mut tx = d.pool.begin().await.unwrap();
    for n in 0..t.correos {
        let id = format!("correo{n:06}");
        let cuenta = format!("cuenta{}", n % 3);
        let remitente = format!(
            "persona{}@empresa{}.example",
            az.sesgado(3000),
            az.hasta(200)
        );
        let palabras = 60 + az.hasta(900);
        let hilo = format!("hilo{}", n / 3);
        let origen = ["persona", "persona", "automatico", "boletin"][n % 4];
        sqlx::query(
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, remitente_nombre,
                 asunto, fecha, texto, ruta_eml, hilo, contrato_id, prioridad, estado, origen, creado)
             VALUES (?, ?, ?, ?, 'recibidos', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(&org)
        .bind(&cuenta)
        .bind(format!("<{id}@carga.example>"))
        .bind(&remitente)
        .bind(format!("Persona {}", n % 3000))
        .bind(texto(&mut az, &voc, 6))
        .bind(fecha(&mut az))
        .bind(texto(&mut az, &voc, palabras))
        .bind(format!("correo/carga/{id}.eml"))
        .bind(hilo)
        .bind((n % 5 < 3).then(|| contratos[n % contratos.len()].clone()))
        .bind(["P1", "P2", "P3", "P4"][az.hasta(4)])
        .bind(if n % 7 == 0 { "nuevo" } else { "hecho" })
        .bind(origen)
        .bind(format!("2026-01-01T00:00:{:02}Z", n % 60))
        .execute(&mut *tx)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO correo_copias (correo_id, organizacion_id, cuenta_id, carpeta, id_servidor, creada)
             VALUES (?, ?, ?, 'recibidos', ?, '2026-01-01')",
        )
        .bind(&id)
        .bind(&org)
        .bind(&cuenta)
        .bind(n.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
        if n % 20_000 == 19_999 {
            tx.commit().await.unwrap();
            tx = d.pool.begin().await.unwrap();
            eprintln!("  {} correos", n + 1);
        }
    }
    tx.commit().await.unwrap();

    sqlx::query("INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada) VALUES ('n1', ?, 'Obra', '573000000001', '2026-01-01'), ('n2', ?, 'Personal', '573000000002', '2026-01-01')")
        .bind(&org)
        .bind(&org)
        .execute(&d.pool)
        .await
        .unwrap();
    let mut tx = d.pool.begin().await.unwrap();
    for c in 0..t.chats {
        let grupo = c % 5 == 0;
        let canal = if grupo {
            format!("12036300000{c:05}@g.us")
        } else {
            format!("5730100{c:05}@s.whatsapp.net")
        };
        let trabajo = c % 7 == 0;
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, contrato_id, creado)
             VALUES (?, ?, ?, ?, ?, ?, ?, '2026-01-01')",
        )
        .bind(format!("chat{c:05}"))
        .bind(&org)
        .bind(&canal)
        .bind(format!("Chat {} {}", c, voc[az.hasta(voc.len())]))
        .bind(grupo)
        .bind(if trabajo { "trabajo" } else { "sin_decidir" })
        .bind(trabajo.then(|| contratos[c % contratos.len()].clone()))
        .execute(&mut *tx)
        .await
        .unwrap();
        // Unos grupos en los dos números propios; lo demás, del primero.
        for numero in if grupo && c % 10 == 0 {
            &["573000000001", "573000000002"][..]
        } else {
            &["573000000001"][..]
        } {
            sqlx::query(
                "INSERT INTO wa_chat_numeros (organizacion_id, chat_jid, numero) VALUES (?, ?, ?)",
            )
            .bind(&org)
            .bind(&canal)
            .bind(numero)
            .execute(&mut *tx)
            .await
            .unwrap();
        }
    }
    tx.commit().await.unwrap();
    let mut tx = d.pool.begin().await.unwrap();
    for n in 0..t.mensajes {
        let chat = if n < t.grande { 0 } else { az.sesgado(t.chats) };
        let id = format!("msg{n:07}");
        let mio = az.hasta(3) == 0;
        let palabras = 3 + az.hasta(25);
        sqlx::query(
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio,
                 fecha, texto, tipo, creado)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, '2026-01-01')",
        )
        .bind(&id)
        .bind(&org)
        .bind(format!("chat{chat:05}"))
        .bind(format!("M{n:07}"))
        .bind(if mio { "573000000001".to_string() } else { format!("57310{:07}", az.hasta(5000)) })
        .bind(format!("Contacto {}", n % 5000))
        .bind(mio)
        .bind(fecha(&mut az))
        .bind(texto(&mut az, &voc, palabras))
        .bind(if n % t.cada_adjunto == 0 {
            "image"
        } else {
            "texto"
        })
        .execute(&mut *tx)
        .await
        .unwrap();
        if n % t.cada_adjunto == 0 {
            // Los de trabajo (chat % 7 == 0) se bajan solos; uno de cada 10 no se pudo bajar las 5 veces.
            let trabajo = chat % 7 == 0;
            let (huella, a_pedido, intentos, error) = match (t.pendientes, trabajo) {
                (false, _) => (Some(format!("{n:064}")), 0, 1, None),
                (true, true) if n % 10 == 0 => (None, 0, 5, Some("vencido en el servidor")),
                (true, true) => (Some(format!("{n:064}")), 0, 1, None),
                (true, false) => (None, 1, 0, None),
            };
            sqlx::query(
                "INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, tamano, ruta, huella,
                     a_pedido, intentos, error)
                 VALUES (?, ?, ?, 'foto.jpg', 'image', 1000, ?, ?, ?, ?, ?)",
            )
            .bind(format!("adj{n:07}"))
            .bind(&org)
            .bind(&id)
            .bind(format!("whatsapp/medios/carga/{id}.jpg"))
            .bind(huella)
            .bind(a_pedido)
            .bind(intentos)
            .bind(error)
            .execute(&mut *tx)
            .await
            .unwrap();
        }
        if n % 50_000 == 49_999 {
            tx.commit().await.unwrap();
            tx = d.pool.begin().await.unwrap();
            eprintln!("  {} mensajes", n + 1);
        }
    }
    tx.commit().await.unwrap();
    sqlx::query(
        "UPDATE wa_chats SET ultimo_mensaje = (SELECT MAX(fecha) FROM wa_mensajes m WHERE m.chat_id = wa_chats.id),
                             leido_hasta = (SELECT MAX(fecha) FROM wa_mensajes m WHERE m.chat_id = wa_chats.id)",
    )
    .execute(&d.pool)
    .await
    .unwrap();
    // La base del usuario nunca ha pasado por ANALYZE: la suya tampoco, para que SQLite escoja igual.
    if !t.pendientes {
        sqlx::query("ANALYZE").execute(&d.pool).await.unwrap();
    }
}

/// Lo que tarda `f` (la más lenta de dos vueltas: la primera con la base fría).
async fn medir<T, F: Future<Output = T>>(nombre: &str, mut f: impl FnMut() -> F) -> Duration {
    let mut vueltas = [Duration::ZERO; 2];
    for v in &mut vueltas {
        let t = Instant::now();
        std::hint::black_box(f().await);
        *v = t.elapsed();
    }
    eprintln!(
        "{nombre:<48} {:>8.3} s  (otra vez: {:.3} s)",
        vueltas[0].as_secs_f64(),
        vueltas[1].as_secs_f64()
    );
    vueltas[0].max(vueltas[1])
}

/// La base inventada en la carpeta de `variable` (vacía, o de una vez anterior: no se genera otra vez) o en `tmp`.
/// Su config.toml queda guardado (la misma organización la próxima vez), así que la carpeta también sirve de
/// TABLERO_DATOS para mirar la ventana con estos datos.
async fn abrir_carga(variable: &str, tamano: &Tamano, tmp: &Path) -> Datos {
    let raiz = match std::env::var_os(variable) {
        Some(r) => {
            let r = PathBuf::from(r);
            std::fs::create_dir_all(&r).unwrap();
            let vacia = std::fs::read_dir(&r).unwrap().next().is_none();
            assert!(
                vacia || r.join(MARCA).is_file(),
                "{variable} debe ser una carpeta vacía o de una prueba de carga anterior"
            );
            r
        }
        None => tmp.to_path_buf(),
    };
    let ya_estaba = raiz.join(MARCA).is_file();
    let carpeta = Carpeta::en(&raiz).unwrap();
    let config = Config::cargar_o_crear(&carpeta.config()).unwrap();
    let t = Instant::now();
    let pool = base::abrir(&carpeta.base()).await.unwrap();
    eprintln!(
        "Abrir (y migrar) la base: {:.1} s",
        t.elapsed().as_secs_f64()
    );
    base::asegurar_organizacion(&pool, &config.organizacion)
        .await
        .unwrap();
    let d = Datos {
        carpeta: carpeta.clone(),
        config,
        pool,
    };
    if !ya_estaba {
        let t = Instant::now();
        generar(&d, tamano).await;
        std::fs::write(raiz.join(MARCA), b"base de la prueba de carga, inventada").unwrap();
        eprintln!("Generada en {:.0} s", t.elapsed().as_secs_f64());
    }
    let tamano = std::fs::metadata(carpeta.base()).unwrap().len();
    eprintln!("Base: {:.2} GB", tamano as f64 / 1e9);
    d
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "prueba de carga: tarda minutos y ocupa más de 1 GB; se corre a mano"]
async fn carga_grande() {
    let tmp = ::pruebas::carpeta();
    let d = abrir_carga("TABLERO_CARGA", &GRANDE, tmp.path()).await;
    let carpeta = d.carpeta.clone();

    let mut lentas = Vec::new();
    let mut anotar = |nombre: &str, t: Duration| {
        if t > Duration::from_secs(1) {
            lentas.push(format!("{nombre} ({:.2} s)", t.as_secs_f64()));
        }
    };
    for (nombre, texto, quien) in [
        ("Buscar «obra» (muy común)", "obra", None),
        ("Buscar «acta de vecindad»", "acta de vecindad", None),
        ("Buscar «tripla» (raro)", "tripla", None),
        ("Buscar «pago» de una persona", "pago", Some("persona1@")),
        ("Buscar «comité» (nombre de chats)", "comité", None),
    ] {
        let t = medir(nombre, || buscar(&d, texto, quien, Some(200))).await;
        anotar(nombre, t);
    }
    // Revisión: la herramienta «buscar» del conector de Claude (solo lo de trabajo), por el mismo camino rápido.
    let mut con_claude = d.config.clone();
    con_claude.claude.leer = true;
    con_claude.guardar(&carpeta.config()).unwrap();
    let ctx = tablero::claude::Contexto {
        carpeta: carpeta.clone(),
        pool: d.pool.clone(),
        org: d.org().to_string(),
        desde_chat: None,
        etiqueta: None,
        orquestador: false,
        lista: None,
        vigilante: false,
        directo: false,
    };
    let pedido = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "buscar", "arguments": {"texto": "obra"}}});
    let t = medir("Claude: buscar «obra»", || {
        tablero::claude::responder(&ctx, &pedido)
    })
    .await;
    let r = tablero::claude::responder(&ctx, &pedido).await.unwrap();
    assert!(
        r.get("error").is_none() && r["result"]["isError"] != true,
        "{r}"
    );
    anotar("Claude: buscar «obra»", t);
    let t = medir("Hoy", || hoy(&d)).await;
    anotar("Hoy", t);
    let t = medir("Inicio", || inicio(&d)).await;
    anotar("Inicio", t);
    let t = medir("Lista de correos (bandeja)", || {
        super::bandeja::bandeja(&d, Default::default())
    })
    .await;
    anotar("Lista de correos (bandeja)", t);
    let t = medir("Abrir un correo", || correo(&d, "correo000123")).await;
    anotar("Abrir un correo", t);
    let t = medir("Chats de trabajo", || chats(&d, Some("trabajo"), None)).await;
    anotar("Chats de trabajo", t);
    let t = medir("Todos los chats", || chats(&d, None, None)).await;
    anotar("Todos los chats", t);
    let t = medir("Abrir el chat de 50.000 mensajes", || {
        mensajes(&d, "chat00000", None)
    })
    .await;
    anotar("Abrir el chat grande", t);
    let t = medir("¿De qué contrato?", || preguntas(&d)).await;
    anotar("Preguntas", t);
    let t = medir("Temas", || temas(&d)).await;
    anotar("Temas", t);
    let mut vuelta = 0;
    let t = medir("Cambiar el nombre del chat grande", || {
        vuelta += 1;
        sqlx::query("UPDATE wa_chats SET nombre = ? WHERE id = 'chat00000'")
            .bind(format!("Comité de obra {vuelta}"))
            .execute(&d.pool)
    })
    .await;
    anotar("Cambiar el nombre de un chat", t);
    // Antes del paso 4.6a el respaldo era `VACUUM INTO`: se mide igual para comparar.
    let viejo = carpeta.raiz().join("vacuum-into.db");
    let _ = std::fs::remove_file(&viejo);
    let t = Instant::now();
    sqlx::query("VACUUM INTO ?")
        .bind(viejo.to_string_lossy().into_owned())
        .execute(&d.pool)
        .await
        .unwrap();
    let antes = t.elapsed();
    eprintln!(
        "{:<48} {:>8.3} s",
        "Respaldo como antes (VACUUM INTO)",
        antes.as_secs_f64()
    );
    std::fs::remove_file(&viejo).unwrap();
    let t = Instant::now();
    nucleo::respaldo::respaldar(&d.pool, &d.carpeta, chrono::Local::now().date_naive(), 14)
        .await
        .unwrap();
    let t = t.elapsed();
    eprintln!(
        "{:<48} {:>8.3} s",
        "Respaldo diario (copia y su revisión)",
        t.as_secs_f64()
    );
    // El respaldo no entra en «menos de 1 s» (copia la base entera, al ritmo del disco): se pide que tarde menos de
    // la mitad que antes.
    assert!(t < antes / 2, "el respaldo tardó {t:?} (antes {antes:?})");
    let _ = std::fs::remove_dir_all(d.carpeta.respaldos());
    // Paso 4.5i: borrar un correo y un chat sueltos (con el respaldo de antes, que es casi todo el tiempo).
    let uno: String = sqlx::query_scalar("SELECT id FROM correos ORDER BY id DESC LIMIT 1")
        .fetch_one(&d.pool)
        .await
        .unwrap();
    let t = Instant::now();
    borrar::borrar_suelto(&d, "correo", &uno).await.unwrap();
    eprintln!(
        "{:<48} {:>8.3} s",
        "Borrar un correo (con su respaldo)",
        t.elapsed().as_secs_f64()
    );
    let chat: String = sqlx::query_scalar(
        "SELECT id FROM wa_chats WHERE id <> 'chat00000' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&d.pool)
    .await
    .unwrap();
    let t = Instant::now();
    let hecho = borrar::borrar_suelto(&d, "chat", &chat).await.unwrap();
    eprintln!(
        "{:<48} {:>8.3} s",
        format!(
            "Borrar un chat de {} mensajes (con su respaldo)",
            hecho.mensajes
        ),
        t.elapsed().as_secs_f64()
    );
    let _ = std::fs::remove_dir_all(d.carpeta.respaldos());
    // Versión 3.1: borrar un número entero (casi todos los chats) y después el último (todo WhatsApp). Deja la base
    // sin WhatsApp: no se hace en una base de `TABLERO_CARGA`, que se vuelve a usar.
    if std::env::var_os("TABLERO_CARGA").is_none() {
        let t = Instant::now();
        let c = borrar::cuanto_borrar(&d, "numero", "n1", false)
            .await
            .unwrap();
        eprintln!(
            "{:<48} {:>8.3} s",
            "Contar lo que se borra de un número",
            t.elapsed().as_secs_f64()
        );
        let t = Instant::now();
        let hecho = borrar::borrar_cuenta(&d, None, "numero", "n1", false, &c.nombre)
            .await
            .unwrap();
        eprintln!(
            "{:<48} {:>8.3} s",
            format!(
                "Borrar un número: {} chats, {} mensajes",
                hecho.chats, hecho.mensajes
            ),
            t.elapsed().as_secs_f64()
        );
        let _ = std::fs::remove_dir_all(d.carpeta.respaldos());
        let t = Instant::now();
        let hecho = borrar::borrar_cuenta(&d, None, "numero", "n2", false, "Personal")
            .await
            .unwrap();
        eprintln!(
            "{:<48} {:>8.3} s",
            format!(
                "Borrar el último número: {} chats, {} mensajes",
                hecho.chats, hecho.mensajes
            ),
            t.elapsed().as_secs_f64()
        );
        let _ = std::fs::remove_dir_all(d.carpeta.respaldos());
    }
    eprintln!("Más de 1 s: {lentas:?}");
}

/// La consulta de la cola de archivos de WhatsApp (`whatsapp::sincronizar::reintentar`), tal cual: corre en cada
/// revisión de WhatsApp (cada 15 s y con cada mensaje que llega).
/// La misma consulta del servicio (no una copia, para que la medida no se quede vieja).
const COLA_ARCHIVOS: &str = whatsapp::sincronizar::SQL_COLA;

/// Versión 3.1 («se nota demasiado lag»): lo que pide la pantalla y lo que hace el servicio cada vez que llega
/// algo, con una base del tamaño de la del usuario. Se corre a mano:
///
/// ```text
/// cargo test -p escritorio --release carga_usuario -- --ignored --nocapture
/// ```
///
/// Con `TABLERO_CARGA_USUARIO` en una carpeta vacía la base queda ahí (sirve de TABLERO_DATOS para la ventana).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "prueba de carga: se corre a mano"]
async fn carga_usuario() {
    let tmp = ::pruebas::carpeta();
    let d = abrir_carga("TABLERO_CARGA_USUARIO", &USUARIO, tmp.path()).await;
    let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "EXPLAIN QUERY PLAN {COLA_ARCHIVOS}"
    )))
    .bind(d.org())
    .bind(5)
    .bind("2026-12-16T00:00:00Z")
    .bind(50)
    .bind(true)
    .fetch_all(&d.pool)
    .await
    .unwrap();
    for (_, _, _, paso) in plan {
        eprintln!("  plan cola de archivos: {paso}");
    }
    let mut t = Vec::new();
    t.push(
        medir("Cola de archivos de WhatsApp (cada revisión)", || {
            sqlx::query(COLA_ARCHIVOS)
                .bind(d.org())
                .bind(5)
                .bind("2026-12-16T00:00:00Z")
                .bind(50)
                .bind(true)
                .fetch_all(&d.pool)
        })
        .await,
    );
    t.push(medir("Inicio (cada minuto y con cada aviso)", || inicio(&d)).await);
    t.push(medir("Hoy", || hoy(&d)).await);
    t.push(medir("Contratos", || contratos(&d)).await);
    t.push(medir("Etiquetas", || etiquetas(&d)).await);
    t.push(medir("Equipo", || equipo(&d)).await);
    t.push(
        medir("Lista de correos (bandeja)", || {
            super::bandeja::bandeja(&d, Default::default())
        })
        .await,
    );
    t.push(medir("Chats de trabajo", || chats(&d, Some("trabajo"), None)).await);
    t.push(medir("Todos los chats", || chats(&d, None, None)).await);
    t.push(
        medir("Abrir el chat más grande (500)", || {
            mensajes(&d, "chat00000", None)
        })
        .await,
    );
    t.push(medir("Buscar «obra»", || buscar(&d, "obra", None, Some(200))).await);
    t.push(medir("Personas", || personas(&d)).await);
    t.push(medir("Temas", || temas(&d)).await);
    t.push(
        medir("Juntar personas (con cada aviso)", || {
            nucleo::personas::unir_solas(&d.pool, d.org())
        })
        .await,
    );
    t.push(
        medir("Chats propuestos (con cada aviso)", || {
            nucleo::propuestos::recalcular(
                &d.pool,
                d.org(),
                &d.config.propuestos.palabras_obra,
                false,
            )
        })
        .await,
    );
    let total: Duration = t.iter().sum();
    eprintln!("Total: {:.3} s", total.as_secs_f64());
}
