-- 0049 · Versión 0.4.5: el directorio (Contratos › Directorio): quién es quién en cada contrato. Pedido del usuario:
-- «¿voy a poder conectar personas, correos y contratos de manera clara?». NUNCA se edita una vez corrida. Mismas
-- reglas que la 0001: UUID y fechas en texto, organizacion_id en todas las tablas, apto para PostgreSQL.
--
-- Es la primera pieza del plan grande (el contrato al centro; los roles y los permisos llegan después): por eso los
-- nombres ya son los de siempre (participaciones, roles, empresa_dominios). Aquí el rol solo dice quién es quién;
-- todavía no limita lo que nadie ve. La base solo crece: nada se quita ni se renombra.

-- Los roles: los de fábrica (los siembra BuildDesk por organización, `nucleo::directorio::asegurar_roles`: la
-- organización se crea después de las migraciones) y los que escribe el usuario. Más adelante llevarán sus permisos.
CREATE TABLE roles (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    nombre           TEXT NOT NULL,
    de_fabrica       INTEGER NOT NULL DEFAULT 0 CHECK (de_fabrica IN (0, 1)),
    orden            INTEGER NOT NULL DEFAULT 1000,   -- los de fábrica en su orden; los propios después
    creado           TEXT NOT NULL,
    UNIQUE (organizacion_id, nombre)
);

-- Una persona en un contrato: por qué empresa (opcional), con qué rol (opcional) y desde/hasta cuándo (opcionales,
-- AAAA-MM-DD). Una persona puede estar en varios contratos, por varias empresas, con un rol distinto en cada uno.
-- origen: manual (el usuario) o claude (lo pidió el usuario a Claude).
CREATE TABLE participaciones (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    persona_id       TEXT NOT NULL REFERENCES personas(id) ON DELETE CASCADE,
    contrato_id      TEXT NOT NULL REFERENCES contratos(id) ON DELETE CASCADE,
    empresa_id       TEXT REFERENCES empresas(id) ON DELETE SET NULL,
    rol_id           TEXT REFERENCES roles(id) ON DELETE SET NULL,
    desde            TEXT,
    hasta            TEXT,
    origen           TEXT NOT NULL DEFAULT 'manual' CHECK (origen IN ('manual', 'claude')),
    creada           TEXT NOT NULL
);
CREATE INDEX participaciones_por_persona ON participaciones (organizacion_id, persona_id);
CREATE INDEX participaciones_por_contrato ON participaciones (organizacion_id, contrato_id);

-- El dominio de correo de una empresa (constructora.example): un correo de ahí se reconoce por la empresa aunque la
-- persona no esté en el directorio. Nunca uno de correo gratis (gmail, hotmail…): lo revisa BuildDesk al guardarlo.
CREATE TABLE empresa_dominios (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    dominio          TEXT NOT NULL,   -- en minúsculas, sin «@»
    empresa_id       TEXT NOT NULL REFERENCES empresas(id) ON DELETE CASCADE,
    creado           TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, dominio)
);

-- La empresa habitual de una persona (la que se le propone al ponerla en un contrato).
ALTER TABLE personas ADD COLUMN empresa_id TEXT REFERENCES empresas(id) ON DELETE SET NULL;
