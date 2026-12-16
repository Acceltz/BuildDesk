// Chats propuestos como de trabajo (paso 4.5c): reglas fijas, sin IA. Proponer no cambia nada: el chat sigue
// «sin decidir» hasta que el usuario responde. Usa lo de app.js (pedir, esc, marcarChat, alDia, verWhatsapp).
"use strict";

// El recuadro con las razones y las tres respuestas, arriba del chat abierto desde «Propuestos».
function cajaPropuesto(c) {
  const cab = document.querySelector("#w-panel .chatcab");
  if (!cab || !c.razones) return;
  cab.insertAdjacentHTML(
    "afterend",
    `<div class="info" id="w-propuesto" style="margin:8px 12px">
      <p><b>¿Es de trabajo?</b> El Tablero lo cree por esto:</p>
      <ul class="small">${c.razones.split("\n").filter(Boolean).map((r) => `<li>${esc(r)}</li>`).join("")}</ul>
      ${c.contrato_propuesto ? `<p class="small">Parece del contrato <b>${esc(c.contrato_propuesto)}</b>.</p>` : ""}
      <div class="row"><button class="btn sm primary" id="p-si">Sí, de trabajo</button><button class="btn sm" id="p-no">No, personal</button><button class="btn sm fantasma" id="p-luego">Más tarde</button></div>
    </div>`
  );
  const responder = async (respuesta, texto) => {
    try {
      await pedir("responder_propuesto", { canal_id: c.canal_id, respuesta });
      aviso(texto);
      estado.whatsapp.sel = null;
      await alDia();
      verWhatsapp();
    } catch (e) {
      fallo(e);
    }
  };
  $("p-si").addEventListener("click", () => marcarChat(c, "trabajo", c.contrato_propuesto || $("w-contrato").value));
  $("p-no").addEventListener("click", () => responder("personal", "Chat personal: no se vuelve a proponer."));
  $("p-luego").addEventListener("click", () => responder("mas_tarde", "Se vuelve a proponer en una semana."));
}
