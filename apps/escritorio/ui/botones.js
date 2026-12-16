// Botones que no cambian de tamaño (versión 3.1). Pedido del usuario: «Los botones que hacen que el texto del boton
// sea mas largo desplazan todo lo demás, evita que los tamaños de los botones cambien».
// - pila(textos, i): un botón con dos o más textos (Vigilar / Vigilado…) mide lo del más largo; se ve el i-ésimo.
// - textoFijo(b, texto): «Enviando…», «Bajando…»: el botón se queda del ancho que tenía (lo que no cabe va en «…»
//   y completo al pasar el ratón).
// - conConfirmacion(b, texto, accion): lo que no se deshace pide un segundo clic. El botón no cambia de texto: se
//   pone rojo y la pregunta sale en un globo aparte, encima de lo demás (no empuja nada). Esc, un clic afuera o
//   desplazar la pantalla la cancelan.
// Va antes de app.js; usa lo de app.js ($, esc) solo cuando se llama.
"use strict";

document.head.insertAdjacentHTML(
  "beforeend",
  `<style>
  .pila{display:inline-grid}
  .pila>*{grid-area:1/1;text-align:center}
  .pila>[aria-hidden]{visibility:hidden}
  .btn.fijo{justify-content:flex-start;overflow:hidden}
  .btn.fijo>.txt{overflow:hidden;text-overflow:ellipsis;min-width:0}
  .confirma{position:fixed;z-index:70;display:flex;flex-direction:column;gap:6px;max-width:340px;background:var(--card);border:1px solid var(--p1);border-radius:var(--r-sm);padding:8px 10px;box-shadow:0 6px 20px rgba(0,0,0,.18);font-size:12px;color:var(--text)}
  .confirma .btn{white-space:normal;height:auto;min-height:26px;padding:4px 10px;text-align:left}
</style>`
);

function pila(textos, i) {
  return `<span class="pila">${textos.map((t, n) => `<span${n === i ? "" : ' aria-hidden="true"'}>${esc(t)}</span>`).join("")}</span>`;
}

function textoFijo(b, texto) {
  if (!b) return;
  if (!b.classList.contains("fijo") && b.offsetWidth) {
    b.style.width = `${b.offsetWidth}px`;
    b.classList.add("fijo");
  }
  b.title = texto;
  b.innerHTML = `<span class="txt">${esc(texto)}</span>`;
}

// El globo de la confirmación que está abierto (uno a la vez).
let confirmando = null;

function cancelarConfirma() {
  if (!confirmando) return;
  const { boton, globo } = confirmando;
  confirmando = null;
  globo.remove();
  boton.classList.remove("seguro");
}

function conConfirmacion(boton, texto, accion) {
  boton.addEventListener("click", () => {
    if (boton.classList.contains("seguro") && confirmando?.boton === boton) {
      cancelarConfirma();
      return accion();
    }
    cancelarConfirma();
    boton.classList.add("seguro");
    const globo = document.createElement("div");
    globo.className = "confirma";
    globo.setAttribute("role", "alertdialog");
    globo.setAttribute("aria-label", texto);
    globo.innerHTML = `<button class="btn sm seguro">${esc(texto)}</button><span class="faint">O toque otra vez el botón. Esc para no hacerlo.</span>`;
    document.body.append(globo);
    confirmando = { boton, globo };
    // Debajo del botón (o encima si no cabe), sin salirse de la ventana.
    const r = boton.getBoundingClientRect();
    const g = globo.getBoundingClientRect();
    const x = Math.max(8, Math.min(r.left, innerWidth - g.width - 8));
    const y = r.bottom + 6 + g.height > innerHeight - 8 ? Math.max(8, r.top - 6 - g.height) : r.bottom + 6;
    globo.style.left = `${x}px`;
    globo.style.top = `${y}px`;
    const si = globo.querySelector("button");
    si.addEventListener("click", (e) => {
      e.stopPropagation();
      const seguia = boton.isConnected;
      cancelarConfirma();
      if (seguia) accion();
    });
    si.focus({ preventScroll: true });
  });
}

// Se cancela con Esc (antes que los atajos de la app: no cierra también el panel), con un clic afuera, al desplazar
// o si cambia el tamaño de la ventana.
window.addEventListener(
  "keydown",
  (e) => {
    if (e.key !== "Escape" || !confirmando) return;
    e.preventDefault();
    e.stopPropagation();
    const b = confirmando.boton;
    cancelarConfirma();
    if (b.isConnected) b.focus({ preventScroll: true });
  },
  true
);
document.addEventListener("click", (e) => confirmando && !confirmando.globo.contains(e.target) && !confirmando.boton.contains(e.target) && cancelarConfirma(), true);
document.addEventListener("scroll", (e) => confirmando && !confirmando.globo.contains(e.target) && cancelarConfirma(), true);
window.addEventListener("resize", cancelarConfirma);
