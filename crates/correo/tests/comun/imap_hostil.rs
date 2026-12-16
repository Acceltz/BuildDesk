//! Servidor IMAP de mentira que se porta mal a propósito (pruebas de fuego): corta la conexión a mitad de una
//! descarga, manda basura, deja un literal a medias o no contesta nunca. Solo en 127.0.0.1 y con correos inventados.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

pub const CLAVE: &str = "clave-de-prueba";

/// Qué hace mal el servidor en el próximo `UID FETCH` (se gasta al usarse: el siguiente intento sale bien).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Falla {
    /// Manda `n` correos completos y cierra la conexión sin la respuesta final.
    Cortar(usize),
    /// Manda `n` correos y después una línea que no es IMAP.
    Basura(usize),
    /// Manda `n` correos y anuncia otro, pero cierra a mitad del correo.
    LiteralCortado(usize),
}

#[derive(Default)]
pub struct Estado {
    /// carpeta → (uidvalidity, uid → correo)
    pub carpetas: BTreeMap<String, (u32, BTreeMap<u32, Vec<u8>>)>,
    pub falla: Option<Falla>,
    /// Cuántos `UID FETCH` salen bien antes de la falla.
    pub falla_tras: usize,
    /// Acepta la conexión y nunca saluda.
    pub mudo: bool,
    /// Saluda y deja entrar, pero nunca contesta la búsqueda.
    pub mudo_al_buscar: bool,
    /// Cuántos `UID FETCH` de correos completos llegaron.
    pub descargas: usize,
    /// Cuántos correos completos mandó.
    pub cuerpos: usize,
    /// Un correo que nunca baja: al pedirlo, se corta la conexión (uno de 30 MB por 4G, uno dañado).
    pub siempre_falla: Option<u32>,
    /// Deja entrar pero contesta NO a toda descarga (Gmail «Temporary System Error»).
    pub no_descarga: bool,
}

pub type Compartido = Arc<Mutex<Estado>>;

/// INBOX y Enviados (uidvalidity 7) con los correos dados, UID 10, 11, …
pub fn estado_con(recibidos: Vec<Vec<u8>>, enviados: Vec<Vec<u8>>) -> Compartido {
    let carpeta = |lista: Vec<Vec<u8>>| {
        (
            7,
            lista
                .into_iter()
                .enumerate()
                .map(|(i, c)| (i as u32 + 10, c))
                .collect::<BTreeMap<_, _>>(),
        )
    };
    let mut e = Estado::default();
    e.carpetas.insert("INBOX".into(), carpeta(recibidos));
    e.carpetas.insert("Enviados".into(), carpeta(enviados));
    Arc::new(Mutex::new(e))
}

pub async fn servidor(estado: Compartido) -> u16 {
    let escucha = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let puerto = escucha.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((conexion, _)) = escucha.accept().await else {
                return;
            };
            let estado = estado.clone();
            tokio::spawn(async move {
                let (lee, mut escribe) = conexion.into_split();
                if estado.lock().unwrap().mudo {
                    // Se queda con la conexión abierta sin decir nada.
                    tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                    return;
                }
                let mut lineas = BufReader::new(lee).lines();
                if escribe
                    .write_all(b"* OK servidor hostil\r\n")
                    .await
                    .is_err()
                {
                    return;
                }
                let mut abierta = String::new();
                while let Ok(Some(linea)) = lineas.next_line().await {
                    if linea.is_empty() {
                        continue;
                    }
                    let (respuesta, cerrar) = atender(&estado, &linea, &mut abierta);
                    if respuesta.is_none() {
                        // Mudo: no contesta, pero tampoco cierra.
                        tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                        return;
                    }
                    if escribe.write_all(&respuesta.unwrap()).await.is_err() {
                        return;
                    }
                    if cerrar {
                        let _ = escribe.shutdown().await;
                        return;
                    }
                }
            });
        }
    });
    puerto
}

/// La respuesta (None: no contesta) y si después se cierra la conexión.
fn atender(estado: &Compartido, linea: &str, abierta: &mut String) -> (Option<Vec<u8>>, bool) {
    let mut e = estado.lock().unwrap();
    let (etiqueta, resto) = linea.split_once(' ').unwrap_or((linea, ""));
    let comando = resto.to_uppercase();
    let ok = |texto: &str| format!("{etiqueta} OK {texto}\r\n").into_bytes();
    if comando.starts_with("LOGIN") {
        return if resto.contains(CLAVE) {
            (Some(ok("LOGIN completado")), false)
        } else {
            (
                Some(format!("{etiqueta} NO [AUTHENTICATIONFAILED] no\r\n").into_bytes()),
                false,
            )
        };
    }
    if comando.starts_with("LIST") {
        let mut r = String::new();
        for nombre in e.carpetas.keys() {
            let marca = if nombre == "Enviados" { " \\Sent" } else { "" };
            r += &format!("* LIST (\\HasNoChildren{marca}) \"/\" \"{nombre}\"\r\n");
        }
        return (
            Some([r.into_bytes(), ok("LIST completado")].concat()),
            false,
        );
    }
    if comando.starts_with("EXAMINE") {
        *abierta = resto[8..].trim().trim_matches('"').to_string();
        let (uv, correos) = &e.carpetas[abierta.as_str()];
        return (
            Some(
                format!(
                    "* {} EXISTS\r\n* OK [UIDVALIDITY {uv}] UIDs\r\n{etiqueta} OK [READ-ONLY] EXAMINE\r\n",
                    correos.len()
                )
                .into_bytes(),
            ),
            false,
        );
    }
    if comando.starts_with("UID SEARCH") {
        if e.mudo_al_buscar {
            return (None, false);
        }
        let (_, correos) = &e.carpetas[abierta.as_str()];
        let uids: Vec<u32> = if let Some(lista) = comando
            .strip_prefix("UID SEARCH UID ")
            .filter(|r| !r.ends_with(":*"))
        {
            // Los que siguen en la carpeta, de esa lista.
            lista
                .split(',')
                .filter_map(|u| u.parse().ok())
                .filter(|u| correos.contains_key(u))
                .collect()
        } else if let Some(rango) = comando.strip_prefix("UID SEARCH UID ") {
            let desde: u32 = rango.trim_end_matches(":*").parse().unwrap();
            let mayores: Vec<u32> = correos.keys().copied().filter(|u| *u >= desde).collect();
            if mayores.is_empty() {
                correos.keys().last().copied().into_iter().collect()
            } else {
                mayores
            }
        } else {
            correos.keys().copied().collect()
        };
        let lista: Vec<String> = uids.iter().map(u32::to_string).collect();
        return (
            Some(
                [
                    format!("* SEARCH {}\r\n", lista.join(" ")).into_bytes(),
                    ok("SEARCH completado"),
                ]
                .concat(),
            ),
            false,
        );
    }
    if comando.starts_with("UID FETCH") && comando.contains("HEADER.FIELDS") {
        // Solo el Message-ID de cada uno.
        let conjunto = resto.split(' ').nth(2).unwrap();
        let (_, correos) = &e.carpetas[abierta.as_str()];
        let mut r = Vec::new();
        for (i, uid) in conjunto
            .split(',')
            .map(|u| u.parse::<u32>().unwrap())
            .enumerate()
        {
            let Some(c) = correos.get(&uid) else { continue };
            let texto = String::from_utf8_lossy(c);
            let linea = texto
                .lines()
                .find(|l| l.to_lowercase().starts_with("message-id:"))
                .map(|l| format!("{l}\r\n\r\n"))
                .unwrap_or_else(|| "\r\n".into());
            r.extend(
                format!(
                    "* {} FETCH (UID {uid} BODY[HEADER.FIELDS (MESSAGE-ID)] {{{}}}\r\n{linea})\r\n",
                    i + 1,
                    linea.len()
                )
                .into_bytes(),
            );
        }
        r.extend(ok("FETCH completado"));
        return (Some(r), false);
    }
    if comando.starts_with("UID FETCH") && e.no_descarga {
        return (
            Some(format!("{etiqueta} NO [UNAVAILABLE] Temporary System Error\r\n").into_bytes()),
            false,
        );
    }
    if comando.starts_with("UID FETCH") {
        e.descargas += 1;
        let falla = if e.descargas > e.falla_tras {
            e.falla.take()
        } else {
            None
        };
        let conjunto = resto.split(' ').nth(2).unwrap();
        let mut cuerpos = 0;
        let (_, correos) = &e.carpetas[abierta.as_str()];
        let mut r = Vec::new();
        for (i, uid) in conjunto
            .split(',')
            .map(|u| u.parse::<u32>().unwrap())
            .enumerate()
        {
            let Some(c) = correos.get(&uid) else { continue };
            if e.siempre_falla == Some(uid) {
                return (Some(r), true);
            }
            match falla {
                Some(Falla::Cortar(n)) if i == n => return (Some(r), true),
                Some(Falla::Basura(n)) if i == n => {
                    r.extend(b"* ESTO (((NO ES IMAP\r\n");
                    return (Some(r), true);
                }
                Some(Falla::LiteralCortado(n)) if i == n => {
                    r.extend(
                        format!("* {} FETCH (UID {uid} BODY[] {{{}}}\r\n", i + 1, c.len())
                            .into_bytes(),
                    );
                    r.extend(&c[..c.len() / 2]);
                    return (Some(r), true);
                }
                _ => {}
            }
            r.extend(
                format!("* {} FETCH (UID {uid} BODY[] {{{}}}\r\n", i + 1, c.len()).into_bytes(),
            );
            r.extend(c);
            r.extend(b")\r\n");
            cuerpos += 1;
        }
        e.cuerpos += cuerpos;
        r.extend(ok("FETCH completado"));
        return (Some(r), false);
    }
    if comando.starts_with("NOOP") {
        return (Some(ok("NOOP completado")), false);
    }
    if comando.starts_with("CAPABILITY") {
        return (
            Some([b"* CAPABILITY IMAP4rev1\r\n".to_vec(), ok("CAPABILITY")].concat()),
            false,
        );
    }
    if comando.starts_with("LOGOUT") {
        return (Some([b"* BYE\r\n".to_vec(), ok("LOGOUT")].concat()), true);
    }
    (
        Some(format!("{etiqueta} BAD no soportado\r\n").into_bytes()),
        false,
    )
}
