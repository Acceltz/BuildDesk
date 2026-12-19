// 0.4.4 (agente «claude»): Claude con poder total, en su conversación (sección Claude, barra lateral Ctrl+J y panel
// de un chat cuando va al Claude principal):
// - «Hecho por Claude» con «Deshacer»: lo que BuildDesk hizo en seguida porque el usuario se lo pidió (sin tarjeta;
//   borrar sigue con tarjeta y dos toques, acciones.js).
// - «Por salir»: lo que Claude envía a pedido del usuario espera 30 s con «Cancelar» (también en Sistema › Envío).
// - «Pensando…» con lo que va haciendo, cuánto lleva y cuántos pasos (también en los agentes, orquestador.js).
// Va después de acciones.js. Todo texto se escapa: nombres de chats, asuntos y mensajes.
"use strict";

document.head.insertAdjacentHTML(
  "beforeend",
  `<style>
  .pd-caja{display:flex;flex-direction:column;gap:6px;margin:6px 0}
  .pd-hecho{border:1px solid var(--line);border-left:4px solid var(--ok, var(--accent));border-radius:var(--r-sm);padding:6px 10px;display:flex;flex-direction:column;gap:4px;background:var(--card)}
  .pd-hecho.mal{border-left-color:var(--p1)}
  .pd-hecho.gris{opacity:.7}
  .pd-sale{border:1px solid var(--accent);border-left-width:4px;border-radius:var(--r-sm);padding:6px 10px;display:flex;flex-direction:column;gap:4px;background:var(--card)}
  .pd-sale .acc-texto{max-height:7em;overflow:auto}
  .pd-fila{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
  .cl-msg.pensando .cl-cuenta{margin-left:6px}
</style>`
);

// ------------------------------------------------------------------ «Pensando…»

// Cuántos pasos lleva cada respuesta y desde cuándo (por chat o conversación: `principal`, `etiqueta:<id>`).
const pensandoDe = {};

// La burbuja de «Pensando…» de `charla` (vacía si no está pensando). `clave`: el chat o la conversación.
function pensandoHtml(charla, clave) {
  if (!charla?.pensando) {
    delete pensandoDe[clave];
    return "";
  }
  const p = (pensandoDe[clave] ||= { desde: Date.now(), pasos: 0 });
  setTimeout(relojPensando, 0);
  return `<div class="cl-msg pensando" data-pensando="${esc(clave)}"><span class="carga-puntos"><i></i><i></i><i></i></span> <span class="cl-paso">${esc(charla.paso || "Pensando…")}</span><span class="cl-cuenta small faint">${esc(cuentaPensando(p))}</span></div>`;
}

function cuentaPensando(p) {
  const s = Math.max(0, Math.floor((Date.now() - p.desde) / 1000));
  const tiempo = s < 60 ? `${s} s` : `${Math.floor(s / 60)} min`;
  return ` · ${tiempo}${p.pasos ? ` · ${p.pasos} ${p.pasos === 1 ? "paso" : "pasos"}` : ""}`;
}

// Un solo reloj para todas las burbujas: corre solo mientras hay alguna a la vista y la ventana se ve.
let relojPensandoVivo = null;
function relojPensando() {
  if (relojPensandoVivo) return;
  const tic = () => {
    const burbujas = document.querySelectorAll("[data-pensando]");
    if (!burbujas.length || ventanaOculta()) {
      relojPensandoVivo = null;
      return;
    }
    burbujas.forEach((b) => {
      const p = pensandoDe[b.dataset.pensando];
      const c = b.querySelector(".cl-cuenta");
      if (p && c) ponerTexto(c, cuentaPensando(p));
    });
    relojPensandoVivo = setTimeout(tic, 1000);
  };
  relojPensandoVivo = setTimeout(tic, 1000);
}
document.addEventListener("ventana-cambio", () => !ventanaOculta() && relojPensando());

// Cada paso cuenta (lo dice Rust ya juntado: «Leyendo 3 archivos»).
tauri.event.listen("claude-paso", ({ payload }) => {
  const p = pensandoDe[payload.chat_id];
  if (!p) return;
  p.pasos = payload.pasos || p.pasos + 1;
  document.querySelectorAll(`[data-pensando="${CSS.escape(payload.chat_id)}"] .cl-cuenta`).forEach((c) => ponerTexto(c, cuentaPensando(p)));
  // Un mensaje que Claude envía a pedido del usuario aparece «Por salir» sin esperar a que termine de contestar.
  if (/^Preparando/.test(payload.texto || "")) setTimeout(repintarPoder, 2000);
});

// ------------------------------------------------------------------ «Hecho por Claude» y «Por salir»

const estadoSale = {
  en_cola: "Por salir",
  enviando: "Saliendo…",
  enviado: "Salió",
  cancelado: "Cancelado",
  fallo: "No salió",
  dudoso: "¿Salió? (mírelo en Sistema › Envío)",
};

function segundosPara(iso) {
  return Math.max(0, Math.ceil((new Date(iso).getTime() - Date.now()) / 1000));
}

function htmlSale(m) {
  const espera = m.estado === "en_cola" && m.sale ? segundosPara(m.sale) : 0;
  // Ya pasó su hora y sigue esperando: la cola está en pausa o el envío apagado.
  const atascado = m.estado === "en_cola" && m.sale && Date.now() - new Date(m.sale).getTime() > 10000;
  const titulo =
    m.estado === "en_cola" ? (espera > 0 ? `Por salir en ${espera} s` : atascado ? "Espera en la cola (mire Sistema › Envío)" : "Saliendo…") : estadoSale[m.estado] || m.estado;
  const a = m.canal === "correo" ? `un correo a ${m.nombre || m.destino}${m.asunto ? ` («${m.asunto}»)` : ""}` : `un WhatsApp a «${m.nombre || m.destino}»`;
  return `<div class="pd-sale" data-sale-id="${esc(m.id)}" ${espera > 0 ? `data-sale="${esc(m.sale)}"` : ""}>
      <div class="pd-fila"><span class="small faint grow">${ico("claude")} Claude envía, a pedido suyo, ${esc(a)}</span><b class="small pd-cuando">${esc(titulo)}</b>
        ${m.estado === "en_cola" && (espera > 0 || atascado) ? `<button class="btn sm" data-sale-cancelar="${esc(m.id)}">Cancelar</button>` : ""}</div>
      <div class="acc-texto">${esc(m.texto)}</div>
      ${m.error && m.estado !== "cancelado" ? `<div class="small faint">${esc(m.error)}</div>` : ""}
    </div>`;
}

function htmlHecho(a) {
  const clase = a.estado === "fallo" ? "mal" : a.estado === "deshecha" ? "gris" : "";
  const que = a.estado === "fallo" ? "No se pudo" : a.estado === "deshecha" ? "Deshecho" : "Hecho por Claude";
  return `<div class="pd-hecho ${clase}">
      <div class="pd-fila"><span class="small faint grow">${ico("claude")} ${esc(que)}</span>${a.se_deshace ? `<button class="btn sm" data-pd-deshacer="${esc(a.id)}">Deshacer</button>` : ""}</div>
      <div class="acc-texto">${esc(a.descripcion)}</div>
      ${a.estado === "fallo" && a.resultado ? `<div class="small faint">${esc(a.resultado)}</div>` : ""}
    </div>`;
}

// Lo que va arriba de las tarjetas en la conversación del Claude principal (acciones.js). Lo enviado hace más de una
// hora ya no se muestra aquí (sigue en Sistema › Envío).
async function htmlPoder() {
  const [hechas, salen] = await Promise.all([pedir("acciones_directas").catch(() => []), pedir("claude_por_salir").catch(() => [])]);
  const hora = Date.now() - 3600 * 1000;
  const vivos = salen.filter((m) => ["en_cola", "enviando", "dudoso"].includes(m.estado) || new Date(m.creado).getTime() > hora).reverse();
  if (!hechas.length && !vivos.length) return "";
  return `<div class="pd-caja">${hechas.map(htmlHecho).join("")}${vivos.map(htmlSale).join("")}</div>`;
}

function engancharPoder(caja) {
  caja.querySelectorAll("[data-pd-deshacer]").forEach((b) =>
    b.addEventListener("click", async () => {
      b.disabled = true;
      try {
        await pedir("accion_deshacer", { id: b.dataset.pdDeshacer });
        aviso("Listo: quedó como estaba. Claude se entera en su próxima pregunta.");
      } catch (e) {
        fallo(e);
      }
      repintarPoder();
      alDia();
    })
  );
  caja.querySelectorAll("[data-sale-cancelar]").forEach((b) =>
    b.addEventListener("click", async () => {
      b.disabled = true;
      try {
        await pedir("claude_cancelar_envio", { id: b.dataset.saleCancelar });
        aviso("Cancelado: ese mensaje no sale.");
      } catch (e) {
        fallo(e);
      }
      repintarPoder();
    })
  );
  if (caja.querySelector("[data-sale]")) cuentaRegresiva();
}

// Vuelve a pintar las cajas de acciones que estén a la vista (sección Claude, barra, panel del chat).
function repintarPoder() {
  document.querySelectorAll("[data-acciones]").forEach((c) => c.isConnected && pintarAcciones(c, c.preguntarAccion));
}

// «Por salir en N s»: un reloj de 1 s solo mientras hay algo esperando a la vista y la ventana se ve. Al llegar su
// hora se mira una vez, unos segundos después, cómo quedó.
let regresivaViva = null;
function cuentaRegresiva() {
  if (regresivaViva) return;
  const tic = () => {
    const esperan = document.querySelectorAll("[data-sale]");
    if (!esperan.length || ventanaOculta()) {
      regresivaViva = null;
      return;
    }
    let llego = false;
    esperan.forEach((x) => {
      const s = segundosPara(x.dataset.sale);
      ponerTexto(x.querySelector(".pd-cuando"), s > 0 ? `Por salir en ${s} s` : "Saliendo…");
      if (s <= 0) {
        x.querySelector("[data-sale-cancelar]")?.remove();
        delete x.dataset.sale;
        llego = true;
      }
    });
    if (llego) setTimeout(repintarPoder, 6000);
    regresivaViva = setTimeout(tic, 1000);
  };
  regresivaViva = setTimeout(tic, 1000);
}
document.addEventListener("ventana-cambio", () => !ventanaOculta() && document.querySelector("[data-sale]") && cuentaRegresiva());

// Lo que BuildDesk hizo mientras Claude contestaba: se ve en seguida; «mostrar» abre lo pedido.
tauri.event.listen("claude-hecho", async ({ payload }) => {
  const m = payload?.mostrar;
  if (m) {
    try {
      if (m[0] === "chat") irAlChat(m[1]);
      else abrirCorreoAparte(await pedir("correo_del_resumen", { id: m[1] }));
    } catch (e) {
      fallo(e);
    }
  }
  repintarPoder();
  alDia();
});

// Lo que hace cada agente que trabaja, en su vista (orquestador.js lo llama al pintarla y cada 4 s mientras trabaja).
async function progresoAgentes() {
  const cajas = document.querySelectorAll("[data-progreso]");
  if (!cajas.length || ventanaOculta()) return;
  let l = [];
  try {
    l = await pedir("claude_progreso");
  } catch {
    return;
  }
  cajas.forEach((c) => {
    const e = l.find((x) => x.clave === c.dataset.progreso);
    if (!e) return;
    const tiempo = e.segundos < 60 ? `${e.segundos} s` : `${Math.floor(e.segundos / 60)} min`;
    ponerTexto(c.querySelector(".cl-paso"), e.texto);
    ponerTexto(c.querySelector(".cl-cuenta"), ` · ${tiempo}${e.pasos ? ` · ${e.pasos} ${e.pasos === 1 ? "paso" : "pasos"}` : ""}`);
  });
}

// ------------------------------------------------------------------ «Agregar agente»

const botonAgregarAgente = () => '<button class="btn sm" data-agregar-agente title="Un agente que trabaja en paralelo en una tarea suya, como los que abre Claude">Agregar agente</button>';

function engancharAgregarAgente() {
  document.querySelectorAll("[data-agregar-agente]").forEach((b) =>
    b.addEventListener("click", (ev) => {
      ev.stopPropagation();
      abrirAgregarAgente();
    })
  );
}

// El usuario escribe la tarea y escoge de qué es: una etiqueta o unos chats (el agente solo ve eso). Sale por el mismo
// camino que cuando Claude lo abre, con los mismos permisos.
async function abrirAgregarAgente() {
  let etiquetas = [];
  let chats = [];
  try {
    const [s, todos] = await Promise.all([pedir("claude_seccion"), pedir("chats", { marca: null, etiqueta: null })]);
    etiquetas = s.etiquetas || [];
    chats = todos.filter((c) => c.marca === "trabajo" || c.claude_lee);
  } catch (e) {
    return fallo(e);
  }
  const nombreChat = (c) => c.nombre || c.canal_id || c.id;
  cajon(
    "Agregar agente",
    `<div style="display:flex;flex-direction:column;gap:10px">
      <p class="small muted">Un agente trabaja en paralelo en una tarea, como los que abre Claude: lee lo de la etiqueta o los chats que escoja, puede leer archivos del PC, solo escribe en su carpeta y deja propuestas (nunca envía). Va en fila: dos a la vez.</p>
      <label for="ag-tarea"><b>¿Qué debe hacer?</b></label>
      <textarea id="ag-tarea" rows="5" placeholder="Ej.: revise los chats de la obra de esta semana y hágame un resumen de lo que quedó pendiente con cada contratista"></textarea>
      <label for="ag-etiqueta"><b>¿De qué etiqueta?</b> <span class="faint">(o escoja chats abajo)</span></label>
      <select id="ag-etiqueta"><option value="">— Ninguna: solo los chats que escoja —</option>${etiquetas.map((e) => `<option value="${esc(e.id)}">${esc(e.ruta || e.nombre)}</option>`).join("")}</select>
      <details ${chats.length ? "" : "hidden"}><summary><b>Chats</b> <span class="faint small">(de trabajo o que Claude lee)</span></summary>
        <input id="ag-buscar" type="search" placeholder="Buscar chat" style="margin:6px 0">
        <div id="ag-chats" style="max-height:240px;overflow:auto">${chats.map((c) => `<label class="row small" data-nombre="${esc(sinAcentos(nombreChat(c)).toLowerCase())}"><input type="checkbox" value="${esc(c.id)}"> ${esc(nombreChat(c))}</label>`).join("")}</div>
      </details>
      <div class="row"><span class="grow"></span><button class="btn" id="ag-cancelar">Cancelar</button><button class="btn primary" id="ag-ok">Agregar agente</button></div>
    </div>`
  );
  $("ag-tarea").focus();
  $("ag-buscar")?.addEventListener("input", (ev) => {
    const q = sinAcentos(ev.target.value).toLowerCase().trim();
    document.querySelectorAll("#ag-chats [data-nombre]").forEach((l) => (l.hidden = !!q && !l.dataset.nombre.includes(q)));
  });
  $("ag-cancelar").addEventListener("click", cerrarCajon);
  $("ag-ok").addEventListener("click", async () => {
    const b = $("ag-ok");
    b.disabled = true;
    try {
      await pedir("agregar_agente", {
        tarea: $("ag-tarea").value,
        etiqueta: $("ag-etiqueta").value || null,
        chats: [...document.querySelectorAll("#ag-chats input:checked")].map((x) => x.value),
      });
      cerrarCajon();
      aviso("Agente agregado: queda en fila y empieza solo. Lo ve en la lista de la izquierda.");
      if (estado.vista === "claude") verClaude();
    } catch (e) {
      fallo(e);
      b.disabled = false;
    }
  });
}
