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
  const [e, wa, d, porChat, etiquetas] = await Promise.all([pedir("espacio"), pedir("espacio_whatsapp").catch(() => []), pedir("disco").catch(() => null), pedir("archivos_por_chat").catch(() => null), pedir("etiquetas").catch(() => [])]);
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
    ${tarjetaPorChat(porChat)}
    ${tarjetaPorEtiqueta(etiquetas)}
    <div class="info">Para ocupar menos: un archivo que llega repetido (el mismo formato en varios correos, la misma foto reenviada a varios grupos) se guarda una sola vez. De los chats que no son de trabajo se guardan los mensajes, pero sus fotos y archivos se bajan solo si usted los pide (eso se cambia en Configuración → WhatsApp y en el menú de cada chat). Para liberar espacio puede borrar un chat o un correo (botón «Borrar» al abrirlo; el espacio se libera la próxima vez que abra BuildDesk), o una cuenta o un número entero (en Cuentas de correo y en WhatsApp). Antes de borrar se guarda una copia de la base: necesita espacio para ella. Los respaldos viejos también se pueden borrar. <button class="btn sm" data-ir-conf="respaldos">Ir a Respaldos</button></div>`;
  $("conf").querySelectorAll("[data-borrar-archivos]").forEach((b) => b.addEventListener("click", () => borrarArchivosChat(porChat.chats.find((c) => c.chat_id === b.dataset.borrarArchivos))));
  $("be-borrar")?.addEventListener("click", () => {
    const et = etiquetas.find((x) => x.id === $("be-etiqueta").value);
    if (et) borrarArchivosChat({ etiqueta_id: et.id, nombre: et.ruta || et.nombre });
  });
}

// Versión 0.3.9 (n.º 106): «Borrar lo viejo» de una etiqueta: los archivos viejos de sus chats de WhatsApp (y de sus
// subetiquetas), con la misma confirmación de «Borrar archivos de este chat». Solo archivos, nunca mensajes.
function tarjetaPorEtiqueta(etiquetas) {
  const conChats = (etiquetas || []).filter((x) => x.chats > 0);
  if (!conChats.length) return "";
  const opciones = conChats.map((x) => `<option value="${esc(x.id)}">${esc(x.ruta || x.nombre)}</option>`).join("");
  return `<div class="card mb"><h2>Borrar lo viejo de una etiqueta</h2><p class="small muted">Los archivos viejos de los chats de WhatsApp de una etiqueta (y de sus subetiquetas). Se quita solo el archivo: el mensaje se queda en el chat con «Bajar de nuevo».</p>
    <div class="row"><select id="be-etiqueta" style="min-width:220px">${opciones}</select><button class="btn sm" id="be-borrar">Borrar archivos viejos de esta etiqueta…</button></div></div>`;
}

// Versión 3.7: cuánto ocupa cada chat en archivos (pedido del usuario: «al momento de ver el almacenamiento que me deje
// borrarla (y redescargarla en un futuro) y por chat»). Un archivo que está en varios chats se cuenta una vez, aparte.
function tarjetaPorChat(p) {
  if (!p || (!p.chats.length && !p.compartidos_archivos)) return "";
  const mayor = Math.max(1, ...p.chats.map((c) => c.bytes), p.compartidos_bytes);
  const fila = (nombre, bytes, archivos, ultima) =>
    `<tr><td style="width:220px"><span style="display:block;max-width:210px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap" title="${esc(nombre)}">${esc(nombre)}</span></td><td style="width:90px">${tamanoGrande(bytes)}</td><td style="width:28%"><div class="barra" style="width:${Math.round((100 * bytes) / mayor)}%"></div></td><td class="small faint" style="white-space:nowrap">${esc(archivos.toLocaleString("es-CO"))} archivo(s)</td><td style="text-align:right">${ultima}</td></tr>`;
  const filas = p.chats.map((c) => fila(c.nombre, c.bytes, c.archivos, `<button class="btn sm" data-borrar-archivos="${esc(c.chat_id)}">Borrar archivos de este chat</button>`)).join("");
  const compartidos = p.compartidos_archivos ? fila("En varios chats a la vez", p.compartidos_bytes, p.compartidos_archivos, `<span class="small faint">Se guardan una sola vez</span>`) : "";
  return `<div class="card mb"><h2>WhatsApp, por chat</h2><p class="small muted">Los archivos guardados de cada chat, de mayor a menor. Al borrar se quita solo el archivo: el mensaje se queda en el chat con «Bajar de nuevo». Los que están en varios chats a la vez no se borran mientras otro chat los tenga.</p><table class="por-chat"><tbody>${filas}${compartidos}</tbody></table></div>`;
}

// `c`: un chat de «Ver qué ocupa» o, desde la 0.3.9, una etiqueta ({ etiqueta_id, nombre }).
async function borrarArchivosChat(c) {
  if (!c) return;
  const deEtiqueta = !!c.etiqueta_id;
  cajon(
    deEtiqueta ? "Borrar archivos viejos de esta etiqueta" : "Borrar archivos de este chat",
    `<p><b>${esc(c.nombre)}</b>${deEtiqueta ? " (sus chats de WhatsApp y los de sus subetiquetas)" : `: ${esc(tamanoGrande(c.bytes))} en ${esc(c.archivos.toLocaleString("es-CO"))} archivo(s)`}.</p>
     <div class="campos">
       <label for="ba-tipo">Qué</label>
       <select id="ba-tipo"><option value="todos">Todos los archivos</option><option value="fotos">Solo fotos</option><option value="videos">Solo videos</option><option value="audios">Solo audios</option><option value="documentos">Solo documentos</option></select>
       <label for="ba-meses">De cuándo</label>
       <select id="ba-meses">${deEtiqueta ? "" : `<option value="0">De cualquier fecha</option>`}<option value="1">De hace más de 1 mes</option><option value="3" ${deEtiqueta ? "selected" : ""}>De hace más de 3 meses</option><option value="6">De hace más de 6 meses</option><option value="12">De hace más de 12 meses</option></select>
     </div>
     <p id="ba-cuanto" class="mt">Midiendo…</p>
     <div class="nota mb">Los mensajes se quedan, con el botón «Bajar de nuevo». Los audios que ya se pasaron a texto conservan su texto. Pero WhatsApp va borrando sus copias con el tiempo: lo viejo puede que ya no se pueda volver a bajar (entonces sale «Pedir a quien lo envió»). Un archivo que también está en otro chat o en un correo no se borra.</div>
     <div class="row"><span class="grow"></span><button class="btn" id="ba-cancelar">Cancelar</button><button class="btn peligro" id="ba-borrar" disabled>Borrar</button></div>`
  );
  const filtro = () => ({ chat_id: c.chat_id || "", etiqueta_id: c.etiqueta_id || null, tipo: $("ba-tipo").value, meses: Number($("ba-meses").value) });
  const medir = async () => {
    const f = filtro();
    $("ba-borrar").disabled = true;
    $("ba-cuanto").textContent = "Midiendo…";
    try {
      const r = await pedir("archivos_cuanto_libera", { filtro: f });
      if (JSON.stringify(f) !== JSON.stringify(filtro())) return; // cambió mientras medía
      $("ba-cuanto").innerHTML = r.archivos
        ? `Se liberan <b>${esc(tamanoGrande(r.bytes))}</b> (${esc(r.archivos.toLocaleString("es-CO"))} archivo(s), en ${esc(r.mensajes.toLocaleString("es-CO"))} mensaje(s)).`
        : "No hay archivos para borrar con esos filtros.";
      $("ba-borrar").disabled = !r.archivos;
    } catch (e) {
      $("ba-cuanto").textContent = String(e?.message || e);
    }
  };
  $("ba-tipo").addEventListener("change", medir);
  $("ba-meses").addEventListener("change", medir);
  $("ba-cancelar").addEventListener("click", cerrarCajon);
  conConfirmacion($("ba-borrar"), "Sí, borrar esos archivos (los mensajes se quedan)", async () => {
    try {
      const r = await pedir("archivos_borrar_de_chat", { filtro: filtro() });
      cerrarCajon();
      aviso(r.no_se_pudo ? `Se liberaron ${tamanoGrande(r.bytes)}. ${r.no_se_pudo} archivo(s) no se pudieron borrar (¿abiertos en otro programa?): quedaron como estaban.` : `Listo: se liberaron ${tamanoGrande(r.bytes)}.`, !!r.no_se_pudo);
      if (estado.vista === "configuracion" && estado.conf === "espacio") await confEspacio();
    } catch (e) {
      fallo(e);
    }
  });
  await medir();
}
