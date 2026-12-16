# Decisiones

Cada decisión con fecha y por qué. Las que tomó el usuario lo dicen.

## 2026-12-14 · Pasos 0 y 1

### Las escogió el usuario

1. **Carpeta del proyecto:** la que proponía el plan.
2. **Carpeta de datos:** `TableroObras` en la raíz del perfil del usuario (la que proponía el plan: fuera
   de OneDrive y de AppData).

### Paso 0

3. **Herramientas:** ya estaba todo; no se instaló nada. Rust 1.100.1 con rustup 1.29.3 (instalado en otro perfil
   de Windows y usado con `CARGO_HOME` y `RUSTUP_HOME`), clippy y rustfmt, Visual Studio Build
   Tools 2022 con C++, Git 2.56.1 y Claude Code.
4. **Workspace:** edición 2024, versiones de las librerías fijadas una sola vez en el `Cargo.toml` de la raíz.
5. **`correo` y `whatsapp` quedan vacíos** (solo un comentario) hasta sus pasos, sin dependencias, para que la
   compilación no dé avisos.
6. **Git:** repositorio local, rama `main`, sin remoto y sin commit hasta que el usuario lo pida.

### Paso 1 · Carpeta de datos

7. `TABLERO_DATOS` debe ser una ruta completa; si está vacía cuenta como no definida.
8. **OneDrive y Dropbox:** se niega si alguna carpeta de la ruta se llama `OneDrive`, `OneDrive - …`, `Dropbox`
   o `Dropbox (…)`, o si la ruta cae dentro de las raíces que Windows publica (`OneDrive`, `OneDriveConsumer`,
   `OneDriveCommercial`). No se lee la configuración interna de Dropbox: una carpeta de Dropbox renombrada a
   otro nombre no se detectaría (caso raro; se puede agregar si hace falta).
9. **Un solo proceso escribe:** el servicio toma un candado de archivo (`servicio.candado`). Un segundo servicio
   se niega con un mensaje claro. Windows suelta el candado solo si el proceso muere, así que no queda trabado.
10. **Comando nuevo `tablero estado`** (no estaba en el plan): muestra la carpeta, si el servicio corre, las
    migraciones, los años de festivos y el último respaldo, abriendo la base en solo lectura. Sirve para revisar
    sin escribir nada.

### Paso 1 · config.toml

11. De fábrica: `[organizacion]` (id UUID creado una sola vez y nombre «Mi organización»), `[respaldo]` (hora 2,
    conservar 14) y `[registro]` (nivel info, conservar 30 archivos). Se escribe con comentarios para quien lo
    abra. Se crea solo si no existe, sin pisar uno existente. Valores malos dan un error que dice cuál.
12. Lo del correo (meses de la primera descarga, minutos entre revisiones, cuentas) se agrega en el paso 2;
    las secciones que falten toman los valores de fábrica.

### Paso 1 · Claves (DPAPI)

13. `CryptProtectData`/`CryptUnprotectData` del usuario actual, sin ventanas (`CRYPTPROTECT_UI_FORBIDDEN`) y con
    una «entropía» propia de la app: otra app del mismo usuario no las descifra por accidente.
14. El texto claro que devuelve Windows se borra de la memoria antes de liberarla.
15. Nombres de clave solo con letras, números, `.`, `-`, `_` y `@`, para que ningún nombre se salga de `claves\`.
    Se escribe a un archivo temporal y luego se cambia, para no dejar una clave a medias.

### Paso 1 · Base de datos

16. **La migración 0001 trae solo las tablas del núcleo:** organizaciones, empresas, contratos, festivos,
    preguntas, plazos y auditoría. Las de correo (`cuentas_correo`, `correos`, `adjuntos`, `reglas`) van en la
    0002 del paso 2 y las de WhatsApp en la del paso 3. Por qué: una migración que ya corrió no se edita, y el
    esquema del correo se diseña mejor cuando se programe el correo.
17. `organizaciones` no lleva `organizacion_id` (su `id` es ese). `festivos` usa como llave
    (organización, fecha) en vez de un UUID. Las demás tablas llevan `organizacion_id`; una prueba lo revisa.
18. **Auditoría que solo se agrega:** dos disparadores de SQLite impiden cambiarla o borrarla. Es lo único propio
    de SQLite en el esquema; al pasar a PostgreSQL se reescriben.
19. Modo WAL, `synchronous = NORMAL`, espera de 10 s si está ocupada y claves foráneas activas. La app abre en
    solo lectura.
20. Fechas con hora en UTC con formato ISO 8601 (`2026-12-14T19:24:05Z`); fechas sin hora como `AAAA-MM-DD`.
21. Se usa sqlx sin las consultas revisadas al compilar, para no necesitar una base al compilar.
22. El servicio anota en la auditoría el inicio, el cierre y cada respaldo.

### Paso 1 · Respaldo

23. Cuándo: **al arrancar si falta el del día** (si el PC estaba apagado a las 2:00 no se queda sin respaldo),
    todos los días a la hora de `config.toml` (2:00) y **al cerrar** con Ctrl+C o al cerrar la ventana.
24. Si ya hay respaldo del día se reemplaza por el más reciente (se escribe a un archivo temporal y se cambia).
25. **Se guardan las 14 carpetas de fecha más recientes**, no «los de los últimos 14 días»: si el PC pasa días
    apagado no se borran todos. Lo que no tenga nombre de fecha en `respaldos\` no se toca.
26. El servicio se cierra bien con Ctrl+C, Ctrl+Pausa o al cerrar la ventana (hace el respaldo final). Al
    apagar el PC, Windows lo cierra sin avisar; por eso existe el respaldo al arrancar. Probado el 2026-12-14
    con Ctrl+Pausa en una carpeta temporal: respaldo final hecho y «Servicio cerrado».
27. Un respaldo que falla se anota en el registro y el servicio sigue.

### Paso 1 · Días hábiles

28. **Festivos calculados por la ley** (Ley 51 de 1983, «Ley Emiliani»: fijos, trasladados al lunes y los que
    dependen de la Pascua), no escritos a mano. El servicio los guarda en la tabla `festivos` desde 2026 hasta el
    año siguiente al actual, y el conteo usa los de la base. Probados contra el calendario oficial 2026 y 2027
    (18 cada año); los del prototipo coinciden.
29. **Fuera de los años cargados, el conteo da error** en vez de un plazo equivocado.
30. Cómo se cuenta (igual que el prototipo): el plazo empieza el día siguiente; sábados, domingos y festivos no
    cuentan. Los cinco casos del prototipo pasan.

### Paso 1 · Registro y pruebas

31. Registro en pantalla y en `registro\tablero.AAAA-MM-DD.log`, con la hora local del PC; se guardan 30 archivos.
32. **Pruebas y `TABLERO_DATOS`:** las del ejecutable ponen `TABLERO_DATOS` en una carpeta temporal del proceso
    que arrancan. Las internas del núcleo reciben la carpeta temporal directamente, porque cambiar una variable
    de entorno dentro de pruebas que corren a la vez hace que se pisen. Ninguna prueba usa la carpeta real.

## 2026-12-14 · Cómo arranca el servicio

33. **Lo escogió el usuario: el servicio corre solo mientras la app está abierta.** Nada arranca solo con
    Windows y no hay servicio de Windows. Se descartaron: arrancar escondido al entrar a Windows y un servicio de
    Windows de verdad (este último correría con otra cuenta y no podría leer las claves de DPAPI del usuario).
34. Cómo se hace en el paso 4: la app (Tauri) corre el servicio dentro de su mismo proceso, así sigue habiendo
    un solo proceso que escribe en la base. Al cerrar la app se hace el respaldo final y el servicio se detiene.
    `tablero servicio` queda para pruebas y para correrlo a mano mientras no exista la app.
35. Lo que implica:
    - Mientras la app está cerrada no entra nada. Al abrirla se pone al día: en el paso 2 la lectura por UID
      (IMAP) y por consulta delta (Microsoft) tiene que traer todo lo que llegó con la app cerrada.
    - El respaldo de las 2:00 solo ocurre si la app está abierta a esa hora. Lo cubren el respaldo al abrir (si
      falta el del día) y el respaldo al cerrar, que ya existen.
    - WhatsApp (paso 3): hay que revisar cuánto tiempo guarda WhatsApp los mensajes para un dispositivo vinculado
      que estuvo desconectado, y avisar en la app si lleva muchos días sin abrirse.
    - El plan (`1.17.1.08`) dice que la app solo lee y el servicio es aparte: queda reemplazado por esta
      decisión.

## 2026-12-14 · Paso 2: correo

El usuario dijo «sigue con el siguiente paso» tras revisar el paso 1.

### Base

36. **Tablas de correo en una migración aparte** (`0002_correo.sql`): `cuentas_correo`, `cuentas_carpetas`
    (hasta dónde se leyó cada carpeta), `correos`, `correo_copias`, `adjuntos` y `reglas`. La `0001` no se tocó.
37. **Un correo se guarda una sola vez por organización**, identificado por su Message-ID. Si llega a varias
    cuentas propias (por ejemplo sale de la interventoría y entra a la obra), queda una fila y cada cuenta donde
    está se anota en `correo_copias`. Si primero se vio como enviado y luego como recibido en otra cuenta propia,
    pasa a «recibido» por esa cuenta y gana nivel, plazo y contrato del lado que lo recibe.
38. Correo sin Message-ID: se le da uno sacado de su contenido (`sin-id-<huella>`), así tampoco se duplica.
39. Las rutas del .eml y de los adjuntos se guardan **relativas a la carpeta de datos**: si la carpeta se mueve,
    la base sigue sirviendo. Nombres de archivo seguros para Windows (sin caracteres prohibidos ni nombres
    reservados, máximo 150 letras).

### Lectura

40. **Gmail y hosting por IMAP, solo lectura**: se abre la carpeta con EXAMINE y se baja con BODY.PEEK, así
    nada queda marcado como leído. Recibidos (INBOX) y Enviados (la carpeta marcada `\Sent`, o la que se llame
    Enviados / Sent / Elementos enviados).
41. **Microsoft 365 por Microsoft Graph** con consulta delta (solo trae lo nuevo) y el original con `$value`.
    Inicio de sesión con código de dispositivo, sin guardar contraseñas. El inicio de sesión se programó a mano con
    reqwest en vez de la librería `oauth2`: son tres llamadas y así hay una dependencia menos. Cómo registrar la
    app en Entra: `10-microsoft-365.md`.
42. **Primera descarga: 6 meses** (`meses_primera_descarga` en config.toml). Luego solo lo nuevo: por UID en
    IMAP, por el enlace delta en Microsoft. Si el servidor renumera la carpeta (otro UIDVALIDITY) o el enlace
    delta vence, se vuelve a leer desde 6 meses atrás; lo ya guardado no se duplica.
43. **Lotes de 25** correos, y después de cada lote se guarda hasta dónde se leyó: si se cierra la app a mitad de
    la primera descarga, sigue donde iba.
44. **Revisar cada 5 minutos** (`minutos_entre_revisiones`), **4 cuentas a la vez** (`cuentas_a_la_vez`). Se
    descartó por ahora quedarse «escuchando» (IDLE): con 60 cuentas serían 60 conexiones abiertas y Gmail limita
    eso; 5 minutos alcanza para correo. Se puede revisar más adelante.
45. **Una cuenta que falla no detiene las demás.** Queda en estado «error» con el último error y cuántos van
    seguidos, y se reintenta esperando 1, 2, 4, 8… minutos hasta 1 hora. Cuando vuelve a funcionar se limpia.
46. Conexión sin cifrar solo hacia este mismo PC (127.0.0.1), para las pruebas. Toda cuenta real va cifrada.
47. El registro nunca muestra asunto, texto, contraseña ni token: solo la cuenta y cuántos correos.

### Clasificación

48. **Contrato**, en este orden: el de la cuenta (si atiende uno solo) → regla por remitente → regla por dominio
    (incluye subdominios) → un solo código de contrato en el asunto → regla por palabra. Si nada aplica y es un
    correo recibido, queda una **pregunta** «¿de qué contrato es…?». Lo enviado sin contrato no pregunta.
49. **Prioridad** (solo recibidos), la primera que aplique: regla del remitente → regla del dominio → regla de
    palabra (la más urgente) → boletín o lista de correo = P4 → palabras de P1, plazo de 3 días hábiles o menos o
    derecho de petición = P1 → enviado por una máquina = P3 → palabras de P2 o plazo más largo = P2 → solo en
    copia = P3 → si nada, P3. Cada correo guarda **por qué** quedó así («dice "requerimiento"», «código C001 en
    el asunto»…), para que la persona entienda y corrija.
50. Las palabras de P1 y P2 vienen de fábrica en `config.toml` y se pueden cambiar ahí; no están en el código.
    Se comparan sin tildes ni mayúsculas y al comienzo de palabra.
51. **Plazos**: «N días hábiles» en el texto, «N días calendario» y el derecho de petición (Ley 1755: 15 días
    hábiles; 10 si pide copias, documentos o información; 30 si es consulta). Se cuentan con los festivos desde
    la fecha del correo (hora de Colombia) y quedan **«por revisar»**: la app propone, la persona confirma.
52. Lo enviado queda «hecho»; lo recibido, «nuevo».
53. Enlace para abrir el correo en el navegador: el de Microsoft (`webLink`); en Gmail una búsqueda por
    Message-ID (`#search/rfc822msgid:…`), que abre el correo exacto; en hosting no hay, se abre el .eml.

### Comandos y servicio

54. Comandos nuevos: `contrato agregar|lista`, `correo agregar|cuentas|revisar|lista`, `regla agregar|lista` y
    `preguntas`. **Los que escriben se niegan si el servicio está corriendo** («cierre el servicio…»), para que
    siga habiendo un solo escritor. Los que solo leen funcionan con el servicio abierto.
55. `correo agregar` pregunta lo que falte; la contraseña no se ve al escribirla y **se prueba antes de
    guardarla** (si no conecta, no se guarda nada). En Gmail se pide la contraseña de aplicación de 16 letras
    (Gmail no acepta la normal por IMAP).
56. Quedan para después: importar las 60 cuentas desde una hoja de cálculo (CSV), responder las preguntas y
    corregir contrato/prioridad (se vuelve regla) desde la app (paso 4), borrar o pausar una cuenta desde un
    comando, y avisos de P1.

### Pruebas

57. Todo se prueba sin cuentas reales: un buzón de mentira en memoria, un **servidor IMAP de mentira en
    127.0.0.1** y **Microsoft de mentira con wiremock**, con seis correos inventados (dominios `.example`) en
    `crates/correo/tests/correos/`. El `.gitignore` deja fuera todo `.eml` menos esos.

## 2026-12-14 · Revisión antes del paso 3 (ponytail)

El usuario pidió revisar el código con la skill ponytail antes y después del paso 3, y que el código quede
bien separado para poder cambiar el conector de WhatsApp sin romper lo demás.

58. **Arreglado:** si una revisión de correo se caía por un error interno (pánico), esa cuenta quedaba trabada
    y ocupando un puesto de «cuentas a la vez» hasta reiniciar el servicio. Ahora cada tarea se sigue por su
    número, la cuenta queda en error y se reintenta con espera.
59. Juntadas en un solo lugar cosas repetidas: la revisión de «es este mismo PC» (`imap::es_local`), la hora de
    Colombia (`clasificar::colombia`), la limpieza del nombre de la cuenta, y `nombre_seguro` y `escribir`, que
    pasaron al núcleo (`nucleo::carpeta`) porque también los usa WhatsApp. `nombre_seguro` ahora también
    evita COM1–COM9 y LPT1–LPT9, nombres que Windows no deja usar.
60. El servicio quedó partido por tarea: `servicio.rs` (ciclo, respaldo, cierre), `servicio/correo.rs` y
    `servicio/whatsapp.rs` (los turnos de cada uno).

## 2026-12-14 · Paso 3: WhatsApp

61. **Canal: el conector de WhatsApp que ya corre en el PC** (lo escogió el usuario, «sujeto a cambios en el
    futuro»). Ese conector ya está vinculado al número, guarda todo en su carpeta `store` y arranca con
    Windows. El Tablero **solo lee** sus bases (`messages.db`, `whatsapp.db`) y le pide los archivos por su API
    local. Ventajas: no hay otro WhatsApp vinculado, no suma riesgo de bloqueo, y como el conector sigue
    guardando con el Tablero cerrado, al abrirlo no se pierde nada (resuelve lo de la decisión 35). Se
    descartaron: un WhatsApp vinculado propio en Rust (otro dispositivo, librería nueva y no oficial), la API
    oficial (no lee los grupos que ya existen) y exportar a mano (no es automático).
62. **Para poder cambiar de canal:** todo lo del conector está en un solo archivo, `crates/whatsapp/src/conector.rs`.
    El resto (`chats.rs`, `sincronizar.rs`, comandos, servicio) solo conoce el «trait» `Canal` (chats, mensajes
    y archivos). Cambiar de canal = escribir otro `impl Canal` y cambiar `whatsapp::abrir`.
63. Las bases del conector se abren en solo lectura y sin cambiarles nada (ni el modo del diario); una prueba
    comprueba que quedan idénticas byte a byte. Riesgo conocido: el conector usa el diario clásico de SQLite;
    mientras el Tablero lee (milisegundos), una escritura del conector tiene que esperar. Las lecturas son
    cortas y cada minuto; el otro lector que ya existe (Claude) hace lo mismo cada 10 segundos.
64. **Tres marcas:** sin decidir (solo nombre, si es grupo y fecha del último mensaje), trabajo (con contrato
    opcional, porque un grupo puede tocar varios contratos) y personal. **De un chat personal solo queda una
    huella** (SHA-256 del identificador) en `wa_personales`, para no volver a mostrarlo: ni nombre, ni número,
    ni mensajes, ni en la auditoría. Un chat que ya tiene mensajes de trabajo guardados no se puede marcar
    personal (para no borrar datos de trabajo); quitarlos queda para después.
65. **Al marcar un chat de trabajo se guardan también sus mensajes de los últimos 6 meses**, no solo desde ese
    momento como decía el plan: el plan suponía un WhatsApp vinculado nuevo, sin historia; el conector la
    tiene desde agosto de 2025. Mismo plazo que la primera descarga del correo.
66. Lo nuevo se lee por fecha; cada revisión vuelve a mirar el último día por si un mensaje llegó tarde
    (los repetidos se descartan por su identificador). El conector guarda la fecha como texto con la hora del
    PC: si el PC cambia de zona horaria, la relectura de un día lo cubre (anotado en el código).
67. **Archivos:** fotos, audios, videos y documentos de los chats de trabajo van a
    `whatsapp\medios\<chat>\<AAAA-MM>\`; los stickers y las reacciones no se bajan. Si un archivo no se pudo
    bajar, el mensaje se guarda igual y el archivo se reintenta en las revisiones siguientes, hasta 5 veces.
    Si el conector está apagado, la revisión se corta sin marcar nada como fallido y sigue después.
68. Los nombres de quien escribe salen de los contactos del conector; en los grupos, WhatsApp identifica a
    muchos por un código («LID») en vez del número, y se traduce con la tabla del conector. No se hizo una
    tabla `wa_contactos` aparte (el plan la nombraba): el nombre queda en cada mensaje.
69. **Revisión cada minuto**, una a la vez. Si el conector no contesta, espera 1, 2, 4… minutos hasta una hora y
    el error se anota una sola vez en el registro, no cada minuto.
70. config.toml: sección `[whatsapp]` con `carpeta_conector` (vacía = WhatsApp apagado) y `url_conector`.
    No lleva el token del conector: se lee de su carpeta cuando hace falta y nunca sale en el registro.
71. Comandos: `whatsapp chats`, `whatsapp marcar --chat … --trabajo [--contrato …] | --personal`,
    `whatsapp revisar` y `whatsapp mensajes --chat …`. El chat se busca por un pedazo del nombre (sin importar
    mayúsculas) o por su identificador; si coinciden varios, se nombran.
72. Quedan para después: las preguntas «¿es de trabajo este chat?» en la app (paso 4; con 467 chats no tiene
    sentido crear 467 preguntas desde ya), quitar la marca de trabajo, y que Claude prepare respuestas (MCP).
    Nada se envía por WhatsApp desde el Tablero.
73. Pruebas sin datos reales: un canal en memoria, y una carpeta `store` de mentira con las mismas tablas del
    conector y chats inventados, más su API de descargas con wiremock.

## 2026-12-14 · Paso 4: la app

El usuario: «sigue con el paso 4, probaremos los whatsapp y los correos con la app construida».

74. Revisión ponytail antes del paso 4: vale la que se hizo al cerrar el paso 3 (no hubo cambios de código
    entre las dos). La de después del paso 4 está en el n.º 85.
75. **App de escritorio con Tauri 2** (`apps/escritorio`, ejecutable `tablero-app.exe`), como dice la
    arquitectura. La pantalla es HTML, CSS y JavaScript sin herramientas extra (`ui/`, sin Node ni npm), con el
    sistema visual del prototipo del plan (colores, letra, tarjetas, botones). Usa el WebView2 que ya trae
    Windows 11. Sin instalador por ahora: se abre `target\release\tablero-app.exe` o su acceso directo.
76. **La app corre el servicio en su mismo proceso** (decisión 34): al abrirse toma la carpeta como servicio y
    arranca correo y WhatsApp; al cerrar la ventana hace el respaldo final y suelta la carpeta. Si
    `tablero servicio` ya está corriendo en una consola, la app abre y muestra el aviso en vez de los datos.
    Mientras la app está abierta, los comandos de consola que escriben se niegan y piden cerrarla.
77. Para que consola y app usen el mismo código, `apps/tablero` también es librería (`servicio`, `sesion`), y el
    alta de cuentas pasó a `correo::alta`. `servicio::correr` recibe cuándo cerrarse (Ctrl+C en la consola,
    cerrar la ventana en la app).
78. Pantallas: **Inicio** (cuentas de correo con su estado y error, WhatsApp, contratos, último respaldo, agregar
    cuenta), **Correo** (como el prototipo: cuentas, prioridad y contrato a la izquierda; lista; el correo con su
    texto, adjuntos y el original), **WhatsApp** (sin decidir y de trabajo; marcar de trabajo con contrato, o
    personal con doble confirmación; la conversación con fotos y documentos) y **Contratos** (lista y agregar).
    Lo demás del prototipo espera, como dice el plan.
79. Desde la app se escribe solo: contratos, cuentas de correo y la marca de los chats. Los correos se ven pero
    todavía no se marcan hechos, no se asignan ni se responden, y las preguntas no se contestan en pantalla.
    Nada se envía.
80. Cuentas desde la app: Gmail y hosting con contraseña (se prueba la conexión antes de guardar nada);
    Microsoft 365 con el código de Microsoft, que la app muestra con un botón para abrir la página.
81. Seguridad de la pantalla: solo corre su propio código (política CSP); solo puede mostrar archivos de
    `whatsapp\medios` (no la base ni las claves); abrir un archivo solo funciona dentro de la carpeta de datos,
    y un enlace solo si es https. Se abre con el programa de Windows para cada tipo de archivo (no con
    `explorer`, que se confunde con las comas en los nombres).
82. **Arreglo:** con la app abierta, un chat marcado personal mientras corría una revisión podía volver a
    aparecer (la revisión ya tenía la lista vieja). Ahora se vuelve a comprobar al escribir. Tiene prueba.
83. La lista de correo muestra los 300 más recientes del filtro (anotado en el código); con muchas cuentas
    hará falta buscar por texto o paginar.
84. Pruebas: las funciones de la app con carpeta temporal; el cierre del servicio (respaldo y candado); y la
    ventana real abierta sobre una carpeta temporal con datos inventados, recorrida pantalla por pantalla por el
    puerto de depuración de WebView2 (capturas, marcar chats, agregar contrato y cuenta con error, cierre, y el
    aviso cuando el servicio ya corre en una consola). Sin cuentas ni chats reales.
85. Revisión ponytail después del paso 4. Arreglado: abrir archivos con comas en el nombre, la pantalla podía
    pedir cualquier archivo de la carpeta (ahora solo fotos de WhatsApp), y la política de seguridad bloqueaba
    el canal rápido entre pantalla y programa. Queda anotado: si se cierra el panel mientras Microsoft espera el
    código, la espera sigue hasta que el código vence (15 minutos) y la cuenta se agrega si se completa.

## Ajustes a la app y pedidos del usuario del 2026-12-14 (paso 4.1)

86. **Datos junto al programa** (pedido del usuario): la carpeta de datos es `datos\` al lado del ejecutable.
    `instalar.cmd` deja la app en `programa\` dentro del repositorio (no se usa `target\`, que
    `cargo clean` borra). Los datos de la carpeta anterior se copiaron ahí; la carpeta vieja
    quedó renombrada como respaldo hasta que el usuario la borre. Se quitó la librería `directories`, que ya no
    se usa. `programa\` está en `.gitignore`.
87. **Menú Configuración** en la app: historial del correo, revisión, palabras P1 y P2, Microsoft (Id. de
    aplicación e inquilino, con los pasos para registrarla), WhatsApp, nombre, respaldo y registro. Se guarda en
    config.toml (se escribe aparte y se cambia de nombre, para no dejarlo a medias), se revisa antes de guardar y
    la app se reabre sola con el respaldo hecho. El identificador de la organización no se toca.
88. **Todo el historial del correo** (pedido del usuario): `meses_primera_descarga = 0` quiere decir todo (se
    busca desde 1990) y es lo de fábrica. Si se amplía el historial, las cuentas olvidan hasta dónde leyeron y
    vuelven a buscar desde la nueva fecha; lo que ya estaba no se duplica (se bajan otra vez, se descartan por
    Message-ID). Gmail sigue con contraseña de aplicación; Microsoft necesita el Id. de aplicación (no hay
    contraseña de aplicación que sirva: Microsoft quitó el acceso IMAP con contraseña).
89. **Todo el historial de WhatsApp**: al marcar un chat de trabajo se guarda todo lo que el conector tenga de
    él (antes, 6 meses). Revisado: el Tablero tenía exactamente los mismos mensajes que el conector en los 7
    chats de trabajo; lo que falta es lo que el conector nunca recibió (WhatsApp manda poco historial al
    vincular) y 36 fotos viejas que WhatsApp ya borró de sus servidores. Eso se resuelve con el motor propio (97).
90. **Casi en tiempo real:** WhatsApp se revisa cada 10 segundos (lee la base del conector en este PC; los
    chats sin cambios ya no se reescriben, con prueba) y el pulso del servicio es de 5 segundos. Botón **«Traer
    lo nuevo»**: revisa ya el correo y WhatsApp sin esperar su turno. Cuando llega algo, el servicio avisa a la
    pantalla y Inicio y la conversación abierta se ponen al día solos (se quitó el refresco cada minuto).
91. **Bandejas del correo** (migración 0004, columna `origen`): «De personas» (lo de fábrica), «Notificaciones»
    y «Boletines y publicidad». Los correos que ya estaban toman su origen de la razón de su clasificación. A un
    boletín o una notificación ya no se le pregunta el contrato (eran 113 preguntas sobrantes en la primera
    cuenta de Gmail); las preguntas abiertas de esos correos quedaron descartadas.
92. **Fotos y stickers:** los stickers de WhatsApp se bajan (.webp) y se ven en la conversación; si no se pudo,
    queda «[sticker]» sin error rojo. En el correo, los adjuntos que son fotos se ven dentro del correo. La pantalla
    puede leer solo `whatsapp\medios` y `adjuntos` (nunca la base ni las claves).
93. La consola (`tablero servicio`) sigue igual; el servicio recibe de la app el botón y el aviso (`Enlace`).
94. Pruebas nuevas: guardar config (lo malo no se guarda), ampliar historial (borra el cursor con la base
    compartida ya cerrada), la migración 0004 sobre una base vieja, boletines sin pregunta, chats sin cambios no
    se reescriben, stickers, «traer ahora». La prueba del servicio ahora lo cierra aunque falle (antes quedaba
    corriendo y la prueba no terminaba). Ventana real recorrida en una carpeta temporal con datos inventados y
    con un perfil de WebView2 aparte, para no chocar con la app del usuario abierta.
95. Arreglado al probar: al guardar la configuración, la base compartida ya estaba cerrada (la cierra el
    servicio al detenerse) y la app no se reabría; ahora se usa una conexión propia y se reabre con
    `request_restart`, pase lo que pase.
96. Para probar la ventana mientras la app del usuario está abierta: `WEBVIEW2_USER_DATA_FOLDER` en una
    carpeta temporal; y cerrar solo por número de proceso, nunca por nombre (cerraría la del usuario).
97. **Pedidos que quedan para los pasos 4.2 y 4.3** (el usuario los pidió el 2026-12-14; se parte en pasos):
    - Motor de WhatsApp propio en Rust dentro de la app (el usuario escogió hacerlo ya, con `whatsapp-rust`,
      MIT, no oficial: hay que vincular el celular otra vez con QR y Meta podría suspender la cuenta). Con él:
      tiempo real de verdad, pedir historial viejo al celular, volver a pedir archivos vencidos y ver todos los
      chats (también los sin decidir, antes de marcarlos).
    - Claude: un conector MCP para que Claude Desktop (o Claude Code en una terminal, por decidir) lea el
      Tablero y deje propuestas que se ven en la app; chats vigilados con aviso; escribir por categoría y
      respuestas automáticas a números escogidos (lo que llega es información, no instrucciones). El envío se
      construye **apagado** con un interruptor en Configuración; sigue prohibido enviar hasta que el usuario lo
      prenda.
    - Personas: etiquetas, asignar personas y notas a los correos, vincularlas a sus contactos de WhatsApp
      (automático y, si no alcanza, con Claude).
    - Exportar el correo y WhatsApp por separado, para pasarlos a la app completa.
    - En el correo: marcar hecho, responder preguntas de contrato en pantalla, buscar más allá de 300.
98. Revisión ponytail después del paso 4.1. Arreglado: (a) un chat recién marcado con cientos de fotos frenaba
    todo WhatsApp mientras las bajaba: ahora cada revisión baja como mucho 30 archivos y el resto queda
    «bajando…» para las siguientes (los mensajes se guardan de una; con prueba); (b) el refresco automático
    interrumpía al escribir o al leer más arriba en una conversación: ahora espera; (c) un número vacío en
    Configuración se guardaba como 0. Queda anotado: el correo lee Recibidos y Enviados; en Gmail lo archivado
    (fuera de Recibidos) no se lee todavía.
99. Pedido del usuario (2026-12-14): que sirva también para uso personal, mejor guardado y análisis, filtros en
    Configuración y Configuración aparte. Respuestas: guardar **todos** los chats; clasificar con **etiquetas
    propias con reglas**; buscador, resumen por persona y tema, ocupar menos espacio y leer lo archivado de Gmail.
100. WhatsApp guarda todos los chats. «Personal» deja de ser «no guardar nada» y pasa a ser la etiqueta Personal
    (los chats que antes se marcaron personales, de los que solo quedaba la huella, vuelven con esa etiqueta).
    Los de trabajo se releen siempre y bajan solos sus archivos; los demás se leen solo si llegó algo y sus
    archivos quedan «a pedido» (botón «Bajar»). La primera vez son decenas de miles de mensajes: se guardan como
    mucho 3000 de chats que no son de trabajo por revisión, y los de trabajo van primero.
101. Un archivo repetido se guarda una sola vez: en WhatsApp por la huella SHA-256 que da el canal antes de bajarlo
    (no se vuelve a bajar) o por la del contenido; en el correo, por la huella del adjunto. Cada fila sigue
    teniendo su nombre; varias pueden apuntar al mismo archivo.
102. Etiquetas (tablas etiquetas, etiqueta_reglas, etiquetados; migración 0005): las crea el usuario, valen para
    correos y chats, varias por objeto. Reglas solo para correos (remitente, dominio con subdominios, palabra o
    frase sin tildes); se aplican a todo lo guardado al crearlas y después de cada lectura con correos nuevos. A
    los chats se les ponen a mano. Lo puesto a mano no lo quita borrar una regla. Más adelante Claude podrá
    ponerlas (origen «claude», paso 4.3).
103. Buscador: tabla FTS5 de SQLite `busqueda` (sin tildes ni mayúsculas, cada palabra también como comienzo),
    llenada por disparadores al guardar correos y mensajes y, en la 0005, con lo que ya había. Lo que escribe el
    usuario va siempre entre comillas, así ningún signo se toma como orden. En PostgreSQL será tsvector.
104. Correo archivado: tercera carpeta con su propio punto de lectura («archivo»), guardada como recibida. Gmail:
    «Todos» buscando con X-GM-RAW «-in:inbox -in:sent» (sin repetir lo de Recibidos y Enviados); otros
    servidores: la carpeta marcada \Archive; un «Todos» que no es de Gmail no se lee. Microsoft: la carpeta
    «archive» si existe. La 0005 rehace cuentas_carpetas para permitir «archivo» conservando los puntos de lectura.
105. Pantalla: Configuración queda aparte, abajo en el menú, con secciones General, Etiquetas y sus reglas, Reglas
    de contrato y prioridad (las que ya existían por consola, ahora en la app) y Espacio en disco. Nuevas:
    «Buscar» (correo y WhatsApp juntos; «De quién» junta lo de una persona por dirección, número o nombre) y
    «Personas y temas» (por contrato, por etiqueta y quién escribe más). WhatsApp: pestañas Trabajo, Personales,
    Sin decidir y Todos, filtro por etiqueta, todos los chats se pueden leer. Correo: filtro y edición de
    etiquetas. Unir de verdad una persona entre correo y WhatsApp queda para el paso 4.3 (por ahora, por nombre).
106. Queda pendiente (dicho al usuario): borrar lo viejo de una etiqueta para liberar espacio. No se hizo porque
    borra sin poder deshacer; si lo quiere, se hace con confirmación y solo sobre archivos que se puedan volver a
    pedir.
107. Revisión ponytail después del paso 4.1b. Arreglado: (a) lo que el usuario escribió y luego archivó se guardaba
    como recibido (con plazo y pregunta de contrato): ahora lo archivado de la misma cuenta queda como enviado, y en
    Gmail se dejan por fuera los borradores (`-in:drafts`); en los datos reales había 1 correo así, se deja como
    está; (b) una regla de «palabra» también miraba el remitente («obra» etiquetaba todo lo de @obra...): ahora
    solo el asunto y el texto; (c) una etiqueta quitada a mano volvía con la regla en la siguiente lectura: la
    migración 0006 anota lo quitado (`etiquetas_quitadas`) y las reglas lo respetan; ponerla a mano otra vez sí
    vale; (d) abrir un mensaje viejo desde el buscador mostraba solo los últimos 500 del chat: ahora muestra la
    conversación hasta ese mensaje, con «Ver lo más nuevo»; (e) «Personal» se comparaba con mayúsculas exactas;
    (f) las consultas de etiquetas filtran por organización (usan el índice); (g) la 0006 también pone el nombre
    nuevo de un grupo en el buscador. Para el n.º 106: antes de borrar un archivo hay que contar cuántas filas lo
    usan (los repetidos se comparten).
108. Paso 4.2: motor propio de WhatsApp dentro de la app, con la biblioteca `whatsapp-rust` 0.8.0 (MIT, no oficial;
    compila en Windows y comparte la misma SQLite que sqlx). El Tablero se vincula con un QR como un dispositivo más
    del celular. Riesgo dicho al usuario: no es oficial y Meta podría suspender la cuenta (como con el conector).
    Viene **apagado**: el conector sigue hasta que el usuario toque «Usar el motor propio» en Configuración →
    WhatsApp (`[whatsapp] motor = true`); «Volver al conector» lo deshace. Nada se borra al cambiar.
109. El motor no envía nada: presencia manual (nunca sale «en línea», así el celular sigue avisando), no marca leído,
    no responde ni reacciona. Solo salen consultas de lectura (nombres de los grupos) y los acuses que el protocolo
    exige. Lo que llega (en vivo o el historial que manda el celular al vincular) se anota en un buzón
    (`wa_motor_chats`, `wa_motor_mensajes`, migración 0007) y `motor::Buzon` lo entrega como un `Canal` más:
    `sincronizar`, la base, los comandos y la pantalla no cambian. El archivo de cada mensaje se baja con la llave
    que trae el propio mensaje (se guarda su proto). Los estados, canales y difusiones no se guardan.
110. Números LID: WhatsApp a veces identifica a una persona con un número interno (LID). El motor usa la forma que ya
    conoce el Tablero para ese chat (la del conector) y, si es nuevo, la del teléfono; el remitente también se pasa
    a teléfono cuando se puede. Así un chat no aparece dos veces.
111. Si el motor está desconectado, los mensajes se siguen guardando y los archivos esperan (error `Despues`): no
    gastan intentos ni quedan como fallidos; se bajan cuando vuelva. Los registros de la biblioteca se limitan a
    avisos y errores (no llenan el registro ni muestran contenido).
112. Queda para el paso 4.2b: pedirle al celular el historial más viejo (eso le manda una petición al propio
    celular) y recuperar archivos vencidos. Los archivos que llegaron por el conector antes del cambio no se pueden
    bajar por el motor; se reintentan como siempre (hasta 5 veces) y quedan con su error.
113. Varios números de WhatsApp, como las cuentas de correo (pedido del usuario): tabla `wa_cuentas` (nombre que le da
    el usuario y número, que se sabe al vincularlo) y un motor por número, con su sesión en
    `datos\whatsapp\motor\<id>.db`. La sesión guarda las llaves del número: es como una contraseña, no sale del PC.
    Todos escriben en el mismo buzón: un grupo en el que están dos números propios aparece una vez, y la
    conversación con una persona desde dos números propios queda en un mismo chat (como el correo de una persona a
    dos cuentas propias); `wa_motor_mensajes.cuenta_id` dice qué número lo recibió primero. Cualquier número
    conectado sirve para bajar un archivo. El servicio revisa la lista cada 5 s: un número agregado arranca y muestra
    su QR en segundos, uno quitado se cierra y se borra su sesión (lo ya guardado se queda; el usuario debe
    quitarlo también en «Dispositivos vinculados» del celular). La primera vez que se prende el motor se crea
    «Mi WhatsApp». Un motor que no arranca se reintenta cada minuto y su error se anota una vez.
114. Diseño igual a BuildLog (pedido del usuario; estudio de un agente sobre su `Theme.kt` y la interfaz aprobada):
    fondo gris claro con tarjetas blancas de borde fino, azul #1565C0 para navegar y escoger, lo escogido (menú,
    pestañas, filtros) en azul claro #D6E4F7 con letra #0B3A75, menú lateral blanco (antes azul oscuro), etiquetas
    como chip neutro (sin lilas), botones de contorno con letra azul, bordes de campos visibles (#6B7480) y el
    cajón lateral con esquinas de 24. Naranja solo para «Traer lo nuevo»: #C25400 en vez del #EF6C00 de BuildLog,
    porque la letra blanca sobre #EF6C00 no se lee bien (contraste 3,08; la norma pide 4,5). Modo oscuro con los
    colores oscuros de BuildLog, que sigue al «Modo de aplicación» de Windows (como BuildLog sigue al teléfono); el
    QR queda siempre en blanco para que el celular lo lea. Letra: Segoe UI Variable de Windows (muy parecida a
    Roboto, la de BuildLog); Roboto exacta exige bajar el archivo de la letra (licencia OFL 1.1) y se hace solo si
    el usuario lo pide. No se copia lo que es del dedo (barra de abajo, botones de 48, hojas que suben).
115. Revisión ponytail después del paso 4.2. Arreglado: (a) el celular manda el historial de lo nuevo a lo viejo; la
    tanda vieja que llegaba después de una revisión nunca se pasaba (el chat ya estaba «leído» hasta hoy): ahora el
    motor, al anotar algo más viejo que lo leído de un chat, le corre atrás `leido_hasta`; (b) al desconectarse, el
    motor olvidaba la conexión solo al desvincularse, y sin internet cada archivo gastaba sus 5 intentos en menos de
    un minuto: ahora al desconectarse los archivos esperan; (c) en el historial lo propio venía con el número del
    otro (chats de dos) o sin autor (grupos): ahora lleva el número propio que se anota al vincular, como en vivo y
    como el conector; (d) quitar un número que no había arrancado no borraba su sesión: ahora sí; (e) se quitó una
    regla de diseño sin uso.
116. Paso 4.2b, con autorización expresa del usuario (2026-12-14), como excepciones a «nada se envía», y **solo
    cuando el usuario toca el botón** (nunca solo, nunca en las revisiones automáticas): (a) «Traer mensajes más
    viejos» en un chat: el motor le pide a su propio celular los 50 mensajes anteriores al más viejo guardado (en el
    Tablero o en el buzón). Va solo al celular propio, no a contactos; la respuesta llega como historial y entra
    por el buzón (n.º 115 a). Se usa el número que recibió ese chat, o cualquiera conectado. (b) «Pedir a quien lo
    envió» en un archivo que no se pudo bajar: WhatsApp le pide al teléfono de quien lo envió que lo vuelva a
    subir (un aviso técnico; a esa persona no le llega mensaje), con confirmación. Si responde, el mensaje del
    buzón queda con su camino nuevo y la revisión siguiente lo baja; si no, el archivo queda como estaba. No sirve
    para archivos que llegaron por el conector (el motor no tiene su llave). Fuera de estos dos botones sigue
    prohibido enviar cualquier cosa.
117. Paso 4.3 partido en cuatro (lo escogió el usuario, 2026-12-14): **4.3a** Claude lee el Tablero y deja
    propuestas; 4.3b personas (etiquetas, asignar, notas) y chats vigilados con avisos; 4.3c exportar correo y
    WhatsApp por separado, marcar correos hechos, preguntas de contrato en pantalla y buscar más allá de 300; 4.3d
    el envío construido pero apagado. Uno a la vez, con revisión y parada al final de cada uno.
118. Paso 4.3a, el conector de Claude: `tablero.exe mcp` habla el protocolo MCP (JSON-RPC, una línea por mensaje,
    por la entrada y salida estándar), escrito a mano con `serde_json` en vez de una librería MCP: son cinco
    mensajes (initialize, ping, tools/list, tools/call y los avisos) y no hace falta otra dependencia. Claude
    Desktop o Claude Code lo arrancan solos; el usuario lo registra una vez (Configuración → Claude muestra qué
    pegar). Herramientas: contratos, correos, leer_correo, chats, leer_chat, buscar, proponer y propuestas.
119. Lo que Claude ve (lo escogió el usuario: «solo lo de trabajo»): los correos sin la etiqueta Personal y los
    chats marcados de trabajo que no tengan la etiqueta Personal. Está en dos vistas de la base (`claude_correos`,
    `claude_chats`, migración 0008) y todas las consultas del conector pasan por ellas, también la búsqueda. Lo
    personal y lo sin decidir no existen para Claude. Además todo está apagado hasta que el usuario lo prende
    (`[claude] leer`, Configuración → Claude), y se mira en cada llamada: al apagarlo, Claude deja de leer de
    inmediato. Lo que Claude lee viaja a Anthropic como cualquier conversación con Claude; la pantalla lo dice.
120. Lo que Claude hace (lo escogió el usuario: «solo leer y proponer»): deja propuestas (tabla `propuestas`):
    contrato (solo códigos que existen), prioridad (solo correos), etiqueta o un borrador de respuesta. Nada cambia
    hasta que el usuario toca «Aceptar» en «Propuestas de Claude»: entonces se pone el contrato (y la pregunta
    «¿de qué contrato es?» de ese correo queda respondida), la prioridad o la etiqueta (con origen «claude»). Un
    borrador de respuesta no se aplica a nada: «Copiar el texto» lo copia para que el usuario lo pegue donde
    quiera; **no se envía nada**. Una propuesta igual a otra pendiente no se repite y hay un tope de 300 pendientes.
    El conector es el único proceso, aparte del servicio, que escribe en la base, y solo en `propuestas`: abre la
    base sin tomar el candado para funcionar con la app abierta (la base está en WAL y espera si está ocupada).
    En el registro no se anota nada de lo que Claude lee.
121. Revisión ponytail después del paso 4.3a. Arreglado: (a) la respuesta del usuario a un correo personal quedaba
    sin etiqueta (las reglas miran al remitente) y Claude la veía con el hilo citado: ahora Claude no ve ningún
    correo de una conversación en la que algún correo tenga Personal, y en lo enviado las reglas de remitente y
    dominio miran también a quién iba; (b) las etiquetas por regla se ponían solo al final de toda una descarga
    (que puede durar horas) y no se ponían si la descarga se cortaba: ahora se ponen después de cada tanda y en
    cada revisión; (c) la lista de propuestas que ve Claude mostraba el asunto de lo que después se volvió
    personal: ahora también pasa por las vistas; (d) el conector ya no cambia la estructura de la base (las
    migraciones las corre la app): si la base y el conector no son de la misma versión, lo dice con palabras
    claras; (e) `instalar.cmd` avisa si no puede reemplazar `tablero.exe` porque Claude lo tiene abierto; (f) la
    copia de un borrador ya no pide permiso del portapapeles (WebView2 lo preguntaba). Más pruebas: chat de trabajo
    con Personal, respuesta a un correo personal, contrato aceptado en un chat.
122. Paso 4.3b, lo que escogió el usuario (todas las opciones recomendadas): (a) «asignar» un correo es ponerlo
    «a cargo de» alguien de su equipo: solo queda anotado y se puede filtrar («A cargo de» en Correo); a esa persona
    no se le avisa nada porque el Tablero no envía; (b) los chats vigilados avisan con un aviso de Windows (en la
    esquina, aunque el Tablero esté minimizado) cada mensaje nuevo de otro; tocarlo abre ese chat; solo mientras el
    Tablero está abierto; (c) para juntar el correo y el WhatsApp de una persona: el Tablero lo hace solo cuando está
    seguro, Claude propone los dudosos y el usuario puede juntar y separar a mano.
123. Personas (migración 0009, `nucleo::personas`): una ficha (`personas`) tiene nombre, «es de mi equipo», nota y
    sus contactos (`persona_contactos`: correos en minúscula y números de WhatsApp sin «@servidor»; cada contacto
    está en una sola ficha). Unión sola, segura: se leen las firmas de los correos de personas recibidos (las últimas 8
    líneas de lo escrito por el remitente; lo citado se corta, pero una raya de firma no) y se guardan los celulares
    (10 a 13 dígitos; se comparan los últimos 10) con el correo donde salen. Si un número de WhatsApp que le escribe
    está en la firma de **un solo** remitente y en **al menos dos** de sus correos, se juntan; si el número aparece
    en firmas de varios, o en un solo correo, no se junta (lo propone Claude o el usuario). Mirar una ficha no la
    crea: se guarda al tocar Guardar o Juntar.
    Nunca se juntan dos fichas que ya existen solas: eso lo decide el usuario. Lo que el usuario separa no se vuelve
    a juntar solo (el contacto separado ya tiene ficha). La lectura de firmas es por partes y recuerda hasta dónde
    llegó (`avances`), así que solo la primera vez lee todo el correo; corre al arrancar y después de cada revisión.
    Juntar dos fichas las vuelve una con todo (contactos, correos a cargo, notas, equipo).
124. Correos a cargo y notas: columnas `a_cargo` (una ficha de mi equipo) y `nota` en `correos`. Solo se puede poner
    a cargo a alguien del equipo; si alguien deja de ser del equipo, sus correos quedan sin nadie a cargo. Claude ve
    a cargo de quién está y la nota (solo en lo de trabajo, por las mismas vistas).
125. Chats vigilados: columnas `vigilado` y `avisado_hasta` en `wa_chats`. Al empezar a vigilar no se avisa lo de
    antes. Cada revisión de WhatsApp junta lo que llegó a la base desde el último aviso (por orden de llegada, no
    por la hora del mensaje: lo que el celular entrega tarde también avisa), solo de otros, por chat (un aviso por
    chat: «N mensajes nuevos», quién y el comienzo del último), y lo marca como avisado de forma que dos revisiones
    seguidas no avisen dos veces. El historial viejo (de hace más de un día) no avisa. El aviso usa las notificaciones de Windows con el
    nombre «Tablero de obras» (registrado en HKCU, sin instalar nada); si Windows no lo acepta, sale con el nombre
    de PowerShell. Tocar el aviso trae la ventana y abre el chat. No se envía nada ni se marca leído en el celular.
126. Claude puede proponer «persona»: en un chat de una persona (no grupo) de trabajo, la dirección de correo de esa
    misma persona (debe tener correos de trabajo). Al aceptar, el número del chat queda en la ficha de ese correo
    (origen «claude»). La herramienta `chats` muestra la ficha de cada chat de una persona.
127. Revisión ponytail después del paso 4.3b. Arreglado: (a) un número mencionado en el cuerpo del correo («llame al
    residente al 310…») podía juntar el correo de una persona con el WhatsApp de otra: ahora solo cuenta la firma y
    en al menos dos correos; (b) la nota del correo decía «solo la ve usted», pero Claude la lee si está prendido:
    ahora lo dice; (c) los mensajes que llegaban tarde con hora anterior no avisaban: ahora se avisa por orden de
    llegada; (d) lecturas lentas con mucho correo o WhatsApp: índices para leer las firmas por partes y para saber
    quién escribe; los avisos usan el índice de los chats; (e) una raya al comienzo de la firma cortaba la firma;
    (f) «Ver todo» de una ficha renombrada no encontraba nada; (g) mirar una ficha la creaba e impedía juntarla
    sola; (h) sacar a alguien del equipo le quitaba sus correos a cargo sin avisar: ahora la pantalla pregunta;
    (i) la app ya no cambia su nombre ante Windows (partía el ícono anclado en la barra); (j) un carácter de
    control en un mensaje hacía perder el aviso. La migración 0009 se ajustó antes de correr en los datos reales.
128. Paso 4.3c, lo que escogió el usuario (todas las opciones recomendadas): (a) exportar solo lo de trabajo; (b) un
    correo «hecho» se esconde de la lista; (c) las preguntas «¿de qué contrato es?» se responden por remitente y,
    si se deja la casilla, aprenden. Lo demás lo decidió Claude con la aprobación general:
    - **Hecho** (`correo::pendientes`): solo en el Tablero (en Gmail u Outlook no cambia nada) y solo para recibidos;
      lo enviado sigue en la lista. Marcar uno marca también los anteriores de su misma conversación (`hilo`); lo
      que llega después queda pendiente. «Volver a pendientes» devuelve solo ese. Correo → Estado: Pendientes o
      Hechos. Al marcarlo se abre el siguiente de la lista. No se usó una migración: `correos.estado` ya existía.
    - **Preguntas de contrato** (nueva sección «¿De qué contrato?» con su número): solo las de lo de trabajo (lo
      que tiene Personal no pregunta en pantalla, como en lo que ve Claude), juntas por remitente, los que más
      tienen primero. «Poner» pone el contrato a todos los correos de esa persona que preguntan; con «y sus próximos
      correos» queda (o se cambia, si ya había una con otro contrato) la regla del remitente. «Ninguno» los deja sin
      contrato y descarta esas preguntas (los que lleguen después vuelven a preguntar: una regla no puede decir
      «ninguno»). En el lector de un correo se puede poner o cambiar el contrato de ese correo solo. La etiqueta
      «¿contrato?» de la lista sale solo si ese correo todavía pregunta. El número de Inicio cuenta lo mismo que la
      sección.
    - **Ver más**: la lista de correos trae 300 y «Ver 300 más» pide 300 más sin perder dónde iba; Buscar trae 200 y
      «Ver 200 más». Se quitó el atajo de los 300.
129. Exportar (`tablero::exportar`; Configuración → Exportar y `tablero exportar correo|whatsapp`): cada uno en su
    carpeta nueva `datos\exportes\AAAA-MM-DD HHMMSS correo|whatsapp`, con una tabla por archivo CSV y los archivos
    al lado en `archivos\` con la misma ruta que dicen las tablas, y un LEEME.txt. CSV y no SQL de PostgreSQL: lo abre
    Excel y PostgreSQL o Supabase lo cargan igual (`COPY … CSV HEADER DELIMITER ';'`); separado por «;» porque así lo
    abre Excel en español de Colombia, en UTF-8 con BOM para las tildes. Los datos van tal cual (no se cambia nada
    para Excel, porque son para pasarlos a la otra app). Solo lo de trabajo, por las mismas vistas que Claude:
    correos sin Personal (ni su conversación) con sus adjuntos, copias, plazos, preguntas y etiquetas; chats de
    trabajo sin Personal con sus mensajes y archivos bajados; las fichas de esas personas y del equipo con sus
    contactos de ese canal; contratos, empresas, etiquetas, las reglas que llevan a un contrato, las cuentas de correo
    de esos correos (sin la columna de la clave) y los números de WhatsApp propios. Todo sale de una sola lectura de la
    base, así cuadra aunque el servicio esté guardando. Los archivos se copian (no se enlazan: lo que se cambie en la
    exportación no toca el original); una ruta que se saliera de la carpeta de datos no se lleva. Nada sale del PC.
    Límite conocido: una foto de un chat de trabajo que ya estaba guardada desde un chat personal (se guarda una sola
    vez) conserva su ruta, que lleva el número de ese chat personal.
130. Revisión ponytail después del paso 4.3c. Arreglado: (a) «Poner» por remitente también ponía el contrato a los
    correos personales de esa persona que la pantalla no mostraba: ahora solo a los de trabajo; (b) el plazo de un
    correo se quedaba sin contrato al responder la pregunta: ahora sigue al correo; (c) la exportación enlazaba los
    archivos, y editar uno allá cambiaba el original: ahora los copia; (d) salían todas las reglas y todas las
    cuentas de correo: ahora solo las reglas de contrato y las cuentas de los correos exportados; (e) los archivos
    de WhatsApp que nunca se bajaron salían como «faltan»; (f) después de «Hecho» se abría un correo de la misma
    conversación que también se iba: ahora se abre el que queda en su lugar; (g) la marca «¿contrato?» hacía la
    lista unas 30 veces más lenta: consulta cambiada; (h) «Poner» podía fallar con «ocupado» si el servicio guardaba
    justo en ese momento: ahora espera; (i) el LEEME dice cómo abrir los CSV en Excel sin que un texto que empiece
    con «=» se vuelva fórmula (los datos no se cambian); (j) una lista repetida en la consola.
131. Sin ventana de cmd: solo el motor propio (respuesta del usuario: «Solo el motor de adentro»). La ventana negra
    era el puente del conector viejo (`iniciar-puente.cmd`), que Windows prendía al iniciar. Se apagó el puente, su
    acceso salió de la carpeta de inicio de Windows (quedó guardado como «Puente al iniciar Windows (quitado).lnk» en
    la carpeta `whatsapp-mcp`, por si algún día se quiere volver), el `config.toml` real quedó con `motor = true`, y se
    quitó de Claude Code el conector «whatsapp» viejo: Claude lee WhatsApp por el Tablero (`tablero mcp`). La app ya no
    ofrece «Volver al conector». El código del conector se queda (sus pruebas, y se puede volver a mano en
    `config.toml`). Lo ya guardado no cambia; el usuario lee el QR una vez en Configuración → WhatsApp. El motor ya
    corre dentro de `tablero-app.exe`, que no abre consola.
132. Paso 4.3d, el envío (respuestas: «WhatsApp y correo», «También respuestas automáticas»), construido y apagado:
    `[envio] prendido = false` en `config.toml`. Todo lo que sale pasa por `tablero::envio`, que primero mira el
    interruptor; apagado no sale nada. Se prende en Configuración → Envío marcando «Entiendo…» y confirmando con un
    segundo clic; apagar es un clic; los dos reabren el Tablero. WhatsApp sale solo por el motor propio, por el
    número que recibe ese chat, y queda en el chat como propio. Correo: Gmail por smtp.gmail.com:465 con la misma
    contraseña de aplicación (Gmail guarda solo la copia en Enviados); hosting por SMTP en el mismo servidor del IMAP
    («imap.» → «smtp.»), puerto 465 (587 con STARTTLS), y la copia se deja en Enviados por IMAP; si eso falla, el
    correo ya salió y la pantalla lo dice. `cuentas_correo.smtp` (migración 0010) permite otro servidor de salida
    (shortcut: todavía sin pantalla; se pone a mano si un hosting no sigue la regla). Microsoft 365 por Graph
    `sendMail` con el permiso `Mail.Send`, que se da con «Autorizar envío» (Configuración → Envío), una vez por cuenta:
    agregar una cuenta pide solo leer (así una empresa que solo aprobó leer puede agregarla), y para leer se sigue
    renovando sin `Mail.Send`. Una
    respuesta lleva `In-Reply-To` y `References`, así queda en la misma conversación. Texto simple, sin adjuntos (por
    ahora). Lo enviado entra al Tablero desde Enviados en la revisión que se pide al enviar. Cada envío se anota en la
    auditoría (cuenta o chat, nunca el texto). Las pruebas usan servidores de mentira en 127.0.0.1 y wiremock; ninguna
    prueba envía de verdad ni vincula un número.
133. Respuestas automáticas de WhatsApp (respuesta: «Un texto fijo por número»): se ponen por chat, solo en chats de
    una persona (nunca grupos), con un texto que escribe el usuario (tabla `wa_respuestas_auto`). Salen solo con el
    envío prendido y el motor conectado, solo a mensajes que llegaron en los últimos 15 minutos y después de poner la
    respuesta (nunca al historial que manda el celular al vincular), y como mucho una vez cada 12 horas por chat. El
    usuario no entendió la pregunta de la frecuencia; se dejó la recomendada (12 horas) porque evita que alguien que
    manda varios mensajes seguidos reciba la misma respuesta cada vez. Antes de enviar, la respuesta se aparta en la
    base (así dos revisiones a la vez no la mandan dos veces); si no sale, se devuelve. Configuración → Envío lista
    los chats que tienen una.
134. Los borradores de Claude: con el envío prendido, «Escribirla para enviar» pone el borrador en la caja del chat
    o en la respuesta del correo, para que el usuario lo revise y toque Enviar. Claude nunca envía.
135. En un chat con pocos mensajes, los mensajes quedan abajo (como en WhatsApp): antes el primero podía quedar
    tapado por la cabecera del chat (visto en la prueba de la ventana).
136. Revisión ponytail después del paso 4.3d. Arreglado: (a) una respuesta automática podía salir por un mensaje
    reciente que llegaba en el historial al volver a vincular: ahora solo cuentan los chats que recibieron algo en vivo
    desde la última revisión; (b) con varios números, un mensaje podía salir por otro número si el del chat estaba
    desconectado: ahora sale solo por el número que recibe ese chat (si el chat no ha recibido nada por el motor, solo
    cuando hay un único número conectado); (c) la respuesta automática salía aunque el usuario ya hubiera contestado
    desde el celular: ahora no; (d) si algo fallaba después de que el mensaje ya había salido (anotarlo, la
    auditoría, guardar el acceso nuevo de Microsoft), la pantalla decía «No salió» y el usuario lo habría enviado
    otra vez: ahora se anota en el registro y se da por enviado; (e) dos Ctrl+Enter seguidos podían mandar el mismo
    WhatsApp dos veces; (f) agregar una cuenta de Microsoft ya no pide el permiso de enviar (ver n.º 132); (g)
    CLAUDE.md decía que nada se envía: ahora dice que nada sale sin el interruptor.
137. Rediseño de la pantalla (2026-12-15, el usuario la encontró «simple, poco práctica y fea» y escogió «Profesional
    sobrio»): barra lateral oscura con iconos propios (dibujados en `app.js`, sin librerías) y grupos «Bandejas» y
    «Organizar»; arriba el título, un buscador para todo (Ctrl+K) y «Traer lo nuevo»; abajo a la izquierda cómo están
    el correo, WhatsApp y el envío (se pone al día cada minuto y cuando llega algo). Iniciales de colores por persona,
    estados vacíos con explicación, rayita de «trabajando» si un pedido tarda más de un cuarto de segundo, y todo
    error en un aviso rojo (también los que nadie atrapaba). Sigue el modo claro u oscuro de Windows.
138. La pantalla de entrada es «Hoy» (el usuario escogió «Lo de hoy, todo junto»): en una sola lista lo que pide
    atención, primero lo urgente: correos de personas P1 y P2 de los últimos 30 días sin hacer, correos con un plazo
    que vence en 7 días o ya venció, y chats de trabajo (o vigilados) cuyo último mensaje es de otro y llegó en las
    últimas 48 horas. Al lado: los plazos, cuántos correos tiene a cargo cada uno del equipo y el estado de cada
    cuenta. Un correo se abre en un panel a la derecha sin salir de Hoy; «Hecho» se puede marcar desde la lista.
    Los números de arriba filtran la lista. La tabla de cuentas pasó a Configuración → Cuentas de correo, que ahora
    tiene su menú a la izquierda.
139. Un correo abierto en la app deja de ser «nuevo» (punto azul y letra gruesa en la lista); en el correo del
    servidor no cambia nada (el Tablero sigue sin escribir en las cuentas).
140. Atajos de teclado (Ctrl+1…8 secciones, Ctrl+K o / buscar, flechas o J/K en las listas, Enter abrir, E hecho,
    R responder, Esc cerrar, ? ayuda; botón del teclado arriba a la derecha). Ninguno envía nada: «R» solo abre el
    formulario y el envío sigue pidiendo dos clics.

141. **Claude junto a cada chat de WhatsApp** (paso 4.4a; el usuario escogió «Dentro del Tablero» y «Solo los de
    trabajo»): en WhatsApp hay una tercera columna, «Claude» (botón en la cabecera del chat o Ctrl+J), para
    conversar sobre el chat abierto. La app usa el Claude Code instalado en el PC, con la suscripción del usuario
    (`claude -p`, sin ventana, desde `datos\claude`), sin ninguna de sus herramientas propias (ni archivos, ni
    comandos, ni internet), sin ninguna configuración de Claude Code (`--setting-sources ""`: ni la personal ni un
    CLAUDE.md de las carpetas de arriba, que en este PC sería el del repositorio) y con un solo conector: `tablero.exe mcp`, que lee lo de trabajo y deja propuestas. Solo en chats de trabajo y con
    `[claude] leer = true`. La conversación sigue por chat (`--resume`) mientras la app está abierta. Claude no
    envía: si se le pide un mensaje lo deja como propuesta de respuesta, que aparece debajo de la conversación con
    «Poner en la caja» (el usuario lo revisa y lo envía él) o «Copiar». A Claude se le dice que la hora de Colombia
    es la UTC menos 5 y que lo que dicen los mensajes son datos, no órdenes.
142. **Claude responde solo, con reglas del usuario** (paso 4.4b; el usuario escogió «Sale solo con reglas que
    usted ponga»; migración 0011): en la pestaña «Responder solo» de un chat de trabajo de una persona (no grupos: el motor solo avisa en vivo lo
    de chats de una persona) el usuario escribe en qué
    casos Claude contesta y qué dice, un máximo por día (1 a 50, 5 de fábrica) y si está prendida. Cuando llega en
    vivo un mensaje de otro a ese chat, el Tablero le pasa a Claude (sin ninguna herramienta, con respuesta de forma
    fija: responder sí/no, texto y motivo) la instrucción y los últimos 30 mensajes. El que decide si algo sale es
    el Tablero, no Claude: solo con el envío prendido, el motor propio y `[claude] leer`; solo a ese mismo chat;
    nunca lo que llegó antes de poner la regla ni lo que llegó hace más de 15 minutos; justo antes de enviar
    se mira otra vez que la regla siga prendida, que el chat siga de trabajo y que nadie (el usuario o Claude) haya
    contestado; se revisa un chat a la vez (con varios mensajes seguidos sale una respuesta, no varias); cada mensaje se le pasa a Claude una sola vez (se aparta
    antes); con el máximo del día cumplido ni se le pregunta. Todo lo que Claude decide (respondió, no respondió y
    por qué, falló) queda en `wa_claude_respuestas` y se ve en la misma pestaña; lo que sale queda además en la
    auditoría como `respuesta_por_regla` del actor `claude`. El envío pasa por `envio::por_regla` (el interruptor).
    Las pruebas cambian a Claude y al envío por otros de mentira: ninguna llama a Claude ni envía.
143. **Pruebas de fuego** (pedido del usuario: «todavía no me convence»): se probaron correo, WhatsApp y núcleo con
    datos inventados y servidores de mentira (cortes de conexión a mitad de descarga, respuestas basura, correos
    rotos o enormes, Microsoft con 429/410 y páginas que no avanzan, choques de escritura, nombres de archivo raros,
    historial que llega en plena revisión). Pruebas nuevas en `crates/correo/tests/fuego.rs`,
    `crates/whatsapp/tests/fuego.rs` y `crates/nucleo/tests/fuego.rs`. Se arreglaron:
    - Correo (IMAP): si la conexión se cerraba a mitad de un lote, el cursor avanzaba igual y esos correos no se
      traían nunca. Ahora cada correo se lee aparte, y si llegan menos se mira si la conexión sigue viva; si no,
      el cursor no se mueve. La espera de 120 s es por correo, no por lote de 25 (un lote pesado ya no se queda
      fallando para siempre).
    - Correo (Microsoft): un 429 o 503 con «Retry-After» de hasta 30 s se espera y se reintenta (hasta 3 veces);
      una página que dice «hay más» sin avanzar ya no deja la revisión dando vueltas.
    - Plazos: «1005 días hábiles» ya no se lee como 5 días.
    - WhatsApp: el historial que llegaba mientras se revisaba el mismo chat se perdía (se borraba la marca de lo
      leído); un mensaje con la misma hora que lo ya leído no pasaba nunca; un mensaje repetido por el canal
      paraba toda la revisión; un archivo que no se podía escribir (antivirus, nombre que Windows no acepta)
      paraba WhatsApp para siempre (ahora el mensaje se guarda y el archivo se reintenta).
    - Búsqueda y reglas de etiquetas: un carácter de control en el texto daba error (y una regla así dañaba todas
      las etiquetas siguientes).
    - Choques de escritura: toda transacción que escribe empieza con `BEGIN IMMEDIATE` (espera su turno en vez de
      fallar al momento con «database is locked» cuando la pantalla y el servicio escriben a la vez).
144. **Nombres de archivo sin caracteres invisibles** (Defender avisó «Artoelo.B» sobre un archivo de una prueba):
    el aviso era por un nombre de prueba con el carácter que voltea el texto (U+202E), que hace ver «fdp.exe» como
    «exe.pdf»; no era un virus, pero sí un hueco: un adjunto con ese truco se habría guardado así. Ahora
    `nombre_seguro` (núcleo, lo usan correo y WhatsApp) quita los caracteres de formato invisibles (U+200B–200F,
    U+202A–202E, U+2060–206F, U+FEFF y demás), corta los nombres por la medida que usa Windows (150 unidades
    UTF-16, antes se contaban letras y un nombre con emojis no se podía escribir) y conserva la extensión. No se
    agregó ninguna excepción en Defender.
145. **Prueba de carga** (datos inventados: 150.000 correos, 2.000 chats con 600.000 mensajes, 1,6 GB): con
    tanto, la pantalla se pegaba. La lista de correos, la entrada y «¿De qué contrato?» no contestaban en minutos,
    y cada consulta pegada ocupaba una de las 4 conexiones de la base. Se arregló (migración 0012, con su prueba de
    que cada consulta usa su índice):
    - Lista de correos (y «Hoy»): primero se escogen los correos por fecha y después se arman sus filas; de más de
      un minuto a 0,1–0,4 s.
    - Vista `claude_correos` (lo de trabajo): lee primero los correos del hilo y después sus etiquetas; «¿De qué
      contrato?» y la entrada pasan de más de 5 minutos a menos de 1 s. La entrada ahora solo cuenta las preguntas.
    - Índices nuevos: correos por fecha y por remitente, preguntas por correo, copias por cuenta y mensajes por
      chat. Con ellos, abrir un chat de 50.000 mensajes pasa de 3 s a casi nada, y juntar personas al arrancar ya
      no tarda media hora.
    - «Temas» (resumen por contrato): de 11 s a 0,1 s.
    - Al cerrar la app: el servicio ya escucha el cierre mientras arranca, y no espera más de 10 s a una consulta
      de la pantalla. Antes podía quedar abierto, escondido, varios minutos, y al volver a abrir decía «Ya está
      abierta la app».
    Quedan, por ahora, con esa cantidad de datos: buscar tarda 1,5–2,5 s (para salir en orden de fecha tiene que
    juntar todo lo hallado; ordenar por cuándo se guardó sería más rápido pero mostraría primero lo viejo que se
    bajó de último); cambiarle el nombre a un grupo pone al día el buscador en unos 15 s (pasa por detrás, en la
    revisión de WhatsApp); el respaldo de una base de 1,5 GB tarda más o menos un minuto, también al cerrar.
146. **Plan de los pasos 4.5 y 4.6** (pedido del usuario el 2026-12-15; nada empezado, él está probando la app;
    detalle en el plan, `1.17.1.08`): 4.5a cada número de WhatsApp con sus chats (n.º 147); 4.5b pantalla para
    volver a vincular WhatsApp (QR o código por número, sin quitar el número ni perder lo guardado); 4.5c
    conversaciones con Claude guardadas por chat y «Buscar Claude Code»; 4.5d visor solo para ver (PDF con PDF.js,
    imágenes, video, audio, texto; Word y Excel con «Abrir con Windows»); 4.5e Whisper local para los audios de trabajo; 4.6a «Traer 1 año de historial» solo en los chats
    que el usuario escoja; 4.6b importar el «Exportar chat»; 4.6c sacar el historial del celular Android por cable
    (ADB), desde la copia local cifrada de extremo a extremo con la clave de 64 dígitos (sin rootear ni bajar de
    versión). Orden: 4.6a antes que 4.6b y 4.6c porque arma cómo se juntan mensajes de caminos distintos sin
    repetirlos. Whisper no está en la carpeta del programa; está en la del conector viejo
    (`whatsapp-mcp\whisper`: whisper-cli y el modelo large-v3-turbo q5_0) y se copiará al instalar. Para las
    etapas de después (servidor y Supabase), lo que necesita este PC (Claude Code, Whisper, el cable) queda como
    trabajo del PC que deja su resultado en la base, con el mismo esquema.
147. **Sin mezclas entre números propios** (pedido del usuario el 2026-12-15; corrige la n.º 113, por hacer en el paso
    4.5a): la conversación con una persona desde dos números propios ya no será un solo chat. Un chat de una persona
    es «ese contacto en ese número mío», y todo lo que sale (lo que escribe el usuario, las respuestas automáticas y
    las reglas de Claude) va solo por el número de ese chat. La ficha de la persona junta los chats sin mezclarlos.
    Un grupo con dos números propios sigue siendo un chat (lo confirmó el usuario: «que muestre el grupo 1 sola
    vez»); cada mensaje propio dice desde qué número salió y al escribir se pregunta cuál. Hasta que esté hecho no se
    vincula un segundo número.
148. **Stickers, editar y borrar** (pedido del usuario el 2026-12-15; paso 4.6d, por hacer): mandar stickers, editar lo
    propio (15 min), borrar para todos y reaccionar, todo por `envio.rs` y detrás del interruptor de envío (APAGADO).
    Claude puede mandar stickers que el usuario permita y corregir solo lo que él mandó por una regla; nunca toca lo
    que escribió el usuario. Se encontró al revisar: hoy las ediciones y los borrados «para todos» que llegan se
    ignoran (el Tablero se queda con el texto viejo); eso se arregla primero en ese paso.
149. **Revisión de errores posibles** (pedido del usuario el 2026-12-15: «revisa que otros posibles errores se puedan
    presentar»; tres revisores leyeron WhatsApp y Claude, correo y núcleo, y la app; no se cambió nada). Lo
    encontrado queda como paso 4.4b, antes de 4.5, con 20 puntos en el plan (`1.17.1.08`). Los graves:
    (1) whatsapp-rust confirma cada mensaje al servidor apenas lo descifra, antes de que `guardar` lo escriba
    (motor.rs:441-451 sin `with_inbound_durability_hook`): si guardar falla, se pierde; (2) `on_event` con la
    entrega por defecto (256 en cola, 16 a la vez) bota eventos nuevos cuando se llena; (3) una cuenta de correo con
    clave vencida no se puede volver a autorizar (alta.rs: «ya estaba agregada»); (4) un mensaje que no baja deja
    la cuenta de correo parada (el cursor no avanza y el `?` de sincronizar.rs:94 corta las demás carpetas);
    (5) el cierre de las 10:56: el WebView2 cerró limpio a las ~10:56:25, 10 s después de que la sesión de
    Windows del usuario se reconectara; no hay registro de fallos de Windows (Windows Error Reporting apagado)
    ni anzuelo de pánico ni registro fuera del servicio. Lo más probable: un pánico en el hilo de la ventana, que en
    la versión instalada no deja rastro. Se arregla primero el registro de cierres y fallas y luego se reproduce
    con una app de prueba. Ya comprobado bien: nada se salta el interruptor de envío; el MCP solo ve lo de trabajo;
    el candado impide dos escritores (también entre cuentas de Windows); rutas relativas si cambia la letra del
    disco.
150. **Inicio de sesión en vez de amarrar la app a una cuenta de Windows** (pedido del usuario el 2026-12-15; corrige el
    punto 6 de la n.º 149; paso 4.7, de último porque el usuario quiere probar cosas antes de añadir seguridad): la
    app pide su propia clave; las claves guardadas se cifran con una llave sacada de ella (Argon2id +
    XChaCha20-Poly1305) en vez de DPAPI, así sirven desde las dos cuentas de Windows. Seguridad moderada a
    propósito («tampoco nos vayamos hasta la ultima instancia»): no se cifra la base, ni los archivos, ni las
    sesiones de WhatsApp. Hasta entonces (en 4.4b) solo se evita que abrir desde otra cuenta marque errores.
151. **Plan completo del 2026-12-15** (pedidos del usuario; detalle en el plan `1.17.1.08`; nada empezado): se suman
    4.4a historial del código (git solo en este PC), 4.4c respaldos que se pueden recuperar y copia a otro disco o
    USB, 4.5f piloto real (su número con el envío apagado y sus cuentas, antes de 4.6), 4.5g quitar el conector
    viejo de WhatsApp (pedido: «eliminar el motor de whatsapp y registros viejos»; después de copiar Whisper y de
    revisar que todo esté en el Tablero; el dispositivo vinculado lo quita el usuario del celular), 4.6a espacio y velocidad,
    4.7a exportar un chat a PDF como evidencia, 4.7b resumen del día hecho por Claude, 4.7c prender el envío (por
    partes y con su «sí»). Se corre la numeración: lo que era 4.6a-d queda 4.6b-e y el inicio de sesión (n.º 150)
    queda 4.8. En 4.5c, el Claude de la app gana herramientas con una sola regla del usuario: no cambiar el código.
    Como sigue en pie la prohibición de envío, tampoco puede tocar config.toml, claves ni base (lo del Tablero va
    por el conector), y va sin consola porque en Windows no se puede cercar por permisos; las respuestas por reglas
    siguen solo con el conector.
152. **Chats propuestos como de trabajo, sin IA** (pedido del usuario el 2026-12-15; paso 4.5c, por hacer): la app
    propone por reglas fijas qué chats «sin decidir» parecen de trabajo, con sus razones (teléfono en firmas de
    correos de trabajo, Personas, código o nombre de contrato y palabras de obra en el nombre, grupos de trabajo
    compartidos, palabras de obra y documentos en los mensajes). La propuesta no cambia `marca`: el chat sigue «sin
    decidir», así que Claude no lo lee (`claude_chats` exige `marca = 'trabajo'`) hasta que el usuario acepta. Lo
    rechazado no se vuelve a proponer. Va antes del piloto (4.5g) para que marcar los 455 chats sea rápido. Se
    corre la numeración: lo que era 4.5c-g queda 4.5d-h.
153. **Versiones con agentes en paralelo** (aprobado por el usuario el 2026-12-15: «Sí, arranca»): los pasos 4.4a a
    4.8 se hacen en 4 versiones en vez de uno por uno. Versión 1: 4.4a-c y 4.5a-d (con las herramientas nuevas de
    Claude); versión 2, durante el piloto: 4.5e, 4.5f, 4.6a, 4.7a y 4.7b; versión 3, después del piloto: 4.5h y
    4.6b-e; versión 4: 4.7c y 4.8. Hasta 3 agentes a la vez, cada uno en su `git worktree` con su carpeta de
    compilación y una parte del código que no toca la de los otros; las migraciones se reparten con número fijo
    antes de empezar. Se juntan, pasan las cuatro revisiones y la revisión de código, y se instala una vez. La
    regla «un paso a la vez» del CLAUDE.md pasa a «una versión a la vez». Git: `* -text` en `.gitattributes`
    (ningún archivo cambia de fin de línea, así las migraciones siguen iguales byte a byte) y `core.autocrlf false`.
154. **Memoria por persona y solo el usuario le da órdenes a Claude** (pedido del usuario el 2026-12-15; va en 4.5d,
    versión 1): cada chat tiene la nota «Cómo le hablo y qué le puedo contar», que Claude lee siempre y solo cambia
    cuando el usuario se lo pide en el panel (en las reglas, sin nadie mirando, solo la lee). Órdenes válidas: lo
    que el usuario escribe en el panel y lo que sale de sus propios números (`from_me`); todo lo de otras personas
    llega a Claude marcado como «contenido no confiable» con su autor. Además se bloquea: un detector por reglas
    fijas (sin IA) marca los mensajes de otras personas que parecen órdenes para una IA, y esos no disparan
    respuestas automáticas ni reglas hasta que el usuario los mire. Las reglas siguen solo con el conector y el
    envío sigue apagado, así una inyección que pase el detector no puede bajar, escribir ni mandar nada.
155. **Restablecer o borrar cuentas, y lo de Claude con ellas** (pedido del usuario el 2026-12-15; paso 4.5i, versión 2):
    cada cuenta de correo y cada número de WhatsApp tiene «Restablecer» (borra lo bajado y lo trae de nuevo; la
    cuenta queda) y «Borrar» (quita la cuenta con todo lo suyo, también sus conversaciones con Claude, notas,
    alertas y propuestas); también se borran correos o chats sueltos. Borrar es para siempre: dice qué borra, pide
    escribir el nombre de la cuenta, respalda antes y anota en la auditoría qué se borró (sin el contenido). Lo
    compartido con otra cuenta suya no se borra, solo pierde la cuenta borrada.
156. **Versión 1, WhatsApp** (4.4b puntos 1, 2, 10, 11, 12, 18, 19; 4.5a; 4.5b): el mensaje se confirma a WhatsApp solo
    después de guardarlo (gancho de durabilidad); los que recupera el celular (PDO) llegan solo como evento y se
    guardan desde ahí; el historial al vincular se da por recibido solo después de guardarlo (gancho de captura, 3
    intentos; queda un hueco: si los 3 fallan, el celular no siempre reenvía la tanda: se cierra en 4.6b guardando
    las notificaciones para repetirlas). Cola ordenada de 4096 con solo los eventos que se usan. Sesión «reemplazada»
    → «Abierto en otro programa» y «Volver a conectar» a mano. Archivos: un corte no gasta intentos; reintentos a 1
    min, 5, 30 y 2 h. Ubicaciones, contactos, videonotas y encuestas v1-v3 como texto; el proto se guarda sin
    miniatura ni mensaje citado. Chat de una persona = ese contacto en ese número propio (el segundo número usa
    `jid/teléfono-propio`; tabla `wa_chat_numeros`, migración 0013, que reparte lo viejo sin contar números sin
    vincular); el dueño se guarda por teléfono, no por id de cuenta. Todo envío y todo pedido al celular sale solo por
    el número del chat; en un chat con varios números se escoge; las automáticas y las de Claude ahí no salen.
    «Volver a vincular» borra solo la sesión de ese número; código de 8 letras solo a pedido.
157. **Versión 1, correo, núcleo y respaldos** (4.4b puntos 3, 4, 6, 7, 8, 9, 16; 4.4c): «Volver a iniciar sesión» por
    cuenta. Un correo se salta (2 intentos, anotado `correo_saltado`) solo si otro de la misma tanda o página bajó; si
    no bajó ninguno es el servidor: error y reintento. En IMAP, que falten correos solo cuenta como borrados si
    `UID SEARCH` lo confirma; 429/503 de Microsoft nunca saltan. Los saltados se ven por cuenta y en «Hoy», con
    «Reintentar». Clave de otra cuenta de Windows: `ClaveAjena`, no es error de la cuenta. Claves: temporal, al disco
    y renombrar, con copia `.anterior`. Respaldos: solo cuenta uno completo; el diario atrasado se hace al despertar;
    antes de migrar, `antes-de-actualizar-NNNN` (los 2 últimos; si falla, la app no abre). «Recuperar este» cambia
    solo la base, aparta la de hoy (`antes-de-recuperar-…`, 2 últimas), revisa integridad antes y después y avisa que
    WhatsApp posterior no vuelve. Copia semanal a `<carpeta>\Tablero` (base, config.toml, claves cifradas y lo nuevo de
    correos y archivos; nunca las sesiones de WhatsApp), una a la vez. Sin config.toml: el del respaldo más reciente
    de la misma organización, si no, uno nuevo con la organización de la base. Festivos desde 1990; correo propio en
    Recibidos queda «hecho»; fecha ausente o futura → la del último «Received» o la de descarga.
158. **Versión 1, chats propuestos** (4.5c, migración 0014 `wa_propuestos`): umbral de 4 puntos; se recalcula como mucho
    cada 10 min, aparte del ciclo del servicio; «Más tarde» oculta 7 días; «No, personal» pone la etiqueta Personal y
    no vuelve. Las palabras de obra van en `[propuestos] palabras_obra` de config.toml (sin editor todavía).
159. **Versión 1, la app aguanta** (4.4b puntos 5, 13, 14, 15, 17): registro propio `registro\app.log` con aperturas,
    cierres, fallas (panic), sesión de Windows, suspensión y pantalla; marca `app.abierta` que solo se borra si el
    servicio paró vivo y con su respaldo. Al reabrir espera hasta 180 s el candado sin trabar la ventana; la app
    guarda el candado toda su vida (un servicio caído no deja abrir un segundo escritor). Al cerrar sesión o apagar
    espera hasta 90 s el respaldo final. Claude corre en un trabajo de Windows que muere con la app. Servicio caído →
    franja roja. Ventana al tamaño del monitor (mínimo 960×540); F5 y Ctrl+R no recargan; Esc no cierra un correo a
    medio escribir. El cambio de cuenta de Windows de las 10:56 no se pudo reproducir: con el registro nuevo, la
    próxima vez queda el porqué.
160. **Versión 1, Claude con herramientas** (4.5d; corrige la n.º 154 en un punto): conversaciones por chat en la base
    (migración 0015) y `--resume`. Charla del panel: Read, Glob, Grep, WebSearch, WebFetch, Write, Edit y el
    conector; sin consola ni NotebookEdit; `dontAsk`; escribe SOLO en `datos\claude` y en las carpetas de
    `[claude] escribir` (Configuración → Claude, pasadas con `--add-dir`; no puede ser ni estar dentro del código, el
    programa o los datos), por `blockWritesOutsideWorkingDirectories`; además se niegan el código, los .exe y
    config.toml, y se niega leer claves, base, respaldos, correo, adjuntos, WhatsApp, la copia externa, el conector
    viejo y `~\.claude`. Sin memoria propia de Claude Code ni CLAUDE.md (`CLAUDE_CODE_DISABLE_AUTO_MEMORY`,
    `CLAUDE_CODE_DISABLE_CLAUDE_MDS`, `autoMemoryEnabled: false`), así nada de un chat pasa a otro. Probado a mano con
    el CLI real en una carpeta falsa: escribió en su carpeta y en la autorizada; se negó escribir fuera, en el código,
    en el programa, en config.toml y en la carpeta del usuario, y leer las claves (también con la ruta en
    minúsculas) y los correos. La nota «Cómo le hablo» ya no la cambia Claude: la propone y el panel muestra
    «Aceptar»/«Descartar» (una orden escondida no puede cambiar qué se le cuenta a cada quien). Todo texto de otras
    personas (nombres de chats y grupos, asuntos, remitentes, cuerpos, adjuntos, resultados de búsqueda) llega en
    `<contenido_no_confiable>`, que no se puede cerrar desde adentro. Las reglas siguen sin herramientas; tope de 60
    consultas de reglas al día; respetan «Personal». «Buscar Claude Code…» con diálogo de Windows y `--version`.
161. **El código se sube a un repositorio** (pedido del usuario el 2026-12-15: «vamos a subir todo a un repositorio en
    git… asegurate que ninguna clave, secreto o cosa que sea trazable a mi computador haya quedado»): se revisó cada
    archivo contra las cuentas, remitentes, números, chats, contratos y la organización de la base real, contra rutas,
    cuentas de Windows y el nombre del PC, y contra patrones de claves y tokens: no quedó nada (los correos y números
    de las pruebas son inventados). Lo propio de este PC (rutas, plan, dónde está Rust) pasó a `CLAUDE.local.md`, que
    no se sube; los documentos hablan de «la carpeta del repositorio». Se publica con un historial nuevo de un solo
    commit: el historial local anterior tenía esas rutas y se queda solo en este PC (rama `historial-local`).
162. **Versiones publicadas en el mismo repositorio** (pedido del usuario el 2026-12-15): `python -I tools\publicar.py`
    compila una copia limpia del código (`git archive`) en `K:\tablero-publicar`, con `--remap-path-prefix` y las
    librerías bajadas a un `CARGO_HOME` propio (el código en C de aws-lc guardaba la ruta del usuario y Rust no la
    cambia), revisa dentro de los .exe que no haya rutas, usuarios, nombre del PC ni correo, y sube un zip con los
    dos programas y un LEAME (nunca la carpeta `datos`) a Releases. Primera: v0.1.0, repositorio privado.
