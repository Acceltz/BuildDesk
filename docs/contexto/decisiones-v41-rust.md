# Decisiones de la versión 0.4.1 (parte «rust»: quitar lo repetido)

Para numerar al juntar en 08-decisiones. Sin migración nueva.

1. **Días hábiles: una sola cuenta** (`nucleo::dias_habiles`: `Calendario::para_mostrar`, `Calendario::habiles` y
   `dia_de`). Hoy, Correo, las listas (recordatorio a los 3 días hábiles), los agentes y el resumen del día cuentan
   igual. Si falta el año en la tabla de festivos se usa la cuenta por ley (lo que ya hacía Hoy), y la fecha de un
   plazo se lee siempre por sus 10 primeros caracteres. Por qué: un plazo a dos años salía con número en Hoy y «—»
   en Correo. Cambio visible: Correo ahora sí muestra los días de esos plazos lejanos (hasta 10 años; más allá, «—»
   como antes). Se quitó `tablero::listas::calendario` (solo año anterior, actual y siguiente).
2. **«Personal» igual en todos lados** (`nucleo::etiquetas::ES_PERSONAL_SQL`): recorta espacios y cuenta las
   subetiquetas de Personal. Se usa en las consultas de Rust que antes comparaban el nombre exacto (listas,
   propuestos, chats, Claude principal, agentes, Vigilante, clasificar, acciones de Claude). Cambio visible: en Hoy un
   chat «de trabajo» con la etiqueta Personal ya no sale en «chats que esperan», salvo que esté vigilado (el usuario
   pidió esos avisos). La app ya no deja crear «Personal » con espacio ni subetiquetas de Personal, así que esto solo
   cubre datos viejos o escritos a mano.
3. **Las vistas de Claude no se tocaron** (`claude_chats`, `claude_correos`, `claude_etiquetas_activas`,
   `claude_vigilante_activas`, migraciones 0008, 0012, 0028 y 0030): siguen comparando `LOWER(nombre) = 'personal'`
   sin recortar. Cambiarlas pide una migración y en la 0.4.1 no hay. Riesgo pequeño (ver el punto 2: la app no deja
   crear esos nombres). Queda para una versión con migración.
4. **Trabajo, personal o sin decidir se decide en un solo sitio** (`whatsapp::chats::marca_de`) y los tres números
   de Inicio y de `builddesk-consola estado` salen de una sola consulta con GROUP BY (`chats::cuantos_por_marca`), en
   vez de cargar todos los chats. Mismos números (con prueba).
5. **Se quitó el comando `correos`** (nadie lo llamaba desde la pantalla): sus pruebas ahora usan `bandeja`, y la
   prueba de carga mide `bandeja`. También se quitaron `hoy`, `carpeta_claude` y `claude_anterior` (sin uso).
6. **Los números de Correo usan las mismas condiciones que la lista** (`correo::sql_pregunta_abierta!`,
   `sql_plazo_vigente!` y `sql_por_hacer!`), con una prueba que compara cada número con lo que lista su vista, nivel
   o cuenta en «Por hacer». Diferencia que se deja: un correo recibido sin nivel (todavía sin clasificar) pasa el
   filtro de niveles de la lista, pero no suma en ningún número de nivel.
7. **«Respondido en el hilo» no se tocó**: `correo::pendientes` lo mira en `correos` y el resumen del día en
   `claude_correos` (sin lo personal). Es a propósito distinto (el resumen es lo que ve Claude); solo se anota.
8. **Ayudas de prueba en un solo sitio**: `Datos::de_prueba(carpeta, ajustar)`, `Datos::con_config_guardada` y
   `Datos::sql` (solo en pruebas) en la app, y `tablero::prueba::{base, sql}` en el paquete tablero. Las copias que
   guardaban config.toml usan `con_config_guardada` (la cola del envío la lee del archivo). Las pruebas de
   `apps/tablero/tests/` (fuera del paquete) siguen con su propia ayuda.
9. **Tamaño de un archivo con una sola función** (`nucleo::disco::tamano`): «2,5 MB», «312 MB», «1,5 GB». Cambia un
   poco el texto: «1,0 MB» pasa a «1 MB», el cable decía «1.5 GB» y ahora «1,5 GB», y un archivo vacío dice «0 KB».
10. **Hora de Colombia, `ahora()`, formas de un número y quitar carpetas vacías**: una sola copia cada una
    (`nucleo::dias_habiles::hora_colombia`, `nucleo::base::ahora`, `avisos::formas_de_numero`,
    `tablero::borrar::quitar_vacias`).
11. **Contrato por código en la consola**: una sola función (`comandos::contrato_id`); el error ahora siempre dice
    cómo agregarlo («builddesk-consola contrato agregar»).
12. **Restos quitados**: la excepción de `whatsapp/.conector-viejo` y el nombre `vacuum-into.db` en la copia
    completa (nadie los crea), ramas muertas de plazos de mensajes de WhatsApp al borrar, constantes sin uso
    (`DESDE`, `HASTA`, `SEPARADOR`).
13. **Librerías**: las sueltas pasan a la lista común del `Cargo.toml` de la raíz; `zip` e `image` de la app solo
    para pruebas; fuera `tempfile` de la app (la prueba de «solo archivos de la carpeta de datos» ahora crea el
    archivo de afuera junto a una carpeta de `::pruebas` y sí comprueba), `toml` y `serde_json` sin uso en whatsapp,
    y las repetidas de pruebas en tablero. Ninguna librería nueva.
14. **Comentarios al día**: «Sistema › …» en vez de «Configuración → …», `builddesk-consola` en vez de `tablero`,
    4.5j donde es el Claude principal, el conector viejo en pasado y enlaces a documentos que existen. Queda
    `apps/tablero/build.rs` (dice `tablero.exe`): fuera de los archivos de esta parte.
