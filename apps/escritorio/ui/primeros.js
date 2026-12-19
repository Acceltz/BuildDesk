// 0.4.3 instalador y 0.4.5 conexión: la bienvenida de Hoy para quien abre BuildDesk por primera vez. Tres pasos en
// palabras simples (Correo, WhatsApp y Claude), cada uno con su estado (Funciona, Falta o Con problema y qué hacer) y
// su botón para hacerlo ahí mismo o ir a donde se hace; WhatsApp se vincula aquí mismo, con el código QR o con el
// número de teléfono (numeros.js). Los estados salen de conexiones.js (los mismos de Sistema › Cuentas › Conexiones).
// Sale mientras falte alguno de los tres (lo que solo tiene un problema ya lo avisa Hoy por su lado); «Ahora no» la
// cierra (queda guardado en esta ventana) y «Ver la bienvenida otra vez», en Conexiones, la vuelve a traer.

const PRIMEROS_OCULTOS = "primeros-pasos-ocultos";
// Al prender WhatsApp, BuildDesk se reabre: al volver, sigue con el código para vincular.
const PRIMEROS_SIGUE = "primeros-pasos-sigue";
let relojBienvenida = null;

// Lo que va arriba de Hoy: un lugar que engancharPrimeros llena. `null`: el usuario la cerró (Hoy pone su línea de
// siempre).
function primerosPasos() {
  return localStorage.getItem(PRIMEROS_OCULTOS) === "1" ? null : '<div id="pp-bienvenida"></div>';
}

// Después de pintar Hoy. Si BuildDesk se acaba de reabrir para prender WhatsApp, agrega el número («Mi WhatsApp»; se
// le cambia el nombre después) para que salga el código.
async function engancharPrimeros(i) {
  if (!$("pp-bienvenida")) return;
  if (localStorage.getItem(PRIMEROS_SIGUE) === "whatsapp" && i.whatsapp?.motor) {
    localStorage.removeItem(PRIMEROS_SIGUE);
    try {
      if (!(await pedir("motor_whatsapp")).length) await pedir("agregar_numero", { nombre: "Mi WhatsApp" });
    } catch (e) {
      fallo(e);
    }
  }
  await pintarBienvenida();
}

async function pintarBienvenida(fresco) {
  let e;
  try {
    e = await estadosConexion({ fresco }); // conexiones.js
  } catch {
    return;
  }
  const caja = $("pp-bienvenida");
  if (!caja) return clearInterval(relojBienvenida);
  const pasos = [e.correo, e.whatsapp, e.claude];
  if (!pasos.some((p) => p.nivel === "falta")) {
    caja.innerHTML = "";
    return clearInterval(relojBienvenida);
  }
  // WhatsApp esperando el celular: se vincula aquí mismo (sin el botón que llevaría a Sistema).
  const m = e.whatsapp.esperando;
  const wa = m?.qr_svg ? { ...e.whatsapp, botones: [] } : e.whatsapp;
  const vincular = m?.qr_svg ? vincularDosCaminos(m) : ""; // numeros.js
  const avance = m && conPasos(m) ? pasosVinculo(m) : ""; // numeros.js
  const claude = (e.claude.pasos ? pasosClaude(claudeListo) : "") + botonConectarDesktop(claudeListo); // conexiones.js
  caja.innerHTML = `<div class="card mb" id="primeros" style="max-width:820px">
      <div class="row"><h2 style="margin:0">Bienvenido a BuildDesk</h2><span class="grow"></span><button class="btn sm fantasma" id="pp-no" title="Puede volver a verla en Sistema › Cuentas › Conexiones">Ahora no</button></div>
      <p class="small muted" style="margin:6px 0 0">Tres pasos y queda listo. Puede hacerlos en el orden que quiera, saltarse uno y volver después. Todo se guarda en este PC.</p>
      ${filaConexion(1, "Correo", e.correo, `<div class="small faint">Gmail o el correo de su empresa: BuildDesk lo guía paso a paso.</div>`)}
      ${filaConexion(2, "WhatsApp", wa, `<div class="small faint">Como WhatsApp Web: BuildDesk queda como un dispositivo vinculado de su celular. (No es un programa oficial de WhatsApp: Meta podría suspender la cuenta por usarlo.)</div>${vincular}${avance}${e.whatsapp.nivel === "ok" ? lineaHistorialCelular() : ""}`)}
      ${filaConexion(3, "Claude", e.claude, claude)}
    </div>`;
  $("pp-no").addEventListener("click", () => {
    localStorage.setItem(PRIMEROS_OCULTOS, "1");
    clearInterval(relojBienvenida);
    $("pp-bienvenida")?.remove();
    aviso("Listo. Puede volver a verla en Sistema › Cuentas › Conexiones.");
  });
  engancharConexion(caja, "hoy", (f) => pintarBienvenida(f)); // conexiones.js
  if (vincular) engancharCodigoWa(caja); // numeros.js
  seguirBienvenida(m ? JSON.stringify(e.numeros.map(firmaNumero)) : null);
}

const firmaNumero = (n) => [n.id, n.fase, n.qr, n.numero, n.historial, conPasos(n)];

// Mientras WhatsApp espera el celular (o llega el historial), cada 2 s mira si cambió el código QR o si ya se vinculó.
// Solo con Hoy a la vista y la ventana visible; nunca mientras escribe el número del celular.
function seguirBienvenida(firma) {
  clearInterval(relojBienvenida);
  if (!firma) return;
  relojBienvenida = setInterval(async () => {
    if (!$("pp-bienvenida") || estado.vista !== "hoy") return clearInterval(relojBienvenida);
    if (ventanaOculta() || document.querySelector("#pp-bienvenida input:focus, #pp-bienvenida .seguro")) return;
    let numeros;
    try {
      numeros = await pedir("motor_whatsapp");
    } catch {
      return;
    }
    if (JSON.stringify(numeros.map(firmaNumero)) !== firma) pintarBienvenida();
  }, 2000);
}
