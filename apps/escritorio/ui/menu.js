// Menú del clic derecho (versión 3.1). Pedido del usuario: «Agrega un menú contextual en el click derecho.»
// Propio de la app: el de WebView2 (Atrás, Recargar, Inspeccionar…) se quita, salvo en los campos de texto, donde
// queda el de siempre (cortar, copiar, pegar). Hay menú en la lista de chats, en un mensaje, en la lista de correos y
// en un texto seleccionado. Solo llama a lo que ya hace la pantalla (app.js, pdf.js, visor.js, stickers.js,
// borrar.js); nada nuevo por detrás. Se cierra con Esc, con un clic afuera o al desplazar; se abre también con la
// tecla Menú o Mayús+F10 sobre lo que tenga el foco, y se recorre con las flechas. Todo texto ajeno va escapado.
"use strict";

document.head.insertAdjacentHTML(
  "beforeend",
  `<style>
  .menu-ctx{position:fixed;z-index:80;min-width:210px;max-width:320px;background:var(--card);border:1px solid var(--line);border-radius:var(--r-sm);padding:4px;box-shadow:0 8px 24px rgba(0,0,0,.18);font-size:12.5px}
  .menu-ctx .mc-tit{padding:5px 10px 4px;color:var(--faint);font-size:11.5px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .menu-ctx button{display:flex;gap:8px;align-items:center;width:100%;border:0;background:none;padding:6px 10px;border-radius:6px;font:inherit;color:var(--text);text-align:left;cursor:pointer}
  .menu-ctx button:hover,.menu-ctx button:focus{background:var(--hover);outline:none}
  .menu-ctx button:disabled{color:var(--faint);cursor:default;background:none}
  .menu-ctx button .mc-marca{width:14px;flex:none;text-align:center}
  .menu-ctx button .mc-ayuda{display:block;color:var(--faint);font-size:11.5px;line-height:1.3;margin-top:1px}
  .menu-ctx button.peligro{color:var(--p1)}
  .menu-ctx button.seguro{background:var(--p1);color:#fff}
  .menu-ctx hr{border:0;border-top:1px solid var(--line);margin:4px 2px}
  .w-hallar{display:flex;gap:6px;align-items:center;margin-top:6px}
  .w-hallar input{flex:1;min-width:0;padding:4px 8px}
  .w-hallar .cuantos{width:74px;text-align:center}
  .globo.hallado{outline:2px solid var(--p2);outline-offset:1px}
  .globo.hallado-aqui{outline:3px solid var(--accent)}
</style>`
);

const menuCtx = { el: null, antes: null, porTecla: 0 };

function cerrarMenu() {
  if (!menuCtx.el) return;
  menuCtx.el.remove();
  menuCtx.el = null;
  const antes = menuCtx.antes;
  menuCtx.antes = null;
  if (antes?.isConnected) antes.focus({ preventScroll: true });
}

// items: { t: texto, f: acción, peligro, confirmar: «Sí, …» (pide un segundo toque), sub: () => items, marca: «✓»,
// ayuda: qué hace (versión 3.8: una línea gris debajo) } o "-" (raya). `titulo`: arriba, en gris (texto ajeno: se
// escapa).
function abrirMenu(x, y, items, titulo) {
  cerrarMenu();
  menuCtx.antes = document.activeElement;
  const el = document.createElement("div");
  el.className = "menu-ctx";
  el.setAttribute("role", "menu");
  menuCtx.el = el;
  document.body.append(el);
  menuCtx.x = x;
  menuCtx.y = y;
  pintarMenu(items, titulo);
}

// Donde se hizo el clic, sin salirse de la ventana (también cuando un submenú lo hace más alto o más ancho).
function encajarMenu() {
  const el = menuCtx.el;
  const r = el.getBoundingClientRect();
  el.style.left = `${Math.max(4, Math.min(menuCtx.x, innerWidth - r.width - 4))}px`;
  el.style.top = `${Math.max(4, Math.min(menuCtx.y, innerHeight - r.height - 4))}px`;
}

function pintarMenu(items, titulo) {
  const el = menuCtx.el;
  const lista = items.filter(Boolean);
  el.innerHTML =
    (titulo ? `<div class="mc-tit">${esc(titulo)}</div>` : "") +
    lista
      .map((it, n) =>
        it === "-"
          ? "<hr>"
          : `<button role="menuitem" data-n="${n}" class="${it.peligro ? "peligro" : ""}" ${it.des ? "disabled" : ""} ${it.ayuda ? `title="${esc(it.ayuda)}"` : ""}><span class="mc-marca">${esc(it.marca || "")}</span><span>${esc(it.t)}${it.sub ? " ›" : ""}${it.ayuda ? `<span class="mc-ayuda">${esc(it.ayuda)}</span>` : ""}</span></button>`
      )
      .join("");
  encajarMenu();
  el.querySelectorAll("button[data-n]").forEach((b) =>
    b.addEventListener("click", async (ev) => {
      ev.stopPropagation();
      const it = lista[b.dataset.n];
      if (it.sub) {
        let sub;
        try {
          sub = await it.sub();
        } catch (e) {
          cerrarMenu();
          return fallo(e);
        }
        if (!menuCtx.el) return;
        return pintarMenu([{ t: "‹ Volver", f: () => pintarMenu(items, titulo), queda: true }, "-", ...sub], it.t);
      }
      if (it.confirmar && !b.classList.contains("seguro")) {
        b.classList.add("seguro");
        b.lastElementChild.textContent = it.confirmar;
        return;
      }
      if (!it.queda) cerrarMenu();
      try {
        await it.f();
      } catch (e) {
        fallo(e);
      }
    })
  );
  el.querySelector("button:not(:disabled)")?.focus({ preventScroll: true });
}

// Flechas, Inicio y Fin dentro del menú; Esc y Tab lo cierran.
document.addEventListener(
  "keydown",
  (e) => {
    if (!menuCtx.el) return;
    if (e.key === "Escape" || e.key === "Tab") {
      e.preventDefault();
      e.stopPropagation();
      return cerrarMenu();
    }
    const botones = [...menuCtx.el.querySelectorAll("button:not(:disabled)")];
    const i = botones.indexOf(document.activeElement);
    const ir = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: botones.length - 1 }[e.key];
    if (ir === undefined) {
      if (e.key !== "Enter" && e.key !== " ") e.stopPropagation(); // ningún atajo de la app con el menú abierto
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    botones[(ir + botones.length) % botones.length]?.focus();
  },
  true
);
document.addEventListener("mousedown", (e) => menuCtx.el && !menuCtx.el.contains(e.target) && cerrarMenu(), true);
document.addEventListener("scroll", (e) => menuCtx.el && !menuCtx.el.contains(e.target) && cerrarMenu(), true);
window.addEventListener("resize", cerrarMenu);
window.addEventListener("blur", cerrarMenu);

// ------------------------------------------------------------------ qué ofrece cada cosa

const esCampo = (el) => !!el?.closest?.("input, textarea, select, [contenteditable=''], [contenteditable='true']");

function textoElegido() {
  const s = window.getSelection();
  return s && !s.isCollapsed ? s.toString().trim() : "";
}

const itemsSeleccion = (t) => [
  { t: "Copiar", f: () => (copiarTexto(t), aviso("Copiado.")) },
  {
    t: "Buscar en BuildDesk",
    f: () => {
      estado.buscar = { texto: t.slice(0, 200), quien: "", limite: 200 };
      cerrarCajon();
      ir("buscar");
    },
  },
];

// Las etiquetas, con ✓ en las que ya tiene; tocar una la pone o la quita (como en la ficha del correo o del chat).
function itemsEtiquetas(tipo, id, puestas, despues) {
  const ya = nombresEtiquetas(puestas);
  if (!estado.etiquetas.length) return [{ t: "Todavía no hay etiquetas (se crean en Sistema › Etiquetas)", des: true }];
  // Versión 3.5: las subetiquetas con sangría bajo su madre; poner una no lo lleva a ella (n.º 399): solo lo avisa.
  return estado.etiquetas.map((e) => {
    const tiene = ya.includes(rutaEtiqueta(e));
    return {
      t: enLista(e),
      marca: tiene ? "✓" : "",
      f: async () => {
        await pedir("etiquetar", { etiqueta_id: e.id, objeto_tipo: tipo, objeto_id: id, poner: !tiene });
        quedarVisible(tipo, id);
        await cargarContratos();
        if (!tiene) aviso(`Agregado a ${rutaEtiqueta(e)}`);
        await despues();
      },
    };
  });
}

// Un botón «Borrar» como los de la pantalla (borrar.js pregunta y borra).
function pedirBorrarDesdeMenu(que, id) {
  const b = document.createElement("button");
  b.hidden = true;
  b.dataset.borrarQue = que;
  b.dataset.borrarId = id;
  document.body.append(b);
  b.click();
  b.remove();
}

// Versión 3.8 (pedido del usuario: «texto confuso, pon menos botones o aclara qué hacen»): pocas entradas, cada
// opción con lo que hace en gris y ✓ en la actual. «Vigilar» pasó a Avisos → «Avisarme de cada mensaje»; la palabra
// «Vigilante» queda solo para Claude.
function itemsChat(c) {
  return [
    { t: "Abrir", f: () => abrirChat(c) },
    "-",
    { t: "Tipo de chat", sub: () => itemsTipoChat(c) },
    { t: "Etiquetas", sub: () => itemsEtiquetas("wa_chat", c.id, c.etiquetas, verWhatsapp) },
    ...(window.itemsAvisosChat?.(c) || []), // avisos.js: «Avisos ›» y «Archivos ›»
    { t: "Claude", sub: () => itemsClaudeChat(c) },
    c.marca === "trabajo" && window.formularioPdf && { t: "Sacar a PDF de evidencia…", f: () => formularioPdf(c) },
    "-",
    { t: "Borrar chat…", peligro: true, f: () => pedirBorrarDesdeMenu("chat", c.id) },
  ];
}

function itemsTipoChat(c) {
  const personal = estado.etiquetas.find((e) => e.nombre.toLowerCase() === "personal");
  const marca = (m) => (c.marca === m ? "✓" : "");
  return [
    {
      t: "Trabajo",
      marca: marca("trabajo"),
      ayuda: "Claude lo puede leer y sus archivos se bajan solos.",
      f: () => c.marca !== "trabajo" && marcarChat(c, "trabajo", c.contrato),
    },
    {
      t: "Personal",
      marca: marca("personal"),
      ayuda: "Claude no lo lee; queda guardado con la etiqueta Personal.",
      f: () => c.marca !== "personal" && marcarChat(c, "personal"),
    },
    // A «Sin decidir» se vuelve desde Personal (quitando esa etiqueta); uno de trabajo pasa a Personal.
    c.marca !== "trabajo" && {
      t: "Sin decidir",
      marca: marca("sin_decidir"),
      ayuda: "Claude no lo lee hasta que usted lo marque de trabajo.",
      f: async () => {
        if (c.marca !== "personal" || !personal) return;
        await pedir("etiquetar", { etiqueta_id: personal.id, objeto_tipo: "wa_chat", objeto_id: c.id, poner: false });
        aviso("Quedó sin decidir.");
        await alDia();
        await verWhatsapp();
      },
    },
  ];
}

function itemsClaudeChat(c) {
  return [
    { t: "Preguntarle a Claude por este chat", ayuda: "Abre, en la sección Claude, el Claude que ve este chat (el de su etiqueta, o el orquestador).", f: () => claudeDelChat(c) },
    c.marca !== "trabajo" && {
      t: c.claude_lee ? "Que Claude ya no lo lea" : "Dejar que Claude lea este chat",
      ayuda: c.claude_lee ? "Claude deja de leerlo (no es de trabajo)." : "Claude lo lee aunque no sea de trabajo, hasta que usted lo apague.",
      f: () => cambiarClaudeLee(c),
    },
  ];
}

// La conversación con el Claude de la etiqueta del chat (si tiene varias, la primera; si ninguna, el principal).
async function claudeDelChat(c) {
  const etiquetas = await pedir("claude_de_chat", { chat_id: c.id });
  const f = (estado.claudeFija ||= { sel: "principal", charlas: {} });
  f.sel = etiquetas.length ? `etiqueta:${etiquetas[0].id}` : "principal";
  f.leyendo = null;
  if (!etiquetas.length) aviso("Este chat no tiene una etiqueta con Claude: se abre el Claude principal.");
  else if (etiquetas.length > 1) aviso(`Este chat tiene ${etiquetas.length} etiquetas con Claude: se abre la de «${etiquetas[0].nombre}».`);
  ir("claude");
}

function itemsMensaje(g) {
  const m = (estado.whatsapp.mensajes || []).find((x) => x.id === g.dataset.m);
  if (!m) return [];
  const acc = g.querySelector(".st-acc"); // stickers.js: lo que hoy se puede hacer con este mensaje
  const archivo = m.ruta && m.bajado && !m.error ? m.ruta : null;
  const carpeta = archivo?.replace(/[\\/][^\\/]*$/, "");
  return [
    m.texto && { t: "Copiar el texto", f: () => (copiarTexto(m.texto), aviso("Texto copiado.")) },
    archivo && { t: "Ver en el visor", f: () => verArchivo([archivo], 0) },
    archivo && { t: "Abrir con Windows", f: () => abrir({ relativa: archivo }) },
    carpeta && { t: "Abrir la carpeta donde está", ayuda: "Desde ahí lo puede copiar o guardar donde quiera", f: () => abrir({ relativa: carpeta }) },
    { t: "Buscar en este chat…", f: () => hallarEnChat() },
    acc && "-",
    acc?.querySelector('[data-acc="reaccionar"]') && { t: "Reaccionar…", f: () => st_reaccionar(g, m) },
    acc?.querySelector('[data-acc="editar"]') && { t: "Editar…", f: () => st_editar(m) },
    acc?.querySelector('[data-acc="borrar"]') && {
      t: "Borrar para todos",
      peligro: true,
      confirmar: "Sí, borrarlo para todos",
      f: async () => {
        await pedir("borrar_mensaje", { mensaje_id: m.id });
        aviso("Borrado para todos. En BuildDesk queda marcado, con lo que decía.");
      },
    },
  ];
}

function itemsCorreo(x) {
  const recibido = x.carpeta === "recibidos";
  const hecho = async () => {
    await marcarHecho(x, !esHecho(x));
    await recargarCorreo();
  };
  return [
    { t: "Abrir", f: () => abrirCorreo(x) },
    recibido && { t: esHecho(x) ? "Quitar «Hecho»" : "Hecho", f: hecho },
    // N.º 423: «Hecho» también sale entre las etiquetas (es la marca de siempre, no una etiqueta guardada).
    { t: "Etiquetar", sub: () => [...(recibido ? [{ t: "Hecho", marca: esHecho(x) ? "✓" : "", f: hecho }, "-"] : []), ...itemsEtiquetas("correo", x.id, x.etiquetas, recargarCorreo)] },
    x.remitente && { t: "Copiar el remitente", f: () => (copiarTexto(x.remitente), aviso("Copiado.")) },
    "-",
    { t: "Borrar correo…", peligro: true, f: () => pedirBorrarDesdeMenu("correo", x.id) },
  ];
}

function itemsPunto(p) {
  return p.cerrado
    ? [{ t: "Volver a pendiente", f: () => estadoPunto(p, null) }]
    : [
        { t: "Terminado", ayuda: "Ya lo atendí (un correo queda hecho)", f: () => estadoPunto(p, "terminado") },
        { t: "Archivar", ayuda: "No me lo vuelva a mostrar (no toca el correo ni el chat)", f: () => estadoPunto(p, "archivado") },
      ];
}

// Lo que va en el menú según dónde se tocó; null: nada (y tampoco el de WebView2).
function menuPara(el) {
  const t = textoElegido();
  const sel = t ? [...itemsSeleccion(t)] : [];
  const conSel = (items, titulo) => ({ items: sel.length ? [...sel, "-", ...items] : items, titulo });
  const chat = el.closest?.("#w-lista .chat[data-id]");
  if (chat) {
    const c = (estado.whatsapp.lista || []).find((x) => x.id === chat.dataset.id);
    if (c) return conSel(itemsChat(c), c.nombre || c.canal_id.split("@")[0]);
  }
  const globo = el.closest?.("#w-conv .globo[data-m]");
  if (globo) return conSel(itemsMensaje(globo), "Mensaje");
  // Versión 3.6 (n.º 419): un punto del resumen del día (resumen.js).
  const punto = el.closest?.("#h-resumen [data-punto]");
  if (punto && estado.vista === "hoy") {
    const p = (estado.resumenDelDia?.puntos || [])[punto.dataset.punto];
    if (p && p.fuentes.some((f) => f.existe)) return conSel(itemsPunto(p), "Punto del resumen");
  }
  const mitem = el.closest?.("#lista .mitem[data-id]");
  if (mitem && estado.vista === "correo") {
    const x = (estado.correo.lista || []).find((y) => y.id === mitem.dataset.id);
    if (x) return conSel(itemsCorreo(x), x.asunto || "(sin asunto)");
  }
  return sel.length ? { items: sel } : null;
}

function abrirMenuEn(el, x, y) {
  const m = menuPara(el);
  if (!m || !m.items.filter((i) => i && i !== "-").length) return cerrarMenu();
  abrirMenu(x, y, m.items, m.titulo);
}

document.addEventListener("contextmenu", (e) => {
  if (esCampo(e.target)) return cerrarMenu(); // el de siempre: cortar, copiar, pegar
  e.preventDefault();
  if (Date.now() - menuCtx.porTecla < 600) return; // ya se abrió con la tecla
  abrirMenuEn(e.target, e.clientX, e.clientY);
});

// Tecla Menú o Mayús+F10: el menú de lo que tiene el foco (una fila de la lista con Tab o las flechas).
document.addEventListener(
  "keydown",
  (e) => {
    if (!(e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) || esCampo(document.activeElement) || menuCtx.el) return;
    e.preventDefault();
    e.stopPropagation();
    menuCtx.porTecla = Date.now();
    const foco = document.activeElement && document.activeElement !== document.body ? document.activeElement : document.querySelector(".chat.sel, .mitem.sel");
    if (!foco) return;
    const r = foco.getBoundingClientRect();
    abrirMenuEn(foco, r.left + 24, r.top + Math.min(r.height, 28));
  },
  true
);

// ------------------------------------------------------------------ «Buscar en este chat»

// Busca entre los mensajes que se ven del chat abierto (los últimos 500 o los que se trajeron con «Ver los
// anteriores»); para todo el historial, «En todo BuildDesk» lleva a Buscar.
const sinTildes = (s) => String(s || "").normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();

function hallarEnChat() {
  const cab = document.querySelector("#w-panel .chatcab");
  if (!cab) return;
  let bar = cab.querySelector(".w-hallar");
  if (!bar) {
    cab.insertAdjacentHTML(
      "beforeend",
      `<div class="w-hallar"><input id="w-hallar" placeholder="Buscar en este chat (Enter: el siguiente; Mayús+Enter: el anterior)" autocomplete="off">
        <span class="cuantos small faint" id="w-hallar-n"></span>
        <button class="btn sm" id="w-hallar-todo" title="Buscar en todos los correos y chats, también lo más viejo">En todo BuildDesk</button>
        <button class="btn sm fantasma" id="w-hallar-x" title="Cerrar (Esc)">×</button></div>`
    );
    bar = cab.querySelector(".w-hallar");
    const caja = $("w-hallar");
    let hallados = [];
    let i = -1;
    const marcar = () => {
      document.querySelectorAll("#w-conv .hallado").forEach((g) => g.classList.remove("hallado", "hallado-aqui"));
      const q = sinTildes(caja.value.trim());
      hallados = q ? [...document.querySelectorAll("#w-conv .globo[data-m]")].filter((g) => sinTildes(g.querySelector(".t")?.textContent).includes(q)) : [];
      hallados.forEach((g) => g.classList.add("hallado"));
      i = hallados.length - 1; // el más nuevo primero
      mover(0);
    };
    const mover = (paso) => {
      hallados[i]?.classList.remove("hallado-aqui");
      if (hallados.length) {
        i = (i + paso + hallados.length) % hallados.length;
        hallados[i].classList.add("hallado-aqui");
        hallados[i].scrollIntoView({ block: "center" });
      }
      $("w-hallar-n").textContent = !caja.value.trim() ? "" : hallados.length ? `${i + 1} de ${hallados.length}` : "Ninguno";
    };
    let espera;
    caja.addEventListener("input", () => {
      clearTimeout(espera);
      espera = setTimeout(marcar, 150);
    });
    caja.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") {
        ev.preventDefault();
        clearTimeout(espera);
        if (!hallados.length) marcar();
        else mover(ev.shiftKey ? -1 : 1);
      } else if (ev.key === "Escape") {
        ev.preventDefault();
        ev.stopPropagation();
        $("w-hallar-x").click();
      }
    });
    $("w-hallar-x").addEventListener("click", () => {
      document.querySelectorAll("#w-conv .hallado").forEach((g) => g.classList.remove("hallado", "hallado-aqui"));
      bar.remove();
    });
    $("w-hallar-todo").addEventListener("click", () => {
      estado.buscar = { texto: caja.value, quien: "", limite: 200 };
      ir("buscar");
    });
  }
  const caja = $("w-hallar");
  const t = textoElegido();
  if (t) caja.value = t.slice(0, 200);
  caja.focus();
  caja.select();
  if (caja.value) caja.dispatchEvent(new Event("input"));
}
