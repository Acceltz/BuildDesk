-- Paso 4.3b: personas (una ficha que junta su correo y su WhatsApp), correos a cargo de alguien del equipo con
-- su nota, y chats vigilados con aviso de Windows. Decisiones 122-127. NUNCA se edita una vez corrida.

-- Una persona: su nombre, si es del equipo (se le pueden poner correos a cargo) y una nota.
CREATE TABLE personas (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    nombre           TEXT NOT NULL,
    equipo           INTEGER NOT NULL DEFAULT 0 CHECK (equipo IN (0, 1)),
    nota             TEXT,
    creada           TEXT NOT NULL
);

-- Sus direcciones de correo (en minúsculas) y números de WhatsApp. Cada uno es de una sola persona.
-- origen: auto (el Tablero lo juntó solo), manual (el usuario) o claude (propuesta aceptada).
CREATE TABLE persona_contactos (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    persona_id       TEXT NOT NULL REFERENCES personas(id) ON DELETE CASCADE,
    tipo             TEXT NOT NULL CHECK (tipo IN ('correo', 'wa')),
    valor            TEXT NOT NULL,
    origen           TEXT NOT NULL CHECK (origen IN ('auto', 'manual', 'claude')),
    creado           TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, tipo, valor)
);
CREATE INDEX persona_contactos_por_persona ON persona_contactos (persona_id);

-- Números de celular que cada remitente pone en la firma de sus correos (los últimos 10 dígitos), uno por correo
-- donde aparece (una firma se repite; un número mencionado una vez, no), para juntarlo solo con su WhatsApp. Se
-- llena de a poco: `avances` dice hasta qué correo se leyó.
CREATE TABLE telefonos_en_firmas (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    numero           TEXT NOT NULL,
    remitente        TEXT NOT NULL,
    correo_id        TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, numero, remitente, correo_id)
);
-- Para leer las firmas por partes sin ordenar todo el correo cada vez.
CREATE INDEX correos_por_creado ON correos (organizacion_id, creado, id);
-- Para saber quién escribe por WhatsApp sin recorrer todos los mensajes.
CREATE INDEX wa_mensajes_por_remitente ON wa_mensajes (organizacion_id, mio, remitente);
CREATE TABLE avances (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    que              TEXT NOT NULL,
    hasta            TEXT NOT NULL,     -- «creado» del último correo leído
    hasta_id         TEXT NOT NULL,     -- y su id (varios se guardan en el mismo segundo)
    PRIMARY KEY (organizacion_id, que)
);

-- Un correo a cargo de alguien del equipo, y una nota del usuario.
ALTER TABLE correos ADD COLUMN a_cargo TEXT REFERENCES personas(id);
ALTER TABLE correos ADD COLUMN nota TEXT;
CREATE INDEX correos_a_cargo ON correos (organizacion_id, a_cargo);

-- Chats vigilados: cada mensaje nuevo de otro avisa con un aviso de Windows. avisado_hasta: el orden de llegada
-- a la base (rowid de wa_mensajes) del último mensaje avisado; así avisa todo lo que llega después aunque su fecha
-- sea anterior (salvo el historial viejo, de hace más de un día).
-- shortcut: rowid es de SQLite; al pasar a PostgreSQL será una columna de secuencia en wa_mensajes.
ALTER TABLE wa_chats ADD COLUMN vigilado INTEGER NOT NULL DEFAULT 0 CHECK (vigilado IN (0, 1));
ALTER TABLE wa_chats ADD COLUMN avisado_hasta INTEGER;

-- Claude también puede proponer de quién es un chat (tipo persona: valor = la dirección de correo).
CREATE TABLE propuestas_nueva (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    objeto_tipo      TEXT NOT NULL CHECK (objeto_tipo IN ('correo', 'wa_chat')),
    objeto_id        TEXT NOT NULL,
    tipo             TEXT NOT NULL CHECK (tipo IN ('respuesta', 'contrato', 'etiqueta', 'prioridad', 'persona')),
    valor            TEXT NOT NULL,
    motivo           TEXT,
    estado           TEXT NOT NULL DEFAULT 'pendiente' CHECK (estado IN ('pendiente', 'aceptada', 'descartada')),
    creada           TEXT NOT NULL,
    resuelta         TEXT
);
INSERT INTO propuestas_nueva SELECT * FROM propuestas;
DROP TABLE propuestas;
ALTER TABLE propuestas_nueva RENAME TO propuestas;
CREATE INDEX propuestas_por_estado ON propuestas (organizacion_id, estado, creada);
