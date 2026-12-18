// 0.4.2 actualizar (paso 4.9): Sistema › General › Actualizaciones y el aviso «Hay una versión nueva» (modo «avisar»).
// Usa lo de app.js (pedir, esc, $, opciones, aviso, fallo). Va después de sistema.js. Solo trabaja cuando llega el
// evento `actualizacion` o se abre Sistema › General: en reposo no hace nada.
"use strict";

const MODOS_ACTUALIZAR = [
  ["solo", "Se actualiza solo (al cerrar BuildDesk)"],
  ["avisar", "Avisar y yo toco «Actualizar»"],
];

// «Actualizar»: BuildDesk se cierra en orden, pone la versión nueva y se vuelve a abrir.
async function actualizarYa(boton) {
  boton.disabled = true;
  boton.textContent = "Actualizando…";
  try {
    await pedir("actualizar_ahora");
    aviso("BuildDesk se cierra, se actualiza y se vuelve a abrir solo. No lo cierre.");
  } catch (e) {
    fallo(e);
    boton.disabled = false;
    boton.textContent = "Actualizar";
  }
}

// Las notas de la versión, plegadas (vienen firmadas de GitHub; igual van escapadas).
const notasVersion = (l) => (l.notas ? `<details class="mt"><summary class="small">Qué trae</summary><p class="small">${esc(l.notas)}</p></details>` : "");

// El bloque de Sistema › General (debajo de lo de siempre).
async function confActualizar() {
  if (!$("conf")) return;
  let v;
  try {
    v = await pedir("actualizar_estado");
  } catch {
    return;
  }
  let caja = $("act-caja");
  if (!caja) {
    if (estado.conf !== "general" || !$("conf")) return;
    caja = document.createElement("div");
    caja.id = "act-caja";
    caja.className = "card mt";
    caja.style.maxWidth = "760px";
    $("conf").appendChild(caja);
  }
  const lista = v.lista
    ? `<div class="info mt"><b>Versión ${esc(v.lista.version)} bajada y revisada.</b> ${
        v.modo === "solo" ? "Se pone sola la próxima vez que cierre BuildDesk (no pierde nada: sus datos, WhatsApp, correos y Claude siguen igual)." : "Toque «Actualizar» cuando quiera: BuildDesk se cierra, se actualiza y se vuelve a abrir."
      }${v.espera ? `<div class="small mt">La última vez no se puso porque ${esc(v.espera)}.</div>` : ""}${notasVersion(v.lista)}${v.modo === "avisar" ? `<div class="row mt"><button class="btn primary sm" id="act-ya">Actualizar</button></div>` : ""}</div>`
    : "";
  caja.innerHTML = `
    <h2>Actualizaciones</h2>
    <p class="small muted">BuildDesk busca versiones nuevas en GitHub al abrir y cada 6 horas. Solo acepta las firmadas por quien lo publica; nunca baja una versión más vieja.</p>
    <div class="form">
      <label>Versión instalada</label><div><b>${esc(v.instalada)}</b></div>
      <label>Última revisión</label><div>${v.revisando ? "Buscando…" : v.revisada ? `${esc(v.revisada)} · <span${v.fallo ? ' style="color:var(--p1)"' : ""}>${esc(v.resultado || "")}</span>` : "Todavía no (la primera, a los 2 minutos de abrir)."}</div>
      <label for="act-modo">Cuando haya una versión nueva</label><select id="act-modo">${opciones(MODOS_ACTUALIZAR, v.modo)}</select>
    </div>
    ${v.sin_llave ? `<p class="small" style="color:var(--p1)">Esta copia de BuildDesk no tiene la llave de las actualizaciones: no se actualiza sola.</p>` : ""}
    ${lista}
    <div class="row mt"><button class="btn sm" id="act-buscar" ${v.revisando ? "disabled" : ""}>Buscar ahora</button></div>`;
  $("act-modo").addEventListener("change", async (e) => {
    try {
      await pedir("actualizar_modo", { modo: e.target.value });
      aviso("Guardado.");
      await confActualizar();
      await revisarActualizacion();
    } catch (err) {
      fallo(err);
    }
  });
  $("act-buscar").addEventListener("click", async () => {
    try {
      await pedir("actualizar_buscar");
      aviso("Buscando una versión nueva…");
    } catch (e) {
      fallo(e);
    }
  });
  $("act-ya")?.addEventListener("click", (e) => actualizarYa(e.target));
}

// La franja de arriba en modo «avisar»: «Hay una versión nueva (X.Y.Z)», sus notas y «Actualizar». «Ahora no» la
// esconde hasta que llegue otra versión. N.º 774: también, en cualquier modo, si Claude Desktop sigue con el conector
// de antes (no se pudo borrar al abrir): «Reinicie Claude Desktop para usar el conector nuevo».
let franjaActualizar = { oculta: null, conector: false };
async function revisarActualizacion() {
  let v;
  try {
    v = await pedir("actualizar_estado");
  } catch {
    return;
  }
  let franja = $("franja-actualizar");
  const nueva = v.modo === "avisar" && v.lista && franjaActualizar.oculta !== v.lista.version;
  const conector = v.conector_viejo && !franjaActualizar.conector;
  if (!nueva && !conector) return franja?.remove();
  if (!franja) {
    franja = document.createElement("div");
    franja.id = "franja-actualizar";
    franja.className = "info";
    franja.setAttribute("role", "status");
    franja.style.cssText = "margin:8px 16px 0";
    document.querySelector("main").insertBefore(franja, $("vista"));
  }
  franja.innerHTML =
    (nueva ? `<div class="row"><b class="grow">Hay una versión nueva (${esc(v.lista.version)})</b><button class="btn primary sm" id="fa-ya">Actualizar</button><button class="btn sm fantasma" id="fa-no">Ahora no</button></div>${notasVersion(v.lista)}` : "") +
    (conector ? `<div class="row${nueva ? " mt" : ""}"><span class="grow"><b>Reinicie Claude Desktop para usar el conector nuevo.</b> BuildDesk se actualizó, pero Claude Desktop sigue con el de antes.</span><button class="btn sm fantasma" id="fa-conector">Entendido</button></div>` : "");
  $("fa-ya")?.addEventListener("click", (e) => actualizarYa(e.target));
  $("fa-no")?.addEventListener("click", () => {
    franjaActualizar.oculta = v.lista.version;
    revisarActualizacion();
  });
  $("fa-conector")?.addEventListener("click", () => {
    franjaActualizar.conector = true;
    revisarActualizacion();
  });
}

(async () => {
  await tauri.event.listen("actualizacion", async () => {
    await revisarActualizacion();
    if ($("act-caja")) await confActualizar();
  });
  await tauri.event.listen("listo", revisarActualizacion);
  await revisarActualizacion();
})();
