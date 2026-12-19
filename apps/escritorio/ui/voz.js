// 0.4.4 voz: la voz de Claude (pedido del usuario: «un modelo de voz para claude en caso de que yo quiera que le
// mandes un audio a alguien»; escogió Supertonic 3 y poder cambiar entre sus 10 voces).
// - Sistema › Claude, «Voz de Claude»: las 10 voces con «Escuchar», la velocidad, «Bajar la voz» y cómo va, la
//   licencia en palabras sencillas y «Quitar la voz».
// - Sistema › Envío y cada chat: las notas de voz de Claude «Por salir», con su reproductor y «Cancelar».
// Lo hace Rust (`voz_claude_*`). Nada se manda desde aquí: las notas salen por la cola de envío.

const LICENCIA_VOZ = "https://huggingface.co/Supertone/supertonic-3/blob/main/LICENSE";

const comaVoz = (v) => Number(v).toFixed(2).replace(".", ",");

// Cómo está la voz, en una línea.
function lineaVozClaude(e) {
  if (e.estado === "lista") return `<span class="pill OK">Lista</span> <span class="small faint">Ocupa ${esc(tamano(e.ocupa))} en este PC.</span>`;
  if (e.estado === "bajando") return `<span class="pill AZUL">Bajando ${e.porcentaje} %</span> <span class="small">Preparando la voz (${esc(tamano(e.tamano))}, una sola vez). Puede seguir usando BuildDesk.</span>`;
  if (e.estado === "instalando") return `<span class="pill AZUL">Preparando ${e.porcentaje} %</span> <span class="small">Desempacando la voz…</span>`;
  if (e.estado === "error") return `<span class="pill MAL">No se pudo bajar</span> <span class="small">${esc(e.detalle)}. Lo ya bajado se guarda: «Bajar la voz» sigue donde quedó.</span>`;
  return `<span class="pill GRIS">No está bajada</span> <span class="small">Se baja una sola vez (${esc(tamano(e.tamano))}), solo cuando usted toque «Bajar la voz» o pida el primer audio.</span>`;
}

async function cardVozClaude() {
  const conf = $("conf");
  if (!conf) return;
  let e;
  try {
    e = await pedir("voz_claude_estado");
  } catch (err) {
    return;
  }
  const vieja = $("vc-tarjeta");
  const html = `<div class="card mb" id="vc-tarjeta">
      <h2>Voz de Claude</h2>
      <p class="small">Cuando usted se lo pida, Claude puede mandar su respuesta como <b>nota de voz de WhatsApp</b>. Antes de salir, la nota queda «Por salir» un minuto (más lo que dura) en el chat y en Sistema › Envío, para que la escuche o la cancele. Sale por la cola de envío, como todo lo demás. Una nota dura hasta ${Math.round(e.tope / 60)} minutos.</p>
      <div class="row mt" id="vc-estado"><span class="grow">${lineaVozClaude(e)}</span>${e.estado === "lista" || e.estado === "bajando" || e.estado === "instalando" ? "" : `<button class="btn primary sm" id="vc-bajar">Bajar la voz</button>`}</div>
      <p class="small mt" style="margin-bottom:4px"><b>La voz</b> (la que usa Claude en sus audios):</p>
      <div id="vc-voces" style="display:grid;grid-template-columns:repeat(auto-fill,minmax(170px,1fr));gap:6px">
        ${e.voces
          .map(
            (n, i) => `<div class="row" style="gap:6px;min-width:0"><label class="grow small" style="min-width:0"><input type="radio" name="vc-voz" value="${i}"${i === e.voz ? " checked" : ""}> ${esc(n)}</label><button class="btn sm fantasma" data-vc-escuchar="${i}"${e.estado === "lista" ? "" : ` disabled title="Primero baje la voz"`}>Escuchar</button></div>`
          )
          .join("")}
      </div>
      <div class="row mt"><label class="small" for="vc-vel"><b>Velocidad</b></label><input type="range" id="vc-vel" min="${e.velocidad_minima}" max="${e.velocidad_maxima}" step="0.05" value="${e.velocidad}" class="grow" style="max-width:260px"><span class="small" id="vc-vel-txt">${comaVoz(e.velocidad)}×</span><span class="small faint">(1,00 = normal)</span></div>
      <audio id="vc-audio" preload="none"></audio>
      <div class="nota mt small">
        <b>Licencia de la voz.</b> La voz es el modelo Supertonic 3 (de Supertone), con la licencia BigScience OpenRAIL-M: se puede usar también para el trabajo (uso comercial), pero <b>no</b> para engañar a nadie, hacerse pasar por otra persona ni los demás usos que la licencia prohíbe. Lo que diga la nota es responsabilidad de quien la manda.
        <button class="btn sm fantasma" id="vc-licencia">Ver la licencia</button>
      </div>
      ${e.ocupa > 0 ? `<div class="row mt"><span class="grow small faint">«Quitar la voz» libera ${esc(tamano(e.ocupa))}; se puede volver a bajar cuando quiera. Las notas ya preparadas se quedan.</span><button class="btn sm" id="vc-quitar">Quitar la voz</button></div>` : ""}
    </div>`;
  if (vieja) vieja.outerHTML = html;
  else conf.insertAdjacentHTML("beforeend", html);
  $("vc-bajar")?.addEventListener("click", async (ev) => {
    ev.target.disabled = true;
    try {
      await pedir("voz_claude_bajar");
    } catch (err) {
      aviso(err, true);
    }
    vigilarVozClaude();
  });
  for (const r of document.querySelectorAll('input[name="vc-voz"]')) r.addEventListener("change", () => guardarVozClaude());
  const vel = $("vc-vel");
  vel.addEventListener("input", () => ($("vc-vel-txt").textContent = `${comaVoz(vel.value)}×`));
  vel.addEventListener("change", () => guardarVozClaude());
  for (const b of document.querySelectorAll("[data-vc-escuchar]")) b.addEventListener("click", () => escucharVozClaude(b));
  $("vc-licencia").addEventListener("click", () => abrir({ enlace: LICENCIA_VOZ }));
  const quitar = $("vc-quitar");
  quitar?.addEventListener("click", async () => {
    // Dos toques, como borrar.
    if (!quitar.dataset.seguro) {
      quitar.dataset.seguro = "1";
      quitar.textContent = "¿Seguro? Toque otra vez";
      setTimeout(() => {
        if (quitar.isConnected) {
          delete quitar.dataset.seguro;
          quitar.textContent = "Quitar la voz";
        }
      }, 5000);
      return;
    }
    quitar.disabled = true;
    try {
      const libre = await pedir("voz_claude_quitar");
      aviso(`Listo: se quitó la voz de Claude y se liberaron ${tamano(libre)}.`);
    } catch (err) {
      aviso(err, true);
    }
    cardVozClaude();
  });
  if (e.estado === "bajando" || e.estado === "instalando") vigilarVozClaude();
}

// Mientras baja, la línea de estado se pone al día sola (solo si la tarjeta se ve).
function vigilarVozClaude() {
  clearTimeout(vigilarVozClaude.t);
  vigilarVozClaude.t = setTimeout(async () => {
    if (!$("vc-tarjeta") || ventanaOculta()) return;
    let e;
    try {
      e = await pedir("voz_claude_estado");
    } catch {
      return;
    }
    if (e.estado === "bajando" || e.estado === "instalando") {
      const linea = $("vc-estado")?.querySelector(".grow");
      if (linea) linea.innerHTML = lineaVozClaude(e);
      $("vc-bajar")?.remove();
      vigilarVozClaude();
    } else cardVozClaude();
  }, 1500);
}

async function guardarVozClaude() {
  const voz = Number(document.querySelector('input[name="vc-voz"]:checked')?.value ?? 0);
  const velocidad = Number($("vc-vel").value);
  try {
    // Sin reabrir BuildDesk (guardarConfig lo reabre).
    await pedir("voz_claude_guardar", { voz, velocidad });
    aviso(`Listo: Claude hablará con la voz «${document.querySelector(`[data-vc-escuchar="${voz}"]`)?.closest(".row")?.textContent.replace("Escuchar", "").trim() || voz}», a ${comaVoz(velocidad)}×.`);
  } catch (err) {
    aviso(err, true);
  }
}

async function escucharVozClaude(boton) {
  const voz = Number(boton.dataset.vcEscuchar);
  const velocidad = Number($("vc-vel").value);
  const antes = boton.textContent;
  boton.disabled = true;
  boton.textContent = "Preparando…";
  try {
    const relativa = await pedir("voz_claude_escuchar", { voz, velocidad });
    const a = $("vc-audio");
    a.src = tauri.core.convertFileSrc(await pedir("ruta", { relativa }));
    await a.play();
  } catch (err) {
    aviso(err, true);
  } finally {
    boton.disabled = false;
    boton.textContent = antes;
  }
}

// ------------------------------------------------------------------ las notas de voz «Por salir»

const ESTADO_NOTA = { en_cola: "Por salir", enviando: "Enviando", dudoso: "¿Salió?", enviado: "Enviada", fallo: "No salió", cancelado: "Cancelada" };
const CLASE_NOTA = { en_cola: "AZUL", enviando: "AZUL", dudoso: "MAL", enviado: "OK", fallo: "MAL", cancelado: "GRIS" };

function horaNota(t) {
  return t ? new Date(t).toLocaleTimeString("es-CO", { hour: "2-digit", minute: "2-digit" }) : "";
}

function htmlNota(n, enChat) {
  // Pasado su «Por salir», espera solo si el envío está apagado o la cola en pausa.
  const yaToca = n.sale && new Date(n.sale) <= new Date();
  const cuando = n.estado === "en_cola" && n.sale ? (yaToca ? " · ya le toca: sale apenas el envío esté prendido y la cola sin pausa" : ` · sale a las ${esc(horaNota(n.sale))}`) : n.enviado ? ` · ${esc(horaNota(n.enviado))}` : "";
  return `<div class="row" style="gap:6px;flex-wrap:wrap">
      <span class="pill ${CLASE_NOTA[n.estado] || "GRIS"}">${esc(ESTADO_NOTA[n.estado] || n.estado)}</span>
      <span class="small grow" style="min-width:0">🎤 Nota de voz de Claude${enChat ? "" : ` para <b>${esc(n.nombre)}</b>`} (${n.segundos} s)${cuando}</span>
      ${n.estado === "en_cola" ? `<button class="btn sm" data-vc-cancelar="${esc(n.id)}">Cancelar</button>` : ""}
    </div>
    ${n.archivo ? `<audio controls preload="metadata" data-vc-nota="${esc(n.archivo)}" style="max-width:100%"></audio>` : ""}
    <div class="small faint" title="Lo que dice la nota">${esc(n.texto)}</div>
    ${n.error && n.estado !== "cancelado" ? `<div class="small" style="color:var(--p1)">${esc(n.error)}</div>` : ""}`;
}

async function activarNotas(caja, repintar) {
  for (const a of caja.querySelectorAll("audio[data-vc-nota]"))
    try {
      a.src = tauri.core.convertFileSrc(await pedir("ruta", { relativa: a.dataset.vcNota }));
    } catch {
      a.remove();
    }
  for (const b of caja.querySelectorAll("[data-vc-cancelar]"))
    b.addEventListener("click", async () => {
      b.disabled = true;
      try {
        await pedir("voz_claude_cancelar", { id: b.dataset.vcCancelar });
        aviso("Listo: la nota de voz no sale.");
      } catch (err) {
        aviso(err, true);
      }
      repintar();
    });
}

// En el chat abierto: las notas de voz de Claude que esperan (lo ya enviado llega como mensaje del chat).
async function notasDeVozEnChat(conv, chat) {
  if (!conv || !chat?.id) return;
  conv.dataset.vcChat = chat.id;
  let notas;
  try {
    notas = (await pedir("voz_claude_en_cola", { chat_id: chat.id })).filter((n) => ["en_cola", "enviando", "dudoso", "fallo"].includes(n.estado));
  } catch {
    return;
  }
  if (!conv.isConnected || conv.dataset.vcChat !== chat.id) return;
  conv.querySelectorAll(".vc-nota").forEach((x) => x.remove());
  for (const n of notas.reverse()) {
    const g = document.createElement("div");
    g.className = "globo mio vc-nota";
    g.innerHTML = htmlNota(n, true);
    conv.appendChild(g);
    activarNotas(g, () => notasDeVozEnChat(conv, chat));
  }
  if (notas.length) {
    const caja = conv.parentElement;
    if (caja) caja.scrollTop = caja.scrollHeight;
  }
}

// Sistema › Envío: las notas de voz de Claude (las que esperan y las de las últimas 24 horas), debajo de la cola.
async function notasDeVozEnCola(cola) {
  if (!cola) return;
  let notas;
  try {
    notas = await pedir("voz_claude_en_cola", { chat_id: null });
  } catch {
    return;
  }
  $("vc-cola")?.remove();
  if (!cola.isConnected || !notas.length) return;
  const card = document.createElement("div");
  card.className = "card mt";
  card.id = "vc-cola";
  card.style.maxWidth = "760px"; // como la tarjeta de la cola (cola.js)
  card.innerHTML = `<h2>Notas de voz de Claude</h2><p class="small faint">Las que pidió usted: esperan «Por salir» un minuto más lo que duran, para escucharlas o cancelarlas.</p>${notas.map((n) => `<div class="mt">${htmlNota(n, false)}</div>`).join("")}`;
  cola.insertAdjacentElement("afterend", card);
  activarNotas(card, () => notasDeVozEnCola(cola));
}

window.cardVozClaude = cardVozClaude;
window.notasDeVozEnChat = notasDeVozEnChat;
window.notasDeVozEnCola = notasDeVozEnCola;
