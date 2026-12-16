// WhatsApp → «Traer historial del celular por cable» (paso 4.6d, mitad «cable»): los pasos para prender la
// depuración USB y la copia cifrada, y el estado de la conexión (buscando / esperando que acepte / conectado).
// Mientras el cajón está abierto pregunta cada segundo cómo va. Cerrar el cajón no desconecta.
// Abrir la copia y escoger los chats (del cable o de una carpeta copiada a mano) es `escogerChatsCelular()` de celular.js.
// Usa lo de app.js (pedir, esc, $, cajon, fallo, I, ico) y tamanoGrande de espacio.js.
"use strict";

// El icono del botón: un celular.
I.cable = '<rect x="7" y="2" width="10" height="20" rx="2"/><path d="M11 18h2"/>';

let relojCable = null;

const fechaCable = (s) => new Date(s * 1000).toLocaleString("es-CO", { dateStyle: "medium", timeStyle: "short" });

function pintarCable(e) {
  const caja = $("cb-estado");
  if (!caja) return false;
  const lineas = {
    quieto: `<div class="row"><span class="grow">El celular no está conectado.</span><button class="btn primary" id="cb-buscar">Buscar el celular</button></div>`,
    buscando: `<div class="row"><span class="pill P2">Buscando…</span><span class="grow small">Conecte el celular con el cable y desbloquéelo.</span><button class="btn sm" id="cb-soltar">Dejar de buscar</button></div>`,
    esperando: `<div class="row"><span class="pill P2">Esperando que acepte</span><span class="grow small">Mire el celular: en «¿Permitir depuración USB?» marque «Permitir siempre desde esta computadora» y toque <b>Permitir</b>.</span><button class="btn sm" id="cb-soltar">Dejar de buscar</button></div>`,
    conectado: `<div class="row"><span class="pill OK">Conectado</span><b class="grow">${esc(e.modelo || "")}</b><button class="btn sm" id="cb-soltar">Desconectar</button></div>`,
  };
  let copia = "";
  if (e.fase === "conectado" && e.copia) {
    const c = e.copia.cifrada;
    copia = c
      ? `<div class="info mt">Está la copia cifrada de WhatsApp (${esc(tamanoGrande(c.tamano))}, del ${esc(fechaCable(c.fecha))}). Si quiere lo más reciente, haga una copia ahora en WhatsApp (paso 2) y toque «Revisar otra vez».</div>`
      : `<div class="nota mt">${e.copia.otras ? "WhatsApp tiene copias en el celular, pero no la <b>cifrada de extremo a extremo</b>: el Tablero no las puede abrir." : "No hay ninguna copia de WhatsApp en el celular."} Haga el paso 2 y toque «Revisar otra vez».</div>`;
    copia += `<div class="row mt"><button class="btn sm" id="cb-revisar">Revisar otra vez</button><span class="grow"></span>${
      c ? `<button class="btn primary" id="cb-seguir">Seguir: escoger los chats</button>` : ""
    }</div>`;
  }
  const a = e.avance;
  const avance =
    e.fase === "conectado" && a && a.hecho < a.total
      ? `<div class="mt small">Trayendo ${esc(a.archivo.split("/").pop())}: ${esc(tamanoGrande(a.hecho))} de ${esc(tamanoGrande(a.total))}<div class="barra" style="width:${Math.round((100 * a.hecho) / Math.max(1, a.total))}%"></div></div>`
      : "";
  const firma = JSON.stringify(e);
  if (caja.dataset.firma === firma) return true;
  caja.dataset.firma = firma;
  caja.innerHTML = lineas[e.fase] + (e.error ? `<div class="error mt">${esc(e.error)}</div>` : "") + copia + avance;
  return true;
}

async function mirarCable(accion) {
  try {
    const e = await pedir(accion || "cable_estado");
    if (!pintarCable(e)) clearInterval(relojCable);
  } catch (err) {
    clearInterval(relojCable);
    fallo(err);
  }
}

function abrirCable() {
  clearInterval(relojCable);
  cajon(
    "Traer historial del celular por cable",
    `
    <p class="small muted">Solo celulares Android. El Tablero lee del celular la copia de WhatsApp y sus fotos, sin cambiar nada en él. Todo queda en este PC.</p>
    <h3>1. Prender la depuración USB (una sola vez)</h3>
    <ol class="small">
      <li>En el celular abra <b>Ajustes → Acerca del teléfono</b> (en algunos: <b>Información del software</b>).</li>
      <li>Toque <b>7 veces</b> «Número de compilación» hasta que diga que ya es desarrollador (puede pedir el PIN).</li>
      <li>Vuelva a Ajustes y entre a <b>Opciones de desarrollador</b> (en algunos está en Sistema).</li>
      <li>Prenda <b>Depuración USB</b>.</li>
    </ol>
    <h3>2. Prender la copia cifrada en WhatsApp</h3>
    <ol class="small">
      <li>En WhatsApp: <b>⋮ → Ajustes → Chats → Copia de seguridad</b>.</li>
      <li><b>Copia de seguridad cifrada de extremo a extremo → Activar</b>, y escoja <b>usar una clave de cifrado de 64 dígitos</b> (no una contraseña).</li>
      <li>Anote la clave en un lugar seguro: el Tablero se la pedirá y no la guarda. Sin ella la copia no se puede abrir.</li>
      <li>Toque <b>Guardar</b> para hacer una copia ahora.</li>
    </ol>
    <h3>3. Conectar</h3>
    <ol class="small">
      <li>Conecte el celular a este PC con el cable y desbloquéelo. Si pregunta para qué es el cable, escoja <b>Transferir archivos</b>.</li>
      <li>Toque «Buscar el celular».</li>
      <li>En el celular sale <b>«¿Permitir depuración USB?»</b>: marque «Permitir siempre desde esta computadora» y toque <b>Permitir</b>.</li>
    </ol>
    <div class="card mt" id="cb-estado"><div class="empty">Mirando…</div></div>
    <p class="small mt">¿Ya copió al PC la carpeta <b>Android › media › com.whatsapp › WhatsApp</b> del celular? <button class="btn sm" id="cb-carpeta">Abrirla desde la carpeta</button></p>
    <details class="mt small"><summary>Si no lo encuentra</summary>
      <ul>
        <li>Pruebe otro cable (algunos solo cargan) u otro puerto del PC.</li>
        <li>Cierre Android Studio, «adb» o el programa del fabricante del celular, si los tiene abiertos.</li>
        <li>Si dice que Windows tiene otro controlador: en el Administrador de dispositivos de Windows, busque el celular («Android», «ADB Interface» o el nombre del fabricante), clic derecho → Actualizar controlador → Buscar en el equipo → Elegir de una lista → <b>Dispositivo USB WinUSB</b>.</li>
        <li>Al terminar, puede apagar la depuración USB en Opciones de desarrollador.</li>
      </ul>
    </details>`
  );
  $("cb-estado").addEventListener("click", async (ev) => {
    if (ev.target.closest("#cb-buscar")) mirarCable("cable_buscar");
    else if (ev.target.closest("#cb-soltar")) mirarCable("cable_soltar");
    else if (ev.target.closest("#cb-revisar")) mirarCable("cable_revisar");
    else if (ev.target.closest("#cb-seguir")) escogerChatsCelular("cable");
  });
  $("cb-carpeta").addEventListener("click", () => escogerChatsCelular("carpeta"));
  mirarCable();
  relojCable = setInterval(mirarCable, 1000);
}

// El botón de WhatsApp (la lista se vuelve a pintar seguido: se escucha en todo el documento).
document.addEventListener("click", (e) => {
  if (e.target.closest("#w-cable")) abrirCable();
});
