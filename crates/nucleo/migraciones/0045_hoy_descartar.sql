-- 0045 · Versión 0.4.4: «Descartar» en Hoy (pedido del usuario: «añade una opcion de descartar en la pestaña de hoy
-- para los pendientes»). NUNCA se edita una vez corrida. Mismas reglas que la 0001: UUID y fechas en texto,
-- organizacion_id en todas las tablas.
--
-- Descartar es otra marca pegada al correo o al chat, como «Terminado» y «Archivado» (0031): saca la fila de Hoy sin
-- contarla como hecha; en Correo y en WhatsApp todo sigue igual. Un chat descartado vuelve solo cuando otra persona
-- escribe algo que pide respuesta después de `fecha` (la misma regla de la 0031); un correo nuevo es otra fila.
-- SQLite no cambia un CHECK: la tabla se rehace con lo mismo, en el mismo orden de columnas, y se copia lo que tenía.
CREATE TABLE claude_resumen_estados_0045 (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    objeto_tipo      TEXT NOT NULL CHECK (objeto_tipo IN ('correo', 'wa_chat')),
    objeto_id        TEXT NOT NULL,
    estado           TEXT NOT NULL CHECK (estado IN ('terminado', 'archivado', 'descartado')),
    fecha            TEXT NOT NULL,   -- cuándo se marcó (ISO 8601, UTC)
    PRIMARY KEY (organizacion_id, objeto_tipo, objeto_id)
);
INSERT INTO claude_resumen_estados_0045 (organizacion_id, objeto_tipo, objeto_id, estado, fecha)
    SELECT organizacion_id, objeto_tipo, objeto_id, estado, fecha FROM claude_resumen_estados;
DROP TABLE claude_resumen_estados;
ALTER TABLE claude_resumen_estados_0045 RENAME TO claude_resumen_estados;
