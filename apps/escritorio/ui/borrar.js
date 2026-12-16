// Paso 4.5i: «Restablecer» y «Borrar» una cuenta de correo o un número de WhatsApp, y «Borrar» un correo o un chat.
// Primero dice qué se va a borrar; una cuenta o un número piden escribir su nombre. Antes de borrar se hace un
// respaldo («Antes de borrar», en Configuración → Respaldos). Los botones llevan data-borrar-que (cuenta_correo,
// numero, correo o chat), data-borrar-id y, para restablecer, data-restablecer.

const plural = (n, uno, varios) => `${n.toLocaleString("es-CO")} ${n === 1 ? uno : varios}`;

function lineasCuanto(c, restablecer) {
  const l = [];
  if (c.correos) l.push(plural(c.correos, "correo", "correos"));
  if (c.chats) l.push(plural(c.chats, "chat", "chats"));
  if (c.mensajes) l.push(plural(c.mensajes, "mensaje", "mensajes"));
  if (c.archivos) l.push(plural(c.archivos, "archivo guardado (correos originales, adjuntos, fotos y documentos)", "archivos guardados (correos originales, adjuntos, fotos y documentos)"));
  if (c.claude) l.push(plural(c.claude, "cosa de Claude (conversaciones, «Cómo le hablo», alertas, reglas y propuestas)", "cosas de Claude (conversaciones, «Cómo le hablo», alertas, reglas y propuestas)"));
  const lista = l.length ? `<ul>${l.map((x) => `<li>${esc(x)}</li>`).join("")}</ul>` : `<p class="muted">No hay nada guardado.</p>`;
  const compartidos = c.compartidos
    ? `<p class="small">${esc(plural(c.compartidos, "correo o chat", "correos o chats"))} también ${c.compartidos === 1 ? "es" : "son"} de otra de sus cuentas o números: ${c.compartidos === 1 ? "se queda" : "se quedan"}.</p>`
    : "";
  return lista + compartidos;
}

async function pedirBorrar(tipo, id, restablecer, despues) {
  const entera = tipo === "cuenta_correo" || tipo === "numero";
  let c;
  try {
    c = await pedir("cuanto_borrar", { tipo, id, restablecer });
  } catch (e) {
    return fallo(e);
  }
  const que = { cuenta_correo: "la cuenta", numero: "el número", correo: "este correo", chat: "este chat" }[tipo];
  const titulo = restablecer ? `Restablecer ${que}` : `Borrar ${que}`;
  const explica = restablecer
    ? tipo === "cuenta_correo"
      ? "Se borran los correos bajados de esta cuenta y el Tablero los vuelve a bajar del servidor. Solo vuelve lo que todavía está en el servidor: lo que ya borró allá se pierde del Tablero. Si en Configuración limitó la primera descarga a unos meses, los correos más viejos que eso no se tocan. La cuenta y su contraseña se quedan."
      : "Se borran los mensajes de este número que el Tablero de WhatsApp todavía tiene guardados (con sus archivos) y se vuelven a leer de ahí; una foto vieja puede no volver si WhatsApp ya no la entrega. Lo que no tiene (lo leído antes por el conector viejo o importado de un «Exportar chat») se queda como está. El número sigue vinculado; los chats se quedan con su marca, etiquetas y lo de Claude."
    : entera
      ? `Se borra ${tipo === "numero" ? "el número (deja de estar vinculado aquí; quítelo también en el celular)" : "la cuenta (y su contraseña guardada)"} con todo esto:`
      : "Se borra con todo esto:";
  const nuevo =
    (tipo === "chat" && !restablecer ? `<p class="small muted">Si después llegan mensajes nuevos de este chat, vuelve a aparecer solo con esos.</p>` : "") +
    (!entera ? `<p class="small muted">El espacio de sus archivos se libera la próxima vez que se abra el Tablero.</p>` : "");
  cajon(
    titulo,
    `<p>${esc(explica)}</p>
     ${lineasCuanto(c, restablecer)}
     ${nuevo}
     <div class="nota mb">Esto no se puede deshacer aquí. Justo antes se guarda un respaldo de la base (Configuración → Respaldos, «Antes de borrar»), que se puede recuperar con «Recuperar este». Los archivos borrados no van en el respaldo.</div>
     ${entera ? `<label for="b-nombre">Para confirmar, escriba <b>${esc(c.nombre)}</b></label><input id="b-nombre" autocomplete="off" style="width:100%">` : ""}
     ${entera ? `<p class="small muted">El Tablero se detiene un momento, ${restablecer ? "restablece" : "borra"} y se vuelve a abrir solo.</p>` : ""}
     <div class="row mt"><button class="btn primary" id="b-si" ${entera ? "disabled" : ""}>${esc(restablecer ? "Sí, restablecer" : "Sí, borrar")}</button><button class="btn" id="b-no">Cancelar</button></div>
     <div id="b-res" class="mt"></div>`
  );
  const si = $("b-si");
  $("b-no").addEventListener("click", cerrarCajon);
  $("b-nombre")?.addEventListener("input", (e) => (si.disabled = e.target.value.trim().toLowerCase() !== c.nombre.trim().toLowerCase()));
  $("b-nombre")?.focus();
  si.addEventListener("click", async () => {
    si.disabled = true;
    $("b-no").disabled = true;
    $("b-res").innerHTML = `<div class="empty">${restablecer ? "Restableciendo" : "Borrando"}… no cierre el Tablero.</div>`;
    try {
      const hecho = entera
        ? await pedir("borrar_cuenta", { tipo, id, restablecer, confirmacion: $("b-nombre").value })
        : await pedir("borrar_suelto", { tipo, id });
      if (entera) {
        // La app se reabre sola en un momento.
        $("b-res").innerHTML = `<div class="info">Listo. El Tablero se está volviendo a abrir…</div>`;
        return;
      }
      cerrarCajon();
      aviso(tipo === "correo" ? "Correo borrado." : `Chat borrado${hecho.mensajes ? ` (${plural(hecho.mensajes, "mensaje", "mensajes")})` : ""}.`);
      if (despues) await despues();
    } catch (e) {
      $("b-res").innerHTML = `<div class="error">${esc(e)}${String(e).includes("Respaldos") ? ` <button class="btn sm" data-ir-conf="respaldos">Ir a Respaldos</button>` : ""}</div>`;
      $("b-no").disabled = false;
    }
  });
}

document.addEventListener("click", (ev) => {
  const b = ev.target.closest("[data-borrar-que]");
  if (!b) return;
  ev.stopPropagation();
  const tipo = b.dataset.borrarQue;
  const despues =
    tipo === "correo"
      ? async () => {
          estado.correo.sel = null;
          estado.inicio = null; // los números de cada cuenta
          await ir(estado.vista);
        }
      : tipo === "chat"
        ? async () => {
            estado.whatsapp.sel = null;
            await ir("whatsapp");
          }
        : null;
  pedirBorrar(tipo, b.dataset.borrarId, b.dataset.restablecer === "1", despues);
});

// Los dos botones de una cuenta o un número, para Configuración.
function botonesBorrar(tipo, id) {
  return `<button class="btn sm" data-borrar-que="${tipo}" data-borrar-id="${esc(id)}" data-restablecer="1" title="Borra lo bajado que se puede volver a traer y lo vuelve a traer">Restablecer</button><button class="btn sm" data-borrar-que="${tipo}" data-borrar-id="${esc(id)}" title="Borra la cuenta y todo lo suyo, también lo de Claude">Borrar</button>`;
}
