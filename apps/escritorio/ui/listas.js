// Listas para escribirle a muchos (paso 4.7d): documentos → tabla que arma Claude → revisión → camino → mensajes
// aprobados (desde la 3.8 salen con «Enviar poco a poco» por la cola de envío, o se copian a mano) → respuestas y cuadro. Lo hace la app (datos::listas); aquí solo se muestra.
// Usa lo de app.js (pedir, esc, ico, vacio, cajon, aviso, fallo, copiarTexto, conConfirmacion, abrir, fechaCorta).
"use strict";

vistas.listas = verListas;

const caminoNombre = { chat: "Chat que ya existe", correo_existente: "Correo que ya existe", correo: "Correo del documento", whatsapp: "WhatsApp nuevo", llamar: "Llamar", sin_camino: "Sin cómo escribirle" };
const ordenNombre = { existente: "El chat o correo que ya existe", correo: "El correo del documento", whatsapp: "Un chat nuevo de WhatsApp (si su número tiene)", llamar: "Llamar" };
const estadoFila = { por_revisar: ["GRIS", "Por revisar"], listo: ["AZUL", "Listo para enviar"], enviado: ["P2", "Enviado"], respondio: ["OK", "Respondió"], descartado: ["GRIS", "Descartado"] };
let listaAbierta = null;
// Versión 3.8: cómo va cada fila en la cola de envío («Enviar poco a poco»); reemplaza «Listo para enviar» mientras
// espera o sale, y explica qué hacer si quedó en duda o no salió.
const estadoCola = {
  en_cola: ["AZUL", "En cola", "Espera su turno en la cola de envío (Configuración → Envío)."],
  enviando: ["P2", "Enviando", "Está saliendo ahora."],
  dudoso: ["P2", "¿Salió?", "BuildDesk se cerró mientras salía: mire el chat o Enviados y dígalo en Configuración → Envío."],
  fallo: ["MAL", "No salió", "No salió: en Configuración → Envío puede volver a ponerlo en la cola."],
};
const enLaCola = (v, f) => ["en_cola", "enviando", "dudoso"].includes(v.cola[f.id]?.estado);
// N.º 537: mientras su mensaje sale o está en duda, la fila no se cambia ni se aprueba ni se marca enviada a mano.
const enDuda = (v, f) => ["enviando", "dudoso"].includes(v.cola[f.id]?.estado);
function pillFila(v, f) {
  const c = v.cola[f.id];
  if (c && f.estado === "listo" && estadoCola[c.estado]) {
    const [color, texto, ayuda] = estadoCola[c.estado];
    return `<span class="pill ${color}" title="${esc(c.estado === "fallo" && c.error ? c.error : ayuda)}">${texto}</span>`;
  }
  if (c?.estado === "enviado" && f.estado === "enviado") return `<span class="pill P2" title="Salió por la cola de envío">Enviado</span>`;
  return `<span class="pill ${estadoFila[f.estado][0]}">${estadoFila[f.estado][1]}</span>`;
}

async function verListas() {
  if (listaAbierta) return verLista(listaAbierta);
  const ls = await pedir("listas");
  subtitulo("Cotizaciones o candidatos: Claude lee los documentos y arma la tabla; usted revisa y aprueba");
  $("vista").innerHTML = `
    <div class="card mb"><div class="row"><p class="small muted grow" style="margin:0">Cree una lista, agréguele documentos (cotizaciones viejas, hojas de vida, un Excel) y Claude arma una tabla con una fila por persona o empresa. Nada sale sin usted: los mensajes se aprueban y salen con «Enviar poco a poco» (de a uno, en horario) o se copian a mano. También puede pedirle una lista al Claude principal. Los datos de las personas quedan solo en este PC.</p>
      <button class="btn primary" id="l-nueva">Nueva lista</button></div></div>
    <div class="card sinpad">${ls.length ? `<table><thead><tr><th>Lista</th><th>Para qué</th><th>Filas</th><th>Estado</th><th>Creada</th></tr></thead><tbody>
      ${ls.map((l) => `<tr class="clic" data-lista="${esc(l.id)}" style="cursor:pointer"><td><b>${esc(l.nombre)}</b></td><td class="small">${esc(l.para_que)}</td><td>${l.filas}</td><td>${l.revisada ? `<span class="pill OK">Revisada</span>` : `<span class="pill P3">Por revisar</span>`}</td><td class="small">${esc(fechaCorta(l.creada))}</td></tr>`).join("")}
    </tbody></table>` : vacio("reglas", "Todavía no hay listas", "Toque «Nueva lista» para empezar.")}</div>`;
  $("l-nueva").addEventListener("click", formularioLista);
  document.querySelectorAll("[data-lista]").forEach((t) => t.addEventListener("click", () => verLista(t.dataset.lista)));
}

// Lo de la etiqueta Personal nunca entra a una lista (el programa también lo rechaza).
const sinPersonal = (ets) => ets.filter((e) => e.nombre.trim().toLowerCase() !== "personal");

async function formularioLista() {
  const [modelos, etiquetas] = await Promise.all([pedir("modelos_lista"), pedir("etiquetas")]);
  cajon(
    "Nueva lista",
    `<label class="small">Nombre</label><input id="ln-nombre" placeholder="Actualizar cotizaciones de concreto" style="width:100%">
     <label class="small mt">Para qué es</label><textarea id="ln-para" rows="2" style="width:100%" placeholder="Pedir precio actualizado de concreto de 3000 psi para la obra X"></textarea>
     <label class="small mt">Etiqueta de la lista (los chats y correos de la lista quedan con ella)</label>
     <select id="ln-etiqueta" style="width:100%">${sinPersonal(etiquetas).map((e) => `<option value="${esc(e.id)}">${esc(e.nombre)}</option>`).join("")}<option value="">Una nueva…</option></select>
     <input id="ln-etiqueta-nueva" placeholder="Nombre de la etiqueta nueva" style="width:100%;margin-top:6px">
     <label class="small mt">Qué quiere saber de cada uno</label>
     <select id="ln-modelo" style="width:100%">${modelos.map((m) => `<option value="${esc(m.id)}">${esc(m.nombre)}</option>`).join("")}</select>
     <label class="small mt">Columnas (una por renglón; puede cambiarlas). Siempre van nombre, contacto, teléfonos, correos y de qué archivo salió.</label>
     <textarea id="ln-columnas" rows="6" style="width:100%"></textarea>
     <div class="row mt"><span class="grow"></span><button class="btn primary" id="ln-crear">Crear lista</button></div>`
  );
  const poner = () => ($("ln-columnas").value = (modelos.find((m) => m.id === $("ln-modelo").value)?.columnas || []).join("\n"));
  const etiquetaNueva = () => ($("ln-etiqueta-nueva").style.display = $("ln-etiqueta").value ? "none" : "");
  $("ln-modelo").addEventListener("change", poner);
  $("ln-etiqueta").addEventListener("change", etiquetaNueva);
  poner();
  etiquetaNueva();
  $("ln-crear").addEventListener("click", async () => {
    try {
      const id = await pedir("crear_lista", {
        nombre: $("ln-nombre").value,
        para_que: $("ln-para").value,
        etiqueta: $("ln-etiqueta").value || $("ln-etiqueta-nueva").value,
        modelo: $("ln-modelo").value,
        columnas: $("ln-columnas").value.split("\n"),
      });
      cerrarCajon();
      verLista(id);
    } catch (e) {
      fallo(e);
    }
  });
}

// Corre un comando con el botón apagado mientras trabaja; al final vuelve a pintar la lista. Mientras corre, la lista
// no se pone al día sola.
let listaOcupada = 0;
async function pedirParaLista(boton, comando, datos, hecho) {
  if (boton) boton.disabled = true;
  listaOcupada++;
  try {
    const r = await pedir(comando, datos);
    if (hecho) aviso(hecho(r));
  } catch (e) {
    fallo(e);
  } finally {
    listaOcupada--;
    // Los mensajes que el usuario estaba cambiando en otras filas no se pierden.
    if (listaAbierta) await refrescarLista((boton && Object.values(boton.dataset)[0]) ?? "");
  }
}

// Versión 3.8 (n.º 536): la lista abierta se pone al día sola cada 10 s (los mensajes nuevos del agente, cómo va cada
// fila en la cola) sin perder lo que el usuario está escribiendo o marcando: lo cambiado y sin guardar, dónde estaba el
// cursor y hasta dónde había bajado se ponen otra vez después de pintar. Después de un botón (`deLaFila`: la fila
// del botón) solo se guardan los mensajes que se estaban cambiando en las otras filas.
const claveCampo = (el) => el.id || Object.entries(el.dataset).map(([k, v]) => `${k}=${v}`).join("&");
async function refrescarLista(deLaFila) {
  const vista = $("vista");
  const despuesDeBoton = deLaFila !== undefined;
  const cambiados = [...vista.querySelectorAll(despuesDeBoton ? "textarea[data-mensaje]" : "input, textarea")]
    .filter((el) => !despuesDeBoton || el.dataset.mensaje !== deLaFila)
    .filter((el) => (el.type === "checkbox" ? el.checked !== el.defaultChecked : el.value !== el.defaultValue))
    .map((el) => ({ clave: claveCampo(el), valor: el.value, marcado: el.checked }));
  const foco = vista.contains(document.activeElement) ? document.activeElement : null;
  const enFoco = !despuesDeBoton && foco && { clave: claveCampo(foco), desde: foco.selectionStart, hasta: foco.selectionEnd };
  const scrolls = [document.scrollingElement, vista, vista.parentElement].filter(Boolean).map((el) => [el, el.scrollTop]);
  await verLista(listaAbierta);
  const campo = (clave) => [...vista.querySelectorAll("input, textarea")].find((el) => claveCampo(el) === clave);
  for (const c of cambiados) {
    const el = campo(c.clave);
    if (!el) continue;
    if (el.type === "checkbox") el.checked = c.marcado;
    else el.value = c.valor;
  }
  if (enFoco) {
    const el = campo(enFoco.clave);
    if (el) {
      el.focus({ preventScroll: true });
      try {
        el.setSelectionRange(enFoco.desde, enFoco.hasta);
      } catch {
        // Los campos sin cursor (casillas) no tienen selección.
      }
    }
  }
  scrolls.forEach(([el, y]) => (el.scrollTop = y));
}
setInterval(() => {
  if (estado.vista !== "listas" || !listaAbierta || listaOcupada || document.visibilityState !== "visible") return;
  if (!$("vista").querySelector("#l-volver") || (typeof confirmando !== "undefined" && confirmando)) return;
  listaOcupada++;
  refrescarLista()
    .catch(() => {})
    .finally(() => listaOcupada--);
}, 10000);

async function verLista(id) {
  listaAbierta = id;
  let v, cola;
  try {
    [v, cola] = await Promise.all([pedir("ver_lista", { id }), pedir("cola_filas_lista", { listaId: id }).catch(() => ({}))]);
  } catch (e) {
    listaAbierta = null;
    throw e;
  }
  v.cola = cola || {};
  subtitulo(v.para_que);
  const activas = v.filas.filter((f) => f.estado !== "descartado");
  const ocupado = v.trabajando ? "disabled" : "";
  const revisada = !!v.revisada;
  $("vista").innerHTML = `
    <div class="row mb"><button class="btn" id="l-volver">← Todas las listas</button><h2 class="grow" style="margin:0">${esc(v.nombre)}</h2>
      <span class="pill AZUL" title="Etiqueta de la lista">${esc(v.etiqueta ?? "(etiqueta borrada)")}</span>
      <button class="btn" id="l-claude" ${v.etiqueta ? "" : "disabled"} title="El Claude de la etiqueta de la lista">${ico("propuestas")}Claude de esta lista</button>
      <button class="btn peligro" id="l-borrar" ${ocupado}>Borrar lista</button></div>
    ${v.trabajando ? `<div class="info mb">Claude está trabajando en esta lista. Puede seguir usando BuildDesk; vuelva en un momento.</div>` : ""}
    ${bloqueAgente(v)}

    <div class="card mb"><h2>1. Documentos</h2>
      <div class="row wrap">
        <button class="btn" id="l-carpetas" ${ocupado}>${ico("archivo")}Agregar carpetas…</button>
        <button class="btn" id="l-archivos" ${ocupado}>${ico("clip")}Agregar archivos…</button>
        <select id="l-etiqueta"><option value="">De una etiqueta…</option></select>
        <input id="l-palabras" placeholder="Palabras (opcional): cotización concreto" style="min-width:220px">
        <button class="btn" id="l-adjuntos" ${ocupado} title="Claude escoge, entre los adjuntos de sus correos y chats de trabajo, los que sirven para esta lista">Que Claude busque en adjuntos</button>
      </div>
      <p class="small faint">Se copian a BuildDesk (la lista no depende de la carpeta original). PDF, Word, Excel, PowerPoint y texto los lee el programa; fotos y PDF escaneados, Claude como imagen.</p>
      ${v.archivos.length ? `<table><thead><tr><th>Archivo</th><th>De dónde</th><th>Fecha</th><th>Leído</th></tr></thead><tbody>
        ${v.archivos.map((a) => `<tr><td>${esc(a.nombre)}</td><td class="small">${esc(a.de_donde)}</td><td class="small">${esc(a.fecha || "")}</td><td>${a.error ? `<span class="pill MAL" title="${esc(a.error)}">No se pudo</span> <span class="small">${esc(a.error)}</span>` : a.leido ? `<span class="pill OK">Sí</span>` : `<span class="pill GRIS">Falta</span>`}</td></tr>`).join("")}
      </tbody></table>` : ""}
      ${v.leyendo ? `<div class="info mt">El Claude principal agregó documentos: BuildDesk los está leyendo. Las personas y empresas que traigan aparecen en la tabla, por revisar.</div>` : v.leer_resultado ? `<p class="small muted mt">Última lectura pedida por el Claude principal: ${esc(v.leer_resultado)}</p>` : ""}
      <div class="row mt"><span class="grow"></span><button class="btn primary" id="l-leer" ${v.sin_leer && !v.trabajando && !v.leyendo ? "" : "disabled"}>Leer ${v.sin_leer} documento(s) con Claude</button></div>
    </div>

    <div class="card mb"><h2>2. La tabla (${activas.length} de ${v.filas.length} para escribirles)</h2>
      ${v.propuesta ? `<div class="info mb"><b>Quién encaja mejor (propuesta de Claude):</b><div style="white-space:pre-wrap">${esc(v.propuesta)}</div></div>` : ""}
      <p class="small muted">Corrija, quite o junte filas y desmarque a quien no le va a escribir. Lo dudoso está marcado. ${revisada ? "" : "<b>Nada sigue hasta marcarla «Revisada».</b>"}</p>
      <div style="overflow:auto">${tablaFilas(v)}</div>
      <div class="row mt wrap"><button class="btn" id="l-juntar">Juntar las seleccionadas</button><button class="btn" id="l-agregar-fila">Agregar una fila</button><span class="grow"></span>
        ${revisada ? `<span class="pill OK">Revisada</span><button class="btn sm" id="l-desrevisar">Volver a revisar</button>` : `<button class="btn primary" id="l-revisada" ${v.filas.length ? "" : "disabled"}>Marcar revisada</button>`}</div>
    </div>
    ${revisada ? seccionesRevisada(v) : ""}`;

  const vol = () => {
    listaAbierta = null;
    verListas();
  };
  $("l-volver").addEventListener("click", vol);
  // El Claude de la lista es el de su etiqueta (claude.js); se prende al crear la lista y aquí otra vez por si se apagó.
  $("l-claude").addEventListener("click", () =>
    pedir("claude_etiqueta", { etiqueta_id: v.etiqueta_id, prender: true }).then(() => abrirClaudeEtiqueta(v.etiqueta_id), fallo)
  );
  conConfirmacion($("l-borrar"), "¿Borrar? Toque otra vez", () =>
    pedir("borrar_lista", { id }).then((b) => {
      aviso(`Lista borrada: ${b.filas} filas y ${b.archivos} documentos.`);
      vol();
    }, fallo)
  );
  $("l-carpetas").addEventListener("click", (e) => pedirParaLista(e.currentTarget, "agregar_a_lista", { id, carpetas: true }, (r) => `Se copiaron ${r.copiados} documentos${r.saltados ? ` (${r.saltados} no sirven o son muy grandes)` : ""}.`));
  $("l-archivos").addEventListener("click", (e) => pedirParaLista(e.currentTarget, "agregar_a_lista", { id, carpetas: false }, (r) => `Se copiaron ${r.copiados} documentos${r.saltados ? ` (${r.saltados} no sirven o son muy grandes)` : ""}.`));
  pedir("etiquetas").then((ets) => {
    $("l-etiqueta").insertAdjacentHTML("beforeend", sinPersonal(ets).map((e) => `<option value="${esc(e.id)}">${esc(e.nombre)}</option>`).join(""));
  }, fallo);
  $("l-etiqueta").addEventListener("change", (e) => e.target.value && pedirParaLista(null, "agregar_etiqueta_lista", { id, etiqueta: e.target.value }, (n) => `${n} filas nuevas de esa etiqueta.`));
  $("l-adjuntos").addEventListener("click", (e) => {
    aviso("Claude está escogiendo adjuntos… puede tardar.");
    pedirParaLista(e.currentTarget, "buscar_adjuntos_lista", { id, palabras: $("l-palabras").value }, (r) => `Claude escogió ${r.copiados} adjuntos.`);
  });
  $("l-leer").addEventListener("click", (e) => {
    aviso("Claude está leyendo los documentos… puede tardar unos minutos.");
    pedirParaLista(e.currentTarget, "leer_lista", { id }, (r) => `Leídos ${r.archivos} documentos: ${r.filas_nuevas} filas nuevas${r.con_error ? `; ${r.con_error} no se pudieron leer` : ""}.`);
  });
  eventosTabla(v);
  $("l-juntar").addEventListener("click", (e) => {
    const filas = [...document.querySelectorAll("[data-sel]:checked")].map((c) => c.dataset.sel);
    pedirParaLista(e.currentTarget, "juntar_filas_lista", { id, filas }, () => "Filas juntas.");
  });
  $("l-agregar-fila").addEventListener("click", () => editarFila(v, null));
  if (revisada) {
    $("l-desrevisar").addEventListener("click", (e) => pedirParaLista(e.currentTarget, "revisada_lista", { id, si: false }));
    eventosRevisada(v);
  } else {
    $("l-revisada").addEventListener("click", (e) => pedirParaLista(e.currentTarget, "revisada_lista", { id, si: true }, () => "Revisada: se buscó a cada uno en sus chats y correos y se propuso el camino."));
  }
}

// Versión 3.8: el agente de la lista (lo despliega el Claude principal). Su resumen lo escribió un Claude que leyó a
// los proveedores: siempre escapado.
const estadoAgente = { en_fila: ["AZUL", "En fila"], trabajando: ["AZUL", "Trabajando"], espera_usuario: ["MAL", "Le pregunta algo"], terminado: ["OK", "Al día"], fallo: ["MAL", "Falló"], detenido: ["GRIS", "Detenido"] };
function bloqueAgente(v) {
  const cosas = v.por_cosas && v.columnas.length ? `<div class="small mt"><b>Se cotiza:</b> ${v.columnas.map((c) => esc(c)).join(" · ")}</div>` : "";
  if (!v.agente) return cosas ? `<div class="card mb">${cosas}</div>` : "";
  const [color, texto] = estadoAgente[v.agente.estado] || ["GRIS", v.agente.estado];
  return `<div class="card mb"><div class="row"><b class="grow">Agente de esta lista</b><span class="pill ${color}">${esc(texto)}</span></div>
    <p class="small muted">Escribe el mensaje de cada uno (usted los aprueba), lee las respuestas y llena el cuadro. Solo ve esta lista y nunca envía nada. Lo de cada proveedor que no contesta en 3 días hábiles vuelve con un recordatorio por aprobar.</p>
    ${v.agente.resumen ? `<div class="small" style="white-space:pre-wrap">${esc(v.agente.resumen)}</div>` : ""}${cosas}</div>`;
}

function tablaFilas(v) {
  if (!v.filas.length) return vacio("reglas", "La tabla está vacía", v.por_cosas ? "El Claude principal agrega a quiénes escribirles." : "Agregue documentos y toque «Leer con Claude».");
  // Versión 3.8: en una lista por cosas, las cosas no son datos de cada fila.
  v = v.por_cosas ? { ...v, columnas: [] } : v;
  const yaHay = (f) =>
    [f.chat_id ? `<span class="pill OK" title="${esc(f.chat_nombre || "")}">Ya hay chat</span>` : "", f.correo_existente ? `<span class="pill OK" title="${esc(f.correo_existente)}">Ya hay correos</span>` : "", f.whatsapp ? `<span class="pill AZUL">Tiene WhatsApp</span>` : f.whatsapp === "" ? `<span class="pill GRIS">Sin WhatsApp</span>` : ""].join(" ");
  return `<table><thead><tr><th title="Para juntar">Sel.</th><th title="Escribirle">Escribirle</th><th>Nombre</th><th>Teléfonos</th><th>Correos</th>${v.columnas.map((c) => `<th>${esc(c)}</th>`).join("")}<th>De dónde</th>${v.revisada ? "<th>Ya hay</th><th>Camino</th><th>Estado</th>" : ""}<th></th></tr></thead><tbody>
    ${v.filas.map((f) => `<tr ${f.estado === "descartado" ? `style="opacity:.55"` : ""}>
      <td><input type="checkbox" data-sel="${esc(f.id)}"></td>
      <td><input type="checkbox" data-escribir="${esc(f.id)}" ${f.estado === "descartado" ? "" : "checked"}></td>
      <td style="min-width:150px"><b>${esc(f.nombre)}</b>${f.contacto ? `<div class="small muted">${esc(f.contacto)}</div>` : ""}${f.dudoso ? `<div><span class="pill MAL" title="${esc(f.dudoso)}">Dudoso</span> <span class="small">${esc(f.dudoso)}</span></div>` : ""}</td>
      <td class="small" style="white-space:nowrap">${f.telefonos.map((t) => esc(t)).join("<br>")}</td>
      <td class="small">${f.correos.map((c) => esc(c)).join("<br>")}</td>
      ${v.columnas.map((c) => `<td class="small">${esc(f.datos[c] || "")}</td>`).join("")}
      <td class="small faint" style="min-width:140px">${esc(f.origen)}</td>
      ${v.revisada ? `<td>${yaHay(f)}</td><td><select data-camino="${esc(f.id)}" ${enDuda(v, f) ? "disabled" : ""}>${["", "chat", "correo_existente", "correo", "whatsapp", "llamar"].filter((c) => c !== "whatsapp" || f.numero_whatsapp || (f.camino_propio && f.camino === "whatsapp")).map((c) => `<option value="${c}" ${(f.camino_propio ? f.camino : "") === c ? "selected" : ""}>${c ? esc(caminoNombre[c]) : `Automático: ${esc(caminoNombre[f.camino || "sin_camino"])}`}</option>`).join("")}</select>${destinoFila(f)}</td><td>${pillFila(v, f)}</td>` : ""}
      <td style="white-space:nowrap"><button class="btn sm" data-editar="${esc(f.id)}">Corregir</button> <button class="btn sm" data-quitar="${esc(f.id)}" ${enDuda(v, f) ? "disabled title=\"Primero responda «¿Salió?» en Configuración → Envío\"" : ""}>Quitar</button></td></tr>`).join("")}
  </tbody></table>`;
}

// Versión 3.8 (n.º 554 y 555): a los números nuevos (sin chat) se les escribe desde un número suyo: con uno solo, ese;
// con varios, el que escoja aquí antes de «Enviar poco a poco». Y el aviso de escribirle a muchos números nuevos.
function saleDesde(v) {
  const nuevos = v.filas.filter((f) => f.camino === "whatsapp" && !["descartado", "respondio"].includes(f.estado)).length;
  if (!nuevos) return "";
  const n = (x) => `+${esc(x)}`;
  const cual = !v.numeros_propios.length
    ? `<span class="pill MAL">No hay ningún número suyo vinculado</span> <span class="small">(Configuración → WhatsApp)</span>`
    : v.numeros_propios.length === 1
      ? `<b>${n(v.numeros_propios[0])}</b>`
      : `<select id="l-sale-desde"><option value="">Escoja desde cuál…</option>${v.numeros_propios.map((x) => `<option value="${esc(x)}" ${v.sale_desde === x ? "selected" : ""}>${n(x)}</option>`).join("")}</select>${v.sale_desde ? "" : ` <span class="pill MAL">Escójalo antes de enviar</span>`}`;
  return `<div class="row wrap mt"><span class="small">A ${nuevos === 1 ? "un número nuevo" : `${nuevos} números nuevos`} (sin chat) se les escribe desde:</span> ${cual}</div>
    <p class="small muted">Escribirle a muchos números nuevos el mismo día puede hacer que WhatsApp bloquee el número; la cola los espacia. El primer mensaje dice quién escribe y por qué (va en «Quién escribe»).</p>`;
}

// N.º 533: el número o la dirección exacta a la que sale su mensaje (o que no hay a dónde).
function destinoFila(f) {
  if (!f.camino || f.camino === "llamar") return "";
  return f.destino ? `<div class="small muted" title="Su mensaje sale a esto">→ ${esc(f.destino)}</div>` : `<div class="small"><span class="pill MAL" title="Corrija el teléfono o el correo, o escoja otro camino">Sin a dónde enviarlo</span></div>`;
}

function eventosTabla(v) {
  document.querySelectorAll("[data-escribir]").forEach((c) => c.addEventListener("change", () => pedirParaLista(null, "escoger_fila_lista", { fila: c.dataset.escribir, escribirle: c.checked })));
  document.querySelectorAll("[data-editar]").forEach((b) => b.addEventListener("click", () => editarFila(v, v.filas.find((f) => f.id === b.dataset.editar))));
  document.querySelectorAll("[data-quitar]").forEach((b) => conConfirmacion(b, "¿Quitar?", () => pedirParaLista(b, "quitar_fila_lista", { fila: b.dataset.quitar })));
  document.querySelectorAll("[data-camino]").forEach((s) => s.addEventListener("change", () => pedirParaLista(null, "camino_fila_lista", { fila: s.dataset.camino, camino: s.value })));
}

function editarFila(v, f) {
  v = v.por_cosas ? { ...v, columnas: [] } : v;
  const campo = (id, rotulo, valor) => `<label class="small mt">${esc(rotulo)}</label><input id="${id}" value="${esc(valor || "")}" style="width:100%">`;
  cajon(
    f ? "Corregir fila" : "Agregar una fila",
    `${campo("lf-nombre", "Nombre (persona o empresa)", f?.nombre)}${campo("lf-contacto", "Persona de contacto", f?.contacto)}
     ${campo("lf-tel", "Teléfonos (separados por coma)", f?.telefonos.join(", "))}${campo("lf-correos", "Correos (separados por coma)", f?.correos.join(", "))}
     ${v.columnas.map((c, n) => campo(`lf-c${n}`, c, f?.datos[c])).join("")}
     ${campo("lf-dudoso", "Dudoso (vacío si ya está claro)", f?.dudoso)}
     <div class="row mt"><span class="grow"></span><button class="btn primary" id="lf-guardar">Guardar</button></div>`
  );
  $("lf-guardar").addEventListener("click", async () => {
    const datos = Object.fromEntries(v.columnas.map((c, n) => [c, $(`lf-c${n}`).value]));
    try {
      await pedir("guardar_fila_lista", { id: v.id, fila: f?.id || "", cambios: { nombre: $("lf-nombre").value, contacto: $("lf-contacto").value, telefonos: $("lf-tel").value, correos: $("lf-correos").value, datos, dudoso: $("lf-dudoso").value } });
      cerrarCajon();
      verLista(v.id);
    } catch (e) {
      fallo(e);
    }
  });
}

function seccionesRevisada(v) {
  const conMensaje = v.filas.filter((f) => f.mensaje && f.estado !== "descartado");
  const respondieron = v.filas.filter((f) => ["enviado", "respondio"].includes(f.estado));
  const recordar = v.filas.filter((f) => f.recordatorio);
  const llamar = v.filas.filter((f) => f.camino === "llamar" && f.estado !== "descartado");
  const envioApagado = !estado.envio;
  const porEncolar = v.filas.filter((f) => f.estado === "listo" && f.mensaje && ["chat", "whatsapp", "correo", "correo_existente"].includes(f.camino) && !enLaCola(v, f)).length;
  const enCola = v.filas.filter((f) => enLaCola(v, f)).length;
  return `
    <div class="card mb"><h2>3. Por dónde escribirle a cada uno</h2>
      <div class="row wrap mb">${Object.entries(v.por_camino).map(([c, n]) => `<span class="pill ${c === "sin_camino" ? "MAL" : "AZUL"}">${esc(caminoNombre[c] || c)}: ${n}</span>`).join(" ")}</div>
      <p class="small muted">En este orden (cámbielo con las flechas); en la tabla puede escoger otro camino para alguien. «WhatsApp nuevo» solo con un celular: lo propone si su número tiene WhatsApp (se mira sin escribirle, con un número suyo conectado; si no, queda sin revisar). Debajo de cada camino está el número o el correo exacto al que sale.</p>
      <ol id="l-orden">${v.caminos.map((c, n) => `<li class="row" style="margin:4px 0"><span class="grow">${esc(ordenNombre[c] || c)}</span><button class="btn sm" data-subir="${n}" ${n ? "" : "disabled"}>↑</button><button class="btn sm" data-bajar="${n}" ${n < v.caminos.length - 1 ? "" : "disabled"}>↓</button></li>`).join("")}</ol>
      <div class="row"><span class="grow"></span><button class="btn" id="l-buscar">Buscar otra vez en chats, correos y WhatsApp</button></div>
      ${llamar.length ? `<h3 class="mt">Para llamar</h3>${llamar.map((f) => `<div class="small">${esc(f.nombre)}: ${f.telefonos.map((t) => esc(t)).join(", ")}</div>`).join("")}` : ""}
    </div>

    <div class="card mb"><h2>4. Mensajes</h2>
      <label class="small">Quién escribe (su nombre y cargo, como firma)</label><input id="l-quien" value="${esc(v.quien_escribe)}" style="width:100%">
      <label class="small mt">Mensaje base (Claude lo adapta a cada uno: su nombre, de dónde salió su contacto y lo de su fila). Sin enlaces.</label>
      <textarea id="l-base" rows="5" style="width:100%">${esc(v.mensaje_base)}</textarea>
      <div class="row wrap mt"><button class="btn" id="l-guardar-base">Guardar</button><button class="btn" id="l-base-claude" ${v.trabajando ? "disabled" : ""}>Pedirle el mensaje base a Claude</button><span class="grow"></span><button class="btn primary" id="l-adaptar" ${v.trabajando ? "disabled" : ""}>Que Claude adapte cada mensaje</button></div>
      ${saleDesde(v)}
      ${conMensaje.length ? `<div class="row mt"><span class="small muted grow">${envioApagado ? "El envío está apagado: lo que ponga en la cola espera hasta que se prenda. También puede copiar cada mensaje, enviarlo a mano y tocar «Ya lo envié»." : "«Enviar poco a poco» manda los aprobados de a uno, con pausas y en horario. También puede copiar cada mensaje y enviarlo a mano."}${enCola ? ` <a href="#" id="l-ver-cola">${enCola} en la cola: ver cómo va</a>` : ""}</span><button class="btn" id="l-aprobar-todos">Aprobar todos</button><button class="btn primary" id="l-poco-a-poco" data-faltan="${porEncolar}" ${porEncolar ? "" : "disabled"} title="${porEncolar ? `Pone en la cola ${porEncolar === 1 ? "el aprobado" : `los ${porEncolar} aprobados`}` : "No hay mensajes aprobados que falten por poner en la cola"}">${ico("enviar")}Enviar poco a poco</button></div>
        ${conMensaje.map((f) => `<div class="card mt" style="padding:10px 12px"><div class="row"><b class="grow">${esc(f.nombre)}</b><span class="small muted">${esc(caminoNombre[f.camino || "sin_camino"])}${f.destino ? `: <b>${esc(f.destino)}</b>` : ""}</span>${f.camino && f.camino !== "llamar" && !f.destino ? `<span class="pill MAL" title="Corrija el teléfono o el correo, o escoja otro camino">Sin a dónde enviarlo</span>` : ""}${pillFila(v, f)}</div>
          <textarea data-mensaje="${esc(f.id)}" rows="4" style="width:100%;margin-top:6px" ${["enviado", "respondio"].includes(f.estado) || enDuda(v, f) ? "disabled" : ""}>${esc(f.mensaje)}</textarea>
          ${enDuda(v, f) ? `<div class="small mt">Este mensaje se está enviando o quedó en duda: no se puede cambiar hasta responder «¿Salió?» en <a href="#" data-ver-cola>Configuración → Envío</a>.</div>` : ""}
          <div class="row wrap">${f.estado === "por_revisar" && !enDuda(v, f) ? `<button class="btn sm" data-guardar-msj="${esc(f.id)}">Guardar cambio</button><button class="btn sm primary" data-aprobar="${esc(f.id)}">Aprobar</button>` : ""}
            <button class="btn sm" data-copiar="${esc(f.id)}">Copiar</button>
            ${f.estado === "listo" && !enLaCola(v, f) ? `<button class="btn sm" data-enviado="${esc(f.id)}">Ya lo envié</button>` : ""}
            ${f.enviado ? `<span class="small faint">Enviado ${esc(fechaCorta(f.enviado))}</span>` : ""}</div></div>`).join("")}` : ""}
    </div>

    <div class="card mb"><h2>5. Respuestas y cuadro comparativo</h2>
      <p class="small muted">Lo que respondan por esos chats y correos queda unido a su fila; Claude saca ${v.por_cosas ? "el precio y el plazo de cada cosa" : v.campos_respuesta.length ? esc(v.campos_respuesta.join(", ").toLowerCase()) : "lo importante"}.</p>
      <div class="row wrap"><button class="btn" id="l-respuestas" ${v.trabajando || !respondieron.length ? "disabled" : ""}>Leer las respuestas con Claude</button><span class="grow"></span><button class="btn" id="l-cuadro">${ico("exportar")}Sacar el cuadro a Excel (CSV)</button></div>
      ${respondieron.length ? `<div style="overflow:auto"><table class="mt"><thead><tr><th>Nombre</th>${v.campos_respuesta.map((c) => `<th>${esc(c)}</th>`).join("")}<th>Resumen</th><th>Estado</th></tr></thead><tbody>
        ${respondieron.map((f) => `<tr><td style="min-width:150px">${esc(f.nombre)}</td>${v.campos_respuesta.map((c) => `<td>${esc(f.respuesta[c] || "")}</td>`).join("")}<td class="small">${esc(f.respuesta.resumen || "")}</td><td><span class="pill ${estadoFila[f.estado][0]}">${estadoFila[f.estado][1]}</span></td></tr>`).join("")}
      </tbody></table></div>` : `<div class="small faint mt">Todavía no le ha escrito a nadie.</div>`}
      ${recordar.length ? `<h3 class="mt">Sin respuesta en 3 días hábiles: recordatorio propuesto</h3>${recordar.map((f) => `<div class="row mt" style="align-items:flex-start"><div class="grow"><b>${esc(f.nombre)}</b><div class="small" style="white-space:pre-wrap">${esc(f.recordatorio)}</div></div><button class="btn sm" data-recordar="${esc(f.id)}">Copiar</button></div>`).join("")}` : ""}
    </div>`;
}

function eventosRevisada(v) {
  const id = v.id;
  const mover = (n, a) => {
    const orden = [...v.caminos];
    [orden[n], orden[a]] = [orden[a], orden[n]];
    pedirParaLista(null, "caminos_lista", { id, orden });
  };
  document.querySelectorAll("[data-subir]").forEach((b) => b.addEventListener("click", () => mover(+b.dataset.subir, +b.dataset.subir - 1)));
  document.querySelectorAll("[data-bajar]").forEach((b) => b.addEventListener("click", () => mover(+b.dataset.bajar, +b.dataset.bajar + 1)));
  $("l-buscar").addEventListener("click", (e) => pedirParaLista(e.currentTarget, "buscar_otra_vez_lista", { id }, () => "Listo: se buscó otra vez."));
  const guardarBase = () => pedir("mensaje_base_lista", { id, quien: $("l-quien").value, base: $("l-base").value });
  $("l-guardar-base").addEventListener("click", () => guardarBase().then(() => aviso("Guardado."), fallo));
  $("l-base-claude").addEventListener("click", async (e) => {
    try {
      await guardarBase();
      aviso("Claude está escribiendo el mensaje base…");
      await pedirParaLista(e.currentTarget, "base_claude_lista", { id }, () => "Listo: revise el mensaje base y cámbielo si quiere.");
    } catch (err) {
      fallo(err);
    }
  });
  $("l-adaptar").addEventListener("click", async (e) => {
    try {
      await guardarBase();
      aviso("Claude está adaptando los mensajes… puede tardar.");
      await pedirParaLista(e.currentTarget, "adaptar_lista", { id }, (n) => `${n} mensajes listos para revisar y aprobar.`);
    } catch (err) {
      fallo(err);
    }
  });
  // N.º 536: se aprueba lo que el usuario vio ({fila: texto mostrado}); lo que cambió mientras tanto no se aprueba. Un
  // mensaje cambiado a mano y sin guardar no entra en «Aprobar todos»; con «Aprobar» se guarda y se aprueba ese texto.
  const textoDe = (fila) => document.querySelector(`[data-mensaje="${fila}"]`);
  const sinGuardar = (fila) => textoDe(fila) && textoDe(fila).value !== textoDe(fila).defaultValue;
  const dichoAprobado = (r, extra = "") =>
    `${r.aprobados === 0 ? "Ninguno aprobado" : r.aprobados === 1 ? "Un mensaje aprobado" : `${r.aprobados} mensajes aprobados`}.${r.cambiaron ? ` ${r.cambiaron === 1 ? "Un mensaje cambió" : `${r.cambiaron} mensajes cambiaron`} mientras los miraba: revíselos.` : ""}${extra}`;
  $("l-aprobar-todos")?.addEventListener("click", (e) => {
    const porAprobar = v.filas.filter((f) => f.estado === "por_revisar" && f.mensaje && !enDuda(v, f));
    const listos = porAprobar.filter((f) => !sinGuardar(f.id));
    const sinG = porAprobar.length - listos.length;
    pedirParaLista(e.currentTarget, "aprobar_lista", { id, vistos: Object.fromEntries(listos.map((f) => [f.id, f.mensaje])) }, (r) =>
      dichoAprobado(r, sinG ? ` ${sinG === 1 ? "Uno tiene" : `${sinG} tienen`} cambios sin guardar: guárdelos o apruébelos uno por uno.` : "")
    );
  });
  document.querySelectorAll("[data-guardar-msj]").forEach((b) => b.addEventListener("click", () => pedirParaLista(b, "editar_mensaje_lista", { fila: b.dataset.guardarMsj, texto: textoDe(b.dataset.guardarMsj).value }, () => "Guardado.")));
  document.querySelectorAll("[data-aprobar]").forEach((b) =>
    b.addEventListener("click", async () => {
      const fila = b.dataset.aprobar;
      const f = v.filas.find((x) => x.id === fila);
      let texto = f.mensaje;
      if (sinGuardar(fila)) {
        texto = textoDe(fila).value.trim();
        try {
          await pedir("editar_mensaje_lista", { fila, texto });
        } catch (e) {
          return fallo(e);
        }
      }
      pedirParaLista(b, "aprobar_lista", { id, vistos: { [fila]: texto } }, (r) => (r.aprobados ? "Aprobado." : "Ese mensaje cambió mientras lo miraba: revíselo."));
    })
  );
  $("l-sale-desde")?.addEventListener("change", (e) => {
    if (e.target.value) pedirParaLista(null, "sale_desde_lista", { id, numero: e.target.value }, () => `Los números nuevos se escriben desde +${e.target.value}.`);
  });
  document.querySelectorAll("[data-ver-cola]").forEach((a) =>
    a.addEventListener("click", (e) => {
      e.preventDefault();
      estado.conf = "envio";
      ir("configuracion");
    })
  );
  document.querySelectorAll("[data-copiar]").forEach((b) =>
    b.addEventListener("click", () => {
      try {
        copiarTexto(document.querySelector(`[data-mensaje="${b.dataset.copiar}"]`).value);
        aviso("Copiado: péguelo en el chat o el correo.");
      } catch (e) {
        fallo(e);
      }
    })
  );
  // Versión 3.8: los aprobados («listo» con mensaje y camino) los manda la cola de envío, de a uno; ella marca cada
  // fila «Enviado» al salir.
  // N.º 546: el botón se apaga mientras responde (dos toques no ponen dos veces); los que no entran, con el porqué.
  $("l-poco-a-poco")?.addEventListener("click", async (e) => {
    const boton = e.currentTarget;
    boton.disabled = true;
    listaOcupada++;
    try {
      const r = await pedir("cola_encolar_lista", { listaId: id });
      const n = r.puestas;
      const fuera = r.fuera.length ? ` No entraron: ${r.fuera.map(([nombre, porque]) => `${nombre} (${porque})`).join("; ")}. Corríjalos o cópielos y envíelos a mano.` : "";
      aviso((n ? `${n === 1 ? "Uno quedó" : `${n} quedaron`} en la cola: BuildDesk los envía de a uno, con pausas${estado.envio ? "" : ", cuando se prenda el envío"}. Cada uno queda «Enviado» al salir.` : "Ninguno entró en la cola.") + fuera);
    } catch (err) {
      fallo(err);
    } finally {
      listaOcupada--;
      verLista(id);
    }
  });
  $("l-ver-cola")?.addEventListener("click", (e) => {
    e.preventDefault();
    estado.conf = "envio";
    ir("configuracion");
  });
  document.querySelectorAll("[data-enviado]").forEach((b) => b.addEventListener("click", () => pedirParaLista(b, "enviado_lista", { fila: b.dataset.enviado }, () => "Anotado: ahora se esperan sus respuestas.")));
  $("l-respuestas").addEventListener("click", (e) => {
    aviso("Claude está leyendo las respuestas…");
    pedirParaLista(e.currentTarget, "respuestas_lista", { id }, (n) => `${n} respuestas leídas.`);
  });
  $("l-cuadro").addEventListener("click", async () => {
    try {
      const ruta = await pedir("cuadro_lista", { id });
      aviso("Cuadro guardado en la carpeta de exportes.");
      abrir({ relativa: ruta });
    } catch (e) {
      fallo(e);
    }
  });
  document.querySelectorAll("[data-recordar]").forEach((b) =>
    b.addEventListener("click", () => {
      try {
        copiarTexto(v.filas.find((f) => f.id === b.dataset.recordar).recordatorio);
        aviso("Recordatorio copiado.");
      } catch (e) {
        fallo(e);
      }
    })
  );
}
