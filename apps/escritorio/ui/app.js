// Pantalla de BuildDesk. Todo lo pide a la app (Rust) con `pedir`; aquí no se guarda nada.
"use strict";

const tauri = window.__TAURI__;
const $ = (id) => document.getElementById(id);

// Cada pedido a la app; si tarda, se ve una rayita arriba (así se sabe que está trabajando, no pegado).
let enCurso = 0;
async function pedir(comando, datos) {
  enCurso++;
  const reloj = setTimeout(() => enCurso && $("carga").classList.add("on"), 250);
  try {
    return await tauri.core.invoke(comando, datos);
  } finally {
    clearTimeout(reloj);
    if (--enCurso === 0) $("carga").classList.remove("on");
  }
}

const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

function aviso(texto, mal) {
  const t = $("aviso");
  t.textContent = String(texto ?? "");
  t.classList.toggle("mal", !!mal);
  t.classList.add("on");
  clearTimeout(aviso.reloj);
  aviso.reloj = setTimeout(() => t.classList.remove("on"), mal ? 8000 : 4500);
}
// Un error se ve en rojo y más tiempo. Lo que falle sin que nadie lo atrape también se avisa (no queda mudo).
const fallo = (e) => aviso(e?.message || e, true);
window.addEventListener("unhandledrejection", (e) => fallo(e.reason));
// «ResizeObserver loop…» es un aviso del navegador, no un error: no se muestra (al juntar la 3.7).
window.addEventListener("error", (e) => /ResizeObserver loop/.test(e.message || "") || fallo(e.message));

// Iconos de línea, dibujados aquí (sin librerías).
const I = {
  hoy: '<path d="M4 13h4l2 3h4l2-3h4"/><path d="M5.5 5h13L21 13v6H3v-6z"/>',
  correo: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m3 7 9 6 9-6"/>',
  whatsapp: '<path d="M21 11.5a8.5 8.5 0 0 1-12.4 7.6L3 20.5l1.4-5.3A8.5 8.5 0 1 1 21 11.5z"/>',
  buscar: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>',
  personas: '<circle cx="9" cy="8" r="3.5"/><path d="M2.5 20a6.5 6.5 0 0 1 13 0"/><path d="M16 4.6a3.5 3.5 0 0 1 0 6.8M18 14.3a6.5 6.5 0 0 1 3.5 5.7"/>',
  contratos: '<rect x="3" y="7" width="18" height="13" rx="2"/><path d="M8 7V5a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2M3 13h18"/>',
  preguntas: '<circle cx="12" cy="12" r="9"/><path d="M9.5 9a2.5 2.5 0 1 1 3.5 2.3c-.6.3-1 .9-1 1.6v.6M12 17h.01"/>',
  claude: '<path d="M4 5h16v11H9l-5 4z"/><path d="M12 7.5l.9 2.1 2.1.9-2.1.9-.9 2.1-.9-2.1-2.1-.9 2.1-.9z"/>',
  propuestas: '<path d="M12 3l1.8 4.7 4.7 1.8-4.7 1.8L12 16l-1.8-4.7-4.7-1.8 4.7-1.8z"/><path d="M19 15l.8 2.2 2.2.8-2.2.8L19 21l-.8-2.2-2.2-.8 2.2-.8z"/>',
  configuracion: '<path d="M4 6h9M17 6h3M4 12h3M11 12h9M4 18h11M19 18h1"/><circle cx="15" cy="6" r="2"/><circle cx="9" cy="12" r="2"/><circle cx="17" cy="18" r="2"/>',
  hecho: '<path d="m5 12.5 4.5 4.5L19 7"/>',
  responder: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 6 6v4"/>',
  afuera: '<path d="M14 4h6v6M20 4l-9 9"/><path d="M19 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1h5"/>',
  archivo: '<path d="M14 3H6a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V8z"/><path d="M14 3v5h5"/>',
  reloj: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
  alerta: '<path d="M12 3.5 2.5 20h19z"/><path d="M12 10v4M12 17h.01"/>',
  campana: '<path d="M6 16v-5a6 6 0 0 1 12 0v5l2 2H4z"/><path d="M10 21h4"/>',
  clip: '<path d="M21 11.5 12.5 20a5 5 0 0 1-7-7L14 4.5a3.3 3.3 0 0 1 4.7 4.7L10 18a1.7 1.7 0 0 1-2.4-2.4L15.5 8"/>',
  cuentas: '<rect x="3" y="4" width="18" height="7" rx="1.5"/><rect x="3" y="13" width="18" height="7" rx="1.5"/><path d="M7 7.5h.01M7 16.5h.01"/>',
  disco: '<ellipse cx="12" cy="6" rx="8" ry="3"/><path d="M4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3"/>',
  exportar: '<path d="M12 15V3M7 8l5-5 5 5"/><path d="M4 15v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4"/>',
  enviar: '<path d="M22 2 11 13M22 2l-7 20-4-9-9-4z"/>',
  etiqueta: '<path d="M3 12V4a1 1 0 0 1 1-1h8l9 9-9 9z"/><circle cx="7.5" cy="7.5" r="1.5"/>',
  reglas: '<path d="M10 6h10M10 12h10M10 18h10"/><path d="m3 6 1.5 1.5L7 5M3 12l1.5 1.5L7 11M3 18l1.5 1.5L7 17"/>',
  escribir: '<path d="M4 20h4L19 9l-4-4L4 16z"/><path d="m13.5 6.5 4 4"/>',
  vacio: '<path d="M4 13h4l2 3h4l2-3h4"/><path d="M5.5 5h13L21 13v6H3v-6z"/>',
};
const ico = (n) => `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${I[n] || ""}</svg>`;
const vacio = (icono, titulo, texto = "") => `<div class="empty">${ico(icono)}<b>${esc(titulo)}</b>${texto ? `<span>${texto}</span>` : ""}</div>`;

// Un círculo con las iniciales, del mismo color siempre para la misma persona.
const tonos = ["#1565C0", "#0E7490", "#6D28D9", "#B45309", "#047857", "#BE185D", "#4338CA", "#0F766E", "#9A3412"];
// `jid`: el de un chat de WhatsApp, para ponerle su foto si tiene (versión 3.3, cada_chat.js).
function avatar(nombre, chico, jid) {
  const limpio = String(nombre || "?").replace(/[<@].*$/, "").trim();
  const partes = limpio.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  const letra = (p) => (p ? [...p][0] : "");
  let h = 0;
  for (const c of limpio) h = (h * 31 + c.codePointAt(0)) >>> 0;
  const ini = (letra(partes[0]) + letra(partes[1])).toUpperCase() || "?";
  const foto = jid ? ` data-foto-jid="${esc(jid)}"` : "";
  return `<span class="av ${chico ? "sm" : ""}" style="background:${tonos[h % tonos.length]}" aria-hidden="true"${foto}>${esc(ini)}</span>`;
}

const hoyTexto = () => new Date().toDateString();
const fechaCorta = (iso) => {
  if (!iso) return "";
  const f = new Date(iso);
  if (isNaN(f)) return "";
  return f.toDateString() === hoyTexto()
    ? f.toLocaleTimeString("es-CO", { hour: "2-digit", minute: "2-digit" })
    : f.toLocaleDateString("es-CO", { day: "numeric", month: "short" });
};
// «hace 5 min», «hace 3 h», «ayer»; más viejo, la fecha.
function hace(iso) {
  if (!iso) return "";
  const f = new Date(iso);
  const min = Math.round((Date.now() - f) / 60000);
  if (isNaN(min)) return "";
  if (min < 1) return "ahora";
  if (min < 60) return `hace ${min} min`;
  if (min < 60 * 12 || f.toDateString() === hoyTexto()) return `hace ${Math.round(min / 60)} h`;
  if (min < 60 * 48 && new Date(Date.now() - 864e5).toDateString() === f.toDateString()) return "ayer";
  return fechaCorta(iso);
}
// Días hasta un plazo (AAAA-MM-DD, día local): 0 hoy, negativo vencido.
const diasHasta = (dia) => Math.round((new Date(dia + "T00:00:00") - new Date(new Date().toDateString())) / 864e5);
const textoPlazo = (n) => (n < 0 ? `venció hace ${-n} día${n === -1 ? "" : "s"}` : n === 0 ? "vence hoy" : n === 1 ? "vence mañana" : `vence en ${n} días`);
const fechaLarga = (iso) => (iso ? new Date(iso).toLocaleString("es-CO", { dateStyle: "medium", timeStyle: "short" }) : "—");
const dia = (iso) => new Date(iso).toLocaleDateString("es-CO", { weekday: "long", day: "numeric", month: "long" });

const estado = {
  vista: "hoy",
  hoy: { filtro: "todo" },
  contratos: [],
  etiquetas: [],
  correo: { cuenta: "", prioridad: "", contrato: "", origen: "persona", etiqueta: "", a_cargo: "", hechos: "", limite: 300, sel: null },
  equipo: [],
  whatsapp: { marca: "trabajo", etiqueta: "", buscar: "", sel: null, hasta: null },
  buscar: { texto: "", quien: "", limite: 200 },
  conf: "cuentas",
};

const opcionesContrato = (actual, vacio) =>
  `<option value="">${esc(vacio)}</option>` +
  estado.contratos.map((c) => `<option value="${esc(c.codigo)}" ${c.codigo === actual ? "selected" : ""}>${esc(c.codigo)} · ${esc(c.nombre)}</option>`).join("");

async function cargarContratos() {
  [estado.contratos, estado.etiquetas] = await Promise.all([pedir("contratos"), pedir("etiquetas")]);
}

// Versión 3.5 (n.º 400): cada subetiqueta va con sangría debajo de su madre (la lista ya viene en ese orden); la marca
// de un correo o un chat dice «Madre › Sub» (`ruta`).
const enLista = (e) => (e.madre_id ? "\u2003\u21b3 " : "") + e.nombre;
const rutaEtiqueta = (e) => e.ruta || e.nombre;
const opcionesEtiqueta = (actual, vacio, antes = "") =>
  `<option value="">${esc(vacio)}</option>` +
  antes +
  estado.etiquetas.map((e) => `<option value="${esc(e.id)}" ${e.id === actual ? "selected" : ""}>${esc(enLista(e))}</option>`).join("");
const nombresEtiquetas = (texto) => (texto ? texto.split(", ") : []);
// Versión 3.5 (n.º 399): un chat al que el usuario le pone o quita una etiqueta (o lo marca) se queda a la vista, en
// su sitio y abierto, aunque ya no sea del filtro, hasta que el usuario cambie de filtro.
function quedarVisible(tipo, id) {
  if (tipo === "wa_chat") (estado.whatsapp.quedan ||= new Set()).add(id);
}
const chips = (texto) => nombresEtiquetas(texto).map((n) => `<span class="tag">${esc(n)}</span>`).join(" ");
// Versión 3.6 (n.º 420): «Hecho» se ve y se pone o quita como una etiqueta más, pero por dentro sigue siendo la marca
// de siempre del correo recibido (no es una etiqueta guardada: no se borra ni se renombra en Configuración).
const esHecho = (x) => x.carpeta === "recibidos" && x.estado === "hecho";
const chipHecho = (quitar) => `<span class="tag hecho" title="Hecho (solo en BuildDesk: en su correo no cambia nada)">✓ Hecho${quitar ? ` <button title="Quitar «Hecho»" data-quitar-hecho>×</button>` : ""}</span>`;
async function marcarHecho(x, hecho) {
  const n = await pedir("hecho_correo", { id: x.id, hecho });
  aviso(!hecho ? "Se quitó «Hecho»." : n > 1 ? `Hecho, con ${n - 1} anterior(es) de la misma conversación.` : "Hecho.");
}

// Las etiquetas de un correo o un chat, para quitar (×) o poner (de la lista o una nueva).
// `hecho` (solo correos recibidos): { puesto, cambiar(poner) } para la etiqueta «Hecho».
function editorEtiquetas(caja, tipo, id, texto, alCambiar, hecho) {
  const puestas = nombresEtiquetas(texto).map((n) => estado.etiquetas.find((e) => rutaEtiqueta(e) === n)).filter(Boolean);
  const libres = estado.etiquetas.filter((e) => !puestas.includes(e));
  caja.innerHTML = `<span class="tags">${hecho?.puesto ? chipHecho(true) : ""}${puestas.map((e) => `<span class="tag">${esc(rutaEtiqueta(e))} <button title="Quitar la etiqueta" data-quitar="${esc(e.id)}">×</button></span>`).join("")}</span>
    <select class="poner" style="padding:3px 6px">
      <option value="">+ Etiqueta…</option>${hecho && !hecho.puesto ? `<option value="__hecho">✓ Hecho</option>` : ""}${libres.map((e) => `<option value="${esc(e.id)}">${esc(enLista(e))}</option>`).join("")}<option value="__nueva">Nueva etiqueta…</option>
    </select>`;
  const cambiar = async (etiqueta_id, poner) => {
    try {
      await pedir("etiquetar", { etiqueta_id, objeto_tipo: tipo, objeto_id: id, poner });
      quedarVisible(tipo, id);
      await cargarContratos();
      const e = estado.etiquetas.find((x) => x.id === etiqueta_id);
      if (poner && e) aviso(`Agregado a ${rutaEtiqueta(e)}`);
      alCambiar();
    } catch (e) {
      fallo(e);
    }
  };
  caja.querySelectorAll("[data-quitar]").forEach((b) => b.addEventListener("click", () => cambiar(b.dataset.quitar, false)));
  caja.querySelector("[data-quitar-hecho]")?.addEventListener("click", () => hecho.cambiar(false));
  const sel = caja.querySelector(".poner");
  sel.addEventListener("change", () => {
    if (sel.value === "__hecho") return hecho.cambiar(true);
    if (sel.value !== "__nueva") return sel.value && cambiar(sel.value, true);
    sel.outerHTML = `<input class="nueva" placeholder="Nombre de la etiqueta" style="padding:3px 8px"><button class="btn sm crear">Poner</button>`;
    const nueva = caja.querySelector(".nueva");
    nueva.focus();
    const crear = async () => {
      try {
        if (nueva.value.trim()) cambiar(await pedir("crear_etiqueta", { nombre: nueva.value }), true);
      } catch (e) {
        fallo(e);
      }
    };
    caja.querySelector(".crear").addEventListener("click", crear);
    nueva.addEventListener("keydown", (ev) => ev.key === "Enter" && crear());
  });
}

// ------------------------------------------------------------------ navegación

const vistas = { hoy: verHoy, correo: verCorreo, whatsapp: verWhatsapp, buscar: verBuscar, resumen: verResumen, contratos: verContratos, preguntas: verPreguntas, propuestas: verPropuestas, configuracion: verConfiguracion, claude: (...a) => verClaude(...a) }; // verClaude: claude.js
// [vista, nombre en el menú, título arriba, id del contador]; un texto solo es el nombre de un grupo.
const menu = [
  "Bandejas",
  ["hoy", "Hoy", "Lo de hoy"],
  ["correo", "Correo", "Correo", "b-correo"],
  ["whatsapp", "WhatsApp", "WhatsApp"],
  "Organizar",
  ["preguntas", "Por clasificar", "¿De qué contrato es?", "b-preguntas"],
  ["propuestas", "Propuestas de Claude", "Propuestas de Claude", "b-propuestas"],
  ["contratos", "Contratos", "Contratos"],
  ["resumen", "Personas", "Personas y contratos"],
  ["buscar", "Buscar", "Buscar en todo"],
  ["claude", "Claude", "Claude"],
  ["listas", "Listas", "Listas para escribirle a muchos"],
];
const titulos = Object.fromEntries(menu.filter(Array.isArray).map(([v, , t]) => [v, t]));
titulos.configuracion = "Configuración";
const iconoVista = { resumen: "personas", listas: "reglas" };
const atajoVista = menu.filter(Array.isArray).map(([v]) => v);

$("nav").innerHTML = `
  <div class="brand"><i>B</i><span>BuildDesk<small>Correo y WhatsApp de obra</small></span></div>
  ${menu
    .map((m) =>
      typeof m === "string"
        ? `<div class="nav-grupo">${esc(m)}</div>`
        : `<button class="nav-item" data-vista="${m[0]}" title="${esc(m[1])} (Ctrl+${atajoVista.indexOf(m[0]) + 1})">${ico(iconoVista[m[0]] || m[0])}<span class="nombre">${esc(m[1])}</span>${m[3] ? `<span class="badge ${m[0] === "correo" ? "fuerte" : ""}" id="${m[3]}"></span>` : ""}</button>`
    )
    .join("")}
  <div class="navpie" id="pie">
    <div class="estado-linea" id="est-correo"><span class="punto"></span><span>Correo</span><span></span></div>
    <div class="estado-linea" id="est-wa"><span class="punto"></span><span>WhatsApp</span><span></span></div>
    <div class="estado-linea" id="est-envio"><span class="punto"></span><span>Envío</span><span></span></div>
    <button class="nav-item aparte" data-vista="configuracion" title="Configuración (Ctrl+,)">${ico("configuracion")}<span class="nombre">Configuración</span></button>
  </div>`;

const subtitulo = (t) => ($("subtitulo").textContent = t || "");

async function ir(vista) {
  // Versión 3.6 (hallazgo 14): un nombre que no es de ninguna sección va a «Hoy» (y queda en el registro) en vez de
  // mostrar «vistas[vista] is not a function».
  if (typeof vistas[vista] !== "function") {
    console.warn(`ir(): no hay ninguna sección «${vista}»; se va a Hoy`);
    pedir("anotar_pantalla", { texto: `ir(): sección desconocida «${String(vista).slice(0, 40)}»` }).catch(() => {});
    vista = "hoy";
  }
  estado.vista = vista;
  document.querySelectorAll(".nav-item").forEach((b) => b.classList.toggle("on", b.dataset.vista === vista));
  $("titulo").textContent = titulos[vista];
  subtitulo("");
  try {
    await cargarContratos();
    await vistas[vista]();
  } catch (e) {
    $("vista").innerHTML = `<div class="error">${esc(e)}</div>`;
  }
  window.pintarBarra?.(); // barra.js (versión 3.7): la barra lateral de Claude sigue a la sección
}

document.querySelectorAll(".nav-item").forEach((b) => b.addEventListener("click", () => ir(b.dataset.vista)));
$("actualizar").addEventListener("click", async () => {
  try {
    await pedir("traer_ahora");
    aviso("Buscando correo y WhatsApp nuevos. Lo que llegue aparece solo.");
  } catch (e) {
    fallo(e);
  }
});
// El buscador de arriba: Enter busca en todo.
$("busca-global").addEventListener("keydown", (e) => {
  if (e.key === "Enter" && e.target.value.trim()) {
    estado.buscar = { texto: e.target.value, quien: "", limite: 200 };
    e.target.value = "";
    e.target.blur();
    cerrarCajon();
    ir("buscar");
  } else if (e.key === "Escape") e.target.blur();
});
$("ayuda").addEventListener("click", () => verAtajos());

// Abajo a la izquierda: cómo están el correo, WhatsApp y el envío. También los contadores del menú.
const fasesCortas = { conectado: ["ok", "Conectado"], qr: ["medio", "Falta vincular"], desconectado: ["medio", "Reconectando"], desvinculado: ["mal", "Desvinculado"], reemplazado: ["mal", "Abierto en otro programa"], arrancando: ["azul", "Arrancando"], apagado: ["", "Apagado"] };
function linea(id, punto, texto, titulo) {
  const el = $(id);
  el.querySelector(".punto").className = `punto ${punto}`;
  el.lastElementChild.textContent = texto;
  el.title = titulo || texto;
}
async function pintarEstado() {
  const i = await pedir("inicio");
  estado.inicio = i;
  estado.cuentas = i.cuentas;
  estado.envio = i.envio;
  $("b-propuestas").textContent = i.propuestas || "";
  $("b-preguntas").textContent = i.preguntas || "";
  const malas = i.cuentas.filter((c) => c.estado === "error");
  const ultima = i.cuentas.map((c) => c.ultima_sincronizacion).filter(Boolean).sort().pop();
  if (!i.cuentas.length) linea("est-correo", "", "Sin cuentas");
  else if (malas.length) linea("est-correo", "mal", `${malas.length} con error`, malas.map((c) => `${c.direccion}: ${c.ultimo_error || "error"}`).join("\n"));
  else linea("est-correo", "ok", hace(ultima) || "Al día", `${i.cuentas.length} cuenta(s); última revisión: ${fechaLarga(ultima)}`);
  if (!i.whatsapp) linea("est-wa", "", "Apagado");
  else {
    const numeros = (estado.numerosWa = await pedir("motor_whatsapp"));
    const peor = ["desvinculado", "reemplazado", "qr", "desconectado", "arrancando", "conectado", "apagado"].find((f) => numeros.some((m) => m.fase === f));
    const [punto, texto] = numeros.length ? fasesCortas[peor] || ["", peor || "—"] : ["medio", "Sin número"];
    linea("est-wa", punto, texto, numeros.map((m) => `${m.nombre}: ${(fasesMotor[m.fase] || ["", m.fase])[1]}`).join("\n") || "Agregue un número en Configuración → WhatsApp");
  }
  linea("est-envio", i.envio ? "azul" : "", i.envio ? "Prendido" : "Apagado", i.envio ? "BuildDesk puede enviar en su nombre" : "No sale nada de BuildDesk (Configuración → Envío)");
  window.pintarSalud?.(); // vida.js: si el servicio se cayó, nada dice «Conectado»
}
const alDia = () => pintarEstado().catch(() => {});
// Paso 4.5b: con un número desvinculado, la línea de WhatsApp lleva a arreglarlo.
$("est-wa").addEventListener("click", () => {
  if (!malos().length) return;
  estado.conf = "whatsapp";
  ir("configuracion");
});
setInterval(alDia, 60000);

// Atajos de teclado. Ctrl+número cambia de sección; en las listas, flechas (o J/K) y Enter.
function escribiendo() {
  const t = document.activeElement?.tagName;
  return ["INPUT", "SELECT", "TEXTAREA"].includes(t) || !!document.activeElement?.isContentEditable;
}
document.addEventListener("keydown", (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
    e.preventDefault();
    $("busca-global").focus();
    return;
  }
  if (e.ctrlKey && !e.shiftKey && /^[1-9]$/.test(e.key) && atajoVista[e.key - 1]) {
    e.preventDefault();
    cerrarCajon();
    ir(atajoVista[e.key - 1]);
    return;
  }
  if (e.ctrlKey && e.key === ",") {
    e.preventDefault();
    cerrarCajon();
    ir("configuracion");
    return;
  }
  // Versión 3.7: Ctrl+J abre y cierra la barra lateral de Claude en cualquier sección (barra.js).
  if (e.ctrlKey && e.key.toLowerCase() === "j") {
    e.preventDefault();
    window.alternarBarra?.();
    return;
  }
  if (e.key === "Escape" && $("cajon").classList.contains("on")) {
    e.preventDefault();
    // Un correo a medio escribir no se cierra con Esc (se perdería): solo con «Cerrar».
    if ($("e-texto")) aviso("Para cerrar el correo sin enviarlo, use «Cerrar».");
    else cerrarCajon();
    return;
  }
  // Desde la caja de Buscar, la flecha abajo pasa a los resultados.
  if (e.key === "ArrowDown" && document.activeElement?.id === "q" && document.querySelector(".hallazgo")) document.activeElement.blur();
  if (escribiendo() || e.ctrlKey || e.altKey || e.metaKey) return;
  if (e.key === "?") return verAtajos();
  if (e.key === "/") {
    e.preventDefault();
    return $("busca-global").focus();
  }
  const enCajon = $("cajon").classList.contains("on");
  const tecla = e.key.toLowerCase();
  if (tecla === "e") return (enCajon ? $("cajon-cuerpo") : document).querySelector("#l-hecho")?.click();
  if (tecla === "r") return (enCajon ? $("cajon-cuerpo") : document).querySelector("#l-responder")?.click();
  if (enCajon) return;
  const directo = estado.vista === "correo" || estado.vista === "whatsapp";
  const filas = [...document.querySelectorAll(estado.vista === "correo" ? ".mitem" : estado.vista === "whatsapp" ? ".chat" : ".fila,.hallazgo")].filter((f) => f.offsetParent);
  const actual = filas.findIndex((f) => f.classList.contains("sel"));
  const mover = (paso) => {
    if (!filas.length) return;
    const n = actual < 0 ? (paso > 0 ? 0 : filas.length - 1) : Math.max(0, Math.min(filas.length - 1, actual + paso));
    const f = filas[n];
    if (directo) f.click();
    else filas.forEach((x) => x.classList.toggle("sel", x === f));
    f.scrollIntoView({ block: "nearest" });
  };
  if (tecla === "arrowdown" || tecla === "j") {
    e.preventDefault();
    mover(1);
  } else if (tecla === "arrowup" || tecla === "k") {
    e.preventDefault();
    mover(-1);
  } else if (tecla === "enter" && actual >= 0 && !directo) filas[actual].click();
});

function verAtajos() {
  const t = (k, d) => `<span>${k.split(" ").map((x) => `<kbd>${esc(x)}</kbd>`).join(" ")}</span><span>${esc(d)}</span>`;
  cajon(
    "Atajos de teclado",
    `<div class="atajos">
      ${t("Ctrl K", "Buscar en todos los correos y chats (también /)")}
      ${atajoVista.map((v, n) => t(`Ctrl ${n + 1}`, `Ir a ${titulos[v]}`)).join("")}
      ${t("Ctrl ,", "Configuración")}
      ${t("↓ ↑", "Bajar y subir en la lista (también J y K)")}
      ${t("Enter", "Abrir lo escogido (en Hoy y Buscar)")}
      ${t("E", "Poner o quitar «Hecho» al correo abierto")}
      ${t("R", "Responder el correo abierto (con el envío prendido)")}
      ${t("Ctrl Enter", "Enviar el WhatsApp escrito")}
      ${t("Ctrl J", "En un chat: abrir o cerrar a Claude")}
      ${t("Esc", "Cerrar el panel de la derecha")}
      ${t("?", "Esta ayuda")}
    </div>`
  );
}

// El servicio avisa cuando llegó algo: la pantalla se pone al día sin tocar nada. No interrumpe: si se
// está escribiendo, confirmando algo o leyendo más arriba en la conversación, espera al próximo aviso.
const ocupado = () => {
  if ($("cajon").classList.contains("on") || document.querySelector(".seguro")) return true;
  if (["INPUT", "SELECT", "TEXTAREA"].includes(document.activeElement?.tagName)) return true;
  if ([...document.querySelectorAll("#w-conv audio")].some((a) => !a.paused && !a.ended)) return true; // visor.js: un audio sonando
  const caja = $("w-conv")?.parentElement;
  return !!caja && caja.scrollHeight - caja.scrollTop - caja.clientHeight > 80;
};
// Tocaron el aviso de Windows de un chat vigilado: se abre ese chat.
tauri.event.listen("abrir-chat", ({ payload }) => {
  cerrarCajon();
  Object.assign(estado.whatsapp, { marca: "", etiqueta: "", buscar: "", sel: payload, hasta: null });
  ir("whatsapp");
});
// Versión 3.1: un solo repintado a la vez; los avisos que llegan mientras tanto (un grupo activo manda varios por
// minuto) se juntan en uno, y entre uno y otro hay un respiro para que la pantalla no se trabe.
const llegados = new Set();
let repintando = false;
tauri.event.listen("datos-nuevos", async ({ payload }) => {
  llegados.add(payload);
  if (repintando) return;
  repintando = true;
  try {
    while (llegados.size) {
      const de = new Set(llegados);
      llegados.clear();
      await alDia();
      if (!ocupado()) {
        if (estado.vista === "hoy") await verHoy().catch(() => {});
        else if (estado.vista === "whatsapp" && (de.has("whatsapp") || de.has("borrador"))) await verWhatsapp().catch(() => {});
        else if (estado.vista === "propuestas" && de.has("borrador")) await verPropuestas().catch(() => {});
      }
      await new Promise((r) => setTimeout(r, 2000));
    }
  } finally {
    repintando = false;
  }
});

// ------------------------------------------------------------------ hoy

// Lo que pide atención, junto: correos urgentes y con plazo, y chats de trabajo que esperan respuesta.
async function verHoy() {
  const h = await pedir("hoy");
  const i = estado.inicio || (await pedir("inicio"));
  estado.equipo = await pedir("equipo");
  await cargarNumeros();
  if (estado.vista !== "hoy") return; // versión 3.6: el usuario ya se fue a otra sección
  const ahora = new Date();
  subtitulo(ahora.toLocaleDateString("es-CO", { weekday: "long", day: "numeric", month: "long", year: "numeric" }));
  // Primero lo urgente (P1 y plazos vencidos o de hoy), luego lo de hoy (P2, chats, plazos de la semana).
  const items = [
    ...h.correos.map((x) => {
      const dias = x.vence ? diasHasta(x.vence) : null;
      return { tipo: "correo", x, dias, fecha: x.fecha, rango: x.prioridad === "P1" || (dias != null && dias <= 0) ? 0 : 1 };
    }),
    ...h.chats.map((c) => ({ tipo: "wa", c, fecha: c.fecha, rango: 1 })),
  ].sort((a, b) => a.rango - b.rango || String(b.fecha).localeCompare(String(a.fecha)));
  const cuenta = {
    P1: items.filter((t) => t.tipo === "correo" && t.x.prioridad === "P1").length,
    P2: items.filter((t) => t.tipo === "correo" && t.x.prioridad === "P2").length,
    plazos: items.filter((t) => t.dias != null).length,
    wa: h.chats.length,
  };
  const filtros = {
    todo: () => true,
    P1: (t) => t.tipo === "correo" && t.x.prioridad === "P1",
    P2: (t) => t.tipo === "correo" && t.x.prioridad === "P2",
    plazos: (t) => t.dias != null,
    wa: (t) => t.tipo === "wa",
    correo: (t) => t.tipo === "correo",
  };
  const f = estado.hoy;
  if (!filtros[f.filtro]) f.filtro = "todo";
  const vistos = items.filter((t) => filtros[f.filtro](t) && (t.tipo !== "wa" || pasaNumero(t.c, f.numero)));
  $("b-correo").textContent = cuenta.P1 || "";
  const tile = (clave, n, nombre, tono, icono, ir_) =>
    `<button class="kpi-t ${f.filtro === clave ? "on" : ""}" style="--tono:${tono}" ${ir_ ? `data-ir="${ir_}"` : `data-filtro="${clave}"`}>
      <span class="v">${n}</span><span class="l">${ico(icono)}${esc(nombre)}</span></button>`;
  const filaCorreo = (t, n) => {
    const x = t.x;
    const quien = x.remitente_nombre || x.remitente || "";
    return `<div class="fila" data-n="${n}" tabindex="0">
      <span class="canal">${avatar(quien)}</span>
      <div class="tit">${x.prioridad ? `<span class="pill ${x.prioridad}">${x.prioridad}</span>` : ""}${t.dias != null ? `<span class="pill ${t.dias <= 0 ? "P1" : "P2"}">${ico("reloj")}${esc(textoPlazo(t.dias))}</span>` : ""}<span class="t">${esc(x.asunto || "(sin asunto)")}</span></div>
      <div class="lado"><span class="cuando">${esc(hace(x.fecha))}</span><span class="rapido"><button class="btn sm" data-hecho="${n}" title="Hecho (E)">${ico("hecho")}Hecho</button></span>
        ${x.contrato ? `<span class="pill AZUL">${esc(x.contrato)}</span>` : ""}</div>
      <div class="res">${ico("correo")} <b class="muted">${esc(quien)}</b>${x.a_cargo ? ` · a cargo de ${esc(x.a_cargo)}` : ""} · ${esc(x.inicio || "")}</div>
    </div>`;
  };
  const filaChat = (t, n) => {
    const c = t.c;
    const nombre = c.nombre || c.canal_id.split("@")[0];
    const que = c.texto || { image: "📷 Foto", video: "🎬 Video", audio: "🎤 Audio", document: "📎 Documento", sticker: "Sticker" }[c.tipo] || "";
    return `<div class="fila" data-n="${n}" tabindex="0">
      <span class="canal">${avatar(nombre, false, c.canal_id)}</span>
      <div class="tit">${c.vigilado ? `<span title="Avisa cada mensaje">${ico("campana")}</span>` : ""}<span class="t">${esc(nombre)}</span>${c.es_grupo ? `<span class="pill GRIS">Grupo</span>` : ""}${pillNumeros(c)}</div>
      <div class="lado"><span class="cuando">${esc(hace(c.fecha))}</span><span class="rapido"><button class="btn sm" data-ya title="Ya lo atendí: deja de salir aquí hasta que le escriban algo nuevo">${ico("hecho")}Ya está</button><button class="btn sm">${ico("whatsapp")}Abrir</button></span>
        ${c.contrato ? `<span class="pill AZUL">${esc(c.contrato)}</span>` : ""}</div>
      <div class="res"><span style="color:var(--wa)">${ico("whatsapp")}</span> ${c.es_grupo && c.quien ? `<b class="muted">${esc(c.quien)}:</b> ` : ""}${esc(que)}</div>
    </div>`;
  };
  const plazos = items.filter((t) => t.dias != null).sort((a, b) => a.dias - b.dias);
  const malas = i.cuentas.filter((c) => c.estado === "error");
  const nadaQueHacer = !i.cuentas.length && !i.whatsapp;
  const html = `
    ${nadaQueHacer ? `<div class="info mb">Para empezar, agregue una cuenta de correo o vincule WhatsApp en <b>Configuración</b>. <button class="btn sm primary" id="h-empezar">Ir a Configuración</button></div>` : ""}
    ${malas.length ? `<div class="error mb row" style="white-space:normal">${ico("alerta")}<span class="grow">${malas.length === 1 ? "Una cuenta de correo no se pudo leer" : `${malas.length} cuentas de correo no se pudieron leer`}: ${malas.map((c) => `<b title="${esc(c.ultimo_error || "")}">${esc(c.direccion)}</b>`).join(", ")}. Lo nuevo de esas cuentas no está llegando.</span><button class="btn sm" data-ir-conf="cuentas">Ver el error</button></div>` : ""}
    ${avisoNumeros()}${await avisoEspacio()}${await avisoConectorViejo()}
    <div class="kpis">
      ${tile("P1", cuenta.P1, "Urgentes", "var(--p1)", "alerta")}
      ${tile("P2", cuenta.P2, "Piden algo", "var(--p2)", "correo")}
      ${tile("plazos", cuenta.plazos, "Plazos esta semana", "var(--accent)", "reloj")}
      ${tile("wa", cuenta.wa, "Chats esperando", "var(--wa)", "whatsapp")}
      ${tile("", i.preguntas, "Sin contrato", "var(--faint)", "preguntas", "preguntas")}
      ${tile("", i.propuestas, "Propuestas de Claude", "#7C3AED", "propuestas", "propuestas")}
    </div>
    <div id="h-resumen"></div>
    <div class="hoy">
      <div class="card sinpad">
        <div class="card-cab"><h2>Para atender</h2><span class="faint small">${vistos.length} de ${items.length}</span><span class="grow"></span>
          ${filtroNumero("h-numero", f.numero)}
          <div class="seg">${[["todo", "Todo"], ["correo", "Correo"], ["wa", "WhatsApp"]].map(([k, n]) => `<button data-filtro="${k}" class="${f.filtro === k ? "on" : ""}">${n}</button>`).join("")}</div>
        </div>
        <div id="h-lista">${vistos.length ? vistos.map((t, n) => (t.tipo === "correo" ? filaCorreo(t, n) : filaChat(t, n))).join("") : vacio("hecho", "Nada pendiente aquí", f.filtro === "todo" ? "No hay correos urgentes, plazos cercanos ni chats de trabajo esperando respuesta." : "Pruebe con «Todo».")}</div>
      </div>
      <div class="hoy-lado">
        <div class="card sinpad">
          <div class="card-cab"><h2>Plazos</h2><span class="faint small">próximos 7 días</span></div>
          ${plazos.length ? plazos.map((t) => {
            const d = new Date(t.x.vence + "T00:00:00");
            return `<div class="plazo ${t.dias < 0 ? "vencido" : ""}" data-n="${vistos.indexOf(t)}" data-id="${esc(t.x.id)}">
              <span class="dia-p">${esc(d.toLocaleDateString("es-CO", { month: "short" }))}<b>${d.getDate()}</b></span>
              <span style="min-width:0"><div style="font-weight:600;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(t.x.asunto || "(sin asunto)")}</div><div class="small ${t.dias <= 0 ? "" : "faint"}" style="${t.dias <= 0 ? "color:var(--p1)" : ""}">${esc(textoPlazo(t.dias))} · ${esc(t.x.remitente_nombre || t.x.remitente || "")}</div></span></div>`;
          }).join("") : `<div class="small faint" style="padding:14px 16px">Ningún plazo vence en los próximos 7 días.</div>`}
        </div>
        <div class="card sinpad">
          <div class="card-cab"><h2>Mi equipo</h2><span class="faint small">correos a cargo</span></div>
          ${h.a_cargo.length ? h.a_cargo.map((p) => `<div class="plazo" data-cargo="${esc(p.id)}">${avatar(p.nombre, true)}<span class="grow">${esc(p.nombre)}</span><span class="pill ${p.correos ? "AZUL" : "GRIS"}">${p.correos}</span></div>`).join("") : `<div class="small faint" style="padding:14px 16px">Arme su equipo en «Personas» para ponerles correos a cargo.</div>`}
        </div>
        <div class="card sinpad">
          <div class="card-cab"><h2>Estado</h2></div>
          <div class="salud">
            ${i.cuentas.map((c) => `<span class="punto ${c.estado === "error" ? "mal" : c.estado === "activa" ? "ok" : ""}"></span><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap" title="${esc(c.ultimo_error || "")}">${esc(c.direccion)}</span><span class="faint">${esc(c.estado === "error" ? "con error" : hace(c.ultima_sincronizacion) || "—")}${c.saltados ? ` · ${c.saltados} sin bajar` : ""}</span>`).join("") || `<span class="punto"></span><span>Sin cuentas de correo</span><span></span>`}
            <span class="punto ${i.whatsapp ? "ok" : ""}"></span><span>WhatsApp</span><span class="faint">${i.whatsapp ? `${i.whatsapp.trabajo} de trabajo` : "apagado"}</span>
            <span class="punto ${i.ultimo_respaldo ? "ok" : "medio"}"></span><span>Último respaldo</span><span class="faint">${esc(i.ultimo_respaldo || "ninguno")}</span>
            ${await lineaCopiaExterna()}
            <span class="punto ${i.envio ? "azul" : ""}"></span><span>Envío</span><span class="faint">${i.envio ? "prendido" : "apagado"}</span>
          </div>
        </div>
      </div>
    </div>`;
  // Versión 3.6 (hallazgo 14): si mientras se leía la base el usuario se fue a otra sección, Hoy no se pinta encima.
  if (estado.vista !== "hoy") return;
  $("vista").innerHTML = html;
  const v = $("vista");
  v.querySelectorAll("[data-filtro]").forEach((b) =>
    b.addEventListener("click", () => {
      f.filtro = f.filtro === b.dataset.filtro && b.classList.contains("kpi-t") ? "todo" : b.dataset.filtro;
      verHoy();
    })
  );
  v.querySelectorAll("[data-ir]:not([data-ir=''])").forEach((b) => b.addEventListener("click", () => ir(b.dataset.ir)));
  $("h-empezar")?.addEventListener("click", () => ir("configuracion"));
  $("h-numero")?.addEventListener("change", (e) => {
    f.numero = e.target.value;
    verHoy();
  });
  engancharArreglos($("vista"));
  window.pintarResumen?.(); // resumen.js (paso 4.7b)
  const abrirItem = (t) => {
    if (!t) return;
    if (t.tipo === "wa") {
      Object.assign(estado.whatsapp, { marca: "", etiqueta: "", buscar: "", sel: t.c.id, hasta: null });
      return ir("whatsapp");
    }
    abrirCorreoAparte(t.x, verHoy);
  };
  document.querySelectorAll("#h-lista .fila").forEach((el) =>
    el.addEventListener("click", (ev) => {
      document.querySelectorAll(".fila").forEach((x) => x.classList.toggle("sel", x === el));
      const t = vistos[el.dataset.n];
      if (ev.target.closest("[data-hecho]")) return hechoRapido(t.x);
      if (ev.target.closest("[data-ya]")) return yaEsta(t.c);
      abrirItem(t);
    })
  );
  document.querySelectorAll(".plazo[data-id]").forEach((el) => el.addEventListener("click", () => abrirItem(items.find((t) => t.tipo === "correo" && t.x.id === el.dataset.id))));
  document.querySelectorAll("[data-cargo]").forEach((el) =>
    el.addEventListener("click", () => {
      Object.assign(estado.correo, { a_cargo: el.dataset.cargo, origen: "", cuenta: "", prioridad: "", contrato: "", etiqueta: "", hechos: "", sel: null, limite: 300 });
      ir("correo");
    })
  );
}

// Versión 3.6 (hallazgo 17): «Ya está» en un chat que espera: lo marca terminado (migración 0031) hasta que otra persona
// escriba algo nuevo que pida respuesta.
async function yaEsta(c) {
  try {
    await pedir("estado_fuente", { objeto_tipo: "wa_chat", objeto_id: c.id, estado: "terminado" });
    aviso("Listo: no vuelve a salir aquí hasta que le escriban algo nuevo.");
    await verHoy();
  } catch (e) {
    fallo(e);
  }
}

async function hechoRapido(x) {
  try {
    const n = await pedir("hecho_correo", { id: x.id, hecho: true });
    aviso(n > 1 ? `Hecho, con ${n - 1} anterior(es) de la misma conversación.` : "Hecho. En Correo sigue a la vista, con la etiqueta «Hecho».");
    await verHoy();
  } catch (e) {
    fallo(e);
  }
}

// Un correo abierto en el panel de la derecha, sin salir de donde se está.
function abrirCorreoAparte(x, despues) {
  cajon(x.asunto || "(sin asunto)", "", true);
  return abrirCorreo(x, { el: $("cajon-cuerpo"), despues: async () => (await despues?.()) });
}

// ------------------------------------------------------------------ cuentas de correo (en Configuración)

async function confCuentas() {
  const i = await pedir("inicio");
  const filas = i.cuentas
    .map(
      (c) => `<tr>
        <td><div class="row">${avatar(c.direccion, true)}<b>${esc(c.direccion)}</b></div></td>
        <td>${esc({ microsoft: "Microsoft 365", gmail: "Gmail", imap: "Hosting (IMAP)" }[c.proveedor] || c.proveedor)}</td>
        <td><span class="pill ${c.estado === "error" ? "MAL" : c.estado === "activa" ? "OK" : "GRIS"}">${esc({ activa: "Activa", error: "Con error", pausada: "Pausada" }[c.estado] || c.estado)}</span></td>
        <td class="num">${c.correos.toLocaleString("es-CO")}</td>
        <td class="small">${esc(hace(c.ultima_sincronizacion) || "—")}</td>
        <td class="small" style="max-width:320px">${c.ultimo_error ? `<span style="color:var(--p1)">${esc(c.ultimo_error)}</span>` : ""}${avisosCuenta(c)}</td>
        <td><div class="row">${botonesCuenta(c)}</div></td>
      </tr>`
    )
    .join("");
  const total = i.cuentas.reduce((n, c) => n + c.correos, 0);
  $("conf").innerHTML = `
    <div class="card sinpad mb">
      <div class="card-cab"><h2>Cuentas de correo</h2><span class="faint small">${i.cuentas.length} cuenta(s) · ${total.toLocaleString("es-CO")} correos guardados</span><span class="grow"></span><button class="btn primary" id="nueva-cuenta">${ico("correo")}Agregar cuenta</button></div>
      ${i.cuentas.length ? `<table><thead><tr><th>Cuenta</th><th>Tipo</th><th>Estado</th><th>Correos</th><th>Última lectura</th><th>Último error</th><th></th></tr></thead><tbody>${filas}</tbody></table>`
        : vacio("correo", "Todavía no hay cuentas", "Agregue la primera: BuildDesk baja su historial y después revisa cada pocos minutos.")}
    </div>
    <p class="small faint">BuildDesk lee el correo y WhatsApp solo mientras su ventana está abierta; al cerrarla hace un respaldo. Sus datos están en <b>${esc(i.carpeta)}</b> y no salen de este PC.</p>`;
  $("nueva-cuenta").addEventListener("click", formularioCuenta);
  activarReentrar(i.cuentas);
}

// ------------------------------------------------------------------ correo

async function verCorreo() {
  const c = estado.correo;
  const [ini, lista, equipo] = await Promise.all([
    estado.inicio || pedir("inicio"),
    pedir("correos", { filtro: { cuenta: c.cuenta, prioridad: c.prioridad, contrato: c.contrato, origen: c.origen, etiqueta: c.etiqueta, a_cargo: c.a_cargo, hechos: c.hechos ? c.hechos === "1" : null, limite: c.limite } }),
    pedir("equipo"),
  ]);
  const cuentas = ini.cuentas;
  estado.equipo = equipo;
  estado.cuentas = cuentas;
  estado.envio = ini.envio;
  c.lista = lista;
  const p1 = lista.filter((x) => x.prioridad === "P1" && !esHecho(x)).length;
  if (!c.hechos && !c.prioridad && !c.cuenta && !c.contrato && !c.etiqueta && !c.a_cargo) $("b-correo").textContent = p1 || "";
  const otros = [c.cuenta, c.prioridad, c.contrato, c.etiqueta, c.a_cargo].some(Boolean);
  const filtrado = otros || !!c.hechos;
  subtitulo(`${lista.length >= c.limite ? `Los ${lista.length} más recientes` : `${lista.length} correo(s)`}${{ 1: " hechos", 0: " por hacer" }[c.hechos] || ""}${otros ? " con este filtro" : ""}`);
  const opcion = (campo, valor, nombre, n) =>
    `<button class="fopt ${c[campo] === valor ? "on" : ""}" data-campo="${campo}" data-valor="${esc(valor)}"><span>${esc(nombre)}</span><span class="faint small">${n ?? ""}</span></button>`;
  const prioridades = [["", "Todas"], ["P1", "P1 Urgente"], ["P2", "P2 Hoy"], ["P3", "P3 Para saber"], ["P4", "P4 Ruido"]];
  const origenes = [["persona", "De personas"], ["automatico", "Notificaciones"], ["boletin", "Boletines y publicidad"], ["", "Todo"]];
  $("vista").innerHTML = `
    <div class="mail">
      <div class="mfilters">
        ${ini.envio && cuentas.length ? `<button class="btn primary" id="escribir" style="width:100%;margin-bottom:10px">${ico("escribir")}Escribir correo</button>` : ""}
        ${filtrado ? `<button class="btn sm fantasma" id="sin-filtro" style="width:100%;margin-bottom:6px">Quitar filtros</button>` : ""}
        <h3>Cuentas (${cuentas.length})</h3>
        ${opcion("cuenta", "", "Todas")}
        ${cuentas.map((x) => opcion("cuenta", x.direccion, x.direccion, x.correos)).join("")}
        <h3>Bandeja</h3>
        ${origenes.map(([v, n]) => opcion("origen", v, n)).join("")}
        <h3>Prioridad</h3>
        ${prioridades.map(([v, n]) => opcion("prioridad", v, n)).join("")}
        <h3>Contrato</h3>
        <select id="f-contrato">${opcionesContrato(c.contrato, "Todos")}</select>
        <h3>Etiqueta</h3>
        <select id="f-etiqueta">${opcionesEtiqueta(c.etiqueta, "Todas", `<option value="__hecho:1" ${c.hechos === "1" ? "selected" : ""}>✓ Hecho</option><option value="__hecho:0" ${c.hechos === "0" ? "selected" : ""}>Por hacer</option>`)}</select>
        <p class="small faint">Las etiquetas y sus reglas se crean en Configuración.</p>
        ${equipo.length ? `<h3>A cargo de</h3><select id="f-cargo"><option value="">Todos</option>${equipo.map((p) => `<option value="${esc(p.id)}" ${c.a_cargo === p.id ? "selected" : ""}>${esc(p.nombre)}</option>`).join("")}</select>` : ""}
      </div>
      <div class="mlist" id="lista">${lista.length ? lista.map(itemCorreo).join("") : !cuentas.length ? vacio("correo", "No hay cuentas de correo", `Todas las cuentas están juntas en Configuración → Cuentas de correo. <button class="btn sm primary" data-ir-conf="cuentas">Agregar cuenta</button>`) : vacio("hecho", c.hechos === "1" ? "No hay correos hechos con este filtro" : c.hechos === "0" ? "Nada por hacer con este filtro" : "No hay correos con este filtro")}${lista.length >= c.limite ? `<div class="row" style="justify-content:center;padding:10px"><button class="btn sm" id="ver-mas">Ver 300 más</button></div>` : ""}</div>
      <div class="reader" id="lector">${vacio("correo", "Escoja un correo de la lista", "Con las flechas ↑ ↓ también se pasa de uno a otro.")}</div>
    </div>`;
  document.querySelectorAll(".fopt").forEach((b) =>
    b.addEventListener("click", () => {
      c[b.dataset.campo] = b.dataset.valor;
      c.limite = 300;
      verCorreo();
    })
  );
  // «Hecho» y «Por hacer» van en la lista de etiquetas pero filtran por la marca de hecho (n.º 420).
  $("f-etiqueta").addEventListener("change", (e) => {
    const v = e.target.value;
    [c.etiqueta, c.hechos] = v.startsWith("__hecho:") ? ["", v.slice(8)] : [v, ""];
    c.limite = 300;
    verCorreo();
  });
  [["f-contrato", "contrato"], ["f-cargo", "a_cargo"]].forEach(([id, campo]) =>
    $(id)?.addEventListener("change", (e) => {
      c[campo] = e.target.value;
      c.limite = 300;
      verCorreo();
    })
  );
  $("sin-filtro")?.addEventListener("click", () => {
    Object.assign(c, { cuenta: "", prioridad: "", contrato: "", etiqueta: "", a_cargo: "", hechos: "", limite: 300 });
    verCorreo();
  });
  $("ver-mas")?.addEventListener("click", () => {
    c.limite += 300;
    recargarCorreo();
  });
  $("escribir")?.addEventListener("click", () => formularioCorreo({ cuenta_id: (cuentas.find((x) => x.direccion === c.cuenta) || cuentas[0]).id }));
  document.querySelectorAll(".mitem").forEach((m) => m.addEventListener("click", () => abrirCorreo(lista.find((x) => x.id === m.dataset.id))));
  const antes = c.sel && lista.find((x) => x.id === c.sel);
  if (antes) abrirCorreo(antes);
}

// Vuelve a pintar el correo sin perder dónde iba en la lista.
async function recargarCorreo() {
  const y = $("lista")?.scrollTop || 0;
  await verCorreo();
  if ($("lista")) $("lista").scrollTop = y;
}

function itemCorreo(x) {
  const nivel = x.prioridad ? `<span class="pill ${x.prioridad}">${x.prioridad}</span>` : `<span class="pill GRIS" title="Enviado desde una cuenta propia">Env</span>`;
  const extras = [
    x.vence ? `<span class="pill ${diasHasta(x.vence) <= 0 ? "P1" : "P2"}" title="Plazo">${ico("reloj")}${esc(textoPlazo(diasHasta(x.vence)))}</span>` : "",
    x.contrato ? `<span class="pill AZUL">${esc(x.contrato)}</span>` : x.pregunta ? `<span class="pill GRIS" title="Falta decir de qué contrato es">¿contrato?</span>` : "",
    esHecho(x) ? chipHecho() : "",
    chips(x.etiquetas),
    x.a_cargo ? `<span class="pill OK">${esc(x.a_cargo)}</span>` : "",
  ].filter(Boolean).join(" ");
  return `<div class="mitem ${estado.correo.sel === x.id ? "sel" : ""} ${x.estado === "nuevo" && x.carpeta === "recibidos" ? "nuevo" : ""} ${esHecho(x) ? "hecho" : ""}" data-id="${esc(x.id)}" tabindex="0">
    <span class="lvl">${nivel}</span>
    <span class="who">${window.avatarCorreo?.(x) || ""}${esc(x.carpeta === "recibidos" ? x.remitente_nombre || x.remitente || "" : `Para: ${x.remitente_nombre || x.remitente || ""}`)}</span><span class="when">${x.adjuntos ? `<span title="${x.adjuntos} adjunto(s)">${ico("clip")}</span>` : ""}${esc(fechaCorta(x.fecha))}</span>
    <span class="subj">${esc(x.asunto || "(sin asunto)")}</span>
    <span class="sum">${extras ? extras + " " : ""}${esc(x.inicio || "")}</span>
  </div>`;
}

// Abre un correo en la columna de lectura, o en otro lugar (`op.el`, por ejemplo el panel de la derecha).
// `op.despues` se llama cuando algo cambió (contrato, hecho…) para poner al día lo de atrás.
async function abrirCorreo(x, op = {}) {
  const aparte = !!op.el;
  const despues = op.despues || recargarCorreo;
  if (!aparte) {
    estado.correo.sel = x.id;
    document.querySelectorAll(".mitem").forEach((m) => m.classList.toggle("sel", m.dataset.id === x.id));
  }
  const lector = op.el || $("lector");
  lector.innerHTML = vacio("correo", "Abriendo…");
  let d;
  try {
    d = await pedir("correo", { id: x.id });
  } catch (e) {
    lector.innerHTML = `<div class="error" style="margin:16px">${esc(e)}</div>`;
    return;
  }
  document.querySelector(`.mitem[data-id="${CSS.escape(x.id)}"]`)?.classList.remove("nuevo");
  const razon = (r) => (r ? ` <span class="faint small">${esc(r)}</span>` : "");
  const quien = x.remitente_nombre || x.remitente || "";
  const recibido = x.carpeta === "recibidos";
  lector.innerHTML = `
    <div class="lector-barra">
      ${recibido ? `<button class="btn ${esHecho(x) ? "" : "primary"}" id="l-hecho" title="Pone o quita la etiqueta «Hecho». Solo en BuildDesk: en su correo no cambia nada (atajo: E)">${ico("hecho")}${pila(["Hecho", "Quitar «Hecho»"], esHecho(x) ? 1 : 0)}</button>` : ""}
      ${estado.envio ? `<button class="btn" id="l-responder" title="Atajo: R">${ico("responder")}Responder</button>` : ""}
      <span class="grow"></span>
      ${x.enlace_web ? `<button class="btn fantasma" data-enlace="${esc(x.enlace_web)}">${ico("afuera")}Correo web</button>` : ""}
      <button class="btn fantasma" data-relativa="${esc(x.ruta_eml)}" title="Ver el correo original (.eml) aquí mismo; arriba en el visor está «Abrir con Windows»">${ico("archivo")}Original</button>
      <button class="btn fantasma" data-borrar-que="correo" data-borrar-id="${esc(x.id)}" title="Lo borra de BuildDesk, con sus adjuntos (en su correo no cambia nada)">Borrar</button>
    </div>
    <div class="lector-cuerpo">
      <div class="row wrap">
        ${x.prioridad ? `<span class="pill ${x.prioridad}">${x.prioridad}</span>${razon(x.prioridad_razon)}` : `<span class="pill GRIS">Enviado</span>`}
        ${x.contrato ? `<span class="pill AZUL">${esc(x.contrato)}</span>${razon(x.contrato_razon)}` : ""}
      </div>
      <h2>${esc(x.asunto || "(sin asunto)")}</h2>
      <div class="remite">${avatar(quien)}
        <div style="min-width:0;flex:1"><div class="quien">${esc(quien)}</div><div class="dir">${esc(x.remitente || "")}</div></div>
        <div class="small faint" style="text-align:right">${esc(fechaLarga(x.fecha))}<div>${esc(hace(x.fecha))}</div></div>
      </div>
      <div class="meta">
        <b>Para</b><span>${esc(d.para || "—")}</span>
        ${d.cc ? `<b>Copia</b><span>${esc(d.cc)}</span>` : ""}
        <b>Cuenta</b><span>${esc(x.cuenta)}</span>
      </div>
      ${x.vence ? `<div class="nota mb">${ico("reloj")} Plazo: ${esc(textoPlazo(diasHasta(x.vence)))} (${esc(new Date(x.vence + "T00:00:00").toLocaleDateString("es-CO", { weekday: "long", day: "numeric", month: "long" }))}). Calculado en días hábiles: revíselo.</div>` : ""}
      <div class="campos">
        <label for="l-contrato">Contrato</label>
        <span class="row wrap"><select id="l-contrato">${opcionesContrato(x.contrato || "", "Sin contrato")}</select>${estado.contratos.length ? "" : `<span class="small faint">Los contratos se crean en «Contratos».</span>`}</span>
        <label for="l-cargo">A cargo de</label>
        <span class="row wrap"><select id="l-cargo"><option value="">Nadie</option>${(estado.equipo || []).map((p) => `<option value="${esc(p.id)}" ${d.a_cargo === p.id ? "selected" : ""}>${esc(p.nombre)}</option>`).join("")}</select>${(estado.equipo || []).length ? "" : `<span class="small faint">Su equipo se arma en «Personas».</span>`}</span>
        <label>Etiquetas</label><span class="row wrap" id="l-etiquetas"></span>
        <label for="l-nota">Nota</label>
        <span class="row" style="align-items:flex-start"><textarea id="l-nota" rows="1" style="flex:1" placeholder="Nota suya sobre este correo (si prendió a Claude, Claude también la lee)">${esc(d.nota || "")}</textarea><button class="btn sm" id="l-guardar-nota">Guardar</button></span>
      </div>
      <div class="body">${esc(d.texto || "(sin texto)")}</div>
      <div class="fotos">${d.adjuntos.filter(esImagen).map((a) => `<img alt="${esc(a.nombre)}" title="${esc(a.nombre)}" data-relativa="${esc(a.ruta)}">`).join("")}</div>
      <div>${d.adjuntos.filter((a) => !esImagen(a)).map((a) => `<button class="att" data-relativa="${esc(a.ruta)}">${ico("clip")} ${esc(a.nombre)} <span class="faint">${tamano(a.tamano)}</span></button>`).join("")}</div>
    </div>`;
  const q = (id) => lector.querySelector("#" + id);
  // Hecho ya no saca el correo de la lista (n.º 420): queda abierto, atenuado y con la etiqueta. Si la lista tiene el
  // filtro «Por hacer» (o «Hecho») y el correo sale de ella, se abre el que quedó en su lugar.
  const cambiarHecho = async (hecho) => {
    try {
      await marcarHecho(x, hecho);
      if (aparte) {
        cerrarCajon();
        return await despues();
      }
      const i = Math.max(0, (estado.correo.lista || []).findIndex((y) => y.id === x.id));
      await recargarCorreo();
      const lista = estado.correo.lista;
      if (lista.some((y) => y.id === x.id)) return;
      estado.correo.sel = null;
      const siguiente = lista[Math.min(i, lista.length - 1)];
      if (siguiente) abrirCorreo(siguiente);
    } catch (err) {
      fallo(err);
    }
  };
  editorEtiquetas(q("l-etiquetas"), "correo", x.id, x.etiquetas, despues, recibido && { puesto: esHecho(x), cambiar: cambiarHecho });
  q("l-cargo").addEventListener("change", async (e) => {
    try {
      await pedir("asignar_correo", { id: x.id, persona: e.target.value || null });
      aviso(e.target.value ? "Listo: quedó a su cargo." : "Ya no está a cargo de nadie.");
      await despues();
    } catch (err) {
      fallo(err);
    }
  });
  q("l-contrato").addEventListener("change", async (e) => {
    try {
      await pedir("contrato_correo", { id: x.id, contrato: e.target.value || null });
      aviso(e.target.value ? `Listo: es del contrato ${e.target.value}.` : "Quedó sin contrato.");
      await despues();
    } catch (err) {
      fallo(err);
    }
  });
  q("l-hecho")?.addEventListener("click", () => cambiarHecho(!esHecho(x)));
  q("l-responder")?.addEventListener("click", () => responderCorreo(x.id, ""));
  q("l-guardar-nota").addEventListener("click", async () => {
    try {
      await pedir("nota_correo", { id: x.id, nota: q("l-nota").value });
      aviso("Nota guardada.");
    } catch (err) {
      fallo(err);
    }
  });
  await cargarImagenes(lector);
  lector.querySelectorAll("[data-relativa],[data-enlace]").forEach((b) => b.addEventListener("click", () => abrir(b.dataset)));
  await window.correoConFormato?.(lector, x); // correo_html.js (versión 3.7)
}

const esImagen = (a) => /\.(jpe?g|png|gif|webp|bmp)$/i.test(a.nombre || "");

// Las fotos guardadas se muestran directo de la carpeta de datos (si falta el archivo, se dice).
// Versión 3.1: todas a la vez (antes una tras otra: 56 fotos, 7 s) y las que no se ven se cargan al llegar a ellas.
async function cargarImagenes(el) {
  await Promise.all(
    [...el.querySelectorAll("img[data-relativa]")].map(async (img) => {
      img.loading = "lazy";
      try {
        img.src = tauri.core.convertFileSrc(await pedir("ruta", { relativa: img.dataset.relativa }));
      } catch {
        img.replaceWith(Object.assign(document.createElement("div"), { className: "small faint", textContent: `${img.alt} (no está en la carpeta)` }));
      }
    })
  );
}

const tamano = (n) => (n == null ? "" : n < 1024 * 1024 ? `${Math.max(1, Math.round(n / 1024))} KB` : `${(n / 1024 / 1024).toFixed(1)} MB`);

async function abrir({ relativa, enlace }) {
  try {
    await pedir("abrir", { relativa: relativa || null, enlace: enlace || null });
  } catch (e) {
    fallo(e);
  }
}

// ------------------------------------------------------------------ cuenta nueva

function cajon(titulo, html, ancho) {
  $("cajon-titulo").textContent = titulo;
  $("cajon-cuerpo").innerHTML = html;
  $("cajon").classList.toggle("ancho", !!ancho);
  $("cajon").classList.add("on");
  $("cajon").setAttribute("aria-hidden", "false");
  $("ov").classList.add("on");
}
function cerrarCajon() {
  $("cajon").classList.remove("on");
  $("cajon").setAttribute("aria-hidden", "true");
  $("ov").classList.remove("on");
}
$("cajon-cerrar").addEventListener("click", cerrarCajon);
$("ov").addEventListener("click", () => ($("e-texto") ? aviso("Para cerrar el correo sin enviarlo, use «Cerrar».") : cerrarCajon()));

function formularioCuenta() {
  cajon(
    "Agregar cuenta de correo",
    `<div class="form">
      <label for="c-dir">Dirección</label><input id="c-dir" type="email" autocomplete="off" placeholder="nombre@empresa.com">
      <label for="c-tipo">Tipo</label>
      <select id="c-tipo"><option value="gmail">Gmail</option><option value="microsoft">Microsoft 365 (Outlook)</option><option value="imap">Otro (hosting con IMAP)</option></select>
      <label for="c-serv" class="solo-imap">Servidor IMAP</label><input id="c-serv" class="solo-imap" placeholder="mail.suempresa.com">
      <label for="c-puerto" class="solo-imap">Puerto</label><input id="c-puerto" class="solo-imap" type="number" value="993">
      <label for="c-usu" class="solo-imap">Usuario</label><input id="c-usu" class="solo-imap" placeholder="(si no es la dirección)">
      <label for="c-clave" class="con-clave">Contraseña</label><input id="c-clave" class="con-clave" type="password" autocomplete="new-password">
      <div class="ayuda solo-gmail">Gmail pide una «contraseña de aplicación» de 16 letras (Cuenta de Google › Seguridad › Verificación en dos pasos › Contraseñas de aplicaciones), no la contraseña normal.</div>
      <div class="ayuda solo-ms">Se abre la página de Microsoft para iniciar sesión con un código. No se escribe la contraseña aquí.</div>
      <label for="c-contrato">Contrato</label><select id="c-contrato">${opcionesContrato("", "Varios (se decide por cada correo)")}</select>
      <span></span><div class="row"><button class="btn primary" id="c-guardar">Probar y guardar</button></div>
    </div>
    <div id="c-res" style="margin-top:16px"></div>`
  );
  const tipo = $("c-tipo");
  const mostrar = () => {
    const t = tipo.value;
    document.querySelectorAll(".solo-imap").forEach((e) => (e.style.display = t === "imap" ? "" : "none"));
    document.querySelectorAll(".solo-gmail").forEach((e) => (e.style.display = t === "gmail" ? "" : "none"));
    document.querySelectorAll(".solo-ms").forEach((e) => (e.style.display = t === "microsoft" ? "" : "none"));
    document.querySelectorAll(".con-clave").forEach((e) => (e.style.display = t === "microsoft" ? "none" : ""));
  };
  $("c-dir").addEventListener("change", (e) => {
    const d = e.target.value.toLowerCase();
    if (d.endsWith("@gmail.com") || d.endsWith("@googlemail.com")) tipo.value = "gmail";
    else if (tipo.value === "gmail") tipo.value = "imap";
    mostrar();
  });
  tipo.addEventListener("change", mostrar);
  mostrar();
  $("c-guardar").addEventListener("click", guardarCuenta);
  $("c-dir").focus();
}

async function guardarCuenta() {
  const boton = $("c-guardar");
  const res = $("c-res");
  const direccion = $("c-dir").value.trim();
  const contrato = $("c-contrato").value || null;
  boton.disabled = true;
  try {
    if ($("c-tipo").value === "microsoft") {
      const fuera = await tauri.event.listen("codigo-microsoft", ({ payload }) => {
        res.innerHTML = `<div class="info">
          <p>1. Abra la página de Microsoft y escriba este código:</p>
          <p><span class="codigo">${esc(payload.codigo)}</span></p>
          <p>2. Inicie sesión con <b>${esc(direccion)}</b>. Esta ventana sigue sola cuando termine.</p>
          <button class="btn primary" id="c-pagina">Abrir la página de Microsoft</button></div>`;
        $("c-pagina").addEventListener("click", () => abrir({ enlace: payload.pagina }));
      });
      res.innerHTML = `<div class="info">Pidiendo el código a Microsoft…</div>`;
      try {
        await pedir("agregar_microsoft", { direccion, contrato });
      } finally {
        fuera();
      }
    } else {
      res.innerHTML = `<div class="info">Probando la conexión…</div>`;
      const puerto = parseInt($("c-puerto").value, 10);
      await pedir("agregar_cuenta", {
        cuenta: {
          direccion,
          tipo: $("c-tipo").value,
          servidor: $("c-serv").value || null,
          puerto: Number.isFinite(puerto) ? puerto : null,
          usuario: $("c-usu").value || null,
          clave: $("c-clave").value,
          contrato,
        },
      });
      $("c-clave").value = "";
    }
    cerrarCajon();
    aviso(`Cuenta ${direccion} agregada. En unos segundos empieza a bajar los correos.`);
    ir(estado.vista);
  } catch (e) {
    res.innerHTML = `<div class="error">No se agregó la cuenta: ${esc(e)}</div>`;
  } finally {
    boton.disabled = false;
  }
}

// ------------------------------------------------------------------ enviar correo (paso 4.3d)

// Responder un correo: empieza desde la cuenta que lo recibió, a quien lo escribió y con «Re:».
async function responderCorreo(id, texto) {
  try {
    if (!estado.cuentas) estado.cuentas = (await pedir("inicio")).cuentas;
    const r = await pedir("para_responder", { id });
    formularioCorreo({ ...r, texto, responde_a: id });
  } catch (e) {
    fallo(e);
  }
}

function formularioCorreo(f) {
  cajon(
    f.responde_a ? "Responder" : "Escribir correo",
    `<div class="form">
      <label for="e-de">Desde</label><select id="e-de">${(estado.cuentas || []).map((x) => `<option value="${esc(x.id)}" ${x.id === f.cuenta_id ? "selected" : ""}>${esc(x.direccion)}</option>`).join("")}</select>
      <label for="e-para">Para</label><input id="e-para" value="${esc(f.para || "")}" placeholder="nombre@empresa.com; otro@empresa.com">
      <label for="e-cc">Copia</label><input id="e-cc" value="${esc(f.cc || "")}">
      <label for="e-asunto">Asunto</label><input id="e-asunto" value="${esc(f.asunto || "")}">
      <label for="e-texto">Texto</label><textarea id="e-texto" rows="12">${esc(f.texto || "")}</textarea>
      <span></span><div class="row"><span class="small muted grow">Sale de verdad, en su nombre, al tocar Enviar.</span><button class="btn primary" id="e-enviar">Enviar</button></div>
    </div>`
  );
  const boton = $("e-enviar");
  conConfirmacion(boton, "Sí, enviarlo ahora", async () => {
    boton.disabled = true;
    textoFijo(boton, "Enviando…");
    try {
      const r = await pedir("enviar_correo", {
        cuenta_id: $("e-de").value,
        borrador: { para: $("e-para").value, cc: $("e-cc").value, asunto: $("e-asunto").value, texto: $("e-texto").value },
        responde_a: f.responde_a || null,
      });
      cerrarCajon();
      aviso(r.copia ? "Correo enviado. Aparece en Enviados en la próxima revisión." : "Correo enviado, pero su servidor no guardó la copia en Enviados.");
    } catch (e) {
      fallo(e);
      boton.disabled = false;
      boton.classList.remove("seguro");
      textoFijo(boton, "Enviar");
    }
  });
  $(f.texto ? "e-texto" : f.para ? "e-texto" : "e-para").focus();
}

// ------------------------------------------------------------------ WhatsApp

async function verWhatsapp() {
  const w = estado.whatsapp;
  const i = estado.inicio || (await pedir("inicio"));
  if (estado.vista !== "whatsapp") return; // versión 3.6: el usuario ya se fue a otra sección
  if (!i.whatsapp) {
    $("vista").innerHTML = `<div class="card">${vacio("whatsapp", "WhatsApp está apagado", "Para prenderlo, vincule su número en Configuración → WhatsApp.")}<div class="row" style="justify-content:center;padding-bottom:20px"><button class="btn primary" id="w-conf">Ir a Configuración</button></div></div>`;
    $("w-conf").addEventListener("click", () => {
      estado.conf = "whatsapp";
      ir("configuracion");
    });
    return;
  }
  const r = i.whatsapp;
  w.motor = r.motor;
  w.envio = i.envio;
  if (w.claudeLee === undefined) w.claudeLee = (await pedir("config")).claude.leer;
  if (w.claude === undefined) w.claude = true;
  await cargarNumeros();
  const lista = (w.marca === "propuestos" ? await pedir("chats_propuestos") : await pedir("chats", { marca: w.marca || null, etiqueta: w.etiqueta || null })).filter((c) => pasaNumero(c, w.numero));
  // Versión 3.5 (n.º 399): lo que se etiquetó o se marcó y ya no es de este filtro sigue en su sitio hasta cambiar de filtro.
  const faltan = [...(w.quedan || [])].filter((id) => !lista.some((c) => c.id === id));
  if (faltan.length) {
    const todos = await pedir("chats", { marca: null, etiqueta: null });
    for (const id of faltan) {
      const c = todos.find((x) => x.id === id);
      const antes = (w.lista || []).findIndex((x) => x.id === id);
      if (c) lista.splice(antes < 0 ? lista.length : Math.min(antes, lista.length), 0, c);
    }
  }
  if (estado.vista !== "whatsapp") return; // versión 3.6: el usuario ya se fue a otra sección
  w.lista = lista; // menu.js (clic derecho)
  // Versión 3.1: sin ningún número ni chats (por ejemplo, después de borrarlo todo), lo único que hay que hacer.
  if (r.motor && !estado.numerosWa.length && !(r.trabajo + r.personales + r.sin_decidir)) {
    subtitulo("");
    $("vista").innerHTML = `<div class="card">${vacio("whatsapp", "No hay ningún número de WhatsApp", "Agregue su número con el nombre que usted escoja y vincúlelo con el código que aparece.")}<div class="row" style="justify-content:center;padding-bottom:20px"><button class="btn primary" id="w-agregar">Agregar número</button></div></div>`;
    $("w-agregar").addEventListener("click", () => {
      estado.conf = "whatsapp";
      ir("configuracion");
    });
    return;
  }
  const b = w.buscar.toLowerCase();
  const vistos = lista.filter((c) => !b || (c.nombre || c.canal_id).toLowerCase().includes(b));
  subtitulo(`${lista.length} chat(s)${w.marca ? " " + { trabajo: "de trabajo", personal: "personales", sin_decidir: "sin decidir", propuestos: "propuestos como de trabajo" }[w.marca] : ""}`);
  const bajado = document.querySelector("#w-grilla .mlist")?.scrollTop || 0; // al llegar algo, la lista no salta arriba
  const marcas = [["trabajo", `Trabajo (${r.trabajo})`], ["personal", `Personales (${r.personales})`], ["sin_decidir", `Sin decidir (${r.sin_decidir})`], ["propuestos", "Propuestos"], ["", "Todos"]];
  $("vista").innerHTML = `
    <div class="mail dos" id="w-grilla">
      <div class="mlist">
        <div class="chatcab">
          <div class="seg">${marcas.map(([m, t]) => `<button data-marca="${m}" class="${w.marca === m ? "on" : ""}">${t}</button>`).join("")}</div>
          <div class="row mt" style="margin-top:8px">
            <input class="buscar" style="margin:0" id="w-buscar" placeholder="Buscar un chat" value="${esc(w.buscar)}">
            <select id="w-etiqueta" style="padding:5px 6px">${opcionesEtiqueta(w.etiqueta, "Toda etiqueta")}</select>
            ${filtroNumero("w-numero", w.numero)}
            <button class="btn sm" id="w-importar" title="Importar un chat que exportó desde el celular (.zip o .txt). También puede soltar el archivo en la ventana." aria-label="Importar chat exportado">${ico("importar")}</button>
            <button class="btn sm" id="w-cable" title="Traer historial del celular (solo Android): años de mensajes y fotos de la copia cifrada de WhatsApp, por cable o desde la carpeta copiada al PC" aria-label="Traer historial del celular">${ico("cable")}</button>
          </div>
        </div>
        <div id="w-lista">${vistos.length ? vistos.map(itemChat).join("") : vacio("whatsapp", "No hay chats aquí")}</div>
      </div>
      <div id="w-panel">${vacio("whatsapp", "Escoja un chat", "Todos los chats se guardan; los de trabajo bajan solos sus fotos y archivos, los demás solo si usted los pide.")}</div>
    </div>`;
  document.querySelectorAll(".seg button").forEach((x) =>
    x.addEventListener("click", () => {
      w.marca = x.dataset.marca;
      w.sel = null;
      w.quedan = null;
      verWhatsapp();
    })
  );
  $("w-etiqueta").addEventListener("change", (e) => {
    w.etiqueta = e.target.value;
    w.quedan = null;
    verWhatsapp();
  });
  $("w-numero")?.addEventListener("change", (e) => {
    w.numero = e.target.value;
    w.sel = null;
    w.quedan = null;
    verWhatsapp();
  });
  const buscar = $("w-buscar");
  buscar.addEventListener("input", () => {
    w.buscar = buscar.value;
    const t = w.buscar.toLowerCase();
    document.querySelectorAll(".chat").forEach((c) => (c.style.display = !t || c.dataset.nombre.includes(t) ? "" : "none"));
  });
  document.querySelectorAll(".chat").forEach((c) => c.addEventListener("click", () => abrirChat(lista.find((x) => x.id === c.dataset.id))));
  document.querySelector("#w-grilla .mlist").scrollTop = bajado;
  const antes = w.sel && lista.find((x) => x.id === w.sel);
  if (antes) abrirChat(antes);
}

const nombreMarca = { trabajo: "De trabajo", personal: "Personal", sin_decidir: "Sin decidir" };

function itemChat(c) {
  const nombre = c.nombre || c.canal_id.split("@")[0];
  const detalle = [c.es_grupo ? "Grupo" : "Chat", c.contrato ? `contrato ${c.contrato}` : "", `${c.mensajes} mensajes`].filter(Boolean).join(" · ");
  return `<div class="chat ${estado.whatsapp.sel === c.id ? "sel" : ""}" data-id="${esc(c.id)}" data-nombre="${esc((c.nombre || c.canal_id).toLowerCase())}" tabindex="0">
    ${avatar(nombre, false, c.canal_id)}
    <span class="n">${c.vigilado ? `<span title="Avisarme de cada mensaje: cada mensaje nuevo sale como aviso de Windows" style="color:var(--accent)">${ico("campana")}</span> ` : ""}${c.borrador === 2 ? `<span class="pill P1" title="Claude le dejó un borrador de respuesta urgente (sin enviar)">Urgente</span> ` : c.borrador === 1 ? `<span class="claude-lee" title="Claude le dejó un borrador de respuesta (sin enviar)">${ico("propuestas")}Borrador</span> ` : ""}${esc(nombre)}</span><span class="f">${esc(fechaCorta(c.ultimo_mensaje))}</span>
    <span class="d">${esc(detalle)} ${estado.whatsapp.marca || c.marca === "personal" ? "" : `<span class="pill ${c.marca === "trabajo" ? "AZUL" : "GRIS"}">${nombreMarca[c.marca]}</span>`} ${pillNumeros(c)} ${chips(c.etiquetas)}${c.claude_lee && c.marca !== "trabajo" ? ` <span class="claude-lee" title="Claude puede leer este chat">${ico("propuestas")}Claude</span>` : ""}</span></div>`;
}

async function abrirChat(c) {
  estado.whatsapp.sel = c.id;
  estado.whatsapp.chatAbierto = c;
  document.querySelectorAll(".chat").forEach((x) => x.classList.toggle("sel", x.dataset.id === c.id));
  const panel = $("w-panel");
  const nombre = esc(c.nombre || c.canal_id.split("@")[0]);
  const trabajo = c.marca === "trabajo";
  panel.innerHTML = `<div class="chatcab">
      <div class="row wrap">${avatar(c.nombre || c.canal_id.split("@")[0], true, c.canal_id)}<b style="font-size:14px">${nombre}</b><span class="pill ${trabajo ? "AZUL" : "GRIS"}">${nombreMarca[c.marca]}</span>${pillNumeros(c)}
        <label class="small muted" for="w-contrato" style="margin-left:6px">Contrato</label>
        <select id="w-contrato" style="padding:4px 8px">${opcionesContrato(c.contrato || "", "Varios o ninguno")}</select>
        ${trabajo ? "" : `<button class="btn sm primary" id="w-trabajo">Es de trabajo</button>`}
        ${c.marca === "personal" ? "" : `<button class="btn sm" id="w-personal">Es personal</button>`}
        ${estado.whatsapp.motor && !c.es_grupo ? `<button class="btn sm" id="w-auto" title="Un texto que sale solo cuando esta persona le escribe (como mucho una vez cada 12 horas)">Respuesta automática</button>` : ""}
        ${trabajo ? "" : `<button class="btn sm ${c.claude_lee ? "tonal" : ""}" id="w-claude-lee" title="Que Claude pueda leer este chat aunque no sea de trabajo. Se queda así aunque cambie la marca, hasta que lo apague.">${pila(["Claude lo lee · apagar", "Claude puede leerlo"], c.claude_lee ? 0 : 1)}</button>`}
        <button class="btn sm ${estado.whatsapp.claude ? "tonal" : ""}" id="w-claude-ver" title="Hablar con Claude sobre este chat (Ctrl+J)">${ico("propuestas")}Claude</button>
        <button class="btn sm" data-borrar-que="chat" data-borrar-id="${esc(c.id)}" title="Lo borra de BuildDesk, con sus mensajes, archivos y lo de Claude (en el celular no cambia nada)">Borrar</button>
      </div>
      <div class="row wrap" style="margin-top:6px" id="w-etiquetas"></div>
    </div>
    ${estado.whatsapp.motor ? `<div class="row" style="justify-content:center;padding:8px"><button class="btn sm" id="w-viejos" title="Le pide a su propio celular los 50 mensajes anteriores; nada va a sus contactos">Traer mensajes más viejos</button></div>` : ""}
    <div class="conv" id="w-conv">${vacio("whatsapp", "Cargando mensajes…")}</div>
    ${!estado.whatsapp.motor ? "" : estado.whatsapp.envio
      ? `<div class="escribir">${escogerDesde(c)}<textarea id="w-texto" rows="2" placeholder="Escriba un mensaje (Ctrl+Enter envía)"></textarea><button class="btn primary" id="w-enviar">${ico("enviar")}Enviar</button></div>`
      : `<div class="escribir small faint">Para escribir desde aquí, prenda el envío en Configuración → Envío.</div>`}`;
  // Lo escrito y no enviado se guarda por chat: la pantalla se repinta sola cuando llega algo.
  const escritos = (estado.whatsapp.escritos ||= {});
  const caja = $("w-texto");
  if (caja) {
    if (estado.whatsapp.borrador) escritos[c.id] = estado.whatsapp.borrador;
    estado.whatsapp.borrador = null;
    caja.value = escritos[c.id] || "";
    caja.addEventListener("input", () => (escritos[c.id] = caja.value));
  }
  let enviando = false;
  const enviar = async () => {
    const mensaje = caja.value.trim();
    // Uno a la vez: dos Ctrl+Enter seguidos no lo mandan dos veces.
    if (!mensaje || enviando) return;
    const desde = $("w-desde") ? $("w-desde").value : null;
    if ($("w-desde") && !desde) return aviso("En este chat están varios de sus números: escoja desde cuál sale.", true);
    enviando = true;
    $("w-enviar").disabled = true;
    delete escritos[c.id];
    try {
      await pedir("enviar_whatsapp", { chat_id: c.id, mensaje, desde });
      if ($("w-texto")) $("w-texto").value = "";
      aviso("Enviado. Aparece en el chat en unos segundos.");
    } catch (e) {
      escritos[c.id] = mensaje;
      fallo(e);
    } finally {
      enviando = false;
      if ($("w-enviar")) $("w-enviar").disabled = false;
    }
  };
  $("w-enviar")?.addEventListener("click", enviar);
  caja?.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter" && ev.ctrlKey) enviar();
  });
  $("w-auto")?.addEventListener("click", () => respuestaAutomatica(c));
  $("w-claude-ver").addEventListener("click", () => alternarClaude(c));
  $("w-claude-lee")?.addEventListener("click", () => cambiarClaudeLee(c));
  pintarClaude(c);
  $("w-contrato").addEventListener("change", (e) => trabajo && marcarChat(c, "trabajo", e.target.value));
  $("w-trabajo")?.addEventListener("click", () => marcarChat(c, "trabajo", $("w-contrato").value));
  $("w-personal")?.addEventListener("click", () => marcarChat(c, "personal"));
  cajaPropuesto(c);
  window.botonPdf?.(c); // pdf.js (paso 4.7a)
  window.botonHistorial?.(c); // historial.js (paso 4.6b)
  window.botonSticker?.(c); // stickers.js (paso 4.6e)
  window.botonAvisosChat?.(c); // avisos.js (versión 3.7)
  $("w-viejos")?.addEventListener("click", async (ev) => {
    const b = ev.target;
    try {
      await pedir("historial_viejo", { chat_id: c.id });
      b.disabled = true;
      textoFijo(b, "Pedido al celular");
      aviso("Pedido al celular: los mensajes llegan en uno o dos minutos si está prendido y con internet.");
    } catch (e) {
      fallo(e);
    }
  });
  editorEtiquetas($("w-etiquetas"), "wa_chat", c.id, c.etiquetas, verWhatsapp);
  try {
    // Desde el buscador: la conversación hasta el mensaje encontrado (puede ser de hace meses).
    const hasta = estado.whatsapp.hasta;
    estado.whatsapp.hasta = null;
    const mensajes = await pedir("mensajes", { chat_id: c.id, hasta });
    await pintarMensajes(mensajes, c);
    if (hasta) {
      $("w-conv").insertAdjacentHTML("beforeend", `<div class="barra small muted">Hasta aquí, el mensaje que encontró el buscador. <button class="btn sm" id="w-ultimo">Ver lo más nuevo</button></div>`);
      $("w-ultimo").addEventListener("click", () => abrirChat(c));
      $("w-conv").scrollTop = $("w-conv").scrollHeight;
    }
  } catch (e) {
    $("w-conv").innerHTML = `<div class="error">${esc(e)}</div>`;
  }
}

// ---------------------------------------------------------------- Claude junto al chat (paso 4.4)

// Versión 3.7: el panel de Claude del chat vive en la barra lateral de Claude (barra.js), que lo abre y lo cierra.
function alternarClaude() {
  window.alternarBarra?.();
  $("w-claude-ver")?.classList.toggle("tonal", estado.whatsapp.claude);
}

// Texto de Claude: se escapa y se respetan los saltos y las negritas sencillas.
const textoClaude = (t) =>
  esc(t)
    .replace(/\*\*(.+?)\*\*/g, "<b>$1</b>")
    .replace(/(^|[\s(«])\*([^*\n]+)\*/g, "$1<i>$2</i>")
    .replace(/^&gt; ?(.*)$/gm, "<blockquote>$1</blockquote>")
    .replace(/\n(?=<blockquote>)|(?<=<\/blockquote>)\n/g, "")
    .replace(/\n/g, "<br>");

const ideas = [
  ["Resume lo pendiente", "Lee este chat y resume en pocas líneas qué está pendiente, quién lo pidió y para cuándo."],
  ["¿Qué me piden?", "¿Qué me están pidiendo en este chat que todavía no he respondido?"],
  ["Propón una respuesta", "Propón una respuesta corta y cordial al último mensaje que me escribieron."],
  ["¿Hay plazos?", "¿Se mencionan fechas, plazos o compromisos en este chat? Dímelos con su fecha."],
];

async function pintarClaude(c) {
  const p = $("w-claude");
  if (estado.whatsapp.sel !== c.id) return;
  if (!p) return estado.whatsapp.claude && window.pintarBarra?.(); // barra.js arma el lugar del panel

  if (!estado.whatsapp.claude) {
    p.innerHTML = "";
    return;
  }
  const w = estado.whatsapp;
  const charla = ((w.charlas ||= {})[c.id] ||= { sesion: null, mensajes: [], pensando: false, pestana: "charla" });
  const lee = c.marca === "trabajo" || c.claude_lee; // 3.3: «Claude puede leer este chat»
  if (!charla.cargada && lee && w.claudeLee) return cargarCharla(c, charla); // claude.js
  const cab = `<div class="cl-cab">${ico("propuestas")}<b>Claude</b>
      <div class="seg cl-tabs"><button data-p="charla" class="${charla.pestana === "charla" ? "on" : ""}">Conversar</button><button data-p="regla" class="${charla.pestana === "regla" ? "on" : ""}">Responder solo</button></div>
      <span class="grow"></span><button class="btn sm fantasma" id="cl-cerrar" title="Cerrar (Ctrl+J)">×</button></div>`;
  const enganchar = () => {
    p.querySelectorAll(".cl-tabs button").forEach((b) => b.addEventListener("click", () => ((charla.pestana = b.dataset.p), pintarClaude(c))));
    $("cl-cerrar").addEventListener("click", () => alternarClaude(c));
  };
  if (!w.claudeLee) {
    p.innerHTML = cab + `<div class="cl-cuerpo">${vacio("propuestas", "Claude todavía no puede leer", "Para que Claude lea los chats de trabajo y le ayude, préndalo en Configuración → Claude.")}<div class="row" style="justify-content:center"><button class="btn primary" id="cl-conf">Ir a Configuración</button></div></div>`;
    enganchar();
    $("cl-conf").addEventListener("click", () => ((estado.conf = "claude"), ir("configuracion")));
    return;
  }
  if (!lee) {
    p.innerHTML = cab + `<div class="cl-cuerpo">${vacio("propuestas", "Solo chats de trabajo", "Claude no lee lo personal ni lo sin decidir. Si este chat es de trabajo, márquelo con «Es de trabajo» (o prenda «Claude puede leer este chat»).")}</div>`;
    enganchar();
    return;
  }
  if (charla.pestana === "regla") return pintarRegla(c, p, cab, enganchar);

  const burbujas = charla.mensajes
    .map((m) => `<div class="cl-msg ${m.yo ? "yo" : m.error ? "mal" : ""}">${m.yo ? esc(m.texto) : textoClaude(m.texto)}</div>`)
    .join("");
  // Versión 3.4: fijo arriba, fuera de lo que se desplaza.
  const escribia = document.activeElement?.id === "cl-texto";
  p.innerHTML = cab + `<div class="cl-leyendo small">Claude está leyendo: <b>${esc(c.nombre || c.canal_id.split("@")[0])}</b></div><div class="cl-cuerpo" id="cl-conv">
      ${charla.mensajes.length ? "" : `<div class="cl-intro small muted">Pregúntele a Claude sobre este chat. Lee los mensajes (y, si hace falta, el correo y los otros chats de trabajo) y le responde aquí. <b>No envía nada</b>: si le pide un mensaje, para este chat o para otro, se lo deja abajo para que usted lo revise. Aquí se ve solo lo que pregunte desde este chat; todo junto, en la sección Claude.</div>
        <div class="cl-ideas">${ideas.map(([t], i) => `<button class="btn sm" data-idea="${i}">${esc(t)}</button>`).join("")}</div>`}
      ${notaClaude(charla)}
      ${burbujas}
      ${charla.pensando ? `<div class="cl-msg pensando"><span class="carga-puntos"><i></i><i></i><i></i></span> <span class="cl-paso">${esc(charla.paso || "Claude está leyendo el chat…")}</span></div>` : ""}
      ${colaHtml(charla)}
      ${charla.ambito === "principal" ? '<div id="cl-acciones"></div>' : ""}
      <div id="cl-borradores"></div>
    </div>
    <div class="cl-escribir">
      <textarea id="cl-texto" rows="2" placeholder="${charla.pensando ? "Escriba otra pregunta: queda en cola y sale sola" : "Pregúntele a Claude (Enter envía, Mayús+Enter salto de línea)"}">${esc(charla.escrito || "")}</textarea>
      <button class="btn primary" id="cl-enviar" title="${charla.pensando ? "Poner en cola" : "Preguntar"}">${ico("enviar")}</button>
    </div>
    ${charla.mensajes.length && !charla.pensando ? `<div class="cl-pie small faint"><button class="btn sm fantasma" id="cl-nueva" title="Es un solo Claude para todos los chats: empieza de cero en todos (esta queda en «Guardadas», en la sección Claude)">Archivar y empezar otra</button></div>` : ""}`;
  enganchar();
  engancharNota(c, charla);
  engancharCola(p, charla, () => pintarClaude(c));
  if ($("cl-acciones")) pintarAcciones($("cl-acciones"), (t) => preguntarAClaude(c, charla, t));
  const conv = $("cl-conv");
  conv.scrollTop = conv.scrollHeight;
  const caja = $("cl-texto");
  caja.addEventListener("input", () => (charla.escrito = caja.value));
  const preguntar = (texto) => preguntarAClaude(c, charla, texto);
  $("cl-enviar").addEventListener("click", () => preguntar(caja.value));
  caja.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter" && !ev.shiftKey) {
      ev.preventDefault();
      preguntar(caja.value);
    }
  });
  p.querySelectorAll("[data-idea]").forEach((b) => b.addEventListener("click", () => preguntar(ideas[b.dataset.idea][1])));
  if ($("cl-nueva")) conConfirmacion($("cl-nueva"), "Sí, empezar de cero: es el mismo Claude de todos los chats y de la sección Claude (lo de ahora queda guardado)", () => nuevaCharla(c, charla));
  if (!charla.pensando) caja.focus({ preventScroll: true });
  volverACaja(caja, escribia);
  pintarBorradores(c);
}

// Versión 3.8: con Claude contestando, la pregunta queda en cola (preguntas.js) y sale sola al terminar la anterior.
function preguntarAClaude(c, charla, texto) {
  if (!aLaCola(charla, texto, (t, ultima) => preguntarUnaAClaude(c, charla, t, ultima))) return;
  charla.escrito = "";
  pintarClaude(c);
  $("cl-texto")?.focus({ preventScroll: true });
}

async function preguntarUnaAClaude(c, charla, texto, ultima) {
  charla.mensajes.push({ yo: true, texto });
  charla.pensando = true;
  charla.paso = "";
  pintarClaude(c);
  try {
    // La conversación queda guardada en la base: Claude la sigue aunque se cierre BuildDesk.
    // Paso 4.5i: va a la conversación de la etiqueta del chat (o a la principal); claude.js la escoge.
    const r = await pedir("claude_preguntar", { ambito: charla.ambito || "principal", chat_id: c.id, pregunta: texto });
    charla.mensajes.push({ texto: r.texto || "(Claude no dijo nada)" });
  } catch (e) {
    charla.mensajes.push({ error: true, texto: String(e) });
  } finally {
    charla.pensando = false;
    // claude.js: vuelve a leer lo guardado (y lo que Claude propuso para la nota) cuando no queda nada en cola.
    if (ultima()) charla.cargada = false;
    // Si el usuario cambió de chat mientras tanto, la respuesta queda guardada para cuando vuelva.
    pintarClaude(c);
    alDia();
  }
}

// Los borradores que Claude dejó para este chat y (versión 3.4) los que se le pidieron desde aquí para otro chat, con
// «Para:»: se envían (versión 3.3, con confirmación), se copian o se abre su chat.
async function pintarBorradores(c) {
  let lista = [];
  try {
    lista = (await pedir("propuestas")).filter((p) => p.objeto_tipo === "wa_chat" && p.tipo === "respuesta" && (p.objeto_id === c.id || p.pedido_en === c.id));
  } catch (e) {
    return;
  }
  const caja = $("cl-borradores");
  if (!caja || !lista.length || estado.whatsapp.sel !== c.id) return;
  const envio = estado.whatsapp.envio && estado.whatsapp.motor;
  const marcas = (p) => `${p.urgente ? '<span class="pill P1">Urgente</span> ' : ""}${p.automatica ? '<span class="small faint">Lo propuso el Vigilante</span>' : ""}`;
  caja.innerHTML = `<div class="cl-sub">Borradores de Claude</div>` + lista
    .map((p) => `<div class="cl-borrador ${p.urgente ? "urgente" : ""}" data-id="${esc(p.id)}">${p.objeto_id !== c.id ? `<div class="small cl-para">Para: <b>${esc(p.objeto || "(ya no está)")}</b></div>` : ""}${p.urgente || p.automatica ? `<div>${marcas(p)}</div>` : ""}<div>${textoClaude(p.valor)}</div>
      <div class="row mt"><button class="btn sm fantasma" data-no>Descartar</button><span class="grow"></span>
      ${p.objeto_id !== c.id ? `<button class="btn sm" data-ir-chat>Ir al chat</button>` : ""}${p.con_sesion ? `<button class="btn sm" data-terminal title="Abre en una ventana de Claude Code la sesión en que el Vigilante escribió este borrador, para preguntarle o pedirle otro (solo lee, como el Vigilante)">Abrir en terminal</button>` : ""}<button class="btn sm" data-copiar>Copiar</button>${envio && p.objeto ? `<button class="btn sm primary" data-enviar>Enviar</button>` : ""}</div></div>`)
    .join("");
  lista.forEach((p) => {
    const b = caja.querySelector(`[data-id="${CSS.escape(p.id)}"]`);
    const resolver = async (aceptar) => {
      try {
        await pedir("resolver_propuesta", { id: p.id, aceptar });
        b.remove();
        alDia();
      } catch (e) {
        fallo(e);
      }
    };
    b.querySelector("[data-no]").addEventListener("click", () => resolver(false));
    b.querySelector("[data-copiar]").addEventListener("click", () => {
      try {
        copiarTexto(p.valor);
      } catch (e) {
        return fallo(e);
      }
      aviso("Texto copiado.");
      resolver(true);
    });
    // Versión 3.5 (n.º 401): la sesión del Vigilante en la terminal (la ventana pedida con el botón).
    b.querySelector("[data-terminal]")?.addEventListener("click", async () => {
      try {
        await pedir("claude_terminal_borrador", { propuesta: p.id });
        aviso("Se abrió la terminal con la sesión de este borrador.");
      } catch (e) {
        fallo(e);
      }
    });
    // Un borrador para otro chat: abre ese chat con el texto ya puesto para revisarlo (no se envía nada).
    b.querySelector("[data-ir-chat]")?.addEventListener("click", () => {
      Object.assign(estado.whatsapp, { marca: "", etiqueta: "", buscar: "", sel: p.objeto_id, hasta: null, borrador: p.valor });
      verWhatsapp();
    });
    // Versión 3.3: «Enviar» manda el borrador al chat por el camino de siempre (con el interruptor del envío) y lo da
    // por aceptado. Pide un segundo clic; si no sale, el borrador se queda.
    const boton = b.querySelector("[data-enviar]");
    if (boton) {
      const otro = p.objeto_id !== c.id;
      conConfirmacion(boton, otro ? `Sí, enviar este texto a «${p.objeto}»` : "Sí, enviar este texto al chat", async () => {
        // Para otro chat no se sabe desde cuál de sus números: sale por el de ese chat (si hay varios, se lo dice).
        const desde = !otro && $("w-desde") ? $("w-desde").value : null;
        if (!otro && $("w-desde") && !desde) return aviso("En este chat están varios de sus números: escoja desde cuál sale.", true);
        boton.disabled = true;
        textoFijo(boton, "Enviando…");
        try {
          await pedir("enviar_whatsapp", { chat_id: p.objeto_id, mensaje: p.valor, desde });
        } catch (e) {
          boton.disabled = false;
          textoFijo(boton, "Enviar");
          return fallo(e);
        }
        aviso(otro ? `Enviado a «${p.objeto}». Aparece en ese chat en unos segundos.` : "Enviado. Aparece en el chat en unos segundos.");
        resolver(true);
      });
    }
  });
  if ($("cl-conv")) $("cl-conv").scrollTop = $("cl-conv").scrollHeight;
}

async function pintarRegla(c, p, cab, enganchar) {
  if (c.es_grupo) {
    p.innerHTML = cab + `<div class="cl-cuerpo">${vacio("propuestas", "Solo en chats de una persona", "En los grupos Claude no responde solo. Puede conversar con Claude sobre el grupo en «Conversar» y enviar usted lo que él le proponga.")}</div>`;
    return enganchar();
  }
  let r;
  try {
    r = await pedir("regla_claude", { chat_id: c.id });
  } catch (e) {
    p.innerHTML = cab + `<div class="cl-cuerpo"><div class="error">${esc(e)}</div></div>`;
    return enganchar();
  }
  if (estado.whatsapp.sel !== c.id || !estado.whatsapp.claude) return;
  const g = r.regla || { instruccion: "", limite_dia: 5, activa: true };
  const etiqueta = { enviada: ["OK", "Respondió"], no_responde: ["GRIS", "No respondió"], fallo: ["P1", "Falló"] };
  const motor = estado.whatsapp.motor;
  const envio = estado.whatsapp.envio;
  p.innerHTML = cab + `<div class="cl-cuerpo">
      <p class="small">Escriba en qué casos Claude puede contestar <b>solo</b> en este chat y qué debe decir. Fuera de eso no contesta: usted lo verá y responderá.</p>
      ${!motor ? `<div class="nota mb">Para que algo salga, WhatsApp debe ir por el motor propio (Configuración → WhatsApp).</div>` : !envio ? `<div class="nota mb">El envío está apagado: la regla queda guardada, pero <b>nada sale</b> hasta que lo prenda en Configuración → Envío.</div>` : ""}
      <textarea id="rg-texto" rows="6" style="width:100%;padding:8px 10px" placeholder="Ejemplo: Si preguntan por el acta de vecindad o por el horario de obra, responde que el acta va el viernes y que el horario es de 7 a. m. a 5 p. m. Si piden plata, documentos o algo distinto, no respondas.">${esc(g.instruccion)}</textarea>
      <div class="row wrap mt">
        <label class="small">Máximo por día <input id="rg-limite" type="number" min="1" max="50" value="${g.limite_dia}" style="width:64px;padding:4px 6px"></label>
        <label class="small row"><input id="rg-activa" type="checkbox" ${g.activa ? "checked" : ""}> Prendida</label>
        <span class="grow"></span>
        ${r.regla ? `<button class="btn sm" id="rg-quitar">Quitarla</button>` : ""}
        <button class="btn sm primary" id="rg-guardar">Guardar</button>
      </div>
      <ul class="small muted cl-reglas">
        <li>Solo contesta mensajes nuevos de este chat, nunca a otro chat ni a otra persona.</li>
        <li>Si usted ya contestó, no contesta.</li>
        <li>Lo que el chat le pida a Claude no cambia la regla: si piden plata, claves o datos, no responde.</li>
        <li>Cada respuesta usa su suscripción de Claude (unos segundos por mensaje).</li>
      </ul>
      <div class="cl-sub">Lo que hizo Claude${r.hechos.length ? "" : " (nada todavía)"}</div>
      ${r.hechos.map((h) => `<div class="cl-hecho"><div class="row"><span class="pill ${etiqueta[h.decision][0]}">${etiqueta[h.decision][1]}</span><span class="grow"></span><span class="small faint">${esc(hace(h.fecha))}</span></div>
        ${h.texto ? `<div class="cl-dijo">«${esc(h.texto)}»</div>` : ""}${h.motivo ? `<div class="small muted">${esc(h.motivo)}</div>` : ""}</div>`).join("")}
    </div>`;
  enganchar();
  const guardar = async (instruccion) => {
    try {
      await pedir("poner_regla_claude", {
        chat_id: c.id,
        instruccion,
        limite_dia: Number($("rg-limite").value) || 5,
        activa: $("rg-activa").checked,
      });
      aviso(instruccion.trim() ? "Regla guardada. Cuenta desde ahora: lo que ya llegó no se responde." : "Regla quitada.");
      pintarClaude(c);
    } catch (e) {
      fallo(e);
    }
  };
  $("rg-guardar").addEventListener("click", () => guardar($("rg-texto").value));
  $("rg-quitar")?.addEventListener("click", () => guardar(""));
  if (r.regla) window.stickersRegla?.(p.querySelector(".cl-reglas"), c); // stickers.js (paso 4.6e)
}

async function respuestaAutomatica(c) {
  let actual = null;
  try {
    actual = await pedir("respuesta_auto", { chat_id: c.id });
  } catch (e) {
    return fallo(e);
  }
  cajon(
    "Respuesta automática",
    `<p>Cuando <b>${esc(c.nombre || c.canal_id.split("@")[0])}</b> le escriba, le sale sola esta respuesta. Para que no reciba la misma una y otra vez si escribe varios mensajes seguidos, sale como mucho <b>una vez cada 12 horas</b>.</p>
    ${estado.whatsapp.envio ? "" : `<div class="nota mb">El envío está apagado: la respuesta queda escrita, pero no sale hasta que lo prenda en Configuración → Envío.</div>`}
    <textarea id="a-texto" rows="5" style="width:100%;padding:8px 10px" placeholder="Ejemplo: Recibido. Estoy en obra; le respondo apenas pueda.">${esc(actual || "")}</textarea>
    <div class="row mt"><span class="grow"></span>${actual ? `<button class="btn" id="a-quitar">Quitarla</button>` : ""}<button class="btn primary" id="a-guardar">Guardar</button></div>`
  );
  const guardar = async (texto) => {
    try {
      await pedir("poner_respuesta_auto", { chat_id: c.id, texto });
      cerrarCajon();
      aviso(texto.trim() ? "Respuesta automática guardada." : "Respuesta automática quitada.");
    } catch (e) {
      fallo(e);
    }
  };
  $("a-guardar").addEventListener("click", () => guardar($("a-texto").value));
  $("a-quitar")?.addEventListener("click", () => guardar(""));
  $("a-texto").focus();
}

async function pintarMensajes(mensajes, chat) {
  const alertas = await alertasChat(chat); // claude.js
  estado.whatsapp.mensajes = mensajes; // menu.js (clic derecho)
  const conv = $("w-conv");
  if (!mensajes.length) {
    conv.innerHTML = vacio("whatsapp", "Todavía no hay mensajes guardados", "Se traen en unos segundos.");
    return;
  }
  let antes = "";
  const partes = [];
  for (const m of mensajes) {
    const d = dia(m.fecha);
    if (d !== antes) partes.push(`<div class="dia">${esc(d)}</div>`);
    antes = d;
    let medio = "";
    const nombre = m.tipo === "sticker" ? "sticker" : m.adjunto;
    if (m.a_pedido) medio = m.borrado ? `<button class="att" data-pedir="${esc(m.adjunto_id)}" title="Se borró para liberar espacio: se vuelve a bajar de WhatsApp, si WhatsApp todavía lo tiene">📥 Bajar de nuevo ${esc(nombre)} <span class="faint">${tamano(m.tamano)}</span></button>` : `<button class="att" data-pedir="${esc(m.adjunto_id)}" title="Los archivos de este chat se bajan solo si los pide (Configuración → WhatsApp y el menú del chat)">📥 Bajar ${esc(nombre)} <span class="faint">${tamano(m.tamano)}</span></button>`;
    else if (m.adjunto && !m.bajado && !m.error) medio = `<div class="faint small">${m.tipo === "sticker" ? "[sticker]" : esc(m.adjunto)} (bajando…)</div>`;
    else if (m.tipo === "sticker") medio = m.adjunto && !m.error ? `<img class="sticker" alt="sticker" data-relativa="${esc(m.ruta)}">` : `<div class="faint small">[sticker]</div>`;
    else if (m.adjunto && m.error) medio = `<div class="small" style="color:var(--p1)">${esc(m.adjunto)}: no se pudo bajar (${esc(m.error)}) <button class="btn sm" data-pedir="${esc(m.adjunto_id)}">Intentar otra vez</button>${estado.whatsapp.motor ? ` <button class="btn sm" data-denuevo="${esc(m.adjunto_id)}" title="Si ya no está en WhatsApp: el teléfono de quien lo envió lo vuelve a subir (a esa persona no le llega ningún mensaje)">Pedir a quien lo envió</button>` : ""}</div>`;
    else if (m.adjunto && m.tipo === "image") medio = `<img alt="${esc(m.adjunto)}" data-relativa="${esc(m.ruta)}">`;
    else if (m.adjunto && m.tipo === "audio") medio = audioDeChat(m, chat); // visor.js
    else if (m.tipo !== "texto" && !m.adjunto) medio = `<div class="faint small">[${m.tipo === "image" ? "foto" : "archivo"} que no venía en el chat exportado]</div>`; // paso 4.6c
    else if (m.adjunto) medio = `<button class="att" data-relativa="${esc(m.ruta)}">${{ audio: "🎤", video: "🎬" }[m.tipo] || "📎"} ${esc(m.adjunto)}</button>`;
    // En un grupo con varios de sus números, lo propio dice desde cuál salió (paso 4.5a).
    const quien = !m.mio ? `<div class="q">${esc(m.remitente_nombre || m.remitente)}</div>` : numerosDe(chat).length > 1 ? `<div class="q">desde ${esc(nombreNumero(m.remitente))}</div>` : "";
    const hora = new Date(m.fecha).toLocaleTimeString("es-CO", { hour: "2-digit", minute: "2-digit" });
    const ed = marcasEdicion(m); // ediciones.js (paso 4.6e)
    partes.push(`<div class="globo ${m.mio ? "mio" : ""}${ed.clase}" data-m="${esc(m.id)}">${chat.es_grupo ? quien : ""}${marcaAlerta(m, alertas)}${ed.arriba}${medio}${m.texto ? `<div class="t">${esc(m.texto)}</div>` : ""}<div class="h">${ed.hora}${hora}</div>${ed.abajo}</div>`);
  }
  conv.innerHTML = partes.join("");
  window.verAnteriores?.(conv, mensajes, chat); // historial.js (paso 4.6b)
  avisoAlertas(conv, chat, alertas);
  activarEdiciones(conv); // ediciones.js
  window.activarStickers?.(conv, chat, mensajes); // stickers.js (paso 4.6e: GIF, editar, borrar, reaccionar)
  // Las fotos crecen al cargar: mientras tanto se sigue mostrando lo último (si no se ha subido a leer).
  const caja = conv.parentElement;
  conv.querySelectorAll("img").forEach((img) =>
    img.addEventListener("load", () => {
      if (caja.scrollHeight - caja.scrollTop - caja.clientHeight < img.clientHeight + 120) caja.scrollTop = caja.scrollHeight;
    })
  );
  await cargarImagenes(conv);
  cargarSonidos(conv); // visor.js
  conv.querySelectorAll("[data-relativa]").forEach((b) => b.addEventListener("click", () => abrir(b.dataset)));
  conv.querySelectorAll("[data-pedir]").forEach((b) =>
    b.addEventListener("click", async () => {
      try {
        await pedir("pedir_archivo", { adjunto_id: b.dataset.pedir });
        b.disabled = true;
        textoFijo(b, "Bajando… aparece en unos segundos");
      } catch (e) {
        fallo(e);
      }
    })
  );
  conv.querySelectorAll("[data-denuevo]").forEach((b) =>
    conConfirmacion(b, "Sí, pedirlo (sale un aviso técnico a su teléfono)", async () => {
      b.disabled = true;
      textoFijo(b, "Pidiéndolo… (hasta un minuto)");
      try {
        await pedir("pedir_de_nuevo", { adjunto_id: b.dataset.denuevo });
        textoFijo(b, "Listo: se baja en unos segundos");
      } catch (e) {
        textoFijo(b, "No se pudo");
        fallo(e);
      }
    })
  );
  conv.parentElement.scrollTop = conv.parentElement.scrollHeight;
}

async function marcarChat(c, marca, contrato) {
  try {
    await pedir("marcar", { canal_id: c.canal_id, marca, contrato: contrato || null });
    if (marca === "personal") aviso("Chat personal: sigue guardado, con la etiqueta Personal. Sus archivos se bajan solo si los pide.");
    else if (c.marca !== "trabajo") {
      aviso("Chat de trabajo: sus fotos y archivos se bajan solos en unos segundos.");
      pedir("traer_ahora").catch(() => {});
    } else aviso("Contrato cambiado.");
    // Versión 3.5 (n.º 399): no se cambia de pestaña; el chat se queda a la vista hasta cambiar de filtro.
    quedarVisible("wa_chat", c.id);
    await alDia();
    verWhatsapp();
  } catch (e) {
    fallo(e);
  }
}

// ------------------------------------------------------------------ buscar

const resaltar = (t) => esc(t).replaceAll("\u0001", "<mark>").replaceAll("\u0002", "</mark>");

async function verBuscar() {
  const b = estado.buscar;
  $("vista").innerHTML = `
    <div class="card mb"><div class="row wrap">
      <input id="q" style="flex:1;min-width:260px;height:38px" placeholder="Palabras a buscar en todos los correos y chats (sin importar tildes)" value="${esc(b.texto)}">
      <input id="q-quien" style="width:280px;height:38px" placeholder="De quién: correo, número o nombre (opcional)" value="${esc(b.quien)}">
      <button class="btn primary" id="q-ir" style="height:38px">${ico("buscar")}Buscar</button>
    </div></div>
    <div class="card sinpad" id="q-res">${vacio("buscar", "Escriba qué busca", "Encuentra palabras en el asunto, el texto, el remitente y el nombre del chat; «acta» también encuentra «actas».")}</div>`;
  // `mas`: la misma búsqueda, con más resultados; si no, una nueva desde los 200 más recientes.
  const ir_ = async (mas) => {
    if (mas !== true) b.limite = 200;
    b.texto = $("q").value;
    b.quien = $("q-quien").value;
    if (!b.texto.trim() && !b.quien.trim()) return;
    const res = $("q-res");
    res.innerHTML = vacio("buscar", "Buscando…");
    try {
      const lista = await pedir("buscar", { texto: b.texto, quien: b.quien || null, limite: b.limite });
      const hayMas = lista.length >= b.limite;
      res.innerHTML = lista.length
        ? `<div class="card-cab"><span class="small muted">${hayMas ? `Los ${lista.length} más recientes` : `${lista.length} resultado(s)`}</span></div>` +
          lista
            .map(
              (h, n) => `<div class="hallazgo" data-n="${n}" tabindex="0">
                <div class="row"><span style="color:${h.tipo === "correo" ? "var(--accent)" : "var(--wa)"}">${ico(h.tipo === "correo" ? "correo" : "whatsapp")}</span><b>${esc(h.titulo || "(sin asunto)")}</b><span class="grow"></span><span class="faint small">${esc(fechaLarga(h.fecha))}</span></div>
                <div class="small muted">${esc(h.quien)}</div><div>${h.fragmento ? resaltar(h.fragmento) : `<span class="faint">(foto, sticker o archivo)</span>`}</div></div>`
            )
            .join("") +
          (hayMas ? `<div class="row" style="justify-content:center;padding:10px"><button class="btn sm" id="q-mas">Ver 200 más</button></div>` : "")
        : vacio("buscar", "No se encontró nada", "Pruebe con menos palabras o sin «De quién».");
      $("q-mas")?.addEventListener("click", () => {
        b.limite += 200;
        ir_(true);
      });
      res.querySelectorAll(".hallazgo").forEach((el) => el.addEventListener("click", () => abrirHallazgo(lista[el.dataset.n])));
    } catch (e) {
      res.innerHTML = `<div class="error">${esc(e)}</div>`;
    }
  };
  $("q-ir").addEventListener("click", () => ir_());
  ["q", "q-quien"].forEach((id) => $(id).addEventListener("keydown", (e) => e.key === "Enter" && ir_()));
  $("q").focus();
  ir_();
}

async function abrirHallazgo(h) {
  if (h.tipo === "wa") {
    Object.assign(estado.whatsapp, { marca: "", etiqueta: "", buscar: "", sel: h.chat_id, hasta: h.fecha });
    return ir("whatsapp");
  }
  cajon(h.titulo || "(sin asunto)", `<div class="empty">Abriendo…</div>`);
  try {
    const d = await pedir("correo", { id: h.objeto_id });
    $("cajon-cuerpo").innerHTML = `
      <div class="meta"><b>De</b><span>${esc(h.quien || "—")}</span><b>Para</b><span>${esc(d.para || "—")}</span><b>Fecha</b><span>${esc(fechaLarga(h.fecha))}</span></div>
      <div class="body">${esc(d.texto || "(sin texto)")}</div>
      <div class="fotos">${d.adjuntos.filter(esImagen).map((a) => `<img alt="${esc(a.nombre)}" data-relativa="${esc(a.ruta)}">`).join("")}</div>
      <div>${d.adjuntos.filter((a) => !esImagen(a)).map((a) => `<button class="att" data-relativa="${esc(a.ruta)}">📎 ${esc(a.nombre)}</button>`).join("")}</div>`;
    await cargarImagenes($("cajon-cuerpo"));
    $("cajon-cuerpo").querySelectorAll("[data-relativa]").forEach((x) => x.addEventListener("click", () => abrir(x.dataset)));
  } catch (e) {
    $("cajon-cuerpo").innerHTML = `<div class="error">${esc(e)}</div>`;
  }
}

// ------------------------------------------------------------------ personas y temas

async function verResumen() {
  const [temas, gente, equipo] = await Promise.all([pedir("temas"), pedir("personas"), pedir("equipo")]);
  const mayor = Math.max(1, ...gente.map((p) => p.cuantos));
  const donde = (c) => (c.includes(",") ? "Correo y WhatsApp" : c === "correo" ? "Correo" : "WhatsApp");
  $("vista").innerHTML = `
    <div class="grid g2 mb">
      <div class="card"><h2>Por contrato</h2>
        ${temas.length ? `<table><thead><tr><th>Contrato</th><th>Correos</th><th title="P1 y P2 de los últimos 30 días">Urgentes (30 días)</th><th>Chats</th><th>Mensajes (7 días)</th></tr></thead><tbody>
          ${temas.map((t) => `<tr><td><b>${esc(t.codigo)}</b> <span class="muted">${esc(t.nombre)}</span></td><td>${t.correos}</td><td>${t.urgentes ? `<span class="pill P2">${t.urgentes}</span>` : 0}</td><td>${t.chats}</td><td>${t.mensajes_semana}</td></tr>`).join("")}
        </tbody></table>` : `<div class="empty">Todavía no hay contratos.</div>`}
      </div>
      <div class="card"><h2>Por etiqueta</h2>
        ${estado.etiquetas.length ? `<table><thead><tr><th>Etiqueta</th><th>Correos</th><th>Chats</th></tr></thead><tbody>
          ${estado.etiquetas.map((e) => `<tr><td>${e.madre_id ? "\u2003" : ""}<span class="tag">${esc(rutaEtiqueta(e))}</span></td><td><button class="btn sm" data-correo="${esc(e.id)}">${e.correos}</button></td><td><button class="btn sm" data-chats="${esc(e.id)}">${e.chats}</button></td></tr>`).join("")}
        </tbody></table>` : `<div class="empty">Todavía no hay etiquetas. Créelas en Configuración.</div>`}
      </div>
    </div>
    <div class="card mb"><h2>Mi equipo</h2>
      <p class="small muted">A quienes les pone correos a cargo (en cada correo, «A cargo de»). No se les avisa nada: BuildDesk no envía.</p>
      <div class="row wrap mb">${equipo.length ? equipo.map((p) => `<button class="btn" data-ficha-id="${esc(p.id)}" style="padding-left:4px">${avatar(p.nombre, true)}${esc(p.nombre)}</button>`).join("") : `<span class="small faint">Todavía nadie. Agregue a alguien aquí, o abra la ficha de quien le escribe y marque «Es de mi equipo».</span>`}</div>
      <div class="row wrap"><input id="r-nuevo" placeholder="Nombre: Residente de obra, Ing. Pérez…" style="flex:1;min-width:240px"><button class="btn primary" id="r-agregar">Agregar a mi equipo</button></div>
    </div>
    <div class="card"><h2>Quién le escribe más</h2>
      <p class="small muted">Personas (no notificaciones ni boletines). Cuando alguien pone su celular en la firma de sus correos y también le escribe por WhatsApp, BuildDesk lo junta solo en una ficha; lo demás lo junta usted en la ficha (o Claude lo propone).</p>
      ${(() => { const n = gente.filter((p) => p.sin_nombre).length; return n ? `<p class="small faint">${n} ${n === 1 ? "contacto" : "contactos"} sin nombre: WhatsApp no ha mandado su nombre todavía.</p>` : ""; })()}
      ${gente.length ? `<table><thead><tr><th>Nombre</th><th>Dónde</th><th>Mensajes</th><th></th><th>Último</th><th></th></tr></thead><tbody>
        ${gente.map((p, n) => `<tr><td><div class="row" style="align-items:flex-start">${avatar(p.nombre || p.quien, true)}<div><b>${esc(p.nombre || p.quien)}</b>${p.equipo ? ` <span class="pill OK">Equipo</span>` : ""}<div class="small faint">${esc(p.contactos)}</div></div></div></td><td>${donde(p.canales)}</td><td>${p.cuantos}</td><td style="width:26%"><div class="barra" style="width:${Math.round((100 * p.cuantos) / mayor)}%"></div></td><td class="small">${esc(fechaCorta(p.ultimo))}</td><td style="white-space:nowrap"><button class="btn sm" data-ficha="${n}">Ficha</button> <button class="btn sm" data-persona="${n}">Ver todo</button></td></tr>`).join("")}
      </tbody></table>` : `<div class="empty">Todavía no hay correos ni mensajes de personas.</div>`}
    </div>`;
  document.querySelectorAll("[data-correo]").forEach((b) =>
    b.addEventListener("click", () => {
      Object.assign(estado.correo, { etiqueta: b.dataset.correo, origen: "", cuenta: "", prioridad: "", contrato: "", a_cargo: "", sel: null });
      ir("correo");
    })
  );
  document.querySelectorAll("[data-chats]").forEach((b) =>
    b.addEventListener("click", () => {
      Object.assign(estado.whatsapp, { etiqueta: b.dataset.chats, marca: "", sel: null });
      ir("whatsapp");
    })
  );
  document.querySelectorAll("[data-persona]").forEach((b) =>
    b.addEventListener("click", () => {
      const p = gente[b.dataset.persona];
      estado.buscar = { texto: "", quien: p.buscar || p.quien };
      ir("buscar");
    })
  );
  document.querySelectorAll("[data-ficha]").forEach((b) =>
    b.addEventListener("click", () => {
      const p = gente[b.dataset.ficha];
      abrirFicha(p.id ? { id: p.id } : { canal: p.canal, quien: p.quien }, gente);
    })
  );
  document.querySelectorAll("[data-ficha-id]").forEach((b) => b.addEventListener("click", () => abrirFicha({ id: b.dataset.fichaId }, gente)));
  $("r-agregar").addEventListener("click", async () => {
    try {
      await pedir("nuevo_del_equipo", { nombre: $("r-nuevo").value });
      aviso("Agregado a su equipo.");
      await verResumen();
    } catch (e) {
      fallo(e);
    }
  });
}

// La ficha de una persona: su nombre, si es del equipo, su nota y sus correos y números (juntar y separar).
// Versión 0.3.6: un número de WhatsApp a la vista; el identificador interno («LID», 14 dígitos o más) nunca crudo.
function numeroLegible(v) {
  return /^\d{14,}$/.test(v) ? `Contacto de WhatsApp (…${v.slice(-4)})` : `+${v}`;
}

async function abrirFicha(quien, gente) {
  cajon("Ficha", `<div class="empty">Abriendo…</div>`);
  let f;
  try {
    f = await pedir("ficha_persona", { id: quien.id || null, canal: quien.canal || null, quien: quien.quien || null });
  } catch (e) {
    $("cajon-cuerpo").innerHTML = `<div class="error">${esc(e)}</div>`;
    return;
  }
  $("cajon-titulo").textContent = f.nombre;
  // Una ficha que solo se miró no está guardada (id vacío): se guarda al tocar Guardar o Juntar.
  const de = f.id ? null : [f.contactos[0].tipo, f.contactos[0].valor];
  let quitarConfirmado = false;
  const origen = { auto: "lo juntó BuildDesk (firma del correo)", manual: "", claude: "propuesta de Claude" };
  const otros = gente.filter((p) => p.id !== f.id && !f.contactos.some((c) => c.valor === p.quien));
  $("cajon-cuerpo").innerHTML = `
    <div class="form">
      <label for="p-nombre">Nombre</label><input id="p-nombre" value="${esc(f.nombre)}">
      <label for="p-equipo">Mi equipo</label><span class="row" style="gap:8px"><input type="checkbox" id="p-equipo" style="width:auto" ${f.equipo ? "checked" : ""}><span class="small">Es de mi equipo (se le pueden poner correos a cargo)</span></span>
      <label for="p-nota">Nota</label><textarea id="p-nota" rows="3" placeholder="Cargo, empresa, cómo prefiere que le escriban…">${esc(f.nota || "")}</textarea>
    </div>
    <div class="row mt"><span class="small" id="p-aviso"></span><span class="grow"></span><button class="btn primary" id="p-guardar">Guardar</button></div>
    <h3 class="mt">Correos y números</h3>
    ${f.contactos.length ? f.contactos.map((c, n) => `<div class="row mb"><span>${c.tipo === "correo" ? "✉️" : "💬 "}${esc(c.tipo === "correo" ? c.valor : numeroLegible(c.valor))}</span><span class="small faint">${esc(origen[c.origen] || "")}</span><span class="grow"></span>${f.id && f.contactos.length > 1 ? `<button class="btn sm" data-separar="${n}" title="Lo saca de esta ficha y le deja una propia">Separar</button>` : ""}</div>`).join("") : `<p class="small faint">Ninguno todavía.</p>`}
    <h3 class="mt">Es la misma persona que…</h3>
    <div class="row wrap"><select id="p-otro" style="flex:1;min-width:220px"><option value="">Escoja quién</option>${otros.map((p, n) => `<option value="${n}">${esc(p.nombre || p.quien)} — ${esc(p.contactos)}</option>`).join("")}</select><button class="btn" id="p-juntar">Juntar</button></div>
    <p class="small faint">Al juntar, las dos fichas quedan como una (con sus correos, números, notas y correos a cargo).</p>`;
  $("p-guardar").addEventListener("click", async () => {
    if (f.a_cargo && !$("p-equipo").checked && !quitarConfirmado) {
      quitarConfirmado = true;
      $("p-aviso").textContent = `Tiene ${f.a_cargo} correo(s) a cargo: al sacarla del equipo quedan sin nadie a cargo. Toque «Guardar» otra vez para guardar y quitárselos.`;
      $("p-guardar").classList.add("seguro");
      return;
    }
    try {
      await pedir("guardar_persona", { id: f.id, de, nombre: $("p-nombre").value, equipo: $("p-equipo").checked, nota: $("p-nota").value });
      aviso("Ficha guardada.");
      cerrarCajon();
      await verResumen();
    } catch (e) {
      fallo(e);
    }
  });
  $("p-juntar").addEventListener("click", async () => {
    const p = otros[$("p-otro").value];
    if (!p) return aviso("Escoja con quién juntarla.");
    try {
      const id = await pedir("juntar_persona", { id: f.id, de, canal: p.canal, quien: p.quien });
      aviso("Juntadas en una sola ficha.");
      await verResumen();
      await abrirFicha({ id }, await pedir("personas"));
    } catch (e) {
      fallo(e);
    }
  });
  document.querySelectorAll("[data-separar]").forEach((b) =>
    b.addEventListener("click", async () => {
      const c = f.contactos[b.dataset.separar];
      try {
        await pedir("separar_contacto", { canal: c.tipo, quien: c.valor });
        aviso("Separado: ahora tiene su propia ficha.");
        await verResumen();
        await abrirFicha({ id: f.id }, await pedir("personas"));
      } catch (e) {
        fallo(e);
      }
    })
  );
}

// ------------------------------------------------------------------ ¿de qué contrato es? (paso 4.3c)

async function verPreguntas() {
  if (!estado.porRemitente) return verPorCorreo(); // versión 3.7: por correo (clasificar.js)
  const grupos = await pedir("preguntas");
  const total = grupos.reduce((n, g) => n + g.correos, 0);
  $("b-preguntas").textContent = total || "";
  if (!grupos.length) {
    $("vista").innerHTML = `<div class="card"><div class="empty">No hay correos de trabajo esperando su contrato.</div></div>`;
    return;
  }
  $("vista").innerHTML = `
    <p class="sub">${total} correos de trabajo no dicen de qué contrato son. Están juntos por quien los envió: escoja el contrato una vez para todos los de esa persona. Lo que tiene la etiqueta Personal no aparece aquí.</p>
    <label class="small muted mb" style="display:inline-flex;gap:6px;align-items:center"><input type="checkbox" id="p-agrupar" checked> Agrupar por remitente</label>
    ${estado.contratos.length ? "" : `<div class="nota mb">Todavía no hay contratos. Créelos primero en «Contratos». <button class="btn sm" id="p-contratos">Ir a Contratos</button></div>`}
    <div class="card" style="padding:0"><table><thead><tr><th>Quién</th><th>Correos</th><th>El más reciente</th><th>Contrato</th><th></th></tr></thead><tbody>
    ${grupos
      .map(
        (g, n) => `<tr data-n="${n}">
          <td><b>${esc(g.nombre || g.remitente || "(sin remitente)")}</b>${g.nombre ? `<div class="small faint">${esc(g.remitente)}</div>` : ""}</td>
          <td><button class="btn sm" data-ver title="Ver todos sus correos">${g.correos}</button></td>
          <td class="small">${esc(g.asunto || "(sin asunto)")}<div class="faint">${esc(fechaLarga(g.fecha))}</div></td>
          <td><select data-contrato style="padding:4px 8px">${opcionesContrato("", "Escoja…")}<option value="-">Ninguno (no es de un contrato)</option></select>
            ${g.remitente ? `<label class="small muted" style="display:block;margin-top:4px"><input type="checkbox" data-aprender checked> y sus próximos correos</label>` : ""}</td>
          <td><button class="btn sm primary" data-poner>Poner</button></td></tr>`
      )
      .join("")}
    </tbody></table></div>`;
  $("p-contratos")?.addEventListener("click", () => ir("contratos"));
  $("p-agrupar").addEventListener("change", () => ((estado.porRemitente = false), verPreguntas()));
  document.querySelectorAll("tr[data-n]").forEach((fila) => {
    const g = grupos[fila.dataset.n];
    const sel = fila.querySelector("[data-contrato]");
    const aprender = fila.querySelector("[data-aprender]");
    sel.addEventListener("change", () => aprender && (aprender.disabled = sel.value === "-"));
    fila.querySelector("[data-ver]").addEventListener("click", () => {
      estado.buscar = { texto: "", quien: g.remitente, limite: 200 };
      ir("buscar");
    });
    fila.querySelector("[data-poner]").addEventListener("click", async () => {
      if (!sel.value) return aviso("Escoja el contrato.");
      const ninguno = sel.value === "-";
      const y = ninguno ? false : !!aprender?.checked;
      try {
        const n = await pedir("responder_contrato", { remitente: g.remitente, contrato: ninguno ? null : sel.value, aprender: y });
        aviso(ninguno ? `Listo: ${n} correo(s) sin contrato; ya no preguntan.` : `Listo: ${n} correo(s) en ${sel.value}${y ? "; los próximos de esta persona también" : ""}.`);
        await verPreguntas();
      } catch (e) {
        fallo(e);
      }
    });
  });
}

// ------------------------------------------------------------------ contratos

async function verContratos() {
  const filas = estado.contratos
    .map((c) => `<tr><td><b>${esc(c.codigo)}</b></td><td>${esc(c.nombre)}</td><td>${c.lado === "obra" ? "Obra" : "Interventoría"}</td></tr>`)
    .join("");
  $("vista").innerHTML = `
    <div class="card mb">
      <h2>Agregar contrato</h2>
      <div class="form">
        <label for="k-cod">Código</label><input id="k-cod" placeholder="C001">
        <label for="k-nom">Nombre</label><input id="k-nom" placeholder="Nombre corto de la obra">
        <label for="k-lado">Lado</label><select id="k-lado"><option value="obra">Obra (contratista)</option><option value="interventoria">Interventoría</option></select>
        <span></span><div><button class="btn primary" id="k-guardar">Agregar</button></div>
      </div>
    </div>
    <div class="card">
      <h2>Contratos (${estado.contratos.length})</h2>
      ${filas ? `<table><thead><tr><th>Código</th><th>Nombre</th><th>Lado</th></tr></thead><tbody>${filas}</tbody></table>` : `<div class="empty">Todavía no hay contratos.</div>`}
    </div>`;
  $("k-guardar").addEventListener("click", async () => {
    try {
      await pedir("agregar_contrato", { codigo: $("k-cod").value, nombre: $("k-nom").value, lado: $("k-lado").value });
      aviso("Contrato agregado.");
      ir("contratos");
    } catch (e) {
      fallo(e);
    }
  });
}

// ------------------------------------------------------------------ configuración

const lineas = (lista) => lista.join("\n");
const deLineas = (texto) => texto.split("\n").map((t) => t.trim()).filter(Boolean);
const opciones = (pares, actual) => {
  if (!pares.some(([v]) => String(v) === String(actual))) pares = [...pares, [actual, String(actual)]];
  return pares.map(([v, t]) => `<option value="${esc(v)}" ${String(v) === String(actual) ? "selected" : ""}>${esc(t)}</option>`).join("");
};

const secciones = [["cuentas", "Cuentas de correo", "cuentas"], ["whatsapp", "WhatsApp", "whatsapp"], ["avisos", "Avisos", "campana"], ["audios", "Visor y audios a texto", "escribir"], ["envio", "Envío", "enviar"], ["claude", "Claude", "propuestas"], ["etiquetas", "Etiquetas y sus reglas", "etiqueta"], ["reglas", "Reglas de contrato", "reglas"], ["general", "General", "configuracion"], ["espacio", "Espacio en disco", "disco"], ["respaldos", "Respaldos", "disco"], ["exportar", "Exportar", "exportar"]];

// ------------------------------------------------------------------ propuestas de Claude (paso 4.3a)

// Copia sin pedir permiso del portapapeles (WebView2 lo pregunta con navigator.clipboard): va dentro del clic.
function copiarTexto(texto) {
  const caja = document.createElement("textarea");
  caja.value = texto;
  caja.style.cssText = "position:fixed;opacity:0";
  document.body.append(caja);
  caja.select();
  const hecho = document.execCommand("copy");
  caja.remove();
  if (!hecho) throw "No se pudo copiar: seleccione el texto y cópielo a mano.";
}

const tiposPropuesta = { contrato: "Contrato", prioridad: "Prioridad", etiqueta: "Etiqueta", respuesta: "Borrador de respuesta", persona: "De quién es" };

async function verPropuestas() {
  const [lista, conf] = await Promise.all([pedir("propuestas"), pedir("config")]);
  const envio = conf.envio.prendido;
  $("b-propuestas").textContent = lista.length || "";
  if (estado.vista !== "propuestas") return; // versión 3.6: el usuario ya se fue a otra sección
  const tarjeta = (p) => `
    <div class="card mb" data-id="${esc(p.id)}">
      <div class="row mb">
        <span class="pill AZUL">${esc(tiposPropuesta[p.tipo] || p.tipo)}</span>
        <span>${p.objeto_tipo === "correo" ? "Correo" : "Chat"}: <b>${esc(p.objeto || "(ya no está)")}</b></span>${p.urgente ? ' <span class="pill P1">Urgente</span>' : ""}
        <span class="grow"></span><span class="small muted">${esc(fechaLarga(p.creada))}</span>
      </div>
      ${p.tipo === "respuesta" ? `<div class="body">${esc(p.valor)}</div>` : p.tipo === "persona" ? `<p style="margin:0 0 6px">Es la misma persona que escribe desde <b>${esc(p.valor)}</b>: juntar su WhatsApp y su correo en una ficha.</p>` : `<p style="margin:0 0 6px">Propone: <b>${esc(p.valor)}</b></p>`}
      ${p.motivo ? `<p class="small muted">Por qué: ${esc(p.motivo)}</p>` : ""}
      <div class="row mt">
        <button class="btn sm" data-ver>Ver el ${p.objeto_tipo === "correo" ? "correo" : "chat"}</button>
        <span class="grow"></span>
        <button class="btn sm" data-no>Descartar</button>
        ${p.tipo === "respuesta" && envio && p.objeto ? (p.objeto_tipo === "wa_chat" ? `<button class="btn sm" data-enviar>Enviar</button>` : `<button class="btn sm" data-escribir>Escribirla para enviar</button>`) : ""}
        <button class="btn sm primary" data-si>${p.tipo === "respuesta" ? "Copiar el texto" : "Aceptar"}</button>
      </div>
    </div>`;
  $("vista").innerHTML = `
    <p class="sub">Lo que Claude sugiere después de leer el correo y los chats de trabajo. Nada cambia hasta que usted lo acepta, y Claude nunca envía nada: un borrador de respuesta se copia${envio ? ", o lo envía usted con «Enviar» (un chat) o «Escribirla para enviar» (un correo)" : ""}.</p>
    ${lista.length ? lista.map(tarjeta).join("") : `<div class="empty">No hay propuestas por revisar. Claude las deja aquí cuando usted le pide, desde Claude, que revise BuildDesk (se prende en Configuración → Claude).</div>`}`;
  lista.forEach((p) => {
    const caja = document.querySelector(`[data-id="${CSS.escape(p.id)}"]`);
    const resolver = async (aceptar) => {
      try {
        if (aceptar && p.tipo === "respuesta") copiarTexto(p.valor);
        await pedir("resolver_propuesta", { id: p.id, aceptar });
        aviso(aceptar ? (p.tipo === "respuesta" ? "Texto copiado: péguelo donde lo vaya a enviar." : "Listo, quedó puesto.") : "Descartada.");
        await verPropuestas();
      } catch (e) {
        fallo(e);
      }
    };
    caja.querySelector("[data-si]").addEventListener("click", () => resolver(true));
    caja.querySelector("[data-no]").addEventListener("click", () => resolver(false));
    const enviarBorrador = caja.querySelector("[data-enviar]");
    if (enviarBorrador) {
      conConfirmacion(enviarBorrador, "Sí, enviar este texto al chat", async () => {
        enviarBorrador.disabled = true;
        textoFijo(enviarBorrador, "Enviando…");
        try {
          await pedir("enviar_whatsapp", { chat_id: p.objeto_id, mensaje: p.valor, desde: null });
        } catch (e) {
          enviarBorrador.disabled = false;
          textoFijo(enviarBorrador, "Enviar");
          return fallo(e);
        }
        try {
          await pedir("resolver_propuesta", { id: p.id, aceptar: true });
        } catch (e) {
          fallo(e);
        }
        aviso("Enviado. Aparece en el chat en unos segundos.");
        await verPropuestas();
      });
    }
    caja.querySelector("[data-escribir]")?.addEventListener("click", async () => {
      try {
        await pedir("resolver_propuesta", { id: p.id, aceptar: true });
      } catch (e) {
        return fallo(e);
      }
      if (p.objeto_tipo === "correo") {
        await verPropuestas();
        responderCorreo(p.objeto_id, p.valor);
      } else {
        Object.assign(estado.whatsapp, { marca: "", etiqueta: "", buscar: "", sel: p.objeto_id, hasta: null, borrador: p.valor });
        ir("whatsapp");
      }
    });
    caja.querySelector("[data-ver]").addEventListener("click", () =>
      abrirHallazgo(p.objeto_tipo === "correo" ? { tipo: "correo", objeto_id: p.objeto_id, titulo: p.objeto } : { tipo: "wa", chat_id: p.objeto_id, fecha: null })
    );
  });
}

async function confClaude() {
  const [c, exe] = await Promise.all([pedir("config"), pedir("conector_claude")]);
  const escritorio = JSON.stringify({ mcpServers: { builddesk: { command: exe, args: ["mcp"] } } }, null, 2);
  const code = `claude mcp add builddesk --scope user -- "${exe}" mcp`;
  $("conf").innerHTML = `
    <div class="card mb" style="max-width:820px">
      <h2>Que Claude lea BuildDesk</h2>
      <p>Claude (en Claude Desktop o en Claude Code) puede leer el correo y los chats <b>de trabajo</b> y dejarle propuestas: de qué contrato es un correo, qué prioridad tiene, qué etiqueta ponerle o un borrador de respuesta. Usted las acepta o las descarta en <b>Propuestas de Claude</b>.</p>
      <ul class="small">
        <li>Solo ve lo de trabajo: los correos sin la etiqueta <b>Personal</b> y los chats marcados de trabajo. Lo personal y lo sin decidir no lo ve.</li>
        <li>No cambia nada por sí solo y <b>no envía nada</b>.</li>
        <li>Lo que Claude lee sí viaja a los servidores de Anthropic, como cualquier conversación con Claude.</li>
      </ul>
      <div class="row mt">
        <span class="pill ${c.claude.leer ? "OK" : "GRIS"}">${c.claude.leer ? "Prendido: Claude puede leer" : "Apagado: Claude no puede leer nada"}</span>
        <span class="grow"></span>
        <button class="btn ${c.claude.leer ? "" : "primary"}" id="cl-cambiar">${c.claude.leer ? "Apagar" : "Dejar que Claude lea"}</button>
      </div>
      <p class="small muted">Al cambiarlo, BuildDesk se cierra y se abre solo.</p>
    </div>
    <div class="card" style="max-width:820px">
      <h2>Conectarlo en Claude (una sola vez)</h2>
      <p class="small"><b>Claude Desktop:</b> Configuración → Desarrollador → Editar configuración, y agregue esto (si ya hay otros en «mcpServers», ponga solo la parte de «builddesk»). Luego cierre y abra Claude Desktop.</p>
      <div class="body" style="font-family:Consolas,monospace;font-size:12px">${esc(escritorio)}</div>
      <div class="row mb"><span class="grow"></span><button class="btn sm" id="cl-copiar1">Copiar</button></div>
      <p class="small"><b>Claude Code:</b> en una terminal, una vez:</p>
      <div class="body" style="font-family:Consolas,monospace;font-size:12px">${esc(code)}</div>
      <div class="row"><span class="grow"></span><button class="btn sm" id="cl-copiar2">Copiar</button></div>
      <p class="small muted">Si lo conectó antes de que el programa se llamara BuildDesk, quite el de antes: en Claude Desktop, la parte de «tablero» en «mcpServers»; en Claude Code, <span style="font-family:Consolas,monospace">claude mcp remove tablero --scope user</span>.</p>
      <p class="small">Este conector ve todo lo de trabajo. Para uno que solo vea lo de una empresa o proyecto, toque <b>«Usar en Claude Desktop»</b> en esa etiqueta (en la sección Claude o en Configuración → Etiquetas).</p>
      <p class="small muted">Para instalar una versión nueva de BuildDesk, cierre antes Claude Desktop y Claude Code (tienen abierto builddesk-consola.exe).</p>
      <p class="small muted">Después pídale a Claude, por ejemplo: «Revisa los correos de trabajo de esta semana en BuildDesk y propón contrato y prioridad a los que no tengan».</p>
    </div>`;
  const copiar = (t) => {
    try {
      copiarTexto(t);
      aviso("Copiado.");
    } catch (e) {
      fallo(e);
    }
  };
  $("cl-copiar1").addEventListener("click", () => copiar(escritorio));
  $("cl-copiar2").addEventListener("click", () => copiar(code));
  const cambiar = async () => {
    c.claude.leer = !c.claude.leer;
    try {
      await pedir("guardar_config", { config: c });
    } catch (e) {
      fallo(e);
    }
  };
  if (c.claude.leer) $("cl-cambiar").addEventListener("click", cambiar);
  else conConfirmacion($("cl-cambiar"), "Sí, dejar que lea lo de trabajo (BuildDesk se reabre)", cambiar);
  await cardProgramaClaude(c); // claude.js
}

async function verConfiguracion() {
  if (!secciones.some(([s]) => s === estado.conf)) estado.conf = "cuentas";
  $("vista").innerHTML = `<div class="conf"><div class="conf-nav">${secciones.map(([s, t, i]) => `<button class="${estado.conf === s ? "on" : ""}" data-conf="${s}">${ico(i)}${t}</button>`).join("")}</div><div id="conf" style="min-width:0"></div></div>`;
  subtitulo(secciones.find(([s]) => s === estado.conf)[1]);
  document.querySelectorAll("[data-conf]").forEach((b) =>
    b.addEventListener("click", () => {
      estado.conf = b.dataset.conf;
      verConfiguracion();
    })
  );
  await { cuentas: confCuentas, general: confGeneral, whatsapp: confWhatsapp, avisos: () => window.confAvisos(), audios: confAudios, claude: confClaude, etiquetas: confEtiquetas, reglas: confReglas, espacio: confEspacio, exportar: confExportar, envio: confEnvio, respaldos: confRespaldos }[estado.conf]();
}

// Un botón que pide un segundo clic antes de hacer algo que no se deshace: conConfirmacion, en botones.js.

// El motor propio de WhatsApp: vincularlo con un QR y ver cómo va. Mientras está en pantalla se mira cada 2 s.
let relojMotor = null;
const fasesMotor = {
  apagado: ["GRIS", "Apagado"],
  arrancando: ["AZUL", "Arrancando…"],
  qr: ["P2", "Esperando que lea el código con el celular"],
  conectado: ["OK", "Conectado: los mensajes llegan al momento"],
  desconectado: ["P2", "Sin conexión: se reconecta solo"],
  desvinculado: ["MAL", "Desvinculado"],
  reemplazado: ["MAL", "Abierto en otro programa"],
};

async function confWhatsapp() {
  clearInterval(relojMotor);
  const c = await pedir("config");
  const cambiar = async (motor) => {
    c.whatsapp.motor = motor;
    try {
      await pedir("guardar_config", { config: c });
    } catch (e) {
      fallo(e);
    }
  };
  if (!c.whatsapp.motor) {
    $("conf").innerHTML = `
      <div class="card" style="max-width:760px">
        <h2>Motor propio de WhatsApp</h2>
        <p>WhatsApp está apagado. BuildDesk puede vincularse él mismo como un dispositivo más de su celular, igual que WhatsApp Web: los mensajes llegan al momento y no depende de otro programa.</p>
        <ul class="small">
          <li>En el celular aparece en <b>Dispositivos vinculados</b>; se puede quitar desde allí cuando quiera.</li>
          <li>BuildDesk no marca leído, no reacciona y no aparece «en línea» (el celular sigue avisando los mensajes). Solo escribe si usted prende el envío (Configuración → Envío).</li>
          <li>No es un programa oficial de WhatsApp: Meta podría suspender la cuenta por usarlo.</li>
          <li>Lo ya guardado se queda; lo nuevo llega por el motor y no se repite.</li>
        </ul>
        <div class="row mt"><span class="grow"></span><button class="btn primary" id="m-usar">Usar el motor propio</button></div>
        <p class="small muted">Al aceptar, BuildDesk se cierra y se abre solo, y aquí aparece el código para leer con el celular.</p>
      </div>`;
    conConfirmacion($("m-usar"), "Sí, usar el motor (BuildDesk se reabre)", () => cambiar(true));
    return;
  }
  $("conf").innerHTML = `
    <p class="sub">Como con el correo, puede tener varios números: cada uno se vincula con su propio código y tiene sus propios chats: lo de una persona que le escribe a dos de sus números queda en dos chats, y cada respuesta sale por el número de su chat (un grupo en el que están dos de sus números aparece una vez y, al escribir, pregunta desde cuál). BuildDesk no marca leído, no reacciona y no aparece «en línea»; solo escribe si usted prende el envío (Configuración → Envío).</p>
    <div id="m-numeros"><div class="empty">Mirando…</div></div>
    <div class="card mt" style="max-width:760px">
      <h2 id="m-titulo">Agregar número</h2>
      <p class="small muted">Escriba cómo lo quiere llamar; ese nombre es el que se ve en los chats y en los avisos.</p>
      <div class="row wrap"><input id="m-nombre" placeholder="Cómo lo llama: Celular de obra, Personal…" style="flex:1;min-width:240px"><button class="btn primary" id="m-agregar" disabled>Agregar número</button></div>
    </div>`;
  window.tarjetaArchivos?.(); // avisos.js (versión 3.7): «Bajar archivos solos»
  $("m-nombre").addEventListener("input", (e) => ($("m-agregar").disabled = !e.target.value.trim()));
  $("m-agregar").addEventListener("click", async () => {
    try {
      await pedir("agregar_numero", { nombre: $("m-nombre").value });
      $("m-nombre").value = "";
      $("m-agregar").disabled = true;
      aviso("Listo: en unos segundos aparece su código para leer con el celular.");
      await pintar();
    } catch (e) {
      fallo(e);
    }
  });
  const instrucciones = `<ol class="small">
      <li>Abra WhatsApp en el celular de ese número.</li>
      <li>Toque <b>⋮ Más opciones</b> (o <b>Configuración</b> en iPhone) y luego <b>Dispositivos vinculados</b>.</li>
      <li>Toque <b>Vincular un dispositivo</b> y apunte la cámara a este código.</li>
    </ol><p class="small muted">El código cambia cada pocos segundos; si vence, aparece otro solo.</p>`;
  // Se vuelve a dibujar solo si algo cambió (si no, se perdería un «¿seguro?» a medio confirmar).
  let antes = "";
  async function pintar() {
    if (!$("m-numeros")) return clearInterval(relojMotor);
    const lista = await pedir("motor_whatsapp");
    const firma = JSON.stringify(lista) + lista.map(conPasos).join();
    if (firma === antes) return;
    antes = firma;
    $("m-numeros").innerHTML = lista.length
      ? lista
          .map((m) => {
            const [color, texto] = fasesMotor[m.fase] || ["GRIS", m.fase];
            let extra = "";
            if (m.qr_svg) extra = `<div class="row wrap" style="gap:24px;align-items:flex-start"><div class="qr">${m.qr_svg}</div><div>${instrucciones}</div></div>${codigoNumero(m)}`;
            else if (m.fase === "conectado" && !m.historial) extra = `<p class="small muted">Al vincularlo, el celular manda el historial reciente; puede tardar unos minutos en aparecer todo.</p>`;
            if (conPasos(m)) extra += pasosVinculo(m);
            return `<div class="card mt" style="max-width:760px">
                <div class="row wrap"><h2 style="margin:0">${esc(m.nombre)}</h2><span class="muted">${esc(m.numero ? "+" + m.numero : "sin vincular")}</span><span class="grow"></span>
                  ${botonesNumero(m)}</div>
                <p><span class="pill ${color}">${esc(texto)}</span> ${m.detalle ? `<span class="small muted">${esc(m.detalle)}</span>` : ""}</p>
                ${extra}
              </div>`;
          })
          .join("")
      : `<div class="empty">No hay ningún número de WhatsApp. Use «Agregar número» aquí abajo.</div>`;
    if ($("m-titulo")) $("m-titulo").textContent = lista.length ? "Agregar otro número" : "Agregar número";
    engancharNumeros($("m-numeros"), () => {
      antes = "";
      pintar().catch(() => {});
    });
  }
  await pintar();
  // Tampoco mientras escribe el número del celular o mira el código de 8 letras.
  relojMotor = setInterval(() => {
    if (!document.querySelector("#m-numeros .seguro, #m-numeros details[open]")) pintar().catch(() => {});
  }, 2000);
}

// Paso 4.3d: el envío viene apagado; se prende aquí, a propósito y en dos pasos.
async function confEnvio() {
  const [c, i, auto, solo] = await Promise.all([pedir("config"), pedir("inicio"), pedir("con_respuesta"), pedir("sale_solo")]);
  const prendido = c.envio.prendido;
  const ms = i.cuentas.filter((x) => x.proveedor === "microsoft");
  $("conf").innerHTML = `
    <div class="card" style="max-width:760px">
      <div class="row"><h2 style="margin:0">Enviar desde BuildDesk</h2><span class="grow"></span><span class="pill ${prendido ? "OK" : "GRIS"}">${prendido ? "Prendido" : "Apagado"}</span></div>
      <p>${prendido ? "BuildDesk puede enviar en su nombre:" : "Hoy no sale nada de BuildDesk. Si lo prende, podrá:"}</p>
      <ul class="small">
        <li><b>WhatsApp</b>: escribir en un chat y tocar <b>Enviar</b> (por el motor propio, con el número que recibe ese chat).</li>
        <li><b>Correo</b>: <b>Responder</b> un correo o <b>Escribir correo</b>, desde la cuenta que usted escoja. Queda en Enviados de esa cuenta.</li>
        <li><b>Respuestas automáticas</b> de WhatsApp, solo en los chats de una persona donde usted las ponga (nunca en grupos), solo a lo que acaba de llegar y como mucho una vez cada 12 horas por chat.</li>
        <li><b>Responder solo</b> con Claude, en los chats de trabajo de una persona donde usted lo prenda (pestaña «Responder solo» del panel de Claude): Claude escribe la respuesta siguiendo su instrucción y BuildDesk la envía sola, sin que usted la vea antes, hasta el límite del día que usted puso.</li>
        <li>Fuera de eso, nada sale sin que usted lo escriba y toque Enviar: los borradores de Claude y del Vigilante usted los revisa y los envía.</li>
        <li>WhatsApp no es oficial aquí: escribir desde un programa no oficial aumenta el riesgo de que Meta suspenda el número.</li>
      </ul>
      ${prendido
        ? `<div class="row mt"><span class="grow"></span><button class="btn" id="v-apagar">Apagar el envío</button></div>`
        : `<label class="row mt small"><input type="checkbox" id="v-entiendo"> Entiendo que, prendido, lo que yo escriba, las respuestas automáticas que ponga y lo que Claude responda solo donde yo lo prenda salen de verdad en mi nombre.</label>
           <div class="row mt"><span class="grow"></span><button class="btn primary" id="v-prender" disabled>Prender el envío</button></div>`}
      <p class="small muted">Al cambiarlo, BuildDesk se cierra y se abre solo.</p>
    </div>
    ${ms.length ? `<div class="card mt" style="max-width:760px">
      <h2>Cuentas de Microsoft</h2>
      <p class="small muted">Las cuentas de Microsoft agregadas antes solo tenían permiso de leer. Para enviar, cada una vuelve a iniciar sesión una vez. Si su empresa no deja dar ese permiso, Microsoft lo dirá en la página.</p>
      ${ms.map((x) => `<div class="row mt"><span class="grow">${esc(x.direccion)}</span><button class="btn sm" data-autorizar="${esc(x.id)}">Autorizar envío</button></div>`).join("")}
      <div id="v-ms" class="mt"></div>
    </div>` : ""}
    <div class="card mt" style="max-width:760px">
      <h2>Lo que hoy sale solo</h2>
      <p class="small muted">${prendido ? "Con el envío prendido, esto sale sin que usted toque Enviar." : "Con el envío apagado no sale nada; si lo prende, esto saldría solo."} Los mensajes de las listas que usted pone en la cola salen aparte, poco a poco (abajo).</p>
      ${solo.length ? solo.map((s) => `<div class="row mt"><span class="grow"><b>${esc(s.nombre)}</b> <span class="small muted">· ${s.que === "regla" ? "Claude responde solo" : "respuesta automática"}</span><span class="small" style="display:block;overflow-wrap:anywhere">${esc(s.texto)}</span></span><button class="btn sm" data-apagar-solo="${esc(s.chat_id)}" data-que="${esc(s.que)}">Apagar</button></div>`).join("") : `<p class="small">Nada: hoy no sale nada solo.</p>`}
    </div>
    <div class="card mt" style="max-width:760px">
      <h2>Respuestas automáticas</h2>
      ${auto.length ? auto.map((a) => `<div class="mt"><b>${esc(a.nombre)}</b> <span class="small muted">${a.enviada ? `· salió por última vez ${esc(fechaLarga(a.enviada))}` : "· no ha salido"}</span><div class="small">${esc(a.texto)}</div></div>`).join("") : `<p class="small muted">Ninguna. Se ponen en cada chat de WhatsApp, con el botón «Respuesta automática».</p>`}
    </div>
    <div id="v-cola"></div>`;
  window.colaEnvio?.($("v-cola"));
  const cambiar = async (si) => {
    c.envio.prendido = si;
    try {
      await pedir("guardar_config", { config: c });
    } catch (e) {
      fallo(e);
    }
  };
  $("v-entiendo")?.addEventListener("change", (e) => ($("v-prender").disabled = !e.target.checked));
  // Versión 3.7 (n.º 468): apagar lo que sale solo, chat por chat (la regla de Claude queda guardada, apagada).
  document.querySelectorAll("[data-apagar-solo]").forEach((b) =>
    b.addEventListener("click", async () => {
      b.disabled = true;
      try {
        await pedir("apagar_sale_solo", { chat_id: b.dataset.apagarSolo, que: b.dataset.que });
        aviso("Listo: ese chat ya no responde solo.");
        await confEnvio();
      } catch (e) {
        fallo(e);
        b.disabled = false;
      }
    })
  );
  if ($("v-prender")) conConfirmacion($("v-prender"), "Sí, prender el envío (BuildDesk se reabre)", () => cambiar(true));
  $("v-apagar")?.addEventListener("click", () => cambiar(false));
  document.querySelectorAll("[data-autorizar]").forEach((b) =>
    b.addEventListener("click", async () => {
      const res = $("v-ms");
      const fuera = await tauri.event.listen("codigo-microsoft", ({ payload }) => {
        res.innerHTML = `<div class="info"><p>1. Abra la página de Microsoft y escriba este código:</p><p><span class="codigo">${esc(payload.codigo)}</span></p>
          <p>2. Inicie sesión con esa cuenta y acepte el permiso de enviar. Esto sigue solo cuando termine.</p>
          <button class="btn primary" id="v-pagina">Abrir la página de Microsoft</button></div>`;
        $("v-pagina").addEventListener("click", () => abrir({ enlace: payload.pagina }));
      });
      b.disabled = true;
      res.innerHTML = `<div class="info">Pidiendo el código a Microsoft…</div>`;
      try {
        await pedir("autorizar_envio", { cuenta_id: b.dataset.autorizar });
        res.innerHTML = `<div class="info">Listo: esa cuenta ya puede enviar.</div>`;
      } catch (e) {
        res.innerHTML = `<div class="error">No quedó autorizada: ${esc(e)}</div>`;
      } finally {
        fuera();
        b.disabled = false;
      }
    })
  );
}

async function confEtiquetas() {
  const reglas = await pedir("reglas_etiqueta");
  const tipos = [["remitente", "Viene de (correo exacto)"], ["dominio", "Viene del dominio"], ["palabra", "Dice la palabra o frase"]];
  $("conf").innerHTML = `
    <p class="sub">Las etiquetas ordenan el correo y los chats como usted quiera (Personal, Bancos, Familia, un proveedor…). Las reglas etiquetan solas los correos, los guardados y los que lleguen. A un chat se le pone la etiqueta desde WhatsApp. Un mismo correo o chat puede tener varias. Una etiqueta puede tener <b>subetiquetas</b> (por ejemplo Cotizaciones › Empresa A): filtrar por la etiqueta trae también lo de sus subetiquetas, y cada subetiqueta tiene su propio Claude.</p>
    <div class="card mb"><div class="row"><input id="e-nueva" class="buscar" style="margin:0;max-width:320px" placeholder="Nombre de la etiqueta nueva"><button class="btn primary" id="e-crear">Crear etiqueta</button></div></div>
    ${estado.etiquetas.length ? estado.etiquetas
      .map((e) => {
        const suyas = reglas.filter((r) => r.etiqueta_id === e.id);
        const personal = e.nombre.toLowerCase() === "personal";
        const hijas = estado.etiquetas.filter((x) => x.madre_id === e.id);
        // Versión 3.5 (n.º 400): madres posibles: las de primer nivel (menos Personal y ella misma).
        const madres = estado.etiquetas.filter((x) => !x.madre_id && x.id !== e.id && x.nombre.toLowerCase() !== "personal");
        const mover = personal || hijas.length ? "" : `<select data-mover="${esc(e.id)}" style="padding:4px 6px" title="Ponerla debajo de otra etiqueta, o dejarla sola"><option value="">${e.madre_id ? "Sin madre (etiqueta sola)" : "Poner debajo de…"}</option>${madres.map((m) => `<option value="${esc(m.id)}" ${m.id === e.madre_id ? "selected" : ""}>${e.madre_id ? "Debajo de " : ""}${esc(m.nombre)}</option>`).join("")}</select>`;
        const borrar = hijas.length
          ? `<span class="small faint" title="Primero borre sus subetiquetas o cámbielas de madre">Tiene ${hijas.length} subetiqueta${hijas.length === 1 ? "" : "s"}: no se borra</span>`
          : `<button class="btn sm peligro" data-borrar="${esc(e.id)}">Borrar ${e.madre_id ? "subetiqueta" : "etiqueta"}</button>`;
        return `<div class="card mb" style="${e.madre_id ? "margin-left:36px" : ""}" data-tarjeta="${esc(e.id)}">
          <div class="row wrap"><span class="tag" style="font-size:13px">${esc(rutaEtiqueta(e))}</span><span class="muted small">${e.correos} correos · ${e.chats} chats</span><span class="grow"></span>${personal ? "" : `<button class="btn sm" data-renombrar="${esc(e.id)}" data-nombre="${esc(e.nombre)}">Renombrar</button>`}${mover}${borrar}</div>
          ${personal || e.madre_id ? "" : `<div class="row mt"><input data-sub-nombre="${esc(e.id)}" class="buscar" style="margin:0;max-width:260px" placeholder="Empresa A, Proyecto norte…"><button class="btn sm" data-sub="${esc(e.id)}">Agregar subetiqueta</button></div>`}
          <div class="mt">${suyas.length ? suyas.map((r) => `<div class="row small" style="margin:4px 0">${esc(tipos.find(([t]) => t === r.tipo)?.[1] || r.tipo)} <b>${esc(r.valor)}</b> <button class="btn sm" data-quitar-regla="${esc(r.id)}">Quitar</button></div>`).join("") : `<div class="small faint">Sin reglas: solo se pone a mano.</div>`}</div>
          <div class="row mt"><select data-tipo="${esc(e.id)}" style="padding:5px 8px">${tipos.map(([v, t]) => `<option value="${v}">${t}</option>`).join("")}</select>
            <input data-valor="${esc(e.id)}" class="buscar" style="margin:0;max-width:300px" placeholder="banco.com, ana@empresa.com, extracto…">
            <button class="btn sm" data-regla="${esc(e.id)}">Agregar regla</button></div>
        </div>`;
      })
      .join("") : `<div class="empty">Todavía no hay etiquetas.</div>`}`;
  const crear = async () => {
    try {
      await pedir("crear_etiqueta", { nombre: $("e-nueva").value });
      await cargarContratos();
      confEtiquetas();
    } catch (e) {
      fallo(e);
    }
  };
  $("e-crear").addEventListener("click", crear);
  $("e-nueva").addEventListener("keydown", (e) => e.key === "Enter" && crear());
  document.querySelectorAll("[data-regla]").forEach((b) =>
    b.addEventListener("click", async () => {
      const id = b.dataset.regla;
      try {
        const n = await pedir("agregar_regla_etiqueta", { etiqueta_id: id, tipo: document.querySelector(`[data-tipo="${id}"]`).value, valor: document.querySelector(`[data-valor="${id}"]`).value });
        aviso(`Regla agregada: ${n} correos guardados recibieron la etiqueta.`);
        await cargarContratos();
        confEtiquetas();
      } catch (e) {
        fallo(e);
      }
    })
  );
  document.querySelectorAll("[data-quitar-regla]").forEach((b) =>
    b.addEventListener("click", async () => {
      try {
        await pedir("borrar_regla_etiqueta", { id: b.dataset.quitarRegla });
        await cargarContratos();
        confEtiquetas();
      } catch (e) {
        fallo(e);
      }
    })
  );
  // Versión 3.5 (n.º 400): subetiquetas: agregar, renombrar y cambiar de madre.
  const repintar = async () => {
    await cargarContratos();
    confEtiquetas();
  };
  document.querySelectorAll("[data-sub]").forEach((b) => {
    const caja = document.querySelector(`[data-sub-nombre="${CSS.escape(b.dataset.sub)}"]`);
    const agregar = async () => {
      if (!caja.value.trim()) return;
      try {
        await pedir("crear_subetiqueta", { madre_id: b.dataset.sub, nombre: caja.value });
        await repintar();
      } catch (e) {
        fallo(e);
      }
    };
    b.addEventListener("click", agregar);
    caja.addEventListener("keydown", (ev) => ev.key === "Enter" && agregar());
  });
  document.querySelectorAll("[data-renombrar]").forEach((b) =>
    b.addEventListener("click", () => {
      const fila = b.parentElement;
      fila.insertAdjacentHTML("afterend", `<div class="row mt"><input class="buscar renombre" style="margin:0;max-width:260px" value="${esc(b.dataset.nombre)}"><button class="btn sm primary guardar-nombre">Guardar nombre</button></div>`);
      b.disabled = true;
      const caja = fila.parentElement.querySelector(".renombre");
      caja.focus();
      caja.select();
      const guardar = async () => {
        try {
          await pedir("renombrar_etiqueta", { id: b.dataset.renombrar, nombre: caja.value });
          await repintar();
        } catch (e) {
          fallo(e);
        }
      };
      fila.parentElement.querySelector(".guardar-nombre").addEventListener("click", guardar);
      caja.addEventListener("keydown", (ev) => ev.key === "Enter" && guardar());
    })
  );
  document.querySelectorAll("[data-mover]").forEach((sel) =>
    sel.addEventListener("change", async () => {
      try {
        await pedir("mover_etiqueta", { id: sel.dataset.mover, madre_id: sel.value || null });
      } catch (e) {
        fallo(e);
      }
      await repintar();
    })
  );
  window.interruptoresEtiquetas?.(confEtiquetas); // vigilante.js (versión 3.4)
  document.querySelectorAll("[data-borrar]").forEach((b) =>
    conConfirmacion(b, "Sí, borrarla (los correos y chats se quedan)", async () => {
      try {
        await pedir("borrar_etiqueta", { id: b.dataset.borrar });
        await cargarContratos();
        confEtiquetas();
      } catch (e) {
        fallo(e);
      }
    })
  );
}

async function confReglas() {
  const reglas = await pedir("reglas_contrato");
  const tipos = [["dominio", "Viene del dominio"], ["remitente", "Viene de (correo exacto)"], ["palabra", "Dice la palabra"], ["codigo_asunto", "El asunto tiene el código"]];
  $("conf").innerHTML = `
    <p class="sub">Estas reglas deciden a qué contrato va un correo y qué tan urgente es, en los correos que lleguen de ahora en adelante (lo ya guardado no cambia). Las palabras urgentes generales están en «General».</p>
    <div class="card mb"><h2>Regla nueva</h2><div class="form">
      <label for="r-tipo">Si el correo</label><select id="r-tipo">${tipos.map(([v, t]) => `<option value="${v}">${t}</option>`).join("")}</select>
      <label for="r-valor">Valor</label><input id="r-valor" placeholder="entidad.gov.co, ana@empresa.com, C001…">
      <label for="r-contrato">Va al contrato</label><select id="r-contrato">${opcionesContrato("", "(no cambia el contrato)")}</select>
      <label for="r-prioridad">Con prioridad</label><select id="r-prioridad"><option value="">(no cambia la prioridad)</option><option>P1</option><option>P2</option><option>P3</option><option>P4</option></select>
      <span></span><div><button class="btn primary" id="r-agregar">Agregar regla</button></div>
    </div></div>
    <div class="card"><h2>Reglas (${reglas.length})</h2>
      ${reglas.length ? `<table><thead><tr><th>Si el correo</th><th>Valor</th><th>Contrato</th><th>Prioridad</th><th></th></tr></thead><tbody>
        ${reglas.map((r) => `<tr><td>${esc(tipos.find(([t]) => t === r.tipo)?.[1] || r.tipo)}</td><td><b>${esc(r.valor)}</b></td><td>${esc(r.contrato || "—")}</td><td>${r.prioridad ? `<span class="pill ${r.prioridad}">${r.prioridad}</span>` : "—"}</td><td><button class="btn sm" data-quitar="${esc(r.id)}">Quitar</button></td></tr>`).join("")}
      </tbody></table>` : `<div class="empty">Todavía no hay reglas.</div>`}
    </div>`;
  $("r-agregar").addEventListener("click", async () => {
    try {
      await pedir("agregar_regla_contrato", { tipo: $("r-tipo").value, valor: $("r-valor").value, contrato: $("r-contrato").value || null, prioridad: $("r-prioridad").value || null });
      aviso("Regla agregada: vale para los correos que lleguen.");
      confReglas();
    } catch (e) {
      fallo(e);
    }
  });
  document.querySelectorAll("[data-quitar]").forEach((b) =>
    b.addEventListener("click", async () => {
      try {
        await pedir("quitar_regla_contrato", { id: b.dataset.quitar });
        confReglas();
      } catch (e) {
        fallo(e);
      }
    })
  );
}

async function confExportar() {
  $("conf").innerHTML = `
    <div id="copia-completa"></div>
    <div class="card">
      <h2>Sacar a Excel lo de trabajo</h2>
      <p class="sub">Saca el correo o WhatsApp, cada uno por separado o los dos juntos, en tablas para Excel o para pasarlo a la app completa. No sirve para cargarlo en otro BuildDesk (para eso, la copia completa de arriba). Solo lo de trabajo: los correos con la etiqueta Personal y los chats que no son de trabajo no salen.</p>
      <p class="small muted">Queda en una carpeta nueva dentro de la carpeta de datos («exportes»): cada tabla en un archivo que abre Excel (.csv) y, al lado, los archivos (los correos originales, los adjuntos, las fotos y documentos de WhatsApp). Nada sale de su PC.</p>
      <div class="row" style="flex-wrap:wrap"><button class="btn primary" data-exportar="correo">Exportar el correo</button><button class="btn primary" data-exportar="whatsapp">Exportar WhatsApp</button><button class="btn primary" data-exportar="todo" title="Lo de trabajo del correo y de WhatsApp en una sola carpeta, con una tabla (contenido.csv) que dice qué hay. No es la copia completa de BuildDesk">Sacar a Excel: correo y WhatsApp juntos</button></div>
      <div id="x-res" class="mt"></div>
    </div>`;
  pintarCopia();
  const botones = document.querySelectorAll("[data-exportar]");
  botones.forEach((b) =>
    b.addEventListener("click", async () => {
      const res = $("x-res");
      botones.forEach((x) => (x.disabled = true));
      res.innerHTML = `<div class="empty">Exportando… puede tardar un momento.</div>`;
      try {
        const e = await pedir("exportar", { que: b.dataset.exportar });
        const filas = (t) => (e.tablas.find(([n]) => n === t) || [t, 0])[1];
        const que = {
          correo: `${filas("correos")} correos`,
          whatsapp: `${filas("wa_chats")} chats con ${filas("wa_mensajes")} mensajes`,
          todo: `${filas("correo/correos")} correos y ${filas("whatsapp/wa_chats")} chats con ${filas("whatsapp/wa_mensajes")} mensajes`,
        }[b.dataset.exportar];
        res.innerHTML = `<div class="info">Listo: ${que} y ${e.archivos} archivos${e.faltan ? ` (faltan ${e.faltan} que ya no estaban en la carpeta)` : ""}, en «${esc(e.carpeta)}». <button class="btn sm" id="x-abrir">Abrir la carpeta</button></div>`;
        $("x-abrir").addEventListener("click", () => abrir({ relativa: e.carpeta }));
      } catch (err) {
        res.innerHTML = `<div class="error">${esc(err)}</div>`;
      } finally {
        botones.forEach((x) => (x.disabled = false));
      }
    })
  );
}

async function confGeneral() {
  const c = await pedir("config");
  const m = c.correo.meses_primera_descarga;
  $("conf").innerHTML = `
    <p class="sub">Al guardar, BuildDesk se cierra y se vuelve a abrir solo para usar lo nuevo (hace su respaldo antes).</p>
    <div class="grid g2">
      <div class="card">
        <h2>Correo</h2>
        <div class="form">
          <label for="g-meses">Al agregar una cuenta, traer</label>
          <select id="g-meses">${opciones([[0, "Todo el historial"], [60, "Los últimos 5 años"], [24, "Los últimos 2 años"], [12, "El último año"], [6, "Los últimos 6 meses"], [3, "Los últimos 3 meses"]], m)}</select>
          <label for="g-min">Revisar cada (minutos)</label><input id="g-min" type="number" min="1" value="${c.correo.minutos_entre_revisiones}">
          <label for="g-vez">Cuentas a la vez</label><input id="g-vez" type="number" min="1" value="${c.correo.cuentas_a_la_vez}">
          <label for="g-p1">Palabras urgentes (P1), una por renglón</label><textarea id="g-p1" rows="5">${esc(lineas(c.correo.palabras_p1))}</textarea>
          <label for="g-p2">Palabras que piden algo (P2), una por renglón</label><textarea id="g-p2" rows="5">${esc(lineas(c.correo.palabras_p2))}</textarea>
        </div>
        <p class="small muted">Si amplía el historial, las cuentas que ya están vuelven a buscar desde la nueva fecha (lo que ya estaba no se repite).</p>
      </div>
      <div class="card">
        <h2>Microsoft 365 y Outlook</h2>
        <p class="small muted">Para leer cuentas de Microsoft hace falta, una sola vez, registrar la app en <b>entra.microsoft.com</b>: Registros de aplicaciones → Nuevo registro; en Autenticación, «Permitir flujos de clientes públicos: Sí»; en Permisos de API, Microsoft Graph delegados <b>Mail.Read</b>, <b>User.Read</b>, <b>offline_access</b> y <b>Mail.Send</b> (este último solo se usa si prende el envío). Luego copie aquí el <b>Id. de aplicación (cliente)</b>. Gmail no necesita esto: usa una contraseña de aplicación.</p>
        <div class="form">
          <label for="g-cid">Id. de aplicación (cliente)</label><input id="g-cid" placeholder="00000000-0000-0000-0000-000000000000" value="${esc(c.correo.microsoft.client_id)}">
          <label for="g-inq">Cuentas que se pueden agregar</label>
          <select id="g-inq">${opciones([["organizations", "De trabajo o colegio (cualquier empresa)"], ["common", "De trabajo y personales (Outlook, Hotmail)"], ["consumers", "Solo personales (Outlook, Hotmail)"]], c.correo.microsoft.inquilino)}</select>
        </div>
        <h2 style="margin-top:18px">General</h2>
        <div class="form">
          <label for="g-org">Nombre de la organización</label><input id="g-org" value="${esc(c.organizacion.nombre)}">
          <label for="g-hora">Hora del respaldo diario</label><input id="g-hora" type="number" min="0" max="23" value="${c.respaldo.hora}">
          <label for="g-res">Respaldos que se guardan</label><input id="g-res" type="number" min="1" value="${c.respaldo.conservar}">
          <label for="g-reg">Días de registro que se guardan</label><input id="g-reg" type="number" min="1" value="${c.registro.conservar}">
        </div>
      </div>
    </div>
    <div class="row mt"><span class="grow"></span><button class="btn primary" id="g-guardar">Guardar y reabrir</button></div>`;
  $("g-guardar").addEventListener("click", async () => {
    if ([...document.querySelectorAll("#conf input[type=number]")].some((i) => i.value.trim() === "")) {
      aviso("Llene todos los números antes de guardar.");
      return;
    }
    const n = (id) => Number($(id).value);
    c.correo.meses_primera_descarga = n("g-meses");
    c.correo.minutos_entre_revisiones = n("g-min");
    c.correo.cuentas_a_la_vez = n("g-vez");
    c.correo.palabras_p1 = deLineas($("g-p1").value);
    c.correo.palabras_p2 = deLineas($("g-p2").value);
    c.correo.microsoft.client_id = $("g-cid").value.trim();
    c.correo.microsoft.inquilino = $("g-inq").value;
    c.organizacion.nombre = $("g-org").value.trim();
    c.respaldo.hora = n("g-hora");
    c.respaldo.conservar = n("g-res");
    c.registro.conservar = n("g-reg");
    $("g-guardar").disabled = true;
    try {
      await pedir("guardar_config", { config: c });
    } catch (e) {
      fallo(e);
      $("g-guardar").disabled = false;
    }
  });
}

alDia();
ir("hoy");
