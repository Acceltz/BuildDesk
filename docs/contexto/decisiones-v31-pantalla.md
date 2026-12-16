# Versión 3.1 · Pantalla: botones fijos, menú del clic derecho y lentitud

Decisiones de la rama `v31-pantalla` (se pasan a `08-decisiones.md` al juntar). Lo que pidió el usuario, con sus
palabras:

- Punto 4: «Los botones que hacen que el texto del boton sea mas largo desplazan todo lo demás, evita que los tamaños
  de los botones cambien»
- Punto 5: «Revisa como funciona el codigo y si está modularizado, se nota demasiado lag.»
- Punto 9: «Agrega un menú contextual en el click derecho.»

## A · Botones que no cambian de tamaño (punto 4)

1. **Una sola forma para todos** (`ui/botones.js`, archivo nuevo, se carga antes que los demás):
   - `pila(textos, i)`: un botón con dos estados (Vigilar / «Vigilado · dejar de vigilar», Hecho / «Volver a
     pendientes») lleva los dos textos uno encima del otro y muestra uno. El botón queda del ancho del más largo y no
     se mueve al cambiar.
   - `textoFijo(boton, texto)`: un botón que cambia a «Enviando…», «Borrando…», «Claude está trabajando…», «Pedido al
     celular»… guarda primero su ancho; si el texto nuevo es más largo se corta con «…» y el texto entero queda al
     pasar el mouse.
2. **Confirmar sin cambiar el texto.** `conConfirmacion` (antes en `app.js`, ahora en `botones.js`) ya no cambia el
   texto del botón por «¿Seguro? …»: el botón se pone rojo y sale una burbuja debajo (o encima si no cabe) con el botón
   de confirmar y «O toque otra vez el botón. Esc para no hacerlo». Se cancela con Esc, tocando fuera, desplazando o
   cambiando el tamaño de la ventana. Los avisos que ya decía (por ejemplo «Borrado para todos…») son los mismos.
3. «Guardar» de Personas (cuando quita contactos) ya no cambia de texto: se pone rojo y el aviso de al lado dice
   «Toque «Guardar» otra vez para guardar y quitárselos».
4. Revisado en la ventana de prueba: Vigilar y Hecho miden lo mismo antes y después de tocarlos, y el botón de al lado
   no se mueve.

## B · Menú del clic derecho (punto 9)

5. **Un archivo nuevo, `ui/menu.js`.** Quita el menú de WebView2 (Atrás, Recargar, Inspeccionar…) en toda la ventana
   salvo en los campos de texto, donde sigue el de Windows (cortar, copiar, pegar, corrector).
6. **Qué ofrece**, solo con funciones que ya existen en la pantalla (nada nuevo por dentro):
   - Un chat de la lista: Abrir; Es de trabajo / Es personal; Sin decidir (solo en un chat personal: le quita la
     etiqueta «Personal», que es lo que lo hace personal); Etiquetar (con ✓ en las puestas); Vigilar / Dejar de
     vigilar; Claude de su etiqueta; Sacar a PDF de evidencia (solo de trabajo, como el botón); Borrar chat (abre la
     misma confirmación de `borrar.js`).
   - Un mensaje: Copiar el texto; Ver en el visor / Abrir con Windows / Abrir la carpeta donde está (si el archivo ya
     bajó); Buscar en este chat; Reaccionar / Editar / Borrar para todos solo donde ya está esa barra en el globo (con
     el motor), con la misma confirmación y los mismos avisos de hoy. Con el envío apagado dicen lo mismo que hoy.
   - Un correo de la lista: Abrir; Hecho / Volver a pendientes (solo recibidos); Etiquetar; Copiar el remitente; Borrar
     correo (la misma confirmación de `borrar.js`).
   - Texto escogido con el mouse: Copiar y Buscar en el Tablero (arriba de lo demás).
7. **No hay «Guardar como»**: no existe hoy en el Tablero. En su lugar va «Abrir la carpeta donde está» (el mismo
   `abrir` que ya abre carpetas dentro de `datos`).
8. **«Sin decidir» de un chat de trabajo no se ofrece**: no hay hoy cómo devolver un chat de trabajo a sin decidir (el
   menú no inventa uno nuevo).
9. **«Buscar en este chat»**: una barra arriba de la conversación (sin tildes ni mayúsculas), Enter el siguiente,
   Mayús+Enter el anterior, Esc cierra; «En todo el Tablero» pasa a Buscar. El contador tiene ancho fijo.
10. **Teclado**: tecla Menú o Mayús+F10 abre el menú del chat, correo o mensaje con el foco; flechas, Inicio/Fin,
    Enter; Esc o Tab cierran y el foco vuelve a donde estaba. También se cierra tocando fuera, desplazando o cambiando
    de ventana. Todo texto de otros (nombre del chat, remitente) va escapado.

## C · Lentitud (punto 5)

### Cómo se midió

11. **Base parecida a la del usuario, inventada**: `apps/escritorio/src/datos/carga.rs`, prueba `carga_usuario`
    (463 chats, 38 000 mensajes, 30 000 correos, archivos pendientes como en una base real y sin las estadísticas de
    SQLite, como la del usuario). Se corre a mano con `TABLERO_CARGA_USUARIO` en una carpeta vacía; esa carpeta sirve
    después de `TABLERO_DATOS` para la ventana.
12. **La ventana** se manejó por CDP (`--remote-debugging-port`) con esa base: tiempo de cada acción hasta que la
    pantalla terminó de pintar, cuántas veces se pide cada cosa al programa, qué relojes corren y las tareas largas
    (más de 50 ms con la ventana trabada). Mediana de tres corridas, en un disco lento como el del usuario.

### Lo que pesaba y qué se hizo

13. **Abrir un chat con fotos tardaba 6 a 8 s**: las fotos se pedían una tras otra (56 en el chat grande, unos 130 ms
    cada una) y hasta terminar no funcionaban los botones del chat. Ahora se piden todas a la vez y las que no se ven
    se cargan al llegar a ellas (`cargarImagenes` en `app.js`; lo mismo los GIF en `stickers.js` y los audios en
    `visor.js`).
14. **Escribir en «Buscar un chat» y desplazar trababan la ventana**: cada letra volvía a medir los 463 chats y los
    500 globos del chat abierto. Ahora las filas que no se ven no se dibujan (`content-visibility`) y la lista y la
    conversación se acomodan cada una por su lado (`contain: strict`; su tamaño lo pone la grilla). Se probó también
    no dibujar los globos que no se ven: abría más rápido pero desplazar quedaba peor, y se dejó así.
15. **Con cada WhatsApp que llegaba** (en un grupo activo, varias veces por minuto) se repintaba la lista y el chat
    abierto (unos 0,7 s) y, en el servicio, «Chats vigilados» recorría todos los mensajes recibidos (0,25 a 2 s).
    Ahora los avisos que llegan mientras se repinta se juntan en un solo repintado, con un respiro de 2 s entre uno y
    otro (`app.js`), y la consulta de los vigilados empieza por los chats vigilados (`chats::avisos`, `CROSS JOIN`;
    con su prueba del plan).
16. **«Personas» leía el texto de todos los correos y mensajes** (277 MB en la base de prueba) solo para contar quién
    escribe. Migración **0028** (número provisional; puede cambiar al juntar con la otra rama): dos índices con todo lo
    que pide (`correos_personas`, `wa_mensajes_personas`; este reemplaza a `wa_mensajes_por_remitente` de la 0009, que
    queda dentro de él). Ahora lee 7 MB.
17. **La cola de archivos del registro del usuario** («SELECT a.id, w.canal_id, m.canal_id, a.ruta…», más de 1 s cada
    15 s): en la base de prueba tarda 0,02 a 0,06 s; el segundo largo del usuario es leer del disco (lento y con
    bloques dañados) la fila entera de cada mensaje con archivo pendiente. La 0028 agrega `wa_mensajes_cola` con solo
    lo que la cola necesita de cada mensaje: lee 3 MB en vez de 11 MB. La consulta queda en `SQL_COLA` (con su prueba)
    y la prueba de carga usa la misma, no una copia.
18. **«PRAGMA quick_check» de 1,9 s al abrir**: es la revisión del respaldo del día. Corre una vez al día, sobre la
    copia, en su propia conexión y fuera de la ventana: no traba la pantalla. No se cambió.
19. **Relojes**: con la ventana quieta 30 s en WhatsApp corren solo el de cada minuto (`alDia`) y el del historial del
    chat abierto (cada 5 s); al ir a Hoy el del historial se apaga solo. El de Configuración → WhatsApp (2 s) se
    apaga al salir, el del cable (1 s) solo con su cajón abierto y el de la copia del celular solo mientras trae. No
    hizo falta cambiarlos.
20. **Lo que corre en el hilo de la ventana**: los comandos sin `async` de `main.rs` (salud, config, respaldos…) leen
    archivos pequeños; ninguno tocó la base ni pesó en las medidas. No se cambió.
21. **«Juntar personas»** (1,2 a 2,8 s en la prueba, con cada aviso) sale alto solo por la base inventada: todos sus
    correos se guardaron en el mismo minuto y por eso relee todas las firmas cada vez. En una base real relee solo lo
    de los últimos dos minutos. El índice de la 0028 le bajó el resto a la mitad.
22. **La primera vez que se abra** después de instalar, la 0028 crea los índices: en la base de prueba tardó unos
    segundos más. Después abre igual que antes (2 a 3 s).

### Antes y después

En la ventana (mediana de tres corridas, en milisegundos):

| Acción | Antes | Después |
|---|---:|---:|
| Ir a Hoy | 69 | 80 |
| Ir a Correo | 243 | 141 |
| Abrir un correo | 183 | 58 |
| Ir a WhatsApp (463 chats) | 280 | 173 |
| Abrir el chat grande (500 mensajes, 56 fotos) | 8 220 | 443 |
| Escribir 5 letras en «Buscar un chat» | 434 | 52 |
| Desplazar el chat (40 pasos de 300 px) | 3 016 | 284 |
| … el peor paso | 215 | 18 |
| Llega un WhatsApp con el chat abierto | 767 | 514 (y se juntan) |
| Ir a Buscar «obra» | 436 | 286 |
| Ir a Personas | 1 151 | 307 |
| Ir a Configuración → WhatsApp | 125 | 87 |
| Tareas largas en toda la corrida | 41 | 6 |

En el servicio (`carga_usuario`, segundos; la segunda vez, con lo leído ya en memoria):

| Consulta | Antes | Después |
|---|---:|---:|
| Chats vigilados (con cada aviso) | 0,248 | 0,001 |
| Personas | 1,232 (la primera vez 9,6) | 0,101 |
| Juntar personas (con cada aviso) | 2,836 | 1,362 |
| Cola de archivos (cada 15 s) | 0,023 | 0,028 (lee la cuarta parte del disco) |

## Cómo está organizado el código (punto 5, «si está modularizado»)

23. **El servicio y la base están bien partidos**: `crates/nucleo` (base, carpeta, respaldos, personas, etiquetas),
    `crates/correo`, `crates/whatsapp` (un archivo por tema: chats, sincronizar, motor, juntar, cable, copia…) y
    `apps/tablero` (servicio, envío, Claude). Cada parte se prueba sola.
24. **La app**: `src/main.rs` (1 052 líneas) arma la ventana y la lista de comandos; cada tema nuevo ya va en su
    `src/comandos_<tema>.rs` y `src/datos/<tema>.rs`. `src/datos.rs` (2 073) guarda lo de antes de esa regla: inicio,
    correos, chats, personas, temas, configuración y sus pruebas. `src/datos/listas.rs` (2 606) es grande pero de un
    solo tema.
25. **La pantalla**: 23 archivos en `ui/`. `app.js` (2 342 líneas) tiene todavía casi todo lo de antes del paso 4.5:
    navegación, Hoy, correo, cuenta nueva, WhatsApp, Claude junto al chat, buscar, personas, contratos,
    configuración y propuestas. Lo nuevo de cada paso ya va aparte (claude.js, visor.js, stickers.js, listas.js,
    menu.js…).
26. **Qué partir, y cuándo**: lo lento no venía de que los archivos fueran grandes sino de cómo se pedían las fotos,
    de medir de más al pintar y de tres consultas; por eso en esta versión no se partió nada. Cuando se toquen, conviene
    sacar de `app.js` el correo (`correo.js`), WhatsApp (`whatsapp.js`) y Configuración (`configuracion.js`), y de
    `datos.rs` los chats y los correos a `datos/chats.rs` y `datos/correos.rs`, cada uno con sus pruebas. Hacerlo
    ahora tocaría los archivos que comparten las otras ramas de esta versión.
