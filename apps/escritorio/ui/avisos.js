// Versión 3.7: los avisos de Windows y los archivos de WhatsApp (08-decisiones n.º 448-457). Pedidos del usuario: «que
// BuildDesk avise en caso de mensaje o correo nuevo, y de quién, si tiene foto de perfil que aparezca» y «que haya la
// opción de desactivar la descarga automática de archivos… déjala prendida por defecto… y por chat».
// - Configuración → Avisos: qué chats y qué correos avisan, y «Probar un aviso».
// - Configuración → WhatsApp: «Bajar archivos solos» (el general).
// - En cada chat (botón «Avisos y archivos» y clic derecho): «Avisos ›» y «Archivos ›» del chat (versión 3.8: antes
//   «Vigilar», «Silenciar avisos» y «Bajar archivos solos», sueltos).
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
  ["trabajo", "Solo los de trabajo (así viene)", "Los chats de trabajo y los que tienen «Avisarme de cada mensaje»."],
  ["todos", "Todos los chats", "Cada mensaje nuevo de otra persona, de cualquier chat."],
  ["vigilados", "Solo los de «Avisarme de cada mensaje»", "Los chats con esa opción (menú del chat → Avisos)."],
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
      <p class="small muted">Cada chat se puede cambiar: menú del chat → Avisos → «Avisarme de cada mensaje», «Como en Configuración» o «Silenciar».</p>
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
      <p class="small muted">Prendido: las fotos, audios, videos y documentos de los chats de trabajo se bajan solos al llegar. Apagado: no se baja nada solo, y cada archivo sale con el botón «Bajar» (así no se llena el disco). En cada chat se puede cambiar: menú del chat → Archivos → «Bajar solos siempre», «Solo cuando los pida» o «Como en Configuración». Para liberar espacio: Configuración → Espacio en disco.</p>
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

// Versión 3.8: cada opción con lo que hace (línea gris en el menú).
const modosArchivos = [
  ["siempre", "Bajar solos siempre", "Las fotos, audios y documentos de este chat se bajan al llegar."],
  ["nunca", "Solo cuando los pida", "Cada archivo sale con «Bajar»; así no se llena el disco."],
  ["", "Como en Configuración", "Hace lo de Configuración → WhatsApp → «Bajar archivos solos» (así viene)."],
];

// Versión 3.8: los avisos de un chat en un solo lugar. «Avisarme de cada mensaje» es lo que antes se llamaba
// «Vigilar» (`wa_chats.vigilado`); «Silenciar» es `silenciado`. Nunca los dos a la vez.
const modosAvisos = [
  ["cada", "Avisarme de cada mensaje", "Un aviso de Windows por cada mensaje nuevo de otra persona, aunque el chat no sea de trabajo. También sale en «Hoy» si espera respuesta."],
  ["", "Como en Configuración", "Avisa según Configuración → Avisos (así viene)."],
  ["silencio", "Silenciar", "Este chat nunca sale en los avisos de Windows."],
];
const modoAvisos = (c) => (c.silenciado ? "silencio" : c.vigilado ? "cada" : "");

async function cambiarAvisosChat(c, modo) {
  try {
    await pedir("vigilar_chat", { id: c.id, si: modo === "cada" });
    await pedir("silenciar_chat", { chat_id: c.id, si: modo === "silencio" });
    aviso(modo === "cada" ? "Listo: cada mensaje nuevo de otra persona en este chat le saldrá como aviso de Windows." : modo === "silencio" ? "Silenciado: este chat ya no sale en los avisos de Windows." : "Listo: este chat avisa como dice Configuración → Avisos.");
    await verWhatsapp();
  } catch (e) {
    fallo(e);
  }
}

async function cambiarArchivosChat(c, modo) {
  try {
    await pedir("archivos_de_chat", { chat_id: c.id, modo });
    aviso(modo === "siempre" ? "Listo: los archivos de este chat se bajan solos." : modo === "nunca" ? "Listo: los archivos de este chat se bajan solo si los pide." : "Listo: este chat hace lo de Configuración → WhatsApp.");
    await verWhatsapp();
  } catch (e) {
    fallo(e);
  }
}

// Para el menú del clic derecho (menu.js) y el del botón «Avisos y archivos»: los mismos nombres en los dos.
window.itemsAvisosChat = (c) => [
  { t: "Avisos", sub: () => modosAvisos.map(([m, t, ayuda]) => ({ t, ayuda, marca: modoAvisos(c) === m ? "✓" : "", f: () => cambiarAvisosChat(c, m) })) },
  { t: "Archivos", sub: () => modosArchivos.map(([m, t, ayuda]) => ({ t, ayuda, marca: (c.archivos || "") === m ? "✓" : "", f: () => cambiarArchivosChat(c, m) })) },
];

window.botonAvisosChat = function botonAvisosChat(c) {
  const fila = document.querySelector("#w-panel .chatcab .row");
  if (!fila) return;
  const archivos = modosArchivos.find(([m]) => m === (c.archivos || ""))[1];
  const avisos = modosAvisos.find(([m]) => m === modoAvisos(c))[1];
  fila.insertAdjacentHTML(
    "beforeend",
    `<button class="btn sm ${modoAvisos(c) ? "tonal" : ""}" id="w-avisos" title="Avisos: ${esc(avisos)}. Archivos: ${esc(archivos)}.">${ico("campana")}${pila(["Silenciado ▾", "Cada mensaje ▾", "Avisos y archivos ▾"], c.silenciado ? 0 : c.vigilado ? 1 : 2)}</button>`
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
