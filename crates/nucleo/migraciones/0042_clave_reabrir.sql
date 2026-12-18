-- 0042 · Versión 0.4.2, arreglo de la revisión (n.º 772): «reabrir sin pedir la clave» queda atado al BuildDesk que se
-- reabre. NUNCA se edita una vez corrida. Mismas reglas que la 0001.
--
--   reabrir_huella  el sha256 (en hex) de un valor al azar que solo recibe el BuildDesk que se reabre, en una variable
--                   de su proceso. Al abrir, la marca (`reabrir_hasta`) vale solo si ese BuildDesk trae el valor que
--                   da esta huella; otro que se abra en esos minutos pide la clave. Se borra al abrir, valga o no.
ALTER TABLE clave_abrir ADD COLUMN reabrir_huella TEXT;
