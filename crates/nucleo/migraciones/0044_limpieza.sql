-- 0044 · Versión 0.4.3, la limpieza por dentro. NUNCA se edita una vez corrida. Mismas reglas que la 0001: UUID y
-- fechas en texto, organizacion_id en todas las tablas.

-- 1. «Personal» igual en toda la base (n.º 678 y 704): las vistas de Claude reconocen la etiqueta como
--    `nucleo::etiquetas::ES_PERSONAL_SQL`: sin importar mayúsculas ni espacios de los lados, y también sus
--    subetiquetas (no se pueden crear, pero una base vieja podría tenerlas). Antes comparaban LOWER(nombre) =
--    'personal' sin recortar: un « Personal » con espacio dejaba ver a Claude lo personal. Lo demás de cada vista
--    queda igual (0012, 0028 y 0030).
DROP VIEW claude_correos;
CREATE VIEW claude_correos AS
SELECT c.* FROM correos c
WHERE NOT EXISTS (
    SELECT 1 FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
    WHERE x.organizacion_id = c.organizacion_id AND x.objeto_tipo = 'correo' AND x.objeto_id = c.id
      AND (LOWER(TRIM(e.nombre, ' ' || char(9, 10, 13))) = 'personal'
           OR EXISTS (SELECT 1 FROM etiquetas pm WHERE pm.id = e.madre_id
                        AND LOWER(TRIM(pm.nombre, ' ' || char(9, 10, 13))) = 'personal')))
  AND NOT EXISTS (
    SELECT 1 FROM correos o CROSS JOIN etiquetados x CROSS JOIN etiquetas e
    WHERE o.organizacion_id = c.organizacion_id AND o.hilo = c.hilo
      AND x.organizacion_id = o.organizacion_id AND x.objeto_tipo = 'correo' AND x.objeto_id = o.id
      AND e.id = x.etiqueta_id
      AND (LOWER(TRIM(e.nombre, ' ' || char(9, 10, 13))) = 'personal'
           OR EXISTS (SELECT 1 FROM etiquetas pm WHERE pm.id = e.madre_id
                        AND LOWER(TRIM(pm.nombre, ' ' || char(9, 10, 13))) = 'personal')));

DROP VIEW claude_chats;
CREATE VIEW claude_chats AS
SELECT w.* FROM wa_chats w
WHERE w.claude_lee = 1
   OR (w.marca = 'trabajo' AND NOT EXISTS (
        SELECT 1 FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
        WHERE x.organizacion_id = w.organizacion_id AND x.objeto_tipo = 'wa_chat' AND x.objeto_id = w.id
          AND (LOWER(TRIM(e.nombre, ' ' || char(9, 10, 13))) = 'personal'
               OR EXISTS (SELECT 1 FROM etiquetas pm WHERE pm.id = e.madre_id
                            AND LOWER(TRIM(pm.nombre, ' ' || char(9, 10, 13))) = 'personal'))));

DROP VIEW claude_etiquetas_activas;
CREATE VIEW claude_etiquetas_activas AS
    SELECT e.organizacion_id, e.id AS etiqueta_id FROM etiquetas e
    WHERE NOT (LOWER(TRIM(e.nombre, ' ' || char(9, 10, 13))) = 'personal'
               OR EXISTS (SELECT 1 FROM etiquetas pm WHERE pm.id = e.madre_id
                            AND LOWER(TRIM(pm.nombre, ' ' || char(9, 10, 13))) = 'personal'))
      AND EXISTS (SELECT 1 FROM claude_etiquetas k
                  WHERE k.organizacion_id = e.organizacion_id AND k.etiqueta_id = COALESCE(e.madre_id, e.id));

DROP VIEW claude_vigilante_activas;
CREATE VIEW claude_vigilante_activas AS
    SELECT e.organizacion_id, e.id AS etiqueta_id FROM etiquetas e
    WHERE NOT (LOWER(TRIM(e.nombre, ' ' || char(9, 10, 13))) = 'personal'
               OR EXISTS (SELECT 1 FROM etiquetas pm WHERE pm.id = e.madre_id
                            AND LOWER(TRIM(pm.nombre, ' ' || char(9, 10, 13))) = 'personal'))
      AND EXISTS (SELECT 1 FROM claude_vigilante_etiquetas v
                  WHERE v.organizacion_id = e.organizacion_id AND (v.etiqueta_id = e.id OR v.etiqueta_id = e.madre_id));

-- 2. Lo que el usuario pidió a mano con «Bajar» (n.º 478) tiene su propia columna. Antes se marcaba con una fecha
--    vieja en `proximo` (2000-01-01) y `intentos = 0`; si ese pedido fallaba, la marca se perdía y cambiar «Bajar
--    archivos solos» podía devolverlo a «a pedido». Lo marcado así pasa a la columna.
ALTER TABLE wa_adjuntos ADD COLUMN pedido_a_mano INTEGER NOT NULL DEFAULT 0 CHECK (pedido_a_mano IN (0, 1));
UPDATE wa_adjuntos SET pedido_a_mano = 1, proximo = NULL
WHERE huella IS NULL AND a_pedido = 0 AND intentos = 0 AND proximo = '2000-01-01T00:00:00Z';

-- 3. Columnas sin uso (informe de redundancia, 2.11): `auditoria.objeto_tipo` y `auditoria.objeto_id` nunca se
--    escribieron ni se leyeron (el registro dice qué pasó en `accion` y `detalle`).
ALTER TABLE auditoria DROP COLUMN objeto_tipo;
ALTER TABLE auditoria DROP COLUMN objeto_id;
