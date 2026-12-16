# Decisiones de la versión 3.1: cuentas de correo y números de WhatsApp

Rama `v31-cuentas`. Se juntan con `08-decisiones.md` al cerrar la versión.

## 1. Dos botones por cuenta y por número

El usuario: «Al borrar whatsapp igual quedan todos los chats guardados, propongo que dejes un botón de volver a
vincular y otro de borrar, no tienen sentido los 4 botones, lo mismo para el apartado de correos.»

- Cada número de WhatsApp tiene solo **Volver a vincular** (cierra la sesión del motor de ese número en el Tablero y
  muestra un código nuevo; los chats se quedan) y **Borrar** (el número y todo lo suyo).
- Cada cuenta de correo tiene solo **Volver a conectar** (pide otra vez la contraseña o el inicio de sesión de
  Microsoft; los correos se quedan) y **Borrar**.
- Se quitaron «Restablecer», «Quitar» y el «Volver a conectar» del número (con la misma sesión), con su código:
  `borrar::Modo`, `whatsapp::cuentas::quitar`, `ediciones::borrar_de_chat`/`rehacer_de_chat`, el comando
  `quitar_numero` de la app. El aviso de «Hoy» cuando WhatsApp desconecta un número sigue usando la reconexión.
- Cada «Borrar» dice qué y cuánto se borra (correos, chats, mensajes, archivos y sus MB, lo de Claude, las reglas de
  contrato aprendidas de remitentes que solo le escribían a esa cuenta), que no se puede deshacer salvo desde los
  respaldos, y pide escribir el nombre. Antes de borrar sigue el respaldo «antes de borrar».

## 2. Sin reiniciar la app

El usuario: «Al desvincular una cuenta la aplicacion se reinicia, no tiene sentido.»

- La app le pasa la orden de borrar al servicio que ya corre (`tablero::servicio::cuentas::Ordenes`, un canal). El
  servicio para solo lo de esa cuenta (la lectura de esa cuenta de correo; o la revisión de WhatsApp y el motor de
  ese número), borra, borra sus archivos y sigue con lo demás. Si el servicio no está corriendo, la app borra directo.
- Agregar una cuenta o un número, volver a conectar y volver a vincular tampoco reinician: el servicio los toma solo
  (cada pocos segundos mira las cuentas y los números).
- Quedan dos reinicios que sí hacen falta: **guardar la configuración** (el servicio lee `config.toml` una vez al
  arrancar: intervalos, motor prendido, Claude, envío) y **recuperar un respaldo** (cambia el archivo entero de la base,
  que el servicio tiene abierto).

## 3. «Borrar» borra todo de verdad

El usuario: «Al parecer los botones no borran por completo lo de whatsapp.» y después: «asegurate que el boton de
borrar correo funcione por correo y que si borre todo».

- Causa: los chats que trajo el conector viejo no son de ningún número (`wa_chat_numeros` vacía), así que borrar un
  número no los tocaba; y el número «Mi WhatsApp» se volvía a crear solo.
- Un número borra sus chats, mensajes, archivos (los que no usa otro chat), su buzón y su sesión del motor,
  `wa_juntados`, la búsqueda, etiquetados y etiquetas quitadas, preguntas, propuestas, plazos, «Cómo le hablo»,
  conversaciones, alertas, reglas y respuestas de Claude, respuestas automáticas, stickers de reglas, pedidos de
  historial, propuestos, cambios avisados (ediciones y reacciones), filas de listas (quedan sin el chat), los puntos
  del resumen del día y las fichas de personas que solo existían por esos chats.
- **El último número borra todo WhatsApp**, también los chats que no son de ningún número. Con varios números, la
  confirmación cuenta los chats sin número y ofrece una casilla para borrarlos también.
- Una cuenta de correo borra **solo esa cuenta** y todo lo suyo: correos (los que también tiene otra cuenta propia
  se quedan con esa), .eml, adjuntos y sus archivos, carpetas y estado de lectura, búsqueda, etiquetados,
  propuestas, preguntas, plazos, teléfonos de firmas, lo de Claude, las reglas de contrato por remitente de quien ya
  no queda ningún correo, las fichas que solo existían por esos correos y su clave guardada. No toca las otras
  cuentas ni WhatsApp.
- Pruebas (`apps/tablero/tests/borrar.rs`): con dos cuentas inventadas se recorren **todas las tablas de la base**
  (una tabla nueva entra sola) y la carpeta de archivos: 0 filas y 0 archivos de la borrada, y la otra igual fila por
  fila y archivo por archivo. Lo mismo con dos números, con los chats sin número y con borrar todo WhatsApp.

### Rapidez

- Medido con `cargo test -p tablero --release --test borrar medir -- --ignored --nocapture` (base inventada de 2.000
  chats y 600.000 mensajes, más grande que la del usuario): borrar un número de 1.400 chats y 420.000 mensajes pasó
  de 42 s a 16 s, y el último número (600 chats, 180.000 mensajes) de 19 s a 8 s, contando el respaldo de antes.
  Lo que más tardaba era borrar los mensajes con la caché de páginas de siempre (2 MB): mientras borra, esa conexión
  usa hasta 128 MB y después vuelve a la de antes. Con el tamaño de la base del usuario (unos 38.000 mensajes) son
  un par de segundos. No hizo falta migración.
- `datos/carga.rs` también mide borrar un número y el último, después de los respaldos (no en una base de
  `TABLERO_CARGA`, porque la deja sin WhatsApp).

## 4. El nombre del número lo pone siempre el usuario

El usuario: «Que el nombre del whatsapp esté establecido no me parece, al agregar un dispositivo yo decido el nombre
siempre.»

- Ya no se crea ningún número solo («Mi WhatsApp» salía del servicio al arrancar). Agregar exige el nombre (vacío no
  se puede). Sin números, Configuración → WhatsApp y la pantalla de WhatsApp muestran «Agregar número».

## 5. Todas las cuentas de correo juntas

El usuario: «la seccion de cuentas de correo deben estar todas juntas»

- Configuración → Cuentas de correo es la única sección: cada cuenta en su fila con su estado, su último error y sus
  dos botones, y debajo «Agregar cuenta». La pantalla de correo sin cuentas lleva a esa sección.

## 6. `tablero whatsapp borrar-todo`

- Borra todos los números y todo lo de WhatsApp (la misma función del botón, `borrar::todo_whatsapp`), con el
  respaldo antes. Pide escribir «BORRAR» (`--si` no pregunta). Además deja vacía `carpeta_conector` en `config.toml`,
  para que el conector viejo no vuelva a traer sus chats al abrir. Después la app abre con WhatsApp vacío y
  «Agregar número».

## 7. Nada en la carpeta temporal del computador

El usuario: «no quiero nada en carpeta temporal del computador».

- Lo de esta rama no usa la carpeta temporal de Windows: los archivos de lo borrado se borran en la carpeta de datos,
  y el respaldo de antes de borrar va a `datos\respaldos`. Las marcas de lo que se borra son tablas temporales de
  SQLite: si no caben en memoria, SQLite las pasa a un archivo en la carpeta temporal del proceso, que la rama
  `v31-temporal` cambia a `datos\temporal`. Solo las pruebas usan carpetas temporales (con datos inventados).
