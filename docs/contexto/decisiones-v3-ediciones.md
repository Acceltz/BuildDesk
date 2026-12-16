# Decisiones de la versión 3 · ediciones y borrados que llegan (paso 4.6e, primera parte)

Se numeran al juntar. Solo lo que LLEGA: nada se manda, edita, borra ni reacciona desde el Tablero (el envío sigue
apagado y prohibido). Migración 0022 (`wa_cambios` y tres columnas nuevas en `wa_mensajes`).

1. **Cómo llega una edición o un borrado.** WhatsApp no cambia el mensaje: manda un aviso aparte con el id del
   mensaje original. Edición: `protocolMessage` de tipo MESSAGE_EDIT con el texto nuevo (suelto o dentro de
   «editado»); las ediciones cifradas que WhatsApp usa desde 2026 las abre la biblioteca sola (whatsapp-rust 0.8,
   con la llave del mensaje original que guarda en la sesión) y llegan con esa misma forma. Borrado para todos:
   `protocolMessage` de tipo REVOKE. Reacción: `reactionMessage`. En el historial que manda el celular un borrado
   viene en el lugar del mensaje (aviso REVOKE con el mismo id) y las reacciones vienen pegadas al mensaje. Todo eso
   lo lee `whatsapp::ediciones::aviso` y el motor lo anota; antes se botaba.
2. **Un registro aparte, `wa_cambios`.** Cada aviso queda con el chat y el id del mensaje como los nombra WhatsApp,
   quién lo hizo, cuándo y el texto nuevo (o el emoji). Así: (a) si el aviso llega antes que el mensaje, o el
   mensaje todavía no ha pasado del buzón, no se pierde: queda «pendiente» y cada revisión de WhatsApp lo aplica
   cuando el mensaje ya está; si el mensaje nunca llega, queda anotado como pendiente; (b) quedan todas las
   versiones de un mensaje con su hora. Se escribe directo en la base (como el buzón del motor) y no por el `Canal`,
   para no cambiar el trait que usan los demás canales.
3. **La marca en el mensaje** (columnas simples para la pantalla, Claude, el buscador y el PDF de evidencia):
   `wa_mensajes.texto` es siempre la versión más nueva; `texto_original` el texto con que llegó (si se editó);
   `editado` la hora de la última edición; `eliminado` la hora del borrado. Las versiones intermedias están en
   `wa_cambios` (tipo `editado`, estado `aplicado`) y se piden con `whatsapp::ediciones::versiones`.
4. **Lo borrado se conserva.** «Eliminado para todos» no quita nada: el texto y el archivo que ya se tenían quedan
   para el registro de la obra. El chat lo muestra con la marca roja «Eliminado para todos (hora). Esto decía:» y el
   texto en gris. Un archivo de un mensaje borrado que no se alcanzó a bajar se sigue intentando como cualquier otro.
5. **Ediciones en desorden.** Se aplican por la hora en que se hicieron: una edición vieja que llega después de una
   más nueva queda como versión pero no pisa el texto. Borrar un mensaje editado deja lo último que decía.
6. **Solo el autor cambia su mensaje.** Una edición que no hizo quien escribió el mensaje queda «ignorada» (no
   cambia nada, queda anotada y en el registro de la app). Un borrado en un grupo sí vale aunque lo haga otro (los
   administradores pueden borrar para todos lo de otros). Lo propio se reconoce como en los mensajes (número
   propio, y en grupos los otros números propios).
7. **Buscador.** Encuentra el texto nuevo y ya no el viejo (un disparador cambia la fila del buscador al editar);
   las versiones viejas no se buscan, se ven tocando «editado». Así una búsqueda nunca muestra un texto que ya no
   está en el chat. Lo borrado sigue apareciendo en la búsqueda (es parte del registro) y en el chat sale marcado.
8. **Claude.** La herramienta `leer_chat` del conector ya leía `wa_mensajes.texto`, así que lee siempre la versión
   nueva; ahora cada mensaje trae además `editado` y/o `eliminado` (la hora) cuando los tiene, y la descripción de
   la herramienta le explica qué significan. Sigue pasando solo por `claude_chats` (lo de trabajo); no se cambió la
   vista porque es de chats, no de mensajes.
9. **Reacciones: solo se muestran.** Debajo del globo, la última reacción de cada persona (si la quitó, no sale).
   No se mandan reacciones (eso es la segunda parte del 4.6e, detrás del interruptor).
10. **Solo con el motor propio.** El conector viejo de WhatsApp guarda solo el texto de cada mensaje: no deja las
   ediciones (y el Tablero no vuelve a leer un mensaje ya guardado). Su tabla tiene una columna `deleted_at` que
   podría servir para los borrados, pero no se usa: el conector ya se retiró en este PC y se quita del código en el
   paso 4.5g, y no hay forma de probar con él qué escribe ahí. Con el conector no se marca nada.
11. **Para juntar con los otros agentes.** Importar el «Exportar chat» («Se editó este mensaje», «Se eliminó este
   mensaje»), Whisper y el PDF de evidencia pueden usar `wa_mensajes.editado`, `eliminado` y `texto_original` y
   `whatsapp::ediciones::versiones` sin tocar nada de aquí. «Restablecer» o «Borrar» un número o un chat (4.5i)
   debe borrar también sus filas de `wa_cambios` (por `chat_canal_id`).
12. **Pendiente conocido.** Si una edición cifrada llega y la biblioteca no tiene guardada la llave del mensaje
   original (por ejemplo, un mensaje de antes de vincular que no vino en el historial), la biblioteca no la puede
   abrir y se pierde, como en WhatsApp Web; queda solo en el registro de la biblioteca. Las ediciones que trae el
   historial del celular no se pueden distinguir (el celular ya manda el texto como quedó).
