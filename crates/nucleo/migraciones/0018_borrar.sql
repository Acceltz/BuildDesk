-- 0018 · Paso 4.5i: borrar o restablecer cuentas, números, correos y chats. NUNCA se edita una vez corrida.

-- Archivos por borrar: se apuntan en la misma transacción que borra sus filas y se borran del disco después; uno
-- que no se puede borrar todavía (abierto en otro programa) se queda aquí y se reintenta al arrancar el servicio.
-- Antes de borrar uno se mira que ninguna fila lo use (los archivos repetidos se guardan una sola vez).
CREATE TABLE archivos_por_borrar (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    ruta             TEXT NOT NULL,   -- relativa a la carpeta de datos
    desde            TEXT NOT NULL,
    intentos         INTEGER NOT NULL DEFAULT 0,
    error            TEXT,            -- por qué no se pudo la última vez
    PRIMARY KEY (organizacion_id, ruta)
);

-- «¿Alguien más usa este archivo?» sin recorrer todos los correos y mensajes.
CREATE INDEX correos_por_ruta ON correos (ruta_eml);
CREATE INDEX adjuntos_por_ruta ON adjuntos (ruta);
CREATE INDEX wa_adjuntos_por_ruta ON wa_adjuntos (ruta);

-- Correos borrados sueltos: para que no vuelvan a bajarse si la cuenta se lee otra vez desde el principio
-- («Reintentar» los saltados, un cambio en el servidor). Solo la huella (SHA-256 del Message-ID), nada legible.
-- No se llena al borrar o restablecer una cuenta entera (si la agrega otra vez, sus correos deben volver).
CREATE TABLE correos_borrados (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    huella           TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, huella)
);
