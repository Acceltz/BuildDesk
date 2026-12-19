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
  if (localStorage.getItem(PRIMEROS_OCULTOS) === "1") return null;
  // 0.4.4 claude: con WhatsApp y correo, solo queda lo de Claude (si falta; lo llena engancharPrimeros).
  if (conWhatsapp && conCorreo) return '<div id="pp-claude-solo"></div>';
  const paso = (hecho, n, titulo, texto, boton) => `
    <div class="row" style="align-items:flex-start;gap:12px;margin-top:12px">
      <span class="pill ${hecho ? "OK" : "AZUL"}" style="min-width:28px;text-align:center">${hecho ? "✓" : n}</span>
      <div class="grow"><b>${titulo}</b><div class="small muted">${texto}</div></div>
      ${hecho ? `<span class="small faint">Listo</span>` : boton}
    </div>`;
  return `<div class="card mb" id="primeros" style="max-width:760px">
      <div class="row"><h2 style="margin:0">Bienvenido a BuildDesk</h2><span class="grow"></span><button class="btn sm fantasma" id="pp-no">Ahora no</button></div>
      <p class="small muted" style="margin:6px 0 0">Tres pasos y queda listo. Todo se guarda en este PC.</p>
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
      <div id="pp-claude-paso"></div>
    </div>`;
}

// Los botones (después de pintar Hoy) y, si BuildDesk se acaba de reabrir para prender WhatsApp, el paso siguiente.
function engancharPrimeros(i) {
  pintarClaudeListo(); // 0.4.4 claude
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

// ------------------------------------------------------------------ 0.4.4 claude: Claude para un usuario nuevo

// Cómo está Claude (Claude Code en el PC y con la sesión iniciada). Se mira una vez por ventana (y con «Ya lo hice,
// revisar»): `claude auth status`, sin ventana y sin gastar.
let claudeListo = null;
const COMANDO_CLAUDE = "irm https://claude.ai/install.ps1 | iex";

async function pintarClaudeListo(otraVez) {
  const enBienvenida = $("pp-claude-paso");
  const solo = $("pp-claude-solo");
  if (!enBienvenida && !solo) return;
  if (!claudeListo || otraVez) {
    if (enBienvenida) enBienvenida.innerHTML = '<div class="small faint" style="margin-top:12px">Revisando Claude…</div>';
    try {
      claudeListo = await pedir("claude_listo");
    } catch {
      return;
    }
  }
  const l = claudeListo;
  const listo = l.instalado && l.sesion;
  const caja = $("pp-claude-paso") || $("pp-claude-solo");
  if (!caja) return;
  // Ya está todo: en la bienvenida se marca hecho; fuera de ella no se muestra nada.
  if (listo && caja.id === "pp-claude-solo") return (caja.innerHTML = "");
  const desktop = l.desktop && !l.desktop_conectado ? ' <button class="btn sm fantasma" id="pp-desktop" title="Opcional: para usar BuildDesk también desde Claude Desktop">Conectar BuildDesk a Claude Desktop</button>' : "";
  const pasos = listo
    ? '<div class="small muted">Claude ya está listo. El Claude de BuildDesk trae su conexión con BuildDesk: no hay que instalar nada más. Pídale lo que quiera en la sección Claude o con Ctrl+J.</div>'
    : `<div class="small muted">Para que Claude le ayude dentro de BuildDesk (clasificar correos, ordenar chats, escribirle a alguien cuando usted lo pida…) necesita Claude Code con su cuenta de Claude. Se hace una sola vez:</div>
      <ol class="small" style="margin:6px 0 0 18px;padding:0">
        ${l.instalado ? "" : `<li>Tenga una cuenta de Claude (en claude.ai; el plan Pro o Max).</li>
        <li>Abra <b>PowerShell</b>: tecla Windows, escriba <i>PowerShell</i> y Enter.</li>
        <li>Pegue esto y pulse Enter: <code>${esc(COMANDO_CLAUDE)}</code> <button class="btn sm fantasma" id="pp-copiar">Copiar</button> Espere a que termine.</li>`}
        <li>${l.instalado ? "Abra <b>PowerShell</b> (tecla Windows, escriba <i>PowerShell</i> y Enter), escriba" : "Después escriba"} <code>claude</code> y Enter: se abre el navegador para entrar con su cuenta de Claude. Acepte y cierre PowerShell.</li>
        <li>Vuelva aquí y toque «Ya lo hice, revisar».</li>
      </ol>
      <div class="small muted" style="margin-top:6px">El Claude de BuildDesk ya trae su conexión con BuildDesk: no hay que instalar nada más.</div>`;
  const cuerpo = `<div class="row" style="align-items:flex-start;gap:12px;margin-top:12px">
      <span class="pill ${listo ? "OK" : "AZUL"}" style="min-width:28px;text-align:center">${listo ? "✓" : "3"}</span>
      <div class="grow"><b>${listo ? "Claude" : l.instalado ? "Inicie sesión en Claude" : "Instale Claude"}</b>${pasos}${desktop ? `<div style="margin-top:6px">${desktop}</div>` : ""}</div>
      ${listo ? '<span class="small faint">Listo</span>' : '<button class="btn primary sm" id="pp-revisar">Ya lo hice, revisar</button>'}
    </div>`;
  caja.innerHTML = caja.id === "pp-claude-solo" ? `<div class="card mb" style="max-width:760px"><h2 style="margin:0">Falta Claude</h2>${cuerpo}</div>` : cuerpo;
  $("pp-copiar")?.addEventListener("click", () => {
    copiarTexto(COMANDO_CLAUDE);
    aviso("Copiado: péguelo en PowerShell con clic derecho.");
  });
  $("pp-revisar")?.addEventListener("click", async () => {
    await pintarClaudeListo(true);
    if (claudeListo?.instalado && claudeListo?.sesion) aviso("Claude está listo.");
    else fallo(claudeListo?.instalado ? "Claude Code está, pero todavía sin sesión: escriba claude en PowerShell y entre con su cuenta." : "Todavía no encuentro Claude Code en este PC.");
  });
  if ($("pp-desktop"))
    conConfirmacion($("pp-desktop"), "Sí, agregar BuildDesk a Claude Desktop (antes guardo una copia de su configuración)", async () => {
      try {
        await pedir("conectar_claude_desktop");
        claudeListo = { ...claudeListo, desktop_conectado: true };
        aviso("Listo. Cierre Claude Desktop del todo (también del área de notificaciones) y ábralo otra vez: ahí verá BuildDesk.");
      } catch (e) {
        fallo(e);
      }
      pintarClaudeListo();
    });
}
