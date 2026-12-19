//! Pruebas de fuego del correo: correos dañados o raros, servidores que se cortan, mandan basura o no contestan,
//! Microsoft que pide esperar o vence el enlace, y la app escribiendo mientras se guarda. Nada puede reventar,
//! perderse ni duplicarse. Todo en carpetas temporales, 127.0.0.1 y correos inventados (dominios .example).

mod comun;

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use chrono::NaiveDate;
use comun::imap_hostil::{self, Falla};
use comun::{Banco, Falso, ORG, banco, correo};
use correo::cuentas::Cuenta;
use correo::imap::{ImapBuzon, ImapConfig};
use correo::lectura::leer;
use correo::microsoft::{GraphBuzon, GraphConfig};
use correo::sincronizar::{Resumen, sincronizar};
use correo::{CarpetaCorreo, cuentas};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn hoy() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 15).unwrap()
}

/// Generador pseudoaleatorio con semilla fija (xorshift64): las mutaciones son siempre las mismas.
struct Azar(u64);

impl Azar {
    fn siguiente(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn hasta(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.siguiente() % n as u64) as usize
        }
    }
}

const MUESTRAS: [&str; 6] = [
    "01-requerimiento.eml",
    "02-peticion.eml",
    "03-boletin.eml",
    "04-sin-id.eml",
    "05-respuesta-html.eml",
    "06-interno.eml",
];

fn mutar(az: &mut Azar, original: &[u8]) -> Vec<u8> {
    let mut c = original.to_vec();
    for _ in 0..1 + az.hasta(4) {
        let n = c.len();
        match az.hasta(6) {
            0 => {
                if n > 0 {
                    let i = az.hasta(n);
                    c[i] = az.siguiente() as u8;
                }
            }
            1 => c.truncate(az.hasta(n + 1)),
            2 => {
                let i = az.hasta(n + 1);
                let fin = (i + az.hasta(40)).min(n);
                c.drain(i..fin);
            }
            3 => {
                let i = az.hasta(n + 1);
                let fin = (i + az.hasta(200)).min(n);
                let trozo = c[i..fin].to_vec();
                c.splice(i..i, trozo);
            }
            4 => {
                let i = az.hasta(n + 1);
                let basura: Vec<u8> = (0..az.hasta(30)).map(|_| az.siguiente() as u8).collect();
                c.splice(i..i, basura);
            }
            _ => {
                // Caracteres que suelen romper analizadores MIME.
                let i = az.hasta(n + 1);
                let raro: &[u8] = [
                    &b"\r\n--limite\r\n"[..],
                    b"=?",
                    b"?=",
                    b"\"",
                    b"\0",
                    b"\r",
                    b"\r\n\r\n",
                    b"boundary=",
                    b"=\r\n",
                ][az.hasta(9)];
                c.splice(i..i, raro.iter().copied());
            }
        }
    }
    c
}

/// Cada ruta guardada en la base es relativa, queda dentro de la carpeta de datos, sirve en Windows y existe.
async fn rutas_sanas(b: &Banco) {
    let mut rutas: Vec<String> = sqlx::query_scalar("SELECT ruta_eml FROM correos")
        .fetch_all(&b.pool)
        .await
        .unwrap();
    rutas.extend(
        sqlx::query_scalar::<_, String>("SELECT ruta FROM adjuntos")
            .fetch_all(&b.pool)
            .await
            .unwrap(),
    );
    let raiz = b.datos.raiz().canonicalize().unwrap();
    for ruta in &rutas {
        assert!(!ruta.starts_with('/') && !ruta.contains(':'), "{ruta}");
        for parte in ruta.split('/') {
            assert!(!parte.is_empty() && parte != "." && parte != "..", "{ruta}");
            assert!(
                !parte
                    .chars()
                    .any(|c| c.is_control() || r#"\:*?"<>|"#.contains(c)),
                "carácter prohibido en {ruta}"
            );
            assert!(
                !parte.ends_with('.') && !parte.ends_with(' '),
                "termina en punto o espacio: {ruta}"
            );
            assert!(
                parte.encode_utf16().count() <= 255,
                "nombre demasiado largo para Windows: {ruta}"
            );
            let base = parte.split('.').next().unwrap().trim().to_lowercase();
            assert!(
                !["con", "prn", "aux", "nul", "com1", "lpt1", "com9", "lpt9"]
                    .contains(&base.as_str()),
                "nombre reservado: {ruta}"
            );
        }
        let completa = b.datos.raiz().join(ruta);
        assert!(completa.is_file(), "falta el archivo {ruta}");
        assert!(
            completa.canonicalize().unwrap().starts_with(&raiz),
            "fuera de la carpeta de datos: {ruta}"
        );
    }
}

/// Ningún Message-ID repetido en la base y exactamente uno por correo distinto.
async fn sin_duplicados(b: &Banco, esperados: usize) {
    let total = b.contar("SELECT COUNT(*) FROM correos").await;
    let distintos = b
        .contar("SELECT COUNT(DISTINCT message_id) FROM correos")
        .await;
    assert_eq!(total, distintos, "hay correos repetidos");
    assert_eq!(total as usize, esperados, "faltan o sobran correos");
}

fn ids_de(correos: &[Vec<u8>]) -> BTreeSet<String> {
    correos.iter().map(|c| leer(c).message_id).collect()
}

// ---------------------------------------------------------------- MIME dañado o raro

#[test]
fn mutaciones_aleatorias_no_revientan_la_lectura() {
    let mut az = Azar(0x5EED_CAFE_F00D_1234);
    for nombre in MUESTRAS {
        let original = correo(nombre);
        for _ in 0..400 {
            let m = mutar(&mut az, &original);
            let r = catch_unwind(AssertUnwindSafe(|| leer(&m)));
            assert!(r.is_ok(), "leer() se cayó con una mutación de {nombre}");
            let l = r.unwrap();
            assert!(!l.message_id.is_empty());
        }
    }
}

#[tokio::test]
async fn mutaciones_aleatorias_se_guardan_todas_sin_duplicar() {
    let mut az = Azar(0xDEAD_BEEF_0BAD_F00D);
    let mut lista = Vec::new();
    for nombre in MUESTRAS {
        let original = correo(nombre);
        for _ in 0..25 {
            lista.push(mutar(&mut az, &original));
        }
    }
    let esperados = ids_de(&lista).len();
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", None).await;
    let e = b.entorno().await;
    sincronizar(&e, &cuenta, &mut Falso::con(lista.clone()), hoy())
        .await
        .unwrap();
    sin_duplicados(&b, esperados).await;
    rutas_sanas(&b).await;
    // Otra vez lo mismo: nada nuevo.
    let r = sincronizar(&e, &cuenta, &mut Falso::con(lista), hoy())
        .await
        .unwrap();
    assert_eq!(r.nuevos, 0);
    sin_duplicados(&b, esperados).await;
}

fn con_adjuntos(id: &str, nombres: &[&str]) -> Vec<u8> {
    let mut c = format!(
        "From: Ana <ana@entidad.example>\r\nTo: obra@propia.example\r\nSubject: adjuntos raros\r\n\
         Date: Mon, 14 Dec 2026 09:30:00 -0500\r\nMessage-ID: <{id}@entidad.example>\r\nMIME-Version: 1.0\r\n\
         Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nver adjuntos\r\n"
    );
    for (i, n) in nombres.iter().enumerate() {
        c += &format!(
            "--b\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"{n}\"\r\n\
             Content-Transfer-Encoding: base64\r\n\r\nQUJD{}\r\n",
            ["", "REVG", "R0hJ"][i % 3]
        );
    }
    c += "--b--\r\n";
    c.into_bytes()
}

fn anidado(profundidad: usize) -> Vec<u8> {
    let mut c = String::from(
        "From: a@entidad.example\r\nSubject: anidado\r\nMessage-ID: <anidado@entidad.example>\r\nMIME-Version: 1.0\r\n",
    );
    for i in 0..profundidad {
        c += &format!("Content-Type: multipart/mixed; boundary=\"n{i}\"\r\n\r\n--n{i}\r\n");
    }
    c += "Content-Type: text/plain\r\n\r\nel fondo\r\n";
    for i in (0..profundidad).rev() {
        c += &format!("--n{i}--\r\n");
    }
    c.into_bytes()
}

fn raros() -> Vec<Vec<u8>> {
    let mut v: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        b"\r\n\r\n".to_vec(),
        b"sin cabeceras, solo texto\r\nmas texto".to_vec(),
        b"\0\0\0\xff\xfe".to_vec(),
        format!(
            "From: a@entidad.example\r\nSubject: {}\r\nMessage-ID: <largo@entidad.example>\r\n\r\nx\r\n",
            "A".repeat(2_000_000)
        )
        .into_bytes(),
        format!(
            "From: a@entidad.example\r\n{}Message-ID: <muchas@entidad.example>\r\n\r\nx\r\n",
            "X-Cabecera: v\r\n".repeat(50_000)
        )
        .into_bytes(),
        b"From: a@entidad.example\r\nSubject: =?x-no-existe?B?////?= =?utf-8?Q?=ZZ?=\r\nMessage-ID: <charset@entidad.example>\r\n\
          Content-Type: text/plain; charset=\"no-existe\"\r\n\r\n\xff\xfe\xfd texto\r\n"
            .to_vec(),
        b"From: a@entidad.example\r\nMessage-ID: <b64@entidad.example>\r\nContent-Type: text/plain\r\n\
          Content-Transfer-Encoding: base64\r\n\r\n!!!@@@###$$$\r\n"
            .to_vec(),
        b"From: a@entidad.example\r\nMessage-ID: <qp@entidad.example>\r\nContent-Type: text/plain\r\n\
          Content-Transfer-Encoding: quoted-printable\r\n\r\n=ZZ=\r\n=\r\n"
            .to_vec(),
        b"From: a@entidad.example\r\nMessage-ID: <sinlimite@entidad.example>\r\nContent-Type: multipart/mixed\r\n\r\n--x\r\nhola\r\n"
            .to_vec(),
        b"From: a@entidad.example\r\nMessage-ID: <abierto@entidad.example>\r\nContent-Type: multipart/mixed; boundary=\"z\"\r\n\r\n--z\r\n\
          Content-Type: text/plain\r\n\r\nnunca se cierra\r\n--z\r\nContent-Type: application/pdf; name=\"x.pdf\"\r\n\r\n%PDF"
            .to_vec(),
        anidado(50),
        anidado(2000),
        con_adjuntos(
            "nombres",
            &[
                "../../x.pdf",
                "..\\\\..\\\\y.pdf",
                "CON.txt",
                "con",
                "aux .txt",
                "nul.tar.gz",
                "COM1",
                "LPT9.doc",
                "a:b*c?d<e>f|g.pdf",
                "   ",
                "...",
                "",
                "fin.",
                "fin ",
                "\u{202e}fdp.exe",
                "שלום עולם.pdf",
            ],
        ),
        con_adjuntos(
            "invisibles",
            &[
                "factura\u{202e}fdp.exe",
                "\u{2066}x\u{2069}.pdf",
                "\u{200e}a\u{200f}\u{202a}\u{202b}\u{202c}\u{202d}.pdf",
                "\u{200b}oculto\u{feff}\u{2060}\u{ad}.pdf",
                "\u{2067}\u{2068}",
            ],
        ),
        con_adjuntos("largo-ascii", &[&format!("{}.pdf", "x".repeat(300))]),
        con_adjuntos("largo-emoji", &[&format!("{}.pdf", "😀".repeat(200))]),
        con_adjuntos("largo-puntos", &[&format!("{}. .pdf", "y".repeat(149))]),
        con_adjuntos("repetido", &["acta.pdf", "acta.pdf", "ACTA.pdf", "2-acta.pdf"]),
        // Imagen dentro del correo, winmail.dat y un correo reenviado como adjunto.
        b"From: a@entidad.example\r\nMessage-ID: <inline@entidad.example>\r\nMIME-Version: 1.0\r\n\
          Content-Type: multipart/related; boundary=\"r\"\r\n\r\n--r\r\nContent-Type: text/html\r\n\r\n<img src=\"cid:f1\">\r\n\
          --r\r\nContent-Type: image/png\r\nContent-ID: <f1>\r\nContent-Disposition: inline\r\nContent-Transfer-Encoding: base64\r\n\r\n\
          iVBORw0KGgo=\r\n--r\r\nContent-Type: application/ms-tnef; name=\"winmail.dat\"\r\nContent-Disposition: attachment; filename=\"winmail.dat\"\r\n\r\n\
          \x78\x9f\x3e\x22\r\n--r\r\nContent-Type: message/rfc822\r\n\r\nFrom: b@otra.example\r\nSubject: reenviado\r\n\
          Message-ID: <dentro@otra.example>\r\nContent-Type: multipart/mixed; boundary=\"q\"\r\n\r\n--q\r\nContent-Type: text/plain\r\n\r\nadentro\r\n\
          --q\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"interno.pdf\"\r\n\r\n%PDF\r\n--q--\r\n\r\n--r--\r\n"
            .to_vec(),
        "From: =?utf-8?B?8J+YgCDXqdec15XXnQ==?= <emoji@entidad.example>\r\nSubject: 🚧 Obra \u{200f}שלום\u{200f} مرحبا C001 🚧\r\n\
         Message-ID: <emoji@entidad.example>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n🚧 texto \u{200f}עברית\u{200f} y 5 días hábiles\r\n"
            .as_bytes()
            .to_vec(),
        // Fechas: falta, futuro lejano, 1970, basura, fuera de rango.
        b"From: a@entidad.example\r\nMessage-ID: <sin-fecha@entidad.example>\r\n\r\nx\r\n".to_vec(),
        b"From: a@entidad.example\r\nDate: Fri, 31 Dec 9999 23:59:59 +0000\r\nMessage-ID: <futuro@entidad.example>\r\n\r\n3 dias habiles\r\n".to_vec(),
        b"From: a@entidad.example\r\nDate: Thu, 01 Jan 1970 00:00:00 +0000\r\nMessage-ID: <1970@entidad.example>\r\n\r\n3 dias habiles\r\n".to_vec(),
        b"From: a@entidad.example\r\nDate: manana por la tarde\r\nMessage-ID: <basura-fecha@entidad.example>\r\n\r\nx\r\n".to_vec(),
        b"From: a@entidad.example\r\nDate: Mon, 99 Foo 65535 99:99:99 +9999\r\nMessage-ID: <rango@entidad.example>\r\n\r\nx\r\n".to_vec(),
        b"From: a@entidad.example\r\nDate: 00 Jan 0000 00:00:00 -9999\r\nMessage-ID: <cero@entidad.example>\r\n\r\nx\r\n".to_vec(),
        // Message-ID: dos cabeceras, vacío, solo espacios, enorme, con caracteres raros.
        b"From: a@entidad.example\r\nMessage-ID: <uno@entidad.example>\r\nMessage-ID: <dos@entidad.example>\r\n\r\nx\r\n".to_vec(),
        b"From: a@entidad.example\r\nMessage-ID: <>\r\nSubject: vacio\r\n\r\nx\r\n".to_vec(),
        b"From: a@entidad.example\r\nMessage-ID:    \r\nSubject: espacios\r\n\r\nx\r\n".to_vec(),
        format!(
            "From: a@entidad.example\r\nMessage-ID: <{}@entidad.example>\r\n\r\nx\r\n",
            "i".repeat(10_000)
        )
        .into_bytes(),
        b"From: a@entidad.example\r\nMessage-ID: <a b\"c/../..\\d@x>\r\n\r\nx\r\n".to_vec(),
        // Saltos de línea solo LF, CR suelto, bytes de 8 bits en las cabeceras.
        b"From: a@entidad.example\nSubject: solo lf\nMessage-ID: <lf@entidad.example>\n\nhola\n".to_vec(),
        b"From: a@entidad.example\rSubject: cr\rMessage-ID: <cr@entidad.example>\r\rhola\r".to_vec(),
        b"From: Jos\xe9 <jose@entidad.example>\r\nSubject: Acci\xf3n\r\nMessage-ID: <latin1@entidad.example>\r\n\r\nPeti\xf3n\r\n".to_vec(),
        // Texto enorme con letras de varios bytes (se corta en la base sin partir una letra).
        format!(
            "From: a@entidad.example\r\nMessage-ID: <enorme@entidad.example>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{}\r\n",
            "ñ😀".repeat(150_000)
        )
        .into_bytes(),
    ];
    // Dos correos distintos sin Message-ID.
    v.push(b"From: a@entidad.example\r\nSubject: sin id 1\r\n\r\nuno\r\n".to_vec());
    v.push(b"From: a@entidad.example\r\nSubject: sin id 2\r\n\r\ndos\r\n".to_vec());
    v
}

#[test]
fn correos_raros_no_revientan_la_lectura() {
    for (i, c) in raros().iter().enumerate() {
        let r = catch_unwind(AssertUnwindSafe(|| leer(c)));
        assert!(r.is_ok(), "leer() se cayó con el correo raro n.º {i}");
    }
}

#[tokio::test]
async fn correos_raros_se_guardan_con_rutas_sanas_para_windows() {
    let lista = raros();
    let esperados = ids_de(&lista).len();
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", None).await;
    let e = b.entorno().await;
    let r = sincronizar(&e, &cuenta, &mut Falso::con(lista), hoy()).await;
    assert!(r.is_ok(), "{r:?}");
    sin_duplicados(&b, esperados).await;
    rutas_sanas(&b).await;
    // Los 16 adjuntos de nombres peligrosos quedaron, cada uno en su propio archivo.
    let (n, distintas): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COUNT(DISTINCT a.ruta) FROM adjuntos a JOIN correos c ON c.id = a.correo_id
         WHERE c.message_id = 'nombres@entidad.example'",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    assert_eq!(n, 16);
    assert_eq!(distintas, 16, "cada adjunto en su archivo");
    // Los nombres largos se cortan sin perder la extensión.
    let largos: Vec<String> = sqlx::query_scalar(
        "SELECT a.nombre FROM adjuntos a JOIN correos c ON c.id = a.correo_id
         WHERE c.message_id IN ('largo-ascii@entidad.example', 'largo-emoji@entidad.example',
                                'largo-puntos@entidad.example')",
    )
    .fetch_all(&b.pool)
    .await
    .unwrap();
    assert_eq!(largos.len(), 3);
    for n in &largos {
        assert!(n.ends_with(".pdf"), "{n}");
    }
    // Ningún nombre (ni en la base ni en el disco) lleva caracteres invisibles o que cambien la dirección.
    let nombres: Vec<(String, String)> = sqlx::query_as("SELECT nombre, ruta FROM adjuntos")
        .fetch_all(&b.pool)
        .await
        .unwrap();
    let invisible = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{ad}');
    for (nombre, ruta) in &nombres {
        assert!(!nombre.chars().any(invisible), "{nombre:?}");
        assert!(!ruta.chars().any(invisible), "{ruta:?}");
    }
    let mut pendientes = vec![b.datos.raiz().to_path_buf()];
    while let Some(dir) = pendientes.pop() {
        for entrada in std::fs::read_dir(dir).unwrap() {
            let entrada = entrada.unwrap();
            let nombre = entrada.file_name().to_string_lossy().into_owned();
            assert!(!nombre.chars().any(invisible), "en el disco: {nombre:?}");
            if entrada.file_type().unwrap().is_dir() {
                pendientes.push(entrada.path());
            }
        }
    }
    let (n,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM adjuntos a JOIN correos c ON c.id = a.correo_id
         WHERE c.message_id = 'invisibles@entidad.example' AND a.nombre IN ('facturafdp.exe', 'x.pdf', 'a.pdf', 'oculto.pdf')",
    )
    .fetch_one(&b.pool)
    .await
    .unwrap();
    assert_eq!(n, 4);
    // El mismo nombre cuatro veces: archivos distintos.
    let nombres: BTreeSet<String> = sqlx::query_scalar(
        "SELECT LOWER(a.nombre) FROM adjuntos a JOIN correos c ON c.id = a.correo_id
         WHERE c.message_id = 'repetido@entidad.example'",
    )
    .fetch_all(&b.pool)
    .await
    .unwrap()
    .into_iter()
    .collect();
    assert_eq!(nombres.len(), 4, "{nombres:?}");
}

// ---------------------------------------------------------------- IMAP que se porta mal

fn inventado(n: usize) -> Vec<u8> {
    format!(
        "From: Persona {n} <p{n}@entidad.example>\r\nTo: obra@propia.example\r\nSubject: Informe {n}\r\n\
         Date: Mon, 14 Dec 2026 09:{:02}:00 -0500\r\nMessage-ID: <fuego-{n}@entidad.example>\r\n\r\nTexto inventado {n}.\r\n",
        n % 60
    )
    .into_bytes()
}

fn config(puerto: u16) -> ImapConfig {
    ImapConfig {
        servidor: "127.0.0.1".into(),
        puerto,
        usuario: "obra@propia.example".into(),
        clave: imap_hostil::CLAVE.into(),
        tls: false,
    }
}

async fn ultimo_uid(b: &Banco, cuenta: &Cuenta, carpeta: CarpetaCorreo) -> Option<i64> {
    cuentas::cursor(&b.pool, &cuenta.id, carpeta)
        .await
        .unwrap()
        .ultimo_uid
}

async fn a_tiempo<T>(f: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(60), f)
        .await
        .expect("se quedó colgado")
}

/// El servidor se cae a mitad de una descarga (en cada forma posible); la siguiente revisión trae justo lo que
/// faltaba: ni uno menos, ni uno repetido, y el cursor queda en el último UID.
#[tokio::test]
async fn corte_a_mitad_de_la_descarga_no_pierde_ni_duplica() {
    for falla in [
        Falla::Cortar(0),
        Falla::Cortar(10),
        Falla::Cortar(24),
        Falla::Basura(7),
        Falla::LiteralCortado(3),
    ] {
        let correos: Vec<Vec<u8>> = (0..60).map(inventado).collect();
        let estado = imap_hostil::estado_con(correos, vec![]);
        let puerto = imap_hostil::servidor(estado.clone()).await;
        let b = banco().await;
        let cuenta = b.cuenta("obra@propia.example", "imap", None).await;
        let e = b.entorno().await;
        // Se corta en el segundo lote (el primero sale bien).
        estado.lock().unwrap().falla_tras = 1;
        estado.lock().unwrap().falla = Some(falla);
        let r = a_tiempo(sincronizar(
            &e,
            &cuenta,
            &mut ImapBuzon::nuevo(config(puerto)),
            hoy(),
        ))
        .await;
        // Desde 4.4b (punto 4), tras el corte se vuelve a conectar y se baja de a uno: todo llega en la misma
        // revisión, sin perder ni repetir.
        assert_eq!(r.unwrap().nuevos, 60, "{falla:?}");
        let guardados = b.contar("SELECT COUNT(*) FROM correos").await;
        let r = a_tiempo(sincronizar(
            &e,
            &cuenta,
            &mut ImapBuzon::nuevo(config(puerto)),
            hoy(),
        ))
        .await
        .unwrap();
        assert_eq!(r.nuevos as i64, 60 - guardados, "{falla:?}");
        sin_duplicados(&b, 60).await;
        assert_eq!(
            ultimo_uid(&b, &cuenta, CarpetaCorreo::Recibidos).await,
            Some(69)
        );
    }
}

/// Un correo que nunca baja no deja la cuenta parada (4.4b, punto 4): se prueba de a uno, el que falla dos veces se
/// deja pasar y se anota, y el resto llega.
/// Un servidor que deja entrar pero no deja bajar nada (Gmail «Temporary System Error», Exchange «authenticated but
/// not connected») es el servidor, no los correos: error, el cursor no se mueve y nada se salta.
#[tokio::test]
async fn un_servidor_que_no_deja_bajar_nada_no_salta_correos() {
    let estado = imap_hostil::estado_con((0..5).map(inventado).collect(), vec![]);
    estado.lock().unwrap().no_descarga = true;
    let puerto = imap_hostil::servidor(estado.clone()).await;
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", None).await;
    let e = b.entorno().await;
    let r = a_tiempo(sincronizar(
        &e,
        &cuenta,
        &mut ImapBuzon::nuevo(config(puerto)),
        hoy(),
    ))
    .await;
    assert!(r.is_err());
    assert_eq!(
        ultimo_uid(&b, &cuenta, CarpetaCorreo::Recibidos).await,
        None
    );
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM auditoria WHERE accion = 'correo_saltado'")
            .await,
        0
    );
    // Cuando el servidor vuelve, baja todo.
    estado.lock().unwrap().no_descarga = false;
    let r = a_tiempo(sincronizar(
        &e,
        &cuenta,
        &mut ImapBuzon::nuevo(config(puerto)),
        hoy(),
    ))
    .await
    .unwrap();
    assert_eq!(r.nuevos, 5);
}

#[tokio::test]
async fn un_correo_que_nunca_baja_no_para_la_cuenta() {
    let estado = imap_hostil::estado_con((0..30).map(inventado).collect(), vec![inventado(99)]);
    estado.lock().unwrap().siempre_falla = Some(22);
    let puerto = imap_hostil::servidor(estado.clone()).await;
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", None).await;
    let e = b.entorno().await;
    let r = a_tiempo(sincronizar(
        &e,
        &cuenta,
        &mut ImapBuzon::nuevo(config(puerto)),
        hoy(),
    ))
    .await
    .unwrap();
    assert_eq!(r.nuevos, 30, "29 de Recibidos y el de Enviados");
    assert_eq!(
        ultimo_uid(&b, &cuenta, CarpetaCorreo::Recibidos).await,
        Some(39),
        "el cursor pasó al siguiente"
    );
    let anotados: Vec<String> =
        sqlx::query_scalar("SELECT detalle FROM auditoria WHERE accion = 'correo_saltado'")
            .fetch_all(&b.pool)
            .await
            .unwrap();
    assert_eq!(
        anotados,
        vec!["obra@propia.example recibidos 22".to_string()]
    );
    // La revisión siguiente no lo vuelve a intentar ni falla.
    let r = a_tiempo(sincronizar(
        &e,
        &cuenta,
        &mut ImapBuzon::nuevo(config(puerto)),
        hoy(),
    ))
    .await
    .unwrap();
    assert_eq!(r.nuevos, 0);
    assert_eq!(
        cuentas::saltados(&b.pool, comun::ORG, "obra@propia.example")
            .await
            .unwrap(),
        1
    );
    // «Reintentar» (ya se arregló en el servidor): baja solo el que faltaba y deja de contarse.
    estado.lock().unwrap().siempre_falla = None;
    estado.lock().unwrap().cuerpos = 0;
    cuentas::reintentar_saltados(&b.pool, comun::ORG, &cuenta)
        .await
        .unwrap();
    assert_eq!(
        cuentas::saltados(&b.pool, comun::ORG, "obra@propia.example")
            .await
            .unwrap(),
        0
    );
    let r = a_tiempo(sincronizar(
        &e,
        &cuenta,
        &mut ImapBuzon::nuevo(config(puerto)),
        hoy(),
    ))
    .await
    .unwrap();
    assert_eq!(r.nuevos, 1);
    assert_eq!(estado.lock().unwrap().cuerpos, 1, "solo el que faltaba");
}

#[tokio::test]
async fn otro_uidvalidity_vuelve_a_cuadrar_sin_duplicar() {
    let estado = imap_hostil::estado_con((0..30).map(inventado).collect(), vec![]);
    let puerto = imap_hostil::servidor(estado.clone()).await;
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", None).await;
    let e = b.entorno().await;
    sincronizar(&e, &cuenta, &mut ImapBuzon::nuevo(config(puerto)), hoy())
        .await
        .unwrap();
    // El servidor renumera la carpeta (UID desde 1, uidvalidity 8) y llega uno nuevo.
    {
        let mut s = estado.lock().unwrap();
        let lista: Vec<Vec<u8>> = (0..31).map(inventado).collect();
        let renumerados = lista
            .into_iter()
            .enumerate()
            .map(|(i, c)| (i as u32 + 1, c))
            .collect();
        s.carpetas.insert("INBOX".into(), (8, renumerados));
    }
    estado.lock().unwrap().cuerpos = 0;
    let r = sincronizar(&e, &cuenta, &mut ImapBuzon::nuevo(config(puerto)), hoy())
        .await
        .unwrap();
    // Lo ya guardado se reconoce por su Message-ID y no se vuelve a bajar (4.4b, punto 16): solo baja el nuevo.
    assert_eq!(
        r,
        Resumen {
            nuevos: 1,
            copias: 0,
            ya_estaban: 0
        }
    );
    assert_eq!(estado.lock().unwrap().cuerpos, 1);
    sin_duplicados(&b, 31).await;
    let c = cuentas::cursor(&b.pool, &cuenta.id, CarpetaCorreo::Recibidos)
        .await
        .unwrap();
    assert_eq!((c.uidvalidity, c.ultimo_uid), (Some(8), Some(31)));
}

#[tokio::test]
async fn mismo_correo_en_recibidos_enviados_dos_cuentas_y_con_otro_uid() {
    let a_mi_mismo = inventado(1);
    let estado = imap_hostil::estado_con(
        vec![a_mi_mismo.clone(), inventado(2)],
        vec![a_mi_mismo.clone()],
    );
    let puerto = imap_hostil::servidor(estado.clone()).await;
    let b = banco().await;
    let obra = b.cuenta("obra@propia.example", "imap", None).await;
    let interventoria = b.cuenta("interventoria@propia.example", "imap", None).await;
    let e = b.entorno().await;
    let r = sincronizar(&e, &obra, &mut ImapBuzon::nuevo(config(puerto)), hoy())
        .await
        .unwrap();
    assert_eq!((r.nuevos, r.copias), (2, 1));
    let r = sincronizar(
        &e,
        &interventoria,
        &mut ImapBuzon::nuevo(config(puerto)),
        hoy(),
    )
    .await
    .unwrap();
    assert_eq!((r.nuevos, r.copias), (0, 3));
    // El servidor lo vuelve a entregar con otro UID.
    estado
        .lock()
        .unwrap()
        .carpetas
        .get_mut("INBOX")
        .unwrap()
        .1
        .insert(50, inventado(2));
    let r = sincronizar(&e, &obra, &mut ImapBuzon::nuevo(config(puerto)), hoy())
        .await
        .unwrap();
    assert_eq!((r.nuevos, r.copias, r.ya_estaban), (0, 0, 1));
    sin_duplicados(&b, 2).await;
    assert_eq!(b.contar("SELECT COUNT(*) FROM correo_copias").await, 6);
}

/// Un servidor que no saluda o que no contesta la búsqueda no deja la revisión colgada para siempre.
#[tokio::test]
async fn servidor_que_no_contesta_no_cuelga_la_revision() {
    for mudo_al_buscar in [false, true] {
        let estado = imap_hostil::estado_con(vec![inventado(1)], vec![]);
        {
            let mut s = estado.lock().unwrap();
            s.mudo = !mudo_al_buscar;
            s.mudo_al_buscar = mudo_al_buscar;
        }
        let puerto = imap_hostil::servidor(estado).await;
        let b = banco().await;
        let cuenta = b.cuenta("obra@propia.example", "imap", None).await;
        let e = b.entorno().await;
        let mut buzon = ImapBuzon::nuevo(config(puerto)).con_espera(Duration::from_millis(300));
        let inicio = std::time::Instant::now();
        let r = a_tiempo(sincronizar(&e, &cuenta, &mut buzon, hoy())).await;
        assert!(
            matches!(r, Err(correo::Error::Conexion(_))),
            "mudo_al_buscar={mudo_al_buscar}: {r:?}"
        );
        assert!(inicio.elapsed() < Duration::from_secs(10));
    }
}

// ---------------------------------------------------------------- Microsoft que se porta mal

fn cfg(s: &MockServer) -> GraphConfig {
    GraphConfig {
        client_id: "id-de-prueba".into(),
        inquilino: "organizations".into(),
        url_login: s.uri(),
        url_graph: format!("{}/v1.0", s.uri()),
    }
}

/// Cualquier renovación da el mismo acceso (o el que se pida en orden con `accesos`).
async fn tokens(s: &MockServer, accesos: &[&str]) {
    for (i, a) in accesos.iter().enumerate() {
        let m = Mock::given(method("POST"))
            .and(path("/organizations/oauth2/v2.0/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": a, "refresh_token": "actualizacion-1"
            })));
        if i + 1 < accesos.len() {
            m.up_to_n_times(1).mount(s).await;
        } else {
            m.mount(s).await;
        }
    }
}

async fn originales(s: &MockServer, ids: std::ops::Range<usize>) {
    for n in ids {
        Mock::given(method("GET"))
            .and(path(format!("/v1.0/me/messages/M{n}/$value")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(inventado(n)))
            .mount(s)
            .await;
    }
}

async fn vacias(s: &MockServer) {
    for carpeta in ["sentitems", "archive"] {
        Mock::given(method("GET"))
            .and(path(format!(
                "/v1.0/me/mailFolders/{carpeta}/messages/delta"
            )))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "value": [], "@odata.deltaLink": format!("{}/v1.0/delta-{carpeta}", s.uri())
            })))
            .mount(s)
            .await;
        Mock::given(method("GET"))
            .and(path(format!("/v1.0/delta-{carpeta}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "value": [], "@odata.deltaLink": format!("{}/v1.0/delta-{carpeta}", s.uri())
            })))
            .mount(s)
            .await;
    }
}

fn graph(s: &MockServer) -> GraphBuzon {
    GraphBuzon::nuevo(cfg(s), "actualizacion-1".into(), Box::new(|_| Ok(())))
}

#[tokio::test]
async fn microsoft_pide_esperar_con_retry_after_y_se_sigue_sin_perder() {
    let s = MockServer::start().await;
    tokens(&s, &["acceso"]).await;
    vacias(&s).await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailFolders/inbox/messages/delta"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [{"id": "M1"}, {"id": "M2"}, {"id": "M3"}],
            "@odata.deltaLink": format!("{}/v1.0/delta-inbox", s.uri())
        })))
        .mount(&s)
        .await;
    // El segundo correo: primero «espere 1 segundo», luego sí.
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages/M2/$value"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "1"))
        .up_to_n_times(1)
        .mount(&s)
        .await;
    originales(&s, 1..4).await;
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "microsoft", None).await;
    let e = b.entorno().await;
    let r = a_tiempo(sincronizar(&e, &cuenta, &mut graph(&s), hoy())).await;
    assert_eq!(r.unwrap().nuevos, 3);
    sin_duplicados(&b, 3).await;
}

#[tokio::test]
async fn microsoft_token_vencido_a_mitad_de_paginas_y_borrados() {
    let s = MockServer::start().await;
    tokens(&s, &["acceso-1", "acceso-2"]).await;
    vacias(&s).await;
    let base = format!("{}/v1.0", s.uri());
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailFolders/inbox/messages/delta"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [{"id": "M1"}, {"id": "M2"}],
            "@odata.nextLink": format!("{base}/pagina-2")
        })))
        .mount(&s)
        .await;
    // En la página 2 el token ya venció (401 una vez); trae un borrado y uno repetido.
    Mock::given(method("GET"))
        .and(path("/v1.0/pagina-2"))
        .and(wiremock::matchers::header(
            "authorization",
            "Bearer acceso-1",
        ))
        .respond_with(ResponseTemplate::new(401))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/pagina-2"))
        .and(wiremock::matchers::header(
            "authorization",
            "Bearer acceso-2",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [{"id": "M3"}, {"id": "M9", "@removed": {"reason": "deleted"}}, {"id": "M1"}],
            "@odata.deltaLink": format!("{base}/delta-inbox")
        })))
        .mount(&s)
        .await;
    originales(&s, 1..4).await;
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "microsoft", None).await;
    let e = b.entorno().await;
    let r = a_tiempo(sincronizar(&e, &cuenta, &mut graph(&s), hoy()))
        .await
        .unwrap();
    assert_eq!((r.nuevos, r.ya_estaban), (3, 1));
    sin_duplicados(&b, 3).await;
}

#[tokio::test]
async fn microsoft_enlace_vencido_vuelve_a_leer_sin_duplicar() {
    let s = MockServer::start().await;
    tokens(&s, &["acceso"]).await;
    vacias(&s).await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailFolders/inbox/messages/delta"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [{"id": "M1"}, {"id": "M2"}],
            "@odata.deltaLink": format!("{}/v1.0/delta-vencido", s.uri())
        })))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/delta-vencido"))
        .respond_with(ResponseTemplate::new(410))
        .mount(&s)
        .await;
    originales(&s, 1..3).await;
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "microsoft", None).await;
    let e = b.entorno().await;
    for _ in 0..3 {
        a_tiempo(sincronizar(&e, &cuenta, &mut graph(&s), hoy()))
            .await
            .unwrap();
    }
    sin_duplicados(&b, 2).await;
}

/// Un servidor que siempre dice «hay otra página» con el mismo enlace no deja la revisión dando vueltas.
#[tokio::test]
async fn microsoft_pagina_que_se_repite_no_da_vueltas_para_siempre() {
    let s = MockServer::start().await;
    tokens(&s, &["acceso"]).await;
    vacias(&s).await;
    let base = format!("{}/v1.0", s.uri());
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailFolders/inbox/messages/delta"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [{"id": "M1"}], "@odata.nextLink": format!("{base}/otra-vez")
        })))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/otra-vez"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "value": [], "@odata.nextLink": format!("{base}/otra-vez")
        })))
        .mount(&s)
        .await;
    originales(&s, 1..2).await;
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "microsoft", None).await;
    let e = b.entorno().await;
    let r = a_tiempo(sincronizar(&e, &cuenta, &mut graph(&s), hoy())).await;
    assert!(r.is_ok(), "{r:?}");
    sin_duplicados(&b, 1).await;
}

// ---------------------------------------------------------------- Clasificación y plazos

#[test]
fn plazos_en_fin_de_ano_festivos_y_asuntos_raros() {
    use correo::clasificar::{Contexto, clasificar};
    use nucleo::dias_habiles::Calendario;
    let cal = Calendario::colombia(2026..=2027);
    let p1 = nucleo::config::Correo::default().palabras_p1;
    let p2 = nucleo::config::Correo::default().palabras_p2;
    let contratos = vec![nucleo::contratos::Contrato {
        id: "id-c001".into(),
        codigo: "C001".into(),
        nombre: "Vía".into(),
        lado: "obra".into(),
    }];
    let ctx = Contexto {
        cuenta_direccion: "obra@propia.example",
        cuenta_contrato: None,
        contratos: &contratos,
        reglas: &[],
        directorio: &Default::default(),
        palabras_p1: &p1,
        palabras_p2: &p2,
        calendario: &cal,
    };
    let con = |fecha: &str, asunto: &str| {
        let crudo = format!(
            "From: a@entidad.example\r\nTo: obra@propia.example\r\nSubject: {asunto}\r\nDate: {fecha}\r\n\
             Message-ID: <p@entidad.example>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nx\r\n"
        );
        clasificar(&leer(crudo.as_bytes()), CarpetaCorreo::Recibidos, &ctx)
    };
    let vence = |fecha: &str, asunto: &str| con(fecha, asunto).plazo.map(|p| p.vence.to_string());
    // Nochebuena: Navidad y el fin de semana no cuentan.
    assert_eq!(
        vence("Thu, 24 Dec 2026 10:00:00 -0500", "3 días hábiles").as_deref(),
        Some("2026-12-30")
    );
    // 31 de diciembre a las 11 p. m. de Colombia (ya es 1 de enero en UTC): cuenta desde el 31.
    assert_eq!(
        vence("Thu, 31 Dec 2026 23:30:00 -0500", "3 días hábiles").as_deref(),
        Some("2027-01-06")
    );
    // Un plazo que se sale de los años con festivos no inventa una fecha.
    assert_eq!(
        vence("Thu, 30 Dec 2027 10:00:00 -0500", "10 días hábiles"),
        None
    );
    assert_eq!(
        vence("Thu, 01 Jan 1970 00:00:00 +0000", "3 días hábiles"),
        None
    );
    // Fecha absurda en el futuro: el plazo en días calendario se calcula sin reventar.
    assert!(vence("Fri, 31 Dec 9999 10:00:00 +0000", "3 días hábiles").is_none());
    assert_eq!(
        vence("Mon, 14 Dec 2026 10:00:00 -0500", "999 días hábiles"),
        None
    );
    assert_eq!(
        vence("Mon, 14 Dec 2026 10:00:00 -0500", "0 días hábiles"),
        None
    );
    // «1005 días hábiles» no es un plazo de 5 días.
    assert_ne!(
        con(
            "Mon, 14 Dec 2026 10:00:00 -0500",
            "Radicado 1005 días hábiles"
        )
        .plazo
        .map(|p| p.dias),
        Some(5)
    );
    for asunto in [
        "",
        " ",
        "Re: RV: FW: Re: Re:",
        "C001C001 C001-C001 (C001)",
        "🚧🚧🚧",
        "İSTANBUL ǅ ß ﬁ",
        "\u{202e}C001",
        &"requerimiento ".repeat(5000),
        "(5) (5) (5) días días hábiles hábiles",
        "derecho de petición consulta copia ley 1755",
    ] {
        let r = catch_unwind(AssertUnwindSafe(|| {
            con("Mon, 14 Dec 2026 10:00:00 -0500", asunto)
        }));
        assert!(r.is_ok(), "clasificar se cayó con el asunto {asunto:?}");
    }
}

// ---------------------------------------------------------------- La app escribe mientras se guarda

/// La pantalla marca hechos y pone contratos mientras una revisión guarda cientos de correos: ninguna de las
/// dos se cae con «base de datos ocupada».
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn la_app_escribe_mientras_la_revision_guarda() {
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", None).await;
    let e = b.entorno().await;
    sincronizar(
        &e,
        &cuenta,
        &mut Falso::con((0..20).map(inventado).collect()),
        hoy(),
    )
    .await
    .unwrap();
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM correos")
        .fetch_all(&b.pool)
        .await
        .unwrap();
    let contrato = nucleo::contratos::por_codigo(&b.pool, ORG, "C001")
        .await
        .unwrap()
        .unwrap();
    let pool = b.pool.clone();
    let pantalla = tokio::spawn(async move {
        for vuelta in 0..60 {
            for id in &ids {
                correo::pendientes::marcar_hecho(&pool, ORG, id, vuelta % 2 == 0).await?;
            }
            correo::pendientes::poner_contrato(
                &pool,
                ORG,
                correo::pendientes::Cuales::Remitente(&format!("p{vuelta}@entidad.example")),
                Some(&contrato),
                "lo puso la persona",
                true,
            )
            .await?;
            correo::pendientes::poner_contrato(
                &pool,
                ORG,
                correo::pendientes::Cuales::Correo(&ids[vuelta % ids.len()]),
                None,
                "",
                false,
            )
            .await?;
        }
        Ok::<_, correo::Error>(())
    });
    // El buzón falso cuenta por posición: la lista sigue desde el principio (los 20 primeros ya están).
    let lista: Vec<Vec<u8>> = (0..400).map(inventado).collect();
    let revision = sincronizar(&e, &cuenta, &mut Falso::con(lista), hoy()).await;
    assert!(revision.is_ok(), "{revision:?}");
    let pantalla = pantalla.await.unwrap();
    assert!(pantalla.is_ok(), "{pantalla:?}");
    sin_duplicados(&b, 400).await;
}

/// Dos revisiones de la misma cuenta a la vez (el servicio no lo hace, pero el comando de consola y la app
/// podrían): terminan las dos sin duplicar.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dos_revisiones_de_la_misma_cuenta_a_la_vez() {
    let estado = imap_hostil::estado_con(
        (0..120).map(inventado).collect(),
        (120..150).map(inventado).collect(),
    );
    let puerto = imap_hostil::servidor(estado).await;
    let b = banco().await;
    let cuenta = b.cuenta("obra@propia.example", "imap", None).await;
    let e = b.entorno().await;
    let mut uno = ImapBuzon::nuevo(config(puerto));
    let mut dos = ImapBuzon::nuevo(config(puerto));
    let (r1, r2) = a_tiempo(async {
        tokio::join!(
            sincronizar(&e, &cuenta, &mut uno, hoy()),
            sincronizar(&e, &cuenta, &mut dos, hoy())
        )
    })
    .await;
    assert!(r1.is_ok() && r2.is_ok(), "{r1:?} {r2:?}");
    sin_duplicados(&b, 150).await;
    assert_eq!(
        ultimo_uid(&b, &cuenta, CarpetaCorreo::Recibidos).await,
        Some(129)
    );
}
