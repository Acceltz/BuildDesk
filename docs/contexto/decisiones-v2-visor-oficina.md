# Decisiones de la versión 2 · visor de documentos de oficina

Pedido del usuario (2026-12-15): «si alguien me manda un pdf por correo o por whatsapp lo quiero ver ahi mismo, no
abrir otra herramienta, quiero un visor para los tipos mas comunes de archivo». El visor general (PDF, fotos, video,
audio, texto) lo hace otra parte de la versión 2; esta parte suma lo de oficina. Se numeran al juntar.

- **Word, Excel, PowerPoint y .zip se ven dentro del Tablero, leídos por el mismo programa** (regla 14: nada de
  LibreOffice, Office ni programas aparte). Se leen con librerías de Rust y se muestran «para leer», no idénticos a
  Office: Word con párrafos, títulos, negrita, cursiva, subrayado, tachado, listas con su número o viñeta, tablas
  (celdas unidas a lo ancho; las unidas hacia abajo quedan vacías), imágenes y saltos de página; Excel con una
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
