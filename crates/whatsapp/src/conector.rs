//! El canal de hoy: el conector de WhatsApp que ya corre en el PC (whatsapp-mcp, vinculado como un
//! WhatsApp Web más). El conector guarda todo en su carpeta `store`; aquí solo se **lee**:
//!
//! - `messages.db`: chats (`chats`) y mensajes (`messages`).
//! - `whatsapp.db`: nombres de los contactos (`whatsmeow_contacts`) y el cambio de LID a número
//!   (`whatsmeow_lid_map`).
//! - Fotos, audios y documentos: se le piden por su API local (`POST /download`), con el token de
//!   `store\.bridge-token`.
//!
//! Este archivo es lo único que conoce esas tablas. Si el conector cambia, se arregla aquí.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Local, Utc};
use serde::Deserialize;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

use crate::{Canal, Chat, Error, Medio, Mensaje, Resultado};

pub struct Conector {
    mensajes: SqlitePool,
    contactos: SqlitePool,
    carpeta: PathBuf,
    url: String,
    http: reqwest::Client,
    /// Número (o LID) → nombre. Se carga una vez por revisión.
    nombres: Option<HashMap<String, String>>,
}

/// Abre una base del conector en solo lectura, sin cambiarle nada (ni el modo del diario).
async fn abrir_base(ruta: &Path) -> Resultado<SqlitePool> {
    if !ruta.is_file() {
        return Err(Error::Canal(format!(
            "el conector de WhatsApp: no se encontró {}; revise whatsapp.carpeta_conector en config.toml",
            ruta.display()
        )));
    }
    let opciones = SqliteConnectOptions::new()
        .filename(ruta)
        .read_only(true)
        // El conector escribe mientras tanto: se espera en vez de fallar.
        .busy_timeout(Duration::from_secs(10));
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opciones)
        .await
        .map_err(|e| {
            Error::Canal(format!(
                "el conector de WhatsApp: no se pudo abrir {}: {e}",
                ruta.display()
            ))
        })
}

/// El conector guarda la hora local del PC como texto: «2026-12-14 09:30:00-05:00».
fn fecha_conector(texto: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_str(texto, "%Y-%m-%d %H:%M:%S%.f%:z")
        .or_else(|_| DateTime::parse_from_rfc3339(texto))
        .ok()
        .map(|f| f.with_timezone(&Utc))
}

fn texto_conector(fecha: DateTime<Utc>) -> String {
    fecha
        .with_timezone(&Local)
        .format("%Y-%m-%d %H:%M:%S%:z")
        .to_string()
}

/// «573001234567@s.whatsapp.net» → «573001234567».
fn usuario(jid: &str) -> &str {
    jid.split('@').next().unwrap_or(jid)
}

#[derive(Deserialize)]
struct Descarga {
    success: bool,
    #[serde(default)]
    message: String,
    path: Option<String>,
}

impl Conector {
    /// `carpeta`: la carpeta `store` del conector. `url`: su API local (por ejemplo http://127.0.0.1:8080/api).
    pub async fn abrir(carpeta: &Path, url: &str) -> Resultado<Self> {
        Ok(Self {
            mensajes: abrir_base(&carpeta.join("messages.db")).await?,
            contactos: abrir_base(&carpeta.join("whatsapp.db")).await?,
            carpeta: carpeta.to_path_buf(),
            url: url.trim_end_matches('/').to_string(),
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(120))
                .build()
                .expect("cliente HTTP"),
            nombres: None,
        })
    }

    async fn nombres(&mut self) -> Resultado<&HashMap<String, String>> {
        if self.nombres.is_none() {
            let canal =
                |e: sqlx::Error| Error::Canal(format!("el conector de WhatsApp: contactos: {e}"));
            let filas = sqlx::query(
                "SELECT their_jid, COALESCE(NULLIF(full_name, ''), NULLIF(push_name, ''),
                        NULLIF(business_name, ''), NULLIF(first_name, '')) AS nombre
                 FROM whatsmeow_contacts",
            )
            .fetch_all(&self.contactos)
            .await
            .map_err(canal)?;
            let mut nombres: HashMap<String, String> = filas
                .iter()
                .filter_map(|f| {
                    let jid: String = f.get("their_jid");
                    let nombre: Option<String> = f.get("nombre");
                    nombre.map(|n| (usuario(&jid).to_string(), n))
                })
                .collect();
            // En los grupos, WhatsApp muestra a muchos por su LID y no por su número.
            let lids: Vec<(String, String)> =
                sqlx::query_as("SELECT lid, pn FROM whatsmeow_lid_map")
                    .fetch_all(&self.contactos)
                    .await
                    .map_err(canal)?;
            for (lid, numero) in lids {
                if let Some(n) = nombres.get(usuario(&numero)).cloned() {
                    nombres.entry(usuario(&lid).to_string()).or_insert(n);
                }
            }
            self.nombres = Some(nombres);
        }
        Ok(self.nombres.as_ref().expect("cargados"))
    }
}

impl Canal for Conector {
    async fn chats(&mut self) -> Resultado<Vec<Chat>> {
        let filas: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT jid, name, CAST(last_message_time AS TEXT) FROM chats
             WHERE jid NOT LIKE '%@broadcast' AND jid NOT LIKE '%@newsletter'",
        )
        .fetch_all(&self.mensajes)
        .await
        .map_err(|e| Error::Canal(format!("el conector de WhatsApp: chats: {e}")))?;
        let nombres = self.nombres().await?;
        Ok(filas
            .into_iter()
            .map(|(jid, nombre, ultimo)| Chat {
                nombre: nombre
                    .filter(|n| !n.trim().is_empty())
                    .or_else(|| nombres.get(usuario(&jid)).cloned()),
                es_grupo: jid.ends_with("@g.us"),
                ultimo: ultimo.as_deref().and_then(fecha_conector),
                id: jid,
            })
            .collect())
    }

    async fn mensajes(&mut self, chat: &str, desde: DateTime<Utc>) -> Resultado<Vec<Mensaje>> {
        // shortcut: se compara la fecha como texto, que vale mientras el PC no cambie de zona horaria;
        // la relectura de un día en sincronizar cubre ese caso.
        let filas = sqlx::query(
            "SELECT id, sender, COALESCE(content, '') AS content, CAST(timestamp AS TEXT) AS fecha,
                    is_from_me, COALESCE(media_type, '') AS media_type, filename, file_length, file_sha256,
                    quoted_message_id
             FROM messages
             WHERE chat_jid = ? AND CAST(timestamp AS TEXT) >= ? AND COALESCE(media_type, '') <> 'reaction'
             ORDER BY timestamp, id",
        )
        .bind(chat)
        .bind(texto_conector(desde))
        .fetch_all(&self.mensajes)
        .await
        .map_err(|e| Error::Canal(format!("el conector de WhatsApp: mensajes: {e}")))?;
        let nombres = self.nombres().await?;
        let mut lista = Vec::with_capacity(filas.len());
        for f in filas {
            let texto_fecha: String = f.get("fecha");
            let Some(fecha) = fecha_conector(&texto_fecha) else {
                tracing::warn!("WhatsApp: un mensaje con fecha que no se entiende; se salta");
                continue;
            };
            let remitente: String = f.get("sender");
            let tipo: String = f.get("media_type");
            lista.push(Mensaje {
                id: f.get("id"),
                remitente_nombre: nombres.get(usuario(&remitente)).cloned(),
                remitente,
                mio: f.get("is_from_me"),
                fecha,
                texto: f.get("content"),
                medio: (!tipo.is_empty()).then(|| Medio {
                    tipo,
                    nombre: f.get("filename"),
                    tamano: f.get("file_length"),
                    huella: f
                        .get::<Option<Vec<u8>>, _>("file_sha256")
                        .filter(|h| h.len() == 32)
                        .map(hex::encode),
                }),
                citado: f
                    .get::<Option<String>, _>("quoted_message_id")
                    .filter(|c| !c.is_empty()),
            });
        }
        Ok(lista)
    }

    async fn medio(&mut self, chat: &str, mensaje: &str) -> Resultado<Vec<u8>> {
        let token = std::fs::read_to_string(self.carpeta.join(".bridge-token")).unwrap_or_default();
        let mut pedido = self
            .http
            .post(format!("{}/download", self.url))
            .json(&HashMap::from([
                ("chat_jid", chat),
                ("message_id", mensaje),
            ]));
        if !token.trim().is_empty() {
            pedido = pedido.bearer_auth(token.trim());
        }
        let respuesta = pedido
            .send()
            .await
            .map_err(|e| Error::SinConexion(format!("{} ({e}); ¿está prendido?", self.url)))?;
        let estado = respuesta.status();
        let d: Descarga = respuesta.json().await.map_err(|e| {
            Error::Canal(format!(
                "el conector de WhatsApp: respuesta rara al bajar un archivo ({estado}): {e}"
            ))
        })?;
        let ruta = match (d.success, d.path) {
            (true, Some(p)) => PathBuf::from(p),
            _ => {
                return Err(Error::Canal(format!(
                    "el conector de WhatsApp: no pudo bajar el archivo: {}",
                    d.message
                )));
            }
        };
        // El conector puede devolver la ruta relativa a su propia carpeta (la que contiene `store`).
        let ruta = if ruta.is_absolute() {
            ruta
        } else {
            self.carpeta.parent().unwrap_or(&self.carpeta).join(ruta)
        };
        std::fs::read(&ruta).map_err(|fuente| Error::Archivo { ruta, fuente })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_las_fechas_del_conector() {
        let f = fecha_conector("2026-12-14 09:30:00-05:00").unwrap();
        assert_eq!(f.to_rfc3339(), "2026-12-14T14:30:00+00:00");
        assert!(fecha_conector("2026-12-14 09:30:00.5-05:00").is_some());
        assert!(fecha_conector("ayer").is_none());
    }

    #[test]
    fn usuario_del_jid() {
        assert_eq!(usuario("573001234567@s.whatsapp.net"), "573001234567");
        assert_eq!(usuario("573001234567"), "573001234567");
    }
}
