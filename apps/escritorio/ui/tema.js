// 0.4.5: el tema de la pantalla: Claro, Oscuro o Como Windows (así viene). Lo escoge el usuario con el botón de la barra
// de arriba o en Sistema › Cuentas › General, y queda guardado en este PC (localStorage, como los anchos de anchos.js).
// Va en el <head> de index.html y de clave.html, antes de pintar (sin parpadeo):
// - pone <html data-tema="claro"|"oscuro">: app.css tiene UNA sola paleta oscura, que sirve para «Oscuro» y para «Como
//   Windows» con Windows en oscuro (sin repetir los colores);
// - pasa al <html> la marca de la edición -a que deja el programa antes que todo (src/edicion.rs): data-edicion="a";
// - la barra de título de la ventana sigue el tema (Tauri, setTheme).
// En reposo no trabaja: solo escucha el cambio de tema de Windows.
"use strict";

const TEMAS = [
  ["claro", "Claro"],
  ["oscuro", "Oscuro"],
  ["windows", "Como Windows"],
];
const TEMA_CLAVE = "builddesk.tema";
const temaWindows = matchMedia("(prefers-color-scheme: dark)");
const tema = { ventana: undefined };

// Lo que escogió el usuario («windows» si nada o algo raro).
function temaElegido() {
  let t = "";
  try {
    t = localStorage.getItem(TEMA_CLAVE) || "";
  } catch {
    // sin localStorage: como Windows
  }
  return TEMAS.some(([k]) => k === t) ? t : "windows";
}

function aplicarTema() {
  const html = document.documentElement;
  const t = temaElegido();
  html.dataset.tema = t === "oscuro" || (t === "windows" && temaWindows.matches) ? "oscuro" : "claro";
  html.dataset.temaElegido = t;
  // La barra de título de la ventana: la de Windows con «Como Windows» (null), si no la escogida.
  const ventana = t === "windows" ? null : t === "oscuro" ? "dark" : "light";
  if (ventana !== tema.ventana) {
    tema.ventana = ventana;
    window.__TAURI__?.window
      ?.getCurrentWindow?.()
      ?.setTheme(ventana)
      ?.catch?.(() => {});
  }
  pintarBotonTema();
}

function ponerTema(t) {
  try {
    localStorage.setItem(TEMA_CLAVE, t);
  } catch {
    // sin localStorage: solo por esta vez
  }
  aplicarTema();
  document.dispatchEvent(new Event("tema-cambio"));
}

// El botón de la barra de arriba (index.html, #tema-boton): pasa de Claro a Oscuro, a Como Windows y otra vez a Claro.
const ICONOS_TEMA = {
  claro: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>',
  oscuro: '<path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z"/>',
  windows: '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>',
};
function pintarBotonTema() {
  const b = document.getElementById("tema-boton");
  if (!b) return;
  const t = temaElegido();
  const k = TEMAS.findIndex(([x]) => x === t);
  const [sig, nombreSig] = TEMAS[(k + 1) % TEMAS.length];
  b.innerHTML = `<svg class="ico" viewBox="0 0 24 24">${ICONOS_TEMA[t]}</svg>`;
  b.title = `Tema: ${TEMAS[k][1]}. Tocar para pasar a ${nombreSig}`;
  b.setAttribute("aria-label", `Tema: ${TEMAS[k][1]}`);
  b.dataset.siguiente = sig;
}

// Sistema › Cuentas › General: la tarjeta «Tema de la pantalla» (la llama sistema.js, debajo de lo de siempre).
function cardTema() {
  const conf = document.getElementById("conf");
  if (!conf) return;
  let caja = document.getElementById("tema-caja");
  if (!caja) {
    caja = document.createElement("div");
    caja.id = "tema-caja";
    caja.className = "card mt";
    caja.style.maxWidth = "760px";
    conf.appendChild(caja);
  }
  caja.innerHTML = `<h2>Tema de la pantalla</h2>
    <p class="small muted">Claro u oscuro, o que siga a Windows (así viene). También se cambia con el botón del sol y la luna de la barra de arriba.</p>
    <div id="tema-pildoras"></div>`;
  pildoras(document.getElementById("tema-pildoras"), TEMAS, temaElegido(), ponerTema); // marco.js; se repinta con «tema-cambio»
}

temaWindows.addEventListener("change", aplicarTema);
aplicarTema();
// La marca de la edición -a (solo la pone el programa, src/edicion.rs; nada de la pantalla la cambia).
if (window.__BUILDDESK_EDICION__ === "a") document.documentElement.dataset.edicion = "a";
document.addEventListener("DOMContentLoaded", () => {
  pintarBotonTema();
  document.getElementById("tema-boton")?.addEventListener("click", (e) => ponerTema(e.currentTarget.dataset.siguiente || "windows"));
  // Cambiado desde la tarjeta de Sistema o el botón: la otra forma se pone al día.
  document.addEventListener("tema-cambio", () => document.getElementById("tema-caja") && cardTema());
});
