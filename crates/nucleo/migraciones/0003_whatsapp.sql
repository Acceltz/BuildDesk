-- 0003 · WhatsApp (paso 3). NUNCA se edita una vez corrida.
-- Mismas reglas que la 0001: UUID y fechas en texto, organizacion_id en todas las tablas.

-- Chats sin decidir (solo nombre y fecha del último mensaje) y de trabajo (con sus mensajes).
-- Los personales NO están aquí: ver wa_personales.
CREATE TABLE wa_chats (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    canal_id         TEXT NOT NULL,     -- identificador del chat en el canal (JID de WhatsApp)
    nombre           TEXT,
    es_grupo         INTEGER NOT NULL CHECK (es_grupo IN (0, 1)),
    marca            TEXT NOT NULL DEFAULT 'sin_decidir' CHECK (marca IN ('sin_decidir', 'trabajo')),
    contrato_id      TEXT REFERENCES contratos(id),
    ultimo_mensaje   TEXT,              -- ISO 8601 en UTC
    marcado          TEXT,              -- cuándo se marcó de trabajo
    leido_hasta      TEXT,              -- fecha del último mensaje guardado (ISO 8601 en UTC)
    creado           TEXT NOT NULL,
    UNIQUE (organizacion_id, canal_id),
    CHECK (marca = 'trabajo' OR contrato_id IS NULL)
);
CREATE INDEX wa_chats_por_marca ON wa_chats (organizacion_id, marca, ultimo_mensaje);

-- Chats personales: solo una huella (SHA-256 del identificador) para no volver a preguntar. Sin nombre ni número.
CREATE TABLE wa_personales (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    huella           TEXT NOT NULL,
    creado           TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, huella)
);

-- Mensajes, solo de chats de trabajo.
CREATE TABLE wa_mensajes (
    id                TEXT PRIMARY KEY,
    organizacion_id   TEXT NOT NULL REFERENCES organizaciones(id),
    chat_id           TEXT NOT NULL REFERENCES wa_chats(id),
    canal_id          TEXT NOT NULL,    -- identificador del mensaje en el canal
    remitente         TEXT NOT NULL,
    remitente_nombre  TEXT,
    mio               INTEGER NOT NULL CHECK (mio IN (0, 1)),
    fecha             TEXT NOT NULL,    -- ISO 8601 en UTC
    texto             TEXT NOT NULL,
    tipo              TEXT NOT NULL,    -- texto, image, video, audio, document, sticker
    citado            TEXT,             -- canal_id del mensaje al que responde
    creado            TEXT NOT NULL,
    UNIQUE (chat_id, canal_id)
);
CREATE INDEX wa_mensajes_por_fecha ON wa_mensajes (organizacion_id, chat_id, fecha);

-- Fotos, audios, videos y documentos de los mensajes de trabajo.
CREATE TABLE wa_adjuntos (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    mensaje_id       TEXT NOT NULL REFERENCES wa_mensajes(id),
    nombre           TEXT NOT NULL,
    tipo             TEXT NOT NULL,
    tamano           INTEGER,
    ruta             TEXT NOT NULL,    -- relativa a la carpeta de datos (el archivo está ahí si hay huella)
    huella           TEXT,             -- SHA-256 del contenido; vacía mientras no se haya podido bajar
    error            TEXT,             -- por qué no se pudo bajar (la última vez)
    intentos         INTEGER NOT NULL DEFAULT 1   -- se reintenta hasta 5 veces
);
CREATE INDEX wa_adjuntos_por_mensaje ON wa_adjuntos (mensaje_id);
