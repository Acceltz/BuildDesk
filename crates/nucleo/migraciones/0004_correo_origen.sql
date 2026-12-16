-- 0004 · De dónde viene cada correo, para separar en la pantalla lo que escribe una persona de las
-- notificaciones y los boletines. NUNCA se edita una vez corrida.

ALTER TABLE correos ADD COLUMN origen TEXT NOT NULL DEFAULT 'persona'
    CHECK (origen IN ('persona', 'automatico', 'boletin'));

-- Los correos que ya estaban: se saca de la razón que les dio la clasificación.
UPDATE correos SET origen = 'boletin' WHERE prioridad_razon = 'boletín o lista de correo';
UPDATE correos SET origen = 'automatico' WHERE prioridad_razon = 'notificación automática';

-- A un boletín o una notificación no se le pregunta el contrato: esas preguntas abiertas se descartan.
UPDATE preguntas SET estado = 'descartada'
 WHERE estado = 'abierta' AND objeto_tipo = 'correo'
   AND objeto_id IN (SELECT id FROM correos WHERE origen <> 'persona');

CREATE INDEX correos_por_origen ON correos (organizacion_id, origen, fecha);
