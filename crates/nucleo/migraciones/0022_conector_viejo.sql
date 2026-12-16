-- 0022 · Paso 4.5h: lo que le faltaba al Tablero del conector viejo de WhatsApp se trae una sola vez con «juntar».
-- NUNCA se edita una vez corrida.

-- Cada mensaje que entregó el conector viejo queda anotado en wa_juntados con origen 'conector' (su clave: el id
-- de WhatsApp), así se sabe qué vino de ahí y traerlo otra vez no repite nada. SQLite no deja cambiar un CHECK: la
-- tabla se rehace igual, con el valor nuevo. (En wa_mensajes lo nuevo del conector queda con origen 'motor', como
-- todo lo que el conector trajo antes: tiene su id de WhatsApp de verdad; ver la 0019.)
CREATE TABLE wa_juntados_nueva (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_id          TEXT NOT NULL REFERENCES wa_chats(id) ON DELETE CASCADE,
    origen           TEXT NOT NULL CHECK (origen IN ('motor', 'exportacion', 'cable', 'conector')),
    clave            TEXT NOT NULL,
    mensaje_id       TEXT NOT NULL REFERENCES wa_mensajes(id) ON DELETE CASCADE,
    creado           TEXT NOT NULL,
    PRIMARY KEY (chat_id, origen, clave)
);
INSERT INTO wa_juntados_nueva (organizacion_id, chat_id, origen, clave, mensaje_id, creado)
SELECT organizacion_id, chat_id, origen, clave, mensaje_id, creado FROM wa_juntados;
DROP TABLE wa_juntados;
ALTER TABLE wa_juntados_nueva RENAME TO wa_juntados;
CREATE INDEX wa_juntados_por_mensaje ON wa_juntados (mensaje_id);
