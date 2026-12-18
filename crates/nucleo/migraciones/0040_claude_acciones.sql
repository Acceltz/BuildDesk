-- 0040 · Versión 3.9: lo que el Claude principal (el orquestador) le pide hacer en BuildDesk y espera el «sí» del
-- usuario (decisiones de la 0.3.9, «acciones»). NUNCA se edita una vez corrida. Mismas reglas que la 0001: UUID y fechas
-- en texto (ISO 8601, UTC), organizacion_id en todas las tablas.
--
-- Cada fila es una acción: el conector del orquestador la deja «pendiente» (no cambia nada) y la app la hace con las
-- mismas funciones de la pantalla solo cuando el usuario toca «Sí, hazlo». Se queda como historia («Hecho por Claude»)
-- con lo que hizo, su resultado y, si se puede, lo necesario para deshacerla.
--   tipo        qué es (etiquetar, correos, chats, borrar…); la lista vale en el código (`tablero::acciones`).
--   datos       JSON con lo que hará, ya con los ids.
--   objetos     JSON con los chats ('wa_chat:<id>') y correos ('correo:<id>') que toca: al borrar uno, las acciones
--               que lo nombran se borran con él (su texto dice el nombre del chat o el asunto del correo).
--   descripcion lo que hizo, en palabras, tal como se vio en la tarjeta al aprobarla (las pendientes se describen al
--               mostrarlas, con los nombres y las cuentas de ese momento).
--   deshacer    JSON para volver a como estaba; vacío si no se puede (lo borrado no se deshace).
--   avisada     Claude ya supo cómo quedó (va una vez en el bloque de su pregunta siguiente).
CREATE TABLE claude_acciones (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    tipo             TEXT NOT NULL,
    datos            TEXT NOT NULL,
    objetos          TEXT NOT NULL DEFAULT '[]',
    descripcion      TEXT,
    estado           TEXT NOT NULL DEFAULT 'pendiente'
                     CHECK (estado IN ('pendiente', 'hecha', 'rechazada', 'vencida', 'fallo', 'deshecha')),
    creada           TEXT NOT NULL,
    resuelta         TEXT,
    resultado        TEXT,
    deshacer         TEXT,
    avisada          INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX claude_acciones_por_estado ON claude_acciones (organizacion_id, estado, creada);
