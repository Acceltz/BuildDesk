// Versión 0.4.2 (paso 4.8): Sistema › Usuarios y permisos, con «Clave para abrir» (poner, cambiar y quitar la clave
// que BuildDesk pide al abrir). Lo demás de la pestaña sigue «En construcción». Va después de sistema.js.
"use strict";

async function verUsuarios() {
  const e = await pedir("clave_estado");
  if (estado.vista !== "sis-usuarios") return;
  subtitulo(e.hay_clave ? "BuildDesk pide la clave al abrir" : "BuildDesk abre sin clave");
  const campo = (id, rotulo, auto) => `<label for="${id}">${esc(rotulo)}</label><input id="${id}" type="password" autocomplete="${auto}">`;
  const nueva = `${campo("us-nueva", "Clave nueva", "new-password")}${campo("us-repetida", "Repítala", "new-password")}`;
  $("vista").innerHTML = `<div class="clave-sistema">
    <div class="card">
      <h2>Clave para abrir</h2>
      <p class="muted">${e.hay_clave ? "BuildDesk pide esta clave cada vez que se abre." : "BuildDesk abre sin pedir clave."} La clave protege la pantalla: quien abra BuildDesk en este PC no ve sus correos ni sus chats sin ella. Sus datos no se cifran y el correo y WhatsApp siguen llegando aunque falte la clave. Si la olvida, la cambia confirmando con Windows (PIN, huella, cara o la clave de su cuenta): no se pierde nada.</p>
      ${
        e.hay_clave
          ? `<h3>Cambiarla</h3>
             <form class="form" id="us-cambiar">${campo("us-actual", "Clave de ahora", "current-password")}${nueva}
               <span></span><div class="row"><button class="btn primary">Cambiar la clave</button><button type="button" class="btn fantasma" id="us-olvido">¿Olvidó la clave? Confirmar con Windows</button></div></form>
             <h3 style="margin-top:18px">Quitarla</h3>
             <form class="form" id="us-quitar">${campo("us-actual-q", "Clave de ahora", "current-password")}
               <span></span><div class="row"><button class="btn peligro">Quitar la clave</button><button type="button" class="btn fantasma" id="us-quitar-windows">Quitar confirmando con Windows</button></div></form>`
          : `<form class="form" id="us-poner">${nueva}<span></span><div class="row"><button class="btn primary">Poner la clave</button></div></form>`
      }
    </div>
    <div class="card construccion" data-solo-completa><h2>Usuarios y permisos: en construcción</h2><p class="muted">Lo demás de esta pestaña llega en una versión próxima.</p></div>
  </div>`;
  const valor = (id) => $(id)?.value || "";
  const hecho = (texto) => {
    aviso(texto);
    verUsuarios();
  };
  const iguales = () => {
    if (valor("us-nueva") === valor("us-repetida")) return true;
    aviso("Las dos claves nuevas no son iguales.", true);
    return false;
  };
  const enviar = (id, fn) =>
    $(id)?.addEventListener("submit", async (ev) => {
      ev.preventDefault();
      try {
        await fn();
      } catch (x) {
        fallo(x);
      }
    });
  enviar("us-poner", async () => {
    if (!iguales()) return;
    await pedir("clave_poner", { nueva: valor("us-nueva"), actual: null });
    hecho("Listo: BuildDesk pedirá esta clave cada vez que se abra.");
  });
  enviar("us-cambiar", async () => {
    if (!iguales()) return;
    await pedir("clave_poner", { nueva: valor("us-nueva"), actual: valor("us-actual") });
    hecho("Listo: la clave cambió.");
  });
  enviar("us-quitar", async () => {
    await pedir("clave_quitar", { actual: valor("us-actual-q") });
    hecho("Listo: BuildDesk abre sin clave.");
  });
  // Windows confirma que es usted: así se cambia o se quita sin la clave de ahora.
  const conWindows = async () => {
    aviso("Confirme con Windows en el cuadro que se abrió.");
    if (await pedir("clave_con_windows")) return true;
    aviso("Windows no confirmó.", true);
    return false;
  };
  $("us-olvido")?.addEventListener("click", async () => {
    try {
      if (!iguales() || !valor("us-nueva")) return aviso("Escriba primero la clave nueva (dos veces).", true);
      if (!(await conWindows())) return;
      await pedir("clave_poner", { nueva: valor("us-nueva"), actual: null });
      hecho("Listo: la clave cambió.");
    } catch (x) {
      fallo(x);
    }
  });
  $("us-quitar-windows")?.addEventListener("click", async () => {
    try {
      if (!(await conWindows())) return;
      await pedir("clave_quitar", { actual: null });
      hecho("Listo: BuildDesk abre sin clave.");
    } catch (x) {
      fallo(x);
    }
  });
}
