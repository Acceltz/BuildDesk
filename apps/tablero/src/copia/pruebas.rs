//! Pruebas de la copia completa: todo con carpetas temporales y datos inventados (nunca la carpeta real).

use super::*;
use sha2::{Digest, Sha256};
use sqlx::sqlite::SqliteConnectOptions;

// Clave y sesión inventadas para las pruebas; nunca unas reales.
const CLAVE: &str = "correo-obra_ejemplo.example";
const SECRETO: &str = "clave-inventada ñandú 123";
const LLAVE_SESION: &str = "llave-de-sesion-inventada-777";

/// Una carpeta de datos con algo de todo, como la de un usuario.
async fn llena(raiz: &Path) -> Carpeta {
    let carpeta = Carpeta::en(raiz).unwrap();
    let mut config = Config::de_fabrica();
    config.respaldo.copia_externa = raiz
        .join("no-esta-en-este-pc")
        .join("usb")
        .display()
        .to_string();
    config.guardar(&carpeta.config()).unwrap();
    let s = crate::sesion::abrir(carpeta.clone(), "prueba")
        .await
        .unwrap();
    let org = s.org().to_string();
    nucleo::contratos::agregar(&s.pool, &org, "C001", "Contrato de prueba", "obra")
        .await
        .unwrap();
    nucleo::etiquetas::crear(&s.pool, &org, "Cotizaciones")
        .await
        .unwrap();
    whatsapp::cuentas::agregar(&s.pool, &org, "Mi WhatsApp")
        .await
        .unwrap();
    s.pool.close().await;
    drop(s);
    for (rel, texto) in [
        (
            "correo/obra_ejemplo.example/2026-12/c1.eml",
            "Subject: acta\r\n\r\nhola",
        ),
        (
            "adjuntos/obra_ejemplo.example/2026-12/acta.pdf",
            "%PDF-1.4 inventado",
        ),
        ("whatsapp/medios/chat-1/2026-12/foto.jpg", "jpg inventado"),
        ("whatsapp/conector-viejo.toml", "hecho = true"),
        ("listas/l1/cotizacion.txt", "lista inventada"),
        ("claude-fijas/principal/notas.md", "notas de Claude"),
        // Lo que no sale: lo arma el Tablero, o se queda en el PC.
        ("claude-fijas/principal/.claude/settings.json", "{}"),
        ("claude-terminal/principal.mcp.json", "{}"),
        ("exportes/correo-2026/correos.csv", "a;b"),
        ("registro/tablero.2026-12-16.log", "registro"),
        ("temporal/visor/x.tmp.docx", "temporal de BuildDesk"),
        ("respaldos/2026-12-15/tablero.db", "respaldo"),
        ("whisper/ggml-inventado.bin", "modelo de voz inventado"),
        // 0.4.4 revisión: la voz de Claude (su modelo y las notas preparadas) también se queda en este PC.
        ("voz-claude/modelo/voz-inventada.onnx", "voz inventada"),
        ("voz-claude/audios/nota.ogg", "nota inventada"),
        ("actualizar.json", "{}"),
        (
            "correo/obra_ejemplo.example/2026-12/c2.eml.nuevo",
            "a medias",
        ),
    ] {
        carpeta.escribir(rel, texto.as_bytes()).unwrap();
    }
    sesion_inventada(&raiz.join("whatsapp/motor/n1.db"), LLAVE_SESION).await;
    nucleo::claves::guardar(&carpeta, CLAVE, SECRETO).unwrap();
    carpeta
}

/// Una sesión del motor de mentira: una base SQLite con una «llave» inventada.
async fn sesion_inventada(ruta: &Path, llave: &str) {
    fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    let _ = fs::remove_file(ruta);
    let pool = sqlx::SqlitePool::connect_with(
        SqliteConnectOptions::new()
            .filename(ruta)
            .create_if_missing(true),
    )
    .await
    .unwrap();
    sqlx::query("CREATE TABLE llaves (valor TEXT)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO llaves VALUES (?)")
        .bind(llave)
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
}

async fn llave_de(ruta: &Path) -> String {
    let pool = base::abrir_solo_lectura(ruta).await.unwrap();
    let v = sqlx::query_scalar("SELECT valor FROM llaves")
        .fetch_one(&pool)
        .await
        .unwrap();
    pool.close().await;
    v
}

/// Cada archivo que va con la copia y su huella.
fn huellas(raiz: &Path) -> BTreeMap<String, String> {
    let mut lista = Vec::new();
    recorrer(raiz, raiz, &va_con_los_archivos, &mut lista).unwrap();
    lista
        .into_iter()
        .map(|(ruta, rel, _)| (rel, hex::encode(Sha256::digest(fs::read(ruta).unwrap()))))
        .collect()
}

/// Todas las filas de todas las tablas (para comparar dos bases).
async fn volcado(ruta: &Path) -> BTreeMap<String, Vec<String>> {
    let pool = base::abrir_solo_lectura(ruta).await.unwrap();
    let tablas: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND sql NOT LIKE 'CREATE VIRTUAL%'
         AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let mut todo = BTreeMap::new();
    for t in tablas {
        let columnas: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?)")
            .bind(&t)
            .fetch_all(&pool)
            .await
            .unwrap();
        let expr = columnas
            .iter()
            .map(|c| format!("quote(\"{c}\")"))
            .collect::<Vec<_>>()
            .join("||'|'||");
        let mut filas: Vec<String> =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT {expr} FROM \"{t}\"")))
                .fetch_all(&pool)
                .await
                .unwrap();
        filas.sort();
        todo.insert(t, filas);
    }
    pool.close().await;
    todo
}

async fn exportar_a(carpeta: &Carpeta, destino: &Path) -> Exportada {
    exportar(carpeta, destino, Arc::new(Avance::default()), || async {})
        .await
        .unwrap()
}

fn nombres_del_zip(paquete: &Path) -> Vec<String> {
    let z = abrir_zip(paquete).unwrap();
    z.file_names()
        .filter_map(|n| n.ok())
        .map(|n| n.into_owned())
        .collect()
}

#[tokio::test]
async fn exportar_y_cargar_en_otra_carpeta_deja_todo_igual_y_enlazado() {
    let tmp = ::pruebas::carpeta();
    let origen = llena(&tmp.path().join("pc1").join("datos")).await;
    let usb = tmp.path().join("usb");
    fs::create_dir(&usb).unwrap();
    // Sin la extensión: se la pone.
    let hecha = exportar_a(&origen, &usb.join("BuildDesk 2026-12-16")).await;
    let paquete = usb.join("BuildDesk 2026-12-16.builddesk");
    assert_eq!(Path::new(&hecha.archivo), paquete);
    assert!(paquete.is_file() && !usb.join("BuildDesk 2026-12-16.builddesk.parcial").exists());
    assert_eq!((hecha.manifiesto.sesiones, hecha.manifiesto.claves), (1, 1));
    assert_eq!(hecha.manifiesto.numeros_whatsapp, 1);
    assert!(!origen.raiz().join(TEMPORAL).exists(), "no deja temporales");

    let nombres = nombres_del_zip(&paquete);
    for va in [
        "tablero-copia.json",
        "claves.json",
        "datos/tablero.db",
        "datos/config.toml",
        "datos/whatsapp/motor/n1.db",
        "datos/correo/obra_ejemplo.example/2026-12/c1.eml",
        "datos/claude-fijas/principal/notas.md",
        "datos/listas/l1/cotizacion.txt",
    ] {
        assert!(nombres.iter().any(|n| n == va), "falta {va}: {nombres:?}");
    }
    for no in [
        "temporal/",
        "registro",
        "respaldos",
        "exportes",
        "whisper",
        "voz-claude",
        "actualizar.json",
        "claves/",
        "claude-terminal",
        "settings.json",
        ".nuevo",
        "-wal",
    ] {
        assert!(
            !nombres.iter().any(|n| n.contains(no)),
            "no debía ir {no}: {nombres:?}"
        );
    }
    let v = revisar(&paquete).unwrap();
    assert!(v.problema.is_none(), "{:?}", v.problema);
    assert_eq!(v.manifiesto.programa, env!("CARGO_PKG_VERSION"));

    // Otro PC con un Tablero que ya tenía algo.
    let otra = tmp.path().join("pc2").join("datos");
    let destino = Carpeta::en(&otra).unwrap();
    let s = crate::sesion::abrir(destino.clone(), "prueba")
        .await
        .unwrap();
    s.pool.close().await;
    drop(s);
    destino
        .escribir("correo/otra/2026-01/viejo.eml", b"de antes")
        .unwrap();
    destino
        .escribir("registro/app.log", b"registro de este PC")
        .unwrap();
    preparar_carga(&destino, &paquete, Arc::new(Avance::default()))
        .await
        .unwrap();
    // Hasta aquí no se cambió nada de lo que había.
    assert!(otra.join("correo/otra/2026-01/viejo.eml").exists());
    assert!(otra.join(MARCA).exists());
    let aviso = terminar_pendiente(&destino).unwrap().expect("se cargó");
    assert!(
        aviso.contains("no abra el BuildDesk viejo con este mismo WhatsApp"),
        "{aviso}"
    );
    assert!(
        aviso.contains("no-esta-en-este-pc"),
        "avisa la copia semanal que no está en este PC: {aviso}"
    );
    assert_eq!(
        fs::read_to_string(otra.join("registro/aviso-al-abrir.txt")).unwrap(),
        aviso
    );
    assert!(!otra.join(MARCA).exists() && !otra.join(TEMPORAL).exists());

    // Todo igual: archivos por huella, la base fila por fila, config.toml, la sesión y la clave.
    assert_eq!(huellas(&otra), huellas(origen.raiz()));
    assert_eq!(
        volcado(&otra.join("tablero.db")).await,
        volcado(&origen.base()).await
    );
    assert_eq!(
        fs::read(otra.join("config.toml")).unwrap(),
        fs::read(origen.config()).unwrap()
    );
    assert_eq!(
        llave_de(&otra.join("whatsapp/motor/n1.db")).await,
        LLAVE_SESION
    );
    assert_eq!(nucleo::claves::leer(&destino, CLAVE).unwrap(), SECRETO);
    // Lo de este PC se queda (registro) y lo de antes quedó aparte, completo.
    assert_eq!(
        fs::read_to_string(otra.join("registro/app.log")).unwrap(),
        "registro de este PC"
    );
    let aparte: Vec<PathBuf> = fs::read_dir(otra.join("respaldos"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|r| r.file_name().unwrap().to_string_lossy().starts_with(APARTE))
        .collect();
    assert_eq!(aparte.len(), 1);
    assert!(aparte[0].join("correo/otra/2026-01/viejo.eml").exists());
    assert!(aparte[0].join("tablero.db").exists() && aparte[0].join("config.toml").exists());
    // Ninguna ruta de la otra carpeta quedó guardada en la base (todas son relativas a la carpeta de datos).
    let raiz_vieja = origen.raiz().display().to_string();
    for (tabla, filas) in volcado(&otra.join("tablero.db")).await {
        assert!(
            !filas.iter().any(|f| f.contains(&raiz_vieja)),
            "ruta del otro PC en {tabla}"
        );
    }
    // Y el Tablero abre con la copia.
    let s = crate::sesion::abrir(destino.clone(), "prueba")
        .await
        .unwrap();
    assert_eq!(
        nucleo::contratos::lista(&s.pool, s.org())
            .await
            .unwrap()
            .len(),
        1
    );
    s.pool.close().await;
}

#[tokio::test]
async fn una_copia_vieja_se_pone_al_dia_y_una_mas_nueva_no_se_carga() {
    let tmp = ::pruebas::carpeta();
    // Una base de una versión anterior: con solo 20 migraciones.
    let origen = Carpeta::en(tmp.path().join("viejo")).unwrap();
    Config::de_fabrica().guardar(&origen.config()).unwrap();
    let pool = sqlx::SqlitePool::connect_with(
        SqliteConnectOptions::new()
            .filename(origen.base())
            .create_if_missing(true),
    )
    .await
    .unwrap();
    base::MIGRACIONES.run_to(20, &pool).await.unwrap();
    pool.close().await;
    // Versión 3.2: las copias de antes del nombre BuildDesk terminan en .tablero y se siguen cargando.
    let hecha = exportar_a(&origen, &tmp.path().join("vieja")).await;
    let paquete = tmp.path().join("vieja.tablero");
    fs::rename(&hecha.archivo, &paquete).unwrap();
    assert!(revisar(&paquete).unwrap().problema.is_none());
    let destino = Carpeta::en(tmp.path().join("nuevo")).unwrap();
    preparar_carga(&destino, &paquete, Arc::new(Avance::default()))
        .await
        .unwrap();
    terminar_pendiente(&destino).unwrap().unwrap();
    let s = crate::sesion::abrir(destino.clone(), "prueba")
        .await
        .unwrap();
    assert_eq!(
        base::migraciones_aplicadas(&s.pool).await.unwrap() as usize,
        base::MIGRACIONES.iter().count()
    );
    s.pool.close().await;
    drop(s);

    // Una de una versión más nueva (con una migración que este programa no conoce): se dice y no se toca nada.
    let pool = base::abrir_sin_migrar(&origen.base()).await.unwrap();
    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, installed_on, success, checksum, execution_time)
         VALUES (9999, 'del futuro', '2027-01-01', 1, x'00', 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;
    let nueva = tmp.path().join("nueva.builddesk");
    exportar_a(&origen, &nueva).await;
    let problema = revisar(&nueva).unwrap().problema.unwrap();
    assert!(problema.contains("más nueva"), "{problema}");
    let antes = huellas(destino.raiz());
    let base_antes = volcado(&destino.base()).await;
    let error = preparar_carga(&destino, &nueva, Arc::new(Avance::default()))
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("más nueva"));
    assert!(!destino.raiz().join(MARCA).exists() && !destino.raiz().join(TEMPORAL).exists());
    assert_eq!(terminar_pendiente(&destino).unwrap(), None);
    assert_eq!(huellas(destino.raiz()), antes);
    assert_eq!(volcado(&destino.base()).await, base_antes);
    // Un archivo que no es una copia tampoco.
    fs::write(tmp.path().join("otra.builddesk"), b"no es un zip").unwrap();
    assert!(revisar(&tmp.path().join("otra.builddesk")).is_err());
}

#[tokio::test]
async fn un_corte_a_mitad_no_dana_la_carpeta() {
    let tmp = ::pruebas::carpeta();
    let origen = llena(&tmp.path().join("pc1")).await;
    let paquete = tmp.path().join("copia.builddesk");
    exportar_a(&origen, &paquete).await;

    // Corte mientras se arma la copia (sin marca): al abrir se borra lo armado y todo sigue como estaba.
    let destino = Carpeta::en(tmp.path().join("pc2")).unwrap();
    destino
        .escribir("correo/otra/viejo.eml", b"de antes")
        .unwrap();
    destino
        .escribir("copia-temporal/datos/tablero.db", b"a medias")
        .unwrap();
    let antes = huellas(destino.raiz());
    assert_eq!(terminar_pendiente(&destino).unwrap(), None);
    assert!(!destino.raiz().join(TEMPORAL).exists());
    assert_eq!(huellas(destino.raiz()), antes);

    // Corte a mitad del cambio (después de mover tres cosas): al abrir otra vez (que vuelve a crear las subcarpetas
    // vacías) sigue donde iba y queda igual que la copia.
    preparar_carga(&destino, &paquete, Arc::new(Avance::default()))
        .await
        .unwrap();
    assert!(cambiar(&destino, Some(3)).is_err());
    let destino = Carpeta::en(destino.raiz()).unwrap();
    assert!(terminar_pendiente(&destino).unwrap().is_some());
    assert_eq!(huellas(destino.raiz()), huellas(origen.raiz()));
    assert_eq!(
        volcado(&destino.base()).await,
        volcado(&origen.base()).await
    );
    assert_eq!(nucleo::claves::leer(&destino, CLAVE).unwrap(), SECRETO);
    assert!(!destino.raiz().join(MARCA).exists());
    // Repetirlo no hace nada más.
    assert_eq!(terminar_pendiente(&destino).unwrap(), None);
}

#[tokio::test]
async fn la_sesion_de_whatsapp_mas_nueva_de_este_pc_se_queda() {
    let tmp = ::pruebas::carpeta();
    let origen = llena(&tmp.path().join("pc1")).await;
    let paquete = tmp.path().join("copia.builddesk");
    exportar_a(&origen, &paquete).await;
    // En este PC ya estaba ese número y se siguió usando después de hacer la copia.
    let destino = Carpeta::en(tmp.path().join("pc2")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    sesion_inventada(
        &destino.raiz().join("whatsapp/motor/n1.db"),
        "la-de-este-pc",
    )
    .await;
    preparar_carga(&destino, &paquete, Arc::new(Avance::default()))
        .await
        .unwrap();
    let aviso = terminar_pendiente(&destino).unwrap().unwrap();
    assert!(aviso.contains("se dejó la de aquí"), "{aviso}");
    assert_eq!(
        llave_de(&destino.raiz().join("whatsapp/motor/n1.db")).await,
        "la-de-este-pc"
    );
}

#[tokio::test]
async fn no_se_exporta_dentro_de_la_carpeta_ni_a_un_disco_que_no_esta() {
    let tmp = ::pruebas::carpeta();
    let origen = Carpeta::en(tmp.path().join("datos")).unwrap();
    let a = Arc::new(Avance::default());
    let dentro = exportar(
        &origen,
        &origen.raiz().join("x.builddesk"),
        a.clone(),
        || async {},
    )
    .await;
    assert!(format!("{:#}", dentro.unwrap_err()).contains("fuera de la carpeta de datos"));
    let falta = exportar(
        &origen,
        &tmp.path().join("no-esta").join("x.builddesk"),
        a,
        || async {},
    )
    .await;
    assert!(format!("{:#}", falta.unwrap_err()).contains("no existe"));
    // N.º 406: ni a OneDrive ni a Dropbox (la subirían a internet con la base y las claves), aunque la carpeta exista.
    for nube in ["OneDrive - Empresa", "Dropbox"] {
        let carpeta = tmp.path().join(nube);
        fs::create_dir_all(&carpeta).unwrap();
        let destino = carpeta.join("x.builddesk");
        let r = exportar(&origen, &destino, Arc::new(Avance::default()), || async {}).await;
        let e = format!("{:#}", r.unwrap_err());
        assert!(e.contains("memoria USB o un disco externo"), "{e}");
        assert!(
            fs::read_dir(&carpeta).unwrap().next().is_none(),
            "no deja nada"
        );
    }
}

/// Al poner la copia, si otro programa tiene abierta la base (el conector de Claude), no se mueve nada y se dice
/// en español qué cerrar.
#[cfg(windows)]
#[tokio::test]
async fn con_la_base_abierta_por_otro_programa_no_se_mueve_nada() {
    use std::os::windows::fs::OpenOptionsExt;
    let tmp = ::pruebas::carpeta();
    let origen = llena(&tmp.path().join("pc1")).await;
    let paquete = tmp.path().join("copia.builddesk");
    exportar_a(&origen, &paquete).await;
    let destino = Carpeta::en(tmp.path().join("pc2")).unwrap();
    let s = crate::sesion::abrir(destino.clone(), "prueba")
        .await
        .unwrap();
    s.pool.close().await;
    drop(s);
    destino
        .escribir("correo/otra/viejo.eml", b"de antes")
        .unwrap();
    preparar_carga(&destino, &paquete, Arc::new(Avance::default()))
        .await
        .unwrap();
    let antes = huellas(destino.raiz());
    let base_antes = fs::read(destino.base()).unwrap();
    // Abierta como la abre SQLite: deja leer y escribir a otros, pero no borrarla ni moverla.
    let abierta = File::options()
        .read(true)
        .share_mode(1 | 2) // FILE_SHARE_READ | FILE_SHARE_WRITE
        .open(destino.base())
        .unwrap();
    let error = terminar_pendiente(&destino).unwrap_err();
    assert_eq!(error.to_string(), ABIERTO);
    // No se movió nada: todo en su lugar, la copia sigue esperando y no quedó nada aparte.
    assert_eq!(huellas(destino.raiz()), antes);
    assert_eq!(fs::read(destino.base()).unwrap(), base_antes);
    assert!(destino.raiz().join(MARCA).exists());
    let aparte = fs::read_dir(destino.respaldos())
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with(APARTE))
                .count()
        })
        .unwrap_or(0);
    assert_eq!(aparte, 0);
    // Cerrado el otro programa, al volver a abrir se pone.
    drop(abierta);
    assert!(terminar_pendiente(&destino).unwrap().is_some());
    assert_eq!(huellas(destino.raiz()), huellas(origen.raiz()));
}

/// Si se cierra el Tablero a mitad de «Exportar todo», la copia se deja sin terminar: ni el archivo a medias ni los
/// temporales quedan.
#[tokio::test]
async fn cerrar_a_mitad_de_exportar_no_deja_nada() {
    let tmp = ::pruebas::carpeta();
    let origen = llena(&tmp.path().join("pc1")).await;
    let usb = tmp.path().join("usb");
    fs::create_dir(&usb).unwrap();
    let a = Arc::new(Avance::default());
    let b = a.clone();
    // Se cierra justo cuando el servicio se pone en pausa (el tramo final).
    let error = exportar(
        &origen,
        &usb.join("copia"),
        a,
        || async move { b.cancelar() },
    )
    .await
    .unwrap_err();
    assert!(format!("{error:#}").contains("sin terminar"), "{error:#}");
    assert_eq!(fs::read_dir(&usb).unwrap().count(), 0, "nada en el destino");
    assert!(!origen.raiz().join(TEMPORAL).exists());
}

/// Zip64: un archivo grande (más de 2 GB) se escribe con `large_file`, que lo deja pasar de 4 GB; los chicos no.
/// (Las posiciones de más de 4 GB y más de 65.535 archivos los pone el crate zip solo.)
#[test]
fn los_archivos_grandes_van_con_zip64() {
    for nombre in ["datos/tablero.db", "datos/whatsapp/medios/video.mp4"] {
        let grande = opciones(nombre, 5 * 1024 * 1024 * 1024);
        assert_eq!(grande, grande.large_file(true), "{nombre}");
        let chico = opciones(nombre, 1024);
        assert_ne!(chico, chico.large_file(true), "{nombre}");
    }
}

/// Más de 65.535 archivos en una copia (correos y fotos de años): se escribe y se vuelve a leer completa.
#[test]
fn mas_de_65535_archivos_caben_en_la_copia() {
    let tmp = ::pruebas::carpeta();
    let ruta = tmp.path().join("muchos.zip");
    let mut zip = ZipWriter::new(BufWriter::new(File::create(&ruta).unwrap()));
    let n = 70_000;
    for i in 0..n {
        agregar_texto(&mut zip, &format!("{DATOS}/correo/c{i}.eml"), b"").unwrap();
    }
    zip.finish().unwrap();
    assert_eq!(abrir_zip(&ruta).unwrap().len(), n);
}
