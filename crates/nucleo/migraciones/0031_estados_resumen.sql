-- 0031 · Versión 3.6: lo que el usuario dio por terminado o archivó (08-decisiones, n.º 418 y 419). NUNCA se edita
-- una vez corrida. Mismas reglas que la 0001: UUID y fechas en texto, organizacion_id en todas las tablas.
--
-- El estado va pegado a la fuente (un correo o un chat), no al texto de un punto del resumen: así vale para el
-- resumen de hoy, para los de mañana, para «Hoy» («Ya está» en un chat esperando) y para lo pendiente del Claude
-- principal. Sin fila: pendiente (deshacer borra la fila). Un chat vuelve solo a pendiente cuando otra persona
-- escribe algo que pide respuesta después de `fecha` (lo calcula tablero::asistente::pendientes::esperando).
CREATE TABLE claude_resumen_estados (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    objeto_tipo      TEXT NOT NULL CHECK (objeto_tipo IN ('correo', 'wa_chat')),
    objeto_id        TEXT NOT NULL,
    estado           TEXT NOT NULL CHECK (estado IN ('terminado', 'archivado')),
    fecha            TEXT NOT NULL,   -- cuándo se marcó (ISO 8601, UTC)
    PRIMARY KEY (organizacion_id, objeto_tipo, objeto_id)
);
