// Versión 3.7: «Por clasificar» por correo (08-decisiones n.º 447). Pedido del usuario: «"por clasificar"
// me muestra por remitente y no por correo, creo que debería mostrar de qué cuenta es también» y «que claude pueda
// proponer cómo clasificar los correos». Un correo por fila con su asunto, fecha, quién y la cuenta que lo recibió;
// filtro por cuenta; el contrato de cada uno (con «y los próximos de esta persona», lo que aprende de siempre);
// «Agrupar por remitente» vuelve a la vista de antes (verPreguntas en app.js). «Que Claude proponga» deja propuestas
// de contrato y etiqueta junto a cada correo, con «Aceptar», «Descartar» y «Aceptar todas».

async function verPorCorreo() {
  const p = (estado.porCorreo ||= { cuenta: "" });
  let lista;
  try {
    lista = await pedir("clasificar_por_correo");
  } catch (e) {
    $("vista").innerHTML = `<div class="error">${esc(e)}</div>`;
    return;
  }
  $("b-preguntas").textContent = lista.length || "";
  const cuentas = [...new Map(lista.filter((c) => c.cuenta_id).map((c) => [c.cuenta_id, c.cuenta])).entries()];
  if (p.cuenta && !cuentas.some(([id]) => id === p.cuenta)) p.cuenta = "";
  const vistos = lista.filter((c) => !p.cuenta || c.cuenta_id === p.cuenta);
  const propuestas = vistos.reduce((n, c) => n + c.propuestas.length, 0);
  subtitulo(`${lista.length} correo(s) sin contrato`);
  const nombreTipo = { contrato: "Contrato", etiqueta: "Etiqueta" };
  const sugerida = (s) => `<div class="row pc-sugerida" data-propuesta="${esc(s.id)}">
      <span class="pill AZUL" title="Lo propone Claude: usted decide">${ico("claude")}${nombreTipo[s.tipo] || esc(s.tipo)}: ${esc(s.valor)}</span>
      <span class="small faint grow">${esc(s.motivo || "")}</span>
      <button class="btn sm" data-aceptar>Aceptar</button><button class="btn sm fantasma" data-descartar>Descartar</button></div>`;
  const fila = (c, n) => `<tr data-n="${n}">
      <td class="small" style="white-space:nowrap" title="${esc(fechaLarga(c.fecha))}">${esc(fechaCorta(c.fecha))}</td>
      <td class="pc-quien"><b>${esc(c.nombre || c.remitente || "(sin remitente)")}</b>${c.nombre ? `<div class="small faint">${esc(c.remitente)}</div>` : ""}</td>
      <td class="pc-asunto-celda"><a href="#" class="pc-asunto" data-abrir title="Abrir el correo">${esc(c.asunto || "(sin asunto)")}</a><div class="small faint pc-cuenta-bajo">${esc(c.cuenta || "")}</div></td>
      <td class="small pc-quien pc-cuenta">${esc(c.cuenta || "—")}</td>
      <td class="pc-contrato"><select data-contrato style="padding:4px 8px">${opcionesContrato("", "Escoja…")}<option value="-">Ninguno (no es de un contrato)</option></select>
        ${c.remitente ? `<label class="small muted" style="display:block;margin-top:4px" title="Pone este contrato también a los demás correos de esta persona que esperan aquí y a los que lleguen"><input type="checkbox" data-aprender> y los próximos de esta persona</label>` : ""}</td>
      <td><button class="btn sm primary" data-poner>Poner</button></td></tr>
    ${c.propuestas.length ? `<tr class="pc-props" data-de="${n}"><td colspan="6">${c.propuestas.map(sugerida).join("")}</td></tr>` : ""}`;
  $("vista").innerHTML = `
    <p class="sub">${lista.length} correos de trabajo no dicen de qué contrato son: uno por fila, con la cuenta que lo recibió. Lo que tiene la etiqueta Personal no aparece aquí.</p>
    ${estado.contratos.length ? "" : `<div class="nota mb">Todavía no hay contratos. Créelos primero en «Contratos». <button class="btn sm" id="p-contratos">Ir a Contratos</button></div>`}
    <div class="row mb wrap" style="gap:10px">
      <select id="pc-cuenta" style="padding:5px 8px"><option value="">Todas las cuentas (${lista.length})</option>${cuentas.map(([id, dir]) => `<option value="${esc(id)}" ${p.cuenta === id ? "selected" : ""}>${esc(dir || "(cuenta borrada)")} (${lista.filter((c) => c.cuenta_id === id).length})</option>`).join("")}</select>
      <label class="small muted" style="display:inline-flex;gap:6px;align-items:center"><input type="checkbox" id="pc-agrupar"> Agrupar por remitente</label>
      <span class="grow"></span>
      <button class="btn tonal" id="pc-claude" title="Claude lee estos correos (solo los de trabajo) y propone el contrato y la etiqueta de cada uno. Usted decide." ${lista.length ? "" : "disabled"}>${ico("claude")}${pila(["Que Claude proponga", "Claude está leyendo…"], 0)}</button>
      ${propuestas ? `<button class="btn" id="pc-todas" title="Acepta todas las propuestas de Claude de esta lista">Aceptar todas (${propuestas})</button>` : ""}
    </div>
    ${vistos.length
      ? `<div class="card" style="padding:0;overflow-x:auto"><table class="pc-tabla"><thead><tr><th>Fecha</th><th>Quién</th><th>Asunto</th><th>Cuenta</th><th>Contrato</th><th></th></tr></thead><tbody>${vistos.map(fila).join("")}</tbody></table></div>`
      : `<div class="card"><div class="empty">${lista.length ? "No hay correos de esa cuenta esperando su contrato." : "No hay correos de trabajo esperando su contrato."}</div></div>`}`;
  $("p-contratos")?.addEventListener("click", () => ir("contratos"));
  $("pc-cuenta").addEventListener("change", (ev) => ((p.cuenta = ev.target.value), verPorCorreo()));
  $("pc-agrupar").addEventListener("change", () => ((estado.porRemitente = true), verPreguntas()));
  const claude = $("pc-claude");
  claude.addEventListener("click", async () => {
    claude.disabled = true;
    claude.querySelectorAll(".pila > span").forEach((x, n) => x.toggleAttribute("aria-hidden", n !== 1));
    try {
      const h = await pedir("clasificar_con_claude");
      aviso(h.correos ? `Claude leyó ${h.correos} correo(s) y dejó ${h.propuestas} propuesta(s).` : "No hay correos que clasificar.");
    } catch (e) {
      fallo(e);
    }
    if (estado.vista === "preguntas") verPorCorreo();
  });
  if ($("pc-todas"))
    conConfirmacion($("pc-todas"), "Sí, aceptar todas las propuestas de Claude", async () => {
      try {
        const [bien, mal] = await pedir("clasificar_aceptar_todas");
        aviso(mal ? `${bien} aceptada(s); ${mal} no se pudieron (quedan en la lista).` : `${bien} aceptada(s).`);
      } catch (e) {
        fallo(e);
      }
      verPorCorreo();
    });
  document.querySelectorAll("#vista tr[data-n]").forEach((tr) => {
    const c = vistos[tr.dataset.n];
    const sel = tr.querySelector("[data-contrato]");
    const aprender = tr.querySelector("[data-aprender]");
    sel.addEventListener("change", () => aprender && (aprender.disabled = sel.value === "-"));
    tr.querySelector("[data-abrir]").addEventListener("click", async (ev) => {
      ev.preventDefault();
      try {
        abrirCorreoAparte(await pedir("correo_del_resumen", { id: c.id }), verPorCorreo);
      } catch (e) {
        fallo(e);
      }
    });
    tr.querySelector("[data-poner]").addEventListener("click", async () => {
      if (!sel.value) return aviso("Escoja el contrato.");
      const ninguno = sel.value === "-";
      const y = ninguno ? false : !!aprender?.checked;
      try {
        await pedir("clasificar_contrato", { id: c.id, codigo: ninguno ? null : sel.value, aprender: y });
        aviso(ninguno ? "Listo: ese correo queda sin contrato." : `Listo: en ${sel.value}${y ? ", y los próximos de esta persona también" : ""}.`);
      } catch (e) {
        return fallo(e);
      }
      verPorCorreo();
    });
    document.querySelectorAll(`#vista tr[data-de="${tr.dataset.n}"] [data-propuesta]`).forEach((d) => {
      const resolver = async (aceptar) => {
        try {
          await pedir("resolver_propuesta", { id: d.dataset.propuesta, aceptar });
        } catch (e) {
          return fallo(e);
        }
        verPorCorreo();
      };
      d.querySelector("[data-aceptar]").addEventListener("click", () => resolver(true));
      d.querySelector("[data-descartar]").addEventListener("click", () => resolver(false));
    });
  });
}
