// Pasos 4.5a y 4.5b: los números propios de WhatsApp. Cada chat dice de qué número es (con filtro por número),
// un número desvinculado avisa con su botón para arreglarlo, y en Configuración se vuelve a vincular sin quitarlo.
// Usa lo de app.js (pedir, esc, estado…), que se carga después; todo esto se llama ya con la pantalla armada.

// Los números del motor (nombre, teléfono, cómo van). Vacío si WhatsApp va por el conector.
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

// «Volver a vincular» o «Volver a conectar»: se pide y se va a Configuración → WhatsApp, donde sale el QR.
async function arreglarNumero(id, borrar) {
  try {
    await pedir("reiniciar_numero", { id, borrar });
    estado.conf = "whatsapp";
    await ir("configuracion");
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
    ["Esperando que lea el código con el celular", m.fase === "qr", vinculado || m.fase === "conectado"],
    ["Vinculado", vinculado && m.fase !== "conectado", m.fase === "conectado"],
    [m.historial ? `Recibiendo el historial (${m.historial} mensajes hasta ahora; puede seguir unos minutos)` : "Recibiendo el historial", m.fase === "conectado" && !m.historial, m.fase === "conectado" && m.historial > 0],
    ["Listo: los mensajes llegan al momento", false, m.fase === "conectado"],
  ];
  return `<ol class="small pasos">${pasos.map(([t, ahora, hecho]) => `<li style="${hecho ? "color:var(--ok, #2E7D32)" : ahora ? "font-weight:600" : "opacity:.6"}">${hecho ? "✓ " : ""}${esc(t)}</li>`).join("")}</ol>`;
}

// Los botones de cada número en Configuración: volver a vincular o conectar, y el código de 8 letras.
function botonesNumero(m) {
  const conectar = m.fase === "reemplazado" || m.fase === "desconectado";
  return `${conectar ? `<button class="btn sm" data-reconectar="${esc(m.id)}" title="Con la misma sesión, sin leer el código otra vez">Volver a conectar</button>` : ""}
    <button class="btn sm ${m.fase === "desvinculado" ? "primary" : ""}" data-revincular="${esc(m.id)}" title="Borra solo la sesión de este número y muestra un código nuevo. Lo guardado se queda.">Volver a vincular</button>`;
}
function codigoNumero(m) {
  if (m.fase !== "qr") return "";
  return `<details class="mt"><summary class="small">¿No puede leer el código? Vincular con el número de teléfono</summary>
      <div class="row wrap mt"><input data-telefono="${esc(m.id)}" placeholder="Número del celular con 57, ej. 57 300 123 4567" style="flex:1;min-width:240px"><button class="btn sm" data-codigo="${esc(m.id)}">Pedir el código</button></div>
      <div data-codigo-ver="${esc(m.id)}"></div></details>`;
}
function engancharNumeros(raiz, repintar) {
  raiz.querySelectorAll("[data-reconectar]").forEach((b) => b.addEventListener("click", async () => {
    try {
      await pedir("reiniciar_numero", { id: b.dataset.reconectar, borrar: false });
      aviso("Volviendo a conectar…");
      repintar();
    } catch (e) {
      fallo(e);
    }
  }));
  raiz.querySelectorAll("[data-revincular]").forEach((b) =>
    conConfirmacion(b, "Sí, mostrar un código nuevo (lo guardado se queda)", async () => {
      try {
        await pedir("reiniciar_numero", { id: b.dataset.revincular, borrar: true });
        aviso("En unos segundos aparece el código nuevo. Si el Tablero sigue en «Dispositivos vinculados» del celular, quítelo allí primero.");
        repintar();
      } catch (e) {
        fallo(e);
      }
    })
  );
  raiz.querySelectorAll("[data-codigo]").forEach((b) => b.addEventListener("click", async () => {
    const id = b.dataset.codigo;
    const ver = raiz.querySelector(`[data-codigo-ver="${CSS.escape(id)}"]`);
    b.disabled = true;
    try {
      const codigo = await pedir("codigo_numero", { id, telefono: raiz.querySelector(`[data-telefono="${CSS.escape(id)}"]`).value });
      ver.innerHTML = `<p style="font-size:28px;letter-spacing:4px;font-weight:700;margin:12px 0">${esc(codigo)}</p>
        <ol class="small"><li>En el celular de ese número abra WhatsApp → <b>Dispositivos vinculados</b> → <b>Vincular un dispositivo</b>.</li>
        <li>Toque <b>Vincular con el número de teléfono</b> y escriba este código.</li></ol>`;
    } catch (e) {
      fallo(e);
    } finally {
      b.disabled = false;
    }
  }));
}
