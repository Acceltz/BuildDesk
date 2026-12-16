-- Paso 4.5d: lo que se habla con Claude en cada chat de trabajo queda guardado. Al abrir el chat se ve la
-- conversación de antes y Claude la sigue: con la sesión de Claude Code si está en este PC, si no, con lo guardado
-- aquí. «Empezar otra conversación» cierra la abierta (no la borra). Sin llave a wa_chats a propósito: la tabla de
-- chats puede rehacerse en otra migración.
CREATE TABLE claude_conversaciones (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_id          TEXT NOT NULL,   -- wa_chats.id
    sesion           TEXT,            -- id de la sesión de Claude Code (para --resume en este PC)
    creada           TEXT NOT NULL,
    cerrada          TEXT             -- NULL: la conversación abierta del chat
);
-- Una sola abierta por chat.
CREATE UNIQUE INDEX claude_conversacion_abierta ON claude_conversaciones (organizacion_id, chat_id)
    WHERE cerrada IS NULL;

CREATE TABLE claude_mensajes (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    conversacion_id  TEXT NOT NULL REFERENCES claude_conversaciones(id),
    rol              TEXT NOT NULL CHECK (rol IN ('usuario', 'claude', 'error')),
    texto            TEXT NOT NULL,
    fecha            TEXT NOT NULL
);
CREATE INDEX claude_mensajes_por_conversacion ON claude_mensajes (conversacion_id, fecha);

-- «Cómo le hablo y qué le puedo contar»: una nota por chat (de una persona o de un grupo) que Claude lee siempre
-- que trabaja en ese chat. La escribe el usuario en el panel de Claude; Claude la cambia solo en el panel, cuando el
-- usuario se lo pide, o la propone (propuestas como_hablo y que_contar).
CREATE TABLE claude_notas (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_id          TEXT NOT NULL,   -- wa_chats.id
    como_hablo       TEXT NOT NULL DEFAULT '',
    que_contar       TEXT NOT NULL DEFAULT '',
    actualizada      TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, chat_id)
);

-- Mensajes de otras personas que parecen órdenes a una IA (reglas fijas, sin IA). Mientras haya alguna sin revisar,
-- en ese chat no sale ninguna respuesta automática ni de Claude.
CREATE TABLE claude_alertas (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_jid         TEXT NOT NULL,   -- wa_chats.canal_id
    mensaje          TEXT NOT NULL,   -- id del mensaje en WhatsApp
    remitente        TEXT,
    fecha            TEXT NOT NULL,   -- la del mensaje
    motivo           TEXT NOT NULL,
    creada           TEXT NOT NULL,
    revisada         TEXT,            -- NULL: el usuario todavía no la ha visto
    UNIQUE (organizacion_id, chat_jid, mensaje)
);
CREATE INDEX claude_alertas_sin_revisar ON claude_alertas (organizacion_id, chat_jid, revisada);

-- Claude también puede proponer cambios a la nota de un chat (como_hablo y que_contar).
CREATE TABLE propuestas_nueva (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    objeto_tipo      TEXT NOT NULL CHECK (objeto_tipo IN ('correo', 'wa_chat')),
    objeto_id        TEXT NOT NULL,
    tipo             TEXT NOT NULL CHECK (tipo IN ('respuesta', 'contrato', 'etiqueta', 'prioridad', 'persona',
                                                  'como_hablo', 'que_contar')),
    valor            TEXT NOT NULL,
    motivo           TEXT,
    estado           TEXT NOT NULL DEFAULT 'pendiente' CHECK (estado IN ('pendiente', 'aceptada', 'descartada')),
    creada           TEXT NOT NULL,
    resuelta         TEXT
);
INSERT INTO propuestas_nueva SELECT * FROM propuestas;
DROP TABLE propuestas;
ALTER TABLE propuestas_nueva RENAME TO propuestas;
CREATE INDEX propuestas_por_estado ON propuestas (organizacion_id, estado, creada);
