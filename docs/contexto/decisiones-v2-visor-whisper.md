# Decisiones de la versión 2: visor y audios a texto (pasos 4.5e y 4.5f)

Para numerar y pasar a `08-decisiones.md` al juntar las ramas.

1. **Visor dentro de la app, solo para ver** (paso 4.5e): al tocar una foto o un archivo de un chat o de un correo se
   abre el visor encima de todo, en vez de abrirlo con Windows. Fotos: acercar y alejar (botones, rueda o + y −),
   «Ajustar», girar, pantalla completa y anterior/siguiente entre las fotos del mismo chat o correo (flechas). Videos
   y audios con el reproductor de la app. `.txt`, `.csv` y `.log` tal cual (si no es UTF-8 se lee como lo guarda
   Excel, Windows-1252; de uno muy grande se ve el principio, 2 MB). Word, Excel y lo demás dicen que no se pueden ver
   aquí y ofrecen «Abrir con Windows», que también está arriba para todo (Word, Excel, PowerPoint y zip los hace otro
   agente, «visor-oficina», que se conecta a este visor al juntar). El correo original (.eml) sigue abriendo
   el programa de correo. Por qué: el usuario pidió no salir de la app para mirar.
2. **PDF con el visor que ya trae WebView2, sin PDF.js** (cambia el plan, que decía PDF.js): el PDF se muestra dentro
   de la app en un marco, con el visor de PDF de Edge, que ya tiene zoom, páginas, buscar e imprimir. Por qué: no hay
   que meter ni mantener otra librería grande y funciona sin internet. Ese visor trae también herramientas de dibujar
   y resaltar; no cambian el archivo guardado a menos que el usuario le dé «Guardar como» a otra carpeta.
3. **El visor solo lee lo que debe**: la pantalla carga los archivos por el protocolo de archivos de Tauri, que solo
   deja leer `adjuntos\` y `whatsapp\medios\` (como ya pasaba con las fotos). El texto de un .txt o .csv lo lee la
   parte en Rust (`datos::visor::texto_archivo`), que resuelve la ruta (`..`, enlaces) y la rechaza si no queda
   dentro de esas dos carpetas: nunca la base, las claves ni config.toml. La seguridad de la ventana (CSP) se abrió
   solo para videos, audios y el marco del PDF desde ese mismo protocolo.
4. **Se pasan a texto TODOS los audios de los chats de trabajo, solos, por detrás y uno a la vez** (decisión del
   usuario el 2026-12-15: «Todos los de trabajo»). Los de chats personales, sin decidir o con la etiqueta Personal no
   (se usa la vista `claude_chats`, la misma que limita a Claude). Del más nuevo al más viejo. Si un chat pasa a ser de
   trabajo, sus audios ya bajados entran a la fila solos.
5. **Whisper va dentro del programa; solo el modelo queda aparte** (pedido del usuario el 2026-12-15: «al final la
   meta es que el programa ejecute todo el código que necesita internamente»): whisper.cpp se compila dentro del
   Tablero con la librería `whisper-rs` (Unlicense; whisper.cpp y ggml son MIT), sin GPU, y corre en un hilo aparte
   del servicio, sin ninguna ventana ni programa externo. Lo único de afuera es el modelo
   `ggml-large-v3-turbo-q5_0.bin` (574 MB, no va en el repositorio): `instalar.cmd` lo copia de `local\whisper\`
   (ignorada por git) a `programa\whisper\` (solo si cambió); la app lo busca en `whisper\` junto a su ejecutable y,
   si no está, no pasa nada a texto y Configuración → Audios a texto lo dice. Para probar a mano se puede apuntar a
   otra carpeta con la variable `TABLERO_WHISPER`. Español, búsqueda en haz de 5 (como whisper-cli), la mitad de los
   núcleos (máximo 8) y el hilo que lo llama con prioridad «por debajo de lo normal»; los hilos de cálculo de ggml
   quedan con prioridad normal (whisper.cpp no deja cambiarla desde afuera), por eso se limita a la mitad de los
   núcleos. Probado con una nota de voz inventada de 11 s: 2 s para cargar el modelo y unos 20-25 s para el texto,
   igual al de whisper-cli. El modelo se carga (unos segundos, 600 MB de memoria) solo cuando hay audios en espera y
   se suelta al terminar la fila; si no carga (archivo dañado), no se reintenta hasta volver a abrir el Tablero. Al
   cerrar, Whisper para al terminar el pedazo que está calculando (señal de corte de whisper.cpp; con este modelo
   puede tardar hasta unos 20 s, que la app no espera porque sale del todo) y ese audio queda pendiente, sin marcarse
   «no se pudo». La señal se pone con la función sin envoltorio de whisper-rs: la «segura» (`set_abort_callback_safe`)
   tiene un error en la 0.16 y corta siempre (probado). Compilar pide CMake (viene con Visual Studio Build Tools):
   `instalar.cmd` y `tools/publicar.py` lo buscan con vswhere si no está en el PATH. Ojo: un error interno de
   whisper.cpp cerraría la app entera (antes, con whisper-cli aparte, solo cerraba ese programa).
   **Copia corregida de `whisper-rs-sys` en `vendor/`** (con `[patch.crates-io]` en el `Cargo.toml` de la raíz): los
   enlaces de Rust a whisper.cpp que trae la librería se hicieron en Linux y en Windows no compilan (las pruebas de
   tamaño de tres tipos de la biblioteca de C de Linux, `FILE` y `fpos_t`, fallan porque `long` mide distinto);
   generarlos de nuevo pide libclang, que no está. La copia es la versión 0.15.0 tal cual, con tres cambios: (1) en
   `src/bindings.rs` se quitan esas tres pruebas de tamaño (whisper.cpp solo usa esos tipos por puntero; las de los
   tipos de whisper.cpp sí pasan, o sea que coinciden en Windows); (2) `build.rs` usa siempre esos enlaces, sin
   bindgen (sale de las dependencias); (3) se quitan las carpetas de los motores de GPU de ggml (CUDA, Vulkan, Metal,
   etc.), que no se compilan. Queda en 4,9 MB de código. Para actualizar whisper-rs: bajar la versión nueva de
   whisper-rs-sys, repetir esos tres cambios y probar `whisper_de_verdad`. `vendor/` queda fuera del workspace (no
   pasa por fmt ni clippy).
   Instrucciones del procesador: `instalar.cmd` compila para el procesador de este PC (el que lo usa, lo más rápido);
   `tools/publicar.py` compila con `GGML_NATIVE=OFF` (AVX2, procesadores de 2013 en adelante) para que la versión
   publicada abra en otros PC.
6. **Las notas de voz de WhatsApp (Ogg Opus) se decodifican en Rust**: se probó y whisper.cpp no las lee (solo wav,
   mp3, flac y Ogg Vorbis). Se pasan a sonido de 16 kHz mono con dos librerías de Rust puro, `ogg` (BSD-3) y
   `opus-decoder` (MIT o Apache-2.0; pasa las 12 pruebas oficiales de Opus), sin ffmpeg ni código en C, en memoria (sin
   archivos temporales). Solo se pasan a texto las notas de voz (Ogg Opus); un audio de otro formato queda «no se pudo».
7. **El texto va en la fila del mensaje** (migración 0016: `wa_mensajes.transcripcion` y `transcripcion_estado`): si
   el mensaje se borra, su texto se va con él. Estado vacío = pendiente; «hecha» (el texto puede quedar vacío si no
   se entiende nada); «fallo» = no se pudo y no se vuelve a intentar solo (no se repite en bucle). Un audio reenviado
   (mismo archivo, misma huella) toma el texto del que ya se pasó sin volver a Whisper. Si la app se cierra con un
   audio a mitad, ese audio sigue pendiente y se retoma al abrir.
8. **Al buscador entra como una fila más del mismo mensaje**: un disparador agrega el texto del audio a `busqueda` con
   el id del mensaje, y el buscador lleva a ese mensaje. Se agrega una fila en vez de cambiar la del mensaje porque
   buscarla recorre todo el buscador (lento con mucho historial). Quien borre mensajes debe borrar sus filas del
   buscador por `objeto_id` (todas, no solo una).
9. **Claude lo lee como lo demás de trabajo**: `leer_chat` del conector trae `audio_en_texto` (dentro de
   `<contenido_no_confiable>` si lo dijo otra persona), y `buscar` lo encuentra. El detector de órdenes para una IA
   (paso 4.5d) también mira el texto de los audios de otras personas.
10. **En el chat el audio se oye ahí mismo** con el reproductor de la app y, debajo, su texto (o «Pendiente de pasar a
    texto», o «No se pudo pasar a texto»). Configuración → Audios a texto dice si Whisper está y cuántos van pasados,
    en espera y fallidos. No se agregó botón de «intentar otra vez» para los fallidos (no se pidió).
