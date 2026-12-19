// 0.4.4 hoy: anchos que se ajustan (pedido del usuario: «en general, permite que pueda cambiar los anchos de las tablas
// y los espacios excepto la barra lateral»; en Correo, «hacer la de los correos mas angosta o hacer la del contenido de
// los correos mas ancha»). Una sola forma para toda la pantalla, por clase y no por vista:
// - Paneles: los bordes entre las columnas de cada `.mail` (Correo, WhatsApp con su panel de Claude, la sección
//   Claude), el borde izquierdo de la barra de Claude (Ctrl+J) y el del cajón de la ficha.
// - Tablas: el borde derecho de cada título de columna de las tablas de la vista y del cajón (Hoy, Registro, Contratos,
//   Sistema…).
// - El menú de la izquierda no se mueve nunca.
// Se arrastra el borde; doble clic vuelve al ancho de fábrica. Cada ancho se guarda por panel o tabla y por columna en
// el almacenamiento de la pantalla (sigue igual después de una actualización); si se pierde o viene dañado, todo queda
// como de fábrica. Siempre con topes: ninguna columna baja de su mínimo y lo que llena el resto conserva espacio, así
// que nada se sale de la pantalla (CLAUDE.md, «Nada se sale de la pantalla»); un ancho guardado que ya no cabe (ventana
// más chica) se achica solo o se deja el de fábrica. Va al final: usa estado, $ y ventanaOculta() solo al llamarse.
"use strict";

document.head.insertAdjacentHTML(
  "beforeend",
  `<style>
  .ancho-asa{position:absolute;top:0;bottom:0;width:7px;cursor:col-resize;z-index:6;touch-action:none}
  .ancho-asa:hover,.ancho-asa.on{background:var(--accent);opacity:.35}
  .mail,.barra-claude{position:relative}
  :where(th.ancho-th){position:relative}
  th>.ancho-asa{right:0;width:6px}
  .drawer>.ancho-asa,.barra-claude>.ancho-asa{left:0}
  body.con-barra.barra-ajustada{grid-template-columns:236px minmax(0,1fr) var(--ancho-barra)}
  @media (max-width:1000px){body.con-barra.barra-ajustada{grid-template-columns:64px minmax(0,1fr) var(--ancho-barra)}}
  body.arrastrando-ancho,body.arrastrando-ancho *{cursor:col-resize!important;user-select:none!important}
</style>`
);

const ANCHOS = {
  clave: "builddesk.anchos",
  minColumna: 150, // una columna de un panel
  minResto: 280, // lo que llena el resto (el correo abierto, la conversación)
  minTitulo: 48, // una columna de una tabla
  minBarra: 260,
  minVista: 420, // lo que queda para la vista con la barra de Claude abierta
  minCajon: 360,
  laterales: ["mfilters", "mlist", "claude-panel"], // columnas de lado; la otra llena el resto
};
const anchos = { datos: anchosLeer(), arrastre: null, pendiente: false, ultimo: null };

// ------------------------------------------------------------------ lo guardado

function anchosLeer() {
  const limpio = (o) => {
    const r = {};
    if (!o || typeof o !== "object") return r;
    for (const [k, cols] of Object.entries(o)) {
      if (!cols || typeof cols !== "object") continue;
      for (const [c, v] of Object.entries(cols)) if (Number.isFinite(v) && v >= 20 && v <= 6000) (r[k] ||= {})[c] = v;
    }
    return r;
  };
  try {
    const d = JSON.parse(localStorage.getItem(ANCHOS.clave) || "{}");
    return { paneles: limpio(d.paneles), tablas: limpio(d.tablas) };
  } catch {
    return { paneles: {}, tablas: {} }; // dañado: de fábrica
  }
}

function anchoGuardar(grupo, clave, columna, valor) {
  const g = anchos.datos[grupo];
  if (valor == null) {
    if (g[clave]) delete g[clave][columna];
    if (g[clave] && !Object.keys(g[clave]).length) delete g[clave];
  } else (g[clave] ||= {})[columna] = Math.round(valor);
  try {
    localStorage.setItem(ANCHOS.clave, JSON.stringify(anchos.datos));
  } catch {
    // sin almacenamiento: vale mientras esté abierto
  }
}

const anchoEntre = (v, min, max) => Math.max(min, Math.min(max, v));
const anchoDe = (el) => el.getBoundingClientRect().width;

// Un borde que se arrastra. `alArrastrar(dx)` mientras se mueve, `alSoltar()` al soltar si se movió y `alReiniciar()`
// con doble clic.
function anchoAsa(padre, { alEmpezar, alArrastrar, alSoltar, alReiniciar }) {
  const asa = document.createElement("span");
  asa.className = "ancho-asa";
  asa.title = "Arrastre para cambiar el ancho · doble clic: el de fábrica";
  asa.setAttribute("aria-hidden", "true");
  asa.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    asa.setPointerCapture(e.pointerId);
    alEmpezar();
    anchos.arrastre = { x0: e.clientX, movio: false };
    asa.classList.add("on");
    document.body.classList.add("arrastrando-ancho");
  });
  asa.addEventListener("pointermove", (e) => {
    const a = anchos.arrastre;
    if (!a || !asa.hasPointerCapture(e.pointerId)) return;
    const dx = e.clientX - a.x0;
    if (Math.abs(dx) >= 2) a.movio = true;
    if (a.movio) alArrastrar(dx);
  });
  const soltar = (e) => {
    const a = anchos.arrastre;
    if (!a) return;
    anchos.arrastre = null;
    asa.classList.remove("on");
    document.body.classList.remove("arrastrando-ancho");
    if (asa.hasPointerCapture?.(e.pointerId)) asa.releasePointerCapture(e.pointerId);
    if (a.movio) return alSoltar();
    // Doble clic (contado aquí: al tomar el puntero el navegador no siempre lo manda).
    const ahora = Date.now();
    if (anchos.ultimo?.asa === asa && ahora - anchos.ultimo.t < 450) {
      anchos.ultimo = null;
      return alReiniciar();
    }
    anchos.ultimo = { asa, t: ahora };
  };
  asa.addEventListener("pointerup", soltar);
  asa.addEventListener("pointercancel", soltar);
  asa.addEventListener("click", (e) => e.stopPropagation()); // no abre la fila ni ordena nada
  padre.append(asa);
  return asa;
}

// ------------------------------------------------------------------ paneles en columnas (.mail)

function anchoHijos(g) {
  return [...g.children].filter((h) => {
    if (h.classList.contains("ancho-asa")) return false;
    const s = getComputedStyle(h);
    return s.display !== "none" && s.position !== "absolute" && s.position !== "fixed";
  });
}
const anchoColumna = (h, i) => h.id || ANCHOS.laterales.find((c) => h.classList.contains(c)) || `col${i}`;
const anchoPanelClave = (g) => g.id || estado.vista;
// La columna que llena el resto: la primera que no es de lado (el correo abierto, la conversación); si no, la última.
function anchoResto(hijos) {
  const i = hijos.findIndex((h) => !ANCHOS.laterales.some((c) => h.classList.contains(c)));
  return i >= 0 ? i : hijos.length - 1;
}

// Las columnas con lo guardado (o lo de fábrica), sin pasar del ancho del panel. null: se queda lo de fábrica.
function anchoPlantilla(g, hijos, resto, fijos) {
  const libre = g.clientWidth - ANCHOS.minResto;
  const suma = fijos.reduce((s, w, i) => s + (i === resto ? 0 : w), 0);
  const escala = suma > libre ? libre / suma : 1;
  const cols = fijos.map((w, i) => (i === resto ? 0 : Math.round(w * escala)));
  if (cols.some((w, i) => i !== resto && w < ANCHOS.minColumna)) return null;
  return cols.map((w, i) => (i === resto ? "minmax(0,1fr)" : `${w}px`)).join(" ");
}

function anchoPanel(g) {
  const hijos = anchoHijos(g);
  const clave = anchoPanelClave(g);
  const guardado = anchos.datos.paneles[clave] || {};
  const firma = JSON.stringify([g.clientWidth, hijos.map(anchoColumna), guardado]);
  if (g._anchoFirma === firma && g.querySelector(":scope>.ancho-asa")) return;
  g._anchoFirma = firma;
  g.style.gridTemplateColumns = "";
  g.querySelectorAll(":scope>.ancho-asa").forEach((a) => a.remove());
  if (hijos.length < 2) return;
  const resto = anchoResto(hijos);
  if (hijos.some((h, i) => i !== resto && guardado[anchoColumna(h, i)] != null)) {
    const fijos = hijos.map((h, i) => Math.max(ANCHOS.minColumna, guardado[anchoColumna(h, i)] ?? anchoDe(h)));
    const plantilla = anchoPlantilla(g, hijos, resto, fijos);
    if (plantilla) g.style.gridTemplateColumns = plantilla;
  }
  // Un borde entre cada par de columnas: mueve la de lado (si la de la izquierda llena el resto, la de la derecha).
  for (let i = 0; i < hijos.length - 1; i++) {
    const col = i === resto ? i + 1 : i;
    const signo = i === resto ? -1 : 1;
    let inicio = null;
    const asa = anchoAsa(g, {
      alEmpezar: () => (inicio = anchoHijos(g).map(anchoDe)),
      alArrastrar: (dx) => {
        const fijos = inicio.slice();
        const otros = fijos.reduce((s, w, k) => s + (k === resto || k === col ? 0 : w), 0);
        fijos[col] = anchoEntre(inicio[col] + signo * dx, ANCHOS.minColumna, g.clientWidth - ANCHOS.minResto - otros);
        g.style.gridTemplateColumns = fijos.map((w, k) => (k === resto ? "minmax(0,1fr)" : `${Math.round(w)}px`)).join(" ");
        anchoAsas(g);
      },
      alSoltar: () => {
        const ahora = anchoHijos(g);
        // Se guardan todas las de lado: así queda tal cual se ve.
        ahora.forEach((h, k) => k !== resto && anchoGuardar("paneles", clave, anchoColumna(h, k), anchoDe(h)));
        anchoRevisar();
      },
      alReiniciar: () => {
        anchoGuardar("paneles", clave, anchoColumna(hijos[col], col), null);
        anchoRevisar();
      },
    });
    asa.dataset.borde = i;
  }
  anchoAsas(g);
}

// Pone cada borde en su sitio (después de cambiar las columnas).
function anchoAsas(g) {
  const hijos = anchoHijos(g);
  const izq = g.getBoundingClientRect().left + g.clientLeft;
  g.querySelectorAll(":scope>.ancho-asa").forEach((a) => {
    const h = hijos[a.dataset.borde];
    if (h) a.style.left = `${Math.max(0, Math.round(h.getBoundingClientRect().right - izq - 3))}px`;
  });
}

// ------------------------------------------------------------------ la barra de Claude (Ctrl+J) y el cajón

function anchoBarra() {
  const b = document.body;
  const barra = $("barra-claude");
  if (!barra) return;
  if (!barra.querySelector(":scope>.ancho-asa")) {
    let inicio = 0;
    anchoAsa(barra, {
      alEmpezar: () => (inicio = anchoDe(barra)),
      alArrastrar: (dx) => ponerBarra(inicio - dx),
      alSoltar: () => anchoGuardar("paneles", "marco", "barra-claude", anchoDe(barra)),
      alReiniciar: () => {
        anchoGuardar("paneles", "marco", "barra-claude", null);
        anchoBarra();
      },
    });
  }
  const w = anchos.datos.paneles.marco?.["barra-claude"];
  if (!b.classList.contains("con-barra") || !w) {
    if (b.classList.contains("barra-ajustada")) b.classList.remove("barra-ajustada");
    return;
  }
  ponerBarra(w);
}

function ponerBarra(w) {
  const b = document.body;
  const max = innerWidth - anchoDe($("nav")) - ANCHOS.minVista;
  if (max < ANCHOS.minBarra) {
    if (b.classList.contains("barra-ajustada")) b.classList.remove("barra-ajustada");
    return;
  }
  b.style.setProperty("--ancho-barra", `${Math.round(anchoEntre(w, ANCHOS.minBarra, max))}px`);
  if (!b.classList.contains("barra-ajustada")) b.classList.add("barra-ajustada");
}

function anchoCajon() {
  const c = $("cajon");
  if (!c) return;
  const clave = () => (c.classList.contains("ancho") ? "cajon-ancho" : "cajon");
  if (!c.querySelector(":scope>.ancho-asa")) {
    let inicio = 0;
    anchoAsa(c, {
      alEmpezar: () => (inicio = anchoDe(c)),
      alArrastrar: (dx) => (c.style.width = `${Math.round(anchoEntre(inicio - dx, ANCHOS.minCajon, innerWidth * 0.94))}px`),
      alSoltar: () => anchoGuardar("paneles", "cajon", clave(), anchoDe(c)),
      alReiniciar: () => {
        anchoGuardar("paneles", "cajon", clave(), null);
        anchoCajon();
      },
    });
  }
  const w = anchos.datos.paneles.cajon?.[clave()];
  c.style.width = w ? `min(${Math.round(Math.max(w, ANCHOS.minCajon))}px, 94vw)` : "";
}

// ------------------------------------------------------------------ tablas

function anchoTabla(t) {
  const ths = [...(t.tHead?.rows[0]?.cells || [])].filter((c) => c.tagName === "TH");
  if (ths.length < 2) return;
  const raiz = t.closest("#cajon") ? "cajon" : "vista";
  const nombre = (th, i) => th.textContent.trim() || `#${i}`;
  const clave = `${raiz}|${estado.vista}|${ths.slice(0, 2).map(nombre).join("·")}`;
  const guardado = anchos.datos.tablas[clave] || {};
  const caja = () => (t.parentElement?.clientWidth || t.clientWidth) - ANCHOS.minTitulo * (ths.length - 1);
  // `width` solo no basta: una tabla más ancha que su tarjeta queda a su mínimo y no la respeta; con `min-width` sí.
  const poner = (th, w) => {
    const px = w ? `${Math.round(anchoEntre(w, ANCHOS.minTitulo, Math.max(ANCHOS.minTitulo, caja())))}px` : "";
    th.style.width = th.style.minWidth = px;
  };
  ths.forEach((th, i) => {
    poner(th, guardado[nombre(th, i)]);
    if (i === ths.length - 1 || th.querySelector(":scope>.ancho-asa")) return;
    th.classList.add("ancho-th");
    let inicio = 0;
    anchoAsa(th, {
      alEmpezar: () => (inicio = anchoDe(th)),
      alArrastrar: (dx) => poner(th, inicio + dx),
      alSoltar: () => anchoGuardar("tablas", clave, nombre(th, i), anchoDe(th)),
      alReiniciar: () => {
        anchoGuardar("tablas", clave, nombre(th, i), null);
        poner(th, null);
      },
    });
  });
}

// ------------------------------------------------------------------ cuándo se revisa

function anchoRevisar() {
  if (anchos.arrastre || (typeof ventanaOculta === "function" && ventanaOculta())) return;
  document.querySelectorAll(".mail").forEach(anchoPanel);
  document.querySelectorAll("#vista table, #cajon table").forEach(anchoTabla);
  anchoBarra();
  anchoCajon();
}

function anchoProgramar() {
  if (anchos.pendiente) return;
  anchos.pendiente = true;
  requestAnimationFrame(() => {
    anchos.pendiente = false;
    anchoRevisar();
  });
}

// Solo lo que cambia los anchos: una tabla o un panel nuevo, un panel que cambia de columnas (la barra de Claude, el
// panel de Claude de un chat, «Filtros»), la ventana que cambia de tamaño. En reposo no hace nada (n.º 711).
{
  const importa = (n) => n.nodeType === 1 && (n.matches("table,.mail,thead") || !!n.querySelector?.("table,.mail"));
  new MutationObserver((registros) => {
    for (const r of registros) {
      const t = r.target;
      if (r.type === "attributes") {
        if (t === document.body || t.id === "cajon" || t.classList?.contains("mail")) return anchoProgramar();
        continue;
      }
      if (t.classList?.contains("mail") || t.id === "barra-claude") return anchoProgramar();
      for (const n of r.addedNodes) if (importa(n)) return anchoProgramar();
    }
  }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["class"] });
  window.addEventListener("resize", anchoProgramar);
  document.addEventListener("ventana-cambio", anchoProgramar);
  document.addEventListener("DOMContentLoaded", anchoProgramar);
  anchoProgramar();
}
