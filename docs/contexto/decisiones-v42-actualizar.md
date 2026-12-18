# Decisiones de la 0.4.2: actualizarse solo desde GitHub (paso 4.9)

Lo pidió el usuario (2026-12-18): «se actualiza solo pero hay un botón en configuración para avisar y yo tocar
actualizar». Para numerar al juntar.

1. **De fábrica se actualiza solo; en Sistema › General › Actualizaciones se puede cambiar a «Avisar y yo toco
   Actualizar».** Se guarda en `config.toml` como `[actualizar] modo = "solo" | "avisar"`. Un modo raro escrito a
   mano vale «solo». Por qué: es lo que pidió el usuario; quien no sabe de programas recibe los arreglos sin hacer nada.

2. **El modo se guarda sin reabrir BuildDesk** (`Config::guardar_actualizar`, que lee config.toml y cambia solo esa
   línea, como el horario del envío o los modelos de Claude). Por qué: `guardarConfig` reabre BuildDesk y cambiar
   este ajuste no lo necesita; igual no pisa ningún otro ajuste porque lee el archivo antes de guardar.

3. **Cuándo se revisa:** a los 2 minutos de abrir BuildDesk y luego cada 6 horas, más el botón «Buscar ahora». Se
   pide `https://github.com/Acceltz/BuildDesk/releases/latest/download/latest.json` (la última versión publicada).
   Sin internet, con el repositorio todavía privado (GitHub responde 404) o con cualquier otro problema, falla callado:
   una línea en `registro\app.log`, el porqué en Sistema, y se intenta la vez siguiente. Por qué: así no hace ruido
   al abrir y no gasta internet de más.

4. **Firma propia, sin certificado de pago:** cada versión lleva una firma Ed25519 sobre «BuildDesk, la versión, el
   sha256 del zip y las notas». La llave **pública** va dentro del programa (`apps/escritorio/llave-actualizar.pub`);
   la **privada** nunca va al repositorio: la crea una vez `tools/llave_actualizar.py` en `local\llaves\` (la carpeta
   `local` está fuera de git). En el programa se revisa con `ed25519-dalek` (Rust puro, BSD-3); al publicar se firma
   con Ed25519 en Python puro (la implementación de referencia del RFC 8032), sin instalar nada. Por qué: un
   certificado de Windows cuesta cada año; la firma propia protege lo mismo para la actualización (nadie que no tenga
   la llave puede hacer pasar un programa por BuildDesk, aunque tome el repositorio o la descarga). Como la firma
   cubre también la versión y las notas, nadie puede servir un zip viejo como si fuera nuevo ni cambiar lo que dicen
   las notas.

5. **Si se pierde la llave privada, las copias instaladas ya no aceptan actualizaciones** hasta que se instale a mano
   (bajando el zip y cambiando los dos .exe) una versión que traiga la llave nueva. Por eso el usuario debe guardar
   una copia aparte de `local\llaves\actualizar.llave` (por ejemplo en una USB guardada). El script no reemplaza una
   llave que ya existe.

6. **Qué se acepta:** solo una versión mayor que la instalada (nunca igual ni menor), con firma válida, con el zip
   por https (http solo hacia este mismo PC, para las pruebas), del sha256 firmado y con los dos programas
   (`BuildDesk.exe` y `builddesk-consola.exe`) en su raíz. La firma se revisa antes de bajar nada; con otro sha256 o
   un zip sin los dos programas se borra lo bajado y se anota el porqué. Hay topes (256 KB la descripción, 600 MB el
   zip) para que nada de internet llene el disco.

7. **Dónde se baja:** en `datos\temporal\actualizar` (nunca en el temporal de Windows). El zip se guarda hasta que la
   versión se pone (si BuildDesk se reabre antes, no se vuelve a bajar: se revisa otra vez y se usa); los dos
   programas se sacan a `datos\temporal\actualizar\<versión>`. Lo de versiones anteriores se borra. Como la limpieza
   de `datos\temporal` borra lo de más de un día, si pasa más de un día sin cerrar la versión se baja otra vez.

8. **Cómo se pone (modo «solo»): al cerrar BuildDesk.** Primero se decide, con la base abierta, si toca (hay una
   versión lista y la cola de envío no está ocupada); luego se detiene el servicio como siempre, que deja su respaldo
   final de la base (`nucleo::respaldo`). Solo si el servicio se cerró bien **y** quedó ese respaldo hecho al cerrar,
   se cambian los programas: los nuevos se copian al lado como `.nuevo`, los que están en uso se cambian de nombre a
   `.viejo` (Windows deja cambiar el nombre de un .exe abierto, también `builddesk-consola.exe` si lo tiene abierto
   Claude Desktop como conector) y los nuevos quedan en su sitio. Al abrir la vez siguiente se borran los `.viejo`
   (si uno sigue abierto, se deja para la próxima; el siguiente se llama `.2.viejo`). No se vuelve a abrir solo: el
   usuario lo cerró.

9. **Nunca un BuildDesk a medias:** si algo falla en cualquiera de los pasos, se deshace lo hecho en orden inverso y
   quedan los programas de antes; se anota y se intenta al cerrar la vez siguiente. Los datos (`datos\`: base,
   claves, WhatsApp vinculado, cuentas de correo) no se tocan nunca; el conector de Claude sigue en el mismo sitio y
   con el mismo nombre.

10. **Modo «avisar»:** al encontrar una versión, arriba aparece «Hay una versión nueva (X.Y.Z)» con «Qué trae» (las
    notas), «Actualizar» y «Ahora no» (la esconde hasta que llegue otra versión). En Sistema › General ›
    Actualizaciones también está el botón. Al tocarlo, BuildDesk se cierra en orden (como al salir), pone la versión y
    se vuelve a abrir solo, sin ventana de cmd (`CREATE_NO_WINDOW`). Si no se pudo poner, se vuelve a abrir el de
    antes. En modo «avisar» nunca se pone sola al cerrar.

11. **No se interrumpe el envío:** si la cola de envío está mandando un mensaje o hay un «¿Salió?» sin responder, la
    versión no se pone (al cerrar, se deja para la próxima vez y Sistema dice por qué). Con «Actualizar», si se está
    enviando, se espera hasta 3 minutos a que salga; con un «¿Salió?» sin responder se le pide responderlo primero.

12. **Las migraciones** de la versión nueva corren solas al abrirla, como siempre (con su respaldo
    «antes-de-actualizar» de la base).

13. **Notas de la versión:** `tools/publicar.py` las toma de la columna «Qué» de la fila de esa versión en la tabla
    del `00-LEEME-PRIMERO.md` (sin negritas, código ni números de decisión). Sin esa fila no publica. Por qué: es el
    resumen en español sencillo que ya se escribe para cada versión.

14. **`tools/publicar.py`:** antes de compilar revisa que la llave privada sea la de la pública que va en el programa
    (si no, las copias instaladas no aceptarían la versión) y que estén las notas; después del zip lo firma, escribe
    `latest.json` (versión, notas, dirección del zip, sha256, firma), lo revisa con la misma búsqueda de rastros del
    PC, y sube los dos a la versión de GitHub. `--prueba` hace todo sin subir; `--llave CARPETA` usa otra llave (para
    probar; con `--prueba` una llave distinta solo avisa).

15. **Para probar sin la llave real:** solo en la copia de pruebas (debug), `TABLERO_ACTUALIZAR_BASE` y
    `TABLERO_ACTUALIZAR_LLAVE` cambian la dirección y la llave; el programa instalado (release) no las mira. Las
    pruebas de Rust usan un GitHub de mentira (wiremock en 127.0.0.1), llaves de prueba y programas de mentira.

16. **Lo que debe hacer el usuario (una vez, antes de instalar la 0.4.2):** crear la llave
    (`python -I tools\llave_actualizar.py` en la carpeta del repositorio), guardar en git la llave pública que queda en
    `apps/escritorio/llave-actualizar.pub`, guardar una copia aparte de la privada, y hacer público el repositorio
    (con el repositorio privado GitHub no deja bajar `latest.json` sin sesión). Una copia instalada sin llave dice en
    Sistema «Esta copia de BuildDesk no tiene la llave de las actualizaciones» y no se actualiza sola.
