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

-- Cuántas veces se empezó a pasar a texto sin terminar. Se sube antes de llamar a Whisper y vuelve a 0 al cerrar
-- bien el Tablero: si al buscar el siguiente ya va en 1, el programa se cayó con ese audio y queda «fallo» (no se
-- reintenta en cada arranque).
ALTER TABLE wa_mensajes ADD COLUMN transcripcion_intentos INTEGER NOT NULL DEFAULT 0;

-- El texto del audio entra al buscador en LA MISMA fila del mensaje (texto del mensaje + lo que dice el audio): una
-- sola fila por mensaje, que se borra y se cambia como las demás. Quien cambie el texto de esa fila (por ejemplo al
-- editar un mensaje) debe conservar la transcripción: texto = TRIM(COALESCE(texto, '') || ' ' ||
-- COALESCE(transcripcion, '')). objeto_id no tiene índice en el buscador: esto lo recorre (como 0006 al cambiar el
-- nombre de un chat), una vez por audio, en el servicio y por detrás.
CREATE TRIGGER busqueda_wa_audio AFTER UPDATE OF transcripcion ON wa_mensajes
WHEN COALESCE(old.transcripcion, '') <> COALESCE(new.transcripcion, '')
BEGIN
    UPDATE busqueda SET texto = TRIM(COALESCE(new.texto, '') || ' ' || COALESCE(new.transcripcion, ''))
    WHERE tipo = 'wa' AND objeto_id = new.id;
END;
