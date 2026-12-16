-- 0018 · Ediciones, borrados «para todos» y reacciones que llegan por WhatsApp (paso 4.6e, primera parte).
-- NUNCA se edita una vez corrida.

-- La marca en cada mensaje (la usan la pantalla, Claude, el buscador y el PDF de evidencia):
-- `texto` es siempre la versión más nueva; `texto_original` el texto con que llegó, si después se editó.
ALTER TABLE wa_mensajes ADD COLUMN texto_original TEXT;  -- NULL: nunca se editó
ALTER TABLE wa_mensajes ADD COLUMN editado TEXT;         -- fecha (ISO 8601, UTC) de la última edición
ALTER TABLE wa_mensajes ADD COLUMN eliminado TEXT;       -- fecha en que lo borraron «para todos»; el texto y el
                                                         -- archivo se conservan para el registro de la obra
ALTER TABLE wa_mensajes ADD COLUMN eliminado_por TEXT;   -- en un grupo, quién lo borró si no fue el autor
                                                         -- (un administrador); NULL si lo borró el autor

-- Cada aviso que llegó: una edición (con su texto: así quedan todas las versiones con su hora), un borrado o una
-- reacción. Lo anota el canal que lo sabe (hoy el motor propio) con el chat y el mensaje como los nombra el canal,
-- y la revisión lo aplica cuando el mensaje original ya está guardado (puede llegar antes que él).
CREATE TABLE wa_cambios (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_canal_id    TEXT NOT NULL,   -- el chat en el canal (= wa_chats.canal_id)
    id               TEXT NOT NULL,   -- id del aviso en WhatsApp
    mensaje          TEXT NOT NULL,   -- canal_id del mensaje al que se refiere (= wa_mensajes.canal_id)
    tipo             TEXT NOT NULL CHECK (tipo IN ('editado', 'eliminado', 'reaccion')),
    texto            TEXT NOT NULL DEFAULT '',  -- texto nuevo, o el emoji ('' = quitó la reacción)
    autor            TEXT NOT NULL,   -- número de quien lo hizo (o su identificador nuevo de WhatsApp, «LID»)
    autor_alterno    TEXT,            -- la otra forma del mismo autor (LID o número), si se sabía
    mio              INTEGER NOT NULL CHECK (mio IN (0, 1)),
    fecha            TEXT NOT NULL,   -- cuándo lo hizo (ISO 8601, UTC)
    recibido         TEXT NOT NULL,
    -- pendiente: el mensaje original todavía no está guardado; aplicado; ignorado: no lo hizo el autor del mensaje;
    -- caducado: pasó una semana y el mensaje no llegó (WhatsApp solo deja editar 15 minutos y borrar 2 días).
    estado           TEXT NOT NULL DEFAULT 'pendiente'
                     CHECK (estado IN ('pendiente', 'aplicado', 'ignorado', 'caducado')),
    PRIMARY KEY (organizacion_id, chat_canal_id, id)
);
CREATE INDEX wa_cambios_por_mensaje ON wa_cambios (organizacion_id, chat_canal_id, mensaje);
CREATE INDEX wa_cambios_pendientes ON wa_cambios (organizacion_id, fecha) WHERE estado = 'pendiente';

-- El buscador no tiene disparador aquí: buscar la fila por objeto_id recorre todo el buscador (columnas UNINDEXED
-- de FTS5). `whatsapp::ediciones::aplicar` lo pone al día una vez por tanda (decisiones-v3-ediciones).
