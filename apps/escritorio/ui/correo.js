// Versión 0.4.0: Correo como en el prototipo del usuario (solo el diseño, nunca sus datos de ejemplo).
// - Pestañas «Bandeja» y «Radicados» (en construcción).
// - Bandeja en tres columnas: a la izquierda las cuentas agrupadas por contrato (con buscador), los niveles P1 a P4 con
//   casillas y «Mostrar hechos»; en el medio las vistas de arriba («Todo», «Urgentes», «Piden algo», «Con plazo»…) y
//   la lista; a la derecha el correo abierto (con formato, adjuntos, contrato, a cargo, etiquetas, nota y responder).
// - El filtro «Contrato» de arriba (marco.js) y el de Correo son el mismo: cambiar uno cambia el otro.
// Los datos salen del comando `bandeja` (datos::bandeja). Va después de app.js: usa $, esc, pedir, estado, ico…
"use strict";

// Las vistas de arriba de la lista, en el orden de datos::bandeja::VISTAS.
const VISTAS_CORREO = [
  ["todo", "Todo", "Todo lo de las cuentas escogidas"],
  ["personas", "De personas", "Lo que escribió una persona (sin notificaciones ni boletines)"],
  ["p1", "Urgentes", "Nivel P1"],
  ["pide", "Piden algo", "Nivel P2: piden una respuesta o una acción"],
  ["plazo", "Con plazo", "Con un plazo abierto (días hábiles)"],
  ["sin_contrato", "Sin contrato", "Falta decir de qué contrato es (lo mismo que Hoy › Por revisar)"],
  ["notif", "Notificaciones", "Avisos automáticos de sistemas y plataformas"],
  ["enviados", "Enviados", "Lo que salió de sus cuentas"],
];
const NIVELES_CORREO = [
  ["P1", "Urgente"],
  ["P2", "Hoy"],
  ["P3", "Para saber"],
  ["P4", "Ruido"],
];

// Lo nuevo de la bandeja. Como en el prototipo, de entrada «Todo» con P1 a P3 (P4 son boletines y ruido).
Object.assign(estado.correo, { vista: "todo", niveles: ["P1", "P2", "P3"], hechos: "", q: "" });
delete estado.correo.origen;
delete estado.correo.prioridad;
agregarPestana("correo", "radicados", "Radicados", verEnConstruccion); // marco.js

// El nivel como en el prototipo: ▲ P1, ● P2, ■ P3, ○ P4.
const nivelCorreo = (l) => `<span class="prio ${esc(l)}">${{ P1: "▲", P2: "●", P3: "■", P4: "○" }[l] || ""} ${esc(l)}</span>`;


// ------------------------------------------------------------------ la bandeja

async function verCorreo() {
  const c = estado.correo;
  // Los que llegan desde Hoy o el Directorio con los filtros de antes («origen: ""», ver todo): todo, con los 4 niveles.
  if (c.origen !== undefined || c.prioridad !== undefined) {
    Object.assign(c, { vista: "todo", niveles: NIVELES_CORREO.map(([l]) => l) });
    delete c.origen;
    delete c.prioridad;
  }
  if (c.hechos === "1") c.hechos = "solo";
  if (c.hechos === "0") c.hechos = "por_hacer";
  if (!VISTAS_CORREO.some(([v]) => v === c.vista)) c.vista = "todo";
  // El contrato de Correo es el de arriba (marco.js): un solo filtro.
  c.contrato = contratoFiltro();
  if (c.contrato && c.vista === "sin_contrato") c.vista = "todo";
  const [ini, b, equipo, fijos] = await Promise.all([
    estado.inicio || pedir("inicio"),
    pedir("bandeja", { filtro: { vista: c.vista, niveles: c.niveles, cuenta: c.cuenta, contrato: c.contrato, etiqueta: c.etiqueta, a_cargo: c.a_cargo, hechos: c.hechos, limite: c.limite } }),
    pedir("equipo"),
    pedir("remitentes_con_nivel").catch(() => []), // 0.4.4 hoy: los remitentes con nivel fijo
  ]);
  c.fijos = fijos;
  if (estado.vista !== "correo") return; // el usuario ya se fue a otra pestaña
  const lista = b.correos;
  const cuentas = ini.cuentas;
  estado.equipo = equipo;
  estado.cuentas = cuentas;
  estado.envio = ini.envio;
  c.lista = lista;
  c.conteos = b.conteos;
  if (!c.cuenta && !c.contrato) $("b-correo").textContent = b.conteos.vistas.p1 || ""; // los urgentes por hacer, como antes
  const otros = [c.cuenta, c.etiqueta, c.a_cargo].some(Boolean) || c.vista !== "todo" || c.niveles.length !== 3 || !["P1", "P2", "P3"].every((l) => c.niveles.includes(l)) || !!c.hechos;
  subtitulo(`${lista.length >= c.limite ? `Los ${lista.length} más recientes` : `${lista.length} correo(s)`}${otros ? " con este filtro" : ""}`);
  const vistas = VISTAS_CORREO.filter(([v]) => !(v === "sin_contrato" && c.contrato));
  const nombreVista = VISTAS_CORREO.find(([v]) => v === c.vista)[1];
  $("vista").innerHTML = `
    <div class="mail correo">
      <div class="mfilters" id="c-filtros">
        ${ini.envio && cuentas.length ? `<button class="btn primary" id="escribir" style="width:100%;margin-bottom:10px">${ico("escribir")}Escribir correo</button>` : ""}
        ${otros ? `<button class="btn sm fantasma" id="sin-filtro" style="width:100%;margin-bottom:6px">Quitar filtros</button>` : ""}
        <h3>Cuentas (${cuentas.length})</h3>
        ${cuentas.length > 3 ? `<input id="c-buscar-cuenta" class="c-buscar" placeholder="Buscar cuenta o contrato" value="${esc(c.q)}" autocomplete="off">` : ""}
        <div id="c-cuentas"></div>
        <h3>Nivel</h3>
        ${NIVELES_CORREO.map(([l, n]) => `<label class="fopt"><span><input type="checkbox" data-nivel="${l}" ${c.niveles.includes(l) ? "checked" : ""}> ${nivelCorreo(l)} ${esc(n)}</span><span class="faint small">${b.conteos.niveles[l] || ""}</span></label>`).join("")}
        <h3>Otros</h3>
        <label class="fopt"><span><input type="checkbox" id="c-hechos" ${c.hechos === "fuera" ? "" : "checked"} ${["solo", "por_hacer"].includes(c.hechos) ? "disabled" : ""}> Mostrar hechos</span></label>
        <label class="c-rotulo" for="f-contrato">Contrato</label>
        <select id="f-contrato" title="Es el mismo filtro «Contrato» de arriba">${opcionesContrato(c.contrato, "Todos")}</select>
        <label class="c-rotulo" for="f-etiqueta">Etiqueta</label>
        <select id="f-etiqueta">${opcionesEtiqueta(c.etiqueta, "Todas", `<option value="__hecho:solo" ${c.hechos === "solo" ? "selected" : ""}>✓ Hecho</option><option value="__hecho:por_hacer" ${c.hechos === "por_hacer" ? "selected" : ""}>Por hacer</option>`)}</select>
        ${equipo.length ? `<label class="c-rotulo" for="f-cargo">A cargo de</label><select id="f-cargo"><option value="">Todos</option>${equipo.map((p) => `<option value="${esc(p.id)}" ${c.a_cargo === p.id ? "selected" : ""}>${esc(p.nombre)}</option>`).join("")}</select>` : ""}
        <p class="small faint">Las etiquetas y sus reglas se crean en Sistema › Etiquetas.</p>
      </div>
      <div class="mlist">
        <div class="split-tabs" id="c-vistas" role="tablist"><button class="c-filtros-btn" id="c-ver-filtros" title="Cuentas, niveles, contrato, etiqueta y a cargo de" aria-expanded="false" aria-controls="c-filtros" data-desplegable>${ico("configuracion")}Filtros</button>${vistas.map(([v, n, t]) => `<button class="${c.vista === v ? "on" : ""}" data-vista-correo="${v}" title="${esc(t)}" role="tab" aria-selected="${c.vista === v}">${esc(n)}${v !== "enviados" && b.conteos.vistas[v] ? `<span class="n">${b.conteos.vistas[v]}</span>` : ""}</button>`).join("")}</div>
        <div id="lista">${lista.length ? lista.map(itemCorreo).join("") : !cuentas.length ? vacio("correo", "No hay cuentas de correo", `Las cuentas se agregan en Sistema › Cuentas. <button class="btn sm primary" data-ir-conf="cuentas">Agregar cuenta</button>`) : `<div class="empty">${ico("hecho")}<b>Nada en «${esc(nombreVista)}» con estos filtros</b><span><button class="btn sm" id="c-ver-todo">Ver todo</button></span></div>`}${lista.length >= c.limite ? `<div class="row" style="justify-content:center;padding:10px"><button class="btn sm" id="ver-mas">Ver 300 más</button></div>` : ""}</div>
      </div>
      <div class="reader" id="lector">${vacio("correo", "Escoja un correo de la lista", "Con las flechas ↑ ↓ también se pasa de uno a otro.")}</div>
    </div>`;
  pintarCuentasCorreo();
  // Con la ventana angosta o la barra de Claude abierta, la columna de filtros se esconde y sale con «Filtros».
  $("c-ver-filtros").addEventListener("click", (e) => {
    const abierta = document.querySelector(".mail.correo").classList.toggle("ver-filtros");
    e.currentTarget.setAttribute("aria-expanded", abierta);
  });
  const otra = (cambio) => {
    Object.assign(c, cambio, { limite: 300 });
    verCorreo();
  };
  $("c-buscar-cuenta")?.addEventListener("input", (e) => {
    c.q = e.target.value;
    pintarCuentasCorreo();
  });
  document.querySelectorAll("[data-vista-correo]").forEach((x) => x.addEventListener("click", () => otra({ vista: x.dataset.vistaCorreo })));
  document.querySelectorAll("[data-nivel]").forEach((x) =>
    x.addEventListener("change", () => otra({ niveles: NIVELES_CORREO.map(([l]) => l).filter((l) => (l === x.dataset.nivel ? x.checked : c.niveles.includes(l))) }))
  );
  $("c-hechos").addEventListener("change", (e) => otra({ hechos: e.target.checked ? "" : "fuera" }));
  // El contrato de Correo es el de arriba: se cambia allá (marco.js) y la bandeja se vuelve a pintar sola.
  $("f-contrato").addEventListener("change", (e) => ponerContrato(e.target.value));
  // «Hecho» y «Por hacer» van en la lista de etiquetas pero filtran por la marca de hecho (n.º 420).
  $("f-etiqueta").addEventListener("change", (e) => {
    const v = e.target.value;
    otra(v.startsWith("__hecho:") ? { etiqueta: "", hechos: v.slice(8) } : { etiqueta: v, hechos: ["solo", "por_hacer"].includes(c.hechos) ? "" : c.hechos });
  });
  $("f-cargo")?.addEventListener("change", (e) => otra({ a_cargo: e.target.value }));
  $("sin-filtro")?.addEventListener("click", () => otra({ cuenta: "", etiqueta: "", a_cargo: "", hechos: "", vista: "todo", niveles: ["P1", "P2", "P3"], q: "" }));
  $("c-ver-todo")?.addEventListener("click", () => otra({ cuenta: "", vista: "todo", niveles: ["P1", "P2", "P3"], hechos: "" }));
  $("ver-mas")?.addEventListener("click", () => {
    c.limite += 300;
    recargarCorreo();
  });
  $("escribir")?.addEventListener("click", () => formularioCorreo({ cuenta_id: (cuentas.find((x) => x.direccion === c.cuenta) || cuentas[0]).id }));
  document.querySelectorAll("#lista .mitem").forEach((m) => m.addEventListener("click", () => abrirCorreo(lista.find((x) => x.id === m.dataset.id))));
  const antes = c.sel && lista.find((x) => x.id === c.sel);
  if (antes) abrirCorreo(antes);
}

// Las cuentas, agrupadas por el contrato de cada una (las de varios contratos al final), con lo que falta por hacer.
function pintarCuentasCorreo() {
  const c = estado.correo;
  const caja = $("c-cuentas");
  if (!caja) return;
  const pend = c.conteos?.cuentas || {};
  const q = sinAcentos(c.q); // marco.js
  const grupos = new Map();
  const codigos = new Map(); // el contrato de cada grupo: tocar el grupo pone el filtro «Contrato»
  for (const x of estado.cuentas || []) {
    const k = estado.contratos.find((y) => y.id === x.contrato_id);
    const grupo = k ? `${k.codigo} · ${k.nombre}` : "Varios contratos";
    if (k) codigos.set(grupo, k.codigo);
    if (q && !sinAcentos(`${x.direccion} ${grupo}`).includes(q)) continue;
    if (!grupos.has(grupo)) grupos.set(grupo, []);
    grupos.get(grupo).push(x);
  }
  const orden = [...grupos.keys()].sort((a, b) => (a === "Varios contratos") - (b === "Varios contratos") || a.localeCompare(b, "es"));
  const total = Object.values(pend).reduce((s, n) => s + n, 0);
  const opcion = (valor, nombre, n, titulo) =>
    `<button class="fopt ${c.cuenta === valor ? "on" : ""}" data-cuenta="${esc(valor)}" title="${esc(titulo || nombre)}"><span>${esc(nombre)}</span><span class="faint small">${n || ""}</span></button>`;
  caja.innerHTML =
    opcion("", "Todas", total, "Todas las cuentas") +
    orden.map((g) => `${grupos.size > 1 || g !== "Varios contratos" ? (codigos.has(g) ? `<button class="c-grupo ${c.contrato === codigos.get(g) ? "on" : ""}" data-grupo-contrato="${esc(codigos.get(g))}" title="${c.contrato === codigos.get(g) ? "Ver todos los contratos" : "Ver solo este contrato (es el mismo filtro «Contrato» de arriba)"}">${esc(g)}</button>` : `<div class="c-grupo">${esc(g)}</div>`) : ""}${grupos.get(g).map((x) => opcion(x.direccion, x.direccion, pend[x.direccion], `${x.direccion}${x.estado === "error" ? " · con error" : ""}`)).join("")}`).join("") +
    (q && !grupos.size ? `<div class="small faint" style="padding:4px 8px">Ninguna cuenta con «${esc(c.q)}».</div>` : "");
  caja.querySelectorAll("[data-grupo-contrato]").forEach((b) => b.addEventListener("click", () => ponerContrato(c.contrato === b.dataset.grupoContrato ? "" : b.dataset.grupoContrato)));
  caja.querySelectorAll("[data-cuenta]").forEach((b) =>
    b.addEventListener("click", () => {
      Object.assign(c, { cuenta: b.dataset.cuenta, limite: 300 });
      verCorreo();
    })
  );
}

// Vuelve a pintar el correo sin perder dónde iba en la lista.
async function recargarCorreo() {
  const y = $("lista")?.scrollTop || 0;
  await verCorreo();
  if ($("lista")) $("lista").scrollTop = y;
}

function itemCorreo(x) {
  const nivel = x.prioridad ? nivelCorreo(x.prioridad) : `<span class="prio env" title="Enviado desde una cuenta propia">↗ Env</span>`;
  const iniciales = (n) => String(n || "").split(/\s+/).filter(Boolean).slice(0, 2).map((p) => [...p][0].toUpperCase()).join("");
  const pastillas = [
    x.contrato ? `${ladoContrato(x.contrato)} <b class="c-cod">${esc(x.contrato)}</b>` : x.pregunta ? `<span class="pill GRIS" title="Falta decir de qué contrato es">¿contrato?</span>` : "",
    x.vence ? restanPlazo(x.habiles, x.vence) : "", // marco.js: el mismo texto que Hoy (n.º 658)
    esHecho(x) ? chipHecho() : "",
    chips(x.etiquetas),
  ].filter(Boolean).join(" ");
  return `<div class="mitem ${estado.correo.sel === x.id ? "sel" : ""} ${x.estado === "nuevo" && x.carpeta === "recibidos" ? "nuevo" : ""} ${esHecho(x) ? "hecho" : ""}" data-id="${esc(x.id)}" tabindex="0">
    <span class="lvl">${nivel}</span>
    <span class="who">${window.avatarCorreo?.(x) || ""}${esc(x.carpeta === "recibidos" ? x.remitente_nombre || x.remitente || "" : `Para: ${x.remitente_nombre || x.remitente || ""}`)}${x.a_cargo ? `<span class="c-av" title="A cargo de ${esc(x.a_cargo)}">${esc(iniciales(x.a_cargo))}</span>` : ""}</span><span class="when">${x.adjuntos ? `<span title="${x.adjuntos} adjunto(s)">${ico("clip")}</span>` : ""}${esc(fechaCorta(x.fecha))}</span>
    <span class="subj">${esc(x.asunto || "(sin asunto)")}</span>
    <span class="sum">${pastillas ? pastillas + " · " : ""}${esc(x.inicio || "")}</span>
  </div>`;
}

// ------------------------------------------------------------------ el correo abierto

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
    [d, estado.correo.fijos] = await Promise.all([pedir("correo", { id: x.id }), pedir("remitentes_con_nivel").catch(() => estado.correo.fijos || [])]);
  } catch (e) {
    lector.innerHTML = `<div class="error" style="margin:16px">${esc(e)}</div>`;
    return;
  }
  document.querySelector(`.mitem[data-id="${CSS.escape(x.id)}"]`)?.classList.remove("nuevo");
  const razon = (r) => (r ? ` <span class="faint">· ${esc(r)}</span>` : "");
  const quien = x.remitente_nombre || x.remitente || "";
  const recibido = x.carpeta === "recibidos";
  const k = estado.contratos.find((c) => c.codigo === x.contrato);
  const tecla = (t) => ` <kbd>${t}</kbd>`;
  lector.innerHTML = `
    <div class="lector-barra">
      ${recibido ? `<button class="btn ${esHecho(x) ? "" : "primary"}" id="l-hecho" title="Pone o quita la etiqueta «Hecho». Solo en BuildDesk: en su correo no cambia nada (atajo: E)">${ico("hecho")}${pila(["Hecho", "Quitar «Hecho»"], esHecho(x) ? 1 : 0)}${tecla("E")}</button>` : ""}
      ${estado.envio ? `<button class="btn" id="l-responder" title="Atajo: R">${ico("responder")}Responder${tecla("R")}</button>` : ""}
      <span class="grow"></span>
      ${x.enlace_web ? `<button class="btn fantasma" data-enlace="${esc(x.enlace_web)}">${ico("afuera")}Correo web</button>` : ""}
      <button class="btn fantasma" data-relativa="${esc(x.ruta_eml)}" title="Ver el correo original (.eml) aquí mismo; arriba en el visor está «Abrir con Windows»">${ico("archivo")}Original</button>
      <button class="btn fantasma" data-borrar-que="correo" data-borrar-id="${esc(x.id)}" title="Lo borra de BuildDesk, con sus adjuntos (en su correo no cambia nada)">Borrar</button>
    </div>
    <div class="lector-cuerpo">
      <div class="row between"><div class="src">${recibido ? "Recibido en" : "Enviado desde"} ${esc(x.cuenta)}</div>${x.contrato ? ladoContrato(x.contrato) : ""}</div>
      <h2>${esc(x.asunto || "(sin asunto)")}</h2>
      <div class="remite">${avatar(quien)}
        <div style="min-width:0;flex:1 1 160px"><div class="quien">${esc(quien)}</div><div class="dir">${esc(x.remitente || "")}</div></div>
        <div class="small faint" style="text-align:right">${esc(fechaLarga(x.fecha))}<div>${esc(hace(x.fecha))}</div></div>
      </div>
      <div class="meta">
        <b>Para</b><span>${esc(d.para || "—")}</span>
        ${d.cc ? `<b>Copia</b><span>${esc(d.cc)}</span>` : ""}
      </div>
      <div class="ai">
        <div class="row between"><span class="spark">✳</span><b class="grow">Por qué está aquí</b><span class="faint small">la clasificación de BuildDesk (reglas)</span></div>
        <dl>
          <dt>Nivel</dt><dd>${x.prioridad ? `${nivelCorreo(x.prioridad)}${razon(x.prioridad_razon)}` : `<span class="faint">Enviado: no lleva nivel</span>`}</dd>
          <dt>Contrato</dt><dd>${x.contrato ? `<b>${esc(x.contrato)}</b>${k ? ` ${esc(k.nombre)}` : ""}${razon(x.contrato_razon)}` : `<span class="faint">${x.pregunta ? "Falta decir de qué contrato es" : "Ninguno"}</span>`}</dd>
          ${x.vence ? `<dt>Plazo</dt><dd>${restanPlazo(x.habiles, x.vence)} <span class="faint">· ${esc(diaLargo(x.vence))}. Calculado en días hábiles: revíselo.</span></dd>` : ""}
        </dl>
      </div>
      <div class="campos">
        <label for="l-contrato">Contrato</label>
        <span class="row wrap"><select id="l-contrato">${opcionesContrato(x.contrato || "", "Sin contrato")}</select>${estado.contratos.length ? "" : `<span class="small faint">Los contratos se crean en «Contratos».</span>`}</span>
        ${recibido && x.remitente ? `<label for="l-nivel-rem" title="Para este correo y los que lleguen de la misma dirección">Nivel del remitente</label>
        <span class="row wrap"><select id="l-nivel-rem" title="Si BuildDesk clasificó mal a este remitente, escoja su nivel: cambia sus correos por hacer y los que lleguen">${opcionesNivelRemitente(nivelFijo(x.remitente))}</select></span>` : ""}
        <label for="l-cargo">A cargo de</label>
        <span class="row wrap"><select id="l-cargo"><option value="">Nadie</option>${(estado.equipo || []).map((p) => `<option value="${esc(p.id)}" ${d.a_cargo === p.id ? "selected" : ""}>${esc(p.nombre)}</option>`).join("")}</select>${(estado.equipo || []).length ? "" : `<span class="small faint">Su equipo se arma en Contratos › Directorio, en «Quién le escribe».</span>`}</span>
        <label>Etiquetas</label><span class="row wrap" id="l-etiquetas"></span>
        <label for="l-nota">Nota</label>
        <span class="row" style="align-items:flex-start"><textarea id="l-nota" rows="1" style="flex:1" placeholder="Nota suya sobre este correo (si prendió a Claude, Claude también la lee)">${esc(d.nota || "")}</textarea><button class="btn sm" id="l-guardar-nota">Guardar</button></span>
      </div>
      <div class="body">${esc(d.texto || "(sin texto)")}</div>
      <div class="fotos">${d.adjuntos.filter(esImagen).map((a) => `<img alt="${esc(a.nombre)}" title="${esc(a.nombre)}" data-relativa="${esc(a.ruta)}">`).join("")}</div>
      <div>${d.adjuntos.filter((a) => !esImagen(a)).map((a) => `<button class="att" data-relativa="${esc(a.ruta)}">${ico("clip")} ${esc(a.nombre)} <span class="faint">${tamano(a.tamano)}</span></button>`).join("")}</div>
    </div>`;
  const q = (id) => lector.querySelector("#" + id);
  // Hecho ya no saca el correo de la lista (n.º 420): queda abierto, atenuado y con la etiqueta. Si la lista no
  // muestra los hechos (o solo los hechos) y el correo sale de ella, se abre el que quedó en su lugar.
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
  q("l-nivel-rem")?.addEventListener("change", (e) => cambiarNivelRemitente(x.remitente, e.target.value, despues));
  window.quienEsCorreo?.(lector, x); // directorio.js (0.4.5): «¿Quién es?» o su contrato y rol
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

// ------------------------------------------------------------------ 0.4.4 hoy: el nivel de un remitente

// Pedido del usuario: «permiteme cambiar los remitentes de nivel por si se clasificaron mal». Queda como la regla del
// remitente de siempre (datos::nivel): cambia sus correos por hacer y los que lleguen; los hechos no. Con «Deshacer».
const NIVEL_AUTOMATICO = "Como lo decida BuildDesk";
const nivelFijo = (remitente) => (estado.correo.fijos || []).find((f) => f.remitente === String(remitente || "").trim().toLowerCase())?.nivel || "";
const opcionesNivelRemitente = (actual) =>
  `<option value="">${NIVEL_AUTOMATICO}</option>${NIVELES_CORREO.map(([l, n]) => `<option value="${l}" ${actual === l ? "selected" : ""}>${l} · ${esc(n)}</option>`).join("")}`;

async function cambiarNivelRemitente(remitente, nivel, despues = recargarCorreo) {
  try {
    const cambio = await pedir("nivel_remitente", { remitente, nivel: nivel || null });
    const n = cambio.correos.length;
    const cuantos = n ? ` ${n === 1 ? "Cambió 1 correo por hacer" : `Cambiaron ${n} correos por hacer`}.` : "";
    avisoConDeshacer( // hoy.js
      nivel
        ? `Listo: lo de ${cambio.remitente} queda en ${nivel}, también lo que llegue.${cuantos}`
        : `Listo: BuildDesk vuelve a decidir el nivel de ${cambio.remitente}.${cuantos}`,
      async () => {
        const vueltos = await pedir("deshacer_nivel", { cambio });
        aviso(vueltos ? "Deshecho: quedó como estaba." : "Deshecho: la regla quedó como estaba.");
        await despues();
      }
    );
    await despues();
  } catch (e) {
    fallo(e);
  }
}

// El submenú del clic derecho en la lista (menu.js).
function itemsNivelRemitente(x) {
  const actual = nivelFijo(x.remitente);
  return [
    ...NIVELES_CORREO.map(([l, n]) => ({ t: `${l} · ${n}`, marca: actual === l ? "✓" : "", f: () => cambiarNivelRemitente(x.remitente, l) })),
    "-",
    { t: NIVEL_AUTOMATICO, marca: actual ? "" : "✓", f: () => cambiarNivelRemitente(x.remitente, "") },
  ];
}

// Sistema › Etiquetas › Reglas de contrato: los remitentes con nivel fijo, para quitarlos (sistema.js).
async function confNivelesRemitente() {
  const fijos = await pedir("remitentes_con_nivel");
  const caja = document.createElement("div");
  caja.className = "card mt";
  caja.id = "niveles-remitente";
  caja.innerHTML = `<h2>Remitentes con nivel fijo (${fijos.length})</h2>
    <p class="sub">Los que usted cambió en Correo con «Nivel del remitente». «Quitar» deja que BuildDesk vuelva a decidir: también cambia sus correos por hacer.</p>
    ${fijos.length ? `<table><thead><tr><th>Remitente</th><th>Nivel</th><th></th></tr></thead><tbody>${fijos.map((f, i) => `<tr><td style="overflow-wrap:anywhere"><b>${esc(f.remitente)}</b></td><td>${nivelCorreo(f.nivel)}</td><td style="text-align:right"><button class="btn sm" data-quitar-nivel="${i}">Quitar</button></td></tr>`).join("")}</tbody></table>` : `<div class="small faint">Ninguno: BuildDesk decide el nivel de todos.</div>`}`;
  $("niveles-remitente")?.remove();
  $("conf")?.append(caja);
  caja.querySelectorAll("[data-quitar-nivel]").forEach((b) =>
    b.addEventListener("click", () => cambiarNivelRemitente(fijos[b.dataset.quitarNivel].remitente, "", partesSistema.reglas))
  );
}
