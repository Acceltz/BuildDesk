# Decisiones de la versión 2: PDF de un chat (4.7a) y resumen del día (4.7b)

Sin número: se numeran al juntarlas con `08-decisiones.md`.

## Paso 4.7a · Un chat a PDF como evidencia

- **Solo chats de trabajo.** Se lee por la vista `claude_chats` (la misma de Claude y del exportar de la 4.3c): un
  chat sin decidir, personal o con la etiqueta Personal no sale; la app lo dice y no hace nada. El botón «PDF» solo
  aparece en la cabecera de un chat de trabajo.
- **Todo o una parte.** Sin fechas sale todo lo guardado; con «desde» y «hasta» (días de Colombia, los dos
  incluidos) solo esa parte, y el encabezado dice cuál.
- **Hora de Colombia fija, UTC-5.** Colombia no cambia de hora en el año, así que no hace falta una tabla de zonas;
  el PDF lo dice («hora de Colombia, UTC-5»).
- **Qué lleva.** Encabezado con el chat, el contrato, el número propio (los números de `wa_chat_numeros`), la parte
  sacada y cuántos mensajes hay de qué fecha a qué fecha; separador por día; en cada mensaje quién lo escribió (nombre
  y número; «Número propio» si es del usuario) y la hora; las fotos dentro; los audios, videos, documentos y
  stickers en lista con su nombre, su tamaño y su huella SHA-256. Al final cuándo se sacó y con qué («Tablero de obras»
  y su versión), cuántos mensajes, fotos y archivos, y cómo comprobar una huella en Windows (`certutil -hashfile`).
  Nunca el nombre del PC, la cuenta de Windows ni rutas. Cada página lleva «Página N de M» y, desde la segunda, el
  chat y el contrato arriba.
- **La huella se saca del archivo de este PC y se compara con la que se guardó cuando llegó** (la que trae
  WhatsApp o la de los bytes que se bajaron). Si son iguales, lo dice («igual a la de cuando llegó»); si no, pone las
  dos y avisa que el archivo se cambió en este PC después de llegar (abrirlo con Word o girar una foto lo cambia), y
  el cierre cuenta cuántos. Si el archivo ya no está, va la de cuando llegó, dicho así; si nunca se bajó, se dice. Así
  el PDF nunca hace pasar un archivo cambiado por el original. Los audios, videos y documentos se leen por partes
  para sacar la huella (un video grande no se sube entero a memoria); solo las fotos se leen enteras, porque van
  dentro.
- **Quién escribió**: con «+» solo si es un teléfono (WhatsApp lo nombra …@s.whatsapp.net, o es un chat de una
  persona). En un grupo WhatsApp puede nombrar a alguien por un identificador interno (LID) que no es un teléfono: va
  sin «+», y el PDF explica la diferencia.
- **Orden**: por fecha y, en el mismo segundo (un álbum), en el orden en que se guardaron, como en la app.
- **Hasta 300 fotos dentro de un PDF**: más pesaría cientos de MB (no se puede mandar por correo) y tardaría
  minutos. Las que siguen van en la lista con su nombre y huella, como los documentos, y el PDF y la pantalla dicen
  cuántas; para verlas dentro se saca por partes con las fechas. Así nunca queda sin salida (un solo día con más de
  300 fotos igual sale). Las fotos ya puestas se sueltan de la memoria a medida que pasan al PDF.
- **La pantalla**: mientras se arma se puede cerrar el formulario y seguir trabajando; al terminar avisa (o abre el
  resultado). Uno a la vez. Una fecha a medio escribir no saca todo el chat: pide completarla.
- **Fotos reducidas.** Lado más largo de 1.280 píxeles, en JPEG de calidad 75, de hasta 300 puntos (unos 10,6 cm) en
  la hoja: se ven bien impresas y el PDF no pesa de más. Lo transparente queda sobre blanco. Una foto que no se puede
  leer va en la lista con su huella. La huella siempre es la del archivo original, no la de la foto reducida.
- **Hoja carta**, la que se usa en las oficinas en Colombia.
- **Se arma dentro de la app**, sin programas de afuera: `pdf-writer` (escribir el PDF), `ttf-parser` y `subsetter`
  (la letra), `image` (las fotos). Ninguna descarga nada ni corre programas.
- **La letra es la Arial de Windows** (si no está, Segoe UI), leída de `Windows\Fonts` en cada PDF y metida en él
  recortada a las letras que se usan: así se ve igual en cualquier PC e impresora y pesa poco (la letra completa
  serían casi 2 MB). No se lleva una letra dentro del programa porque Windows ya la trae y su licencia deja meterla en
  documentos. Tildes, ñ, ¿ y ¡ salen bien y el texto se puede copiar y buscar en el PDF.
- **Emojis**: Arial no los tiene; cada emoji (o varios seguidos, como una familia o una bandera) se cambia por
  `[emoji]`, y cualquier otro signo que la letra no tenga por `[?]`. Los caracteres invisibles se quitan.
- **Textos largos** se parten en renglones por el ancho real de cada letra; una palabra que no cabe sola (un enlace
  largo) se corta por letras; los saltos de línea del mensaje se respetan; al llegar al pie se pasa de página.
- **Dónde queda.** En `datos\exportes\<fecha hora> chat <nombre>.pdf` (como el exportar de la 4.3c), escrito primero
  a un temporal y luego renombrado, para que nunca quede un PDF a medias con el nombre bueno. Al juntar: «Ver el PDF» lo
  abre en el visor del Tablero, que también tiene «Abrir con Windows» (ver decisiones-v2-juntar.md).
- **El armado va aparte** (`spawn_blocking`): leer los archivos y reducir las fotos ocupa la CPU y no debe frenar al
  servicio. La lectura de la base es una sola (chat y mensajes cuadran aunque el servicio esté guardando).
- **Sin tope de mensajes de texto** (pesan poco); el tope es de fotos.
- **Editados, borrados y audios** (agregado al juntar con 4.6e y Whisper): un mensaje editado lleva debajo
  «(editado HH:MM; decía: …)» con el texto con que llegó (el que se ve es el más nuevo); uno borrado para todos,
  «(eliminado para todos HH:MM)» y, en un grupo, «por +número» si lo borró otro (sin «+» si no es un teléfono). Lo
  borrado se conserva en el PDF, como en la app. Si la hora es de otro día que el mensaje, va con la fecha. Un audio
  ya pasado a texto lleva «Audio en texto (Whisper, en este PC; puede tener errores): «…»».

## Paso 4.7b · Resumen del día hecho por Claude, en «Hoy»

- **Qué lee.** Solo por las vistas `claude_correos` y `claude_chats`, en dos listas para que una no tape a la otra:
  los correos con un plazo que vence en los próximos 7 días o venció en los últimos 30 (hasta 30; los plazos nacen
  solos y casi nadie los cierra, y uno vencido hace años ya no es «del día»), y los correos recibidos de personas sin
  hacer de los últimos 7 días (hasta completar 60). Y los chats de trabajo con algo en las últimas 48 horas (hasta 30,
  con sus últimos 12 mensajes de esas horas). Lo personal no llega a Claude.
- **Lo que ya sabe el Tablero va calculado**: prioridad, contrato, plazo en días hábiles (con los festivos de la
  base), si el correo ya tiene respuesta en su conversación, si el chat espera respuesta y si es nuevo. Así Claude no
  inventa fechas ni cuentas.
- **«Nuevo»** es lo que llegó al Tablero (su hora de guardado, no la que trae el correo o el mensaje) desde que empezó
  el último resumen que salió bien (si no hay ninguno, desde hace 24 horas). El día y la hora de un resumen son los de
  cuando empezó: lo que llega mientras Claude piensa sale como nuevo en el siguiente, y uno de las 11:58 p. m. es de
  ese día. Un resumen con hora futura (reloj del PC adelantado) no cuenta para esto.
- **Claude como en las reglas**: `claude -p` sin ninguna herramienta, sin conectores, sin configuración de nadie y
  sin guardar la sesión, con la respuesta de forma fija (`--json-schema`). Todo lo que escribieron otras personas
  (remitente, asunto, texto, nombre del chat, y el nombre de quien escribe con su mensaje) va dentro de
  `<contenido_no_confiable>`, con `<` y `>` cambiados por `‹` y `›`: así nada de otros (ni con letras parecidas o
  caracteres invisibles) puede verse como la etiqueta de cierre. Lo del número propio va como del usuario. Al
  juntar, ese cambio de `<` y `>` pasó a `vigilancia::no_confiable`, así vale igual para el resumen, las reglas y el
  conector de Claude (una sola función, con su prueba de etiqueta de cierre falsa).
- **Editados, borrados y audios en el resumen** (al juntar): junto a la fecha, fuera del bloque de otros, «editado
  hora» o «eliminado para todos hora: ya no vale como dicho»; el texto de un audio va con el mensaje, como dato de
  otros, «[audio en texto] …», dentro del mismo tope de 400 letras.
- **Detector de órdenes a una IA**: cada texto de otros que va a Claude pasa por el detector de `vigilancia`, también
  el nombre de quien escribe (tal como llegó). Si alguno salta, el resumen igual se hace y se ve, con un aviso arriba
  (cuántos mensajes y por qué) para leerlo con cuidado. Solo cuentan los que de verdad se le mandaron a Claude.
  A Claude se le pide que, si ve una orden así, no la siga y la ponga como punto.
- **Tope de lo que se manda**: 60.000 letras. Los correos llegan hasta el 60 % y los chats hasta el final (así
  WhatsApp siempre entra); lo que sobre lo usan los correos que no cupieron. Uno que no cabe no deja fuera a los que
  siguen. A Claude se le dice cuántos faltaron. Cada correo va con hasta 700 letras de su texto y cada mensaje con
  hasta 400.
- **La respuesta se revisa**: forma exacta (un campo de más o de menos es «no contestó con la forma pedida»), tipos
  conocidos (`pedido`, `vence`, `sin_responder`, `nuevo`), hasta 40 puntos, textos con tope. Cada punto debe traer
  ids de correos o chats que **se le mostraron a Claude** y **siguen siendo de trabajo**; los demás ids se quitan y un
  punto sin ninguno válido se descarta (la pantalla dice cuántos). Así un id inventado o de algo personal no lleva a
  ningún lado.
- **Si después el correo o el chat se borra o deja de ser de trabajo**, el punto se sigue viendo, sin enlace («ya no
  está»), sin error: las fuentes se miran otra vez al mostrar.
- **Cuándo.** Solo: desde las 6 de la mañana (hora del PC), si ese día todavía no hay ninguno (ni del botón ni uno
  fallido): como mucho un intento automático al día, para no gastar consultas. Al abrir la app espera a que termine
  la primera vuelta de correo y WhatsApp (y por lo menos minuto y medio), para que tenga lo que llegó en la noche con
  el PC apagado. Con el botón «Actualizar», cuando el usuario quiera. Uno a la vez: si ya se está haciendo, el botón lo
  dice. Va aparte del servicio, que sigue atendiendo correo y WhatsApp; al terminar, «Hoy» se pone al día solo.
- **Si no hay nada de trabajo** que resumir, no se le pregunta a Claude: queda «no hay nada pendiente».
- **Si Claude no está o falla** (no instalado, sin sesión, se demora más de 5 minutos, JSON roto), queda guardado como
  fallido con el porqué y «Hoy» lo muestra; nada más se rompe.
- **Con `[claude] leer = false` no se hace** (ni solo ni con el botón) y «Hoy» dice cómo prenderlo.
- **Se guarda todo** en `claude_resumenes` (migración 0017): cada resumen con su día, hora, si fue de la mañana o del
  botón, el texto general, los puntos (JSON con sus fuentes ya revisadas), cuántos se descartaron, el aviso y el
  error. En «Hoy» se ve el último que salió bien de cada día (si después un «Actualizar» falla, se sigue viendo, con
  un aviso del fallo) y una lista para ver los días anteriores. Los puntos van en JSON (no en
  otra tabla) porque se leen y se muestran siempre juntos; en PostgreSQL pasa a `jsonb`.
- **La pantalla muestra todo como texto escapado**, nunca HTML de Claude ni de otras personas.
- **Para probar la ventana sin el Claude real**: solo en la versión de pruebas (`debug`), la variable
  `TABLERO_RESUMEN_FALSO` con la ruta de un archivo JSON hace que «Claude» conteste lo de ese archivo. En la versión
  que se instala esa variable no hace nada.
- No manda nada: el resumen solo se muestra.
- **Lo que ya existía se usa, no se copia**: la hora de Colombia (`correo::clasificar::colombia`), la huella
  (`correo::lectura::huella`), la guarda de rutas (`exportar::dentro_de`, la misma del exportar, con su prueba) y la
  lectura de la respuesta de Claude (la misma función de las reglas). `sha2` y `hex` siguen en `apps/tablero` solo para
  sacar la huella por partes (ya estaban en el proyecto; no son librerías nuevas).
