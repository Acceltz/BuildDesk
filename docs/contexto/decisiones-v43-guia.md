# Decisiones de la 0.4.3: la guía con capturas (agente «guía»)

Pedido del usuario: «cuando publiques la nueva version en github, añadele capturas de las diferentes pantallas y
explica mejor como funciona» e «imagina que todos los usuarios son novatos». Se numeran al juntar.

1. **El README es la guía para novatos.** Qué es BuildDesk, cómo instalarlo (con el aviso «Windows protegió su PC»),
   los primeros pasos (clave, WhatsApp, correo), cada sección con su imagen, cómo ayuda Claude, Sistema, las
   actualizaciones, la privacidad y preguntas frecuentes. Lo técnico de antes va al final, en «Para desarrolladores».
   Las imágenes van con rutas relativas (`docs/capturas/hoy.png`), que GitHub muestra en la página del repositorio.
2. **Las capturas salen de la app de verdad con datos inventados**, nunca de los datos del usuario: tres contratos de
   muestra, correos de dominios `.example`, chats con números que empiezan por `5730000000`, la cuenta de Claude
   `claude@demo.example` («Claude de la oficina») y el uso de tokens al azar. Se arman fuera del repositorio (en
   `local\`, con `TABLERO_DATOS` en una carpeta de prueba y la copia de pruebas manejada por CDP) y la carpeta se
   borra al terminar; el script que la arma se queda fuera de git para repetirlas en otra versión.
3. **Lo que la copia de pruebas no puede mostrar se pone solo en la pantalla, nunca en el programa:** WhatsApp
   «Conectado» y las cuentas de correo al día (para que no intenten conectarse de verdad), y las rutas de este PC se
   cambian en la pantalla por las de una instalación normal (`C:\Users\Usuario\...`) antes de cada imagen. Si queda
   cualquier rastro del PC, la imagen no se guarda. El código de BuildDesk no cambia por la guía.
4. **Formato de las capturas:** PNG de 1600 × 900 (la pantalla de la clave y el ayudante, recortados), en tema claro
   y dos en oscuro, a 256 colores y sin metadatos (solo los pedazos de la imagen), de menos de 300 KB cada una, en
   `docs/capturas/` con el nombre de la pantalla. Se revisaron una por una a ojo.
5. **La página de la versión en GitHub lleva las notas largas** (`docs/versiones/<versión>.md`), después de «Para
   instalar»: lo nuevo explicado para novatos, con imágenes por su dirección en la etiqueta de la versión
   (`raw.githubusercontent.com/Acceltz/BuildDesk/v<versión>/docs/capturas/...`), que no cambian si el README cambia
   después, y un enlace a la guía. Si una versión no tiene ese archivo, la página sale como antes.
6. **Las notas cortas de `latest.json` no cambian:** siguen saliendo de la fila de la versión en el 00-LEEME, porque
   son las que se firman y las que muestra la tarjeta «BuildDesk se actualizó».
7. **`publicar.py` revisa también el README, las notas largas y las capturas** antes de compilar, con los mismos
   textos prohibidos que los .exe (rutas y usuarios del PC, nombre del PC, correo de git, la llave). Una captura con
   metadatos (cualquier pedazo que no sea IHDR, PLTE, tRNS, IDAT o IEND) o un archivo que no es PNG en
   `docs/capturas/` frena la publicación.
