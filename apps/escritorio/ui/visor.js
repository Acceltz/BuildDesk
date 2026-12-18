// Visor (paso 4.5e): los adjuntos del correo y los archivos de WhatsApp se ven sin salir de BuildDesk, solo para ver.
// PDF con el visor de PDF que trae WebView2 (Edge: zoom, páginas, buscar, imprimir); fotos con zoom, girar,
// pantalla completa y anterior/siguiente del mismo chat o correo; videos y audios con su reproductor; .txt y .csv tal
// cual; Word, Excel, PowerPoint, .zip, .eml y fotos HEIC con el visor de documentos (documentos.js). Lo demás con
// «Abrir con Windows», que también está para todos.
// Paso 4.5f: los audios de WhatsApp se oyen en el chat, con su texto debajo.
// Usa lo de app.js (tauri, pedir, esc, abrir).
"use strict";

// Todo clic en un archivo guardado ([data-relativa]) abre el visor en vez de Windows, también el correo original
// (.eml), que se ve dentro con el visor de documentos. Se toma antes que los botones de app.js (fase de captura).
window.addEventListener(
  "click",
  (ev) => {
    const el = ev.target.closest?.("[data-relativa]");
    if (!el || el.closest(".visor")) return;
    ev.stopPropagation();
    ev.preventDefault();
    const caja = el.closest("#w-conv, .lector-cuerpo, #cajon-cuerpo") || document;
    const fotos = el.tagName === "IMG" && !el.classList.contains("sticker") ? [...caja.querySelectorAll("img[data-relativa]:not(.sticker)")] : [el];
    verArchivo(
      fotos.map((x) => x.dataset.relativa),
      Math.max(0, fotos.indexOf(el))
    );
  },
  true
);

// Configuración → Visor y audios: «Abrir los PDF con otro programa de Windows» (apagado, así viene: dentro del
// BuildDesk). Guardar la configuración reabre la app, así que basta leerlo una vez.
let pdfAfuera = null;
async function pdfConWindows() {
  if (pdfAfuera === null) pdfAfuera = !!(await pedir("config").catch(() => null))?.visor?.pdf_con_windows;
  return pdfAfuera;
}

// Abre un archivo: un PDF con Windows si así se escogió; lo demás (y los PDF por defecto), en el visor.
async function verArchivo(lista, i) {
  if (claseArchivo(lista[i]) === "pdf" && (await pdfConWindows())) return abrir({ relativa: lista[i] });
  verArchivos(lista, i);
}

const extension = (n) => ((n || "").match(/\.([a-z0-9]+)$/i) || [])[1]?.toLowerCase() || "";
function claseArchivo(nombre) {
  const x = extension(nombre);
  if (/^(jpe?g|png|gif|webp|bmp)$/.test(x)) return "imagen";
  if (x === "pdf") return "pdf";
  if (/^(mp4|m4v|webm|mov|3gp)$/.test(x)) return "video";
  if (/^(ogg|oga|opus|mp3|m4a|aac|wav|weba)$/.test(x)) return "audio";
  if (/^(txt|csv|log)$/.test(x)) return "texto";
  return "otro";
}
// El nombre del archivo, sin el prefijo con que se guardan los de WhatsApp («1a2b3c4d_»). Solo a los de WhatsApp: una
// foto de cámara del correo («20261215_143022.jpg») queda con su fecha.
const nombreArchivo = (relativa) => {
  const n = relativa.split(/[\\/]/).pop();
  return /^whatsapp[\\/]/i.test(relativa) ? n.replace(/^[0-9a-f]{8}_/, "") : n;
};

const visor = { lista: [], i: 0, zoom: null, giro: 0, turno: 0, el: null };

function verArchivos(lista, i) {
  if (!visor.el) {
    const el = document.createElement("div");
    el.className = "visor";
    el.tabIndex = -1;
    el.setAttribute("role", "dialog");
    el.setAttribute("aria-label", "Ver archivo");
    el.innerHTML = `<div class="visor-cab">
        <button class="btn sm" data-v="anterior" title="Anterior (flecha izquierda)">‹ Anterior</button>
        <button class="btn sm" data-v="siguiente" title="Siguiente (flecha derecha)">Siguiente ›</button>
        <span class="pos" id="v-pos"></span>
        <span class="nombre" id="v-nombre"></span>
        <span class="row" id="v-foto" style="gap:6px">
          <button class="btn sm" data-v="menos" title="Alejar (-)">−</button>
          <button class="btn sm" data-v="mas" title="Acercar (+)">+</button>
          <button class="btn sm" data-v="ajustar" title="Que quepa en la pantalla (0)">Ajustar</button>
          <button class="btn sm" data-v="girar" title="Girar a la derecha (G)">Girar</button>
        </span>
        <button class="btn sm" data-v="completa" title="Pantalla completa (F)">Pantalla completa</button>
        <button class="btn sm" data-v="windows" title="Abrir con el programa de Windows">Abrir con Windows</button>
        <button class="btn sm primary" data-v="cerrar">Cerrar <kbd>Esc</kbd></button>
      </div>
      <div class="visor-cuerpo" id="v-cuerpo"></div>`;
    el.addEventListener("click", (ev) => {
      const b = ev.target.closest("[data-v]");
      if (b) accion(b.dataset.v);
    });
    // Las teclas no pasan a los atajos de la app mientras el visor está abierto.
    el.addEventListener("keydown", (ev) => {
      ev.stopPropagation();
      const enMedio = ["VIDEO", "AUDIO"].includes(ev.target.tagName);
      const tecla = { Escape: "cerrar", "+": "mas", "=": "mas", "-": "menos", 0: "ajustar", g: "girar", f: "completa" }[ev.key] || (!enMedio && { ArrowLeft: "anterior", ArrowRight: "siguiente" }[ev.key]);
      if (!tecla || (tecla === "cerrar" && document.fullscreenElement)) return;
      ev.preventDefault();
      accion(tecla);
    });
    el.addEventListener(
      "wheel",
      (ev) => {
        if (!ev.target.closest(".visor-marco")) return;
        ev.preventDefault();
        accion(ev.deltaY < 0 ? "mas" : "menos");
      },
      { passive: false }
    );
    window.addEventListener("resize", () => visor.el?.isConnected && pintarFoto());
    visor.el = el;
  }
  Object.assign(visor, { lista, i });
  if (!visor.el.isConnected) document.body.appendChild(visor.el);
  visor.el.focus();
  mostrar();
}

function accion(que) {
  const img = visor.el.querySelector(".visor-marco img");
  if (que === "cerrar") return cerrarVisor();
  if (que === "windows") return abrir({ relativa: visor.lista[visor.i] });
  if (que === "completa") return document.fullscreenElement ? document.exitFullscreen() : visor.el.requestFullscreen().catch(() => {});
  if (que === "anterior" || que === "siguiente") {
    const n = visor.lista.length;
    if (n < 2) return;
    visor.i = (visor.i + (que === "siguiente" ? 1 : n - 1)) % n;
    return mostrar();
  }
  if (!img) return;
  const actual = visor.zoom ?? ajuste(img);
  if (que === "mas") visor.zoom = Math.min(actual * 1.25, 8);
  if (que === "menos") visor.zoom = Math.max(actual / 1.25, 0.05);
  if (que === "ajustar") visor.zoom = null;
  if (que === "girar") visor.giro = (visor.giro + 90) % 360;
  pintarFoto();
}

function cerrarVisor() {
  if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
  $("v-cuerpo").replaceChildren(); // corta el video o el audio que esté sonando
  visor.el.remove();
  visor.turno++;
}

// El tamaño de la foto para que quepa entera (girada o no), sin agrandarla.
function ajuste(img) {
  const cuerpo = $("v-cuerpo");
  const lado = visor.giro % 180 !== 0;
  const [w, h] = lado ? [img.naturalHeight, img.naturalWidth] : [img.naturalWidth, img.naturalHeight];
  return Math.min(1, (cuerpo.clientWidth - 24) / w, (cuerpo.clientHeight - 24) / h);
}

function pintarFoto() {
  const img = visor.el?.querySelector(".visor-marco img");
  if (!img || !img.naturalWidth) return;
  const s = visor.zoom ?? ajuste(img);
  const [w, h] = [img.naturalWidth * s, img.naturalHeight * s];
  const lado = visor.giro % 180 !== 0;
  Object.assign(img.style, { width: `${w}px`, height: `${h}px`, transform: `translate(-50%,-50%) rotate(${visor.giro}deg)` });
  Object.assign(img.parentElement.style, { width: `${lado ? h : w}px`, height: `${lado ? w : h}px` });
}

function avisoVisor(texto, conBoton) {
  const d = document.createElement("div");
  d.className = "visor-aviso";
  d.innerHTML = `<p>${esc(texto)}</p>${conBoton ? `<button class="btn primary" data-v="windows">Abrir con Windows</button>` : ""}`;
  return d;
}

async function mostrar() {
  const turno = ++visor.turno;
  const relativa = visor.lista[visor.i];
  const nombre = nombreArchivo(relativa);
  const clase = claseArchivo(nombre);
  Object.assign(visor, { zoom: null, giro: 0 });
  $("v-nombre").textContent = nombre;
  $("v-nombre").title = nombre;
  $("v-pos").textContent = visor.lista.length > 1 ? `${visor.i + 1} de ${visor.lista.length}` : "";
  visor.el.querySelectorAll('[data-v="anterior"],[data-v="siguiente"]').forEach((b) => (b.hidden = visor.lista.length < 2));
  $("v-foto").hidden = clase !== "imagen";
  const cuerpo = $("v-cuerpo");
  cuerpo.replaceChildren(avisoVisor("Abriendo…"));
  let src;
  try {
    src = tauri.core.convertFileSrc(await pedir("ruta", { relativa }));
  } catch {
    if (turno === visor.turno) cuerpo.replaceChildren(avisoVisor("Este archivo ya no está en la carpeta de datos."));
    return;
  }
  if (turno !== visor.turno) return; // ya se pasó a otro archivo
  // Un aviso de error solo si sigue siendo el archivo que se está viendo (al pasar rápido entre fotos).
  const fallo = (texto) => () => turno === visor.turno && cuerpo.replaceChildren(avisoVisor(texto, true));
  let el;
  if (clase === "imagen") {
    el = document.createElement("div");
    el.className = "visor-marco";
    const img = document.createElement("img");
    img.alt = nombre;
    img.addEventListener("load", pintarFoto);
    img.addEventListener("error", fallo("Esta imagen no se puede mostrar aquí."));
    img.src = src;
    el.appendChild(img);
  } else if (clase === "pdf") {
    // Solo si de verdad es un PDF: uno que por dentro es una página web correría su JavaScript en el visor.
    if (await pedir("es_pdf", { relativa }).catch(() => false)) {
      // El visor de PDF de Edge, dentro de la app (sus herramientas de dibujar no guardan nada en el archivo).
      el = document.createElement("iframe");
      el.title = nombre;
      el.src = src;
    } else {
      el = avisoVisor("Este archivo no es un PDF de verdad (por dentro es otra cosa). Ábralo con Windows solo si confía en quien lo mandó.", true);
    }
  } else if (clase === "video" || clase === "audio") {
    el = document.createElement(clase);
    el.controls = true;
    el.autoplay = true;
    el.addEventListener("error", fallo(`Este ${clase} no se puede reproducir aquí.`));
    el.src = src;
  } else if (clase === "texto") {
    try {
      const t = await pedir("texto_archivo", { relativa });
      el = document.createElement("pre");
      el.textContent = t.recortado ? `${t.texto}\n\n[… el archivo sigue: ábralo con Windows para verlo completo]` : t.texto;
    } catch (e) {
      el = avisoVisor(String(e), true);
    }
  } else if (window.visorDocumentos?.sabe(extension(nombre))) {
    // Word, Excel, PowerPoint, .zip, .eml, fotos HEIC… (documentos.js), de WhatsApp y del correo.
    el = await window.visorDocumentos.mostrar(relativa, nombre);
  } else {
    el = avisoVisor(`Los archivos .${extension(nombre) || "sin extensión"} no se pueden ver dentro de BuildDesk.`, true);
  }
  if (turno === visor.turno) cuerpo.replaceChildren(el);
}

// ---------------------------------------------------------------- audios de WhatsApp (paso 4.5f)

// El audio de un mensaje: se oye ahí mismo y, debajo, lo que dice (pasado a texto en este PC).
function audioDeChat(m, chat) {
  const debajo =
    m.transcripcion_estado === "hecha"
      ? m.transcripcion
        ? `<div class="transcripcion" title="Pasado a texto en este PC (Whisper); puede tener errores">${esc(m.transcripcion)}</div>`
        : `<div class="transcripcion faint">(no se entiende lo que dice)</div>`
      : m.transcripcion_estado === "fallo"
        ? `<div class="transcripcion faint">No se pudo pasar a texto.</div>`
        : // La misma regla de la fila de Whisper (claude_chats): de trabajo y sin la etiqueta Personal.
          chat.marca === "trabajo" && !nombresEtiquetas(chat.etiquetas).some(esPersonal)
          ? `<div class="transcripcion faint">Pendiente de pasar a texto.</div>`
          : "";
  return `<audio controls preload="metadata" data-sonido="${esc(m.ruta)}" title="${esc(m.adjunto)}"></audio>${debajo}`;
}

// Todos a la vez (versión 3.1, como las fotos).
async function cargarSonidos(el) {
  await Promise.all(
    [...el.querySelectorAll("audio[data-sonido]")].map(async (a) => {
      try {
        a.src = tauri.core.convertFileSrc(await pedir("ruta", { relativa: a.dataset.sonido }));
        a.addEventListener("error", () => {
          const b = Object.assign(document.createElement("button"), { className: "att", textContent: `🎤 ${a.title} (abrir con Windows)` });
          b.dataset.relativa = a.dataset.sonido;
          a.replaceWith(b);
        });
      } catch {
        a.replaceWith(Object.assign(document.createElement("div"), { className: "small faint", textContent: `${a.title} (no está en la carpeta)` }));
      }
    })
  );
}

// 0.4.3 instalador: el modelo de voz (574 MB) se baja solo la primera vez; aquí se ve cómo va.
function modeloDeVoz(m = {}) {
  if (m.estado === "bajando") return `<div class="info mb"><span class="pill AZUL">Bajando ${m.porcentaje} %</span> Modelo de voz: bajándolo por detrás (574 MB, una sola vez). Puede seguir usando BuildDesk; los audios esperan y se pasan a texto solos cuando termine.</div>`;
  if (m.estado === "esperando") return `<div class="nota mb">Modelo de voz: lleva ${m.porcentaje} % y se detuvo (${esc(m.detalle)}). Se vuelve a intentar solo, sin perder lo ya bajado; los audios esperan.</div>`;
  if (m.estado === "no_baja") return `<div class="nota mb">Falta el modelo de voz (${esc(m.detalle)}), así que los audios no se pasan a texto.</div>`;
  return `<div class="info mb">Modelo de voz: todavía no está. Se baja solo, por detrás, un minuto después de abrir BuildDesk; los audios esperan su texto.</div>`;
}

// Sistema › Audios a texto.
async function confAudios() {
  const [a, c] = await Promise.all([pedir("audios_a_texto"), pedir("config")]);
  const fuera = !!c.visor?.pdf_con_windows;
  $("conf").innerHTML = `
    <div class="card mb" style="max-width:760px">
      <h2>Ver archivos</h2>
      <p class="small muted">Las fotos, los PDF, los videos, los audios y los documentos de los correos y de WhatsApp se ven dentro de BuildDesk, sin abrir otro programa. Arriba en el visor siempre está «Abrir con Windows».</p>
      <label class="row"><input type="checkbox" id="vi-pdf" ${fuera ? "checked" : ""}> Abrir los PDF con otro programa de Windows</label>
      <p class="small faint">Así viene: apagado (los PDF se ven dentro). Al cambiarlo, BuildDesk se reabre.</p>
    </div>
    <div class="card" style="max-width:760px">
      <h2>Audios a texto</h2>
      <p class="small muted">Los audios de los chats de <b>trabajo</b> se pasan a texto solos, en este PC (nada sale a internet), uno a la vez y con poca prioridad para no frenar el PC. El texto queda debajo de cada audio, entra al buscador y Claude lo puede leer. Los chats personales y los sin decidir no se pasan.</p>
      ${
        !a.procesador
          ? `<div class="nota mb">El procesador de este PC no tiene las instrucciones que necesita Whisper (AVX2), así que los audios no se pasan a texto.</div>`
          : !a.instalado
            ? modeloDeVoz(a.modelo) // 0.4.3 instalador: se baja solo
            : a.danado
              ? `<div class="nota mb">El modelo de voz está dañado o incompleto y no se pudo cargar. Cierre BuildDesk, borre la carpeta ${a.carpeta_modelo ? `<b>${esc(a.carpeta_modelo)}</b>` : "«whisper» (junto al programa o en sus datos)"} y vuelva a abrirlo: se baja otra vez solo, a sus datos.</div>`
              : `<div class="info mb"><span class="pill OK">Listo</span> Modelo de voz: listo.</div>`
      }
      <table><tbody>
        <tr><td>Pasados a texto</td><td class="num"><b>${a.hechos}</b></td></tr>
        <tr><td>En espera</td><td class="num"><b>${a.pendientes}</b></td></tr>
        <tr><td>No se pudieron pasar</td><td class="num"><b>${a.fallidos}</b></td></tr>
      </tbody></table>
      <p class="small faint mt">Un audio de un minuto tarda más o menos un minuto. Los que no se pudieron pasar (un archivo dañado, por ejemplo) no se vuelven a intentar solos.</p>
    </div>`;
  $("vi-pdf").addEventListener("change", async (ev) => {
    const si = ev.target.checked;
    try {
      await guardarConfig((x) => (x.visor = { ...(x.visor || {}), pdf_con_windows: si })); // app.js
    } catch (e) {
      ev.target.checked = !ev.target.checked;
      fallo(e);
    }
  });
}
