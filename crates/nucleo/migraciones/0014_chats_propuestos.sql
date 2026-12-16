-- 0014 · Chats propuestos como de trabajo, por reglas fijas y sin IA (paso 4.5c, decisión 152). NUNCA se edita una
-- vez corrida. Mismas reglas que la 0001: UUID y fechas en texto, organizacion_id en todas las tablas.
--
-- Una propuesta NO cambia wa_chats.marca: el chat sigue «sin decidir», así que Claude (vista claude_chats), «Hoy»
-- y las exportaciones no lo ven hasta que el usuario lo acepta («Sí, de trabajo» lo marca de trabajo).
CREATE TABLE wa_propuestos (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_id          TEXT NOT NULL REFERENCES wa_chats(id),
    puntos           INTEGER NOT NULL,
    razones          TEXT NOT NULL,                     -- una por renglón, de la más fuerte a la más débil
    contrato_id      TEXT REFERENCES contratos(id),     -- el contrato que se propone con el chat, si se sabe
    -- propuesto: se muestra; mas_tarde: oculto hasta `hasta`; rechazado: «No, personal», no se vuelve a proponer.
    estado           TEXT NOT NULL DEFAULT 'propuesto' CHECK (estado IN ('propuesto', 'mas_tarde', 'rechazado')),
    hasta            TEXT,
    actualizada      TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, chat_id)
);
