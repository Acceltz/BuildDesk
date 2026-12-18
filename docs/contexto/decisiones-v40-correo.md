# Decisiones de la versión 0.4.0, Correo, Sistema y WhatsApp

Se juntan en `08-decisiones.md` al cerrar la versión (con su número). Rama `v040-correo`, sobre `v040-base`; sin
migración (lo nuevo se lee de tablas que ya existían).

## Correo

1. **Correo › Bandeja como en el prototipo, en tres columnas** (`ui/correo.js`, `ui/correo.css`): a la izquierda las
   cuentas, los niveles y los demás filtros; en el medio las vistas de arriba y la lista; a la derecha el correo
   abierto. «Radicados» es la segunda pestaña y dice «En construcción». `verCorreo`, `itemCorreo`, `recargarCorreo` y
   `abrirCorreo` salieron de `app.js` a `correo.js`; lo que comparten con otras partes (`cajon`, `formularioCorreo`,
   `responderCorreo`, `cargarImagenes`…) sigue en `app.js`.
2. **Las vistas de arriba de la lista** son las que tienen datos de verdad: Todo, De personas, Urgentes (P1), Piden algo
   (P2), Con plazo, Sin contrato (lo mismo que Hoy › Por revisar: una pregunta abierta de contrato), Notificaciones (lo
   automático) y Enviados. «Boletines» no va aparte: son el nivel P4. Cada vista muestra cuánto falta por hacer.
   «Sin contrato» se esconde si el filtro «Contrato» tiene uno puesto.
3. **Niveles con casillas (P1 a P4) y «Mostrar hechos».** De entrada, P1, P2 y P3 (P4 son boletines y ruido, como en
   el prototipo) y «Mostrar hechos» prendido (n.º 420: lo hecho queda en la lista, atenuado). Lo enviado no tiene
   nivel y pasa siempre; para verlo solo está «Enviados». Apagar «Mostrar hechos» saca los hechos (lo enviado sigue).
   En «Etiqueta» siguen «✓ Hecho» y «Por hacer». Lo que llega de Hoy o de Personas con un filtro de antes abre «Todo»
   con los cuatro niveles, para que no se esconda nada.
4. **El filtro se hace en la base**, con la consulta de siempre (`correo::consultas::correos`) más dos filtros nuevos:
   `prioridades` (varios niveles a la vez) y `vista` («plazo», «sin_contrato», «enviados»). Lo de la pantalla está en
   `datos::bandeja` (comando `bandeja`), con su prueba. El orden sigue siendo el de la fecha, lo más nuevo arriba (el
   prototipo ordenaba por nivel; aquí el nivel se ve en cada fila y se filtra con las casillas).
5. **Los números** (de cada vista, de cada nivel y de cada cuenta) cuentan lo recibido que falta por hacer, dentro del
   filtro «Contrato». Los de las vistas y los niveles siguen la cuenta escogida; los de las cuentas no. El contador de
   Correo en el menú son los P1 por hacer, como antes.
6. **Los plazos en días hábiles** («2 d hábiles», «vence hoy», «vencido (1 d háb.)»), con el calendario de festivos de
   BuildDesk, calculados en la base (`habiles`). Rojo hasta 3 días, amarillo hasta 10, verde más.
7. **Las cuentas, agrupadas por su contrato**, con un buscador por cuenta o contrato (si hay más de 3). Tocar el nombre
   del contrato del grupo pone ese contrato en el filtro de arriba (otra vez lo quita). Las cuentas de varios
   contratos van al final en «Varios contratos».
8. **El filtro «Contrato» de arriba y el de Correo son uno solo** (arreglo pedido): Correo lee el de arriba cada vez
   que se pinta, y el «Contrato» de la columna izquierda (y el grupo de cuentas) lo cambia con `ponerContrato()`, que
   pone el de arriba, la tira y vuelve a pintar. Ya no hay un filtro de contrato propio de Correo que se pueda quedar
   distinto.
9. **El correo abierto** tiene lo de siempre (Hecho con E, Responder con R, Correo web, Original, Borrar, contrato, a
   cargo, etiquetas, nota, correo con formato, fotos y adjuntos) con el aspecto del prototipo: la cuenta en la línea
   de arriba, Obra o Interventoría, y un cuadro «Por qué está aquí» con el nivel y su razón, el contrato y su razón y
   el plazo. Las flechas, J/K, E y R siguen igual; el clic derecho de la lista también.
10. **Con la ventana angosta (menos de 1250 px) o con la barra de Claude abierta (menos de 1800 px)** la columna de
    filtros no cabe: se esconde y sale encima con el botón «Filtros», al principio de las vistas.

## Sistema

11. **Sistema son pestañas** (`ui/sistema.js`), como en el prototipo, y cada una junta partes de la Configuración de
    antes (las mismas funciones; si son varias, en píldoras):
    - **Cuentas:** Correo (las cuentas), WhatsApp (los números) y General (correo, Microsoft 365, respaldo diario).
    - **Claude:** todo lo de Claude (leer, conectarlo, Vigilante, modelos, carpetas). «Hecho por Claude» sigue en la
      sección Claude, junto a las conversaciones, que es donde se usa.
    - **Envío:** el interruptor (lo toca solo el usuario) y el envío poco a poco.
    - **Etiquetas:** Etiquetas y sus reglas, y Reglas de contrato.
    - **Avisos:** Avisos de Windows, y Visor y audios a texto.
    - **Espacio y respaldos:** Espacio en disco (con borrar lo viejo), Respaldos (con la copia a otro disco) y
      Exportar (con la copia completa).
    - **Auditoría:** la de verdad (ver 12).
    - **Usuarios y permisos** y **Costos y plazos:** «En construcción».
12. **Auditoría** muestra la tabla `auditoria` (comando `auditoria`, `datos::auditoria`, las 1000 más nuevas), que ya
    existía y nadie puede cambiar ni borrar (lo cuidan dos disparadores de la base). Vistas: Todo, Lo que hizo usted,
    Lo que hizo Claude, Lo que salió y BuildDesk, y un buscador. Cada acción va en palabras; una que no tiene
    traducción sale con su nombre.
13. **Todo enlace de antes lleva a su pestaña.** `estado.conf` sigue diciendo la parte, y `ir("configuracion")`,
    `ir("sistema")` e `ir("config")` abren la pestaña que tiene esa parte (en `ALIAS_VISTA`, sin tocar marco.js).
    Ctrl+, abre Sistema en la última parte vista. La barra de Claude sigue sin salir en Sistema (`enSistema()`).
    La paleta ofrece cada pestaña y cada parte («Sistema › Respaldos»).
14. **Los textos que decían «Configuración → X»** ahora dicen dónde está: «Sistema › Envío», «Sistema › Cuentas ›
    WhatsApp», «Sistema › Espacio y respaldos»… Quedan igual los de Windows y Claude Desktop (su propia
    «Configuración») y los textos que arman los archivos de Rust (acciones de Claude, comentarios), que se cambian en la
    0.4.1 si hace falta.

## WhatsApp

15. **WhatsApp cambia solo de aspecto** (`ui/correo.css`): los filtros de Chats en un segmento, la cabecera con fondo
    de panel. Listas y Personas ya eran tarjetas y tablas como el prototipo. El panel del chat, el clic derecho, la
    cola, las listas con su agente, los stickers y el visor no cambiaron.
16. **Chats respeta el filtro «Contrato»** (solo los chats de ese contrato; `ui/whatsapp_vista.js` la suma a
    `vistasConContrato`). Listas y Personas no tienen contrato: la tira del marco dice que muestran todo.

## Pruebas

17. `tests/pantalla.rs` suma `sistema_en_pestanas_sin_perder_ninguna_parte`: los archivos nuevos van después de
    `app.js`, cada una de las 12 partes está en una sola pestaña y tiene quién la pinte, todo `estado.conf = "…"` y
    `data-ir-conf` nombra una parte que existe, Radicados es una pestaña de Correo y ningún archivo mira ya
    `estado.vista === "configuracion"`.
