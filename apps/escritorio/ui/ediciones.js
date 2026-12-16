// WhatsApp, paso 4.6e: ediciones, borrados «para todos» y reacciones que llegan, en el globo de cada mensaje.
// Usa lo de app.js (pedir, esc, cajon, fallo). Nada de aquí envía, edita ni borra en WhatsApp.
"use strict";

document.head.insertAdjacentHTML(
  "beforeend",
  `<style>
  .globo.borrado{border-style:dashed}
  .globo.borrado .t{color:var(--muted);font-style:italic}
  .ed-borrado{font-size:11.5px;color:var(--p1);margin:2px 0 4px}
  .ed-editado{border:0;background:none;padding:0;font:inherit;color:var(--faint);text-decoration:underline dotted;cursor:pointer}
  .ed-editado:hover{color:var(--text)}
  .ed-reac{display:inline-block;margin-top:2px;padding:0 6px;border:1px solid var(--line);border-radius:10px;background:var(--card);font-size:13px}
  .ed-version{border-left:3px solid var(--line);padding:4px 10px;margin:0 0 12px}
  .ed-version.actual{border-left-color:var(--wa)}
  .ed-version .t{white-space:pre-wrap;word-break:break-word}
</style>`
);

const horaEdicion = (f) => new Date(f).toLocaleString("es-CO", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });

// Las reacciones juntas: «👍 30 ❤️ 2», no treinta pulgares seguidos.
function contarReacciones(r) {
  const n = new Map();
  r.split(" ").filter(Boolean).forEach((e) => n.set(e, (n.get(e) || 0) + 1));
  return [...n].map(([e, k]) => esc(e) + (k > 1 ? " " + k : "")).join(" ");
}

// Quién borró lo de otro en un grupo: «+» solo delante de un teléfono (de 8 a 13 dígitos); el identificador
// interno de WhatsApp («LID», 14 o más dígitos) no es un número que se pueda llamar.
function quienBorro(n) {
  if (/^\d{8,13}$/.test(n)) return "+" + esc(n);
  return n ? "otro integrante del grupo" : "un administrador";
}

// Lo que va arriba del texto (eliminado), antes de la hora (editado) y debajo (reacciones).
function marcasEdicion(m) {
  const quien = m.eliminado_por == null ? "Quien lo escribió lo borró para todos en WhatsApp." : "Lo borró para todos un administrador del grupo, no quien lo escribió.";
  const por = m.eliminado_por == null ? "" : " por " + quienBorro(m.eliminado_por);
  return {
    clase: m.eliminado ? " borrado" : "",
    arriba: m.eliminado
      ? `<div class="ed-borrado" title="${quien} El Tablero conserva lo que decía (y su archivo) para el registro de la obra.">🚫 Eliminado para todos${por} (${esc(horaEdicion(m.eliminado))}). Esto decía:</div>`
      : "",
    hora: m.editado ? `<button class="ed-editado" data-versiones="${esc(m.id)}" title="Lo cambiaron después de mandarlo. Toque para ver lo que decía antes.">editado</button> · ` : "",
    abajo: m.reacciones ? `<div class="ed-reac" title="Reacciones">${contarReacciones(m.reacciones)}</div>` : "",
  };
}

function activarEdiciones(conv) {
  conv.querySelectorAll("[data-versiones]").forEach((b) => b.addEventListener("click", () => verVersiones(b.dataset.versiones)));
}

async function verVersiones(id) {
  try {
    const lista = await pedir("versiones_mensaje", { mensaje_id: id });
    cajon(
      "Versiones del mensaje",
      (lista.length === 1
        ? `<p class="small muted">Quien lo escribió lo cambió después de mandarlo. Este mensaje vino de un chat exportado, que solo dice que se editó: no trae lo que decía antes ni cuándo se cambió.</p>`
        : `<p class="small muted">Quien lo escribió lo cambió después de mandarlo. Aquí están todas las versiones que llegaron, de la primera a la que se ve ahora.</p>`) +
        lista
          .map(
            (v, i) => `<div class="ed-version${v.actual ? " actual" : ""}">
              <div class="small faint">${i === 0 ? "Como llegó" : `Edición ${i}`} · ${esc(horaEdicion(v.fecha))}${v.actual ? " · <b>la que se ve ahora</b>" : ""}</div>
              <div class="t">${esc(v.texto || "(sin texto)")}</div></div>`
          )
          .join("")
    );
  } catch (e) {
    fallo(e);
  }
}
