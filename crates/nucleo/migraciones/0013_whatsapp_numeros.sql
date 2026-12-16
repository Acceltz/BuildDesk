-- 0013 · WhatsApp en la versión 1 (pasos 4.4b y 4.5a). NUNCA se edita una vez corrida.

-- Paso 4.5a: los números propios de cada chat, sin mezclas. El chat de una persona es «ese
-- contacto en ese número mío»: tiene uno solo. Un grupo en el que están dos números propios es un solo chat con
-- los dos. `numero` es el teléfono propio (wa_cuentas.numero, solo dígitos), no el id de la fila: un número que se
-- quita y se vuelve a agregar sigue siendo el de sus chats.
CREATE TABLE wa_chat_numeros (
    organizacion_id  TEXT NOT NULL REFERENCES organizaciones(id),
    chat_jid         TEXT NOT NULL,   -- wa_chats.canal_id y wa_motor_chats.jid
    numero           TEXT NOT NULL,
    PRIMARY KEY (organizacion_id, chat_jid, numero)
);

-- Lo ya guardado no cambia de chat. Con un solo número vinculado, todos los chats son suyos (uno agregado y
-- todavía sin vincular no cuenta).
INSERT OR IGNORE INTO wa_chat_numeros (organizacion_id, chat_jid, numero)
SELECT w.organizacion_id, w.canal_id, c.numero FROM wa_chats w
JOIN wa_cuentas c ON c.organizacion_id = w.organizacion_id AND c.numero IS NOT NULL
WHERE (SELECT COUNT(DISTINCT x.numero) FROM wa_cuentas x
       WHERE x.organizacion_id = w.organizacion_id AND x.numero IS NOT NULL) = 1;
INSERT OR IGNORE INTO wa_chat_numeros (organizacion_id, chat_jid, numero)
SELECT m.organizacion_id, m.jid, c.numero FROM wa_motor_chats m
JOIN wa_cuentas c ON c.organizacion_id = m.organizacion_id AND c.numero IS NOT NULL
WHERE (SELECT COUNT(DISTINCT x.numero) FROM wa_cuentas x
       WHERE x.organizacion_id = m.organizacion_id AND x.numero IS NOT NULL) = 1;
-- Con varios, cada chat queda de los números que recibieron algo en él. Los del conector viejo (sin número) quedan
-- sin número hasta que el primero que reciba algo de ellos los tome.
INSERT OR IGNORE INTO wa_chat_numeros (organizacion_id, chat_jid, numero)
SELECT DISTINCT m.organizacion_id, m.chat_jid, c.numero FROM wa_motor_mensajes m
JOIN wa_cuentas c ON c.organizacion_id = m.organizacion_id AND c.id = m.cuenta_id AND c.numero IS NOT NULL;

-- Paso 4.4b, punto 18: quién envió un mensaje tal como lo nombra WhatsApp (…@lid o …@s.whatsapp.net). «Pedir a
-- quien lo envió» en un grupo necesita ese mismo nombre; `remitente` guarda solo el número.
ALTER TABLE wa_motor_mensajes ADD COLUMN remitente_jid TEXT;

-- Paso 4.4b, punto 11: un archivo que no se pudo bajar no se reintenta antes de esta fecha (ISO 8601 en UTC): los
-- intentos se espacian (1 min, 5 min, 30 min, 2 h) en vez de gastarse en un minuto al despertar el PC.
ALTER TABLE wa_adjuntos ADD COLUMN proximo TEXT;
