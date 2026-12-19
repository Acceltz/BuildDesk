// Versión 0.4.2: el ayudante de Sistema (pedido del usuario: «la opcion 1, que sea este animado (crea las
// animaciones), que esté "idling" como si fuera paimon de genshin impact»).
// Con la ventana ancha, a la derecha de Sistema flota un Claude en pixel art con un globo: un consejo de la pestaña
// que se ve y, si BuildDesk ya lo tiene a mano, un dato de «Ahora:». Con la ventana angosta se esconde.
// - Los consejos están escritos aquí (nunca llama a Claude) y cada uno es cierto en esta versión.
// - «Ahora:» sale solo de lo que la pantalla ya tiene (estado.inicio, estado.numerosWa, estado.etiquetas,
//   estado.contratos): ninguna llamada nueva a Rust.
// - Que no gaste (n.º 711): solo se anima con Sistema a la vista, la ventana visible (ni minimizada ni oculta,
//   ventanaOculta de marco.js) y el ayudante despierto; fuera de eso no hay animación ni temporizador vivo. Y flota
//   solo 20 s después de algo (entrar, cambiar de pestaña, «Otro consejo», despertar): después queda quieto en el
//   aire y solo parpadea (pedido del usuario: «Flota 20 s y luego quieto»). Todo se mueve con transform/opacity en piezas HTML (lo hace la
//   tarjeta de video, sin recolocar la página). «Reducir movimiento» de Windows: solo cambia la cara.
// marco.js (ir) y sistema.js (las píldoras) llaman a window.ayudanteSigue() al cambiar lo que se ve.
"use strict";

(() => {
  // Los consejos de cada parte de Sistema (las claves de `secciones` en sistema.js) y de las pestañas sin partes
  // (su vista). De 3 a 5 cada una; tests/pantalla.rs revisa que estén todas.
  const CONSEJOS = {
    conexiones: [
      "Aquí ve de un vistazo si el correo, WhatsApp y Claude están conectados, y qué falta.",
      "«Probar» entra a cada cuenta de correo y sale, sin bajar ni enviar nada.",
      "WhatsApp se vincula con el código QR o con el número de teléfono: escoja el que le quede más fácil.",
      "Probar Claude no le hace ninguna pregunta: no gasta.",
    ],
    cuentas: [
      "Si una cuenta pide «Volver a conectar», no se pierde nada: los correos se quedan y, al reconectar, sigue donde iba.",
      "BuildDesk lee el correo y WhatsApp solo mientras su ventana está abierta. Al cerrarla hace un respaldo.",
      "Gmail pide una «contraseña de aplicación» de 16 letras, no la contraseña normal.",
      "Sus correos quedan en la carpeta de datos de BuildDesk y no salen de este PC.",
    ],
    whatsapp: [
      "Puede tener varios números: cada uno se vincula con su propio código y tiene sus propios chats.",
      "BuildDesk no marca leído ni aparece «en línea»: el celular le sigue avisando los mensajes.",
      "Cada respuesta sale por el número de su chat.",
      "En el celular, BuildDesk aparece en «Dispositivos vinculados», y desde allí se puede quitar cuando quiera.",
    ],
    general: [
      "Al guardar, BuildDesk se cierra y se abre solo, y antes hace su respaldo.",
      "Si amplía el historial, las cuentas buscan desde la nueva fecha y lo que ya estaba no se repite.",
      "Las palabras urgentes (P1) y las que piden algo (P2) van una por renglón.",
      "De fábrica, BuildDesk se actualiza solo; si prefiere, puede pedir que solo avise y usted toca «Actualizar».",
    ],
    claude: [
      "Arriba, en «Claude conectado», puede ponerle un nombre a su Claude; ese nombre sale en la sección Claude, el pie del menú y el uso de tokens.",
      "Si abre BuildDesk con otra cuenta de Claude, toque «Reconectar Claude»: las conversaciones siguen con lo que BuildDesk tiene guardado.",
      "Claude solo ve lo de trabajo: los correos sin la etiqueta Personal y los chats marcados de trabajo.",
      "Lo que Claude lee viaja a los servidores de Anthropic, como cualquier conversación con Claude.",
      "Para un Claude que solo vea una empresa o un proyecto, toque «Usar en Claude Desktop» en esa etiqueta.",
    ],
    envio: [
      "Lo de una lista sale de a uno, con espera al azar, en su horario.",
      "Si BuildDesk se cerró mientras salía un mensaje, queda «¿Salió?»: usted dice si salió o lo vuelve a la cola.",
      "La cola se frena sola si WhatsApp falla, y nunca manda dos veces lo mismo.",
      "Las respuestas automáticas salen solo en chats de una persona, nunca en grupos, y como mucho una vez cada 12 horas.",
      "Al prender o apagar el envío, BuildDesk se cierra y se abre solo.",
    ],
    etiquetas: [
      "Las reglas ponen la etiqueta solas, a los correos guardados y a los que lleguen.",
      "A un chat la etiqueta se le pone desde WhatsApp.",
      "Filtrar por una etiqueta trae también lo de sus subetiquetas.",
      "Borrar una etiqueta no borra nada más: los correos y los chats se quedan.",
    ],
    reglas: [
      "Estas reglas deciden el contrato y la prioridad de los correos que lleguen; lo ya guardado no cambia.",
      "Una regla puede mirar el dominio, el correo exacto, una palabra o el código del asunto.",
      "Las palabras urgentes generales están en Cuentas › General.",
    ],
    avisos: [
      "Varios mensajes seguidos del mismo chat salen en un solo aviso.",
      "No avisa del chat que usted tiene abierto en la pantalla.",
      "Cada chat se puede cambiar: menú del chat › Avisos.",
      "Al tocar el aviso se abre ese chat o ese correo.",
    ],
    audios: [
      "Los audios de los chats de trabajo se pasan a texto en este PC: nada sale a internet.",
      "Un audio de un minuto tarda más o menos un minuto en pasarse a texto.",
      "El texto queda debajo de cada audio y entra al buscador.",
      "Las fotos, los PDF y los documentos se ven dentro de BuildDesk; arriba está «Abrir con Windows».",
    ],
    espacio: [
      "Si quedan menos de 2 GB, las descargas de fotos, archivos y correos se detienen solas.",
      "Al borrar archivos viejos, los mensajes se quedan con el botón «Bajar de nuevo».",
      "WhatsApp va borrando sus copias: lo muy viejo puede que ya no se pueda volver a bajar.",
    ],
    respaldos: [
      "BuildDesk hace un respaldo cada día y otro al cerrarse.",
      "Recuperar un respaldo no borra nada: la base de hoy queda aparte en la carpeta de respaldos.",
      "La copia a otro disco o USB se hace una vez por semana; si el disco no está, lo intenta cada hora.",
    ],
    exportar: [
      "La copia completa (.builddesk) deja el BuildDesk de otro PC igual y ya enlazado.",
      "Ese archivo trae las claves de sus correos: guárdelo como guarda sus claves.",
      "«Sacar a Excel» saca solo lo de trabajo: lo personal no sale.",
      "Mientras hace la copia, BuildDesk sigue trayendo correo y WhatsApp.",
    ],
    "sis-auditoria": [
      "Aquí ve qué salió, cuándo y por qué camino.",
      "Nadie puede cambiar ni borrar esta lista, tampoco BuildDesk.",
      "El registro no guarda textos de mensajes ni claves.",
      "Arriba puede ver solo lo que hizo usted, lo que hizo Claude o lo que salió.",
    ],
    "sis-usuarios": [
      "Con una clave puesta, BuildDesk la pide cada vez que se abre.",
      "Si olvida la clave, se cambia confirmando con su clave o PIN de Windows: no se pierde nada.",
      "La clave cuida la entrada a BuildDesk; sus datos siguen en este PC.",
    ],
    "sis-costos": [
      "Aquí ve cuántos tokens de Claude se gastaron hoy, en 7 días y en el mes, y quién los gastó.",
      "«Equivaldría a» es el precio público por token: su suscripción no le cobra esa cantidad.",
      "Con el selector de arriba ve una sola cuenta de Claude o todas juntas.",
      "La línea «Claude» del pie del menú dice cuánto lleva del límite semanal; un clic lo trae aquí.",
      "Claude Desktop no se puede contar; lo de la otra cuenta de Windows se ve cuando BuildDesk se abre allá.",
    ],
  };

  const cuantos = (n, uno, varios) => `${n} ${n === 1 ? uno : varios}`;
  const hoyLocal = () => {
    const d = new Date();
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  };
  // «Ahora:» de cada parte, con lo que la pantalla ya tiene. Sin dato a mano: nada.
  const AHORA = {
    conexiones: (i) => (i ? `${cuantos(i.cuentas.length, "cuenta", "cuentas")} de correo y WhatsApp ${i.whatsapp ? "prendido" : "apagado"}` : ""),
    cuentas: (i) => {
      if (!i) return "";
      if (!i.cuentas.length) return "todavía no hay cuentas de correo";
      const malas = i.cuentas.filter((c) => c.estado === "error" || c.clave_ajena).length;
      return malas ? `${cuantos(malas, "cuenta pide", "cuentas piden")} atención (mire la tabla)` : `${cuantos(i.cuentas.length, "cuenta", "cuentas")} de correo, sin errores`;
    },
    whatsapp: (i) => {
      if (!i) return "";
      if (!i.whatsapp) return "WhatsApp está apagado";
      const n = estado.numerosWa;
      if (!n) return "";
      if (!n.length) return "no hay ningún número";
      const malos = n.filter((m) => ["desvinculado", "reemplazado", "qr"].includes(m.fase)).length;
      return malos ? `${cuantos(malos, "número pide", "números piden")} vincularse` : `${cuantos(n.filter((m) => m.fase === "conectado").length, "número conectado", "números conectados")}`;
    },
    claude: (i) => (i ? (i.propuestas ? `${cuantos(i.propuestas, "propuesta espera", "propuestas esperan")} en «Propuestas de Claude»` : "no hay propuestas por revisar") : ""),
    envio: (i) => (i ? (i.dudosos ? `${cuantos(i.dudosos, "mensaje dice", "mensajes dicen")} «¿Salió?»` : `el envío está ${i.envio ? "prendido" : "apagado"}`) : ""),
    etiquetas: () => {
      const e = estado.etiquetas || [];
      const subs = e.filter((x) => x.madre_id).length;
      return `${cuantos(e.length - subs, "etiqueta", "etiquetas")}${subs ? ` y ${cuantos(subs, "subetiqueta", "subetiquetas")}` : ""}`;
    },
    reglas: () => (estado.contratos ? `${cuantos(estado.contratos.length, "contrato", "contratos")} para escoger` : ""),
    respaldos: (i) => {
      if (!i) return "";
      if (!i.ultimo_respaldo) return "todavía no hay respaldo";
      return i.ultimo_respaldo === hoyLocal() ? "el respaldo de hoy está hecho" : `el último respaldo es del ${diaLargo(i.ultimo_respaldo)}`;
    },
  };

  const DORMIR_MS = 60000;
  const FLOTAR_MS = 20000;
  const ancho = matchMedia("(min-width: 1500px)"); // el mismo ancho de ayudante.css
  let caja = null; // #ayudante, se arma la primera vez que se entra a Sistema
  let clave = null; // la parte o pestaña que se ve; null: fuera de Sistema
  let activo = false; // con temporizadores y oídos puestos
  let dormido = false;
  let relojFlota = 0;
  let ultimaActividad = 0;
  let mirando = "";
  const indice = {};
  // 0.4.4 historial (pedido del usuario: «no quiero que cambie de consejo o se actualice cada que cambio de pestaña»):
  // el consejo que se ve es de `deConsejo` y queda igual al cambiar de pestaña y al volver a Sistema; solo «Otro
  // consejo» lo cambia (por uno de la pestaña que se ve). Saluda una sola vez, la primera vez que aparece.
  let deConsejo = null;
  const relojes = new Set();

  const despues = (ms, fn) => {
    const id = setTimeout(() => {
      relojes.delete(id);
      fn();
    }, ms);
    relojes.add(id);
    return id;
  };
  const pararRelojes = () => {
    relojes.forEach(clearTimeout);
    relojes.clear();
  };

  // El dibujo: cada pieza es un SVG aparte (cuerpo, ojos, brazos, patitas) dentro de cajas HTML, para moverlas sin
  // recolocar nada. Un «pixel» del dibujo son 3 px: 24 × 16 en total (72 × 48 px).
  const rect = (x, y, w, h) => `<rect x="${x}" y="${y}" width="${w}" height="${h}"/>`;
  // Lo que se anima va en una caja HTML (div): Chromium no le pasa a la tarjeta de video una animación puesta en un
  // <svg> y la haría en cada cuadro (medido: 55 recálculos por segundo).
  const pieza = (clase, w, h) => `<div class="${clase}"><svg viewBox="0 0 ${w} ${h}">${rect(0, 0, w, h)}</svg></div>`;
  const DIBUJO = `
    <div class="ay-salto">
      <div class="ay-flota">
        ${[1, 2, 3, 4].map((n) => pieza(`ay-pata p${n}`, 2, 5)).join("")}
        ${pieza("ay-brazo izq", 3, 4)}
        ${pieza("ay-brazo der", 3, 4)}
        <svg class="ay-cuerpo" viewBox="0 0 18 12">${rect(0, 0, 18, 12)}</svg>
        <div class="ay-ojos"><svg viewBox="0 0 18 12">
          <g class="abiertos">${rect(4, 4, 2, 3)}${rect(12, 4, 2, 3)}</g>
          <g class="cerrados">${rect(4, 6, 2, 1)}${rect(12, 6, 2, 1)}</g>
          <g class="contentos">${[3, 4, 5, 4, 3].map((x, y) => rect(x, y + 3, 2, 1) + rect(16 - x, y + 3, 2, 1)).join("")}</g>
        </svg></div>
        <svg class="ay-z" viewBox="0 0 12 13">${rect(0, 9, 4, 1)}${rect(2, 10, 1, 1)}${rect(1, 11, 1, 1)}${rect(0, 12, 4, 1)}${rect(6, 0, 5, 1)}${rect(9, 1, 1, 1)}${rect(8, 2, 1, 1)}${rect(7, 3, 1, 1)}${rect(6, 4, 5, 1)}</svg>
      </div>
    </div>
    <div class="ay-piso"><div class="ay-sombra"></div></div>`;

  function armar() {
    if (caja) return;
    caja = document.createElement("aside");
    caja.id = "ayudante";
    caja.setAttribute("aria-label", "Consejos de BuildDesk");
    caja.innerHTML = `
      <div class="ay-globo">
        <p class="ay-consejo"></p>
        <p class="ay-ahora"><b>Ahora:</b> <span></span></p>
        <button class="btn sm fantasma ay-otro">Otro consejo</button>
      </div>
      <div class="ay-mascota" aria-hidden="true" title="Otro consejo">${DIBUJO}</div>`;
    document.querySelector("main").appendChild(caja);
    vigilarVista(); // 0.4.4 historial
    caja.querySelector(".ay-otro").addEventListener("click", otroConsejo);
    caja.querySelector(".ay-mascota").addEventListener("click", otroConsejo);
    caja.addEventListener("mousemove", mirar);
    caja.addEventListener("mouseleave", () => mirarA(""));
    // Un «de una vez» que terminó se quita, para que no vuelva a empezar al reanudar.
    caja.addEventListener("animationend", (e) => {
      const m = e.animationName.match(/^ay-(salta|inclina|aparece)-[ab]$/);
      if (m) caja.classList.remove(e.animationName.slice(3));
    });
  }

  // Reinicia una animación de una vez sin recolocar la página: alterna entre dos nombres iguales (-a y -b).
  function unaVez(nombre) {
    const a = caja.classList.contains(`${nombre}-a`);
    caja.classList.remove(`${nombre}-a`, `${nombre}-b`);
    if (nombre !== "aparece") caja.classList.remove("salta-a", "salta-b", "inclina-a", "inclina-b");
    caja.classList.add(`${nombre}-${a ? "b" : "a"}`);
  }

  // Flota 20 s (otra vez desde cero si ya flotaba) y luego se queda quieto: lo que se mueve sin fin es lo que gasta.
  function flotar() {
    clearTimeout(relojFlota);
    relojes.delete(relojFlota);
    caja.classList.add("flota");
    relojFlota = despues(FLOTAR_MS, () => caja.classList.remove("flota"));
  }

  function alegrar() {
    caja.classList.add("contento");
    despues(1400, () => caja.classList.remove("contento"));
  }

  function pintarGlobo() {
    deConsejo = clave;
    const lista = CONSEJOS[clave] || [];
    caja.querySelector(".ay-consejo").textContent = lista[indice[clave] % lista.length] || "";
    const ahora = AHORA[clave]?.(estado.inicio) || "";
    const p = caja.querySelector(".ay-ahora");
    p.hidden = !ahora;
    p.lastElementChild.textContent = ahora;
    caja.querySelector(".ay-otro").hidden = lista.length < 2;
    unaVez("aparece");
  }

  function saludar() {
    indice[clave] = (indice[clave] ?? -1) + 1;
    if (dormido) despertar();
    pintarGlobo();
    alegrar();
    flotar();
    unaVez("salta");
  }

  function otroConsejo() {
    indice[clave] = (indice[clave] ?? 0) + 1;
    pintarGlobo();
    flotar();
    unaVez("inclina");
  }

  // Mira hacia el mouse: los ojos se corren un pixel del dibujo hacia donde está.
  function mirar(e) {
    const r = caja.querySelector(".ay-cuerpo").getBoundingClientRect();
    const x = e.clientX < r.left ? "izq" : e.clientX > r.right ? "der" : "";
    mirarA(e.clientY < r.top ? `arr ${x}` : x);
  }
  function mirarA(lado) {
    if (lado.trim() === mirando) return;
    mirando = lado.trim();
    caja.classList.remove("mira-izq", "mira-der", "mira-arr");
    for (const l of mirando.split(" ").filter(Boolean)) caja.classList.add(`mira-${l}`);
  }

  function parpadeo() {
    despues(4000 + Math.random() * 4000, () => {
      caja.classList.add("parpadea");
      despues(150, () => {
        caja.classList.remove("parpadea");
        parpadeo();
      });
    });
  }

  function revisarSueno() {
    const falta = DORMIR_MS - (performance.now() - ultimaActividad);
    if (falta > 0) despues(falta, revisarSueno);
    else dormir();
  }

  function dormir() {
    pararRelojes();
    dormido = true;
    caja.classList.remove("contento", "parpadea", "flota");
    caja.classList.add("dormido");
    ajustar();
  }

  function despertar() {
    dormido = false;
    caja.classList.remove("dormido");
    ultimaActividad = performance.now();
    if (activo) {
      revisarSueno();
      parpadeo();
    }
    alegrar();
    flotar();
    ajustar();
  }

  const actividad = () => {
    ultimaActividad = performance.now();
    if (dormido) despertar();
  };
  const EVENTOS = ["mousemove", "pointerdown", "keydown", "wheel"];

  // Prende o apaga todo según lo que se ve: Sistema, ventana ancha y visible. Despierto, además, se anima.
  function ajustar() {
    if (!caja) return;
    const debe = !!clave && ancho.matches && !ventanaOculta();
    if (debe && !activo) {
      activo = true;
      ultimaActividad = performance.now();
      for (const ev of EVENTOS) document.addEventListener(ev, actividad, { passive: true, capture: true });
      if (!dormido) {
        revisarSueno();
        parpadeo();
      }
    } else if (!debe) {
      if (activo) for (const ev of EVENTOS) document.removeEventListener(ev, actividad, { capture: true });
      activo = false;
      pararRelojes();
      caja.classList.remove("contento", "parpadea", "flota");
    }
    // A la altura de la primera tarjeta. 0.4.4 historial: también cuando algo aparece encima de la vista después de
    // pintarla (la franja «Hay una versión nueva» llega sola, más tarde): lo avisa `seguirLaVista`.
    const arriba = debe && `${$("vista").offsetTop + 16}px`;
    if (arriba && caja.style.top !== arriba) caja.style.top = arriba;
    caja.classList.toggle("vivo", debe && !dormido);
  }

  // Lo llaman ir() (marco.js) y las píldoras de Sistema (sistema.js) después de pintar.
  window.ayudanteSigue = () => {
    const ver = enSistema();
    document.body.classList.toggle("con-ayudante", ver);
    if (!ver) {
      clave = null;
      return ajustar();
    }
    armar();
    const conPartes = PESTANAS_SISTEMA.find(([v]) => v === estado.vista)?.[2];
    clave = conPartes ? estado.conf : estado.vista;
    if (!deConsejo) saludar(); // la primera vez; después el consejo se queda (0.4.4 historial)
    ajustar();
  };
  // 0.4.4 historial: la vista cambia de alto cuando algo aparece o se va encima de ella (la franja de la versión
  // nueva, la miga): el ayudante se vuelve a poner a la altura de la primera tarjeta y no tapa nada.
  let seguirLaVista = null;
  const vigilarVista = () => {
    if (seguirLaVista || !window.ResizeObserver || !$("vista")) return;
    seguirLaVista = new ResizeObserver(() => clave && ajustar());
    seguirLaVista.observe($("vista"));
  };
  ancho.addEventListener("change", ajustar);
  document.addEventListener("ventana-cambio", ajustar); // marco.js: minimizada, oculta o de vuelta
})();
