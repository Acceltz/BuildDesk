// Versión 3.3, cada chat de WhatsApp:
// - Su foto de perfil (pedido del usuario: «tambien las fotos de perfil o iconos de los chats, quiero que se vean»).
//   Todo avatar con data-foto-jid (lista de chats, cabecera, «Hoy») busca la foto del chat; si no hay, quedan las
//   iniciales. Las fotos las baja el motor despacio y las sirve BuildDesk solo de datos\whatsapp\fotos (foto_chat).
// - «Claude puede leer este chat» en uno personal o sin decidir (pedido del usuario: «pueda yo activar la opcion de
//   que claude lo lea (y se queda activado a partir de ahi…)»).
// Va antes de app.js; usa lo de app.js (pedir, aviso, fallo, verWhatsapp) solo cuando se llama.
"use strict";

document.head.insertAdjacentHTML(
  "beforeend",
  `<style>
  .av{position:relative;overflow:hidden}
  .av>img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;border-radius:inherit}
  .claude-lee{color:var(--accent);font-size:11px;white-space:nowrap}
</style>`
);

const fotosChats = { versiones: null, leidas: 0, datos: new Map(), pidiendo: new Set() };

// El chat para WhatsApp, sin el número propio de detrás.
const jidDeChat = (canal) => String(canal || "").split("/")[0];

// Los chats que tienen foto (cada minuto como mucho: el motor las va bajando de a una).
async function versionesFotos() {
  if (!fotosChats.versiones || Date.now() - fotosChats.leidas > 60000) {
    fotosChats.leidas = Date.now();
    try {
      fotosChats.versiones = await pedir("fotos_chats");
    } catch (e) {
      fotosChats.versiones ||= {};
    }
  }
  return fotosChats.versiones;
}

async function fotoDe(jid) {
  const versiones = await versionesFotos();
  const version = versiones[jid];
  if (!version) return null;
  const guardada = fotosChats.datos.get(jid);
  if (guardada && guardada.version === version) return guardada.url;
  if (fotosChats.pidiendo.has(jid)) return null;
  fotosChats.pidiendo.add(jid);
  try {
    const url = await pedir("foto_chat", { jid });
    fotosChats.datos.set(jid, { version, url });
    return url;
  } catch (e) {
    return null;
  } finally {
    fotosChats.pidiendo.delete(jid);
  }
}

function ponerFoto(av) {
  const jid = jidDeChat(av.dataset.fotoJid);
  av.removeAttribute("data-foto-jid");
  if (!jid) return;
  fotoDe(jid).then((url) => {
    // Solo una imagen de la propia app (data:image/…), nunca otra cosa.
    if (!url || !url.startsWith("data:image/") || !av.isConnected) return;
    const img = document.createElement("img");
    img.alt = "";
    img.addEventListener("error", () => img.remove());
    img.src = url;
    av.append(img);
  });
}

// Cada vez que la pantalla pinta avatares de chats, se les busca la foto (una vez por cuadro, no por cada cambio).
let fotosEnCola = false;
new MutationObserver(() => {
  if (fotosEnCola) return;
  fotosEnCola = true;
  requestAnimationFrame(() => {
    fotosEnCola = false;
    document.querySelectorAll(".av[data-foto-jid]").forEach(ponerFoto);
  });
}).observe(document.documentElement, { childList: true, subtree: true });

// «Claude puede leer este chat» (o ya no). Desde la cabecera del chat y desde el clic derecho.
async function cambiarClaudeLee(c) {
  const si = !c.claude_lee;
  let descartados = 0;
  try {
    descartados = await pedir("claude_lee_chat", { chat_id: c.id, si });
  } catch (e) {
    return fallo(e);
  }
  c.claude_lee = si;
  // Versión 3.6 (hallazgo 12): lo que Claude había dejado pendiente para este chat se descarta.
  const borradores = descartados === 1 ? "se descartó 1 borrador" : `se descartaron ${descartados} borradores`;
  aviso(si ? "Claude puede leer este chat aunque no sea de trabajo (los archivos, solo si usted los pide). Se queda así hasta que lo apague." : (descartados ? `Claude ya no lee este chat; ${borradores}.` : "Claude ya no lee este chat."));
  await verWhatsapp();
}
