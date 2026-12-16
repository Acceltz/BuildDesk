# Decisiones de la versión 2 · visor de documentos de oficina

Pedido del usuario (2026-12-15): «si alguien me manda un pdf por correo o por whatsapp lo quiero ver ahi mismo, no
abrir otra herramienta, quiero un visor para los tipos mas comunes de archivo». El visor general (PDF, fotos, video,
audio, texto) lo hace otra parte de la versión 2; esta parte suma lo de oficina. Se numeran al juntar.

- **Word, Excel, PowerPoint y .zip se ven dentro del Tablero, leídos por el mismo programa** (regla 14: nada de
  LibreOffice, Office ni programas aparte). Se leen con librerías de Rust y se muestran «para leer», no idénticos a
  Office: Word con párrafos, títulos, negrita, cursiva, subrayado, tachado, listas con su número o viñeta, tablas
  (celdas unidas a lo ancho y hacia abajo), casillas de listas de chequeo, texto de diagramas (SmartArt), imágenes
  y saltos de página; Excel con una
  pestaña por hoja, letras de columna y números de fila, los valores tal como los dejó calculados Excel (nunca se
  recalcula), fechas día/mes/año, números con coma decimal y celdas combinadas; PowerPoint con cada diapositiva una
  debajo de otra, su título, su texto, sus tablas y sus imágenes (sin el diseño). Encabezados, pies de página,
  notas al pie, comentarios y notas del orador no se muestran (pocas veces importan para leer y harían el visor
  más grande).
- **También**: .doc y .ppt viejos (solo el texto, leído de su estructura interna con `cfb`; si tienen clave, «Abrir
  con Windows»), .rtf (solo el texto), .eml (de quién, para quién, asunto, fecha en hora de Colombia, el texto y los
  nombres de los adjuntos, con la misma lectura del correo del Tablero), y fotos de iPhone (.heic/.heif) pasadas a
  JPEG dentro del programa con `zune-heic` (no se pudo probar con una foto real: no hay de dónde sacar una de prueba
  sin un iPhone; está probado que una dañada no tumba nada). Variantes que se leen igual: .docm, .dotx, .xlsm,
  .xlsb, .xls, .ods, .pptm, .ppsx (las macros nunca se corren: solo se lee el texto y los valores).
- **.zip**: la lista de lo que trae (nombre y tamaño), sin sacar nada a disco. Lo que el visor sabe mostrar (Word,
  Excel, fotos, texto…) se abre ahí mismo con «Ver», leído de memoria. Las rutas con `..`, absolutas o con unidad se
  ignoran; un .zip dentro de otro, un .exe y lo de más de 40 MB quedan para «Abrir con Windows». Un PDF, video o
  audio de adentro de un .zip tampoco se ve aquí todavía (el visor de PDF necesita el archivo en disco; queda
  pendiente).
- **Seguridad: los archivos vienen de otras personas.** (1) Solo se abren archivos de `adjuntos\` y
  `whatsapp\medios\`, con la revisión de ruta de siempre (`datos::archivo`) más la de esas dos carpetas: nunca la
  base, las claves, los respaldos ni config.toml. (2) Lo que llega a la pantalla es HTML armado por el programa con
  todo el texto escapado: nada del documento entra como HTML ni como estilo; los hipervínculos se muestran como
  texto, sin enlace; las imágenes van como `data:` y solo PNG, JPEG, GIF, BMP y WebP (SVG no, porque puede traer
  código); las imágenes «vinculadas» a internet y todo lo marcado como externo no se sigue nunca. (3) Topes: archivo
  de hasta 60 MB, cada parte de adentro hasta 40 MB descomprimida (un zip-bomba se detecta por lo que dice traer y
  además se corta al leer), 3 MB de texto en pantalla, 25 MB de imágenes por documento (8 MB cada una), 300
  diapositivas, 2.000 filas × 60 columnas por hoja y 300.000 celdas por libro, 2.000 archivos en la lista de un
  .zip; lo que pasa del tope dice «… sigue: ábralo con Windows para verlo completo». (4) Se lee en un hilo aparte
  con 30 segundos de tope: la ventana nunca se traba, y si el archivo hace caer la lectura por dentro, la app sigue
  y muestra «No se pudo leer este archivo».
- **Manda el contenido, no la extensión** (de la revisión del visor general: un «.pdf» que era HTML corría
  código): la extensión solo dice qué familia se espera; qué es de verdad lo dicen sus primeros bytes (firma de zip
  para .docx/.xlsx/.pptx/.zip, la de Office viejo para .doc/.xls/.ppt, `{\rtf`, la caja `ftyp` de HEIC, y la de PNG,
  JPEG, GIF, BMP o WebP para las imágenes). Un archivo disfrazado dice «por dentro es otra cosa» y no se abre; un
  Word guardado con la extensión del otro formato (.doc que es .docx) se ve igual. Las imágenes de adentro de un
  documento también salen con su tipo real (una «imagen» que es SVG o HTML no se muestra). Texto (.txt, .csv, .eml)
  se muestra siempre como letras escapadas, aunque traiga HTML.
- **Excel celda por celda** (.xlsx y .xlsb): la librería, leyendo la hoja entera, arma una tabla del tamaño del rango
  usado; un archivo con una celda en A1 y otra en la última celda posible pediría memoria para millones de celdas.
  Por eso se lee celda por celda y se para en el tope. Los .xls y .ods viejos sí se leen enteros (la librería no
  ofrece otra forma); traen su propio tope (100 millones de celdas) y un archivo armado para eso podría pedir mucha
  memoria un momento. Se acepta: esos formatos ya casi no llegan y la lectura va aparte.
- **Contrato con el visor general**: comando `ver_documento(relativa)` (y `ver_en_zip(relativa, nombre)` para lo de
  adentro de un .zip) que devuelve `{tipo: "html" | "hojas" | "diapositivas" | "lista" | "no_se_puede", …}`; en la
  pantalla, `window.visorDocumentos.sabe(extension)` y `await window.visorDocumentos.mostrar(relativa, nombre)`, que
  devuelve el elemento listo para poner en el cuerpo del visor. «Abrir con Windows» usa el botón `data-v="windows"`
  del visor general. La hoja de Word se ve blanca también con el tema oscuro (como en Word), para que los colores
  del documento se lean igual.

## Después de la revisión de la rama (2026-12-16)

La revisión encontró 29 problemas; se corrigieron todos. Lo que cambió en el comportamiento:

- **El hilo que lee termina solo.** El tope de 30 s solo dejaba de esperar: el hilo seguía. Ahora cada lectura
  lleva su plazo (en el mismo hilo) y los ciclos largos (el XML, las celdas de Excel, los registros de un .ppt) lo
  miran y paran; además no se leen más de 2 archivos a la vez («Todavía se están abriendo otros archivos»). Se
  eligió un plazo propio del hilo y no una bandera que la ventana prende al vencer, porque así no hay nada que
  pasar entre hilos y sirve igual. Se dejan 2 a la vez y no 1, para que abrir uno mientras el anterior termina no
  falle sin razón. Lo único que no mira el plazo es lo que hace la librería de Excel por dentro (leer una hoja .xls
  u .ods entera, o las celdas combinadas): tiene sus propios topes y termina en segundos.
- **Tope de profundidad (64)** para tablas dentro de tablas en Word y PowerPoint, y la cuenta del largo se lleva
  sumando (antes se recorría todo a cada paso). Lo mismo se arregló en los .ppt viejos (la pila de registros se
  recorría a cada registro; no estaba en la revisión) y en los .rtf (1.000 grupos `{` como mucho).
- **Las fotos de un Word cuentan solo contra su tope** (25 MB por documento), no contra el de 3 MB de texto: un
  informe con registro fotográfico se ve entero. Pasado el tope de fotos, las que no caben quedan como «[imagen]»,
  el texto sigue completo y abajo se avisa que el documento sigue. En PowerPoint, igual (antes la foto desaparecía
  sin aviso).
- **Celdas combinadas de Excel**: solo las bien formadas (en un .xls dañado pueden venir al revés) y, entre todas,
  como mucho 300.000 celdas tapadas; la pantalla además las recorta a la tabla que pinta.
- **Excel más fiel**: en .xlsx se aplica el formato de número de cada celda en lo que importa para leer
  (porcentaje, miles con punto, decimales, símbolo de moneda o unidad, la sección de negativos y de cero); los
  demás formatos siguen como en «General». Las horas solas salen como hora (07:00), las fechas y horas de .ods ya
  salen, las hojas ocultas van al final con «(oculta)», y un libro con más de 60 hojas o más de 300.000 celdas
  avisa que sigue. Una hoja de .xlsx grande pero normal (hasta 200 MB descomprimida) se abre mostrando el
  principio (400 MB entre todas las hojas; si se acaba el tiempo, las hojas que siguen no se leen y se avisa); el
  tope de 40 MB sigue para lo que se lee entero (cadenas, estilos). De esas hojas grandes se siguen
  leyendo las celdas combinadas: la librería las busca recorriendo la hoja sin cargarla en memoria (unos segundos).
- **Word más fiel**: con control de cambios se ve el formato actual (el de antes del cambio se salta); las listas
  respetan «Establecer valor de numeración» y siguen la cuenta entre listas del mismo modelo, como Word; las listas
  hechas con un estilo de lista ya llevan su número; las casillas de las listas de chequeo salen (☒/☐, también ✓/✗
  de Wingdings; otros símbolos no se muestran, porque sería adivinar); las celdas unidas hacia abajo se ven unidas
  (la de abajo sin su raya de arriba: con bordes juntos, `none` no basta porque gana la raya de la celda vecina; se
  usa `hidden`); el texto de los diagramas SmartArt se lee de su parte (`diagrams/dataN.xml`), y si no se puede, un
  aviso. En .doc viejos cada fila de tabla va en su renglón (una celda vacía también parte la fila: para leer
  basta).
- **.ppt viejo**: la primera diapositiva avisa que solo se ve el texto de títulos y cuerpo.
- **Pantalla**: «Ver» dentro de un .zip muestra «Abriendo…» enseguida (no hay doble clic) y si llegan tarde las
  respuestas de un «Ver» anterior no se pintan; el texto y los datos de un correo se leen bien con el tema oscuro.
- **Texto Unicode** (.txt en UTF-16, como lo guarda Excel) se lee bien.
- **Para cuando se junten las ramas** (no se puede hacer antes, porque lo otro no está en esta rama): usar una sola
  revisión de ruta (`permitido` aquí, `visor::archivo_visible` en el visor general) y un solo Windows-1252
  (`word::cp1252` / `visor::windows_1252`); declarar `zip` desde el workspace (`zip = { workspace = true, features =
  ["deflate64"] }`); y pasar la foto HEIC a JPEG con `image` (que trae la rama de evidencia) en vez de
  `jpeg-encoder`, y quitar esa fila (y la atribución IJG) de 09-licencias.
