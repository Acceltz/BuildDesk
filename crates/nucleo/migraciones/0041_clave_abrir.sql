-- 0041 · Versión 0.4.2 (paso 4.8): la clave para abrir BuildDesk. NUNCA se edita una vez corrida. Mismas reglas que
-- la 0001: fechas en texto (ISO 8601, UTC), organizacion_id en todas las tablas.
--
-- Una fila por organización (la de este PC). La clave protege la pantalla: no cifra los datos. Se guarda solo su
-- huella (argon2id con sal, en el formato PHC «$argon2id$v=19$…»), nunca la clave.
--   huella         la huella de la clave; NULL = sin clave (BuildDesk abre sin pedir nada).
--   fallidos       intentos seguidos con la clave equivocada (vuelve a 0 al acertar o al confirmar con Windows).
--   ultimo_fallo   cuándo fue el último intento equivocado: desde ahí se cuenta la espera.
--   preguntada     ya se mostró una vez «Ponga una clave para abrir BuildDesk» (se contestó «Ahora no» o se puso).
--   reabrir_hasta  BuildDesk se reabre solo (al guardar en Sistema) con la clave ya escrita: hasta esa hora no la
--                  vuelve a pedir, y una sola vez.
--   cambiada       cuándo se puso, cambió o quitó la clave por última vez.
CREATE TABLE clave_abrir (
    organizacion_id  TEXT PRIMARY KEY REFERENCES organizaciones(id),
    huella           TEXT,
    fallidos         INTEGER NOT NULL DEFAULT 0,
    ultimo_fallo     TEXT,
    preguntada       INTEGER NOT NULL DEFAULT 0,
    reabrir_hasta    TEXT,
    cambiada         TEXT
);
