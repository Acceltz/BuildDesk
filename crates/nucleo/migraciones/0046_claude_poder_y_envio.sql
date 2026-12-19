-- 0046 · Versión 0.4.4 (agente «claude»): Claude hace lo que el usuario le pide y envía cuando él se lo pidió. NUNCA
-- se edita una vez corrida. Mismas reglas que la 0001: UUID y fechas en texto (ISO 8601, UTC), organizacion_id en
-- todas las tablas.

-- 1. «Todo, menos borrar para siempre» (pedido del usuario): una acción que el Claude principal pide desde BuildDesk
--    la hace la app en seguida (sin tarjeta), con «Deshacer». `directa` = 1 marca esas; si la app no la toma pronto
--    (Claude en la terminal, BuildDesk cerrado), el conector la vuelve tarjeta (`directa` = 0). Borrar y lo que deja que
--    Claude lea más siguen como tarjeta.
ALTER TABLE claude_acciones ADD COLUMN directa INTEGER NOT NULL DEFAULT 0;

-- 2. «Sale solo si yo se lo pedí»: lo que Claude envía a pedido del usuario pasa por la misma cola de envío que las
--    listas (`envio_cola`), con `origen` = 'claude', sin lista ni fila, y `sale`: no sale antes de esa hora (30
--    segundos «Por salir», con «Cancelar»). La tabla se rehace (SQLite no cambia un CHECK ni un NOT NULL): primero se
--    quita el disparador de la 0039 que la nombra y al final se vuelve a poner igual.
DROP TRIGGER lista_filas_cambia_el_contacto;

CREATE TABLE envio_cola_nueva (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    origen           TEXT NOT NULL DEFAULT 'lista' CHECK (origen IN ('lista', 'claude')),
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
    sale             TEXT,                       -- solo origen 'claude': no sale antes de esta hora
    CHECK (origen = 'claude' OR (lista_id IS NOT NULL AND fila_id IS NOT NULL))
);
INSERT INTO envio_cola_nueva (id, organizacion_id, origen, lista_id, fila_id, canal, destino, chat_id, cuenta_id,
                              nombre, asunto, texto, estado, intentos, error, creado, intentado, enviado, desde)
    SELECT id, organizacion_id, origen, lista_id, fila_id, canal, destino, chat_id, cuenta_id, nombre, asunto, texto,
           estado, intentos, error, creado, intentado, enviado, desde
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
