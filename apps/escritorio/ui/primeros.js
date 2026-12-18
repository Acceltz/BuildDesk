// 0.4.3 instalador: «Primeros pasos» para quien abre BuildDesk por primera vez (sin correo ni WhatsApp): dos pasos en
// palabras simples, arriba de Hoy, que llevan de la mano a lo de Sistema (el código QR y el formulario del correo).
// Se va solo cuando los dos están hechos, o con «Ahora no» (queda guardado en esta ventana).

const PRIMEROS_OCULTOS = "primeros-pasos-ocultos";
// Al prender WhatsApp, BuildDesk se reabre: al volver, sigue con el código QR.
const PRIMEROS_SIGUE = "primeros-pasos-sigue";

// Lo que va arriba de Hoy. `null`: no hay nada que mostrar porque el usuario lo cerró (Hoy pone su línea de siempre).
function primerosPasos(i) {
  const conWhatsapp = (estado.numerosWa || []).some((n) => n.numero);
  const conCorreo = i.cuentas.length > 0;
  if (conWhatsapp && conCorreo) return "";
  if (localStorage.getItem(PRIMEROS_OCULTOS) === "1") return null;
  const paso = (hecho, n, titulo, texto, boton) => `
    <div class="row" style="align-items:flex-start;gap:12px;margin-top:12px">
      <span class="pill ${hecho ? "OK" : "AZUL"}" style="min-width:28px;text-align:center">${hecho ? "✓" : n}</span>
      <div class="grow"><b>${titulo}</b><div class="small muted">${texto}</div></div>
      ${hecho ? `<span class="small faint">Listo</span>` : boton}
    </div>`;
  return `<div class="card mb" id="primeros" style="max-width:760px">
      <div class="row"><h2 style="margin:0">Bienvenido a BuildDesk</h2><span class="grow"></span><button class="btn sm fantasma" id="pp-no">Ahora no</button></div>
      <p class="small muted" style="margin:6px 0 0">Dos pasos y queda listo. Todo se guarda en este PC.</p>
      ${paso(
        conWhatsapp,
        1,
        "Conecte su WhatsApp",
        "Con el celular lee un código, igual que en WhatsApp Web. Sus chats empiezan a llegar aquí. (No es un programa oficial de WhatsApp: Meta podría suspender la cuenta por usarlo.)",
        `<button class="btn primary sm" id="pp-whatsapp">Conectar WhatsApp</button>`
      )}
      ${paso(
        conCorreo,
        2,
        "Agregue su correo",
        "Escriba su dirección y su contraseña (Gmail pide una «contraseña de aplicación»; con Outlook de empresa se inicia sesión en la página de Microsoft).",
        `<button class="btn primary sm" id="pp-correo">Agregar correo</button>`
      )}
    </div>`;
}

// Los botones (después de pintar Hoy) y, si BuildDesk se acaba de reabrir para prender WhatsApp, el paso siguiente.
function engancharPrimeros(i) {
  $("pp-no")?.addEventListener("click", () => {
    localStorage.setItem(PRIMEROS_OCULTOS, "1");
    $("primeros")?.remove();
  });
  $("pp-correo")?.addEventListener("click", async () => {
    await irSistema("cuentas"); // sistema.js
    formularioCuenta(); // app.js
  });
  const boton = $("pp-whatsapp");
  if (boton && !i.whatsapp?.motor) {
    conConfirmacion(boton, "Sí, conectar (BuildDesk se cierra y se abre solo)", async () => {
      localStorage.setItem(PRIMEROS_SIGUE, "whatsapp");
      try {
        await guardarConfig((x) => (x.whatsapp.motor = true)); // app.js: BuildDesk se reabre
      } catch (e) {
        localStorage.removeItem(PRIMEROS_SIGUE);
        fallo(e);
      }
    });
  } else boton?.addEventListener("click", () => whatsappPrimeraVez().catch(fallo));
  if (localStorage.getItem(PRIMEROS_SIGUE) === "whatsapp" && i.whatsapp?.motor) {
    localStorage.removeItem(PRIMEROS_SIGUE);
    whatsappPrimeraVez().catch(fallo);
  }
}

// Con WhatsApp prendido: si todavía no hay ningún número, se agrega uno («Mi WhatsApp», se le cambia el nombre
// después) y se va a Sistema › WhatsApp, donde sale el código para leer con el celular.
async function whatsappPrimeraVez() {
  const numeros = await pedir("motor_whatsapp");
  if (!numeros.length) await pedir("agregar_numero", { nombre: "Mi WhatsApp" });
  await irSistema("whatsapp");
}
