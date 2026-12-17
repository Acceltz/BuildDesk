# Versión 3.7: archivos de WhatsApp, avisos de Windows y correo con formato

Decisiones de esta parte de la 0.3.7 (rama `avisos`). Al juntar la versión pasan a `08-decisiones.md` con su
número. Migración: `0033_archivos_avisos_correo_html.sql` (se renumera al juntar si hace falta).

Palabras del usuario: «que haya la opción de desactivar la descarga automática de archivos, eso puede llenar la
memoria rápido, déjala prendida por defecto pero al momento de ver el almacenamiento que me deje borrarla (y
redescargarla en un futuro) y por chat» y «que BuildDesk avise en caso de mensaje o correo nuevo, y de quién, si tiene
foto de perfil que aparezca, lo mismo con las imágenes embebidas dentro de los correos o los propios usuarios que las
envían».

## 1. Archivos de WhatsApp

- **«Bajar archivos solos» general** en Configuración → WhatsApp, en `config.toml` (`[whatsapp] bajar_archivos`,
  prendido si falta). Prendido hace lo de siempre: se bajan solos los archivos de los chats de trabajo. Apagado: no se
  baja nada solo y cada archivo sale con «Bajar» (el «a pedido» de siempre).
- **Por chat** (`wa_chats.archivos`): vacío = «Como lo general», «siempre» (aunque no sea de trabajo o el general esté
  apagado) o «nunca». En el menú del chat (botón «Avisos y archivos» y clic derecho).
- Se cambian **sin reabrir BuildDesk**: la app escribe `config.toml` directamente (no por `guardar_config`, que
  reabre) y el servicio lee el general en cada vuelta (`sincronizar::revisar_con` con `Opciones`). El comando `config`
  ahora devuelve lo que hay en `config.toml` (si no, otra sección que se guarde después pisaría el cambio).
- Al cambiar un interruptor, lo pendiente se pone al día (`chats::poner_al_dia_archivos`): lo que ya no se baja solo
  queda con «Bajar» y lo que sí, sale de «a pedido». Un «Bajar» pedido a mano en un chat que pasa a «Nunca» se cancela
  (vuelve a mostrar «Bajar»). La cola de descargas (`SQL_COLA`) también mira los interruptores, por si algo quedó
  marcado de antes.
- **Ver qué ocupa** (Configuración → Espacio en disco): cada chat con lo que ocupan sus archivos, de mayor a menor. Un
  archivo que está en varios chats (la misma foto reenviada) se guarda una vez y se cuenta una vez, en una fila aparte
  «En varios chats a la vez»; esos no se borran desde un chat mientras otro chat los tenga.
- **«Borrar archivos de este chat»**: por tipo (todos, fotos, videos, audios, documentos) y por antigüedad (cualquier
  fecha, más de 1, 3 o 6 meses, por la fecha del mensaje). Antes, la confirmación dice cuánto se libera y avisa que
  WhatsApp borra sus copias con el tiempo (lo viejo puede no volver; sale «Pedir a quien lo envió», 0.3.6).
- Al borrar se quita **solo el archivo**, y solo si ningún otro mensaje (fuera de lo escogido) ni ningún correo
  (adjunto o `.eml`) usa esa ruta. El mensaje y su ficha se quedan: `wa_adjuntos.borrado` (la fecha), `huella` vacía y
  «a pedido». Así nunca se vuelve a bajar solo (ni con el general prendido) y en el chat sale **«Bajar de nuevo»**, que
  es el «Bajar» de siempre (`pedir_archivo`, que también quita la marca de borrado). El texto de un audio ya pasado a
  texto se queda (está en el mensaje). Si un archivo no se puede borrar (abierto en otro programa), sus filas vuelven
  a como estaban y se dice cuántos.
- No se usa `tablero::borrar` (el de borrar un chat entero): ese considera «en uso» cualquier fila con la ruta, y aquí
  las filas se quedan. La **copia semanal** a otro disco no se toca ni se anota en `copia-por-quitar.txt` (n.º 427, que
  es para lo que se borra del todo): aquí el mensaje se queda y la copia es justamente el respaldo de lo que se borró
  para liberar espacio. Lo que se vuelve a bajar pasa por `Carpeta::escribir` y queda con la marca de internet como
  todo lo que mandan otros (n.º 434); `marcar_lo_de_antes` recorre la carpeta, así que lo borrado no le estorba.
- Las carpetas del mes y del chat que quedan vacías se quitan (nunca `whatsapp\medios`).

## 2. Avisos de Windows

- Un aviso por cada mensaje de WhatsApp o correo **nuevo de otra persona, en el momento**. Reemplaza al aviso de los
  chats vigilados (`avisar_vigilados` y `datos::avisos` salen; el botón «Vigilar» sigue y sirve para el nivel «Solo los
  vigilados»).
- **Nunca lo viejo**: de WhatsApp solo avisa lo que el motor anotó como llegado en vivo (`Panel::anotar_para_avisar`
  en `anotar_llegados`; el historial, lo importado, la copia del celular y el cable no pasan por ahí). Lo que el motor
  anotó pero todavía no está guardado se busca otra vez en las próximas 5 vueltas. Un mensaje «en vivo» escrito hace
  más de 30 minutos (el celular estuvo apagado) no avisa. Del correo, lo que entra a la base después de abrir
  BuildDesk (marca en memoria con el último `rowid`), en «recibidos», de una cuenta que ya había terminado su primera
  lectura (`ultima_sincronizacion`) antes de esa vuelta, con fecha de los últimos 2 días y que no venga de una cuenta
  propia.
- **Configuración → Avisos** (`[avisos]` en `config.toml`, se guarda sin reabrir): WhatsApp «Todos los chats»
  (así viene), «Solo los de trabajo» (trabajo y vigilados), «Solo los vigilados» o «Ninguno»; Correo «Los que escribe
  una persona» (así viene; nunca los automáticos ni los boletines), «Solo los urgentes» (P1) o «Ninguno». Botón
  «Probar un aviso» (texto de ejemplo y una foto de perfil guardada, si hay).
- **«Silenciar avisos»** por chat (`wa_chats.silenciado`), en el menú del chat: gana sobre todo.
- **Ráfagas**: los mensajes seguidos del mismo chat (menos de 20 s entre uno y otro) salen como un aviso que se
  reemplaza: «Comité de obra · 3 mensajes nuevos» (etiqueta del aviso de Windows = el chat).
- **No avisa lo que ya ve**: si ese chat está abierto en la pantalla y la ventana de BuildDesk está al frente (con el
  foco, visible y sin minimizar). La pantalla le dice a BuildDesk qué chat tiene a la vista (`chat_abierto`).
- **Contenido**: título = el chat o grupo; texto = quién escribió (en un grupo; el nombre de la 0.3.6,
  `contactos::nombre_remitente`, y nunca un LID: `contactos::legible`) y la primera línea (o «Foto», «Audio»…). Correo:
  título = quien lo envía («URGENTE · …» si es P1), texto = el asunto.
- **Foto**: la de perfil de quien escribió (por su número, su LID o la pareja guardada en `wa_contactos`) o, si no
  hay, la del grupo; de los correos, la de WhatsApp de la ficha de Personas que tiene esa dirección (si tiene). Va en
  círculo en lugar del logo (`appLogoOverride`, `hint-crop="circle"`), desde el archivo de `datos\whatsapp\fotos` (se
  comprueba que esté dentro de esa carpeta). Si no hay foto, el aviso sale sin imagen.
- **Al tocarlo** se abre ese chat (`abrir-chat`) o ese correo (`abrir-correo`, nuevo).
- La regla es pura y se prueba sin mostrar avisos (`datos::avisos`: `avisa_whatsapp`, `avisa_correo`, `Rafagas`);
  `avisar.rs` la junta con la ventana.

## 3. La foto de quien escribe en la lista de correos

- Un círculo pequeño antes del nombre: la foto de WhatsApp si la ficha de Personas de esa dirección tiene un número
  con foto (`fotos_remitentes` → la foto la sirve `foto_chat` de la 3.3); si no, la inicial con un color fijo por
  dirección. También junto al nombre al abrir el correo.
- **Nunca Gravatar ni otro servicio de afuera**: las direcciones de sus contactos no salen del PC.

## 4. El correo con formato

- `lectura.rs` guarda también el HTML (`correos.html`, hasta 2 MB) y las partes de dentro con Content-ID como
  adjuntos con su `content_id` (`adjuntos.content_id`); una parte que ya estaba como adjunto no se repite. Los
  correos de antes no tienen HTML y se ven como siempre (no se vuelven a leer los `.eml`).
- El HTML se guarda tal como llegó y **se limpia cada vez que se muestra** con `ammonia` (así una mejora de la
  limpieza vale también para lo ya guardado): sin scripts, formularios, marcos, objetos ni eventos (`onclick`…); los
  estilos se quedan. Enlaces solo `https`, `http` y `mailto`.
- Se muestra en un **marco aislado**: `<iframe sandbox="allow-same-origin">` (sin `allow-scripts`, sin ventanas
  nuevas ni navegar), con su propia regla de seguridad (`default-src 'none'; img-src data:; style-src
  'unsafe-inline'`) además de la de la app. `allow-same-origin` es para que la pantalla mida su alto y atrape los
  clics en los enlaces; sin scripts dentro, no da nada al correo.
- `cid:` → la imagen sale del adjunto guardado, como `data:` (las imágenes de dentro ya no se repiten abajo).
- **Imágenes de internet bloqueadas por defecto** (sirven para saber cuándo y desde dónde se abrió el correo). Botones
  «Mostrar solo esta vez» y «Mostrar siempre de este remitente» (`correo_imagenes_permitidas`, por dirección; se puede
  quitar con «Dejar de mostrarlas»). Aun permitidas, **las baja BuildDesk** (`reqwest`, 15 s, solo imágenes que no sean
  SVG, hasta 5 MB cada una y 40 por correo; solo `https` y con nombre de servidor: nunca una dirección IP, `localhost` ni
  `.local`, para que un correo no haga que BuildDesk le pida algo a un equipo de la red local) y van como `data:`: el marco nunca se conecta a internet.
- Los enlaces se abren con el «abrir» de siempre (solo `https`, en el navegador), nunca dentro del marco; al pasar el
  ratón se ve a dónde van. Un `http` no se abre (se dice a dónde iba).
- «Ver solo el texto» cambia al texto de siempre.

## Pruebas

- `datos::archivos`: el interruptor general y el de cada chat (con la cola real de descargas); borrar no toca un
  archivo que usa otro chat o un correo; «Bajar de nuevo» lo deja pendiente otra vez; el audio conserva su texto.
- `datos::avisos`: los tres niveles de WhatsApp y de correo, el silencio, el chat abierto, las ráfagas, lo llegado en
  vivo (lo mío y lo viejo no avisan, la foto por el LID), el correo nuevo (no la primera lectura, ni lo de antes, ni lo
  de una cuenta propia) y la foto del remitente por su ficha.
- `datos::correo_html`: un `.eml` inventado con HTML, imagen `cid:` e imagen de afuera: se guardan el HTML y la imagen
  con su Content-ID; lo limpio no tiene scripts, eventos, formularios ni marcos; lo de afuera queda bloqueado; un
  correo sin HTML se ve como siempre; el permiso por remitente se recuerda.
- `avisos.rs`: el XML del aviso con la foto en círculo (ruta con espacios) y el texto de otros escapado.
- `config.rs`: los valores nuevos, su lectura y escritura y los malos rechazados. `base.rs`: la 0033.
- Ninguna prueba muestra un aviso real, envía ni se conecta a internet.
