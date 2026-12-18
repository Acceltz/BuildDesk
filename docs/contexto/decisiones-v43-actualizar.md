# Decisiones de la 0.4.3, actualizar (volver atrás y «qué cambió»)

Pedido del usuario (lo prometido en el paso 4.9): si la versión nueva no abre bien, BuildDesk vuelve solo a la
anterior; y después de actualizarse, avisa qué cambió. Van en `apps/escritorio/src/actualizar/prueba.rs`, con
retoques en `actualizar.rs`, `main.rs` (bloques «0.4.3 actualizar»), `ui/actualizar.js` y dos líneas de `ui/hoy.js`.

1. **La versión nueva queda «a prueba» hasta que demuestra que abre bien.** Se anota en `datos\actualizar.json` (sin
   migración: es un archivo de `datos\`, escrito por un `.parte` y cambiándole el nombre para que un corte de luz no lo
   deje a medias): la versión, la anterior, cuántas veces se empezó a abrir, desde cuándo y los nombres exactos de los
   dos `.viejo`. Mientras está a prueba, los `.viejo` (los dos programas de la anterior) **no se borran** (antes se
   borraban al abrir, n.º 740) ni se pide reiniciar Claude Desktop por ellos (n.º 774).

2. **«Abre bien»** es: la ventana cargó `index.html` o `clave.html` (se sabe con `on_page_load` de Tauri, sin comando
   nuevo), el servicio arrancó (la carpeta se abrió) y pasaron 60 segundos sin que se cayera. Si el usuario la cierra
   en orden antes del minuto, con la página cargada y el servicio detenido bien, también vale: abrió. Recién ahí se
   quita la marca, se anota como «la última que abrió bien» y se borran los `.viejo`.

3. **Se cuenta al empezar `main`**, antes de abrir la ventana: cada vez que empieza a abrir una versión a prueba suma
   un intento. Como la marca se quita al quedar bien, encontrarla al abrir quiere decir que la vez anterior no quedó
   bien (pánico, salió con error, la cerraron antes de quedar bien o se cayó la ventana). **Dos intentos así seguidos y
   al tercero** vuelve a poner los programas de antes (con la misma forma de poner de siempre, que deshace todo si algo
   falla a mitad, n.º 741), abre la anterior sin ventana de cmd y este sale. La versión queda **descartada**: la
   revisión de GitHub no la vuelve a bajar ni a poner sola (dice «La versión X no abrió bien en este PC: no se vuelve a
   poner sola; se espera una más nueva»), hasta que salga una más nueva. Si se instala a mano y abre bien, deja de
   estar descartada.

4. **Un intento que no es culpa de la versión no cuenta:** si la carpeta de datos estaba tomada por otro BuildDesk (el
   de la otra cuenta de Windows, `ServicioYaCorriendo` al esperar el candado), al cerrar se descuenta. Así abrir tres
   veces mientras la otra cuenta lo tiene abierto no la hace volver atrás.

5. **El aviso**: la anterior muestra arriba, sin ventana de cmd, «La versión X no abrió bien en este PC; volvimos a la
   Y. No se perdió nada.» con «Entendido» (en la misma franja de «Hay una versión nueva» y «Reinicie Claude Desktop»).

6. **Si el programa nuevo no arranca ni hasta `main`** (le falta una DLL, Windows no lo deja correr), nadie puede
   contar ese intento. Se descartó dejar un vigilante esperando la marca de «abrió bien» durante 2 minutos: en el modo
   «solo» la versión se pone al cerrar y el usuario la abre horas o días después, así que el vigilante tendría que vivir
   todo ese tiempo. En su lugar, **la versión anterior la prueba antes de soltar el cambio**, en el mismo cierre: recién
   puestos, corre `BuildDesk.exe --probar-arranque` (responde «BuildDesk X» y sale en seguida, antes de tocar datos o
   abrir ventana) y `builddesk-consola.exe --version`, los dos con `CREATE_NO_WINDOW` y un minuto de espera como mucho.
   Un programa al que le falta una DLL falla justo ahí (Windows no lo carga), igual que al abrirlo después. Si alguno
   no responde, en ese mismo cierre vuelven los de antes y la versión queda descartada, con el mismo aviso. Toda
   versión desde la 0.4.3 tiene que entender `--probar-arranque` (está en `prueba::PROBAR_ARRANQUE`).

7. **La base no se toca al volver.** Se revisó qué hace una versión vieja con una base que tiene una migración que no
   conoce: `MIGRACIONES.run` de sqlx sin `ignore_missing` falla con `VersionMissing` y la app no abre la carpeta; el
   conector (`builddesk-consola mcp`) además se niega a trabajar con una base más nueva que él (`sesion.rs`). Por eso,
   antes de volver se mira si la versión nueva ya puso alguna migración (las que tienen `installed_on` desde que
   empezó la prueba). **Si puso alguna, no se vuelve**: se avisa una sola vez con un cuadro de Windows «La versión X de
   BuildDesk no abrió bien en este PC y no pudo volver sola a la anterior (la versión nueva ya puso al día la base de
   datos). Hay que instalar a mano una versión que funcione. Sus datos no se tocaron.» y se sigue intentando abrir. Lo
   mismo si ya no están los `.viejo` o no se pudo leer la base. No se prendió `ignore_missing`: abrir una base más
   nueva con un programa viejo puede romper datos en silencio, y una migración que falla no deja nada a medias (corre
   dentro de una transacción), así que el caso común (la nueva se cae antes o durante su migración) sí vuelve.

8. **La 0.4.2 no sabe nada de esto** (no deja la marca, no prueba el arranque, no muestra el aviso y volvería a poner
   sola la versión descartada). Para la 0.4.2 → 0.4.3: si al abrir la 0.4.3 encuentra los `.viejo` y nunca había
   abierto bien en este PC, queda a prueba sola (con el `.viejo` más reciente de cada programa). Si hay que volver a una
   anterior de antes de la 0.4.3, además se deja BuildDesk en «Avisar y yo toco Actualizar» (si no, la 0.4.2 la
   volvería a poner sola al cerrar, una y otra vez) y el aviso sale en un cuadro de Windows, porque la 0.4.2 no lo
   sabe mostrar. Instalado a mano con `instalar.cmd` (sin `.viejo`) no queda a prueba: no hay a qué volver.

9. **«BuildDesk se actualizó a la X» en Hoy.** Al abrir una versión distinta de la última cuya tarjeta se cerró, sale
   arriba en Hoy una tarjeta con el título, lo que trae y «Entendido». Sale **hasta que el usuario toque «Entendido»**
   (una sola vez por versión): si cierra sin tocarlo, vuelve a salir la próxima vez, para que no se le pase. Sale
   igual si se instaló a mano (la versión cambió). Recién instalado (sin base todavía) no sale: no hay de qué versión
   venía.

10. **Las notas** son las mismas de `latest.json`: si la versión se puso sola, la anterior guarda en la marca las notas
    firmadas que bajó; si se instaló a mano, salen de la fila de esa versión en la tabla del 00-LEEME, que va dentro
    del programa (`include_str!`), con la misma regla de `tools/publicar.py` (sin negritas, código ni números de
    decisión; la librería `regex`, que ya estaba en el proyecto). Sin fila: «Esta versión trae arreglos y mejoras.». La
    prueba `la_version_de_este_programa_tiene_sus_notas_en_el_leeme` falla si falta la fila de la versión del programa
    (como `publicar.py`, que sin ella no publica): al subir la versión, primero la fila.

11. **«Qué trajo la última versión»** (botón en Sistema › Cuentas › General › Actualizaciones) vuelve a sacar la
    tarjeta en Hoy y lleva allá.

12. **Comando nuevo** `actualizar_entendido` (dentro de `con_clave`): cierra la tarjeta de Hoy (`cambios`) o el aviso
    de la vuelta atrás (`volvimos`).

13. **Para probar sin dos programas distintos** (solo en la copia de pruebas, debug, como `TABLERO_ACTUALIZAR_BASE`):
    `TABLERO_VERSION_PRUEBA` cambia la versión que dice ser el programa (y el BuildDesk que se reabre tras poner una
    versión, o al volver atrás, lleva la que corresponde), y `TABLERO_PRUEBA_CAERSE=<versión>` hace que esa versión se
    caiga al abrir, después de contar el intento. La copia instalada (release) no las mira.
