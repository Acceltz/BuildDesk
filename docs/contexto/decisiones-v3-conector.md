# Decisiones de la versión 3 · paso 4.5h (quitar el conector viejo de WhatsApp)

Se numeran al juntarlas en `08-decisiones.md`.

- **El usuario escogió** (2026-12-16): «Ahora el código: reviso que todo lo del conector viejo ya esté en el Tablero,
  traigo lo que falte y quito su código. Las carpetas del PC van a la papelera y desvincular "Claude PC" en el
  celular quedan para cuando usted lo diga, después del piloto.»
- **Se trae una sola vez, al arrancar el servicio** (`whatsapp::conector_viejo`), antes de que arranque el motor
  (así el motor no guarda al mismo tiempo los mismos mensajes). Solo si config.toml todavía tiene
  `carpeta_conector` y su `messages.db` existe. Si la app se cierra a mitad, lo que alcanzó a entrar se queda y la
  próxima vez se sigue sin repetir.
- **Nunca se escribe en la carpeta del conector:** `messages.db` (con `-wal` y `-shm` si están) se copia a
  `datos\whatsapp\.conector-viejo\`, se lee la copia y la copia se borra. Los nombres de los contactos y el cambio
  de LID a número se leen de su `whatsapp.db` en modo «inmutable» de SQLite (sin bloqueos ni archivos nuevos); si no
  se puede, se sigue sin nombres. No se baja nada de internet (el puente está apagado).
- **Primero se lee todo; el respaldo va antes de escribir.** Si la base del conector está dañada no se hace
  respaldo ni se cambia nada. El respaldo es el de «antes de borrar» (de los sueltos: se guardan los dos últimos).
- **Lo que falta se guarda con `juntar`** (no se repite lo que ya está: mismo id de WhatsApp, o mismo contenido y
  minuto). En `wa_juntados` queda con origen `conector` (migración 0022, que rehace esa tabla pequeña para aceptar el
  valor nuevo). En `wa_mensajes` queda con origen `motor`, como todo lo que el conector trajo antes: tiene su id de
  WhatsApp de verdad, y cambiar el CHECK de esa tabla obligaría a rehacer la tabla más grande de la base.
  «Restablecer» un número no lo borra (no está en el buzón del motor).
- **Archivos:** los que el conector alcanzó a bajar (`store\<chat>\<archivo>`, se reconocen por el nombre que guardó
  o porque llevan el id del mensaje) se copian como los de una exportación, solo si el Tablero no tiene ya el
  archivo de ese mensaje, y uno igual a otro ya guardado (misma huella) no se copia otra vez. Quedan con el nombre
  que tenían en WhatsApp.
- **Chats que el Tablero no tiene:** mientras el Tablero leía el conector, todos sus chats quedaban guardados, así
  que uno que falta casi siempre es porque el usuario lo borró. Por eso se crean solo si el usuario nunca borró un
  chat ni un número (auditoría); si alguna vez borró, no se crea ninguno (se volvería a traer lo borrado) y el aviso
  dice cuántos no se trajeron. Un chat de una persona se busca también por su otra forma (número o LID), como hace
  el motor. Los creados quedan del número propio si hay uno solo vinculado, como la migración 0013; con varios,
  sin número hasta que uno reciba algo de ellos.
- **Que ya se hizo** queda en `datos\whatsapp\conector-viejo.toml` (con cuántos se trajeron y la carpeta), en la
  auditoría (solo cuántos) y en config.toml, que pierde las líneas `carpeta_conector` y `url_conector`. Una config
  vieja con esas líneas se sigue leyendo. Si la pantalla vuelve a guardar la config con la línea, la próxima
  arrancada solo la quita (la marca dice que ya se hizo).
- **Aviso en «Hoy»** hasta que el usuario toque «Entendido»: «Se trajeron N mensajes que faltaban del conector
  viejo» (con los archivos, si hubo) o «Del conector viejo no faltaba nada».
- **Si falla** (carpeta que no existe, base dañada, sin espacio para el respaldo): queda en el registro sin texto
  de mensajes, config.toml no cambia y se intenta en la próxima arrancada.
- **Claude sigue sin poder leer la carpeta del conector** mientras esté en el PC: antes salía de la config; ahora,
  ya traído, sale de la marca.
- **Se quitó** la lectura en vivo del conector (`conector.rs`, `whatsapp::abrir`, su API de descargas con
  `reqwest`), `url_conector`, la línea «Conector» del estado, los campos del conector en Configuración → General,
  los textos que decían que WhatsApp se lee del conector y sus pruebas. WhatsApp prendido = el motor prendido.
  `tablero whatsapp revisar` se queda: guarda lo que el motor dejó en su buzón.
- **Lo que queda del conector** (marcado `shortcut:`): `conector_viejo.rs`, el campo `carpeta_conector` de la config,
  el aviso de «Hoy» y la regla de Claude. Se borra cuando el usuario quite las carpetas del conector (después del
  piloto). Los textos que explican que un archivo «llegó por el conector» y no se puede pedir otra vez se quedan:
  hablan de lo ya guardado.
