// Versión 3.7: el correo con formato (pedido del usuario: «lo mismo con las imágenes embebidas dentro de los correos»).
// El HTML llega ya limpio de BuildDesk (sin scripts, formularios ni marcos; datos::correo_html) y se muestra en un marco
// aislado: sin scripts (sandbox sin allow-scripts), con su propia regla de seguridad (solo imágenes data: y estilos)
// y sin poder abrir nada. Las imágenes de dentro del correo salen del adjunto guardado; las de internet vienen
// bloqueadas hasta que el usuario las muestre (solo esta vez o siempre de ese remitente), y aun así las baja
// BuildDesk, no el marco. Los enlaces se abren con el «abrir» de siempre (solo https), nunca dentro del marco.
// Un correo sin HTML (los de antes de esta versión) se ve como siempre.
// Va después de app.js y avisos.js; usa lo de ellos (pedir, esc, aviso, fallo, abrir, ponerFotosCorreo).
"use strict";

document.head.insertAdjacentHTML(
  "beforeend",
  `<style>
  .correo-html{margin-top:6px}
  .correo-html iframe{display:block;width:100%;min-height:80px;border:1px solid var(--line);border-radius:var(--r-sm);background:#fff}
  .correo-html .bloqueadas{display:flex;flex-wrap:wrap;gap:6px 10px;align-items:center;margin-bottom:8px}
  .correo-html .solo-texto{white-space:pre-wrap}
</style>`
);

const politicaMarco = "default-src 'none'; img-src data:; style-src 'unsafe-inline'; font-src data:";

function documentoMarco(html) {
  return `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${politicaMarco}"><style>html{overflow:hidden}html,body{margin:0;background:#fff;color:#1f2328;font:14px/1.5 "Segoe UI",system-ui,sans-serif;overflow-wrap:anywhere}body{padding:12px;display:flow-root}img{max-width:100%;height:auto}img:not([src]){display:none}table{max-width:100%}a{color:#0b57d0}</style></head><body>${html}</body></html>`;
}

// Un enlace del correo: se ve a dónde va al pasar el ratón y se abre en el navegador (solo https).
function enlaceDelCorreo(href) {
  const h = String(href || "").trim();
  if (/^https:\/\//i.test(h)) return abrir({ enlace: h });
  if (/^mailto:/i.test(h)) return aviso(`Es una dirección de correo: ${decodeURIComponent(h.slice(7).split("?")[0])}`);
  if (/^http:\/\//i.test(h)) return aviso(`Ese enlace no es seguro (no empieza por https): BuildDesk no lo abre. Va a ${h}`, true);
}

window.correoConFormato = async function correoConFormato(lector, x, estaVez = false) {
  // La foto de quien lo envió, junto a su nombre (si su ficha de Personas tiene un WhatsApp con foto).
  const av = lector.querySelector(".remite .av");
  if (av && x.remitente) {
    av.dataset.correoFoto = String(x.remitente).trim().toLowerCase();
    ponerFotosCorreo(); // avisos.js
  }
  const cuerpo = lector.querySelector(".body");
  if (!cuerpo) return;
  let c;
  try {
    c = await pedir("correo_html", { id: x.id, esta_vez: estaVez });
  } catch {
    return; // se queda el texto
  }
  if (!c.html || !cuerpo.isConnected) return;
  // Las imágenes que ya se ven dentro del correo no se repiten abajo.
  for (const r of c.dentro) lector.querySelectorAll(`.fotos img[data-relativa="${CSS.escape(r)}"]`).forEach((i) => i.remove());

  const caja = document.createElement("div");
  caja.className = "correo-html";
  const barra = c.bloqueadas
    ? `<div class="nota bloqueadas small"><span class="grow">${c.bloqueadas === 1 ? "Se bloqueó 1 imagen de internet" : `Se bloquearon ${c.bloqueadas} imágenes de internet`}: sirven para que quien envió el correo sepa cuándo y desde dónde lo abrió.</span><button class="btn sm" data-img="vez">Mostrar solo esta vez</button>${c.remitente ? `<button class="btn sm" data-img="siempre">Mostrar siempre de este remitente</button>` : ""}</div>`
    : c.permitido
      ? `<div class="small faint bloqueadas"><span class="grow">Las imágenes de internet de este remitente se muestran (las baja BuildDesk).</span><button class="btn sm fantasma" data-img="nunca">Dejar de mostrarlas</button></div>`
      : "";
  caja.innerHTML = `${barra}<iframe sandbox="allow-same-origin" referrerpolicy="no-referrer" title="El correo con su formato"></iframe><div class="row" style="margin-top:6px"><span class="grow"></span><button class="btn sm fantasma" data-ver-texto>${pila(["Ver solo el texto", "Ver con formato"], 0)}</button></div>`;
  const marco = caja.querySelector("iframe");
  // El marco mide lo que mide el correo (sin barra propia): se vuelve a medir si cambia (ancho de la ventana, imágenes).
  const medir = () => {
    try {
      const cuerpoMarco = marco.contentDocument?.body;
      if (cuerpoMarco) marco.style.height = `${Math.min(20000, Math.ceil(cuerpoMarco.getBoundingClientRect().height) + 2)}px`;
    } catch {}
  };
  marco.addEventListener("load", () => {
    medir();
    const doc = marco.contentDocument;
    if (!doc) return;
    doc.querySelectorAll("a[href]").forEach((a) => (a.title = `Se abre en el navegador: ${a.getAttribute("href")}`));
    doc.addEventListener("click", (ev) => {
      const a = ev.target.closest?.("a[href]");
      if (!a) return;
      ev.preventDefault();
      enlaceDelCorreo(a.getAttribute("href"));
    });
    // En el cuadro siguiente: medir dentro del aviso del ResizeObserver lo vuelve a disparar en el mismo cuadro
    // («ResizeObserver loop…», que salía en rojo).
    new ResizeObserver(() => requestAnimationFrame(medir)).observe(doc.body);
  });
  marco.srcdoc = documentoMarco(c.html);
  cuerpo.replaceWith(caja);

  caja.querySelector("[data-ver-texto]").addEventListener("click", (ev) => {
    const texto = caja.querySelector(".solo-texto");
    if (texto) {
      texto.remove();
      marco.style.display = "";
      ev.currentTarget.innerHTML = pila(["Ver solo el texto", "Ver con formato"], 0);
      return;
    }
    marco.style.display = "none";
    caja.insertBefore(Object.assign(document.createElement("div"), { className: "body solo-texto", textContent: cuerpo.textContent }), marco);
    ev.currentTarget.innerHTML = pila(["Ver solo el texto", "Ver con formato"], 1);
  });
  caja.querySelectorAll("[data-img]").forEach((b) =>
    b.addEventListener("click", async () => {
      const que = b.dataset.img;
      try {
        if (que !== "vez") await pedir("permitir_imagenes", { remitente: c.remitente, si: que === "siempre" });
        b.disabled = true;
        caja.replaceWith(cuerpo);
        await correoConFormato(lector, x, que === "vez");
        if (que === "siempre") aviso("Listo: las imágenes de este remitente se muestran siempre.");
      } catch (e) {
        fallo(e);
      }
    })
  );
};
