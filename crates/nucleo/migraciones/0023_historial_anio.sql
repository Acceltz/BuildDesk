-- 0023 · Paso 4.6b: «Traer 1 año más de historial» en el chat que el usuario escoja. NUNCA se edita una vez corrida.

-- Un pedido por chat: el servicio le pide al celular propio, por tandas de 50 y de a una, lo anterior al mensaje más
-- viejo guardado, hasta llegar a `hasta` o hasta que el celular no mande más. Queda en la base para seguir sola
-- después de cerrar y abrir la app. Se borra con su chat.
CREATE TABLE wa_historial_pedidos (
    chat_id          TEXT PRIMARY KEY REFERENCES wa_chats(id) ON DELETE CASCADE,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    -- La meta: un año antes del mensaje más viejo guardado al tocar el botón; cada toque suma otro año.
    hasta            TEXT NOT NULL,
    estado           TEXT NOT NULL CHECK (estado IN ('trayendo', 'listo', 'sin_mas', 'detenido')),
    -- Pedidos que trajeron algo más viejo.
    tandas           INTEGER NOT NULL DEFAULT 0,
    -- Pedidos seguidos sin nada nuevo (respuesta vacía, la misma tanda o sin respuesta): al tercero, «el celular no
    -- tiene más».
    sin_respuesta    INTEGER NOT NULL DEFAULT 0,
    -- El id de WhatsApp del mensaje desde el que se pidió la última vez, hasta que llegue algo más viejo.
    ancla            TEXT,
    -- Cuándo se pidió lo que se está esperando (NULL: nada en espera).
    pedido_en        TEXT,
    -- Lo último que pasó, en palabras para el usuario.
    detalle          TEXT,
    creado           TEXT NOT NULL,
    actualizado      TEXT NOT NULL
);
CREATE INDEX wa_historial_pedidos_por_estado ON wa_historial_pedidos (organizacion_id, estado);
