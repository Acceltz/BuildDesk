# Decisiones de la 0.4.5: conexión (correo, WhatsApp y Claude listos para conectar)

Las numera el coordinador al juntar. Pedido del usuario: «dejar WhatsApp, correo y Claude listos para conectar, fácil
para un novato».

- **La bienvenida de Hoy son tres pasos: Correo, WhatsApp y Claude**, en ese orden, cada uno con su estado
  («Funciona», «Falta» o «Con problema» y qué hacer) y su botón para hacerlo ahí mismo o ir a donde se hace. Los estados
  salen de un solo lugar (`ui/conexiones.js`, `estadosConexion`), el mismo de Sistema, para que nunca digan cosas
  distintas. Porque: antes eran dos pasos y Claude aparecía aparte, y el usuario nuevo no veía de un vistazo qué le
  faltaba.
- **La bienvenida sale mientras falte alguno de los tres**; si solo hay un problema (una cuenta con error, un número
  desvinculado), no sale: Hoy ya lo avisa con su franja roja y su botón. Porque: no repetir el mismo aviso dos veces ni
  sacar la bienvenida a quien ya tiene todo conectado.
- **Se puede saltar y volver**: «Ahora no» la cierra (queda guardado en esta ventana, como antes) y dice dónde volver a
  verla; «Ver la bienvenida otra vez», en Sistema › Cuentas › Conexiones, la trae de nuevo. Cada paso se puede hacer en
  cualquier orden.
- **Conexiones es una parte nueva de Sistema, la primera de la pestaña Cuentas** (13 partes; `irSistema("cuentas")`
  sigue llevando a Correo). Junta los tres estados, cada uno con «Probar». Porque: es lo primero que busca quien
  configura BuildDesk, y así no se repite lo que ya hacen Correo, WhatsApp y Claude en sus partes.
- **«Probar» el correo entra de verdad y sale, sin bajar ni enviar nada** (`correo::probar`): IMAP abre Recibidos en
  solo lectura y cierra; en Gmail y hosting además entra al servidor de salida (inicia sesión y sale, sin enviar); en
  Microsoft renueva el permiso (guarda el token nuevo, como al leer) y pregunta quién es. No cambia el estado de la
  cuenta; si entra y estaba con error, la revisión empieza en seguida. Cada paso espera 30 s como mucho (al leer siguen
  siendo 120 s). Todas las cuentas se prueban a la vez.
- **Los errores del correo se dicen para un novato** (`correo::probar::explicar`), también al agregar una cuenta y al
  «Volver a conectar»: Gmail con la contraseña normal («use la contraseña de aplicación»), IMAP apagado (dónde
  prenderlo), Google que frena por seguridad, sin internet o servidor mal escrito, certificado que no corresponde, y la
  salida que no acepta la clave. Lo que ya estaba dicho para el usuario no se cambia.
- **Gmail tiene una guía de 4 pasos dentro del formulario** con los enlaces directos de la cuenta de Google
  (verificación en dos pasos y Contraseñas de aplicaciones) y qué hacer si la página dice «no disponible». La
  contraseña de aplicación se guarda sin espacios (Google la muestra en grupos de 4). El hosting tiene su propia ayuda
  (qué pedirle al proveedor). El tipo dice «Gmail (o correo de empresa en Google)».
- **WhatsApp se vincula por dos caminos iguales, lado a lado**: «Con el código QR» y «Con el número de teléfono»
  (`vincularDosCaminos`, numeros.js), en Sistema › Cuentas › WhatsApp, al «Volver a vincular» (el número vuelve a
  esperar y sale el mismo bloque) y en el paso de WhatsApp de la bienvenida, que se vincula ahí mismo. Los pasos de
  siempre (`pasosVinculo`) valen para los dos.
- **El código de 8 letras dice cuánto le queda** (la biblioteca dice que sirve 180 s, `PairCodeUtils::code_validity`),
  con un reloj de un segundo que solo corre mientras se ve un código vigente, y «Pedir otro». Cada toque de «Pedir el
  código» o «Pedir otro» anula el anterior (`cancel_pair_code`): la biblioteca no da otro mientras el primero sigue
  vigente, y dos códigos a la vez hacen fallar el celular.
- **«Demasiados pedidos» no es «número malo»**: WhatsApp contesta `bad-request` también cuando se piden muchos
  seguidos; ese caso (y `rate-overlimit`) dice «espere unos 5 minutos y vuelva a pedirlo» (o lo que diga WhatsApp si
  manda cuánto esperar), y solo después sugiere revisar el número o usar el QR. «No disponible para su número» dice
  «use el código QR»; sin conexión, «espere a que vuelva a salir el código QR».
- **El código pedido se guarda en la pantalla por número**, así no se pierde cuando el QR cambia y la tarjeta se vuelve
  a dibujar; mientras se escribe el número del celular no se repinta.
- **«Probar» Claude nunca le pregunta nada a Claude** (no gasta): mira que Claude Code esté y tenga la sesión
  (`claude_listo`, `claude auth status`) y con qué cuenta (`claude_cuenta`). El estado de Claude incluye si BuildDesk
  deja que Claude lea lo de trabajo (`[claude] leer`): si no, el paso dice «Falta» con «Dejar que Claude lea» (dos
  toques; BuildDesk se reabre). Si falta instalar o entrar, los pasos en palabras sencillas, que hace falta un plan de
  Claude (Pro o Max) y los enlaces oficiales (planes y la instalación de Claude Code). «Conectar BuildDesk a Claude
  Desktop» es el de la 0.4.4 (`asistente/nuevo.rs`), sin repetirlo.
- **Edición -a: Microsoft no aparece** (sin el registro en Microsoft Entra no conecta): el tipo «Microsoft 365» del
  formulario no se agrega con `edicionA()` (y lleva `data-solo-completa`), su ayuda y la tarjeta «Microsoft 365 y
  Outlook» de Sistema › Cuentas › General llevan `data-solo-completa`, y si se escribe una dirección de Outlook o
  Hotmail se dice que todavía no se puede. La parte General se llama «General (correo, respaldo diario y
  actualizaciones)», sin Microsoft, en las dos ediciones. En la edición completa todo sigue igual.
- **«Traer historial del celular» bien a la vista** (pedido del usuario: «pon un botón de importar o algo así»). En
  WhatsApp, los dos botones de solo ícono pasan a un menú con texto, «Importar ▾», con «Traer historial del celular
  (Android, por cable o desde una carpeta copiada al PC)» e «Importar un chat exportado (.zip o .txt)»; se cierra con
  un clic afuera, como los demás menús (`data-desplegable`). Una vez vinculado el número, la bienvenida, Conexiones y
  Sistema › Cuentas › WhatsApp dicen «¿Quiere traer el historial viejo de su celular?» con el mismo botón, y Ctrl K
  los encuentra («importar», «celular», «historial»). Abren lo mismo de antes (`abrirCable`, `importarElegir`): el
  cable y la copia no cambian. Va en las dos ediciones. Porque: con solo un ícono el usuario no lo encontraba, y un
  menú con texto cabe a 800 px de ancho.
