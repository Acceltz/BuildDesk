// Resumen del día hecho por Claude, arriba en «Hoy» (paso 4.7b). Todo lo que escribió Claude o lo que viene de otras
// personas (asuntos, nombres de chats) se muestra como texto escapado, nunca como HTML. Usa lo de app.js (pedir, esc,
// ico, aviso, ir, estado, abrirCorreoAparte, verHoy).
"use strict";

const tiposResumen = [
  ["pedido", "Qué le pidieron"],
  ["vence", "Vence o está por vencer"],
  ["sin_responder", "Sin responder"],
  ["nuevo", "Nuevo desde el último resumen"],
];

const horaCorta = (iso) => new Date(iso).toLocaleTimeString("es-CO", { hour: "numeric", minute: "2-digit" });
const diaResumen = (d) => new Date(d + "T12:00:00").toLocaleDateString("es-CO", { weekday: "long", day: "numeric", month: "long" });

async function pintarResumen() {
  const caja = $("h-resumen");
  if (!caja) return;
  window.pintarPendientesClaude?.(); // claude.js: lo pendiente del Claude principal, debajo (paso 4.5i)
  const r = (estado.resumenDelDia ||= { dia: "" });
  let v;
  try {
    v = await pedir("resumen_dia", { dia: r.dia || null });
  } catch (e) {
    caja.innerHTML = `<div class="card mb"><div class="error">${esc(e)}</div></div>`;
    return;
  }
  if (!$("h-resumen")) return;
  const s = v.resumen;
  const dias = [...new Set([v.hoy, ...v.dias])];
  const elegido = r.dia || v.hoy;
  const esHoy = elegido === v.hoy;
  const fuente = (f) =>
    f.existe
      ? `<button class="btn sm" data-fuente="${esc(f.tipo)}" data-id="${esc(f.id)}" title="Abrir">${ico(f.tipo === "correo" ? "correo" : "whatsapp")}${esc(f.titulo || "")}</button>`
      : `<span class="small faint">(${f.tipo === "correo" ? "el correo" : "el chat"} ya no está)</span>`;
  const grupo = ([tipo, titulo]) => {
    const puntos = (s?.puntos || []).filter((p) => p.tipo === tipo);
    if (!puntos.length) return "";
    return `<h3 class="small" style="margin:12px 0 4px">${esc(titulo)}</h3>
      ${puntos.map((p) => `<div class="plazo" style="align-items:flex-start;flex-wrap:wrap;gap:6px"><span class="grow" style="min-width:240px;white-space:pre-wrap">${esc(p.texto)}${p.quien ? ` <span class="faint">· ${esc(p.quien)}</span>` : ""}</span><span class="row wrap">${p.fuentes.map(fuente).join("")}</span></div>`).join("")}`;
  };
  let cuerpo;
  if (v.haciendo) cuerpo = `<div class="empty">Claude está haciendo el resumen… aparece aquí en cuanto termine (puede tardar un par de minutos).</div>`;
  else if (!s) cuerpo = `<div class="small faint" style="padding:4px 0">${esHoy ? (v.prendido ? "Todavía no hay resumen de hoy. Se hace solo en la mañana (desde las 6), o ahora con «Actualizar»." : "Claude está apagado: se prende en Configuración → Claude («Dejar que Claude lea»).") : "Ese día no hay resumen."}</div>`;
  else if (s.estado === "fallo") cuerpo = `<div class="error" style="white-space:normal">No se pudo hacer el resumen: ${esc(s.error || "sin detalle")}</div>`;
  else
    cuerpo = `${v.fallo_despues != null ? `<div class="nota mb">${ico("alerta")} Se intentó uno más nuevo y no se pudo (${esc(v.fallo_despues || "sin detalle")}); este es el último que salió bien.</div>` : ""}
      ${s.alerta ? `<div class="nota mb">${ico("alerta")} ${esc(s.alerta)}</div>` : ""}
      <p style="white-space:pre-wrap;margin:4px 0">${esc(s.resumen || "")}</p>
      ${tiposResumen.map(grupo).join("")}
      ${s.descartados ? `<p class="small faint">${s.descartados} punto(s) de Claude no se muestran porque no decían de qué correo o chat salieron.</p>` : ""}`;
  caja.innerHTML = `<div class="card mb">
    <div class="card-cab" style="padding:0 0 8px"><h2>Resumen del día</h2><span class="faint small">${s ? `Claude · ${esc(diaResumen(s.dia))}, ${esc(horaCorta(s.creado))}${s.como === "solo" ? " (automático)" : ""}` : "Claude · solo lo de trabajo"}</span><span class="grow"></span>
      ${dias.length > 1 ? `<select id="r-dia" title="Ver el resumen de otro día">${dias.map((d) => `<option value="${esc(d)}" ${d === elegido ? "selected" : ""}>${d === v.hoy ? "Hoy" : esc(diaResumen(d))}</option>`).join("")}</select>` : ""}
      ${esHoy && v.prendido ? `<button class="btn sm" id="r-actualizar" ${v.haciendo ? "disabled" : ""} title="Le pide a Claude un resumen nuevo con lo que hay ahora">Actualizar</button>` : ""}
    </div>${cuerpo}</div>`;
  $("r-dia")?.addEventListener("change", (e) => {
    r.dia = e.target.value === v.hoy ? "" : e.target.value;
    pintarResumen();
  });
  $("r-actualizar")?.addEventListener("click", async (e) => {
    e.target.disabled = true;
    e.target.textContent = "Claude está trabajando…";
    try {
      await pedir("actualizar_resumen");
    } catch (err) {
      fallo(err);
    }
    pintarResumen();
  });
  caja.querySelectorAll("[data-fuente]").forEach((b) =>
    b.addEventListener("click", async () => {
      if (b.dataset.fuente === "chat") {
        Object.assign(estado.whatsapp, { marca: "", etiqueta: "", buscar: "", sel: b.dataset.id, hasta: null });
        return ir("whatsapp");
      }
      try {
        abrirCorreoAparte(await pedir("correo_del_resumen", { id: b.dataset.id }), verHoy);
      } catch (err) {
        fallo(err);
      }
    })
  );
}
