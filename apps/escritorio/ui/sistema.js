// Versión 0.4.0: Sistema (la Configuración de antes) en pestañas, como en el prototipo del usuario (solo el diseño).
// Cada pestaña es una vista del marco (marco.js, agregarPestana) y junta una o varias «partes» de las de siempre
// (confCuentas, confWhatsapp…, que pintan en #conf); si son varias, van en píldoras arriba. `estado.conf` sigue siendo
// la parte que se ve: irSistema("envio") lleva a la pestaña de esa parte.
// Lo que el prototipo tiene y BuildDesk todavía no (usuarios y permisos, costos y plazos) dice «En construcción».
// Auditoría muestra lo que BuildDesk ya anota (datos::auditoria). Va después de app.js y antes de los archivos de las
// partes (respaldos.js, espacio.js…): solo declara; las partes se llaman cuando se abre la pestaña.
"use strict";

// Las partes, como la lista de Configuración de antes: [clave, nombre, icono]. La paleta (marco.js) las ofrece como
// «Sistema › Nombre».
const secciones = [
  ["conexiones", "Conexiones (correo, WhatsApp y Claude)", "cuentas"], // 0.4.5 conexión: los tres de un vistazo
  ["cuentas", "Cuentas de correo", "cuentas"],
  ["whatsapp", "WhatsApp", "whatsapp"],
  ["general", "General (correo, respaldo diario y actualizaciones)", "configuracion"],
  ["claude", "Claude", "propuestas"],
  ["envio", "Envío", "enviar"],
  ["etiquetas", "Etiquetas y sus reglas", "etiqueta"],
  ["reglas", "Reglas de contrato", "reglas"],
  ["avisos", "Avisos de Windows", "campana"],
  ["audios", "Visor y audios a texto", "escribir"],
  ["espacio", "Espacio en disco", "disco"],
  ["respaldos", "Respaldos", "disco"],
  ["exportar", "Exportar y copia completa", "exportar"],
];

// Las pestañas de Sistema: [vista, nombre, partes (en píldoras si son varias)]. Sin partes: su propia vista.
const PESTANAS_SISTEMA = [
  ["sis-cuentas", "Cuentas", [["conexiones", "Conexiones"], ["cuentas", "Correo"], ["whatsapp", "WhatsApp"], ["general", "General"]]],
  ["sis-claude", "Claude", [["claude", "Claude"]]],
  ["sis-envio", "Envío", [["envio", "Envío"]]],
  ["sis-etiquetas", "Etiquetas", [["etiquetas", "Etiquetas y sus reglas"], ["reglas", "Reglas de contrato"]]],
  ["sis-avisos", "Avisos", [["avisos", "Avisos de Windows"], ["audios", "Visor y audios a texto"]]],
  ["sis-espacio", "Espacio y respaldos", [["espacio", "Espacio en disco"], ["respaldos", "Respaldos"], ["exportar", "Exportar y copia completa"]]],
  ["sis-auditoria", "Registro"], // pedido del usuario (0.4.2): antes «Auditoría»
  ["sis-usuarios", "Usuarios y permisos"],
  ["sis-costos", "Costos y plazos"], // 0.4.3: el uso de tokens de Claude (uso_claude.js)
];

// Qué pinta cada parte (las funciones están en app.js y en su archivo propio).
const partesSistema = {
  conexiones: () => confConexiones(), // conexiones.js (0.4.5)
  cuentas: () => confCuentas(),
  whatsapp: () => confWhatsapp(),
  // 0.4.2 actualizar: debajo de lo de siempre, el bloque «Actualizaciones» (actualizar.js).
  general: async () => {
    await confGeneral();
    cardTema(); // tema.js (0.4.5): Claro, Oscuro o Como Windows
    await confActualizar();
  },
  claude: async () => {
    await confClaude();
    await window.cardVozClaude?.(); // voz.js (0.4.4 voz): «Voz de Claude»
  },
  envio: () => confEnvio(),
  etiquetas: () => confEtiquetas(),
  // 0.4.4 hoy: debajo, los remitentes con nivel fijo (correo.js).
  reglas: async () => {
    await confReglas();
    await confNivelesRemitente();
  },
  avisos: () => window.confAvisos(),
  audios: () => confAudios(),
  espacio: () => confEspacio(),
  respaldos: () => confRespaldos(),
  exportar: () => confExportar(),
};

// Abre la parte de Sistema que se pide (una clave de `secciones`) en su pestaña; sin parte, la última que se vio.
function irSistema(parte) {
  if (parte) estado.conf = parte;
  return ir("configuracion");
}

// La pestaña de una parte (vacía o desconocida: la primera).
const pestanaDeParte = (parte) => (PESTANAS_SISTEMA.find(([, , partes]) => partes?.some(([k]) => k === parte)) || PESTANAS_SISTEMA[0])[0];

// ¿Se está mirando Sistema? (la barra de Claude no sale en Sistema, como antes en Configuración).
const enSistema = () => seccionDe(estado.vista)?.id === "sistema";

// Las pestañas en el marco, en lugar de la «Configuración» de antes. ir("configuracion"), ir("sistema") e
// ir("config") van a la pestaña de la parte que dice estado.conf (marco.js mira ALIAS_VISTA al entrar a ir()).
(() => {
  for (const [vista, nombre, partes] of PESTANAS_SISTEMA) {
    // 0.4.2 clave: Usuarios y permisos tiene «Clave para abrir» (usuarios.js); lo demás sigue en construcción.
    const fn = partes ? () => verPestanaSistema(vista) : vista === "sis-auditoria" ? verAuditoria : vista === "sis-usuarios" ? () => verUsuarios() : vista === "sis-costos" ? () => verUsoClaude() : verEnConstruccion;
    agregarPestana("sistema", vista, nombre, fn);
  }
  for (const nombre of ["configuracion", "sistema", "config"]) Object.defineProperty(ALIAS_VISTA, nombre, { get: () => pestanaDeParte(estado.conf), enumerable: true, configurable: true });
})();

// Una pestaña con sus partes: las píldoras (si son varias) y la parte que se ve, en #conf como siempre.
async function verPestanaSistema(vista) {
  const [, , partes] = PESTANAS_SISTEMA.find(([v]) => v === vista);
  const ultima = (verPestanaSistema.ultima ||= {});
  if (!partes.some(([k]) => k === estado.conf)) estado.conf = ultima[vista] || partes[0][0];
  ultima[vista] = estado.conf;
  clearInterval(relojMotor); // app.js: el reloj del QR de WhatsApp solo mientras se ve
  $("vista").innerHTML = `<div class="sistema">${partes.length > 1 ? `<div id="sis-partes"></div>` : ""}<div id="conf" style="min-width:0"></div></div>`;
  if (partes.length > 1)
    pildoras($("sis-partes"), partes, estado.conf, (k) => {
      estado.conf = k;
      verPestanaSistema(vista);
    });
  subtitulo(secciones.find(([k]) => k === estado.conf)?.[1] || "");
  await partesSistema[estado.conf]();
  window.ayudanteSigue?.(); // ayudante.js (0.4.2): al cambiar de píldora
}

// ------------------------------------------------------------------ Auditoría

// Lo que anota BuildDesk, en palabras. Lo que no está aquí se muestra con su nombre interno.
const QUE_AUDITORIA = {
  inicio: "Abrió BuildDesk (empezó a traer correo y WhatsApp)",
  cierre: "Cerró BuildDesk",
  respaldo: "Hizo el respaldo diario",
  correo_saltado: "Un correo no se pudo bajar y se dejó pasar",
  correo_reintentar: "Pidió reintentar una cuenta de correo",
  correo_enviado: "Envió un correo",
  whatsapp_enviado: "Envió un WhatsApp",
  lista_whatsapp_enviado: "Salió un mensaje de una lista",
  lista_a_la_cola: "Puso los mensajes de una lista en la cola de envío",
  lista_borrada: "Borró una lista",
  cola_en_pausa: "La cola de envío se frenó",
  cola_sigue: "La cola de envío siguió",
  cola_cancelada: "Canceló lo que quedaba en la cola de envío",
  respuesta_automatica: "Salió una respuesta automática",
  respuesta_por_regla: "Salió una respuesta por una regla",
  correccion_por_regla: "Salió una corrección por una regla",
  sticker_por_regla: "Salió un sticker por una regla",
  sticker_enviado: "Envió un sticker",
  gif_enviado: "Envió un GIF",
  reaccion_enviada: "Envió una reacción",
  mensaje_editado: "Editó un mensaje enviado",
  mensaje_borrado_para_todos: "Borró un mensaje para todos",
  rechazado_por_envio: "No salió: el envío está apagado",
  propuesta_aceptada: "Aceptó una propuesta de Claude",
  propuesta_descartada: "Descartó una propuesta de Claude",
  propuesta_descartada_sin_lectura: "Se quitó una propuesta de un chat que Claude ya no lee",
  propuesto_resuelto: "Decidió un chat propuesto como de trabajo",
  claude_pide_archivo: "Claude pidió bajar un archivo de un chat",
  cuenta_correo_borrada: "Borró una cuenta de correo",
  numero_whatsapp_borrado: "Borró un número de WhatsApp",
  whatsapp_borrado_todo: "Borró todo WhatsApp",
  correos_borrados: "Borró correos",
  chat_borrado: "Borró un chat",
  // 0.4.2 clave
  clave_puesta: "Puso la clave para abrir BuildDesk",
  clave_cambiada: "Cambió la clave para abrir BuildDesk",
  clave_quitada: "Quitó la clave para abrir BuildDesk",
  clave_windows: "Confirmó con Windows para poner otra clave",
  clave_espera: "Cinco intentos con la clave equivocada: BuildDesk hizo esperar",
  // 0.4.3
  clave_para_todas: "Una clave guardada ahora sirve en todas las cuentas de Windows del PC",
};
const QUIEN_AUDITORIA = { usuario: "Usted", claude: "Claude", servicio: "BuildDesk", tablero: "BuildDesk", correo: "Correo", whatsapp: "WhatsApp" };
const VISTAS_AUDITORIA = [
  ["todo", "Todo", () => true],
  ["usted", "Lo que hizo usted", (l) => l.actor === "usuario"],
  ["claude", "Lo que hizo Claude", (l) => l.actor === "claude"],
  ["envios", "Lo que salió", (l) => /enviad|respuesta_|_por_regla|reaccion|editado|borrado_para_todos/.test(l.accion)],
  ["buildDesk", "BuildDesk", (l) => !["usuario", "claude"].includes(l.actor)],
];

async function verAuditoria() {
  const a = (verAuditoria.estado ||= { vista: "todo", q: "" });
  const lineas = await pedir("auditoria", { limite: 1000 });
  if (estado.vista !== "sis-auditoria") return;
  subtitulo(`${lineas.length >= 1000 ? "Las 1000 más recientes" : `${lineas.length} línea(s)`}`);
  const pintar = () => {
    const f = VISTAS_AUDITORIA.find(([k]) => k === a.vista)[2];
    const q = sinAcentos(a.q); // marco.js
    const que = (l) => QUE_AUDITORIA[l.accion] || l.accion.replaceAll("_", " ");
    const vistas = lineas.filter(f).filter((l) => !q || sinAcentos(`${que(l)} ${l.detalle || ""} ${QUIEN_AUDITORIA[l.actor] || l.actor}`).includes(q));
    $("au-tabla").innerHTML = vistas.length
      ? `<table><thead><tr><th>Cuándo</th><th class="au-quien">Quién</th><th>Qué</th><th>Detalle</th></tr></thead><tbody>${vistas
          .map((l) => `<tr><td class="small" style="white-space:nowrap" title="${esc(l.fecha)}">${esc(fechaLarga(l.fecha))}</td><td class="au-quien">${l.actor === "claude" ? `<span class="spark">✳</span> ` : ""}${esc(QUIEN_AUDITORIA[l.actor] || l.actor)}</td><td>${esc(que(l))}</td><td class="small muted">${esc(l.detalle || "")}</td></tr>`)
          .join("")}</tbody></table>`
      : `<div class="empty">${ico("hecho")}<b>Nada aquí</b>${a.q ? `<span>Con «${esc(a.q)}» no hay nada.</span>` : ""}</div>`;
    document.querySelectorAll("[data-au-vista]").forEach((b) => b.classList.toggle("on", b.dataset.auVista === a.vista));
  };
  $("vista").innerHTML = `
    <div class="card sinpad">
      <div class="card-cab"><h2>Lo que quedó anotado</h2><span class="faint small">Nadie puede cambiar ni borrar esta lista, tampoco BuildDesk. No guarda textos de mensajes ni claves.</span></div>
      <div style="padding:10px 16px 0">
        <div class="dt-views">${VISTAS_AUDITORIA.map(([k, n, f]) => `<button data-au-vista="${k}">${esc(n)}<span class="n">${lineas.filter(f).length}</span></button>`).join("")}</div>
        <div class="dt-bar"><input id="au-buscar" placeholder="Buscar en lo anotado" value="${esc(a.q)}" autocomplete="off"></div>
      </div>
      <div class="dtw au-tabla" id="au-tabla"></div>
    </div>`;
  document.querySelectorAll("[data-au-vista]").forEach((b) =>
    b.addEventListener("click", () => {
      a.vista = b.dataset.auVista;
      pintar();
    })
  );
  $("au-buscar").addEventListener("input", (e) => {
    a.q = e.target.value;
    pintar();
  });
  pintar();
}
