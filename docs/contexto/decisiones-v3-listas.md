# Decisiones de la versión 3: listas para escribirle a muchos (paso 4.7d)

Rama `v3-listas`. Al juntar se numeran y pasan a `08-decisiones.md`. Base: la decisión 298 (el pedido) y la 299
(Claude por etiqueta).

1. **Dónde vive.** Todo lo de las listas está en `apps/escritorio/src/datos/listas.rs` (con `listas/leer.rs` y sus
   pruebas en `listas/pruebas.rs`), los comandos en `comandos_listas.rs` y la pantalla en `ui/listas.js`. La llamada a
   Claude está en `apps/tablero/src/asistente/listas.rs`. Así los archivos compartidos solo cambian en una línea
   cada uno. Porqué: otros cuatro agentes trabajan a la vez y así no hay choques.
2. **Migración 0027** (provisional): tablas `listas`, `lista_archivos` y `lista_filas`. Cada fila guarda su estado
   (`por_revisar`, `listo`, `enviado`, `respondio`, `descartado`), que es lo que usará la cola del envío
   escalonado (4.7e) sin cambiar la base. Porqué: el 4.7e solo tiene que leer las filas «listo».
3. **Cada lista tiene una etiqueta** (decisión 299): al crearla se escoge una de las que hay o se escribe el nombre
   de una nueva. Cuando una fila se une a un chat o a correos que ya existen (al marcarla revisada o al leer las
   respuestas), esos chats y correos quedan con la etiqueta. El «panel de Claude de la lista» es el Claude de esa
   etiqueta: el botón llama a `abrirClaudeEtiqueta(etiquetaId)` y, mientras esa función no exista, dice «Llega con
   el Claude por etiqueta». No hay conversación de Claude propia de la lista. La etiqueta no tiene llave a
   `etiquetas` para que borrarla no se trabe por una lista (la pantalla dice «etiqueta borrada»).
4. **Claude por lotes, sin conversación.** Leer documentos, escoger adjuntos, escribir el mensaje base, adaptar
   mensajes y sacar lo de las respuestas son llamadas sueltas a `claude -p` sin ninguna herramienta, conector,
   configuración ni sesión guardada (`--tools ""`, `--setting-sources ""`, `--no-session-persistence`), con la
   respuesta en forma fija (`--json-schema`). Todas pasan por una sola función, `consultar`, donde al juntar se
   engancha el tope diario común de consultas a Claude. Respetan «Dejar que Claude lea» (apagado: no se le
   pregunta nada). Las pruebas usan un Claude de mentira; la copia de pruebas acepta `TABLERO_LISTAS_FALSO` (un JSON
   con una respuesta por tarea) para probar la ventana sin Claude.
5. **Fotos y escaneados como imagen, sin herramientas.** Las imágenes van dentro del mismo pedido
   (`--input-format stream-json`, un mensaje con el texto y las imágenes en base64), así Claude no necesita leer
   archivos. Las fotos se reducen a 1568 px y JPEG. De un PDF escaneado (sin texto) se sacan las fotos de sus
   páginas (JPEG tal cual, o RGB o grises sin comprimir); si es de otro tipo (fax, JBIG2) se marca «no se pudo» y el
   usuario copia los datos a mano.
6. **Texto de los documentos dentro del programa.** Word, Excel, PowerPoint, .rtf, .eml y texto con el visor que ya
   existía (`documentos::leer_ruta`, con sus topes de tamaño y tiempo); el PDF con la librería `lopdf` (MIT, nueva).
   Hasta 60 000 letras por documento y 60 páginas por PDF; de a 120 000 letras o 10 imágenes por consulta (lo de
   cada tanda queda guardado aunque la siguiente falle).
7. **Los documentos se copian** a `datos\listas\<lista>\` (hasta 500 por lista, hasta 60 MB cada uno, solo los que se
   leen). La lista no depende de la carpeta original. «Agregar carpetas…» usa la ventana moderna de Windows y deja
   escoger varias carpetas (con sus subcarpetas) o varios archivos.
8. **«Que Claude busque»** le muestra a Claude (nombre del archivo, de quién, fecha y asunto o chat, todo como
   contenido no confiable) hasta 300 adjuntos de los correos y chats de trabajo, sin los de la etiqueta Personal
   (las mismas vistas del conector de Claude), filtrados por las palabras que escriba el usuario; Claude devuelve
   los números de los que sirven y el programa los copia. Claude no abre nada por su cuenta.
9. **Una fila por persona o empresa.** Claude junta las repetidas dentro de una consulta y el programa las junta
   entre consultas y con las que ya había: mismo teléfono (últimos 10 dígitos), mismo correo, mismo NIT (sin dígito
   de verificación) o el mismo nombre (sin tildes ni mayúsculas, de 4 letras o más). Lo que difiere queda en
   «dudoso». Celulares de Colombia se guardan con el 57; correos en minúsculas. Si entran filas nuevas, la lista
   vuelve a quedar «por revisar».
10. **Nada sigue hasta «Revisada».** Antes de eso no se busca en lo que ya hay, ni se escriben ni aprueban mensajes,
    ni se leen respuestas. El usuario corrige, agrega, quita, junta y desmarca (la fila desmarcada queda
    «descartada»).
11. **Buscar en lo que ya hay** (al marcar revisada o con «Buscar otra vez»): por teléfono y correo (también los de su
    ficha de Personas), por el nombre igual al de un chat o de quien manda correos, y por el NIT en el buscador. Solo
    chats de personas (no grupos) y sin la etiqueta Personal.
12. **¿Tiene WhatsApp?** Se le pregunta a WhatsApp con la consulta de existencia de `whatsapp-rust` 0.8
    (`is_on_whatsapp`, la misma que hace el celular al guardar un contacto: a la persona no le llega nada), solo para
    celulares sin chat, de a 50, por cualquier número propio conectado (`motor::tiene_whatsapp`). Sin ningún número
    conectado, queda «sin revisar» y ese camino no se usa. Riesgo: muchas consultas seguidas también pueden llamar
    la atención de WhatsApp; por eso solo se hace al revisar y solo con los que no tienen chat.
13. **Camino** en el orden de la lista (por defecto: chat o correo que ya existe, correo del documento, WhatsApp
    nuevo si tiene, llamar), que el usuario cambia con flechas; en cada fila puede escoger otro (y volver a
    «Automático»). Se muestra cuántos van por cada camino, y la lista de «Para llamar» con sus teléfonos.
14. **Mensajes sin enlaces.** El mensaje base del usuario y los que él corrige se rechazan si traen una dirección web;
    a lo que escribe Claude se le quitan. Claude adapta el base a cada fila con quién escribe, para qué, de dónde
    salió su contacto (archivo, de dónde vino y su fecha: Habeas Data) y lo de su fila. No se escribe mensaje a los
    de «Llamar». Aprobar uno por uno o «Aprobar todos».
15. **Envío apagado.** Los mensajes aprobados se copian a mano y el usuario toca «Ya lo envié» (desde ahí se esperan
    respuestas). «Enviar» dice lo mismo que todo envío (`envio::permitido`); con el envío prendido, que las listas
    todavía no envían solas (eso es el 4.7e). Nada sale del Tablero.
16. **Respuestas.** Solo lo que llegó después de «Ya lo envié», por su chat (o un chat con su número) o por correo de
    sus direcciones, sin lo de la etiqueta Personal. Claude saca lo que pide el modelo (Cotización: precio y plazo;
    Contratación: interés, cuánto pide y cuándo puede empezar) y un resumen. Quien no contestó en 3 días hábiles
    (festivos de la base o, si faltan, los de la ley, `nucleo::dias_habiles`) tiene un recordatorio propuesto,
    escrito por el programa, para copiar.
17. **Cuadro a CSV, no a Excel.** En el proyecto no hay librería para escribir Excel (solo para leerlo), así que el
    cuadro sale como CSV separado por «;» en UTF-8 con BOM (Excel en español lo abre con sus tildes), en
    `datos\exportes\`, como el exportar que ya existía. Se abre solo al sacarlo.
18. **«Borrar lista»** hace el respaldo de siempre (`respaldos\antes-de-borrar-…`), borra filas y documentos en una
    transacción (con auditoría, sin nombres ni datos de personas) y los archivos enseguida (solo los de la lista; uno
    abierto en otro programa queda en `archivos_por_borrar` para el arranque siguiente). Los chats y correos de
    verdad y su etiqueta se quedan. Los datos de la lista siguen en los respaldos hasta que estos se poden, como
    con todo lo que se borra.
19. **Una cosa a la vez por lista.** Mientras Claude trabaja en una lista, no se puede volver a leerla, escribirle
    mensajes, leer respuestas ni borrarla (la pantalla lo dice y apaga los botones).
20. **Lo Personal nunca entra a una lista** (revisión): una lista no puede usar la etiqueta Personal (ni al crearla
    ni con «De una etiqueta»), y de otra etiqueta no entran los chats ni correos que también son Personal; la
    pantalla no la ofrece. Porqué: lo de la lista va a Claude.
21. **Unir sin el número, solo con lo de trabajo** (revisión): por el número una fila se une a cualquier chat de una
    persona que no sea Personal; por el nombre o el NIT, solo a chats de trabajo (los de `claude_chats`). Las
    respuestas se leen de su chat solo si es de trabajo o tiene su número. Porqué: un chat sin decidir con el mismo
    nombre puede ser de otra persona y personal.
22. **El CSV no lleva fórmulas** (revisión): lo que empieza con = + - @, tabulador o retorno sale con un apóstrofo
    delante (Excel no lo ejecuta); los teléfonos salen como `="573…"` para que Excel no los vuelva número.
