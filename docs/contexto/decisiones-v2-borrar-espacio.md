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
3. **Justo antes se hace un respaldo de la base** en `respaldos\antes-de-borrar-<fecha y hora>` (se guardan los dos
   más recientes, porque cada uno mide lo que la base; los días anteriores siguen en los respaldos diarios). Se recupera con «Recuperar este». Si el
   respaldo falla, no se borra nada. Los archivos borrados (.eml, adjuntos, fotos) no van en ese respaldo: copiarlos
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
   abrir, como ya hacía «Recuperar este». Así nada escribe a medias de esa cuenta mientras se borra. Lo suelto se
   borra con el servicio andando: la transacción espera su turno (`BEGIN IMMEDIATE`).
8. **Al borrar un chat se borra también lo suyo en el buzón del motor** (`wa_motor_chats`, `wa_motor_mensajes`), para
   que la próxima revisión no lo vuelva a traer. Si después llegan mensajes nuevos de ese chat, vuelve a aparecer
   solo con esos (es lo esperado: el chat sigue existiendo en el celular). Con el conector viejo (ya retirado) un
   chat borrado volvería entero, porque se lee de la base del conector.
9. **Restablecer un número no borra los chats**: borra sus mensajes y archivos (y su parte del buscador) y los
   vuelve a leer desde el buzón del motor, que se queda. La marca, el contrato, las etiquetas y lo de Claude de esos
   chats se quedan, porque son trabajo del usuario y no «lo bajado». Las fotos y archivos se vuelven a pedir a
   WhatsApp; los muy viejos pueden ya no estar allí (pasa lo mismo que con cualquier archivo vencido).
10. **Restablecer una cuenta de correo** borra sus correos (los que no son también de otra cuenta), sus archivos y
    sus puntos de lectura, y deja la cuenta como recién agregada: la próxima revisión baja todo de nuevo desde la
    primera fecha. Lo que el usuario puso a mano en esos correos (contrato, a cargo, nota, hecho) se pierde con
    ellos; por eso se avisa antes y hay respaldo.
11. **Lo de Claude que se borra**: conversaciones del panel con sus mensajes, «Cómo le hablo», alertas, reglas con que
    responde solo, respuestas automáticas, propuestas y preguntas de esos chats o correos, y los plazos que nacieron
    de un correo o mensaje borrado (si ningún correo que queda los usa). Los textos de audio (otro agente) se van
    solos con su mensaje (borrado en cascada); los resúmenes del día no se tocan.
12. **La auditoría anota qué se borró, sin el contenido**: la acción (`cuenta_correo_borrada`, `numero_whatsapp_borrado`,
    `correos_borrados`, `chat_borrado`, y las de restablecer), el nombre de la cuenta o del número en las enteras, y
    cuántos correos, chats, mensajes, archivos y cosas de Claude. Ni asuntos, ni nombres de chats, ni textos.

13. **Al juntar con las otras ramas, «Borrar» y «Restablecer» deben borrar también** (en `aplicar` de
    `apps/tablero/src/borrar.rs`, dentro de la misma transacción, sobre las tablas temporales `b_chats`, `b_jids`,
    `b_mensajes` y `b_correos`):
    - **ediciones**: `wa_cambios` de los chats borrados (por `chat_canal_id IN b_jids`), con la función que deja esa
      rama; también al restablecer un número (son cambios de mensajes que se borran y vuelven a llegar).
    - **importar-chat**: `wa_juntados` se va sola (cascada). Ojo con la columna `origen`: los mensajes importados de
      un archivo no están en el buzón del motor, así que «Restablecer» un número los perdería para siempre. Al
      juntar, «Restablecer» no debe borrar los mensajes con `origen` de importado (o debe avisarlo antes).
    - **evidencia-resumen**: `claude_resumenes` de los chats o correos borrados (si guarda por chat o por correo);
      los resúmenes del día que solo los citan en el texto se quedan.
    - **Whisper**: nada más; el texto del audio va en la misma fila del buscador del mensaje, que ya se borra por
      `busqueda_filas`. Si guarda archivos aparte (por ejemplo, el audio convertido), apuntarlos en
      `archivos_por_borrar`.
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
    Los mensajes ya guardados conservan en el buscador el nombre que tenía el chat (quitarlo era reescribir 600.000
    filas al actualizar); los nuevos entran sin él.
17. **«Hoy» y la lista de correos con un índice que tiene todo lo que miran los filtros** (`correos_para_listas`,
    migración 0017, que reemplaza a `correos_por_fecha`). Las columnas que se agregaron a `correos` después quedan al
    final de cada fila, detrás del texto: para saber si un correo era urgente SQLite leía el correo entero, y «Hoy»
    recorría así toda la base (50 s en la prueba de carga). La primera vez que se abre la versión nueva con una base
    grande, la 0017 tarda (llena la tabla de filas y el índice); se mide abajo.
18. **Respaldo en caliente con la copia de SQLite** (en lugar de `VACUUM INTO`, que reescribe la base entera). Es una
    copia de las páginas tal cual, en un hilo aparte, y queda en modo normal (sin `-wal`) para poder recuperarla.
    Sirve para el diario, el de al cerrar, el de antes de borrar y la copia a otro disco.
19. **Espacio en disco: aviso con menos de 5 GB libres, y con menos de 2 GB las descargas grandes se detienen solas**
    (archivos de los chats y correos con sus adjuntos); siguen solas cuando vuelve a haber espacio, sin gastar
    intentos. Los mensajes de WhatsApp (texto) se siguen guardando siempre, para no perder nada. 2 GB dejan lugar para
    la base, el respaldo diario y Windows; 5 GB dan tiempo de reaccionar. Si no se puede saber cuánto queda, no se
    detiene nada. Las pruebas usan un espacio de mentira por carpeta (`nucleo::disco::simular`).
20. **Configuración → Espacio** muestra además cuánto queda en el disco y WhatsApp por tipo (fotos, videos, audios,
    documentos, stickers), midiendo los archivos de verdad (un repetido cuenta una vez).

21. **Abrir un chat usa el índice del chat.** Con la base grande, SQLite 3.54 (el de sqlx) escogía el índice de
    organización, chat y fecha saltándose la organización y ordenaba aparte todo el chat (6 a 8 s con 90.000
    mensajes). La consulta dice ahora qué índice usar (`INDEXED BY wa_mensajes_por_chat`).
22. **Lo que no se cambió**: el respaldo de antes de borrar copia la base entera, así que borrar un solo correo en
    una base muy grande tarda lo que el respaldo (unos 14 s con 2,7 GB; con 1,5 GB, unos 8 s). Se prefirió eso a
    borrar sin respaldo. El respaldo al cerrar el Tablero se sigue haciendo siempre, ahora en la cuarta o quinta
    parte del tiempo.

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
