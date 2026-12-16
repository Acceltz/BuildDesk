-- Paso 4.4b: Claude responde solo en los chats de trabajo donde el usuario le dejó una instrucción (una por chat),
-- con un límite por día, y todo lo que decide queda anotado (08-decisiones, n.º 142).
CREATE TABLE wa_reglas_claude (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_jid         TEXT NOT NULL,
    instruccion      TEXT NOT NULL,
    limite_dia       INTEGER NOT NULL DEFAULT 5 CHECK (limite_dia BETWEEN 1 AND 50),
    activa           INTEGER NOT NULL DEFAULT 1 CHECK (activa IN (0, 1)),
    revisado_hasta   TEXT,            -- fecha del último mensaje que ya se le pasó a Claude
    creada           TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, chat_jid)
);

-- Lo que Claude decidió con cada mensaje: enviada, no_responde (con su motivo) o fallo.
CREATE TABLE wa_claude_respuestas (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_jid         TEXT NOT NULL,
    decision         TEXT NOT NULL CHECK (decision IN ('enviada', 'no_responde', 'fallo')),
    texto            TEXT,
    motivo           TEXT,
    fecha            TEXT NOT NULL
);
CREATE INDEX wa_claude_respuestas_por_chat ON wa_claude_respuestas (organizacion_id, chat_jid, fecha);
