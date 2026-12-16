-- 0028 · Claude principal y Claude por etiqueta (paso 4.5i). NUNCA se edita una vez corrida.
-- Mismas reglas que la 0001: UUID y fechas en texto, organizacion_id en todas las tablas.

-- Pocas conversaciones y fijas: la del Claude principal (una) y una por cada etiqueta con Claude. Las de cada chat
-- (paso 4.5d, tipo 'chat') quedan guardadas para leerlas; ya no se abren nuevas. En la principal y en las de
-- etiqueta, chat_id queda vacío ('').
ALTER TABLE claude_conversaciones ADD COLUMN tipo TEXT NOT NULL DEFAULT 'chat'
    CHECK (tipo IN ('chat', 'principal', 'etiqueta'));
ALTER TABLE claude_conversaciones ADD COLUMN etiqueta_id TEXT;   -- etiquetas.id, solo en las de etiqueta

-- Una sola abierta por chat, una principal y una por etiqueta.
DROP INDEX claude_conversacion_abierta;
CREATE UNIQUE INDEX claude_conversacion_abierta
    ON claude_conversaciones (organizacion_id, tipo, chat_id, COALESCE(etiqueta_id, ''))
    WHERE cerrada IS NULL;

-- Las etiquetas a las que el usuario les prendió «Claude para esta etiqueta». Claude nunca crea etiquetas. Sin llave
-- a etiquetas a propósito: si el usuario borra la etiqueta, esta fila deja de valer (se cruza siempre con etiquetas)
-- y sus conversaciones quedan para leer.
CREATE TABLE claude_etiquetas (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    etiqueta_id      TEXT NOT NULL,
    prendida         TEXT NOT NULL,   -- desde cuándo
    PRIMARY KEY (organizacion_id, etiqueta_id)
);

-- Tope diario común para todo Claude ([claude] tope_dia): una fila por cada vez que el Tablero le pregunta a
-- Claude desde el panel, el resumen del día o las listas. Las reglas ya quedan anotadas en wa_claude_respuestas (una
-- por consulta) y se suman de ahí; siguen además con su propio tope de 60.
CREATE TABLE claude_consultas (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    fecha            TEXT NOT NULL,   -- ISO 8601 en UTC
    uso              TEXT NOT NULL CHECK (uso IN ('panel', 'resumen', 'lista'))
);
CREATE INDEX claude_consultas_por_fecha ON claude_consultas (organizacion_id, fecha);
