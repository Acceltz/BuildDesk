# Decisiones de la 0.4.1, parte «pantalla» (quitar lo repetido en `apps/escritorio/ui`)

Para numerar al juntar. Esta versión no agrega funciones: solo quita lo repetido y arregla lo que se encontró.

1. **CSS que nadie usa, fuera** (informe 1.2). Se quitaron de `app.css` las clases que ninguna pantalla pinta desde
   la 0.4.0: `.fila` y lo suyo, `.hoy`, `.hoy-lado`, `.kpi`, `.kpis`, `.kpi-t`, `.g4`, `.plazo .dia-p`, `.lista-cab`,
   `.actions`, `.conf-nav`, y también `.conf` y `.saludo` (la Configuración de antes y el saludo viejo de Hoy, que
   tampoco se usan). Se revisó con búsqueda en `ui/` y en el HTML que arma Rust. Los `doc-*` de `documentos.css` no
   se tocan: los escribe Rust. El selector `.fila` de las flechas del teclado también salió.

2. **Sistema: sus pestañas las pone solo `sistema.js`** (1.3). En `marco.js` la sección Sistema empieza sin pestañas
   (`pestanas: []`) y `ALIAS_VISTA` ya no trae `sistema` ni `config`: los tres nombres de antes («configuracion»,
   «sistema», «config») los pone `sistema.js`, que los llevaba a la pestaña de la parte. Se quitaron
   `verConfiguracion` y `vistas.configuracion`, que nadie usaba porque `ir()` pasa siempre por el alias. Por qué: había
   dos lugares que decían lo mismo y uno pisaba al otro. La prueba `pantalla.rs` ahora acepta esos alias de
   `sistema.js`.

3. **`whatsapp_vista.js` borrado** (1.4). Era una sola línea (`vistasConContrato.add("whatsapp")`): «whatsapp» va ya
   en la lista de `marco.js`. Hay que quitarlo también de CLAUDE.md (Estructura), que lo nombra (parte «docs»).

4. **Una sola forma de abrir un chat: `irAlChat(id, extra)`** (1.5, en `app.js`). Quita los filtros que lo podrían
   esconder (marca, etiqueta, búsqueda y también el número, que antes solo quitaba «Importar») y deja `hasta` vacío
   salvo que se pida (Buscar lleva al mensaje). La usan el aviso de Windows, Buscar, Propuestas, el borrador para otro
   chat, Hoy, Contratos, Personas, Claude e «Importar chat». En «Importar», el chat ahora se abre desde el último
   mensaje: antes podía quedar el `hasta` de una búsqueda vieja y abrir el chat en otro punto.

5. **Una sola forma de ir a una parte de Sistema: `irSistema(parte)`** (1.6, en `sistema.js`). Reemplaza los
   `estado.conf = "…"; ir("configuracion")` de app.js, avisos.js, barra.js, claude.js, espacio.js, listas.js,
   marco.js, numeros.js, vigilante.js y hoy.js. Sin parte (Ctrl+,) abre la última que se vio. La prueba revisa que cada
   `irSistema("…")` nombre una parte que existe.

6. **Tamaños: una sola función, con coma decimal y GB** (1.7, decidido): `tamano(n)` en `app.js` da «850 B»,
   «12 KB», «1,5 MB», «2,3 GB», como se escribe en Colombia. Reemplaza la `tamano` de antes («1.5 MB», con punto), la
   de documentos.js y `tamanoGrande` de espacio.js. Cambio visible pequeño: donde decía «1.5 MB» ahora dice «1,5 MB»,
   y un archivo de menos de 1 KB dice «850 B» en vez de «1 KB».

7. **Fecha larga: una sola función, `diaLargo(fecha, anio)`** (1.7). «jueves, 18 de diciembre» (con `anio`: «18 de
   diciembre de 2026», la forma que ya tenía el historial). Si recibe un día «AAAA-MM-DD» le pone el mediodía antes de
   leerlo, para que la zona horaria de Colombia no lo corra al día anterior. Reemplaza `dia` (app.js), la de cola.js,
   correo.js, marco.js (`restanPlazo`), `diaResumen` (resumen.js) y la de historial.js.

8. **«Configuración →» en los comentarios de JS pasa a «Sistema ›»** (1.11). Se dejaron los de Windows
   («Configuración → Sistema → Notificaciones»), Claude Desktop y el iPhone, que son de esos programas.

9. **`esPersonal(nombre)`** (2.4, parte JS, en `app.js`): ¿es la etiqueta Personal?, sin mirar mayúsculas ni
   espacios de más, como `es_personal` de Rust. La usan menu.js, app.js (2), visor.js y listas.js. Antes visor.js y
   menu.js no recortaban espacios: «Personal » no contaba. Personal no puede tener subetiquetas, así que basta el
   nombre.

10. **Valores de fábrica copiados de Rust** (2.10). La pantalla no recibe de ningún comando la espera más larga de la
    cola (240 minutos, `ESPERA_MAXIMA`) ni la lista de modelos (`MODELOS`). Sin tocar Rust, en `cola.js` el 240 quedó
    en un solo lugar (`COLA_ESPERA_TOPE`, con el nombre de la constante de Rust al lado; Rust la vuelve a revisar al
    guardar). La lista de modelos de `orquestador.js` se queda: lleva además el nombre y la explicación de cada uno,
    que son textos de la pantalla. Queda anotado para Rust (ver informe): mandar los dos valores en un comando.

11. **La config guardada de dos formas: sí pasaba, y se arregló en la pantalla** (2.10). `guardar_config` guarda
    config.toml entero con la copia que la pantalla leyó al abrir la parte de Sistema; `guardar_modelos`,
    `cola_guardar_horario`, los avisos y «Bajar archivos solos» guardan solo su campo, sin reabrir. Probado por CDP en
    una carpeta de prueba: con una copia leída antes, guardar el horario (7 y 9 minutos) y el modelo del resumen
    (Sonnet), y después guardar la copia entera (como lo hacían las pantallas) dejó config.toml otra vez con 2 y 6
    minutos y el modelo de fábrica: lo guardado por el otro camino se perdió. Caso real en la pantalla: Sistema ›
    Envío tiene en la misma página «Guardar horario» y «Prender/Apagar el envío»; cambiar el horario y luego el
    interruptor deshacía el horario. Arreglo: `guardarConfig(cambiar)` en `app.js` vuelve a pedir la config justo antes
    y le pone solo lo que esa pantalla cambia; lo usan las 7 llamadas (Claude «leer» y «Buscar Claude Code», motor de
    WhatsApp, envío, General, copia externa de respaldos y «Abrir los PDF con Windows»). Probado de nuevo: el horario
    y el modelo se quedan. No hizo falta tocar Rust.

12. **WhatsApp › Chats: los números de arriba cuentan con los filtros de la lista** (3.5, decidido). Con un contrato
    escogido arriba o un número propio escogido, «Trabajo (n)», «Personales (n)» y «Sin decidir (n)» cuentan solo los
    chats que pasan esos filtros (la lista entera se pide una vez más solo cuando hay filtro). Sin filtros siguen
    saliendo de `inicio`, que es la misma lista contada. Como solo los chats de trabajo tienen contrato, con un contrato
    escogido «Personales» y «Sin decidir» dicen 0.

13. **Hoy: el `push` de las pestañas se queda** (3.8). No es repetido del todo: `agregarPestana` corre en
    `DOMContentLoaded`, pero el primer `ir("hoy")` de app.js pinta las pestañas antes; sin el `push`, «Gerencia» no
    saldría hasta cambiar de pestaña. Solo se explicó en un comentario.
