# Decisiones de la versión 0.4.3 — Claude conectado, su nombre, reconectar y uso de tokens

Borrador del agente «claude-cuentas» (rama `v043-claude`). Al juntar la versión, estas decisiones pasan a
`08-decisiones.md` con su número (después de la 782) y este archivo se borra.

Pedidos del usuario (2026-12-18): «haz que BuildDesk también monitoree (o tenga un panel de) el uso de tokens»;
«en la esquina inferior izquierda […] pon también el uso semanal de Claude ahí»; «que no se confunda por si decido
abrir la misma aplicación desde otro usuario con otro Claude […] algún botón de reconectar»; «en configuración haz
que le pueda cambiar el "nombre" al Claude conectado». Respuestas: contar todo Claude Code del PC; el panel en
Sistema › Costos y plazos; mostrar tokens y lo que costarían en dólares.

## Qué Claude está conectado

- **A1. De dónde sale la cuenta.** De `oauthAccount` en `.claude.json` de la cuenta de Windows (o de
  `CLAUDE_CONFIG_DIR`): solo `accountUuid`, `emailAddress` y `organizationName` (`asistente/cuenta.rs`). Nunca se
  lee `.credentials.json`, ni tokens, ni claves. El archivo se vuelve a leer solo si cambió su tamaño o su hora.
  «Reconectar Claude» además corre `claude auth status` (sin ventana, no gasta) y solo mira `loggedIn`.
- **A2. En la base (migración 0043).** `claude_cuentas`: una fila por cuenta de Claude vista (id = el uuid, correo,
  organización, la cuenta de Windows donde se vio, cuándo, el nombre que puso el usuario y el último límite semanal).
  `claude_cuenta_estado`: la cuenta activa y la «reconocida» (la que el usuario aceptó). El correo se queda en la base
  del PC; en el repositorio y en las pruebas solo hay correos inventados `.example`.
- **A3. Cuándo se mira.** Al abrir BuildDesk (el vigilante del uso, a los 20 s), cada 5 minutos, al pedir la tarjeta
  y al empezar cada conversación de Claude: la del usuario y las etiquetas (`fijas::preguntar`), cada turno de un
  agente (`agentes::turno`, también los de las listas) y cada borrador del Vigilante. Si falla, solo se anota en el
  registro: nunca frena la conversación.

## Las sesiones atadas a su cuenta

- **A4. Cada sesión guardada es de la cuenta que la creó.** El dueño es «cuenta de Claude | cuenta de Windows» (la
  misma cuenta de Claude en otra cuenta de Windows tiene otra carpeta `.claude`, así que tampoco puede seguir esa
  sesión). Cuando el dueño cambia, las sesiones de `claude_conversaciones`, `claude_agentes` y `propuestas` se
  apartan en `claude_sesiones_apartadas` y quedan vacías: la próxima pregunta empieza una sesión nueva con lo guardado
  en la base (el camino `con_historial` de siempre, que ya usaban el panel, las etiquetas y los agentes). Así nunca se
  hace `--resume` de una sesión ajena. Cuando vuelve la cuenta dueña, sus sesiones vuelven (si la fila no tiene otra
  sesión nueva). Se hace en un solo lugar (`cuenta::atar_sesiones`), sin tocar las consultas de cada conversación.
- **A5. El Vigilante** hace una sesión nueva por borrador, así que no sigue sesiones; su `propuestas.sesion` (para
  «Abrir en terminal») también se aparta con las demás.

## El nombre y «Reconectar Claude»

- **B1. La tarjeta «Claude conectado»**, arriba de Sistema › Claude: la cuenta de Windows, el nombre con su campo, el
  correo pequeño debajo, si Claude Code está instalado y con sesión, y las otras cuentas vistas (cada una con su
  nombre, que también se puede cambiar). Sin nombre propio se llama «Claude de <cuenta de Windows>»; hasta 40 letras;
  vacío vuelve al de fábrica.
- **B2. Dónde sale el nombre:** el título de la sección Claude, el `title` de la línea «Claude» del pie, el selector
  del panel de uso y la tarjeta.
- **C1. Franja al abrir** (como la de «Hay una versión nueva», sin ventana): si la cuenta de Claude de ahora no es la
  reconocida, «Ahora está con otra cuenta de Claude (nombre; antes era …). ¿Reconectar?», con «Reconectar Claude» y
  «Ahora no». La primera cuenta que se ve queda reconocida sola.
- **C2. «Reconectar Claude»** revisa que Claude Code responda y tenga sesión; anota la cuenta, ata las sesiones a
  ella (A4), olvida las sesiones que no están en esta cuenta de Windows (`sesiones::en_el_pc`; esas conversaciones
  siguen con lo guardado) y la deja reconocida. Luego lleva al bloque «Conectarlo en Claude (una sola vez)» de
  Sistema › Claude y lo resalta, por si este Claude todavía no tiene el conector de BuildDesk.

## El uso de tokens

- **D1. De dónde.** Los `.jsonl` de `.claude\projects\` de esta cuenta de Windows (con los de los subagentes):
  todo Claude Code, el de la terminal y el de BuildDesk. Solo se guardan números (fecha, modelo, tokens de entrada,
  salida, escritura de caché de 5 minutos y de 1 hora, lectura de caché), la sesión, el tipo y **el nombre corto** de
  la carpeta (nunca la ruta ni el texto). Se pre-filtran las líneas con `"usage"` antes de leerlas como JSON.
- **D2. Cada mensaje una vez:** la clave es `message.id:requestId`; si el mismo mensaje sale en varias líneas, se
  queda lo mayor de cada número. `<synthetic>` y los mensajes en cero no cuentan.
- **D3. Solo lo nuevo, con topes.** De cada archivo se guarda hasta dónde se leyó (`claude_uso_archivos`) y solo se
  leen líneas completas. Un archivo que no cambió no se abre; uno nuevo que no cambió desde el corte (el primero del
  mes o hace 31 días, lo que sea antes) tampoco. Tope de 256 MB por pasada (lo que falte, en la siguiente) y de 32 MB
  por línea. Lo de más de 100 días se borra. Una sola pasada a la vez.
- **D4. Cuándo.** A los 20 s de abrir y cada 5 minutos (si nada cambió solo se mira el tamaño de los archivos), y al
  abrir el panel si la última pasada fue hace más de 30 s. El pie no lee archivos: solo la base.
- **D5. Lo de `claude -p` sin sesión** (reglas, listas, «Que Claude proponga», el resumen del día y el filtro del
  Vigilante) no deja `.jsonl`: se toma el `modelUsage` de su resultado (`uso::anotar_resultado`) y entra a la misma
  tabla en la pasada siguiente (o al pintar el pie).
- **D6. Quién gastó.** Por la carpeta donde corrió Claude Code: `claude-fijas\principal` es el orquestador, las demás
  de `claude-fijas` las etiquetas, `claude-agentes` los agentes, `claude-vigilante` el Vigilante; lo demás es la
  terminal, con el nombre corto de su carpeta. Lo de D5 lleva su tipo.
- **D7. La cuenta de cada uso.** La del evento `session-owner` del archivo si lo tiene (pocos lo traen); si no, la
  cuenta conectada al leerlo. Lo que ya estaba en el PC al instalar la 0.4.3 queda con la cuenta de ese momento.
- **D8. Lo que no se puede contar** se dice en el panel: Claude Desktop (el chat) y lo de la otra cuenta de Windows
  (se ve cuando BuildDesk se abre allá).
- **D9. «Equivaldría a US$ X»** sale de una tabla de precios con fecha en un solo lugar (`asistente/precios.rs`,
  precios públicos del 2026-12-18, por millón de tokens, con la escritura de caché de 5 minutos y de 1 hora y el
  precio mayor de Haiku 5.5 con más de 100.000 tokens de entrada). Un modelo que no está: «sin precio conocido». El
  panel dice que la suscripción no cobra esa cantidad.
- **D10. El panel** (Sistema › Costos y plazos, antes «En construcción»): selector por cuenta (con su nombre) y
  «Todas»; hoy, últimos 7 días y este mes; barras de los últimos 30 días hechas con CSS; «Quién gastó» y «Por
  modelo» del periodo escogido; números en español (1.234.567; «3,2 M»). Si falta leer parte del historial lo dice y
  se vuelve a pintar una vez a los 8 s, solo si se sigue mirando.

## El uso semanal en el pie

- **E1. El porcentaje del plan sin credenciales.** Claude Code dice el límite semanal en el evento
  `rate_limit_event` de `stream-json` (`unifiedWindows.seven_day.utilization` y `resetsAt`). Por eso todas las
  llamadas de BuildDesk sin sesión pasan de `--output-format json` a `stream-json --verbose` (el resultado final es el
  mismo evento `result`, probado a mano con el CLI real y Haiku: `structured_output` sigue igual) y
  `programa::correr` mira cada evento. Se guarda el último con su hora en la cuenta de Claude de ahora; vale hasta que
  pase su renovación (o un día si no la dijo). Nunca se leen credenciales ni se llama a una API.
- **E2. Sin porcentaje** (todavía no corrió nada de BuildDesk en la semana), el pie muestra los tokens de esta semana
  (lunes a hoy) de la cuenta de ahora.
- **E3. Colores:** verde; con porcentaje, ámbar desde 75 % y rojo desde 90 %; rojo si Claude avisó que se acabó el
  cupo (`errores::simple` con `SinCupo`, por 5 horas) o el límite dice «rejected». Un clic abre el panel. Se pinta
  con los demás estados (cada minuto, no con la ventana minimizada).
- **E4. La sección Claude** dice «Hoy: X tokens (≈ US$ Y)» de la cuenta de ahora (antes «Hoy: N consultas», que sigue
  en el `title`) y lleva al panel.

## Pruebas

- `TABLERO_CLAUDE_CASA` (solo en la copia de pruebas, `debug_assertions`) apunta a una casa inventada con su
  `.claude.json` y su `.claude\`. En la copia de pruebas, sin esa variable no hay carpeta de Claude Code: ninguna
  prueba lee la de verdad.
