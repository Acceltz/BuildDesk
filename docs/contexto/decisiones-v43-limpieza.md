# Decisiones de la 0.4.3: la limpieza por dentro

Pedido del usuario: «no quiero ninguna 0.4.4, quiero que hagas todo eso en la 0.4.3». Sale de
`local\redundancia\informe-041.md` (puntos 2.x) y de `local\pedidos\informe.md` (sección 4). Se numeran al juntar.

1. **Una sola forma de quitar tildes** (2.2). Había siete (`busqueda::plano`, `correo::clasificar::plano`,
   `propuestos::plano`, `listas::simple`, `vigilancia::sin_tildes`, `esperando::normalizar`, el nombre del conector de
   una etiqueta) y dos no pasaban la «ñ» a «n»: en una lista «Muñoz» y «Munoz» quedaban como dos filas. Ahora todas
   usan `nucleo::texto` (`sin_tilde`, `plano`, `simple`), que quita también «â», «ã», «õ» y «ç». Los nombres viejos
   (`busqueda::plano`, `clasificar::plano`, `listas::simple`) quedan como `pub use` de la misma función, para no
   romper a quien los llama. En la pantalla la única es `sinAcentos` (marco.js): menu.js tenía otra, y los buscadores
   de WhatsApp › Chats y de los chats del celular comparaban solo en minúsculas («José» no encontraba «Jose»). La
   base no guarda nombres ya pasados a otra forma (el buscador FTS5 ya usa `remove_diacritics 2`, que pasa «ñ» a
   «n»): no hubo nada que poner al día en la migración. Con prueba (`texto::pruebas`).
   - Cambio pequeño que se ve: el nombre del conector de una etiqueta con «ã» u «õ» (antes «-») ahora lleva la
     letra sin tilde. En español de Colombia no pasa.

2. **Un solo «¿esta ruta está dentro de datos?»** (2.3): `nucleo::carpeta::dentro(raiz, ruta)`. Había cinco copias
   (borrar, archivos de Claude, exportar, documentos de una lista, borrar archivos de un chat) y una más en línea (la
   copia en otro disco); dos dejaban pasar la ruta vacía, que es la carpeta de datos entera. La nueva la rechaza (y
   también «   », «.», «..», letras de disco, rutas completas y de red). Recibe la carpeta (`Carpeta::raiz()` o la
   copia de otro disco), no supone que los datos están junto al programa: sirve igual con la carpeta en
   `%USERPROFILE%\BuildDesk\datos` del instalador. La de un `.zip` importado (`importar::ruta_segura`) se queda: mira
   nombres dentro del zip, no la carpeta de datos. Con prueba.

3. **`ListaFila` era una copia de `tablero::listas::Lista`** (2.7): ahora hay una sola `Lista` con todos los campos
   (también caminos, propuesta, creada, «Sale desde» y la lectura de documentos) y una sola consulta
   (`tablero::listas::lista`); la pantalla la usa con su nombre de antes. El riesgo del informe (que el conector lea
   mal la base) no aplica: la única consulta que llena `Lista` pide todas las columnas.

4. **`Entera::TodoWhatsapp` se quitó** (2.10): solo lo usaba una prueba. Borrar todo WhatsApp lo hace la consola con
   la app cerrada (`Que::TodoWhatsapp` sigue). La prueba pide ahora un borrado de cuenta con el servicio cerrado.

5. **Caracteres invisibles: una lista** (2.10), `nucleo::texto::invisible` (la de los nombres de archivo, más las
   etiquetas U+E0000-E007F) y `nucleo::texto::de_direccion` (las marcas que voltean el texto). Cada sitio toma lo
   suyo de ahí: los nombres de archivo y el PDF de un chat, la lista entera (el PDF además quita lo que acompaña a un
   emoji); el lector de documentos y «Exportar chat», solo las marcas de dirección (más U+FEFF en «Exportar chat»);
   la vigilancia de lo que parece una orden a una IA, la lista entera menos U+200C-200F (WhatsApp las usa en emojis
   y números) y el guion suave U+AD (llega pegado de páginas y de Word: avisaría de más). Con prueba.

6. **El teléfono de un chat: una regla** (2.10), `whatsapp::numeros::telefono_de`: «573…@s.whatsapp.net» con o sin
   el número propio detrás o el aparato («:12»), o los dígitos solos; los grupos, «@lid» y lo importado sin número
   no son teléfonos. La usan «Exportar chat» y las listas (que además le ponen el 57 a un celular de 10 dígitos).
   `personas::normalizar` no cambia: limpia lo que se guarda en una ficha (también lo que el usuario escribe a mano)
   y cambiarlo tocaría lo ya guardado. Con prueba.

7. **`[claude] escribir` se quitó** (2.10). No tenía pantalla desde la 0.3.7 (n.º 466) y no daba nada: desde el n.º
   403 el Claude del usuario ya escribe en todo el PC menos la carpeta de BuildDesk, así que agregar carpetas con
   `--add-dir` no cambiaba nada, y los agentes y el Vigilante se las quitaban. Además el aviso de la copia completa
   decía «Cámbielas en Sistema › Claude», donde no hay nada. Se quitaron el campo, su línea en config.toml, el
   `--add-dir`, las `additionalDirectories` de Claude Desktop y ese aviso. Un config.toml viejo con la línea abre
   igual y al guardarse ya no la tiene (con prueba). Nadie pierde permisos.

8. **«Borrar archivos» de un chat los quita también de la copia semanal** (2.10), como ya pasaba al borrar un chat o
   una cuenta (n.º 404-436): `borrar::quitar_de_las_copias`, la misma para los dos caminos. Lo que no se pudo quitar
   (disco desconectado) queda anotado y se quita en la próxima copia. Lo que sigue en otro chat no se toca. Con
   prueba.

9. **Columnas sin uso** (2.11, migración 0046): se quitan `auditoria.objeto_tipo` y `auditoria.objeto_id` (nadie las
   escribió ni las leyó nunca; buscado en código, pruebas, vistas, SQL en texto y `tools/`). Se quedan, con su porqué:
   - `wa_mensajes_por_fecha`: sí se usa (los avisos de los chats vigilados, con prueba del plan de SQLite).
   - `contratos.estado`, `empresas` y los `empresa_id`: se leen (Registro, ficha del contrato, exportar).
   - `wa_personales`: se deja por privacidad (lo dice el informe).
   - Los `COALESCE(…busqueda…)` del buscador no son columnas: son el respaldo por si una fila del buscador no está en
     `busqueda_filas`; cambiarlos toca el orden en que SQLite busca y no ahorra nada.

10. **«Personal» igual en las vistas de Claude** (n.º 678 y 704, migración 0046): `claude_correos`, `claude_chats`,
    `claude_etiquetas_activas` y `claude_vigilante_activas` reconocen Personal como `ES_PERSONAL_SQL`: sin mayúsculas
    ni espacios de los lados, y también sus subetiquetas. Antes una etiqueta « Personal » (con espacio) dejaba ver a
    Claude lo personal. Lo demás de cada vista no cambia. Con prueba sobre una base de la 0042 con datos inventados.

11. **La espera más larga de la cola y la lista de modelos salen de Rust** (n.º 672 y 704): `cola_vista` trae
    `espera_tope` (`ESPERA_MAXIMA`) y el comando nuevo `modelos_claude` trae `MODELOS`. La pantalla ya no tiene el
    240 escrito; de cada modelo solo guarda el nombre y la explicación (textos de pantalla), y una prueba falla si
    Rust tiene un modelo sin nombre en la pantalla.

12. **«Respondido en el hilo» distinto entre Correo y el resumen: está bien** (n.º 682 y 704, solo revisado). El
    resumen lo mira en `claude_correos` y Correo en `correos`. Para un correo que sale en el resumen da lo mismo:
    `claude_correos` deja fuera el hilo entero si algún correo suyo es personal, así que si el correo está, todo su
    hilo también. Y el hilo nunca queda vacío (sin «References» es el propio Message-ID). No se cambia.

13. **Lo pedido a mano con «Bajar» tiene su columna** (deuda del 00-LEEME, migración 0046):
    `wa_adjuntos.pedido_a_mano`. La deuda decía «en `wa_chats`», pero la marca es de cada archivo. Antes era una
    fecha vieja en `proximo` que se perdía si el pedido fallaba; ahora no se pierde, y lo marcado así en una base
    vieja pasa a la columna. «Borrar archivos» de un chat la apaga. `PEDIDO_A_MANO` se quitó.

14. **Reglas por dominio y por remitente en lo enviado: exactas** (deuda del 00-LEEME). Antes buscaban con «contiene»:
    `familia.example` tocaba `familia.example.co` y una regla para `ana@obra.example` etiquetaba lo enviado a
    `juana@obra.example`. Ahora los destinatarios se miran uno por uno (sin nombres ni «<>»), igual que en lo
    recibido: la dirección exacta, o el dominio y sus subdominios. Con prueba.

15. **No se hizo, con su porqué:**
    - **Guardar las menciones de los grupos al recibir el mensaje.** Hay que cambiar el motor de WhatsApp, el `Canal`
      y la base, y los mensajes ya guardados no las tendrían: la búsqueda de «@número» en el texto tendría que
      quedarse igual para ellos. El 00-LEEME lo deja para cuando se pierda una mención, y no se ha reportado.
      Sigue en «Atajos conocidos».
    - **`rowid`** en la evidencia y en la 0009: se deja para el paso a PostgreSQL, como se pidió.
    - **Las 7 copias de `texto()` con `{e:#}`** (2.10): no estaban en el encargo de esta versión.

16. **Documentos al día:** el usuario quitó «Claude PC» del celular el 2026-12-18 (fila 4.5h del 00-LEEME y párrafo
    de WhatsApp de CLAUDE.md); la fila 4.9 ya dice que la llave está creada, el repositorio es público y la v0.4.2
    está publicada; de «Atajos conocidos» salen las dos deudas que se arreglaron (n.º 13 y 14). CLAUDE.md nombra
    `nucleo::texto`, `carpeta::dentro` y `sinAcentos`.
