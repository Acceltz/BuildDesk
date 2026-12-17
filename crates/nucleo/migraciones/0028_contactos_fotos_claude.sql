-- 0028 · Versión 3.3. NUNCA se edita una vez corrida. Mismas reglas que la 0001: UUID y fechas en texto,
-- organizacion_id en todas las tablas.

-- 1. Los nombres de los contactos de WhatsApp (08-decisiones, n.º 389). Lo que se sabe de cada contacto por cada
--    número propio (dos números propios con el mismo contacto no se mezclan): el nombre de la agenda del celular,
--    el del chat que manda WhatsApp y el que la persona se puso. `jid` y `alterno` son sus dos formas (el número
--    «…@s.whatsapp.net» y el identificador interno «…@lid»): el chat puede estar con una y la agenda con la otra.
CREATE TABLE wa_contactos (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    propio           TEXT NOT NULL,   -- el número propio que lo conoce (solo dígitos; '' si no se supo)
    jid              TEXT NOT NULL,
    alterno          TEXT,
    agenda           TEXT,
    nombre_chat      TEXT,
    pushname         TEXT,
    actualizado      TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, propio, jid)
);
CREATE INDEX wa_contactos_por_alterno ON wa_contactos (organizacion_id, alterno);
CREATE INDEX wa_contactos_por_jid ON wa_contactos (organizacion_id, jid);

-- Cuándo se repasó la agenda de un número (una vez, para traer los nombres sin volver a vincular).
ALTER TABLE wa_cuentas ADD COLUMN contactos_repasados TEXT;

-- 2. Las fotos de perfil de los chats (n.º 392): la versión chica, en datos\whatsapp\fotos\<número>\. `archivo`
--    NULL: no tiene foto o es privada (no se vuelve a pedir en cada arranque).
CREATE TABLE wa_fotos (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    cuenta_id        TEXT NOT NULL,
    jid              TEXT NOT NULL,   -- el chat para WhatsApp (sin el número propio que se le pone detrás)
    archivo          TEXT,
    foto_id          TEXT,
    revisada         TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, cuenta_id, jid)
);
CREATE INDEX wa_fotos_por_jid ON wa_fotos (organizacion_id, jid);

-- 3. «Claude puede leer este chat» (n.º 393): el usuario lo prende en un chat personal o sin decidir y se queda
--    prendido aunque cambie la marca, hasta que él lo apague. Claude lo ve como uno de trabajo (vista claude_chats).
ALTER TABLE wa_chats ADD COLUMN claude_lee INTEGER NOT NULL DEFAULT 0 CHECK (claude_lee IN (0, 1));

DROP VIEW claude_chats;
CREATE VIEW claude_chats AS
SELECT w.* FROM wa_chats w
WHERE w.claude_lee = 1
   OR (w.marca = 'trabajo' AND NOT EXISTS (
        SELECT 1 FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
        WHERE x.organizacion_id = w.organizacion_id AND x.objeto_tipo = 'wa_chat' AND x.objeto_id = w.id
          AND LOWER(e.nombre) = 'personal'));
