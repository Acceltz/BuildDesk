// Versión 3.8 (paso 4.7e): «Envío poco a poco», la cola de envío de las listas, en Sistema › Envío. Pedido del
// usuario: los sugeridos (horario y espera al azar) pero «solo la limitación de horario, la cantidad de chats no».
// - Cómo va la cola: cuántos faltan, el próximo y a qué hora, «Pausar», «Seguir» y «Cancelar lo que falta».
// - Lo que quedó en duda (BuildDesk se cerró mientras salía): «Sí salió» o «Volver a la cola».
// - Lo último que salió o no salió.
// - El horario y la espera entre mensajes, que se guardan sin reabrir BuildDesk.
// Va después de app.js y botones.js; usa lo de ellos (pedir, esc, aviso, fallo, fechaLarga, conConfirmacion).
"use strict";

document.head.insertAdjacentHTML(
  "beforeend",
  `<style>
  .cola-linea{display:flex;gap:10px;align-items:flex-start;padding:6px 0;border-top:1px solid var(--line)}
  .cola-linea:first-child{border-top:0}
  .cola-linea .grow{min-width:0;overflow-wrap:anywhere}
  .cola-horario{display:grid;grid-template-columns:150px auto auto auto;gap:8px 10px;align-items:center;max-width:520px}
  .cola-horario input[type=time]{padding:4px 6px}
  .cola-horario input{justify-self:start}
  .cola-horario input[type=number]{width:72px;padding:4px 6px}
  .cola-lista{max-height:260px;overflow:auto}
</style>`
);

const colaCanal = (c) => (c === "correo" ? "correo" : "WhatsApp");
const colaEstados = {
  enviado: ["OK", "Salió"],
  fallo: ["MAL", "No salió"],
  cancelado: ["GRIS", "Cancelado"],
  dudoso: ["P2", "¿Salió?"],
  en_cola: ["GRIS", "En cola"],
  enviando: ["P2", "Enviando"],
};
// La hora estimada en palabras: «hoy a las 10:42», «mañana a las 8:00» o «el sábado 19 a las 8:00».
function colaCuando(iso) {
  if (!iso) return "";
  const f = new Date(iso);
  const hora = f.toLocaleTimeString("es-CO", { hour: "numeric", minute: "2-digit" });
  const hoy = new Date();
  const manana = new Date(hoy.getFullYear(), hoy.getMonth(), hoy.getDate() + 1);
  if (f.toDateString() === hoy.toDateString()) return `hoy a las ${hora}`;
  if (f.toDateString() === manana.toDateString()) return `mañana a las ${hora}`;
  return `el ${diaLargo(iso)} a las ${hora}`;
}
const colaQuien = (l) => `<b>${esc(l.nombre || "Sin nombre")}</b> <span class="small muted">· ${esc(l.lista)} · por ${colaCanal(l.canal)} (${esc(l.canal === "correo" ? l.destino : "+" + l.destino.split("@")[0])})</span>`;

// 0.4.4 claude: «Cancelar» de un mensaje que Claude envía a pedido del usuario.
const colaCancelarClaude = (l) => (l?.origen === "claude" ? ` <button class="btn sm" data-cola-claude="${esc(l.id)}">Cancelar</button>` : "");

// Lo que cambia solo (cómo va la cola): se pone al día cada 10 segundos mientras se ve Sistema › Envío.
async function colaEstado(caja) {
  const v = await pedir("cola_vista");
  const primero = v.siguen[0];
  let pill, dice;
  if (v.pausa) {
    pill = `<span class="pill P2">En pausa</span>`;
    dice = `<div class="nota mt"><b>La cola está en pausa.</b> ${esc(v.pausa)}<br><span class="small">Nada sale hasta que usted toque «Seguir» (en pausa desde ${esc(fechaLarga(v.pausada))}).</span></div>`;
  } else if (!v.faltan) {
    pill = `<span class="pill GRIS">Nada en la cola</span>`;
    dice = `<p class="small muted">No hay mensajes esperando. Se ponen en la cola desde cada lista, cuando sus mensajes están aprobados.</p>`;
  } else if (!v.prendido) {
    pill = `<span class="pill GRIS">Esperando</span>`;
    dice = `<p>El envío está <b>apagado</b> (arriba): la cola espera y no sale nada hasta que lo prenda.</p>`;
  } else if (!v.proximo) {
    pill = `<span class="pill P2">Sin horario</span>`;
    dice = `<p>Ningún día tiene horario (abajo): no sale nada hasta que ponga uno.</p>`;
  } else {
    pill = `<span class="pill OK">Enviando poco a poco</span>`;
    // «p. m.» ya termina en punto: no se le pone otro.
    const fin = (t) => (t.endsWith(".") ? t : `${t}.`);
    dice = `<p>Sale <b>${esc(fin(colaCuando(v.proximo)))}</b>${v.faltan > 1 ? ` Si todo sigue igual, el último sale ${esc(fin(colaCuando(v.ultimo)))}` : ""}</p>`;
  }
  const botones = [
    v.pausa ? `<button class="btn primary" id="cola-seguir">Seguir</button>` : v.faltan ? `<button class="btn" id="cola-pausar">Pausar</button>` : "",
    v.faltan ? `<button class="btn peligro" id="cola-cancelar">Cancelar lo que falta</button>` : "",
  ].join("");
  caja.innerHTML = `
    <div class="row"><h2 style="margin:0">Envío poco a poco (listas)</h2><span class="grow"></span>${pill}</div>
    <p class="small muted">Los mensajes de las listas salen de a uno, solo en el horario de abajo y con una espera al azar entre uno y otro, por el mismo interruptor de arriba. No hay tope de mensajes por día (así lo pidió usted).</p>
    ${v.faltan ? `<p>Faltan <b>${v.faltan}</b> mensaje${v.faltan === 1 ? "" : "s"}. El próximo: ${colaQuien(primero)}${colaCancelarClaude(primero)}</p>` : ""}
    ${dice}
    ${botones ? `<div class="row mt">${botones}</div>` : ""}
    ${v.dudosos.length ? `<h3 class="mt">${v.dudosos.length === 1 ? "¿Salió?" : "¿Salieron?"}</h3>
      <p class="small muted">BuildDesk se cerró (o WhatsApp no respondió) mientras ${v.dudosos.length === 1 ? "este salía: no se sabe si llegó" : "estos salían: no se sabe si llegaron"}. Mire el chat en el celular o la carpeta Enviados del correo, y diga qué pasó. ${v.dudosos.length === 1 ? "No se vuelve a enviar solo." : "No se vuelven a enviar solos."}</p>
      ${v.dudosos.map((l) => `<div class="cola-linea"><span class="grow">${colaQuien(l)}<span class="small muted" style="display:block">Intentado ${esc(fechaLarga(l.intentado))}</span></span><button class="btn sm" data-cola-salio="${esc(l.id)}">Sí salió</button><button class="btn sm" data-cola-volver="${esc(l.id)}">No salió: volver a la cola</button></div>`).join("")}` : ""}
    ${v.faltan > 1 ? `<details class="mt"><summary class="small">Ver los que siguen${v.faltan > v.siguen.length ? ` (los primeros ${v.siguen.length})` : ""}</summary><div class="cola-lista">${v.siguen.map((l) => `<div class="cola-linea"><span class="grow">${colaQuien(l)}</span>${colaCancelarClaude(l)}</div>`).join("")}</div></details>` : ""}
    <h3 class="mt">Lo último</h3>
    ${v.ultimos.length ? `<div class="cola-lista">${v.ultimos
      .map((l) => {
        const [tono, texto] = colaEstados[l.estado] || ["GRIS", l.estado];
        const cuando = l.enviado || l.intentado;
        return `<div class="cola-linea"><span class="pill ${tono}">${texto}</span><span class="grow">${colaQuien(l)}${cuando ? `<span class="small muted"> · ${esc(fechaLarga(cuando))}</span>` : ""}${l.error && l.estado !== "enviado" ? `<span class="small" style="display:block">${esc(l.error)}</span>` : ""}</span>${l.estado === "fallo" ? `<button class="btn sm" data-cola-volver="${esc(l.id)}">Volver a la cola</button>` : ""}</div>`;
      })
      .join("")}</div>` : `<p class="small muted">Todavía no ha salido nada de la cola.</p>`}`;
  const hacer = async (b, comando, datos, listo) => {
    b.disabled = true;
    try {
      const r = await pedir(comando, datos);
      aviso(typeof listo === "function" ? listo(r) : listo);
    } catch (e) {
      fallo(e);
    }
    await colaEstado(caja);
  };
  // 0.4.4 claude: lo que Claude envía a pedido suyo se cancela uno por uno.
  caja.querySelectorAll("[data-cola-claude]").forEach((b) => b.addEventListener("click", () => hacer(b, "claude_cancelar_envio", { id: b.dataset.colaClaude }, "Cancelado: ese mensaje no sale.")));
  caja.querySelector("#cola-seguir")?.addEventListener("click", (e) => hacer(e.currentTarget, "cola_seguir", {}, "Listo: la cola sigue."));
  caja.querySelector("#cola-pausar")?.addEventListener("click", (e) => hacer(e.currentTarget, "cola_pausar", {}, "La cola quedó en pausa."));
  const cancelar = caja.querySelector("#cola-cancelar");
  if (cancelar) conConfirmacion(cancelar, `Sí, cancelar ${v.faltan === 1 ? "el que falta" : `los ${v.faltan} que faltan`}`, () => hacer(cancelar, "cola_cancelar", {}, (n) => `Se cancelaron ${n}.`));
  caja.querySelectorAll("[data-cola-salio]").forEach((b) => b.addEventListener("click", () => hacer(b, "cola_marcar_enviado", { id: b.dataset.colaSalio }, "Listo: quedó como enviado.")));
  caja.querySelectorAll("[data-cola-volver]").forEach((b) => b.addEventListener("click", () => hacer(b, "cola_volver", { id: b.dataset.colaVolver }, "Volvió a la cola (al final).")));
}

// El horario: se escribe una vez (no se borra lo que el usuario está escribiendo cuando se pone al día lo de arriba).
// `tope`: la espera más larga entre dos mensajes, en minutos; viene de Rust (nucleo::config::ESPERA_MAXIMA, en
// cola_vista), que la vuelve a revisar al guardar. Aquí solo para decirlo antes en palabras.
function colaHorario(caja, h, tope) {
  const dias = [
    ["semana", "Lunes a viernes"],
    ["sabado", "Sábado"],
    ["domingo", "Domingo"],
  ];
  caja.innerHTML = `
    <h3>Horario</h3>
    <p class="small muted">La hora de este computador. Deje las dos horas vacías para que ese día no salga nada.</p>
    <div class="cola-horario">
      ${dias.map(([k, t]) => `<span>${t}</span><span class="small">de</span><input type="time" data-cola-desde="${k}" value="${esc(h[k][0] || "")}"><span class="small">a <input type="time" data-cola-hasta="${k}" value="${esc(h[k][1] || "")}"></span>`).join("")}
      <span>Espera entre mensajes</span><span class="small">de</span><input type="number" min="1" max="${tope}" id="cola-min" value="${h.espera_minima}"><span class="small">a <input type="number" min="1" max="${tope}" id="cola-max" value="${h.espera_maxima}"> minutos, al azar</span>
    </div>
    <p class="small muted">WhatsApp no dice cuántos mensajes son seguros: muchos chats nuevos seguidos, mensajes casi iguales o que alguien lo reporte pueden hacer que suspendan el número. El horario y la espera al azar ayudan a que se vea como una persona escribiendo. Si WhatsApp da una señal rara, la cola se frena sola.</p>
    <div class="row mt"><span class="grow"></span><button class="btn primary" id="cola-guardar">Guardar horario</button></div>`;
  caja.querySelector("#cola-guardar").addEventListener("click", async (e) => {
    const boton = e.currentTarget;
    const tramo = (k) => {
      const a = caja.querySelector(`[data-cola-desde="${k}"]`).value;
      const b = caja.querySelector(`[data-cola-hasta="${k}"]`).value;
      return a || b ? [a, b] : [];
    };
    const horario = {
      semana: tramo("semana"),
      sabado: tramo("sabado"),
      domingo: tramo("domingo"),
      espera_minima: Number(caja.querySelector("#cola-min").value),
      espera_maxima: Number(caja.querySelector("#cola-max").value),
    };
    for (const [k, t] of dias) {
      const [a, b] = horario[k];
      if (horario[k].length && (!a || !b || a >= b)) return aviso(`${t}: ponga las dos horas, la primera antes que la segunda (o deje las dos vacías).`, true);
    }
    if (!(horario.espera_minima >= 1 && horario.espera_minima <= horario.espera_maxima && horario.espera_maxima <= tope)) {
      return aviso(`La espera va de 1 a ${tope} minutos, y el primer número no puede ser mayor que el segundo.`, true);
    }
    boton.disabled = true;
    try {
      await pedir("cola_guardar_horario", { horario });
      aviso("Listo: el horario quedó guardado. Vale desde ya.");
    } catch (err) {
      fallo(err);
    } finally {
      boton.disabled = false;
    }
    const estado = document.getElementById("cola-estado");
    if (estado) colaEstado(estado).catch(() => {});
  });
}

// La tarjeta entera, dentro de `caja` (Sistema › Envío la pide al final).
window.colaEnvio = async function colaEnvio(caja) {
  if (!caja) return;
  caja.innerHTML = `<div class="card mt" style="max-width:760px"><div id="cola-estado"></div><div id="cola-horario" class="mt"></div></div>`;
  const estado = caja.querySelector("#cola-estado");
  try {
    await colaEstado(estado);
    const v = await pedir("cola_vista");
    colaHorario(caja.querySelector("#cola-horario"), v.horario, v.espera_tope);
  } catch (e) {
    estado.innerHTML = `<div class="error">No se pudo ver la cola de envío: ${esc(e)}</div>`;
    return;
  }
  clearInterval(window.colaEnvio.reloj);
  window.colaEnvio.reloj = setInterval(() => {
    if (!document.body.contains(estado)) return clearInterval(window.colaEnvio.reloj);
    // Mientras confirma «Cancelar lo que falta» no se cambia la tarjeta.
    if (typeof confirmando !== "undefined" && confirmando) return;
    colaEstado(estado).catch(() => {});
  }, 10000);
};
