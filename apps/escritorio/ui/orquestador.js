// Versión 3.7: la sección Claude como vista del orquestador (08-decisiones n.º 444 y 446). A un lado la lista de
// conversaciones: arriba el orquestador (el Claude principal), luego los agentes que desplegó y los borradores del
// Vigilante, luego el Claude de cada etiqueta y abajo lo guardado; cada una con su estado. Al tocar una se ve entera
// y, si se puede, se le escribe. claude.js arma la sección (verClaude) y la conversación del orquestador y de cada
// etiqueta (pintarFija); aquí lo demás: la lista, los agentes, los borradores del Vigilante y lo guardado.

const estadosConversacion = {
  trabajando: ["AZUL", "Trabajando"],
  espera: ["P2", "Espera su respuesta"],
  abierta: ["OK", "Abierta"],
  archivada: ["GRIS", "Archivada"],
  antigua: ["P4", "Antigua"],
};

const pillEstado = (i) => {
  const [clase, texto] = estadosConversacion[i.estado] || ["GRIS", i.estado];
  const titulo = i.estado === "antigua" ? "Su sesión de Claude Code ya no está en este PC: se lee lo guardado en BuildDesk; al seguirla empieza una nueva con eso" : "";
  return `<span class="pill ${clase}" ${titulo ? `title="${esc(titulo)}"` : ""}>${esc(texto)}${i.detalle ? ` · ${esc(i.detalle)}` : ""}</span>`;
};

const gruposConversacion = [
  ["orquestador", ""],
  ["agentes", "Agentes y Vigilante"],
  ["etiquetas", "Claude de cada etiqueta"],
  ["anteriores", "Guardadas"],
];

// La lista (el lado izquierdo de la sección Claude).
function listaConversaciones(l, sel) {
  const item = (i) => `<div class="mitem orq-item ${sel === i.clave ? "sel" : ""}" data-clave="${esc(i.clave)}" style="display:block">
      <div class="row" style="gap:6px"><b class="grow orq-nombre">${esc(i.nombre)}</b><span class="small faint">${esc(hace(i.fecha))}</span></div>
      <div class="row" style="gap:6px"><span class="small faint grow orq-tema">${esc(i.tema || "")}</span>${pillEstado(i)}</div>
    </div>`;
  return gruposConversacion
    .map(([g, titulo]) => {
      const suyos = l.items.filter((i) => i.grupo === g);
      // 0.4.4 claude: «Agregar agente» junto a la lista de agentes (poder.js).
      if (!suyos.length) return g === "agentes" ? `<h3 class="small row" style="margin:14px 12px 4px"><span class="grow">${titulo}</span>${botonAgregarAgente()}</h3><p class="small faint" style="margin:0 12px 6px">Cuando le pida a Claude varias cosas, abre un agente para cada persona o tarea y aparece aquí. También puede abrir uno usted con «Agregar agente».</p>` : "";
      // Versión 3.9: «Hecho por Claude» (acciones.js), debajo del orquestador.
      return `${titulo ? `<h3 class="small row" style="margin:14px 12px 4px"><span class="grow">${titulo}</span>${g === "agentes" ? botonAgregarAgente() : ""}</h3>` : ""}${suyos.map(item).join("")}${g === "orquestador" ? itemHecho(sel) : ""}`;
    })
    .join("");
}

function engancharLista() {
  engancharAgregarAgente(); // 0.4.4 claude (poder.js)
  document.querySelectorAll("#cf-lista [data-clave]").forEach((b) =>
    b.addEventListener("click", () => {
      const f = fija();
      f.sel = b.dataset.clave;
      verClaude();
    })
  );
}

// Mientras algún agente trabaja, la lista (y el agente abierto) se pone al día sola, sin tocar lo que se escribe.
function vigilarConversaciones() {
  const f = fija();
  clearTimeout(f.reloj);
  const algo = f.lista?.items.some((i) => i.estado === "trabajando");
  if (!algo) return;
  f.reloj = setTimeout(async () => {
    if (estado.vista !== "claude" || !$("cf-lista")) return;
    let l;
    try {
      l = await pedir("orquestador_lista");
    } catch {
      return;
    }
    if (estado.vista !== "claude" || !$("cf-lista")) return;
    const antes = f.lista?.items.find((i) => i.clave === f.sel);
    const ahora = l.items.find((i) => i.clave === f.sel);
    f.lista = l;
    const bajado = $("cf-lista").scrollTop;
    $("cf-lista-items").innerHTML = listaConversaciones(l, f.sel);
    $("cf-lista").scrollTop = bajado;
    engancharLista();
    if (antes && ahora && (antes.estado !== ahora.estado || antes.detalle !== ahora.detalle) && !f.sel.startsWith("principal") && !f.sel.startsWith("etiqueta:")) pintarOtra(f.sel);
    else progresoAgentes(); // 0.4.4 claude (poder.js)
    vigilarConversaciones();
  }, 4000);
}

// Una conversación que no es la del orquestador ni la de una etiqueta: un agente, un borrador del Vigilante o una
// guardada.
async function pintarOtra(clave) {
  const p = $("cf-panel");
  if (!p) return;
  const f = fija();
  const i = f.lista?.items.find((x) => x.clave === clave);
  let a;
  try {
    a = await pedir("orquestador_abrir", { clave });
  } catch (e) {
    p.innerHTML = `<div class="cl-cuerpo"><div class="error">${esc(e)}</div></div>`;
    return;
  }
  if (!$("cf-panel") || fija().sel !== clave || !i) return;
  const tipo = clave.split(":")[0];
  const botones = [];
  if (i.detener) botones.push('<button class="btn sm peligro" id="cf-detener" title="Lo cierra ya. Lo que propuso hasta ahora se queda">Detener</button>');
  if (i.terminal) botones.push('<button class="btn sm" id="cf-terminal-otra">Abrir en terminal</button>');
  if (i.archivar) botones.push('<button class="btn sm fantasma" id="cf-archivar">Archivar</button>');
  if (i.borrar) botones.push('<button class="btn sm fantasma" id="cf-borrar" title="Lo borra de BuildDesk con lo hablado, su carpeta y su sesión de Claude Code. Lo que propuso se queda">Borrar</button>');
  if (i.desarchivar) botones.push(`<button class="btn sm ${tipo === "conv" ? "primary" : "fantasma"}" id="cf-desarchivar">${i.estado === "antigua" && tipo === "conv" ? "Seguir" : "Desarchivar"}</button>`);
  let intro = "";
  if (a.agente) {
    const ag = a.agente;
    const chats = JSON.parse(ag.chats || "[]");
    const alcance = ag.etiqueta ? `la etiqueta «${esc(ag.etiqueta)}»` : (chats.length === 1 ? "el chat que se le dio" : `los ${chats.length} chats que se le dieron`);
    intro = `<div class="cl-intro small muted">Lo abrió Claude (o usted, con «Agregar agente»). De BuildDesk solo ve ${alcance}; puede leer archivos del PC, pero solo escribe en su propia carpeta; deja propuestas (nunca envía). ${ag.modelo ? `Modelo: <b>${esc(ag.modelo)}</b>.` : ""}</div>`;
  } else if (tipo === "vigilante") {
    intro = `<div class="cl-intro small muted">El Vigilante leyó un mensaje nuevo de este chat y escribió este borrador. El borrador está en el chat y en «Propuestas»; no se envía solo.</div>`;
  } else if (tipo === "conv") {
    intro = `<div class="cl-intro small muted">${i.estado === "antigua" ? "Su sesión de Claude Code ya no está en este PC. Esto es lo guardado en BuildDesk; con «Seguir», Claude empieza una nueva con esto." : "Conversación guardada. Con «Desarchivar» vuelve a ser la abierta (la de ahora queda guardada)."}</div>`;
  }
  const borrador = a.borrador
    ? `<div class="cl-sub">El borrador</div><div class="cl-borrador">${textoClaude(a.borrador[0])}${a.borrador[1] ? `<div class="small faint" style="margin-top:6px">${esc(a.borrador[1])}</div>` : ""}</div>`
    : "";
  const trabajando = i.estado === "trabajando";
  p.innerHTML = `<div class="cl-cab">${ico("claude")}<b class="orq-titulo">${esc(i.nombre)}</b>${pillEstado(i)}<span class="grow"></span>${botones.join("")}</div>
    <div class="cl-cuerpo" id="cf-conv">
      ${intro}
      ${a.mensajes.map(burbuja).join("") || (a.borrador ? "" : '<p class="small faint">(vacía)</p>')}
      ${borrador}
      ${trabajando ? `<div class="cl-msg pensando" ${i.detalle === "En fila" ? "" : `data-progreso="${esc(clave)}"`}><span class="carga-puntos"><i></i><i></i><i></i></span> <span class="cl-paso">${i.detalle === "En fila" ? "En fila: empieza cuando haya cupo (dos a la vez)…" : "Pensando…"}</span><span class="cl-cuenta small faint"></span></div>` : ""}
    </div>
    ${i.escribir ? `<div class="cl-escribir">
      <textarea id="cf-texto-otra" rows="2" placeholder="Escríbale al agente (Enter envía, Mayús+Enter salto de línea)"></textarea>
      <button class="btn primary" id="cf-enviar-otra">${ico("enviar")}</button></div>` : ""}`;
  const conv = $("cf-conv");
  conv.scrollTop = conv.scrollHeight;
  progresoAgentes(); // 0.4.4 claude (poder.js)
  const volver = () => verClaude();
  if ($("cf-detener"))
    conConfirmacion($("cf-detener"), "Sí, detener este agente", async () => {
      try {
        await pedir("agente_detener", { id: clave.slice(7) });
        aviso("Agente detenido.");
      } catch (e) {
        fallo(e);
      }
      volver();
    });
  if ($("cf-borrar"))
    conConfirmacion($("cf-borrar"), "Sí, borrar este agente (lo que propuso se queda)", async () => {
      try {
        await pedir("agente_borrar", { id: clave.slice(7) });
        fija().sel = "principal";
        aviso("Agente borrado.");
      } catch (e) {
        fallo(e);
      }
      volver();
    });
  $("cf-terminal-otra")?.addEventListener("click", async () => {
    try {
      if (tipo === "agente") await pedir("agente_terminal", { id: clave.slice(7) });
      else await pedir("claude_terminal_borrador", { propuesta: clave.slice(10) });
      aviso("Se abrió la terminal con esta conversación.");
    } catch (e) {
      fallo(e);
    }
  });
  const archivar = async (si) => {
    try {
      const nueva = await pedir("orquestador_archivar", { clave, archivar: si });
      if (!si && tipo === "conv") {
        fija().sel = nueva;
        delete fija().charlas[nueva]; // se vuelve a leer
      }
    } catch (e) {
      fallo(e);
    }
    volver();
  };
  $("cf-archivar")?.addEventListener("click", () => archivar(true));
  $("cf-desarchivar")?.addEventListener("click", () => archivar(false));
  const caja = $("cf-texto-otra");
  if (caja) {
    const enviar = async () => {
      const texto = caja.value.trim();
      if (!texto) return;
      caja.disabled = true;
      try {
        await pedir("agente_escribir", { id: clave.slice(7), texto });
        aviso("Se lo pasé al agente: vuelve a trabajar.");
      } catch (e) {
        caja.disabled = false;
        return fallo(e);
      }
      volver();
    };
    $("cf-enviar-otra").addEventListener("click", enviar);
    caja.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter" && !ev.shiftKey) {
        ev.preventDefault();
        enviar();
      }
    });
    caja.focus({ preventScroll: true });
  }
}

// ------------------------------------------------------------------ Sistema › Claude: el modelo de cada uso
// Se guarda en config.toml ([claude.modelos]); «El de Claude Code» no pasa --model (el que tenga escogido Claude
// Code). Los de fábrica son los de antes: el Vigilante lee con Haiku y escribe con Opus; lo demás, el de Claude Code.

const modelosClaude = [
  ["opus", "Opus", "El más capaz: razona mejor, escribe mejor y aguanta tareas largas. Es el más caro y el más lento (gasta más rápido el límite de su plan)."],
  ["sonnet", "Sonnet", "Muy bueno para casi todo y más rápido. Cuesta menos que Opus: buen equilibrio para el día a día."],
  ["haiku", "Haiku", "El más rápido y el más barato. Sirve para leer y clasificar cosas sencillas; en lo difícil se equivoca más."],
  ["", "El de Claude Code", "No escoge aquí: usa el que tenga escogido Claude Code en este PC. Cuesta lo que cueste ese."],
];

const usosClaude = [
  ["principal", "Claude y el Claude de cada etiqueta"],
  ["agentes", "Los agentes que abre Claude"],
  ["vigilante_filtro", "Vigilante: leer lo nuevo y decidir si hay que responder"],
  ["vigilante_borrador", "Vigilante: escribir el borrador"],
  ["resumen", "El resumen del día"],
  ["reglas", "Las reglas que responden solas y «Que Claude proponga» en Por clasificar"],
  ["listas", "Las listas para escribirle a muchos"],
];

async function cardModelos(caja, c) {
  if (!caja) return;
  const m = c.claude.modelos || {};
  // Los modelos que acepta BuildDesk salen de Rust (nucleo::config::MODELOS, 0.4.3); aquí solo su nombre y para qué
  // sirve cada uno.
  const ids = await pedir("modelos_claude").catch(() => modelosClaude.map(([v]) => v));
  const modelos = ids.map((v) => modelosClaude.find(([x]) => x === v) || [v, v, ""]);
  if (!document.body.contains(caja)) return; // se cambió de pestaña mientras tanto
  caja.innerHTML = `<h2>Qué modelo usa Claude en cada cosa</h2>
    <table class="small" style="margin-bottom:10px"><tbody>
      ${usosClaude.map(([k, t]) => `<tr><td>${esc(t)}</td><td style="width:200px"><select data-modelo="${k}" style="width:100%;padding:4px 8px">${modelos.map(([v, n]) => `<option value="${v}" ${(m[k] ?? "") === v ? "selected" : ""}>${esc(n)}</option>`).join("")}</select></td></tr>`).join("")}
    </tbody></table>
    ${modelos.map(([, n, d]) => `<p class="small" style="margin:4px 0"><b>${esc(n)}:</b> ${esc(d)}</p>`).join("")}
    <div class="row mt"><span class="grow small muted">Vale desde la próxima pregunta a Claude; BuildDesk no se cierra. Lo que ya está trabajando sigue con el de antes.</span><button class="btn primary" id="cl-modelos-guardar">Guardar</button></div>`;
  $("cl-modelos-guardar").addEventListener("click", async () => {
    const nuevos = { ...m };
    caja.querySelectorAll("[data-modelo]").forEach((s) => (nuevos[s.dataset.modelo] = s.value));
    try {
      await pedir("guardar_modelos", { modelos: nuevos });
      c.claude.modelos = nuevos;
      aviso("Listo: los modelos quedaron guardados.");
    } catch (e) {
      fallo(e);
    }
  });
}
