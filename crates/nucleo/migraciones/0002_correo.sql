-- 0002 · Correo (paso 2). NUNCA se edita una vez corrida.
-- Mismas reglas que la 0001: UUID y fechas en texto, organizacion_id en todas las tablas.

-- Una fila por buzón. La clave NO está aquí: `clave` es el nombre del archivo cifrado en claves\.
CREATE TABLE cuentas_correo (
    id                     TEXT PRIMARY KEY,
    organizacion_id        TEXT NOT NULL REFERENCES organizaciones(id),
    direccion              TEXT NOT NULL,
    proveedor              TEXT NOT NULL CHECK (proveedor IN ('microsoft', 'gmail', 'imap')),
    servidor               TEXT,            -- IMAP: servidor y puerto; Microsoft: vacío
    puerto                 INTEGER,
    usuario                TEXT,            -- IMAP: usuario de inicio de sesión (casi siempre la dirección)
    empresa_id             TEXT REFERENCES empresas(id),
    contrato_id            TEXT REFERENCES contratos(id),   -- contrato por defecto de la cuenta
    clave                  TEXT NOT NULL,
    estado                 TEXT NOT NULL DEFAULT 'activa' CHECK (estado IN ('activa', 'pausada', 'error')),
    ultimo_error           TEXT,
    errores_seguidos       INTEGER NOT NULL DEFAULT 0,
    ultima_sincronizacion  TEXT,
    creada                 TEXT NOT NULL,
    UNIQUE (organizacion_id, direccion)
);

-- Hasta dónde se leyó cada carpeta. IMAP: uidvalidity y último UID. Microsoft: enlace delta (o la página siguiente).
CREATE TABLE cuentas_carpetas (
    cuenta_id        TEXT NOT NULL REFERENCES cuentas_correo(id),
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    carpeta          TEXT NOT NULL CHECK (carpeta IN ('recibidos', 'enviados')),
    uidvalidity      INTEGER,
    ultimo_uid       INTEGER,
    enlace_delta     TEXT,
    actualizada      TEXT NOT NULL,
    PRIMARY KEY (cuenta_id, carpeta)
);

-- Un correo una sola vez por organización (su Message-ID), aunque esté en dos buzones propios.
CREATE TABLE correos (
    id                TEXT PRIMARY KEY,
    organizacion_id   TEXT NOT NULL REFERENCES organizaciones(id),
    cuenta_id         TEXT NOT NULL REFERENCES cuentas_correo(id),  -- la que lo recibió (o la primera donde apareció)
    message_id        TEXT NOT NULL,
    carpeta           TEXT NOT NULL CHECK (carpeta IN ('recibidos', 'enviados')),
    remitente         TEXT,
    remitente_nombre  TEXT,
    para              TEXT,
    cc                TEXT,
    asunto            TEXT,
    fecha             TEXT,            -- ISO 8601 en UTC
    texto             TEXT,
    ruta_eml          TEXT NOT NULL,   -- relativa a la carpeta de datos
    enlace_web        TEXT,            -- abrir el original en Outlook web o Gmail
    hilo              TEXT,            -- Message-ID del primer correo de la conversación
    contrato_id       TEXT REFERENCES contratos(id),
    contrato_razon    TEXT,
    prioridad         TEXT CHECK (prioridad IN ('P1', 'P2', 'P3', 'P4')),
    prioridad_razon   TEXT,
    plazo_id          TEXT REFERENCES plazos(id),
    estado            TEXT NOT NULL DEFAULT 'nuevo' CHECK (estado IN ('nuevo', 'leido', 'hecho', 'pospuesto')),
    creado            TEXT NOT NULL,
    UNIQUE (organizacion_id, message_id)
);
CREATE INDEX correos_por_contrato ON correos (organizacion_id, contrato_id, fecha);
CREATE INDEX correos_por_estado ON correos (organizacion_id, estado, prioridad);
CREATE INDEX correos_por_hilo ON correos (organizacion_id, hilo);

-- Dónde está cada correo: «salió de la cuenta A y llegó a la cuenta B».
CREATE TABLE correo_copias (
    correo_id        TEXT NOT NULL REFERENCES correos(id),
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    cuenta_id        TEXT NOT NULL REFERENCES cuentas_correo(id),
    carpeta          TEXT NOT NULL CHECK (carpeta IN ('recibidos', 'enviados')),
    id_servidor      TEXT NOT NULL,    -- UID de IMAP o id de Microsoft
    enlace_web       TEXT,
    creada           TEXT NOT NULL,
    PRIMARY KEY (correo_id, cuenta_id, carpeta)
);

CREATE TABLE adjuntos (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    correo_id        TEXT NOT NULL REFERENCES correos(id),
    nombre           TEXT NOT NULL,
    tamano           INTEGER NOT NULL,
    tipo             TEXT,
    ruta             TEXT NOT NULL,    -- relativa a la carpeta de datos
    huella           TEXT NOT NULL     -- SHA-256 del contenido
);
CREATE INDEX adjuntos_por_correo ON adjuntos (correo_id);
CREATE INDEX adjuntos_por_huella ON adjuntos (organizacion_id, huella);

-- Reglas del usuario. Lo que el usuario corrige se vuelve regla.
CREATE TABLE reglas (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    tipo             TEXT NOT NULL CHECK (tipo IN ('remitente', 'dominio', 'palabra', 'codigo_asunto')),
    valor            TEXT NOT NULL,
    contrato_id      TEXT REFERENCES contratos(id),
    prioridad        TEXT CHECK (prioridad IN ('P1', 'P2', 'P3', 'P4')),
    activa           INTEGER NOT NULL DEFAULT 1 CHECK (activa IN (0, 1)),
    creada           TEXT NOT NULL,
    CHECK (contrato_id IS NOT NULL OR prioridad IS NOT NULL)
);
CREATE INDEX reglas_por_tipo ON reglas (organizacion_id, tipo, activa);
