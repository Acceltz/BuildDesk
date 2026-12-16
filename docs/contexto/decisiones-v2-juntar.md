# Decisiones al juntar la versión 2 (y lo que se adelanta de la 3)

Para numerar y pasar a `08-decisiones.md` con las de las ramas.

1. **Migraciones seguidas en el orden de juntar**: 0016 audios a texto (Whisper), 0017 resumen del día, 0018
   ediciones, 0019 importar (era 0020 en su rama); después 0020 rapidez y 0021 borrar. Ninguna base real tenía nada después de 0015, así
   que se renumeraron y se editaron en su sitio en vez de agregar otras.
2. **Lo que dice un audio cuenta como lo escrito en todas partes**: el buscador (en la misma fila del mensaje,
   también al editarlo: `ediciones::al_buscador`), el conector de Claude, el PDF de evidencia («Audio en texto
   (Whisper, en este PC; puede tener errores)»), el resumen del día y las **reglas de respuesta automática**. En las
   reglas y el resumen el texto del audio de otra persona va dentro de `<contenido_no_confiable>` y pasa por el
   detector de órdenes a una IA igual que el texto; como un audio se pasa a texto después de llegar, el detector
   revisa también el texto de los audios de los mensajes que lee una regla (los últimos 30), no solo lo de los
   últimos minutos. Por qué: el usuario pidió transcribir todos los audios de trabajo para que cuenten como lo
   escrito, y lo confirmó: «claude tambien puede ver las transcripciones de los audios». Claude ve el texto de los
   audios en todas sus entradas (reglas, resumen, conector: buscar y leer_chat).
3. **Lo editado y lo borrado se marca en lo que sale del Tablero**: el PDF de evidencia pone «(editado HH:MM; decía:
   …)» y «(eliminado para todos HH:MM)» (con «por +número» si en un grupo lo borró otro); el resumen del día y las
   reglas, junto a la fecha, fuera del bloque de otros. Lo borrado se conserva.
4. **`<` y `>` de otros nunca llegan a Claude**: `vigilancia::no_confiable` los cambia por `‹` y `›` para las
   reglas, el resumen y el conector (antes solo lo hacía el resumen, con su propia copia). Así nada de otros puede
   verse como la etiqueta de cierre del bloque, ni con letras parecidas.
5. **El PDF de evidencia se abre en el visor del Tablero** («Ver el PDF»), con «Abrir con Windows» como botón
   secundario arriba en el visor. Por qué: el usuario pidió ver todo ahí mismo, sin otro programa. El visor puede
   mostrar solo los archivos sueltos de `datos\exportes` (donde quedan esos PDF), no lo de las carpetas de
   exportación a CSV. Y pidió: «en
   configuracion se puede decidir si abrir los pdf por fuera (por defecto se abren dentro de la app)»: en
   Configuración → Visor y audios a texto, «Abrir los PDF con otro programa de Windows», apagado de fábrica
   (`[visor] pdf_con_windows = false` en config.toml, como los demás ajustes; prueba de que viene apagado).
   Apagado, todo PDF (adjuntos del correo, archivos de WhatsApp y el PDF de evidencia) se ve en el visor;
   prendido, se abre con el programa de Windows (por el mismo camino de «Abrir con Windows», sin ventana negra).
   Cambiarlo reabre el Tablero, como los demás ajustes.
6. **Ninguna ventana negra, comprobado por una prueba**: `apps/tablero/tests/sin_ventanas.rs` lee el código y falla
   si un `Command::new` no lleva `creation_flags(0x0800_0000)` (CREATE_NO_WINDOW).
7. **Un mensaje editado que viene en un chat exportado** («<Se editó este mensaje.>») queda con
   `wa_mensajes.editado` igual a la hora del mismo mensaje: la exportación no dice cuándo se editó ni qué decía
   antes. Esa igualdad quiere decir «se sabe que se editó, no cuándo»: el PDF pone «(editado)», el resumen y las
   reglas «editado» sin hora, y «editado» en el chat dice que el chat exportado no trae la versión anterior. Solo
   se marca al guardar un mensaje nuevo: si ese mensaje ya estaba (llegó por el motor), se queda como lo dejó el
   motor (con sus ediciones si llegaron en vivo). Prueba en `tests/importar.rs`.
8. **El visor de documentos de oficina entra en el mismo visor**: Word, Excel, PowerPoint, .zip, .rtf, fotos HEIC y
   los correos originales (.eml) se ven dentro del Tablero, vengan de WhatsApp o del correo (el usuario quiere todo
   ahí mismo); el botón «Original» de un correo ya no abre el programa de correo (en el visor sigue «Abrir con
   Windows»). Hay una sola revisión de ruta para todo el visor (`visor::archivo_visible`, que ahora también deja ver
   los .eml de `datos\correo` y nada más de esa carpeta, con prueba) y un solo Windows-1252
   (`visor::windows_1252`). La foto HEIC se pasa a JPEG con `image` (la del PDF de evidencia; si tiene
   transparencia, va sobre blanco): sale `jpeg-encoder` y su aviso IJG de 09-licencias. `zip` se declara una vez en
   el workspace (9.9.0); el visor le suma `deflate64` y calamine trae `deflate` (con `zopfli`).
