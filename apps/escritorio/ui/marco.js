// Versión 0.4.0: el marco de la pantalla, con el diseño del prototipo del usuario (solo el diseño, nunca sus datos).
// - El menú lateral por secciones, cada una con sus pestañas internas (subrayadas, arriba de la vista).
// - La barra de arriba: el filtro «Contrato», el buscador que abre la paleta (Ctrl K), «Crear» y «Continuar en Claude».
// - La paleta: ir a una sección o pestaña, buscar en correos y chats, hacer algo o preguntarle a Claude (orquestador).
// Va ANTES de app.js: aquí solo se declara; app.js llama a construirMarco() donde antes armaba el menú. Usa lo de
// app.js ($, esc, ico, I, estado, vistas, pedir, aviso, fallo, cargarContratos, cerrarCajon…) solo cuando se llama.
//
// Cómo lo usan las vistas (para los que rehacen Hoy, Contratos, Correo, Sistema y WhatsApp):
// - Una vista sigue siendo una función en `vistas` que pinta en $("vista"). Cada pestaña interna es una vista:
//   ir("listas") abre WhatsApp › Listas. Para sumar una pestaña a una sección: agregarPestana("hoy", "avisos",
//   "Avisos", verAvisos).
// - Pestañas dentro de una vista («píldoras», como `vistas` del prototipo): pildoras(caja, opciones, actual, alCambiar).
// - El contrato de arriba: contratoFiltro() ("" = todos). Al cambiar se dispara el evento "contrato-cambio" en
//   document (detail.codigo) y se vuelve a pintar la vista si está en vistasConContrato (sumarla: .add("mi-vista")).
"use strict";

// 0.4.5: la edición «-a» (la del cliente) oculta, sin borrar, lo que no está terminado. La marca la pone el programa
// en <html data-edicion="a"> al armarse con la edición -a; nada la cambia desde la pantalla. Lo que solo va en la
// edición completa lleva el atributo data-solo-completa (app.css lo oculta en la -a) o pregunta edicionA().
function edicionA() {
  return document.documentElement.dataset.edicion === "a";
}

// 0.4.5: la regla de la edición -a: ahí no existe ninguna vista «en construcción»: ni las siete secciones ni ninguna
// pestaña que pinte verEnConstruccion (también las que se agreguen después). No sale en el menú, las pestañas, las
// píldoras ni la paleta, e ir() a una de ellas lleva a Hoy. En la -a, una pestaña cuya vista todavía no está registrada
// (el primer ir("hoy") de app.js corre antes de DOMContentLoaded) tampoco sale hasta que lo está.
function vistaVisible(v) {
  if (!edicionA()) return true;
  const fn = vistas[v]; // app.js
  return typeof fn === "function" && fn !== verEnConstruccion && !seccionDe(v)?.construccion;
}

// Las secciones del menú, en orden. `pestanas`: [vista, nombre, id del contador]. `construccion`: solo los nombres de
// sus pestañas (llegan en una versión próxima). `contador`: el número de la sección en el menú.
const SECCIONES = [
  { id: "hoy", nombre: "Hoy", icono: "calendario", pestanas: [["hoy", "Pendientes"], ["preguntas", "Por revisar", "b-preguntas"]], contador: "b-preguntas" },
  { id: "correo", nombre: "Correo", icono: "correo", pestanas: [["correo", "Bandeja"]], contador: "b-correo", fuerte: true },
  { id: "whatsapp", nombre: "WhatsApp", icono: "whatsapp", pestanas: [["whatsapp", "Chats"], ["listas", "Listas"]] },
  { id: "contratos", nombre: "Contratos", icono: "documento", pestanas: [["contratos", "Registro"], ["directorio", "Directorio"]] },
  { id: "claude", nombre: "Claude", icono: "claude", pestanas: [["claude", "Conversaciones"], ["propuestas", "Propuestas de Claude", "b-propuestas"]], contador: "b-propuestas" },
  { id: "obra", nombre: "Obra", icono: "obra", construccion: ["Informes de campo", "Diario (bitácora)", "Hallazgos", "Fotos y planos", "Avance", "Calidad", "SST"] },
  { id: "financiero", nombre: "Financiero", icono: "dinero", construccion: ["Actas y cartera", "Pronóstico", "Contabilidad"] },
  { id: "juridico", nombre: "Jurídico y pólizas", icono: "juridico", construccion: ["Matriz y pólizas", "Cierre y liquidación"] },
  { id: "comunidad", nombre: "Comunidad", icono: "comunidad", construccion: ["PQRS"] },
  { id: "licitaciones", nombre: "Licitaciones", icono: "licitaciones", construccion: ["SECOP II", "Procesos", "Recursos y capacidad"] },
  { id: "talento", nombre: "Talento humano", icono: "talento", construccion: ["Personal", "Seguridad social"] },
  { id: "administracion", nombre: "Administración", icono: "configuracion", construccion: ["Equipos y compras", "Documentos y carpetas", "Cuentas de correo"] },
  { id: "sistema", nombre: "Sistema", icono: "sistema", pestanas: [] }, // sus pestañas las pone sistema.js
];
// Las pestañas «En construcción»: la primera es la sección («obra») y las demás «obra-2», «obra-3»…
for (const s of SECCIONES) if (s.construccion) s.pestanas = s.construccion.map((n, k) => [k ? `${s.id}-${k + 1}` : s.id, n]);

// Nombres de antes o de la paleta que llevan a una vista de ahora (como VIEWALIAS del prototipo). Los de siempre
// («preguntas», «listas», «propuestas», «buscar») ya son vistas: no hace falta nada. «personas» y «resumen»
// (WhatsApp › Personas de antes) llevan a Contratos › Directorio (0.4.5). «configuracion»,
// «sistema» y «config» los pone sistema.js (llevan a la pestaña de la parte que dice estado.conf).
const ALIAS_VISTA = { revisar: "preguntas", "por-revisar": "preguntas", personas: "directorio", resumen: "directorio", chats: "whatsapp", orquestador: "claude" };
// Vistas que no están en el menú: se abren desde la paleta o un enlace.
const VISTAS_SUELTAS = { buscar: "Buscar en todo" };
// Atajos Ctrl+1…: las secciones que funcionan (las «En construcción» no tienen). Ctrl+, es Sistema.
const SECCIONES_ATAJO = ["hoy", "correo", "whatsapp", "contratos", "claude"];
// Las vistas que hacen caso al filtro «Contrato» (las demás muestran todo y la miga lo dice).
// WhatsApp › Chats: verWhatsapp (app.js) deja solo los chats de ese contrato.
const vistasConContrato = new Set(["hoy", "correo", "contratos"]); // WhatsApp › Chats tiene el suyo (n.º 707)

const seccionDe = (vista) => SECCIONES.find((s) => s.pestanas.some(([v]) => v === vista));
const marco = { ultima: {}, recientes: [] };

// Iconos de las secciones (del prototipo), junto a los de app.js.
const ICONOS_MARCO = {
  calendario: '<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18M8 3v4M16 3v4"/>',
  documento: '<path d="M6 3h9l4 4v14H6z"/><path d="M14 3v5h5M9 12h7M9 16h7"/>',
  obra: '<path d="M4 17a8 8 0 0 1 16 0"/><path d="M2 17h20v3H2zM10 9V6h4v3"/>',
  dinero: '<rect x="2" y="6" width="20" height="12" rx="2"/><circle cx="12" cy="12" r="3"/><path d="M6 12h.01M18 12h.01"/>',
  juridico: '<path d="M12 3v18M7 21h10M5 7h14M5 7l-3 7a3 3 0 0 0 6 0zM19 7l-3 7a3 3 0 0 0 6 0z"/>',
  comunidad: '<circle cx="9" cy="8" r="3"/><circle cx="17" cy="9" r="2.5"/><path d="M3 20a6 6 0 0 1 12 0M14 20a4.5 4.5 0 0 1 7.5-3.3"/>',
  licitaciones: '<rect x="3" y="7" width="18" height="13" rx="2"/><path d="M9 7V5h6v2M3 12h18"/>',
  talento: '<circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/><path d="m15 17 2 2 4-4"/>',
  sistema: '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>',
  mas: '<path d="M12 5v14M5 12h14"/>',
  panel: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M15 4v16"/>',
};

// ------------------------------------------------------------------ armar el marco (lo llama app.js una vez)

// ------------------------------------------------------------------ ¿se ve la ventana? (0.4.2, corrige la n.º 711)
// WebView2 no pone document.hidden al minimizar BuildDesk y sigue dibujando (medido): por eso también cuenta el tamaño
// 0 × 0 que manda Tauri al minimizar. Lo usan «datos nuevos» (app.js), el Vigilante, Listas y el ayudante. Cada vez que
// cambia (minimizar, restaurar, ocultar, volver) se dispara «ventana-cambio» en document, para ponerse al día una vez.
let ventanaMinimizada = false;
const ventanaOculta = () => document.hidden || ventanaMinimizada;
function vigilarVentana() {
  const avisar = () => document.dispatchEvent(new Event("ventana-cambio"));
  window.__TAURI__?.event.listen("tauri://resize", ({ payload }) => {
    const m = !payload.width && !payload.height;
    if (m === ventanaMinimizada) return;
    ventanaMinimizada = m;
    avisar();
  });
  document.addEventListener("visibilitychange", avisar);
}

function construirMarco() {
  Object.assign(I, ICONOS_MARCO);
  vigilarVentana();
  for (const s of SECCIONES) if (s.construccion) for (const [v] of s.pestanas) vistas[v] = verEnConstruccion;
  const atajo = (s) => (SECCIONES_ATAJO.includes(s.id) ? ` (Ctrl+${SECCIONES_ATAJO.indexOf(s.id) + 1})` : s.id === "sistema" ? " (Ctrl+,)" : s.construccion ? " (en construcción)" : "");
  const boton = (s) =>
    `<button class="nav-item ${s.construccion ? "pronto" : ""}" data-seccion="${s.id}" title="${esc(s.nombre + atajo(s))}">${ico(s.icono)}<span class="nombre">${esc(s.nombre)}</span>${s.contador ? `<span class="badge ${s.fuerte ? "fuerte" : ""}" id="${s.contador}"></span>` : ""}</button>`;
  // Pedido del usuario (0.4.0 y 0.4.1, n.º 710): el menú no se desplaza. Las secciones que funcionan arriba; las siete
  // «En construcción» en un grupo plegable, plegado al abrir; el pie (estados y Sistema) siempre a la vista.
  // 0.4.5: en la edición -a el grupo «En construcción» no se ve (data-solo-completa, app.css).
  $("nav").innerHTML = `
    <div class="brand"><i>B</i><span>BuildDesk<small>Correo y WhatsApp de obra</small></span></div>
    <div class="nav-lista">${SECCIONES.filter((s) => s.id !== "sistema" && !s.construccion).map(boton).join("")}
      <details class="nav-pronto" id="nav-pronto" data-solo-completa><summary class="nav-item pronto" title="Las secciones que todavía están en construcción">${ico("mas")}<span class="nombre">En construcción</span></summary>${SECCIONES.filter((s) => s.construccion).map(boton).join("")}</details></div>
    <div class="navpie" id="pie">
      <div class="estado-linea" id="est-correo"><span class="punto"></span><span>Correo</span><span></span></div>
      <div class="estado-linea" id="est-wa"><span class="punto"></span><span>WhatsApp</span><span></span></div>
      <div class="estado-linea" id="est-envio"><span class="punto"></span><span>Envío</span><span></span></div>
      <div class="estado-linea" id="est-claude"><span class="punto"></span><span>Claude</span><span></span></div>
      ${boton(SECCIONES.find((s) => s.id === "sistema"))}
    </div>`;
  document.querySelectorAll(".nav-item[data-seccion]").forEach((b) => b.addEventListener("click", () => irSeccion(b.dataset.seccion)));
  // Las pestañas internas llevan el mismo número que su sección (por revisar, propuestas): se copia al cambiar.
  const espejo = new MutationObserver(copiarContadores);
  for (const s of SECCIONES) if (s.contador) espejo.observe($(s.contador), { childList: true, characterData: true, subtree: true });

  $("filtro-contrato").addEventListener("change", (e) => ponerContrato(e.target.value));
  $("abrir-paleta").addEventListener("click", () => abrirPaleta(""));
  $("seguir-claude").addEventListener("click", seguirOTerminal);
  $("crear-boton").addEventListener("click", (e) => {
    e.stopPropagation();
    const m = $("crear");
    const abrir = !m.classList.contains("abierto");
    m.classList.toggle("abierto", abrir);
    e.currentTarget.setAttribute("aria-expanded", abrir); // 0.4.4 hoy: se cierra con la regla común (abajo)
    if (abrir) pintarCrear();
  });
  armarPaleta();
  // 0.4.5: en la -a, ya con todas las vistas registradas, las pestañas del primer ir("hoy") sin lo que está en construcción.
  document.addEventListener("DOMContentLoaded", () => edicionA() && pintarPestanas(seccionDe(estado.vista), estado.vista));
}

// ------------------------------------------------------------------ ir a una vista

function irSeccion(id) {
  const s = SECCIONES.find((x) => x.id === id);
  if (!s) return;
  cerrarCajon();
  const ultima = marco.ultima[id];
  ir(ultima && s.pestanas.some(([v]) => v === ultima) ? ultima : s.pestanas[0][0]);
}

async function ir(vista) {
  vista = ALIAS_VISTA[vista] || vista;
  // Versión 3.6 (hallazgo 14): un nombre que no es de ninguna sección va a «Hoy» (y queda en el registro) en vez de
  // mostrar «vistas[vista] is not a function».
  if (typeof vistas[vista] !== "function") {
    console.warn(`ir(): no hay ninguna sección «${vista}»; se va a Hoy`);
    pedir("anotar_pantalla", { texto: `ir(): sección desconocida «${String(vista).slice(0, 40)}»` }).catch(() => {});
    vista = "hoy";
  }
  if (!vistaVisible(vista)) vista = "hoy"; // 0.4.5: en la -a, lo que está en construcción no existe
  cerrarPaleta();
  estado.vista = vista;
  const s = seccionDe(vista);
  if (s) marco.ultima[s.id] = vista;
  marco.recientes = [vista, ...marco.recientes.filter((v) => v !== vista)].slice(0, 6);
  document.querySelectorAll(".nav-item[data-seccion]").forEach((b) => b.classList.toggle("on", b.dataset.seccion === s?.id));
  if (s?.construccion && $("nav-pronto")) $("nav-pronto").open = true; // la sección abierta se ve en el menú
  document.querySelector(".nav-lista .nav-item.on")?.scrollIntoView({ block: "nearest" }); // ventana baja: que se vea dónde está
  $("titulo").textContent = s ? s.nombre : VISTAS_SUELTAS[vista] || "";
  ponerSeguir(s?.id === "claude");
  pintarPestanas(s, vista);
  subtitulo("");
  $("vista").scrollTop = 0;
  try {
    await cargarContratos();
    pintarFiltroContrato();
    await vistas[vista]();
  } catch (e) {
    $("vista").innerHTML = `<div class="error">${esc(e)}</div>`;
  }
  window.pintarBarra?.(); // barra.js (versión 3.7): la barra lateral de Claude sigue a la sección
  window.ayudanteSigue?.(); // ayudante.js (0.4.2): el Claude de Sistema sigue a la pestaña
}

// Lo que se está mirando, en palabras: «WhatsApp › Listas» (para el bloque de las preguntas a Claude, barra.js).
function tituloActual() {
  const s = seccionDe(estado.vista);
  if (!s) return VISTAS_SUELTAS[estado.vista] || estado.vista;
  const p = s.pestanas.find(([v]) => v === estado.vista);
  return s.pestanas.length > 1 ? `${s.nombre} › ${p[1]}` : s.nombre;
}

function pintarPestanas(s, vista) {
  const caja = $("pestanas");
  const pestanas = (s?.pestanas || []).filter(([v]) => vistaVisible(v)); // 0.4.5: la -a sin «en construcción»
  if (pestanas.length < 2) {
    caja.innerHTML = "";
    caja.hidden = true;
    return;
  }
  caja.hidden = false;
  caja.innerHTML = pestanas
    .map(([v, n, cuenta]) => `<button class="${v === vista ? "on" : ""}" data-pestana="${esc(v)}" role="tab" aria-selected="${v === vista}">${esc(n)}${cuenta ? `<span class="n" data-espejo="${cuenta}"></span>` : ""}</button>`)
    .join("");
  caja.querySelectorAll("[data-pestana]").forEach((b) => b.addEventListener("click", () => ir(b.dataset.pestana)));
  copiarContadores();
}

function copiarContadores() {
  document.querySelectorAll("[data-espejo]").forEach((e) => (e.textContent = $(e.dataset.espejo)?.textContent || ""));
}

// Para las vistas: una pestaña más en una sección (por ejemplo, Hoy › Avisos).
function agregarPestana(seccion, vista, nombre, fn, contador) {
  const s = SECCIONES.find((x) => x.id === seccion);
  vistas[vista] = fn;
  if (s && !s.pestanas.some(([v]) => v === vista)) s.pestanas.push(contador ? [vista, nombre, contador] : [vista, nombre]);
}

// Pestañas en «píldora» dentro de una vista. `opciones`: [[clave, nombre, número?]]; `alCambiar(clave)`.
function pildoras(caja, opciones, actual, alCambiar) {
  caja.innerHTML = `<div class="pildoras" role="tablist">${opciones
    .map(([k, n, cuenta]) => `<button class="${k === actual ? "on" : ""}" data-pildora="${esc(k)}" role="tab" aria-selected="${k === actual}">${esc(n)}${cuenta ? ` <span class="n">${esc(cuenta)}</span>` : ""}</button>`)
    .join("")}</div>`;
  caja.querySelectorAll("[data-pildora]").forEach((b) => b.addEventListener("click", () => alCambiar(b.dataset.pildora)));
}

// Las secciones que llegan en una versión próxima: su título, los nombres de sus pestañas y una tarjeta amable.
function verEnConstruccion() {
  const s = seccionDe(estado.vista);
  const p = s.pestanas.find(([v]) => v === estado.vista);
  $("vista").innerHTML = `<div class="card construccion">
      <span class="construccion-ico">${ico(s.icono)}</span>
      <h2>En construcción: esta sección llega en una versión próxima</h2>
      <p class="muted">Aquí va a estar <b>${esc(s.nombre)}${s.pestanas.length > 1 ? ` › ${esc(p[1])}` : ""}</b>. Mientras tanto, lo de correo y WhatsApp está en Hoy, Correo, WhatsApp y Contratos.</p>
    </div>`;
}

// ------------------------------------------------------------------ el filtro «Contrato»

const contratoFiltro = () => estado.contrato || "";

function pintarFiltroContrato() {
  const sel = $("filtro-contrato");
  if (estado.contrato && !estado.contratos.some((c) => c.codigo === estado.contrato)) estado.contrato = ""; // lo borraron
  sel.innerHTML = `<option value="">Todos los contratos</option>${estado.contratos.map((c) => `<option value="${esc(c.codigo)}" ${c.codigo === estado.contrato ? "selected" : ""}>${esc(c.codigo)} · ${esc(c.nombre)}</option>`).join("")}`;
  sel.disabled = !estado.contratos.length;
  sel.title = estado.contratos.length ? "Ver solo lo de un contrato" : "Todavía no hay contratos (se crean en Contratos)";
  pintarMiga();
}

function pintarMiga() {
  const miga = $("miga");
  const c = estado.contratos.find((x) => x.codigo === estado.contrato);
  miga.hidden = !c;
  if (!c) return (miga.innerHTML = "");
  const lado = c.lado === "obra" ? ["OBRA", "Obra"] : ["INT", "Interventoría"];
  miga.innerHTML = `<b>${esc(c.codigo)}</b> <span>${esc(c.nombre)}</span> <span class="side ${lado[0]}">${lado[1]}</span>
    ${vistasConContrato.has(estado.vista) ? "" : `<span class="faint">· ${estado.vista === "whatsapp" ? "Chats tiene su propio filtro de contrato, junto a la lista." : "Esta pestaña todavía muestra todo, de todos los contratos."}</span>`}
    <span class="grow"></span><button class="btn sm fantasma" id="miga-todos">Ver todos los contratos</button>`;
  $("miga-todos").addEventListener("click", () => ponerContrato(""));
}

function ponerContrato(codigo) {
  estado.contrato = codigo || "";
  if (vistasConContrato.has("correo")) estado.correo.contrato = estado.contrato; // el filtro de Correo sigue al de arriba
  $("filtro-contrato").value = estado.contrato;
  pintarMiga();
  document.dispatchEvent(new CustomEvent("contrato-cambio", { detail: { codigo: estado.contrato } }));
  if (vistasConContrato.has(estado.vista)) ir(estado.vista);
}

// ------------------------------------------------------------------ «Crear» y «Continuar en Claude»

// Solo lo que ya existe en BuildDesk. Las vistas pueden cambiar `hacer` (por ejemplo, un formulario propio).
const opcionesCrear = [
  {
    texto: "Contrato",
    hacer: async () => {
      await ir("contratos");
      $("k-cod")?.focus();
    },
  },
  {
    texto: "Lista para escribirle a muchos",
    hacer: async () => {
      await ir("listas");
      formularioLista(); // listas.js
    },
  },
  {
    texto: "Etiqueta",
    hacer: async () => {
      await irSistema("etiquetas"); // sistema.js
      $("e-nueva")?.focus();
    },
  },
];

function pintarCrear() {
  const m = $("crear-menu");
  m.innerHTML = `<div class="hd">Crear</div>${opcionesCrear.map((o, n) => `<button data-crear="${n}" role="menuitem"><span>${esc(o.texto)}</span></button>`).join("")}`;
  m.querySelectorAll("[data-crear]").forEach((b) =>
    b.addEventListener("click", () => {
      $("crear").classList.remove("abierto");
      Promise.resolve(opcionesCrear[b.dataset.crear].hacer()).catch(fallo);
    })
  );
}

// La sección Claude con la conversación del orquestador (el Claude principal).
// Pedido del usuario (0.4.2): dentro de la sección Claude el botón de arriba dice «Continuar en terminal» y abre la
// conversación escogida en la terminal (el mismo «Abrir en terminal» de la conversación); fuera de ella, «Continuar en Claude».
function ponerSeguir(enClaude) {
  $("seguir-que").textContent = enClaude ? "terminal" : "Claude";
  $("seguir-claude").title = enClaude
    ? "Continuar en terminal: abre esta conversación de Claude en la terminal"
    : "Continuar en Claude: abre la sección Claude con su conversación con Claude";
}

async function seguirOTerminal() {
  if (seccionDe(estado.vista)?.id !== "claude") return seguirEnClaude();
  const boton = () => $("cf-terminal") || $("cf-terminal-otra");
  if (!boton()) await seguirEnClaude(); // en otra pestaña de Claude: primero la conversación del orquestador
  boton()?.click();
}

function seguirEnClaude() {
  fija().sel = "principal"; // claude.js
  cerrarCajon();
  return ir("claude");
}

// ------------------------------------------------------------------ la paleta (Ctrl K)

const paleta = { items: [], sel: 0 };
// Minúsculas y sin tildes («Muñoz» = «Munoz»): la única forma en la pantalla (la de Rust es nucleo::texto::plano).
const sinAcentos = (t) => String(t || "").normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();

function armarPaleta() {
  document.body.insertAdjacentHTML(
    "beforeend",
    `<div class="palov" id="palov"></div>
     <div class="pal" id="pal" role="dialog" aria-label="Ir a, buscar o preguntarle a Claude">
       <input id="palq" placeholder="Escriba una sección, un contrato, algo que buscar o una pregunta para Claude" autocomplete="off" spellcheck="false">
       <div class="res" id="palres" role="listbox"></div>
       <div class="pal-pie small faint">↑ ↓ para escoger · Enter · Esc para cerrar · empiece con «?» para preguntarle directo a Claude</div>
     </div>`
  );
  const q = $("palq");
  q.addEventListener("input", () => {
    paleta.sel = 0;
    pintarPaleta();
  });
  q.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      paleta.sel = Math.max(0, Math.min(paleta.items.length - 1, paleta.sel + (e.key === "ArrowDown" ? 1 : -1)));
      pintarPaleta();
    } else if (e.key === "Enter") {
      e.preventDefault();
      paleta.items[paleta.sel]?.hacer();
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      cerrarPaleta();
    }
  });
  $("palov").addEventListener("click", cerrarPaleta);
}

function abrirPaleta(texto = "") {
  $("crear").classList.remove("abierto");
  $("pal").classList.add("on");
  $("palov").classList.add("on");
  const q = $("palq");
  q.value = texto;
  paleta.sel = 0;
  pintarPaleta();
  q.focus();
}
function cerrarPaleta() {
  $("pal")?.classList.remove("on");
  $("palov")?.classList.remove("on");
}
const paletaAbierta = () => !!$("pal")?.classList.contains("on");

// Todo lo que se puede abrir: cada sección y cada pestaña, y cada parte de Sistema (la configuración). `nombres`: los
// de la sección y la pestaña (para saber si lo escrito es el comienzo de uno). `pronto`: está en construcción, sea la
// sección entera o una pestaña suelta (agregarPestana con verEnConstruccion, n.º 660).
function destinos() {
  const lista = [];
  for (const s of SECCIONES) {
    const enObra = (v) => !!s.construccion || vistas[v] === verEnConstruccion;
    const marca = (v) => (enObra(v) ? " (en construcción)" : "");
    if (s.pestanas.length === 1) lista.push({ texto: s.nombre + marca(s.pestanas[0][0]), vista: s.pestanas[0][0], nombres: [s.nombre], pronto: enObra(s.pestanas[0][0]) });
    else s.pestanas.forEach(([v, n], k) => lista.push({ texto: `${s.nombre} › ${n}${marca(v)}`, vista: v, clave: k ? "" : s.nombre, nombres: k ? [n] : [s.nombre, n], pronto: enObra(v) }));
  }
  // Las partes de Sistema (sistema.js) que no tienen ya una pestaña con el mismo nombre.
  for (const [k, n] of secciones) if (!lista.some((d) => d.texto === `Sistema › ${n}`)) lista.push({ texto: `Sistema › ${n}`, vista: "configuracion", conf: k, nombres: [n] });
  lista.push({ texto: "Buscar en todo", vista: "buscar", nombres: ["Buscar"] });
  return lista.filter((d) => d.conf || vistaVisible(d.vista)); // 0.4.5: la -a no ofrece nada en construcción
}

function pintarPaleta() {
  const bruto = $("palq").value;
  const soloClaude = bruto.trimStart().startsWith("?");
  const texto = bruto.trim().replace(/^\?\s*/, "");
  const q = sinAcentos(texto);
  const ir_ = (d) => () => {
    if (d.conf) estado.conf = d.conf;
    cerrarCajon();
    ir(d.vista);
  };
  const items = [];
  if (!soloClaude) {
    if (!q) {
      for (const v of marco.recientes.filter((v) => v !== estado.vista).slice(0, 5)) {
        const d = destinos().find((x) => x.vista === v && !x.conf);
        if (d) items.push({ grupo: "Recientes", texto: d.texto, hacer: ir_(d) });
      }
    } else {
      // N.º 659: Enter busca, salvo que lo escrito sea el comienzo del nombre de una sección o pestaña que funciona
      // («hoy», «corr»…); «acta», «obra» o «póliza» buscan. Lo que está en construcción siempre va después de Buscar.
      const hallados = destinos().filter((d) => sinAcentos(d.texto).includes(q) || sinAcentos(d.clave).includes(q));
      const sirven = hallados.filter((d) => !d.pronto).slice(0, 7);
      const pronto = hallados.filter((d) => d.pronto).slice(0, 4);
      const vaPrimero = sirven.some((d) => d.nombres.some((n) => sinAcentos(n).startsWith(q)));
      const irA = () => sirven.forEach((d) => items.push({ grupo: "Ir a", texto: d.texto, hacer: ir_(d) }));
      const buscar = () =>
        items.push({
          grupo: "Buscar",
          texto: `Buscar «${texto}» en todos los correos y chats`,
          hacer: () => {
            estado.buscar = { texto, quien: "", limite: 200 };
            cerrarCajon();
            ir("buscar");
          },
        });
      if (vaPrimero) irA();
      buscar();
      if (!vaPrimero) irA();
      estado.contratos
        .filter((c) => sinAcentos(`${c.codigo} ${c.nombre}`).includes(q))
        .slice(0, 4)
        .forEach((c) => items.push({ grupo: "Contratos", texto: `Ver solo ${c.codigo} · ${c.nombre}`, hacer: () => (cerrarPaleta(), ponerContrato(c.codigo)) }));
      pronto.forEach((d) => items.push({ grupo: "En construcción", texto: d.texto, hacer: ir_(d) }));
    }
    accionesPaleta()
      .filter((a) => !q || sinAcentos(a.texto).includes(q))
      .slice(0, q ? 4 : 6)
      .forEach((a) => items.push({ grupo: "Hacer", texto: a.texto, tecla: a.tecla, hacer: () => (cerrarPaleta(), a.hacer()) }));
  }
  if (texto) items.push({ grupo: "Preguntarle a Claude", texto: `Preguntarle a Claude: «${texto}»`, tecla: soloClaude ? "Enter" : "", claude: true, hacer: () => preguntarDesdePaleta(texto) });
  paleta.items = items;
  paleta.sel = Math.min(paleta.sel, Math.max(0, items.length - 1));
  let grupo = "";
  $("palres").innerHTML =
    items
      .map((it, n) => {
        const cab = it.grupo !== grupo ? `<div class="grp">${esc(it.grupo)}</div>` : "";
        grupo = it.grupo;
        return `${cab}<div class="it ${n === paleta.sel ? "on" : ""}" data-i="${n}" role="option" aria-selected="${n === paleta.sel}"><span>${it.claude ? `<span class="spark">✳</span> ` : ""}${esc(it.texto)}</span>${it.tecla ? `<kbd>${esc(it.tecla)}</kbd>` : ""}</div>`;
      })
      .join("") || `<div class="empty">Escriba para buscar. Empiece con «?» para preguntarle directo a Claude.</div>`;
  $("palres").querySelectorAll(".it").forEach((e) => e.addEventListener("click", () => paleta.items[e.dataset.i].hacer()));
  $("palres").querySelector(".it.on")?.scrollIntoView({ block: "nearest" });
}

function accionesPaleta() {
  return [
    { texto: "Continuar en Claude (su conversación con Claude)", hacer: seguirEnClaude },
    { texto: "Traer lo nuevo (correo y WhatsApp)", hacer: () => $("actualizar").click() },
    { texto: "Abrir o cerrar la barra de Claude", tecla: "Ctrl J", hacer: () => window.alternarBarra?.() },
    ...opcionesCrear.map((o) => ({ texto: `Crear: ${o.texto.toLowerCase()}`, hacer: () => Promise.resolve(o.hacer()).catch(fallo) })),
    { texto: "Atajos de teclado", tecla: "?", hacer: verAtajos },
    // 0.4.5 conexión: que se encuentren buscando «importar», «celular» o «historial» (conexiones.js).
    { texto: "Traer historial del celular (importar WhatsApp de Android, por cable o carpeta)", hacer: () => abrirCable() },
    { texto: "Importar un chat exportado de WhatsApp (.zip o .txt)", hacer: () => importarElegir() },
  ];
}

// «Preguntarle a Claude»: va al orquestador por la misma cola que la sección Claude y la barra (preguntas.js); se ve
// la respuesta en la sección Claude.
async function preguntarDesdePaleta(texto) {
  cerrarPaleta();
  const pantalla = { seccion: estado.vista, titulo: tituloActual(), correo_id: estado.vista === "correo" ? estado.correo.sel || null : null };
  await seguirEnClaude();
  const f = fija();
  if (!f.seccion?.prendido) return aviso("Claude todavía no puede leer: préndalo en Sistema › Claude.", true);
  const charla = (f.charlas.principal ||= { mensajes: [], pensando: false });
  aLaCola(charla, texto, (t, ultima) => preguntarFijaUna("principal", charla, t, ultima, pantalla)); // claude.js
  repintarFija();
}

// Lo que falta para un plazo, con el color del prototipo; el mismo texto en Hoy, Correo y la ficha del contrato
// (n.º 658). `habiles`: los días hábiles que contó Rust (con festivos); `vence`: la fecha del plazo. Un plazo que cae
// en sábado, domingo o festivo tiene 0 días hábiles sin ser «hoy». Sin días hábiles, los de calendario.
function restanPlazo(habiles, vence) {
  const dia = String(vence || "").slice(0, 10);
  const dias = dia ? diasHasta(dia) : null;
  const titulo = dia ? ` title="Plazo: ${esc(diaLargo(dia))}${habiles == null ? "" : " (días hábiles)"}"` : "";
  const n = habiles;
  if (n == null) return dia ? `<span class="st ${dias <= 0 ? "bad" : "warn"}"${titulo}>${esc(textoPlazo(dias))}</span>` : `<span class="faint">—</span>`;
  if (n < 0) return `<span class="st bad"${titulo}>vencido (${-n} d háb.)</span>`;
  if (n === 0) return `<span class="st bad"${titulo}>${dias > 0 ? "0 d hábiles" : "hoy"}</span>`;
  return `<span class="st ${n <= 3 ? "bad" : n <= 10 ? "warn" : "ok"}"${titulo}>${n} ${n === 1 ? "d hábil" : "d hábiles"}</span>`;
}

// La pastilla del lado de un contrato (Obra o Interventoría). `ladoContrato`: por el código, si el contrato existe
// (Hoy y Correo); `pastillaLado`: con el lado ya sabido (Contratos). Una sola pastilla para todos (n.º 658).
const pastillaLado = (lado) => (lado === "obra" ? `<span class="side OBRA">Obra</span>` : `<span class="side INT">Interventoría</span>`);
function ladoContrato(codigo) {
  const c = (estado.contratos || []).find((k) => k.codigo === codigo);
  return c ? pastillaLado(c.lado) : "";
}

// 0.4.2 (márgenes): un texto cortado con «…» (o a dos líneas) muestra el texto completo al pasar el ratón, en toda la
// pantalla, sin que cada vista tenga que ponerle `title`. Se pone solo si de verdad está cortado y no tiene uno propio.
document.addEventListener("mouseover", (e) => {
  for (let el = e.target, n = 0; el instanceof HTMLElement && n < 4; el = el.parentElement, n++) {
    if (el.hasAttribute("title")) return;
    const s = getComputedStyle(el);
    const cortado = (s.textOverflow === "ellipsis" && el.scrollWidth > el.clientWidth + 1) || (s.webkitLineClamp !== "none" && el.scrollHeight > el.clientHeight + 1);
    if (cortado) {
      el.title = el.innerText.replace(/\s+/g, " ").trim();
      return;
    }
  }
});

// ------------------------------------------------------------------ 0.4.4 hoy: los menús desplegables

// Pedido del usuario: «Cuando de click fuera de la ventana de filtros me cierre ese menu de filtros». Una sola regla
// para todos los menús desplegables de la pantalla: el botón que abre uno lleva `data-desplegable`, `aria-controls`
// (el id de lo que abre) y `aria-expanded="true"` mientras está abierto; un clic fuera del botón y de lo que abre, o
// Esc, lo vuelve a tocar, y se cierra como siempre. Si lo que abre ya no se ve (se cerró por otro lado), solo se pone
// al día `aria-expanded`. El menú del clic derecho (menu.js) ya se cierra así por su cuenta.
function cerrarDesplegables(tocado) {
  let cerro = false;
  for (const b of document.querySelectorAll('[data-desplegable][aria-expanded="true"]')) {
    const caja = document.getElementById(b.getAttribute("aria-controls"));
    if (!caja || !caja.getClientRects().length) {
      b.setAttribute("aria-expanded", "false");
      continue;
    }
    if (tocado && (b.contains(tocado) || caja.contains(tocado))) continue;
    b.click();
    cerro = true;
  }
  return cerro;
}
document.addEventListener("pointerdown", (e) => cerrarDesplegables(e.target), true);
document.addEventListener(
  "keydown",
  (e) => {
    if (e.key === "Escape" && cerrarDesplegables(null)) {
      e.preventDefault();
      e.stopImmediatePropagation(); // Esc cierra el menú, no también el panel de atrás
    }
  },
  true
);
