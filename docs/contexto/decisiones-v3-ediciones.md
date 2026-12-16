# Decisiones de la versión 3 · ediciones y borrados que llegan (paso 4.6e, primera parte)

Se numeran al juntar. Solo lo que LLEGA: nada se manda, edita, borra ni reacciona desde el Tablero (el envío sigue
apagado y prohibido). Migración 0018 (`wa_cambios` y cuatro columnas nuevas en `wa_mensajes`; era la 0022 en la
rama).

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
   cuando el mensaje ya está; si el mensaje no llega en una semana queda «caducado» (WhatsApp deja editar 15
   minutos y borrar 2 días: después ya no va a llegar en vivo, y un historial viejo trae el mensaje como quedó);
   (b) quedan todas las
   versiones de un mensaje con su hora. Se escribe directo en la base (como el buzón del motor) y no por el `Canal`,
   para no cambiar el trait que usan los demás canales.
3. **La marca en el mensaje** (columnas simples para la pantalla, Claude, el buscador y el PDF de evidencia):
   `wa_mensajes.texto` es siempre la versión más nueva; `texto_original` el texto con que llegó (si se editó);
   `editado` la hora de la última edición; `eliminado` la hora del borrado; `eliminado_por`, en un grupo, quién lo
   borró si no fue su autor (un administrador; vacío si el aviso no dice quién). Las versiones intermedias están en
   `wa_cambios` (tipo `editado`, estado `aplicado`) y se piden con `whatsapp::ediciones::versiones`.
4. **Lo borrado se conserva.** «Eliminado para todos» no quita nada: el texto y el archivo que ya se tenían quedan
   para el registro de la obra. El chat lo muestra con la marca roja «Eliminado para todos (hora). Esto decía:» y el
   texto en gris. Un archivo de un mensaje borrado que no se alcanzó a bajar se sigue intentando como cualquier otro.
5. **Ediciones en desorden.** Se aplican por la hora en que se hicieron: una edición vieja que llega después de una
   más nueva queda como versión pero no pisa el texto. Borrar un mensaje editado deja lo último que decía.
6. **Solo el autor cambia su mensaje.** Una edición que no hizo quien escribió el mensaje queda «ignorada» (no
   cambia nada, queda anotada y en el registro de la app). Un borrado en un grupo sí vale aunque lo haga otro (los
   administradores pueden borrar para todos lo de otros); entonces el chat dice «Eliminado para todos por +número»
   («+» solo si es un teléfono: el identificador interno «LID» sale como «otro integrante del grupo»; si el aviso no
   dice quién, «por un administrador»), porque el Tablero no sabe quién es administrador y así nadie confunde ese borrado
   con uno del autor. En un chat de persona nadie borra ni edita lo del otro. Lo propio se reconoce con la misma
   función que usan los mensajes (`ediciones::autor_y_mio`, también en `motor::guardar`). El autor se compara en
   sus dos formas: WhatsApp nombra a una persona por su número o por su identificador nuevo («LID»), y el mensaje
   pudo quedar con una y la edición llegar con la otra; por eso el aviso guarda también `autor_alterno` (la otra
   forma, si la biblioteca la sabe). En el historial también se leen los borrados de un administrador
   (ADMIN_REVOKE, que dice quién lo borró).
7. **Buscador.** Encuentra el texto nuevo y ya no el viejo; las versiones viejas no se buscan, se ven tocando
   «editado». Lo borrado sigue apareciendo en la búsqueda (es parte del registro) y sale marcado. **Sin
   disparador** (revisión): en el buscador (FTS5) `tipo` y `objeto_id` no tienen índice, así que cambiar la fila de
   un mensaje recorre el buscador entero (con la base grande, cerca de 1 s por edición, y cientos de ediciones de un
   historial dejaban la base trabada minutos: «database is locked»). Ahora `ediciones::aplicar` va por tandas
   cortas (200 avisos, cada tanda en su propia transacción) y pone al día el buscador **una sola vez por tanda**,
   con los mensajes que de verdad cambiaron de texto, en una sola función: `ediciones::al_buscador`. Solo cambia
   la fila que tenía el texto viejo, para no tocar otra fila del mismo mensaje (la del audio en texto de Whisper,
   que va en otra fila con el mismo `objeto_id`; WhatsApp no deja editar audios, pero así no se pisa). Prueba: en
   `motor.rs`, tres ediciones en una revisión = una pasada por el buscador. **Al juntar** con borrar-espacio (su
   migración crea `busqueda_filas`, fila del buscador → objeto): cambiar en `al_buscador` el `WHERE` por
   `rowid IN (SELECT fila FROM busqueda_filas WHERE tipo = 'wa' AND objeto_id IN (…))` (y conservar
   `AND texto = viejo`, o escoger la fila de menor rowid): así deja de recorrer el buscador.
   **Al juntar con Whisper** (que pone el texto del audio en la MISMA fila del mensaje): `al_buscador` ya no busca
   la fila por el texto viejo; escribe `TRIM(texto || ' ' || transcripcion)` del mensaje, como el disparador de
   0016, así editar un mensaje no borra del buscador lo que dice su audio (prueba en `tests/ediciones.rs`).
8. **Claude, por todos los caminos.** `leer_chat` y `buscar` del conector traen `editado`, `eliminado` y
   `eliminado_por` cuando los hay (este último como dato no confiable), y sus descripciones dicen que lo eliminado
   ya no vale como dicho. Siguen pasando solo por `claude_chats` (lo de trabajo). Las **reglas** (`asistente.rs`,
   `pedido`) leían el buzón del motor (texto con que llegó): ahora toman el texto de `wa_mensajes` si ya está, con
   «(editado hora)» o «(eliminado para todos: ya no vale como dicho)» junto a la fecha, fuera del bloque no
   confiable. La revisión de alertas (`vigilancia::sin_alertas`) lee el mismo texto, y también los mensajes viejos
   editados hace poco; y `pedido` vuelve a revisar el chat **después** de leerlo, así una edición que se aplique
   entre las dos lecturas no llega a Claude sin pasar por el detector de órdenes a una IA.
9. **Reacciones: solo se muestran.** Debajo del globo, la última reacción de cada persona (si la quitó, no sale).
   No se mandan reacciones (eso es la segunda parte del 4.6e, detrás del interruptor).
10. **Solo con el motor propio.** El conector viejo de WhatsApp guarda solo el texto de cada mensaje: no deja las
   ediciones (y el Tablero no vuelve a leer un mensaje ya guardado). Su tabla tiene una columna `deleted_at` que
   podría servir para los borrados, pero no se usa: el conector ya se retiró en este PC y se quita del código en el
   paso 4.5g, y no hay forma de probar con él qué escribe ahí. Con el conector no se marca nada.
11. **Para juntar con los otros agentes** (lo hace quien junta; aquí solo queda anotado):
   - **borrar-espacio** («Borrar» o «Restablecer» un número o un chat, 4.5i): `wa_cambios` no tiene llave foránea.
     Al borrar: `ediciones::borrar_de_chat` por cada chat, o en `borrar.rs` en la lista de chats enteros
     `DELETE FROM wa_cambios WHERE organizacion_id = ?1 AND chat_canal_id IN (SELECT jid FROM temp.b_jids)`. Al
     restablecer (los mensajes vuelven del buzón con su texto de llegada): `ediciones::rehacer_de_chat`, o
     `UPDATE wa_cambios SET estado = 'pendiente', recibido = <ahora> WHERE organizacion_id = ?1 AND tipo <> 'reaccion'
     AND chat_canal_id IN (SELECT jid FROM temp.b_jids)`; la próxima revisión vuelve a aplicar ediciones y
     borrados. Probar los dos en `tests/borrar.rs`. Y el buscador por `busqueda_filas` (punto 7).
   - **Choques de texto** en `chats::mensajes`, `FilaMensaje` y `leer_chat` (Whisper y borrar-espacio tocan las
     mismas líneas). Quedarse con todo: `FROM wa_mensajes m INDEXED BY wa_mensajes_por_chat JOIN wa_chats w ON
     w.id = m.chat_id LEFT JOIN wa_adjuntos a ON a.mensaje_id = m.id`; en el SELECT y en `FilaMensaje`: `id`,
     `transcripcion`, `transcripcion_estado`, `editado`, `eliminado`, `eliminado_por` y `reacciones`. En
     `leer_chat`: `m.transcripcion AS audio_en_texto, m.editado, m.eliminado, m.eliminado_por`,
     `envolver(..., &["texto", "archivo", "audio_en_texto"])`, `marcas(...)` y las frases de las dos descripciones.
   - **evidencia-resumen** (hecho al juntar): el PDF de evidencia debe leer `m.editado, m.eliminado, m.eliminado_por,
     m.texto_original` y escribir «(editado HH:MM; decía: …)» o «(eliminado para todos HH:MM)»; el resumen del
     día, `editado` y `eliminado`. Agregar a la prueba del PDF un mensaje editado y uno borrado.
   - Importar el «Exportar chat» («Se editó este mensaje», «Se eliminó este mensaje») puede usar las mismas
     columnas y `whatsapp::ediciones::versiones`.
12. **Pendiente conocido.** Si una edición cifrada llega y la biblioteca no tiene guardada la llave del mensaje
   original (por ejemplo, un mensaje de antes de vincular que no vino en el historial), la biblioteca no la puede
   abrir y se pierde, como en WhatsApp Web; queda solo en el registro de la biblioteca. Las ediciones que trae el
   historial del celular no se pueden distinguir (el celular ya manda el texto como quedó). Un aviso «caducado»
   no se vuelve a mirar aunque su mensaje llegue después (pasa solo con un historial pedido semanas más tarde).
13. **Reacciones juntas.** En un grupo grande, «👍 30 ❤️ 2» en vez de treinta pulgares seguidos (solo en la
   pantalla, `ediciones.js`).
14. **Prueba que fallaba a veces** (`todos_los_chats_se_guardan_y_sus_archivos_quedan_a_pedido`, de la versión 1):
   armaba el canal de mentira dos veces con la hora del momento; si el reloj cambiaba de segundo entre las dos, los
   chats parecían nuevos. Ahora usa el mismo canal en las dos revisiones.
