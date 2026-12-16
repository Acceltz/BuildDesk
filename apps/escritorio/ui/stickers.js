// WhatsApp, paso 4.6e (segunda parte): mandar stickers y GIF, editar y borrar «para todos» lo propio, reaccionar,
// y los stickers que el usuario le deja a Claude en una regla. Usa lo de app.js (pedir, esc, cajon, aviso, fallo,
// estado, conConfirmacion). Todo lo que sale pasa por tablero::envio: con el envío apagado, nada sale y el aviso dice
// lo mismo que «Enviar». Lo que llega de otros va siempre escapado.
// Pedido del usuario: «hay stickers que son gif y con sonido»: los animados se ven animados, los GIF en bucle y sin
// sonido hasta que se tocan.
"use strict";

document.head.insertAdjacentHTML(
  "beforeend",
  `<style>
  .globo{position:relative}
  .st-acc{position:absolute;bottom:calc(100% - 6px);right:6px;z-index:2;white-space:nowrap;display:none;gap:2px;background:var(--card);border:1px solid var(--line);border-radius:12px;padding:1px 4px;box-shadow:0 1px 3px rgba(0,0,0,.12)}
  .globo:hover .st-acc,.globo:focus-within .st-acc{display:flex}
  .st-acc button{border:0;background:none;padding:2px 5px;font:inherit;font-size:12px;color:var(--muted);cursor:pointer;border-radius:8px}
  .st-acc button:hover{background:var(--line);color:var(--text)}
  .st-acc button.seguro{color:var(--p1);font-weight:600}
  .st-emojis{display:flex;gap:4px;flex-wrap:wrap;margin-top:4px}
  .st-emojis button{border:1px solid var(--line);background:var(--card);border-radius:10px;padding:2px 8px;font-size:16px;cursor:pointer}
  video.st-gif{display:block;max-width:240px;max-height:240px;border-radius:8px;cursor:pointer}
  .st-gif-cab{font-size:10.5px;color:var(--faint);margin-top:2px}
  .st-grilla{display:grid;grid-template-columns:repeat(auto-fill,minmax(96px,1fr));gap:8px;margin:8px 0 14px}
  .st-grilla button{position:relative;border:1px solid var(--line);background:var(--card);border-radius:10px;padding:6px;height:104px;cursor:pointer;display:flex;align-items:center;justify-content:center}
  .st-grilla button:hover{border-color:var(--accent)}
  .st-grilla img,.st-grilla video{max-width:88px;max-height:88px}
  .st-marca{position:absolute;left:4px;bottom:3px;font-size:10px;background:var(--line);border-radius:6px;padding:0 4px;color:var(--muted)}
  .st-permitidos{display:flex;flex-wrap:wrap;gap:8px;margin:6px 0 10px}
  .st-permitido{display:flex;flex-direction:column;align-items:center;gap:2px;border:1px solid var(--line);border-radius:10px;padding:4px 6px;font-size:12px}
  .st-permitido img{width:56px;height:56px}
</style>`
);

const ST_EMOJIS = ["👍", "❤️", "😂", "😮", "🙏", "✅"];
const ST_MIN_EDITAR = 15;
const ST_DIAS_BORRAR = 2;
const ST_desdeEscogido = () => ($("w-desde") ? $("w-desde").value || null : null);
const ST_avisoEnviado = "Enviado. Aparece en el chat en unos segundos.";

// Fotos y videos de la carpeta de datos, por su ruta relativa (como cargarImagenes de app.js).
async function cargarMedios(el) {
  await cargarImagenes(el);
  // Todos a la vez (versión 3.1, como las fotos).
  await Promise.all(
    [...el.querySelectorAll("video[data-relativa]")].map(async (v) => {
      try {
        v.src = tauri.core.convertFileSrc(await pedir("ruta", { relativa: v.dataset.relativa }));
      } catch {
        v.replaceWith(Object.assign(document.createElement("div"), { className: "small faint", textContent: "(el GIF no está en la carpeta)" }));
      }
    })
  );
}

// Un GIF de WhatsApp: en movimiento, en bucle y sin sonido; al tocarlo suena (si tiene) y al tocar otra vez se calla.
function videoGif(relativa) {
  return `<video class="st-gif" data-relativa="${esc(relativa)}" autoplay loop muted playsinline title="GIF: toque para oír el sonido (si tiene)"></video>`;
}

function activarGif(v) {
  v.muted = true;
  v.addEventListener("click", (ev) => {
    ev.stopPropagation();
    v.muted = !v.muted;
    if (v.paused) v.play().catch(() => {});
    v.title = v.muted ? "GIF: toque para oír el sonido (si tiene)" : "Toque para quitar el sonido";
  });
}

const ST_dentroDe = (fecha, ms) => Date.now() - new Date(fecha).getTime() <= ms;

// Lo que se puede hacer con cada globo (solo con el motor propio, como «Enviar»).
async function activarStickers(conv, chat, mensajes) {
  // Los «GIF» del chat se ven en movimiento en vez del botón del archivo.
  try {
    const gifs = await pedir("gifs_chat", { chat_id: chat.id });
    for (const id of gifs) {
      const g = conv.querySelector(`.globo[data-m="${CSS.escape(id)}"]`);
      const att = g?.querySelector("button.att[data-relativa]");
      if (!att) continue;
      att.insertAdjacentHTML("afterend", `${videoGif(att.dataset.relativa)}<div class="st-gif-cab">GIF</div>`);
      const v = att.nextElementSibling;
      att.remove();
      activarGif(v);
      await cargarMedios(g);
    }
  } catch {
    // sin GIF a la vista: se queda el botón del archivo
  }
  if (!estado.whatsapp.motor) return;
  const porId = new Map(mensajes.map((m) => [m.id, m]));
  conv.querySelectorAll(".globo[data-m]").forEach((g) => {
    const m = porId.get(g.dataset.m);
    if (!m || m.eliminado || m.origen === "exportacion") return;
    const editable = m.mio && m.tipo === "texto" && ST_dentroDe(m.fecha, ST_MIN_EDITAR * 60000);
    const borrable = m.mio && ST_dentroDe(m.fecha, ST_DIAS_BORRAR * 86400000);
    g.insertAdjacentHTML(
      "afterbegin",
      `<div class="st-acc">
        <button data-acc="reaccionar" title="Reaccionar con un emoji">😊</button>
        ${editable ? `<button data-acc="editar" title="WhatsApp deja editar hasta ${ST_MIN_EDITAR} minutos después de mandarlo">Editar</button>` : ""}
        ${borrable ? `<button data-acc="borrar" title="Lo borra para todos en WhatsApp (hasta ${ST_DIAS_BORRAR} días después). En el Tablero se conserva marcado.">Borrar para todos</button>` : ""}
      </div>`
    );
    const acc = g.firstElementChild;
    acc.querySelector('[data-acc="reaccionar"]').addEventListener("click", () => st_reaccionar(g, m));
    acc.querySelector('[data-acc="editar"]')?.addEventListener("click", () => st_editar(m));
    const b = acc.querySelector('[data-acc="borrar"]');
    if (b)
      conConfirmacion(b, "Sí, borrarlo para todos", async () => {
        try {
          await pedir("borrar_mensaje", { mensaje_id: m.id });
          aviso("Borrado para todos. En el Tablero queda marcado, con lo que decía.");
        } catch (e) {
          fallo(e);
        } finally {
          b.classList.remove("seguro");
          b.textContent = "Borrar para todos";
        }
      });
  });
}

function st_reaccionar(g, m) {
  g.querySelector(".st-emojis")?.remove();
  g.insertAdjacentHTML(
    "beforeend",
    `<div class="st-emojis">${ST_EMOJIS.map((e) => `<button data-e="${e}">${e}</button>`).join("")}<button data-e="" title="Quitar mi reacción" style="font-size:12px">Quitar</button></div>`
  );
  g.querySelectorAll(".st-emojis button").forEach((b) =>
    b.addEventListener("click", async () => {
      g.querySelector(".st-emojis")?.remove();
      try {
        await pedir("reaccionar_mensaje", { mensaje_id: m.id, emoji: b.dataset.e, desde: ST_desdeEscogido() });
        aviso(b.dataset.e ? "Reacción enviada." : "Reacción quitada.");
      } catch (e) {
        fallo(e);
      }
    })
  );
}

function st_editar(m) {
  cajon(
    "Editar mensaje",
    `<p class="small muted">WhatsApp deja cambiar un mensaje propio hasta ${ST_MIN_EDITAR} minutos después de mandarlo. Quien lo recibió verá el texto nuevo con «Editado».</p>
     <textarea id="st-texto" rows="5" style="width:100%;padding:8px 10px">${esc(m.texto)}</textarea>
     <div class="row mt"><span class="grow"></span><button class="btn primary" id="st-guardar">Cambiar el mensaje</button></div>`
  );
  $("st-texto").focus();
  $("st-guardar").addEventListener("click", async () => {
    try {
      await pedir("editar_mensaje", { mensaje_id: m.id, texto: $("st-texto").value });
      cerrarCajon();
      aviso("Mensaje editado.");
    } catch (e) {
      fallo(e);
    }
  });
}

// El botón «Sticker» junto a la caja de escribir (o junto al aviso del envío apagado).
function botonSticker(c) {
  if (!estado.whatsapp.motor) return;
  const caja = document.querySelector("#w-panel .escribir");
  if (!caja) return;
  caja.insertAdjacentHTML("afterbegin", `<button class="btn" id="w-sticker" title="Mandar un sticker o un GIF">😊 Sticker</button>`);
  $("w-sticker").addEventListener("click", () => abrirStickers(c));
}

function st_grilla(lista, soloStickers) {
  const vistos = lista.filter((r) => !soloStickers || r.clase === "sticker");
  if (!vistos.length) return `<p class="small faint">Todavía no ha llegado ninguno${soloStickers ? "" : " (ni sticker ni GIF)"} a los chats.</p>`;
  return `<div class="st-grilla">${vistos
    .map(
      (r) => `<button data-huella="${esc(r.huella)}" title="${r.clase === "gif" ? "GIF (con su sonido, si tiene)" : r.animado ? "Sticker animado" : "Sticker"}">
        ${r.clase === "gif" ? `<video data-relativa="${esc(r.ruta)}" autoplay loop muted playsinline></video><span class="st-marca">GIF</span>` : `<img alt="sticker" data-relativa="${esc(r.ruta)}">${r.animado ? `<span class="st-marca">animado</span>` : ""}`}
      </button>`
    )
    .join("")}</div>`;
}

async function abrirStickers(c) {
  let lista = [];
  try {
    lista = await pedir("stickers_recientes");
  } catch (e) {
    return fallo(e);
  }
  cajon(
    "Stickers y GIF",
    `${estado.whatsapp.envio ? "" : `<div class="nota mb">El envío está apagado: puede mirarlos, pero nada sale hasta que lo prenda en Configuración → Envío.</div>`}
     <div class="cl-sub">Recientes</div>
     <p class="small muted">Los que ya llegaron a sus chats. Salen tal cual: los animados, animados; los GIF, con su sonido si tienen.</p>
     ${st_grilla(lista, false)}
     <div class="cl-sub">Uno suyo</div>
     <p class="small muted">Una foto pasa a sticker; un .gif, a sticker animado. Un video se manda como GIF.</p>
     <div id="st-propio"><button class="btn" id="st-elegir">Escoger una foto, un GIF o un video…</button></div>`,
    true
  );
  await cargarMedios($("cajon-cuerpo"));
  $("cajon-cuerpo").querySelectorAll(".st-grilla button").forEach((b) =>
    b.addEventListener("click", async () => {
      try {
        await pedir("enviar_reciente", { chat_id: c.id, huella: b.dataset.huella, desde: ST_desdeEscogido() });
        cerrarCajon();
        aviso(ST_avisoEnviado);
      } catch (e) {
        fallo(e);
      }
    })
  );
  $("st-elegir").addEventListener("click", () => st_propio(c));
}

async function st_propio(c) {
  let ruta;
  try {
    ruta = await pedir("elegir_propio");
    if (!ruta) return;
    const p = await pedir("revisar_propio", { ruta });
    const mandar = async (como) => {
      try {
        await pedir("enviar_propio", { chat_id: c.id, ruta, como, desde: ST_desdeEscogido() });
        cerrarCajon();
        aviso(ST_avisoEnviado);
      } catch (e) {
        fallo(e);
      }
    };
    if (p.clase !== "video") return mandar("sticker");
    $("st-propio").innerHTML = `<div class="nota mb">Un video no se puede volver sticker dentro del Tablero.${p.sonido ? " Además, los stickers de WhatsApp <b>no llevan sonido</b>." : ""} Puede mandarlo como GIF: se ve en bucle${p.sonido ? ", con su sonido" : ""}.</div>
      <button class="btn primary" id="st-gif">Mandarlo como GIF</button> <button class="btn" id="st-otro">Escoger otro</button>`;
    $("st-gif").addEventListener("click", () => mandar("gif"));
    $("st-otro").addEventListener("click", () => st_propio(c));
  } catch (e) {
    fallo(e);
  }
}

// En la regla de Claude: los stickers que puede mandar en este chat (los escoge el usuario de «recientes»).
async function stickersRegla(ul, c) {
  if (!ul) return;
  let lista = [];
  try {
    lista = await pedir("stickers_regla", { chat_id: c.id });
  } catch (e) {
    return fallo(e);
  }
  ul.insertAdjacentHTML(
    "afterend",
    `<div id="st-regla"><div class="cl-sub">Stickers que Claude puede mandar aquí</div>
      <p class="small muted">Solo estos, y los escoge por el nombre que usted les ponga. Claude también puede corregir un mensaje que él mismo mandó por esta regla (hasta ${ST_MIN_EDITAR} minutos); nunca lo que usted escribió.</p>
      <div class="st-permitidos">${lista.length ? lista.map((s) => `<div class="st-permitido">${s.ruta ? `<img alt="${esc(s.nombre)}" data-relativa="${esc(s.ruta)}">` : ""}<b>${esc(s.nombre)}</b><button class="btn sm" data-quitar="${esc(s.nombre)}">Quitar</button></div>`).join("") : `<span class="small faint">Ninguno.</span>`}</div>
      <button class="btn sm" id="st-permitir">Agregar uno de los recientes</button></div>`
  );
  const caja = $("st-regla");
  await cargarImagenes(caja);
  caja.querySelectorAll("[data-quitar]").forEach((b) =>
    b.addEventListener("click", async () => {
      try {
        await pedir("quitar_sticker", { chat_id: c.id, nombre: b.dataset.quitar });
        pintarClaude(c);
      } catch (e) {
        fallo(e);
      }
    })
  );
  $("st-permitir").addEventListener("click", () => st_permitir(c));
}

async function st_permitir(c) {
  let lista = [];
  try {
    lista = await pedir("stickers_recientes");
  } catch (e) {
    return fallo(e);
  }
  cajon(
    "Sticker para Claude",
    `<p class="small muted">Toque el sticker y póngale un nombre corto que diga cuándo usarlo («gracias», «listo», «buen día»).</p>
     ${st_grilla(lista, true)}
     <div class="row mt"><input id="st-nombre" placeholder="Nombre" maxlength="40" style="flex:1;padding:6px 8px"><button class="btn primary" id="st-dejar" disabled>Dejarlo</button></div>`
  );
  await cargarMedios($("cajon-cuerpo"));
  let huella = null;
  $("cajon-cuerpo").querySelectorAll(".st-grilla button").forEach((b) =>
    b.addEventListener("click", () => {
      $("cajon-cuerpo").querySelectorAll(".st-grilla button").forEach((x) => (x.style.borderColor = ""));
      b.style.borderColor = "var(--accent)";
      huella = b.dataset.huella;
      $("st-dejar").disabled = false;
      $("st-nombre").focus();
    })
  );
  $("st-dejar").addEventListener("click", async () => {
    try {
      await pedir("permitir_sticker", { chat_id: c.id, huella, nombre: $("st-nombre").value });
      cerrarCajon();
      aviso("Listo: Claude puede mandar ese sticker en este chat.");
      pintarClaude(c);
    } catch (e) {
      fallo(e);
    }
  });
}

window.activarStickers = activarStickers;
window.botonSticker = botonSticker;
window.stickersRegla = stickersRegla;
