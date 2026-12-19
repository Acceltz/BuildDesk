// Versión 0.4.0: «Hoy» como el prototipo del usuario (solo el diseño, nunca sus datos de ejemplo).
// - Pestañas de arriba: Pendientes y Gerencia (en construcción). Dentro de Pendientes, en píldoras: Pendientes,
//   Avisos a obra (en construcción) y Por revisar (la vista «preguntas» de siempre).
// - La tabla de pendientes: filtros arriba con su número, búsqueda, y las columnas Fecha, Restan (días hábiles, con
//   festivos, contados en Rust: comando `hoy_tabla`), Qué, Contrato, Tipo y Responsable, con el botón para abrir.
// - Debajo, lo que Hoy ya tenía y no es una fila: el Resumen del día (resumen.js), Mi equipo y Estado.
// Va ANTES de app.js (como marco.js): aquí solo se declara; usa lo de app.js (pedir, esc, ico, estado, ir…) solo al
// llamarse. Todo texto de otras personas (asuntos, nombres, mensajes) va con esc().
"use strict";

// Las pestañas nuevas de Hoy. «Por revisar» y «Avisos a obra» van como píldoras dentro de Pendientes: siguen siendo
// vistas de la sección Hoy (ir("preguntas") y la paleta siguen andando), pero su pestaña de arriba no se ve (hoy.css).
const HOY_PILDORAS = [["hoy", "Pendientes"], ["avisos-obra", "Avisos a obra"], ["preguntas", "Por revisar"]];
{
  const s = SECCIONES.find((x) => x.id === "hoy");
  // Las pestañas van ya, para el primer ir("hoy") de app.js (pinta las pestañas antes de DOMContentLoaded); sus vistas
  // se registran cuando app.js ya declaró `vistas` (este archivo va antes; agregarPestana no las repite).
  s.pestanas.push(["avisos-obra", "Avisos a obra"], ["gerencia", "Gerencia"]);
  document.addEventListener("DOMContentLoaded", () => {
    I.descartar = '<circle cx="12" cy="12" r="9"/><path d="m5.6 5.6 12.8 12.8"/>'; // 0.4.4 hoy: el icono de «Descartar» (app.js)
    agregarPestana("hoy", "avisos-obra", "Avisos a obra", verEnConstruccion); // marco.js
    agregarPestana("hoy", "gerencia", "Gerencia", verEnConstruccion);
  });
  // Cada vez que el marco pinta las pestañas (al ir a una vista) se ponen las píldoras de Hoy, o se quitan.
  new MutationObserver(pildorasHoy).observe(document.getElementById("pestanas"), { childList: true, attributes: true }); // `$` es de app.js
}

function pildorasHoy() {
  let caja = $("hoy-pildoras");
  if (!caja) {
    caja = document.createElement("div");
    caja.id = "hoy-pildoras";
    $("pestanas").after(caja);
  }
  const actual = estado.vista;
  caja.hidden = !HOY_PILDORAS.some(([v]) => v === actual);
  if (caja.hidden) return (caja.innerHTML = "");
  // Por revisar y Avisos a obra son parte de «Pendientes»: esa pestaña de arriba queda marcada.
  const arriba = document.querySelector('#pestanas [data-pestana="hoy"]');
  if (arriba && actual !== "hoy") {
    arriba.classList.add("on");
    arriba.setAttribute("aria-selected", "true");
  }
  pildoras(caja, HOY_PILDORAS.filter(([v]) => vistaVisible(v)), actual, (v) => v !== estado.vista && ir(v)); // marco.js (0.4.5: la -a sin «en construcción»)
  const revisar = caja.querySelector('[data-pildora="preguntas"]');
  revisar.insertAdjacentHTML("beforeend", ` <span class="n" data-espejo="b-preguntas"></span>`);
  copiarContadores(); // marco.js: el número de Por revisar, el mismo del menú
}

// ------------------------------------------------------------------ la tabla de pendientes

const MESES_CORTOS = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
// AAAA-MM-DD del día local de una fecha ISO (UTC) o de un día.
function diaDeFecha(iso) {
  if (!iso) return "";
  if (/^\d{4}-\d{2}-\d{2}$/.test(iso)) return iso;
  const d = new Date(iso);
  if (isNaN(d)) return "";
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}
// «14 dic», con el año si no es el de hoy.
function fechaTabla(dia) {
  if (!dia) return "—";
  const [a, m, d] = dia.split("-").map(Number);
  return `${d} ${MESES_CORTOS[m - 1]}${a !== new Date().getFullYear() ? ` ${a}` : ""}`;
}

const TIPOS_HOY = { correo: "Correo", wa: "WhatsApp", propuesta: "Propuesta de Claude", claude: "Claude principal" };
// Los filtros de arriba de la tabla (como `views` del prototipo). Los de tipo solo salen si tienen algo.
const FILTROS_HOY = [
  ["todo", "Todo", () => true, true],
  ["vencido", "Vencido y hoy", (r) => r.habiles != null && r.habiles <= 0, true],
  ["semana", "Esta semana", (r) => r.plazo && r.dias <= 7, true],
  ["P1", "Urgentes", (r) => r.prio === "P1"],
  ["P2", "Piden algo", (r) => r.prio === "P2"],
  ["correo", "Correo", (r) => r.tipo === "correo"],
  ["wa", "WhatsApp", (r) => r.tipo === "wa"],
  ["propuesta", "Propuestas de Claude", (r) => r.tipo === "propuesta"],
  ["claude", "Claude principal", (r) => r.tipo === "claude"],
];

// Las filas: correos que piden algo o con plazo, chats esperando, propuestas de Claude y lo pendiente según el
// Claude principal que no esté ya en la tabla.
function filasHoy(h, propuestas, deClaude) {
  const filas = [];
  for (const x of h.correos) {
    const plazo = x.vence ? x.vence.slice(0, 10) : "";
    const habiles = plazo ? h.habiles[plazo] ?? null : null;
    const quien = x.remitente_nombre || x.remitente || "";
    filas.push({
      clave: `c:${x.id}`,
      tipo: "correo",
      dia: plazo || diaDeFecha(x.fecha),
      fecha: x.fecha,
      plazo: !!plazo,
      vence: plazo || "",
      dias: plazo ? diasHasta(plazo) : null,
      habiles,
      prio: x.prioridad === "P1" || x.prioridad === "P2" ? x.prioridad : "",
      que: x.asunto || "(sin asunto)",
      sub: [quien, x.inicio].filter(Boolean).join(" · "),
      contrato: x.contrato || "",
      resp: x.a_cargo || "",
      abrir: () => abrirCorreoAparte(x, verHoy),
      fuente: ["correo", x.id],
      acciones: [["Hecho", () => hechoRapido(x), "en su correo no cambia nada", "hecho"], DESCARTAR_HOY],
    });
  }
  for (const c of h.chats) {
    const nombre = c.nombre || c.canal_id.split("@")[0];
    const que = c.texto || { image: "Foto", video: "Video", audio: "Audio", document: "Documento", sticker: "Sticker" }[c.tipo] || "";
    filas.push({
      clave: `w:${c.id}`,
      tipo: "wa",
      chat: c,
      dia: diaDeFecha(c.fecha),
      fecha: c.fecha,
      que: nombre,
      grupo: c.es_grupo,
      vigilado: c.vigilado,
      sub: `${c.es_grupo && c.quien ? `${c.quien}: ` : ""}${que}`,
      contrato: c.contrato || "",
      abrir: () => irAlChat(c.id),
      fuente: ["wa_chat", c.id],
      acciones: [["Ya está", () => yaEsta(c), "lo atendí; deja de salir aquí hasta que le escriban algo nuevo", "hecho"], DESCARTAR_HOY],
    });
  }
  // Un borrador de respuesta es una fila (se copia desde aquí); las demás propuestas (contrato, prioridad,
  // etiqueta…) van juntas en una sola fila, para que no tapen lo demás.
  const borradores = propuestas.filter((p) => p.tipo === "respuesta");
  for (const p of borradores) {
    filas.push({
      clave: `p:${p.id}`,
      tipo: "propuesta",
      dia: diaDeFecha(p.creada),
      fecha: p.creada,
      prio: p.urgente ? "P1" : "",
      urgente: p.urgente,
      que: `Borrador de respuesta para ${p.objeto_tipo === "correo" ? "el correo" : "el chat"} «${p.objeto || "(ya no está)"}»`,
      sub: p.valor.length > 160 ? p.valor.slice(0, 160) + "…" : p.valor,
      abrir: () => ir("propuestas"),
      acciones: [["Copiar", () => copiarBorradorHoy(p), "Copia el texto para pegarlo donde lo vaya a enviar"]],
    });
  }
  const otras = propuestas.filter((p) => p.tipo !== "respuesta");
  if (otras.length) {
    const tipos = [...new Set(otras.map((p) => (tiposPropuesta[p.tipo] || p.tipo).toLowerCase()))].join(", ");
    const ultima = otras.map((p) => p.creada).sort().pop();
    filas.push({
      clave: "p:otras",
      tipo: "propuesta",
      dia: diaDeFecha(ultima),
      fecha: ultima,
      que: `${otras.length === 1 ? "Una propuesta" : `${otras.length} propuestas`} de Claude por revisar`,
      sub: tipos,
      abrir: () => ir("propuestas"),
      acciones: [],
    });
  }
  // Lo pendiente del Claude principal que no sale ya arriba (chats de más de dos días, correos más viejos,
  // conversaciones que quedaron a medias). Los «… y N más» y el número de Por revisar no son una fila.
  const ya = new Set(filas.map((f) => f.clave));
  for (const p of deClaude) {
    if (!p.id || p.tipo === "preguntas" || p.tipo === "propuestas") continue;
    if (p.tipo === "borrador" && (ya.has(`p:${p.propuesta}`) || ya.has(`w:${p.id}`))) continue;
    if ((p.tipo === "chat" && ya.has(`w:${p.id}`)) || (p.tipo === "correo" && ya.has(`c:${p.id}`))) continue;
    const abrir =
      p.tipo === "correo"
        ? async () => abrirCorreoAparte(await pedir("correo_del_resumen", { id: p.id }), verHoy)
        : p.tipo === "etiqueta"
          ? () => {
              fija().sel = p.id; // claude.js
              ir("claude");
            }
          : () => irAlChat(p.id);
    const fuente = p.tipo === "correo" ? ["correo", p.id] : p.tipo === "chat" ? ["wa_chat", p.id] : null;
    filas.push({
      clave: `k:${p.tipo}:${p.id}`,
      tipo: "claude",
      dia: diaDeFecha(p.fecha) || diaDeFecha(new Date().toISOString()),
      fecha: p.fecha || "",
      que: p.titulo || p.texto,
      sub: p.titulo ? p.texto : "",
      abrir: () => Promise.resolve(abrir()).catch(fallo),
      fuente,
      acciones: fuente ? [DESCARTAR_HOY] : [],
    });
  }
  // Primero lo urgente (vencido, de hoy o P1), luego lo que tiene plazo (el más cercano antes) y luego lo más nuevo.
  const rango = (r) => ((r.habiles != null && r.habiles <= 0) || r.prio === "P1" ? 0 : 1);
  return filas.sort((a, b) => rango(a) - rango(b) || (b.plazo ? 1 : 0) - (a.plazo ? 1 : 0) || (a.plazo && b.plazo ? a.dias - b.dias : String(b.fecha).localeCompare(String(a.fecha))));
}

async function copiarBorradorHoy(p) {
  try {
    copiarTexto(p.valor);
    await pedir("resolver_propuesta", { id: p.id, aceptar: true });
    aviso("Texto copiado: péguelo donde lo vaya a enviar.");
  } catch (e) {
    fallo(e);
  }
  verHoy();
}

// Lo que pide atención, junto en una tabla. Lo mismo que antes, con el diseño del prototipo.
async function verHoy({ suave } = {}) {
  const [h, i, propuestas, deClaude] = await Promise.all([
    pedir("hoy_tabla"),
    estado.inicio || pedir("inicio"),
    pedir("propuestas").catch(() => []),
    pedir("claude_pendientes").catch(() => []),
  ]);
  estado.equipo = await pedir("equipo");
  await cargarNumeros();
  if (estado.vista !== "hoy") return; // el usuario ya se fue a otra sección
  const ahora = new Date();
  subtitulo(ahora.toLocaleDateString("es-CO", { weekday: "long", day: "numeric", month: "long", year: "numeric" }));
  $("b-correo").textContent = h.correos.filter((x) => x.prioridad === "P1").length || ""; // de todos los contratos
  const f = estado.hoy;
  if (!FILTROS_HOY.some(([k]) => k === f.filtro)) f.filtro = "todo";
  f.q ||= "";
  // El filtro «Contrato» de arriba (marco.js): lo que no es de ese contrato (propuestas, lo del Claude principal) no sale.
  const todas = filasHoy(h, propuestas, deClaude).filter(
    (r) => (!contratoFiltro() || r.contrato === contratoFiltro()) && (r.tipo !== "wa" || pasaNumero(r.chat, f.numero))
  );
  const cuenta = (k) => todas.filter(FILTROS_HOY.find((x) => x[0] === k)[2]).length;
  const malas = i.cuentas.filter((c) => c.estado === "error");
  const nadaQueHacer = !i.cuentas.length && !i.whatsapp;
  // Los números de siempre, en la línea del prototipo; cada uno lleva a lo suyo.
  const numero = (n, [uno, varios], a) => `<button class="kl" ${a}><b>${n}</b> ${esc(n === 1 ? uno : varios)}</button>`;
  const enfocado = document.activeElement?.id === "h-q" ? $("h-q").selectionStart : null;
  const html = `
    ${window.tarjetaActualizado ? await tarjetaActualizado() : ""}
    ${primerosPasos(i) ?? (nadaQueHacer ? `<div class="info mb">Para empezar, agregue una cuenta de correo o vincule WhatsApp en <b>Sistema</b>. <button class="btn sm primary" id="h-empezar">Ir a Sistema</button></div>` : "")}
    ${malas.length ? `<div class="error mb row" style="white-space:normal">${ico("alerta")}<span class="grow">${malas.length === 1 ? "Una cuenta de correo no se pudo leer" : `${malas.length} cuentas de correo no se pudieron leer`}: ${malas.map((c) => `<b title="${esc(c.ultimo_error || "")}">${esc(c.direccion)}</b>`).join(", ")}. Lo nuevo de esas cuentas no está llegando.</span><button class="btn sm" data-ir-conf="cuentas">Ver el error</button></div>` : ""}
    ${avisoNumeros()}${await avisoEspacio()}
    <div class="kline mb hoy-numeros">
      ${numero(cuenta("P1"), ["urgente", "urgentes"], `data-filtro="P1" title="Correos P1"`)}
      ${numero(cuenta("P2"), ["pide algo", "piden algo"], `data-filtro="P2" title="Correos P2"`)}
      ${numero(cuenta("semana"), ["plazo esta semana", "plazos esta semana"], `data-filtro="semana"`)}
      ${numero(cuenta("wa"), ["chat esperando", "chats esperando"], `data-filtro="wa"`)}
      ${numero(i.preguntas, ["sin contrato", "sin contrato"], `data-ir="preguntas" title="Hoy › Por revisar (de todos los contratos)"`)}
      ${numero(i.propuestas, ["propuesta de Claude", "propuestas de Claude"], `data-ir="propuestas" title="Claude › Propuestas de Claude (de todos los contratos)"`)}
    </div>
    <div class="dt-views" id="h-vistas">${FILTROS_HOY.filter(([k, , , siempre]) => siempre || k === f.filtro || cuenta(k))
      .map(([k, n]) => `<button class="${k === f.filtro ? "on" : ""}" data-filtro="${k}">${esc(n)}<span class="n">${cuenta(k)}</span></button>`)
      .join("")}</div>
    <div class="dt-bar"><input id="h-q" placeholder="Buscar en la tabla" value="${esc(f.q)}" aria-label="Buscar en la tabla"><span id="h-chips" class="row wrap" style="gap:6px"></span><span class="grow"></span>${filtroNumero("h-numero", f.numero)}</div>
    <div id="h-tabla"></div>
    ${descartadosHoy(h.descartados || [])}
    <div id="h-resumen" class="mt"></div>
    <div class="grid g2 hoy-abajo">
      <div class="card sinpad">
        <div class="card-cab"><h2>Mi equipo</h2><span class="faint small">correos a cargo</span></div>
        ${h.a_cargo.length ? h.a_cargo.map((p) => `<div class="plazo" data-cargo="${esc(p.id)}">${avatar(p.nombre, true)}<span class="grow">${esc(p.nombre)}</span><span class="pill ${p.correos ? "AZUL" : "GRIS"}">${p.correos}</span></div>`).join("") : `<div class="small faint" style="padding:14px 16px">Arme su equipo en Contratos › Directorio, en «Quién le escribe», para ponerles correos a cargo.</div>`}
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
    </div>`;
  if (estado.vista !== "hoy") return; // mientras se leía la base, el usuario se fue a otra sección
  const v = $("vista");
  // 0.4.1 (n.º 711): llegó algo y Hoy se vería igual: no se repinta.
  const firma = JSON.stringify([html, todas, h.a_cargo]);
  if (suave && f.firma === firma && $("h-tabla")) return;
  f.firma = firma;
  f.escogida = $("h-tabla")?.querySelector("tr.sel")?.dataset.clave; // n.º 654: al repintar (llegó algo) sigue escogida
  v.innerHTML = html;
  window.engancharActualizado?.(v); // actualizar.js (0.4.3): «BuildDesk se actualizó» y su «Entendido»
  const tabla = { todas, conResp: h.a_cargo.length > 0 || todas.some((r) => r.resp) };
  pintarTablaHoy(tabla);
  v.querySelectorAll("[data-filtro]").forEach((b) =>
    b.addEventListener("click", () => {
      f.filtro = f.filtro === b.dataset.filtro && b.classList.contains("kl") ? "todo" : b.dataset.filtro;
      verHoy();
    })
  );
  v.querySelectorAll(".kl[data-ir]").forEach((b) => b.addEventListener("click", () => ir(b.dataset.ir)));
  $("h-empezar")?.addEventListener("click", () => irSistema("cuentas"));
  engancharPrimeros(i); // primeros.js (0.4.3 instalador)
  $("h-numero")?.addEventListener("change", (e) => {
    f.numero = e.target.value;
    verHoy();
  });
  const q = $("h-q");
  q.addEventListener("input", () => {
    f.q = q.value;
    pintarTablaHoy(tabla);
  });
  // Si el usuario estaba escribiendo cuando llegó algo nuevo, sigue escribiendo donde iba.
  if (enfocado != null) {
    q.focus();
    q.setSelectionRange(enfocado, enfocado);
  }
  engancharDescartados(v, h.descartados || []);
  engancharArreglos(v); // numeros.js
  window.pintarResumen?.(); // resumen.js (paso 4.7b)
  v.querySelectorAll("[data-cargo]").forEach((el) =>
    el.addEventListener("click", () => {
      Object.assign(estado.correo, { a_cargo: el.dataset.cargo, origen: "", cuenta: "", prioridad: "", contrato: "", etiqueta: "", hechos: "", sel: null, limite: 300 });
      ir("correo");
    })
  );
}

// Solo la tabla y los chips (al escribir en «Buscar en la tabla» no se repinta lo demás ni se pierde el cursor).
function pintarTablaHoy(tabla) {
  const f = estado.hoy;
  const filtro = FILTROS_HOY.find(([k]) => k === f.filtro);
  const buscar = sinAcentos(f.q.trim());
  const filas = tabla.todas.filter(filtro[2]).filter((r) => !buscar || sinAcentos([r.que, r.sub, r.contrato, TIPOS_HOY[r.tipo], r.resp].join(" ")).includes(buscar));
  const chips = [
    contratoFiltro() ? `<span class="chipf">Contrato: ${esc(contratoFiltro())}<button data-quitar="contrato" title="Quitar">×</button></span>` : "",
    f.filtro !== "todo" ? `<span class="chipf">Vista: ${esc(filtro[1])}<button data-quitar="vista" title="Quitar">×</button></span>` : "",
    f.q.trim() ? `<span class="chipf">Texto: «${esc(f.q.trim())}»<button data-quitar="texto" title="Quitar">×</button></span>` : "",
  ].join("");
  $("h-chips").innerHTML = chips + (chips ? `<button class="btn sm fantasma" data-quitar="todo">Limpiar</button>` : "");
  const cols = [["Fecha"], ["Restan"], ["Qué"], ["Contrato"], ["Tipo", "h-tipo"], ...(tabla.conResp ? [["Responsable"]] : []), [""]];
  const quitado = [contratoFiltro() && "el contrato", f.filtro !== "todo" && "la vista", f.q.trim() && "el texto"].filter(Boolean);
  const vacia = `<tr><td colspan="${cols.length}"><div class="empty">${ico("hecho")}<b>Nada pendiente aquí</b>${
    quitado.length ? `<span>Pruebe quitar un filtro: ${esc(quitado.join(", "))}.</span>` : `<span>No hay correos que pidan algo, plazos cercanos, chats esperando ni propuestas de Claude.</span>`
  }</div></td></tr>`;
  const escogida = $("h-tabla").querySelector("tr.sel")?.dataset.clave ?? f.escogida; // n.º 654: la fila escogida sigue escogida
  const fila = (r, n) => {
    const cls = (r.habiles != null && r.habiles <= 0) || r.prio === "P1" ? "rP1" : (r.habiles != null && r.habiles <= 3) || r.prio === "P2" ? "rP2" : "";
    const prio = r.urgente ? `<span class="pill P1">Urgente</span> ` : r.prio ? `<span class="pill ${r.prio}">${r.prio}</span> ` : "";
    const campana = r.vigilado ? `<span title="Avisa cada mensaje">${ico("campana")}</span> ` : "";
    const extras = `${r.grupo ? ` <span class="pill GRIS">Grupo</span>` : ""}${r.chat ? pillNumeros(r.chat) : ""}`;
    return `<tr class="clic ${cls}${r.clave === escogida ? " sel" : ""}" data-n="${n}" data-clave="${esc(r.clave)}" tabindex="0">
      <td class="h-fecha"><b>${esc(fechaTabla(r.dia))}</b></td>
      <td class="h-restan">${r.plazo ? restanPlazo(r.habiles, r.vence) : `<span class="faint">—</span>`}</td>
      <td class="h-que">${prio}${campana}<span class="h-que-t">${esc(r.que)}</span>${extras}${r.sub ? `<div class="faint small h-sub">${esc(r.sub)}</div>` : ""}</td>
      <td class="h-contrato">${r.contrato ? `${esc(r.contrato)} ${ladoContrato(r.contrato)}` : `<span class="faint">—</span>`}</td>
      <td class="h-tipo">${esc(TIPOS_HOY[r.tipo])}</td>
      ${tabla.conResp ? `<td>${r.resp ? esc(r.resp) : `<span class="faint">—</span>`}</td>` : ""}
      <td class="h-acciones">${r.acciones.map(([t, , titulo, icono], k) => (icono ? `<button class="btn sm solo-ico" data-acc="${k}" title="${esc(`${t}: ${titulo}`)}" aria-label="${esc(t)}">${ico(icono)}</button>` : `<button class="btn sm" data-acc="${k}" title="${esc(titulo)}">${esc(t)}</button>`)).join("")}<button class="btn sm" data-abrir title="Abrir">Abrir</button></td>
    </tr>`;
  };
  $("h-tabla").innerHTML = `<div class="dtw hoy-tabla"><table><thead><tr>${cols.map(([c, k]) => `<th${k ? ` class="${k}"` : ""}>${esc(c)}</th>`).join("")}</tr></thead><tbody>${filas.length ? filas.map(fila).join("") : vacia}</tbody></table></div>`;
  $("h-chips").querySelectorAll("[data-quitar]").forEach((b) =>
    b.addEventListener("click", () => {
      const que = b.dataset.quitar;
      if (que === "vista" || que === "todo") f.filtro = "todo";
      if (que === "texto" || que === "todo") f.q = "";
      if ((que === "contrato" || que === "todo") && contratoFiltro()) return ponerContrato(""); // marco.js: repinta
      verHoy();
    })
  );
  $("h-tabla").querySelectorAll("tr[data-n]").forEach((tr) => {
    const r = filas[tr.dataset.n];
    tr.addEventListener("click", (ev) => {
      const acc = ev.target.closest("[data-acc]");
      if (acc) return r.acciones[acc.dataset.acc][1](r);
      r.abrir();
    });
    tr.addEventListener("keydown", (ev) => ev.key === "Enter" && ev.target === tr && r.abrir());
  });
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

// ------------------------------------------------------------------ 0.4.4 hoy: «Descartar»

// Pedido del usuario: «añade una opcion de descartar en la pestaña de hoy para los pendientes». Junto al ✓: saca la
// fila de Hoy sin contarla como hecha (en Correo y en WhatsApp sigue igual), con «Deshacer». Si al chat le escriben
// algo nuevo que pide respuesta, vuelve solo; lo descartado se ve debajo de la tabla y se devuelve con un toque.
const DESCARTAR_HOY = ["Descartar", (r) => descartarHoy(r), "la saca de Hoy sin contarla como hecha; en Correo y WhatsApp sigue igual", "descartar"];

async function descartarHoy(r) {
  const [objeto_tipo, objeto_id] = r.fuente;
  try {
    await pedir("hoy_descartar", { objeto_tipo, objeto_id });
    avisoConDeshacer(
      objeto_tipo === "correo" ? "Descartado: salió de Hoy. En Correo sigue igual." : "Descartado: salió de Hoy. Si le escriben algo nuevo, vuelve solo.",
      async () => {
        await pedir("hoy_deshacer_descarte", { objeto_tipo, objeto_id });
        aviso("Volvió a Hoy.");
        await verHoy();
      }
    );
    await verHoy();
  } catch (e) {
    fallo(e);
  }
}

// Lo descartado (de los últimos 30 días), plegado debajo de la tabla.
function descartadosHoy(lista) {
  if (!lista.length) return "";
  const titulo = (x) => (x.objeto_tipo === "wa_chat" ? String(x.titulo || "").split("@")[0] : x.titulo) || "(sin asunto)";
  return `<details class="mt h-descartados" id="h-descartados" ${estado.hoy.verDescartados ? "open" : ""}>
    <summary class="small">Descartados (${lista.length}) <span class="faint">· salieron de Hoy sin contar como hechos</span></summary>
    <div class="card sinpad mt">${lista
      .map((x, n) => `<div class="plazo"><span class="grow"><b>${esc(titulo(x))}</b> <span class="faint small">· ${x.objeto_tipo === "correo" ? "Correo" : "WhatsApp"}${x.quien ? ` · ${esc(x.quien)}` : ""} · descartado ${esc(hace(x.fecha))}</span></span><button class="btn sm" data-devolver="${n}" title="Vuelve a salir en la tabla de Hoy">Devolver a Hoy</button></div>`)
      .join("")}</div>
  </details>`;
}

function engancharDescartados(v, lista) {
  $("h-descartados")?.addEventListener("toggle", (e) => (estado.hoy.verDescartados = e.target.open));
  v.querySelectorAll("[data-devolver]").forEach((b) =>
    b.addEventListener("click", async () => {
      const x = lista[b.dataset.devolver];
      try {
        await pedir("hoy_deshacer_descarte", { objeto_tipo: x.objeto_tipo, objeto_id: x.objeto_id });
        aviso("Volvió a Hoy.");
        await verHoy();
      } catch (e) {
        fallo(e);
      }
    })
  );
}

// Un aviso abajo con «Deshacer» (Descartar en Hoy, el nivel de un remitente en Correo). Es el mismo aviso de app.js;
// el texto va con textContent (puede traer una dirección de otra persona).
function avisoConDeshacer(texto, deshacer) {
  const t = $("aviso");
  const s = document.createElement("span");
  s.textContent = texto;
  const b = document.createElement("button");
  b.className = "btn sm";
  b.textContent = "Deshacer";
  b.addEventListener("click", async () => {
    t.classList.remove("on");
    try {
      await deshacer();
    } catch (e) {
      fallo(e);
    }
  });
  t.replaceChildren(s, b);
  t.classList.remove("mal");
  t.classList.add("on", "con-boton");
  clearTimeout(aviso.reloj);
  aviso.reloj = setTimeout(() => t.classList.remove("on", "con-boton"), 9000);
}
