# Decisiones de la versión 3: el celular por cable (paso 4.6d, mitad «cable»)

Para numerar al juntar en `08-decisiones.md`.

1. **ADB dentro del programa, sin adb.exe.** El plan decía «la app trae adb (platform-tools de Google)», pero eso es
   un programa externo y la meta del usuario es que todo corra dentro del Tablero. Se usa la librería `rsadb`
   (Rust puro, MIT o Apache-2.0), que habla ADB directo con el celular por USB, como `adb pull`. No se descarga ni
   se lanza ningún programa: no hay ventana de consola.

2. **`rsadb` y no `adb_client`.** `adb_client` (MIT, la más conocida) usa libusb para el USB, que es LGPL y quedaría
   metida dentro del programa (y necesita compilar C); `09-licencias` dice que todas las librerías permiten uso sin
   publicar el código propio. `rsadb` usa `nusb` (Rust puro), que en Windows habla con el controlador WinUSB que
   trae Windows. Riesgo: `rsadb` es nueva (0.1.1). Lo que hace con el celular está en `crates/whatsapp/src/cable.rs`
   detrás de una puerta propia (`Puerta`), así que cambiarla por otra librería toca un solo archivo.

3. **El controlador de Windows.** Muchos celulares Android recientes (desde Android 9, más o menos) le piden a Windows el controlador WinUSB para la
   depuración USB y funcionan sin instalar nada. Si el PC tiene el controlador del fabricante (por ejemplo, el de
   Samsung), el Tablero no puede usar el celular: lo dice en español y la pantalla explica cómo cambiarlo a
   «Dispositivo USB WinUSB» en el Administrador de dispositivos. Esto no se pudo probar sin el celular real.

4. **La llave de este PC va cifrada con DPAPI en `claves\cable-adb.bin`**, como las claves de correo
   (`nucleo::claves`): solo la abre la misma cuenta de Windows en este PC. Si alguien copia la carpeta de datos, no
   se lleva una llave con la que el celular lo dejaría entrar sin preguntar. Se crea la primera vez; si la guardó
   otra cuenta de Windows o se dañó, se hace otra y el celular vuelve a preguntar una vez. Nunca va al repositorio;
   sí va en los respaldos (copian `claves\`), pero cifrada. Así el celular pregunta «¿Permitir depuración USB?» una
   sola vez si el usuario marca «Permitir siempre». El nombre que el celular muestra para este PC es `tablero@obras`
   (nada del PC ni del usuario).

5. **Se espera hasta 60 s a que el usuario toque «Permitir»**; si no, se vuelve a preguntar solo. La búsqueda del
   celular sigue sola cada 2 s hasta 10 minutos; luego para y pide tocar «Buscar el celular» otra vez. Cada intento
   de conectar tiene un plazo (90 s): si el celular no contesta ni el saludo (adb «offline», celular reiniciando),
   se suelta el USB, se dice «El celular no responde…» y se sigue buscando. Mientras busca o espera que acepte hay
   botón «Dejar de buscar».

5b. **Lo que se arregla solo no detiene la búsqueda.** Un corte del USB (el celular se vuelve a presentar cuando el
    usuario cambia el modo del cable a «Transferir archivos», que es lo que pide el paso 3) cuenta como «todavía no
    hay celular». Otro programa con el celular, el controlador de Windows o un tiempo vencido se muestran y se sigue
    buscando: al cerrar el otro programa o cambiar el controlador conecta solo. Solo para con lo que no se arregla
    así (dos celulares conectados, la llave de este PC).

5c. **«Desconectar» corta de verdad.** Cierra la conexión para todos (también la copia que tiene la otra mitad
    mientras trae: falla y borra su `.parcial`) y suelta el USB, así una búsqueda nueva no choca con el propio
    Tablero. Si el usuario deja de buscar justo cuando el celular acepta, esa conexión también se corta. La barra de
    avance desaparece al terminar, al fallar o al soltarse el cable.

6. **Solo se lee la carpeta de WhatsApp.** Las rutas son relativas a `/sdcard/Android/media/com.whatsapp/WhatsApp`
   (o a `/sdcard/WhatsApp` si el celular solo tiene la vieja); una ruta con `..`, `\`, `:` o un carácter nulo se
   rechaza antes de pedirle nada al celular. Nunca se escribe en el celular. La regla de rutas es una sola
   (`celular::partes`), la misma para la carpeta copiada a mano y para el cable.

7. **Traer un archivo grande:** antes se mira el espacio libre (`nucleo::disco::espacio`): si después de traerlo
   quedarían menos de 2 GB (lo mismo que detiene las descargas, 4.6a), no se trae y se dice cuánto pesa y cuánto
   queda. Se trae por tandas de 64 KB (no se carga en memoria), se escribe en `<archivo>.parcial` y solo al llegar
   completo (mismo tamaño que dijo el celular; si llega menos es «incompleto», si llega más es que WhatsApp la estaba
   cambiando) se le pone el nombre bueno; si se suelta el cable no queda nada a
   medias. Cada 4 MB se avisa cuánto va, y el cajón lo muestra.

8. **La pantalla:** botón con un celular junto a «Importar» en WhatsApp, que abre el cajón «Traer historial del
   celular por cable» con tres pasos (prender la depuración USB, prender la copia cifrada de extremo a extremo con
   la clave de 64 dígitos y hacer una copia ahora, conectar y aceptar), el estado (buscando / esperando que acepte /
   conectado: modelo), si está la copia `msgstore.db.crypt15` (tamaño y fecha) o qué falta, y «Si no lo
   encuentra». Cerrar el cajón no desconecta (la otra mitad puede estar trayendo); «Desconectar» sí.

9. **Para juntar con la otra mitad (v3-copia-cifrada):**
   - Rust: `crate::datos::cable::celular() -> R<Box<dyn whatsapp::celular::Celular>>` en `apps/escritorio`
     da el celular conectado (o el error «Conecte primero el celular por cable…»). Sus métodos bloquean: llamarlos
     en `spawn_blocking`. El avance de `traer` se ve solo en el cajón del cable.
   - Pruebas sin celular: `whatsapp::cable::de_mentira(&[("Databases/msgstore.db.crypt15", bytes)])` da un `Cable`
     de mentira con esos archivos.
   - Pantalla: si existe la función JS `escogerChatsCelular()`, el cajón muestra «Seguir: escoger los chats» cuando
     está conectado y está la copia cifrada. La otra mitad solo tiene que definir esa función.

10. **Copia `.crypt15` no siempre es de clave de 64 dígitos.** WhatsApp también hace `.crypt15` cuando la copia de
    extremo a extremo usa contraseña (la clave queda en los servidores de WhatsApp y no se puede abrir aquí). El
    cable no lo puede distinguir; lo dice la otra mitad al intentar abrirla. Las copias `.crypt14` o anteriores
    (sin extremo a extremo) no se pueden abrir: el cajón pide prender la copia cifrada.

11. **`rsa` 0.9 tiene un aviso conocido (RUSTSEC-2023-0071, Marvin)** sobre medir tiempos al descifrar por la red.
    Aquí solo se firma un número de 20 bytes que manda el celular por el cable: no aplica.
