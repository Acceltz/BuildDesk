# Decisiones de la versión 2: visor y audios a texto (pasos 4.5e y 4.5f)

Para numerar y pasar a `08-decisiones.md` al juntar las ramas.

1. **Visor dentro de la app, solo para ver** (paso 4.5e): al tocar una foto o un archivo de un chat o de un correo se
   abre el visor encima de todo, en vez de abrirlo con Windows. Fotos: acercar y alejar (botones, rueda o + y −),
   «Ajustar», girar, pantalla completa y anterior/siguiente entre las fotos del mismo chat o correo (flechas). Videos
   y audios con el reproductor de la app. `.txt`, `.csv` y `.log` tal cual (si no es UTF-8 se lee como lo guarda
   Excel, Windows-1252; con su marca UTF-16, el «Texto Unicode» de Excel; de uno muy grande se ve el principio, 2 MB,
   sin cortar una letra). Word, Excel y lo demás dicen que no se pueden ver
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
   solo para videos, audios y el marco del PDF desde ese mismo protocolo, y no deja objetos incrustados
   (`object-src 'none'`).
   **Un archivo ajeno nunca corre programas en la app** (revisión de la rama): el protocolo de archivos de Tauri decide
   el tipo mirando por dentro, así que un «.pdf» que en realidad es una página web se serviría como página y su
   JavaScript correría en el marco del visor. Por eso, antes de mostrar un PDF, la parte en Rust mira que empiece con
   `%PDF-` (`datos::visor::es_pdf`); si no, el visor dice que no es un PDF de verdad y ofrece abrirlo con Windows. El
   marco no puede ser «sandbox» porque el visor de PDF de Edge no carga dentro de uno. Además, la ventana solo navega
   dentro de la app (`comandos_visor::solo_la_app`, con `on_navigation`): nada puede llevarla a otra página. Una imagen
   .svg se muestra con `<img>`, donde no corre ningún programa, y .html/.htm no se muestran (van con «Abrir con
   Windows»). Queda un caso que no se cierra desde aquí: un PDF de verdad con un enlace a otro archivo de la carpeta
   de datos (una página web adjunta) podría abrirla dentro del marco si el usuario toca el enlace; esa página no puede
   usar los comandos del Tablero (Tauri solo los deja a la app), pero sí correr. El marco no se puede encerrar más sin
   perder el visor de PDF de Edge. El prefijo de 8 letras que se quita del nombre al mostrarlo es solo el de los archivos de WhatsApp (una
   foto de cámara del correo, «20261215_143022.jpg», conserva su nombre).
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
   núcleos (máximo 8) y **todos sus hilos con poca prioridad y en modo de ahorro de energía** (EcoQoS de Windows 11):
   el que lo llama («por debajo de lo normal» mientras calcula, y al terminar vuelve a normal) y los de cálculo de ggml
   (cambio en la copia de `vendor/`, abajo, porque whisper.cpp no deja ponerla desde afuera). Probado con una nota de voz inventada de 11 s: 2 s para cargar el modelo y unos 20-25 s para el texto,
   igual al de whisper-cli. El modelo se carga (unos segundos, 600 MB de memoria) solo cuando hay audios en espera y
   se suelta al terminar la fila; si no carga (archivo dañado o incompleto), no se reintenta hasta volver a abrir el
   Tablero y Configuración → Audios a texto lo dice (en vez de «Listo»). Si hay en la carpeta varios modelos, se usa
   el de arriba por su nombre (si no está, cualquier `ggml-*.bin`, para probar otro). Al
   cerrar, Whisper para al terminar el pedazo que está calculando (señal de corte de whisper.cpp; con este modelo
   puede tardar hasta unos 20 s, que la app no espera porque sale del todo) y ese audio queda pendiente, sin marcarse
   «no se pudo». La señal se pone con la función sin envoltorio de whisper-rs: la «segura» (`set_abort_callback_safe`)
   tiene un error en la 0.16 y corta siempre (probado). Compilar pide CMake (viene con Visual Studio Build Tools):
   `instalar.cmd` y `tools/publicar.py` lo buscan con vswhere si no está en el PATH; si no hay, `instalar.cmd` para
   y dice en español qué instalar. Ojo: un error interno de whisper.cpp cerraría la app entera (antes, con
   whisper-cli aparte, solo cerraba ese programa); ver la decisión 7 para que un audio así no la tumbe cada vez.
   **Sin el Visual C++ Redistributable**: whisper.cpp es C++ y pedía `MSVCP140.dll`, que no todo PC trae. Se compila
   con la biblioteca de C++ por dentro (`/MT`, `static_crt` en la copia de `vendor/`) y los dos programas se enlazan
   igual (la app ya lo hacía con tauri-build; `tablero.exe` lo hace con la librería `static_vcruntime`, la misma que
   usa tauri-build): solo piden partes de Windows que vienen en todo Windows 10/11 (UCRT). Comprobado con
   `dumpbin /dependents` en los dos `.exe`.
   **Copia corregida de `whisper-rs-sys` en `vendor/`** (con `[patch.crates-io]` en el `Cargo.toml` de la raíz): los
   enlaces de Rust a whisper.cpp que trae la librería se hicieron en Linux y en Windows no compilan (las pruebas de
   tamaño de tres tipos de la biblioteca de C de Linux, `FILE` y `fpos_t`, fallan porque `long` mide distinto);
   generarlos de nuevo pide libclang, que no está. La copia es la versión 0.15.0 tal cual, con estos cambios: (1) en
   `src/bindings.rs` se quitan esas tres pruebas de tamaño (whisper.cpp solo usa esos tipos por puntero; las de los
   tipos de whisper.cpp sí pasan, o sea que coinciden en Windows); (2) en el mismo archivo, los 19 tipos de lista
   (enum) de C pasan de `c_uint` a `c_int`, como los ve el compilador de Microsoft (si no, whisper-rs no compila), y
   `lib.rs` calla el aviso de conversiones que eso deja; (3) `build.rs` usa siempre esos enlaces, sin bindgen (sale de
   las dependencias), recompila si cambia el código de C de la copia (`rerun-if-changed`) y compila con `/MT` (arriba);
   (4) se quitan las carpetas de los motores de GPU de ggml (CUDA, Vulkan, Metal, etc.), que no se compilan; (5) en
   `ggml/src/ggml.c` los hilos de cálculo nacen con poca prioridad y en `ggml-cpu/ggml-cpu.c` esa poca prioridad
   también pone el modo de ahorro de energía (cada cambio marcado «Tablero de obras»). Queda en 4,9 MB de código.
   Para actualizar whisper-rs: bajar la versión nueva de whisper-rs-sys, repetir esos cambios y probar
   `whisper_de_verdad`. `vendor/` queda fuera del workspace (no
   pasa por fmt ni clippy).
   Instrucciones del procesador: `instalar.cmd` compila para el procesador de este PC (el que lo usa, lo más rápido);
   `tools/publicar.py` compila con `GGML_NATIVE=OFF` (procesadores con AVX2, FMA, F16C y BMI2: casi todos los Intel
   Core y AMD Ryzen de los últimos años, pero no todos los Pentium y Celeron baratos) para que la versión publicada
   abra en otros PC. En un PC sin esas instrucciones whisper.cpp tumbaría el programa, así que la versión publicada
   lo mira al arrancar (`whisper::procesador_sirve`, que se entera por la misma variable `GGML_NATIVE=OFF` al
   compilar) y, si no las tiene, no pasa nada a texto y Configuración lo dice. La de `instalar.cmd`, hecha para el
   procesador del mismo PC, no lo revisa. `instalar.cmd` quita de `programa\whisper` los modelos que ya no están en
   `local\whisper`.
6. **Las notas de voz de WhatsApp (Ogg Opus) se decodifican en Rust**: se probó y whisper.cpp no las lee (solo wav,
   mp3, flac y Ogg Vorbis). Se pasan a sonido de 16 kHz mono con dos librerías de Rust puro, `ogg` (BSD-3) y
   `opus-decoder` (MIT o Apache-2.0; pasa las 12 pruebas oficiales de Opus), sin ffmpeg ni código en C, en memoria (sin
   archivos temporales). Solo se pasan a texto las notas de voz (Ogg Opus); un audio de otro formato queda «no se pudo».
   **Topes contra una nota de voz armada a propósito**: no se lee un archivo de más de 64 MB y se deja de decodificar
   al pasar de una hora de sonido (230 MB en memoria; en Opus lo que dura no depende de lo que pesa, y un paquete
   vacío repite el anterior, así que esos se saltan). Esos quedan «no se pudo».
7. **El texto va en la fila del mensaje** (migración 0016: `wa_mensajes.transcripcion` y `transcripcion_estado`): si
   el mensaje se borra, su texto se va con él. Estado vacío = pendiente; «hecha» (el texto puede quedar vacío si no
   se entiende nada); «fallo» = no se pudo y no se vuelve a intentar solo (no se repite en bucle). Un audio reenviado
   (mismo archivo, misma huella) toma el texto del que ya se pasó sin volver a Whisper. Si la app se cierra con un
   audio a mitad, ese audio sigue pendiente y se retoma al abrir.
   **Un audio que tumba el programa no lo tumba en cada arranque**: antes de llamar a Whisper se anota el intento
   (`transcripcion_intentos`, en 0016). Se aguanta una caída (un apagón con un audio normal no lo pierde): con dos
   caídas seguidas con el mismo audio, al abrir queda «no se pudo» sin volver a Whisper. Al cerrar bien el Tablero
   (`Turno::cerrar`) se le quita el intento de esta vez solo al audio que iba a mitad; los que ya tumbaron el programa
   antes conservan los suyos. Si el chat deja de ser de trabajo mientras se pasa su audio, no se guarda nada y el
   intento no cuenta. Distinto de lo propuesto en la revisión («marcar en curso y tratarlo como fallido al
   arrancar»): así ni un cierre normal ni un solo apagón pierden el audio. Probado también en la ventana de prueba.
8. **Al buscador entra en LA MISMA fila del mensaje** (cambiado en la revisión; antes era una fila extra): el
   disparador `busqueda_wa_audio` de 0016 cambia el texto de la fila del mensaje en `busqueda` a «texto del mensaje +
   texto del audio». Así cada mensaje sale una sola vez al buscar y quien borra o cambia la fila del mensaje se lleva
   también lo del audio, sin dejar nada huérfano. Buscarla recorre el buscador (objeto_id no tiene índice), una vez por
   audio y por detrás, como ya hace 0006 al cambiar el nombre de un chat.
   **Al juntar con otras ramas** (para quien junta): cualquier disparador que cambie el texto de esa fila debe
   conservar la transcripción. En v3-ediciones, 0018 (0022 en su rama; `UPDATE busqueda SET texto = new.texto ...` al editar un
   mensaje) debe quedar `SET texto = TRIM(COALESCE(new.texto, '') || ' ' || COALESCE(new.transcripcion, ''))`
   (hecho al juntar: ediciones quedó en 0018 sin disparador y lo hace `ediciones::al_buscador`). Si
   entra v2-borrar-espacio con 0020 (0017 en su rama; `busqueda_filas`, el índice de filas), el `WHERE tipo = 'wa' AND
   objeto_id = new.id` de `busqueda_wa_audio` puede pasar a `WHERE rowid IN (SELECT fila FROM busqueda_filas WHERE
   tipo = 'wa' AND objeto_id = new.id)` en una migración nueva (DROP y CREATE del disparador), para no recorrer el
   buscador; si no, funciona igual, solo más lento.
9. **Claude lo lee como lo demás de trabajo**: `leer_chat` del conector trae `audio_en_texto` (dentro de
   `<contenido_no_confiable>` si lo dijo otra persona), y `buscar` lo encuentra. El detector de órdenes para una IA
   (paso 4.5d) también mira el texto de los audios de otras personas.
10. **En el chat el audio se oye ahí mismo** con el reproductor de la app y, debajo, su texto (o «Pendiente de pasar a
    texto» solo en los chats que de verdad entran a la fila: de trabajo y sin la etiqueta Personal; o «No se pudo
    pasar a texto»). Si llega un mensaje mientras suena un audio del chat, el chat no se vuelve a pintar hasta que
    termine (se cortaba el audio). Configuración → Audios a texto dice si Whisper está (o si el modelo está dañado, o si
    el procesador no sirve) y cuántos van pasados, en espera y fallidos. No se agregó botón de «intentar otra vez» para
    los fallidos (no se pidió).
