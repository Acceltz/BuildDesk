# Decisiones de la 0.4.2 · la clave para abrir (paso 4.8)

Se numeran al juntar. Lo decidido por el usuario (2026-12-18): la clave se pide **solo al abrir** (sin bloqueo por
inactividad) y, si la olvida, **se recupera con Windows** (la clave protege la pantalla y no cifra los datos).

1. **La clave protege la pantalla, no cifra.** Los datos (`tablero.db`, archivos, respaldos) quedan como estaban: si
   se olvida la clave no se pierde nada, porque se cambia confirmando con Windows. Quien tenga acceso a la cuenta de
   Windows y a la carpeta `datos` puede leer la base con otro programa, como antes: la clave cuida lo que se ve al
   abrir BuildDesk, que es lo que pidió el usuario.

2. **Dónde se guarda: en la base, tabla `clave_abrir` (migración 0041), no en `config.toml`.** Una fila por
   organización con la huella, los intentos fallidos, si ya se preguntó y el «reabrir sin pedir». Por qué la base:
   `config.toml` lo guarda la pantalla entera con «Guardar» (la huella pasaría por la pantalla y una copia vieja la
   pisaría); la base ya tiene sus respaldos y su migración probada. Consecuencia: recuperar un respaldo o cargar una
   copia completa trae la clave que tenía esa base (si no se acuerda de ella, se recupera con Windows).

3. **Solo la huella, nunca la clave:** argon2id con sal al azar y los valores de fábrica de la librería `argon2`
   (RustCrypto), guardada en el formato PHC (`$argon2id$v=19$m=…,t=…,p=…$sal$huella`). Con los parámetros dentro de
   la huella, si algún día se endurecen, las claves viejas se siguen verificando. La clave escrita se borra de la
   memoria al terminar (`Zeroizing`). Al menos 4 letras o números (es para la pantalla; el usuario la escoge).

4. **El bloqueo está en Rust, en un solo sitio.** Todos los comandos de la pantalla se registran dentro de
   `con_clave(generate_handler![…])`, que antes de cada comando llama a `clave::revisar`: sin la clave escrita
   responde «Bloqueado» y el comando ni se ejecuta. Solo `clave_estado`, `clave_abrir` y `clave_con_windows` funcionan
   sin ella (`clave::SIN_CLAVE`). Un comando nuevo queda bloqueado solo, sin hacer nada. La prueba
   `todo_comando_registrado_pasa_por_la_revision_de_la_clave` lee la lista de `main.rs` y falla si hay otra lista,
   otro `invoke_handler`, o si alguno fuera de los tres funciona sin la clave.

5. **Las fotos y adjuntos tampoco sin la clave.** La pantalla ve las fotos de WhatsApp, los adjuntos, los PDF de
   `exportes` y lo sacado de un .zip por el protocolo `asset:`; esas carpetas se le abren solo con la clave escrita
   (`permitir_archivos`, antes en `arrancar_con`). Sin clave puesta se abren al abrir, como antes.

6. **Dos páginas: `clave.html` primero.** La ventana abre `clave.html` (con `app.css` y `clave.css`): mientras abre
   la carpeta dice «Abriendo BuildDesk…» como antes; si hay clave, muestra solo «BuildDesk · Escriba su clave» y el
   enlace «¿Olvidó la clave? Confirmar con Windows»; con la clave buena (o sin clave) pasa a `index.html`. Así la
   pantalla de siempre ni arranca sin la clave (nada de pedidos que fallan ni contadores). `index.html` lleva antes
   que todo `guardia.js`: si se abre sin la clave, vuelve a `clave.html`. El título de la ventana sigue siendo
   «BuildDesk» (no cambia con nada).

7. **Intentos fallidos:** después de 5 seguidos hay que esperar 30 s; cada intento equivocado más dobla la espera
   (60 s, 2 min…, hasta una hora). Durante la espera ni la clave buena entra, y los intentos van de a uno (dos a la
   vez no se saltan la cuenta). La cuenta está en la base: cerrar y abrir BuildDesk no la borra. Acertar o confirmar
   con Windows la deja en cero. Al llegar a 5 queda anotado en Sistema › Registro.

8. **El servicio sigue igual sin la clave.** El correo y WhatsApp arrancan al abrir aunque falte la clave (no se
   pierde nada de lo que llega). Mientras falta, **todo aviso de Windows** (de WhatsApp, del correo y de los
   borradores del Vigilante) sale solo como «BuildDesk · Llegó algo nuevo», sin foto, sin chat, sin quién y sin
   texto. Se hace en `avisos::mostrar_con`, por donde pasan todos (`clave::aviso`).

9. **Recuperar con Windows.** «Confirmar con Windows» usa Windows Hello (`UserConsentVerifier`, con la ventana de
   BuildDesk como dueña: PIN, huella o cara). Si Hello no está configurado, el cuadro de Windows para la clave de la
   cuenta (`CredUIPromptForWindowsCredentialsW`, solo con la cuenta de ahora), que se valida con `LogonUserW` y se
   revisa que sea **la misma cuenta de Windows** que tiene abierto BuildDesk (por su SID). Si Windows confirma, entra
   y pide una clave nueva, con «Quitar la clave» como opción; los intentos vuelven a cero y queda anotado. La
   confirmación vale 10 minutos y una sola vez.

10. **BuildDesk nunca guarda la clave de Windows.** Con Hello no la ve nunca. En el camino de CredUI Windows se la
    entrega al programa para validarla: el búfer con la clave y el paquete que entregó Windows se borran de la memoria
    enseguida (zeroize) y se libera; nunca se anota ni se guarda.

11. **La llamada a Windows va detrás de un trait** (`clave::ConWindows`): las pruebas usan uno de mentira (que dice sí
    o no). El de verdad (`clave/con_windows.rs`) **no se puede probar solo: lo prueba el usuario a mano.**

12. **Sistema › Usuarios y permisos** deja de ser «En construcción» para «Clave para abrir»: poner la clave (dos
    veces), cambiarla (pide la de ahora, o «¿Olvidó la clave? Confirmar con Windows») y quitarla (pide la de ahora o
    «Quitar confirmando con Windows»). Lo demás de la pestaña sigue «En construcción». Poner, cambiar, quitar y
    confirmar con Windows quedan en Sistema › Registro.

13. **La primera vez sin clave**, al abrir la 0.4.2 sale una vez «Ponga una clave para abrir BuildDesk», con
    «Ponerla ahora» y «Ahora no». Con «Ahora no» (o al ponerla) no vuelve a salir (`clave_abrir.preguntada`).

14. **Al reabrirse sola no la pide otra vez.** «Guardar y reabrir» de Sistema y «Actualizar» (modo «avisar») reinician
    BuildDesk: con la clave ya escrita dejan anotado `reabrir_hasta` (10 minutos, porque antes de reabrir se hace el
    respaldo final) y al abrir no la pide, una sola vez (la marca se gasta al abrir). Si en el modo «se actualiza
    solo» la versión nueva se pone al cerrar, no se reabre: la próxima vez que se abra, sí la pide. Recuperar un
    respaldo o cargar una copia completa (cambian la base) sí la piden. Si el reabrir fallara, quien abra BuildDesk
    en esos 10 minutos entra sin clave: es el precio de no pedirla dos veces seguidas.

21. **Juntado con «actualizar».** Sus 4 comandos (`actualizar_estado`, `actualizar_buscar`, `actualizar_modo`,
    `actualizar_ahora`) van dentro de `con_clave`: ninguno funciona sin la clave. La búsqueda de versión nueva corre
    igual con la pantalla de clave (no muestra nada); la franja «Hay una versión nueva» está en `actualizar.js`, que
    solo carga `index.html`, o sea después de la clave. `cerrar()` no mira la clave: al cerrar con BuildDesk
    bloqueado igual se hace el respaldo final y se pone la versión pendiente.

15. **La consola y el conector de Claude no piden clave.** `builddesk-consola.exe` (y su `mcp`, el conector
    «builddesk») los usa Claude, no la pantalla: no tienen dónde escribirla, y si la pidieran Claude dejaría de
    funcionar. Ya tienen sus propios límites (las vistas `claude_correos` y `claude_chats`, `[claude] leer`), y quien
    los corre ya está en la cuenta de Windows del usuario, que es lo mismo que hace falta para recuperar la clave.

16. **Ventanas.** Ninguna ventana de cmd. Los cuadros de Windows Hello o de la clave de Windows son ventanas del
    sistema que aparecen solo al tocar «Confirmar con Windows» (ventana pedida, marcada en el código); no son
    programas externos, así que `sin_ventanas` no cambia.

## Pedidos del usuario juntados en esta rama (commits del coordinador)

17. **El resumen del día corta los títulos largos.** Pedido del usuario: «el texto se sale del recuadro». El título
    largo de un correo o chat se corta con «…» y no se sale del recuadro (`resumen.js`, `app.css`; 45c0502).

18. **«Sistema» del menú con letras anaranjadas.** Pedido del usuario: «al boton de sistema ponle letras anaranjadas
    como el color de claude» (`app.css`; 44a3227).

19. **En la sección Claude el botón de arriba dice «Continuar en terminal».** Pedido del usuario: «en la pestaña de
    claude aparece arriba un boton de continar en claude, haz que diga continuar en terminal». Abre la conversación
    en la terminal (`index.html` y `marco.js`: `ponerSeguir`, `seguirOTerminal`; 779a6c1).

20. **La pestaña «Auditoría» de Sistema se llama «Registro».** Pedido del usuario: «la pestaña de auditoria nombrala
    "Registro"». Por dentro sigue `sis-auditoria`, la tabla `auditoria` y el comando `auditoria` (b634cdf). Los
    textos dicen «Sistema › Registro».
