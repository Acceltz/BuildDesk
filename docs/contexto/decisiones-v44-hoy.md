# 0.4.4 · decisiones del agente «hoy» (anchos, Descartar, nivel de remitente, menús)

Se numeran al juntar. Cada una con su porqué.

1. **Anchos ajustables con un solo archivo, por clase** (`ui/anchos.js`; pedido: «permite que pueda cambiar los anchos
   de las tablas y los espacios excepto la barra lateral»). Se arrastra el borde: entre las columnas de cada `.mail`
   (Correo con sus tres columnas, WhatsApp con la lista, la conversación y el panel de Claude, la sección Claude), el
   borde izquierdo de la barra de Claude (Ctrl+J), el del cajón de la ficha y el borde derecho de cada título de
   columna de toda tabla de la vista y del cajón (Hoy, Registro, Contratos, Sistema, Listas…). El menú de la izquierda
   no se mueve. Ninguna vista tiene un arreglo propio: el archivo mira las clases (`.mail`, `table`, `#barra-claude`,
   `#cajon`) y una lista de columnas «de lado» (`mfilters`, `mlist`, `claude-panel`); la otra columna llena el resto.
   Porque así una vista nueva queda ajustable sin tocar nada.
2. **Dónde se guarda:** en el almacenamiento de la pantalla (`localStorage`, `builddesk.anchos`), por panel o tabla y
   por columna (la columna se reconoce por su id, su clase de lado o el texto de su título, no por su posición: así
   una columna que aparece o desaparece, como «Responsable» en Hoy, no corre los anchos de las demás). Sigue igual
   después de una actualización (es la misma carpeta de WebView2). Si falta o viene dañado, todo queda de fábrica.
   Doble clic en el borde vuelve al ancho de fábrica de esa columna.
3. **Topes:** una columna de un panel no baja de 150 px y la que llena el resto conserva 280 px; la barra de Claude va
   de 260 px a lo que deje 420 px para la vista; el cajón, de 360 px al 94 % de la ventana; una columna de tabla, desde
   48 px (una tabla más ancha que su tarjeta se desplaza dentro de ella, como siempre). Un ancho guardado que no cabe en
   una ventana más chica se achica en proporción, y si ni así cabe se deja el de fábrica. Con la ventana angosta, las
   reglas de siempre (columnas que se esconden) siguen mandando: el ancho guardado de una columna vale cuando esa
   columna se ve. Porque «Nada se sale de la pantalla» sigue valiendo a cualquier tamaño.
4. **En reposo no trabaja** (n.º 711): solo revisa cuando aparece una tabla o un panel, cuando un panel cambia de
   columnas o cuando cambia el tamaño de la ventana, una vez por cuadro, y nada con la ventana minimizada.
5. **Sistema › Registro:** la columna «Quién» va en una sola línea (pedido: «aparece "buildesk" pero la k en una fila
   debajo»). Es su ancho de fábrica; además se puede ensanchar como toda tabla.
6. **«Descartar» en Hoy** (pedido: «añade una opcion de descartar en la pestaña de hoy para los pendientes»): un botón
   junto al ✓ en cada fila que es un correo o un chat (también las que pone el Claude principal). Saca la fila de Hoy
   sin contarla como hecha; en Correo y en WhatsApp todo sigue igual. Es una marca nueva, `descartado`, en la misma
   tabla de «Ya está», «Terminado» y «Archivar» del resumen del día (migración 0045, que rehace la tabla para aceptar
   ese estado). No se usó «Archivado»: una decisión anterior dice que archivar en el resumen no saca de Hoy. Las
   propuestas de Claude no tienen «Descartar»: ya tienen su «No» en Claude › Propuestas.
7. **Si llega algo nuevo, vuelve** (decidido con criterio de interventor: un mensaje nuevo pide atención). Un chat
   descartado vuelve solo a Hoy cuando otra persona escribe algo que pide respuesta (la regla de siempre de «Ya está»);
   un correo nuevo, aunque sea de la misma conversación, es otra fila y sale.
8. **Deshacer y ver lo descartado:** al descartar sale un aviso con «Deshacer». Debajo de la tabla, plegado,
   «Descartados (N)» lista lo de los últimos 30 días que sigue fuera de Hoy, con «Devolver a Hoy». Deshacer solo quita
   la marca de descartado: si después se marcó «Terminado», no la toca. Para Claude quedan `datos::hoy::descartar`,
   `deshacer_descarte` y `descartados`.
9. **«Nivel del remitente»** (pedido: «permiteme cambiar los remitentes de nivel por si se clasificaron mal»): en el
   correo abierto (junto a Contrato y A cargo de) y con el clic derecho en la lista («Nivel de este remitente» › P1 a
   P4 o «Como lo decida BuildDesk»). No es una forma nueva: es la regla del remitente de siempre (tabla `reglas`, tipo
   remitente, con prioridad y sin contrato), así que vale para lo que llegue sin tocar la clasificación. Se deja una
   sola regla de nivel por remitente (las de antes quedan apagadas, como «Quitar»).
10. **Qué correos cambian:** los de ese remitente que siguen por hacer (sin leer, leídos o pospuestos); los hechos no.
    «Como lo decida BuildDesk» quita la regla y los vuelve a clasificar con las reglas de siempre, leyendo el correo
    original (si el original ya no está, con lo guardado en la base: remitente, asunto y texto). La razón que se ve es «regla del
    remitente», la misma que pone BuildDesk a lo que llega.
11. **El nivel fijo manda sobre otra regla del mismo remitente con contrato** (`correo::clasificar`): si no, una regla
    vieja «contrato y P1» de ese remitente taparía la P3 que el usuario acaba de escoger.
12. **Deshacer el nivel:** el aviso trae «Deshacer», que vuelve la regla y cada correo a como estaba (solo los que
    nadie cambió después). Si el nivel de ese remitente ya se cambió otra vez, no deshace y lo dice. Sistema ›
    Etiquetas › Reglas de contrato muestra debajo «Remitentes con nivel fijo» con «Quitar» (que es «Como lo decida
    BuildDesk»: también reclasifica lo por hacer, a diferencia de «Quitar» en la lista de reglas, que solo vale para lo
    que llegue). Para Claude quedan `datos::nivel::nivel_remitente`, `deshacer_nivel` y `remitentes_con_nivel`.
13. **Menús que se cierran solos** (pedido: «Cuando de click fuera de la ventana de filtros me cierre ese menu de
    filtros»): una sola regla en `marco.js` para todos los desplegables. El botón que abre uno lleva
    `data-desplegable`, `aria-controls` y `aria-expanded`; un clic fuera del botón y de lo que abre, o Esc, lo cierra
    (Esc cierra el menú y no también el panel de atrás). La usan «Crear» y «Filtros» de Correo; el menú del clic
    derecho ya se cerraba así. Un desplegable nuevo solo pone esos tres atributos.
