-- Prueba de carga (150.000 correos, 600.000 mensajes de WhatsApp; 08-decisiones, n.º 145): índices para lo que
-- se quedaba leyendo la tabla entera, y la vista de correos de trabajo escrita para que use el índice del hilo.

-- La lista de correos se escoge por fecha.
CREATE INDEX correos_por_fecha ON correos (organizacion_id, fecha);
-- «¿Todavía pregunta de qué contrato es?» por cada correo de la lista.
CREATE INDEX preguntas_por_objeto ON preguntas (objeto_id, objeto_tipo, estado);
-- La vista de abajo: los correos de un mismo hilo, con su id (sin leer la fila).
DROP INDEX correos_por_hilo;
CREATE INDEX correos_por_hilo ON correos (organizacion_id, hilo, id);
-- El nombre conocido de un número (al juntar personas) se busca por el remitente.
CREATE INDEX correos_por_remitente ON correos (organizacion_id, LOWER(remitente));
-- Cuántos correos tiene cada cuenta (pantalla de entrada y Configuración).
CREATE INDEX correo_copias_por_cuenta ON correo_copias (cuenta_id);
-- Los mensajes de un chat se piden por el id del chat.
CREATE INDEX wa_mensajes_por_chat ON wa_mensajes (chat_id, fecha);

-- Igual que en la 0008, pero el orden de lectura va fijo (CROSS JOIN): primero los correos del hilo, después sus
-- etiquetas. Antes SQLite recorría todas las etiquetas de correo por cada fila.
DROP VIEW claude_correos;
CREATE VIEW claude_correos AS
SELECT c.* FROM correos c
WHERE NOT EXISTS (
    SELECT 1 FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
    WHERE x.organizacion_id = c.organizacion_id AND x.objeto_tipo = 'correo' AND x.objeto_id = c.id
      AND LOWER(e.nombre) = 'personal')
  AND NOT EXISTS (
    SELECT 1 FROM correos o CROSS JOIN etiquetados x CROSS JOIN etiquetas e
    WHERE o.organizacion_id = c.organizacion_id AND o.hilo = c.hilo
      AND x.organizacion_id = o.organizacion_id AND x.objeto_tipo = 'correo' AND x.objeto_id = o.id
      AND e.id = x.etiqueta_id AND LOWER(e.nombre) = 'personal');
