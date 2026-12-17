# Versión 3.7 · El orquestador (decisiones de esta parte)

Se juntan con `08-decisiones.md` al terminar la versión (allí llevan su número). Pedidos del usuario: «un orquestador
para todo whatsapp (y que sepa qué chats mirar) y que despliegue un agente cuando sea necesario. Este orquestador
tiene al vigilante»; «en el apartado claude, que aparezca el claude principal que es el orquestador y los otros claude
abiertos y/o archivados y antiguos»; «que claude pueda proponer cómo clasificar los correos en el apartado "por
clasificar", ponle una barra lateral a claude. Desde configuración déjame elegir el modelo a usar»; «"por clasificar"
me muestra por remitente y no por correo, creo que debería mostrar de qué cuenta es también».

A. **El orquestador es el Claude principal de siempre** (`fijas.rs`, `Ambito::Principal`), no uno nuevo. Sus
   instrucciones dicen que reparte el trabajo, que pregunta si algo es ambiguo (qué persona, chat, proyecto o qué se
   pide; nunca adivina entre dos personas), que despliega un agente por persona, chat o tarea y le cuenta al usuario a
   quién asignó qué, que nunca envía nada y que si cree que hay que mirar otro chat o prender el Vigilante en otra
   etiqueta lo **propone** (no lo cambia). Como con `--resume` Claude Code se queda con las instrucciones de la primera
   vez (n.º 413), lo esencial va también en el bloque `<contexto_de_buildDesk>` de cada pregunta: una conversación
   del principal que ya existía sabe desde la primera pregunta que es el orquestador.

B. **Herramientas solo del orquestador** en el conector: `desplegar_agente {tarea, etiqueta?, chats?[]}`, `agentes`
   (cómo van y su resumen, que llega como dato no confiable porque lo escribió un agente que leyó a otras personas) y
   `etiquetas` (id, nombre, si tiene Claude y si el Vigilante la mira). Además, en `chats` el orquestador ve las
   etiquetas de cada chat, si el usuario dejó leer uno que no es de trabajo (`claude_lee_siempre`) y si el Vigilante lo
   mira (`vigilado`); el Claude de una etiqueta no ve eso (no sabe de las demás). Se prenden con `TABLERO_ORQUESTADOR=1`,
   que BuildDesk pone solo en el conector del principal (panel, sección Claude, barra y su «Abrir en terminal»); un
   conector tapado a una etiqueta o a unos chats nunca es orquestador aunque la tenga.

C. **Desplegar pide alcance.** Un agente sin etiqueta ni chats no se despliega: el error le dice al orquestador que le
   pregunte al usuario. La etiqueta va por id o por nombre («Madre › Sub», sin importar mayúsculas; si hay dos iguales,
   pide el id); nunca Personal. Los chats deben ser de los que Claude puede leer y, con etiqueta, de esa etiqueta. Hasta
   30 chats por agente y 12 esperando en la fila (que una conversación desbocada no llene el PC de agentes).

D. **Migración 0032.** `claude_agentes` (id, organizacion_id, etiqueta_id, chats JSON, tarea, estado de una lista fija
   `en_fila | trabajando | espera_usuario | terminado | fallo | detenido`, sesion, creado, empezado, terminado, resumen,
   modelo, y además `pedido` —lo que falta decirle— y `archivado`). Lo hablado con cada agente va en una tabla aparte,
   `claude_agentes_mensajes` (se borra con el agente), y no en `claude_conversaciones`: su `tipo` tiene un CHECK que no
   admite «agente» y cambiarlo pedía rehacer la tabla con sus mensajes. Las consultas de los agentes (`agente`) y de
   «Que Claude proponga» (`clasificar`) también se cuentan (se rehace `claude_consultas` como en la 0029).

E. **La fila de agentes** (`asistente/agentes.rs`) corre en el servicio como el Vigilante: mira la base cada 2 s,
   como mucho **dos a la vez**, cada turno con **15 minutos** como mucho (al vencer se cierra Claude y queda «falló»).
   Cada agente es Claude Code oculto (sin ventana, `programa::correr_con_pid`), con su sesión, el conector tapado a su
   etiqueta (`TABLERO_ETIQUETA`) o a sus chats (`TABLERO_CHATS`: `claude_chats` solo esos y ningún correo), las
   carpetas de referencia de su etiqueta en sus instrucciones y el modelo de «agentes». Lo despierta el usuario (a
   través del orquestador), así que tiene los permisos de las conversaciones del usuario (n.º 403): control de
   archivos menos la carpeta del programa, sin consola, y dentro del programa solo escribe en
   `datos\claude-agentes\<id>` (`programa::permisos_agente`; `claude-agentes` se agregó a lo que se niega de `datos`).
   Su resultado son propuestas (herramienta `proponer`) y un resumen corto con forma fija (`--json-schema`:
   `resumen`, `necesita_al_usuario`) que queda en la base: «Espera su respuesta» si necesita al usuario, si no
   «terminado». El usuario le puede escribir después: vuelve a la fila con eso y sigue su sesión (`--resume`) o, si la
   sesión ya no está en el PC, una nueva con lo hablado (`con_historial`). Al arrancar el servicio, uno que quedó
   «trabajando» (BuildDesk se cerró en medio) queda «falló» y se le puede escribir para que siga.

F. **«Detener»** marca el agente «detenido» en la base primero (así su resultado, si llega, no lo pisa) y cierra el
   proceso por su número (`programa::matar`, `TerminateProcess` del propio Windows: no se abre ningún programa
   externo). Si se tocó desde otro programa, la vuelta siguiente de la fila lo ve y lo cierra. Lo que ya propuso queda.

G. **El Vigilante sigue igual** (no despliega agentes): su Opus es de solo lectura porque lo despierta otra persona
   (n.º 401 y 403), con otro esquema y otros tiempos; pasarlo por la fila de agentes le habría dado los permisos del
   usuario o habría pedido otra clase de agente. Lo pedido («este orquestador tiene al vigilante») se cumple así: cada
   borrador del Vigilante aparece en la lista como «Vigilante · <chat>» con su sesión (`propuestas.sesion`) para leerla
   y «Abrir en terminal» (con sus mismos permisos de solo lectura), el orquestador sabe en `chats` qué chats vigila y
   sus instrucciones lo cuentan como parte de su equipo. A un borrador del Vigilante no se le escribe desde la lista
   (sería darle órdenes a una sesión que ya tiene adentro texto de otra persona): se abre en la terminal.

H. **La lista de conversaciones** (sección Claude, a un lado): arriba el orquestador; luego los agentes y los
   borradores pendientes del Vigilante; luego el Claude de cada etiqueta; abajo «Guardadas» (cerradas, las de cada chat
   del paso 4.5d, de etiquetas sin Claude, agentes archivados y borradores ya usados o descartados), de la más nueva a
   la más vieja. Estados: «Trabajando» (Claude contestando, o agente en fila o trabajando), «Espera su respuesta»
   (agente que necesita al usuario, borrador pendiente), «Abierta», «Archivada» y «Antigua» (la sesión ya no está en
   `~\.claude`: se lee lo guardado en BuildDesk). «Archivar» del orquestador o de una etiqueta es lo de «Empezar otra
   conversación» (ahora «Archivar y empezar otra»). «Desarchivar» (o «Seguir» en una antigua) vuelve a abrir una
   guardada: la abierta de ese ámbito queda guardada; si su sesión ya no está, la próxima pregunta empieza una nueva con
   lo guardado (lo que ya hacía `seguir_en`). Una conversación de un chat del paso 4.5d sigue en el orquestador. La
   lista se pone al día sola cada 4 s mientras algo trabaja, sin tocar lo que se está escribiendo. Un agente de un solo
   chat lleva en la lista el nombre de ese chat («Agente · Proveedor de concreto»); uno con etiqueta, el de la etiqueta.

I. **La barra lateral de Claude** (`ui/barra.js`): a la derecha en todas las secciones, se abre y se cierra con
   **Ctrl+J** (el atajo que ya abría el panel del chat) o el botón «Claude» de arriba, y recuerda si quedó abierta
   (viene abierta, como el panel del chat). Ocupa su propia columna: no tapa botones. Fuera de WhatsApp es la
   conversación del orquestador (la misma de la sección Claude), y cada pregunta lleva en su bloque la sección y, en
   Correo, el correo abierto (solo si es de trabajo; remitente y asunto como dato no confiable; si no es de trabajo, se
   le dice a Claude que no lo puede leer). En WhatsApp con un chat abierto es el panel de Claude de ese chat de siempre,
   con sus reglas (n.º 394: solo lo preguntado desde ese chat; «Para:», «Enviar» con confirmación, «Abrir en
   terminal»). En la sección Claude no se muestra (allí la conversación está al centro). Mide 360 px (320 px con
   ventanas de 1500 px o menos, 300 px con 1250 o menos); con ella abierta, el buscador de arriba se encoge para que
   el título de la sección no se corte.

J. **El modelo de cada uso** (Configuración → Claude, `[claude.modelos]` en config.toml): principal y etiquetas,
   agentes, filtro del Vigilante, borradores del Vigilante, resumen del día, reglas (también «Que Claude proponga») y
   listas. Opciones «Opus», «Sonnet», «Haiku» y «El de Claude Code» (vacío: sin `--model`). Los de fábrica son los de
   antes (filtro Haiku, borrador Opus, lo demás sin `--model`); un config.toml sin esa parte se lee con esos y uno
   desconocido no se guarda. Cada línea dice para qué sirve y cuánto cuesta en palabras (sin precios, que cambian).
   Al guardar, BuildDesk se reabre como con todo config.toml.

K. **Por clasificar por correo**: un correo por fila (asunto, fecha, quién y la cuenta que lo recibió), filtro por
   cuenta, «Agrupar por remitente» vuelve a la vista de antes. El contrato se pone a cada correo; «y los próximos de
   esta persona» también se lo pone a los demás de esa persona que esperan en la lista y deja la regla del remitente (lo
   que aprendía antes). «Que Claude proponga»: `claude -p` sin herramientas y con respuesta fija, como las reglas, con
   el modelo de «reglas»; recibe hasta 60 correos de trabajo sin contrato (remitente, asunto y comienzo del texto como
   dato no confiable), los contratos y las etiquetas (sin Personal); solo valen correos de la lista, códigos que existen
   y etiquetas que existen (Claude no crea etiquetas desde aquí). Las propuestas salen junto a cada correo con
   «Aceptar» y «Descartar», y «Aceptar todas». Se cuenta en las consultas del día.

L. Pendiente: borrar un chat no quita su id de los agentes que lo tenían (el agente simplemente ya no lo ve); los
   modelos se cambian reabriendo BuildDesk.
