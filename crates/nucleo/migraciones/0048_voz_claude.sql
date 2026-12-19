-- 0048 · Versión 0.4.4 (agente «voz»): la voz de Claude, para mandar notas de voz de WhatsApp cuando el usuario se lo
-- pide. NUNCA se edita una vez corrida. Mismas reglas que la 0001: UUID y fechas en texto (ISO 8601, UTC),
-- organizacion_id en todas las tablas.

-- 1. Las notas de voz que BuildDesk preparó (la voz de Claude dice un texto): el archivo .ogg queda en
--    `datos\voz-claude\audios` (`archivo`, la ruta dentro de datos). `voz` es la voz escogida (0 a 9) y `forma` la
--    forma de onda que WhatsApp dibuja en la nota (64 números de 0 a 100). Borrar el chat las borra.
CREATE TABLE voz_audios (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_id          TEXT NOT NULL REFERENCES wa_chats(id) ON DELETE CASCADE,
    archivo          TEXT NOT NULL,
    texto            TEXT NOT NULL,
    voz              INTEGER NOT NULL,
    velocidad        REAL NOT NULL,
    segundos         INTEGER NOT NULL,
    forma            BLOB NOT NULL,
    creado           TEXT NOT NULL
);
CREATE INDEX voz_audios_por_chat ON voz_audios (organizacion_id, chat_id);

-- 2. La nota sale solo por la cola de envío (`envio_cola`, la de las listas), con `origen` = 'voz', sin lista ni fila,
--    con `audio_id` y con `sale`: no sale antes de esa hora (un rato «Por salir», con «Escuchar» y «Cancelar»). La
--    tabla se rehace (SQLite no cambia un CHECK ni un NOT NULL): primero se quita el disparador de la 0039 que la nombra
--    y al final se vuelve a poner igual. Queda con 'claude' en `origen` y la columna `sale`, como la deja la 0046 (lo
--    que Claude envía a pedido del usuario), para que las dos versiones de la tabla sean la misma.
DROP TRIGGER lista_filas_cambia_el_contacto;

CREATE TABLE envio_cola_nueva (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    origen           TEXT NOT NULL DEFAULT 'lista' CHECK (origen IN ('lista', 'claude', 'voz')),
    lista_id         TEXT REFERENCES listas(id) ON DELETE CASCADE,
    fila_id          TEXT REFERENCES lista_filas(id) ON DELETE CASCADE,
    canal            TEXT NOT NULL CHECK (canal IN ('whatsapp', 'correo')),
    destino          TEXT NOT NULL,
    chat_id          TEXT,
    cuenta_id        TEXT,
    nombre           TEXT NOT NULL DEFAULT '',
    asunto           TEXT,
    texto            TEXT NOT NULL,
    estado           TEXT NOT NULL DEFAULT 'en_cola'
                     CHECK (estado IN ('en_cola', 'enviando', 'dudoso', 'enviado', 'fallo', 'cancelado')),
    intentos         INTEGER NOT NULL DEFAULT 0,
    error            TEXT,
    creado           TEXT NOT NULL,
    intentado        TEXT,
    enviado          TEXT,
    desde            TEXT,
    sale             TEXT,                       -- origen 'claude' y 'voz': no sale antes de esta hora
    audio_id         TEXT REFERENCES voz_audios(id) ON DELETE SET NULL,  -- origen 'voz': la nota que sale
    CHECK (origen <> 'lista' OR (lista_id IS NOT NULL AND fila_id IS NOT NULL)),
    CHECK (origen <> 'voz' OR canal = 'whatsapp')
);
-- Con `sale`: la 0046 corre antes y la deja puesta (lo de Claude que espera «Por salir» no se pierde).
INSERT INTO envio_cola_nueva (id, organizacion_id, origen, lista_id, fila_id, canal, destino, chat_id, cuenta_id,
                              nombre, asunto, texto, estado, intentos, error, creado, intentado, enviado, desde, sale)
    SELECT id, organizacion_id, origen, lista_id, fila_id, canal, destino, chat_id, cuenta_id, nombre, asunto, texto,
           estado, intentos, error, creado, intentado, enviado, desde, sale
    FROM envio_cola;
DROP TABLE envio_cola;
ALTER TABLE envio_cola_nueva RENAME TO envio_cola;
CREATE INDEX envio_cola_por_estado ON envio_cola (organizacion_id, estado, creado);
CREATE INDEX envio_cola_por_fila ON envio_cola (fila_id);

-- El disparador de la 0039, igual.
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
