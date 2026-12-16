// Paso 4.6a: cuánto ocupa cada cosa (Configuración → Espacio) y el aviso de «Hoy» cuando queda poco en el disco.

const tamanoGrande = (n) => (n == null ? "—" : n === 0 ? "0" : n >= 1024 ** 3 ? `${(n / 1024 ** 3).toFixed(1)} GB` : tamano(n));

// Para «Hoy»: nada si hay espacio.
async function avisoEspacio() {
  const d = await pedir("disco").catch(() => null);
  if (!d || !d.aviso) return "";
  const texto = d.parado
    ? `Queda muy poco espacio en el disco de los datos (${tamanoGrande(d.libre)} libres): se detuvieron las descargas de fotos, archivos y correos. Los mensajes de WhatsApp se siguen guardando; lo demás sigue solo cuando haya espacio.`
    : `Queda poco espacio en el disco de los datos (${tamanoGrande(d.libre)} libres). Si baja de 2 GB, las descargas de fotos, archivos y correos se detienen solas.`;
  return `<div class="error mb row" style="white-space:normal">${ico("alerta")}<span class="grow">${esc(texto)}</span><button class="btn sm" id="ir-espacio">Ver qué ocupa</button><button class="btn sm" data-ir-conf="respaldos">Respaldos</button></div>`;
}

document.addEventListener("click", (ev) => {
  const a = ev.target.closest("[data-ir-conf]");
  if (a) {
    // Configuración → Respaldos (para borrar respaldos viejos y liberar espacio).
    estado.conf = a.dataset.irConf;
    cerrarCajon();
    ir("configuracion");
    return;
  }
  if (!ev.target.closest("#ir-espacio")) return;
  estado.conf = "espacio";
  ir("configuracion");
});

async function confEspacio() {
  $("conf").innerHTML = `<div class="empty">Midiendo la carpeta…</div>`;
  const [e, wa, d] = await Promise.all([pedir("espacio"), pedir("espacio_whatsapp").catch(() => []), pedir("disco").catch(() => null)]);
  const partes = [["Correos (.eml)", e.correos], ["Adjuntos del correo", e.adjuntos], ["Fotos y archivos de WhatsApp", e.whatsapp], ["Base de datos", e.base], ["Respaldos", e.respaldos], ["Registros", e.registro]];
  const total = partes.reduce((n, [, v]) => n + v, 0);
  const mayor = Math.max(1, ...partes.map(([, v]) => v));
  const fila = (n, v, max, extra = "") => `<tr><td style="width:220px">${n}</td><td style="width:90px">${tamanoGrande(v)}</td><td><div class="barra" style="width:${Math.round((100 * v) / max)}%"></div></td><td class="small faint">${extra}</td></tr>`;
  const mayorWa = Math.max(1, ...wa.map((t) => t.bytes));
  const disco = d && d.libre != null
    ? `<p class="${d.aviso ? "" : "muted"}">${d.aviso ? ico("alerta") : ""} En el disco de los datos quedan <b>${tamanoGrande(d.libre)}</b> libres de ${tamanoGrande(d.total)}.${d.parado ? " Las descargas de fotos, archivos y correos están detenidas hasta que haya más de 2 GB libres." : d.aviso ? " Con menos de 2 GB libres las descargas se detienen solas." : ""}</p>`
    : "";
  $("conf").innerHTML = `
    <div class="card mb"><h2>Total: ${tamanoGrande(total)}</h2>
      ${disco}
      <table><tbody>${partes.map(([n, v]) => fila(esc(n), v, mayor)).join("")}</tbody></table>
    </div>
    ${wa.length ? `<div class="card mb"><h2>WhatsApp, por tipo</h2><table><tbody>${wa.map((t) => fila(esc(t.tipo), t.bytes, mayorWa, esc(`${t.archivos.toLocaleString("es-CO")} archivo(s)`))).join("")}</tbody></table></div>` : ""}
    <div class="info">Para ocupar menos: un archivo que llega repetido (el mismo formato en varios correos, la misma foto reenviada a varios grupos) se guarda una sola vez. De los chats que no son de trabajo se guardan los mensajes, pero sus fotos y archivos se bajan solo si usted los pide. Para liberar espacio puede borrar un chat o un correo (botón «Borrar» al abrirlo; el espacio se libera la próxima vez que abra el Tablero), o una cuenta o un número entero (en Cuentas de correo y en WhatsApp). Antes de borrar se guarda una copia de la base: necesita espacio para ella. Los respaldos viejos también se pueden borrar. <button class="btn sm" data-ir-conf="respaldos">Ir a Respaldos</button></div>`;
}
