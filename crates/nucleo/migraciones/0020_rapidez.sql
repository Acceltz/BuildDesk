-- 0020 · Paso 4.6a: rapidez con una base grande (prueba de carga: 150.000 correos y 600.000 mensajes). NUNCA se
-- edita una vez corrida. Con una base así tarda un rato la primera vez (llena la tabla de filas del buscador y un
-- índice nuevo de los correos); después ya no.

-- 1. Qué es cada fila del buscador y de qué fecha, en una tabla pequeña. Ordenar lo encontrado por fecha leía la
--    fila entera del buscador (con todo el texto) de cada resultado: con una palabra común, cientos de miles de
--    filas (de 1,5 s a más de 40 s). Con esta tabla se ordena sin leer los textos, y borrar un correo o un mensaje
--    encuentra su fila del buscador sin recorrerlo entero.
CREATE TABLE busqueda_filas (
    fila             INTEGER PRIMARY KEY,   -- rowid en `busqueda`
    organizacion_id  TEXT NOT NULL,
    tipo             TEXT NOT NULL,         -- correo o wa
    objeto_id        TEXT NOT NULL,
    fecha            TEXT
);
CREATE INDEX busqueda_filas_por_objeto ON busqueda_filas (objeto_id, tipo);
INSERT INTO busqueda_filas (fila, organizacion_id, tipo, objeto_id, fecha)
SELECT rowid, organizacion_id, tipo, objeto_id, fecha FROM busqueda;

-- 2. Cambiarle el nombre a un chat ya no reescribe el buscador de todos sus mensajes (con un grupo de 50.000
--    mensajes tardaba de 15 s a un minuto, con la base trabada). Los nombres de los chats van en su propio buscador,
--    pequeño (una fila por chat). Cada mensaje sigue entrando con el nombre que tenía el chat ese día (así «nombre
--    del chat + palabra» encuentra el mensaje); al cambiar el nombre, los ya guardados conservan el que tenían, el
--    nombre nuevo se encuentra en el buscador de los chats y la pantalla muestra el nombre de hoy.
DROP TRIGGER busqueda_wa_nombre;
DROP TRIGGER busqueda_wa;
CREATE TRIGGER busqueda_wa AFTER INSERT ON wa_mensajes BEGIN
    INSERT INTO busqueda (organizacion_id, tipo, objeto_id, fecha, quien, titulo, texto)
    VALUES (new.organizacion_id, 'wa', new.id, new.fecha,
            new.remitente || ' ' || COALESCE(new.remitente_nombre, ''),
            COALESCE((SELECT nombre FROM wa_chats WHERE id = new.chat_id), ''), new.texto);
    INSERT OR REPLACE INTO busqueda_filas (fila, organizacion_id, tipo, objeto_id, fecha)
    VALUES (last_insert_rowid(), new.organizacion_id, 'wa', new.id, new.fecha);
END;
-- El texto de un audio (Whisper, 0016) entra en la misma fila del mensaje, encontrada por `busqueda_filas` (el
-- UPDATE de FTS5 conserva el rowid). Buscarla por objeto_id recorría el buscador entero por cada audio.
CREATE TRIGGER busqueda_wa_audio AFTER UPDATE OF transcripcion ON wa_mensajes
WHEN COALESCE(old.transcripcion, '') <> COALESCE(new.transcripcion, '')
BEGIN
    UPDATE busqueda SET texto = TRIM(COALESCE(new.texto, '') || ' ' || COALESCE(new.transcripcion, ''))
    WHERE rowid IN (SELECT fila FROM busqueda_filas WHERE tipo = 'wa' AND objeto_id = new.id);
END;
DROP TRIGGER busqueda_correo;
CREATE TRIGGER busqueda_correo AFTER INSERT ON correos BEGIN
    INSERT INTO busqueda (organizacion_id, tipo, objeto_id, fecha, quien, titulo, texto)
    VALUES (new.organizacion_id, 'correo', new.id, new.fecha,
            COALESCE(new.remitente, '') || ' ' || COALESCE(new.remitente_nombre, ''),
            COALESCE(new.asunto, ''), COALESCE(new.texto, ''));
    INSERT OR REPLACE INTO busqueda_filas (fila, organizacion_id, tipo, objeto_id, fecha)
    VALUES (last_insert_rowid(), new.organizacion_id, 'correo', new.id, new.fecha);
END;

-- El buscador de los nombres de los chats (FTS5 de SQLite, como `busqueda`; en PostgreSQL será tsvector).
CREATE VIRTUAL TABLE busqueda_chats USING fts5(
    organizacion_id UNINDEXED,
    chat_id UNINDEXED,       -- wa_chats.id
    nombre,
    tokenize = 'unicode61 remove_diacritics 2'
);
INSERT INTO busqueda_chats (organizacion_id, chat_id, nombre)
SELECT organizacion_id, id, COALESCE(nombre, '') FROM wa_chats;

CREATE TRIGGER busqueda_chat_nuevo AFTER INSERT ON wa_chats BEGIN
    INSERT INTO busqueda_chats (organizacion_id, chat_id, nombre)
    VALUES (new.organizacion_id, new.id, COALESCE(new.nombre, ''));
END;

CREATE TRIGGER busqueda_chat_nombre AFTER UPDATE OF nombre ON wa_chats
WHEN COALESCE(old.nombre, '') <> COALESCE(new.nombre, '') BEGIN
    UPDATE busqueda_chats SET nombre = COALESCE(new.nombre, '') WHERE chat_id = new.id;
END;

CREATE TRIGGER busqueda_chat_borrado AFTER DELETE ON wa_chats BEGIN
    DELETE FROM busqueda_chats WHERE chat_id = old.id;
END;

-- 3. «Hoy» y la lista de correos escogen los correos solo con este índice, sin leer cada correo (las columnas que
--    se agregaron después quedan al final de cada fila, detrás del texto: leerlas era leer la base entera; «Hoy»
--    tardaba 50 s). Tiene todo lo que miran los filtros.
CREATE INDEX correos_para_listas ON correos (organizacion_id, fecha, origen, carpeta, prioridad, estado, plazo_id,
                                             cuenta_id, contrato_id, a_cargo, id);
-- El de solo la fecha queda de más (el nuevo empieza igual).
DROP INDEX correos_por_fecha;
