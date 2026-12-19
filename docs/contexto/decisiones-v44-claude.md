# 0.4.4 — agente «claude»: Claude con poder total, enviar a pedido, agentes y «Pensando…»

Decisiones de este agente para pasar a `08-decisiones.md` al juntar la versión (aquí sin número).

## El nombre

- Lo que ve el usuario dice **«Claude»**, nunca «orquestador» (pedido del usuario: «la gente no entiende que es un
  orquestador»). En lo que se le dice a Claude es «el Claude principal», para que no lo repita. Por dentro siguen los
  nombres de siempre (`orquestador.js`, `orquestador_lista`, `TABLERO_ORQUESTADOR`, `datos/orquestador.rs`).
  `tests/nombre.rs` (`el_usuario_ve_claude_y_no_orquestador`) falla si vuelve la palabra suelta a la pantalla (fuera
  de comentarios) o a un texto con espacios del código de Rust (sin las pruebas).

## Poder total (solo la conversación principal, desde BuildDesk)

- Respuesta del usuario: «Todo, menos borrar para siempre». Lo que el Claude principal cambia en BuildDesk se hace
  **en seguida**, sin tarjeta, y queda en su conversación como «Hecho por Claude» con «Deshacer» (las mismas funciones
  de la pantalla, `datos::acciones`). Borrar sigue con tarjeta y dos toques.
- Cómo: la variable `TABLERO_DIRECTO=1` va solo en el turno de la app de la conversación principal
  (`fijas::directo`). El conector deja la acción con `claude_acciones.directa = 1` (migración 0046) y espera: la app,
  mientras Claude contesta (`claude_preguntar`), la toma cada 250 ms (`datos::acciones::hacer_directas`) y avisa a la
  pantalla (`claude-hecho`). Si nadie la toma en 8 s (BuildDesk cerrado, o la terminal), queda como **tarjeta de
  siempre**: nada se hace sin que el usuario lo vea. La app la toma solo si sigue siendo directa, en la misma
  escritura que la marca como tomada (`responder_con(.., solo_directa)`): una que el conector ya volvió tarjeta
  espera el clic aunque la app la hubiera visto un instante antes. Claude recibe «Hecho» o «No se pudo» con el motivo.
- **Siguen con tarjeta** aunque sean de la conversación principal: borrar, enviar a alguien nuevo o sin pedido, y lo
  que **agranda lo que Claude puede leer** («Claude puede leer este chat», marcar un chat como de trabajo, prender
  el Vigilante y agregar carpetas de referencia): Claude no se da acceso a sí mismo.
- **No ganan nada** las etiquetas, los agentes, el Vigilante ni el agente de una lista (siguen con tarjetas o sin
  acciones, como antes). Desde «Abrir en terminal» todo queda como tarjeta.
- **Solo del usuario**, sin herramienta: el interruptor del envío y la clave para abrir BuildDesk.
- Sigue negado como antes (`programa.rs`, sin cambios en los permisos): la carpeta del programa y su código,
  `local\llaves` y los `*.llave`, las claves, la base como archivo; sin consola. Por eso no hizo falta la prueba a
  mano con el CLI real.
- Nuevas en las herramientas: `cambiar_correos` con `nivel` (P1-P4, la razón queda «lo cambió usted (con Claude)»),
  `cambiar_ajuste` con `avisos_windows`, y `mostrar` (abre en la pantalla un chat o un correo; solo desde BuildDesk).

### Inventario: lo que hace la pantalla y su herramienta

| En la pantalla | Herramienta de Claude |
|---|---|
| Ver contratos, correos, chats, buscar | `contratos`, `correos`, `leer_correo`, `chats`, `leer_chat`, `buscar` |
| Borrador de respuesta, nota | `proponer`, `propuestas`, `nota` |
| Correo: hecho, no hecho, contrato, terminado, archivado, pendiente, nivel P1-P4 | `cambiar_correos` |
| Chat: trabajo/personal/sin decidir, avisos, silenciar, archivos, terminado, archivado, pendiente | `cambiar_chats` |
| «Claude puede leer este chat» | `cambiar_chats` (siempre tarjeta) |
| Etiquetas: crear, renombrar, mover, poner y quitar | `cambiar_etiqueta`, `etiquetar`, `etiquetas` |
| Vigilante y carpetas de una etiqueta | `cambiar_etiqueta_claude` (prender y agregar: tarjeta) |
| Ajustes: modelo de cada uso, avisos de WhatsApp y correo, bajar archivos, avisos de Windows, horario de la cola | `ajustes`, `cambiar_ajuste` |
| Borrar un chat, correo, etiqueta… | `borrar` (siempre tarjeta, dos toques) |
| Abrir un chat o un correo | `mostrar` |
| Agentes en paralelo («Agregar agente») | `desplegar_agente`, `agentes` |
| Listas a proveedores | `crear_lista`, `agregar_a_lista`, `listas`, `lista*` |
| Archivos de un chat | `archivos_del_chat`, `leer_archivo`, `anotar_archivo` |
| Enviar un WhatsApp o un correo | `enviar` (abajo) |
| Lo pendiente y lo hecho | `pendientes`, `acciones` |
| **Sin herramienta (solo el usuario):** interruptor del envío, clave para abrir, cuentas de correo y números de WhatsApp (contraseñas, código QR), respaldos y copias, actualizar, borrar todo, «Confirmar con Windows», pausar o cancelar la cola | — |

## Enviar a pedido

- Respuesta del usuario: «Sale solo si yo se lo pedí». Herramienta `enviar` (canal, a, texto, asunto, `pedido`), solo
  del Claude principal (`TABLERO_ORQUESTADOR`); nunca el Vigilante, el agente de una lista, los agentes ni las
  etiquetas.
- Sale solo si `pedido` está **tal cual** (sin mayúsculas ni espacios de más, 8 letras o más) en un mensaje del
  usuario de la conversación principal abierta de la **última hora**, y el destinatario es **conocido**: un chat que
  Claude lee o una dirección que aparece en un correo de trabajo. Si no, tarjeta («Claude quiere enviar esto…») que
  el usuario aprueba. Un número o un correo nuevo es siempre tarjeta.
- Con el envío apagado no hace nada y lo dice. Sale por la cola (`envio_cola.origen = 'claude'`, migración 0046) con
  **30 s «Por salir»** y «Cancelar» (en la conversación y en Sistema › Envío); no espera el horario ni la espera al
  azar de las listas, pero sí la pausa y el interruptor. Queda en el Registro «Enviado por Claude a pedido del
  usuario: …».
- `CLAUDE.md` («Claude nunca envía») lleva esta única excepción.

## Agentes

- «abre un agente para…» usa `desplegar_agente` (ya existía; las instrucciones del Claude principal lo dicen ahora).
- **«Agregar agente»** junto a la lista de agentes de la sección Claude: la tarea, una etiqueta o chats (de trabajo o
  que Claude lee). Sale por el mismo `agentes::desplegar`, con los mismos permisos y la misma fila (dos a la vez).

## «Pensando…»

- Mientras Claude contesta, la burbuja dice qué hace, en palabras simples y con solo el nombre del archivo
  (`asistente/progreso.rs`: «Leyendo acta.pdf», «Leyendo 3 archivos», «Revisando correos de trabajo», «Preparando un
  mensaje»), cuánto lleva («2 min») y cuántos pasos. Sale de los `tool_use` de stream-json.
- En el panel del chat, la sección Claude, la barra (Ctrl+J), la vista de un agente que trabaja y la línea del
  Vigilante. Un solo reloj de 1 s, solo mientras hay una burbuja a la vista y la ventana se ve (`ventanaOculta()`).
- Lo de los agentes y el Vigilante corre en el servicio: va en memoria (`progreso::en_curso`, sin base) y la pantalla
  lo pide cuando ya se pone al día (cada 4 s en la sección Claude, cada 2,5 s la línea del Vigilante).

## Usuario nuevo

- La bienvenida de Hoy (`ui/primeros.js`) mira si Claude Code está y tiene sesión (`claude auth status`, sin ventana y
  sin gastar). Si falta, pasos para novatos (instalar con PowerShell, `claude` para entrar) y «Ya lo hice, revisar».
  Dice que el Claude de BuildDesk ya trae su conexión con BuildDesk (no hay que instalar el conector).
- **«Conectar BuildDesk a Claude Desktop»** (opcional, solo si Claude Desktop está y no tiene ya `builddesk`):
  BuildDesk escribe la entrada `builddesk` en `claude_desktop_config.json` **solo con el toque** (confirmación),
  antes guarda una copia (`.builddesk-AAAAmmdd-HHMMSS.json`), no toca lo demás, no escribe si el archivo no es JSON
  y dice «cierre y abra Claude Desktop». La entrada no lleva `TABLERO_ORQUESTADOR`: desde Claude Desktop solo lee y
  propone. La prueba usa una carpeta falsa; ninguna toca la configuración real.
