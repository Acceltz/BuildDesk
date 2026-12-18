// Versión 0.4.2 (paso 4.8): la pantalla de la clave para abrir (clave.html), lo primero que abre BuildDesk.
// - Si hay clave: «BuildDesk · Escriba su clave», y nada más. Con la clave correcta (o sin clave) pasa a index.html.
// - «¿Olvidó la clave? Confirmar con Windows»: si Windows confirma, pide una clave nueva (o «Quitar la clave»).
// - La primera vez sin clave: una vez «Ponga una clave para abrir BuildDesk» («Ponerla ahora» o «Ahora no»).
// Todo va dentro de una función: los nombres de aquí no chocan con los de los demás archivos de la pantalla.
"use strict";

(() => {
  const invocar = (comando, datos) => window.__TAURI__.core.invoke(comando, datos);
  const caja = document.getElementById("clave-caja");
  const marca = `<div class="clave-marca"><i>B</i><span>BuildDesk</span></div>`;
  const limpio = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const textoDe = (e) => limpio(e?.message || e);
  let reloj = null;

  const entrar = () => location.replace("index.html");

  function pintar(html) {
    clearInterval(reloj);
    caja.innerHTML = marca + html;
    caja.querySelector("input")?.focus();
  }
  const mensaje = (texto, mal) => {
    const m = caja.querySelector(".clave-msg");
    m.className = `clave-msg ${mal ? "error" : "nota"}`;
    m.textContent = texto || "";
  };

  async function mirar() {
    let e;
    try {
      e = await invocar("clave_estado");
    } catch (x) {
      return pintar(`<div class="error">${textoDe(x)}</div>`);
    }
    if (e.otra_cuenta) return pintarOtraCuenta(e.otra_cuenta);
    if (e.abriendo) return pintar(`<p class="muted">Abriendo BuildDesk… Si la vez anterior todavía se está cerrando o el programa se acaba de actualizar, puede tardar unos minutos: no lo cierre, se abre solo.</p>`);
    if (e.error) return pintar(`<h1>No se pudo abrir BuildDesk</h1><div class="error">${limpio(e.error)}</div>`);
    if (e.abierta) return e.preguntar ? pintarPreguntar() : entrar();
    pintarClave(e.espera);
  }

  // 0.4.3: BuildDesk ya está abierto en la otra cuenta de Windows (uno a la vez: la base es la misma).
  function pintarOtraCuenta(cuenta) {
    pintar(`<h1>BuildDesk ya está abierto en otra cuenta</h1>
      <p>BuildDesk ya está abierto en la cuenta de Windows «${limpio(cuenta)}». Ciérrelo allá y vuelva a intentar.</p>
      <p class="small muted">Solo se puede usar en una cuenta de Windows a la vez. Sus correos y chats son los mismos en las dos.</p>
      <div class="clave-msg"></div>
      <div class="clave-botones"><span class="grow"></span><button class="btn primary" id="clave-reintentar">Intentar de nuevo</button></div>`);
    const boton = document.getElementById("clave-reintentar");
    boton.focus();
    boton.addEventListener("click", async () => {
      boton.disabled = true;
      mensaje("Revisando…");
      try {
        await invocar("reintentar_abrir");
      } catch (x) {
        boton.disabled = false;
        mensaje(textoDe(x), true);
      }
      // Si allá ya se cerró, llega «listo»; si sigue abierto, llega otra vez «otra-cuenta».
    });
  }

  // «BuildDesk · Escriba su clave».
  function pintarClave(espera) {
    pintar(`<h1>Escriba su clave</h1>
      <form id="clave-form" class="clave-caja-form" style="display:grid;gap:12px">
        <input id="clave-escrita" type="password" autocomplete="current-password" aria-label="Clave" placeholder="Clave">
        <div class="clave-msg"></div>
        <div class="clave-botones"><span class="grow"></span><button class="btn primary" id="clave-entrar">Abrir</button></div>
      </form>
      <button class="clave-enlace" id="clave-olvido">¿Olvidó la clave? Confirmar con Windows</button>`);
    const entrada = document.getElementById("clave-escrita");
    const boton = document.getElementById("clave-entrar");
    const esperar = (s) => {
      clearInterval(reloj);
      let falta = s;
      const paso = () => {
        if (falta <= 0) {
          clearInterval(reloj);
          boton.disabled = false;
          return mensaje("");
        }
        boton.disabled = true;
        mensaje(`Demasiados intentos. Espere ${falta} segundos y vuelva a intentarlo.`, true);
        falta--;
      };
      paso();
      reloj = setInterval(paso, 1000);
    };
    if (espera > 0) esperar(espera);
    document.getElementById("clave-form").addEventListener("submit", async (ev) => {
      ev.preventDefault();
      if (!entrada.value) return entrada.focus();
      boton.disabled = true;
      try {
        await invocar("clave_abrir", { clave: entrada.value });
        entrar();
      } catch (x) {
        entrada.value = "";
        entrada.focus();
        boton.disabled = false;
        const e = await invocar("clave_estado").catch(() => null);
        if (e?.espera > 0) esperar(e.espera);
        else mensaje(textoDe(x), true);
      }
    });
    document.getElementById("clave-olvido").addEventListener("click", conWindows);
  }

  async function conWindows() {
    mensaje("Confirme con Windows en el cuadro que se abrió (PIN, huella, cara o la clave de su cuenta de Windows).");
    try {
      if (await invocar("clave_con_windows")) return pintarNueva(true);
      mensaje("Windows no confirmó. Puede intentarlo otra vez.", true);
    } catch (x) {
      mensaje(textoDe(x), true);
    }
  }

  // Una clave nueva: tras confirmar con Windows (con «Quitar la clave») o al ponerla la primera vez.
  function pintarNueva(recuperada) {
    pintar(`<h1>${recuperada ? "Ponga una clave nueva" : "Ponga una clave para abrir BuildDesk"}</h1>
      ${recuperada ? `<p class="muted">Windows confirmó que es usted. No se perdió nada.</p>` : ""}
      <form id="clave-nueva-form" style="display:grid;gap:12px">
        <label>Clave nueva<input id="clave-nueva" type="password" autocomplete="new-password"></label>
        <label>Repítala<input id="clave-repetida" type="password" autocomplete="new-password"></label>
        <div class="clave-msg"></div>
        <div class="clave-botones">
          ${recuperada ? `<button type="button" class="btn peligro" id="clave-quitar">Quitar la clave</button>` : `<button type="button" class="btn fantasma" id="clave-luego">Ahora no</button>`}
          <span class="grow"></span><button class="btn primary">Guardar</button>
        </div>
      </form>`);
    document.getElementById("clave-nueva-form").addEventListener("submit", async (ev) => {
      ev.preventDefault();
      const nueva = document.getElementById("clave-nueva").value;
      if (nueva !== document.getElementById("clave-repetida").value) return mensaje("Las dos claves no son iguales.", true);
      try {
        await invocar("clave_poner", { nueva, actual: null });
        entrar();
      } catch (x) {
        mensaje(textoDe(x), true);
      }
    });
    document.getElementById("clave-quitar")?.addEventListener("click", async () => {
      try {
        await invocar("clave_quitar", { actual: null });
        entrar();
      } catch (x) {
        mensaje(textoDe(x), true);
      }
    });
    document.getElementById("clave-luego")?.addEventListener("click", ahoraNo);
  }

  // La primera vez sin clave (una sola vez).
  function pintarPreguntar() {
    pintar(`<h1>Ponga una clave para abrir BuildDesk</h1>
      <p class="muted">Así, quien abra BuildDesk en este PC no ve sus correos ni sus chats sin la clave. Si la olvida, la cambia confirmando con Windows: no se pierde nada.</p>
      <div class="clave-msg"></div>
      <div class="clave-botones"><button class="btn fantasma" id="clave-luego">Ahora no</button><span class="grow"></span><button class="btn primary" id="clave-ya">Ponerla ahora</button></div>
      <p class="small muted">También la puede poner después en Sistema › Usuarios y permisos.</p>`);
    document.getElementById("clave-ya").addEventListener("click", () => pintarNueva(false));
    document.getElementById("clave-luego").addEventListener("click", ahoraNo);
  }

  async function ahoraNo() {
    try {
      await invocar("clave_ahora_no");
    } catch {
      // Si no se pudo anotar, se pregunta otra vez la próxima: no es grave.
    }
    entrar();
  }

  window.__TAURI__.event.listen("listo", mirar);
  window.__TAURI__.event.listen("otra-cuenta", mirar);
  mirar();
})();
