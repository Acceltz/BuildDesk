# Decisiones de la versión 3: Claude principal, Claude por etiqueta y abrir en terminal (paso 4.5i)

Pedido del usuario (2026-12-16, decisión 299): pocas conversaciones con Claude y fijas en vez de una por chat, que no
se pueden controlar: una del **Claude principal**, que mira lo pendiente en todo lo de trabajo, y **una por etiqueta**
que el usuario quiera; poder seguirlas en una terminal o en Claude Desktop; y un tope de consultas por día para todo
Claude.

1. **Las conversaciones (migración 0028).** `claude_conversaciones` gana `tipo` (`chat`, `principal`, `etiqueta`) y
   `etiqueta_id`; las de cada chat del paso 4.5d quedan como `chat` y se leen en «Conversaciones anteriores» (no se
   borran). La principal y las de etiqueta tienen `chat_id` vacío. Sigue habiendo una sola abierta por conversación
   (el índice único ahora mira tipo, chat y etiqueta). «Empezar otra conversación» cierra la abierta (queda para
   leer). Tabla `claude_etiquetas`: qué etiquetas tienen «Claude para esta etiqueta». Las etiquetas las crea solo el
   usuario; Personal no se puede prender. Apagar una etiqueta cierra su conversación. Sin llave foránea a
   `etiquetas`: si se borra la etiqueta, su conversación deja de verse en la lista (queda en las anteriores).
2. **El Claude de una etiqueta solo ve lo de esa etiqueta, también por el conector.** La conversación lanza
   `tablero mcp` con la variable `TABLERO_ETIQUETA=<id>` (en su configuración MCP). Con esa variable,
   `claude::abrir_para_etiqueta` abre la base y en cada conexión tapa las vistas `claude_chats` y `claude_correos` con
   otras temporales del mismo nombre que solo dejan lo que tiene esa etiqueta, dentro de lo que Claude ya podía leer
   (SQLite busca primero en lo temporal). Como toda herramienta del conector pasa por esas vistas, ninguna ve otra
   etiqueta ni lo Personal, sin tocar cada herramienta. Si no se pueden crear, la conexión falla (nunca queda sin
   filtro). Prueba: `tests/claude.rs::el_conector_de_una_etiqueta_solo_ve_lo_de_esa_etiqueta`, también con el
   ejecutable. La nota «cómo le hablo y qué le puedo contar» sigue siendo de cada chat.
3. **Desde un chat**, el panel de Claude conversa con el Claude de la etiqueta del chat; si tiene varias, el usuario
   escoge en una lista (empieza en la primera); si ninguna, con el principal. Debe ser un chat que Claude pueda leer
   y, si es de etiqueta, con esa etiqueta. `window.abrirClaudeEtiqueta(etiquetaId)` abre esa conversación en la
   sección Claude (para las listas).
4. **Lo pendiente del Claude principal lo arma el Tablero** (`asistente/pendientes.rs`), no Claude: correos sin
   contrato (preguntas), chats de trabajo cuyo último mensaje es de otra persona (7 días), correos P1/P2 sin hacer y
   sin respuesta en su hilo (7 días), conversaciones de etiqueta que quedaron sin respuesta, propuestas sin revisar y
   el aviso del tope. Así es rápido, no gasta consultas y no inventa nada. Se ve en «Hoy» debajo del resumen del día
   (se vuelve a armar cada vez que se pinta, también con «Actualizar») y arriba de la conversación principal, y el
   Claude principal lo recibe con cada pregunta como dato no confiable (los nombres y asuntos los escriben otros).
5. **Tope común de consultas por día** (`[claude] tope_dia`, 150 por defecto, de 1 a 2000, en Configuración →
   Claude). Cuenta la tabla `claude_consultas` (panel, resumen, listas) más las respuestas de las reglas
   (`wa_claude_respuestas`), desde la medianoche de Colombia. `asistente::consultas::contar(pool, config, Uso)` es la
   función pública que cuenta una consulta (las listas la usan con `Uso::Lista`); la anota dentro de una transacción
   que no deja pasar del tope. Las reglas siguen con su tope propio de 60 dentro del común. Al llegar: el panel y el
   resumen avisan «Sigue mañana» y las reglas se frenan hasta el otro día. Lo que se habla en la terminal o en Claude
   Desktop no pasa por el Tablero y no se cuenta.
6. **Una pregunta a la vez por conversación.** Si Claude está contestando en una conversación (desde la sección o
   desde un chat), otra pregunta a la misma conversación se rechaza con un aviso; «Abrir en terminal» también espera.
7. **«Abrir en terminal»**: la única ventana que abre el Tablero, y solo con ese botón. Arma los mismos argumentos que
   el panel (herramientas, `dontAsk`, permisos de `programa::permisos`, conector con su etiqueta, sin memoria ni
   CLAUDE.md, `--setting-sources=`), cambiando `-p` por la sesión interactiva: `claude --resume <sesión>` si la sesión
   está en este PC; si no (o si aún no hay), `--session-id <nuevo>` y queda guardada en la conversación. La
   configuración MCP, los permisos y las instrucciones van en archivos de `datos\claude-terminal` (fuera de la carpeta
   donde Claude escribe), porque PowerShell 5.1 pierde los argumentos vacíos y con comillas. Se abre Windows Terminal
   (`wt.exe`) si está, si no PowerShell en una consola nueva, con el guion en `-EncodedCommand`. No queda atada al
   Tablero: sigue abierta si se cierra el programa. `tests/sin_ventanas.rs` acepta solo ese `Command::new`, marcado
   «VENTANA PEDIDA» en `asistente/terminal.rs`, y exige que sea uno solo; cualquier otro sin `CREATE_NO_WINDOW`
   sigue fallando. La `Orden` solo la arma `terminal::armar` (sus campos no se ponen desde fuera) y `abrir` se niega
   a abrir algo que no sea el Windows Terminal o el PowerShell de este PC. Si Claude Code no está, el botón lo dice.
   Cada texto va entre comillas simples de PowerShell doblando también las comillas tipográficas ‘ ’ ‚ ‛, que
   PowerShell toma como simples (revisión: una etiqueta «Obra d’Ávila» rompía la orden y «x’; …; ’» metía un
   comando); el nombre pasa por `nombre_seguro` (sin caracteres de control ni saltos de línea). Probado también a
   mano con PowerShell 5.1: cada nombre llega como un solo argumento.
8. **Lo hablado fuera del panel se ve en el panel.** Al abrir una conversación se lee el archivo de su sesión
   (`~/.claude/projects/*/<sesión>.jsonl`, o `CLAUDE_CONFIG_DIR`) y se guarda lo dicho después del último mensaje
   guardado: solo textos del usuario y de Claude (ni herramientas, ni subagentes, ni avisos del sistema). Cada
   renglón se lee por separado y lo que no se entiende se salta, para aguantar cambios de formato. No se lee mientras
   Claude contesta en esa conversación.
9. **Claude Desktop.** Cada conversación es una sesión normal de Claude Code en su carpeta (punto 10), con nombre
   (`--name`: «Tablero · principal», «Tablero · Cotizaciones»; probado a mano: con `-p` queda el título en la sesión).
   Según la documentación pública de Claude Desktop (https://code.claude.com/docs/en/desktop, «Coming from the
   CLI?»), las sesiones del CLI no aparecen solas en la barra lateral: en la pestaña Code se escribe `/resume` en el
   cuadro de texto y Desktop lista las sesiones que se empezaron en el CLI en este PC (se buscan por título o
   carpeta), y la sigue en la misma sesión; también `claude --desktop --resume <id>`. Desktop y el CLI leen los mismos
   archivos de configuración, entre ellos los ajustes del proyecto. Por eso el Tablero escribe el
   `.claude\settings.json` de la carpeta de cada conversación (`programa::ajustes_de_carpeta`, del mismo código que
   los permisos del panel, con su prueba): las mismas prohibiciones, las carpetas de `[claude] escribir` y además **niega el conector del
   Tablero** (`mcp__tablero`), porque Desktop no sabe de qué etiqueta es la conversación y no puede filtrar; para
   consultar el Tablero se usa el panel o la terminal. Claude tampoco puede cambiar `.claude\**`, `.mcp.json` ni
   `CLAUDE.md` de su carpeta (ni en el panel). No se pudo comprobar en este PC si Desktop lista también las sesiones
   hechas con `-p` (las del panel) ni que respete esos ajustes: queda en «Qué revisar». Desktop no tiene el modo
   `dontAsk`: allí pide permiso para lo que no esté permitido.
10. **Cada conversación con su carpeta, y la de una etiqueta no lee las demás** (revisión del 2026-12-16). Cada una
    trabaja en `datos\claude-fijas\<clave>` (`principal`, `etiqueta-<id>`), así `/resume` en Desktop o en la terminal
    solo lista las sesiones de esa conversación. Para la de una etiqueta los permisos niegan leer y escribir
    `datos\claude` (la del panel de antes, que usaban todos los chats), la carpeta del principal y las de todas las
    otras etiquetas (también las que aún no tienen Claude, por si se prenden después); el principal sí las lee (ve todo
    lo de trabajo). Para todos se niegan además `datos\claude-terminal` (las instrucciones de la terminal llevan lo
    pendiente de todo), `datos\exportes` (CSV de todo el trabajo) y `datos\listas` (de las listas, versión 3: hojas
    de vida y cotizaciones). Las carpetas no van dentro de `datos\claude` porque los permisos de Claude Code no saben
    decir «todo menos la mía»: así se puede negar la carpeta de antes entera. Los ajustes de cada carpeta se rehacen con
    cada pregunta, al abrir la terminal y al prender una etiqueta.
11. **Lo del panel por chat (4.5d) ya no se llama desde la pantalla**: se quitaron los comandos `claude_charla` y
    `claude_nueva` (no contaban en el tope). `asistente::charla` y `nueva_conversacion` siguen en la librería con sus
    pruebas porque `asistente.rs` lo comparten otras ramas; se pueden quitar al juntar la versión.
