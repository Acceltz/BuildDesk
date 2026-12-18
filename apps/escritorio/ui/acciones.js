// Versión 3.9: lo que el orquestador (el Claude principal) le pide al usuario para cambiar BuildDesk. Cada pedido es
// una tarjeta con «Sí, hazlo» y «No» (y «Sí a todas» si hay varias) en la conversación del orquestador: sección
// Claude, barra lateral y panel de un chat cuando va al orquestador. Nada cambia sin ese clic: lo hace la app con
// las mismas funciones de la pantalla (src/datos/acciones.rs). Borrar pide un segundo toque (botones.js).
// Al responder la última, si alguna fue «Sí», sale sola una pregunta corta para que Claude siga con lo que hizo.
// «Hecho por Claude», en la lista de la sección Claude: lo aprobado, con «Deshacer» donde se puede.
// Todo texto se escapa: los nombres de chats y asuntos los escribió otra persona.
"use strict";

document.head.insertAdjacentHTML(
  "beforeend",
  `<style>
  .acc-caja{display:flex;flex-direction:column;gap:8px;margin:8px 0}
  .acc-tarjeta{border:1px solid var(--accent);border-left-width:4px;border-radius:var(--r-sm);background:var(--card);padding:8px 10px;display:flex;flex-direction:column;gap:6px}
  .acc-tarjeta.borra{border-color:var(--p1)}
  .acc-texto{white-space:pre-line;font-size:13px;overflow-wrap:anywhere}
  .acc-aviso{white-space:pre-line;color:var(--text);background:var(--p2bg);border-radius:var(--r-sm);padding:4px 8px}
  .acc-botones{display:flex;gap:6px;justify-content:flex-end;flex-wrap:wrap}
  .acc-todas{display:flex;align-items:center;gap:8px}
  .acc-hecha{border-bottom:1px solid var(--line);padding:10px 4px;display:flex;flex-direction:column;gap:4px}
</style>`
);

// Si en esta tanda de tarjetas el usuario dijo «Sí» a alguna (para avisarle a Claude al terminar).
const tandaAcciones = { si: false };

function tarjetaAccion(a) {
  return `<div class="acc-tarjeta ${a.borra ? "borra" : ""}" data-acc="${esc(a.id)}">
      <div class="small faint">${ico("claude")} Claude le pregunta si lo hace:</div>
      <div class="acc-texto">${esc(a.descripcion)}</div>
      ${a.aviso ? `<div class="acc-aviso small">${esc(a.aviso)}</div>` : ""}
      <div class="acc-botones"><button class="btn sm" data-acc-no>No</button><button class="btn sm ${a.borra ? "" : "primary"}" data-acc-si>${a.borra ? "Sí, borrar" : "Sí, hazlo"}</button></div>
    </div>`;
}

// Pinta las tarjetas pendientes en `caja`; `preguntar(texto)` le escribe al orquestador en esa misma conversación.
async function pintarAcciones(caja, preguntar) {
  if (!caja) return;
  let lista;
  try {
    lista = await pedir("acciones_pendientes");
    // marco.js: el Claude de la esquina dice si hay tarjetas esperando su «Sí»; enseguida si cambió cuántas (n.º 657).
    programarEsquina(lista.length !== esquina.tarjetas);
    esquina.tarjetas = lista.length;
  } catch (e) {
    caja.innerHTML = `<div class="small error">${esc(e)}</div>`;
    return;
  }
  if (!caja.isConnected) return;
  if (!lista.length) {
    caja.innerHTML = "";
    if (tandaAcciones.si) {
      tandaAcciones.si = false;
      preguntar("Listo: ya respondí lo que me preguntaste.");
    }
    return;
  }
  const borra = lista.some((a) => a.borra);
  caja.innerHTML = `<div class="acc-caja">
      ${lista.length > 1 ? `<div class="acc-todas small"><b class="grow">Claude le pregunta ${lista.length} cosas</b><button class="btn sm ${borra ? "" : "primary"}" id="acc-todas-${caja.id}">Sí a todas</button></div>` : ""}
      ${lista.map(tarjetaAccion).join("")}
    </div>`;
  // Llegan después de pintar la conversación: se baja para que se vean.
  const conv = caja.closest(".cl-cuerpo");
  if (conv) conv.scrollTop = conv.scrollHeight;
  const repintar = () => pintarAcciones(caja, preguntar);
  const responder = async (id, si) => {
    try {
      const r = await pedir("accion_responder", { id, si });
      if (si) tandaAcciones.si = true;
      if (r.estado === "fallo") fallo(r.resultado || "No se pudo.");
    } catch (e) {
      fallo(e);
    }
    repintar();
    alDia();
    programarEsquina(true); // n.º 657: la esquina deja de pedir el «Sí» enseguida
  };
  caja.querySelectorAll("[data-acc]").forEach((t) => {
    const id = t.dataset.acc;
    const a = lista.find((x) => x.id === id);
    t.querySelector("[data-acc-no]").addEventListener("click", () => responder(id, false));
    const si = t.querySelector("[data-acc-si]");
    if (a.borra) conConfirmacion(si, "Sí, borrar lo que dice la tarjeta: no se puede deshacer", () => responder(id, true));
    else si.addEventListener("click", () => responder(id, true));
  });
  const todas = $(`acc-todas-${caja.id}`);
  if (todas) {
    const hacer = async () => {
      try {
        // Solo las que el usuario ve: una que llegó después de pintar se queda esperando (n.º 588).
        const hechas = await pedir("acciones_responder_todas", { ids: lista.map((a) => a.id) });
        if (hechas.length) tandaAcciones.si = true;
        const mal = hechas.filter((x) => x.estado === "fallo").length;
        if (mal) fallo(`${mal} no se pudieron hacer: mírelas en «Hecho por Claude».`);
      } catch (e) {
        fallo(e);
      }
      repintar();
      alDia();
      programarEsquina(true);
    };
    if (borra) conConfirmacion(todas, `Sí a todas, también borrar (${lista.filter((a) => a.borra).length}): no se puede deshacer`, hacer);
    else todas.addEventListener("click", hacer);
  }
}

// La entrada fija «Hecho por Claude» en la lista de la sección Claude (orquestador.js).
function itemHecho(sel) {
  return `<div class="mitem orq-item ${sel === "hecho" ? "sel" : ""}" data-clave="hecho" style="display:block">
      <div class="row" style="gap:6px"><b class="grow orq-nombre">Hecho por Claude</b></div>
      <div class="small faint orq-tema">Lo que usted aprobó, con «Deshacer»</div>
    </div>`;
}

const estadosAccion = {
  hecha: ["OK", "Hecho"],
  fallo: ["P4", "No se pudo"],
  deshecha: ["GRIS", "Deshecho"],
};

async function pintarHecho(p) {
  if (!p) return;
  let lista;
  try {
    lista = await pedir("acciones_hechas");
  } catch (e) {
    p.innerHTML = `<div class="error">${esc(e)}</div>`;
    return;
  }
  const fila = (a) => {
    const [clase, texto] = estadosAccion[a.estado] || ["GRIS", a.estado];
    return `<div class="acc-hecha">
        <div class="row" style="gap:6px"><span class="small faint grow">${esc(hace(a.resuelta || a.creada))}</span><span class="pill ${clase}">${esc(texto)}</span></div>
        <div class="acc-texto">${esc(a.descripcion)}</div>
        ${a.resultado ? `<div class="small faint" style="white-space:pre-line">${esc(a.resultado)}</div>` : ""}
        ${a.se_deshace ? `<div class="acc-botones"><button class="btn sm" data-deshacer="${esc(a.id)}">Deshacer</button></div>` : ""}
      </div>`;
  };
  p.innerHTML = `<div class="cl-cab">${ico("claude")}<b>Hecho por Claude</b></div>
    <div class="cl-cuerpo">
      <div class="cl-intro small muted">Lo que el orquestador le pidió y usted aprobó con «Sí, hazlo». Lo que se puede deshacer (etiquetas, marcas, el tipo, los avisos y los archivos de un chat, los ajustes) tiene «Deshacer»; lo borrado no vuelve. Claude se entera de lo que deshaga en su próxima pregunta.</div>
      ${lista.length ? lista.map(fila).join("") : vacio("claude", "Todavía nada", "Cuando le pida al orquestador un cambio (por ejemplo, «ponle la etiqueta Ferretería a estos chats») y usted diga que sí, queda aquí.")}
    </div>`;
  p.querySelectorAll("[data-deshacer]").forEach((b) =>
    b.addEventListener("click", async () => {
      textoFijo(b, "Deshaciendo…");
      b.disabled = true;
      try {
        await pedir("accion_deshacer", { id: b.dataset.deshacer });
        aviso("Listo: quedó como estaba.");
      } catch (e) {
        fallo(e);
      }
      pintarHecho(p);
      alDia();
    })
  );
}
