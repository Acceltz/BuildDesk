// Paso 4.5h: en «Hoy», una vez, lo que se trajo del conector viejo de WhatsApp (hasta que toque «Entendido»); o,
// mientras no se pueda traer, que no se pudo (sin botón: sale hasta que funcione).
// shortcut: se borra junto con el conector viejo (después del piloto).

async function avisoConectorViejo() {
  const h = await pedir("aviso_conector_viejo").catch(() => null);
  if (!h) return "";
  if (h.estado === "fallo") {
    const texto = "No se pudo traer lo que faltaba del conector viejo de WhatsApp; se intenta otra vez al abrir el Tablero. No borre sus carpetas todavía.";
    return `<div class="error mb row" style="white-space:normal">${ico("whatsapp")}<span class="grow">${esc(texto)}</span></div>`;
  }
  const cuantos = (n, uno, varios) => `${n.toLocaleString("es-CO")} ${n === 1 ? uno : varios}`;
  let texto;
  if (h.mensajes) {
    texto = `Se ${h.mensajes === 1 ? "trajo" : "trajeron"} ${cuantos(h.mensajes, "mensaje que faltaba", "mensajes que faltaban")} del conector viejo`;
    if (h.archivos) texto += ` (y ${cuantos(h.archivos, "archivo", "archivos")})`;
    texto += ".";
  } else if (h.archivos) {
    texto = `Del conector viejo no faltaba ningún mensaje; se ${h.archivos === 1 ? "trajo" : "trajeron"} ${cuantos(h.archivos, "archivo que faltaba", "archivos que faltaban")}.`;
  } else {
    texto = "Del conector viejo no faltaba nada.";
  }
  if (h.chats_saltados) {
    const uno = h.chats_saltados === 1;
    texto += ` ${cuantos(h.chats_saltados, "chat que ya no está", "chats que ya no están")} en el Tablero (usted ha borrado chats o números) no se ${uno ? "volvió" : "volvieron"} a traer.`;
  }
  return `<div class="info mb row" style="white-space:normal">${ico("whatsapp")}<span class="grow">${esc(texto)}</span><button class="btn sm" id="cv-visto">Entendido</button></div>`;
}

document.addEventListener("click", async (ev) => {
  if (!ev.target.closest("#cv-visto")) return;
  try {
    await pedir("conector_viejo_visto");
  } catch (e) {
    fallo(e);
  }
  verHoy().catch(() => {});
});
