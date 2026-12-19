// 0.4.5 conexión: dejar el correo, WhatsApp y Claude listos para conectar, fácil para un novato.
// - estadosConexion(): los tres juntos, cada uno «Funciona», «Falta» o «Con problema» con qué hacer, de lo que
//   BuildDesk ya sabe (inicio, config, motor_whatsapp y claude_listo). Lo usan la bienvenida de Hoy (primeros.js) y
//   Sistema › Cuentas › Conexiones (confConexiones, aquí).
// - «Probar» de cada uno: el correo entra de verdad a cada cuenta y sale, sin bajar ni enviar nada (probar_correo);
//   WhatsApp mira cómo va cada número; Claude mira que Claude Code esté y tenga la sesión iniciada (claude_listo y
//   claude_cuenta), sin hacerle ninguna pregunta: no gasta.
// - Las guías del formulario «Agregar cuenta» (guiaGmail, guiaHosting) y, en la edición -a, el aviso de que Outlook y
//   Hotmail todavía no se pueden agregar (sin el registro en Microsoft Entra no conectan).
// Va después de sistema.js, numeros.js y claude.js y antes de primeros.js: solo declara.
"use strict";

// Cómo está Claude (Claude Code en el PC y con la sesión). Se mira una vez por ventana, y otra con «Probar» o «Ya lo
// hice, revisar»: `claude auth status`, sin ventana y sin gastar.
let claudeListo = null;
const COMANDO_CLAUDE = "irm https://claude.ai/install.ps1 | iex";
const ENLACES_CONEXION = {
  dosPasos: "https://myaccount.google.com/signinoptions/twosv",
  contrasenasApp: "https://myaccount.google.com/apppasswords",
  planesClaude: "https://claude.com/pricing",
  claudeCode: "https://code.claude.com/docs/en/setup",
};

// Los tres estados. Cada uno: { nivel: "ok" | "falta" | "mal", texto (sin HTML), botones: [[clave, nombre, dato]] }.
async function estadosConexion({ fresco } = {}) {
  const [i, c] = await Promise.all([pedir("inicio"), pedir("config")]);
  const numeros = c.whatsapp.motor ? await pedir("motor_whatsapp") : [];
  estado.numerosWa = numeros;
  if (!claudeListo || fresco) claudeListo = await pedir("claude_listo").catch(() => null);
  return {
    i,
    c,
    numeros,
    correo: estadoCorreo(i.cuentas),
    whatsapp: estadoWhatsapp(c.whatsapp.motor, numeros),
    claude: estadoClaude(claudeListo, c.claude.leer),
  };
}

const variasCuentas = (n) => (n === 1 ? "1 cuenta" : `${n} cuentas`);

function estadoCorreo(cuentas) {
  if (!cuentas.length) return { nivel: "falta", texto: "Todavía no hay ninguna cuenta de correo.", botones: [["correo-agregar", "Agregar correo"]] };
  const malas = cuentas.filter((c) => c.estado === "error" || c.clave_ajena);
  if (malas.length)
    return {
      nivel: "mal",
      texto: `${malas.length === 1 ? "Una cuenta no se pudo leer" : `${malas.length} cuentas no se pudieron leer`}: ${malas.map((c) => c.direccion).join(", ")}. Lo nuevo de ${malas.length === 1 ? "esa cuenta" : "esas cuentas"} no está llegando. Toque «Probar» para saber qué pasa.`,
      botones: [["correo-ver", "Ver y arreglar"]],
    };
  return { nivel: "ok", texto: `${variasCuentas(cuentas.length)} leyendo bien: ${cuentas.map((c) => c.direccion).join(", ")}.`, botones: [["correo-agregar", "Agregar otra"]] };
}

function estadoWhatsapp(motor, numeros) {
  if (!motor) return { nivel: "falta", texto: "WhatsApp está apagado: falta conectarlo y vincular su número.", botones: [["wa-prender", "Conectar WhatsApp"]] };
  if (!numeros.length) return { nivel: "falta", texto: "Falta vincular su número de WhatsApp.", botones: [["wa-agregar", "Vincular mi WhatsApp"]] };
  const malo = numeros.find((n) => n.fase === "desvinculado" || n.fase === "reemplazado");
  if (malo)
    return {
      nivel: "mal",
      texto: `El WhatsApp «${malo.nombre}» ${malo.fase === "desvinculado" ? "quedó desvinculado" : "se abrió en otro programa"}: lo nuevo de ese número no está llegando. Lo ya guardado sigue aquí.`,
      botones: [["wa-arreglar", malo.fase === "desvinculado" ? "Volver a vincular" : "Volver a conectar", malo.id, malo.fase === "desvinculado"]],
    };
  const esperando = numeros.find((n) => n.fase === "qr" || (n.fase === "arrancando" && !n.numero));
  if (esperando)
    return {
      nivel: "falta",
      texto: `Falta vincular «${esperando.nombre}»: con el celular, lea el código QR o escriba el código de 8 letras.`,
      botones: [["wa-ver", "Vincular"]],
      esperando,
    };
  const sinRed = numeros.find((n) => n.fase === "desconectado");
  if (sinRed) return { nivel: "mal", texto: `«${sinRed.nombre}» está sin conexión: se reconecta solo. Si sigue así varios minutos, revise el internet de este PC.`, botones: [] };
  const listos = numeros.filter((n) => n.fase === "conectado");
  if (!listos.length) return { nivel: "falta", texto: "WhatsApp está arrancando…", botones: [], esperando: numeros[0] };
  return { nivel: "ok", texto: `${listos.length === 1 ? "1 número conectado" : `${listos.length} números conectados`}: ${listos.map((n) => n.nombre).join(", ")}. Los mensajes llegan al momento.`, botones: [["wa-ver", "Agregar otro número"]] };
}

function estadoClaude(l, leer) {
  if (!l) return { nivel: "mal", texto: "No pude revisar Claude en este PC. Toque «Probar» para intentarlo otra vez.", botones: [] };
  if (!l.instalado) return { nivel: "falta", texto: "Claude Code no está en este PC. Se instala una sola vez:", botones: [["claude-revisar", "Ya lo hice, revisar"]], pasos: true };
  if (!l.sesion) return { nivel: "falta", texto: "Claude Code ya está, pero falta entrar con su cuenta de Claude:", botones: [["claude-revisar", "Ya lo hice, revisar"]], pasos: true };
  if (!leer)
    return {
      nivel: "falta",
      texto: "Claude ya está listo, pero falta dejar que lea lo de trabajo de BuildDesk (solo lo de trabajo: lo personal no lo ve).",
      botones: [["claude-leer", "Dejar que Claude lea"]],
    };
  return { nivel: "ok", texto: "Claude está listo. Pídale lo que quiera en la sección Claude o con Ctrl+J.", botones: [] };
}

// Los pasos para instalar Claude Code o entrar con la cuenta, en palabras sencillas.
function pasosClaude(l) {
  return `<ol class="small conexion-detalle">
      ${l?.instalado ? "" : `<li>Tenga una cuenta de Claude con un plan de pago (Pro o Max): <button class="btn sm fantasma" data-cx-enlace="planesClaude">Ver los planes</button></li>
      <li>Abra <b>PowerShell</b>: tecla Windows, escriba <i>PowerShell</i> y Enter.</li>
      <li>Pegue esto y pulse Enter: <code>${esc(COMANDO_CLAUDE)}</code> <button class="btn sm fantasma" data-copiar-claude>Copiar</button> Espere a que termine.</li>`}
      <li>${l?.instalado ? "Abra <b>PowerShell</b> (tecla Windows, escriba <i>PowerShell</i> y Enter), escriba" : "Después escriba"} <code>claude</code> y Enter: se abre el navegador para entrar con su cuenta de Claude. Acepte y cierre PowerShell.</li>
      <li>Vuelva aquí y toque «Ya lo hice, revisar».</li>
    </ol>
    <div class="small muted" style="margin-top:6px">El Claude de BuildDesk ya trae su conexión con BuildDesk: no hay que instalar nada más. ¿Dudas? <button class="btn sm fantasma" data-cx-enlace="claudeCode">Instrucciones oficiales de Claude Code</button></div>`;
}

const PILDORA_CONEXION = { ok: ["OK", "Funciona"], falta: ["AZUL", "Falta"], mal: ["MAL", "Con problema"] };

// Un renglón: el número o la marca, el nombre, su estado, qué hacer y sus botones. `extra`: HTML ya armado debajo.
function filaConexion(n, titulo, e, extra = "", masBotones = "") {
  const [color, nombre] = PILDORA_CONEXION[e.nivel];
  const marca = e.nivel === "ok" ? "✓" : e.nivel === "mal" ? "!" : n;
  return `<div class="conexion-fila" data-conexion="${esc(titulo)}">
      <span class="pill ${color} numero">${marca}</span>
      <div class="grow"><b>${esc(titulo)}</b> <span class="pill ${color}">${nombre}</span>
        <div class="small muted">${esc(e.texto)}</div>${extra}</div>
      <div class="conexion-botones">${e.botones
        .map(([k, t, dato, borrar], i) => `<button class="btn sm ${i === 0 && e.nivel !== "ok" ? "primary" : ""}" data-con="${k}" ${dato ? `data-dato="${esc(dato)}"` : ""} ${borrar ? "data-borrar" : ""}>${esc(t)}</button>`)
        .join("")}${masBotones}</div>
    </div>`;
}

// Lo que hace cada botón de un estado. `desde`: "hoy" (la bienvenida) o "sistema". `repintar`: vuelve a mirar.
function engancharConexion(raiz, desde, repintar) {
  raiz.querySelectorAll("[data-con]").forEach((b) => {
    const k = b.dataset.con;
    const hacer = {
      "correo-agregar": async () => {
        await irSistema("cuentas");
        formularioCuenta(); // app.js
      },
      "correo-ver": () => irSistema("cuentas"),
      "wa-ver": () => irSistema("whatsapp"),
      "wa-agregar": async () => {
        if (desde !== "hoy") return irSistema("whatsapp");
        b.disabled = true;
        try {
          await pedir("agregar_numero", { nombre: "Mi WhatsApp" });
          aviso("En unos segundos aparece el código para vincular. Puede cambiarle el nombre después en Sistema › Cuentas › WhatsApp.");
        } catch (e) {
          fallo(e);
        }
        setTimeout(repintar, 1500);
      },
      "wa-arreglar": () => arreglarNumero(b.dataset.dato, b.hasAttribute("data-borrar")), // numeros.js
      "wa-prender": desde === "hoy" ? null : () => irSistema("whatsapp"),
      "claude-revisar": async () => {
        b.disabled = true;
        await repintar(true);
        if (claudeListo?.instalado && claudeListo?.sesion) aviso("Claude está listo.");
        else fallo(claudeListo?.instalado ? "Claude Code está, pero todavía sin sesión: escriba claude en PowerShell y entre con su cuenta." : "Todavía no encuentro Claude Code en este PC.");
      },
      "claude-leer": null,
    }[k];
    if (hacer) return b.addEventListener("click", () => Promise.resolve(hacer()).catch(fallo));
    // Lo que reabre BuildDesk pide un segundo toque.
    if (k === "claude-leer")
      conConfirmacion(b, "Sí, dejar que lea lo de trabajo (BuildDesk se cierra y se abre solo)", async () => {
        try {
          await guardarConfig((x) => (x.claude.leer = true)); // app.js: BuildDesk se reabre
        } catch (e) {
          fallo(e);
        }
      });
    if (k === "wa-prender")
      conConfirmacion(b, "Sí, conectar (BuildDesk se cierra y se abre solo)", async () => {
        localStorage.setItem(PRIMEROS_SIGUE, "whatsapp"); // primeros.js: al volver, sigue con el código
        try {
          await guardarConfig((x) => (x.whatsapp.motor = true));
        } catch (e) {
          localStorage.removeItem(PRIMEROS_SIGUE);
          fallo(e);
        }
      });
  });
  raiz.querySelectorAll("[data-cx-enlace]").forEach((b) => b.addEventListener("click", () => abrir({ enlace: ENLACES_CONEXION[b.dataset.cxEnlace] })));
  raiz.querySelectorAll("[data-copiar-claude]").forEach((b) =>
    b.addEventListener("click", () => {
      copiarTexto(COMANDO_CLAUDE);
      aviso("Copiado: péguelo en PowerShell con clic derecho.");
    })
  );
  raiz.querySelectorAll("[data-conectar-desktop]").forEach((b) =>
    conConfirmacion(b, "Sí, agregar BuildDesk a Claude Desktop (antes guardo una copia de su configuración)", async () => {
      try {
        await pedir("conectar_claude_desktop");
        claudeListo = { ...claudeListo, desktop_conectado: true };
        aviso("Listo. Cierre Claude Desktop del todo (también del área de notificaciones) y ábralo otra vez: ahí verá BuildDesk.");
      } catch (e) {
        fallo(e);
      }
      repintar();
    })
  );
}

// «Conectar BuildDesk a Claude Desktop» (opcional; asistente/nuevo.rs), si Claude Desktop está y todavía no lo tiene.
const botonConectarDesktop = (l) =>
  l?.desktop && !l.desktop_conectado
    ? `<div style="margin-top:6px"><button class="btn sm fantasma" data-conectar-desktop title="Opcional: para usar BuildDesk también desde Claude Desktop">Conectar BuildDesk a Claude Desktop</button></div>`
    : "";

// ------------------------------------------------------------------ Sistema › Cuentas › Conexiones

async function confConexiones(fresco) {
  const e = await estadosConexion({ fresco });
  if (estado.conf !== "conexiones" || !$("conf")) return;
  const tarjeta = (n, titulo, est, extra, probar) => `<div class="card mb" style="max-width:820px">
      ${filaConexion(n, titulo, est, extra, `<button class="btn sm" data-probar="${probar}">Probar</button>`)}
      <div data-probado="${probar}"></div>
    </div>`;
  $("conf").innerHTML = `
    <p class="sub">De un vistazo: si el correo, WhatsApp y Claude están conectados. «Probar» revisa cada uno sin enviar nada ni gastar consultas de Claude.</p>
    ${tarjeta(1, "Correo", e.correo, "", "correo")}
    ${tarjeta(2, "WhatsApp", e.whatsapp, e.whatsapp.nivel === "ok" ? lineaHistorialCelular() : "", "whatsapp")}
    ${tarjeta(3, "Claude", e.claude, (e.claude.pasos ? pasosClaude(claudeListo) : "") + botonConectarDesktop(claudeListo), "claude")}
    <div class="row" style="max-width:820px"><span class="grow small faint">La bienvenida de Hoy lleva paso a paso por los tres. Si la cerró, puede volver a verla.</span><button class="btn sm fantasma" id="cx-bienvenida">Ver la bienvenida otra vez</button></div>`;
  engancharConexion($("conf"), "sistema", (f) => confConexiones(f));
  $("cx-bienvenida").addEventListener("click", () => {
    localStorage.removeItem(PRIMEROS_OCULTOS); // primeros.js
    ir("hoy");
  });
  document.querySelectorAll("[data-probar]").forEach((b) =>
    b.addEventListener("click", async () => {
      const que = b.dataset.probar;
      const caja = document.querySelector(`[data-probado="${que}"]`);
      b.disabled = true;
      caja.innerHTML = `<p class="small muted">Probando…</p>`;
      try {
        caja.innerHTML = await { correo: probarCorreos, whatsapp: probarWhatsapp, claude: probarClaude }[que](e);
        engancharConexion(caja, "sistema", (f) => confConexiones(f));
      } catch (err) {
        caja.innerHTML = `<div class="error">${esc(err)}</div>`;
      } finally {
        b.disabled = false;
      }
    })
  );
}

const lineaProbada = (bien, texto) => `<li><span class="${bien ? "conexion-ok" : "conexion-mal"}">${bien ? "✓" : "✗"}</span> ${texto}</li>`;
const mayuscula = (t) => (t ? t.charAt(0).toUpperCase() + t.slice(1) : t);

// Entra a todas las cuentas a la vez y dice cómo le fue a cada una (sin internet, cada una espera 30 s como mucho).
async function probarCorreos(e) {
  if (!e.i.cuentas.length) return `<p class="small">No hay cuentas que probar. Toque «Agregar correo».</p>`;
  const probadas = await Promise.all(e.i.cuentas.map((c) => pedir("probar_correo", { cuenta_id: c.id }).catch((err) => ({ leer: String(err) }))));
  const lineas = [];
  for (const [n, c] of e.i.cuentas.entries()) {
    const p = probadas[n];
    const salida = p.enviar_probado ? (p.enviar ? ` <span class="conexion-mal">Para enviar: ${esc(mayuscula(p.enviar))}</span>` : " Entra a leer y a enviar.") : " Entra a leer.";
    lineas.push(lineaProbada(!p.leer, `<b>${esc(c.direccion)}</b>: ${p.leer ? esc(mayuscula(p.leer)) : salida}`));
  }
  return `<ul class="small conexion-detalle" style="list-style:none;padding-left:0">${lineas.join("")}</ul>`;
}

async function probarWhatsapp(e) {
  if (!e.c.whatsapp.motor) return `<p class="small">WhatsApp está apagado: toque «Conectar WhatsApp».</p>`;
  const numeros = await pedir("motor_whatsapp");
  if (!numeros.length) return `<p class="small">No hay ningún número. Toque «Vincular mi WhatsApp».</p>`;
  return `<ul class="small conexion-detalle" style="list-style:none;padding-left:0">${numeros
    .map((m) => {
      const [, texto] = fasesMotor[m.fase] || ["", m.fase]; // app.js
      return lineaProbada(m.fase === "conectado", `<b>${esc(m.nombre)}</b> ${m.numero ? `(+${esc(m.numero)})` : ""}: ${esc(texto)}${m.detalle ? ` <span class="muted">${esc(m.detalle)}</span>` : ""}`);
    })
    .join("")}</ul>`;
}

async function probarClaude() {
  const [l, cuenta] = await Promise.all([pedir("claude_listo"), pedir("claude_cuenta").catch(() => null)]);
  claudeListo = l;
  const leer = (await pedir("config")).claude.leer;
  return `<ul class="small conexion-detalle" style="list-style:none;padding-left:0">
      ${lineaProbada(l.instalado, l.instalado ? "Claude Code está en este PC." : `No encuentro Claude Code en este PC.${cuenta?.sin_programa ? ` <span class="muted">${esc(cuenta.sin_programa)}</span>` : ""}`)}
      ${l.instalado ? lineaProbada(l.sesion, l.sesion ? `Tiene la sesión iniciada${cuenta?.actual ? ` con <b>${esc(cuenta.actual.nombre)}</b>` : ""}.` : "Falta entrar con su cuenta de Claude (escriba claude en PowerShell).") : ""}
      ${lineaProbada(leer, leer ? "BuildDesk deja que Claude lea lo de trabajo." : "BuildDesk todavía no deja que Claude lea: toque «Dejar que Claude lea».")}
    </ul>${l.instalado && l.sesion ? "" : pasosClaude(l)}`;
}

// ------------------------------------------------------------------ guías del formulario «Agregar cuenta»

function guiaGmail() {
  return `<b>Gmail, paso a paso</b> (se hace una sola vez):
    <ol>
      <li><b>Active la verificación en dos pasos</b> de su cuenta de Google (si ya está activa, siga al paso 2). <button class="btn sm fantasma" type="button" data-cx-enlace="dosPasos">Abrir la verificación en dos pasos</button></li>
      <li><b>Saque una contraseña de aplicación</b>: escriba un nombre, por ejemplo <i>BuildDesk</i>, y toque <b>Crear</b>. Google muestra 16 letras en un cuadro. <button class="btn sm fantasma" type="button" data-cx-enlace="contrasenasApp">Abrir Contraseñas de aplicaciones</button>
        <div class="small faint">Si la página dice que no está disponible: falta el paso 1, o su cuenta es de una empresa que no lo permite (pregúntele a quien maneja el correo).</div></li>
      <li><b>Cópiela y péguela</b> abajo, en «Contraseña» (con o sin espacios). No es la contraseña normal de su Gmail.</li>
      <li>Toque <b>Probar y guardar</b>: BuildDesk entra a su Gmail para comprobar que sirve. Si algo falla, le dice qué hacer.</li>
    </ol>`;
}

function guiaHosting() {
  return `<b>Correo de su empresa o de su página web</b>: pídale a su proveedor (o a quien le maneja la página) el <b>servidor IMAP</b> (por ejemplo <i>mail.suempresa.com</i>), el <b>puerto</b> (casi siempre 993) y su <b>usuario</b> (muchas veces es la misma dirección). La contraseña es la de su correo. Al tocar <b>Probar y guardar</b>, BuildDesk entra para comprobar que sirve.`;
}

// En la edición -a no hay Microsoft: una dirección de Outlook o Hotmail lo dice, en vez de fallar sin explicación.
function avisoSinMicrosoft(direccion) {
  const caja = $("c-sin-ms");
  if (!caja) return;
  const ms = edicionA() && /@(outlook|hotmail|live|msn)\.[a-z.]+$/i.test(direccion);
  caja.hidden = !ms;
  caja.textContent = ms ? "Las cuentas de Outlook, Hotmail y Microsoft 365 todavía no se pueden agregar en esta versión de BuildDesk. Gmail y el correo de hosting sí." : "";
}

function engancharGuias(raiz) {
  raiz.querySelectorAll("[data-cx-enlace]").forEach((b) => b.addEventListener("click", () => abrir({ enlace: ENLACES_CONEXION[b.dataset.cxEnlace] })));
}

// ------------------------------------------------------------------ traer el historial del celular (pedido del usuario)

// Pedido del usuario: «habilita esa opción, pon un botón de importar o algo así». En WhatsApp, un menú «Importar» con
// texto (antes eran dos botones con solo un ícono) que abre lo mismo de siempre: el cable o la carpeta (cable.js,
// #w-cable) y el chat exportado (importar.js, #w-importar). Se cierra con un clic afuera (data-desplegable, marco.js).
function botonImportarWa() {
  return `<div class="dd" id="w-importar-dd"><button class="btn sm" id="w-importar-menu" data-desplegable aria-haspopup="menu" aria-controls="w-importar-opciones" aria-expanded="false" title="Traer el historial del celular o importar un chat exportado">${ico("importar")}Importar ▾</button>
      <div class="ddm" id="w-importar-opciones" role="menu">
        <button id="w-cable" role="menuitem" title="Android, por cable o desde una carpeta copiada al PC"><span>Traer historial del celular<span class="small faint dd-sub">Android, por cable o desde una carpeta copiada al PC</span></span></button>
        <button id="w-importar" role="menuitem" title="El archivo .zip o .txt de «Exportar chat»"><span>Importar un chat exportado<span class="small faint dd-sub">El archivo .zip o .txt de «Exportar chat»</span></span></button>
      </div></div>`;
}

// Una vez vinculado el número (la bienvenida, Conexiones y Sistema › Cuentas › WhatsApp).
const lineaHistorialCelular = () =>
  `<div class="row wrap mt historial-celular"><span class="grow small">¿Quiere traer el historial viejo de su celular? Años de mensajes y fotos, desde la copia de WhatsApp (solo Android).</span><button class="btn sm" data-traer-celular>Traer historial del celular</button></div>`;

// La lista de WhatsApp se vuelve a pintar seguido: se escucha en todo el documento.
document.addEventListener("click", (e) => {
  const boton = e.target.closest("#w-importar-menu");
  if (boton) {
    const abrir = !$("w-importar-dd").classList.contains("abierto");
    $("w-importar-dd").classList.toggle("abierto", abrir);
    boton.setAttribute("aria-expanded", abrir);
    return;
  }
  if (e.target.closest("#w-importar-opciones button")) {
    $("w-importar-dd")?.classList.remove("abierto");
    $("w-importar-menu")?.setAttribute("aria-expanded", "false");
  }
  if (e.target.closest("[data-traer-celular]")) abrirCable(); // cable.js
});
