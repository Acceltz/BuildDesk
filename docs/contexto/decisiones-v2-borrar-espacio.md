# Decisiones de la versión 2: borrar y espacio (pasos 4.5i y 4.6a)

Se juntan con `08-decisiones.md` al cerrar la versión. Cada una con su porqué.

## Paso 4.5i: restablecer o borrar

1. **Dos botones por cuenta y por número, y «Borrar» en cada correo y cada chat.** «Restablecer» borra lo bajado y
   lo vuelve a traer; «Borrar» quita además la cuenta (su contraseña guardada) o el número (su sesión del motor) y lo
   de Claude. Lo suelto solo se borra (restablecer un correo o un chat no tiene sentido). Porque así lo pidió el
   usuario y es lo mínimo que cubre los dos casos: «se bajó mal» y «ya no lo quiero aquí».
2. **Primero se dice qué se borra, y una cuenta o un número piden escribir su nombre** (la dirección del correo o
   el nombre que le puso al número, sin importar mayúsculas). Lo suelto solo pide «Sí, borrar». Porque borrar una
   cuenta entera es grave y no se deshace con un clic; un correo suelto no lo es tanto.
3. **Justo antes se hace un respaldo de la base** en `respaldos\antes-de-borrar-<fecha y hora>` (lo suelto) o
   `respaldos\antes-de-borrar-cuenta-<fecha y hora>` (una cuenta o un número entero). De cada clase se guardan los dos
   más recientes, porque cada uno mide lo que la base (los días anteriores siguen en los respaldos diarios); van
   aparte para que dos borrados sueltos no se lleven el de antes de borrar una cuenta. Se recupera con «Recuperar
   este». Antes de copiar se deja una sola de las anteriores y se mira que quepa (lo que mide la base más los 2 GB de
   la decisión 19); si no cabe o el respaldo falla, no se borra nada y se dice qué hacer. En una cuenta o número
   entero eso se mira antes de detener el servicio; si algo falla ya detenido, la app igual se reabre (es la única
   forma de que el servicio vuelva) y el error se muestra al abrir. Para hacer lugar, **Configuración → Respaldos
   tiene «Borrar» en cada respaldo** (con confirmación); nunca deja borrar el único completo ni el más reciente que
   está sano (el más nuevo que pasa `quick_check`). El aviso de poco espacio de «Hoy», la pantalla de Espacio y el
   error de «no cabe el respaldo» llevan un botón a Respaldos. Con poco disco, **un correo o un chat suelto se puede
   borrar igual si ya hay respaldo diario de hoy** (completo y revisado al hacerlo): ese hace de respaldo de antes;
   lo único que no quedaría respaldado es lo que llegó de ese chat o correo después del respaldo diario. Se escogió
   así porque borrar lo suelto es justo la forma de liberar espacio desde la app, y obligar a una copia nueva lo
   impediría. Una cuenta o un número entero siempre necesitan su copia. (No hay botón para borrar solo los archivos
   grandes de WhatsApp; eso queda para otro paso.) Los archivos borrados (.eml, adjuntos, fotos) no van en ese respaldo: copiarlos
   ocuparía el mismo espacio que se quiere liberar; sí están en la copia a otro disco si el usuario la tiene.
4. **Todo lo de la base en una sola transacción; los archivos después.** Los archivos a borrar se apuntan en la tabla
   `archivos_por_borrar` (migración 0018) dentro de la misma transacción, y se borran del disco después del commit.
   Uno que no se puede borrar (abierto en otro programa) se queda apuntado con su error y se reintenta cada vez que
   arranca el servicio. Así nunca queda la base a medias, y un archivo huérfano no se pierde de vista.
5. **Un archivo solo se borra si ya nadie lo usa** (los repetidos se guardan una sola vez y los comparten varios
   correos o mensajes). La 0018 agrega índices por ruta para que esa pregunta sea inmediata. Las rutas apuntadas se
   aceptan solo si son relativas y dentro de la carpeta de datos. Las carpetas que quedan vacías (la de la cuenta,
   la del mes) se quitan; las de arriba (`correo`, `adjuntos`, `whatsapp\medios`…) se quedan.
6. **Lo compartido no se borra, solo pierde la cuenta borrada.** Un correo que llegó a dos cuentas propias queda en
   la otra (y pasa a ser «de» ella); un grupo que está en dos números propios queda con el otro número. Si el mismo
   teléfono está agregado dos veces, sus chats siguen con el otro.
7. **Una cuenta o un número entero se borran con el servicio detenido**: la app detiene el servicio (que cierra la
   lectura del correo y los motores de WhatsApp, que sueltan su sesión), borra con una conexión propia y se vuelve a
   abrir, como ya hacía «Recuperar este». Así nada escribe a medias de esa cuenta mientras se borra, y sus archivos se
   borran enseguida. Lo suelto se borra con el servicio andando: la transacción espera su turno (`BEGIN IMMEDIATE`) y
   sus archivos quedan apuntados y se borran al arrancar el servicio, antes de que empiece a leer. Con el servicio
   andando, una revisión puede haber escogido ese mismo archivo para otra fila (una foto reenviada a dos grupos) y
   estar por guardarla: borrarlo ahí dejaría esa foto rota para siempre. La pantalla dice que el espacio se libera
   al volver a abrir el Tablero.
8. **Al borrar un chat se borra también lo suyo en el buzón del motor** (`wa_motor_chats`, `wa_motor_mensajes`), para
   que la próxima revisión no lo vuelva a traer. Si después llegan mensajes nuevos de ese chat, vuelve a aparecer
   solo con esos (es lo esperado: el chat sigue existiendo en el celular). Con el conector viejo (ya retirado) un
   chat borrado volvería entero, porque se lee de la base del conector.
9. **Restablecer un número no borra los chats, ni lo que no volvería**: borra solo los mensajes que están en el
   buzón del motor (con sus archivos y su parte del buscador) y los vuelve a leer de ahí. Lo que trajo el conector
   viejo (la mayoría de la base real) o se importó de un «Exportar chat» nunca estuvo en el buzón: se queda tal cual,
   con sus archivos, y la revisión lo salta porque ya está guardado. La marca, el contrato, las etiquetas y lo de
   Claude de esos chats se quedan, porque son trabajo del usuario y no «lo bajado». Las fotos se vuelven a pedir a
   WhatsApp; las muy viejas pueden ya no estar allí (la pantalla lo dice).
10. **Restablecer una cuenta de correo** borra sus correos (los que no son también de otra cuenta), sus archivos y
    sus puntos de lectura, y deja la cuenta como recién agregada: la próxima revisión baja todo de nuevo desde la
    primera fecha. Si la primera descarga está limitada a unos meses (`meses_primera_descarga`), solo se borra lo de
    esa ventana (con 2 días de margen, porque la fecha del correo no siempre es la que usa el servidor): lo más viejo
    no volvería y se queda, con sus copias, así que al volver a leer se ve como ya bajado. Lo que el usuario ya borró
    del servidor no vuelve; la pantalla lo dice antes. Lo que el usuario puso a mano en esos correos (contrato, a
    cargo, nota, hecho) se pierde con ellos; por eso se avisa antes y hay respaldo.
11. **Lo de Claude que se borra**: conversaciones del panel con sus mensajes, «Cómo le hablo», alertas, reglas con que
    responde solo, respuestas automáticas, propuestas y preguntas de esos chats o correos, y los plazos que nacieron
    de un correo o mensaje borrado (si ningún correo que queda los usa). Los textos de audio (otro agente) se van
    solos con su mensaje (borrado en cascada); los resúmenes del día no se tocan. Al borrar (no al restablecer) se
    borran también las conversaciones del panel que Claude Code guardó en este PC (`<sesión>.jsonl` en
    `~\.claude\projects\…`, o en `CLAUDE_CONFIG_DIR`): tienen lo que Claude leyó del chat. Se buscan por el id de la
    sesión en cualquier carpeta de `projects` (el nombre de esa carpeta es cosa de Claude Code), y se prueba con una
    carpeta de mentira.
11b. **Contactos juntados solos**: al borrar, los contactos con `origen = 'auto'` que salían de lo borrado (el
    remitente de un correo, el número de un chat o de quien escribe) y que ya nada de lo que queda usa se quitan, y
    las fichas que quedan vacías (fuera del equipo, sin nota y sin contactos) también, como al quitar un contacto a
    mano. Los números se comparan solo por sus dígitos (como se guardan). Lo puesto a mano o aceptado de Claude no se
    toca. Una ficha juntada sola que se queda por otro contacto (por ejemplo, su WhatsApp, al borrar la cuenta de
    correo de donde salió su nombre) toma el nombre de lo que le queda: el de su WhatsApp, si no el de sus correos, si
    no el contacto mismo. Solo si todos sus contactos son juntados solos y su nombre es el que salía de lo borrado:
    un nombre que el usuario cambió a mano se respeta.
11c. **Un correo borrado suelto no vuelve** aunque la cuenta se lea otra vez desde el principio («Reintentar», un
    cambio en el servidor): queda su huella en `correos_borrados` (migración 0018: el SHA-256 del Message-ID, nada
    legible), que la descarga mira antes de bajar y antes de guardar. No se llena al borrar o restablecer una cuenta
    entera: si el usuario la agrega otra vez, sus correos deben volver.
12. **La auditoría anota qué se borró, sin el contenido**: la acción (`cuenta_correo_borrada`, `numero_whatsapp_borrado`,
    `correos_borrados`, `chat_borrado`, y las de restablecer), el nombre de la cuenta o del número en las enteras, y
    cuántos correos, chats, mensajes, archivos y cosas de Claude. Ni asuntos, ni nombres de chats, ni textos.

13. **Al juntar con las otras ramas, «Borrar» y «Restablecer» deben borrar también** (en `aplicar` de
    `apps/tablero/src/borrar.rs`, dentro de la misma transacción, sobre las tablas temporales `b_chats`, `b_jids`,
    `b_mensajes` y `b_correos`):
    - **ediciones**: `wa_cambios` de los chats borrados (por `chat_canal_id IN b_jids`), con la función que deja esa
      rama; también al restablecer un número (son cambios de mensajes que se borran y vuelven a llegar).
    - **importar-chat**: `wa_juntados` se va sola (cascada). Los mensajes importados de un archivo no están en el
      buzón del motor, así que «Restablecer» ya no los toca (decisión 9): no hace falta mirar `origen`. Al juntar,
      agregar a la prueba un mensaje importado que debe quedar después de restablecer.
    - **evidencia-resumen**: `claude_resumenes` de los chats o correos borrados (si guarda por chat o por correo);
      los resúmenes del día que solo los citan en el texto se quedan.
    - **Whisper**: para borrar, nada más; el texto del audio va en la misma fila del buscador del mensaje, que ya se
      borra por `busqueda_filas`. Si guarda archivos aparte (por ejemplo, el audio convertido), apuntarlos en
      `archivos_por_borrar`. **Pero su disparador recorre el buscador entero por cada audio** (`busqueda_wa_audio` de
      su 0016 busca la fila con `WHERE tipo = 'wa' AND objeto_id = new.id`, columnas del buscador sin índice): con la
      base grande son segundos por audio con la base trabada. Al juntar, una migración nueva, después de la 0016 y la
      0017, que haga `DROP TRIGGER busqueda_wa_audio` y lo vuelva a crear igual pero con
      `WHERE rowid IN (SELECT fila FROM busqueda_filas WHERE tipo = 'wa' AND objeto_id = new.id)` (el UPDATE de FTS5
      conserva el rowid, así que `busqueda_filas` sigue sirviendo).
    - **ediciones, en el buscador**: lo mismo en `whatsapp::ediciones::al_buscador`, que hace `UPDATE busqueda …
      WHERE tipo = 'wa' AND objeto_id IN (SELECT objeto_id FROM temp.b_editados)`: el filtro debe pasar a
      `rowid IN (SELECT f.fila FROM busqueda_filas f JOIN temp.b_editados e ON e.objeto_id = f.objeto_id
      WHERE f.tipo = 'wa')`, conservando la condición sobre el texto viejo.
    - La prueba `apps/tablero/tests/borrar.rs` debe agregar una fila de cada tabla nueva y revisar que se va.

## Paso 4.6a: espacio y rapidez

14. **Prueba de carga con datos inventados** (`apps/escritorio/src/datos/carga.rs`, `#[ignore]`): 150.000 correos
    (3 cuentas), 2.000 chats y 600.000 mensajes (un grupo con 50.000), en una carpeta temporal. Se corre a mano con
    `cargo test -p escritorio --release carga -- --ignored --nocapture` (con `TABLERO_CARGA` se reutiliza la carpeta).
    Mide el buscador, las pantallas, el cambio de nombre de un chat y el respaldo. Las cifras de antes y después
    están al final.
15. **Buscador: la fecha de cada fila sale de una tabla pequeña** (`busqueda_filas`, migración 0017: fila, tipo,
    id y fecha). Antes, para dejar los 200 más recientes, SQLite leía la fila entera (con todo el texto) de cada
    resultado: con una palabra común, cientos de miles. Ahora ordena con esa tabla y arma el pedazo resaltado solo
    de los 200 que se muestran. La misma tabla deja borrar un correo o un mensaje del buscador sin recorrerlo
    entero. Se llena sola desde los disparadores de siempre; una fila que no esté (por ejemplo, si otra parte del
    programa agrega al buscador sin pasar por ella) igual se encuentra, solo que se lee aparte.
16. **El nombre de los chats tiene su propio buscador** (`busqueda_chats`, migración 0017). Antes cada mensaje
    llevaba el nombre de su chat en el buscador, y cambiarle el nombre a un grupo grande reescribía todos sus mensajes
    (de 15 s a un minuto con la base trabada). Ahora el cambio toca una fila. El buscador muestra primero los chats
    cuyo nombre coincide (hasta 20, abren el chat) y después los mensajes, cada uno con el nombre de hoy de su chat.
    Cada mensaje sigue entrando al buscador con el nombre que tiene su chat ese día, así «nombre del chat + palabra»
    lo encuentra (la revisión notó que sin él esa búsqueda dejaba de encontrar los mensajes nuevos). Al cambiar el
    nombre, los ya guardados conservan el que tenían (reescribirlos es lo lento); el nombre nuevo se encuentra en el
    buscador de los chats.
17. **«Hoy» y la lista de correos con un índice que tiene todo lo que miran los filtros** (`correos_para_listas`,
    migración 0017, que reemplaza a `correos_por_fecha`). Las columnas que se agregaron a `correos` después quedan al
    final de cada fila, detrás del texto: para saber si un correo era urgente SQLite leía el correo entero, y «Hoy»
    recorría así toda la base (50 s en la prueba de carga). La primera vez que se abre la versión nueva con una base
    grande, la 0017 tarda (llena la tabla de filas y el índice); se mide abajo.
18. **Respaldo en caliente con la copia de SQLite** (en lugar de `VACUUM INTO`, que reescribe la base entera). Es una
    copia de las páginas tal cual, en un hilo aparte, y queda en modo normal (sin `-wal`) para poder recuperarla.
    Sirve para el diario, el de al cerrar, el de antes de borrar y la copia a otro disco. Como copia las páginas tal
    cual, una página dañada (el disco tiene bloques defectuosos) pasaría a la copia: el diario y el de al cerrar, que
    son los que podan los viejos, revisan la copia con `PRAGMA quick_check` antes de contarla; si no sale bien, el
    respaldo falla y no se borra ninguno de los buenos. El de antes de borrar no se revisa, para no alargar la espera
    del usuario.
19. **Espacio en disco: aviso con menos de 5 GB libres, y con menos de 2 GB las descargas grandes se detienen solas**
    (archivos de los chats y correos con sus adjuntos); siguen solas cuando vuelve a haber espacio, sin gastar
    intentos. El correo mira el espacio antes de pedir cada lote (no baja nada para botarlo) y eso no cuenta como una
    falla de la cuenta: no la pone en rojo ni alarga la espera de la próxima revisión. Los mensajes de WhatsApp
    (texto) se siguen guardando siempre, para no perder nada (la prueba lo comprueba con un mensaje que llega con poco
    espacio). 2 GB dejan lugar para
    la base, el respaldo diario y Windows; 5 GB dan tiempo de reaccionar. Si no se puede saber cuánto queda, no se
    detiene nada. Las pruebas usan un espacio de mentira por carpeta (`nucleo::disco::simular`).
20. **Configuración → Espacio** muestra además cuánto queda en el disco y WhatsApp por tipo (fotos, videos, audios,
    documentos, stickers), con el tamaño que la base anota al guardar cada archivo (un repetido cuenta una vez; no
    se recorre el disco otra vez). Mirar el espacio libre se hace fuera del hilo de la ventana.

21. **Abrir un chat usa el índice del chat.** Con la base grande, SQLite 3.54 (el de sqlx) escogía el índice de
    organización, chat y fecha saltándose la organización y ordenaba aparte todo el chat (6 a 8 s con 90.000
    mensajes). La consulta dice ahora qué índice usar (`INDEXED BY wa_mensajes_por_chat`).
22. **Lo que no se cambió**: el respaldo de antes de borrar copia la base entera, así que borrar un solo correo en
    una base muy grande tarda lo que el respaldo (unos 14 s con 2,7 GB; con 1,5 GB, unos 8 s). Se prefirió eso a
    borrar sin respaldo. El respaldo al cerrar el Tablero se sigue haciendo siempre, ahora en la cuarta o quinta
    parte del tiempo.

22b. **La búsqueda de Claude** (herramienta «buscar» del conector) usa el mismo camino que el buscador: ordena por
    fecha con `busqueda_filas`, deja de lo más reciente (2.000, o más si no alcanza) solo lo que Claude puede leer, y
    solo de eso saca el fragmento.
22c. **El aviso al abrir** ya no dice que «la vez anterior se está cerrando» cuando en realidad se está actualizando
    la base: dice que puede tardar unos minutos y que no lo cierre.

23. **Todo dentro del programa, sin ventanas**: el respaldo usa la copia de SQLite que ya viene dentro (librería
    `libsqlite3-sys`, que sqlx ya traía) y el espacio libre se pregunta a Windows directamente; nada de lo de estos
    dos pasos lanza un programa externo.

## Medidas (base de prueba grande, compilación optimizada, en este PC)

Base inventada de 2,5 a 2,7 GB: 150.000 correos (de 60 a 960 palabras), 2.000 chats, 600.000 mensajes (un grupo con
93.000). El peor de dos intentos. Ojo: mientras se medía, otros agentes compilaban en el mismo PC, así que los
tiempos de disco (respaldo, migración) son más lentos que con el PC tranquilo.

| Qué | Antes | Después |
|---|---|---|
| Buscar «obra» (muy común, 500.000 filas) | 59,3 s | 0,67 s |
| Buscar «acta de vecindad» | 26,7 s | 0,25 s |
| Buscar «tripla» (rara) | 7,2 s | 0,10 s |
| Buscar «pago» de una persona | 0,36 s | 0,07 s |
| Buscar un nombre de chat | (no existía) | 0,18 s |
| «Hoy» | 54,5 s | 0,004 s |
| Abrir el chat grande | 6,5 s | 0,12 s |
| Cambiar el nombre del chat grande | 62,8 s | 0,002 s |
| Respaldo (antes `VACUUM INTO`, ahora copia en caliente) | 106 a 134 s | 15 a 17 s (33 s con el PC muy ocupado) |
| Inicio, listas de correos y chats, preguntas, temas | menos de 1 s | menos de 0,01 s |
| Borrar un correo suelto (casi todo es el respaldo) | (no existía) | 14 s |
| Primera apertura con la 0017 (una sola vez) | — | 127 s con el PC muy ocupado |

Después de la revisión (otra base generada igual, 2,62 GB, en la misma corrida; el PC también ocupado):

| Qué | Antes | Después |
|---|---|---|
| Claude: herramienta «buscar» con «obra» | 19,3 s | 1,1 s |
| Buscar «obra» / «acta de vecindad» / «tripla» | (arriba) | 1,5 s / 0,19 s / 0,17 s |
| «Hoy» / abrir el chat grande / cambiarle el nombre | (arriba) | 0,15 s / 0,02 s / 0,002 s |
| Respaldo diario y al cerrar, ahora con su revisión (`quick_check`) | 155 s (`VACUUM INTO`, misma corrida) | 55 s |
| Borrar un correo suelto / un chat suelto (casi todo es el respaldo) | — | 12 s / 25 s |

La revisión de la copia cuesta: el respaldo diario y el de al cerrar pasan de unos 16 s a unos 55 s con una base de
2,6 GB (con la base real de hoy, unos 80 MB, son un par de segundos). Se acepta: sigue siendo la tercera parte de lo
que tardaba antes de esta versión, y sin ella un daño del disco se llevaría todos los respaldos buenos.

## Revisión (22 hallazgos corregidos)

Donde el arreglo propuesto no era del todo correcto, se hizo otro y aquí está el porqué:

- **Archivos de lo suelto** (hallazgo 5): se aplazan al arranque del servicio, como se propuso; volver a mirar el
  archivo dentro de la transacción no alcanzaba, porque la revisión escoge la ruta antes de tomar la suya.
- **Restablecer una cuenta de correo** (4 y 6): además de borrar solo la ventana de la primera descarga, al
  restablecer ya no se quitan las copias de la cuenta (`correo_copias`): los correos viejos que se quedan perderían su
  cuenta y, en el borde de la ventana, se repetirían. Se dejan 2 días de margen en esa fecha.
- **Contactos** (8): los números de WhatsApp se comparan por sus dígitos, en Rust (`personas::normalizar`); el SQL
  propuesto comparaba con `canal_id` entero (con `@s.whatsapp.net`) y habría borrado contactos en uso.
- **Correos borrados** (9): solo se anotan los borrados sueltos, y solo la huella del Message-ID; si se anotaran al
  borrar una cuenta entera, al agregarla otra vez sus correos no volverían.
- **Respaldo de antes de borrar una cuenta** (18): el prefijo propio (`antes-de-borrar-cuenta-`) empieza igual que el
  de lo suelto, así que la poda de lo suelto lo salta a propósito. Los nombres llevan milésimas: al podar antes de
  copiar, un nombre podía repetirse y quedar mal ordenado.
- **Sin espacio para el respaldo** (14): con una cuenta entera se mira antes de detener el servicio. Si algo falla ya
  detenido, la app se sigue reabriendo (es la única forma de que el servicio vuelva); el error se guarda y se muestra
  al abrir.
- **Búsqueda de Claude** (11): el filtro de lo que Claude puede leer se aplica después de ordenar, sobre lo más
  reciente (2.000, y si no alcanza se mira más); aplicarlo antes de ordenar obligaba a mirar cada resultado.
