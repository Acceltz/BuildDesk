// Versión 3.7: la barra lateral de Claude (08-decisiones n.º 445). Un panel a la derecha en todas las
// secciones que se abre y se cierra con Ctrl+J (o el botón «Claude» de arriba) y recuerda si quedó abierto. Ocupa su
// propio espacio: no tapa botones. Es la conversación del orquestador (el Claude principal), con lo que el usuario
// está mirando (la sección y el correo abierto) en el bloque de cada pregunta. En WhatsApp, con un chat abierto, es
// el panel de Claude de ese chat de siempre (solo lo preguntado desde ese chat, «Para:», «Enviar» con confirmación
// y «Abrir en terminal»: pintarClaude en app.js). En la sección Claude no se muestra: allí la conversación está al
// centro. Versión 3.8 (el usuario: «solo quítalo de configuración, no es su pestaña para aparecer»): tampoco en
// Configuración; allí el botón «Claude» de arriba se oculta y Ctrl+J no hace nada, y la barra sigue como estaba
// (abierta o cerrada) al volver a otra sección.

const barraGuardada = "builddesk.barra-claude";
const barra = { abierta: localStorage.getItem(barraGuardada) !== "0" };
estado.whatsapp.claude = barra.abierta; // el panel del chat (app.js) sigue a la barra

// Las secciones donde la barra no se muestra.
const sinBarra = () => estado.vista === "claude" || estado.vista === "configuracion";

function alternarBarra() {
  if (estado.vista === "configuracion") return;
  barra.abierta = !barra.abierta;
  localStorage.setItem(barraGuardada, barra.abierta ? "1" : "0");
  estado.whatsapp.claude = barra.abierta;
  pintarBarra();
}

// Lo que va en el bloque de la pregunta: dónde está el usuario y qué tiene abierto.
function queMira() {
  return {
    seccion: estado.vista,
    titulo: tituloActual(), // marco.js: «WhatsApp › Listas»
    correo_id: estado.vista === "correo" ? estado.correo.sel || null : null,
  };
}

function pintarBarra() {
  const caja = $("barra-claude");
  if (!caja) return;
  const ver = barra.abierta && !sinBarra();
  document.body.classList.toggle("con-barra", ver);
  $("barra-boton")?.classList.toggle("tonal", barra.abierta);
  if ($("barra-boton")) $("barra-boton").style.display = estado.vista === "configuracion" ? "none" : "";
  $("w-claude-ver")?.classList.toggle("tonal", barra.abierta); // el botón «Claude» del chat abierto
  if (!ver) {
    caja.innerHTML = "";
    return;
  }
  // En WhatsApp con un chat abierto: el panel de ese chat (app.js).
  const chat = estado.vista === "whatsapp" && estado.whatsapp.chatAbierto;
  if (chat && estado.whatsapp.sel === chat.id) {
    if (!$("w-claude")) caja.innerHTML = '<aside id="w-claude" class="claude-panel"></aside>';
    pintarClaude(chat);
    return;
  }
  pintarBarraOrquestador(caja);
}

async function pintarBarraOrquestador(caja) {
  // Se pregunta una vez (cambiarlo reabre BuildDesk); si falla, se vuelve a preguntar la próxima vez.
  if (barra.lee === undefined) barra.lee = await pedir("config").then((c) => c.claude.leer).catch(() => undefined);
  if (!barra.lee) {
    caja.innerHTML = `<div class="claude-panel" style="display:flex"><div class="cl-cab">${ico("claude")}<b>Claude</b><span class="grow"></span><button class="btn sm fantasma" id="bc-cerrar" title="Cerrar (Ctrl+J)">×</button></div>
      <div class="cl-cuerpo">${vacio("claude", "Claude todavía no puede leer", "Para conversar con Claude sobre lo de trabajo, préndalo en Configuración → Claude.")}<div class="row" style="justify-content:center"><button class="btn primary" id="bc-conf">Ir a Configuración</button></div></div></div>`;
    $("bc-cerrar").addEventListener("click", alternarBarra);
    $("bc-conf").addEventListener("click", () => ((estado.conf = "claude"), ir("configuracion")));
    return;
  }
  const f = fija(); // claude.js: la misma conversación que la sección Claude
  const charla = (f.charlas.principal ||= { mensajes: [], pensando: false });
  if (!charla.cargadaBarra && !charla.pensando) {
    charla.cargadaBarra = true;
    try {
      charla.mensajes = await pedir("claude_mensajes", { ambito: "principal" });
    } catch (e) {
      charla.mensajes = [{ rol: "error", texto: String(e) }];
    }
  }
  if (!barra.abierta || sinBarra() || (estado.vista === "whatsapp" && estado.whatsapp.chatAbierto)) return;
  const mira = queMira();
  const escribia = document.activeElement?.id === "bc-texto";
  caja.innerHTML = `<div class="claude-panel" style="display:flex">
    <div class="cl-cab">${ico("claude")}<b>Orquestador</b><span class="grow"></span>
      <button class="btn sm fantasma" id="bc-ir" title="Ver todas las conversaciones y los agentes">Ver todo</button>
      <button class="btn sm fantasma" id="bc-cerrar" title="Cerrar (Ctrl+J)">×</button></div>
    <div class="cl-leyendo small">Mirando: <b>${esc(mira.titulo || mira.seccion)}</b>${mira.correo_id ? " · el correo abierto" : ""}</div>
    <div class="cl-cuerpo" id="bc-conv">
      ${charla.mensajes.length ? "" : '<div class="cl-intro small muted">Pídale a Claude lo que necesite de esta sección o de cualquier persona o proyecto. Si algo no está claro, le pregunta; si hace falta, despliega un agente. <b>No envía nada</b>.</div>'}
      ${charla.mensajes.slice(-40).map(burbuja).join("")}
      ${charla.pensando ? `<div class="cl-msg pensando"><span class="carga-puntos"><i></i><i></i><i></i></span> <span class="cl-paso">${esc(charla.paso || "Claude está leyendo…")}</span></div>` : ""}
      ${colaHtml(charla)}
      <div id="bc-acciones"></div>
    </div>
    <div class="cl-escribir">
      <textarea id="bc-texto" rows="2" placeholder="${charla.pensando ? "Escriba otra: queda en cola" : "Pregúntele a Claude (Enter envía)"}">${esc(charla.escrito || "")}</textarea>
      <button class="btn primary" id="bc-enviar" title="${charla.pensando ? "Poner en cola" : "Preguntar"}">${ico("enviar")}</button>
    </div></div>`;
  engancharCola(caja, charla, pintarBarra);
  pintarAcciones($("bc-acciones"), preguntarDesdeBarra);
  const conv = $("bc-conv");
  conv.scrollTop = conv.scrollHeight;
  $("bc-cerrar").addEventListener("click", alternarBarra);
  $("bc-ir").addEventListener("click", () => ((fija().sel = "principal"), ir("claude")));
  const texto = $("bc-texto");
  texto.addEventListener("input", () => (charla.escrito = texto.value));
  volverACaja(texto, escribia);
  const enviar = () => preguntarDesdeBarra(texto.value);
  $("bc-enviar").addEventListener("click", enviar);
  texto.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter" && !ev.shiftKey) {
      ev.preventDefault();
      enviar();
    }
  });
}

// Versión 3.8: la misma cola que la sección Claude (preguntas.js); cada pregunta lleva lo que se miraba al escribirla.
function preguntarDesdeBarra(texto) {
  const charla = fija().charlas.principal;
  const pantalla = queMira();
  if (!aLaCola(charla, texto, (t, ultima) => preguntarFijaUna("principal", charla, t, ultima, pantalla))) return;
  charla.escrito = "";
  pintarBarra();
  $("bc-texto")?.focus({ preventScroll: true });
}

// Lo que va haciendo Claude, también en la barra.
tauri.event.listen("claude-paso", ({ payload }) => {
  if (payload.chat_id !== "principal") return;
  const b = document.querySelector("#barra-claude .cl-paso");
  if (b) b.textContent = payload.texto;
});

$("barra-boton").addEventListener("click", alternarBarra);
window.alternarBarra = alternarBarra;
window.pintarBarra = pintarBarra;
