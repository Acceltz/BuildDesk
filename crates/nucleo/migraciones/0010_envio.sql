-- 0010 · El envío (paso 4.3d), construido pero apagado hasta que el usuario lo prenda en Configuración → Envío.
-- NUNCA se edita una vez corrida.

-- Respuestas automáticas: al chat de una persona escogido por el usuario (nunca un grupo) le sale este texto
-- cuando escribe, como mucho una vez cada 12 horas. `enviada`: la última vez que salió.
CREATE TABLE wa_respuestas_auto (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_jid         TEXT NOT NULL,   -- wa_chats.canal_id
    texto            TEXT NOT NULL,
    creada           TEXT NOT NULL,
    enviada          TEXT,
    PRIMARY KEY (organizacion_id, chat_jid)
);

-- Servidor de salida de una cuenta de Gmail u hosting («servidor:puerto»). Vacío: smtp.gmail.com:465 en Gmail;
-- en hosting, el mismo servidor del IMAP (con «smtp.» en vez de «imap.» si empieza así), puerto 465.
ALTER TABLE cuentas_correo ADD COLUMN smtp TEXT;
