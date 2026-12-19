# Decisiones de la 0.4.5: las dos ediciones y el botón de tema (agente «edicion»)

Se numeran al juntar. Cada una con su porqué.

- **La edición se escoge al armar el programa, con la feature de cargo `edicion-a` de `apps/escritorio`.** Nada en
  `config.toml` ni en la pantalla la cambia: el cliente no puede mostrar lo oculto. La consola (`builddesk-consola.exe`)
  no la necesita (no muestra nada de lo oculto) y es la misma en las dos ediciones.
- **La marca llega a la pantalla con un «plugin» de Tauri que corre antes que todo en cada página**
  (`src/edicion.rs`, `js_init_script`), que deja `window.__BUILDDESK_EDICION__ = "a"`; `ui/tema.js`, en el `<head>`
  de `index.html` y `clave.html`, la pasa a `<html data-edicion="a">` antes de pintar. Es lo más sencillo: no hace
  falta un comando (que en `clave.html` estaría bloqueado sin la clave) ni crear la ventana a mano. Las herramientas de
  desarrollo del navegador no vienen en la copia instalada, así que la marca no se puede quitar.
- **Una sola regla oculta lo que está en construcción en la -a** (`vistaVisible` en `ui/marco.js`): no existe ninguna
  vista de una sección `construccion` ni ninguna que pinte `verEnConstruccion`, también las que se agreguen después.
  No sale en el menú (el grupo `#nav-pronto` lleva `data-solo-completa`), ni en las pestañas, ni en las píldoras de
  Hoy, ni en la paleta (Ctrl K); `ir()` a una de ellas lleva a Hoy. Lo suelto que dice «en construcción» (la tarjeta de
  Sistema › Usuarios y permisos) lleva `data-solo-completa`. Porque una lista a mano se queda vieja con la primera
  pestaña nueva; `tests/pantalla.rs` cuida la regla y que nada pinte «en construcción» por su lado. «Crear» y los
  atajos Ctrl+número ya solo tienen lo que funciona: no cambian.
- **La versión de la -a se llama «0.4.5-a»** (`BuildDesk.exe --version`, `--probar-arranque`, Sistema, la tarjeta «qué
  cambió» y el registro). Para comparar versiones el «-a» no cuenta (`actualizar::numero`); las notas salen de la misma
  fila del 00-LEEME que la completa.
- **Las dos ediciones van en UNA sola versión de GitHub (la misma etiqueta vX.Y.Z), con seis archivos**: la completa
  con `latest.json`, `builddesk-X.Y.Z-windows.zip` y `BuildDesk-instalar.exe` (igual que siempre), y la -a con
  `latest-a.json`, `builddesk-X.Y.Z-a-windows.zip` y `BuildDesk-instalar-a.exe`. Nunca una versión aparte «vX.Y.Z-a»:
  pasaría a ser la «última» de GitHub y las copias completas (las 0.4.4 instaladas) leerían un `latest.json` que no es
  el suyo.
- **La firma de una edición no sirve para la otra**: la -a firma su versión con el «-a» («0.4.5-a») dentro del mismo
  mensaje de siempre; el mensaje de la completa no cambia, para que las 0.4.4 instaladas sigan aceptando la 0.4.5. La
  -a solo lee `latest-a.json` y solo acepta una versión con «-a»; la completa solo una sin él (`actualizar::revisar`).
  Además, al poner una versión, la que se va revisa con `--probar-arranque` que el BuildDesk nuevo sea de su misma
  edición; si no, vuelven los programas de antes en el mismo cierre (`prueba::probar_con`). Así nunca se cruzan,
  aunque algo se publicara mal.
- **`tools/publicar.py` arma las dos con un solo comando**: compila todo una vez, guarda los programas de la completa,
  compila de nuevo solo `escritorio` con la feature (la consola y el instalador son los mismos), revisa los rastros del
  PC en los programas de las dos, revisa que cada `BuildDesk.exe --version` diga su edición, y arma y firma lo de cada
  una. `--prueba` deja todo en `prueba\` dentro de la carpeta de trabajo, sin pisar lo de la última publicación de
  verdad. El script escribe siempre en UTF-8 (ya no hace falta `-X utf8`).
- **Tema de la pantalla: Claro, Oscuro o Como Windows** (así viene), en las dos ediciones. Botón en la barra de arriba
  (sol, luna o pantalla; cada toque pasa al siguiente) y la tarjeta «Tema de la pantalla» en Sistema › Cuentas ›
  General. Se guarda en este PC con `localStorage` (como los anchos de las tablas), no en `config.toml`: es de la
  pantalla, no de los datos. `ui/tema.js` lo pone en `<html data-tema>` en el `<head>`, antes de pintar (sin parpadeo),
  también en la pantalla de la clave.
- **Una sola paleta oscura**: `app.css` ya no usa `@media (prefers-color-scheme: dark)`; la paleta oscura va una vez
  en `html[data-tema="oscuro"]`, y `tema.js` decide si toca (Oscuro, o Como Windows con Windows en oscuro, y cambia
  solo si Windows cambia). Los colores son los mismos de la paleta «Oficina» de la 0.4.4 (contrastes de 4,5 o más).
- **La barra de título de la ventana sigue el tema** con `setTheme` de Tauri (permiso `core:window:allow-set-theme`
  en `capabilities/default.json`); con «Como Windows» vuelve a la de Windows.
