// Sistema › Respaldos (paso 4.4c): los respaldos guardados, «Recuperar este» y la copia a otro disco.
// Usa lo de app.js (pedir, esc, $, conConfirmacion, tamano, fallo, aviso).
"use strict";

const nombreRespaldo = (n) =>
  n.startsWith("antes-de-actualizar") ? "Antes de actualizar el programa" : n.startsWith("antes-de-recuperar") ? "La base que había antes de recuperar" : n.startsWith("antes-de-cargar-copia") ? "Antes de cargar una copia completa" : n.startsWith("antes-de-borrar") ? "Antes de borrar" : `Respaldo diario del ${n}`;

async function confRespaldos() {
  const [lista, copia, c] = await Promise.all([pedir("respaldos"), pedir("copia_externa"), pedir("config")]);
  const filas = lista
    .map(
      (r) => `<tr>
        <td><b>${esc(nombreRespaldo(r.nombre))}</b><div class="small faint">${esc(r.nombre)}</div></td>
        <td class="small">${esc(r.hecho || "—")}</td>
        <td class="num">${r.completo ? tamano(r.tamano) : "—"}</td>
        <td>${r.completo ? `<span class="pill OK">Completo</span>${r.con_config ? "" : ` <span class="small faint">(sin config.toml)</span>`}` : `<span class="pill MAL">Incompleto</span>`}</td>
        <td class="row">${r.completo && !r.nombre.startsWith("antes-de-cargar-copia") ? `<button class="btn sm" data-recuperar="${esc(r.nombre)}">Recuperar este</button>` : ""}<button class="btn sm" data-borrar-respaldo="${esc(r.nombre)}" title="Para liberar espacio. Si es el único o el más reciente que está sano, BuildDesk avisa antes.">Borrar</button></td>
      </tr>`
    )
    .join("");
  $("conf").innerHTML = `
    <div class="card sinpad mb">
      <div class="card-cab"><h2>Respaldos</h2><span class="faint small">uno cada día a las ${c.respaldo.hora}:00 (o al abrir BuildDesk si esa hora pasó con el PC apagado), y al cerrarlo; se guardan los últimos ${c.respaldo.conservar}</span></div>
      ${lista.length ? `<table><thead><tr><th>Respaldo</th><th>Hecho</th><th>Tamaño</th><th>Estado</th><th></th></tr></thead><tbody>${filas}</tbody></table>` : vacio("disco", "Todavía no hay respaldos", "El primero se hace esta noche, o al cerrar BuildDesk.")}
    </div>
    <div class="info mb">Para liberar espacio en el disco puede borrar respaldos viejos con «Borrar»; si es el único o el más reciente que está sano, BuildDesk le avisa qué pasa y le pregunta otra vez. «Recuperar este» cierra y vuelve a abrir BuildDesk con la base de ese día. <b>Lo que llegó después de ese día no vuelve</b>: los correos se bajan otra vez del servidor, pero los mensajes de WhatsApp de esos días no (el celular no los manda de nuevo). Nada se borra: la base de hoy, con esos mensajes, queda aparte en la carpeta de respaldos («antes-de-recuperar-…»), por si se arrepiente. config.toml no se cambia (cada respaldo trae su copia, por si la necesita).</div>
    <div class="card" style="max-width:760px">
      <h2>Copia a otro disco o memoria USB</h2>
      <p class="small muted">Una vez por semana BuildDesk copia, dentro de esa carpeta, la base, config.toml y las claves (cifradas: solo sirven en este usuario de Windows), más los correos, adjuntos y fotos que falten. Si el disco no está conectado, lo vuelve a intentar cada hora y se lo avisa en «Hoy».</p>
      <div class="row"><input id="r-carpeta" style="flex:1" placeholder="Por ejemplo E:\\Copias (vacío: sin copia)" value="${esc(c.respaldo.copia_externa)}">
        <button class="btn" id="r-guardar">Guardar</button><button class="btn primary" id="r-copiar">Copiar ahora</button></div>
      <p class="small faint mt">${copia.ultima ? `Última copia: ${esc(copia.ultima)}.` : "Todavía no se ha hecho ninguna copia."} ${copia.error ? `<span style="color:var(--p1)">La última vez no se pudo: ${esc(copia.error)}.</span>` : ""}</p>
      <div id="r-res"></div>
    </div>`;
  // «Borrar» un respaldo para liberar espacio. El único completo y el más reciente que está sano se cuidan: BuildDesk
  // avisa qué pasa si se borra y, si el usuario confirma otra vez (botón rojo), lo borra igual (versión 3.6).
  document.querySelectorAll("[data-borrar-respaldo]").forEach((b) =>
    conConfirmacion(b, "Sí, borrar este respaldo (no se puede deshacer)", async () => {
      const nombre = b.dataset.borrarRespaldo;
      b.disabled = true;
      textoFijo(b, "Borrando…");
      try {
        const r = await pedir("borrar_respaldo", { nombre, aun_asi: false });
        if (r.protegido) return cuidarRespaldo(b, nombre, r.protegido);
        aviso("Respaldo borrado.");
        await confRespaldos();
      } catch (e) {
        fallo(e);
        await confRespaldos();
      }
    })
  );
  document.querySelectorAll("[data-recuperar]").forEach((b) =>
    conConfirmacion(b, "Sí, recuperar: los WhatsApp de después de ese día quedan solo en la base apartada (BuildDesk se reabre)", async () => {
      b.disabled = true;
      try {
        await pedir("recuperar_respaldo", { nombre: b.dataset.recuperar });
      } catch (e) {
        fallo(e);
      }
    })
  );
  $("r-guardar").addEventListener("click", async () => {
    const carpeta = $("r-carpeta").value.trim();
    try {
      await guardarConfig((x) => (x.respaldo.copia_externa = carpeta)); // app.js
    } catch (e) {
      fallo(e);
    }
  });
  $("r-copiar").addEventListener("click", async (ev) => {
    const b = ev.target;
    b.disabled = true;
    $("r-res").innerHTML = `<div class="empty">Copiando… la primera vez puede tardar varios minutos.</div>`;
    try {
      const r = await pedir("copiar_ahora", { carpeta: $("r-carpeta").value });
      $("r-res").innerHTML = `<div class="info">Listo: ${r.nuevos} archivo(s) copiados; ${r.ya_estaban} ya estaban.${$("r-carpeta").value.trim() !== c.respaldo.copia_externa ? " Toque «Guardar» para que se copie sola cada semana." : ""}</div>`;
    } catch (e) {
      $("r-res").innerHTML = `<div class="error">No se pudo copiar: ${esc(e)}</div>`;
    } finally {
      b.disabled = false;
    }
  });
}

// Renglón de «Hoy» → Estado: la copia a otro disco, solo si está configurada.
async function lineaCopiaExterna() {
  const c = await pedir("copia_externa").catch(() => null);
  if (!c || !c.carpeta) return "";
  return `<span class="punto ${c.error ? "medio" : c.ultima ? "ok" : ""}"></span><span>Copia a otro disco</span><span class="faint" title="${esc(c.error || "")}">${esc(c.error ? `no se pudo: ${c.error}` : c.ultima || "pendiente")}</span>`;
}

// Versión 3.6 (hallazgo 19): el único respaldo completo o el más reciente sano. Se explica qué pasa si se borra y el
// botón pasa a rojo «Borrar de todos modos» (con la confirmación de siempre: el globo o el segundo toque).
// Versión 3.6 (n.º 428): el aviso dice lo que de verdad pasa en cada caso.
function avisoRespaldo(codigo, nombre, hoy) {
  const que =
    codigo === "ultimo_completo"
      ? "Es su único respaldo completo. Si lo borra y la base se daña antes del próximo respaldo, no habrá de dónde recuperarla."
      : "Es el respaldo más reciente que está sano. Si lo borra y la base se daña, habría que recuperar uno más viejo y se perderían los días desde ese.";
  const deHoy = nombre === hoy ? " Como es el de hoy, BuildDesk hace otro enseguida." : "";
  return `${que}${deHoy} ¿Borrarlo de todos modos?`;
}

function cuidarRespaldo(b, nombre, codigo) {
  // La fecha de hoy en la hora del PC, como se llama el respaldo diario (AAAA-MM-DD).
  const hoy = new Date().toLocaleDateString("sv-SE");
  const otro = document.createElement("button");
  otro.className = "btn sm peligro";
  otro.textContent = "Borrar de todos modos";
  b.replaceWith(otro);
  const nota = document.createElement("div");
  nota.className = "info mt";
  nota.textContent = avisoRespaldo(codigo, nombre, hoy);
  otro.closest("tr")?.after(Object.assign(document.createElement("tr"), { innerHTML: '<td colspan="9"></td>' }));
  (otro.closest("tr")?.nextElementSibling?.firstElementChild ?? otro.parentElement).append(nota);
  conConfirmacion(otro, "Sí, borrarlo de todos modos (no se puede deshacer)", async () => {
    otro.disabled = true;
    textoFijo(otro, "Borrando…");
    try {
      await pedir("borrar_respaldo", { nombre, aun_asi: true });
      aviso("Respaldo borrado.");
    } catch (e) {
      fallo(e);
    }
    await confRespaldos();
  });
  otro.focus();
}
