-- 0036 · Versión 3.8: lo que Claude ya leyó de los archivos de los chats (08-decisiones n.º 517-528). NUNCA se edita una
-- vez corrida. Mismas reglas que la 0001: UUID y fechas en texto, organizacion_id en todas las tablas.
--
-- Una fila por archivo de WhatsApp (`wa_adjuntos`): el texto sacado de sus primeras páginas, para no sacarlo otra vez
-- (lo saca el conector la primera vez que Claude lo lee), y el resumen corto que dejó Claude (su «memoria»: lo ven
-- todas las conversaciones de Claude que pueden ver ese chat). Se va con el archivo: borrar el chat, todo WhatsApp o
-- el archivo para liberar espacio la borra.
CREATE TABLE claude_archivos (
    adjunto_id       TEXT PRIMARY KEY REFERENCES wa_adjuntos(id) ON DELETE CASCADE,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    huella           TEXT,   -- la del archivo cuando se sacó su texto (si el archivo cambia, se saca otra vez)
    paginas          TEXT,   -- JSON: el texto de cada página hasta el tope, cuántas tiene en total, si son fotos…
    extraido         TEXT,
    resumen          TEXT,   -- lo que escribió Claude con anotar_archivo (hasta 1.000 letras)
    resumido         TEXT
);
