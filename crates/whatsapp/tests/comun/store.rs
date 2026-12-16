//! Una carpeta `store` de mentira con las mismas tablas que deja el conector real y chats inventados.
//! La comparten las pruebas del conector y las del ejecutable.
#![allow(dead_code)]

use std::path::Path;

use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection};

/// `reciente` y `viejo`: días «AAAA-MM-DD» de los mensajes (hora de Colombia).
pub async fn store(carpeta: &Path, reciente: &str, viejo: &str) {
    let crear = |archivo: &str| {
        SqliteConnectOptions::new()
            .filename(carpeta.join(archivo))
            .create_if_missing(true)
    };
    let hora = |dia: &str, h: &str| format!("{dia} {h}-05:00");

    let mut m = crear("messages.db").connect().await.unwrap();
    for sql in [
        "CREATE TABLE chats (jid TEXT PRIMARY KEY, name TEXT, last_message_time TIMESTAMP,
            ephemeral_expiration INTEGER NOT NULL DEFAULT 0, ephemeral_setting_timestamp INTEGER NOT NULL DEFAULT 0,
            last_read_time TIMESTAMP)",
        "CREATE TABLE messages (id TEXT, chat_jid TEXT, sender TEXT, content TEXT, timestamp TIMESTAMP,
            is_from_me BOOLEAN, media_type TEXT, filename TEXT, url TEXT, media_key BLOB, file_sha256 BLOB,
            file_enc_sha256 BLOB, file_length INTEGER, deleted_at TIMESTAMP, quoted_message_id TEXT,
            PRIMARY KEY (id, chat_jid))",
    ] {
        sqlx::query(sql).execute(&mut m).await.unwrap();
    }
    sqlx::query(
        "INSERT INTO chats (jid, name, last_message_time) VALUES
            ('120000000000000001@g.us', 'Obra C001', ?),
            ('570000000002@s.whatsapp.net', NULL, ?),
            ('status@broadcast', NULL, NULL),
            ('120000000000000009@newsletter', 'Noticias', NULL)",
    )
    .bind(hora(reciente, "09:30:00"))
    .bind(hora(viejo, "08:00:00"))
    .execute(&mut m)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO messages (id, chat_jid, sender, content, timestamp, is_from_me, media_type, filename,
            file_length, quoted_message_id) VALUES
            ('A1', '120000000000000001@g.us', '570000000002', 'viejo', ?, 0, '', NULL, NULL, NULL),
            ('A2', '120000000000000001@g.us', '99000000000001', 'Buenos días', ?, 0, '', NULL, NULL, NULL),
            ('A3', '120000000000000001@g.us', '570000000001', '', ?, 1, 'document', 'Acta 7.pdf', 1234, 'A2'),
            ('A4', '120000000000000001@g.us', '570000000002', '👍', ?, 0, 'reaction', NULL, NULL, NULL)",
    )
    .bind(hora(viejo, "10:00:00"))
    .bind(hora(reciente, "09:00:00"))
    .bind(hora(reciente, "09:20:00"))
    .bind(hora(reciente, "09:30:00"))
    .execute(&mut m)
    .await
    .unwrap();
    m.close().await.unwrap();

    let mut w = crear("whatsapp.db").connect().await.unwrap();
    for sql in [
        "CREATE TABLE whatsmeow_contacts (our_jid TEXT, their_jid TEXT, first_name TEXT, full_name TEXT,
            push_name TEXT, business_name TEXT, redacted_phone TEXT, PRIMARY KEY (our_jid, their_jid))",
        "CREATE TABLE whatsmeow_lid_map (lid TEXT PRIMARY KEY, pn TEXT UNIQUE NOT NULL)",
        "INSERT INTO whatsmeow_contacts (our_jid, their_jid, full_name, push_name) VALUES
            ('570000000001@s.whatsapp.net', '570000000002@s.whatsapp.net', 'Residente de obra', 'Resi'),
            ('570000000001@s.whatsapp.net', '570000000003@s.whatsapp.net', '', 'Ingeniera')",
        "INSERT INTO whatsmeow_lid_map (lid, pn) VALUES ('99000000000001', '570000000003')",
    ] {
        sqlx::query(sql).execute(&mut w).await.unwrap();
    }
    w.close().await.unwrap();
    std::fs::write(carpeta.join(".bridge-token"), "token-de-prueba\n").unwrap();
}
