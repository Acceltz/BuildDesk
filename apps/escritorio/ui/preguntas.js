// Versión 3.8: preguntas a Claude en cola. El cuadro de escribir nunca se apaga: lo que se escribe mientras Claude
// contesta queda «En cola» debajo de la conversación (en gris, con × para quitarlo antes de que salga) y sale solo,
// en orden, al terminar la respuesta anterior. Cada charla (el panel de un chat, una conversación de la sección
// Claude, la barra) tiene su cola; la cola vive en memoria mientras BuildDesk esté abierto, aunque el usuario cambie
// de chat o de sección. Si se cierra BuildDesk, lo que estaba en cola no se pregunta (se dice debajo de la cola).
// Un error en una pregunta queda en su burbuja y la siguiente sale igual. En BuildDesk, preguntas de chats distintos
// al mismo Claude esperan su turno (fijas.rs: una a la vez, en orden de llegada).
"use strict";

let numeroEnCola = 0;

// Pone la pregunta en la cola de la charla; `correr(texto, ultima)` la hace (pinta, pregunta y guarda la respuesta)
// y `ultima()` dice si no queda nada más en cola (para volver a leer lo guardado solo al final). Devuelve si entró.
function aLaCola(charla, texto, correr) {
  texto = (texto || "").trim();
  if (!texto) return false;
  (charla.cola ||= []).push({ id: ++numeroEnCola, texto, correr });
  seguirCola(charla);
  return true;
}

async function seguirCola(charla) {
  if (charla.enMarcha) return; // ya hay una vuelta sacando preguntas
  charla.enMarcha = true;
  try {
    while (charla.cola?.length) {
      const p = charla.cola.shift();
      try {
        await p.correr(p.texto, () => !charla.cola?.length);
      } catch (e) {
        console.error(e); // correr ya muestra el error en su burbuja; la siguiente sale igual
      }
    }
  } finally {
    charla.enMarcha = false;
  }
}

// Lo que espera, debajo de la conversación (el texto lo escribió el usuario, igual se escapa).
function colaHtml(charla) {
  const cola = charla.cola || [];
  if (!cola.length) return "";
  return `<div class="cl-cola"><div class="small faint">En cola (${cola.length})</div>
    ${cola.map((p) => `<div class="cl-msg yo en-cola"><span>${esc(p.texto)}</span><button class="btn sm fantasma" data-quitar-cola="${p.id}" title="Quitar de la cola (no se pregunta)">×</button></div>`).join("")}
    <div class="small faint">Salen solas, en orden. Si cierra BuildDesk, lo que está en cola no se pregunta.</div></div>`;
}

// La × de cada una: la quita antes de que salga y vuelve a pintar.
function engancharCola(raiz, charla, pintar) {
  raiz?.querySelectorAll("[data-quitar-cola]").forEach((b) =>
    b.addEventListener("click", () => {
      charla.cola = (charla.cola || []).filter((p) => p.id !== Number(b.dataset.quitarCola));
      pintar();
    })
  );
}

// Pintar cambia la caja de escribir entera: si el usuario estaba escribiendo en ella (`tenia`), vuelve a ella con
// el cursor al final, para seguir escribiendo mientras Claude contesta.
function volverACaja(caja, tenia) {
  if (!caja || !tenia) return;
  caja.focus({ preventScroll: true });
  caja.setSelectionRange(caja.value.length, caja.value.length);
}
