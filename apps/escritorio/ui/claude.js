// Panel de Claude de cada chat (paso 4.5d; desde el paso 4.5i conversa con el Claude de la etiqueta del chat o con
// el principal) y la sección «Claude» (abajo): la conversación guardada, lo que va haciendo Claude, la nota «Cómo le
// hablo y qué le puedo contar», las alertas de órdenes a la IA, y «Buscar Claude Code…» en Sistema. Va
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
    // Versión 3.4: solo lo que se preguntó desde este chat (y lo que Claude contestó a eso); todo, en la sección Claude.
    const mensajes = await pedir("claude_mensajes", { ambito: charla.ambito, chat_id: c.id });
    // 0.4.4 historial: con lo del Historial (se ve plegado).
    charla.mensajes = mensajes.map((m) => ({ yo: m.rol === "usuario", error: m.rol === "error", texto: m.texto, historial: m.historial, historial_fecha: m.historial_fecha, historial_motivo: m.historial_motivo }));
    charla.nota = p.nota;
    charla.propuestasNota = p.propuestas_nota;
    estado.whatsapp.alertas = { ...(estado.whatsapp.alertas || {}), [c.id]: p.alertas };
  } catch (e) {
    charla.mensajes = [{ error: true, texto: String(e) }];
  }
  charla.cargada = true;
  pintarClaude(c);
}

// 0.4.4 historial: «Cerrar tema» (antes «Archivar y empezar» otra conversación): lo hablado pasa al Historial y queda plegado.
async function nuevaCharla(c, charla) {
  try {
    await pedir("claude_otra", { ambito: charla.ambito || "principal" });
    charla.escrito = "";
    Object.values(estado.whatsapp.charlas || {}).forEach((x) => (x.cargada = false));
    return cargarCharla(c, charla);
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
  const b = document.querySelector("#w-claude .cl-msg.pensando .cl-paso");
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

// Con qué Claude se conversa desde este chat: el de su etiqueta o el principal. Versión 3.5 (n.º 400): con una
// subetiqueta, primero el Claude de la subetiqueta (viene primero) y también el de la madre, como «coordinador».
const nombreClaude = (e) => `Claude de «${esc(e.ruta || e.nombre)}»${e.coordinador ? " (coordinador)" : ""}`;
function escogerClaude(charla) {
  const et = charla.etiquetas || [];
  const e = et.find((x) => `etiqueta:${x.id}` === charla.ambito);
  const ver = `<button class="btn sm fantasma" id="cl-ver-seccion">Ver en Claude</button>`;
  if (et.length < 2)
    return `<div class="row small faint">Conversación: <b>${e ? nombreClaude(e) : "Claude principal"}</b><span class="grow"></span>${ver}</div>`;
  return `<div class="row small wrap"><label for="cl-ambito" class="faint" style="flex-basis:100%">Este chat tiene varias etiquetas con Claude: ¿con cuál conversa?</label>
    <select id="cl-ambito" style="flex:1;min-width:0;max-width:100%">${et.map((x) => `<option value="etiqueta:${esc(x.id)}" ${charla.ambito === `etiqueta:${x.id}` ? "selected" : ""}>${nombreClaude(x)}</option>`).join("")}<option value="principal" ${charla.ambito === "principal" ? "selected" : ""}>Claude principal</option></select>${ver}</div>`;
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

// Sistema › Claude: dónde está Claude Code y «Buscar Claude Code…» si no se encuentra.
async function cardProgramaClaude(c) {
  await window.cardCuentaClaude?.(); // cuenta_claude.js (0.4.3): «Claude conectado», arriba de todo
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
      <h2>Dónde lee y escribe Claude</h2>
      <p class="small">Cuando usted le pregunta (panel del chat, sección Claude, barra lateral o terminal), Claude puede leer y escribir archivos en todo el PC, menos la carpeta de BuildDesk (programa, datos y código). Los agentes que abre Claude leen todo, pero solo escriben en su propia carpeta y no abren páginas de internet. El Vigilante solo lee las carpetas de referencia de su etiqueta. Ninguno tiene consola. Solo Claude (el de la sección Claude, la barra lateral o el panel de un chat) envía un WhatsApp o un correo, y solo si usted se lo pide en la conversación: queda 30 segundos «Por salir», con «Cancelar».</p>
    </div>
    <div class="card mt" style="max-width:820px" id="cl-vigilante"></div>
    <div class="card mt" style="max-width:820px" id="cl-modelos"></div>`
  );
  window.cardVigilante?.($("cl-vigilante")); // vigilante.js (versión 3.4)
  cardModelos($("cl-modelos"), c); // orquestador.js (versión 3.7)
  $("cl-buscar").addEventListener("click", async () => {
    try {
      const r = await pedir("buscar_claude");
      if (!r) return;
      const [archivo, version] = r;
      aviso(`Claude Code ${version}: guardado. BuildDesk se reabre.`);
      await guardarConfig((x) => (x.claude.programa = archivo)); // app.js
    } catch (e) {
      fallo(e);
    }
  });
}

// ------------------------------------------------------------------ sección Claude (paso 4.5i)
// Versión 3.7: la vista del orquestador. A un lado la lista de conversaciones con su estado (orquestador.js); al
// centro la que se escoge. La del orquestador (el Claude principal) y las de cada etiqueta, aquí: cuántas consultas
// van hoy, «Cerrar tema» (lo pasa al Historial, no lo borra; 0.4.4) y «Abrir en terminal».

const fija = () => (estado.claudeFija ||= { sel: "principal", charlas: {} });

// Versión 3.5 (n.º 400): qué ve el Claude de una etiqueta: la subetiqueta solo lo suyo; la madre (coordinador) lo
// suyo y lo de sus subetiquetas, sin mezclarlas.
function queVe(s, ambito) {
  const id = ambito.replace(/^etiqueta:/, "");
  const e = s?.etiquetas.find((x) => x.id === id);
  if (e?.madre_id) return "Solo ve los chats y correos de trabajo de esta subetiqueta";
  if (s?.etiquetas.some((x) => x.madre_id === id)) return "Coordinador: ve esta etiqueta y sus subetiquetas, sin mezclarlas";
  return "Solo ve los chats y correos de trabajo que tienen esta etiqueta";
}

// Las casillas «Claude» y «Vigilante» de una etiqueta. Una subetiqueta no tiene interruptor de Claude propio: su
// Claude va con el de su madre; su Vigilante puede ir prendido por ella o por la madre.
function casillasClaude(e, s, claude, vigilante, corto) {
  const madre = e.madre_id && s.etiquetas.find((x) => x.id === e.madre_id);
  const c = madre
    ? `<label title="Cada subetiqueta tiene su propio Claude, que solo ve lo suyo. Se prende y se apaga con el de «${esc(madre.nombre)}»."><input type="checkbox" ${e.prendida ? "checked" : ""} disabled> Claude${corto ? "" : ` (va con «${esc(madre.nombre)}»)`}</label>`
    : `<label title="Una conversación de Claude que solo ve lo de esta etiqueta${s.etiquetas.some((x) => x.madre_id === e.id) ? " y sus subetiquetas (cada subetiqueta tiene además la suya)" : ""}"><input type="checkbox" ${claude}="${esc(e.id)}" ${e.prendida ? "checked" : ""} ${s.prendido ? "" : "disabled"}> Claude</label>`;
  const v = `<label title="Lee cada mensaje nuevo de sus chats y le deja un borrador cuando hace falta responder (nunca envía)"><input type="checkbox" ${vigilante}="${esc(e.id)}" ${e.vigilante ? "checked" : ""}> Vigilante</label>${e.vigilante_madre && !corto ? ` <span class="faint" title="La etiqueta madre tiene el Vigilante prendido: vale también para esta subetiqueta">(prendido por «${esc(madre?.nombre || "")}»)</span>` : ""}`;
  return c + v;
}

// Versión 3.6: «Usar en Claude Desktop» de una etiqueta o subetiqueta. Muestra el bloque para pegar en la
// configuración de Claude Desktop (y el comando de Claude Code); BuildDesk no escribe esa configuración.
const botonDesktop = (e) => `<button class="btn sm fantasma" data-desktop="${esc(e.id)}" title="Un conector para Claude Desktop que solo ve lo de esta etiqueta">Usar en Claude Desktop</button>`;

function usarEnDesktop(s, id) {
  const e = s.etiquetas.find((x) => x.id === id);
  const k = (s.conectores || []).find((x) => x.etiqueta_id === id);
  if (!e || !k) return;
  const mono = 'style="font-family:Consolas,monospace;font-size:12px;white-space:pre-wrap"';
  const sub = s.etiquetas.some((x) => x.madre_id === e.id);
  cajon(
    `Claude Desktop solo con «${e.ruta || e.nombre}»`,
    `<p class="small">Así Claude Desktop tiene un conector de BuildDesk que <b>solo ve lo que tiene la etiqueta «${esc(e.ruta || e.nombre)}»</b>${e.madre_id ? " (no ve lo de su etiqueta madre ni lo de sus hermanas)" : sub ? " y sus subetiquetas" : ""}. Nunca ve lo Personal y no puede enviar nada.</p>
    ${s.prendido ? "" : '<div class="info mb">Ahora Claude no puede leer BuildDesk: mientras no lo prenda en Sistema › Claude, este conector no ve nada.</div>'}
    <ol class="small">
      <li>En Claude Desktop, abra <b>Configuración → Desarrollador → Editar configuración</b>. Se abre la carpeta con el archivo <b>claude_desktop_config.json</b>: ábralo con el Bloc de notas.</li>
      <li>Si el archivo está vacío o solo tiene <code>{}</code>, cambie todo por el bloque de abajo. Si ya tiene <b>«mcpServers»</b>, copie solo la parte de <b>«${esc(k.nombre)}»</b> y péguela dentro de «mcpServers», separada de las demás con una coma.</li>
      <li>Guarde el archivo, cierre Claude Desktop del todo (también el ícono junto al reloj) y vuelva a abrirlo.</li>
      <li>En cada proyecto o conversación de Claude Desktop, prenda solo el conector de esa empresa (<b>${esc(k.nombre)}</b>) y apague los de las demás, para que no se mezclen.</li>
    </ol>
    <div class="body" ${mono}>${esc(k.escritorio)}</div>
    <div class="row mb"><span class="grow"></span><button class="btn sm primary" id="cd-copiar">Copiar</button></div>
    <p class="small"><b>Para quitarlo:</b> borre la parte de «${esc(k.nombre)}» del mismo archivo y reinicie Claude Desktop. Si borra la etiqueta en BuildDesk, el conector deja de ver todo y le dice a Claude que esa etiqueta ya no existe.</p>
    <p class="small"><b>En Claude Code</b> (si lo usa), en una terminal, una vez:</p>
    <div class="body" ${mono}>${esc(k.agregar)}</div>
    <div class="row mb"><span class="grow"></span><button class="btn sm" id="cd-copiar2">Copiar</button></div>
    <p class="small muted">Para quitarlo de Claude Code: <span style="font-family:Consolas,monospace">${esc(k.quitar)}</span></p>`
  );
  const copiar = (t) => {
    try {
      copiarTexto(t);
      aviso("Copiado.");
    } catch (x) {
      fallo(x);
    }
  };
  $("cd-copiar").addEventListener("click", () => copiar(k.escritorio));
  $("cd-copiar2").addEventListener("click", () => copiar(k.agregar));
}

function engancharDesktop(s) {
  document.querySelectorAll("[data-desktop]").forEach((b) => b.addEventListener("click", () => usarEnDesktop(s, b.dataset.desktop)));
}

// Versión 3.5 (n.º 402): las carpetas de referencia de una etiqueta o subetiqueta. Claude las tiene en cuenta
// primero; el Vigilante solo puede leer estas. Una que ya no está en el PC se marca, sin error.
function carpetasEtiqueta(e, s) {
  const suyas = (s.carpetas || []).filter((c) => c.etiqueta_id === e.id);
  return `<div class="small" style="margin:2px 0 8px ${e.madre_id ? 30 : 8}px">
    ${suyas.map((c) => `<div class="row" style="gap:6px;margin:2px 0"><span class="${c.existe ? "" : "faint"}" style="overflow-wrap:anywhere">${esc(c.ruta)}</span>${c.existe ? "" : ' <span class="pill GRIS" title="La carpeta ya no está en este PC: Claude no la puede leer">ya no existe</span>'}<span class="grow"></span><button class="btn sm fantasma" data-quitar-carpeta="${esc(e.id)}" data-ruta="${esc(c.ruta)}">Quitar</button></div>`).join("")}
    <button class="btn sm fantasma" data-agregar-carpeta="${esc(e.id)}" title="Carpetas donde está lo de esta empresa o proyecto: Claude mira ahí primero, y el Vigilante solo puede leer estas">Agregar carpeta…</button>
  </div>`;
}

function engancharCarpetas(volver) {
  document.querySelectorAll("[data-agregar-carpeta]").forEach((b) =>
    b.addEventListener("click", async () => {
      try {
        const n = await pedir("claude_agregar_carpetas", { etiqueta_id: b.dataset.agregarCarpeta });
        if (n) aviso(n === 1 ? "Carpeta agregada." : `${n} carpetas agregadas.`);
      } catch (e) {
        fallo(e);
      }
      volver();
    })
  );
  document.querySelectorAll("[data-quitar-carpeta]").forEach((b) =>
    b.addEventListener("click", async () => {
      try {
        await pedir("claude_quitar_carpeta", { etiqueta_id: b.dataset.quitarCarpeta, ruta: b.dataset.ruta });
      } catch (e) {
        fallo(e);
      }
      volver();
    })
  );
}
const nombreDe = (s, ambito) => s?.conversaciones.find((x) => x.ambito === ambito)?.nombre;

async function verClaude() {
  const f = fija();
  let s, l;
  try {
    [s, l] = await Promise.all([pedir("claude_seccion"), pedir("orquestador_lista")]);
  } catch (e) {
    $("vista").innerHTML = `<div class="error">${esc(e)}</div>`;
    return;
  }
  f.seccion = s;
  f.lista = l; // versión 3.7: la lista de conversaciones (orquestador.js)
  if (f.sel !== "hecho" && !l.items.some((x) => x.clave === f.sel)) f.sel = "principal";
  const c = s.cuenta;
  // 0.4.3: lo de hoy en tokens (y lo que equivaldría en dólares), con el nombre del Claude conectado; lleva al panel.
  const hoyTokens = `Hoy: ${tokensCorto(s.uso_hoy.total)} tokens${s.uso_hoy.total ? ` (${equivale(s.uso_hoy)})` : ""}`;
  subtitulo(`${s.nombre} · ${hoyTokens}`);
  if (!s.prendido) {
    $("vista").innerHTML = `<div class="card">${vacio("claude", "Claude todavía no puede leer", "Para conversar con Claude sobre lo de trabajo, préndalo en Sistema › Claude.")}<div class="row" style="justify-content:center;padding-bottom:20px"><button class="btn primary" id="cf-conf">Ir a Sistema</button></div></div>`;
    $("cf-conf").addEventListener("click", () => irSistema("claude"));
    return;
  }
  // Versión 3.4: junto a «Claude para esta etiqueta», el Vigilante de esa etiqueta (lee lo nuevo y propone respuestas).
  // Versión 3.5: las subetiquetas con sangría; su Claude va con el de la madre; cada una con sus carpetas.
  const etiquetas = s.etiquetas.length
    ? s.etiquetas.map((e) => `<div class="fopt small" style="${e.madre_id ? "padding-left:22px" : ""}"><span>${esc(enLista(e))}</span><span class="row" style="gap:10px">${casillasClaude(e, s, "data-etiqueta", "data-vigilante", true)}</span></div>${carpetasEtiqueta(e, s)}<div style="padding-left:${e.madre_id ? 30 : 8}px">${botonDesktop(e)}</div>`).join("")
    : `<p class="small faint" style="padding:0 8px">Todavía no hay etiquetas. Se crean en Sistema › Etiquetas.</p>`;
  $("vista").innerHTML = `
    <div class="mail dos" style="min-height:0;flex:1">
      <div class="mlist" id="cf-lista">
        <div class="small faint" style="padding:10px 12px"><a href="#" id="cf-uso" title="${esc(s.nombre)}: ${c.hoy} consultas de BuildDesk hoy. Toque para ver el uso de tokens.">${esc(hoyTokens)}</a></div>
        <div id="cf-lista-items">${listaConversaciones(l, f.sel)}</div>
        <details class="orq-etiquetas" ${f.verEtiquetas ? "open" : ""}><summary class="small"><b>Etiquetas con Claude</b> (prender, Vigilante y carpetas)</summary>
          <p class="small faint" style="margin:0 12px 6px">«Claude»: una conversación propia que solo ve los chats y correos con esa etiqueta (nunca lo Personal). «Vigilante»: lee cada mensaje nuevo de esos chats y le deja un borrador cuando hace falta responder${s.vigilante.prendido ? "" : " (ahora está apagado en general: se prende abajo a la izquierda)"}.</p>
          <div style="padding:0 4px">${etiquetas}</div>
        </details>
      </div>
      <div class="claude-panel" style="display:flex;overflow:hidden;border-left:0" id="cf-panel"></div>
    </div>`;
  engancharLista();
  $("cf-uso").addEventListener("click", (ev) => {
    ev.preventDefault();
    ir("sis-costos"); // uso_claude.js (0.4.3)
  });
  document.querySelector(".orq-etiquetas").addEventListener("toggle", (ev) => (f.verEtiquetas = ev.target.open));
  document.querySelectorAll("[data-etiqueta]").forEach((b) =>
    b.addEventListener("change", async () => {
      try {
        await pedir("claude_etiqueta", { etiqueta_id: b.dataset.etiqueta, prender: b.checked });
        if (b.checked) f.sel = `etiqueta:${b.dataset.etiqueta}`;
      } catch (e) {
        fallo(e);
      }
      verClaude();
    })
  );
  document.querySelectorAll("[data-vigilante]").forEach((b) =>
    b.addEventListener("change", async () => {
      try {
        await pedir("vigilante_etiqueta", { etiqueta_id: b.dataset.vigilante, prender: b.checked });
        window.pintarVigilante?.();
      } catch (e) {
        fallo(e);
      }
      verClaude();
    })
  );
  engancharCarpetas(verClaude);
  engancharDesktop(s);
  vigilarConversaciones();
  if (f.sel === "hecho") return pintarHecho($("cf-panel")); // versión 3.9 (acciones.js)
  if (f.sel !== "principal" && !f.sel.startsWith("etiqueta:")) return pintarOtra(f.sel);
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

// Versión 3.4: lo que se preguntó desde el panel de un chat lleva el nombre de ese chat.
const burbuja = (m) => `<div class="cl-msg ${m.rol === "usuario" ? "yo" : m.rol === "error" ? "mal" : ""}">${m.rol === "usuario" && m.chat_id ? `<span class="cl-de" title="Preguntado desde el panel de este chat">${ico("whatsapp")}${esc(m.chat || "chat borrado")}</span>` : ""}${m.rol === "usuario" ? esc(m.texto) : textoClaude(m.texto)}</div>`;

function pintarFija() {
  const f = fija();
  const p = $("cf-panel");
  if (!p || estado.vista !== "claude") return;
  const ambito = f.sel;
  const charla = f.charlas[ambito];
  const s = f.seccion;
  const principal = ambito === "principal";
  const titulo = principal ? "Claude" : `Claude de «${esc(nombreDe(s, ambito) || "")}»`;
  const sesion = principal ? "BuildDesk · principal" : `BuildDesk · ${nombreDe(s, ambito) || ""}`;
  const escribia = document.activeElement?.id === "cf-texto";
  p.innerHTML = `<div class="cl-cab">${ico("claude")}<b>${titulo}</b><span class="grow"></span>
      <button class="btn sm" id="cf-terminal" ${s.sin_claude ? `title="${esc(s.sin_claude)}"` : ""}>Abrir en terminal</button></div>
    <div class="cl-cuerpo" id="cf-conv">
      ${principal ? '<div id="cf-pendientes"></div>' : ""}
      ${charla.mensajes.length ? "" : `<div class="cl-intro small muted">${principal ? "Claude ve todo lo de trabajo (correos y chats de trabajo, nunca lo Personal) y hace lo que usted le pida en BuildDesk: clasificar y marcar correos, ponerles el nivel, etiquetar, mostrarle un chat o un correo, cambiar ajustes… Lo hace en seguida y queda con «Deshacer»; solo borrar le pide un toque. Si le pide escribirle a alguien, el mensaje queda 30 segundos «Por salir», con «Cancelar». Para tareas largas abre agentes que trabajan en paralelo." : queVe(s, ambito) + ". <b>No envía nada</b>: lo que proponga lo revisa usted."}</div>`}
      ${plegarHistorial(charla.mensajes, burbuja)}
      ${pensandoHtml(charla, ambito) /* 0.4.4 claude (poder.js) */}
      ${colaHtml(charla)}
      ${principal ? '<div id="cf-acciones"></div>' : ""}
      <details class="small faint"><summary>Seguirla en la terminal o en Claude Desktop</summary>
        <p>«Abrir en terminal» abre esta misma conversación en una ventana de Claude Code, con los mismos permisos que aquí. En Claude Desktop: pestaña <b>Code</b>, escriba <b>/resume</b> y busque <b>${esc(sesion)}</b> (aparece después de la primera pregunta). Allí Claude no consulta BuildDesk; para eso, este panel o la terminal. Lo que hable allá se ve aquí al volver a abrir la conversación.</p>
      </details>
    </div>
    <div class="cl-escribir">
      <textarea id="cf-texto" rows="2" placeholder="${charla.pensando ? "Escriba otra pregunta: queda en cola y sale sola" : "Pregúntele a Claude (Enter envía, Mayús+Enter salto de línea)"}">${esc(charla.escrito || "")}</textarea>
      <button class="btn primary" id="cf-enviar" title="${charla.pensando ? "Poner en cola" : "Preguntar"}">${ico("enviar")}</button>
    </div>
    ${hayTemaAbierto(charla.mensajes) && !charla.pensando ? `<div class="cl-pie small faint"><button class="btn sm fantasma" id="cf-otra">Cerrar tema</button> <span>(lo hablado pasa al Historial y queda plegado aquí; Claude lo lee solo si usted se lo pide)</span></div>` : ""}`;
  engancharCola(p, charla, pintarFija);
  if (principal) pintarAcciones($("cf-acciones"), (t) => preguntarFija("principal", t));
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
  if ($("cf-otra"))
    conConfirmacion($("cf-otra"), "Sí, cerrar el tema (lo hablado queda completo en el Historial; nada se borra)", async () => {
      try {
        await pedir("claude_otra", { ambito });
        // 0.4.4 historial: lo de ahora queda plegado (se vuelve a leer); los paneles de los chats también.
        charla.cargadaBarra = false;
        Object.values(estado.whatsapp.charlas || {}).forEach((x) => (x.cargada = false));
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
  volverACaja(caja, escribia);
}

// Versión 3.8: con Claude contestando, la pregunta queda en cola (preguntas.js) y sale sola al terminar la anterior.
function preguntarFija(ambito, texto) {
  const charla = fija().charlas[ambito];
  if (!aLaCola(charla, texto, (t, ultima) => preguntarFijaUna(ambito, charla, t, ultima, null))) return;
  charla.escrito = "";
  repintarFija();
  $("cf-texto")?.focus({ preventScroll: true });
}

// La del orquestador se ve en la sección Claude y en la barra lateral: se pinta donde esté.
function repintarFija() {
  if (estado.vista === "claude") pintarFija();
  else window.pintarBarra?.();
}

// Una pregunta de la sección Claude o de la barra (`pantalla`: lo que el usuario miraba al escribirla).
async function preguntarFijaUna(ambito, charla, texto, ultima, pantalla) {
  charla.mensajes.push({ rol: "usuario", texto });
  Object.assign(charla, { pensando: true, paso: "" });
  repintarFija();
  try {
    const r = await pedir("claude_preguntar", { ambito, chat_id: null, pregunta: texto, pantalla });
    charla.mensajes.push({ rol: "claude", texto: r?.texto || "(Claude no dijo nada)" });
  } catch (e) {
    charla.mensajes.push({ rol: "error", texto: String(e) });
  } finally {
    charla.pensando = false;
    if (!ultima()) repintarFija();
    else {
      // Sin nada más en cola: vuelve a leer lo guardado (y el contador).
      charla.cargadaBarra = false;
      if (estado.vista === "claude") verClaude();
      else window.pintarBarra?.();
    }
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

// Lo pendiente que mira el Claude principal (lo arma BuildDesk, sin gastar consultas): en su conversación y en «Hoy».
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
  // Versión 3.4: un borrador sin enviar se abre, se copia o se envía (con confirmación) desde aquí.
  const borradores = lista.some((p) => p.propuesta) ? await pedir("propuestas").catch(() => []) : [];
  const valor = (id) => borradores.find((x) => x.id === id)?.valor;
  const envio = estado.inicio?.envio ?? (await pedir("config").then((c) => c.envio.prendido).catch(() => false));
  const boton = (p) => {
    if (!p.id || !["chat", "correo", "etiqueta", "borrador"].includes(p.tipo)) return "";
    const abrir = `<button class="btn sm" data-pend="${p.tipo === "borrador" ? "chat" : esc(p.tipo)}" data-id="${esc(p.id)}">${ico(p.tipo === "correo" ? "correo" : p.tipo === "etiqueta" ? "claude" : "whatsapp")}Abrir</button>`;
    if (p.tipo !== "borrador" || !valor(p.propuesta)) return abrir;
    return `${abrir}<button class="btn sm" data-copiar-borrador="${esc(p.propuesta)}">Copiar</button>${envio ? `<button class="btn sm primary" data-enviar-borrador="${esc(p.propuesta)}" data-chat="${esc(p.id)}">Enviar</button>` : ""}`;
  };
  // N.º 598: lo pendiente llega después de pintar la conversación y la empuja hacia abajo; si estaba abajo (donde
  // quedan las tarjetas de las acciones), sigue abajo.
  const conv = caja.closest(".cl-cuerpo");
  const abajo = conv && conv.scrollTop + conv.clientHeight >= conv.scrollHeight - 40;
  caja.innerHTML = `<div class="card mb"><h2 style="margin-top:0">Lo pendiente según el Claude principal</h2>
    ${lista.map((p) => `<div class="plazo" style="gap:8px"><span class="grow small">${p.titulo ? `<b>${esc(p.titulo)}</b> · ` : ""}${esc(p.texto)}${p.fecha ? ` <span class="faint">· ${esc(hace(p.fecha))}</span>` : ""}</span>${boton(p)}</div>`).join("")}
    <p class="small faint" style="margin-bottom:0">Lo arma BuildDesk con lo que Claude puede leer (nunca lo Personal). Para que Claude le ayude con algo, pregúntele en la sección Claude.</p></div>`;
  if (abajo) conv.scrollTop = conv.scrollHeight;
  caja.querySelectorAll("[data-copiar-borrador]").forEach((b) =>
    b.addEventListener("click", async () => {
      try {
        copiarTexto(valor(b.dataset.copiarBorrador));
        await pedir("resolver_propuesta", { id: b.dataset.copiarBorrador, aceptar: true });
        aviso("Texto copiado.");
      } catch (e) {
        fallo(e);
      }
      pintarPendientes(caja, volver);
    })
  );
  caja.querySelectorAll("[data-enviar-borrador]").forEach((b) =>
    conConfirmacion(b, "Sí, enviar este texto al chat", async () => {
      const id = b.dataset.enviarBorrador;
      b.disabled = true;
      textoFijo(b, "Enviando…");
      try {
        await pedir("enviar_whatsapp", { chat_id: b.dataset.chat, mensaje: valor(id), desde: null });
      } catch (e) {
        b.disabled = false;
        textoFijo(b, "Enviar");
        return fallo(e);
      }
      await pedir("resolver_propuesta", { id, aceptar: true }).catch(fallo);
      aviso("Enviado. Aparece en el chat en unos segundos.");
      pintarPendientes(caja, volver);
    })
  );
  caja.querySelectorAll("[data-pend]").forEach((b) =>
    b.addEventListener("click", async () => {
      const { pend, id } = b.dataset;
      if (pend === "chat") return irAlChat(id);
      if (pend === "etiqueta") {
        fija().sel = id;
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

// Versión 0.4.0: en «Hoy», lo pendiente del Claude principal va como filas de la tabla de pendientes (hoy.js).

// Para otras partes de la pantalla (listas): abrir la conversación del Claude de una etiqueta.
window.abrirClaudeEtiqueta = (etiquetaId) => {
  fija().sel = `etiqueta:${etiquetaId}`;
  ir("claude");
};
