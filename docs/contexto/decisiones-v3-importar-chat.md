# Decisiones del paso 4.6c (versión 3): importar el «Exportar chat» de WhatsApp

Se numeran al juntarlas con `08-decisiones.md`.

1. **Cómo entra un chat exportado.** El usuario exporta el chat en el celular (con o sin archivos) y suelta el
   .zip o el .txt en cualquier parte de la ventana, o toca «Importar…» en WhatsApp (junto al buscador de chats) y lo
   escoge. Antes de guardar nada, la app muestra qué trae (mensajes, fechas, archivos, lo omitido) y pregunta tres
   cosas: en qué chat va (propone el del mismo número o el del mismo nombre, también por la ficha de Personas; si
   no hay, uno nuevo con el nombre del archivo), cuál es su número propio en ese chat (si tiene varios) y cuál de
   los autores es él (propone el que escribió lo mismo que lo propio que ya está en el chat; en un chat de una
   persona, el que no se llama como el chat). Solo si ninguna fecha deja claro si es día/mes o mes/día, pregunta
   también eso. Por qué: la exportación no dice de qué chat ni de qué número salió, ni quién es el usuario (sus
   mensajes salen con su nombre).
2. **Formatos que lee** (`crates/whatsapp/src/exportado.rs`): Android (`15/12/26, 10:31 - Juan: …`) y iPhone
   (`[15/12/26, 10:31:59] Juan: …`), en español y en inglés; día/mes y mes/día (se decide por las fechas con día
   mayor que 12 y, si no hay, por cuál orden no hace retroceder el chat; sin pistas se pregunta y se propone
   mes/día solo si la hora viene en «AM/PM» como en Estados Unidos, nunca por lo escrito: «el PMT» o «AMPARO» no
   cuentan; si no, día/mes); años
   de 2 o 4 cifras; 12 horas (`a. m.`, `p. m.`, `AM`, `PM`) y 24 horas; los espacios raros (U+202F, U+00A0) y las
   marcas invisibles (U+200E…), que se quitan del texto; mensajes de varias líneas. No se guardan los avisos del
   sistema (cifrado, entró, salió, cambió el asunto…) ni «Se eliminó este mensaje» (no hay nada que guardar; el
   motor tampoco guarda esos avisos). Un aviso con «: » adentro se reconoce porque lo de antes tiene comillas sin
   cerrar («creó el grupo "Obra: fase 2"»); un contacto con apodo entre comillas («Pedro "Plomero"») sí escribe.
   Las marcas del iPhone («documento omitido»…) solo cuentan solas o detrás de la marca invisible: «Favor enviar el
   documento omitido» es texto. «<Se editó este mensaje.>» se quita del texto. Los omitidos
   («<Multimedia omitido>», «imagen omitida», «<Media omitted>»…) quedan como mensaje sin archivo y en la pantalla
   dicen «[foto que no venía en el chat exportado]».
3. **Juntar sin repetir** (`crates/whatsapp/src/juntar.rs`, lo usarán también 4.6b y 4.6d; migración 0019, 0020 en su rama): cada
   mensaje guarda por dónde llegó primero (`wa_mensajes.origen`: motor, exportacion o cable; lo viejo queda
   «motor», que incluye el conector viejo), y cada camino deja en `wa_juntados` la clave con que lo entregó. La
   clave de un mensaje de la exportación es la huella de minuto (hora del celular) + autor + texto + cuántos
   iguales van antes en ese mismo minuto; en las fotos y archivos va «archivo» en vez del texto, para que la
   exportación «sin archivos» y la «con archivos» den la misma clave. Por eso importar dos veces el mismo archivo
   no repite nada, y si se importa primero sin archivos y después con archivos, solo se le ponen las fotos a lo
   que ya estaba.
4. **La regla para emparejar con lo que ya llegó por el motor** (la exportación no trae el id de WhatsApp ni los
   segundos), en este orden: (1) misma clave de este camino: ya estaba; (2) mismo id de WhatsApp, si el camino lo
   trae (el cable, 4.6d); (3) mismo chat, mismo lado (propio o de otro), mismo minuto con un minuto de holgura a
   cada lado (el iPhone trae segundos: 90 segundos) y mismo texto sin marcas ni espacios de más, o archivo con
   archivo (la descripción puede faltar: Android no la guarda en lo omitido); (4) un mensaje editado o con el texto
   distinto (menciones, descripciones): si en ese minuto hay uno solo de esa persona en cada lado, son el mismo.
   Cada mensaje que ya estaba se empareja una sola vez. Por tanda se hacen dos vueltas: primero (1) a (3) para todos,
   y solo con lo que quedó libre la (4); si no, un mensaje que el motor no tiene se llevaría la pareja del siguiente.
   Las tandas se cortan donde hay un hueco de más de 3 minutos (ninguna regla mira tan lejos); si en 1.000 mensajes
   no hay ninguno, se corta igual y la (4) de esa tanda no toma lo que viene después de su último minuto.
   En (3), entre varios iguales (fotos sin descripción en un mismo minuto) se toma primero el de la misma persona,
   después el del mismo minuto en orden de hora: cada foto queda en su mensaje, en el orden en que se mandaron. En un
   grupo, dos mensajes con números distintos nunca son el mismo (en un chat de una persona no se mira el número: el
   motor puede traer el número interno «lid»). Por qué: con texto y minuto casi no hay choques, y la regla (4) solo
   se usa cuando no hay con qué confundirse.
5. **Zona horaria**: la hora del archivo se toma como la de este PC (Colombia). Si el celular estaba en otra zona,
   todo quedaría corrido unas horas: antes de juntar se mira cuánto corre la hora de los mensajes de texto que ya
   están con el mismo texto (de 15 en 15 minutos, hasta 14 horas) y se corrige si lo hacen al menos dos mensajes y
   más que sin correr nada. El resultado lo dice («la hora se corrió 3 horas»).
6. **El otro sentido**: si después llega por el motor un mensaje que ya estaba por la exportación (por ejemplo, con
   el historial de 4.6b), no se guarda otra vez: el que estaba toma su id de WhatsApp, su hora exacta y su número
   (`juntar::adoptar`, llamado desde `sincronizar` dentro de la misma transacción), y lo que le faltaba: el tipo de
   un «<Multimedia omitido>» y la descripción que Android no exporta (también en el buscador). Se compara igual que
   al importar (lo importado es lo que puede venir sin tipo ni descripción), de la misma persona, y entre varios el
   más cercano en hora y en el orden en que se importaron. En un grupo: con número distinto no; si lo importado trae
   un nombre, es la misma persona si ese nombre ya se vio con ese número (en el chat o en Personas) o es el nombre
   con que llega; es otra si el nombre ya se sabe de otro número. Si solo quedan candidatos de los que no se sabe y
   con nombres distintos, no se toma ninguno: mejor repetido que con el autor cambiado. Una mención
   («@Juan Pérez» en la exportación, «@57300…» en el motor) cuenta si es la única de esa persona en esos minutos y
   el resto del texto coincide en orden. Si el importado ya tenía su foto, no se baja otra (se mira antes de bajar).
7. **Quién escribió**: lo propio queda con el número propio escogido. Los demás, con su número cuando se puede: el
   nombre es un número («+57 300…», contacto no guardado), el chat es de una persona (su número), ya escribió en
   ese chat con ese nombre, la ficha de Personas tiene ese nombre con un solo número, o (en grupos) un mensaje igual
   del mismo minuto ya llegó por el motor con su número. Si no, queda el nombre (como el usuario lo tiene guardado)
   en lugar del número; así se ve bien y Personas lo muestra aparte. En un chat de una persona con dos o más autores
   hay que decir cuál es el usuario (no hay «Ninguno»): si no, lo suyo quedaría a nombre del contacto y no se
   podría corregir importando otra vez (la clave no depende de quién es quién). En un grupo sí puede ser ninguno.
8. **Chat nuevo**: si el nombre del archivo es un número, el chat se crea con su dirección de WhatsApp
   (`…@s.whatsapp.net`, sin mezclar números propios), y el motor lo reconoce cuando llegue algo. Si no, con un
   identificador propio (`importado:…`): WhatsApp no lo conoce y al tratar de escribirle dice «este chat vino de una
   exportación» (no sale nada). Los mensajes importados tienen `canal_id` con «:» (`exportacion:…`) y nunca se usan
   para pedirle historial al celular. El chat nuevo queda «sin decidir», como cualquiera.
9. **Archivos del .zip**: se guardan como los de trabajo (sin importar la marca del chat), en
   `whatsapp\medios\<chat>\<AAAA-MM>\`, con `nombre_seguro` (decisión 144) y sin repetir uno que ya esté (misma
   huella SHA-256, también entre los de la misma exportación). Si un mensaje que ya estaba tenía su foto «a pedido»
   o sin poder bajar, queda la de la exportación, y un «<Multimedia omitido>» toma el tipo del archivo (se ve como
   foto). Si el usuario descomprimió la exportación y suelta el .txt, los archivos se toman de esa misma carpeta, y
   antes de importar se muestran sus nombres (los primeros 20) para que revise que sean de ese chat.
10. **Un .zip con trampa** (se abre dentro del programa con la librería `zip`, sin programas de afuera): si alguna
    entrada tiene «..», empieza con `/` o `\`, trae unidad o «:», o tiene clave, no se importa nada. Topes: 100.000
    entradas, 2 GB por archivo, 32 GB en total y 256 MB el texto del chat; se cuenta lo que de verdad sale al
    descomprimir (si sale más de lo que dice, se rechaza). Nunca se usa la ruta que trae el .zip: solo se sacan el
    chat y los archivos que el chat nombra, primero a una carpeta de paso dentro de los datos y luego a su ruta.
    Los archivos que no quedan ligados a ningún mensaje se borran. Un archivo que el chat nombra muchas veces se
    saca una sola vez, y se cuenta lo que de verdad sale (tope de 32 GB también con un .txt suelto). Antes de sacar
    nada se mira que quepa en el disco dejando 1 GB libre (al juntar con el paso 4.6a, usar `nucleo::disco`). Una
    importación a la vez (la segunda espera): así la limpieza de lo que dejó una cortada no toca la que está en
    curso. Si la importación falla, el chat nuevo que había creado se quita (si quedó vacío).
11. **Por tandas**: se junta de a 500 mensajes, cada tanda en su transacción (`BEGIN IMMEDIATE`), mirando de nuevo
    lo que haya en la base: si el motor guarda algo mientras tanto, se ve; el servicio espera poco. Lo importado
    queda en el buscador y en la auditoría (`whatsapp_importado`, sin contenido). No dispara respuestas automáticas
    ni reglas de Claude (esas solo miran lo que llega en vivo por el motor).
12. **Sin avisos por lo importado**: en un chat vigilado, lo que entra por la exportación no sale como aviso de
    Windows de «mensaje nuevo» (son mensajes viejos que el usuario ya vio en el celular). Si antes de importar ya
    había un aviso pendiente en ese chat, ese sí sale; lo que llega después por el motor avisa como siempre (lo que
    llegue a otros chats no cambia nada). Una importación cortada (se cerró la app) deja su carpeta de paso
    (`whatsapp\medios\.importando-…`) con la lista de lo que alcanzó a poner: la siguiente quita esos archivos si
    no quedaron en ningún mensaje, y la carpeta. «<Se editó este mensaje.>» se guarda (al juntar con ediciones)
    en `wa_mensajes.editado` con la hora del mismo mensaje: la exportación no dice cuándo se editó ni qué decía
    antes, y así el PDF, el resumen y las reglas dicen solo «editado» (ver decisiones-v2-juntar.md).
13. **En la pantalla**: en WhatsApp, junto a los filtros de la lista, un botón pequeño con una flecha (abre el
    selector de archivos) y, en cualquier vista, soltar el .zip o el .txt sobre la ventana. Se abre un panel con lo
    que trae el archivo y tres preguntas (en qué chat va, cuál número propio si hay varios, cuál de los autores es
    el usuario); la de día/mes solo sale cuando ninguna fecha lo deja claro. Un mensaje con foto que no vino en la
    exportación («sin archivos») se ve como «[foto que no venía en el chat exportado]».
