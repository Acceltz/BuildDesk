// «Traer 1 año más de historial» en un chat (paso 4.6b). Lo hace el servicio, despacio y de a una tanda de 50; aquí el
// botón junto a «Traer mensajes más viejos», cómo va (se mira cada 5 segundos mientras el chat está abierto) y
// «Ver los anteriores» para leer más allá de los últimos 500 mensajes. Usa lo de app.js (pedir, esc, aviso, fallo).
"use strict";

let relojHistorial = null;

const diaLargo = (iso) => (iso ? new Date(iso).toLocaleDateString("es-CO", { dateStyle: "long" }) : "—");

function botonHistorial(c) {
  clearInterval(relojHistorial);
  const boton = `<button class="btn sm" id="w-anio" title="Le pide a su propio celular, de a 50 y despacio, un año de mensajes antes del más viejo guardado. Nada va a sus contactos. Cada vez que lo toque suma otro año.">Traer 1 año más de historial</button>`;
  const viejos = $("w-viejos");
  if (viejos) viejos.insertAdjacentHTML("afterend", boton);
  else $("w-conv")?.insertAdjacentHTML("beforebegin", `<div class="row" style="justify-content:center;padding:8px">${boton}</div>`);
  $("w-anio").parentElement.insertAdjacentHTML("afterend", `<div class="small muted" id="w-anio-va" aria-live="polite" style="text-align:center;padding:0 12px 8px"></div>`);
  $("w-anio").addEventListener("click", async () => {
    const sumando = !!$("w-anio-parar"); // ya estaba trayendo
    try {
      const v = await pedir("traer_anio", { chat_id: c.id });
      pintarHistorial(c, v);
      aviso(sumando ? `Se sumó otro año: ahora hasta el ${diaLargo(v.hasta)}.` : `Pedido al celular: trae hasta el ${diaLargo(v.hasta)}, despacio. Puede seguir trabajando o cerrar la app; sigue sola.`);
    } catch (e) {
      fallo(e);
    }
  });
  const mirar = async () => {
    if (!$("w-anio-va") || estado.whatsapp.sel !== c.id) return clearInterval(relojHistorial);
    try {
      pintarHistorial(c, await pedir("historial_anio", { chat_id: c.id }));
    } catch {
      // Se vuelve a mirar en 5 segundos.
    }
  };
  mirar();
  relojHistorial = setInterval(mirar, 5000);
}

function pintarHistorial(c, v) {
  const caja = $("w-anio-va");
  if (!caja || estado.whatsapp.sel !== c.id) return;
  if (!v) return (caja.innerHTML = "");
  const tandas = `${v.tandas} tanda${v.tandas === 1 ? "" : "s"}`;
  const llego = diaLargo(v.llego);
  // Lo último que pasó, como una frase aparte («Esperando que el número de este chat se conecte.»).
  const detalle = v.detalle ? ` ${esc(v.detalle[0].toUpperCase() + v.detalle.slice(1))}.` : "";
  const texto = {
    trayendo: `Trayendo historial hasta el ${esc(diaLargo(v.hasta))}: va en el ${esc(llego)}, ${tandas}.${v.esperando ? " Esperando la respuesta del celular…" : ""}${detalle} <button class="btn sm" id="w-anio-parar">Detener</button>`,
    listo: `Listo: llegó al ${esc(llego)} (${tandas}). Toque «Traer 1 año más de historial» para otro año.`,
    sin_mas: `El celular no tiene más de este chat: llegó al ${esc(llego)} (${tandas}). Si estaba apagado o sin internet, toque «Traer 1 año más de historial» para intentar otra vez.`,
    detenido: `Detenido en el ${esc(llego)} (${tandas}).${detalle}`,
  }[v.estado];
  caja.innerHTML = texto || "";
  $("w-anio-parar")?.addEventListener("click", async () => {
    try {
      await pedir("detener_anio", { chat_id: c.id });
      pintarHistorial(c, await pedir("historial_anio", { chat_id: c.id }));
    } catch (e) {
      fallo(e);
    }
  });
}

// El chat muestra los últimos 500 mensajes: si hay 500, arriba sale «Ver los anteriores» (los 500 de antes).
function verAnteriores(conv, mensajes, chat) {
  if (mensajes.length < 500) return;
  conv.insertAdjacentHTML("afterbegin", `<div class="row" style="justify-content:center;padding:8px"><button class="btn sm" id="w-anteriores">Ver los anteriores</button></div>`);
  $("w-anteriores").addEventListener("click", async () => {
    try {
      const lista = await pedir("mensajes", { chat_id: chat.id, hasta: mensajes[0].fecha });
      if (estado.whatsapp.sel !== chat.id) return;
      await pintarMensajes(lista, chat);
      const caja = $("w-conv");
      caja.insertAdjacentHTML("beforeend", `<div class="row small muted" style="justify-content:center;padding:8px">Hasta aquí estos 500. <button class="btn sm" id="w-nuevos">Ver lo más nuevo</button></div>`);
      $("w-nuevos").addEventListener("click", () => abrirChat(chat));
      // Donde se venía leyendo (un poco arriba del final, para que la pantalla no salte sola a lo nuevo).
      const marco = caja.parentElement;
      marco.scrollTop = marco.scrollHeight - marco.clientHeight - 120;
    } catch (e) {
      fallo(e);
    }
  });
}
