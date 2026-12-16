//! Una carpeta `store` de mentira del conector viejo (whatsapp-mcp), con las mismas tablas que deja el conector real
//! (las que leía `conector.rs` hasta el paso 4.5h) y chats, números y archivos inventados. La comparten las pruebas
//! del paso 4.5h (traer lo que faltaba del conector viejo) y las del ejecutable.
#![allow(dead_code)]

use std::path::Path;

use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection};

/// Un grupo, con un chat de una persona.
pub const GRUPO: &str = "120000000000000001@g.us";
pub const PERSONA: &str = "573000000002@s.whatsapp.net";
/// El número propio (el del celular vinculado al conector).
pub const PROPIO: &str = "573000000001";
/// Lo que trae la foto G2 y el acta G4 en la carpeta del conector.
pub const FOTO_G2: &[u8] = b"foto-G2 inventada";
pub const ACTA_G4: &[u8] = b"%PDF-acta inventada";

/// Un mensaje: (id, chat, quien, texto, hora local, mío, tipo, nombre de archivo).
pub type Fila = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    bool,
    &'static str,
    Option<&'static str>,
);

pub const MENSAJES: &[Fila] = &[
    (
        "3EB0G1000000000001",
        GRUPO,
        "573000000002",
        "Buenos días",
        "2026-12-01 08:00:00-05:00",
        false,
        "",
        None,
    ),
    // De alguien que WhatsApp muestra por su LID (en la tabla del conector es el 573000000003).
    (
        "3EB0G2000000000002",
        GRUPO,
        "99000000000001",
        "",
        "2026-12-01 08:10:00-05:00",
        false,
        "image",
        None,
    ),
    (
        "3EB0G3000000000003",
        GRUPO,
        "99000000000001",
        "Ya llegó el concreto",
        "2026-12-01 08:20:00-05:00",
        false,
        "",
        None,
    ),
    (
        "3EB0G4000000000004",
        GRUPO,
        PROPIO,
        "",
        "2026-12-01 08:30:00-05:00",
        true,
        "document",
        Some("Acta 7.pdf"),
    ),
    (
        "3EB0G5000000000005",
        GRUPO,
        "573000000002",
        "👍",
        "2026-12-01 08:31:00-05:00",
        false,
        "reaction",
        None,
    ),
    (
        "3EB0P1000000000001",
        PERSONA,
        "573000000002",
        "Hola ingeniero",
        "2026-12-02 09:00:00-05:00",
        false,
        "",
        None,
    ),
    (
        "3EB0P2000000000002",
        PERSONA,
        PROPIO,
        "Voy para allá",
        "2026-12-02 09:05:00-05:00",
        true,
        "",
        None,
    ),
    (
        "3EB0P3000000000003",
        PERSONA,
        "573000000002",
        "Listo, lo espero",
        "2026-12-02 09:06:00-05:00",
        false,
        "",
        None,
    ),
];

/// Arma la carpeta `store`: `messages.db`, `whatsapp.db` y los archivos que el conector alcanzó a bajar
/// (`store\<chat>\<archivo>`, con el id del mensaje en el nombre, como los deja el conector).
pub async fn store(carpeta: &Path) {
    std::fs::create_dir_all(carpeta).unwrap();
    let crear = |archivo: &str| {
        SqliteConnectOptions::new()
            .filename(carpeta.join(archivo))
            .create_if_missing(true)
    };
    let mut m = crear("messages.db").connect().await.unwrap();
    for sql in [
        "CREATE TABLE chats (jid TEXT PRIMARY KEY, name TEXT, last_message_time TIMESTAMP,
            ephemeral_expiration INTEGER NOT NULL DEFAULT 0, ephemeral_setting_timestamp INTEGER NOT NULL DEFAULT 0,
            last_read_time TIMESTAMP)",
        "CREATE TABLE messages (id TEXT, chat_jid TEXT, sender TEXT, content TEXT, timestamp TIMESTAMP,
            is_from_me BOOLEAN, media_type TEXT, filename TEXT, url TEXT, media_key BLOB, file_sha256 BLOB,
            file_enc_sha256 BLOB, file_length INTEGER, deleted_at TIMESTAMP, quoted_message_id TEXT,
            PRIMARY KEY (id, chat_jid))",
        "INSERT INTO chats (jid, name, last_message_time) VALUES
            ('120000000000000001@g.us', 'Obra C001', '2026-12-01 08:31:00-05:00'),
            ('573000000002@s.whatsapp.net', NULL, '2026-12-02 09:06:00-05:00'),
            ('status@broadcast', NULL, NULL),
            ('120000000000000009@newsletter', 'Noticias', NULL)",
        // Un estado y un canal: no son chats, no se traen.
        "INSERT INTO messages (id, chat_jid, sender, content, timestamp, is_from_me) VALUES
            ('3EB0S1000000000001', 'status@broadcast', '573000000002', 'mi estado', '2026-12-01 07:00:00-05:00', 0),
            ('3EB0N1000000000001', '120000000000000009@newsletter', '', 'noticia', '2026-12-01 07:00:00-05:00', 0)",
    ] {
        sqlx::query(sql).execute(&mut m).await.unwrap();
    }
    for (id, chat, quien, texto, hora, mio, tipo, archivo) in MENSAJES {
        sqlx::query(
            "INSERT INTO messages (id, chat_jid, sender, content, timestamp, is_from_me, media_type, filename)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(chat)
        .bind(quien)
        .bind(texto)
        .bind(hora)
        .bind(mio)
        .bind(tipo)
        .bind(archivo)
        .execute(&mut m)
        .await
        .unwrap();
    }
    m.close().await.unwrap();

    let mut w = crear("whatsapp.db").connect().await.unwrap();
    for sql in [
        "CREATE TABLE whatsmeow_contacts (our_jid TEXT, their_jid TEXT, first_name TEXT, full_name TEXT,
            push_name TEXT, business_name TEXT, redacted_phone TEXT, PRIMARY KEY (our_jid, their_jid))",
        "CREATE TABLE whatsmeow_lid_map (lid TEXT PRIMARY KEY, pn TEXT UNIQUE NOT NULL)",
        "INSERT INTO whatsmeow_contacts (our_jid, their_jid, full_name, push_name) VALUES
            ('573000000001@s.whatsapp.net', '573000000002@s.whatsapp.net', 'Residente de obra', 'Resi'),
            ('573000000001@s.whatsapp.net', '573000000003@s.whatsapp.net', '', 'Ingeniera')",
        "INSERT INTO whatsmeow_lid_map (lid, pn) VALUES ('99000000000001', '573000000003')",
    ] {
        sqlx::query(sql).execute(&mut w).await.unwrap();
    }
    w.close().await.unwrap();

    let grupo = carpeta.join(GRUPO);
    std::fs::create_dir_all(&grupo).unwrap();
    std::fs::write(
        grupo.join("image_20261201_081000_3EB0G2000000000002.jpg"),
        FOTO_G2,
    )
    .unwrap();
    std::fs::write(
        grupo.join("document_20261201_083000_3EB0G4000000000004"),
        ACTA_G4,
    )
    .unwrap();
}

/// Agrega mensajes a la `messages.db` de una carpeta `store` ya armada (para casos de una sola prueba).
pub async fn agregar(carpeta: &Path, filas: &[Fila]) {
    let mut m = SqliteConnectOptions::new()
        .filename(carpeta.join("messages.db"))
        .connect()
        .await
        .unwrap();
    for (id, chat, quien, texto, hora, mio, tipo, archivo) in filas {
        sqlx::query(
            "INSERT INTO messages (id, chat_jid, sender, content, timestamp, is_from_me, media_type, filename)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(chat)
        .bind(quien)
        .bind(texto)
        .bind(hora)
        .bind(mio)
        .bind(tipo)
        .bind(archivo)
        .execute(&mut m)
        .await
        .unwrap();
    }
    m.close().await.unwrap();
}
