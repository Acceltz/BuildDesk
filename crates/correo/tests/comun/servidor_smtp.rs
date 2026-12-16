//! Servidor SMTP de mentira en este PC, para las pruebas del envío: guarda lo que recibe y no lo manda a nadie.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

/// Cada correo recibido: (remitente y destinatarios del sobre, el correo).
pub type Recibidos = Arc<Mutex<Vec<(Vec<String>, String)>>>;

pub async fn servidor(recibidos: Recibidos) -> u16 {
    let escucha = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let puerto = escucha.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (conexion, _) = escucha.accept().await.unwrap();
            let recibidos = recibidos.clone();
            tokio::spawn(async move {
                let (lee, mut escribe) = conexion.into_split();
                let mut lineas = BufReader::new(lee).lines();
                escribe.write_all(b"220 prueba ESMTP\r\n").await.unwrap();
                let mut sobre = Vec::new();
                while let Ok(Some(linea)) = lineas.next_line().await {
                    let comando = linea.to_uppercase();
                    let respuesta: &[u8] =
                        if comando.starts_with("EHLO") || comando.starts_with("HELO") {
                            b"250 prueba\r\n"
                        } else if comando.starts_with("MAIL") || comando.starts_with("RCPT") {
                            sobre.push(linea.clone());
                            b"250 ok\r\n"
                        } else if comando.starts_with("DATA") {
                            escribe.write_all(b"354 siga\r\n").await.unwrap();
                            let mut correo = String::new();
                            while let Ok(Some(l)) = lineas.next_line().await {
                                if l == "." {
                                    break;
                                }
                                correo += &l;
                                correo += "\r\n";
                            }
                            recibidos
                                .lock()
                                .unwrap()
                                .push((std::mem::take(&mut sobre), correo));
                            b"250 recibido\r\n"
                        } else if comando.starts_with("QUIT") {
                            escribe.write_all(b"221 chao\r\n").await.unwrap();
                            break;
                        } else if comando.starts_with("RSET") || comando.starts_with("NOOP") {
                            b"250 ok\r\n"
                        } else {
                            b"502 no se entiende\r\n"
                        };
                    escribe.write_all(respuesta).await.unwrap();
                }
            });
        }
    });
    puerto
}
