// Versión 3.4: el Vigilante de Claude. Lee cada mensaje nuevo de los chats con una etiqueta que tenga el Vigilante
// prendido y, cuando hace falta responder, deja un borrador (nunca envía). Aquí: su línea en la barra de abajo a la
// izquierda (siempre visible, con el interruptor general), su tarjeta en Sistema › Claude y los interruptores
// de cada etiqueta en Sistema › Etiquetas. Va después de app.js y claude.js (usa sus funciones).
"use strict";

$("pie").insertAdjacentHTML(
  "afterbegin",
  `<div class="estado-linea vigi" id="est-vigilante">
    <span class="punto"></span><span class="vigi-texto" id="vigi-texto">Vigilante</span>
    <input type="checkbox" class="vigi-sw" id="vigi-sw" title="Prender o apagar el Vigilante de Claude (no olvida qué etiquetas tiene prendidas)" aria-label="Vigilante de Claude">
  </div>`
);

// La línea de la barra: «Vigilante: atento (N etiquetas)», «ninguna etiqueta prendida», «leyendo…» o «escribiendo…».
async function pintarVigilante(soloSiCambio) {
  let b;
  try {
    b = await pedir("vigilante_barra");
  } catch {
    return;
  }
  // 0.4.1 (n.º 711): cada 2,5 s; si nada cambió, no se toca la pantalla.
  const firma = JSON.stringify(b);
  if (soloSiCambio && firma === pintarVigilante.firma) return;
  pintarVigilante.firma = firma;
  const caja = $("est-vigilante");
  const texto = $("vigi-texto");
  const sw = $("vigi-sw");
  sw.checked = b.prendido;
  sw.disabled = !b.puede;
  let punto = "";
  let dice = "";
  let enlace = "";
  if (!b.puede) {
    dice = "Vigilante: Claude no puede leer";
    enlace = "conf";
  } else if (!b.prendido) dice = "Vigilante: apagado";
  else if (b.haciendo === "leyendo") [punto, dice] = ["azul", `Vigilante: leyendo ${b.chat}…`];
  else if (b.haciendo === "escribiendo") [punto, dice] = ["azul", `Vigilante: escribiendo borrador para ${b.chat}…${b.progreso ? ` (${b.progreso})` : ""}`]; // 0.4.4 claude: lo que va haciendo
  else if (!b.etiquetas) {
    [punto, dice] = ["medio", "Vigilante: ninguna etiqueta prendida"];
    enlace = "claude";
  } else [punto, dice] = ["ok", `Vigilante: atento (${b.etiquetas} ${b.etiquetas === 1 ? "etiqueta" : "etiquetas"})`];
  caja.querySelector(".punto").className = `punto ${punto}`;
  // El nombre del chat lo puso otra persona: va como texto, nunca como HTML.
  texto.textContent = dice;
  // Versión 3.6 (hallazgo 14): «data-enlace», no «data-ir» (ese lo usa «Hoy» para ir a una sección).
  texto.dataset.enlace = enlace;
  texto.classList.toggle("enlace", !!enlace);
  caja.title = enlace === "claude" ? `${dice}. Toque para prenderlo en las etiquetas que quiera (sección Claude).` : enlace === "conf" ? `${dice}. Se prende en Sistema › Claude.` : dice;
}
window.pintarVigilante = pintarVigilante;

$("vigi-texto").addEventListener("click", () => {
  const a = $("vigi-texto").dataset.enlace;
  if (a === "claude") ir("claude");
  else if (a === "conf") irSistema("claude");
});
$("vigi-sw").addEventListener("change", async (ev) => {
  const prendido = ev.target.checked;
  try {
    await pedir("vigilante_poner", { prendido, avisar: null });
    aviso(prendido ? "Vigilante prendido: lee lo nuevo de las etiquetas que tiene prendidas." : "Vigilante apagado: no lee nada. Las etiquetas quedan como estaban.");
  } catch (e) {
    fallo(e);
  }
  pintarVigilante();
  if (enSistema() && estado.conf === "claude" && $("cl-vigilante")) cardVigilante($("cl-vigilante"));
});
pintarVigilante();
// Solo lee la base (no gasta consultas a Claude).
setInterval(() => !ventanaOculta() && pintarVigilante(true), 2500); // 0.4.2: tampoco minimizada (marco.js)

// Configuración → Claude: el interruptor general, el aviso de Windows y lo que hace.
async function cardVigilante(caja) {
  if (!caja) return;
  let s;
  try {
    s = await pedir("claude_seccion");
  } catch (e) {
    caja.innerHTML = `<div class="error">${esc(e)}</div>`;
    return;
  }
  const v = s.vigilante;
  const prendidas = s.etiquetas.filter((e) => e.vigilante).map((e) => e.ruta || e.nombre);
  caja.innerHTML = `<h2>Vigilante de Claude</h2>
    <p class="small">Lee cada mensaje nuevo de los chats que tienen una etiqueta con el Vigilante prendido. Espera unos segundos por si llegan varios seguidos; un Claude rápido (Haiku) decide si hace falta responder y, si sí, otro (Opus) le deja un <b>borrador</b> en el panel de Claude del chat, en Propuestas y en Hoy. <b>Nunca envía nada</b>: usted lo revisa y lo envía o lo copia. No lee lo Personal ni los chats que Claude no puede leer, ni los que ya respondió usted o que tienen una regla que responde sola.</p>
    <p class="small">Etiquetas con el Vigilante: ${prendidas.length ? prendidas.map((n) => `<b>${esc(n)}</b>`).join(", ") : "ninguna"} <button class="btn sm fantasma" id="vg-etiquetas">Escoger etiquetas</button></p>
    <label class="row small"><input type="checkbox" id="vg-prendido" ${v.prendido ? "checked" : ""} ${s.prendido ? "" : "disabled"}> Vigilante prendido (también abajo a la izquierda; apagarlo no olvida las etiquetas)</label>
    <label class="row small"><input type="checkbox" id="vg-avisar" ${v.avisar ? "checked" : ""}> Avisar en Windows cuando deje un borrador (si es urgente, lo dice)</label>
    <p class="small muted">Hoy van ${s.cuenta.hoy} consultas a Claude en todo BuildDesk (sin tope). Mirar los chats no gasta consultas: solo cuando llega algo nuevo.</p>`;
  $("vg-etiquetas").addEventListener("click", () => ir("claude"));
  const poner = async (cambio) => {
    try {
      await pedir("vigilante_poner", { prendido: null, avisar: null, ...cambio });
    } catch (e) {
      fallo(e);
    }
    pintarVigilante();
    cardVigilante(caja);
  };
  $("vg-prendido").addEventListener("change", (e) => poner({ prendido: e.target.checked }));
  $("vg-avisar").addEventListener("change", (e) => poner({ avisar: e.target.checked }));
}
window.cardVigilante = cardVigilante;

// Sistema › Etiquetas: en cada etiqueta, «Claude para esta etiqueta» y «Vigilante» (Personal no tiene).
// Versión 3.5: las subetiquetas con su Claude (que va con el de la madre) y las carpetas de referencia de cada una.
window.interruptoresEtiquetas = async (volver) => {
  let s;
  try {
    s = await pedir("claude_seccion");
  } catch {
    return;
  }
  for (const e of s.etiquetas) {
    const tarjeta = document.querySelector(`[data-tarjeta="${CSS.escape(e.id)}"]`);
    if (!tarjeta || tarjeta.querySelector(".vg-casillas")) continue;
    tarjeta.insertAdjacentHTML(
      "beforeend",
      `<div class="row small mt vg-casillas" style="gap:14px">
        ${casillasClaude(e, s, "data-vg-claude", "data-vg-vigilante")}
        ${botonDesktop(e)}
        ${s.prendido ? "" : '<span class="faint">(Claude no puede leer: se prende en Sistema › Claude)</span>'}
      </div>
      <div class="small mt faint">Carpetas de referencia (lo de esta empresa o proyecto; Claude mira ahí primero):</div>${carpetasEtiqueta({ ...e, madre_id: null }, s)}`
    );
  }
  const cambiar = (comando, atributo) =>
    document.querySelectorAll(`[${atributo}]`).forEach((b) =>
      b.addEventListener("change", async () => {
        try {
          await pedir(comando, { etiqueta_id: b.getAttribute(atributo), prender: b.checked });
        } catch (e) {
          fallo(e);
          return volver();
        }
        pintarVigilante();
        // Prender o apagar la madre cambia sus subetiquetas.
        if (atributo === "data-vg-claude") volver();
      })
    );
  engancharCarpetas(volver);
  engancharDesktop(s);
  cambiar("claude_etiqueta", "data-vg-claude");
  cambiar("vigilante_etiqueta", "data-vg-vigilante");
};
