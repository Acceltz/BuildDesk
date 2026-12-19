// 0.4.4 historial (pedido del usuario: «cuando claude detecte que se cerró un tema de conversacion (o cuando resuma la
// conversacion automaticamente) … llevarlo a una carpeta que sea "historial" y que solo si lo pido lo consulte»).
// Lo que pasó al Historial (con «Cerrar tema» o cuando Claude Code resumió la conversación solo) se ve plegado, un
// bloque por tema: «Tema cerrado el …», y se abre con un clic. Nada se borra. Lo usan claude.js, app.js y barra.js.
"use strict";

// «Tema cerrado el 18 de diciembre, 3:05 p. m.» o «Claude resumió la conversación el …».
function tituloHistorial(m, n) {
  const cuando = m.historial_fecha
    ? new Date(m.historial_fecha).toLocaleString("es-CO", { day: "numeric", month: "long", hour: "numeric", minute: "2-digit" })
    : "";
  const que = m.historial_motivo === "compactar" ? "Claude resumió la conversación" : "Tema cerrado";
  return `${que}${cuando ? ` el ${cuando}` : ""} · ${n === 1 ? "1 mensaje" : `${n} mensajes`}`;
}

// Los mensajes con lo del Historial plegado: los seguidos de un mismo tema van en un <details> cerrado.
// `pintar(m)` es la burbuja de cada mensaje (ya escapada).
function plegarHistorial(mensajes, pintar) {
  let html = "";
  let grupo = [];
  const cerrar = () => {
    if (!grupo.length) return;
    html += `<details class="cl-historial"><summary title="Está completo en el Historial de esta conversación. Claude lo lee solo si usted se lo pide («revisa lo que hablamos de…»).">${esc(tituloHistorial(grupo[0], grupo.length))}</summary>${grupo.map(pintar).join("")}</details>`;
    grupo = [];
  };
  for (const m of mensajes) {
    if (!m.historial) {
      cerrar();
      html += pintar(m);
      continue;
    }
    if (grupo.length && grupo[0].historial !== m.historial) cerrar();
    grupo.push(m);
  }
  cerrar();
  return html;
}

// ¿Hay algo del tema abierto? («Cerrar tema» solo sale si lo hay.)
const hayTemaAbierto = (mensajes) => mensajes.some((m) => !m.historial);
