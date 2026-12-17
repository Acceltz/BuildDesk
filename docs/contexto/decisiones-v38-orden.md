# Decisiones de la versión 3.8: orden de los documentos (agente C)

Sin número: se numeran al juntar. Ninguna cambia la base (sin migraciones).

1. **Lo viejo no se renumera: se le pone una nota.** Una revisión del 2026-12-17 encontró textos que hablaban de
   cosas que ya cambiaron. En `08-decisiones.md` se agregó al final de cada una una nota «(Ya no vale: …)» o
   «(Al día: …)»: n.º 132 y 151 (el envío lo prendió el usuario el 2026-12-16, en la 0.3.4; Claude, como
   asistente, nunca envía por su cuenta ni toca el interruptor; ninguna prueba envía), n.º 298 (ya no vale lo de
   «se descartó meter Claude Code completo»: la app lo usa oculto desde las n.º 401, 403 y la 0.3.7), n.º 299, 326
   y 334 (sin tope diario desde la n.º 397) y n.º 396 (los modelos se escogen desde la 0.3.7, n.º 446 y 462).
   Por qué: los números se citan en el código y en otros documentos; cambiar el texto viejo borraría la historia.
2. **Había dos «paso 4.5i».** «Restablecer o borrar» se queda como 4.5i y «Claude principal» pasa a 4.5j en el Léame
   y en CLAUDE.md. En el plan (fuera del repositorio), en `08-decisiones.md` y en los comentarios del código (unos 20 archivos)
   sigue diciendo 4.5i; el Léame lo advierte en la fila 4.5j. Por qué no se cambiaron los comentarios: están en
   archivos que otros agentes de esta versión tocan, y un cambio de solo comentarios no vale un choque al juntar.
3. **Un solo nombre para empezar de cero con Claude: «Archivar y empezar otra».** El panel del chat decía «Empezar
   otra conversación» y la sección Claude «Archivar y empezar otra», y hacen lo mismo (la de ahora queda en
   «Guardadas»). Se dejó el de la sección Claude porque dice que no se borra nada.
4. **`.claude/` fuera del repositorio** (`.gitignore`). En la carpeta del repositorio hay copias de trabajo de agentes
   viejos (`.claude/worktrees/agent-*`) que un `git add -A` subiría enteras. Antes de cambiarlo se miró que ningún
   archivo de `.claude/` estuviera ya en el repositorio: no había ninguno.
5. **whatsapp-rust sigue tomado de git** (n.º 398). Revisado el 2026-12-17: en crates.io la última de la familia es
   la 0.8.0 (no hay 0.8.1 ni 0.9) y en su repositorio la última etiqueta es la v0.8.0. No se cambió nada; se vuelve
   a crates.io cuando salga una versión con el arreglo del «error 400».
6. **«Atajos conocidos» en el Léame.** Una tabla con cada `shortcut:` del código: dónde está, qué límite tiene y
   cuándo arreglarlo. Ninguno se cambió. Cinco de las ocho filas son del conector viejo y se van juntas cuando el
   usuario quite «Claude PC» del celular, después del piloto.
7. **Preguntas a Claude en cola** (pedido del usuario: «no se pueden poner consultas de chats en cola, toca 1 a la
   vez»). Antes, mientras Claude contestaba, la caja de escribir se apagaba, y una pregunta a la misma conversación
   desde otro chat (los chats de una etiqueta comparten un Claude; el orquestador está en la sección Claude, la barra
   y los paneles) fallaba con «Claude todavía está contestando…».
   - **En BuildDesk** (`fijas::esperar_turno`): cada conversación fija (la principal o una etiqueta) tiene una fila con
     un cerrojo que deja pasar en el orden de llegada. La segunda pregunta espera, no falla. Conversaciones distintas
     siguen en paralelo. La conversación abierta, lo hablado y el bloque de contexto se leen cuando le toca el turno;
     el chat y la pantalla son los de esa pregunta, y así lo que conteste y lo que proponga (`pedido_en`,
     `TABLERO_DESDE_CHAT`) quedan con su chat.
   - **«Abrir en terminal»** con preguntas esperando dice «Hay preguntas esperando su turno en esta conversación;
     ábrala en la terminal cuando terminen», como ya decía con Claude contestando. «Desarchivar» o «Seguir» otra
     conversación tampoco se deja mientras haya fila.
   - **Con la terminal abierta por el usuario** no se hace nada nuevo (lo más sencillo): las preguntas del panel
     salen igual que antes de la 3.8. BuildDesk no sabe si la terminal sigue abierta.
   - **En la pantalla** (`ui/preguntas.js`, en el panel del chat, la sección Claude y la barra): la caja nunca se apaga;
     Enter con Claude contestando deja la pregunta «En cola (N)» debajo, en gris, con × para quitarla antes de que
     salga; al terminar una respuesta sale sola la siguiente. Un error queda en su burbuja y sigue la próxima. La cola
     vive en memoria: sigue al cambiar de chat o de sección. **Si se cierra BuildDesk, lo que estaba en cola no se
     pregunta**, y lo dice una línea debajo de la cola (guardarla sería una tabla nueva y una migración; no vale la
     pena para algo que se escribe en segundos). Lo guardado se vuelve a leer cuando ya no queda nada en cola.
   - La biblioteca `tokio` lleva ahora también su parte `sync` (el cerrojo justo); no es una librería nueva.
8. **Menú del clic derecho de un chat, con menos entradas y cada una diciendo qué hace** (pedido del usuario: «tienen
   texto confuso, pon menos botones o aclara qué hacen»). Quedan: Abrir; «Tipo de chat ›» (Trabajo, Personal, Sin
   decidir); «Etiquetas ›»; «Avisos ›»; «Archivos ›»; «Claude ›»; «Sacar a PDF de evidencia…» (solo trabajo) y «Borrar
   chat…». En los submenús, ✓ en lo actual y debajo, en gris, lo que hace cada opción (el campo `ayuda` del menú ahora
   se ve como una línea, no solo al pasar el ratón; así también en «Terminado» y «Archivar» de Hoy).
   - **Avisos ›**: «Avisarme de cada mensaje» (lo que antes era «Vigilar»: `wa_chats.vigilado`), «Como en
     Configuración» y «Silenciar»; nunca dos a la vez. No había avisos dobles: desde la 3.7 un chat vigilado solo avisa
     por `datos::avisos` (el nivel «trabajo» y «vigilados» lo cuentan). El botón «Vigilar» del encabezado del chat se
     quitó: el botón «Avisos y archivos ▾» abre los mismos «Avisos ›» y «Archivos ›» y dice «Cada mensaje ▾» o
     «Silenciado ▾» cuando no está como en Configuración. Configuración → Avisos usa los mismos nombres. La palabra
     «Vigilante» queda solo para Claude.
   - **Archivos ›**: «Bajar solos siempre», «Solo cuando los pida» y «Como en Configuración».
   - **Claude ›**: «Preguntarle a Claude por este chat» (antes «Claude de su etiqueta»: abre el Claude que ve el chat)
     y, si no es de trabajo, «Dejar que Claude lea este chat» o «Que Claude ya no lo lea».
   - **Sin decidir** solo se ofrece desde Personal (quita esa etiqueta), como antes; uno de trabajo pasa a Personal.
   - El menú se vuelve a acomodar dentro de la ventana cuando un submenú lo hace más alto.
9. **La barra lateral de Claude no aparece en Configuración** (el usuario: «solo quítalo de configuración, no es su
   pestaña para aparecer»). Igual que en la sección Claude: allí no ocupa columna, el botón «Claude» de arriba se
   oculta y Ctrl+J no hace nada. Lo guardado (abierta o cerrada) no cambia: al volver a otra sección sigue como
   estaba.
