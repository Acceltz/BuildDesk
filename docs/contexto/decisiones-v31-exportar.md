# Decisiones de la versión 3.1: exportar todo (copia completa) y cargarla

Pedido del usuario (2026-12-16), tal cual: «asegurate que de la misma forma el boton exportar exporte todo y sea
suficiente para darselo al tablero y que vuelva a enlazar todo, revisa si se necesita volver a iniciar sesion en
whatsapp y en los correos».

Cambio del usuario sobre la contraseña (2026-12-16), tal cual: «hagamoslo pero sin la contraseña, si yo exporto obvio
no voy a compartir nada de eso, que se traten así todas las exportaciones.»

Queja del usuario sobre los reinicios (2026-12-16), tal cual: «Al desvincular una cuenta la aplicacion se reinicia, no
tiene sentido». Por eso «Exportar todo» ya no cierra ni vuelve a abrir el Tablero (punto 4).

Código: `apps/tablero/src/copia.rs` (con sus pruebas en `copia/pruebas.rs`), `apps/escritorio/src/datos/copia.rs`,
`apps/escritorio/src/comandos_copia.rs`, `apps/escritorio/ui/copia.js`. Sin migración nueva y sin librerías nuevas
(`zip` ya estaba; ahora la usa también `apps/tablero`).

1. **Un solo archivo `.tablero`** (es un zip). Lleva todo lo de la carpeta de datos que hace falta para que otro Tablero
   quede igual: `tablero.db` (copia al momento con `sqlite3_backup`, nunca el archivo vivo), `config.toml`, los correos
   (.eml), los adjuntos, los archivos de WhatsApp, `whatsapp\conector-viejo.toml`, las listas, las carpetas de Claude
   (`claude-fijas`), las sesiones del motor de WhatsApp (`whatsapp\motor\*.db`, también copiadas al momento) y las
   claves de los correos (y la del cable) en `claves.json`. Además `tablero-copia.json`, que dice de qué versión es,
   cuándo se hizo y cuánto trae. Por qué un zip: un solo archivo para llevar en una memoria USB; los .eml y la base se
   comprimen, las fotos, videos y PDF van tal cual (comprimirlos otra vez solo gasta tiempo).
2. **Lo que no va**: `registro\`, `respaldos\`, `exportes\`, `temporal\` (los temporales propios del Tablero), `servicio.candado`, los archivos a medias (`.nuevo`,
   `.copiando`, `.parcial`, `-journal`…), `tablero.db-wal` y `-shm` (la copia al momento ya los incluye),
   `claude-terminal\` (lo arma el Tablero cada vez, con rutas de este PC), `whatsapp\.conector-viejo` (copia de paso) y
   los `.claude\settings.json` de `claude-fijas` (el Tablero los vuelve a escribir antes de hablar con Claude, con las
   rutas del PC nuevo; con rutas viejas los permisos de Claude apuntarían a carpetas que no existen).
3. **Sin contraseña** (decisión del usuario, arriba). Las claves se descifran con DPAPI y van en `claves.json`, dentro
   del zip y aparte de `config.toml`; las sesiones van tal cual. Al cargar, cada clave se vuelve a cifrar con DPAPI del
   usuario de Windows de ese PC. No se agregó Argon2 ni ningún cifrado. Al exportar, la pantalla dice una sola línea:
   «Este archivo trae sus sesiones de WhatsApp y las claves de sus correos: guárdelo como guarda sus claves.» (también
   sale al terminar, junto a dónde quedó la copia). Una clave que guardó otra cuenta de Windows no se puede abrir aquí: no va, se
   anota en `tablero-copia.json` y al cargar se dice qué cuentas piden «Volver a iniciar sesión».
4. **El servicio quieto solo lo justo, sin cerrar el Tablero.** Los archivos (lo grande) se copian con el servicio
   andando. Después el servicio se pone en pausa (`tablero::servicio::PAUSA`): se cierra en orden, el motor de WhatsApp
   guarda en su sesión lo que tenía en memoria (whatsapp-rust guarda por detrás cada cierto tiempo, así que una sesión
   copiada en caliente podía quedar atrasada) y nadie más escribe; no hace el respaldo final y no cierra la base, que
   la pantalla sigue usando. Entonces se
   copian, al mismo momento, la base, las sesiones, las claves, config.toml y los archivos que llegaron mientras tanto.
   Por qué todo junto: si la base se copiara antes que las sesiones, un mensaje que llegara en medio quedaría dado por
   recibido en la sesión y faltaría en la base de la copia. Al terminar (bien o mal), el servicio vuelve a arrancar
   dentro del mismo programa (`Escritor::retomar`, con la misma base y la copia del candado que tiene la app): la
   pantalla nunca se cierra; mientras tanto dice «Terminando la copia…» y al final «Copia completa lista en …». Si el
   servicio no puede volver a arrancar, la pantalla lo dice con un botón «Reintentar» (sin cerrar el Tablero). Para
   que el registro siga llegando a su archivo después de arrancar otra vez, el archivo del registro se cambia por
   dentro (`nucleo::registro`). Cargar una copia sí cierra y vuelve a abrir el Tablero (punto 6) y la pantalla lo dice
   antes: «El Tablero se cerrará y se abrirá solo para poner la copia.»
5. **Espacio y avance.** Antes de empezar se mira con `nucleo::disco::espacio` que la copia quepa en el disco de destino
   (lo que ocupa todo sin comprimir) y que la copia de la base quepa un momento en el disco de los datos; al cargar,
   que quepa lo sacado más el margen de siempre (`disco::PARAR`). La pantalla pregunta cada medio segundo cómo va
   (qué hace y cuánto lleva) y no se congela. Una copia a la vez. La copia se escribe como `.tablero.parcial` y solo al
   final toma su nombre: un corte no deja un archivo que parezca bueno. No se deja guardar dentro de la carpeta de datos.
6. **Cargar una copia, en dos partes, sin dañar nada si se corta.** Primero, con el servicio andando, se arma todo al
   lado (`datos\copia-temporal\datos`): se saca el zip, se revisa la base (`integrity_check`), se revisa que sus
   migraciones sean de esta versión o de una anterior, se lee su config.toml y se cifran las claves con DPAPI de este
   usuario. Si algo falla (copia dañada, de una versión más nueva, sin espacio), se borra lo armado y no se tocó nada.
   Al final se escribe la marca `datos\copia-cargar.json`; el Tablero se cierra y, al volver a abrir, antes de que
   nadie abra la base (`sesion::abrir`, con el candado tomado), lo de antes se aparta en
   `respaldos\antes-de-cargar-copia-<fecha>` y lo de la copia se pone en su lugar, moviendo carpetas (no copiando).
   Cada paso se puede repetir: si se va la luz a mitad, la próxima vez sigue donde iba. Por qué al abrir y no con la
   app abierta: Windows no deja mover una carpeta con un archivo abierto (la base, la sesión del motor), y al abrir
   todavía no hay nada abierto. Sin marca, lo armado a medias se borra al abrir.
7. **El respaldo de antes de cargar es lo de antes entero**: base, config.toml, claves, correos, adjuntos, WhatsApp,
   listas… en `respaldos\antes-de-cargar-copia-<fecha>`. Se ve en Configuración → Respaldos como «Antes de cargar una
   copia completa» y se puede borrar para liberar espacio. No tiene «Recuperar este»: ese botón solo cambia la base, y
   con los archivos de la copia quedaría mezclado. Se quedan donde estaban `registro\`, `respaldos\` y `exportes\`.
8. **Versiones.** Una copia de una versión anterior se carga y sus migraciones corren al abrir (con el respaldo
   «antes de actualizar» de siempre). Una de una versión más nueva (una migración que este programa no conoce) no se
   carga: «esta copia es de una versión más nueva del Tablero (…) que la de este PC (…): instale aquí esa versión o una
   más nueva y vuelva a cargarla. No se cambió nada.» Una con migraciones de igual número pero distintas (otra rama)
   tampoco: no abriría. Se revisa primero en `tablero-copia.json` (antes de sacar nada) y otra vez en la base.
9. **Correo con contraseña de aplicación (Gmail, hosting): no hay que volver a escribirla**, ni en el mismo PC, ni en
   otra cuenta de Windows, ni en otro PC: la clave va en la copia y al cargarla se cifra con DPAPI de quien la carga
   (comprobado en las pruebas: la clave se lee bien después de cargar). Solo pide volver a entrar si la clave se cambió
   en Gmail o en el hosting, o si esa clave no venía en la copia (punto 3).
10. **Microsoft 365: en general tampoco.** Se guarda el permiso de Microsoft que se renueva solo (no está atado al PC),
    así que sirve en otro PC. Vence si la cuenta pasa unos 90 días sin leerse, si se cambia la contraseña, si un
    administrador quita el acceso o si la organización exige equipos registrados; entonces la cuenta sale con «Volver a
    iniciar sesión» (lo de siempre). El Tablero viejo y el nuevo pueden tener el mismo permiso a la vez sin dañarse.
11. **WhatsApp: sigue vinculado, sin QR.** La sesión del motor va en la copia y se carga tal cual. Riesgos revisados en
    whatsapp-rust 0.8: (a) si el Tablero viejo y el nuevo usan la misma sesión a la vez, WhatsApp cierra uno
    (`StreamReplaced`); el motor ya lo muestra como «Abierto en otro programa» con «Volver a conectar», y no se
    reconecta solo; (b) si el Tablero viejo siguió usando el WhatsApp después de exportar, lo que le llegó a él no le
    llega al nuevo (WhatsApp entrega cada mensaje una vez por dispositivo) y las llaves de cifrado con algunos contactos
    quedan atrás: la biblioteca pide reenviar lo que no puede abrir (lo mismo que WhatsApp Web) y se arregla sola;
    (c) si WhatsApp ya no acepta la sesión (el celular la desvinculó, se volvió a vincular el viejo, o pasó mucho
    tiempo), el motor recibe `LoggedOut` y el número queda en «Desvinculado: toque «Volver a vincular»; lo guardado se
    queda»: no se rompe nada. Por eso no hizo falta poner los números en «Volver a vincular» a propósito al cargar.
    Avisos: al exportar la pantalla dice «No abra el Tablero viejo con este WhatsApp…»; al escoger la copia, lo mismo
    y que lo que le llegue al Tablero viejo después de la fecha de la copia no estará; y al abrir con la copia, el aviso
    lo repite.
12. **Si este PC ya tenía la sesión de ese mismo número y la usó después de hacer la copia, se deja la de aquí** (es la
    más nueva del mismo dispositivo; la de la copia quedó atrás). Pasa al cargar en el mismo PC una copia vieja.
13. **Rutas guardadas.** Todas las rutas de la base son relativas a la carpeta de datos (`correos.ruta_eml`,
    `adjuntos.ruta`, `wa_adjuntos.ruta`, `lista_archivos.ruta`, `archivos_por_borrar.ruta`; migraciones 0002, 0003,
    0021 y 0026): no hay nada que convertir. La prueba revisa que en la base cargada no quede la carpeta del otro PC.
    Lo de config.toml que es de un PC: `[claude] escribir` (carpetas que pueden no existir: el Tablero ya se las salta;
    al cargar se dice cuáles faltan), `[respaldo] copia_externa` (si ese disco no está, se dice) y `[claude] programa`
    (si Claude Code no está en esa ruta, el Tablero lo busca solo; si no lo halla, se dice). No se cambian solas: las
    cambia el usuario en Configuración.
14. **Lo demás que se «enlaza»:** el conector de Claude para Claude Desktop está en la configuración de Claude Desktop,
    fuera de la carpeta de datos: en otro PC hay que agregarlo otra vez (Configuración → Claude muestra el texto con la
    ruta de `tablero.exe` de ese PC). Las conversaciones con Claude del Tablero van en la base; las sesiones propias de
    Claude Code están en el perfil de Windows y no viajan: el Tablero ya sigue con la conversación guardada cuando no
    la encuentra. Los avisos de Windows se registran solos cada vez que abre la app. El Tablero no crea acceso directo:
    en otro PC se instala con `instalar.cmd` y el acceso directo lo hace el usuario. Whisper (audios a texto) está junto
    al programa, no en los datos: en otro PC hay que poner el modelo otra vez. La copia semanal a otro disco y sus
    claves siguen igual.
15. **Lo de trabajo a CSV se queda para Excel**, con otro nombre: la tarjeta se llama «Sacar a Excel lo de trabajo» y
    dice que no sirve para cargarlo en otro Tablero. La copia completa va arriba, en la misma sección de Configuración →
    Exportar.
16. **Nada en la carpeta temporal del computador** (pedido del usuario, tal cual: «no quiero nada en carpeta temporal
    del computador»). Todo lo que la copia arma de paso (la base y las sesiones al momento al exportar, la copia sacada
    al cargar) va dentro de la carpeta de datos, en `datos\copia-temporal\`, que se borra al terminar (y al abrir, si
    quedó de un corte). La copia no lleva `datos\temporal\` (los temporales del Tablero) y al cargar una esa carpeta se
    queda donde está. Solo las pruebas usan carpetas temporales de Windows (regla 1).
