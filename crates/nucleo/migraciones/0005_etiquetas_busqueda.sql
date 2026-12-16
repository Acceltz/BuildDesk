-- 0005 · Etiquetas propias, buscador, archivos a pedido y correo archivado (paso 4.1, pedido del usuario:
-- también para uso personal). NUNCA se edita una vez corrida.

-- Etiquetas que crea el usuario (Personal, Bancos, Familia…), para correos y chats.
CREATE TABLE etiquetas (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    nombre           TEXT NOT NULL,
    creada           TEXT NOT NULL,
    UNIQUE (organizacion_id, nombre)
);

-- «Si viene de tal correo o dominio, o dice tal palabra → tal etiqueta» (para correos).
CREATE TABLE etiqueta_reglas (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    etiqueta_id      TEXT NOT NULL REFERENCES etiquetas(id),
    tipo             TEXT NOT NULL CHECK (tipo IN ('remitente', 'dominio', 'palabra')),
    valor            TEXT NOT NULL,
    creada           TEXT NOT NULL
);

-- Qué tiene cada etiqueta. `origen`: la puso una regla, el usuario o (más adelante) Claude.
CREATE TABLE etiquetados (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    etiqueta_id      TEXT NOT NULL REFERENCES etiquetas(id),
    objeto_tipo      TEXT NOT NULL CHECK (objeto_tipo IN ('correo', 'wa_chat')),
    objeto_id        TEXT NOT NULL,
    origen           TEXT NOT NULL CHECK (origen IN ('regla', 'manual', 'claude')),
    creado           TEXT NOT NULL,
    PRIMARY KEY (etiqueta_id, objeto_tipo, objeto_id)
);
CREATE INDEX etiquetados_por_objeto ON etiquetados (organizacion_id, objeto_tipo, objeto_id);

-- Buscador de texto en correos y mensajes (FTS5 de SQLite; sin tildes ni mayúsculas). Propio de SQLite,
-- como los disparadores de la 0001: en PostgreSQL será una columna tsvector. Se llena solo al guardar.
CREATE VIRTUAL TABLE busqueda USING fts5(
    organizacion_id UNINDEXED,
    tipo UNINDEXED,          -- correo o wa
    objeto_id UNINDEXED,     -- id en correos o en wa_mensajes
    fecha UNINDEXED,
    quien,                   -- dirección o número, y nombre
    titulo,                  -- asunto del correo o nombre del chat
    texto,
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TRIGGER busqueda_correo AFTER INSERT ON correos BEGIN
    INSERT INTO busqueda (organizacion_id, tipo, objeto_id, fecha, quien, titulo, texto)
    VALUES (new.organizacion_id, 'correo', new.id, new.fecha,
            COALESCE(new.remitente, '') || ' ' || COALESCE(new.remitente_nombre, ''),
            COALESCE(new.asunto, ''), COALESCE(new.texto, ''));
END;

CREATE TRIGGER busqueda_wa AFTER INSERT ON wa_mensajes BEGIN
    INSERT INTO busqueda (organizacion_id, tipo, objeto_id, fecha, quien, titulo, texto)
    VALUES (new.organizacion_id, 'wa', new.id, new.fecha,
            new.remitente || ' ' || COALESCE(new.remitente_nombre, ''),
            COALESCE((SELECT nombre FROM wa_chats WHERE id = new.chat_id), ''), new.texto);
END;

-- Lo que ya estaba guardado.
INSERT INTO busqueda (organizacion_id, tipo, objeto_id, fecha, quien, titulo, texto)
SELECT organizacion_id, 'correo', id, fecha,
       COALESCE(remitente, '') || ' ' || COALESCE(remitente_nombre, ''), COALESCE(asunto, ''), COALESCE(texto, '')
FROM correos;
INSERT INTO busqueda (organizacion_id, tipo, objeto_id, fecha, quien, titulo, texto)
SELECT m.organizacion_id, 'wa', m.id, m.fecha, m.remitente || ' ' || COALESCE(m.remitente_nombre, ''),
       COALESCE(c.nombre, ''), m.texto
FROM wa_mensajes m JOIN wa_chats c ON c.id = m.chat_id;

-- Archivos de WhatsApp que se bajan solo si el usuario los pide (chats que no son de trabajo, o muy grandes).
ALTER TABLE wa_adjuntos ADD COLUMN a_pedido INTEGER NOT NULL DEFAULT 0 CHECK (a_pedido IN (0, 1));
-- La huella que el canal dice que tiene el archivo antes de bajarlo (si la sabe).
ALTER TABLE wa_adjuntos ADD COLUMN huella_canal TEXT;
-- Un archivo que ya está guardado (reenviado a varios grupos) no se vuelve a bajar ni a guardar.
CREATE INDEX wa_adjuntos_por_huella ON wa_adjuntos (organizacion_id, huella);
-- Antes solo se guardaban los chats de trabajo; ahora todos (ver la revisión de WhatsApp).

-- El correo archivado (en Gmail, «Todos»; en otros, «Archivo») tiene su propio punto de lectura.
-- SQLite no cambia un CHECK: la tabla se rehace igual, con 'archivo' permitido.
CREATE TABLE cuentas_carpetas_nueva (
    cuenta_id        TEXT NOT NULL REFERENCES cuentas_correo(id),
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    carpeta          TEXT NOT NULL CHECK (carpeta IN ('recibidos', 'enviados', 'archivo')),
    uidvalidity      INTEGER,
    ultimo_uid       INTEGER,
    enlace_delta     TEXT,
    actualizada      TEXT NOT NULL,
    PRIMARY KEY (cuenta_id, carpeta)
);
INSERT INTO cuentas_carpetas_nueva SELECT cuenta_id, organizacion_id, carpeta, uidvalidity, ultimo_uid,
    enlace_delta, actualizada FROM cuentas_carpetas;
DROP TABLE cuentas_carpetas;
ALTER TABLE cuentas_carpetas_nueva RENAME TO cuentas_carpetas;
