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
