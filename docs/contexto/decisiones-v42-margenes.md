# Decisiones de la 0.4.2 · nada se sale de la pantalla (márgenes)

Se numeran al juntar. Pedido del usuario (2026-12-18): «revisa que nada se salga de los márgenes de la pantalla al
cambiar de tamaño la ventana o la resolución», y después: «que revise bien porque en esa ventana no veo el botón de
sistema/configuración».

1. **Se mide con un programa, no a ojo.** Un detector (fuera del repositorio, en la carpeta de pruebas de este PC) se
   inyecta por CDP en cada vista y busca: barra horizontal en la página, elementos que se salen de la ventana o de la
   caja que los recorta, texto que se sale de su caja, cajas (que no son tablas) con barra horizontal, texto cortado
   con «…» sin el texto completo al pasar el ratón, y que Sistema, «En construcción», Contrato, el buscador, «Crear» y
   «Continuar en Claude» se vean y no estén tapados (`elementFromPoint` en su centro). Recorre 17 tamaños: 1024×600,
   1280×720, 1366×768, 1536×864, 1920×1080 y 2560×1440; 1366×768, 1280×720, 1920×1080 y 2560×1440 al 125 % y 150 %;
   la ventana maximizada (sin barra de tareas ni título) de 1366×768 (al 100, 125 y 150 %) y de 1920×1080; y la
   ventana más chica permitida (800×440). En cada uno, 72 escenarios: todas
   las secciones y pestañas, las 12 partes de Sistema, un correo, un chat y una lista con textos larguísimos, la ficha
   de un contrato, la paleta, «Crear», el clic derecho junto al borde derecho y al de abajo, la barra de Claude en 8
   vistas, el visor, los avisos, el globo de confirmar, el cajón de una cuenta y los atajos. Antes: 2991 casos en
   15 tamaños; después: 0 en los 17.

2. **Lo más grave: lo de abajo quedaba cortado sin poder bajar.** La vista es una columna flexible y una tarjeta con
   `overflow:hidden` se encogía al alto de la ventana: en Sistema › Registro, Contratos y Buscar las últimas filas
   quedaban tapadas, sin barra para llegar a ellas (en 1024×600, 963 px de Registro). Ahora nada de la vista se
   encoge (`.vista>:not(.mail){flex-shrink:0}`); solo el correo y los chats llenan el alto, como antes.

3. **Una regla para toda la pantalla, no un arreglo por vista.** Las palabras largas sin espacios (direcciones de
   correo, enlaces, asuntos, nombres) se parten en vez de salirse (`body{overflow-wrap:break-word}`, y `anywhere` en
   los títulos y renglones del correo abierto, los plazos, Buscar y los avisos); los hijos de flex y grid pueden
   achicarse (`min-width:0`, `minmax(0,1fr)`); un `select`, un botón, una etiqueta o un adjunto no pasan del ancho de
   su caja; las filas de botones de la vista bajan a otra línea; una tabla dentro de una tarjeta se desplaza de lado
   dentro de la tarjeta (`.card:has(>table)`), nunca la vista entera. El diseño no cambia: solo que nada se salga.

4. **El texto completo de lo cortado con «…», en toda la pantalla, sin tocar cada vista.** `marco.js` pone el `title`
   al pasar el ratón sobre un texto que de verdad está cortado (con «…» o a dos líneas) y no tiene uno propio. Así
   sirve para la lista del correo, la paleta, el menú del clic derecho, el subtítulo, las listas de Claude y lo que
   venga después. Solo dos marcas a mano: la etiqueta de una lista y el botón de cada persona del equipo (que ahora
   corta su nombre con «…»).

5. **Las vistas del correo (Todo, De personas, Urgentes…) bajan a otra línea** en vez de desplazarse de lado: con la
   ventana angosta «Con plazo», «Sin contrato» y las demás quedaban fuera, detrás de una barra de 4 px.

6. **El correo abierto en una columna muy angosta** (ventana chica con la barra de Claude abierta) pone los rótulos
   («Nivel», «Contrato», «Para»…) arriba del valor en vez de al lado (consulta de contenedor de 340 px), y el
   remitente baja la fecha a otra línea. A partir de ese ancho se ve igual que antes.

7. **El menú de la izquierda.** Desde 1366×768 al 100 % (y 1920×1080) cabe entero sin desplazarse, también con «En
   construcción» abierto, como pidió el usuario (n.º 710). En ventanas más bajas (1024×600, o 1366×768 al 125 % y al
   150 %) con «En construcción» abierto no caben las 13 secciones: ahí solo se desplaza la lista de secciones; el
   título «En construcción» queda pegado arriba mientras se baja por el grupo (`position:sticky`) y el pie con los
   estados y **Sistema no se mueve nunca**: el detector lo comprueba en los 15 tamaños con todas las vistas.

8. **La ventana más chica permitida baja de 960 × 540 a 800 × 440 puntos** (`tauri.conf.json`). Con la pantalla de
   1366 × 768 al 150 %, Windows deja 911 × 480 puntos libres: el mínimo de antes obligaba a una ventana más grande
   que la pantalla, y lo de la derecha (los botones de arriba) y lo de abajo (el pie con **Sistema**) quedaban fuera.
   Es lo que vio el usuario en una ventana de prueba («se ven botones por fuera», «no veo el botón de sistema»). El
   detector mide también 911 × 449 (esa pantalla maximizada) y 800 × 440 (el mínimo nuevo). Queda pendiente, en Rust
   (`vida::medida`): en una pantalla más chica que el tamaño de siempre, la ventana se pone del alto de todo el
   espacio libre sin contar la barra de título (unos 31 puntos), así que lo de abajo queda tapado por la barra de
   tareas hasta que se maximiza o se achica la ventana; se arregla restando el título en ese caso.

9. **La barra de arriba en una ventana muy angosta con la barra de Claude abierta baja a dos líneas** en vez de
   meterse debajo de la barra de Claude (el buscador se puede achicar hasta su lupa: `flex:1 1 44px`). Y en esa
   ventana la lista del correo y el correo abierto van mitad y mitad (menos de 900 px de ancho con la barra).

10. **Lo que no se cambió a propósito:** la distribución de las columnas del correo con la barra de Claude abierta en
   una ventana de 1024 px (queda angosta, pero nada se sale), y las tablas anchas (Hoy, una lista con muchas
   columnas), que siguen desplazándose de lado dentro de su caja, como manda la regla.

11. **La prueba** `nada_se_sale_de_la_pantalla` (`apps/escritorio/tests/pantalla.rs`) cuida que las reglas de fondo
   (lo de la vista no se encoge, palabras largas, el título del grupo a la vista, las vistas del correo en varias
   líneas y el texto completo al pasar el ratón) no se pierdan.
