# Decisiones de la 0.4.1, documentos (agente «docs»)

Para numerar al juntar. Esta versión solo quita lo repetido y lo que ya no es cierto; no cambia nada de lo que hace
el programa.

1. **CLAUDE.md por tema, sin historia.** La sección de Claude contaba «Versión 3.x (n.º …): …» y la Estructura iba
   por versión. Ahora son reglas vigentes agrupadas (lo que vale siempre, el conector, las conversaciones y sus
   permisos, cada pregunta, listas y cola, lo que el orquestador cambia) y una Estructura por tema que nombra todos
   los archivos. Por qué: cada Claude que trabaja aquí lee CLAUDE.md entero; la historia ya está en el Léame y en las
   decisiones. Antes de quitar cada párrafo se listaron sus reglas y se comprobó que cada una sigue escrita.

2. **La historia por versiones queda solo en `00-LEEME-PRIMERO.md`** (la tabla de pasos y versiones). Se quitó la
   lista de rangos de decisiones de «Documentos de esta carpeta» (cada fila de la tabla ya dice sus números).

3. **Cada cosa repetida queda una vez, donde corresponde:** el nombre BuildDesk (qué cambió y qué no) en CLAUDE.md
   (el Léame solo remite); «sin tope diario» de las consultas a Claude en CLAUDE.md; whatsapp-rust desde git (por
   qué, el commit y cuándo volver a crates.io) en `09-licencias.md`, y CLAUDE.md solo remite; «ninguna es GPL ni
   AGPL» una vez, al principio de `09-licencias.md`.

4. **Lo que ya no era cierto, corregido:** «Configuración →» por «Sistema ›»; `tablero correo …` y `cargo run -p
   tablero --` por `programa\builddesk-consola.exe …`; «sin MCP» del objetivo; el paso 3 (ya no espera revisión ni lee
   del conector) y el 4 (Hoy, no Inicio); «versión 4» por «después de la 0.4.x»; Sistema tiene 9 pestañas, no 7; la
   línea de `config.toml` con todas sus partes; el árbol de `datos\` (sin la marca del conector viejo; con
   `whatsapp\motor\`, `whatsapp\fotos\`, `claude\`, `temporal\visor-zip\`, los `.txt` de `respaldos\`, `app.log` y
   `aviso-al-abrir.txt`); el ejemplo de prueba ahora usa una carpeta de `local\`, nunca la temporal de Windows.

5. **Microsoft 365 desde la app.** `10-microsoft-365.md` decía que la cuenta se agregaba por consola y que «en el
   paso 4 habrá un botón». Ahora dice lo que hay: el client_id en Sistema › Cuentas › General, «Agregar cuenta» en
   Sistema › Cuentas › Correo, y «Volver a conectar» cuando Microsoft no renueva el acceso (los correos se quedan).
   La consola queda como otra forma. El nombre de ejemplo del registro pasa a «BuildDesk».

6. **09-licencias al día:** `option-ext` llega por `dirs-sys` (de Tauri), no por `directories` (quitada); `image` lee
   también GIF; `hmac` se usa directo solo en las pruebas (en el programa entra por `hkdf`).

7. **08-decisiones: notas «(Ya no vale…)» / «(Al día…)»** en las n.º 2, 61, 62, 63, 64, 78, 113, 137, 140, 141, 154,
   403, 413, 414, 416, 441, 446, 452 («Vigilar»), 454, 494 y 530, cada una comprobada en el código; y una nota general
   al principio: desde la n.º 651, «Configuración → X» es «Sistema › X». No se cambió ningún número ni texto viejo.

8. **`instalar.cmd` ya no borra `tablero-app.exe` ni `tablero.exe`.** Eran de antes de la 0.3.2; ya se borraron en
   las instalaciones de entonces.
