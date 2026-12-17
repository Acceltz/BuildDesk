-- 0035 · Versión 3.8, paso 4.7e: el envío poco a poco de las listas. NUNCA se edita una vez corrida. Mismas reglas
-- que la 0001: UUID y fechas en texto (ISO 8601, UTC), organizacion_id en todas las tablas.

-- 1. La cola: cada mensaje que espera su turno para salir, de a uno, en el horario de Configuración → Envío y con una
--    espera al azar entre uno y otro. Sale solo por `tablero::envio` (el interruptor).
--    estado: en_cola (espera su turno), enviando (se está mandando), dudoso (BuildDesk se cerró mientras se mandaba:
--    no se sabe si salió y NO se reenvía solo; el usuario decide), enviado, fallo (no salió; se puede volver a la
--    cola) o cancelado.
--    canal y destino: 'whatsapp' con el chat de WhatsApp (jid) o 'correo' con la dirección. chat_id: el chat que ya
--    existía (camino «chat»). cuenta_id: la cuenta de correo por la que sale. Borrar la fila o la lista quita sus
--    mensajes de la cola (ON DELETE CASCADE); borrar un chat o una cuenta los quita en `tablero::borrar`.
CREATE TABLE envio_cola (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    origen           TEXT NOT NULL DEFAULT 'lista' CHECK (origen IN ('lista')),
    lista_id         TEXT NOT NULL REFERENCES listas(id) ON DELETE CASCADE,
    fila_id          TEXT NOT NULL REFERENCES lista_filas(id) ON DELETE CASCADE,
    canal            TEXT NOT NULL CHECK (canal IN ('whatsapp', 'correo')),
    destino          TEXT NOT NULL,
    chat_id          TEXT,
    cuenta_id        TEXT,
    nombre           TEXT NOT NULL DEFAULT '',   -- a quién (para la pantalla)
    asunto           TEXT,                       -- solo correo
    texto            TEXT NOT NULL,
    estado           TEXT NOT NULL DEFAULT 'en_cola'
                     CHECK (estado IN ('en_cola', 'enviando', 'dudoso', 'enviado', 'fallo', 'cancelado')),
    intentos         INTEGER NOT NULL DEFAULT 0,
    error            TEXT,
    creado           TEXT NOT NULL,
    intentado        TEXT,                       -- la última vez que se intentó
    enviado          TEXT
);
CREATE INDEX envio_cola_por_estado ON envio_cola (organizacion_id, estado, creado);
CREATE INDEX envio_cola_por_fila ON envio_cola (fila_id);

-- 2. Cómo va la cola: si está en pausa (con el motivo a la vista; solo «Seguir» la quita), cuándo puede salir el
--    próximo (la espera al azar) y cuántos fallos seguidos lleva. Una fila por organización.
CREATE TABLE envio_cola_marcha (
    organizacion_id  TEXT PRIMARY KEY REFERENCES organizaciones(id),
    pausa            TEXT,
    pausada          TEXT,
    siguiente        TEXT,
    fallos_seguidos  INTEGER NOT NULL DEFAULT 0
);
