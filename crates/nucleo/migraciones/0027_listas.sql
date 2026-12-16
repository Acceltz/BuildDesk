-- 0027 · Paso 4.7d: listas para escribirle a muchos (cotizaciones, hojas de vida), sin envío. NUNCA se edita una
-- vez corrida. Los datos de las personas solo quedan aquí (en este PC); «Borrar lista» quita todo lo de la lista.

-- Una lista: para qué es, su etiqueta, qué se saca de cada documento y cómo se le escribe a cada uno.
CREATE TABLE listas (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    nombre           TEXT NOT NULL,
    para_que         TEXT NOT NULL DEFAULT '',
    -- La etiqueta de la lista (de `etiquetas`): los chats y correos de sus filas quedan con ella, y el Claude de esa
    -- etiqueta es el de la lista. Sin llave a propósito: borrar la etiqueta no debe trabarse por una lista.
    etiqueta_id      TEXT NOT NULL,
    modelo           TEXT NOT NULL CHECK (modelo IN ('cotizacion', 'contratacion', 'propio')),
    columnas         TEXT NOT NULL,   -- JSON: las columnas que se sacan de cada documento (además de nombre y contacto)
    caminos          TEXT NOT NULL,   -- JSON: el orden de los caminos (existente, correo, whatsapp, llamar)
    quien_escribe    TEXT NOT NULL DEFAULT '',
    mensaje_base     TEXT NOT NULL DEFAULT '',
    propuesta        TEXT,            -- contratación: quién encaja mejor en cada cargo y por qué (lo propone Claude)
    revisada         TEXT,            -- NULL: el usuario todavía no revisó la tabla (nada sigue hasta revisarla)
    creada           TEXT NOT NULL
);

-- Los documentos de la lista: una copia dentro de la carpeta de datos (la lista no depende de la carpeta original).
CREATE TABLE lista_archivos (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    lista_id         TEXT NOT NULL REFERENCES listas(id),
    nombre           TEXT NOT NULL,   -- el nombre original
    ruta             TEXT NOT NULL,   -- relativa a la carpeta de datos (listas/<lista>/...)
    de_donde         TEXT NOT NULL,   -- de dónde salió (una carpeta, un adjunto de un correo…), para el mensaje
    fecha            TEXT,            -- la del archivo, o la del correo o mensaje que lo trajo
    leido            TEXT,            -- cuándo lo leyó Claude (NULL: falta)
    error            TEXT,            -- por qué no se pudo leer
    creado           TEXT NOT NULL
);
CREATE INDEX lista_archivos_por_lista ON lista_archivos (lista_id);

-- Una fila por persona o empresa. estado: por_revisar, listo (mensaje aprobado), enviado, respondio, descartado.
CREATE TABLE lista_filas (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    lista_id         TEXT NOT NULL REFERENCES listas(id),
    nombre           TEXT NOT NULL,
    contacto         TEXT NOT NULL DEFAULT '',
    telefonos        TEXT NOT NULL DEFAULT '',   -- solo dígitos, con indicativo, separados por coma
    correos          TEXT NOT NULL DEFAULT '',   -- en minúsculas, separados por coma
    origen           TEXT NOT NULL DEFAULT '',   -- de qué archivo(s) o etiqueta salió
    datos            TEXT NOT NULL DEFAULT '{}', -- JSON: columna → valor
    dudoso           TEXT,                       -- lo que no está claro (lo marca Claude o el usuario)
    estado           TEXT NOT NULL DEFAULT 'por_revisar'
                     CHECK (estado IN ('por_revisar', 'listo', 'enviado', 'respondio', 'descartado')),
    chat_id          TEXT,            -- wa_chats.id del chat que ya existe con esta persona
    correo_existente TEXT,            -- dirección con la que ya hay correos
    persona_id       TEXT,            -- su ficha de Personas, si tiene
    whatsapp         TEXT,            -- NULL: sin revisar; '': no tiene; si no, el número que tiene WhatsApp
    camino           TEXT CHECK (camino IN ('chat', 'correo_existente', 'correo', 'whatsapp', 'llamar')),
    camino_propio    INTEGER NOT NULL DEFAULT 0 CHECK (camino_propio IN (0, 1)),  -- lo escogió el usuario
    mensaje          TEXT,
    enviado          TEXT,            -- cuándo se le escribió (a mano, mientras el envío esté apagado)
    respuesta        TEXT,            -- JSON: lo que Claude sacó de lo que respondió
    creada           TEXT NOT NULL
);
CREATE INDEX lista_filas_por_lista ON lista_filas (lista_id);
