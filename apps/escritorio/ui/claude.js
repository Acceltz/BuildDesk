// Panel de Claude de cada chat (paso 4.5d): la conversación guardada, lo que va haciendo Claude, la nota «Cómo le
// hablo y qué le puedo contar», las alertas de órdenes a la IA, y «Buscar Claude Code…» en Configuración. Va
// después de app.js (usa sus funciones).
"use strict";

// Lo guardado de un chat: la conversación (para seguirla), la nota y las alertas.
async function cargarCharla(c, charla) {
  try {
    const p = await pedir("panel_claude", { chat_id: c.id });
    charla.mensajes = p.mensajes.map((m) => ({ yo: m.rol === "usuario", error: m.rol === "error", texto: m.texto }));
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
    await pedir("claude_nueva", { chat_id: c.id });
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
  return `${propuestas}<details class="cl-nota small" ${charla.notaAbierta ? "open" : ""}>
    <summary><b>Cómo le hablo y qué le puedo contar</b> ${vacia ? '<span class="faint">(sin nota)</span>' : ""}</summary>
    <label for="cl-como">Cómo le hablo (tú o usted, tono)</label>
    <textarea id="cl-como" rows="2" placeholder="Ej.: de usted, formal; sin emojis">${esc(n.como_hablo)}</textarea>
    <label for="cl-que">Qué le puedo contar y qué no</label>
    <textarea id="cl-que" rows="2" placeholder="Ej.: avances de obra sí; pagos y otros contratos no">${esc(n.que_contar)}</textarea>
    <div class="row"><span class="faint grow">Claude la lee siempre que trabaja en este chat. Si quiere cambiarla, se lo propone aquí arriba.</span><button class="btn sm" id="cl-nota-guardar">Guardar nota</button></div>
  </details>`;
}

function engancharNota(c, charla) {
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
    </div>`
  );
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
