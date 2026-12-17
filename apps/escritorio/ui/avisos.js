// Versión 3.7: los avisos de Windows y los archivos de WhatsApp (08-decisiones n.º 448-457). Pedidos del usuario: «que
// BuildDesk avise en caso de mensaje o correo nuevo, y de quién, si tiene foto de perfil que aparezca» y «que haya la
// opción de desactivar la descarga automática de archivos… déjala prendida por defecto… y por chat».
// - Configuración → Avisos: qué chats y qué correos avisan, y «Probar un aviso».
// - Configuración → WhatsApp: «Bajar archivos solos» (el general).
// - En cada chat (botón «Avisos y archivos» y clic derecho): «Silenciar avisos» y «Bajar archivos solos» del chat.
// - La foto (o la inicial) de quien escribe en la lista de correos: solo la de WhatsApp de su ficha de Personas.
// - Al tocar el aviso de un correo, se abre ese correo.
// Va después de app.js y cada_chat.js; usa lo de ellos (pedir, esc, aviso, fallo, estado, tonos, ponerFoto…).
"use strict";

document.head.insertAdjacentHTML(
  "beforeend",
  `<style>
  .av-correo{width:18px;height:18px;font-size:10px;display:inline-grid;vertical-align:-4px;margin-right:6px}
  .opciones-avisos{display:grid;gap:6px;margin:6px 0 12px}
  .opciones-avisos label{display:flex;gap:8px;align-items:flex-start;cursor:pointer}
  .opciones-avisos input{margin-top:3px}
</style>`
);

// ------------------------------------------------------------------ Configuración → Avisos

const nivelesWhatsapp = [
  ["trabajo", "Solo los de trabajo (así viene)", "Los chats de trabajo y los que usted vigila."],
  ["todos", "Todos los chats", "Cada mensaje nuevo de otra persona, de cualquier chat."],
  ["vigilados", "Solo los vigilados", "Los chats que usted vigila (botón «Vigilar» del chat)."],
  ["ninguno", "Ninguno", "WhatsApp no avisa nada."],
];
const nivelesCorreo = [
  ["personas", "Los que escribe una persona", "Nunca los automáticos ni los boletines."],
  ["urgentes", "Solo los urgentes", "Los que BuildDesk marca P1."],
  ["ninguno", "Ninguno", "El correo no avisa nada."],
];

window.confAvisos = async function confAvisos() {
  const a = await pedir("ajustes_avisos");
  const grupo = (nombre, lista, actual) =>
    `<div class="opciones-avisos" role="radiogroup">${lista
      .map(([v, t, ayuda]) => `<label><input type="radio" name="${nombre}" value="${v}" ${v === actual ? "checked" : ""}><span><b>${esc(t)}</b><br><span class="small muted">${esc(ayuda)}</span></span></label>`)
      .join("")}</div>`;
  $("conf").innerHTML = `
    <div class="card mb" style="max-width:760px">
      <h2>Avisos de Windows</h2>
      <p class="small muted">Un aviso en la esquina de la pantalla por cada mensaje o correo <b>nuevo</b> de otra persona, mientras BuildDesk esté abierto: quién escribió, de qué chat y la primera línea, con su foto de perfil si la tiene. Nunca avisa lo viejo, lo importado ni lo que llega la primera vez que se conecta una cuenta. Varios mensajes seguidos del mismo chat salen en un solo aviso, y no avisa el chat que usted tiene abierto en la pantalla. Al tocar el aviso se abre ese chat o ese correo.</p>
      <h3>WhatsApp</h3>
      ${grupo("av-wa", nivelesWhatsapp, a.avisos_whatsapp)}
      <h3>Correo</h3>
      ${grupo("av-co", nivelesCorreo, a.avisos_correo)}
      <p class="small muted">Un chat también se puede silenciar solo: menú del chat → «Silenciar avisos».</p>
      <div class="row"><button class="btn" id="av-probar">Probar un aviso</button><span class="small muted" id="av-probado"></span></div>
    </div>`;
  const guardar = async () => {
    const wa = document.querySelector('input[name="av-wa"]:checked')?.value;
    const co = document.querySelector('input[name="av-co"]:checked')?.value;
    try {
      await pedir("poner_avisos", { whatsapp: wa, correo: co });
      aviso("Listo: los avisos quedaron así.");
    } catch (e) {
      fallo(e);
    }
  };
  $("conf").querySelectorAll('input[type="radio"]').forEach((r) => r.addEventListener("change", guardar));
  $("av-probar").addEventListener("click", async () => {
    try {
      const conFoto = await pedir("probar_aviso");
      $("av-probado").textContent = conFoto
        ? "Debe salir en la esquina de la pantalla, con una foto de perfil de ejemplo. Si no sale, revise en Windows: Configuración → Sistema → Notificaciones → BuildDesk."
        : "Debe salir en la esquina de la pantalla (sin foto: todavía no hay fotos de perfil guardadas). Si no sale, revise en Windows: Configuración → Sistema → Notificaciones → BuildDesk.";
    } catch (e) {
      fallo(e);
    }
  });
};

// ------------------------------------------------------------------ Configuración → WhatsApp: «Bajar archivos solos»

window.tarjetaArchivos = async function tarjetaArchivos() {
  const conf = $("conf");
  if (!conf || $("ar-solos")) return;
  let a;
  try {
    a = await pedir("ajustes_avisos");
  } catch {
    return;
  }
  if (!$("conf") || $("ar-solos")) return;
  $("conf").insertAdjacentHTML(
    "beforeend",
    `<div class="card mt" style="max-width:760px">
      <h2>Fotos y archivos</h2>
      <label class="row" style="cursor:pointer"><input type="checkbox" id="ar-solos" ${a.bajar_archivos ? "checked" : ""}><b>Bajar archivos solos</b></label>
      <p class="small muted">Prendido: las fotos, audios, videos y documentos de los chats de trabajo se bajan solos al llegar. Apagado: no se baja nada solo, y cada archivo sale con el botón «Bajar» (así no se llena el disco). En cada chat se puede cambiar: menú del chat → «Bajar archivos solos» → Como lo general, Siempre o Nunca. Para liberar espacio: Configuración → Espacio en disco.</p>
    </div>`
  );
  $("ar-solos").addEventListener("change", async (e) => {
    try {
      await pedir("bajar_archivos_solos", { prendido: e.target.checked });
      aviso(e.target.checked ? "Listo: los archivos de los chats de trabajo se bajan solos." : "Listo: ningún archivo se baja solo; cada uno sale con «Bajar».");
    } catch (err) {
      e.target.checked = !e.target.checked;
      fallo(err);
    }
  });
};

// ------------------------------------------------------------------ cada chat

const modosArchivos = [
  ["", "Como lo general"],
  ["siempre", "Siempre"],
  ["nunca", "Nunca"],
];

async function cambiarArchivosChat(c, modo) {
  try {
    await pedir("archivos_de_chat", { chat_id: c.id, modo });
    aviso(modo === "siempre" ? "Listo: los archivos de este chat se bajan solos." : modo === "nunca" ? "Listo: los archivos de este chat se bajan solo si los pide." : "Listo: este chat hace lo de Configuración → WhatsApp.");
    await verWhatsapp();
  } catch (e) {
    fallo(e);
  }
}

async function silenciarChat(c) {
  try {
    await pedir("silenciar_chat", { chat_id: c.id, si: !c.silenciado });
    aviso(c.silenciado ? "Este chat vuelve a avisar." : "Silenciado: este chat ya no sale en los avisos de Windows.");
    await verWhatsapp();
  } catch (e) {
    fallo(e);
  }
}

// Para el menú del clic derecho (menu.js) y el del botón.
window.itemsAvisosChat = (c) => [
  { t: c.silenciado ? "Quitar el silencio (que avise)" : "Silenciar avisos", f: () => silenciarChat(c) },
  {
    t: "Bajar archivos solos",
    sub: () => modosArchivos.map(([m, t]) => ({ t, marca: (c.archivos || "") === m ? "✓" : "", f: () => cambiarArchivosChat(c, m) })),
  },
];

window.botonAvisosChat = function botonAvisosChat(c) {
  const fila = document.querySelector("#w-panel .chatcab .row");
  if (!fila) return;
  const modo = modosArchivos.find(([m]) => m === (c.archivos || ""))[1];
  fila.insertAdjacentHTML(
    "beforeend",
    `<button class="btn sm ${c.silenciado ? "tonal" : ""}" id="w-avisos" title="Avisos de este chat: ${c.silenciado ? "silenciado" : "como en Configuración → Avisos"}. Bajar archivos solos: ${esc(modo)}">${ico("campana")}${pila(["Silenciado ▾", "Avisos y archivos ▾"], c.silenciado ? 0 : 1)}</button>`
  );
  $("w-avisos").addEventListener("click", (e) => {
    e.stopPropagation();
    const r = e.currentTarget.getBoundingClientRect();
    abrirMenu(r.left, r.bottom + 4, window.itemsAvisosChat(c), c.nombre || "Este chat");
  });
};

// Qué chat está a la vista (para no avisar lo que el usuario ya está viendo): se le dice a BuildDesk cuando cambia.
let chatVisto = null;
let mirandoChat = false;
function revisarChatVisto() {
  mirandoChat = false;
  const ahora = estado.vista === "whatsapp" && $("w-panel")?.querySelector(".chatcab") ? estado.whatsapp.sel || null : null;
  if (ahora === chatVisto) return;
  chatVisto = ahora;
  pedir("chat_abierto", { chat_id: ahora }).catch(() => {});
}
new MutationObserver(() => {
  if (mirandoChat) return;
  mirandoChat = true;
  requestAnimationFrame(revisarChatVisto);
}).observe(document.documentElement, { childList: true, subtree: true });

// ------------------------------------------------------------------ al tocar un aviso

tauri.event.listen("abrir-correo", async ({ payload }) => {
  cerrarCajon();
  estado.correo.sel = payload;
  await ir("correo");
  const x = (estado.correo.lista || []).find((y) => y.id === payload);
  if (x) abrirCorreo(x);
  else aviso("Ese correo no está en la lista que tiene abierta (revise los filtros de arriba).");
});
tauri.event.listen("abrir-avisos", () => {
  cerrarCajon();
  estado.conf = "avisos";
  ir("configuracion");
});

// ------------------------------------------------------------------ la foto de quien escribe un correo

// Una inicial con un color fijo por dirección; la foto la pone fotosCorreo si su ficha de Personas tiene un WhatsApp
// con foto. Nunca se busca afuera (Gravatar ni nada): los correos de sus contactos no salen del PC.
window.avatarCorreo = function avatarCorreo(x) {
  const dir = String(x.remitente || "").trim().toLowerCase();
  const nombre = String(x.remitente_nombre || dir).replace(/^[^\p{L}\p{N}]+/u, "");
  const letra = ([...nombre][0] || "?").toUpperCase();
  let h = 0;
  for (const c of dir) h = (h * 31 + c.codePointAt(0)) >>> 0;
  return `<span class="av av-correo" style="background:${tonos[h % tonos.length]}" aria-hidden="true" data-correo-foto="${esc(dir)}">${esc(letra)}</span>`;
};

const fotosCorreo = { jids: new Map(), leidas: 0 };
async function ponerFotosCorreo() {
  const avs = [...document.querySelectorAll("[data-correo-foto]")];
  if (!avs.length) return;
  // Lo que ya se sabe se vuelve a preguntar cada 5 minutos (puede haber fotos o fichas nuevas).
  if (Date.now() - fotosCorreo.leidas > 300000) {
    fotosCorreo.jids.clear();
    fotosCorreo.leidas = Date.now();
  }
  const faltan = [...new Set(avs.map((a) => a.dataset.correoFoto))].filter((d) => d && !fotosCorreo.jids.has(d));
  if (faltan.length) {
    try {
      const r = await pedir("fotos_remitentes", { correos: faltan });
      for (const d of faltan) fotosCorreo.jids.set(d, r[d] || "");
    } catch {
      return;
    }
  }
  for (const av of avs) {
    const jid = fotosCorreo.jids.get(av.dataset.correoFoto);
    av.removeAttribute("data-correo-foto");
    if (jid && av.isConnected) {
      av.dataset.fotoJid = jid;
      ponerFoto(av); // cada_chat.js
    }
  }
}
let fotosCorreoEnCola = false;
new MutationObserver(() => {
  if (fotosCorreoEnCola) return;
  fotosCorreoEnCola = true;
  requestAnimationFrame(() => {
    fotosCorreoEnCola = false;
    ponerFotosCorreo();
  });
}).observe(document.documentElement, { childList: true, subtree: true });
