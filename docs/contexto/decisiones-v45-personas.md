# Decisiones de la 0.4.5: personas, empresas y contratos (Contratos › Directorio)

Pedido del usuario: «¿voy a poder conectar personas, correos y contratos de manera clara?». Primera pieza del plan
grande (el contrato al centro; roles y permisos vienen después). Al juntar la versión, estas decisiones pasan a
`08-decisiones.md` con su número. Van igual en la edición completa y en la del cliente.

## La base (migración 0049, `nucleo::directorio`)

- **Tres tablas nuevas y una columna**: `roles` (los de fábrica y los que escribe el usuario), `participaciones`
  (persona × contrato × empresa opcional × rol opcional × desde/hasta opcionales, con `origen` manual o claude),
  `empresa_dominios` (un dominio de correo es de una sola empresa) y `personas.empresa_id` (la empresa habitual). Todo
  con `organizacion_id`, id en texto y fechas ISO: apto para PostgreSQL. La base solo crece. Los nombres
  (`participaciones`, `roles`) sirven para los permisos que vienen: en esta versión el rol solo dice quién es quién y
  no limita lo que nadie ve.
- **Los 18 roles de fábrica se siembran desde Rust, por organización y la primera vez que se piden**
  (`asegurar_roles`): la organización no existe cuando corre la migración (`base::asegurar_organizacion` va
  después). Un rol escrito por el usuario se reconoce sin tildes ni mayúsculas («sst» = «SST») y queda en la lista.
- **Una persona con el mismo contrato y el mismo rol no se repite**: se cambia (fechas, empresa). Con otro rol sí es
  otra participación (alguien puede ser Residente y SST del mismo contrato). «Hasta» no puede ser antes de «desde».
- **Un contrato está vigente** para una persona si el contrato está activo y hoy (hora de Colombia) cae entre su
  «desde» y su «hasta» (los vacíos no limitan).
- **Correo gratis nunca es de una empresa**: Gmail, Hotmail, Outlook, Yahoo, iCloud y 19 más (`CORREO_GRATIS`) no se
  aceptan como dominio ni sirven para reconocer una empresa: los usa cualquiera.
- Al **juntar dos personas** (`personas::unir`) los contratos de la que se va pasan a la que queda, y la empresa
  habitual se conserva si la que queda no tenía. Una ficha con empresa o en algún contrato **no se borra sola** al
  separar su último correo o número (`personas::separar`, `borrar.rs`): la puso el usuario.

## Lo que llega se ordena solo (`correo::clasificar`)

- **Orden del contrato de un correo**, de lo más dicho a mano a lo más adivinado: contrato de la cuenta → regla del
  remitente → **persona del directorio** → regla del dominio → **empresa del dominio** → código en el asunto → regla
  de palabra → pregunta. Lo dicho a mano (cuenta, regla exacta del remitente, regla del dominio) nunca lo pisa el
  directorio; la regla del dominio va antes que la empresa del dominio porque la escribió el usuario para eso.
- **Persona en un solo contrato vigente → ese contrato** (razón «persona del directorio»). **En varios**: si el
  asunto trae el código de uno de los suyos, ese; si no, va a Hoy › Por revisar con la pregunta «¿De qué contrato es
  el correo … de X? Está en varios contratos.» y **solo sus contratos** como opciones.
- **Empresa del dominio sin persona conocida**: si la empresa está en un solo contrato activo (es la empresa del
  contrato en el Registro, o alguien está en él por esa empresa), ese; si no, pregunta con los contratos de la
  empresa como opciones.
- Solo en correos recibidos y nunca de una dirección propia.

## Al decir quién es alguien («¿Quién es?», la ficha, la ficha del contrato)

- **Se ordena en ese momento lo que ya esperaba** (`datos::directorio::ordenar`): si la persona está en un solo
  contrato vigente, sus correos con la pregunta «¿de qué contrato es?» quedan en él (`pendientes::poner_contrato`,
  razón «persona del directorio») y sus **chats de trabajo** individuales sin contrato también (por el número del
  chat o por su LID, vía `wa_contactos`). Nunca se toca lo que ya tiene contrato.
- **Nunca se marca un chat de trabajo** desde el directorio: eso agranda lo que Claude lee y lo decide el usuario en
  el chat. Un chat sin marcar o sin decidir se queda así.
- **No hay preguntas de Por revisar para chats**: el contrato de un chat se escoge en el chat, como siempre.
- Después no se vuelve a llenar solo el contrato de un chat: el usuario pudo dejarlo «Sin contrato» a propósito.
- En «¿Quién es?» desde un correo con dominio propio (no gratis), una casilla marcada de fábrica dice «Los correos
  de @dominio son de esta empresa». Si ese dominio ya es de otra empresa, se queda como estaba (se cambia en
  Empresas).

## La pantalla

- **WhatsApp › Personas pasó a Contratos › Directorio** (pestaña «Directorio» junto a «Registro»), con tres
  píldoras: **Personas** (tabla con empresa, contratos y rol, correos y números, y buscador con `sinAcentos`),
  **Empresas** (nombre, NIT, tipo y dominios) y **Quién le escribe** (lo de antes: por contrato, por etiqueta, Mi
  equipo y quién le escribe más). `ir("resumen")` e `ir("personas")` llegan ahí (`ALIAS_VISTA`). `verResumen`,
  `abrirFicha` y `numeroLegible` salieron de `app.js` a `ui/directorio.js`.
- **La ficha de una persona** (cajón): nombre, empresa, Mi equipo y nota; en qué contratos está (Cambiar, Quitar y
  «Agregar a un contrato» con rol, empresa, desde y hasta; el rol se escoge de la lista o se escribe uno nuevo);
  correos y números (Agregar, Quitar); y «Es la misma persona que…» (Juntar).
- **«¿Quién es?»**: un botón en el correo abierto (bajo el remitente; si ya está, muestra sus contratos y rol) y en
  el encabezado de un chat individual (no en grupos). Si ya tiene ficha abre la ficha; si no, un paso corto: alguien
  nuevo o alguien que ya está, empresa (sugerida por el dominio) y una o más filas contrato + rol.
- **La ficha del contrato** tiene «Personas del contrato» (quién, rol, empresa; «Agregar persona») y «Chats del
  contrato» (los de trabajo con este contrato), por un gancho (`window.personasDelContrato`) para tocar
  `contratos.js` lo mínimo.
- Textos que decían «WhatsApp › Personas» (Correo y Hoy) ahora dicen «Contratos › Directorio».

## Claude

- **La herramienta `contratos` del Claude principal trae `personas`** en cada contrato: nombre (como dato no
  confiable: puede venir de la firma de un correo), empresa, rol, desde y hasta; de sus correos solo los que aparecen
  como remitente en `claude_correos` y de sus chats solo los ids de `claude_chats` (lo de trabajo, por las vistas de
  siempre). Nada personal. Los demás Claude (etiquetas, Vigilante, agentes, listas) ven los contratos como antes.
  Se extendió `contratos` en vez de crear una herramienta para leer.
- **Herramienta nueva `cambiar_persona`** (solo el principal, en `SUYAS` y `ANOTACIONES`): pone a alguien en un
  contrato con rol y empresa, le cambia el rol o lo saca (`quitar`). La persona se busca por su **nombre exacto**
  (sin tildes ni mayúsculas; con dos iguales no adivina) o por un correo o número suyo; sin ficha, ese correo o
  número tiene que ser de lo que Claude lee. Acción «persona»: con poder total se hace en seguida, con «Hecho por
  Claude» y «Deshacer» (vuelve a la foto de antes: empresa y contratos de esa persona; si el usuario cambió algo
  después, no se pisa y se le dice «Contratos › Directorio»). A Claude no se le devuelven nombres.
- La lista del principal queda en 31 herramientas, por debajo de las 23.000 letras
  (`cada_herramienta_lleva_sus_marcas_y_la_lista_no_crece`).
