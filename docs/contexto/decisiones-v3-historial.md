# Decisiones de la versión 3: historial de 1 año (paso 4.6b)

Se numeran al juntarlas en `08-decisiones.md`. Migración provisional: 0023.

- **Desde dónde se cuenta el año** (respuesta del usuario, 2026-12-16, tal cual): «Desde lo más viejo»: trae un año
  más hacia atrás desde el mensaje más viejo ya guardado en ese chat; cada vez que lo toque, suma otro año. Lo más
  viejo guardado cuenta por cualquier camino (motor, «Exportar chat» o cable): si la exportación trajo tres años, la
  meta queda un año antes de eso. Si se toca mientras todavía está trayendo, se le suma otro año a la meta que ya
  tenía; si ya había terminado, la meta sale otra vez de lo más viejo guardado.
- **Dos botones, no uno**: «Traer mensajes más viejos» (4.2b) pide una sola tanda de 50 y ya; «Traer 1 año más de
  historial» deja un trabajo largo que sigue solo, aun cerrando la app, y se puede detener. No son lo mismo, así que
  van uno al lado del otro. Si el motor está apagado, solo se ve el del año, y al tocarlo dice que hay que prender el
  motor (y no hace nada).
- **Desde qué mensaje se pide**: el celular solo entiende un mensaje que WhatsApp conoce, así que se pide desde el
  más viejo con id de WhatsApp (los importados de una exportación tienen un id propio con «:» y no sirven, como en
  4.2b). Lo que el celular manda y ya estaba por la exportación no se repite: la revisión lo junta con
  `juntar::adoptar` (el importado toma su id de WhatsApp y su hora exacta) y desde ahí ese mensaje sirve para pedir.
- **Despacio, de a una tanda**: el servicio le pide al celular 50 mensajes (como WhatsApp Web al subir en un chat),
  espera la respuesta y deja una pausa de 20 a 40 segundos (una parte al azar, para que no vaya como un reloj) antes
  de la siguiente. Nunca hay dos pedidos esperando a la vez, ni de chats distintos: si hay varios chats pedidos, se
  turnan. Corre aparte de la revisión de lo nuevo (su propia tarea, consultas cortas), así no la frena.
- **Cuándo termina**: (a) al llegar a la meta («Listo»); (b) cuando el celular, tres pedidos seguidos, no manda nada
  más viejo: respuesta vacía, la misma tanda repetida o ninguna respuesta en 90 segundos («El celular no tiene más»;
  como no se puede saber si no tiene más o si estaba apagado, la pantalla dice las dos cosas y que se puede tocar otra
  vez); (c) cuando el usuario toca «Detener» (lo que ya llegó se queda). Una respuesta vacía o repetida se cuenta en
  cuanto llega (el motor ahora cuenta las respuestas del celular a estos pedidos), sin esperar los 90 segundos.
- **Sigue sola al cerrar y abrir**: el pedido queda en la base (`wa_historial_pedidos`, un registro por chat, se
  borra con su chat). Al arrancar el servicio, lo que se estaba esperando se vuelve a pedir sin contarlo como pedido
  sin respuesta; si la respuesta alcanzó a llegar antes del cierre, igual se cuenta. Mientras el número del chat no
  esté conectado, espera sin pedir ni contar nada y lo dice («esperando que el número de este chat se conecte»).
- **Solo el chat escogido, nada a los contactos**: el pedido va al celular propio (el mismo de 4.2b, autorizado por el
  usuario en la decisión 116) y solo de ese chat. Lo que llega entra por el buzón como cualquier historial; los
  archivos siguen la regla de siempre (solos en los chats de trabajo, «a pedido» en los demás).
- **Cómo va, en el chat**: debajo de los botones, «Trayendo historial hasta el …: va en el …, N tandas», si espera la
  respuesta del celular, y el botón «Detener». Se mira cada 5 segundos mientras el chat está abierto.
- **Ver más allá de los últimos 500**: el chat muestra los últimos 500 mensajes; para que el año traído se pueda
  leer, arriba sale «Ver los anteriores» (los 500 de antes, con «Ver lo más nuevo» al final). Usa la misma consulta
  que el buscador («hasta» una fecha), sin consulta nueva.
- **Riesgo que sigue**: el pedido de historial nunca se ha probado con un celular real (el número del usuario aún no
  está vinculado) y WhatsApp puede limitarlo o responder distinto. Todo se probó con un celular de mentira (tandas,
  sin más, vacío, repetido, sin respuesta, corte y reanudar, importados, grupo). Se prueba de verdad en el piloto.
- **Revisión (2026-12-16), borrar mientras trae**: si el usuario borra el chat mientras se trae su historial, la
  respuesta del celular que ya iba en camino llegaba después y el chat volvía a aparecer con 50 mensajes viejos. Ahora,
  en una respuesta a un pedido de historial (tipo «a pedido»), lo de un chat que ya no está ni en el Tablero ni en el
  buzón se descarta. Por qué no se pierde nada: un pedido así solo se hace sobre un chat que ya tenía mensajes. El
  historial que manda el celular al vincular sí sigue trayendo chats nuevos.
- **Revisión (2026-12-16), un pedido que falla**: si pedir falla con el número todavía «conectado» (un corte corto del
  wifi avisa segundos después), antes el trabajo quedaba detenido para siempre y, al tocar otra vez, la meta se
  corría otro año. Ahora cuenta como un pedido sin respuesta («no se pudo pedir al celular; se vuelve a intentar»),
  se reintenta después de la pausa y, al tercero seguido, queda «el celular no tiene más» como los demás casos.
