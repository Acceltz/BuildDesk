# Decisiones de la versión 0.4.0, Hoy y Contratos

Se juntan en `08-decisiones.md` al cerrar la versión (con su número). Rama `v040-hoy`; sin migración.

1. **Solo el diseño del prototipo, nunca sus datos.** De Hoy se tomaron la tabla de pendientes (`dtable`: filtros
   arriba con su número, «Buscar en la tabla», chips de lo que filtra con «Limpiar», la raya roja o naranja a la
   izquierda de la fila y los colores de «Restan») y de Contratos el registro y la ficha al lado (el «drawer»). Ninguna
   empresa, NIT, persona, contrato, correo ni carpeta del prototipo entró al código.
2. **Hoy tiene dos pestañas arriba: Pendientes y Gerencia** (en construcción). Dentro de Pendientes van tres píldoras,
   como en el prototipo: Pendientes, Avisos a obra (en construcción) y **Por revisar**. Por revisar sigue siendo la
   vista de siempre («preguntas»), de la sección Hoy, así que `ir("preguntas")`, la paleta, la esquina y los avisos
   siguen llevando ahí; solo su pestaña de arriba no se ve (hoy.css) y, mientras está abierta, queda marcada la de
   Pendientes. El número de Por revisar va en su píldora (el mismo del menú). Las píldoras van debajo de las pestañas,
   fuera de lo que se desplaza, para que no se pierdan al bajar.
3. **Qué entra en la tabla:** los correos que piden algo (P1, P2) o tienen plazo, los chats de trabajo que esperan
   respuesta, las propuestas de Claude y lo pendiente según el Claude principal que no esté ya (chats que esperan desde
   hace más de dos días, correos más viejos, conversaciones de una etiqueta que quedaron a medias). Antes eso último
   era una tarjeta aparte debajo del resumen; ahora son filas («Claude principal») y la tarjeta se quitó para no
   repetir.
4. **Los borradores de respuesta de Claude son una fila cada uno** (con «Copiar», que copia y lo da por usado, como
   antes); las demás propuestas (contrato, prioridad, etiqueta, de quién es) van **juntas en una sola fila** («N
   propuestas de Claude por revisar») que abre Claude › Propuestas: pueden ser muchas y taparían lo demás. «Enviar» un
   borrador sigue en Propuestas y en el chat (pide confirmación), no en la tabla.
5. **«Restan» en días hábiles**, sin sábados, domingos ni festivos de Colombia, contados en Rust con el calendario del
   núcleo (`nucleo::dias_habiles`) por el comando nuevo `hoy_tabla` (lo mismo de `hoy` más los días hábiles de cada
   plazo). Usa los festivos guardados en la base y, si falta el año, los que dice la ley. Un plazo que cae en sábado,
   domingo o festivo tiene «0 d hábiles» (no «hoy»). Lo que no tiene plazo dice «—»: no se inventa un plazo.
6. **Filtros de arriba:** Todo, Vencido y hoy, Esta semana (siempre) y Urgentes, Piden algo, Correo, WhatsApp,
   Propuestas de Claude y Claude principal solo si tienen algo. «Esta semana» son los plazos (los que vencen en 7 días
   o ya vencieron). La columna Responsable solo sale si hay «Mi equipo» o algún correo con responsable. Sin casillas
   de selección: no hay acciones para varios a la vez que pedir.
7. **El filtro Contrato de arriba** deja solo las filas de ese contrato y lo dice con un chip; las propuestas y lo del
   Claude principal no dicen de qué contrato son, así que no salen con un contrato escogido (como en la base).
8. **Nada de lo que Hoy mostraba se perdió:** el aviso para empezar, el de cuentas con error, los de números y espacio,
   los números de arriba (ahora la línea del prototipo; cada número filtra la tabla o lleva a Por revisar o a
   Propuestas), la lista (ahora la tabla), los plazos (ahora en la tabla, con «Vencido y hoy» y «Esta semana»), el
   Resumen del día con «Actualizar», Mi equipo y Estado. Orden: avisos, números, tabla, Resumen del día y, abajo, Mi
   equipo y Estado (la tabla es lo que se usa primero; en el prototipo también va primero).
9. **Cada fila abre lo suyo:** el correo al lado (como antes), el chat en WhatsApp, Claude › Propuestas o la
   conversación de la etiqueta. «Hecho» y «Ya está» quedan como botón con ✓ en la fila, para que la tabla quepa a
   1100 px; en ventanas angostas la columna Tipo se esconde (ya lo dicen los filtros).
10. **Contratos tiene Registro** y, en construcción, Consultas, Materiales, Cambios y NP, Comités y Entregables a la
    entidad. El registro es una sola tabla (no hay proyecto u obra con qué agrupar) con las columnas del prototipo que
    BuildDesk sabe llenar: Contrato, Lado, Empresa (solo si alguno la tiene), Estado y Cuentas de correo (las que
    tienen ese contrato por defecto). Cliente, Valor, Plazo y Carpeta no se muestran: no están en la base. Comando
    nuevo `registro_contratos`.
11. **La ficha del contrato** (clic en la fila o «Abrir») va en el panel de la derecha de siempre: lado, estado y
    empresa, cuántos correos por atender, correos, chats y reglas; «Ver su correo», «Ver solo este contrato» y
    «Continuar en Claude»; lo pendiente de ese contrato (lo mismo que en Hoy); sus cuentas de correo, y sus reglas de
    contrato, que se pueden quitar o agregar ahí mismo con los mismos comandos de Sistema → Reglas de contrato.
12. **Agregar un contrato sigue igual** (mismo comando y mismo formulario, ahora debajo del registro, o solo si no hay
    ninguno), así «Crear › Contrato» sigue llevando al campo Código. Editar un contrato no existía y no se agregó.
13. **hoy.js y contratos.js van antes de app.js**, como marco.js: solo declaran; las pestañas nuevas se registran con
    `agregarPestana` cuando app.js ya puso `vistas`. Se sacaron de app.js `verHoy`, `yaEsta`, `hechoRapido` y
    `verContratos`. Una prueba (`tests/pantalla.rs`) revisa el orden, las pestañas y que lo de otras personas se
    escape.
