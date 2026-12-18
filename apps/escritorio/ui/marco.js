// Versión 0.4.0: el marco de la pantalla, con el diseño del prototipo del usuario (solo el diseño, nunca sus datos).
// - El menú lateral por secciones, cada una con sus pestañas internas (subrayadas, arriba de la vista).
// - La barra de arriba: el filtro «Contrato», el buscador que abre la paleta (Ctrl K), «Crear» y «Continuar en Claude».
// - La paleta: ir a una sección o pestaña, buscar en correos y chats, hacer algo o preguntarle a Claude (orquestador).
// - El Claude de la esquina de abajo a la izquierda: un saludo y un mensaje armado con datos de BuildDesk (nunca llama
//   a Claude ni gasta nada), con botones cuando es una pregunta.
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

// Las secciones del menú, en orden. `pestanas`: [vista, nombre, id del contador]. `construccion`: solo los nombres de
// sus pestañas (llegan en una versión próxima). `contador`: el número de la sección en el menú.
const SECCIONES = [
  { id: "hoy", nombre: "Hoy", icono: "calendario", pestanas: [["hoy", "Pendientes"], ["preguntas", "Por revisar", "b-preguntas"]], contador: "b-preguntas" },
  { id: "correo", nombre: "Correo", icono: "correo", pestanas: [["correo", "Bandeja"]], contador: "b-correo", fuerte: true },
  { id: "whatsapp", nombre: "WhatsApp", icono: "whatsapp", pestanas: [["whatsapp", "Chats"], ["listas", "Listas"], ["resumen", "Personas"]] },
  { id: "contratos", nombre: "Contratos", icono: "documento", pestanas: [["contratos", "Registro"]] },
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
// («preguntas», «listas», «resumen», «propuestas», «buscar») ya son vistas: no hace falta nada. «configuracion»,
// «sistema» y «config» los pone sistema.js (llevan a la pestaña de la parte que dice estado.conf).
const ALIAS_VISTA = { revisar: "preguntas", "por-revisar": "preguntas", personas: "resumen", chats: "whatsapp", orquestador: "claude" };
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

function construirMarco() {
  Object.assign(I, ICONOS_MARCO);
  for (const s of SECCIONES) if (s.construccion) for (const [v] of s.pestanas) vistas[v] = verEnConstruccion;
  const atajo = (s) => (SECCIONES_ATAJO.includes(s.id) ? ` (Ctrl+${SECCIONES_ATAJO.indexOf(s.id) + 1})` : s.id === "sistema" ? " (Ctrl+,)" : s.construccion ? " (en construcción)" : "");
  const boton = (s) =>
    `<button class="nav-item ${s.construccion ? "pronto" : ""}" data-seccion="${s.id}" title="${esc(s.nombre + atajo(s))}">${ico(s.icono)}<span class="nombre">${esc(s.nombre)}</span>${s.contador ? `<span class="badge ${s.fuerte ? "fuerte" : ""}" id="${s.contador}"></span>` : ""}</button>`;
  // Pedido del usuario (0.4.0): el menú no se desplaza. Solo la lista de secciones, en medio, se desplaza si la
  // ventana es muy baja; el pie (estados y Sistema) y el Claude de la esquina quedan siempre a la vista abajo.
  $("nav").innerHTML = `
    <div class="brand"><i>B</i><span>BuildDesk<small>Correo y WhatsApp de obra</small></span></div>
    <div class="nav-lista">${SECCIONES.filter((s) => s.id !== "sistema").map(boton).join("")}</div>
    <div class="navpie" id="pie">
      <div class="estado-linea" id="est-correo"><span class="punto"></span><span>Correo</span><span></span></div>
      <div class="estado-linea" id="est-wa"><span class="punto"></span><span>WhatsApp</span><span></span></div>
      <div class="estado-linea" id="est-envio"><span class="punto"></span><span>Envío</span><span></span></div>
      ${boton(SECCIONES.find((s) => s.id === "sistema"))}
    </div>
    <div class="esquina" id="esquina" title="Preguntar a Claude (Ctrl K)">
      <div class="esq-arriba">${estrella()}<div class="esq-saludo" id="esq-saludo">${esc(saludoHora())}</div></div>
      <div class="esq-dice" id="esq-dice" aria-live="polite"></div>
      <div class="esq-botones" id="esq-botones"></div>
      <button class="esq-preguntar" id="esq-preguntar">Preguntar a Claude · Ctrl K<span class="esq-cuenta" id="esq-cuenta"></span></button>
    </div>`;
  document.querySelectorAll(".nav-item[data-seccion]").forEach((b) => b.addEventListener("click", () => irSeccion(b.dataset.seccion)));
  $("esquina").addEventListener("click", (e) => !e.target.closest("button") && abrirPaleta(""));
  $("esq-preguntar").addEventListener("click", () => abrirPaleta(""));
  // Las pestañas internas llevan el mismo número que su sección (por revisar, propuestas): se copia al cambiar.
  const espejo = new MutationObserver((cambios) => {
    copiarContadores();
    // N.º 657: solo si el número cambió (cada vuelta de los contadores lo vuelve a escribir igual).
    const preguntas = $("b-preguntas").textContent;
    if (preguntas !== esquina.preguntas) {
      esquina.preguntas = preguntas;
      programarEsquina(true);
    }
  });
  for (const s of SECCIONES) if (s.contador) espejo.observe($(s.contador), { childList: true, characterData: true, subtree: true });

  $("filtro-contrato").addEventListener("change", (e) => ponerContrato(e.target.value));
  $("abrir-paleta").addEventListener("click", () => abrirPaleta(""));
  $("seguir-claude").addEventListener("click", seguirEnClaude);
  $("crear-boton").addEventListener("click", (e) => {
    e.stopPropagation();
    const m = $("crear");
    const abrir = !m.classList.contains("abierto");
    m.classList.toggle("abierto", abrir);
    if (abrir) pintarCrear();
  });
  document.addEventListener("click", (e) => !e.target.closest("#crear") && $("crear").classList.remove("abierto"));
  armarPaleta();
}

// Del prototipo: la estrella propia (12 rayos de largo distinto, puntas redondeadas; no es el logo de Anthropic), en
// capas que giran. Con «reducir movimiento» de Windows se queda quieta (app.css).
function rayos(color) {
  let p = "";
  for (let i = 0; i < 12; i++) {
    const a = i * 30 + (i % 2 ? 8 : 0);
    const largo = i % 3 === 0 ? 44 : i % 3 === 1 ? 36 : 40;
    const ancho = i % 2 ? 7 : 8.5;
    p += `<rect x="${50 - ancho / 2}" y="${50 - largo}" width="${ancho}" height="${largo}" rx="${ancho / 2}" fill="${color}" transform="rotate(${a} 50 50)"/>`;
  }
  return `<svg viewBox="0 0 100 100" aria-hidden="true">${p}<circle cx="50" cy="50" r="7" fill="${color}"/></svg>`;
}
function estrella(capas = 7) {
  const tonos = ["#B85A35", "#C4693D", "#CC7450", "#D47F5C", "#DA8A68", "#E09774", "#E6A383"];
  const capa = (i) => `<div class="lay" style="transform:translateZ(${((i - (capas - 1) / 2) * 2.2).toFixed(1)}px)">${rayos(tonos[Math.round((i * (tonos.length - 1)) / Math.max(1, capas - 1))])}</div>`;
  return `<div class="orb"><div class="glow"></div><div class="spin">${Array.from({ length: capas }, (_, i) => capa(i)).join("")}</div></div>`;
}

// Sin nombre de persona (regla del usuario): solo la hora.
function saludoHora() {
  const h = new Date().getHours();
  return h < 5 || h >= 19 ? "Buenas noches" : h < 12 ? "Buenos días" : "Buenas tardes";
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
  cerrarPaleta();
  estado.vista = vista;
  const s = seccionDe(vista);
  if (s) marco.ultima[s.id] = vista;
  marco.recientes = [vista, ...marco.recientes.filter((v) => v !== vista)].slice(0, 6);
  document.querySelectorAll(".nav-item[data-seccion]").forEach((b) => b.classList.toggle("on", b.dataset.seccion === s?.id));
  document.querySelector(".nav-lista .nav-item.on")?.scrollIntoView({ block: "nearest" }); // ventana baja: que se vea dónde está
  $("titulo").textContent = s ? s.nombre : VISTAS_SUELTAS[vista] || "";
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
  if (!s || s.pestanas.length < 2) {
    caja.innerHTML = "";
    caja.hidden = true;
    return;
  }
  caja.hidden = false;
  caja.innerHTML = s.pestanas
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
function seguirEnClaude() {
  fija().sel = "principal"; // claude.js
  cerrarCajon();
  return ir("claude");
}

// ------------------------------------------------------------------ la paleta (Ctrl K)

const paleta = { items: [], sel: 0 };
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
  return lista;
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
    { texto: "Continuar en Claude (la conversación del orquestador)", hacer: seguirEnClaude },
    { texto: "Traer lo nuevo (correo y WhatsApp)", hacer: () => $("actualizar").click() },
    { texto: "Abrir o cerrar la barra de Claude", tecla: "Ctrl J", hacer: () => window.alternarBarra?.() },
    ...opcionesCrear.map((o) => ({ texto: `Crear: ${o.texto.toLowerCase()}`, hacer: () => Promise.resolve(o.hacer()).catch(fallo) })),
    { texto: "Atajos de teclado", tecla: "?", hacer: verAtajos },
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

// ------------------------------------------------------------------ el Claude de la esquina

// El mensaje sale de datos de BuildDesk y nunca llama a Claude. Lo primero que haya, en este orden: tarjetas de acción
// que esperan su «Sí», correos de «Por revisar» (¿de qué contrato es?), mensajes «¿Salió?» de la cola de envío, y si
// no hay nada, lo de hoy. Se pone al día con lo mismo que los contadores (pintarEstado en app.js), sin reloj propio.
const esquina = { texto: "", botones: [], reloj: null, escribiendo: false, corriendo: false, otra: false, espera: null, cuando: 0, ultima: 0, preguntas: null };
const sinMovimiento = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

// N.º 657: los contadores llaman esto en cada vuelta (cada 2 o 3 segundos con un grupo activo) y en cada sección. La
// esquina se pone al día a lo sumo una vez cada 30 segundos; `ya`: enseguida (un clic en la esquina, algo contestado,
// el número de Por revisar cambió). Si ya hay una puesta al día más pronto, se deja esa.
const ESQUINA_CADA = 30000;
function programarEsquina(ya) {
  const ahora = Date.now();
  const cuando = ahora + (ya ? 300 : Math.max(300, esquina.ultima + ESQUINA_CADA - ahora));
  if (esquina.espera && esquina.cuando <= cuando) return;
  clearTimeout(esquina.espera);
  esquina.cuando = cuando;
  esquina.espera = setTimeout(() => {
    esquina.espera = null;
    pintarEsquina();
  }, cuando - ahora);
}

async function pintarEsquina() {
  if (esquina.corriendo) return void (esquina.otra = true);
  esquina.corriendo = true;
  esquina.ultima = Date.now();
  try {
    do {
      esquina.otra = false;
      const m = await mensajeEsquina();
      if (!$("esquina")) return;
      $("esq-saludo").textContent = saludoHora();
      $("esq-cuenta").textContent = m.cuenta || "";
      $("esq-cuenta").title = m.cuenta ? `${m.cuenta} cosa(s) esperan su respuesta` : "";
      escribirEsquina(m.texto, m.botones || []);
    } while (esquina.otra);
  } catch (e) {
    console.warn("esquina:", e);
  } finally {
    esquina.corriendo = false;
  }
}

async function mensajeEsquina() {
  const acciones = await pedir("acciones_pendientes").catch(() => []);
  // N.º 657: de Por revisar basta el primero; el número es el de la sección (lo trae `inicio`).
  const sinClasificar = estado.inicio?.preguntas ? await pedir("clasificar_por_correo", { limite: 1 }).catch(() => []) : [];
  const cola = await pedir("cola_vista").catch(() => null);
  const dudosos = cola?.dudosos || [];
  const cuenta = acciones.length + (estado.inicio?.preguntas || 0) + dudosos.length;
  if (acciones.length) {
    const n = acciones.length;
    return {
      cuenta,
      texto: `Espero su permiso para ${n === 1 ? "un cambio" : `${n} cambios`} en BuildDesk. Nada se hace sin su «Sí».`,
      botones: [{ texto: n === 1 ? "Ver la tarjeta" : "Ver las tarjetas", hacer: verTarjetas }],
    };
  }
  if (sinClasificar.length) {
    const c = sinClasificar[0];
    const quien = c.nombre || c.remitente || "alguien";
    const sugeridos = c.propuestas.filter((p) => p.tipo === "contrato" && estado.contratos.some((k) => k.codigo === p.valor)).map((p) => p.valor);
    const opciones = sugeridos.length ? [...new Set(sugeridos)] : estado.contratos.length <= 3 ? estado.contratos.map((k) => k.codigo) : [];
    const contestar = (codigo) => async () => {
      try {
        await pedir("clasificar_contrato", { id: c.id, codigo, aprender: false }); // lo mismo que Por revisar
        aviso(codigo ? `Listo: ese correo quedó en ${codigo}.` : "Listo: ese correo queda sin contrato.");
      } catch (e) {
        return fallo(e); // n.º 661: los botones vuelven igual (pintarBotonesEsquina pone la esquina al día)
      }
      if (estado.vista === "preguntas") verPreguntas();
      alDia();
    };
    return {
      cuenta,
      texto: `Llegó un correo de ${quien}: «${c.asunto || "sin asunto"}». ¿De qué contrato es?${sugeridos.length ? " Le sugiero:" : ""}`,
      botones: [
        ...opciones.slice(0, 3).map((k) => ({ texto: k, titulo: `Poner ${k} a este correo`, hacer: contestar(k) })),
        { texto: "Ninguno", titulo: "No es de un contrato", hacer: contestar(null) },
        { texto: opciones.length ? "Otro…" : "Escoger…", titulo: "Abrir Hoy › Por revisar", hacer: () => ir("preguntas") },
      ],
    };
  }
  if (dudosos.length) {
    const l = dudosos[0];
    const responder = (comando, listo) => async () => {
      try {
        await pedir(comando, { id: l.id }); // lo mismo que Sistema › Envío
        aviso(listo);
      } catch (e) {
        fallo(e);
      }
      alDia();
    };
    return {
      cuenta,
      texto: `¿Salió el mensaje para ${l.nombre || "sin nombre"} (lista «${l.lista}»)? BuildDesk se cerró mientras salía. Mírelo en el chat o en Enviados.`,
      botones: [
        { texto: "Sí salió", hacer: responder("cola_marcar_enviado", "Listo: quedó como enviado.") },
        { texto: "No salió", titulo: "Vuelve a la cola y sale otra vez en su turno", hacer: responder("cola_volver", "Volvió a la cola (al final).") },
      ],
    };
  }
  // Lo mismo que cuenta Hoy en «Todo» (hoy.js, filasHoy), de todos los contratos: urgente es lo vencido, lo de hoy o P1.
  // N.º 657: si Hoy los trajo hace menos de 30 segundos (por ejemplo, el usuario está en Hoy), se usan esos.
  const d = estado.hoyDatos && Date.now() - estado.hoyDatos.cuando < ESQUINA_CADA ? estado.hoyDatos : null;
  const [h, propuestas, deClaude] = d
    ? [d.h, d.propuestas, d.deClaude]
    : await Promise.all([pedir("hoy_tabla").catch(() => null), pedir("propuestas").catch(() => []), pedir("claude_pendientes").catch(() => [])]);
  if (!h) return { cuenta, texto: "" };
  const filas = filasHoy(h, propuestas, deClaude);
  const n = filas.length;
  const urgentes = filas.filter((r) => (r.habiles != null && r.habiles <= 0) || r.prio === "P1").length;
  if (!n) return { cuenta, texto: "Nada pendiente para hoy. Si necesita algo, pregúnteme con Ctrl K." };
  return {
    cuenta,
    texto: `Hay ${n === 1 ? "una cosa" : `${n} cosas`} para hoy${urgentes ? `, ${urgentes === 1 ? "una urgente" : `${urgentes} urgentes`}` : ""}. ¿Empezamos por ahí?`,
    botones: estado.vista === "hoy" ? [] : [{ texto: "Ver Hoy", hacer: () => ir("hoy") }],
  };
}

async function verTarjetas() {
  await seguirEnClaude();
  $("cf-acciones")?.scrollIntoView({ block: "end" });
}

// El texto «se escribe» una sola vez, cuando cambia; si es el mismo, se queda quieto. Es texto (textContent): los
// nombres y asuntos los escribió otra persona.
function escribirEsquina(texto, botones) {
  esquina.botones = botones;
  const dice = $("esq-dice");
  if (texto === esquina.texto) {
    if (!esquina.escribiendo) pintarBotonesEsquina();
    return;
  }
  esquina.texto = texto;
  clearTimeout(esquina.reloj);
  $("esq-botones").innerHTML = "";
  if (sinMovimiento() || !texto) {
    esquina.escribiendo = false;
    dice.textContent = texto;
    return pintarBotonesEsquina();
  }
  esquina.escribiendo = true;
  let i = 0;
  const paso = () => {
    i += 2;
    if (i >= texto.length) {
      esquina.escribiendo = false;
      dice.textContent = texto;
      return pintarBotonesEsquina();
    }
    dice.textContent = texto.slice(0, i);
    dice.insertAdjacentHTML("beforeend", '<span class="cur"></span>');
    esquina.reloj = setTimeout(paso, 22);
  };
  paso();
}

function pintarBotonesEsquina() {
  const caja = $("esq-botones");
  caja.innerHTML = esquina.botones.map((b, n) => `<button data-esq="${n}" title="${esc(b.titulo || b.texto)}">${esc(b.texto)}</button>`).join("");
  caja.querySelectorAll("[data-esq]").forEach((b) =>
    b.addEventListener("click", (e) => {
      e.stopPropagation();
      caja.querySelectorAll("button").forEach((x) => (x.disabled = true));
      // N.º 661: salga bien o mal, la esquina se pone al día enseguida (y sus botones vuelven a servir).
      Promise.resolve()
        .then(() => esquina.botones[b.dataset.esq]?.hacer())
        .catch(fallo)
        .finally(() => programarEsquina(true));
    })
  );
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
