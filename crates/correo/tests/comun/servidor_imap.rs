//! Servidor IMAP de mentira en este PC, para las pruebas (correo y el ejecutable lo comparten).
//! Lo justo para LOGIN, LIST, EXAMINE, UID SEARCH, UID FETCH, APPEND (la copia en Enviados) y LOGOUT.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

pub const CLAVE: &str = "clave-de-prueba";

#[derive(Default)]
pub struct Estado {
    /// carpeta → (uidvalidity, uid → correo)
    pub carpetas: BTreeMap<String, (u32, BTreeMap<u32, Vec<u8>>)>,
    /// Comandos recibidos (para revisar que nunca se marque nada como leído).
    pub comandos: Vec<String>,
}

pub type Compartido = Arc<Mutex<Estado>>;

pub async fn servidor(estado: Compartido) -> u16 {
    let escucha = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let puerto = escucha.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (conexion, _) = escucha.accept().await.unwrap();
            let estado = estado.clone();
            tokio::spawn(async move {
                let (lee, mut escribe) = conexion.into_split();
                let mut lineas = BufReader::new(lee).lines();
                escribe
                    .write_all(b"* OK IMAP4rev1 servidor de prueba\r\n")
                    .await
                    .unwrap();
                let mut abierta = String::new();
                while let Ok(Some(linea)) = lineas.next_line().await {
                    // El fin de renglón que sigue a un literal.
                    if linea.is_empty() {
                        continue;
                    }
                    // APPEND manda el correo como literal «{n}»: se le dice que siga y se leen n bytes.
                    if let Some(n) = linea
                        .strip_suffix('}')
                        .and_then(|l| l.rsplit_once('{'))
                        .and_then(|(_, n)| n.trim_end_matches('+').parse::<usize>().ok())
                    {
                        escribe.write_all(b"+ siga\r\n").await.unwrap();
                        let mut correo = vec![0; n];
                        lineas.get_mut().read_exact(&mut correo).await.unwrap();
                        let respuesta = agregar(&estado, &linea, correo);
                        escribe.write_all(&respuesta).await.unwrap();
                        continue;
                    }
                    let respuesta = atender(&estado, &linea, &mut abierta);
                    escribe.write_all(&respuesta).await.unwrap();
                    if linea.contains(" LOGOUT") {
                        break;
                    }
                }
            });
        }
    });
    puerto
}

/// APPEND: el correo queda en la carpeta con el UID siguiente.
fn agregar(estado: &Compartido, linea: &str, correo: Vec<u8>) -> Vec<u8> {
    let mut e = estado.lock().unwrap();
    e.comandos.push(linea.to_string());
    let mut partes = linea.splitn(4, ' ');
    let etiqueta = partes.next().unwrap();
    let carpeta = partes.nth(1).unwrap().trim_matches('"').to_string();
    let (_, correos) = e.carpetas.get_mut(&carpeta).expect("la carpeta existe");
    let uid = correos.keys().last().map_or(10, |u| u + 1);
    correos.insert(uid, correo);
    format!("{etiqueta} OK APPEND completado\r\n").into_bytes()
}

fn atender(estado: &Compartido, linea: &str, abierta: &mut String) -> Vec<u8> {
    let mut e = estado.lock().unwrap();
    e.comandos.push(linea.to_string());
    let (etiqueta, resto) = linea.split_once(' ').unwrap();
    let comando = resto.to_uppercase();
    let ok = |texto: &str| format!("{etiqueta} OK {texto}\r\n").into_bytes();
    if comando.starts_with("LOGIN") {
        if resto.contains(CLAVE) {
            return ok("LOGIN completado");
        }
        return format!("{etiqueta} NO [AUTHENTICATIONFAILED] Credenciales no validas\r\n")
            .into_bytes();
    }
    if comando.starts_with("LIST") {
        let mut r = String::new();
        for nombre in e.carpetas.keys() {
            // «Todos» hace de la carpeta de Gmail, que solo se lee si el servidor es Gmail (X-GM-EXT-1).
            let marca = match nombre.as_str() {
                "Enviados" => " \\Sent",
                "Todos" => " \\All",
                _ => "",
            };
            r += &format!("* LIST (\\HasNoChildren{marca}) \"/\" \"{nombre}\"\r\n");
        }
        return [r.into_bytes(), ok("LIST completado")].concat();
    }
    if comando.starts_with("EXAMINE") {
        *abierta = resto[8..].trim().trim_matches('"').to_string();
        let (uv, correos) = &e.carpetas[abierta.as_str()];
        return format!(
            "* FLAGS (\\Seen)\r\n* {} EXISTS\r\n* OK [UIDVALIDITY {uv}] UIDs\r\n{etiqueta} OK [READ-ONLY] EXAMINE completado\r\n",
            correos.len()
        )
        .into_bytes();
    }
    if comando.starts_with("UID SEARCH") {
        let (_, correos) = &e.carpetas[abierta.as_str()];
        // Gmail excluye con X-GM-RAW lo que también está en Recibidos, Enviados y Borradores; aquí «Todos» ya viene sin eso.
        let comando = comando.replace("X-GM-RAW \"-IN:INBOX -IN:SENT -IN:DRAFTS\" ", "");
        let uids: Vec<u32> = if let Some(rango) = comando.strip_prefix("UID SEARCH UID ") {
            let desde: u32 = rango.trim_end_matches(":*").parse().unwrap();
            let mayores: Vec<u32> = correos.keys().copied().filter(|u| *u >= desde).collect();
            // Como un servidor real: «n:*» incluye el último aunque sea menor que n.
            if mayores.is_empty() {
                correos.keys().last().copied().into_iter().collect()
            } else {
                mayores
            }
        } else {
            correos.keys().copied().collect()
        };
        let lista: Vec<String> = uids.iter().map(u32::to_string).collect();
        return [
            format!("* SEARCH {}\r\n", lista.join(" ")).into_bytes(),
            ok("SEARCH completado"),
        ]
        .concat();
    }
    if comando.starts_with("UID FETCH") {
        let conjunto = resto.split(' ').nth(2).unwrap();
        let (_, correos) = &e.carpetas[abierta.as_str()];
        let mut r = Vec::new();
        for (i, uid) in conjunto
            .split(',')
            .map(|u| u.parse::<u32>().unwrap())
            .enumerate()
        {
            if let Some(c) = correos.get(&uid) {
                r.extend(
                    format!("* {} FETCH (UID {uid} BODY[] {{{}}}\r\n", i + 1, c.len()).into_bytes(),
                );
                r.extend(c);
                r.extend(b")\r\n");
            }
        }
        r.extend(ok("FETCH completado"));
        return r;
    }
    if comando.starts_with("LOGOUT") {
        return [b"* BYE\r\n".to_vec(), ok("LOGOUT completado")].concat();
    }
    if comando.starts_with("CAPABILITY") {
        return [
            if e.carpetas.contains_key("Todos") {
                b"* CAPABILITY IMAP4rev1 X-GM-EXT-1\r\n".to_vec()
            } else {
                b"* CAPABILITY IMAP4rev1\r\n".to_vec()
            },
            ok("CAPABILITY completado"),
        ]
        .concat();
    }
    format!("{etiqueta} BAD comando no soportado en la prueba\r\n").into_bytes()
}

/// Estado con INBOX y Enviados (uidvalidity 7), con los correos dados (UID 10, 11, …).
pub fn estado_con(recibidos: Vec<Vec<u8>>, enviados: Vec<Vec<u8>>) -> Compartido {
    let mut e = Estado::default();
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
    e.carpetas.insert("INBOX".into(), carpeta(recibidos));
    e.carpetas.insert("Enviados".into(), carpeta(enviados));
    Arc::new(Mutex::new(e))
}
