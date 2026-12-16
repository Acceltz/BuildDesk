-- 0017 · Resumen del día hecho por Claude (paso 4.7b). NUNCA se edita una vez corrida.
-- Mismas reglas que la 0001: UUID y fechas en texto, organizacion_id en todas las tablas.

-- Cada resumen que se hizo (el de la mañana y los del botón «Actualizar»), para verlo después y comparar días.
-- `puntos` es una lista JSON de puntos con sus fuentes YA comprobadas (correos y chats de trabajo que existían al
-- hacerlo): [{"tipo","texto","quien","correos":[id…],"chats":[id…]}]. Si luego un correo o chat se borra o deja de
-- ser de trabajo, el punto se sigue viendo, sin enlace.
CREATE TABLE claude_resumenes (
    id               TEXT PRIMARY KEY,
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    dia              TEXT NOT NULL,     -- AAAA-MM-DD, el día del PC (Colombia)
    creado           TEXT NOT NULL,     -- ISO 8601 en UTC
    como             TEXT NOT NULL CHECK (como IN ('solo', 'boton')),
    estado           TEXT NOT NULL CHECK (estado IN ('hecho', 'fallo')),
    resumen          TEXT,              -- lo general, como lo escribió Claude (se muestra como texto)
    puntos           TEXT,              -- JSON (arriba)
    descartados      INTEGER NOT NULL DEFAULT 0,   -- puntos que Claude dio sin una fuente válida
    alerta           TEXT,              -- lo de otras personas parecía tener órdenes para una IA
    error            TEXT               -- por qué falló (Claude no está, no contestó bien…)
);
CREATE INDEX claude_resumenes_por_dia ON claude_resumenes (organizacion_id, dia, creado);
