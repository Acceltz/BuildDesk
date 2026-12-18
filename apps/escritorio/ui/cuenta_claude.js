// Versión 0.4.3: el Claude conectado (pedido del usuario: «que no se confunda si abro BuildDesk desde otro usuario
// con otro Claude» y «que le pueda cambiar el nombre al Claude conectado»). La tarjeta «Claude conectado» arriba de
// Sistema › Claude (su nombre, el correo pequeño, la cuenta de Windows, si Claude Code está y tiene sesión, las otras
// cuentas vistas y «Reconectar Claude»), y la franja de arriba al abrir con otra cuenta de Claude. Lo hace Rust
// (`claude_cuenta`, `claude_cuenta_nombre`, `claude_reconectar`).

const LARGO_NOMBRE_CLAUDE = 40;

// El renglón de una cuenta: su nombre con el campo para cambiarlo y el correo pequeño debajo.
function filaCuentaClaude(c, principal) {
  return `<div class="cc-cuenta${principal ? " principal" : ""}">
      <div class="row"><input class="grow" maxlength="${LARGO_NOMBRE_CLAUDE}" data-cc-id="${esc(c.id)}" value="${esc(c.con_nombre ? c.nombre : "")}" placeholder="${esc(c.nombre)}" aria-label="Nombre de esta cuenta de Claude"><button class="btn sm" data-cc-guardar="${esc(c.id)}">Guardar nombre</button></div>
      <div class="small faint">${esc(c.correo)}${principal ? "" : ` · vista en la cuenta de Windows «${esc(c.windows)}», ${esc(diaLargo(c.visto))}`}</div>
    </div>`;
}

async function cardCuentaClaude() {
  const conf = $("conf");
  if (!conf) return;
  let t;
  try {
    t = await pedir("claude_cuenta");
  } catch (e) {
    conf.insertAdjacentHTML("afterbegin", `<div class="card mb" style="max-width:820px"><h2>Claude conectado</h2><div class="error">${esc(e)}</div></div>`);
    return;
  }
  $("cc-tarjeta")?.remove();
  const estadoCode = !t.instalado
    ? `<span class="pill MAL">No encuentro Claude Code</span> <span class="small">${esc(t.sin_programa || "")}</span>`
    : t.con_sesion
      ? `<span class="pill OK">Claude Code instalado y con sesión</span>`
      : `<span class="pill GRIS">Claude Code instalado, sin sesión</span> <span class="small">Ábralo una vez en esta cuenta de Windows y entre con su cuenta de Claude.</span>`;
  conf.insertAdjacentHTML(
    "afterbegin",
    `<div class="card mb" style="max-width:820px" id="cc-tarjeta">
      <h2>Claude conectado${t.actual ? `: ${esc(t.actual.nombre)}` : ""}</h2>
      <p class="small">Cuenta de Windows: <b>${esc(t.windows || "—")}</b>. ${estadoCode}</p>
      ${t.actual ? `<p class="small" style="margin-bottom:4px">El nombre con que BuildDesk llama a este Claude (en la sección Claude, el pie del menú y el uso de tokens):</p>${filaCuentaClaude(t.actual, true)}` : `<p class="small">Todavía no sé con qué cuenta de Claude entró Claude Code en esta cuenta de Windows.</p>`}
      ${t.antes ? `<div class="info mt">Antes BuildDesk usaba otra cuenta de Claude (<b>${esc(t.antes.nombre)}</b>). Toque «Reconectar Claude» para seguir con esta.</div>` : ""}
      <div class="row mt"><span class="grow small faint">«Reconectar Claude» revisa que Claude responda y hace que las conversaciones de BuildDesk sigan con esta cuenta: las de otra cuenta empiezan de nuevo con lo que BuildDesk tiene guardado (no se pierde lo hablado), y vuelven a la suya cuando esa cuenta regrese.</span><button class="btn ${t.antes ? "primary" : ""}" id="cc-reconectar">Reconectar Claude</button></div>
      ${t.otras.length ? `<details class="mt"><summary class="small"><b>Otras cuentas de Claude que BuildDesk ha visto (${t.otras.length})</b></summary>${t.otras.map((c) => filaCuentaClaude(c, false)).join("")}</details>` : ""}
    </div>`
  );
  $("cc-reconectar").addEventListener("click", (e) => reconectarClaude(e.target));
  for (const b of document.querySelectorAll("[data-cc-guardar]"))
    b.addEventListener("click", async () => {
      const id = b.dataset.ccGuardar;
      const campo = document.querySelector(`input[data-cc-id="${CSS.escape(id)}"]`);
      try {
        await pedir("claude_cuenta_nombre", { id, nombre: campo.value });
        aviso(campo.value.trim() ? `Listo: ahora se llama «${campo.value.trim()}».` : "Listo: vuelve a su nombre de fábrica.");
        await cardCuentaClaude();
        window.pintarPieClaude?.();
      } catch (err) {
        aviso(err, true);
      }
    });
}

// «Reconectar Claude» (desde la tarjeta o la franja): al terminar, muestra el bloque para conectar BuildDesk en Claude.
async function reconectarClaude(boton) {
  const antes = boton?.textContent;
  if (boton) {
    boton.disabled = true;
    boton.textContent = "Reconectando…";
  }
  try {
    const r = await pedir("claude_reconectar");
    franjaCuentaClaude.oculta = true;
    $("franja-claude")?.remove();
    aviso(`Claude reconectado: ${r.tarjeta.actual?.nombre || "Claude"}.${r.olvidadas ? ` ${r.olvidadas} conversación(es) siguen con lo guardado en BuildDesk.` : ""}`);
    if (estado.conf !== "claude" || !$("conf")) await irSistema("claude");
    else await cardCuentaClaude();
    // Si BuildDesk todavía no está conectado en este Claude, el bloque de una sola vez queda a la vista.
    const bloque = $("cl-copiar1")?.closest(".card");
    if (bloque) {
      bloque.scrollIntoView({ block: "center", behavior: "smooth" });
      bloque.classList.add("cc-resalta");
      setTimeout(() => bloque.classList.remove("cc-resalta"), 4000);
    }
    window.pintarPieClaude?.();
  } catch (err) {
    aviso(err, true);
  } finally {
    if (boton?.isConnected) {
      boton.disabled = false;
      boton.textContent = antes;
    }
  }
}

// La franja de arriba al abrir con otra cuenta de Claude: «Ahora está con otra cuenta de Claude (nombre). ¿Reconectar?».
const franjaCuentaClaude = { oculta: false };
async function revisarCuentaClaude() {
  if (franjaCuentaClaude.oculta) return;
  let t;
  try {
    t = await pedir("claude_cuenta");
  } catch {
    return;
  }
  let franja = $("franja-claude");
  if (!t.antes || !t.actual) return franja?.remove();
  if (!franja) {
    franja = document.createElement("div");
    franja.id = "franja-claude";
    franja.className = "info";
    franja.setAttribute("role", "status");
    franja.style.cssText = "margin:8px 16px 0";
    document.querySelector("main").insertBefore(franja, $("vista"));
  }
  franja.innerHTML = `<div class="row"><span class="grow">Ahora está con otra cuenta de Claude (<b>${esc(t.actual.nombre)}</b>; antes era <b>${esc(t.antes.nombre)}</b>). ¿Reconectar?</span><button class="btn primary sm" id="fc-si">Reconectar Claude</button><button class="btn sm fantasma" id="fc-no">Ahora no</button></div>`;
  $("fc-si").addEventListener("click", (e) => reconectarClaude(e.target));
  $("fc-no").addEventListener("click", () => {
    franjaCuentaClaude.oculta = true;
    franja.remove();
  });
}

(async () => {
  await tauri.event.listen("listo", revisarCuentaClaude);
  await revisarCuentaClaude();
})();
