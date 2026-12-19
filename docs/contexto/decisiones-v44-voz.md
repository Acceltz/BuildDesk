# 0.4.4 — voz de Claude: decisiones del agente «voz»

Pedido del usuario: «un modelo de voz para claude en caso de que yo quiera que le mandes un audio a alguien». Escogió
Supertonic 3 («la #1 pero yo puedo cambiar entre las 10 opciones que trae»). Quien junte la versión pasa estas
decisiones a `08-decisiones.md` con su número.

1. **El modelo:** Supertonic 3 en int8, del paquete de sherpa-onnx (`sherpa-onnx-supertonic-3-tts-int8-2026-05-11`,
   129 MB). Diez voces: Mujer 1-5 (`sid` 0-4) y Hombre 1-5 (`sid` 5-9). El idioma va con `extra = {"lang":"es"}`
   (sin él dice el texto en inglés). Sale a 44,1 kHz mono; con 8 pasos (`num_steps`) suena bien y tarda unos 2 s por
   cada 5 s de audio en este tipo de PC.
2. **El motor:** sherpa-onnx 2.0.4 por su C API, cargada con `libloading` y declaraciones propias
   (`apps/tablero/src/voz_claude/sherpa.rs`, iguales a `c-api.h` de esa versión; se revisaron con un programa de
   prueba fuera del repositorio). Se usa el paquete «MT» (`win-x64-shared-MT-Release-lib`, 8,7 MB): sus DLL solo
   piden DLL de Windows; el «MD» pide el Visual C++ Redistributable, que no todos los PC tienen.
3. **Nada de la voz se enlaza al abrir** (regla de la actualización: la 0.4.3 solo trae los dos .exe). Las dos DLL
   (`onnxruntime.dll` y `sherpa-onnx-c-api.dll`) y el modelo se bajan a `datos\voz-claude\{motor,modelo}`, solo al
   tocar «Bajar la voz» (Sistema › Claude) o al pedir el primer audio, nunca solos al abrir. Antes de cargar cada
   DLL se revisa su sha256 contra el que está escrito en el programa; `onnxruntime.dll` se carga primero por su ruta
   completa, así la otra nunca busca una en las carpetas de Windows. Quedan cargadas hasta cerrar BuildDesk. Las
   pruebas `arranque.rs` (BuildDesk.exe) y `sin_ventanas.rs` (builddesk-consola.exe) leen la tabla de importaciones
   de cada programa y fallan si pide una DLL que no es de Windows.
4. **La bajada** usa el mismo código que el modelo de Whisper (`voz::bajar_de`, que ahora recibe de qué servidores
   se acepta): https, solo `github.com` y `*.githubusercontent.com` (adonde redirige GitHub), tamaño y sha256 fijos,
   a medias como `datos\voz-claude\<paquete>.parcial` (fuera de `datos\temporal`; sigue donde quedó). Ya revisado se
   desempaca (bzip2 en Rust y `tar`, solo los archivos que se usan, primero a `<carpeta>.nuevo` y luego de una vez a
   su sitio) y se borra el paquete. Ocupa unos 170 MB ya desempacada. La copia de pruebas (debug) solo baja con
   `TABLERO_VOZ_CLAUDE_FUENTES` (servidores de mentira).
5. **La nota:** Ogg Opus, mono, 48 kHz (como las del celular), 24 kbit/s, paquetes de 20 ms, con su duración y su
   forma de onda (64 barras de 0 a 100). Se pasa de 44,1 a 48 kHz con un filtro propio (sinc con ventana). El
   codificador es libopus, **dentro del programa** (crate `opus`, compilado estático). Tope: 2 minutos de audio (y
   2.500 letras antes de empezar); si se pasa, lo dice.
6. **Sale solo por la cola de envío:** migración 0048. `voz_audios` guarda cada nota preparada (el archivo en
   `datos\voz-claude\audios`). `envio_cola` se rehace con `origen` 'lista', 'claude' o 'voz', `lista_id`/`fila_id`
   opcionales, `sale` y `audio_id` (el mismo esquema que la 0046 del agente «claude» más 'voz' y `audio_id`; si las
   dos se juntan, la 0048 corre después y lo deja todo igual). Las notas usan su propio `origen = 'voz'`, para que
   nada que espere textos de Claude mande su texto como mensaje.
7. **«Por salir»:** una nota espera un minuto más lo que dura (para escucharla entera y cancelarla), en el chat y en
   Sistema › Envío, con su reproductor y «Cancelar». Luego sale primero que lo de las listas y sin su horario ni su
   espera al azar (el usuario la pidió ahora), pero respeta la pausa de la cola, el interruptor del envío y los
   frenos de WhatsApp. Sale una sola vez (se aparta «enviando»; lo cortado queda «¿Salió?», como lo demás). Sale por
   `envio::por_cola_nota` (que mira el interruptor y el motor) y `Salida::nota_de_voz` (sube con las claves de PTT y
   manda un `audioMessage` con `ptt`, segundos y forma de onda).
8. **Para Claude** (lo conecta quien junte la versión, en la herramienta de enviar «como audio»):
   `datos::voz_claude::preparar_audio(d, chat, texto)` prepara la nota (no sale nada; si la voz no está, la baja
   primero, «Preparando la voz…») y `datos::voz_claude::mandar_audio(d, audio_id)` la pone «Por salir». Claude no
   envía: la nota sale por la cola, con el interruptor.
9. **Sistema › Claude, «Voz de Claude»:** las diez voces con «Escuchar» (una frase de muestra; se guarda por voz y
   velocidad en `datos\voz-claude\muestras`), la velocidad (0,7 a 1,5), «Bajar la voz» con «Bajando N %», la
   licencia en palabras sencillas con su enlace, y «Quitar la voz» (dos toques). Se guarda en `config.toml` como
   `[claude.voz] voz = 0` y `velocidad = 1.0` (de fábrica, Mujer 1 a velocidad normal).
10. **«Quitar la voz»** borra el motor, el modelo y las muestras (las notas preparadas se quedan: alguna puede estar
    por salir). Si las DLL están cargadas (ya se usó la voz), queda una marca `quitar.pendiente` y se terminan de
    borrar la próxima vez que se mire con BuildDesk recién abierto.
11. **Limpieza:** al preparar una nota se borran las preparadas hace más de 7 días que no esperan en la cola, y los
    archivos de notas sin fila.
