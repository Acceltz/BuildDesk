-- 0033 · Versión 3.7: archivos de WhatsApp por chat, avisos de Windows y correo con formato
-- (docs/contexto/decisiones-v37-avisos.md). NUNCA se edita una vez corrida. Mismas reglas que la 0001: UUID y fechas
-- en texto, organizacion_id en todas las tablas.

-- 1. Bajar archivos solos, por chat. NULL: «Como lo general» (el interruptor de Configuración → WhatsApp, que baja
--    solos los de los chats de trabajo); 'siempre': se bajan solos aunque el chat no sea de trabajo; 'nunca': quedan
--    con «Bajar» aunque sea de trabajo.
ALTER TABLE wa_chats ADD COLUMN archivos TEXT CHECK (archivos IN ('siempre', 'nunca'));

-- 2. «Silenciar avisos» de un chat: nunca sale un aviso de Windows de él (aunque esté vigilado).
ALTER TABLE wa_chats ADD COLUMN silenciado INTEGER NOT NULL DEFAULT 0 CHECK (silenciado IN (0, 1));

-- 3. Cuándo el usuario borró el archivo para liberar espacio (en «Ver qué ocupa»). El mensaje y su ficha se quedan
--    (sin huella: el archivo ya no está) y no se vuelve a bajar solo: solo con «Bajar de nuevo», que lo deja en NULL.
ALTER TABLE wa_adjuntos ADD COLUMN borrado TEXT;


-- 4. Correo con formato: el HTML tal como llegó (se limpia al mostrarlo, nunca se muestra crudo) y, en cada adjunto,
--    su Content-ID si va dentro del correo (las imágenes «cid:» del HTML).
ALTER TABLE correos ADD COLUMN html TEXT;
ALTER TABLE adjuntos ADD COLUMN content_id TEXT;

-- 5. Remitentes de correo a los que el usuario dejó mostrar las imágenes de afuera (sirven para rastrear: vienen
--    bloqueadas). La dirección en minúsculas.
CREATE TABLE correo_imagenes_permitidas (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    remitente        TEXT NOT NULL,
    desde            TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, remitente)
);

-- 6. Para no repetir lo mismo en cada pregunta a Claude: la huella de las instrucciones fijas con que se armó la
--    sesión de cada conversación (si cambian, el turno siguiente las lleva una vez) y el contexto del último turno
--    (chat abierto y pantalla; si es igual, el bloque dice solo «sin cambios»).
ALTER TABLE claude_conversaciones ADD COLUMN instrucciones TEXT;
ALTER TABLE claude_conversaciones ADD COLUMN ultimo_contexto TEXT;
