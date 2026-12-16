# Decisiones de la versión 3: stickers, editar y borrar (paso 4.6e, segunda parte)

Pedido del usuario (2026-12-15): «mejorar el motor para poder mandar stickers y editar mensajes (y que tambien claude
pueda)». Y al hacerlo (2026-12-16): «hay stickers que son gif y con sonido». La primera parte del 4.6e (ver lo que
llega: ediciones, borrados y reacciones) ya estaba hecha. Todo esto sigue detrás del interruptor de envío, APAGADO.

1. **Todo por `envio`.** Mandar un sticker o un GIF, editar, borrar para todos y reaccionar están en
   `apps/tablero/src/envio/acciones.rs` (parte de `envio`): cada uno mira primero el interruptor (`[envio] prendido`)
   y que WhatsApp vaya por el motor propio, y anota en la auditoría lo que salió. Con el envío apagado no sale nada y
   el aviso es el mismo de «Enviar» («El envío está apagado: nada sale del Tablero. Se prende en Configuración →
   Envío.»). Los botones sí se ven (con el motor propio), para que el usuario los conozca; al tocarlos dicen eso.
2. **Por dónde sale: `Salida`.** `whatsapp::motor::salida` tiene la forma de mandar (texto, sticker, GIF, editar,
   borrar, reaccionar). La de verdad es el motor (`PorMotor`, el número del chat; si no está conectado no sale por
   otro). Las pruebas usan un canal de mentira (`Mentira`) que solo anota lo que habría salido. Así se prueba todo el
   camino (reglas, base y auditoría) sin conectarse a nada. Las reglas de Claude (`responder_por_reglas`) también
   reciben la `Salida` en vez del motor.
3. **Lo que soporta whatsapp-rust 0.8** (revisado en su código): subir un archivo (`upload`, tipo Sticker o Video) y
   mandarlo (`stickerMessage` / `videoMessage` con `gifPlayback`); editar (`edit_message`: aviso MESSAGE_EDIT, solo de
   lo propio); borrar para todos (`revoke_message`: REVOKE de lo propio); reaccionar (`send_reaction`, vacío = quitar).
   No falta nada para esto. Lo que no trae: armar stickers animados ni leer videos (eso es del programa, abajo).
4. **Los límites de WhatsApp, revisados también en el Tablero.** Editar: solo lo propio, solo texto, hasta 15 minutos
   después de mandarlo (a los 14 sí, a los 16 no). Borrar para todos: solo lo propio, hasta 2 días. Reaccionar: a
   cualquiera, con uno de seis emojis (👍 ❤️ 😂 😮 🙏 ✅) o quitarla. Nada de esto a un mensaje ya borrado ni a uno que
   vino de un chat exportado (WhatsApp no lo reconoce). La pantalla esconde «Editar» y «Borrar para todos» pasado el
   plazo, y `envio` lo vuelve a revisar.
5. **Lo que sale queda como lo que llega.** Una edición, un borrado o una reacción propia se anota en `wa_cambios`
   (con el id que da WhatsApp, propio) y se aplica al momento: el chat, el buscador, Claude y el PDF lo ven igual que
   si hubiera llegado (texto nuevo con «editado» y las versiones; «eliminado» conservando lo que decía; la
   reacción debajo). Un sticker o GIF que sale se anota en el buzón como uno que llega, y la revisión lo baja y lo
   pone en el chat.
6. **Stickers «recientes».** Los que ya llegaron a los chats, sin repetir (por su huella SHA-256), del más nuevo al
   más viejo (40). Salen tal cual llegaron: el archivo se lee de la carpeta y se revisa contra su huella antes de
   mandarlo. Los stickers «Lottie» de WhatsApp (animaciones que no son .webp) no se pueden mostrar ni mandar sin un
   reproductor de Lottie (una librería de JavaScript de afuera, que no se trae sin permiso): no salen en la lista.
7. **«Hay stickers que son gif y con sonido» (palabras del usuario).** (a) Un sticker animado (WebP con varios
   cuadros) se ve animado en el chat y en «recientes» (la ventana lo anima sola) y sale tal cual, animado. (b) Lo que
   WhatsApp llama «GIF» es un video corto (.mp4) marcado para verse en bucle, a veces con sonido: el chat lo muestra
   en movimiento, en bucle y **sin sonido hasta que el usuario lo toca** (tocarlo otra vez lo calla); se reconoce por
   la marca `gifPlayback` que guardó el motor (`motor::salida::gif_de`). Está en «recientes» y se reenvía como GIF,
   con su sonido. (c) «Uno suyo»: una foto pasa a sticker; un .gif pasa a sticker **animado** (WebP animado armado
   dentro del programa: `image` hace cada cuadro y el Tablero los junta); un video **no** se puede volver sticker
   dentro del programa (no hay en el proyecto con qué leer los cuadros de un .mp4; haría falta un lector de H.264):
   la pantalla lo dice y ofrece mandarlo como GIF; si el video trae sonido, avisa además que los stickers de WhatsApp
   no llevan sonido y que como GIF sí sale con su sonido.
8. **Foto a sticker, dentro del programa.** Con `image`: se respeta el giro de la foto del celular, se mete sin
   deformarla en un cuadro de 512×512 transparente y se guarda como .webp sin pérdida (lo único que `image` sabe
   escribir). WhatsApp acepta hasta 100 KB (quieto) y 500 KB (animado, hasta 10 segundos): si pesa más se le quitan
   colores poco a poco (y al animado, cuadros, alargando los que quedan para que dure lo mismo). Si aun así no cabe,
   se dice. Se agregó a `image` la parte GIF (crates `gif`, `weezl`, `color_quant`; licencias en 09).
9. **Claude, sticker solo de los permitidos.** En la regla de un chat el usuario escoge de «recientes» los stickers
   que Claude puede mandar y le pone a cada uno un nombre corto («gracias», «listo»); Claude los conoce por ese nombre
   y responde con `sticker` = el nombre. Se guardan en `wa_reglas_stickers` (migración 0025) **con su archivo**, así
   sirven aunque se borre el chat de donde salieron. Si Claude pide uno que no está, no sale nada (ni el texto que iba
   con él) y queda anotado. Solo stickers, no GIF. Quitar la regla (o borrar el chat) quita sus stickers.
10. **Claude corrige solo lo suyo.** Lo que sale por una regla guarda su id en WhatsApp (`wa_claude_respuestas.mensaje`,
    migración 0025). En el pedido Claude ve, aparte, los mensajes que él mandó por esa regla hace menos de 15
    minutos, con su id, y puede corregir uno (`corregir` = el id, `texto` = el texto corregido). `envio` revisa que
    ese id sea de Claude por esa regla y del mismo chat, que sea texto, no borrado y de hace menos de 15 minutos;
    nunca edita ni borra lo que escribió el usuario ni lo de otros, y Claude nunca borra. La auditoría guarda solo el
    chat y el id del mensaje (`correccion_por_regla`); qué decía y qué dice ahora queda en `wa_cambios` y
    `wa_claude_respuestas`, que se borran con el chat. Cada intento rechazado también queda en la auditoría
    (`rechazado_por_envio`) con el chat y un tipo fijo («sticker no permitido», «corregir: no es suyo», «corregir:
    pasaron 15 min»…), nunca lo que escribió Claude (ni el nombre del sticker ni el id que dio).
11. **Auditoría** (actor y acción): usuario `sticker_enviado`, `gif_enviado` (chat y huella), `mensaje_editado`,
    `mensaje_borrado_para_todos`, `reaccion_enviada` (id del mensaje); claude `respuesta_por_regla`,
    `sticker_por_regla`, `correccion_por_regla`, `rechazado_por_envio`. La auditoría no se borra nunca, así que no
    lleva texto de mensajes (ni del usuario, ni de otros, ni de Claude): solo chat, id del mensaje o huella del
    archivo (corregido tras la revisión de la rama).
12. **Pantalla.** Junto a la caja de escribir, «😊 Sticker» abre «Recientes» y «Uno suyo» (con el envío apagado lo
    dice arriba). Cada globo, al pasar el ratón: 😊 (reaccionar), «Editar» (lo propio, 15 min) y «Borrar para todos»
    (lo propio, 2 días, pide confirmar). En la regla de Claude: «Stickers que Claude puede mandar aquí». Todo en
    `ui/stickers.js`; en `app.js` solo tres llamadas y el id del mensaje en cada globo.
13. **Archivos propios pesados o dañados** (tras la revisión). Un video de más de 16 MB se rechaza mirando solo su
    tamaño, antes de leerlo («El video es muy pesado para mandarlo como GIF (hasta 16 MB)»), y la revisión del archivo
    escogido corre aparte del hilo de la ventana, para que no se congele. Un .mp4 dañado (cajas con un largo enorme)
    ya no puede cerrar el programa: dice «ese video no se entiende».
