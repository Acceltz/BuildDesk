// Panel de Claude de cada chat (paso 4.5d; desde el paso 4.5i conversa con el Claude de la etiqueta del chat o con
// el principal) y la sección «Claude» (abajo): la conversación guardada, lo que va haciendo Claude, la nota «Cómo le
// hablo y qué le puedo contar», las alertas de órdenes a la IA, y «Buscar Claude Code…» en Configuración. Va
// después de app.js (usa sus funciones).
"use strict";

// Lo guardado de un chat: la conversación (para seguirla), la nota y las alertas. Paso 4.5i: la conversación es la
// del Claude de la etiqueta del chat (si tiene varias, el usuario escoge; si ninguna, la del Claude principal).
async function cargarCharla(c, charla) {
  try {
    const [p, etiquetas] = await Promise.all([pedir("panel_claude", { chat_id: c.id }), pedir("claude_de_chat", { chat_id: c.id })]);
    charla.etiquetas = etiquetas;
    const opciones = [...etiquetas.map((e) => `etiqueta:${e.id}`), "principal"];
    if (!opciones.includes(charla.ambito)) charla.ambito = opciones[0];
    const mensajes = await pedir("claude_mensajes", { ambito: charla.ambito });
    charla.mensajes = mensajes.map((m) => ({ yo: m.rol === "usuario", error: m.rol === "error", texto: m.texto }));
    charla.nota = p.nota;
    charla.propuestasNota = p.propuestas_nota;
    estado.whatsapp.alertas = { ...(estado.whatsapp.alertas || {}), [c.id]: p.alertas };
  } catch (e) {
    charla.mensajes = [{ error: true, texto: String(e) }];
  }
  charla.cargada = true;
  pintarClaude(c);
}

async function nuevaCharla(c, charla) {
  try {
    await pedir("claude_otra", { ambito: charla.ambito || "principal" });
    Object.assign(charla, { mensajes: [], escrito: "" });
  } catch (e) {
    fallo(e);
  }
  pintarClaude(c);
}

// Lo que va haciendo Claude («Leyendo…», «Buscando en internet…»), en la burbuja de «pensando».
tauri.event.listen("claude-paso", ({ payload }) => {
  const charla = estado.whatsapp.charlas?.[payload.chat_id];
  if (!charla?.pensando) return;
  charla.paso = payload.texto;
  const b = document.querySelector(".cl-msg.pensando .cl-paso");
  if (b && estado.whatsapp.sel === payload.chat_id) b.textContent = payload.texto;
});

// La nota del chat, plegada arriba de la conversación; se abre para verla o cambiarla.
function notaClaude(charla) {
  const n = charla.nota || { como_hablo: "", que_contar: "" };
  const vacia = !n.como_hablo && !n.que_contar;
  const partes = { como_hablo: "Cómo le hablo", que_contar: "Qué le puedo contar" };
  // Lo que Claude propone cambiar en la nota: se acepta o se descarta aquí mismo, con un clic.
  const propuestas = (charla.propuestasNota || [])
    .map((p) => `<div class="cl-intro small">Claude propone para «${partes[p.tipo]}»: <b>${esc(p.valor)}</b>${p.motivo ? ` <span class="faint">(${esc(p.motivo)})</span>` : ""}
      <div class="row" style="margin-top:6px"><span class="grow"></span><button class="btn sm" data-prop-no="${esc(p.id)}">Descartar</button><button class="btn sm primary" data-prop-si="${esc(p.id)}">Aceptar</button></div></div>`)
    .join("");
  return `${escogerClaude(charla)}${propuestas}<details class="cl-nota small" ${charla.notaAbierta ? "open" : ""}>
    <summary><b>Cómo le hablo y qué le puedo contar</b> ${vacia ? '<span class="faint">(sin nota)</span>' : ""}</summary>
    <label for="cl-como">Cómo le hablo (tú o usted, tono)</label>
    <textarea id="cl-como" rows="2" placeholder="Ej.: de usted, formal; sin emojis">${esc(n.como_hablo)}</textarea>
    <label for="cl-que">Qué le puedo contar y qué no</label>
    <textarea id="cl-que" rows="2" placeholder="Ej.: avances de obra sí; pagos y otros contratos no">${esc(n.que_contar)}</textarea>
    <div class="row"><span class="faint grow">Claude la lee siempre que trabaja en este chat. Si quiere cambiarla, se lo propone aquí arriba.</span><button class="btn sm" id="cl-nota-guardar">Guardar nota</button></div>
  </details>`;
}

// Con qué Claude se conversa desde este chat: el de su etiqueta o el principal.
function escogerClaude(charla) {
  const et = charla.etiquetas || [];
  const nombre = et.find((e) => `etiqueta:${e.id}` === charla.ambito)?.nombre;
  const ver = `<button class="btn sm fantasma" id="cl-ver-seccion">Ver en Claude</button>`;
  if (et.length < 2)
    return `<div class="row small faint">Conversación: <b>${nombre ? `Claude de «${esc(nombre)}»` : "Claude principal"}</b><span class="grow"></span>${ver}</div>`;
  return `<div class="row small"><label for="cl-ambito" class="faint">Este chat tiene varias etiquetas con Claude: ¿con cuál conversa?</label>
    <select id="cl-ambito">${et.map((e) => `<option value="etiqueta:${esc(e.id)}" ${charla.ambito === `etiqueta:${e.id}` ? "selected" : ""}>${esc(e.nombre)}</option>`).join("")}<option value="principal" ${charla.ambito === "principal" ? "selected" : ""}>Claude principal</option></select>${ver}</div>`;
}

function engancharNota(c, charla) {
  $("cl-ambito")?.addEventListener("change", (ev) => {
    charla.ambito = ev.target.value;
    charla.cargada = false;
    pintarClaude(c);
  });
  $("cl-ver-seccion")?.addEventListener("click", () => {
    (estado.claudeFija ||= { charlas: {} }).sel = charla.ambito || "principal";
    ir("claude");
  });
  document.querySelectorAll("[data-prop-si],[data-prop-no]").forEach((b) =>
    b.addEventListener("click", async () => {
      try {
        await pedir("resolver_propuesta", { id: b.dataset.propSi || b.dataset.propNo, aceptar: !!b.dataset.propSi });
        charla.cargada = false; // se vuelve a leer la nota y lo pendiente
        pintarClaude(c);
      } catch (e) {
        fallo(e);
      }
    })
  );
  const d = document.querySelector(".cl-nota");
  d?.addEventListener("toggle", () => (charla.notaAbierta = d.open));
  $("cl-nota-guardar")?.addEventListener("click", async () => {
    const nota = { como_hablo: $("cl-como").value.trim(), que_contar: $("cl-que").value.trim() };
    try {
      await pedir("poner_nota_claude", { chat_id: c.id, ...nota });
      charla.nota = nota;
      aviso("Nota guardada.");
    } catch (e) {
      fallo(e);
    }
  });
}

// Mensajes de otras personas que parecen órdenes a una IA: se marcan en el chat y, hasta que el usuario los
// revise, ese chat no se responde solo.
async function alertasChat(chat) {
  try {
    const p = await pedir("panel_claude", { chat_id: chat.id });
    estado.whatsapp.alertas = { ...(estado.whatsapp.alertas || {}), [chat.id]: p.alertas };
    return p.alertas;
  } catch {
    return [];
  }
}

function marcaAlerta(m, alertas) {
  const a = !m.mio && alertas.find((x) => x.fecha === m.fecha && x.remitente === m.remitente);
  return a ? `<div class="alerta-ia" title="${esc(a.motivo)}">⚠ Posible intento de dar órdenes a la IA</div>` : "";
}

function avisoAlertas(conv, chat, alertas) {
  const pendientes = alertas.filter((a) => !a.revisada);
  if (!pendientes.length) return;
  const caja = document.createElement("div");
  caja.className = "error small";
  caja.style.margin = "8px";
  caja.innerHTML = `<b>Posible intento de dar órdenes a la IA</b> (${pendientes.length} mensaje(s) marcados abajo). Claude no obedece a nadie más que a usted, pero por si acaso, en este chat no sale ninguna respuesta automática ni de Claude hasta que usted lo revise. <button class="btn sm" id="w-revisado">Ya lo revisé</button>`;
  conv.prepend(caja);
  $("w-revisado").addEventListener("click", async () => {
    try {
      await pedir("revisar_alertas", { chat_id: chat.id });
      caja.remove();
      aviso("Listo: este chat vuelve a responderse solo si tiene respuesta automática o regla.");
    } catch (e) {
      fallo(e);
    }
  });
}

// Configuración → Claude: dónde está Claude Code y «Buscar Claude Code…» si no se encuentra.
async function cardProgramaClaude(c) {
  let ruta = "";
  let error = "";
  try {
    ruta = await pedir("claude_programa");
  } catch (e) {
    error = String(e);
  }
  $("conf").insertAdjacentHTML(
    "beforeend",
    `<div class="card mt" style="max-width:820px">
      <h2>Claude Code en este PC</h2>
      <p class="small">El panel de Claude de cada chat usa Claude Code de este PC. ${ruta ? `Se usa: <b>${esc(ruta)}</b>` : `<span style="color:var(--p1)">${esc(error)}</span>`}</p>
      <div class="row"><span class="grow small faint">Si lo instaló en otro lugar (por ejemplo con npm, «claude.cmd»), escójalo aquí. Se prueba antes de guardarlo.</span><button class="btn" id="cl-buscar">Buscar Claude Code…</button></div>
    </div>
    <div class="card mt" style="max-width:820px">
      <h2>Carpetas donde Claude puede escribir</h2>
      <p class="small">Claude escribe solo en su carpeta de trabajo (datos\\claude) y en las carpetas que usted ponga aquí, por ejemplo una de informes. Ninguna del Tablero (programa, código o datos).</p>
      ${(c.claude.escribir || []).map((r, i) => `<div class="row small"><span class="grow">${esc(r)}</span><button class="btn sm" data-quitar-carpeta="${i}">Quitar</button></div>`).join("") || '<p class="small faint">Ninguna por ahora.</p>'}
      <div class="row mt"><input id="cl-carpeta" class="grow" placeholder="Pegue la ruta de la carpeta (en el Explorador: clic en la barra de arriba y Copiar)"><button class="btn" id="cl-agregar-carpeta">Agregar</button></div>
      <p class="small muted">Al cambiarlo, el Tablero se cierra y se abre solo.</p>
    </div>
    <div class="card mt" style="max-width:820px">
      <h2>Consultas a Claude por día</h2>
      <p class="small">Un solo tope para todo lo que el Tablero le pregunta a Claude: la sección Claude, el panel de los chats, las reglas que responden solas, el resumen del día y las listas. Al llegar, Claude espera hasta el otro día (y lo avisa).</p>
      <div class="row"><label for="cl-tope" class="small">Máximo por día</label><input id="cl-tope" type="number" min="1" max="2000" style="width:100px" value="${esc(c.claude.tope_dia ?? 150)}"><span class="grow small faint" id="cl-tope-hoy"></span><button class="btn" id="cl-tope-guardar">Guardar</button></div>
      <p class="small muted">Al cambiarlo, el Tablero se cierra y se abre solo.</p>
    </div>`
  );
  pedir("claude_seccion")
    .then((s) => $("cl-tope-hoy") && ($("cl-tope-hoy").textContent = `Hoy van ${s.cuenta.hoy} de ${s.cuenta.tope}.`))
    .catch(() => {});
  $("cl-tope-guardar").addEventListener("click", async () => {
    const n = Number($("cl-tope").value);
    if (!Number.isInteger(n) || n < 1 || n > 2000) return fallo("El tope va de 1 a 2000 consultas por día.");
    c.claude.tope_dia = n;
    try {
      await pedir("guardar_config", { config: c });
    } catch (e) {
      fallo(e);
    }
  });
  $("cl-agregar-carpeta").addEventListener("click", async () => {
    try {
      const ruta = await pedir("carpeta_claude", { carpeta: $("cl-carpeta").value });
      c.claude.escribir = [...(c.claude.escribir || []).filter((r) => r !== ruta), ruta];
      await pedir("guardar_config", { config: c });
    } catch (e) {
      fallo(e);
    }
  });
  document.querySelectorAll("[data-quitar-carpeta]").forEach((b) =>
    b.addEventListener("click", async () => {
      c.claude.escribir.splice(Number(b.dataset.quitarCarpeta), 1);
      try {
        await pedir("guardar_config", { config: c });
      } catch (e) {
        fallo(e);
      }
    })
  );
  $("cl-buscar").addEventListener("click", async () => {
    try {
      const r = await pedir("buscar_claude");
      if (!r) return;
      const [archivo, version] = r;
      c.claude.programa = archivo;
      aviso(`Claude Code ${version}: guardado. El Tablero se reabre.`);
      await pedir("guardar_config", { config: c });
    } catch (e) {
      fallo(e);
    }
  });
}

// ------------------------------------------------------------------ sección Claude (paso 4.5i)
// La conversación del Claude principal arriba y la de cada etiqueta con Claude debajo; el tope de consultas del día;
// «Empezar otra conversación» (la guarda, no la borra) y «Abrir en terminal». Las de antes, solo para leer.

const fija = () => (estado.claudeFija ||= { sel: "principal", charlas: {} });
const nombreDe = (s, ambito) => s?.conversaciones.find((x) => x.ambito === ambito)?.nombre;

async function verClaude() {
  const f = fija();
  let s;
  try {
    s = await pedir("claude_seccion");
  } catch (e) {
    $("vista").innerHTML = `<div class="error">${esc(e)}</div>`;
    return;
  }
  f.seccion = s;
  if (!f.leyendo && !s.conversaciones.some((x) => x.ambito === f.sel)) f.sel = "principal";
  const c = s.cuenta;
  subtitulo(`Hoy: ${c.hoy} de ${c.tope} consultas`);
  if (!s.prendido) {
    $("vista").innerHTML = `<div class="card">${vacio("claude", "Claude todavía no puede leer", "Para conversar con Claude sobre lo de trabajo, préndalo en Configuración → Claude.")}<div class="row" style="justify-content:center;padding-bottom:20px"><button class="btn primary" id="cf-conf">Ir a Configuración</button></div></div>`;
    $("cf-conf").addEventListener("click", () => ((estado.conf = "claude"), ir("configuracion")));
    return;
  }
  const item = (x) => `<div class="mitem ${!f.leyendo && f.sel === x.ambito ? "sel" : ""}" data-ambito="${esc(x.ambito)}" style="display:block">
      <div class="row"><b class="grow">${x.ambito === "principal" ? "Claude principal" : `Claude de «${esc(x.nombre)}»`}</b><span class="small faint">${esc(hace(x.ultima))}</span></div>
      <div class="small faint" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${x.tema ? esc(x.tema) : x.ambito === "principal" ? "Mira lo pendiente en todo lo de trabajo" : "Solo ve lo que tiene esta etiqueta"}</div>
    </div>`;
  const etiquetas = s.etiquetas.length
    ? s.etiquetas.map((e) => `<label class="fopt small"><span>${esc(e.nombre)}</span><input type="checkbox" data-etiqueta="${esc(e.id)}" ${e.prendida ? "checked" : ""}></label>`).join("")
    : `<p class="small faint" style="padding:0 8px">Todavía no hay etiquetas. Se crean en Configuración → Etiquetas.</p>`;
  const nombreAnterior = (a) => (a.tipo === "principal" ? "Claude principal" : a.tipo === "chat" ? `Chat «${esc(a.nombre || "?")}»` : `Etiqueta «${esc(a.nombre || "(borrada)")}»`);
  const anteriores = s.anteriores.length
    ? `<h3 class="small" style="margin:14px 12px 4px">Conversaciones anteriores</h3>${s.anteriores
        .map((a) => `<div class="mitem ${f.leyendo === a.id ? "sel" : ""}" data-anterior="${esc(a.id)}" style="display:block"><div class="row small"><span class="grow">${nombreAnterior(a)}</span><span class="faint">${esc(hace(a.ultima))}</span></div><div class="small faint" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(a.tema || "")}</div></div>`)
        .join("")}`
    : "";
  $("vista").innerHTML = `
    ${c.lleno ? `<div class="error mb">Claude ya hizo las ${c.tope} consultas de hoy (todas: esta sección, los chats, las reglas y el resumen). Sigue mañana; si lo necesita hoy, suba el tope en Configuración → Claude.</div>` : ""}
    <div class="mail dos" style="min-height:0;flex:1">
      <div class="mlist">
        <div class="small faint" style="padding:10px 12px"><b>Hoy: ${c.hoy} de ${c.tope}</b> consultas a Claude (todo el Tablero)</div>
        ${s.conversaciones.map(item).join("")}
        <h3 class="small" style="margin:14px 12px 4px">Etiquetas con Claude</h3>
        <p class="small faint" style="margin:0 12px 6px">Cada etiqueta marcada tiene su propia conversación, que solo ve los chats y correos con esa etiqueta (nunca lo Personal).</p>
        <div style="padding:0 4px">${etiquetas}</div>
        ${anteriores}
      </div>
      <div class="claude-panel" style="display:flex;overflow:hidden;border-left:0" id="cf-panel"></div>
    </div>`;
  document.querySelectorAll("[data-ambito]").forEach((b) => b.addEventListener("click", () => ((f.sel = b.dataset.ambito), (f.leyendo = null), verClaude())));
  document.querySelectorAll("[data-anterior]").forEach((b) => b.addEventListener("click", () => ((f.leyendo = b.dataset.anterior), verClaude())));
  document.querySelectorAll("[data-etiqueta]").forEach((b) =>
    b.addEventListener("change", async () => {
      try {
        await pedir("claude_etiqueta", { etiqueta_id: b.dataset.etiqueta, prender: b.checked });
        if (b.checked) Object.assign(f, { sel: `etiqueta:${b.dataset.etiqueta}`, leyendo: null });
      } catch (e) {
        fallo(e);
      }
      verClaude();
    })
  );
  if (f.leyendo) return pintarAnterior(s, f.leyendo);
  const charla = (f.charlas[f.sel] ||= { mensajes: [], pensando: false });
  if (!charla.pensando) {
    try {
      charla.mensajes = await pedir("claude_mensajes", { ambito: f.sel });
    } catch (e) {
      charla.mensajes = [{ rol: "error", texto: String(e) }];
    }
  }
  pintarFija();
}

const burbuja = (m) => `<div class="cl-msg ${m.rol === "usuario" ? "yo" : m.rol === "error" ? "mal" : ""}">${m.rol === "usuario" ? esc(m.texto) : textoClaude(m.texto)}</div>`;

async function pintarAnterior(s, id) {
  const p = $("cf-panel");
  let mensajes = [];
  try {
    mensajes = await pedir("claude_anterior", { id });
  } catch (e) {
    mensajes = [{ rol: "error", texto: String(e) }];
  }
  if (!$("cf-panel")) return;
  p.innerHTML = `<div class="cl-cab">${ico("claude")}<b>Conversación anterior</b><span class="grow"></span><span class="small faint">Solo para leer</span></div>
    <div class="cl-cuerpo">${mensajes.map(burbuja).join("") || '<p class="small faint">(vacía)</p>'}</div>`;
}

function pintarFija() {
  const f = fija();
  const p = $("cf-panel");
  if (!p || estado.vista !== "claude" || f.leyendo) return;
  const ambito = f.sel;
  const charla = f.charlas[ambito];
  const s = f.seccion;
  const principal = ambito === "principal";
  const titulo = principal ? "Claude principal" : `Claude de «${esc(nombreDe(s, ambito) || "")}»`;
  const sesion = principal ? "Tablero · principal" : `Tablero · ${nombreDe(s, ambito) || ""}`;
  p.innerHTML = `<div class="cl-cab">${ico("claude")}<b>${titulo}</b><span class="grow"></span>
      <button class="btn sm" id="cf-terminal" ${s.sin_claude ? `title="${esc(s.sin_claude)}"` : ""}>Abrir en terminal</button></div>
    <div class="cl-cuerpo" id="cf-conv">
      ${principal ? '<div id="cf-pendientes"></div>' : ""}
      ${charla.mensajes.length ? "" : `<div class="cl-intro small muted">${principal ? "El Claude principal mira lo pendiente en todo lo de trabajo (correos y chats de trabajo, nunca lo Personal) y le ayuda con lo que pregunte." : "Este Claude solo ve los chats y correos de trabajo que tienen esta etiqueta."} <b>No envía nada</b>: lo que proponga lo revisa usted.</div>`}
      ${charla.mensajes.map(burbuja).join("")}
      ${charla.pensando ? `<div class="cl-msg pensando"><span class="carga-puntos"><i></i><i></i><i></i></span> <span class="cl-paso">${esc(charla.paso || "Claude está leyendo…")}</span></div>` : ""}
      <details class="small faint"><summary>Seguirla en la terminal o en Claude Desktop</summary>
        <p>«Abrir en terminal» abre esta misma conversación en una ventana de Claude Code, con los mismos permisos que aquí. En Claude Desktop: pestaña <b>Code</b>, escriba <b>/resume</b> y busque <b>${esc(sesion)}</b> (aparece después de la primera pregunta). Allí Claude no consulta el Tablero; para eso, este panel o la terminal. Lo que hable allá se ve aquí al volver a abrir la conversación.</p>
      </details>
    </div>
    <div class="cl-escribir">
      <textarea id="cf-texto" rows="2" placeholder="Pregúntele a Claude (Enter envía, Mayús+Enter salto de línea)" ${charla.pensando ? "disabled" : ""}>${esc(charla.escrito || "")}</textarea>
      <button class="btn primary" id="cf-enviar" ${charla.pensando ? "disabled" : ""}>${ico("enviar")}</button>
    </div>
    ${charla.mensajes.length && !charla.pensando ? `<div class="cl-pie small faint"><button class="btn sm fantasma" id="cf-otra">Empezar otra conversación</button> <span>(esta queda guardada en «Conversaciones anteriores»)</span></div>` : ""}`;
  const conv = $("cf-conv");
  conv.scrollTop = conv.scrollHeight;
  const caja = $("cf-texto");
  caja.addEventListener("input", () => (charla.escrito = caja.value));
  const preguntar = () => preguntarFija(ambito, caja.value);
  $("cf-enviar").addEventListener("click", preguntar);
  caja.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter" && !ev.shiftKey) {
      ev.preventDefault();
      preguntar();
    }
  });
  $("cf-otra")?.addEventListener("click", async () => {
    try {
      await pedir("claude_otra", { ambito });
      charla.mensajes = [];
    } catch (e) {
      fallo(e);
    }
    verClaude();
  });
  $("cf-terminal").addEventListener("click", async () => {
    if (s.sin_claude) return fallo(s.sin_claude);
    try {
      await pedir("claude_terminal", { ambito });
      aviso("Se abrió la terminal con esta conversación. Lo que hable allá se ve aquí al volver a abrirla.");
    } catch (e) {
      fallo(e);
    }
  });
  if (principal) pintarPendientes($("cf-pendientes"), verClaude);
  if (!charla.pensando) caja.focus({ preventScroll: true });
}

async function preguntarFija(ambito, texto) {
  const charla = fija().charlas[ambito];
  texto = texto.trim();
  if (!texto || charla.pensando) return;
  charla.mensajes.push({ rol: "usuario", texto });
  Object.assign(charla, { escrito: "", pensando: true, paso: "" });
  pintarFija();
  try {
    await pedir("claude_preguntar", { ambito, chat_id: null, pregunta: texto });
  } catch (e) {
    fallo(e);
  } finally {
    charla.pensando = false;
    if (estado.vista === "claude") verClaude(); // vuelve a leer lo guardado (y el contador)
  }
}

// Lo que va haciendo Claude en la conversación de la sección.
tauri.event.listen("claude-paso", ({ payload }) => {
  const charla = estado.claudeFija?.charlas?.[payload.chat_id];
  if (!charla?.pensando) return;
  charla.paso = payload.texto;
  const b = document.querySelector("#cf-panel .cl-paso");
  if (b && estado.claudeFija.sel === payload.chat_id) b.textContent = payload.texto;
});

// Lo pendiente que mira el Claude principal (lo arma el Tablero, sin gastar consultas): en su conversación y en «Hoy».
async function pintarPendientes(caja, volver) {
  if (!caja) return;
  let lista = [];
  try {
    lista = await pedir("claude_pendientes");
  } catch (e) {
    caja.innerHTML = `<div class="error small">${esc(e)}</div>`;
    return;
  }
  if (!caja.isConnected) return;
  if (!lista.length) {
    caja.innerHTML = "";
    return;
  }
  const boton = (p) => {
    if (!p.id || !["chat", "correo", "etiqueta"].includes(p.tipo)) return "";
    return `<button class="btn sm" data-pend="${esc(p.tipo)}" data-id="${esc(p.id)}">${ico(p.tipo === "correo" ? "correo" : p.tipo === "chat" ? "whatsapp" : "claude")}Abrir</button>`;
  };
  caja.innerHTML = `<div class="card mb"><h2 style="margin-top:0">Lo pendiente según el Claude principal</h2>
    ${lista.map((p) => `<div class="plazo" style="gap:8px"><span class="grow small">${p.titulo ? `<b>${esc(p.titulo)}</b> · ` : ""}${esc(p.texto)}${p.fecha ? ` <span class="faint">· ${esc(hace(p.fecha))}</span>` : ""}</span>${boton(p)}</div>`).join("")}
    <p class="small faint" style="margin-bottom:0">Lo arma el Tablero con lo que Claude puede leer (nunca lo Personal). Para que Claude le ayude con algo, pregúntele en la sección Claude.</p></div>`;
  caja.querySelectorAll("[data-pend]").forEach((b) =>
    b.addEventListener("click", async () => {
      const { pend, id } = b.dataset;
      if (pend === "chat") {
        Object.assign(estado.whatsapp, { marca: "", etiqueta: "", buscar: "", sel: id, hasta: null });
        return ir("whatsapp");
      }
      if (pend === "etiqueta") {
        Object.assign(fija(), { sel: id, leyendo: null });
        return ir("claude");
      }
      try {
        abrirCorreoAparte(await pedir("correo_del_resumen", { id }), volver);
      } catch (e) {
        fallo(e);
      }
    })
  );
}

// En «Hoy», debajo del resumen del día (resumen.js la llama cada vez que lo pinta, también al «Actualizar»).
window.pintarPendientesClaude = () => {
  const resumen = $("h-resumen");
  if (!resumen) return;
  let caja = $("h-pendientes-claude");
  if (!caja) {
    caja = document.createElement("div");
    caja.id = "h-pendientes-claude";
    resumen.after(caja);
  }
  pintarPendientes(caja, verHoy);
};

// Para otras partes de la pantalla (listas): abrir la conversación del Claude de una etiqueta.
window.abrirClaudeEtiqueta = (etiquetaId) => {
  Object.assign(fija(), { sel: `etiqueta:${etiquetaId}`, leyendo: null });
  ir("claude");
};
