-- 0043 · Versión 0.4.3: qué Claude está conectado, su nombre, «Reconectar Claude» y el uso de tokens. NUNCA se edita
-- una vez corrida. Mismas reglas que la 0001: UUID y fechas en texto (ISO 8601, UTC), organizacion_id en todas.
--
-- 1. Cada cuenta de Claude que BuildDesk vio (el `oauthAccount` de `.claude.json` de la cuenta de Windows que lo
--    abrió; nunca las credenciales). `id` es el accountUuid de Claude; `nombre` lo pone el usuario («Claude de la
--    oficina»); `windows` es la cuenta de Windows donde se vio la última vez. `limite_*`: lo último que Claude Code
--    dijo del límite semanal del plan (el evento `rate_limit_event` de stream-json): la parte usada (0 a 1), cuándo se
--    renueva, cuándo se supo y su estado («allowed», «rejected»…).
CREATE TABLE claude_cuentas (
    id                   TEXT NOT NULL,
    organizacion_id      TEXT NOT NULL REFERENCES organizaciones(id),
    correo               TEXT NOT NULL DEFAULT '',
    organizacion_claude  TEXT NOT NULL DEFAULT '',
    windows              TEXT NOT NULL DEFAULT '',
    nombre               TEXT NOT NULL DEFAULT '',
    visto                TEXT NOT NULL,
    creada               TEXT NOT NULL,
    limite_uso           REAL,
    limite_renueva       TEXT,
    limite_visto         TEXT,
    limite_estado        TEXT,
    PRIMARY KEY (organizacion_id, id)
);

-- 2. Una fila por organización. `activa`: de quién son las sesiones de Claude Code guardadas ahora en la base
--    («<cuenta de Claude>|<cuenta de Windows>»: los archivos de una sesión viven en la carpeta de esa cuenta de
--    Windows). `reconocida`: la cuenta de Claude con que el usuario siguió la última vez (si la de ahora es otra,
--    sale la franja «¿Reconectar?»).
CREATE TABLE claude_cuenta_estado (
    organizacion_id  TEXT PRIMARY KEY REFERENCES organizaciones(id),
    activa           TEXT,
    reconocida       TEXT
);

-- 3. Las sesiones de Claude Code apartadas al cambiar de cuenta: así ninguna conversación hace `--resume` de una
--    sesión de otra cuenta y, al volver a esa cuenta, cada una retoma la suya. `tabla`: de dónde salió
--    (claude_conversaciones, claude_agentes o propuestas); `dueno`: como `activa`.
CREATE TABLE claude_sesiones_apartadas (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    tabla            TEXT NOT NULL CHECK (tabla IN ('conversacion', 'agente', 'propuesta')),
    fila_id          TEXT NOT NULL,
    dueno            TEXT NOT NULL,
    sesion           TEXT NOT NULL,
    apartada         TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, tabla, fila_id, dueno)
);

-- 4. El uso de tokens, solo números (nunca texto de las conversaciones): un mensaje de Claude por fila, contado una
--    vez (`id` = message.id:requestId de los .jsonl de Claude Code; lo de `claude -p` sin sesión, `<sesión>:resultado`).
--    `carpeta` es solo el nombre corto de la carpeta donde corrió (nunca la ruta); `tipo` quién gastó (orquestador,
--    etiqueta, agente, vigilante, lista, reglas, resumen, clasificar o terminal); `cuenta` la cuenta de Claude.
--    `cache_escritura_1h` es la parte de `cache_escritura` que va a la caché de una hora (cuesta distinto).
CREATE TABLE claude_uso (
    id                   TEXT NOT NULL,
    organizacion_id      TEXT NOT NULL REFERENCES organizaciones(id),
    fecha                TEXT NOT NULL,
    modelo               TEXT NOT NULL,
    entrada              INTEGER NOT NULL DEFAULT 0,
    salida               INTEGER NOT NULL DEFAULT 0,
    cache_escritura      INTEGER NOT NULL DEFAULT 0,
    cache_escritura_1h   INTEGER NOT NULL DEFAULT 0,
    cache_lectura        INTEGER NOT NULL DEFAULT 0,
    sesion               TEXT NOT NULL DEFAULT '',
    carpeta              TEXT NOT NULL DEFAULT '',
    tipo                 TEXT NOT NULL,
    cuenta               TEXT,
    PRIMARY KEY (organizacion_id, id)
);
CREATE INDEX claude_uso_por_fecha ON claude_uso (organizacion_id, fecha);

-- 5. Hasta dónde se leyó cada .jsonl de Claude Code (para leer solo lo nuevo). `cuenta`: la del evento
--    «session-owner» del archivo, si lo tiene.
CREATE TABLE claude_uso_archivos (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    ruta             TEXT NOT NULL,
    leido            INTEGER NOT NULL DEFAULT 0,
    tamano           INTEGER NOT NULL DEFAULT 0,
    modificado       TEXT NOT NULL DEFAULT '',
    cuenta           TEXT,
    PRIMARY KEY (organizacion_id, ruta)
);
