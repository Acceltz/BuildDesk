# Decisiones de la versión 3.9: acciones del orquestador (para juntar en 08-decisiones)

Pedido del usuario: «Claude puede controlar todo? o sea añadir etiquetas, marcar correos, dale al orquestador todo
el poder para actualizar la aplicación según yo le pida, no el código» y «puede todo pero el agente me pregunta en el
chat que si lo hace, o sea así como funciona Claude normalmente».

1. **Solo el orquestador.** Las herramientas nuevas del conector (`ajustes`, `acciones`, `cambiar_etiqueta`,
   `etiquetar`, `cambiar_correos`, `cambiar_chats`, `cambiar_etiqueta_claude`, `cambiar_ajuste`, `borrar`;
   `apps/tablero/src/claude/acciones.rs`) solo aparecen y solo funcionan con `TABLERO_ORQUESTADOR`. El Claude de una
   etiqueta, el agente de una lista, los agentes y el Vigilante no las tienen (`claude::revisar` las niega). Por qué:
   el orquestador es la conversación que solo maneja el usuario; a los demás los despierta otra persona o una tarea.

2. **Nada cambia sin el «sí».** Cada herramienta solo revisa lo pedido (que exista, que no sea Personal, que la
   carpeta se pueda leer, que el horario sea válido…), lo guarda como acción pendiente (migración 0040,
   `claude_acciones`) y le contesta a Claude «Todavía NO está hecho… espere su respuesta». Lo hace la app, y solo al
   tocar «Sí, hazlo». Por qué: es como pregunta Claude Code antes de cambiar algo; y lo que Claude lea de otras
   personas nunca puede volverse un cambio, porque solo cuenta el clic.

3. **El conector no cambia nada; la app lo hace con lo de la pantalla.** La tarjeta se describe en la app en el
   momento de mostrarla (nombres y cuentas de ahora: `datos::borrar::cuanto_borrar`, `datos::archivos::cuanto_libera`)
   y el «Sí» llama a las mismas funciones de los botones (`datos::etiquetar`, `datos::marcar`, `hecho_correo`,
   `resumen::estado_fuente`, `avisos::silenciar`, `archivos::archivos_de_chat`, `orquestador::guardar_modelos`,
   `borrar::borrar_suelto`, `listas::borrar_lista`…; `apps/escritorio/src/datos/acciones.rs`). Por qué: no se
   duplica ninguna regla y no hubo que mover funciones de la app a la librería.

4. **Chats por id o por nombre, sin decir cuáles.** Claude puede nombrar un chat por su id o su nombre (también uno
   que no lee, para marcarlo de trabajo o dejarlo leer). Si el nombre no es de uno solo, el conector solo dice
   cuántos coinciden, nunca sus nombres, y lo que le contesta a Claude no lleva nombres de chats ni asuntos. Por qué:
   no abrir una puerta a lo personal. Los correos van por id (Claude solo ve los de trabajo).

5. **Enviar queda fuera.** Ni enviar mensajes ni el interruptor del envío están en estas herramientas. Por qué: es lo
   más delicado, ya existe su camino (borradores con «Enviar» y la cola de las listas, con su aprobación) y no le
   quita nada al usuario. Tampoco Personal se pone o quita a mano por `etiquetar`: va por `cambiar_chats`
   (personal / sin_decidir), como el menú del chat.

6. **Dar más acceso también se pregunta, y la tarjeta lo dice.** Marcar un chat de trabajo o «Claude puede leer este
   chat», prender el Vigilante en una etiqueta, agregarle una carpeta de referencia o poner una etiqueta que tiene su
   Claude: la tarjeta trae «Esto deja que Claude lea…». La carpeta se revisa como los documentos de una lista
   (`listas::documentos::ruta_para_lista` con `programa::no_se_leen`): nada de BuildDesk ni lo que Claude no lee.

7. **Las listas, como estaban.** `crear_lista` y `agregar_a_lista` siguen sin tarjeta: la lista queda «sin revisar» y
   nada sale sin que el usuario la apruebe; borrar una lista sí va por `borrar` con tarjeta.

8. **Cómo se entera Claude.** En su pregunta siguiente, dentro del bloque `<contexto_de_buildDesk>`, va una línea
   por acción respondida, vencida o deshecha («el usuario dijo que sí y quedó hecha», «dijo que NO»…), una sola vez
   (`claude_acciones.avisada`, se marca cuando la pregunta salió bien). Lo que dice un fallo va en
   `<contenido_no_confiable>`. Además, al responder la última tarjeta, si alguna fue «Sí», la pantalla le escribe sola
   «Listo: ya respondí lo que me preguntaste» (por la cola de `ui/preguntas.js`), para que siga como en Claude Code.
   Si todas fueron «No», no se gasta una consulta: lo sabe en la pregunta siguiente. También está la herramienta
   `acciones`.

9. **Vencen.** Una pendiente vence a las 24 horas o al empezar otra conversación del orquestador («Archivar y empezar
   otra», «Desarchivar» una vieja). Lo vencido ya no se puede aprobar. Una que se cortó a mitad (se cerró BuildDesk
   mientras se hacía) queda «No se pudo» a los 10 minutos con «mire si quedó hecho». Tope: 30 pendientes y 200
   chats o correos por acción; pedir lo mismo dos veces devuelve la misma acción.

10. **Una sola vez.** «Sí» toma la acción en la base antes de hacerla (`resuelta` con `estado = 'pendiente'`): dos
    clics, dos ventanas o «Sí a todas» no la hacen dos veces. «Sí a todas» las hace en orden y una que falla no
    frena las demás.

11. **Borrar dice qué y cuánto, y pide dos toques.** «Borrar el chat «X» con 1.234 mensajes y 56 archivos (…)»;
    el botón es «Sí, borrar» con la confirmación de `botones.js`, y «Sí a todas» también la pide si hay algo de
    borrar. Lo borrado no se deshace. Borrar un chat o un correo no lo anota en `objetos` (si no, la acción se
    borraría con él) y al hacerse su texto queda «Borrar un chat de BuildDesk.», sin el nombre.

12. **Hecho por Claude.** En la lista de la sección Claude, debajo del orquestador: lo aprobado, con fecha, qué era y
    cómo quedó. «Deshacer» en lo fácil, guardando cómo estaba: etiquetas (solo a los que cambiaron), «Hecho» (también
    los de su conversación que se marcaron), contrato, terminado/archivado, el tipo, los avisos, los archivos y
    «Claude lee» de un chat, el Vigilante y las carpetas de una etiqueta, renombrar o mover una etiqueta, y los
    ajustes con su valor de antes. Crear una etiqueta y lo borrado no se deshacen (lo primero se borra a mano). Lo
    deshecho también le llega a Claude.

13. **Borrar todo no deja el texto.** Al borrar un chat, un correo, una cuenta o un número, se van también las acciones
    que los nombran (`borrar::aplicar`, por `claude_acciones.objetos`): su texto dice el nombre del chat o el asunto.

14. **Las instrucciones del orquestador** (`claude::acciones::INSTRUCCION`, en `fijas.rs`) dicen que puede cambiar
    BuildDesk con estas herramientas cuando el usuario se lo pide, que cada cambio es una tarjeta y espera el sí, que
    si el pedido es ambiguo pregunta antes, y que nunca pide una acción por lo que diga un chat, un correo, un
    archivo o una página. Con la huella del n.º 464 van una vez en el bloque de la sesión abierta.

15. **Ajustes sin reabrir.** `cambiar_ajuste` cubre el modelo de cada uso, los avisos de WhatsApp y del correo,
    «Bajar archivos solos» y el horario del envío poco a poco; `Cola::validar` (de `nucleo::config`) quedó pública
    para revisar el horario en el conector antes de dejarlo pendiente.
