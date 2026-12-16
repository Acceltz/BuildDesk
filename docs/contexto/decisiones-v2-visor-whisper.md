# Decisiones de la versión 2: visor y audios a texto (pasos 4.5e y 4.5f)

Para numerar y pasar a `08-decisiones.md` al juntar las ramas.

1. **Visor dentro de la app, solo para ver** (paso 4.5e): al tocar una foto o un archivo de un chat o de un correo se
   abre el visor encima de todo, en vez de abrirlo con Windows. Fotos: acercar y alejar (botones, rueda o + y −),
   «Ajustar», girar, pantalla completa y anterior/siguiente entre las fotos del mismo chat o correo (flechas). Videos
   y audios con el reproductor de la app. `.txt`, `.csv` y `.log` tal cual (si no es UTF-8 se lee como lo guarda
   Excel, Windows-1252; de uno muy grande se ve el principio, 2 MB). Word, Excel y lo demás dicen que no se pueden ver
   aquí y ofrecen «Abrir con Windows», que también está arriba para todo. El correo original (.eml) sigue abriendo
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
5. **Whisper (whisper.cpp) en este PC, sin internet**: `instalar.cmd` copia `local\whisper` (ignorada por git:
   `bin\whisper-cli.exe` con sus DLL y el modelo `ggml-large-v3-turbo-q5_0.bin`, 574 MB) a `programa\whisper\`. La
   app lo busca en `whisper\` junto a su ejecutable; si no está, no pasa nada a texto y Configuración → Audios a texto
   lo dice. Para probar a mano se puede apuntar a otra carpeta con la variable `TABLERO_WHISPER`. Se llama en español
   (`-l es`), sin ventana, con prioridad «por debajo de lo normal» y la mitad de los núcleos (máximo 8), dentro del
   «trabajo» de Windows de la app (se cierra con ella). Un audio tiene hasta 1 hora.
6. **Las notas de voz de WhatsApp (Ogg Opus) se convierten en Rust antes de Whisper**: se probó y `whisper-cli` no
   las lee («failed to read audio data»; solo lee wav, mp3, flac y Ogg Vorbis). Se pasan a WAV de 16 kHz mono con dos
   librerías de Rust puro, `ogg` (BSD-3) y `opus-decoder` (MIT o Apache-2.0; pasa las 12 pruebas oficiales de Opus),
   sin ffmpeg ni código en C. El WAV va a un archivo temporal que se borra al terminar (también si se cierra la app a
   mitad). Lo que no es Opus se le pasa a Whisper tal cual.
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
