// WhatsApp → «Importar chat exportado» (paso 4.6c): el .zip o .txt que el usuario exportó de WhatsApp en el
// celular. Se suelta en cualquier parte de la ventana o se escoge con el botón «Importar…» de WhatsApp; se muestra
// qué trae, se escoge el chat, el número propio y cuál autor es él, y se importa sin repetir nada.
// Usa lo de app.js (pedir, esc, $, cajon, aviso, fallo, estado, ir, nombreNumero).
"use strict";

const nombrePlataforma = { android: "Android", iphone: "iPhone" };
// El icono del botón «Importar» de WhatsApp (una flecha que entra a la bandeja).
I.importar = '<path d="M12 3v12M7 10l5 5 5-5"/><path d="M4 15v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4"/>';

async function importarElegir() {
  try {
    const ruta = await pedir("importar_elegir");
    if (ruta) importarRevisar(ruta);
  } catch (e) {
    fallo(e);
  }
}

async function importarRevisar(ruta, orden) {
  cajon("Importar chat exportado", `<div class="empty">Leyendo el archivo…</div>`);
  let v;
  try {
    v = await pedir("importar_revisar", { ruta, orden: orden || null });
  } catch (e) {
    $("cajon-cuerpo").innerHTML = `<div class="error">No se pudo leer ese archivo: ${esc(e)}</div>`;
    return;
  }
  const chats = (await pedir("chats", { marca: null, etiqueta: null })).sort((a, b) => (a.nombre || a.canal_id).localeCompare(b.nombre || b.canal_id, "es"));
  const nuevo = v.nombre || v.archivo.replace(/\.(zip|txt)$/i, "");
  const fecha = (t) => (t ? new Date(t.replace(" ", "T")).toLocaleString("es-CO", { dateStyle: "medium", timeStyle: "short" }) : "—");
  const trae = [
    `${v.mensajes} mensaje(s) del ${fecha(v.desde)} al ${fecha(v.hasta)}`,
    v.archivos ? `${v.archivos} foto(s) o archivo(s)` : "",
    v.de_la_carpeta.length
      ? `Los archivos salen de la misma carpeta del .txt: ${v.de_la_carpeta.join(", ")}${v.de_la_carpeta_mas ? ` y ${v.de_la_carpeta_mas} más` : ""}. Revise que sean de este chat.`
      : "",
    v.archivos_faltan ? `${v.archivos_faltan} archivo(s) que el chat nombra pero no vienen en el archivo` : "",
    v.omitidos ? `${v.omitidos} foto(s) o archivo(s) que WhatsApp dejó por fuera («sin archivos»)` : "",
    v.sistema + v.eliminados ? `${v.sistema + v.eliminados} aviso(s) del sistema o mensajes eliminados, que no se guardan` : "",
  ].filter(Boolean);
  $("cajon-cuerpo").innerHTML = `
    <p class="small muted">${esc(v.archivo)} · exportado de un ${nombrePlataforma[v.plataforma]}</p>
    <div class="info mb"><b>Trae:</b><br>${trae.map(esc).join("<br>")}</div>
    <div class="form">
      ${
        v.orden_dudoso
          ? `<label for="i-orden">Las fechas son</label><select id="i-orden"><option value="dia_mes" ${v.orden === "dia_mes" ? "selected" : ""}>día/mes (15/12)</option><option value="mes_dia" ${v.orden === "mes_dia" ? "selected" : ""}>mes/día (12/15)</option></select>
             <div class="ayuda">Ninguna fecha del chat lo deja claro. Si su celular está en inglés de Estados Unidos, es mes/día.</div>`
          : ""
      }
      <label for="i-chat">Va en el chat</label>
      <select id="i-chat"><option value="">Uno nuevo: «${esc(nuevo)}»</option>${chats
        .map((c) => `<option value="${esc(c.id)}" ${c.id === v.chat_propuesto ? "selected" : ""}>${esc(c.nombre || c.canal_id.split("@")[0])}${c.es_grupo ? " (grupo)" : ""}</option>`)
        .join("")}</select>
      <div class="ayuda">${v.chat_propuesto ? "Es el que tiene el mismo nombre o número. " : ""}Lo que ya esté en ese chat no se repite.</div>
      <label for="i-nombre" class="i-nuevo">Nombre del chat nuevo</label><input id="i-nombre" class="i-nuevo" value="${esc(nuevo)}">
      <label class="i-nuevo">Es un grupo</label><label class="i-nuevo" style="font-weight:400"><input type="checkbox" id="i-grupo" ${v.es_grupo ? "checked" : ""}> sí, es un grupo</label>
      ${
        v.numeros.length
          ? `<label for="i-numero">Su número en ese chat</label><select id="i-numero">${v.numeros.length > 1 ? `<option value="">No sé</option>` : ""}${v.numeros
              .map((n) => `<option value="${esc(n)}">${esc(nombreNumero(n))}</option>`)
              .join("")}</select>`
          : ""
      }
      <label for="i-yo">¿Cuál es usted?</label>
      <select id="i-yo"><option value="">${v.autores.length > 1 ? "Escoja… (Ninguno: solo en un grupo donde no escribió)" : "Ninguno: no escribí en este chat"}</option>${v.autores
        .map((a) => `<option value="${esc(a.nombre)}" ${a.nombre === v.yo ? "selected" : ""}>${esc(a.nombre)} (${a.mensajes} mensaje${a.mensajes === 1 ? "" : "s"})</option>`)
        .join("")}</select>
      <div class="ayuda">En la exportación sus mensajes salen con su nombre; así quedan como suyos.</div>
      <span></span><div class="row"><button class="btn primary" id="i-importar">Importar</button></div>
    </div>
    <div id="i-res" style="margin-top:16px"></div>`;
  const mostrar = () => document.querySelectorAll(".i-nuevo").forEach((e) => (e.style.display = $("i-chat").value ? "none" : ""));
  $("i-chat").addEventListener("change", mostrar);
  mostrar();
  $("i-orden")?.addEventListener("change", (e) => importarRevisar(ruta, e.target.value));
  $("i-importar").addEventListener("click", async (ev) => {
    const b = ev.target;
    // El resultado va en este panel aunque mientras tanto se abra otro (si ya no se ve, sale como aviso).
    const res = $("i-res");
    const grupo = $("i-chat").value ? !!chats.find((c) => c.id === $("i-chat").value)?.es_grupo : $("i-grupo").checked;
    if (!grupo && v.autores.length > 1 && !$("i-yo").value) {
      res.innerHTML = `<div class="error">Escoja cuál de los autores es usted: en un chat de una persona, uno de los dos es usted.</div>`;
      return;
    }
    b.disabled = true;
    res.innerHTML = `<div class="empty">Importando… con muchas fotos puede tardar unos minutos.</div>`;
    const pedido = {
      ruta,
      orden: $("i-orden")?.value || v.orden,
      chat_id: $("i-chat").value || null,
      nombre: $("i-nombre").value.trim() || null,
      es_grupo: $("i-grupo").checked,
      numero: $("i-numero")?.value || null,
      yo: $("i-yo").value || null,
    };
    try {
      const h = await pedir("importar_chat", { pedido });
      const partes = [
        `${h.nuevos} mensaje(s) nuevo(s)`,
        h.juntados ? `${h.juntados} ya estaban en el Tablero (no se repiten)` : "",
        h.ya_estaban ? `${h.ya_estaban} ya se habían importado antes` : "",
        h.archivos ? `${h.archivos} foto(s) o archivo(s) guardados` : "",
        h.archivos_faltan ? `${h.archivos_faltan} archivo(s) no venían` : "",
        h.zona_minutos ? `la hora se corrió ${h.zona_minutos / 60} hora(s) para que coincida (el celular estaba en otra zona horaria)` : "",
      ].filter(Boolean);
      if (!res.isConnected) aviso(`Chat importado: ${partes.join("; ")}.`);
      res.innerHTML = `<div class="info">Listo: ${partes.map(esc).join("; ")}.</div><div class="row mt"><button class="btn primary" id="i-ver">Ver el chat</button></div>`;
      res.querySelector("#i-ver").addEventListener("click", () => {
        Object.assign(estado.whatsapp, { marca: "", etiqueta: "", buscar: "", numero: "", sel: h.chat_id });
        cerrarCajon();
        ir("whatsapp");
      });
      if (estado.vista === "whatsapp") verWhatsapp();
    } catch (e) {
      b.disabled = false;
      if (!res.isConnected) aviso(`No se pudo importar el chat: ${e}`, true);
      res.innerHTML = `<div class="error">No se pudo importar: ${esc(e)}</div>`;
    }
  });
}

// El botón de WhatsApp (la lista se vuelve a pintar seguido: se escucha en todo el documento).
document.addEventListener("click", (e) => {
  if (e.target.closest("#w-importar")) importarElegir();
});

// Soltar el archivo en cualquier parte de la ventana.
{
  let velo = null;
  const quitar = () => {
    velo?.remove();
    velo = null;
  };
  tauri.event.listen("tauri://drag-enter", () => {
    if (velo) return;
    velo = document.createElement("div");
    velo.textContent = "Suelte aquí el chat exportado de WhatsApp (.zip o .txt) para importarlo";
    velo.style.cssText =
      "position:fixed;inset:12px;z-index:9999;display:flex;align-items:center;justify-content:center;border:2px dashed var(--accent);border-radius:12px;background:var(--panel);opacity:.92;font-size:18px;font-weight:600;pointer-events:none";
    document.body.append(velo);
  });
  tauri.event.listen("tauri://drag-leave", quitar);
  tauri.event.listen("tauri://drag-drop", ({ payload }) => {
    quitar();
    const rutas = payload?.paths || [];
    const ruta = rutas.find((r) => /\.(zip|txt)$/i.test(r));
    if (ruta) importarRevisar(ruta);
    else if (rutas.length) aviso("Para importar un chat, suelte el .zip o .txt que exportó de WhatsApp.", true);
  });
}
