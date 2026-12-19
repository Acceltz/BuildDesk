# Léame primero

El programa se llama **BuildDesk** (antes «Tablero de obras»); qué cambió de nombre y qué no: `CLAUDE.md`, «Nombre».

## Objetivo

Empezar la app de control de obras con solo los dos módulos prioritarios, **correo** y **WhatsApp**, en Rust y
en versión temporal: sin Supabase y sin servidor. Todo vive en una carpeta de este PC (la de datos, abajo) y la
app la lee de ahí. Lo que se programe sirve igual después: pasar a Supabase es exportar la base.

## Instalar BuildDesk (para otras personas)

Desde la 0.4.3 hay un instalador para quien no sabe de programas. En la página de la versión en GitHub
(Acceltz/BuildDesk › Releases), el archivo **BuildDesk-instalar.exe**:

1. Bájelo y ábralo (doble clic).
2. Windows puede mostrar un cuadro azul, **«Windows protegió su PC»**, porque BuildDesk todavía no tiene la firma de un
   certificado. Toque **«Más información»** y luego **«Ejecutar de todas formas»**.
3. Toque **«Instalar»**. No pide clave de administrador ni hace preguntas.
4. Al terminar, toque **«Abrir BuildDesk»**. Queda un acceso «BuildDesk» en el escritorio y en el menú Inicio.
5. La primera vez BuildDesk pregunta si quiere ponerle una clave y luego, en Hoy, lo lleva de la mano: **«Conecte su
   WhatsApp»** (lee un código con el celular) y **«Agregue su correo»**.
6. El modelo de voz (para pasar los audios a texto, 574 MB) se baja solo, por detrás; en Sistema › Avisos › Visor y
   audios a texto se ve «bajando 45 %» o «listo».

Dónde queda cada cosa: el programa en `C:\Users\<usuario>\AppData\Local\Programs\BuildDesk` y los datos en
**`C:\Users\<usuario>\BuildDesk\datos`** (pedido del usuario), cada usuario de Windows con los suyos. Se actualiza solo
como cualquier BuildDesk. Para quitarlo: Configuración de Windows › Aplicaciones › BuildDesk › Desinstalar; **los
datos no se borran** (el desinstalador dice dónde quedan). Para quien sabe: `BuildDesk-instalar.exe /S` instala sin
cuadros y `/D=<carpeta>` en otra carpeta.

## La carpeta de datos

Desde el 2026-12-14 (pedido del usuario): **`datos\` junto al programa**, o sea
**`programa\datos\`** dentro de la carpeta del repositorio (antes estuvo en una carpeta del perfil del usuario).
`instalar.cmd` compila y copia `BuildDesk.exe` (la app) y `builddesk-consola.exe` (la consola y el conector de Claude) a
`programa\`. Se puede cambiar con la variable
`TABLERO_DATOS`, que también usan las pruebas para no tocar la real. La app se niega a usar una carpeta dentro
de OneDrive o Dropbox. Desde la 0.4.3 (`nucleo::carpeta::ruta_de_datos`): si junto al programa no hay `datos\` ni un
archivo `portatil`, los datos van a `%USERPROFILE%\BuildDesk\datos` (la copia instalada con `BuildDesk-instalar.exe`);
la instalación con `instalar.cmd` sigue con `programa\datos`. Ojo: un `cargo run` sin `TABLERO_DATOS` crearía `target\debug\datos`; usar `programa\`.

```
programa\datos\
  config.toml                 organización, respaldo, registro, correo, whatsapp, claude, envio, propuestos, visor
                              y avisos (sin claves)
  tablero.db                  base SQLite de toda la app (+ tablero.db-wal y -shm)
  servicio.candado            impide dos servicios a la vez
  servicio.quien              quién lo tiene abierto: cuenta de Windows, hora y número de proceso (0.4.3)
  claves\                     claves cifradas con DPAPI de Windows para cualquier cuenta del PC (0.4.3)
                              (correo-<cuenta>.bin; cable-adb.bin, paso 4.6d)
  correo\<cuenta>\<AAAA-MM>\  correo original (.eml)           (paso 2)
  adjuntos\<cuenta>\<AAAA-MM>\                                 (paso 2)
  whatsapp\medios\<chat>\<AAAA-MM>\  fotos, audios y documentos de los chats (los de trabajo solos; los demás a pedido)
  whatsapp\motor\<id>.db      la sesión de cada número propio: guarda sus llaves (como una contraseña; nunca sale del PC)
  whatsapp\fotos\<número>\     las fotos de perfil de los chats (versión 3.3)
  exportes\                   lo exportado a CSV (correo, WhatsApp o todo junto, 4.6f), los PDF de un chat (4.7a)
                              y los cuadros de las listas (4.7d)
  listas\<lista>\             copia de los documentos de cada lista (paso 4.7d)
  claude\                     carpeta de trabajo de las reglas, el resumen del día y las listas (Claude sin herramientas)
  claude-fijas\<conversación>\ carpeta de trabajo del Claude principal y de cada etiqueta (paso 4.5j) y subetiqueta (3.5)
  claude-vigilante\<etiqueta>\ carpeta de trabajo del Opus del Vigilante (solo lee; versión 3.5)
  claude-agentes\<id>\        carpeta de trabajo de cada agente del orquestador (lo único que escribe; versión 3.7)
  claude-permisos\            los permisos de cada turno de Claude, en un archivo (versión 3.7, n.º 470)
  claude-terminal\            lo que necesita «Abrir en terminal» (paso 4.5j)
  respaldos\<AAAA-MM-DD>\     copia diaria de tablero.db (se guardan 14); antes-de-borrar-… (paso 4.5i);
                              antes-de-cargar-copia-<fecha>\ lo de antes entero al cargar una copia completa (3.1);
                              sueltos en respaldos\: copia-externa.txt (la última copia a otro disco) y
                              copia-por-quitar.txt (lo borrado que falta quitar de esa copia)
  registro\                   tablero.AAAA-MM-DD.log, uno por día; app.log (la app); aviso-al-abrir.txt (lo que la
                              app dice al abrir tras cargar una copia completa)
  whisper\                    el modelo de voz que la app baja sola si no está en programa\whisper (0.4.3)
  temporal\                   lo temporal del programa (SQLite, Claude, la copia del celular, visor-zip\ lo sacado de
                              un .zip para verlo): TMP y TEMP del proceso apuntan aquí, nunca a la carpeta temporal de
                              Windows; se limpia al abrir (3.1); modelo-voz\ el modelo a medio bajar (0.4.3)
  copia-temporal\             lo que arma de paso la copia completa al exportar o cargar; se borra al terminar (3.1)
  copia-cargar.json           marca de una copia completa lista para ponerse al volver a abrir BuildDesk (3.1)
```

## Orden de los pasos

| Paso | Qué | Estado |
|---|---|---|
| 0 | Preparar: herramientas, repositorio, workspace, CLAUDE.md, este archivo | Hecho 2026-12-14 |
| 1 | Núcleo: carpeta, config.toml, DPAPI, tablero.db (WAL + migraciones), respaldo diario, días hábiles | Hecho 2026-12-14, revisado por el usuario |
| 2 | Correo: `builddesk-consola correo agregar`, primera descarga (6 meses), solo lo nuevo, sin duplicados, reglas de contrato y prioridad, piloto con 5 cuentas | Programa hecho y probado 2026-12-14, revisado por el usuario. Falta el piloto con 5 cuentas reales (lo hace el usuario) y registrar la app en Microsoft Entra (`10-microsoft-365.md`) |
| 3 | WhatsApp: al principio leído del conector que ya corría en el PC (n.º 61); chats de trabajo con su contrato | Hecho 2026-12-14. El conector se quitó en el 4.5h: WhatsApp llega por el motor propio (4.2) y desde el 4.1b se guardan todos los chats (n.º 100) |
| 4 | La app (Tauri): Hoy (antes Inicio), Correo, WhatsApp y Contratos. **Al abrirla corre el servicio y al cerrarla se detiene** (08-decisiones n.º 33, 74-85) | Programa hecho y probado 2026-12-14; el usuario ya probó una cuenta de Gmail |
| 4.1 | Configuración en la app, todo el historial (correo y WhatsApp), «Traer lo nuevo» y pantalla al día sola, bandejas del correo, fotos y stickers, datos junto al programa (08-decisiones n.º 86-97) | Hecho y probado 2026-12-14, espera revisión del usuario |
| 4.1b | Uso personal: todos los chats guardados, etiquetas con reglas, buscador, Personas y temas, archivos sin repetir, correo archivado de Gmail, Configuración aparte (n.º 99-106) | Hecho y probado 2026-12-14 |
| 4.2 | Motor de WhatsApp propio en Rust dentro de la app (whatsapp-rust), con QR, varios números, nada se envía (n.º 108-113) | Hecho y probado 2026-12-14; se prende en Sistema › Cuentas › WhatsApp |
| 4.2b | Pedirle al celular el historial viejo y recuperar archivos vencidos, solo al tocar el botón (n.º 116) | Hecho y probado 2026-12-14 |
| 4.3 | Claude: conector MCP para que Claude lea el Tablero, propuestas de mensaje, avisos de chats vigilados; envío construido pero apagado; personas con etiquetas, asignar y notas en correos; exportar correo y WhatsApp por separado | Partido en 4.3a-d (n.º 117) |
| 4.3a | Claude lee lo de trabajo (conector MCP `tablero.exe mcp`; desde la 3.2, `builddesk-consola.exe mcp`) y deja propuestas que el usuario acepta en la app (n.º 117-121) | Hecho y probado 2026-12-14 |
| 4.3b | Personas en una ficha (correo y WhatsApp juntos), mi equipo, correos a cargo y notas; chats vigilados con aviso de Windows (n.º 122-127) | Hecho y probado 2026-12-14 |
| 4.3c | Exportar correo y WhatsApp (solo trabajo), correos hechos, preguntas de contrato en pantalla, ver más de 300 (n.º 128-130) | Hecho y probado 2026-12-14 |
| 4.3d | Sin ventana de cmd (solo el motor propio); envío de WhatsApp y correo, y respuestas automáticas, construido y apagado (n.º 131-136) | Hecho y probado 2026-12-15 |
| 4.4 | Pantalla nueva («Hoy», diseño sobrio, atajos), pruebas de fuego con sus arreglos, Claude junto a cada chat y respuestas de Claude por reglas (apagadas con el envío) (n.º 137-145) | Hecho y probado 2026-12-15 |
| 4.4a | Historial del código en git, sin datos reales; en GitHub privado y con versiones publicadas sin rastros del PC (n.º 151, 153, 161, 162) | Hecho 2026-12-15 |
| 4.4b | Arreglos de la revisión de errores posibles: mensajes que se pueden perder, cuentas de correo paradas, cierres sin rastro, otra cuenta de Windows, respaldos (n.º 149) | Hecho en la versión 1 (2026-12-15, n.º 156-160), revisado por el usuario |
| 4.4c | Respaldos que se pueden recuperar desde la app, y copia semanal a otro disco o USB | Hecho en la versión 1 (2026-12-15, n.º 156-160), revisado por el usuario |
| 4.5a | Cada número de WhatsApp con sus chats: la misma persona en dos números propios son dos chats; el grupo una sola vez; se responde siempre por el número del chat (n.º 146-147) | Hecho en la versión 1 (2026-12-15, n.º 156-160), revisado por el usuario |
| 4.5b | Pantalla para volver a vincular WhatsApp (QR o código por número) sin quitar el número ni perder nada | Hecho en la versión 1 (2026-12-15, n.º 156-160), revisado por el usuario |
| 4.5c | Chats propuestos como de trabajo, sin IA (firmas de correo, Personas, nombres, grupos, palabras de obra), con sus razones; siguen «sin decidir» y Claude no los lee (n.º 152) | Hecho en la versión 1 (2026-12-15, n.º 156-160), revisado por el usuario |
| 4.5d | Conversaciones con Claude guardadas por chat; Claude con más libertad (única regla: no cambiar el código; tampoco config, claves ni base: se pensó por la prohibición de envío, y siguen negados aunque el usuario prendió el envío el 2026-12-16, en la 0.3.4); buscar Claude Code | Hecho en la versión 1 (2026-12-15, n.º 156-160), revisado por el usuario |
| 4.5e | Visor dentro de la app, solo ver: PDF (el visor de Edge que trae WebView2), imágenes, video, audio, texto; los PDF se pueden abrir con Windows si se escoge en Sistema | Hecho en la versión 2 (2026-12-16, n.º 163-166, 167-169, 176), espera revisión del usuario |
| 4.5e+ | Visor de documentos de oficina: Word, Excel, PowerPoint, .zip, .doc/.ppt viejos, .rtf, .eml y fotos de iPhone, dentro del mismo visor | Hecho en la versión 2 (2026-12-16, n.º 177-194), espera revisión del usuario |
| 4.5f | Whisper: audios de trabajo a texto en este PC (whisper.cpp dentro del programa; solo el modelo en `programa\whisper\`); Claude también lee ese texto | Hecho en la versión 2 (2026-12-16, n.º 165, 170-176), espera revisión del usuario |
| 4.5g | Piloto real: su número y sus cuentas de correo (empezó con el envío apagado); empieza tras 4.5c y cierra antes de 4.6 | En curso; lo hace el usuario |
| 4.5h | Quitar el conector viejo de WhatsApp (`whatsapp-mcp`, su bandeja, el borrador, el módulo `conector`) y su dispositivo vinculado del celular | Hecho (versión 3, 2026-12-16, n.º 300-305, 333; el código del conector viejo se borró en la 0.3.9); el usuario quitó «Claude PC» del celular el 2026-12-18 |
| 4.5i | Restablecer o borrar una cuenta de correo, un número de WhatsApp o correos y chats sueltos, con lo de Claude de ellos (n.º 155) | Hecho en la versión 2 (2026-12-16, n.º 232-246); en la versión 3.1 quedan dos botones por cuenta («Volver a vincular» o «Volver a conectar», y «Borrar»), borrar sin reiniciar y borrar todo de verdad (n.º 355-362), espera revisión del usuario |
| 4.5j | Claude principal (lo pendiente en todo), un Claude por etiqueta, «Abrir en terminal» y verlas desde Claude Desktop (n.º 299). En el plan, en `08-decisiones.md` y en los comentarios del código figura también como 4.5i (había dos 4.5i) | Hecho en la versión 3 (2026-12-16, n.º 323-328, 334-336, 339), espera revisión del usuario. Verlas desde Claude Desktop: falta comprobarlo el usuario (n.º 328) |
| 4.6a | Espacio en disco y velocidad (búsqueda, renombrar chats, respaldo grande) antes de traer años de historial | Hecho en la versión 2 (2026-12-16, n.º 247-260), espera revisión del usuario |
| 4.6b | Historial de 1 año en los chats que el usuario escoja (pedido al celular por tandas); juntar sin repetir | Hecho en la versión 3 (2026-12-16, n.º 306-309), espera revisión del usuario; la prueba real necesita el número vinculado |
| 4.6c | Importar el «Exportar chat» de WhatsApp (.txt o .zip, Android y iPhone) | Adelantado de la versión 3 (2026-12-16, n.º 276-288), espera revisión del usuario |
| 4.6d | Historial del celular por cable (ADB): copia local cifrada con clave de 64 dígitos y sus archivos | Hecho en la versión 3 (2026-12-16, n.º 310-318, 337), espera revisión del usuario; solo Android, sin probar con el celular real |
| 4.6e | Stickers, editar, borrar y reaccionar (también Claude, con límites); primero: que las ediciones y borrados que llegan se vean (n.º 148) | Hecho en la versión 3 (2026-12-16, n.º 261-275 la primera parte, 319-322 la segunda), espera revisión del usuario; el envío sigue apagado |
| 4.6f | Exportar todo junto: un tercer botón en Sistema › Espacio y respaldos › Exportar que saca correo y WhatsApp en una sola carpeta (n.º 295) | Hecho en la versión 3 (2026-12-16, n.º 338), espera revisión del usuario |
| 4.7a | Exportar un chat a PDF como evidencia (quién, fecha y hora, fotos, huella de los archivos) | Hecho en la versión 2 (2026-12-16, n.º 195-213), espera revisión del usuario |
| 4.7b | Resumen del día hecho por Claude en «Hoy» (solo trabajo; cada punto lleva a su correo o chat) | Hecho en la versión 2 (2026-12-16, n.º 214-231), espera revisión del usuario |
| 4.7c | Prender el envío: lista de revisión con el usuario y por partes | El usuario lo prendió el 2026-12-16 (versión 3.4) en su configuración. Claude, como asistente, nunca envía por su cuenta ni toca el interruptor; ninguna prueba envía |
| 4.7d | Listas para escribirle a muchos (cotizaciones, contratar personal u otro fin): leer una carpeta de documentos, tabla revisada por el usuario, buscar a cada uno, camino y mensaje por cada uno, cuadro comparativo de respuestas; sin envío (n.º 298) | Hecho en la versión 3 (2026-12-16, n.º 329-332, 334-336), espera revisión del usuario |
| 4.7e | Envío escalonado de las listas: horario, tope de chats nuevos por día y por número, freno automático (n.º 298). Nota: el usuario pidió solo el horario, **sin tope** de chats por día (n.º 499) | Hecho en la versión 3.8 (2026-12-17, n.º 496-507, 530-531 y 533-546, migraciones 0035 y 0037), espera revisión del usuario |
| 4.8 | Inicio de sesión del Tablero: una clave propia que cifra las claves de los correos y sirve desde cualquier cuenta de Windows; seguridad moderada (n.º 150) | Hecho en la versión 0.4.2 (2026-12-18, n.º 712-732, migración 0041), espera revisión del usuario. Como lo decidió el usuario: la clave cuida la pantalla al abrir, no cifra, y se recupera con Windows |
| 4.9 | Actualizar el Tablero solo desde GitHub, sin preguntar a usuarios novatos, sin perder datos ni enlaces (WhatsApp vinculado, cuentas de correo, conector de Claude), con firma y vuelta atrás si falla (n.º 296) | Hecho en la versión 0.4.2 (2026-12-18, n.º 733-748), espera revisión del usuario; la llave ya está creada, el repositorio es público y la v0.4.2 está publicada (2026-12-18) |
| Versión 3.1 | Arreglos pedidos por el usuario sobre la versión 3: nada en la carpeta temporal de Windows (`datos\temporal`), las pruebas borran su carpeta, botones de tamaño fijo, menú del clic derecho, menos lentitud, dos botones por cuenta y borrar sin reiniciar, «Exportar todo (copia completa)» y «Cargar una copia completa» (n.º 340-378) | Hecho en la versión 3.1 (2026-12-16, migración 0027), espera revisión del usuario |
| Versión 3.2 | El programa se llama BuildDesk en todo lo que ve el usuario: ventana, textos, avisos de Windows, `BuildDesk.exe` y `builddesk-consola.exe`, conector «builddesk», copia `.builddesk` (carga también `.tablero`), copia externa en `BuildDesk\`, zip de descarga; el código por dentro no cambia (n.º 388) | Hecho 2026-12-16, espera revisión del usuario |
| Versión 3.3 | Los chats de personas vuelven a tener nombre (la agenda del celular, el historial o el número), fotos de perfil de los chats, el envío a un grupo rechazado por WhatsApp (error 400) dice por qué en español (el arreglo llegó en la 3.5), los borradores de Claude se envían con «Enviar», y «Claude puede leer este chat» en la cabecera y en el clic derecho (n.º 389-393, migración 0028) | Hecho 2026-12-16, espera revisión del usuario |
| Versión 3.4 | El panel de Claude de cada chat ve solo lo suyo (un solo Claude que recuerda todo), un borrador para otro chat sale con «Para:» y «Enviar» donde se pidió, el **Vigilante** de Claude por etiqueta (Haiku lee lo nuevo, Opus deja un borrador; desde la 3.7 esos son los de fábrica y los modelos se escogen, n.º 462; nunca envía) y la cuenta de consultas sin tope (n.º 394-397, migración 0029) | Hecho 2026-12-17, espera revisión del usuario |
| Versión 3.5 | WhatsApp a grupos sin «error 400» (n.º 398; la sesión sigue sin volver a vincular), etiquetar sin moverse de la lista, **subetiquetas** de un nivel con un Claude propio cada una (la madre es el coordinador), el Opus del Vigilante como Claude Code de solo lectura con su sesión y «Abrir en terminal», carpetas de referencia por etiqueta, y **control total de archivos menos la carpeta del programa** en las conversaciones del usuario (n.º 398-403 en `08-decisiones.md`, migración 0030) | Hecho 2026-12-17, espera revisión del usuario |
| Versión 3.6 | Arreglos de la revisión de calidad: el Vigilante sin abrir páginas web, «sin consola» sin puerta de atrás, ninguna copia a OneDrive ni Dropbox, la marca de internet en lo que mandaron otros, borrar también en la copia semanal y las sesiones de los borradores, el chat abierto en cada pregunta a Claude, lo pendiente de Claude se descarta cuando ya no puede leer el chat, borrar el último respaldo con aviso, «Usar en Claude Desktop» por etiqueta, «Hecho» como etiqueta del correo, una sola regla de «chat que espera respuesta», terminado y archivado en el resumen del día, nombres en vez de LID y archivos que WhatsApp ya borró; en la revisión, más puertas de atrás cerradas, la terminal del borrador en una copia, apagar la lectura sin perder borradores, Google Drive e iCloud y nombres de conector estables (n.º 404-436, migración 0031) | Hecho 2026-12-17, espera revisión del usuario |
| Versión 3.7 | El Claude principal es el **orquestador** (pregunta si algo es ambiguo y despliega **agentes**: otro Claude oculto por persona, chat o tarea, dos a la vez, que deja propuestas y nunca envía), la sección Claude con el orquestador, los agentes, los borradores del Vigilante y lo guardado, la **barra lateral** de Claude en todas las secciones (Ctrl+J), el **modelo de cada uso** en Configuración (hoy Sistema › Claude), sin reabrir, Por clasificar por correo con «Que Claude proponga», «Bajar archivos solos» general y por chat con «Ver qué ocupa» y «Borrar archivos de este chat», **avisos de Windows** de todo lo nuevo de otra persona (con foto, ráfagas y «Silenciar avisos»), la foto de quien escribe en la lista de correos y el **correo con formato** en un marco aislado (imágenes de internet bloqueadas); al juntar, borrar un chat lo saca de sus agentes y la pregunta a Claude lleva un bloque corto (lo pendiente con la herramienta `pendientes`); al revisar, los agentes «leen todo y escriben solo lo suyo», nadie escribe en el código, los avisos vienen solo de trabajo y se quitan al borrar, y Envío dice lo que sale solo; tras la revisión del código, los permisos van en un archivo (con decenas de agentes no arrancaban), «Detener» no usa el número de proceso, las imágenes del correo solo se bajan de internet y un agente se puede borrar (n.º 437-482, migraciones 0032-0033) | Hecho 2026-12-17, espera revisión del usuario |
| Versión 3.8 | **Listas con el orquestador**: le pide una cotización, él pregunta lo que falta, arma la lista (sin revisar) y despliega **un agente por lista** (permisos como los del Vigilante, solo ve su lista) que escribe los mensajes para aprobar y llena el cuadro con precio y plazo de cada cosa; recordatorio a los 3 días hábiles; borrar la lista borra su agente. **Envío poco a poco** de las listas (paso 4.7e): una cola de a un mensaje, L-V 8-17 y sábado 8-12, espera al azar de 2 a 6 minutos, freno solo si WhatsApp falla, «Pausar», «Seguir», «Cancelar lo que falta» y «¿Salió?»; la lista muestra cómo va cada fila y los recordatorios salen por la misma cola. **Claude lee los archivos de los chats** (fotos, PDF, Word, Excel; solo las primeras páginas, una vez, y guarda un resumen que usa la segunda vez). **Preguntas a Claude en cola**, el menú del clic derecho de los chats agrupado y con ayudas («Avisarme de cada mensaje» en vez de «Vigilar»), la barra de Claude fuera de Configuración, «Archivar y empezar otra» y los documentos al día (n.º 483-532, migraciones 0034-0036). Revisión antes de cerrar: «WhatsApp nuevo» solo a un número que sirve y la lista muestra a dónde sale cada mensaje, corregir el contacto saca de la cola lo que esperaba, «Aprobar» solo lo que el usuario vio (la lista se pone al día sola cada 10 s), nada se toca mientras un mensaje está «¿Salió?», topes a lo que Claude pide bajar y a los PDF que se inflan, y los resúmenes con su autor y su versión (n.º 533-551, migración 0037). Y el Claude principal arma una lista desde cotizaciones viejas (carpetas del PC, archivos de chats o adjuntos de correos) para escribirles a números que no están en los contactos, con «Sale desde» cuando hay varios números propios (n.º 552-556, migración 0038). Segunda revisión: el orquestador no copia nada que Claude no lee, «Quitar», «Juntar» y «Borrar lista» esperan «¿Salió?», tope de lopdf a los PDF, un chat que ya existe sale desde su número y topes al copiar documentos (n.º 557-566, migración 0039) | Hecho 2026-12-17, espera revisión del usuario |
| Versión 3.9 | **El orquestador cambia BuildDesk cuando el usuario se lo pide, siempre con su «sí»**: etiquetas y subetiquetas, ponerlas o quitarlas en chats y correos, «Hecho», contrato, Terminado y Archivado, el tipo, los avisos y los archivos de un chat, «Claude puede leer este chat», el Vigilante y las carpetas de una etiqueta, ajustes y borrar (chat, correo, etiqueta, lista o archivos de un chat). Cada pedido es una tarjeta con «Sí, hazlo» y «No» (y «Sí a todas») en la sección Claude, la barra lateral y el panel del chat; borrar dice qué y cuánto y pide dos toques; «Hecho por Claude» lista lo aprobado con «Deshacer»; las pendientes vencen al día o al empezar otra conversación; enviar y el interruptor del envío quedan fuera (n.º 567-581, migración 0040). **Limpieza**: se borró el código del conector viejo de WhatsApp, los errores de Claude salen en palabras simples, Buscar por el nombre de hoy encuentra lo que entró con el código raro (LID), el visor abre el PDF, video o audio dentro de un .zip, y «Borrar lo viejo de una etiqueta» en Sistema › Espacio y respaldos (n.º 582-587). Revisión antes de cerrar: «Sí a todas» solo responde las tarjetas que se ven, lo que da más acceso lo avisa y nombra todos los chats, un chat que Claude no lee solo por su nombre exacto o su número, borrar no guarda el nombre, «Deshacer» no pisa lo que cambió después y «la conversación ya es muy larga» (n.º 588-600) | Hecho 2026-12-17, espera revisión del usuario |
| Versión 4.0 (0.4.0) | **La pantalla como el prototipo del usuario** (una reorganización, no algo nuevo; solo su diseño, nunca sus datos): menú lateral oscuro y **fijo** (pedido del usuario) con Hoy, Correo, WhatsApp (Chats, Listas y Personas), Contratos, Claude (y «Propuestas de Claude»), siete secciones «En construcción» (Obra, Financiero, Jurídico y pólizas, Comunidad, Licitaciones, Talento humano, Administración) y Sistema; barra de arriba con el filtro **Contrato** (Hoy, Correo, Contratos y Chats), la **paleta Ctrl K** (ir a, buscar en todo, crear, preguntarle a Claude), «Crear» y «Continuar en Claude»; el **Claude de la esquina** (un mensaje armado con lo que hay: permisos pendientes, correos sin contrato, «¿Salió?» o lo de hoy; nunca llama a Claude). **Hoy** es una tabla de pendientes con «Restan» en días hábiles, filtros y Por revisar en una píldora; **Contratos** un registro con su ficha al lado; **Correo** tres columnas (cuentas por contrato y niveles, la lista con sus vistas, el correo con «Por qué está aquí»); **Sistema** en 9 pestañas (Cuentas, Claude, Envío, Etiquetas, Avisos, Espacio y respaldos, Auditoría de verdad, y «En construcción» Usuarios y permisos y Costos y plazos); WhatsApp solo cambia de aspecto. Los textos dicen «Sistema › …» en vez de «Configuración → …» (n.º 601-662, sin migración; las 654-662 son su revisión) | Hecho 2026-12-18, espera revisión del usuario; sigue la 0.4.1 (quitar lo redundante), sola al instalar |
| Versión 0.4.1 | **Quitar lo repetido** (pedido del usuario: «revisa la redundancia transversalmente en el proyecto»): una sola cuenta de días hábiles, «Personal» igual en todas las consultas, los números de Correo con las mismas condiciones que su lista, una sola forma de abrir un chat, de ir a una parte de Sistema, de escribir un tamaño («1,5 MB») y una fecha, la configuración que ya no se pisa al guardar, comandos y CSS sin uso fuera, CLAUDE.md por tema y los documentos al día. Lo que el usuario decidió: «Terminado» del resumen del día saca el correo de Hoy (en Correo sigue igual), un solo botón de Claude por pestaña, la empresa de un contrato se escribe en su ficha, «Hecho» una sola vez en el clic derecho de un correo, WhatsApp › Chats con su propio filtro de contrato (apagado al abrir, solo para Trabajo), sin el Claude de la esquina (lo suyo quedó en «Continuar en Claude», Hoy y la línea «Envío») con el menú que cabe sin desplazarse (las siete «En construcción» en un grupo plegable), y la pantalla que en reposo ya no gasta procesador (de ~10 % de un núcleo a menos de 0,1 %) (n.º 663-711, sin migración) | Hecho 2026-12-18, espera revisión del usuario |
| Versión 0.4.2 | **Clave para abrir** (Sistema › Usuarios y permisos): se pide solo al abrir BuildDesk; si se olvida, se cambia confirmando con Windows (PIN, huella, cara o la clave de Windows) y no se pierde nada; después de 5 intentos equivocados hay que esperar, y mientras falta la clave los avisos de Windows solo dicen «Llegó algo nuevo». **Se actualiza solo desde GitHub**: de fábrica pone la versión nueva al cerrar BuildDesk; en Sistema › Cuentas › General se puede escoger «Avisar y yo toco Actualizar»; cada versión va firmada, nunca queda un BuildDesk a medias y los datos no se tocan. **Un Claude animado en Sistema** con la ventana ancha: flota 20 segundos y se queda quieto, da un consejo de la pestaña que se ve, no llama a Claude y casi no gasta. **Nada se sale de la pantalla** en ningún tamaño ni escala de Windows: lo de abajo ya no queda cortado, los textos largos se parten o muestran el texto completo al pasar el ratón, y la ventana cabe entera en pantallas pequeñas (puede ser tan chica como 800 × 440), con el botón Sistema siempre a la vista. Además: «Sistema» con letras anaranjadas, «Continuar en terminal» en la sección Claude, la pestaña «Registro» (antes Auditoría), el resumen del día corta los títulos largos y, minimizada, la pantalla no trabaja (n.º 712-782, migraciones 0041 y 0042) | Hecho 2026-12-18, espera revisión del usuario |
| Versión 0.4.3 | **Sabe qué Claude está conectado**: en Sistema › Claude ve la cuenta de Claude de este PC y le puede poner un nombre · Si abre BuildDesk con otro Claude, se lo dice; con «Reconectar Claude» sus conversaciones siguen con el de ahora · **Cuánto gasta Claude**: en Sistema › Costos y plazos, los tokens de cada día y de cada uso, con lo que costarían en dólares · Abajo a la izquierda, junto a WhatsApp y Correo, ve cuánto lleva Claude de su límite de la semana · **Desde otra cuenta de Windows** del mismo PC abre el mismo BuildDesk sin volver a conectar los correos (en la instalación de siempre, con los datos junto al programa); si está abierto en la otra cuenta, se lo dice · **Apagar los avisos** de Windows con un interruptor en Sistema › Avisos, o silenciarlos un rato (vuelven solos); mientras tanto se ve una campanita tachada · **Si una versión nueva no abre bien, BuildDesk vuelve solo a la anterior** y se lo avisa · **Al actualizarse le dice qué cambió**, en una tarjeta en Hoy · **Instalador para otras personas**: bajan BuildDesk-instalar.exe y lo abren; queda en su usuario de Windows sin pedir administrador, con accesos en el escritorio y el menú Inicio, y sus datos en C:\Users\<usuario>\BuildDesk (la instalación de siempre sigue igual) · Si Windows dice «Windows protegió su PC»: toque «Más información» y «Ejecutar de todas formas» · Para quitarlo, «Desinstalar» en las aplicaciones de Windows: nunca borra los datos · El modelo de voz se baja solo la primera vez (574 MB, por detrás) · Quien empieza ve en Hoy «Conecte su WhatsApp» y «Agregue su correo» · Los buscadores encuentran «José» al escribir «Jose» (y «Muñoz» con «Munoz») · Lo etiquetado «Personal» no lo ve Claude aunque el nombre tenga espacios · Lo que pidió con «Bajar» no se pierde si falla, y las reglas por dominio de lo enviado ya no etiquetan de más (n.º 783-899, migraciones 0043 y 0044) | Hecho 2026-12-18, espera revisión del usuario |
| Versión 0.4.4 | **Colores nuevos** («Oficina»): en Hoy lo urgente va en rojo suave, lo que vence pronto en ámbar y lo que propone Claude en naranja suave, cada fila con su raya; tarjetas y tablas con cabecera propia, en claro y en oscuro · **Anchos a su gusto**: arrastre el borde entre columnas en Correo, WhatsApp, la barra de Claude, las fichas y cualquier tabla; se recuerda, y doble clic vuelve a como venía (el menú de la izquierda no se mueve) · **Descartar en Hoy**, con «Deshacer»; lo descartado queda abajo en «Descartados» y un chat vuelve solo si le escriben algo que pide respuesta · **Nivel de un remitente**: si un correo quedó mal clasificado, cambie el nivel de quien lo envió (vale también para lo que llegue); se quita en Sistema › Etiquetas · Los menús de Filtros y Crear se cierran con un clic afuera o con Esc · En Registro, «BuildDesk» ya cabe en una línea · **Claude hace lo que usted le pide** en BuildDesk, en seguida y con «Deshacer» (borrar sigue pidiendo dos toques, y abrirle a Claude más chats o carpetas sigue pidiendo su «Sí»); ya no se llama «orquestador», solo «Claude» · **Claude envía cuando usted se lo pide**: queda 30 segundos «Por salir», con «Cancelar»; si no se lo pidió con esas palabras o es alguien nuevo, le pregunta · **Notas de voz**: pídale «mándale un audio a…» y sale con la voz de Claude; escoja entre 10 voces y la velocidad en Sistema › Claude (se baja una vez, unos 131 MB) · **«Pensando…»**: mientras Claude trabaja, dice qué está haciendo, cuánto lleva y cuántos pasos va · Botón **«Agregar agente»** en la sección Claude · **Historial**: «Cerrar tema» guarda lo hablado completo y lo deja plegado; Claude lo consulta solo si usted se lo pide · **Tokens hacia atrás**: en Sistema › Costos y plazos, «Todo el historial» mes por mes, sin borrar nada · La bienvenida revisa si Claude está instalado y, si quiere, conecta BuildDesk a Claude Desktop · La mascota de Sistema ya no tapa el aviso de versión nueva y no cambia de consejo al cambiar de pestaña (n.º 900-970, migraciones 0045-0048) | Hecho 2026-12-18, espera revisión del usuario |
| Versión 0.4.5 | **Conectar fácil**: la bienvenida de Hoy son tres pasos (Correo, WhatsApp y Claude), cada uno con su ✓ o lo que falta · **Sistema › Cuentas › Conexiones**: el estado del correo, WhatsApp y Claude juntos, con «Probar» en cada uno · **WhatsApp con el código QR o con el número de teléfono**, uno al lado del otro; el código dura 3 minutos y se puede pedir otro · **Gmail paso a paso**: cómo sacar la contraseña de aplicación y mensajes claros si algo falla · **Contratos › Directorio**: cada persona con su empresa, sus correos y números, y en qué contratos está y con qué rol; empresas con su NIT y sus dominios de correo · **«¿Quién es?»** desde un correo o un chat: dígalo una vez y lo que llegue de esa persona se ordena solo en su contrato · La ficha del contrato muestra sus personas y sus chats · Claude puede poner a alguien en un contrato con su rol cuando usted se lo pide, con Deshacer · **Importar ▾** en WhatsApp: traer el historial del celular (Android) o un chat exportado · **Botón de tema**: Claro, Oscuro o Como Windows, arriba y en Sistema · Edición «-a» para clientes: solo lo terminado (n.º 994-1043, migración 0049) | Hecho 2026-12-19, espera revisión del usuario |

Detalle de cada paso en el plan del proyecto (fuera del repositorio).

## Plan a futuro

- **Versiones retrocompatibles** (pedido del usuario, 2026-12-18: «agrega en el plan a futuro que las versiones serán
  retrocompatibles»). **Empieza en la versión que escoja el usuario** («más adelante empezaremos a implementar la
  retrocompatibilidad a partir de una versión que yo elija»); hasta entonces no aplica (la 0.4.3 todavía quita lo que
  no se usa). Desde esa versión, una nueva nunca deja a una anterior sin poder trabajar con los mismos datos:
  - **La base solo crece:** las migraciones agregan tablas, columnas (con valor por defecto o que aceptan vacío) e
    índices; no quitan, no cambian de nombre ni cambian lo que significa una columna o un valor. Lo que se deja de usar
    se queda (marcado «sin uso» en su migración) y se quita solo con una decisión anotada, nunca de paso.
  - **Una versión anterior abre una base ya usada por una más nueva:** pasa por alto las migraciones que no conoce
    (con la regla de arriba eso no rompe nada). Así «volver a la versión anterior» (0.4.3) funciona siempre, también
    después de una migración, y una copia `.builddesk` hecha con una versión más nueva se abre en una más vieja.
  - **`config.toml`:** lo nuevo es opcional y tiene valor de fábrica; lo viejo se sigue leyendo aunque ya no se use.
  - **El conector de Claude y `latest.json`:** no se quita una herramienta ni un campo, ni se vuelve obligatorio uno
    nuevo; lo nuevo se agrega al lado.
  - Cuando se haga, cada regla lleva su prueba (por ejemplo, una que falle si una migración trae `DROP`, `RENAME` o
    `ALTER … NOT NULL` sin valor por defecto).
- **Vincular WhatsApp con código** (pedido del usuario, 2026-12-19: «agrega al plan enlazar a whatsapp por codigo, no
  ejecutes todavía»). Sin empezar; la versión la escoge el usuario. Hoy ya existe a medias (paso 4.5b,
  `motor::pedir_codigo`, comando `codigo_numero`, `ui/numeros.js`): solo aparece plegado bajo el QR («¿No puede leer
  el código? Vincular con el número de teléfono») en Sistema › Cuentas. Lo que falta:
  - **Dos caminos iguales** al vincular un número: «Con el código QR» y «Con el número de teléfono» (código de 8
    letras que se escribe en el celular: Dispositivos vinculados → Vincular un dispositivo → Vincular con el número
    de teléfono), lado a lado, en Sistema › Cuentas, en «Volver a vincular» y en la bienvenida de Hoy
    (`primeros.js`) para el usuario nuevo; sirve cuando el celular es el mismo equipo o la cámara no lee el QR.
  - El código vence: mostrar cuánto le queda y «Pedir otro». WhatsApp responde «bad-request» también cuando son
    demasiados pedidos seguidos (`PairCodeError::RequestFailed`): decir «espere unos minutos», no «número malo».
  - Los pasos de siempre (`pasosVinculo`: vinculado, historial, listo) también por este camino.
  - Pruebas sin número real: la validación del número y la pantalla; nunca vincular un número real en una prueba.

## Cómo correrlo

```powershell
cd <carpeta del repositorio>
.\instalar.cmd                                                    # compila y deja la app en programa\ (con la app cerrada)
programa\BuildDesk.exe                                            # la app: abre programa\datos y corre el servicio mientras está abierta
programa\builddesk-consola.exe servicio                           # el servicio sin ventana: Ctrl+C para cerrar
programa\builddesk-consola.exe estado                             # muestra cómo está la carpeta, sin cambiar nada

# Correo (con el servicio cerrado, porque escriben):
programa\builddesk-consola.exe contrato agregar --codigo C001 --nombre "Nombre del contrato" --lado obra
programa\builddesk-consola.exe correo agregar                     # pregunta tipo, servidor y contraseña (no se ve al escribirla)
programa\builddesk-consola.exe correo agregar --contrato C001     # cuenta que atiende un solo contrato
programa\builddesk-consola.exe correo revisar                     # lee todas las cuentas una vez
programa\builddesk-consola.exe regla agregar --tipo dominio --valor entidad.gov.co --contrato C001

# Consultas (funcionan con el servicio corriendo):
programa\builddesk-consola.exe correo cuentas                     # estado de cada cuenta y su último error
programa\builddesk-consola.exe correo lista --prioridad P1 --limite 20
programa\builddesk-consola.exe preguntas                          # correos sin contrato claro
programa\builddesk-consola.exe regla lista

# WhatsApp: llega por el motor propio (vincularlo en la app, Sistema › Cuentas › WhatsApp).
programa\builddesk-consola.exe whatsapp revisar                   # guarda lo que el motor dejó en su buzón (servicio cerrado)
programa\builddesk-consola.exe whatsapp chats                     # todos, del más reciente al más viejo (o --marca trabajo, personal o sin_decidir)
programa\builddesk-consola.exe whatsapp borrar-todo               # borra todos los números y todo WhatsApp (pide escribir BORRAR; app cerrada)
programa\builddesk-consola.exe whatsapp marcar --chat "comité obra" --trabajo --contrato C001
programa\builddesk-consola.exe whatsapp marcar --chat "mamá" --personal
programa\builddesk-consola.exe whatsapp mensajes --chat "comité obra"

# Exportar lo de trabajo a CSV con sus archivos (en datos\exportes):
programa\builddesk-consola.exe exportar correo                    # o whatsapp, o todo
```

Para probar sin tocar la carpeta real: `$env:TABLERO_DATOS = "<carpeta del repositorio>\local\prueba"` antes de esos
comandos (siempre dentro de `local\`, que no se sube; nunca en la carpeta temporal de Windows).

## Usar BuildDesk desde otra cuenta de Windows

Desde la 0.4.3 las dos cuentas de Windows del PC usan el mismo BuildDesk (`programa\`) y los mismos datos
(`programa\datos`), sin volver a conectar nada:

- **Las claves** (correo, tokens de Microsoft, la llave del cable del celular) se guardan con DPAPI de **la máquina**
  (pedido del usuario): cualquier cuenta de Windows de este PC las abre; en otro PC no (para eso está la copia
  completa `.builddesk`). Las de antes, guardadas para una sola cuenta, se pasan solas la primera vez que se abre
  BuildDesk en la cuenta donde se agregaron (queda en Sistema › Registro). Mientras tanto Sistema › Cuentas dice en
  ese correo: «Abra BuildDesk una vez en la cuenta de Windows donde agregó este correo, para que sirva en todas».
- **Uno a la vez:** si está abierto en la otra cuenta, BuildDesk dice «BuildDesk ya está abierto en la cuenta de
  Windows "X". Ciérrelo allá y vuelva a intentar», con «Intentar de nuevo». Si ya está abierto en esta misma cuenta,
  trae esa ventana al frente.
- **El acceso directo:** `instalar.cmd` lo deja en el escritorio de todas las cuentas (`C:\Users\Public\Desktop`) si
  Windows lo deja sin ser administrador; si no, solo en el de la cuenta que instala y lo dice. En la otra cuenta se
  puede abrir `programa\BuildDesk.exe` directo, o copiar allá el acceso directo.
- **La clave para abrir** es la misma en las dos cuentas (está en la base). «¿Olvidó la clave? Confirmar con
  Windows» pide la confirmación de la cuenta de Windows que está abierta en ese momento.
- **Archivos:** todo lo de `datos\` hereda los permisos de la carpeta («Usuarios autentificados: Modificar»): ninguno
  se crea solo para su dueño, así que las dos cuentas leen y escriben todo.

## Si algo falla

- **No está `BuildDesk.exe` en `programa\`** (un corte de luz justo mientras se ponía una versión nueva; n.º 782):
  cambiar a mano el nombre de `BuildDesk.exe.viejo` (la versión de antes) o de `BuildDesk.exe.nuevo` (la nueva) a
  `BuildDesk.exe`. Lo mismo con `builddesk-consola.exe` si faltara. Los datos no se tocan.

## Atajos conocidos

Lo que el código deja a propósito más simple de lo ideal, marcado con `shortcut:` en un comentario. Sale de buscar
`shortcut:` en todo el repositorio.

| Dónde | Qué límite tiene | Cuándo arreglarlo |
|---|---|---|
| `apps/tablero/src/asistente/pendientes/esperando.rs` (`Propios`) | La base no guarda las menciones de los grupos: se buscan «@número» y «@LID» en el texto; un LID propio que nunca se vio no se reconoce | Si se pierden menciones al usuario en grupos: guardar las menciones al recibir el mensaje |
| `apps/tablero/src/evidencia.rs` y la migración `0009_personas_vigilados.sql` | El orden de los mensajes usa `rowid`, que es solo de SQLite | Al pasar a PostgreSQL (después de la etapa local): una columna de orden |

## Documentos de esta carpeta

- `08-decisiones.md`: cada decisión tomada, con fecha y por qué (los números de cada paso y versión están en la
  tabla de arriba). Una decisión vieja que ya no vale no se renumera ni se borra: lleva al final una nota «(Ya no
  vale: …)» o «(Al día: …)».
- `09-licencias.md`: librerías usadas y su licencia.
- `10-microsoft-365.md`: cómo registrar la app en Microsoft Entra para leer cuentas de Microsoft 365.
