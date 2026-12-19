-- 0047 · Versión 0.4.4 (historial): lo hablado con Claude que pasa al Historial y el uso de tokens que no se borra.
-- NUNCA se edita una vez corrida. Mismas reglas que la 0001: UUID y fechas en texto (ISO 8601, UTC),
-- organizacion_id en todas.
--
-- 1. Cada vez que lo hablado en una conversación de Claude (la principal o la de una etiqueta) pasa al Historial: al
--    tocar «Cerrar tema» (`cerrar`) o cuando Claude Code resume solo la conversación (`compactar`). Lo hablado queda
--    completo en `archivo` (relativo a la carpeta de datos: `claude-historial/<conversación>/<AAAA-MM-DD>-<tema>.md`)
--    y en la base: nada se borra. `tema` es lo primero que preguntó el usuario (corto) y `resumen` lo que BuildDesk
--    le cuenta a Claude de ese tema al empezar otra sesión (sin llamar a Claude). Sin llave a claude_conversaciones a
--    propósito, como chat_id en la 0015.
CREATE TABLE claude_historial (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    conversacion_id  TEXT NOT NULL,
    motivo           TEXT NOT NULL CHECK (motivo IN ('cerrar', 'compactar')),
    archivo          TEXT NOT NULL,
    tema             TEXT NOT NULL DEFAULT '',
    resumen          TEXT NOT NULL DEFAULT '',
    desde            TEXT NOT NULL,   -- la fecha del primer mensaje
    hasta            TEXT NOT NULL,   -- la del último
    creado           TEXT NOT NULL
);
CREATE INDEX claude_historial_por_conversacion ON claude_historial (organizacion_id, conversacion_id, creado);

-- 2. Los mensajes que ya están en el Historial (claude_historial.id): se ven plegados («Tema cerrado el …») y no van a
--    Claude cuando empieza otra sesión. NULL: el tema abierto.
ALTER TABLE claude_mensajes ADD COLUMN historial_id TEXT;

-- 3. El uso de tokens ya no se borra a los 100 días (pedido del usuario: «me gustaria ver hacia atras lo que me he
--    gastado»). La 0.4.3 solo contaba desde el primero del mes o hace 31 días: cada .jsonl de Claude Code que siga en
--    el PC se vuelve a leer una vez desde el principio (cada mensaje se cuenta una sola vez: `claude_uso.id`), para
--    traer lo de antes que todavía esté.
UPDATE claude_uso_archivos SET leido = 0;
