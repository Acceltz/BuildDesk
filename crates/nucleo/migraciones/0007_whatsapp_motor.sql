-- Paso 4.2: el buzón del motor propio de WhatsApp (08-decisiones n.º 108-112).
-- El motor anota aquí lo que recibe (en vivo o el historial que manda el celular); `sincronizar` lo lee como
-- cualquier canal y lo pasa a wa_chats y wa_mensajes. Así el resto del Tablero no sabe qué canal se usa.

-- Los números de WhatsApp vinculados al motor (como las cuentas de correo: pueden ser varios). La sesión de
-- cada uno (sus llaves) queda en datos\whatsapp\motor\<id>.db.
CREATE TABLE wa_cuentas (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    nombre           TEXT NOT NULL,   -- como lo llama el usuario: «Celular de obra», «Personal»…
    numero           TEXT,            -- se sabe al vincularlo
    creada           TEXT NOT NULL
);

-- Un solo buzón para todos los números: un grupo en el que están dos números propios queda una vez.
CREATE TABLE wa_motor_chats (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    jid              TEXT NOT NULL,
    nombre           TEXT,
    es_grupo         INTEGER NOT NULL DEFAULT 0 CHECK (es_grupo IN (0, 1)),
    ultimo           TEXT,
    PRIMARY KEY (organizacion_id, jid)
);

CREATE TABLE wa_motor_mensajes (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_jid         TEXT NOT NULL,
    id               TEXT NOT NULL,   -- id del mensaje en WhatsApp
    remitente        TEXT NOT NULL,   -- número (o identificador) sin @servidor
    remitente_nombre TEXT,
    mio              INTEGER NOT NULL CHECK (mio IN (0, 1)),
    fecha            TEXT NOT NULL,
    texto            TEXT NOT NULL DEFAULT '',
    citado           TEXT,
    medio_tipo       TEXT,            -- image, video, audio, document o sticker
    medio_nombre     TEXT,
    medio_tamano     INTEGER,
    medio_huella     TEXT,            -- SHA-256 del archivo, en hexadecimal
    medio_proto      BLOB,            -- el mensaje tal como llegó: con él se baja el archivo
    recibido         TEXT NOT NULL,
    cuenta_id        TEXT,            -- el número que lo recibió primero
    PRIMARY KEY (organizacion_id, chat_jid, id)
);

CREATE INDEX wa_motor_mensajes_por_fecha ON wa_motor_mensajes (organizacion_id, chat_jid, fecha);
