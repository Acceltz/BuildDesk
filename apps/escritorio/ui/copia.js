// Versión 3.1, Configuración → Exportar: la copia completa para pasar BuildDesk a otro PC (o a otra cuenta de
// Windows) y que quede igual y enlazado, y cargar una. Usa lo de app.js (pedir, esc, $, conConfirmacion, fallo) y de
// espacio.js (tamanoGrande).
"use strict";

const textoCopia = {
  claves: "Este archivo trae sus sesiones de WhatsApp y las claves de sus correos: guárdelo como guarda sus claves.",
  whatsapp: "No abra el BuildDesk viejo con este WhatsApp: WhatsApp no deja usar la misma sesión en dos lugares y cerraría uno de los dos.",
  reabre: "BuildDesk se cerrará y se abrirá solo para poner la copia.",
  cerrar: "Antes de cargarla, cierre Claude (y la terminal de Claude) y los archivos de BuildDesk que tenga abiertos (por ejemplo un PDF de los adjuntos): si otro programa tiene abierto un archivo de BuildDesk, la copia no se puede poner.",
};

// Si después de la copia BuildDesk no pudo volver a traer correo y WhatsApp: el porqué y «Reintentar» (sin cerrar
// BuildDesk).
function servicioParado(caja, porque) {
  caja.insertAdjacentHTML("beforeend", `<div class="error mt" id="c-parado">BuildDesk no pudo volver a traer correo y WhatsApp: ${esc(porque)} <button class="btn" id="c-reintentar">Reintentar</button></div>`);
  $("c-reintentar").addEventListener("click", async (ev) => {
    ev.target.disabled = true;
    try {
      await pedir("copia_reanudar");
      $("c-parado").outerHTML = `<div class="info mt">Listo: BuildDesk sigue trayendo correo y WhatsApp.</div>`;
    } catch (e) {
      $("c-parado").remove();
      servicioParado(caja, e);
    }
  });
}

// Mientras se hace la copia, cómo va (se pregunta cada medio segundo).
function seguirCopia(caja) {
  const pintar = async () => {
    const a = await pedir("copia_avance").catch(() => null);
    if (!a || !caja.isConnected) return;
    const parte = a.total ? `${tamanoGrande(a.hecho)} de ${tamanoGrande(a.total)}` : "";
    caja.innerHTML = `<div class="small">${esc(a.fase || "Empezando…")} ${esc(parte)}</div>${a.total ? `<div class="barra mt" style="width:${Math.min(100, Math.round((100 * a.hecho) / Math.max(1, a.total)))}%"></div>` : ""}`;
  };
  pintar();
  const reloj = setInterval(pintar, 500);
  return () => clearInterval(reloj);
}

async function pintarCopia() {
  const caja = $("copia-completa");
  if (!caja) return;
  caja.innerHTML = `
    <div class="card mb">
      <h2>Copia completa (para otro PC)</h2>
      <p class="sub">Saca todo lo de BuildDesk en un solo archivo (.builddesk): la base, los correos con sus adjuntos, los archivos de WhatsApp, las listas, la configuración, las claves de sus correos y las sesiones de WhatsApp. Con ese archivo, el BuildDesk de otro PC (o de otra cuenta de Windows) queda igual y ya enlazado: sin volver a escribir las claves ni leer el QR.</p>
      <div class="info mb"><b>${esc(textoCopia.claves)}</b></div>
      <p class="small muted">Mientras copia los archivos, BuildDesk sigue trayendo correo y WhatsApp. Al final deja de traerlos un momento para copiar la base y WhatsApp, y sigue solo: BuildDesk no se cierra. Después de cargar la copia en el otro PC: ${esc(textoCopia.whatsapp)}</p>
      <div class="row"><button class="btn primary" id="c-exportar">Exportar todo (copia completa)…</button></div>
      <div id="c-exp" class="mt"></div>
      <h3 class="mt">Cargar una copia completa</h3>
      <p class="small muted">Pone en este BuildDesk todo lo de una copia (.builddesk, o .tablero si la hizo antes del cambio de nombre). Lo de ahora no se borra: queda guardado aparte, en Sistema › Espacio y respaldos («Antes de cargar una copia»). ${esc(textoCopia.reabre)}</p>
      <div class="row"><button class="btn" id="c-escoger">Escoger la copia…</button></div>
      <div id="c-carga" class="mt"></div>
    </div>`;

  $("c-exportar").addEventListener("click", async (ev) => {
    const b = ev.target;
    const res = $("c-exp");
    let destino;
    try {
      destino = await pedir("copia_destino");
    } catch (e) {
      return fallo(e);
    }
    if (!destino) return;
    b.disabled = true;
    const parar = seguirCopia(res);
    try {
      const r = await pedir("copia_exportar", { destino });
      parar();
      res.innerHTML = r.copia
        ? `<div class="info">Copia completa lista en ${esc(r.copia.archivo)} (${tamanoGrande(r.copia.tamano)}: ${r.copia.correos} correos, ${r.copia.chats} chats, ${r.copia.archivos} archivos). <b>${esc(textoCopia.claves)}</b></div>`
        : `<div class="error">No se pudo hacer la copia: ${esc(r.error)}</div>`;
      if (r.servicio) servicioParado(res, r.servicio);
      b.disabled = false;
    } catch (e) {
      parar();
      res.innerHTML = `<div class="error">No se pudo hacer la copia: ${esc(e)}</div>`;
      b.disabled = false;
    }
  });

  $("c-escoger").addEventListener("click", async () => {
    const res = $("c-carga");
    let ruta, v;
    try {
      ruta = await pedir("copia_elegir");
      if (!ruta) return;
      v = await pedir("copia_revisar", { ruta });
    } catch (e) {
      res.innerHTML = `<div class="error">${esc(e)}</div>`;
      return;
    }
    const trae = `${v.correos} correos de ${v.cuentas_correo} cuenta(s), ${v.chats} chats con ${v.mensajes} mensajes, ${v.archivos} archivos (${tamanoGrande(v.bytes)}), ${v.claves} clave(s) y ${v.sesiones} número(s) de WhatsApp vinculados`;
    res.innerHTML = `
      <div class="card" style="background:transparent">
        <div><b>Copia del ${esc(v.hecha)}</b> <span class="small faint">(BuildDesk ${esc(v.programa)})</span></div>
        <div class="small mt">Trae ${esc(trae)}.</div>
        ${v.sin_clave.length ? `<div class="small mt">Sin clave (habrá que volver a iniciar sesión): ${esc(v.sin_clave.join(", "))}.</div>` : ""}
        ${v.problema ? `<div class="error mt">${esc(v.problema)}</div>` : `
          ${v.sesiones ? `<div class="info mt"><b>${esc(textoCopia.whatsapp)}</b> Lo que le llegue al BuildDesk viejo después del ${esc(v.hecha)} no estará aquí. Si un número queda en «Volver a vincular», se vincula con el QR y lo guardado se queda.</div>` : ""}
          <div class="small mt">${esc(textoCopia.reabre)}</div>
          <div class="info mt"><b>${esc(textoCopia.cerrar)}</b></div>
          <div class="row mt"><button class="btn primary" id="c-cargar">Cargar esta copia</button></div>
          <div id="c-avance" class="mt"></div>`}
      </div>`;
    if (v.problema) return;
    const b = $("c-cargar");
    conConfirmacion(b, "Sí, cargar esta copia (lo de ahora queda aparte en Respaldos; BuildDesk se cerrará y se abrirá solo para poner la copia)", async () => {
      b.disabled = true;
      const parar = seguirCopia($("c-avance"));
      try {
        await pedir("copia_cargar", { ruta });
        parar();
        $("c-avance").innerHTML = `<div class="info">Copia lista. BuildDesk se cierra y se abre solo con ella…</div>`;
      } catch (e) {
        parar();
        $("c-avance").innerHTML = `<div class="error">No se cargó (no se cambió nada): ${esc(e)}</div>`;
        b.disabled = false;
      }
    });
  });
}
