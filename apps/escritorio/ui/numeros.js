// Pasos 4.5a y 4.5b: los números propios de WhatsApp. Cada chat dice de qué número es (con filtro por número),
// un número desvinculado avisa con su botón para arreglarlo, y en Sistema se vuelve a vincular sin quitarlo.
// Usa lo de app.js (pedir, esc, estado…), que se carga después; todo esto se llama ya con la pantalla armada.

// Los números del motor (nombre, teléfono, cómo van). Vacío si el motor está apagado.
async function cargarNumeros() {
  const i = estado.inicio || (await pedir("inicio"));
  estado.numerosWa = i.whatsapp?.motor ? await pedir("motor_whatsapp") : [];
  return estado.numerosWa;
}

const numerosDe = (c) => (c.numeros ? c.numeros.split(",") : []);
const variosNumeros = () => (estado.numerosWa || []).length > 1;
function nombreNumero(tel) {
  const n = (estado.numerosWa || []).find((x) => x.numero === tel);
  return n ? n.nombre : `+${tel}`;
}

// La etiqueta del número de un chat (solo si hay más de uno; con uno solo no aporta nada).
const pillNumeros = (c) =>
  variosNumeros() ? numerosDe(c).map((t) => `<span class="pill GRIS" title="+${esc(t)}">${ico("whatsapp")}${esc(nombreNumero(t))}</span>`).join(" ") : "";

// El filtro por número: un <select> (vacío si hay un solo número).
const filtroNumero = (id, actual) =>
  variosNumeros()
    ? `<select id="${id}" style="padding:5px 6px" title="Ver solo los chats de un número"><option value="">Todos los números</option>${estado.numerosWa
        .filter((n) => n.numero)
        .map((n) => `<option value="${esc(n.numero)}" ${actual === n.numero ? "selected" : ""}>${esc(n.nombre)}</option>`)
        .join("")}</select>`
    : "";
// Un filtro que quedó de antes no esconde chats cuando ya no hay selector (queda un solo número).
const pasaNumero = (c, numero) => !numero || !variosNumeros() || numerosDe(c).includes(numero);

// En un chat con varios de sus números: desde cuál se escribe (la app pregunta, no escoge sola).
const escogerDesde = (c) =>
  numerosDe(c).length > 1
    ? `<select id="w-desde" title="En este chat están varios de sus números: escoja desde cuál sale"><option value="">¿Desde cuál número?</option>${numerosDe(c)
        .map((t) => `<option value="${esc(t)}">${esc(nombreNumero(t))}</option>`)
        .join("")}</select>`
    : "";

// Los números que dejaron de recibir (desvinculados o con la sesión abierta en otro programa), con su arreglo.
const malos = () => (estado.numerosWa || []).filter((n) => n.fase === "desvinculado" || n.fase === "reemplazado");
function avisoNumeros() {
  return malos()
    .map((n) => {
      const vincular = n.fase === "desvinculado";
      return `<div class="error mb row" style="white-space:normal">${ico("alerta")}<span class="grow">El WhatsApp <b>${esc(n.nombre)}</b> ${vincular ? "quedó desvinculado" : "se abrió en otro programa"}: lo nuevo de ese número no está llegando. Lo ya guardado sigue aquí.</span><button class="btn sm primary" data-arreglar="${esc(n.id)}" data-borrar="${vincular}">${vincular ? "Volver a vincular" : "Volver a conectar"}</button></div>`;
    })
    .join("");
}

// «Volver a vincular» o «Volver a conectar»: se pide y se va a Sistema › WhatsApp, donde sale el QR.
async function arreglarNumero(id, borrar) {
  try {
    await pedir("reiniciar_numero", { id, borrar });
    await irSistema("whatsapp");
    alDia();
  } catch (e) {
    fallo(e);
  }
}
function engancharArreglos(raiz) {
  raiz.querySelectorAll("[data-arreglar]").forEach((b) => b.addEventListener("click", () => arreglarNumero(b.dataset.arreglar, b.dataset.borrar === "true")));
}

// Paso a paso al vincular: esperando el código, vinculado, recibiendo el historial, listo. Se quita solo dos
// minutos después de que el historial deja de llegar.
const historialVisto = {};
function conPasos(m) {
  if (m.fase === "qr") return true;
  if (!m.historial) return false;
  const v = historialVisto[m.id];
  if (!v || v.n !== m.historial) historialVisto[m.id] = { n: m.historial, desde: Date.now() };
  return m.fase !== "conectado" || Date.now() - historialVisto[m.id].desde < 120000;
}
function pasosVinculo(m) {
  const vinculado = m.fase === "conectado" || (m.fase === "arrancando" && /vinculado/.test(m.detalle || ""));
  const pasos = [
    ["Esperando el celular: que lea el código QR o que escriba el código de 8 letras", m.fase === "qr", vinculado || m.fase === "conectado"],
    ["Vinculado", vinculado && m.fase !== "conectado", m.fase === "conectado"],
    [m.historial ? `Recibiendo el historial (${m.historial} mensajes hasta ahora; puede seguir unos minutos)` : "Recibiendo el historial", m.fase === "conectado" && !m.historial, m.fase === "conectado" && m.historial > 0],
    ["Listo: los mensajes llegan al momento", false, m.fase === "conectado"],
  ];
  return `<ol class="small pasos">${pasos.map(([t, ahora, hecho]) => `<li style="${hecho ? "color:var(--ok, #2E7D32)" : ahora ? "font-weight:600" : "opacity:.6"}">${hecho ? "✓ " : ""}${esc(t)}</li>`).join("")}</ol>`;
}

// Los dos botones de cada número en Sistema (versión 3.1): «Volver a vincular» (sesión nueva con un código
// nuevo; los chats se quedan) y «Borrar» (borrar.js).
function botonesNumero(m) {
  return `<button class="btn sm ${m.fase === "desvinculado" || m.fase === "reemplazado" ? "primary" : ""}" data-revincular="${esc(m.id)}" title="Cierra la sesión de este número en BuildDesk y muestra un código nuevo para leer con el celular. Los chats y mensajes se quedan.">Volver a vincular</button>${botonBorrar("numero", m.id)}`;
}
// 0.4.5 conexión: vincular con el código QR o con el número de teléfono, dos caminos iguales y lado a lado (en Sistema ›
// Cuentas › WhatsApp, al «Volver a vincular» y en la bienvenida de Hoy). El código de 8 letras vence: se dice cuánto
// le queda (lo dice WhatsApp: unos 3 minutos) y «Pedir otro». Lo pedido se guarda aquí, por número, para que siga al
// repintar (el QR cambia cada pocos segundos).
const codigosWa = {};
let relojCodigoWa = null;

function vincularDosCaminos(m) {
  const c = codigosWa[m.id] || {};
  return `<div class="vincular-dos">
      <div class="vincular-camino">
        <h3>Con el código QR</h3>
        <div class="qr">${m.qr_svg || ""}</div>
        <ol class="small">
          <li>Abra WhatsApp en el celular de ese número.</li>
          <li>Toque <b>⋮ Más opciones</b> (o <b>Configuración</b> en iPhone) y luego <b>Dispositivos vinculados</b>.</li>
          <li>Toque <b>Vincular un dispositivo</b> y apunte la cámara a este código.</li>
        </ol>
        <p class="small muted">El código cambia cada pocos segundos; si vence, aparece otro solo.</p>
      </div>
      <div class="vincular-camino">
        <h3>Con el número de teléfono</h3>
        <p class="small muted">Sirve si la cámara no lee el código o si el celular es este mismo equipo. Escriba el número del celular que va a vincular, con el indicativo del país (57 en Colombia).</p>
        <div class="row wrap"><input data-telefono="${esc(m.id)}" value="${esc(c.telefono || "")}" inputmode="tel" placeholder="Ej. 57 300 000 0000" aria-label="Número del celular con el indicativo del país" style="flex:1;min-width:180px"><button class="btn sm ${c.codigo ? "" : "primary"}" data-codigo="${esc(m.id)}">${c.codigo ? "Pedir otro" : "Pedir el código"}</button></div>
        <div data-codigo-ver="${esc(m.id)}">${verCodigoWa(m.id)}</div>
      </div>
    </div>`;
}

// El código pedido (con lo que le queda), o el error de pedirlo.
function verCodigoWa(id) {
  const c = codigosWa[id];
  if (!c) return "";
  if (c.error) return `<div class="error mt">${esc(c.error.charAt(0).toUpperCase() + c.error.slice(1))}</div>`;
  if (!c.codigo) return "";
  return `<p class="codigo-wa">${esc(c.codigo)}</p>
    <p class="small" data-codigo-resta="${esc(id)}">${esc(restaCodigoWa(c))}</p>
    <ol class="small"><li>En el celular de ese número abra WhatsApp → <b>Dispositivos vinculados</b> → <b>Vincular un dispositivo</b>.</li>
    <li>Abajo toque <b>Vincular con el número de teléfono</b> y escriba este código.</li></ol>`;
}

function restaCodigoWa(c) {
  const s = Math.ceil((c.vence - Date.now()) / 1000);
  return s > 0 ? `Le quedan ${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")} para escribirlo en el celular.` : "Este código ya venció: toque «Pedir otro».";
}

// Una vez por segundo, solo mientras se ve un código que no ha vencido (en reposo no trabaja): cambia solo ese texto.
// Revisión 0.4.5 (n.º 711, en reposo la pantalla no trabaja): con la ventana oculta o minimizada el reloj se apaga, y
// vuelve con «ventana-cambio» (marco.js) si todavía hay un código en la pantalla.
const codigosEnPantalla = () => [...document.querySelectorAll("[data-codigo-resta]")].filter((el) => codigosWa[el.dataset.codigoResta]?.codigo);
function pararCodigosWa() {
  clearInterval(relojCodigoWa);
  relojCodigoWa = null;
}
function seguirCodigosWa() {
  pararCodigosWa();
  relojCodigoWa = setInterval(() => {
    const vivos = codigosEnPantalla();
    if (!vivos.length || ventanaOculta()) return pararCodigosWa(); // marco.js
    let alguno = false;
    for (const el of vivos) {
      const c = codigosWa[el.dataset.codigoResta];
      const t = restaCodigoWa(c);
      if (el.textContent !== t) el.textContent = t;
      alguno ||= c.vence > Date.now();
    }
    if (!alguno) pararCodigosWa();
  }, 1000);
}
document.addEventListener("ventana-cambio", () => {
  if (ventanaOculta()) pararCodigosWa();
  else if (!relojCodigoWa && codigosEnPantalla().length) seguirCodigosWa();
});

// Los botones de «Con el número de teléfono» dentro de `raiz`.
function engancharCodigoWa(raiz) {
  raiz.querySelectorAll("[data-telefono]").forEach((campo) =>
    campo.addEventListener("input", () => ((codigosWa[campo.dataset.telefono] ||= {}).telefono = campo.value))
  );
  raiz.querySelectorAll("[data-codigo]").forEach((b) =>
    b.addEventListener("click", async () => {
      const id = b.dataset.codigo;
      const ver = raiz.querySelector(`[data-codigo-ver="${CSS.escape(id)}"]`);
      const telefono = raiz.querySelector(`[data-telefono="${CSS.escape(id)}"]`).value;
      b.disabled = true;
      ver.innerHTML = `<p class="small muted">Pidiendo el código a WhatsApp…</p>`;
      try {
        const r = await pedir("codigo_numero", { id, telefono });
        codigosWa[id] = { telefono, codigo: r.codigo, vence: Date.now() + r.segundos * 1000 };
        b.textContent = "Pedir otro";
        b.classList.remove("primary");
      } catch (e) {
        codigosWa[id] = { telefono, error: String(e) };
      } finally {
        b.disabled = false;
      }
      if (ver.isConnected) ver.innerHTML = verCodigoWa(id);
      seguirCodigosWa();
    })
  );
  if (raiz.querySelector("[data-codigo-resta]")) seguirCodigosWa();
}

function engancharNumeros(raiz, repintar) {
  raiz.querySelectorAll("[data-revincular]").forEach((b) =>
    conConfirmacion(b, "Sí, mostrar un código nuevo (los chats se quedan)", async () => {
      try {
        await pedir("reiniciar_numero", { id: b.dataset.revincular, borrar: true });
        aviso("En unos segundos aparece el código nuevo. Si BuildDesk sigue en «Dispositivos vinculados» del celular, quítelo allí primero.");
        repintar();
      } catch (e) {
        fallo(e);
      }
    })
  );
  engancharCodigoWa(raiz); // 0.4.5 conexión
}
