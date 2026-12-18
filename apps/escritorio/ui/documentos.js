// Visor de documentos (versión 2): Word, Excel, PowerPoint, .zip, .doc/.ppt viejos, .rtf, .eml y fotos HEIC se ven
// dentro de BuildDesk, sin abrir otro programa. Lo lee la app por dentro (datos/documentos.rs) y aquí solo se pinta.
// El HTML de Word y de las diapositivas ya viene armado y escapado desde la app (nada del documento entra como HTML);
// lo demás se escapa aquí. El visor general (visor.js) pregunta `visorDocumentos.sabe(extension)` y pone en su cuerpo
// lo que devuelve `visorDocumentos.mostrar(relativa, nombre)`.
// Usa lo de app.js (pedir, esc).
"use strict";

window.visorDocumentos = (() => {
  // La misma lista que `documentos::sabe` en la app.
  const TIPOS = new Set("docx docm dotx dotm doc dot rtf xlsx xlsm xltx xltm xlsb xls ods pptx pptm ppsx ppsm potx ppt pps zip eml heic heif".split(" "));
  const extension = (n) => ((n || "").match(/\.([a-z0-9]+)$/i) || [])[1]?.toLowerCase() || "";

  function sabe(ext) {
    return TIPOS.has(String(ext || "").replace(/^\./, "").toLowerCase());
  }

  function nodo(clase, html) {
    const d = document.createElement("div");
    d.className = clase;
    if (html) d.innerHTML = html;
    return d;
  }

  function avisoDoc(texto, conBoton) {
    return nodo("visor-aviso", `<p>${esc(texto)}</p>${conBoton ? `<button class="btn primary" data-v="windows">Abrir con Windows</button>` : ""}`);
  }

  const sigue = (que) => nodo("docv-sigue", `${esc(que)} sigue: ábralo con Windows para verlo completo.`);

  // Un archivo guardado (o uno de adentro de un .zip, con `dentro`) ya pintado.
  async function mostrar(relativa, nombre, dentro) {
    const caja = nodo("docv");
    caja.append(avisoDoc("Abriendo…"));
    try {
      const doc = dentro ? await pedir("ver_en_zip", { relativa, nombre: dentro }) : await pedir("ver_documento", { relativa });
      caja.replaceChildren(...pintar(doc, relativa, nombre));
    } catch (e) {
      caja.replaceChildren(avisoDoc(String(e), true));
    }
    return caja;
  }

  function pintar(doc, relativa, nombre) {
    if (doc.tipo === "html") {
      if (!doc.html) return [avisoDoc("El documento está vacío.", true)];
      const pagina = nodo(/\.(heic|heif|png|jpe?g|gif|bmp|webp)$/i.test(nombre || "") ? "docv-foto" : "docv-pagina", doc.html);
      return doc.recortado ? [pagina, sigue("El documento")] : [pagina];
    }
    if (doc.tipo === "hojas") return doc.recortado ? [libro(doc.hojas), sigue("El libro")] : [libro(doc.hojas)];
    if (doc.tipo === "diapositivas") return diapositivas(doc);
    if (doc.tipo === "lista") return [listaZip(doc, relativa, nombre)];
    return [avisoDoc(doc.razon || "Este archivo no se puede ver aquí.", true)];
  }

  // ------------------------------------------------------------ Excel

  // A, B, … Z, AA, AB…
  function letra(n) {
    let s = "";
    for (n++; n > 0; n = Math.floor((n - 1) / 26)) s = String.fromCharCode(65 + ((n - 1) % 26)) + s;
    return s;
  }

  function libro(hojas) {
    const caja = nodo("docv-libro");
    const pestanas = nodo("docv-pestanas");
    const tabla = nodo("docv-hoja");
    hojas.forEach((h, i) => {
      const b = document.createElement("button");
      b.className = "btn sm";
      b.textContent = h.nombre;
      b.addEventListener("click", () => ver(i));
      pestanas.append(b);
    });
    function ver(i) {
      [...pestanas.children].forEach((b, k) => b.classList.toggle("primary", k === i));
      tabla.replaceChildren(hoja(hojas[i]));
      tabla.scrollTo(0, 0);
    }
    if (hojas.length > 1) caja.append(pestanas);
    caja.append(tabla);
    ver(0);
    return caja;
  }

  function hoja(h) {
    const filas = h.filas.length;
    const cols = Math.max(1, ...h.filas.map((f) => f.length));
    // Celdas combinadas: la primera se estira y las demás no se pintan. La app ya las manda revisadas y con tope;
    // aquí además no pasan de la tabla que se pinta.
    const inicio = new Map();
    const tapada = new Set();
    for (const [f, c, n1, n2] of h.combinadas || []) {
      if (!(f >= 0 && c >= 0 && f < filas && c < cols && n1 >= 1 && n2 >= 1)) continue;
      const nf = Math.min(n1, filas - f);
      const nc = Math.min(n2, cols - c);
      inicio.set(`${f},${c}`, [nf, nc]);
      for (let i = f; i < f + nf; i++) for (let j = c; j < c + nc; j++) if (i !== f || j !== c) tapada.add(`${i},${j}`);
    }
    let html = `<table class="docv-tabla"><thead><tr><th></th>`;
    for (let c = 0; c < cols; c++) html += `<th>${letra(c)}</th>`;
    html += `</tr></thead><tbody>`;
    for (let f = 0; f < filas; f++) {
      html += `<tr><th>${f + 1}</th>`;
      for (let c = 0; c < cols; c++) {
        if (tapada.has(`${f},${c}`)) continue;
        const v = h.filas[f][c] ?? "";
        const [nf, nc] = inicio.get(`${f},${c}`) || [1, 1];
        const span = (nf > 1 ? ` rowspan="${nf}"` : "") + (nc > 1 ? ` colspan="${nc}"` : "");
        const num = /^-?[\d.]+(,\d+)?(e-?\d+)?$/i.test(v) ? ` class="num"` : "";
        html += `<td${span}${num}>${esc(v)}</td>`;
      }
      html += `</tr>`;
    }
    html += `</tbody></table>`;
    const caja = nodo("", html);
    // Sin filas y recortada: tiene datos que ya no cupieron (no está vacía).
    if (!filas) caja.replaceChildren(...(h.recortado ? [] : [avisoDoc("Esta hoja está vacía.")]));
    if (h.recortado) caja.append(sigue("La hoja"));
    return caja;
  }

  // ------------------------------------------------------------ PowerPoint

  function diapositivas(doc) {
    const lista = doc.diapositivas.map((d, i) => {
      const card = nodo("docv-diapo", `<div class="docv-diapo-n">Diapositiva ${i + 1}</div>`);
      card.append(nodo("docv-diapo-texto", d.html));
      for (const src of d.imagenes) {
        if (!src.startsWith("data:image/")) continue;
        const img = document.createElement("img");
        img.alt = "";
        img.src = src;
        card.append(img);
      }
      return card;
    });
    if (!lista.length) return [avisoDoc("La presentación no tiene diapositivas.", true)];
    const caja = nodo("docv-diapos");
    caja.append(...lista);
    return doc.recortado ? [caja, sigue("La presentación")] : [caja];
  }

  // ------------------------------------------------------------ .zip

  const tamano = (b) => (b < 1024 ? `${b} B` : b < 1048576 ? `${Math.round(b / 1024)} KB` : `${(b / 1048576).toFixed(1).replace(".", ",")} MB`);

  function listaZip(doc, relativa, nombre) {
    const caja = nodo("docv-zip");
    const filas = doc.archivos
      .map(
        (a, i) => `<tr><td>${esc(a.nombre)}</td><td class="num">${tamano(a.tamano)}</td>
          <td>${a.se_ve ? `<button class="btn sm" data-zip="${i}">Ver</button>` : a.sacar ? `<button class="btn sm" data-sacar="${i}">Ver</button>` : `<span class="faint small">Con Windows</span>`}</td></tr>`
      )
      .join("");
    caja.innerHTML = `<p class="small muted">Lo que trae el .zip (${doc.archivos.length} archivo${doc.archivos.length === 1 ? "" : "s"}).</p>
      <table class="docv-tabla docv-lista"><thead><tr><th>Archivo</th><th>Tamaño</th><th></th></tr></thead><tbody>${filas}</tbody></table>`;
    if (!doc.archivos.length) caja.append(avisoDoc("El .zip está vacío."));
    if (doc.recortado) caja.append(sigue("La lista"));
    // Cada «Ver» cuenta: si llega tarde la respuesta de uno anterior, no se pinta.
    let turno = 0;
    caja.addEventListener("click", async (ev) => {
      // Versión 0.3.9: un PDF, video o audio se saca a la carpeta temporal de BuildDesk y se ve con el visor de
      // siempre; «‹ Anterior» vuelve al .zip.
      const s = ev.target.closest("[data-sacar]");
      if (s) {
        const a = doc.archivos[+s.dataset.sacar];
        s.disabled = true;
        try {
          const sacada = await pedir("sacar_de_zip", { relativa, nombre: a.nombre });
          verArchivo([relativa, sacada], 1);
        } catch (e) {
          caja.append(avisoDoc(String(e), true));
        }
        s.disabled = false;
        return;
      }
      const b = ev.target.closest("[data-zip]");
      if (!b) return;
      const a = doc.archivos[+b.dataset.zip];
      // La lista se guarda antes de cambiar nada, y mientras se lee se ve «Abriendo…» (sin la lista no hay doble clic).
      const antes = [...caja.childNodes];
      const t = ++turno;
      const volver = document.createElement("button");
      volver.className = "btn sm";
      volver.textContent = "‹ Volver a la lista";
      const cab = nodo("docv-zip-cab");
      const titulo = document.createElement("b");
      titulo.textContent = a.nombre;
      cab.append(volver, titulo);
      volver.addEventListener("click", () => {
        turno++;
        caja.replaceChildren(...antes);
      });
      caja.replaceChildren(cab, avisoDoc("Abriendo…"));
      const vista = await mostrar(relativa, a.nombre, a.nombre);
      if (t !== turno) return;
      caja.replaceChildren(cab, vista);
    });
    return caja;
  }

  return { sabe, mostrar: (relativa, nombre) => mostrar(relativa, nombre || relativa.split(/[\\/]/).pop()), extension };
})();
