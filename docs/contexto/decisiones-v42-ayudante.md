# Decisiones de la versión 0.4.2: el ayudante de Sistema

Pedido del usuario: vio espacio vacío a la derecha de Sistema y escogió la opción 1 de la propuesta: «la opcion 1, que
sea este animado (crea las animaciones), que esté "idling" como si fuera paimon de genshin impact».

1. **Un Claude en pixel art flota a la derecha de Sistema, solo ahí.** Con la ventana de 1500 px o más de ancho, a la
   derecha de las pestañas de Sistema va una columna de 220 px con un globo (un consejo de la pestaña y, si se puede,
   un dato de «Ahora:») y debajo la mascota. Con la ventana más angosta no está y las tarjetas ocupan todo el ancho.
   Por qué 1500: a 1920 (o 1536 con la pantalla al 125 %) cabe sin achicar casi las tarjetas; más angosto, les quitaría
   demasiado. Va en `ui/ayudante.js` y `ui/ayudante.css`; lo enganchan una línea en `ir()` (marco.js) y una al cambiar
   de píldora (sistema.js). No es un botón de Claude: no abre ni llama a Claude (n.º 706 no aplica).

2. **El dibujo es propio**, hecho con rectángulos en SVG (`crispEdges`), 72 × 48 px, un pixel del dibujo son 3 px:
   bloque naranja (`var(--claude)`), dos brazos cortos, cuatro patitas y dos ojos oscuros, con tres caras: normal
   (dos rayitas verticales), contenta («> <») y ojos cerrados. La foto de referencia del usuario no entra al
   repositorio. Cada pieza que se mueve (patitas, brazos, ojos, el cuerpo que flota y la sombra) es un SVG aparte
   dentro de una caja HTML, para que la mueva la tarjeta de video sin recolocar la página.

3. **Cómo se mueve.** Flota 20 s y luego se queda quieto en el aire (lo escogió el usuario: «Flota 20 s y luego
   quieto»). Flotar es subir y bajar 4 px en 2,6 s a saltos de pixel, con una sombra ovalada que se achica cuando
   sube, las patitas meciéndose como colgando y los brazos apenas. Vuelve a flotar 20 s (desde cero) solo al entrar a
   Sistema, al cambiar de pestaña o de píldora, con «Otro consejo», con un clic en él o al despertar; mover el mouse
   encima de él o de Sistema no lo hace flotar. Quieto, la sombra queda fija y no hay ninguna animación sin fin: solo
   parpadea cada 4 a 8 s (al azar), un cambio corto de cara. Al entrar a Sistema o cambiar de pestaña o de píldora: cara contenta, un saltito y el globo que sube y
   se aclara. «Otro consejo» (o un clic en la mascota): inclina la cabeza y cambia el consejo. Con el mouse encima de
   la columna, los ojos se corren un pixel hacia el mouse. Si en 60 s no se mueve el mouse ni se toca el teclado
   dentro de BuildDesk, se duerme: quieto, ojos cerrados y tres «z» pixeladas que no se animan; al mover el mouse
   despierta contento.

4. **Que no gaste (n.º 711).** Solo se anima con la clase `.vivo` (Sistema a la vista, ventana ancha, ventana ni
   oculta ni minimizada según `ventanaOculta()`, n.º 8, y despierto), y lo que se mueve sin fin además solo con
   `.flota`, los 20 s del n.º 3. Fuera de eso no hay animación, ni temporizador (parpadeo y
   sueño se cancelan), ni oídos de mouse y teclado. Todo con `transform`, `opacity` y `visibility`; los saltos y el
   globo usan dos nombres iguales (-a y -b) para empezar otra vez sin recolocar la página. «Reducir movimiento» de
   Windows apaga todo movimiento: solo cambia la cara. `tests/pantalla.rs` revisa que lo que se anima sin fin esté
   bajo `.vivo.flota` y que las animaciones solo muevan `transform` y `opacity`. Lo que se midió por CDP y obligó a cambiar
   el primer intento:
   - Una animación puesta en un `<svg>` Chromium no se la pasa a la tarjeta de video: la recalcula en cada cuadro (55
     veces por segundo). Cada pieza que se mueve va dentro de un `<div>`.
   - Cambiar `opacity` entre 0 y 1 recoloca la página; `visibility` no. Las caras (parpadeo, contento, dormido) se
     cambian con `visibility`.
   - **Al minimizar BuildDesk, WebView2 no pone `document.hidden`** y sigue dibujando unos 57 cuadros por segundo.
     Se sabe por el evento `tauri://resize` con tamaño 0 × 0 (no es un comando nuevo); ver n.º 8.
   - Toda animación que se ve, por pequeña que sea, hace trabajar a la tarjeta de video en cada refresco de la
     pantalla (144 por segundo en este PC): suave costaba 6,6-7,9 % de un núcleo entre WebView2 y la tarjeta de
     video; «a saltos de pixel» con todas las piezas saltando juntas (`steps(4)`, esperas múltiplos de un salto),
     4,3-6,5 %; sin animación, 0,4-1,2 %. Se dejó a saltos juntos (además se ve más pixel art). Con 25 o 7,7
     cuadros por segundo hechos a mano en JavaScript o con una variable animada salía igual o peor.
   - Medido con la versión final, 60 s por caso (`Performance.getMetrics`; «WebView2» suma la pantalla y la tarjeta
     de video): Sistema despierto 0,17-0,18 % de un núcleo en la pantalla, 0 recolocaciones, 126-137 recálculos de
     estilo, WebView2 4,3-6,5 %; Sistema dormido 0,05 %, 0, 0, WebView2 0,1 %; Hoy 0,05 %, 0, 0 (igual que sin
     ayudante y que la 0.4.1); minimizada 0,05 %, 0, 0. Se duerme a los 60 s sin mouse ni teclado dentro de
     BuildDesk, así que el gasto de la tarjeta de video dura mientras alguien está usando Sistema.
   - Con «flota 20 s y luego quieto» (n.º 3), medido igual: los 20 s flotando, WebView2 5,7 % (pantalla 0,13 %, 0
     recolocaciones); **despierto y quieto en Sistema, WebView2 0,6 %** (pantalla 0,10 %, 0 recolocaciones, 20
     recálculos en 60 s por el parpadeo; con el mouse moviéndose por Sistema no vuelve a flotar); dormido 0,03 %;
     Hoy 0,03 %; Sistema minimizada 0,11 %. Es decir, pasados los 20 s queda como sin animación.

5. **Los consejos están escritos en el programa**, de 3 a 5 por cada parte de Sistema (las 12 partes, Registro,
   Usuarios y permisos y Costos y plazos), en español sencillo, y cada uno se comprobó en el código o en
   08-decisiones; ninguno dice «continúe con el trabajo». Al entrar a una pestaña sale el siguiente de su lista, para
   que no se repita siempre el mismo. Los de Usuarios y permisos y el de «Actualizaciones» (en Cuentas › General)
   salen de lo que decidió el usuario para la 0.4.2 y van marcados «al juntar: revisar», porque esas partes las hacen
   otros agentes. `tests/pantalla.rs` falla si una parte o pestaña de Sistema queda sin sus 3 a 5 consejos.

6. **«Ahora:» solo con lo que la pantalla ya tiene**, sin ninguna llamada nueva a Rust: `estado.inicio` (cuentas con
   error, propuestas por revisar, envío prendido o «¿Salió?», último respaldo), `estado.numerosWa` (números por
   vincular o conectados), `estado.etiquetas` y `estado.contratos`. Las partes cuyo dato no está a mano (General,
   Avisos, Audios, Espacio, Exportar, Registro, Usuarios, Costos) van sin «Ahora:». Todo texto se pone con
   `textContent`.

7. **Nada se sale de la pantalla.** Revisado por CDP en Hoy y todas las pestañas de Sistema a 1024×600, 1366×768,
   1920×1080, 1536×864 (1920 al 125 %), 1280×720 (al 150 %), 1093×614 y 910×512 (1366 al 125 y al 150 %), 1499 y
   1500 de ancho: la página y la vista no se desplazan de lado, ningún botón, campo o tarjeta pasa del borde, el
   botón «Sistema» del menú se ve entero y es el que está en su centro (`elementFromPoint`), y el ayudante solo
   sale desde 1500 de ancho sin tapar ninguna tarjeta. Lo que el usuario vio «por fuera» en la ventana de prueba era
   el tamaño fingido de 1920×1000 dentro de una ventana más chica (la prueba, no la app); desde entonces la ventana
   de prueba se abre fuera de la vista y se cierra al terminar.

8. **Minimizada cuenta como oculta, para todo (corrige la n.º 711).** La 0.4.1 dejó de repintar con «datos nuevos»,
   el Vigilante y Listas cuando la ventana está oculta mirando `document.visibilityState`, pero al minimizar
   BuildDesk WebView2 lo deja en «visible» (medido): minimizada seguía repintando. Ahora hay un solo lugar,
   `ventanaOculta()` en `ui/marco.js`: oculta (`document.hidden`) o minimizada (el evento `tauri://resize` de Tauri
   con tamaño 0 × 0; no es un comando nuevo). Lo usan «datos nuevos» (app.js), el Vigilante, Listas y el ayudante.
   Cuando cambia (minimizar, restaurar, ocultar, volver) se avisa con el evento «ventana-cambio» en `document`: al
   volver, «datos nuevos» pinta una sola vez lo que se juntó, y el Vigilante y Listas se ponen al día en su siguiente
   vuelta (2,5 s). `tests/pantalla.rs` falla si alguno de esos cuatro vuelve a mirar `visibilityState` o
   `document.hidden` por su lado. Medido por CDP, Hoy con «datos nuevos» cada 2 s durante 60 s: visible, 15
   recolocaciones en 30 s y WebView2 1,8 %; minimizada, 0 recolocaciones, 0 recálculos, pantalla 0,06 % y WebView2
   0,4 %; al restaurar, lo juntado se pintó una vez (1 recolocación) y quedó vacío.
