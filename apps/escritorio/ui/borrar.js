// Paso 4.5i y versión 3.1: «Borrar» una cuenta de correo, un número de WhatsApp, un correo o un chat. Primero dice
// qué y cuánto se borra; una cuenta o un número piden escribir su nombre. Antes de borrar se hace un respaldo
// («Antes de borrar», en Configuración → Respaldos). La app no se reinicia: el servicio para solo lo de esa cuenta.
// Los botones llevan data-borrar-que (cuenta_correo, numero, correo o chat) y data-borrar-id.

const plural = (n, uno, varios) => `${n.toLocaleString("es-CO")} ${n === 1 ? uno : varios}`;
const megas = (b) => (b >= 1048576 ? `${(b / 1048576).toLocaleString("es-CO", { maximumFractionDigits: 1 })} MB` : b >= 1024 ? `${Math.round(b / 1024)} KB` : `${b} bytes`);

function lineasCuanto(c) {
  const l = [];
  if (c.correos) l.push(plural(c.correos, "correo", "correos"));
  if (c.chats) l.push(plural(c.chats, "chat", "chats") + (c.ultimo && c.sin_numero ? ` (${plural(c.sin_numero, "sin número", "sin número")})` : ""));
  if (c.mensajes) l.push(plural(c.mensajes, "mensaje", "mensajes"));
  if (c.archivos) l.push(`${plural(c.archivos, "archivo guardado", "archivos guardados")} (correos originales, adjuntos, fotos, audios y documentos): ${megas(c.bytes)}`);
  if (c.claude) l.push(plural(c.claude, "cosa de Claude (conversaciones, «Cómo le hablo», alertas, reglas y propuestas)", "cosas de Claude (conversaciones, «Cómo le hablo», alertas, reglas y propuestas)"));
  if (c.reglas) l.push(plural(c.reglas, "regla de contrato aprendida de quien solo le escribía a esta cuenta", "reglas de contrato aprendidas de quienes solo le escribían a esta cuenta"));
  const lista = l.length ? `<ul>${l.map((x) => `<li>${esc(x)}</li>`).join("")}</ul>` : `<p class="muted">No hay nada guardado.</p>`;
  const compartidos = c.compartidos
    ? `<p class="small">${esc(plural(c.compartidos, "correo o chat", "correos o chats"))} también ${c.compartidos === 1 ? "es" : "son"} de otra de sus cuentas o números: ${c.compartidos === 1 ? "se queda" : "se quedan"}.</p>`
    : "";
  return lista + compartidos;
}

async function pedirBorrar(tipo, id, despues) {
  const entera = tipo === "cuenta_correo" || tipo === "numero";
  let sinNumero = false;
  let c;
  try {
    c = await pedir("cuanto_borrar", { tipo, id, sin_numero: sinNumero });
  } catch (e) {
    return fallo(e);
  }
  const que = { cuenta_correo: "la cuenta", numero: "el número", correo: "este correo", chat: "este chat" }[tipo];
  const explica = entera
    ? tipo === "numero"
      ? c.ultimo
        ? "Es su único número: se borra con todo lo de WhatsApp que hay en BuildDesk, también los chats que no son de ningún número. Deja de estar vinculado aquí; quítelo también en el celular (Dispositivos vinculados)."
        : "Se borra el número (deja de estar vinculado aquí; quítelo también en el celular) con sus chats y todo esto:"
      : "Se borra la cuenta (y su contraseña o inicio de sesión guardado) con todo esto:"
    : "Se borra con todo esto:";
  const casilla =
    tipo === "numero" && !c.ultimo && c.sin_numero
      ? `<label class="row small mt"><input type="checkbox" id="b-sin"> Borrar también ${esc(plural(c.sin_numero, "chat que no es de ningún número", "chats que no son de ningún número"))} (los trajo el conector viejo o llegaron antes de vincular)</label>`
      : "";
  const nuevo =
    (tipo === "chat" ? `<p class="small muted">Si después llegan mensajes nuevos de este chat, vuelve a aparecer solo con esos.</p>` : "") +
    (!entera ? `<p class="small muted">El espacio de sus archivos se libera la próxima vez que se abra BuildDesk.</p>` : "");
  cajon(
    `Borrar ${que}`,
    `<p>${esc(explica)}</p>
     <div id="b-cuanto">${lineasCuanto(c)}</div>
     ${casilla}
     ${nuevo}
     <div class="nota mb">No se puede deshacer, salvo desde los respaldos: justo antes se guarda un respaldo de la base (Sistema › Espacio y respaldos, «Antes de borrar»), que se recupera con «Recuperar este». Los archivos borrados no van en el respaldo.</div>
     ${entera ? `<label for="b-nombre">Para confirmar, escriba <b>${esc(c.nombre)}</b></label><input id="b-nombre" autocomplete="off" style="width:100%">` : ""}
     <div class="row mt"><button class="btn primary" id="b-si" ${entera ? "disabled" : ""}>Sí, borrar</button><button class="btn" id="b-no">Cancelar</button></div>
     <div id="b-res" class="mt"></div>`
  );
  const si = $("b-si");
  $("b-no").addEventListener("click", cerrarCajon);
  $("b-nombre")?.addEventListener("input", (e) => (si.disabled = e.target.value.trim().toLowerCase() !== c.nombre.trim().toLowerCase()));
  $("b-nombre")?.focus();
  $("b-sin")?.addEventListener("change", async (e) => {
    sinNumero = e.target.checked;
    try {
      $("b-cuanto").innerHTML = lineasCuanto(await pedir("cuanto_borrar", { tipo, id, sin_numero: sinNumero }));
    } catch (e) {
      fallo(e);
    }
  });
  si.addEventListener("click", async () => {
    si.disabled = true;
    $("b-no").disabled = true;
    $("b-res").innerHTML = `<div class="empty">Borrando… no cierre BuildDesk.</div>`;
    try {
      const hecho = entera
        ? await pedir("borrar_cuenta", { tipo, id, sin_numero: sinNumero, confirmacion: $("b-nombre").value })
        : await pedir("borrar_suelto", { tipo, id });
      cerrarCajon();
      aviso(
        tipo === "correo"
          ? "Correo borrado."
          : tipo === "chat"
            ? `Chat borrado${hecho.mensajes ? ` (${plural(hecho.mensajes, "mensaje", "mensajes")})` : ""}.`
            : `${tipo === "numero" ? "Número borrado" : "Cuenta borrada"}: ${[
                hecho.correos && plural(hecho.correos, "correo", "correos"),
                hecho.chats && plural(hecho.chats, "chat", "chats"),
                hecho.mensajes && plural(hecho.mensajes, "mensaje", "mensajes"),
                hecho.bytes && `${megas(hecho.bytes)} liberados`,
              ]
                .filter(Boolean)
                .join(", ") || "no tenía nada guardado"}.`
      );
      if (despues) await despues();
    } catch (e) {
      $("b-res").innerHTML = `<div class="error">${esc(e)}${String(e).includes("Respaldos") ? ` <button class="btn sm" data-ir-conf="respaldos">Ir a Respaldos</button>` : ""}</div>`;
      $("b-no").disabled = false;
      si.disabled = false;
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
        : async () => {
            // Una cuenta o un número: se vuelve a pintar donde está (Configuración), con todo al día.
            estado.inicio = null;
            estado.numerosWa = null;
            await ir(estado.vista);
          };
  pedirBorrar(tipo, b.dataset.borrarId, despues);
});

// El botón «Borrar» de una cuenta o un número, para Configuración.
function botonBorrar(tipo, id) {
  return `<button class="btn sm" data-borrar-que="${tipo}" data-borrar-id="${esc(id)}" title="Borra ${tipo === "numero" ? "el número" : "la cuenta"} y todo lo suyo, también lo de Claude">Borrar</button>`;
}
