//! Versión 3.7: el correo con formato (08-decisiones n.º 458-461).
//!
//! El HTML se guarda tal como llegó (`correos.html`) y se limpia cada vez que se muestra, con `ammonia`: sin scripts,
//! sin formularios, sin marcos ni nada que se ejecute. La pantalla lo pone en un marco aislado (iframe con `sandbox`
//! y su propia CSP), y los enlaces se abren con el «abrir» de siempre, nunca dentro del marco.
//!
//! - Las imágenes de dentro del correo (`cid:`) salen del adjunto guardado, como `data:`.
//! - Las de afuera (http/https) vienen **bloqueadas**: sirven para saber cuándo y desde dónde se abrió el correo. Con
//!   «Mostrar imágenes» (de este remitente, que se recuerda, o solo esta vez) las baja BuildDesk, no la ventana, y
//!   también van como `data:`: la ventana nunca se conecta a nada de afuera.
//! - Un correo sin HTML (los de antes de esta versión) se ve como siempre, en texto.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use base64::Engine;
use serde::Serialize;

use super::{Datos, R};

fn texto(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

/// Imágenes de afuera que se bajan de un correo como mucho, y su tamaño máximo.
const MAX_REMOTAS: usize = 40;
const MAX_IMAGEN: usize = 5 * 1024 * 1024;
/// Las de dentro (`cid:`): tamaño máximo de cada una.
const MAX_INTERNA: u64 = 10 * 1024 * 1024;

/// Lo que recibe la pantalla para mostrar un correo con formato.
#[derive(Debug, Serialize, PartialEq)]
pub struct CorreoHtml {
    /// El HTML ya limpio, listo para el marco; vacío si el correo no trae HTML (se ve el texto, como siempre).
    pub html: Option<String>,
    /// Cuántas imágenes de afuera quedaron bloqueadas.
    pub bloqueadas: usize,
    /// El remitente ya tiene permitidas las imágenes de afuera.
    pub permitido: bool,
    /// El remitente (para el botón «Mostrar imágenes de este remitente»).
    pub remitente: Option<String>,
    /// Los adjuntos (su ruta) que ya se ven dentro del correo: la pantalla no los repite abajo.
    pub dentro: Vec<String>,
}

/// Para que el filtro de atributos sirva con el texto de cualquier atributo (lo pide `ammonia`).
fn con_vida<F>(f: F) -> F
where
    F: for<'v> Fn(&str, &str, &'v str) -> Option<Cow<'v, str>> + Send + Sync + 'static,
{
    f
}

/// Limpia el HTML de un correo. `internas`: Content-ID → imagen `data:`. `remotas`: dirección → imagen `data:` (las
/// que se bajaron porque el usuario las permitió); `None`: bloqueadas. Devuelve el HTML limpio, las direcciones de
/// afuera que traía (bloqueadas o no) y los Content-ID que usó.
pub fn limpiar(
    html: &str,
    internas: &HashMap<String, String>,
    remotas: Option<&HashMap<String, String>>,
) -> (String, Vec<String>, BTreeSet<String>) {
    let afuera: Arc<Mutex<Vec<String>>> = Arc::default();
    let usadas: Arc<Mutex<BTreeSet<String>>> = Arc::default();
    let (internas, remotas) = (internas.clone(), remotas.cloned());
    let (a, u) = (afuera.clone(), usadas.clone());
    let filtro = con_vida(move |elemento: &str, atributo: &str, valor: &str| {
        let v = valor.trim();
        let minus = v.to_ascii_lowercase();
        match (elemento, atributo) {
            ("img", "src") => {
                if let Some(cid) = v.get(4..).filter(|_| minus.starts_with("cid:")) {
                    let cid = cid.trim_start_matches('<').trim_end_matches('>');
                    let url = internas.get(cid)?;
                    u.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(cid.to_string());
                    Some(Cow::Owned(url.clone()))
                } else if minus.starts_with("http://") || minus.starts_with("https://") {
                    a.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(v.to_string());
                    remotas.as_ref()?.get(v).map(|d| Cow::Owned(d.clone()))
                } else if minus.starts_with("data:image/") {
                    Some(Cow::Borrowed(valor))
                } else {
                    None
                }
            }
            // `srcset` traería otras imágenes de afuera.
            (_, "srcset") => None,
            ("a", "href") => (minus.starts_with("https://")
                || minus.starts_with("http://")
                || minus.starts_with("mailto:"))
            .then_some(Cow::Borrowed(valor)),
            _ => Some(Cow::Borrowed(valor)),
        }
    });
    let mut b = ammonia::Builder::default();
    b.add_tags(&[
        "style", "font", "center", "table", "thead", "tbody", "tfoot", "tr", "td", "th", "caption",
        "colgroup", "col",
    ])
    .rm_clean_content_tags(&["style"])
    .add_generic_attributes(&[
        "style", "class", "align", "valign", "width", "height", "bgcolor", "color", "border", "dir",
    ])
    .add_tag_attributes("font", &["face", "size", "color"])
    .add_tag_attributes(
        "table",
        &["cellpadding", "cellspacing", "border", "width", "bgcolor"],
    )
    .add_tag_attributes("td", &["colspan", "rowspan", "nowrap"])
    .add_tag_attributes("th", &["colspan", "rowspan", "nowrap"])
    .add_tag_attributes("img", &["src", "alt", "width", "height"])
    .url_schemes(["http", "https", "mailto", "cid", "data"].into())
    .url_relative(ammonia::UrlRelative::Deny)
    .link_rel(Some("noopener noreferrer"))
    .attribute_filter(filtro);
    let limpio = b.clean(html).to_string();
    let afuera = std::mem::take(&mut *afuera.lock().unwrap_or_else(|e| e.into_inner()));
    let usadas = std::mem::take(&mut *usadas.lock().unwrap_or_else(|e| e.into_inner()));
    (limpio, afuera, usadas)
}

/// El correo con formato, listo para el marco. `esta_vez`: mostrar las imágenes de afuera solo esta vez.
pub async fn correo_html(d: &Datos, id: &str, esta_vez: bool) -> R<CorreoHtml> {
    let fila: Option<(Option<String>, Option<String>)> =
        sqlx::query_as("SELECT html, remitente FROM correos WHERE organizacion_id = ? AND id = ?")
            .bind(d.org())
            .bind(id)
            .fetch_optional(&d.pool)
            .await
            .map_err(texto)?;
    let (html, remitente) = fila.ok_or("ese correo ya no está")?;
    let remitente = remitente.map(|r| r.trim().to_lowercase());
    let permitido = match &remitente {
        Some(r) => sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM correo_imagenes_permitidas WHERE organizacion_id = ? AND remitente = ?)",
        )
        .bind(d.org())
        .bind(r)
        .fetch_one(&d.pool)
        .await
        .map_err(texto)?,
        None => false,
    };
    let Some(html) = html.filter(|h| !h.trim().is_empty()) else {
        return Ok(CorreoHtml {
            html: None,
            bloqueadas: 0,
            permitido,
            remitente,
            dentro: Vec::new(),
        });
    };
    // Las imágenes de dentro del correo: sus adjuntos con Content-ID.
    let adjuntos: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT content_id, ruta, tipo FROM adjuntos
         WHERE organizacion_id = ? AND correo_id = ? AND content_id IS NOT NULL",
    )
    .bind(d.org())
    .bind(id)
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    let mut internas = HashMap::new();
    let mut rutas = HashMap::new();
    for (cid, ruta, tipo) in adjuntos {
        let Some(tipo) = tipo.filter(|t| t.starts_with("image/")) else {
            continue;
        };
        let Ok(archivo) = super::archivo(d, &ruta) else {
            continue;
        };
        if std::fs::metadata(&archivo).map_or(true, |m| m.len() > MAX_INTERNA) {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&archivo) {
            internas.insert(cid.clone(), data_url(&tipo, &bytes));
            rutas.insert(cid, ruta);
        }
    }
    let (mut limpio, afuera, usadas) = limpiar(&html, &internas, None);
    let mut bloqueadas = afuera.len();
    if (permitido || esta_vez) && !afuera.is_empty() {
        let bajadas = bajar_imagenes(&afuera).await;
        let (otra, _, _) = limpiar(&html, &internas, Some(&bajadas));
        limpio = otra;
        bloqueadas = 0;
    }
    Ok(CorreoHtml {
        html: Some(limpio),
        bloqueadas,
        permitido,
        remitente,
        dentro: usadas
            .into_iter()
            .filter_map(|c| rutas.remove(&c))
            .collect(),
    })
}

fn data_url(tipo: &str, bytes: &[u8]) -> String {
    format!(
        "data:{tipo};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

/// Versión 3.7 (n.º 472): el nombre del servidor de una imagen se busca aquí y solo se usa si apunta a internet. Un
/// nombre de internet que lleva a la red de la casa o de la obra (o a este PC) no se pide.
struct SoloInternet;

impl reqwest::dns::Resolve for SoloInternet {
    fn resolve(&self, nombre: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let n = nombre.as_str().to_string();
        Box::pin(async move {
            let todas = tokio::task::spawn_blocking(move || {
                std::net::ToSocketAddrs::to_socket_addrs(&(n.as_str(), 0))
                    .map(|i| i.collect::<Vec<_>>())
            })
            .await??;
            let buenas: Vec<std::net::SocketAddr> =
                todas.into_iter().filter(|a| ip_publica(a.ip())).collect();
            if buenas.is_empty() {
                return Err("el servidor de la imagen no está en internet".into());
            }
            Ok(Box::new(buenas.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// Una dirección de internet: ni este PC, ni la red de la casa o de la obra, ni las reservadas.
fn ip_publica(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v) => {
            let o = v.octets();
            !(v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_broadcast()
                || v.is_documentation()
                || v.is_multicast()
                || o[0] == 0
                || (o[0] == 100 && (64..128).contains(&o[1]))
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
                || o[0] >= 240)
        }
        std::net::IpAddr::V6(v) => {
            if let Some(v4) = v.to_ipv4_mapped() {
                return ip_publica(v4.into());
            }
            let s = v.segments();
            !(v.is_loopback()
                || v.is_unspecified()
                || v.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || (s[0] == 0x2001 && s[1] == 0x0db8))
        }
    }
}

/// N.º 472: una redirección se sigue solo hacia otra imagen de internet (nunca de https a http, ni a la red local),
/// y 5 como mucho.
fn seguir_redireccion(destino: &reqwest::Url, anteriores: usize) -> bool {
    anteriores < 5 && de_internet(destino.as_str())
}

/// N.º 472: lee la respuesta por pedazos y la deja si no pasa de `max` (sin `Content-Length` se leía toda a memoria).
async fn leer_hasta(mut r: reqwest::Response, max: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    while let Some(pedazo) = r.chunk().await.ok()? {
        if bytes.len() + pedazo.len() > max {
            return None;
        }
        bytes.extend_from_slice(&pedazo);
    }
    Some(bytes)
}

/// Baja las imágenes de afuera que el usuario permitió (solo imágenes, cada una de hasta 5 MB, 40 como mucho). Una
/// que no se puede bajar se queda sin mostrar.
async fn bajar_imagenes(direcciones: &[String]) -> HashMap<String, String> {
    let mut bajadas = HashMap::new();
    let Ok(cliente) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::custom(|intento| {
            if seguir_redireccion(intento.url(), intento.previous().len()) {
                intento.follow()
            } else {
                intento.stop()
            }
        }))
        .dns_resolver(SoloInternet)
        .build()
    else {
        return bajadas;
    };
    let unicas: BTreeSet<&String> = direcciones.iter().collect();
    for url in unicas.into_iter().take(MAX_REMOTAS) {
        if !de_internet(url) {
            continue;
        }
        let Ok(r) = cliente.get(url.as_str()).send().await else {
            continue;
        };
        let tipo = r
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|t| {
                t.split(';')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_lowercase()
            })
            .unwrap_or_default();
        // Nada que no sea imagen (ni un SVG, que puede traer código).
        if !r.status().is_success() || !tipo.starts_with("image/") || tipo.contains("svg") {
            continue;
        }
        if r.content_length().is_some_and(|n| n as usize > MAX_IMAGEN) {
            continue;
        }
        if let Some(bytes) = leer_hasta(r, MAX_IMAGEN).await {
            bajadas.insert(url.clone(), data_url(&tipo, &bytes));
        }
    }
    bajadas
}

/// Solo imágenes de internet: `https` y un nombre de servidor (nunca una dirección IP ni este PC), para que un correo
/// no haga que BuildDesk le pida algo a un equipo de la red de la obra o de la casa.
fn de_internet(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else {
        return false;
    };
    let Some(servidor) = u.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    u.scheme() == "https"
        && servidor.contains('.')
        && !servidor.starts_with('[')
        && servidor.parse::<std::net::IpAddr>().is_err()
        && !servidor.ends_with(".localhost")
        && !servidor.ends_with(".local")
}

/// «Mostrar imágenes de este remitente» (o dejar de): se recuerda por dirección.
pub async fn permitir_imagenes(d: &Datos, remitente: &str, si: bool) -> R<()> {
    let r = remitente.trim().to_lowercase();
    if r.is_empty() {
        return Err("ese correo no dice quién lo envió".into());
    }
    let consulta = if si {
        sqlx::query(
            "INSERT OR IGNORE INTO correo_imagenes_permitidas (organizacion_id, remitente, desde) VALUES (?, ?, ?)",
        )
        .bind(d.org())
        .bind(&r)
        .bind(nucleo::base::ahora())
    } else {
        sqlx::query(
            "DELETE FROM correo_imagenes_permitidas WHERE organizacion_id = ? AND remitente = ?",
        )
        .bind(d.org())
        .bind(&r)
    };
    consulta.execute(&d.pool).await.map_err(texto)?;
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    /// Un correo inventado con HTML, una imagen de dentro (cid) y una de afuera.
    const CON_FORMATO: &[u8] = b"From: Ana Prueba <ana@entidad.example>\r\n\
To: obra@contratista.example\r\n\
Subject: Informe con fotos\r\n\
Date: Mon, 14 Dec 2026 09:30:00 -0500\r\n\
Message-ID: <html1@entidad.example>\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/related; boundary=\"B1\"\r\n\
\r\n\
--B1\r\n\
Content-Type: multipart/alternative; boundary=\"B2\"\r\n\
\r\n\
--B2\r\n\
Content-Type: text/plain; charset=utf-8\r\n\
\r\n\
Avance de obra.\r\n\
--B2\r\n\
Content-Type: text/html; charset=utf-8\r\n\
\r\n\
<html><head><style>p{color:#123}</style><script>alert(1)</script></head><body>\
<p style=\"font-weight:bold\" onclick=\"robar()\">Avance de <b>obra</b></p>\
<img src=\"cid:foto1@entidad.example\" alt=\"frente\">\
<img src=\"https://rastreo.example/pixel.gif\" alt=\"\">\
<a href=\"https://entidad.example/acta\">Acta</a> <a href=\"javascript:robar()\">malo</a>\
<form action=\"https://x.example\"><input name=\"clave\"></form><iframe src=\"https://x.example\"></iframe>\
</body></html>\r\n\
--B2--\r\n\
--B1\r\n\
Content-Type: image/png\r\n\
Content-ID: <foto1@entidad.example>\r\n\
Content-Transfer-Encoding: base64\r\n\
\r\n\
iVBORw0KGgo=\r\n\
--B1--\r\n";

    async fn datos(tmp: &::pruebas::Temporal) -> Datos {
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let config = Config::de_fabrica();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        Datos {
            carpeta,
            config,
            pool,
        }
    }

    #[test]
    fn solo_se_sigue_y_se_pide_lo_de_internet() {
        let u = |s: &str| reqwest::Url::parse(s).unwrap();
        assert!(seguir_redireccion(&u("https://cdn.example.com/a.png"), 0));
        assert!(!seguir_redireccion(&u("http://cdn.example.com/a.png"), 0));
        assert!(!seguir_redireccion(&u("https://192.168.1.1/a.png"), 0));
        assert!(!seguir_redireccion(&u("https://cdn.example.com/a.png"), 5));
        for no in [
            "127.0.0.1",
            "10.0.0.5",
            "172.16.3.4",
            "192.168.0.10",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:192.168.1.1",
        ] {
            assert!(!ip_publica(no.parse().unwrap()), "{no}");
        }
        for si in ["93.184.216.34", "8.8.8.8", "2606:4700::1111"] {
            assert!(ip_publica(si.parse().unwrap()), "{si}");
        }
    }

    /// N.º 472: una imagen sin tamaño anunciado que pasa del máximo se corta al leerla (no se lee toda a memoria).
    #[tokio::test]
    async fn una_imagen_sin_tamano_se_corta_al_pasar_el_maximo() {
        use std::io::{Read, Write};
        let escucha = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dir = escucha.local_addr().unwrap();
        let servidor = std::thread::spawn(move || {
            for cuanto in [2_000usize, 200_000] {
                let (mut s, _) = escucha.accept().unwrap();
                let mut b = [0u8; 2048];
                let _ = s.read(&mut b);
                let _ = s.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nConnection: close\r\n\r\n",
                );
                let _ = s.write_all(&vec![7u8; cuanto]);
            }
        });
        let c = reqwest::Client::new();
        let pedir = || c.get(format!("http://{dir}/x.png")).send();
        assert_eq!(
            leer_hasta(pedir().await.unwrap(), 10_000)
                .await
                .unwrap()
                .len(),
            2_000
        );
        assert!(leer_hasta(pedir().await.unwrap(), 10_000).await.is_none());
        servidor.join().unwrap();
    }

    #[test]
    fn solo_se_piden_imagenes_de_internet() {
        assert!(de_internet("https://imagenes.example/firma.png"));
        for malo in [
            "http://imagenes.example/a.png",
            "https://192.168.1.10/a.png",
            "https://[::1]/a.png",
            "https://localhost/a.png",
            "https://router.local/a.png",
            "https://intranet/a.png",
            "file:///C:/a.png",
        ] {
            assert!(!de_internet(malo), "{malo}");
        }
    }

    #[test]
    fn lee_el_html_y_la_imagen_de_dentro() {
        let l = correo::lectura::leer(CON_FORMATO);
        let html = l.html.as_deref().unwrap();
        assert!(html.contains("cid:foto1@entidad.example"), "{html}");
        assert!(l.texto.contains("Avance de obra"));
        let foto = l
            .adjuntos
            .iter()
            .find(|a| a.content_id.as_deref() == Some("foto1@entidad.example"))
            .expect("la imagen de dentro queda como adjunto con su Content-ID");
        assert_eq!(foto.tipo.as_deref(), Some("image/png"));
        assert_eq!(foto.contenido, b"\x89PNG\r\n\x1a\n");
        // Un correo de solo texto no trae HTML.
        let simple = correo::lectura::leer(b"From: a@b.example\r\nSubject: s\r\n\r\nhola\r\n");
        assert_eq!(simple.html, None);
    }

    #[test]
    fn lo_limpio_no_tiene_scripts_y_lo_de_afuera_queda_bloqueado() {
        let l = correo::lectura::leer(CON_FORMATO);
        let internas = HashMap::from([(
            "foto1@entidad.example".to_string(),
            "data:image/png;base64,AAAA".to_string(),
        )]);
        let (limpio, afuera, usadas) = limpiar(l.html.as_deref().unwrap(), &internas, None);
        let minus = limpio.to_lowercase();
        for malo in [
            "<script",
            "alert(",
            "onclick",
            "javascript:",
            "<form",
            "<input",
            "<iframe",
            "rastreo.example",
        ] {
            assert!(!minus.contains(malo), "quedó {malo}: {limpio}");
        }
        assert!(limpio.contains("<b>obra</b>") && limpio.contains("font-weight:bold"));
        assert!(limpio.contains("p{color:#123}"), "el estilo se queda");
        assert!(
            limpio.contains("src=\"data:image/png;base64,AAAA\""),
            "{limpio}"
        );
        assert!(limpio.contains("href=\"https://entidad.example/acta\""));
        assert_eq!(afuera, ["https://rastreo.example/pixel.gif"]);
        assert_eq!(
            usadas.into_iter().collect::<Vec<_>>(),
            ["foto1@entidad.example"]
        );
        // Permitida: sale la imagen que bajó BuildDesk, nunca la dirección de afuera.
        let bajadas = HashMap::from([(
            "https://rastreo.example/pixel.gif".to_string(),
            "data:image/gif;base64,R0lG".to_string(),
        )]);
        let (limpio, _, _) = limpiar(l.html.as_deref().unwrap(), &internas, Some(&bajadas));
        assert!(limpio.contains("data:image/gif;base64,R0lG"));
        assert!(!limpio.contains("rastreo.example"));
    }

    #[tokio::test]
    async fn el_correo_guardado_se_muestra_con_su_imagen_y_la_de_afuera_bloqueada() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let l = correo::lectura::leer(CON_FORMATO);
        d.carpeta
            .escribir("adjuntos/x/foto.png", &l.adjuntos[0].contenido)
            .unwrap();
        for sql in [
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
             VALUES ('cu', ?1, 'obra@contratista.example', 'imap', 'c', '2026-12-14')",
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha, texto,
                 ruta_eml, creado, html)
             VALUES ('co', ?1, 'cu', 'm', 'recibidos', 'Ana@Entidad.example', 'Informe', '2026-12-14', 'Avance',
                 'x.eml', '2026-12-14', ?2)",
            "INSERT INTO adjuntos (id, organizacion_id, correo_id, nombre, tamano, tipo, ruta, huella, content_id)
             VALUES ('a1', ?1, 'co', 'foto.png', 8, 'image/png', 'adjuntos/x/foto.png', 'h', 'foto1@entidad.example')",
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha, texto,
                 ruta_eml, creado)
             VALUES ('viejo', ?1, 'cu', 'm2', 'recibidos', 'ana@entidad.example', 'Viejo', '2026-12-14', 'Hola',
                 'y.eml', '2026-12-14')",
        ] {
            sqlx::query(sql)
                .bind(d.org())
                .bind(l.html.as_deref())
                .execute(&d.pool)
                .await
                .unwrap();
        }
        let c = correo_html(&d, "co", false).await.unwrap();
        let html = c.html.unwrap();
        assert!(
            html.contains("data:image/png;base64,iVBORw0KGgo="),
            "{html}"
        );
        assert!(!html.contains("rastreo.example"));
        assert_eq!((c.bloqueadas, c.permitido), (1, false));
        assert_eq!(c.remitente.as_deref(), Some("ana@entidad.example"));
        assert_eq!(c.dentro, ["adjuntos/x/foto.png"]);
        // Un correo de antes (sin HTML) se ve como siempre.
        assert_eq!(correo_html(&d, "viejo", false).await.unwrap().html, None);
        // «Mostrar imágenes de este remitente» se recuerda (sin red en la prueba: la imagen no baja, pero ya no
        // cuenta como bloqueada).
        permitir_imagenes(&d, "ANA@entidad.example", true)
            .await
            .unwrap();
        assert!(correo_html(&d, "viejo", false).await.unwrap().permitido);
        permitir_imagenes(&d, "ana@entidad.example", false)
            .await
            .unwrap();
        assert!(!correo_html(&d, "co", false).await.unwrap().permitido);
    }
}
