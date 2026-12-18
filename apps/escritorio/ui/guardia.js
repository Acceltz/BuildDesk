// Versión 0.4.2 (paso 4.8): si esta página se abre sin la clave escrita, vuelve a la de la clave (clave.html). Sin
// la clave, la app (Rust) responde «Bloqueado» a todo: aquí solo se evita una pantalla vacía. Va antes que todo.
"use strict";

window.__TAURI__.core.invoke("clave_estado").then(
  (e) => e.abierta || location.replace("clave.html"),
  () => location.replace("clave.html")
);
