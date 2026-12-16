-- Paso 4.3a: Claude lee el Tablero (por el conector MCP «tablero mcp») y deja propuestas que el usuario acepta o
-- descarta en la app. Decisiones 117-120.

-- Lo único que Claude puede leer (lo escogió el usuario): lo de trabajo. Correos sin la etiqueta Personal (ni de
-- una conversación en la que algún correo la tenga: la respuesta del usuario a un correo personal también es
-- personal) y chats de trabajo sin la etiqueta Personal. Todas las consultas del conector pasan por estas vistas.
CREATE VIEW claude_correos AS
SELECT c.* FROM correos c
WHERE NOT EXISTS (
    SELECT 1 FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
    WHERE x.organizacion_id = c.organizacion_id AND x.objeto_tipo = 'correo' AND x.objeto_id = c.id
      AND LOWER(e.nombre) = 'personal')
  AND NOT EXISTS (
    SELECT 1 FROM correos o
    JOIN etiquetados x ON x.objeto_tipo = 'correo' AND x.objeto_id = o.id
    JOIN etiquetas e ON e.id = x.etiqueta_id
    WHERE o.organizacion_id = c.organizacion_id AND o.hilo = c.hilo AND LOWER(e.nombre) = 'personal');

CREATE VIEW claude_chats AS
SELECT w.* FROM wa_chats w
WHERE w.marca = 'trabajo' AND NOT EXISTS (
    SELECT 1 FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
    WHERE x.organizacion_id = w.organizacion_id AND x.objeto_tipo = 'wa_chat' AND x.objeto_id = w.id
      AND LOWER(e.nombre) = 'personal');

-- Lo que Claude propone. Nada cambia hasta que el usuario lo acepta; una respuesta aceptada solo se copia (no se
-- envía nada).
CREATE TABLE propuestas (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    objeto_tipo      TEXT NOT NULL CHECK (objeto_tipo IN ('correo', 'wa_chat')),
    objeto_id        TEXT NOT NULL,
    tipo             TEXT NOT NULL CHECK (tipo IN ('respuesta', 'contrato', 'etiqueta', 'prioridad')),
    valor            TEXT NOT NULL,
    motivo           TEXT,
    estado           TEXT NOT NULL DEFAULT 'pendiente' CHECK (estado IN ('pendiente', 'aceptada', 'descartada')),
    creada           TEXT NOT NULL,
    resuelta         TEXT
);
CREATE INDEX propuestas_por_estado ON propuestas (organizacion_id, estado, creada);
