# Decisiones de la versión 3.8: el envío poco a poco de las listas (paso 4.7e)

Agente B (rama `v038-cola`). Se numeran al juntar.

1. **Una sola cola para todas las listas, de a UN mensaje a la vez.** Tabla `envio_cola` (migración 0035): cada
   mensaje con su destino (el chat de WhatsApp o la dirección de correo), el texto, de qué lista y fila viene, su
   estado (en cola, enviando, ¿salió?, enviado, no salió, cancelado), los intentos, el error y las fechas. La marcha de
   la cola (pausa y su motivo, cuándo puede salir el próximo, fallos seguidos) en `envio_cola_marcha`. Una sola cola y
   no una por lista: con dos listas a la vez no salen dos mensajes juntos, que es justo lo que se quiere evitar.
   Lo que se pone primero sale primero.

2. **Sale solo por los caminos de siempre.** El trabajo de la cola (`apps/tablero/src/envio/cola.rs`, una línea en el
   servicio) manda WhatsApp por `envio::por_cola` (nuevo, igual a `envio::por_regla`: mira el interruptor, que
   WhatsApp vaya por el motor propio, el largo, y lo anota en la auditoría como `lista_whatsapp_enviado`, sin el
   texto) y correo por `envio::correo`. No hay otra puerta: con el interruptor apagado no sale nada. La cola además
   lee el interruptor de config.toml en cada vuelta: apagado, espera y lo dice en la pantalla («El envío está
   apagado: la cola espera»).

3. **Horario de fábrica: lunes a viernes de 8:00 a 17:00 y sábado de 8:00 a 12:00, hora de este PC; domingo nada.
   Entre un mensaje y otro, una espera al azar de 2 a 6 minutos.** Lo que sugería el plan, y el usuario dijo «los
   sugeridos pero solo la limitación de horario». Fuera de horario la cola espera hasta que abra el siguiente día con
   horario (un viernes a las 17:01 espera al sábado a las 8; un sábado a las 12:30 o un domingo, al lunes a las 8). La
   espera va de 1 a 240 minutos. Se cambia en Configuración → Envío y se guarda en `[envio.cola]` sin reabrir
   BuildDesk: la cola lee config.toml en cada vuelta (`Config::envio_actual`, como `Config::modelos`, n.º 462). Un
   `[envio.cola]` mal escrito a mano no impide abrir: vale el de fábrica (como los avisos, n.º 479).

4. **SIN tope de chats por día** (pedido del usuario: «la cantidad de chats no»; cambia lo que decía el n.º 298 y el
   plan: 10 la primera semana, luego 20-30). Riesgo que queda: WhatsApp no publica un límite seguro y bloquea por
   muchos chats nuevos seguidos, mensajes casi iguales y reportes; sin tope, una lista de 100 sale entera en uno o dos
   días de horario (con 4 minutos de promedio, unos 130 en un día de 8 a 5). Lo que ayuda: de a uno, el horario, la
   espera al azar, el freno automático y que cada mensaje lo adapta Claude a cada persona. La pantalla lo dice junto al
   horario. Si el usuario lo pide, el tope se agrega en `[envio.cola]` sin cambiar la base.

5. **Se frena sola y solo «Seguir» la reanuda.** La cola queda en pausa con el motivo a la vista si:
   - antes de mandar un WhatsApp, el número que lo mandaría no está conectado o WhatsApp le cerró la sesión (o la
     abrió otro programa);
   - el envío responde que no hay conexión, que el número no está conectado, que WhatsApp está apagado en BuildDesk o
     que WhatsApp **rechazó** el mensaje (un código como 429 o 403: puede ser un límite o un bloqueo);
   - **3 mensajes seguidos** no salen (de WhatsApp o de correo);
   - el interruptor se apaga justo entre la revisión y el envío.
   En los cuatro primeros el mensaje no salió: vuelve a esperar de primero. «Pausar» del usuario funciona igual. La
   pausa queda en la base, así sigue en pausa aunque se cierre y se abra BuildDesk. Un mensaje que sale bien vuelve a
   cero la cuenta de fallos.
   Lo que el plan decía y no quedó: frenar «si muchos no responden» (lo ve el usuario en la lista, no la cola) y
   «si no se entregan» (whatsapp-rust no avisa la entrega de forma fiable para esto).

6. **Nunca sale dos veces.** Antes de mandar, el mensaje se marca «enviando» (solo si seguía «en cola»: si el usuario
   lo canceló en ese instante, no sale). Si BuildDesk se cierra a mitad, al volver ese mensaje queda **«¿Salió?»**
   y NO se reenvía solo: pudo haber salido (el motor lo mandó y faltaba anotarlo), y un mensaje repetido a un
   proveedor o candidato se ve peor y llama más la atención de WhatsApp que uno que falta. El usuario mira el chat o
   Enviados y toca «Sí salió» (queda enviado, y su fila también, con la hora en que se intentó) o «No salió: volver a
   la cola» (al final). Lo mismo cuando WhatsApp «no respondió a tiempo» (no se sabe si salió). Un mensaje con «¿Salió?»
   tampoco se vuelve a poner en la cola desde la lista.

7. **Al salir, la fila queda «enviado» con la fecha en `lista_filas.enviado`.** Desde ahí la lista espera las
   respuestas, como con «Ya lo envié». Justo antes de mandar se mira que la fila siga «listo» y con el mismo
   mensaje: si el usuario lo cambió (vuelve a «por revisar»), la descartó o lo envió a mano, ese mensaje se cancela
   («No salió: en la lista se cambió el mensaje…») y se puede volver a poner en la cola.

8. **Contrato con las listas (agente A).** `envio::cola::encolar_lista(pool, config, lista_id) -> Result<usize>` y el
   comando `cola_encolar_lista { listaId }` ponen en la cola las filas «listo» con mensaje y camino que no estén ya
   en ella (en cola, enviando o ¿salió?); una que falló o se canceló sí puede volver. Por el camino «chat», al chat que
   ya existe; «whatsapp», al número que tiene WhatsApp (si no se miró, el primer teléfono); «correo_existente» y
   «correo», a esa dirección (en «correo», la primera de la fila). Las de «llamar» no van. Se puede poner en la cola
   con el envío apagado (espera). Para mostrar «En cola» por fila: `envio::cola::estado_de_filas(pool, org, lista_id)`
   devuelve, por fila, el estado de su último mensaje en la cola y su error.

9. **Desde qué cuenta sale un correo:** la de la última conversación con esa dirección; si no hay, la de lo último
   que se envió; si nunca se envió nada, la primera cuenta. Se escoge al poner en la cola y se guarda (la pantalla
   muestra a quién va). Asunto: el nombre de la lista. Sin cuenta de correo, esa fila no entra en la cola.

10. **Borrar.** Borrar una fila o una lista quita sus mensajes de la cola (la llave de `envio_cola` a `lista_filas` y
    a `listas` es ON DELETE CASCADE: así funciona con el «Borrar lista» de siempre sin tocar su código). Borrar un
    chat, un número o todo WhatsApp quita lo de la cola hacia esos chats, también lo que ya salió a un número nuevo
    (`borrar.rs`, por chat y por el jid). Borrar una cuenta de correo quita lo que salía por ella. Las pruebas que
    recorren todas las tablas siembran ahora `envio_cola`.

11. **La pantalla: Configuración → Envío, tarjeta «Envío poco a poco (listas)»** (`ui/cola.js`, con
    `src/datos/cola.rs` y `src/comandos_cola.rs`; en `app.js` solo el lugar de la tarjeta y una frase en «Lo que hoy
    sale solo»). Dice si está enviando, en pausa (con el motivo y «Seguir»), esperando porque el envío está apagado o
    sin horario; cuántos faltan, el próximo (a quién, de qué lista y por dónde) y a qué hora sale, y la hora estimada
    del último (con la espera promedio y el horario); «Pausar» y «Cancelar lo que falta» (con confirmación); lo que
    quedó en duda; los que siguen; y los últimos 20 que salieron, no salieron o se cancelaron (los que no salieron con
    «Volver a la cola»). Abajo el horario por día (dos horas o vacío) y la espera. Se pone al día cada 10 segundos
    mientras se ve; el horario no se borra mientras se escribe.

12. **La cola mira cada 15 segundos como mucho** (antes si termina la espera al azar). Así «Seguir», lo nuevo en la
    cola y un cambio de horario se notan pronto sin un aviso aparte del servicio.

Pendiente (no entra en esta versión): escoger por cuál número sale cada lista (el plan lo pide; hoy sale por el
número del chat, y a un número nuevo solo si hay un único número vinculado: con varios, ese mensaje «no sale» y lo
dice); los recordatorios por la misma cola; frenar si muchos no responden.
