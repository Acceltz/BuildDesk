// La vida de la app (paso 4.4b): avisar si el servicio se cayó, si la vez anterior no se cerró bien, abrir sola
// cuando la vez anterior termina de cerrarse, y que F5 no recargue (se perdería lo escrito). Va después de app.js.
"use strict";

// F5, Ctrl+R y compañía no recargan la pantalla: lo escrito (un correo, una pregunta a Claude) se perdería.
document.addEventListener(
  "keydown",
  (e) => {
    const k = e.key.toLowerCase();
    if (k === "f5" || ((e.ctrlKey || e.metaKey) && k === "r")) {
      e.preventDefault();
      e.stopPropagation();
      aviso("La pantalla se pone al día sola; para traer lo nuevo ya, use «Traer lo nuevo».");
    }
  },
  true
);

// La franja roja de arriba: el servicio se detuvo por dentro (y ya no hay nada «Conectado»).
let salud = { caido: null };
function pintarSalud() {
  let franja = $("franja-salud");
  if (!salud.caido) return franja?.remove();
  if (!franja) {
    franja = document.createElement("div");
    franja.id = "franja-salud";
    franja.className = "error";
    franja.setAttribute("role", "alert");
    franja.style.cssText = "margin:8px 16px 0;display:flex;gap:10px;align-items:center";
    document.querySelector("main").insertBefore(franja, $("vista"));
  }
  franja.innerHTML = `<b>El servicio del Tablero se detuvo.</b><span class="grow">No se está trayendo correo ni WhatsApp. Cierre el Tablero y vuelva a abrirlo. (${esc(salud.caido)})</span>`;
  linea("est-correo", "mal", "Detenido", "El servicio se detuvo: cierre y abra el Tablero");
  linea("est-wa", "mal", "Detenido", "El servicio se detuvo: cierre y abra el Tablero");
}

async function revisarSalud() {
  try {
    salud = await pedir("salud");
  } catch {
    return;
  }
  if (salud.anterior) aviso(salud.anterior, true);
  pintarSalud();
}

// La carpeta quedó abierta (la vez anterior ya terminó de cerrarse): la pantalla se pone al día sola.
async function alAbrir() {
  await revisarSalud();
  alDia();
  ir(estado.vista || "hoy");
}
(async () => {
  await tauri.event.listen("servicio-caido", ({ payload }) => {
    salud.caido = payload;
    pintarSalud();
  });
  await tauri.event.listen("listo", alAbrir);
  await revisarSalud();
  if (salud.abriendo) aviso("Abriendo el Tablero… Si la vez anterior todavía se está cerrando o el programa se acaba de actualizar, puede tardar unos minutos: no lo cierre, se abre solo.");
  // Se abrió justo antes de escuchar «listo»: lo primero que se pidió decía «Abriendo…»; se pide otra vez.
  else if ($("vista").textContent.includes("Abriendo el Tablero")) alAbrir();
})();
