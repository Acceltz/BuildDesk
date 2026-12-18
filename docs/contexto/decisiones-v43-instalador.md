# 0.4.3 — Instalador para otras personas y modelo de voz que se baja solo (decisiones del agente «instalador»)

Pedidos del usuario (2026-12-18): «si, haz el instalador para otras personas, buildesk crea una carpeta propia en una
subcarpeta en el directorio de usuarios», «incluyendo lo de descargar ese modelo de voz, tu lo descargas y lo ubicas
donde debe» e «imagina que todos los usuarios son novatos». Sin migración.

## Dónde quedan los datos

1. **Una sola regla, en `nucleo::carpeta::ruta_de_datos`** (la usan `Carpeta::ubicar`, la app, la consola, el
   conector MCP y el desinstalador): `TABLERO_DATOS` manda sobre todo; si no, `datos\` junto al programa cuando ya
   existe o hay un archivo `portatil` (o `portatil.txt`) al lado; si no, `%USERPROFILE%\BuildDesk\datos`. Por qué:
   la instalación del dueño (`programa\datos`) y las copias viejas siguen exactamente igual, y la copia instalada
   guarda los datos fuera de la carpeta del programa, que actualizar o desinstalar sí tocan.
2. **`%USERPROFILE%\BuildDesk`, no AppData:** lo pidió el usuario («una subcarpeta en el directorio de usuarios»).
   Además no es una carpeta que OneDrive sincronice (OneDrive mueve Documentos y Escritorio, no la raíz del perfil);
   si alguien la tuviera dentro de OneDrive, la app se niega como siempre.
3. **La carpeta del usuario sale de `USERPROFILE`** (`carpeta::casa`): la tienen la app, la consola y el conector que
   abre Claude Desktop, y las pruebas la pueden cambiar. Sin ella, `datos` al lado como antes.
4. **La primera vez la app crea la carpeta al arrancar** (`main.rs`, antes de `usar_temporal_propia`): si no, el primer
   arranque de un usuario nuevo usaba la carpeta temporal de Windows.
5. **`instalar.cmd` crea `programa\datos`** si falta: con la regla nueva, un `instalar.cmd` en un PC nuevo habría
   llevado los datos a la carpeta del usuario; así su instalación sigue siendo «datos junto al programa».
6. **Lo demás ya funcionaba con los datos fuera del programa:** los permisos de Claude (`programa.rs`) niegan las dos
   carpetas (`if !datos.starts_with(programa)`, con su prueba de antes), respaldos, copia semanal, `datos\temporal`,
   «Abrir en terminal» y el conector (que pasa `TABLERO_DATOS` y, sin ella, encuentra la misma carpeta por la regla).
   La actualización sola escribe junto al exe: `%LOCALAPPDATA%\Programs\BuildDesk` es del usuario y se puede escribir.

## El instalador

7. **Un instalador propio en Rust (`apps/instalar`, `BuildDesk-instalar.exe`), no el NSIS de Tauri.** Por qué: el de
   Tauri necesita la herramienta `tauri-cli` y baja NSIS y sus complementos de internet al compilar (regla: nada de
   programas de afuera), muestra páginas de «carpeta de destino» y «carpeta del menú Inicio» (preguntas técnicas) y
   comprime todo, con lo que la revisión de rastros del PC no vería nada. El propio son unos 400 renglones, usa
   librerías que ya estaban (zip, windows) más `embed-resource` (que ya usaba tauri-build por dentro) y muestra solo
   dos cuadros: «Instalar» y «Abrir BuildDesk».
8. **El instalador es un programa pequeño con el zip de la versión pegado al final** (lo arma `tools/publicar.py`):
   el mismo zip firmado que usa la actualización sola. Windows corre el .exe igual y el instalador lee el zip desde
   el final. Sin zip (la copia que arma `cargo build`), dice «Este instalador está incompleto».
9. **Se instala por usuario, sin administrador**, en `%LOCALAPPDATA%\Programs\BuildDesk` (la carpeta de programas del
   usuario que da Windows), con el manifiesto `asInvoker` (Windows nunca pide administrador). Deja `BuildDesk.exe`,
   `builddesk-consola.exe` y `desinstalar.exe` (el mismo instalador sin el zip), el acceso «BuildDesk» en el menú
   Inicio y en el escritorio, y la entrada en «Aplicaciones instaladas» de este usuario (`HKCU\…\Uninstall\BuildDesk`).
10. **La entrada de «Aplicaciones instaladas» no lleva la versión:** BuildDesk se actualiza solo y dejaría de ser
    cierta.
11. **Cada programa se escribe al lado (`.nuevo`) y luego reemplaza al de antes;** uno en uso (el conector, si Claude
    Desktop lo tiene abierto) se aparta como `.viejo`, que BuildDesk ya borra al abrir. Si BuildDesk está abierto, el
    instalador pide cerrarlo («Reintentar»).
12. **Si ya hay un BuildDesk más nuevo** (se actualizó solo y alguien abre un instalador viejo), no lo pisa: dice «Ya
    tiene BuildDesk, más nuevo que este» con «Abrir BuildDesk». Por qué: una versión vieja no abre una base con
    migraciones más nuevas.
13. **WebView2:** si falta (viene con Windows 10 y 11 al día), el instalador lo baja de Microsoft
    (`go.microsoft.com`, por https), lo corre sin ventana y lo borra; se baja a la carpeta del programa, nunca a la
    temporal de Windows. No se pudo probar de verdad (este PC ya lo tiene).
14. **El desinstalador nunca borra los datos** y lo dice antes y después, con la carpeta: «Sus datos (correos, chats,
    claves y respaldos) NO se borran: quedan en …». Quita solo lo que puso el instalador (y los `.viejo` de las
    actualizaciones); lo que no se puede borrar porque está corriendo (él mismo) se mueve a `datos\temporal`. La
    carpeta del programa se borra solo si queda vacía.
15. **`/S` y `/D=<carpeta>`** como los instaladores de siempre (sin cuadros; otra carpeta), para quien sabe y para las
    pruebas. En la copia de pruebas, `TABLERO_INSTALAR_PRUEBA` pone los accesos en esa carpeta y usa otra entrada
    (`BuildDesk-prueba`), para no tocar el escritorio de este PC.
16. **Sin certificado de firma de código:** Windows SmartScreen mostrará «Windows protegió su PC». La página de la
    versión lo explica primero, en palabras sencillas («Más información» → «Ejecutar de todas formas»).
    **Pendiente:** un certificado de firma de código lo quitaría (cuesta y hay que tramitarlo).

## El modelo de voz

17. **El modelo se baja solo (`apps/escritorio/src/voz.rs`)**, un minuto después de abrir BuildDesk, si no está ni en
    `whisper\` junto al programa (la del dueño, que lo sigue encontrando ahí) ni en `datos\whisper`. Por detrás, sin
    ventana, sin frenar el arranque; si no hay internet o se corta, vuelve a intentar cada media hora.
18. **De una fuente fija:** el mismo archivo que copia `instalar.cmd` (`ggml-large-v3-turbo-q5_0.bin`, de la página de
    whisper.cpp en Hugging Face, en una versión fija), solo por https y, al redirigir, solo a `huggingface.co` y
    `*.hf.co`. Se acepta solo si mide exactamente 574 041 195 bytes y su sha256 es el fijo en el programa (comprobado
    contra el modelo de este PC y la huella que publica la página, sin bajarlo).
19. **Va a `datos\whisper`, no junto al programa:** así actualizar o desinstalar no lo borran (y no se baja otra vez).
20. **Se baja a `datos\temporal\modelo-voz`** (nunca a la carpeta temporal de Windows) y solo al estar revisado se pasa
    a `datos\whisper`. Si se corta, sigue donde quedó (pide desde ese byte); si el servidor no deja seguir, empieza de
    nuevo. Un pedazo de más de un día lo borra la limpieza de `datos\temporal` y se empieza de cero (no se cambió esa
    regla común).
21. **Topes:** nada más grande que el tamaño esperado (se corta y se borra), otra huella se descarta sin dejar nada, y
    antes de bajar se mira que queden libres el modelo más 1 GB.
22. **Mientras no está, los audios esperan** (ya era así: el servicio mira cada minuto) y se pasan a texto solos cuando
    llega. Sistema › Avisos › Visor y audios a texto dice «Bajando 45 %», «se detuvo (por qué); se vuelve a intentar
    solo» o «Modelo de voz: listo».
23. **La copia de pruebas (debug) no baja el modelo de verdad:** solo con `TABLERO_WHISPER_FUENTE`
    («dirección|sha256|tamaño», un servidor de mentira). Así ninguna prueba ni copia de prueba baja 574 MB.

## Primera vez, para novatos

24. **«Bienvenido a BuildDesk» en Hoy (`ui/primeros.js`)**, en lugar de la línea «Para empezar… Ir a Sistema»: dos
    pasos, «Conecte su WhatsApp» y «Agregue su correo», con su botón y una marca cuando están hechos. Se va solo al
    tener los dos, o con «Ahora no» (queda guardado en la ventana).
25. **«Conectar WhatsApp» hace todo lo que antes eran tres pasos:** prende el motor (con «Sí, conectar», porque
    BuildDesk se reabre, y la advertencia de Meta a la vista), al volver agrega un número «Mi WhatsApp» y abre Sistema ›
    WhatsApp, donde sale el código para leer con el celular. «Agregar correo» abre el formulario de siempre.
26. **No se amontona con la clave:** la pregunta de la clave de la 0.4.2 sale antes, en su propia pantalla; los
    primeros pasos aparecen después, en Hoy.

## Publicar

27. **`tools/publicar.py` arma también el instalador** (compilado igual, sin rutas del PC), lo revisa (el programa
    solo y ya armado, como los otros dos) y lo sube a la versión junto al zip y `latest.json`. La firma y `latest.json`
    siguen siendo del zip: la actualización sola no cambia. La página de la versión empieza con «Para instalar: baje
    BuildDesk-instalar.exe y ábralo», lo de SmartScreen y luego lo nuevo. La nota del zip (LEAME.txt) dice dónde van
    ahora los datos y que el modelo se baja solo.
