# Decisiones de la versión 3: la copia cifrada del celular (paso 4.6d, la mitad de la copia)

Rama `v3-copia-cifrada`. La otra mitad (traer la copia y los archivos por cable con ADB) va en la rama `v3-cable`;
aquí todo trabaja contra el trait `whatsapp::celular::Celular` y, mientras se juntan, la fuente es `Carpeta` (la
carpeta WhatsApp que el usuario copió del celular al PC). Al juntar, el cable es otro `impl Celular` y nada más cambia.

Lo que decidió el usuario: su celular es Android y acepta prender la copia cifrada de extremo a extremo con la clave
de 64 dígitos. La clave la escribe en el Tablero y no se guarda en ningún lado.

1. **Sin migración nueva; el origen queda `cable`.** La columna `wa_mensajes.origen` (y `wa_juntados.origen`) ya
   admite `motor`, `exportacion` y `cable` (migración 0019, con `CHECK`). Poner `celular` obligaría a rehacer las dos
   tablas (SQLite no deja cambiar un `CHECK`) solo por el nombre. `cable` quiere decir «salió de la copia del
   celular», venga por el cable o de la carpeta copiada a mano. No se usó la migración provisional 0024.

2. **Cómo es la copia (`msgstore.db.crypt15`)**, sacado de proyectos públicos; no se copió código de ninguno:
   - *WhatsApp-Chat-Exporter* (KnugiHK, licencia **MIT**, `Whatsapp_Chat_Exporter/android_crypt.py`): la llave sale
     de la clave con `HMAC-SHA256(llave = 32 ceros, clave)` y luego `HMAC-SHA256(eso, "backup encryption" ‖ 0x01)`;
     AES-GCM con el vector de 16 bytes; la etiqueta son los 16 bytes antes de los 16 últimos; lo descifrado empieza
     con 0x78 (zlib) y descomprimido con «SQLite».
   - *wa-crypt-tools* (ElDavoo, licencia **GPL-3.0**: solo se leyó para entender el formato, nada de su código):
     la cabecera es un protobuf `BackupPrefix` precedido de su largo en «varint» (lo que algunos llaman «byte 0x01
     de funciones» es el segundo byte de ese varint cuando la cabecera pasa de 127 bytes); el campo 3 (`C15IV`) trae
     en su campo 1 el vector; al final va la etiqueta y un MD5 de todo lo anterior; si el MD5 no cuadra (copias de
     varios archivos), la etiqueta es lo último.
   - La derivación de la llave es exactamente HKDF-SHA256 sin sal con el texto «backup encryption» (una prueba lo
     compara con las dos HMAC de arriba), así que se usa la librería `hkdf`.

3. **Por partes, sin cargar la copia en memoria.** Una copia de años pesa varios GB. AES-GCM se arma con `aes`, `ctr`
   y `ghash` (de RustCrypto, las mismas que usa `aes-gcm` por dentro) leyendo de a 64 KB, descifrando y
   descomprimiendo al tiempo hacia el archivo de la base; la etiqueta se revisa al final. Una prueba compara el
   resultado y la etiqueta con la librería `aes-gcm` (solo en pruebas) en varios tamaños y cortes desparejos.

4. **La clave no se guarda en ningún lado.** No va a la base, ni a config.toml, ni al registro, ni a la auditoría.
   En Rust se pasa a bytes y el texto se borra de la memoria (`zeroize`) apenas llega; los bytes y la llave de AES
   se borran al terminar de abrir (antes de leer la base). `Clave` se muestra como «Clave(…)» si algo la imprime, y
   ningún error la lleva. En la pantalla el campo es de contraseña y se vacía apenas se toca «Abrir la copia».
   Límite conocido: la copia del texto que hace la ventana (WebView2 y Tauri) al pasarlo a Rust no se puede borrar
   desde el Tablero; vive solo en la memoria del proceso. Una prueba busca la clave (en texto, con y sin espacios,
   y en bytes) en todos los archivos de la carpeta de datos y de la temporal después de importar: no está.

5. **Clave equivocada: «La clave no abre esta copia», sin más.** Se nota en el primer pedazo (lo descifrado no
   empieza como zlib) o al final (la etiqueta no cuadra). No se dice si fue la clave o un archivo dañado (no hay
   forma de saberlo y no ayuda a nadie a adivinar), y no queda nada escrito. Una clave que no tiene 64 dígitos
   hexadecimales se rechaza antes con su propio mensaje. Si lo que falla es escribir en el disco (lleno, por
   ejemplo), se dice eso («revise que quede espacio en el disco»), no que la clave es mala; se aceptan espacios y guiones (WhatsApp la muestra en
   grupos de 4).

6. **La base descifrada va solo a una carpeta temporal de este PC** (`%TEMP%\tablero-copia-celular\<id>`) y se abre
   solo para leer. Se borra: al terminar bien de traer los chats (la copia se cierra sola), con «Cerrar la copia», al
   abrir otra copia, al cerrar la app (aunque se estén guardando chats: para, cierra la base y la borra) y al abrir
   la app si quedó algo (por ejemplo, si se apagó el PC). Antes de abrir se
   pide espacio libre de 4 veces lo que pesa la copia (va comprimida) más los 2 GB que se dejan siempre.

7. **Cuál copia se abre.** `Databases/msgstore.db.crypt15` (la de siempre, la más nueva); si no está, la de fecha más
   reciente (`msgstore-AAAA-MM-DD.1.db.crypt15`). Si solo hay `.crypt14` o `.crypt12` (copia sin la clave de 64
   dígitos), se le dice al usuario cómo prenderla. Solo se trae del celular ese archivo, no los otros.

8. **Qué se lee de la base del celular** (WhatsApp Android de 2022 en adelante): `message` (`_id`, `chat_row_id`,
   `from_me`, `key_id`, `sender_jid_row_id`, `timestamp` en milisegundos, `message_type`, `text_data`), `chat`
   (`_id`, `jid_row_id`, `subject`) y `jid` (`_id`, `user`, `server`); si faltan, «Esta copia es de una versión de
   WhatsApp que el Tablero todavía no sabe leer». Opcionales (si no están se sigue sin ellas): `message_media`
   (`file_path`, `file_size`, `file_hash`, `media_name`, `media_caption`), `message_quoted` (`key_id`),
   `message_edit_info` y `jid_map` (el número de un identificador interno «lid»). Se guardan los tipos 0 (texto),
   1 (foto), 2 (audio), 3 y 13 (video y GIF), 9 (documento) y 20 (sticker). Se saltan y se cuentan: 7 (avisos del
   sistema), 15 (eliminados) y todo lo demás (llamadas, ubicaciones, contactos, encuestas…). Las difusiones, los
   estados y los canales no aparecen en la lista.

9. **Cómo se junta.** Cada mensaje entra con su id de WhatsApp (`key_id`, el mismo que trae el motor) y su hora
   exacta (con segundos), por `juntar.rs` con origen `cable` y clave `<propio 0/1>:<key_id>`: lo que ya llegó por el
   motor se empareja por el id (regla 2); lo que llegó por «Exportar chat» (sin id), por minuto y texto (regla 3).
   Volver a importar no repite nada (`wa_juntados`).

10. **Cambio pequeño en `juntar.rs`:** si el mensaje que llega trae su id de WhatsApp, las reglas por contenido (3 y 4)
    solo lo emparejan con mensajes que llegaron sin id (los de una exportación, con «:» en `canal_id`). Por qué: dos
    mensajes con ids distintos son distintos; sin esto, dos «ok» del mismo minuto (uno del motor y otro del celular)
    se volvían uno. No cambia nada para la exportación (que no trae id). Prueba en `tests/copia.rs`.

11. **En qué número quedan los chats** (como manda el plan: «en el número del celular de donde vino»): el usuario
    escoge de cuál de sus números es el celular si tiene varios; con uno solo, ese. El chat de una persona se busca o
    se crea con `numeros::chat_de_persona` (sin mezclar números, decisión 147), buscando las dos formas en que
    WhatsApp lo puede tener (el número y el «lid» de `jid_map`), para no repetir uno que el motor guardó con el
    «lid»; uno nuevo queda con el número; un grupo es uno solo y queda anotado
    también en ese número. Los chats nuevos quedan «sin decidir», como cualquiera.

12. **Nombres y autores.** Grupo: su nombre en la copia. Persona: el nombre que ya tiene en el Tablero, el de
    Personas, o el número. En los grupos, cada mensaje queda con el número de quien lo escribió (el «lid» se cambia
    por el número con `jid_map`) y su nombre si ya se conoce (Personas o lo último que escribió). Lo propio, con el
    número propio.

13. **Citas, editados y eliminados.** La cita (`message_quoted.key_id`) va a `wa_mensajes.citado` (el id del
    mensaje al que responde, como el motor), también a un mensaje que ya estaba sin cita. Un mensaje en
    `message_edit_info` queda «editado» sin hora conocida (como en 4.6c, decisión 292): la copia trae solo el texto
    nuevo. Los eliminados no se guardan (no hay nada que guardar) y se cuentan.

14. **Archivos: solo los de los chats escogidos.** Por cada foto, audio, video, documento o sticker: si el mensaje ya
    tiene su archivo en el Tablero, nada; si la copia dice su huella (`file_hash`, SHA-256 en base64) y ese archivo ya
    está guardado, se usa ese sin traerlo; si no, se trae con `Celular::traer` a la carpeta de paso
    (`whatsapp\medios\.importando-…`, la misma de 4.6c, con su lista para limpiar lo de una vez cortada), se saca su
    huella, se reutiliza uno igual si ya está y si no se pone en `whatsapp\medios\<chat>\<AAAA-MM>\`. Lo que no
    quede ligado a ningún mensaje se borra. Un archivo que no está en la copia (o en la carpeta) se cuenta como
    «no está en la copia» sin romper nada, y lo mismo una ruta que no puede ser en el PC («:», «\\», «*», un
    nulo): si no, la importación se detendría ahí cada vez; cualquier otro error al traer detiene todo con su aviso (el cable se
    soltó): «Seguir» continúa.

15. **Espacio.** Antes de traer cada archivo se mira el disco de la carpeta de datos (`nucleo::disco::espacio`): si
    quedarían menos de 2 GB libres, se detiene con «Se detuvo porque queda poco espacio en el disco: libere espacio y
    toque «Seguir»».

16. **Por tandas, se puede detener y seguir.** Cada chat va por tandas de unos 500 mensajes (cortadas donde hay más
    de 3 minutos sin mensajes, a la fuerza a los 2.000): cada tanda trae sus archivos y se junta en sus propias
    transacciones (el servicio no espera). «Detener» para al terminar la tanda; lo guardado se queda y «Seguir» vuelve
    a pedir los mismos chats sin repetir nada (mensajes por `wa_juntados`, archivos porque el mensaje ya los tiene).
    Mientras la copia esté abierta no hay que volver a escribir la clave. Usa el mismo turno que «Importar chat
    exportado» (una importación a la vez).

17. **La pantalla.** En WhatsApp, junto a «Importar…», un botón con un celular abre «Abrir la copia del celular»:
    cómo prender la copia en el celular y copiarla, la carpeta (escribirla o «Escoger…»), la clave (campo de
    contraseña), de cuál número es el celular (solo si tiene varios) y «Abrir la copia». Después, la lista de chats
    de la copia con buscador: nombre, grupo, mensajes, desde–hasta y si ya está en el Tablero (y cuántos mensajes
    tiene); se escogen con casillas y «Traer los escogidos». Se ve cómo va (chat n de m, mensajes, archivos) cada
    0,8 s, con «Detener»; si se cierra el panel sigue por detrás y avisa al terminar. Todo texto de la copia se
    muestra escapado.

18. **Escoger la carpeta con el selector que ya había.** `elegir.rs` solo tenía el selector de archivos de Windows:
    se escoge `msgstore.db.crypt15` y se toma la carpeta WhatsApp de dos niveles arriba (si está en `Databases`).
    También se puede pegar la ruta de la carpeta.

19. **Sin avisos ni reglas por lo importado.** Lo que entra de la copia no sale como aviso de Windows ni dispara
    respuestas automáticas ni reglas de Claude (lo maneja `juntar`, como en 4.6c). Queda en el buscador y en la
    auditoría (`whatsapp_celular_importado`, solo el chat, sin contenido). El registro dice cuántos mensajes y
    archivos, nunca texto ni clave.

20. **Lo que no se pudo probar sin una copia real del usuario:** que el formato de una copia de hoy sea exactamente
    este (el campo 3 de la cabecera, la etiqueta y el MD5 al final) y que la base real tenga las columnas con estos
    nombres; que `key_id` de la copia sea igual al id que trae el motor (así lo dicen los proyectos públicos); la ruta
    de los archivos en `message_media.file_path`; y el tiempo y la memoria con una copia de varios GB. Las pruebas usan
    una copia inventada, cifrada en la prueba con el mismo formato.
