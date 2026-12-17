-- 0032 · Versión 3.7: el orquestador y sus agentes (decisiones-v37-orquestador.md). NUNCA se edita una vez corrida.
-- Mismas reglas que la 0001: UUID y fechas en texto (ISO 8601, UTC), organizacion_id en todas las tablas.
--
-- 1. Los agentes que despliega el Claude principal (el orquestador) con la herramienta `desplegar_agente` del
--    conector. Cada uno es Claude Code oculto con su propia sesión, tapado a una etiqueta (`etiqueta_id`) o, si no
--    hay etiqueta, a unos chats (`chats`, una lista JSON de wa_chats.id). Corren en fila, como mucho dos a la vez.
--    `pedido`: lo que falta decirle (la tarea al empezar, o lo que el usuario le escribió después); se borra al
--    tomarlo. `modelo`: el de Configuración → Claude al desplegarlo (vacío: el de Claude Code). `archivado`: el
--    usuario lo archivó (sale abajo, en «Anteriores»). Sin llave a etiquetas a propósito: si se borra la etiqueta,
--    el conector del agente no ve nada.
CREATE TABLE claude_agentes (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    etiqueta_id      TEXT,
    chats            TEXT NOT NULL DEFAULT '[]',
    tarea            TEXT NOT NULL,
    estado           TEXT NOT NULL DEFAULT 'en_fila'
                     CHECK (estado IN ('en_fila', 'trabajando', 'espera_usuario', 'terminado', 'fallo', 'detenido')),
    sesion           TEXT,
    creado           TEXT NOT NULL,
    empezado         TEXT,
    terminado        TEXT,
    resumen          TEXT,
    modelo           TEXT NOT NULL DEFAULT '',
    pedido           TEXT,
    archivado        TEXT
);
CREATE INDEX claude_agentes_por_estado ON claude_agentes (organizacion_id, estado, creado);

-- 2. Lo hablado con cada agente: la tarea, lo que el usuario le escribe y el resumen de lo que hizo. Se guarda aquí
--    para verlo aunque la sesión de Claude Code ya no esté en el PC («Antigua»).
CREATE TABLE claude_agentes_mensajes (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    agente_id        TEXT NOT NULL REFERENCES claude_agentes(id) ON DELETE CASCADE,
    rol              TEXT NOT NULL CHECK (rol IN ('usuario', 'claude', 'error')),
    texto            TEXT NOT NULL,
    fecha            TEXT NOT NULL
);
CREATE INDEX claude_agentes_mensajes_por_agente ON claude_agentes_mensajes (agente_id, fecha);

-- 3. Las consultas de los agentes y de «Que Claude proponga» (Por clasificar) también se cuentan.
CREATE TABLE claude_consultas_nueva (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    fecha            TEXT NOT NULL,   -- ISO 8601 en UTC
    uso              TEXT NOT NULL
                     CHECK (uso IN ('panel', 'resumen', 'lista', 'vigilante', 'borrador', 'agente', 'clasificar'))
);
INSERT INTO claude_consultas_nueva SELECT id, organizacion_id, fecha, uso FROM claude_consultas;
DROP TABLE claude_consultas;
ALTER TABLE claude_consultas_nueva RENAME TO claude_consultas;
CREATE INDEX claude_consultas_por_fecha ON claude_consultas (organizacion_id, fecha);
