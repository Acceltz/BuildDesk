-- 0038 · Versión 3.8, listas desde documentos y el número desde el que salen (08-decisiones n.º 552-556). NUNCA se
-- edita una vez corrida. Mismas reglas que la 0001: UUID y fechas en texto (ISO 8601, UTC), organizacion_id en todas
-- las tablas.

-- 1. El orquestador agrega documentos a una lista y pide que se lean: la app (que es la que llama a Claude para sacar
--    las filas) los lee y deja dicho cómo le fue, para que el orquestador lo vea con la herramienta «listas».
ALTER TABLE listas ADD COLUMN leer_pedido TEXT;     -- cuándo lo pidió (NULL: nada pendiente)
ALTER TABLE listas ADD COLUMN leer_resultado TEXT;  -- lo que pasó la última vez

-- 2. «Sale desde»: con varios números propios vinculados, el usuario escoge en la lista desde cuál se les escribe a
--    los números nuevos (un chat nuevo no es de ninguno de sus números). Lo de la cola recuerda desde cuál iba a salir.
ALTER TABLE listas ADD COLUMN sale_desde TEXT;      -- el número propio, solo dígitos
ALTER TABLE envio_cola ADD COLUMN desde TEXT;       -- el número propio (NULL: el del chat, o el único)
