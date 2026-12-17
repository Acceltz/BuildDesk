-- 0029 · Versión 3.4. NUNCA se edita una vez corrida. Mismas reglas que la 0001: UUID y fechas en texto,
-- organizacion_id en todas las tablas.

-- 1. Desde qué chat se le preguntó a Claude (08-decisiones, n.º 394): el panel de cada chat muestra solo lo que se
--    preguntó desde ese chat y lo que Claude contestó a eso. NULL: desde la sección Claude, la terminal o Claude
--    Desktop (eso solo se ve en la sección Claude). Sin llave a wa_chats a propósito, como en la 0015.
ALTER TABLE claude_mensajes ADD COLUMN chat_id TEXT;
-- Los de las conversaciones viejas de cada chat (paso 4.5d) sí se sabe de qué chat eran: el de su conversación.
UPDATE claude_mensajes
SET chat_id = (SELECT c.chat_id FROM claude_conversaciones c WHERE c.id = claude_mensajes.conversacion_id)
WHERE conversacion_id IN (SELECT id FROM claude_conversaciones WHERE tipo = 'chat' AND chat_id <> '');
CREATE INDEX claude_mensajes_por_chat ON claude_mensajes (conversacion_id, chat_id, fecha);

-- 2. Los borradores de Claude (n.º 395 y 396). `pedido_en`: el chat desde cuyo panel se pidió (un borrador para
--    otro chat sale también allí, con «Para: …»). `automatica`: lo dejó el Vigilante de Claude al leer lo nuevo de
--    un chat (uno pendiente por chat: uno nuevo reemplaza al anterior sin usar). `urgente`: el Vigilante dijo que
--    es urgente (se marca en el borrador y en la lista de chats).
ALTER TABLE propuestas ADD COLUMN pedido_en TEXT;
ALTER TABLE propuestas ADD COLUMN automatica INTEGER NOT NULL DEFAULT 0 CHECK (automatica IN (0, 1));
ALTER TABLE propuestas ADD COLUMN urgente INTEGER NOT NULL DEFAULT 0 CHECK (urgente IN (0, 1));

-- 3. El Vigilante de Claude (n.º 396). El interruptor general: prendido o apagado (sin fila: prendido) y si deja un
--    aviso de Windows con cada borrador (sin fila: no). Va en la base y no en config.toml: se prende y se apaga sin
--    reabrir BuildDesk. Apagarlo no olvida qué etiquetas tienen el Vigilante prendido (tabla de abajo).
CREATE TABLE claude_vigilante (
    organizacion_id  TEXT PRIMARY KEY REFERENCES organizaciones(id),
    prendido         INTEGER NOT NULL DEFAULT 1 CHECK (prendido IN (0, 1)),
    avisar           INTEGER NOT NULL DEFAULT 0 CHECK (avisar IN (0, 1)),
    actualizado      TEXT NOT NULL
);

-- Las etiquetas con el Vigilante prendido (sin fila: apagado, así viene). Solo se vigilan los chats que Claude puede
-- leer y que tienen al menos una de estas etiquetas; Personal nunca. Sin llave a etiquetas, como claude_etiquetas
-- (0025): se cruza siempre con etiquetas.
CREATE TABLE claude_vigilante_etiquetas (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    etiqueta_id      TEXT NOT NULL,
    prendida         TEXT NOT NULL,   -- desde cuándo
    PRIMARY KEY (organizacion_id, etiqueta_id)
);

-- Hasta dónde leyó el Vigilante lo nuevo de cada chat (la fecha del último mensaje ya revisado): lo mismo no se le
-- pasa dos veces.
CREATE TABLE claude_revisados (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_id          TEXT NOT NULL,   -- wa_chats.id
    hasta            TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, chat_id)
);

-- 4. Las consultas del Vigilante también se cuentan (uso 'vigilante' para leer, con Haiku, y 'borrador' para
--    escribir, con Opus). Desde la versión 3.4 no hay tope del día (n.º 397): la cuenta solo se muestra («hoy: N
--    consultas»).
CREATE TABLE claude_consultas_nueva (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    fecha            TEXT NOT NULL,   -- ISO 8601 en UTC
    uso              TEXT NOT NULL CHECK (uso IN ('panel', 'resumen', 'lista', 'vigilante', 'borrador'))
);
INSERT INTO claude_consultas_nueva SELECT id, organizacion_id, fecha, uso FROM claude_consultas;
DROP TABLE claude_consultas;
ALTER TABLE claude_consultas_nueva RENAME TO claude_consultas;
CREATE INDEX claude_consultas_por_fecha ON claude_consultas (organizacion_id, fecha);
