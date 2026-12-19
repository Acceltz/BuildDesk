# Decisiones de la 0.4.4: historial (para juntar en 08-decisiones)

Pedidos del usuario: «asegurate que el historico no se pierda, en el caso de los tokens usados me gustaria ver hacia
atras lo que me he gastado», el Historial de las conversaciones con Claude («Al resumir solo o al tocar «Cerrar
tema»», lo escogió él), «el muñeco se solapa al inicio» y «la mascota claude no quiero que cambie de consejo o se
actualice cada que cambio de pestaña en la configuracion».

## Tokens hacia atrás

1. **El uso guardado no se borra nunca** (antes se borraba a los 100 días). Claude Code borra sus `.jsonl` viejos (a
   los 30 días, de fábrica), pero lo que BuildDesk ya leyó queda en `claude_uso`. Prueba:
   `lo_guardado_se_sigue_viendo_aunque_claude_code_borre_sus_archivos`.
2. **Se lee todo lo que Claude Code tenga, sin corte** (antes, desde el primero del mes o hace 31 días). La migración
   0047 pone `claude_uso_archivos.leido = 0`: cada `.jsonl` que todavía está en el PC se vuelve a leer una vez desde el
   principio y así entra lo más viejo que antes no se contaba (cada mensaje sigue contando una sola vez: `ON CONFLICT`).
3. **Sistema › Costos y plazos › «Todo el historial»**: una tabla con cada mes (tokens y «equivaldría a»), del más
   nuevo al más viejo; al tocar un mes salen sus días en barras (del 1 al último, o hasta hoy si es el de ahora) y
   «Quién gastó» en ese mes. Sigue la cuenta escogida arriba. Comando nuevo `uso_claude_mes` (dentro de `con_clave`).
   Lo de antes (hoy, 7 días, el mes, 30 días) no cambia.

## Historial de las conversaciones con Claude

4. **«Cerrar tema» reemplaza a «Archivar y empezar otra»** (una sola forma, como pidió la tarea): en la sección Claude,
   en el panel de cada chat y en «Archivar» de la principal y de las etiquetas (`fijas::cerrar_tema`). La conversación
   sigue siendo la misma fila; lo hablado pasa al Historial, la sesión de Claude Code se suelta y la próxima pregunta
   empieza una nueva. Lo que Claude había pedido y sigue sin respuesta vence, como antes. «Guardadas» y
   «Desarchivar» quedan para las conversaciones viejas, archivadas antes de la 0.4.4; ya no se crean nuevas.
5. **Cuándo pasa al Historial**: al tocar «Cerrar tema» o cuando Claude Code resume solo la conversación (evento
   `compact_boundary` de `stream-json`, visto en el CLI 2.1.353; `programa::correr` lo marca en el resultado). Al
   resumir solo, pasa lo de antes de esa pregunta y la sesión sigue (Claude ya tiene su resumen).
6. **Qué queda**: un archivo nuevo por tema, `datos\claude-historial\<conversación>\<AAAA-MM-DD>-<tema>.md`, legible
   (cada mensaje con quién, cuándo y desde qué chat). El tema es la primera pregunta del usuario. **Nunca se escribe
   encima de otro** (`-2`, `-3`… si se repite el nombre). En la base, tabla `claude_historial` y
   `claude_mensajes.historial_id` (migración 0047). **Nada se borra**: los mensajes siguen en la base.
7. **En pantalla** lo del Historial se ve plegado («Tema cerrado el …» o «Claude resumió la conversación el …», con
   cuántos mensajes) y se abre con un clic (`ui/claude_historial.js`). El número de mensajes de la conversación cuenta
   solo los del tema abierto.
8. **El resumen del tema cerrado lo escribe BuildDesk sin llamar a Claude**: con las palabras del usuario (sus tres
   primeras preguntas y cuántas más hubo). La primera pregunta de la sesión nueva lleva en su bloque una línea por
   cada uno de los últimos 5 temas cerrados. Así no se gasta nada al cerrar.
9. **Quién lo lee**: solo la conversación dueña lee su carpeta del Historial, y no la cambia ni la borra
   (`programa::permisos_fija`: Read sí, Edit negado). Las demás conversaciones, los agentes, el Vigilante, las listas
   y el conector no la ven (`claude-historial` está en `EN_DATOS` y `DE_CADA_CONVERSACION`; el conector no toca
   `claude_mensajes` ni `claude_historial`, lo cuida una prueba). Sus instrucciones dicen que lo lea **solo si el
   usuario se lo pide** («revisa lo que hablamos de…»).
10. El resumen que Claude Code guarda en su `.jsonl` al resumir (`isCompactSummary`) no se trae como si lo hubiera
    dicho el usuario (`sesiones::leer`).

## El ayudante de Sistema

11. **No tapa nada**: se vuelve a poner a la altura de la primera tarjeta cada vez que la vista cambia de alto (un
    `ResizeObserver`), por ejemplo cuando la franja «Hay una versión nueva» aparece encima después de pintar.
12. **El consejo se queda quieto**: no cambia ni salta al cambiar de pestaña de Sistema; solo «Otro consejo» (o tocar
    al muñeco) lo cambia, y entonces por uno de la pestaña que se ve (con su «Ahora:»). **Al salir de Sistema y volver,
    sigue el mismo consejo** (lo más tranquilo); saluda una sola vez, la primera vez que aparece.
