-- 0001 · Tablas del núcleo.
-- NUNCA se edita una migración que ya corrió: los cambios van en una migración nueva con su prueba.
-- Pensado para pasar a PostgreSQL: id UUID en texto, fechas ISO 8601 en texto, organizacion_id
-- en todas las tablas y sin tipos propios de SQLite. Lo único propio de SQLite son los dos
-- disparadores de auditoría (al exportar se escriben en la sintaxis de PostgreSQL).
-- Las tablas de correo y de WhatsApp llegan en sus propias migraciones (pasos 2 y 3).

CREATE TABLE organizaciones (
    id      TEXT PRIMARY KEY,
    nombre  TEXT NOT NULL,
    creada  TEXT NOT NULL
);

CREATE TABLE empresas (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    nombre           TEXT NOT NULL,
    nit              TEXT,
    tipo             TEXT NOT NULL DEFAULT 'empresa'
                     CHECK (tipo IN ('empresa', 'consorcio', 'union_temporal')),
    creada           TEXT NOT NULL,
    UNIQUE (organizacion_id, nit)
);

CREATE TABLE contratos (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    empresa_id       TEXT REFERENCES empresas(id),
    codigo           TEXT NOT NULL,
    nombre           TEXT NOT NULL,
    lado             TEXT NOT NULL CHECK (lado IN ('obra', 'interventoria')),
    estado           TEXT NOT NULL DEFAULT 'activo'
                     CHECK (estado IN ('activo', 'terminado', 'liquidado')),
    creado           TEXT NOT NULL,
    UNIQUE (organizacion_id, codigo)
);

-- Festivos de Colombia (Ley 51 de 1983). Los carga el servicio por año; no van en el código de los módulos.
CREATE TABLE festivos (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    fecha            TEXT NOT NULL,   -- AAAA-MM-DD
    nombre           TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, fecha)
);

-- Lo que la app no pudo decidir sola (de qué contrato es un correo, si un chat es de trabajo).
CREATE TABLE preguntas (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    tipo             TEXT NOT NULL,
    objeto_tipo      TEXT NOT NULL,   -- correo, wa_chat, ...
    objeto_id        TEXT NOT NULL,
    texto            TEXT NOT NULL,
    opciones         TEXT,            -- JSON con las opciones sugeridas
    respuesta        TEXT,
    estado           TEXT NOT NULL DEFAULT 'abierta'
                     CHECK (estado IN ('abierta', 'respondida', 'descartada')),
    creada           TEXT NOT NULL,
    respondida       TEXT
);
CREATE INDEX preguntas_por_estado ON preguntas (organizacion_id, estado);

-- Plazos que arranca un correo o un mensaje. Quedan «por_revisar» hasta que una persona los confirma.
CREATE TABLE plazos (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    contrato_id      TEXT REFERENCES contratos(id),
    origen_tipo      TEXT NOT NULL,   -- correo, wa_mensaje, manual
    origen_id        TEXT,
    descripcion      TEXT NOT NULL,
    fundamento       TEXT,            -- p. ej. «Ley 1755 de 2015, art. 14»
    desde            TEXT NOT NULL,   -- AAAA-MM-DD
    dias             INTEGER NOT NULL CHECK (dias >= 0),
    tipo_dias        TEXT NOT NULL CHECK (tipo_dias IN ('habiles', 'calendario')),
    vence            TEXT NOT NULL,   -- AAAA-MM-DD
    estado           TEXT NOT NULL DEFAULT 'por_revisar'
                     CHECK (estado IN ('por_revisar', 'confirmado', 'cumplido', 'descartado')),
    creado           TEXT NOT NULL
);
CREATE INDEX plazos_por_vencimiento ON plazos (organizacion_id, estado, vence);

-- Auditoría: solo se agrega.
CREATE TABLE auditoria (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    fecha            TEXT NOT NULL,
    actor            TEXT NOT NULL,   -- servicio, usuario, claude
    accion           TEXT NOT NULL,
    objeto_tipo      TEXT,
    objeto_id        TEXT,
    detalle          TEXT
);
CREATE INDEX auditoria_por_fecha ON auditoria (organizacion_id, fecha);

CREATE TRIGGER auditoria_no_se_cambia BEFORE UPDATE ON auditoria
BEGIN
    SELECT RAISE(ABORT, 'la auditoria solo se agrega');
END;

CREATE TRIGGER auditoria_no_se_borra BEFORE DELETE ON auditoria
BEGIN
    SELECT RAISE(ABORT, 'la auditoria solo se agrega');
END;
