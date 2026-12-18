# 0.4.3 — Varias cuentas de Windows (agente «cuentas-windows»)

Pedido del usuario (2026-12-18): «prefiero el candado que cualquier cuenta del pc puede abrir para no reconectar
nada». Se le explicó el costo: cualquier cuenta de Windows de este PC puede sacar esas claves.

1. **Las claves se guardan con DPAPI de la máquina** (`CRYPTPROTECT_LOCAL_MACHINE`, `nucleo::claves::cifrar`):
   correo, tokens de Microsoft, envío y la llave del cable del celular pasan todas por `claves::guardar`, así que
   todas quedan para cualquier cuenta de Windows de este PC. Se mantiene la entropía propia de antes
   (`TableroObras/claves/v1`): no es secreta, pero otro programa no las abre por casualidad (una prueba lo comprueba).
   En otro PC no se abren, como antes.
2. **Una clave de máquina se reconoce por una marca al principio** (`BuildDesk/maquina/1\n` y después el blob de
   DPAPI). Por qué: Windows no dice con qué alcance se cifró un blob; leer sus banderas internas depende de un formato
   que Windows no publica. Un blob de DPAPI empieza con `01 00 00 00`, así que no se confunde. El descifrado acepta las
   dos formas: con la marca, la de máquina; sin ella, la de usuario de antes.
3. **Las de antes se pasan solas al abrir** (`claves::pasar_a_maquina`, llamada en `sesion::abrir` con el candado
   tomado y antes de que arranque el servicio, así nadie escribe una clave a la vez): cada `.bin` (y su `.anterior`)
   de usuario que esta cuenta abre se cifra otra vez, se escribe aparte (`.pasando`), se fuerza al disco, se comprueba
   que se abre y da lo mismo, y solo entonces reemplaza al de antes con un cambio de nombre. Si algo falla, el de antes
   queda entero; un `.pasando` que quedó de un corte se borra la vez siguiente. Corre en la app y en la consola.
4. **Cada clave pasada queda en Sistema › Registro** (actor BuildDesk, acción `clave_para_todas`, «Una clave guardada
   ahora sirve en todas las cuentas de Windows del PC»), con el nombre de la clave y nunca su valor.
5. **La de la otra cuenta no se toca** (ni se borra): se pasa cuando se abra BuildDesk en esa cuenta. Mientras tanto,
   en Sistema › Cuentas ese correo dice «Abra BuildDesk una vez en la cuenta de Windows donde agregó este correo, para
   que sirva en todas», y el error de la clave dice lo mismo (con «Volver a conectar» como otra salida).
6. **La copia completa `.builddesk` no cambia:** ya lleva las claves descifradas en `claves.json` (decisión del
   usuario de la 3.1) y al cargarla se guardan otra vez con `claves::guardar`, que ahora las deja de máquina. Así se
   sigue pudiendo llevar a otro PC. Si se protegiera la copia con DPAPI de máquina, ya no se abriría en otro PC, que
   es para lo que existe.
7. **Quién tiene abierto BuildDesk va en `servicio.quien`**, no dentro de `servicio.candado`: Windows no deja leer un
   archivo con candado (el candado de Rust toma el archivo entero), así que otro proceso nunca podría leerlo. Lo escribe
   quien toma el candado, ya tomado (el último que lo escribió es quien lo tiene): solo el nombre de usuario de
   Windows, la hora y el número de proceso, sin rutas. Mirar si el servicio corre (`servicio_corriendo`) no lo
   escribe. No sale en la copia completa y ningún Claude de BuildDesk lo lee (`programa.rs`).
8. **Abierto en la otra cuenta de Windows:** al abrir, si el candado lo tiene otra cuenta, no se espera los 3 minutos
   de siempre: la pantalla de la clave dice «BuildDesk ya está abierto en la cuenta de Windows "X". Ciérrelo allá y
   vuelva a intentar», con «Intentar de nuevo» (`otra_cuenta.rs`, comando `reintentar_abrir`, que funciona sin la
   clave porque todavía no hay datos). No hay ventana de cmd. Nunca se abren dos servicios sobre la misma base: el
   candado no cambia. La consola dice lo mismo si se usa desde la otra cuenta.
9. **Abierto en esta misma cuenta:** al empezar, si el candado lo tiene otro BuildDesk de esta cuenta y tiene su
   ventana, se trae al frente (se restaura si estaba minimizada) y el nuevo se cierra sin abrir ventana. Si no tiene
   ventana (la vez anterior se está cerrando, o es el servicio de consola), se espera como antes. Si lo abrió una
   versión de antes (sin `servicio.quien`), también se espera como antes. Y si el que tiene el candado es el
   BuildDesk que abrió a este (al reabrirse tras «Guardar y reabrir» o «Actualizar»), nunca se trae su ventana: se
   espera a que termine de cerrarse (se mira el proceso padre con `CreateToolhelp32Snapshot`, de Windows).
10. **Permisos de archivos:** BuildDesk no pone permisos propios a nada (no usa `tempfile` fuera de las pruebas, ni
    `set_permissions`, ni descriptores de seguridad): todo lo de `datos\` (base, adjuntos, respaldos, sesiones del
    motor de WhatsApp en `datos\whatsapp\motor`, `datos\temporal`) hereda los de la carpeta. Se revisó la carpeta
    real solo leyendo los permisos: todos los archivos los heredan y todos tienen «Usuarios autentificados:
    Modificar», ninguno es solo del dueño. No hizo falta cambiar nada.
11. **«¿Olvidó la clave? Confirmar con Windows»** (`clave/con_windows.rs`) usa la cuenta de Windows abierta en ese
    momento: está bien, porque quien está frente al PC confirma con su propia cuenta; la clave para abrir es la misma
    para las dos (está en la base).
12. **El acceso directo:** `instalar.cmd` no lo creaba (se había hecho a mano). Ahora lo crea en el escritorio de
    todas las cuentas (`CommonDesktopDirectory`, `C:\Users\Public\Desktop`) si Windows lo deja sin ser
    administrador; si no, en el escritorio de la cuenta que instala y dice que mire la ayuda «Usar BuildDesk desde
    otra cuenta de Windows» (00-LEEME). Se hace con PowerShell de Windows (`WScript.Shell`), solo al instalar.

## Apagar los avisos de Windows del todo (pedido del usuario: «si se pueden apagar las notificaciones del todo»)

13. **Un interruptor «Avisos de Windows», arriba de todo en Sistema › Avisos** (`[avisos] prendidos`, así viene
    prendido). Apagado no sale **ningún** aviso de Windows: ni WhatsApp, ni correo, ni borradores de Claude, ni
    «Probar un aviso». Lo de dentro de BuildDesk (números del menú, franjas) sigue igual. Lo que ya había (los niveles
    de WhatsApp y correo, «Silenciar» de cada chat) se queda, en una tarjeta «Qué avisa» debajo.
14. **Se revisa en un solo lugar:** `avisos::mostrar_con`, lo primero, lee config.toml cada vez (se cambia sin reabrir
    BuildDesk). La prueba `ningun_aviso_sale_por_fuera` recorre todo el código y falla si algo crea un aviso de
    Windows por otro camino (`CreateToastNotification`, `CreateToastNotifier`, un complemento de avisos de Tauri) o si
    `mostrar_con` arma el aviso antes de mirar el interruptor. Quitar avisos (`ToastNotificationManager::History`, al
    borrar un chat) sí puede ir aparte.
15. **«Silenciar por…»** junto al interruptor: 1 hora, hasta mañana a las 7:00 (las 7:00 que vienen: si es de
    madrugada, las de ese mismo día) o hasta que los vuelva a prender. Se guarda en config.toml, como lo demás de
    avisos: `prendidos = false` y `silencio_hasta` con la hora del PC («AAAA-MM-DDTHH:MM:SS»; vacío = hasta que los
    prenda). Pasada esa hora se vuelven a prender solos sin escribir nada (`Avisos::apagados_a`). La pantalla dice
    «Se vuelven a prender a las 3:40 p. m.» (o «mañana a las 7:00 a. m.»). Una hora que no se entiende (escrita a
    mano) cuenta como apagados hasta que los prenda.
16. **La campanita tachada en el pie del menú:** mientras están apagados, una campanita tachada pequeña al lado
    derecho de «Sistema» (sin línea nueva, para no chocar con la línea «Claude» del otro agente), con `title` que dice
    hasta cuándo; al tocarla abre Sistema › Avisos. Se pone al día con el pie del menú (`pintarEstado`, cada minuto y
    con cada cambio), así que al pasar la hora de «Silenciar por…» se quita sola. Con el menú angosto (menos de
    1000 px) va en la esquina del botón, como los números.
