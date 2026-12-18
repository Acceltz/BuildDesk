# BuildDesk (Rust)

**BuildDesk** (antes «Tablero de obras»; nombre nuevo desde la versión 3.2, decisión 388): app de control de obras, etapa temporal y local: por ahora solo **correo** y **WhatsApp**, con todo
guardado en `datos\` junto al programa (`programa\datos`, ver `instalar.cmd`). Antes de trabajar, leer `docs/contexto/00-LEEME-PRIMERO.md`
(objetivo, carpeta de datos, orden de los pasos y estado) y `docs/contexto/08-decisiones.md`.

El plan completo y las notas de este PC están fuera del repositorio (ver `CLAUDE.local.md`, que no se sube).

Nombre: todo lo que ve el usuario dice **BuildDesk** (ventana, textos, avisos, `BuildDesk.exe` la app y
`builddesk-consola.exe` la consola y el conector, la copia `.builddesk`); una prueba (`apps/escritorio/tests/nombre.rs`) falla
si vuelve «Tablero» a `ui/`. Por dentro siguen los nombres de siempre: paquetes `tablero` y `escritorio`, módulos,
`TABLERO_DATOS`, `tablero.db`, la carpeta `datos`, el `identifier` de Tauri (`local.tablero.obras`) y la carpeta del
repositorio («Tablero»). En los documentos, «el Tablero» de antes es el mismo programa.

## Reglas para Claude Code (del plan; no se negocian)

- Las pruebas usan siempre `TABLERO_DATOS` en una carpeta temporal; nunca la carpeta real ni cuentas reales.
- Ningún correo, chat, contraseña ni token real en el repositorio, en las pruebas ni en los registros (los
  registros muestran la cuenta, nunca la clave ni el texto del mensaje).
- La base y las claves no salen del PC: no hay sincronización ni copia a la nube en esta etapa.
- Cambios de base solo con una migración nueva y su prueba.
- Nada se envía sin el interruptor: todo envío pasa por `apps/tablero/src/envio.rs` (paso 4.3d), que no deja salir
  nada con `[envio] prendido = false` (así viene). El usuario lo prendió en su configuración el 2026-12-16 (0.3.4):
  Claude, como asistente, nunca envía por su cuenta ni toca el interruptor, y ninguna prueba envía de verdad:
  SMTP e IMAP de mentira en 127.0.0.1 (`crates/correo/tests/comun/`) y wiremock para Microsoft.
- Nada del cliente en el código: cuentas, contratos y reglas van en `config.toml` y en la base.

Cómo se cumple la primera regla: el ejecutable se prueba con `TABLERO_DATOS` puesto en el proceso hijo
(`apps/tablero/tests/`); las pruebas internas reciben la carpeta temporal con `Carpeta::en(tmp.path())`.
La carpeta temporal de cada prueba sale siempre de `::pruebas::carpeta()` (paquete `crates/pruebas`, versión 3.1),
nunca de `tempfile::tempdir()`: en Windows `tempfile` dejaba miles de carpetas `.tmp*` con copias de la base; la de
`pruebas` se borra al terminar aunque algo la tenga abierta. Una prueba de `crates/pruebas` falla si vuelve
`tempfile::tempdir` o `tempfile::TempDir`. El programa nunca usa la carpeta temporal de Windows: al arrancar cambia
`TMP` y `TEMP` de su proceso a `datos\temporal` (`Carpeta::usar_temporal_propia`).
Ninguna prueba llama a `Carpeta::ubicar()` ni `Carpeta::preparar()` (leen la carpeta real si falta la variable).
Las cuentas de correo de las pruebas son servidores de mentira en este PC (`crates/correo/tests/comun/`:
IMAP en 127.0.0.1 y wiremock para Microsoft) con correos inventados en `crates/correo/tests/correos/`
(dominios `.example`). La conexión sin cifrar solo se permite hacia 127.0.0.1/localhost.

## Forma de trabajar

- Responder siempre en español sencillo; el usuario no es programador.
- Una versión a la vez (decisión 153): cada versión junta varios pasos del plan, hechos por agentes en paralelo,
  cada uno en su copia (`git worktree`) y su parte del código; se juntan, se revisan y se instalan una sola vez.
  Al terminar cada versión, parar y mostrar qué quedó, «Qué revisar» y lo pendiente.
- Cada decisión se anota en `docs/contexto/08-decisiones.md`; cada librería nueva y su licencia en
  `docs/contexto/09-licencias.md`.
- Nada se da por terminado si falla algo de esto:
  `cargo build --workspace --all-targets`, `cargo test --workspace`,
  `cargo clippy --workspace --all-targets -- -D warnings` y `cargo fmt --all -- --check`.
- Migraciones en `crates/nucleo/migraciones/NNNN_nombre.sql`, numeradas; una que ya corrió no se edita nunca.
- Esquema apto para PostgreSQL: id UUID en texto, fechas ISO 8601 en texto, `organizacion_id` en todas las tablas.
- Repositorio git (paso 4.4a; se sube a internet desde el 2026-12-15, decisión 161): solo código y documentos.
  Antes de cada subida se revisa que no entre nada rastreable al PC o al usuario (rutas, cuentas de Windows,
  nombres, correos, números, claves); nunca `programa\`, `config.toml` ni `CLAUDE.local.md`.

## Estructura

```
crates/pruebas    solo para las pruebas: `::pruebas::carpeta()`, la carpeta temporal que se borra al terminar (3.1)
crates/nucleo     carpeta de datos (y `datos\temporal`, 3.1), config.toml, claves (DPAPI), base SQLite y migraciones, respaldos, días hábiles, registro
                  etiquetas (y sus reglas), busqueda (FTS5) y personas (paso 4.3b: fichas que juntan correos y
                  números, mi equipo, unión sola por el celular de la firma)
crates/correo     paso 2: lectura IMAP (Gmail, hosting) y Microsoft Graph, MIME, clasificación, guardado sin duplicados;
                  pendientes (paso 4.3c: contrato por remitente que aprende, correos hechos); envio (paso 4.3d:
                  armar el correo, SMTP con lettre, Graph sendMail, copia en Enviados por IMAP)
crates/whatsapp   paso 3: trait Canal; chats.rs (marcas); sincronizar.rs
                  (guarda todos los chats; archivos solos en los de trabajo, «a pedido» en los demás);
                  paso 4.2: motor.rs (motor propio con whatsapp-rust, un motor por número, buzón como Canal;
                  motor/historial.rs el año de historial de 4.6b; motor/salida.rs stickers, editar, borrar y
                  reaccionar de 4.6e; versión 3.3: motor/nombres.rs la agenda y motor/fotos.rs las fotos de perfil) y cuentas.rs (los números);
                  contactos.rs (3.3: el nombre de cada chat de persona, por número propio); juntar.rs (sin repetir lo que llega por caminos
                  distintos); paso 4.6d:
                  celular.rs (trait Celular: la carpeta copiada a mano), cable.rs (el celular por cable, ADB con
                  rsadb dentro del programa), cifrado.rs y copia.rs (abrir la copia crypt15 y traer sus chats)
apps/tablero      ejecutable de consola builddesk-consola.exe (servicio, estado, contrato, correo, whatsapp, regla, preguntas, mcp, exportar) y
                  librería compartida con la app: servicio (correo + WhatsApp + respaldos), sesion (abrir la carpeta),
                  claude (paso 4.3a: el conector MCP para Claude), propuestas (lo que Claude propone), exportar
                  (paso 4.3c: lo de trabajo a CSV con sus archivos, en datos\exportes), envio (paso 4.3d: el
                  interruptor, enviar WhatsApp y correo, respuestas automáticas; envio/acciones.rs stickers,
                  editar, borrar y reaccionar), stickers (4.6e) y asistente (paso 4.4: las reglas con que Claude
                  responde solo; 4.5j: fijas.rs el Claude principal y uno por etiqueta, consultas.rs la cuenta de
                  consultas del día (sin tope desde la 3.4), pendientes.rs, terminal.rs «Abrir en terminal»; listas.rs
                  el Claude de las listas, 4.7d; versión 3.4: vigilante.rs el Vigilante de Claude; versión 3.5:
                  carpetas.rs las carpetas de referencia de cada etiqueta; versión 3.7: agentes.rs los agentes del
                  orquestador y clasificar.rs «Que Claude proponga» en Por clasificar);
                  versión 3.1: copia.rs (la copia completa: exportar todo a un .builddesk y cargarlo; antes .tablero) y
                  servicio/cuentas.rs (borrar una cuenta o un número con el servicio andando, sin reiniciar);
                  versión 3.8: listas.rs (lo de las listas que usan la pantalla y el conector), envio/cola.rs (el
                  envío poco a poco de las listas, paso 4.7e), documentos.rs (el lector de documentos del visor,
                  traído de la app) y claude/archivos.rs (Claude lee los archivos de los chats);
                  versión 3.9: acciones.rs y claude/acciones.rs (lo que el orquestador le pide al usuario: tarjetas
                  pendientes) y asistente/errores.rs (los errores de Claude en palabras simples)
apps/escritorio   la app (Tauri 2, BuildDesk.exe): corre el servicio mientras está abierta; ui/ es la pantalla
                  (HTML/CSS/JS sin npm); src/datos.rs lo que pide la pantalla (probado), con un archivo por tema en
                  src/datos/ (cable, celular, claude, listas, stickers, historial…) y sus comandos en
                  src/comandos_<tema>.rs; src/main.rs la ventana; src/avisos.rs el aviso de Windows (desde la 3.7,
                  src/avisar.rs decide cuándo sale: lo nuevo de otra persona); versión 3.1: ui/botones.js (botones de tamaño fijo y confirmar), ui/menu.js (menú del
                  clic derecho), ui/copia.js con src/datos/copia.rs y src/comandos_copia.rs (copia completa)
                  versión 3.3: ui/cada_chat.js con src/datos/cada_chat.rs (foto de cada chat, «Claude puede leer este chat»)
                  versión 3.4: ui/vigilante.js (el Vigilante en la barra de abajo, en Configuración → Claude y en las etiquetas)
                  versión 3.5: subetiquetas (Configuración → Etiquetas en app.js) y carpetas de referencia (claude.js)
                  versión 3.7: ui/orquestador.js (la sección Claude y el modelo de cada uso), ui/barra.js (la barra
                  lateral) y ui/clasificar.js (Por clasificar), con src/datos/orquestador.rs y src/comandos_orquestador.rs;
                  ui/avisos.js y ui/correo_html.js con src/datos/archivos.rs, avisos.rs, correo_html.rs y
                  src/comandos_avisos.rs (archivos por chat, avisos de Windows, correo con formato); el grupo y la
                  etiqueta de cada aviso, para quitarlo al borrar, en apps/tablero/src/avisos.rs
                  versión 3.8: ui/preguntas.js (las preguntas a Claude en cola, en el panel, la sección Claude y la barra)
                  y ui/cola.js con src/datos/cola.rs y src/comandos_cola.rs (Configuración → Envío, «Envío poco a
                  poco»; la lista muestra cómo va cada fila con `cola_filas_lista`)
                  versión 3.9: ui/acciones.js con src/datos/acciones.rs y src/comandos_acciones.rs (las tarjetas de las
                  acciones del orquestador y «Hecho por Claude» con «Deshacer»)
                  versión 0.4.0: ui/marco.js (el marco de la pantalla: menú por secciones, pestañas, barra de arriba,
                  paleta Ctrl K, filtro «Contrato» y el Claude de la esquina; ver «La pantalla» abajo)
                  ui/hoy.js, ui/contratos.js y ui/hoy.css con src/datos/hoy.rs, registro.rs y src/comandos_hoy.rs;
                  ui/correo.js y ui/correo.css con src/datos/bandeja.rs (Correo), ui/sistema.js con src/datos/auditoria.rs
                  (Sistema en pestañas y Auditoría) y ui/whatsapp_vista.js (Chats con el filtro «Contrato»)
```

## La pantalla (versión 0.4.0)

El aspecto es el del prototipo del usuario (solo el diseño: nunca sus datos de ejemplo). `ui/marco.js` va antes de
`app.js` y solo declara; `app.js` llama a `construirMarco()`. Lo que hay que saber para tocar la pantalla:

- **Secciones y pestañas** (`SECCIONES` en marco.js): Hoy (Pendientes, Gerencia), Correo, WhatsApp (Chats, Listas,
  Personas), Contratos, Claude (Conversaciones, Propuestas de Claude), siete «En construcción» y Sistema (la
  Configuración). Cada pestaña es una vista de `vistas` y `estado.vista` es la pestaña (`"listas"`, `"preguntas"`…),
  así que `ir("listas")` abre WhatsApp › Listas. Una pestaña nueva: `agregarPestana(seccion, vista, nombre, fn)`.
  Nombres de antes o cortos van en `ALIAS_VISTA`. Una prueba (`tests/pantalla.rs`) falla si un `ir("…")` o un
  `data-ir` lleva a una vista que no existe.
- **Pestañas dentro de una vista** (en píldora): `pildoras(caja, opciones, actual, alCambiar)`.
- **Filtro «Contrato»** de arriba: `contratoFiltro()` ("" = todos); al cambiar se dispara `contrato-cambio` en
  `document` y se vuelve a pintar la vista si está en `vistasConContrato` (hoy: Hoy, Correo, Contratos y WhatsApp › Chats).
- **Hoy y Contratos** (`ui/hoy.js`, `ui/contratos.js`, `ui/hoy.css`; van entre marco.js y app.js): Hoy es una tabla
  de pendientes (correos P1/P2 o con plazo, chats que esperan, propuestas y lo del Claude principal) con filtros,
  búsqueda y «Restan» en días hábiles con festivos (comando `hoy_tabla`, `src/datos/hoy.rs`); Por revisar y Avisos a
  obra son píldoras de Pendientes (su pestaña de arriba está escondida). Contratos › Registro sale de
  `registro_contratos` (`src/datos/registro.rs`) y cada fila abre la ficha en el panel de la derecha (`cajon`).
- **El Claude de la esquina** (`mensajeEsquina`): arma su mensaje con lo que ya hay (permisos pendientes, Por revisar,
  «¿Salió?», o lo de Hoy con las mismas filas de su tabla, `filasHoy`) y nunca llama a Claude; `programarEsquina()` la
  pone al día a lo sumo cada 30 s, y `programarEsquina(true)` enseguida (clic en la esquina, algo contestado; n.º
  657). El texto de otras personas va con `textContent` o `esc()`.
- **Un plazo se escribe con `restanPlazo(habiles, vence)`** (marco.js) en Hoy, Correo y la ficha del contrato (n.º 658).
- **El menú no se desplaza** (pedido del usuario): solo `.nav-lista` (las secciones) se desplaza si la ventana es baja;
  el pie (estados y Sistema) y la esquina quedan siempre a la vista.
- **Correo** (`ui/correo.js`, comando `bandeja`): vistas de arriba, niveles P1-P4 con casillas y cuentas por contrato;
  su «Contrato» es el mismo filtro de arriba (`ponerContrato`). **Sistema** (`ui/sistema.js`) son pestañas que juntan
  las partes de antes (`estado.conf`; `ir("configuracion")` abre la pestaña de esa parte) y Auditoría (comando `auditoria`).
  Los textos (también los de Rust) dicen «Sistema › Pestaña», nunca «Configuración → …» (n.º 651).
- Clases del prototipo en `app.css`: `.card`, `.btn` (`.primary`, `.naranja`, `.sm`, `.fantasma`), `.pill`/`.st`
  (`.bad`, `.warn`, `.ok`, `.none`), `.info`, `.nota`, `.subtabs`, `.pildoras`, `.dt-views`, `.dt-bar`, `.dtw`,
  `.chipf`, `.kline`, `.side.OBRA`/`.side.INT`, `.construccion`. «Reducir movimiento» de Windows apaga las animaciones.

## La app (paso 4)

Instalar: `instalar.cmd` (compila y copia los dos ejecutables a `programa\`; la app debe estar cerrada).
Compilar solo: `cargo build -p escritorio --release`. Para probarla sin tocar la carpeta real: poner `TABLERO_DATOS`
en una carpeta temporal con datos inventados y abrir `target\debug\BuildDesk.exe`; con
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333` se puede manejar la ventana por CDP
(capturas y JavaScript). Si la app del usuario está abierta, poner también `WEBVIEW2_USER_DATA_FOLDER` en una
carpeta temporal y cerrar la de prueba por número de proceso, nunca por nombre. Cada comando de la pantalla es
una función de `src/datos.rs` con su prueba.

## Cambiar el canal de WhatsApp

WhatsApp llega por el motor propio (`motor.rs`, `[whatsapp] motor = true`), que es un `impl Canal` (`motor::Buzon`).
Desde la versión 3.5 la familia whatsapp-rust se toma de git en un commit fijo (`[patch.crates-io]` del `Cargo.toml`,
decisión 398: arregla el «error 400» al enviar a grupos); se vuelve a crates.io con la 0.8.1 o la 0.9 (revisado el
2026-12-17: en crates.io la última sigue siendo la 0.8.0).
Para otro canal: escribir otro `impl Canal` (chats, mensajes desde una fecha, archivo de un mensaje). `chats.rs`,
`sincronizar.rs`, la base y los comandos no cambian; las pruebas de `tests/sincronizar.rs` usan un canal en memoria.
El conector viejo (whatsapp-mcp) ya no existe (paso 4.5h): lo que trajo a la base se queda (`wa_mensajes.origen`), y
su código se borró en la versión 0.3.9; un `config.toml` viejo con `carpeta_conector` abre igual (la línea se ignora).
Falta solo que el usuario quite «Claude PC» del celular. El motor: presencia
manual; solo envía por `motor::enviar`, que se llama desde `tablero::envio`. Sus sesiones (`datos\whatsapp\motor\*.db`) guardan llaves: nunca a pruebas ni al
repositorio. Para probar la ventana con el motor, solo mirar el QR; nunca vincular un número real en una prueba.

## Claude (paso 4.3a)

`builddesk-consola.exe mcp` es el conector MCP (en Claude se llama «builddesk») (JSON-RPC por entrada y salida estándar; en la salida solo va JSON, nunca
registros ni `println!`). Los correos y chats solo los lee por las vistas `claude_correos` y `claude_chats` (lo de
trabajo) y solo escribe en `propuestas` y, el del orquestador (`desplegar_agente`, versión 3.7), en `claude_agentes`;
desde la 3.8 también en `listas`/`lista_filas` (el orquestador arma listas; el agente de una lista escribe sus mensajes
y respuestas), en `claude_archivos` (lo que Claude leyó de un archivo y su resumen) y en la marca de «Bajar» de un
archivo que no está en el PC; todo apagado si `[claude] leer = false`. Una herramienta nueva debe pasar por esas vistas y su
prueba va en `apps/tablero/tests/claude.rs`.

Paso 4.4 y 4.5d (`apps/tablero/src/asistente.rs`, `asistente/programa.rs`): las **reglas** y las **listas** (4.7d)
corren `claude -p` sin ninguna herramienta ni configuración (`--tools ""`, `--setting-sources ""`). Desde el 4.5j (en el plan
y en 08-decisiones, 4.5i) ya no hay una conversación por chat: hay la del **Claude principal** y una por cada **etiqueta** con Claude
(`asistente/fijas.rs`); la de una etiqueta lanza el conector con `TABLERO_ETIQUETA`, que tapa las vistas para que solo
vea lo de esa etiqueta (`claude::abrir_para_etiqueta`). Toda consulta del Tablero a Claude se cuenta (solo para mostrar,
sin tope desde la versión 3.4: `asistente::consultas::contar`). Desde la 3.4 cada mensaje de esas conversaciones sabe
desde qué chat se preguntó (`claude_mensajes.chat_id`): el panel de un chat muestra solo lo suyo y la sección Claude
todo; el conector anota ese chat (`TABLERO_DESDE_CHAT`) en lo que Claude propone (`propuestas.pedido_en`).
Versión 3.5: una etiqueta puede tener **subetiquetas** de un nivel (`etiquetas.madre_id`, migración 0030); cada
subetiqueta tiene su propio Claude, que solo ve lo suyo y se prende con el de su madre; el de la madre es el
coordinador (ve la madre y sus subetiquetas; `TABLERO_ETIQUETA` con una madre abre las dos). Cada etiqueta puede tener
**carpetas de referencia** (`asistente/carpetas.rs`), que van en sus instrucciones. Versión 3.6 (n.º 416): «Usar en
Claude Desktop» en cada etiqueta muestra el bloque para registrar a mano un conector con `TABLERO_ETIQUETA`
(`claude::conectores_de_etiquetas`); BuildDesk no escribe la configuración de Claude Desktop ni de Claude Code. Si la
etiqueta ya no existe, el conector no ve nada y lo dice (`Contexto::etiqueta`).
Estas conversaciones (las que maneja el usuario: panel del chat, sección Claude, «Abrir en terminal») tienen **control
total de archivos menos la carpeta del programa** (decisión 403): Read, Glob, Grep, WebSearch, WebFetch, Write, Edit
y el conector en cualquier carpeta del PC, sin consola (Bash, PowerShell negados), con `dontAsk` y los permisos de
`programa::permisos_fija`. Se niega toda la carpeta del programa con `datos` (base, claves, WhatsApp, respaldos,
config.toml…) salvo la carpeta propia de cada una (`datos\claude-fijas\<conversación>`), y fuera solo la copia externa
de respaldos y `~\.claude`. Desde la 3.7 (n.º 466) el repositorio entero (código,
`.git`, `local`, `.worktrees`, `.claude`…) se lee pero no se escribe, en todas las conversaciones. Desde la 3.6
(n.º 405) «sin consola» tampoco tiene puerta de atrás: Write/Edit negados en `~\.claude.json`, `CLAUDE_CONFIG_DIR`,
las carpetas de Inicio de Windows, todo `CLAUDE.md`, `CLAUDE.local.md`, `.mcp.json`, `.claude\` y los perfiles de
PowerShell (`programa::de_claude_y_de_windows`). Solo el usuario les da órdenes (`SOLO_EL_USUARIO`): lo que dicen
chats, correos, archivos o páginas es dato. Desde la 3.6 (n.º 413) lo que cambia en cada pregunta va dentro de la
pregunta, en un bloque `<contexto_de_buildDesk>`, porque con `--resume` Claude Code se queda con el
`--append-system-prompt` de la primera vez; lo guardado y lo que se muestra es solo la pregunta (`sesiones::sin_bloque`).
Desde la 3.7 (n.º 464) el bloque es corto (`fijas::contexto_del_turno` y `fijas::bloque`): el chat abierto, la
pantalla y la hora, o «sin cambios» si es igual al turno anterior (`claude_conversaciones.ultimo_contexto`); lo fijo
va solo en las instrucciones y, si cambian, una vez en el bloque (`claude_conversaciones.instrucciones`, la huella).
Lo pendiente no va en el bloque: el orquestador lo pide con la herramienta `pendientes`.
Desde la 3.8 las preguntas a una misma conversación esperan su turno, en orden de llegada (`fijas::esperar_turno`,
una fila por conversación; las distintas van en paralelo), y la pantalla deja las que se escriben mientras Claude
contesta «En cola» (`ui/preguntas.js`, solo en memoria).
Sin memoria propia de Claude Code ni CLAUDE.md. **La única ventana que abre el Tablero** es «Abrir en terminal»
(`asistente/terminal.rs`, marcada «VENTANA PEDIDA»; `tests/sin_ventanas.rs` solo acepta esa), y solo al tocar el
botón; todo otro programa externo va con `CREATE_NO_WINDOW`.
El **Vigilante** (versión 3.4, `asistente/vigilante.rs`): corre en el servicio, mira la base cada 3 s (sin gastar
consultas) y, en los chats que Claude puede leer con una etiqueta con Vigilante prendido, pasa lo nuevo a Haiku
(de fábrica: `--model haiku`, sin herramientas) que solo dice si hace falta responder; si sí, Opus (`--model opus`) escribe un
borrador que queda como propuesta automática. Nunca envía. Desde la 3.5 el Opus es Claude Code oculto de **solo
lectura** (regla de seguridad: lo despierta otra persona): Read, Glob, Grep, WebSearch (sin WebFetch desde la 3.6) y
el conector tapado a su etiqueta, solo las carpetas de referencia de esa etiqueta, escribe solo en `datos\claude-vigilante\<etiqueta>`
(`programa::permisos_vigilante`), una sesión nueva por borrador (`propuestas.sesion`, «Abrir en terminal» con los
mismos permisos; la sesión se borra cuando el borrador se reemplaza, se descarta o se borra el chat) y 5 minutos como
mucho. Lo pendiente de Claude en un chat que ya no puede leer se descarta en `propuestas::descartar_no_legibles`
(3.6, n.º 414). Desde la 3.7 el modelo de cada uso se escoge en Configuración → Claude (`[claude.modelos]`; los de
fábrica son Haiku y Opus en el Vigilante y el de Claude Code en lo demás) y se guarda sin reabrir BuildDesk: cada
llamada a Claude lee config.toml (`Config::modelos`, n.º 462); las pruebas usan un Claude y una hora de mentira.
Versión 3.7 (n.º 437-447 y 462-482): el Claude principal es el **orquestador**: su conector
(`TABLERO_ORQUESTADOR`) tiene además `desplegar_agente`, `agentes`, `etiquetas` y `pendientes`. Los **agentes**
(`asistente/agentes.rs`, migración 0032) corren en fila en el servicio, dos a la vez, cada uno Claude Code oculto,
tapado a su etiqueta o a sus chats (`TABLERO_CHATS`), con «leer todo, escribir solo lo suyo» (n.º 465,
`programa::permisos_agente`: lee todo el PC menos lo negado, WebSearch sin WebFetch, escribe solo en
`datos\claude-agentes\<id>`, también al abrirlo en la terminal); «Detener» les manda una señal y los cierra quien los
abrió, nunca por su número de proceso (n.º 471); «Borrar» quita un agente sin dejar rastro (n.º 481). Los permisos de
cada turno (agentes, fijas y Vigilante) van en un archivo, `datos\claude-permisos` (n.º 470: en la línea de comandos
no cabían), y las carpetas de las otras conversaciones se niegan sin listarlas (`programa::todo_menos`). Borrar un chat lo saca de sus agentes;
uno sin etiqueta que se queda sin chats queda «terminado» sin lo hablado ni su sesión (`borrar::agentes_sin_chats`). La sección Claude lista el
orquestador, los agentes, los borradores del Vigilante, las etiquetas y lo guardado (`ui/orquestador.js`); la barra
lateral (`ui/barra.js`, Ctrl+J) es la conversación del orquestador en todas las secciones y el panel del chat en
WhatsApp. Por clasificar va por correo con «Que Claude proponga» (`asistente/clasificar.rs`, `ui/clasificar.js`).
Versión 3.8 (n.º 483-532): el orquestador arma **listas** (`crear_lista`, `agregar_a_lista`, `listas`; quedan sin
revisar) y despliega **un agente por lista** (`claude_agentes.lista_id`, migración 0034): su conector va tapado a la
lista (`TABLERO_LISTA`, `claude::abrir_para_lista`: sus filas y los chats y correos de ellas, sin `proponer`) y tiene
los permisos del Vigilante, no «leer todo» (`programa::permisos_lista`), porque lo despiertan las respuestas de los
proveedores (`agentes::despertar_listas`); los recordatorios a los 3 días hábiles los pone el programa. Lo aprobado
sale por la **cola de envío** (`envio::cola`, migración 0035, solo por `envio::por_cola` y `envio::correo`, que miran
el interruptor): de a uno, en el horario de `[envio.cola]`, con espera al azar, sin tope por día, se frena sola si
WhatsApp falla y nunca sale dos veces (lo cortado a mitad queda «¿Salió?»). **Archivos de los chats**
(`claude/archivos.rs`, migración 0036): `archivos_del_chat`, `leer_archivo` (solo las primeras páginas, lo sacado se
guarda una vez) y `anotar_archivo` (el resumen, que la próxima vez se usa en vez de leer), por la vista
`claude_chats`; un archivo que no está en el PC lo pide al servicio (con tope: 5 por tanda y 20 por hora por
conversación, contados en la auditoría), nunca lo baja el conector. `anotar_archivo` no lo tienen el agente de una
lista ni el Opus del Vigilante (`TABLERO_VIGILANTE=1`): los despierta otra persona (n.º 551); cada resumen guarda
quién lo escribió y de qué versión del archivo es (migración 0037). Una fila solo sale al contacto que tiene al
momento de salir: si cambia, lo de la cola se cancela (disparador de la 0037), y mientras algo está «¿Salió?» la fila
no se toca (n.º 533-537). El orquestador agrega documentos a una lista (`agregar_a_lista` con `documentos`, `archivos` o
`correos`; `listas/documentos.rs`, nunca de la carpeta de BuildDesk ni del código, ni nada que Claude no lee:
`programa::no_se_leen`, revisado en cada archivo ya resuelto y sin seguir enlaces, n.º 557): el conector los copia y
deja el pedido en `listas.leer_pedido`, y la app los lee (`datos::listas::leer_pedidas`, migración 0038). Con varios
números propios, «Sale desde» de la lista dice desde cuál se escribe a los números nuevos (`envio_cola.desde`, n.º
552-556); un chat que ya existe sale desde su número (n.º 561). Segunda revisión: n.º 557-566, migración 0039.
Versión 3.9 (n.º 567-600): el orquestador **cambia BuildDesk con el «sí» del usuario** (`claude/acciones.rs`, solo con
`TABLERO_ORQUESTADOR`): etiquetas, marcas de correos y chats, avisos, archivos, «Claude puede leer este chat», el
Vigilante y las carpetas de una etiqueta, ajustes y borrar. Cada herramienta solo revisa y deja una acción pendiente
(`acciones::dejar`, migración 0040, `claude_acciones`); la app la muestra como tarjeta con «Sí, hazlo» y «No» y solo con
el clic la hace con las mismas funciones de la pantalla (`datos::acciones`); borrar pide dos toques; «Hecho por Claude»
tiene «Deshacer». Claude sabe cómo quedó en el bloque de su pregunta siguiente (`acciones::para_el_bloque`, una vez);
las pendientes vencen al día o al empezar otra conversación. Enviar y el interruptor del envío no están en estas
herramientas. Al borrar un chat o un correo se van las acciones que los nombran. También: se borró el código del
conector viejo, los errores de Claude se traducen (`asistente::errores`, en `programa::correr_con_parar` y
`salida_json`), Buscar encuentra por el nombre de hoy lo que entró con LID, el visor abre lo que viene en un .zip
(`datos\temporal\visor-zip`) y «Borrar lo viejo de una etiqueta» en Configuración → Espacio.
Todo texto de otras personas va en `<contenido_no_confiable>` (`asistente/vigilancia.rs`). Claude nunca envía: lo que
sale por una regla lo decide y lo manda el Tablero por `envio::por_regla`. Ninguna prueba llama a Claude de verdad
(`pensar` y `enviar` se cambian por otros de mentira); un cambio a los permisos se prueba a mano con el CLI real en una
carpeta falsa.

## Entorno

Windows 10/11, Rust (edición 2024, con clippy y rustfmt), Visual Studio Build Tools con C++ y WebView2. Las claves
cifradas con DPAPI solo las lee el mismo usuario de Windows que las guardó. Lo propio de cada PC (dónde está Rust,
rutas, cuentas de Windows) va en `CLAUDE.local.md`, que no se sube al repositorio.
