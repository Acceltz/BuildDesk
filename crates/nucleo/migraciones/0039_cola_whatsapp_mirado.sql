-- 0039 · Versión 3.8, segunda revisión (08-decisiones n.º 565). NUNCA se edita una vez corrida. Mismas reglas que la
-- 0001: UUID y fechas en texto (ISO 8601, UTC), organizacion_id en todas las tablas.

-- El disparador de la 0037 cancelaba de más: cuando BuildDesk mira si un teléfono de la fila tiene WhatsApp, anota
-- ese número en `whatsapp` (de nada a un número que ya estaba en los teléfonos), y eso no cambia a quién sale. Ese
-- paso ya no cuenta; todo lo demás, igual. (La cola, antes de mandar, mira otra vez que el destino sea el mismo.)
DROP TRIGGER lista_filas_cambia_el_contacto;

CREATE TRIGGER lista_filas_cambia_el_contacto
AFTER UPDATE OF telefonos, correos, whatsapp, camino, chat_id, correo_existente ON lista_filas
WHEN OLD.telefonos IS NOT NEW.telefonos OR OLD.correos IS NOT NEW.correos
     OR (OLD.whatsapp IS NOT NEW.whatsapp
         AND NOT (OLD.whatsapp IS NULL AND length(replace(replace(replace(replace(replace(replace(NEW.whatsapp, ' ', ''), '-', ''), '+', ''), '(', ''), ')', ''), '.', '')) > 0
                  AND instr(replace(replace(replace(replace(replace(replace(NEW.telefonos, ' ', ''), '-', ''), '+', ''), '(', ''), ')', ''), '.', ''),
                            replace(replace(replace(replace(replace(replace(NEW.whatsapp, ' ', ''), '-', ''), '+', ''), '(', ''), ')', ''), '.', '')) > 0))
     OR OLD.camino IS NOT NEW.camino OR OLD.chat_id IS NOT NEW.chat_id
     OR OLD.correo_existente IS NOT NEW.correo_existente
BEGIN
    UPDATE envio_cola SET estado = 'cancelado', error = 'Se cambió el contacto; vuelva a enviar.'
    WHERE fila_id = NEW.id AND estado = 'en_cola';
END;
