// «Volver a conectar» en Sistema › Cuentas de correo (paso 4.4b, punto 3, y versión 3.1): la contraseña nueva
// o el código de Microsoft, sin borrar la cuenta ni los correos. Usa lo de app.js (pedir, esc, $, abrir, fallo, aviso).
"use strict";

// Lo que se ve del estado de una cuenta además de su error: la clave de otra cuenta de Windows y lo que no bajó.
function avisosCuenta(c) {
  const ajena = c.clave_ajena ? `<div class="small" style="color:var(--p1);max-width:260px">Abra BuildDesk una vez en la cuenta de Windows donde agregó este correo, para que sirva en todas.</div>` : "";
  const saltados = c.saltados
    ? `<div class="small" style="color:var(--p1);max-width:260px">${c.saltados} correo(s) no se pudieron bajar. <button class="btn sm" data-reintentar="${esc(c.id)}">Reintentar</button></div>`
    : "";
  return ajena + saltados;
}

// Los dos botones de cada cuenta: «Volver a conectar» (pide la clave o el inicio de sesión de nuevo; los correos se
// quedan) y «Borrar» (borrar.js).
function botonesCuenta(c) {
  return `<button class="btn sm ${c.estado === "error" || c.clave_ajena ? "primary" : ""}" data-reentrar="${esc(c.id)}" title="Pide otra vez la contraseña o el inicio de sesión. Los correos se quedan.">Volver a conectar</button>${botonBorrar("cuenta_correo", c.id)}`;
}

function activarReentrar(cuentas) {
  document.querySelectorAll("[data-reintentar]").forEach((b) =>
    b.addEventListener("click", async () => {
      b.disabled = true;
      try {
        await pedir("reintentar_saltados", { cuenta_id: b.dataset.reintentar });
        aviso("Se vuelven a intentar en la revisión que empieza ahora.");
        confCuentas();
      } catch (e) {
        fallo(e);
        b.disabled = false;
      }
    })
  );
  document.querySelectorAll("[data-reentrar]").forEach((b) =>
    b.addEventListener("click", () => formularioReentrar(cuentas.find((c) => c.id === b.dataset.reentrar)))
  );
}

function formularioReentrar(c) {
  const ms = c.proveedor === "microsoft";
  const caja = document.createElement("div");
  caja.className = "card mt";
  caja.style.maxWidth = "760px";
  caja.innerHTML = `<h2>Volver a conectar: ${esc(c.direccion)}</h2>
    <p class="small muted">La cuenta y sus correos se quedan; solo cambia ${ms ? "el permiso de Microsoft" : "la contraseña guardada (cifrada)"}.</p>
    ${ms ? "" : `<input id="re-clave" type="password" style="width:320px" placeholder="${c.proveedor === "gmail" ? "Contraseña de aplicación nueva" : "Contraseña nueva"}" autocomplete="off">`}
    <div class="row mt"><button class="btn primary" id="re-ir">${ms ? "Pedir el código a Microsoft" : "Probar y guardar"}</button></div>
    <div id="re-res" class="mt"></div>`;
  $("re-caja")?.remove();
  caja.id = "re-caja";
  $("conf").append(caja);
  caja.scrollIntoView({ behavior: "smooth" });
  $("re-ir").addEventListener("click", async (ev) => {
    const b = ev.target;
    const res = $("re-res");
    b.disabled = true;
    let fuera = () => {};
    try {
      if (ms) {
        fuera = await tauri.event.listen("codigo-microsoft", ({ payload }) => {
          res.innerHTML = `<div class="info"><p>1. Abra la página de Microsoft y escriba este código:</p><p><span class="codigo">${esc(payload.codigo)}</span></p>
            <p>2. Inicie sesión con <b>${esc(c.direccion)}</b>. Esto sigue solo cuando termine.</p>
            <button class="btn primary" id="re-pagina">Abrir la página de Microsoft</button></div>`;
          $("re-pagina").addEventListener("click", () => abrir({ enlace: payload.pagina }));
        });
        res.innerHTML = `<div class="info">Pidiendo el código a Microsoft…</div>`;
      } else res.innerHTML = `<div class="info">Probando la conexión…</div>`;
      await pedir("volver_a_entrar", { cuenta_id: c.id, clave: ms ? null : $("re-clave").value });
      aviso("Listo: la cuenta vuelve a leer el correo.");
      confCuentas();
    } catch (e) {
      res.innerHTML = `<div class="error">No se pudo: ${esc(e)}</div>`;
      b.disabled = false;
    } finally {
      fuera();
    }
  });
}
