-- 0019 · Paso 4.6c: juntar mensajes que llegan por caminos distintos sin repetirlos (importar el «Exportar chat»;
-- lo usan también 4.6b y 4.6d). NUNCA se edita una vez corrida.

-- Por dónde llegó primero cada mensaje: el motor (o el conector viejo), una exportación del chat o el celular por
-- cable. Los que no llegaron por el motor tienen en `canal_id` un identificador propio con «:» («exportacion:…»):
-- WhatsApp no los conoce, así que nunca se usan para pedirle nada al celular.
ALTER TABLE wa_mensajes ADD COLUMN origen TEXT NOT NULL DEFAULT 'motor'
    CHECK (origen IN ('motor', 'exportacion', 'cable'));

-- Cada vez que un camino entregó un mensaje que ya estaba (o lo trajo por primera vez), con la clave que ese camino
-- le da: así importar otra vez el mismo archivo no repite nada, y un mensaje de una exportación que ya había
-- llegado por el motor queda anotado como «también vino en la exportación». `clave`: en una exportación, la huella
-- de minuto + autor + texto + cuántos iguales van antes; en el motor, el id de WhatsApp.
CREATE TABLE wa_juntados (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_id          TEXT NOT NULL REFERENCES wa_chats(id) ON DELETE CASCADE,
    origen           TEXT NOT NULL CHECK (origen IN ('motor', 'exportacion', 'cable')),
    clave            TEXT NOT NULL,
    mensaje_id       TEXT NOT NULL REFERENCES wa_mensajes(id) ON DELETE CASCADE,
    creado           TEXT NOT NULL,
    PRIMARY KEY (chat_id, origen, clave)
);
CREATE INDEX wa_juntados_por_mensaje ON wa_juntados (mensaje_id);
