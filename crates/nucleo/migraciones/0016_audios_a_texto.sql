-- 0016 · Paso 4.5f: los audios de los chats de trabajo pasados a texto en este PC (Whisper). NUNCA se edita una
-- vez corrida.

-- El texto va en la misma fila del mensaje: si el mensaje se borra, su texto se va con él.
-- transcripcion_estado: NULL = todavía no (o el chat no es de trabajo); 'hecha' = transcripcion tiene el texto
-- (puede quedar vacío si no se oye nada); 'fallo' = no se pudo y no se vuelve a intentar solo.
ALTER TABLE wa_mensajes ADD COLUMN transcripcion TEXT;
ALTER TABLE wa_mensajes ADD COLUMN transcripcion_estado TEXT
    CHECK (transcripcion_estado IN ('hecha', 'fallo'));

-- Los audios que faltan, del más nuevo al más viejo, sin recorrer todos los mensajes.
CREATE INDEX wa_mensajes_audios_pendientes ON wa_mensajes (organizacion_id, fecha)
    WHERE tipo = 'audio' AND transcripcion_estado IS NULL;

-- El texto del audio entra al buscador como una fila más del mismo mensaje (mismo objeto_id): así se encuentra y
-- lleva al mismo mensaje. Se agrega en vez de cambiar la fila del mensaje porque buscar esa fila recorrería todo
-- el buscador. Quien borre un mensaje borra sus filas del buscador por objeto_id (todas).
CREATE TRIGGER busqueda_wa_audio AFTER UPDATE OF transcripcion ON wa_mensajes
WHEN old.transcripcion IS NULL AND COALESCE(new.transcripcion, '') <> ''
BEGIN
    INSERT INTO busqueda (organizacion_id, tipo, objeto_id, fecha, quien, titulo, texto)
    VALUES (new.organizacion_id, 'wa', new.id, new.fecha,
            new.remitente || ' ' || COALESCE(new.remitente_nombre, ''),
            COALESCE((SELECT nombre FROM wa_chats WHERE id = new.chat_id), ''), new.transcripcion);
END;
