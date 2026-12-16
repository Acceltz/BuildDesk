-- 0027 · Versión 3.1 («se nota demasiado lag»): índices para que tres consultas lean mucho menos del disco. Solo
-- índices: no cambia ningún dato. NUNCA se edita una vez corrida.

-- La cola de archivos de WhatsApp (whatsapp::sincronizar, en cada revisión: cada 15 s y con cada mensaje que llega).
-- De cada mensaje con un archivo pendiente solo necesita su chat, su fecha y su id en WhatsApp: con este índice no
-- lee la fila entera (con el texto) de cada uno. En la base de prueba: de 11 MB leídos a 3 MB.
CREATE INDEX wa_mensajes_cola ON wa_mensajes (id, chat_id, fecha, canal_id);

-- «Personas» (quién le escribe más): contaba leyendo el texto de todos los correos y mensajes. Con estos dos sale
-- todo del índice. En la base de prueba: de 277 MB leídos a 7 MB.
CREATE INDEX correos_personas ON correos (organizacion_id, LOWER(remitente), remitente, remitente_nombre, fecha,
                                          carpeta, origen)
    WHERE carpeta = 'recibidos' AND origen = 'persona' AND remitente IS NOT NULL;
-- El de la 0009 (organizacion_id, mio, remitente) queda dentro de este: se cambia por él (uno menos que escribir).
DROP INDEX wa_mensajes_por_remitente;
CREATE INDEX wa_mensajes_personas ON wa_mensajes (organizacion_id, mio, remitente, remitente_nombre, fecha);
