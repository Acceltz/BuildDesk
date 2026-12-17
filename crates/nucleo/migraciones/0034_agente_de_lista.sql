-- 0034 · Versión 3.8: el agente de una lista (cotizar con muchos proveedores). NUNCA se edita una vez corrida.
-- Mismas reglas que la 0001: UUID y fechas en texto (ISO 8601, UTC), organizacion_id en todas las tablas.
--
-- 1. Un agente del orquestador puede ser el de una lista (`lista_id`): uno solo para toda la lista. Su conector solo ve
--    las filas de esa lista y los chats y correos de esas filas (`TABLERO_LISTA`). Sin llave a `listas` a propósito
--    (como `etiqueta_id`): «Borrar lista» lo borra en la misma transacción.
--    `aviso` = 1: lo que tiene en `pedido` lo dejó BuildDesk (llegaron respuestas), no el usuario.
ALTER TABLE claude_agentes ADD COLUMN lista_id TEXT;
ALTER TABLE claude_agentes ADD COLUMN aviso INTEGER NOT NULL DEFAULT 0 CHECK (aviso IN (0, 1));
CREATE UNIQUE INDEX claude_agentes_por_lista ON claude_agentes (lista_id) WHERE lista_id IS NOT NULL;

-- 2. Una lista «por cosas» (la arma el orquestador): sus columnas son las cosas que se cotizan y de cada respuesta se
--    saca el precio y el plazo de cada una.
ALTER TABLE listas ADD COLUMN por_cosas INTEGER NOT NULL DEFAULT 0 CHECK (por_cosas IN (0, 1));

-- 3. Hasta qué fecha se le avisaron al agente las respuestas de cada fila (para despertarlo solo con lo nuevo).
ALTER TABLE lista_filas ADD COLUMN avisado_hasta TEXT;
