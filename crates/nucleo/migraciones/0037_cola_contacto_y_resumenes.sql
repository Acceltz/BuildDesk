-- 0037 · Versión 3.8, lo que pidió la revisión (08-decisiones n.º 533-551). NUNCA se edita una vez corrida. Mismas
-- reglas que la 0001: UUID y fechas en texto (ISO 8601, UTC), organizacion_id en todas las tablas.

-- 1. Si cambia el contacto o el camino de una fila de una lista (teléfonos, correos, WhatsApp, chat, correo que ya
--    había), lo que esperaba en la cola de envío con el contacto de antes ya no sale: queda «cancelado» y el usuario
--    lo vuelve a enviar. Lo hace la base para que ningún camino del programa se lo salte (corregir la fila, escoger
--    otro camino, juntar filas, buscar otra vez, el orquestador agregando filas).
CREATE TRIGGER lista_filas_cambia_el_contacto
AFTER UPDATE OF telefonos, correos, whatsapp, camino, chat_id, correo_existente ON lista_filas
WHEN OLD.telefonos IS NOT NEW.telefonos OR OLD.correos IS NOT NEW.correos OR OLD.whatsapp IS NOT NEW.whatsapp
     OR OLD.camino IS NOT NEW.camino OR OLD.chat_id IS NOT NEW.chat_id
     OR OLD.correo_existente IS NOT NEW.correo_existente
BEGIN
    UPDATE envio_cola SET estado = 'cancelado', error = 'Se cambió el contacto; vuelva a enviar.'
    WHERE fila_id = NEW.id AND estado = 'en_cola';
END;

-- 2. El resumen de un archivo dice de qué versión del archivo es (`resumen_huella`, la huella del archivo cuando se
--    escribió) y quién lo escribió (`resumido_por`: el Claude principal, un agente, una conversación del usuario).
--    Si el archivo cambia, el resumen viejo no se muestra. Los resúmenes de antes quedan con la huella que había.
ALTER TABLE claude_archivos ADD COLUMN resumen_huella TEXT;
ALTER TABLE claude_archivos ADD COLUMN resumido_por TEXT;
UPDATE claude_archivos SET resumen_huella = huella WHERE resumen IS NOT NULL;
