# Decisiones de la versión 0.4.0, base (el marco de la pantalla)

Se juntan en `08-decisiones.md` al cerrar la versión (con su número). Rama `v040-base`; sin migración.

1. **Solo el diseño del prototipo, nunca sus datos.** Del prototipo del usuario se tomaron los colores, la letra, las
   tarjetas, los botones en píldora, las pestañas subrayadas y en píldora, la paleta, la tabla de datos y la estrella
   del Claude de la esquina (dibujada aparte, no es el logo de Anthropic). Ninguna empresa, NIT, persona, contrato,
   correo ni carpeta de ejemplo entró al código. El modo oscuro de Windows sigue (colores propios para él).
2. **El marco va en un archivo propio, `ui/marco.js`, cargado antes de `app.js`.** Solo declara; `app.js` llama a
   `construirMarco()` donde antes armaba el menú. Así las vistas de siempre no cambian y los dos agentes que rehacen
   las vistas no pisan el marco.
3. **Cada pestaña interna es una vista de las de antes.** `estado.vista` sigue siendo la pestaña («listas»,
   «preguntas», «propuestas»…), así que todo lo que ya preguntaba por la vista sigue andando, y los enlaces de los
   avisos y menús (`ir("listas")`, `ir("configuracion")`…) llevan a su sección y su pestaña sin tocarlos. Los nombres
   nuevos o cortos («sistema», «personas», «chats»…) van en `ALIAS_VISTA`; una vista desconocida abre Hoy.
4. **Las secciones, en este orden:** Hoy (Pendientes, Por revisar), Correo, WhatsApp (Chats, Listas, Personas),
   Contratos, Claude (Conversaciones, Propuestas de Claude), Obra, Financiero, Jurídico y pólizas, Comunidad,
   Licitaciones, Talento humano, Administración y Sistema. Las siete del medio dicen «En construcción: esta sección
   llega en una versión próxima» con los nombres de pestaña del prototipo. Al volver a una sección se abre la última
   pestaña que se usó en ella.
5. **Buscar sale del menú** y se abre desde la paleta («Buscar «…» en todos los correos y chats»), con la misma vista
   de antes. `ir("buscar")` sigue andando.
6. **Atajos:** Ctrl+1…5 son las secciones que ya funcionan (Hoy, Correo, WhatsApp, Contratos, Claude); las «En
   construcción» no tienen. Ctrl+, abre Sistema, Ctrl+K (y «/») la paleta, Esc la cierra. La ayuda de atajos se arma
   con la misma lista.
7. **Filtro «Contrato» de arriba:** con los contratos de verdad, sin guardarse entre una vez y otra (al abrir siempre
   «Todos»). Por ahora filtran Hoy (la lista y sus números, menos «Sin contrato» y «Propuestas», que no son de un
   contrato), Correo (usa el filtro de contrato que ya tenía) y Contratos. En las demás, una franja arriba dice que esa
   pestaña todavía muestra todo, con «Ver todos los contratos». Lo demás se conecta en las vistas nuevas
   (`vistasConContrato`).
8. **«Crear» solo trae lo que ya existe:** contrato, lista y etiqueta. Nada nuevo.
9. **«Continuar en Claude»** abre la sección Claude con el orquestador. En ventanas angostas o con la barra lateral
   abierta queda solo «Claude».
10. **La paleta (Ctrl K):** recientes, ir a una sección o pestaña (también las de Sistema), ver solo un contrato,
    buscar, hacer (crear) y «Preguntarle a Claude: …», que entra en la misma cola de preguntas del orquestador (si
    Claude está apagado, lo dice y lleva a prenderlo). Si se escribe empezando con «?», solo ofrece preguntarle a
    Claude. Busca sin importar tildes ni mayúsculas.
11. **El Claude de la esquina nunca llama a Claude ni gasta consultas.** Arma su mensaje con lo que ya hay, en este
    orden: (1) tarjetas de permiso del orquestador («Espero su permiso…», botón a la tarjeta); (2) correos sin
    contrato, con los contratos que Claude propuso (o todos si son tres o menos), «Ninguno» y «Otro…», usando el mismo
    comando de Por revisar, sin «aprender» el remitente; (3) mensajes «¿Salió?» de la cola de envío, con «Sí salió» y
    «No salió» (los mismos de Sistema → Envío); (4) si no hay nada de eso, el resumen de Hoy con los mismos datos de
    Hoy. El número de abajo suma (1), (2) y (3). Saluda según la hora, sin nombre de persona.
12. **La esquina se pone al día en los mismos momentos que los contadores** (los datos nuevos, el reloj de un minuto,
    al cambiar el contador de Por revisar y al pintar las tarjetas de permiso), con una espera de 0,3 s para no
    repetir. No se agregó ningún reloj por segundo. El mensaje se escribe letra a letra solo cuando cambia, y de una
    vez con «Reducir movimiento».
13. **Texto de otras personas siempre escapado** en la esquina (con `textContent`, y `esc()` en los botones) y en la
    paleta. Una prueba (`tests/pantalla.rs`) lo revisa, junto con que la esquina no use comandos de Claude.
14. **Pedido del usuario: el menú de la izquierda no se desplaza.** Ocupa toda la altura de la ventana y no se mueve;
    al bajar en una vista larga solo se mueve el contenido de la derecha (la barra de arriba y el título tampoco).
    Abajo quedan siempre a la vista los estados (Vigilante, Correo, WhatsApp, Envío), Sistema y el Claude de la
    esquina; si la ventana es baja y no caben las secciones, solo esa lista se desplaza, en medio, y la sección abierta
    se asoma sola. A 1440×900 todo cabe sin desplazarse; a 1100×700 solo se desplaza la lista. Por eso Sistema pasó
    al pie, junto a los estados.
15. **Ventanas angostas:** a 1100 px de ancho caben el filtro, el buscador, «Crear», «Claude» y los botones sin
    salirse (se acortan los rótulos); por debajo de 1000 px el menú se pliega a iconos y la esquina queda solo con la
    estrella (se toca y abre la paleta).
16. **Barra lateral de Claude:** su título dice ahora «Sección › Pestaña» (`tituloActual()`), para que Claude sepa en
    qué pestaña está el usuario.
17. **Lo que no se hizo en la base** (queda para las vistas nuevas): el filtro de contrato en WhatsApp, Claude y las
    listas; rehacer por dentro Hoy, Contratos, Correo, Sistema y WhatsApp con las tablas del prototipo (las clases ya
    están en `app.css`: `.dt-views`, `.dt-bar`, `.dtw`, `.chipf`, `.st`, `.kline`, `.side`).
