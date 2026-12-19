# BuildDesk

**BuildDesk junta en una sola ventana el correo y el WhatsApp de sus obras**, los ordena por contrato y le dice qué
tiene pendiente hoy. Está hecho para quien dirige o hace interventoría de obras: residentes, directores, interventores
y supervisores que reciben actas, requerimientos y cronogramas por correo, y además pasan el día en grupos de WhatsApp.

Es un programa para Windows. Todo lo que lee queda guardado **en su PC**, no en internet. Si usted tiene Claude (la
inteligencia artificial de Anthropic), BuildDesk lo pone a trabajar para usted: le resume el día, le propone
respuestas, le arma listas de cotización y hace en BuildDesk lo que usted le pida. **Claude solo envía un mensaje
cuando usted se lo pide**, y antes de salir le da 30 segundos para cancelarlo.

![La pantalla Hoy de BuildDesk: lo pendiente de todos los contratos en una tabla](docs/capturas/hoy.png)

*Todas las imágenes de esta guía son de BuildDesk con datos inventados (contratos, correos y chats de muestra).*

## Contenido

- [Cómo instalarlo](#cómo-instalarlo)
- [Los primeros pasos](#los-primeros-pasos)
- [Lo que hay en cada sección](#lo-que-hay-en-cada-sección): Hoy, Correo, WhatsApp, Contratos y Claude
- [Cómo le ayuda Claude](#cómo-le-ayuda-claude)
- [Sistema: los ajustes](#sistema-los-ajustes)
- [Se actualiza solo](#se-actualiza-solo)
- [Sus datos y su privacidad](#sus-datos-y-su-privacidad)
- [Preguntas frecuentes](#preguntas-frecuentes)
- [Para desarrolladores](#para-desarrolladores)

## Cómo instalarlo

Necesita un PC con **Windows 10 u 11**. No hace falta saber de programas ni ser administrador del PC.

1. Entre a la página de la última versión: **[github.com/Acceltz/BuildDesk/releases/latest](https://github.com/Acceltz/BuildDesk/releases/latest)**.
2. Más abajo, en «Assets», toque el instalador de la edición que quiere (ver abajo, «¿Cuál bajo?») para bajarlo.
3. Abra el archivo que bajó (doble clic; suele quedar en la carpeta «Descargas»).
4. Windows puede mostrar un cuadro azul que dice **«Windows protegió su PC»**. Sale porque BuildDesk todavía no
   tiene la firma de un certificado de pago, no porque tenga algo malo. Toque **«Más información»** y luego
   **«Ejecutar de todas formas»**.
5. Toque **«Instalar»**. No hace preguntas ni pide clave de administrador.

   ![El cuadro del instalador de BuildDesk con el botón «Instalar»](docs/capturas/instalador.png)

6. Al terminar, toque **«Abrir BuildDesk»**. Desde ahí, lo abre con el acceso **«BuildDesk»** del escritorio o del
   menú Inicio.

**¿Cuál bajo?** Desde la 0.4.5 hay dos ediciones, en la misma página:

| | `BuildDesk-instalar.exe` (completa) | `BuildDesk-instalar-a.exe` (edición -a) |
|---|---|---|
| Secciones | Hoy, Correo, WhatsApp, Contratos, Claude, Sistema y las siete «En construcción» | Solo lo terminado: Hoy, Correo, WhatsApp, Contratos, Claude y Sistema |
| Correo | Gmail, hosting y Microsoft 365 (Outlook) | Gmail y hosting (Microsoft 365, Outlook y Hotmail todavía no) |

Cada copia se actualiza sola con su misma edición. En la -a, la versión (Sistema › Cuentas › General) termina en
«-a», y el menú es más corto:

![La edición -a: el menú solo con Hoy, Correo, WhatsApp, Contratos y Claude](docs/capturas/edicion-a.png)

Si a su PC le falta una pieza de Microsoft que BuildDesk necesita (WebView2, que ya viene en Windows al día), el
instalador la baja y la instala solo, después de revisar que viene firmada por Microsoft.

## Los primeros pasos

### 1. Una clave para abrir (si quiere)

La primera vez BuildDesk le pregunta si quiere ponerle una clave. Con clave, quien use su PC no ve sus correos ni sus
chats. Si la olvida, la cambia confirmando con Windows (su PIN, su huella o la clave de Windows) y no pierde nada.
Puede ponerla o quitarla después en **Sistema › Usuarios y permisos**.

| La primera vez | Cada vez que abre BuildDesk (con clave) |
|---|---|
| ![BuildDesk pregunta si quiere ponerle una clave](docs/capturas/clave-primera.png) | ![BuildDesk pide la clave para abrir](docs/capturas/clave.png) |

### 2. Conectar el correo, WhatsApp y Claude

En **Hoy** le aparece «Bienvenido a BuildDesk» con tres pasos. Cada uno dice si «Funciona», si «Falta» o si tiene un
problema, y trae su botón. Los hace en el orden que quiera; si la cierra con «Ahora no», la vuelve a ver en
**Sistema › Cuentas › Conexiones**.

![La bienvenida con los tres pasos: Correo, WhatsApp y Claude](docs/capturas/bienvenida.png)

- **Correo:** escriba su dirección y su contraseña. Con **Gmail** hace falta una «contraseña de aplicación»: BuildDesk
  le muestra los 4 pasos, con botones que abren la página justa de su cuenta de Google. Con el correo de su empresa
  (hosting) pídale al proveedor el servidor IMAP. Con **Outlook o Microsoft 365** de una empresa se inicia sesión en la
  página de Microsoft (solo en la edición completa). Puede agregar varias cuentas.
- **WhatsApp:** toque «Conectar WhatsApp» (BuildDesk se cierra y se abre solo). Después hay dos caminos, uno al lado
  del otro: **leer el código QR** con el celular (WhatsApp › **Dispositivos vinculados** › **Vincular un
  dispositivo**), o **escribir su número** y BuildDesk le da un código de 8 letras para escribir en el celular («Vincular
  con el número de teléfono»; dura unos 3 minutos y puede pedir otro). Sus chats empiezan a llegar a BuildDesk.
  Ojo: BuildDesk no es un programa oficial de WhatsApp. WhatsApp (Meta) podría suspender una cuenta que usa
  programas que no son suyos; BuildDesk se porta como WhatsApp Web, pero el riesgo existe.

  ![Vincular WhatsApp: el código QR a la izquierda y el código de 8 letras a la derecha](docs/capturas/whatsapp-vincular.png)
- **Claude:** la bienvenida revisa si Claude está instalado en su PC y con su sesión abierta, y le dice qué falta en
  palabras sencillas. Si usa Claude Desktop (la app de chat), **«Conectar BuildDesk a Claude Desktop»** lo conecta con
  un toque (antes guarda una copia de la configuración de Claude Desktop). Es opcional.

Cuando los tres están listos, la bienvenida se va sola. En **Sistema › Cuentas › Conexiones** ve los tres de un
vistazo, cada uno con **«Probar»** (entra y sale sin bajar ni enviar nada, y sin gastar consultas de Claude). Abajo a
la izquierda siempre ve si el correo, el WhatsApp y Claude están al día (un punto verde) o si algo necesita su
atención.

![Sistema › Cuentas › Conexiones con el correo, WhatsApp y Claude en «Funciona»](docs/capturas/conexiones.png)

## Lo que hay en cada sección

El menú de la izquierda tiene las secciones que ya funcionan: **Hoy, Correo, WhatsApp, Contratos y Claude**. Las que
dicen «En construcción» (obra, financiero, jurídico…) son lo que viene (la edición -a no las muestra). Arriba está el filtro **Contrato** (para ver
solo uno), el buscador (**Ctrl + K**: busca y lleva a cualquier parte) y **Crear**.

### Hoy: lo que tiene pendiente

Una tabla con todo lo que pide algo de usted, de todos los contratos: correos que piden respuesta, **plazos en días
hábiles** (con festivos de Colombia), chats esperando su respuesta y borradores que Claude le dejó. Cada fila se abre
con «Abrir» y se da por hecha con ✓. Lo urgente va en rojo suave, lo que vence pronto en ámbar y lo que propone
Claude en naranja suave, cada fila con su raya de color a la izquierda.

**Descartar.** Si algo no le toca a usted, tóquele el botón del círculo tachado (al lado del ✓): sale de Hoy sin
contar como hecho, y en Correo y WhatsApp sigue igual. Abajo sale un aviso con **«Deshacer»** por si se equivocó. Lo
descartado queda debajo de la tabla, en **«Descartados»**, con «Devolver a Hoy». Si en ese chat le vuelven a escribir
algo que pide respuesta, vuelve solo a Hoy.

![Hoy con «Descartados» abierto debajo de la tabla y el aviso «Deshacer»](docs/capturas/hoy-descartar.png)

Después de cada actualización, arriba sale una tarjeta **«BuildDesk se actualizó»** con lo nuevo en una lista (la de
la primera imagen de esta guía); «Ver la guía con imágenes» abre la página de la versión, con capturas. Más abajo está el **Resumen del día** que hace Claude cada mañana: qué le pidieron, qué vence y
qué está sin responder, con botones que llevan al correo o al chat.

![El Resumen del día de Claude en Hoy](docs/capturas/hoy-resumen.png)

### Correo: tres columnas

A la izquierda, sus cuentas y los filtros; en el medio, los correos; a la derecha, el que está leyendo. Cada correo
llega con su **contrato**, su **prioridad** (P1 urgente, P2 hoy, P3 para saber, P4 ruido) y su plazo si lo tiene.
BuildDesk lo decide por palabras del correo («requerimiento», «póliza», «se solicita»…) y por reglas que usted pone;
si se equivoca, usted lo cambia con un clic. «Hecho» lo saca de lo pendiente.

![El correo en tres columnas, con un acta de avance abierta](docs/capturas/correo.png)

**Nivel del remitente.** Si BuildDesk clasificó mal a alguien (por ejemplo, la oficina de movilidad siempre le llega
como P3 y para usted es P2), abra uno de sus correos y en **«Nivel del remitente»** escoja el nivel. Cambia sus
correos por hacer y también los que lleguen después. El aviso de abajo trae «Deshacer», y la lista de los remitentes
que usted cambió está en **Sistema › Etiquetas** («Quitar» deja que BuildDesk vuelva a decidir).

![Un correo con «Nivel del remitente» en P2 y el aviso «Deshacer»](docs/capturas/correo-nivel.png)

**Anchos a su gusto.** Arrastre con el ratón el borde entre dos columnas para hacer más angosta la lista de correos
o más ancho el correo que está leyendo. Sirve en Correo, en WhatsApp, en la barra de Claude, en las fichas y en
cualquier tabla. BuildDesk lo recuerda, y con **doble clic** en el borde vuelve a como venía. El menú de la izquierda
no se mueve.

![Arrastrando el borde entre la lista de correos y el correo abierto](docs/capturas/anchos.png)

### WhatsApp: chats y listas

**Chats.** Sus chats de WhatsApp, marcados **De trabajo**, **Personales** o **Sin decidir**. Los de trabajo se pueden
unir a un contrato y ponerles etiquetas. Puede leer y responder desde aquí (si prende el envío) y sacar un PDF de un
chat como evidencia.

![WhatsApp › Chats con el grupo del comité de obra abierto](docs/capturas/whatsapp-chats.png)

**Importar ▾.** Arriba de la lista de chats, el menú **«Importar»** trae lo que ya estaba en su celular:
**«Traer historial del celular»** (años de mensajes y fotos, desde la copia de WhatsApp de un celular **Android**, con
el cable o desde una carpeta copiada al PC) e **«Importar un chat exportado»** (el .zip o .txt de «Exportar chat»).
Lo que llega por varios caminos no se repite.

![WhatsApp con el menú «Importar» abierto](docs/capturas/whatsapp-importar.png)

**Listas.** Para pedir lo mismo a varias personas: cotizaciones a proveedores, hojas de vida… Usted (o Claude) arma
la lista, revisa el mensaje y aprueba; BuildDesk los envía **de a uno, en horario de oficina**, y anota quién
respondió y qué dijo (por ejemplo, el precio).

![Una lista para cotizar tubería con cuatro proveedores](docs/capturas/whatsapp-listas.png)

### Contratos: la ficha de cada obra y el Directorio

**Registro.** Sus contratos (de obra o de interventoría). Cada uno tiene su **ficha**: lo pendiente de ese contrato,
sus correos y chats, sus **personas** (con su rol y su empresa), sus cuentas de correo y las **reglas** que mandan
correos a ese contrato (por ejemplo, todo lo que llega de un dominio).

![La ficha del contrato C-014 con «Personas del contrato» y «Chats del contrato»](docs/capturas/contratos.png)

**Directorio.** Quién es quién en cada contrato. En **Personas** está cada una con su empresa, sus correos y números,
y en qué contratos está y con qué rol (Residente de obra, SST, Supervisor de la entidad… o uno que usted escriba); un
clic abre su ficha para ponerla en otro contrato, cambiarle el rol o juntarla con otra ficha. En **Empresas**, cada
empresa con su NIT y sus dominios de correo. **Quién le escribe** muestra quién le escribe más, por contrato y por
etiqueta. El rol, por ahora, solo dice quién es quién: no cambia lo que cada persona puede ver.

![Contratos › Directorio con las personas, su empresa y su rol en cada contrato](docs/capturas/directorio.png)

**«¿Quién es?».** En un correo abierto (debajo del remitente) o en el chat de una persona, toque **«¿Quién es?»** y
diga una sola vez quién es, de qué empresa y en qué contratos está. Desde ahí, lo que llegue de esa persona **se
ordena solo en su contrato**; si está en varios, BuildDesk le pregunta en Hoy › Por revisar, con solo los suyos.
También puede pedírselo a Claude («pon a Diana Torres como SST del C-014»), con «Deshacer».

![«¿Quién es?» desde un correo: alguien nuevo, su empresa y su contrato con el rol](docs/capturas/quien-es.png)

### Claude: su asistente

La conversación con **Claude**, que ve todo lo de trabajo. A la izquierda están también un Claude por cada etiqueta
que usted quiera (por ejemplo, uno solo para «Proveedores») y los agentes que trabajan en paralelo en tareas largas.

**Claude hace lo que usted le pide.** Si le dice «crea la etiqueta Actas C-014 y ponle el acta n.º 7», «pon este
remitente en P2» o «quita esto de Hoy», lo hace en seguida y queda un recuadro **«Hecho por Claude»** con
**«Deshacer»**. Hay cosas que siempre le pregunta primero con una tarjeta de **«Sí, hazlo»** y **«No»**: borrar
(con dos toques) y todo lo que le deja leer más de lo que ya lee, como un chat que no es de trabajo o una carpeta
nueva. Nada de eso pasa hasta que usted toca «Sí, hazlo».

![La sección Claude con una tarjeta «Sí, hazlo» para leer un chat que no es de trabajo](docs/capturas/claude.png)

**Claude envía cuando usted se lo pide.** Si le escribe, por ejemplo, «escríbele al residente del C-014 que ya revisé
el acta», Claude prepara el mensaje y queda **«Por salir»** 30 segundos, con **«Cancelar»**. Para que salga así,
directo, tienen que cumplirse tres cosas en **su último mensaje**: que diga que envíe («escríbele», «mándale»,
«dile»…), que nombre a la persona (su nombre, su número o su correo) y que sea alguien conocido (un chat que Claude
ya lee, o un correo al que usted ya le escribió). Si falta algo de eso, o es alguien nuevo, Claude no lo envía: le
deja una tarjeta para que usted decida. Todo pasa por la cola de envío, que respeta el interruptor de **Sistema ›
Envío**, y queda anotado en el Registro.

![«Hecho por Claude» con «Deshacer» y un mensaje «Por salir» con «Cancelar»](docs/capturas/claude-hecho.png)

**«Pensando…».** Mientras Claude trabaja, la burbuja dice qué está haciendo («Leyendo 3 archivos»), cuánto lleva y
cuántos pasos va. Si escribe otra pregunta mientras tanto, queda en cola y sale sola cuando Claude termine.

![Claude pensando: «Leyendo 3 archivos · 8 s · 3 pasos»](docs/capturas/claude-pensando.png)

**Cerrar tema.** Cuando termine un asunto, toque **«Cerrar tema»** (debajo de donde escribe). Lo hablado no se
borra: queda completo en el Historial y en pantalla se ve plegado, como «Tema cerrado el …», que se abre con un clic.
Claude solo lo vuelve a leer si usted se lo pide («revisa lo que hablamos de…»), así cada conversación nueva arranca
liviana.

![Un tema cerrado, abierto con un clic, encima de la conversación de hoy](docs/capturas/claude-historial.png)

**Agregar agente.** Junto a «Agentes y Vigilante» está el botón **«Agregar agente»**: escriba la tarea, escoja una
etiqueta o unos chats, y un agente se pone a trabajar en paralelo, igual que los que abre Claude. Lee, deja
propuestas y nunca envía.

Desde cualquier pantalla, **Ctrl + J** abre la **barra de Claude** a la derecha: le pregunta sin salir de lo que está
mirando, y Claude sabe qué tiene abierto.

![La barra de Claude abierta junto al correo](docs/capturas/claude-barra.png)

## Cómo le ayuda Claude

- **Lee solo lo de trabajo.** Los correos con la etiqueta «Personal» y los chats que no son de trabajo no los ve
  nunca.
- **Usted manda.** Claude deja borradores de respuesta, propone contrato, prioridad o etiqueta, arma listas y
  resúmenes, y hace en BuildDesk lo que usted le pide (con «Deshacer»). **Nunca envía por su cuenta**: solo cuando
  usted se lo pide en su último mensaje, y aun así le da 30 segundos para cancelar.
- **Notas de voz.** Pídale «mándale un audio a…» y la respuesta sale como nota de voz de WhatsApp, con la voz de
  Claude (también queda «Por salir», para escucharla o cancelarla). En **Sistema › Claude › «Voz de Claude»** escoge
  entre 10 voces y la velocidad. La voz se baja una sola vez (unos 131 MB), y solo cuando usted toca «Bajar la voz» o
  pide el primer audio. Puede usarse para el trabajo, pero no para hacerse pasar por otra persona.

  ![Sistema › Claude › «Voz de Claude» con las 10 voces y la velocidad](docs/capturas/sistema-voz.png)
- **El Vigilante** (abajo a la izquierda) mira los chats de las etiquetas que usted escoja y, cuando alguien espera
  respuesta, le deja un borrador listo.
- **Usa el Claude de su PC.** BuildDesk trabaja con **Claude Code**, instalado en su PC con **su** cuenta de Claude
  (su suscripción). Para usarlo: instale Claude Code ([claude.com/claude-code](https://claude.com/claude-code)),
  inicie sesión con su cuenta de Claude y en BuildDesk prenda **Sistema › Claude › «Dejar que Claude lea»**. Sin
  Claude, BuildDesk funciona igual (solo no hay resumen, borradores ni listas automáticas).
- **También en Claude Desktop.** En Sistema › Claude, el bloque «Conectarlo en Claude (una sola vez)» le da el texto
  para que Claude Desktop (la app de chat) también pueda leer lo de trabajo de BuildDesk.

![Sistema › Claude: «Claude conectado» con el nombre «Claude de la oficina»](docs/capturas/sistema-claude.png)

Arriba de Sistema › Claude se ve **qué cuenta de Claude está conectada** y le puede poner un nombre («Claude de la
oficina»). Si un día abre BuildDesk con otra cuenta de Claude, le avisa y con **«Reconectar Claude»** todo sigue con
la de ahora.

**¿Cuánto gasta?** En **Sistema › Costos y plazos** ve los tokens (lo que «lee y escribe» Claude) de hoy, de los
últimos 7 días y del mes, quién los gastó y cuánto costarían en dólares si se pagaran aparte (su suscripción no le
cobra eso). Abajo a la izquierda, la línea **Claude** dice cuánto lleva del límite de la semana.

![Sistema › Costos y plazos: el uso de tokens de Claude](docs/capturas/sistema-costos.png)

Más abajo, **«Todo el historial»** muestra el gasto mes por mes, desde lo más viejo que tenga Claude Code; toque un
mes para ver sus días y quién gastó. BuildDesk no borra nunca ese registro, aunque Claude Code borre sus archivos
viejos.

![«Todo el historial»: los tokens de Claude mes por mes](docs/capturas/sistema-costos-meses.png)

## Sistema: los ajustes

El botón **Sistema** (abajo a la izquierda, en letras anaranjadas) tiene todos los ajustes: cuentas de correo y de
WhatsApp, Claude, el **envío**, etiquetas y reglas, avisos, espacio y respaldos, el registro de lo que pasó, la clave y
el uso de Claude.

**Avisos de Windows.** BuildDesk le avisa en la esquina de la pantalla cuando llega algo de trabajo. Con el
interruptor de arriba los apaga todos, o los silencia **1 hora** o **hasta mañana a las 7:00** (vuelven solos).
Mientras están apagados, junto a Sistema se ve una campanita tachada.

![Sistema › Avisos con el interruptor «Avisos de Windows»](docs/capturas/sistema-avisos.png)

**Un ayudante.** Con la ventana grande, en Sistema aparece un pequeño Claude animado que le da un consejo de la
pestaña que está mirando. No gasta nada: sus consejos vienen escritos en el programa.

![El ayudante de Sistema con un consejo](docs/capturas/ayudante.png)

**Claro u oscuro.** BuildDesk usa los colores «Oficina»: azul petróleo y grises calmados, pensados para muchas horas
de pantalla. El botón del sol y la luna, arriba a la derecha, cambia el tema: **Claro**, **Oscuro** o **Como
Windows** (así viene); también está en Sistema › Cuentas › General, en «Tema de la pantalla».

![«Tema de la pantalla» en Sistema › Cuentas › General](docs/capturas/tema.png)

| Hoy | WhatsApp |
|---|---|
| ![Hoy en modo oscuro](docs/capturas/hoy-oscuro.png) | ![WhatsApp en modo oscuro](docs/capturas/whatsapp-oscuro.png) |

## Se actualiza solo

BuildDesk busca versiones nuevas en esta página de GitHub y **se actualiza solo al cerrarlo**. No pierde nada: ni sus
datos, ni el WhatsApp vinculado, ni sus cuentas de correo. Cada versión va firmada: BuildDesk solo acepta las que
publica su autor. Si una versión nueva no abre bien en su PC, **vuelve sola a la anterior** y se lo dice.

En **Sistema › Cuentas › General › Actualizaciones** puede escoger «Avisar y yo toco Actualizar» en vez de que sea
solo, buscar una versión nueva ya y ver qué trajo la última.

![Sistema › Cuentas › General › Actualizaciones](docs/capturas/sistema-general.png)

## Sus datos y su privacidad

- **Todo queda en su PC.** Correos, chats, claves y respaldos se guardan en la carpeta
  `C:\Users\<su usuario>\BuildDesk\datos`. No hay nube ni servidor de BuildDesk.
- **Nada sale sin su permiso.** El **envío** viene **apagado**: mientras no lo prenda en **Sistema › Envío**,
  BuildDesk no envía ningún mensaje ni correo. Prendido, Claude solo envía lo que usted le pide (y le da 30 segundos
  para cancelarlo); el interruptor del envío no lo puede tocar Claude.
- **Lo que lee Claude** (solo lo de trabajo) viaja a los servidores de Anthropic, como cualquier conversación con
  Claude. Si no quiere eso, deje Claude apagado.
- Las contraseñas del correo se guardan cifradas por Windows.
- Respaldo diario automático de la base en `datos\respaldos`, y una copia semanal a otro disco o memoria USB si la
  escoge en Sistema › Espacio y respaldos.

## Preguntas frecuentes

**¿Dónde están mis datos?**
En `C:\Users\<su usuario>\BuildDesk\datos` (cambie `<su usuario>` por el nombre de su usuario de Windows). Ahí están la
base (`tablero.db`), los archivos de correos y chats, los respaldos y las claves cifradas. No la mueva a OneDrive ni a
Dropbox: BuildDesk no abre una carpeta que se sincroniza.

**¿Cómo lo desinstalo?**
Configuración de Windows › **Aplicaciones** › Aplicaciones instaladas › **BuildDesk** › **Desinstalar**. El
desinstalador **no borra sus datos**: le dice en qué carpeta quedan. Si vuelve a instalar, los encuentra ahí. Si ya no
los necesita, borre esa carpeta usted mismo.

**¿Y si uso otra cuenta de Windows en el mismo PC?**
Con el instalador, cada cuenta de Windows instala el suyo y tiene sus propios datos (y conecta su WhatsApp y su
correo); sus claves quedan con el candado de esa cuenta de Windows. Si en cambio varias cuentas abren el mismo BuildDesk (una instalación con los datos junto al programa, en una
carpeta que todas ven), cualquier cuenta del PC lo abre con los mismos correos, sin volver a conectarlos; si ya está
abierto en la otra cuenta, BuildDesk se lo dice en vez de abrirse dos veces.

**¿Cómo apago los avisos?**
Sistema › Avisos › interruptor «Avisos de Windows» (todos), o «Silenciar por…» un rato. En la misma pantalla escoge
qué avisa: solo los chats de trabajo, todos o ninguno, y en el correo solo lo que escribe una persona o solo lo
urgente.

**¿BuildDesk o Claude envían mensajes solos?**
No. El envío viene apagado. Prendido, sale lo que usted aprueba: una respuesta que usted envía, una lista que usted
revisó (de a uno y en horario) o un mensaje que usted le pidió a Claude con sus palabras («escríbele a…»), que
espera 30 segundos «Por salir» con «Cancelar». Si no se lo pidió así, o es alguien nuevo, Claude le pregunta antes.

**¿Necesito Claude?**
No. Sin Claude tiene el correo y el WhatsApp juntos, ordenados por contrato, con prioridades, plazos y avisos. Claude
agrega el resumen del día, los borradores, las listas, la conversación y las notas de voz.

**¿Cómo paso los audios de WhatsApp a texto?**
Solo. La primera vez BuildDesk baja por detrás su modelo de voz (574 MB, una sola vez; si se corta, sigue después
donde iba) y desde ahí los audios de los
chats de trabajo se pasan a texto en su PC, sin internet. En Sistema › Avisos › Visor y audios a texto ve cómo va.

**Windows dice «Windows protegió su PC». ¿Es peligroso?**
Sale con programas que no tienen la firma de un certificado de pago. Toque «Más información» y «Ejecutar de todas
formas». BuildDesk es de código abierto: todo lo que hace está en este repositorio.

**Algo no funciona.**
Mire abajo a la izquierda: un punto que no está verde dice qué falla (correo, WhatsApp o Claude). En Sistema ›
Cuentas o Sistema › Claude se arregla, y en Sistema › Registro está todo lo que pasó.

---

## Para desarrolladores

BuildDesk es una app de escritorio en **Rust** con **Tauri 2** (la pantalla es HTML, CSS y JavaScript sin npm). Por
dentro conserva su nombre de antes, «Tablero de obras»: los paquetes `tablero` y `escritorio`, las variables
`TABLERO_*` y la base `tablero.db`.

### Carpetas

```
apps/
  escritorio/   la app BuildDesk.exe (Tauri 2): ventana, pantallas en ui/ (HTML, CSS y JS sin npm), comandos en src/
  tablero/      builddesk-consola.exe (consola y conector MCP) y librería compartida: servicio, envío, Claude (asistente)
  instalar/     BuildDesk-instalar.exe: instala por usuario, sin administrador (y desinstala)
crates/
  nucleo/       carpeta de datos, config.toml, claves (DPAPI), base y migraciones, respaldos, días hábiles,
                etiquetas, búsqueda, personas, chats propuestos
  correo/       IMAP (Gmail, hosting) y Microsoft Graph: leer, clasificar, guardar sin duplicados, enviar
  whatsapp/     motor propio (whatsapp-rust), chats y números, sincronización
docs/contexto/  cómo está armado, decisiones (08-decisiones.md) y licencias (09-licencias.md)
docs/capturas/  las imágenes de esta guía (datos inventados)
docs/versiones/ las notas largas de cada versión para su página en GitHub
instalar.cmd    compila y deja la app en programa\ (los datos junto al programa)
tools/          publicar.py: publica una versión (instalador, zip y latest.json firmados, sin rutas del PC) en GitHub
```

### Compilar e instalar

Requisitos: Windows 10/11, Rust (edición 2024), Visual Studio Build Tools con C++ (y su CMake) y WebView2.

```powershell
.\instalar.cmd                 # con la app cerrada; deja programa\BuildDesk.exe y programa\builddesk-consola.exe
programa\BuildDesk.exe         # la app; sus datos quedan en programa\datos
```

La edición -a (solo lo terminado) se compila con `cargo build -p escritorio --features edicion-a`;
`tools/publicar.py` arma y publica las dos.

Pruebas (todas usan una carpeta temporal, nunca datos reales):

```powershell
cargo build --workspace --all-targets
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

### Privacidad del código

- `programa\` (base, claves, correos, chats, sesiones de WhatsApp) y `config.toml` nunca entran al repositorio.
- Las pruebas usan servidores de correo de mentira en 127.0.0.1, correos inventados (`.example`) y números
  inventados; ninguna prueba vincula un número real ni envía nada.
- Las notas propias de cada PC van en `CLAUDE.local.md`, que tampoco se sube.

Más detalle en [`docs/contexto/00-LEEME-PRIMERO.md`](docs/contexto/00-LEEME-PRIMERO.md).
