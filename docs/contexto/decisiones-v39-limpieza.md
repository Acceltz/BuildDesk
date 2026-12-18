# Decisiones de la versión 0.3.9, parte «limpieza» (agente B)

Se numeran al juntar. Sin migración: nada de esto cambia la base.

1. **Se borró el código del conector viejo de WhatsApp (paso 4.5h).** El usuario mandó la carpeta `whatsapp-mcp` a
   la papelera y pidió borrar lo que quedaba. Se quitaron `crates/whatsapp/src/conector_viejo.rs` (traía una vez lo
   que faltaba), su arranque en el servicio, el aviso de «Hoy» (`datos/conector_viejo.rs`,
   `comandos_conector_viejo.rs`, `ui/conector_viejo.js`), `[whatsapp] carpeta_conector` de `config.toml`, la
   prohibición de su carpeta en los permisos de Claude y en `programa::no_se_leen` (n.º 557), el borrado de esa línea
   en «borrar todo WhatsApp», la variante `Origen::Conector` de `juntar.rs` y `importar::poner_de_carpeta` (solo
   las usaba el conector viejo), sus pruebas y la carpeta `store` de mentira, y las cuatro filas de «Atajos
   conocidos». Por qué: ya no hay conector que leer; el código solo servía para una vez y ya se hizo.
   - Lo que el conector trajo a la base se queda (`wa_mensajes.origen`, `wa_juntados.origen = 'conector'`, los chats
     sin número): no se borran datos ni hay migración. Los comentarios que explican esos datos (chats «sin número»,
     nombres que traían los mensajes) se dejan, porque esos datos siguen en la base del usuario.
   - Un `config.toml` viejo con `carpeta_conector` (o `url_conector`) abre sin error: la línea se ignora y desaparece
     la próxima vez que se guarde la configuración (con prueba).
   - Se dejan, y se pueden quitar después: la marca `datos\whatsapp\conector-viejo.toml` en el PC del usuario (ya no
     la lee nadie; borrarla a mano no hace daño) y, en la copia completa, que `whatsapp\.conector-viejo` no vaya (por
     si esa carpeta temporal quedó en algún PC). En la base no hay tablas ni columnas que fueran solo del conector
     viejo.
   - `claude::CONECTOR_VIEJO` («tablero») no es de este conector: es el nombre de antes del conector de Claude
     (versión 3.2) y se queda.
   - La prueba de punta a punta de la consola (`apps/tablero/tests/whatsapp.rs`) ya no se llena con el conector
     viejo: guarda los chats con un canal en memoria, como las demás.

2. **Los errores de Claude en palabras simples.** La pantalla mostraba textos como «expected value at line 1 column
   1». Ahora `asistente::errores` traduce los comunes: Claude no está instalado, no inició sesión, se acabó el cupo,
   no hay internet, se demoró demasiado y «Claude respondió algo que BuildDesk no entendió; intente otra vez» (y, si
   Claude dice que no pudo sin decir por qué, «Claude no pudo contestar esta vez»). Se aplica donde termina cada
   llamada a Claude (`programa::correr_con_parar` y `salida_json`, por donde pasan el resumen, las listas, las
   reglas, Por clasificar, el Vigilante, los agentes y las conversaciones), y además al guardar el error del
   resumen del día y al devolver el de las listas. Lo que no se reconoce como un error de Claude (los textos propios
   de BuildDesk, como «se detuvo») pasa tal cual. El detalle técnico va al registro, recortado a 300 letras (puede
   traer un pedazo de lo que contestó Claude). Por qué: el usuario no es programador; necesita saber qué pasó y qué
   hacer. Se reconoce por palabras del detalle porque Claude Code no da códigos fijos.

3. **Buscar por el nombre de hoy encuentra lo que entró con el código raro (LID) (n.º 421).** El buscador guarda
   quién escribió como era el día que llegó el mensaje; lo que llegó con el LID, antes de saber el nombre, no se
   encontraba por el nombre nuevo. Ahora, al buscar sin «de quién», también salen los mensajes de los remitentes
   cuyo nombre de hoy (`wa_mensajes.remitente_nombre`, que `poner_remitentes` tiene al día) tiene todas las palabras
   buscadas (como comienzo de palabra, sin tildes ni mayúsculas, como el buscador), hasta 50 remitentes; se juntan
   sin repetir y por fecha. Esos resultados muestran el nombre de hoy, no el código. Lo más simple que funciona: no
   se reescribe el buscador (con una base grande tardaba minutos, n.º 247-260) ni hay migración; los nombres se leen
   con el índice que ya usa Personas (`wa_mensajes_personas`). Con «de quién» pasa igual: «De quién: Ángela» más
   una palabra encuentra lo que Ángela mandó con el LID. Para eso se arregló de paso la consulta de «de quién» con
   varios números o códigos y palabras a la vez, que FTS5 rechazaba («syntax error»): ahora lleva el «AND» escrito.
   Límite: en el cuadro de palabras, «nombre + palabra» (por ejemplo «Ana acta») no junta las dos cosas para lo
   viejo; para eso está «de quién». Personas ya juntaba el LID con el número (n.º 421).

4. **El visor abre el PDF, el video o el audio que viene dentro de un .zip (n.º 180).** El visor de PDF y los
   reproductores necesitan el archivo en disco: «Ver» lo saca a `datos\temporal\visor-zip\` (nunca a la carpeta
   temporal de Windows) y lo abre con el visor de siempre; «‹ Anterior» vuelve a la lista del .zip. Lo que ya se
   veía desde la memoria (Word, Excel, fotos, texto…) sigue igual. Topes: nombres con `..`, absolutos o con unidad
   no salen; un .zip con más de 10.000 archivos o que dice traer más de 4 GB no se abre; un archivo de más de 200 MB
   no se saca (también si dice pesar menos y al descomprimirlo crece: se corta al pasar el tope y se borra). Antes de
   sacar uno se borra lo sacado antes, así no se acumula (lo que esté abierto en otro programa lo borra la limpieza
   diaria de `datos\temporal`). Lo sacado lleva la marca de internet de Windows, como lo que mandó otra persona. La
   pantalla puede leer esa carpeta (`main.rs`) y el visor la acepta (`visor::archivo_visible`); nada más de
   `datos\temporal`.

5. **«Borrar lo viejo de una etiqueta» (n.º 106).** En Configuración → Espacio en disco, una tarjeta nueva: se
   escoge la etiqueta y «Borrar archivos viejos de esta etiqueta…» abre la misma confirmación de «Borrar archivos de
   este chat» (0.3.7): qué tipo, de hace más de 1, 3 (así viene), 6 o 12 meses, cuánto se libera antes de borrar y
   el botón de confirmar de `botones.js`. Usa la misma función (`datos::archivos::borrar_de_chat`, con
   `etiqueta_id` en el filtro): los chats de WhatsApp de la etiqueta y de sus subetiquetas (la vista
   `etiquetados_con_madre`); se quita solo el archivo, nunca el mensaje, que queda con «Bajar de nuevo»; lo que otro
   chat o un correo usa no se borra. Los adjuntos de los correos de la etiqueta no entran: «Borrar archivos» de la
   0.3.7 es solo de WhatsApp y un adjunto de correo no se puede volver a bajar igual. No se puso en cada etiqueta:
   un solo lugar, donde ya se libera espacio.
