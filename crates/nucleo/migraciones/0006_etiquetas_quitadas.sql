-- Revisión del paso 4.1b (08-decisiones n.º 107).

-- Una etiqueta que el usuario quitó a mano no vuelve a ponerla una regla.
CREATE TABLE etiquetas_quitadas (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    etiqueta_id      TEXT NOT NULL REFERENCES etiquetas(id),
    objeto_tipo      TEXT NOT NULL CHECK (objeto_tipo IN ('correo', 'wa_chat')),
    objeto_id        TEXT NOT NULL,
    quitada          TEXT NOT NULL,
    PRIMARY KEY (etiqueta_id, objeto_tipo, objeto_id)
);

-- Un grupo que cambia de nombre se sigue encontrando por el nombre nuevo.
CREATE TRIGGER busqueda_wa_nombre AFTER UPDATE OF nombre ON wa_chats
WHEN COALESCE(old.nombre, '') <> COALESCE(new.nombre, '') BEGIN
    UPDATE busqueda SET titulo = COALESCE(new.nombre, '')
    WHERE tipo = 'wa' AND objeto_id IN (SELECT id FROM wa_mensajes WHERE chat_id = new.id);
END;
