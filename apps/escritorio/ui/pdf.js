// Sacar un chat de trabajo a PDF como evidencia (paso 4.7a). Lo arma la app (tablero::evidencia); aquí el botón de
// la cabecera del chat y el formulario con las fechas. Usa lo de app.js (pedir, esc, cajon, aviso) y el visor (visor.js).
"use strict";

// El botón «PDF» en la cabecera de un chat de trabajo (los otros no se pueden sacar).
function botonPdf(c) {
  const fila = document.querySelector("#w-panel .chatcab .row");
  if (!fila || c.marca !== "trabajo") return;
  fila.insertAdjacentHTML("beforeend", `<button class="btn sm" id="w-pdf" title="Sacar este chat (o una parte, entre dos fechas) a un PDF de evidencia">${ico("exportar")}PDF</button>`);
  $("w-pdf").addEventListener("click", () => formularioPdf(c));
}

function formularioPdf(c) {
  const nombre = c.nombre || c.canal_id.split("@")[0];
  cajon(
    "Sacar a PDF",
    `<p class="small muted">Un PDF con <b>${esc(nombre)}</b>: quién escribió cada mensaje, la fecha y la hora de Colombia, las fotos dentro y los audios, videos y documentos en lista con su huella (para probar que el archivo es el mismo). Sirve para expedientes, actas y respuestas a la entidad.</p>
     <div class="row wrap">
       <label class="small" for="pdf-desde">Desde</label><input type="date" id="pdf-desde">
       <label class="small" for="pdf-hasta">Hasta</label><input type="date" id="pdf-hasta">
     </div>
     <p class="small faint">Sin fechas sale todo lo guardado del chat; pasadas 300 fotos, las demás van solo en la lista con su huella (con fechas puede sacarlo por partes).</p>
     <div class="row"><span class="grow"></span><button class="btn primary" id="pdf-sacar">${ico("exportar")}Sacar PDF</button></div>
     <div id="pdf-res" class="mt"></div>`
  );
  if (pdfEnCurso) {
    $("pdf-sacar").disabled = true;
    $("pdf-res").innerHTML = `<div class="empty">Ya se está armando un PDF; le aviso cuando esté.</div>`;
  }
  $("pdf-sacar").addEventListener("click", async () => {
    const b = $("pdf-sacar");
    const res = $("pdf-res");
    const desde = $("pdf-desde");
    const hasta = $("pdf-hasta");
    // Una fecha a medio escribir llega vacía: no se saca todo el chat sin que el usuario lo sepa.
    if (desde.validity.badInput || hasta.validity.badInput) {
      res.innerHTML = `<div class="error">Complete la fecha (día, mes y año) o déjela vacía.</div>`;
      return;
    }
    if (pdfEnCurso) return aviso("Ya se está armando un PDF; le aviso cuando esté.");
    pdfEnCurso = true;
    b.disabled = true;
    res.innerHTML = `<div class="empty">Armando el PDF… puede cerrar esto y seguir trabajando: le aviso cuando esté.</div>`;
    try {
      const e = await pedir("pdf_chat", { chat_id: c.id, desde: desde.value || null, hasta: hasta.value || null });
      pdfListo(e, res);
    } catch (err) {
      if (res.isConnected && $("cajon").classList.contains("on")) res.innerHTML = `<div class="error">${esc(err)}</div>`;
      else aviso(`No se pudo sacar el PDF: ${err}`, true);
    } finally {
      pdfEnCurso = false;
      if (b.isConnected) b.disabled = false;
    }
  });
}

// Uno a la vez (armar un PDF con fotos ocupa el PC un rato).
let pdfEnCurso = false;

// El resultado, aunque el usuario haya cerrado el cajón o abierto otro mientras se armaba.
function pdfListo(e, res) {
  const notas = [
    e.faltan ? `${e.faltan} no están en este PC (en el PDF dice cuáles tienen huella)` : "",
    e.cambiados ? `${e.cambiados} se cambiaron en este PC después de llegar (el PDF lo dice al lado de cada uno)` : "",
    e.fotos_en_lista ? `${e.fotos_en_lista} foto(s) más van solo en la lista con su huella, porque pasan de 300; para verlas dentro, sáquelo por partes con las fechas` : "",
  ].filter(Boolean);
  const html = `<div class="info">Listo: ${e.paginas} página(s) con ${e.mensajes} mensaje(s), ${e.fotos} foto(s) y ${e.archivos} archivo(s) en lista${notas.length ? ` (${esc(notas.join("; "))})` : ""}. Quedó en «${esc(e.ruta)}».
    <div class="row" style="margin-top:8px"><button class="btn sm primary" id="pdf-abrir" title="Se ve dentro de BuildDesk; arriba en el visor está «Abrir con Windows»">Ver el PDF</button></div></div>`;
  const abierto = $("cajon").classList.contains("on");
  if (res.isConnected && abierto) res.innerHTML = html;
  else if (!abierto) cajon("PDF listo", html);
  else return aviso(`PDF listo: quedó en «${e.ruta}».`);
  // En el visor de BuildDesk (visor.js), que también ofrece «Abrir con Windows»; o con Windows, si así se escogió en
  // Configuración.
  $("pdf-abrir").addEventListener("click", () => verArchivo([e.ruta], 0));
}
