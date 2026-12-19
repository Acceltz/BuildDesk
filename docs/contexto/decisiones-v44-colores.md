# Decisiones de la 0.4.4: colores (agente «colores»)

Se numeran al juntar. Pedido del usuario: «mejora la paleta de colores, está fatal» y «los contenedores se ven
visualmente todos iguales». De tres propuestas (capturas en claro y oscuro con datos inventados) escogió la 1,
«Oficina».

- *Versión 0.4.4, colores.* **La paleta es «Oficina»:** azul petróleo y grises calmados, pensada para muchas horas de
  pantalla. Va en las variables de `:root` y del modo oscuro de `app.css` (no como un parche al final): todo lo que ya
  usaba las variables cambia solo. Todo texto queda a 4,5:1 o más contra su fondo en los dos modos (el más bajo,
  4,88 en claro y 4,97 en oscuro: el texto de relleno sobre la fila escogida). Antes había tres que no pasaban: el
  texto de relleno sobre el fondo, la letra del botón naranja y «Sistema» en el menú.

- *Versión 0.4.4, colores.* **Variables nuevas, declaradas en los dos modos:** `--cab` (cabecera de tarjetas y
  tablas), `--card-borde` (el borde de tarjetas, tablas y el correo, un poco más firme que las líneas de adentro), el
  menú (`--side-pie`, `--side-on`, `--side-on-text`, `--logo`), `--on-p1` (la letra sobre el rojo de borrar),
  `--on-naranja` y `--claude-menu`, las filas de Hoy (`--fila-p1`, `--banda-p1`, `--fila-p2`, `--banda-p2`,
  `--fila-claude`, `--banda-claude`), lo que escribe Claude (`--claude-suave`, `--claude-borde`), los avisos
  (`--info-bg`, `--info-text`, `--info-banda`) y «se actualizó» (`--nuevo-bg`, `--nuevo-banda`). `--claude` ahora
  también tiene su tono en el modo oscuro.

- *Versión 0.4.4, colores.* **Los contenedores ya no se ven iguales:** las tarjetas sin relleno tienen la cabecera
  con fondo propio (igual que la cabecera de las tablas); en Hoy la fila urgente o vencida va en rojo suave, la que
  vence pronto en ámbar y la propuesta de Claude en el tono de Claude, con la raya de la izquierda de 4 px; los
  avisos (`.info`) van en azul petróleo con su raya, «BuildDesk se actualizó» en el verde de lo nuevo, y lo que
  escribe Claude (el resumen del día, «Por qué está aquí» de un correo y los borradores) en el tono de Claude. El pie
  del menú (estados y Sistema) tiene su propio fondo, de borde a borde.

- *Versión 0.4.4, colores.* **«Continuar en Claude» va en el naranja de Claude y «Crear» es el botón principal**
  (se cambiaron sus clases en `index.html`: `btn naranja` y `btn primary`). El número rojo de las tarjetas que
  esperan el «Sí» va al revés dentro del botón naranja (fondo del color de la letra), para que se lea sobre el
  naranja. Fuera del botón ese número usa un rojo más oscuro que antes (#C9372C), con la letra blanca a más de 5:1.

- *Versión 0.4.4, colores.* **Lo importante resalta y el relleno se suaviza:** en Hoy, el «qué» en negrita (más en
  lo urgente) y el contrato y la fecha más firmes; en el correo, el asunto en negrita; el texto de ayuda (`.sub`)
  pasa al gris de relleno. Las pastillas de lado «OBRA» usan la letra oscura del azul suave (9:1) en vez del azul.

- *Versión 0.4.4, colores.* **Los botones de borrar con dos toques** (rojo lleno) llevan la letra de `--on-p1`:
  blanca en claro y casi negra en oscuro (en oscuro el rojo es claro y la letra blanca no se leía). Lo mismo en el
  menú del clic derecho.

- *Versión 0.4.4, colores.* **El número gris del menú sobre la sección abierta** (p. ej. Claude con sus propuestas)
  lleva un fondo más oscuro y letra blanca: sobre el azul petróleo de la sección abierta quedaba a 3,4:1.

- *Versión 0.4.4, colores.* **Cómo se revisó:** todas las pantallas (Hoy con sus píldoras, Gerencia y la bienvenida;
  Correo y Radicados; WhatsApp con un chat y su panel de Claude, Listas y Personas; Contratos y la ficha; Claude,
  Propuestas y la tarjeta «Sí, hazlo»; la barra Ctrl+J, Crear, Ctrl K, el menú del clic derecho, el «Para confirmar»,
  los avisos, el visor, los atajos, las 9 pestañas de Sistema con el ayudante y la pantalla de la clave) en claro y en
  oscuro, midiendo por CDP el contraste de cada texto visible contra su fondo real: ninguno queda bajo 4,5:1. El
  detector de márgenes da `{}` y el menú se desplaza en los mismos tamaños que en la 0.4.2.

- *Versión 0.4.4, colores.* **El visor de documentos sigue en hoja blanca** (como Word, también en oscuro); solo se
  oscureció el gris de «falta» y del número de diapositiva, que sobre blanco quedaba a 2,9:1.
