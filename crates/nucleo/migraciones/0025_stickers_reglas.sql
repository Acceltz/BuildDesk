-- 0025 · Stickers, editar y borrar (paso 4.6e, segunda parte). NUNCA se edita una vez corrida.
-- Todo lo que sale sigue detrás del interruptor de envío ([envio] prendido, apagado de fábrica).

-- Los stickers que el usuario le deja mandar a Claude en la regla de un chat. Claude escoge por el nombre que le
-- puso el usuario («gracias», «listo»); el archivo (.webp) se guarda aquí mismo, así sigue sirviendo aunque se
-- borre el chat de donde salió.
CREATE TABLE wa_reglas_stickers (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_jid         TEXT NOT NULL,   -- = wa_reglas_claude.chat_jid
    nombre           TEXT NOT NULL,
    huella           TEXT NOT NULL,   -- SHA-256 del archivo
    archivo          BLOB NOT NULL,
    creado           TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, chat_jid, nombre),
    UNIQUE (organizacion_id, chat_jid, huella)
);

-- El id en WhatsApp de lo que salió por una regla: Claude solo puede corregir lo que él mismo mandó.
ALTER TABLE wa_claude_respuestas ADD COLUMN mensaje TEXT;
