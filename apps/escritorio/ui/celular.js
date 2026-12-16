// WhatsApp → «Abrir la copia del celular» (paso 4.6d): la copia cifrada sale del celular conectado por cable (cable.js,
// «Seguir: escoger los chats») o de la carpeta WhatsApp que el usuario copió del celular (Android) al PC; un solo
// camino para los dos. La clave de 64 dígitos no se guarda en ningún lado: el campo se borra apenas se usa. Se ven
// los chats de la copia, se escogen y se guardan por detrás sin repetir nada; se puede detener y seguir.
// Usa lo de app.js y numeros.js (pedir, esc, $, cajon, cerrarCajon, aviso, fallo, estado, ir, verWhatsapp, nombreNumero).
"use strict";

const celularFecha = (t) => (t ? new Date(t).toLocaleDateString("es-CO", { dateStyle: "medium" }) : "—");
let celularSondeo = null;
// Los chats escogidos la última vez (para «Seguir»).
let celularEscogidos = [];

// `desde`: "cable" (el celular conectado por cable) o "carpeta" (la carpeta copiada a mano).
async function celularAbrir(desde) {
  const a = await pedir("celular_avance");
  if (a.estado === "trabajando") return celularVerAvance();
  const cable = desde === "cable";
  const numeros = (estado.numerosWa || []).filter((n) => n.numero);
  cajon(
    "Abrir la copia del celular",
    `${
      cable
        ? `<div class="info mb">La copia cifrada se lee del <b>celular conectado por cable</b>, con sus fotos y archivos.</div>`
        : `<div class="info mb"><b>Antes, en el celular (Android):</b><br>
       1. WhatsApp → Ajustes → Chats → Copia de seguridad → «Copia de seguridad cifrada de extremo a extremo»: actívela con
       «Usar clave de 64 dígitos» y guarde la clave.<br>
       2. Toque «Guardar» para hacer una copia nueva.<br>
       3. Con el cable, copie al PC la carpeta <b>Android › media › com.whatsapp › WhatsApp</b> (como se copian las fotos).</div>`
    }
     <div class="form">
       ${
         cable
           ? ""
           : `<label for="c-carpeta">Carpeta WhatsApp</label>
       <div class="row"><input id="c-carpeta" placeholder="La carpeta que copió del celular" style="flex:1"><button class="btn" id="c-escoger">Escoger…</button></div>
       <div class="ayuda">Escoja el archivo msgstore.db.crypt15 que está en WhatsApp › Databases.</div>`
       }
       <label for="c-clave">Clave de 64 dígitos</label>
       <input id="c-clave" type="password" autocomplete="off" spellcheck="false" placeholder="La que le mostró WhatsApp">
       <div class="ayuda">No se guarda en ningún lado: se usa solo para abrir la copia en este PC.</div>
       ${
         numeros.length > 1
           ? `<label for="c-numero">Es el celular de</label><select id="c-numero"><option value="">Escoja…</option>${numeros
               .map((n) => `<option value="${esc(n.numero)}">${esc(n.nombre)} (+${esc(n.numero)})</option>`)
               .join("")}</select><div class="ayuda">Los chats quedan en ese número.</div>`
           : ""
       }
       <span></span><div class="row"><button class="btn primary" id="c-abrir">Abrir la copia</button></div>
     </div>
     <div id="c-res" style="margin-top:16px"></div>`,
    true
  );
  $("c-escoger")?.addEventListener("click", async () => {
    try {
      const carpeta = await pedir("celular_elegir");
      if (carpeta) $("c-carpeta").value = carpeta;
    } catch (e) {
      fallo(e);
    }
  });
  $("c-abrir").addEventListener("click", async (ev) => {
    const b = ev.target;
    const res = $("c-res");
    const clave = $("c-clave").value;
    // La clave sale de la pantalla apenas se manda.
    $("c-clave").value = "";
    b.disabled = true;
    res.innerHTML = `<div class="empty">Abriendo la copia… con años de mensajes puede tardar unos minutos.</div>`;
    try {
      const v = await pedir("celular_abrir", { carpeta: $("c-carpeta")?.value || "", cable, clave, numero: $("c-numero")?.value || null });
      celularLista(v);
    } catch (e) {
      b.disabled = false;
      res.innerHTML = `<div class="error">${esc(e)}</div>`;
    }
  });
}

function celularLista(v) {
  const chats = v.chats;
  $("cajon-cuerpo").innerHTML = `
    <p class="small muted">${esc(v.archivo)} · ${chats.length} chat(s)${v.numero ? ` · quedan en ${esc(nombreNumero(v.numero))}` : ""}</p>
    <div class="row mb"><input id="c-filtro" placeholder="Buscar un chat" style="flex:1">
      <button class="btn sm" id="c-ninguno">Quitar todos</button></div>
    <div class="card" style="padding:0;max-height:52vh;overflow:auto"><table><thead><tr><th></th><th>Chat</th><th>Mensajes</th><th>Desde – hasta</th><th>En el Tablero</th></tr></thead><tbody>
    ${chats
      .map(
        (c) => `<tr data-id="${c.id}" data-nombre="${esc(c.nombre.toLowerCase())}">
          <td><input type="checkbox" data-chat="${c.id}" aria-label="Traer ${esc(c.nombre)}"></td>
          <td><b>${esc(c.nombre)}</b> ${c.es_grupo ? `<span class="pill GRIS">grupo</span>` : ""}${c.numero && !c.nombre.includes(c.numero) ? `<div class="small faint">+${esc(c.numero)}</div>` : ""}</td>
          <td class="num">${c.mensajes}</td>
          <td class="small">${esc(celularFecha(c.desde))} – ${esc(celularFecha(c.hasta))}</td>
          <td class="small">${c.en_tablero ? `Ya está (${c.en_tablero_mensajes} mensajes): lo que falte se agrega sin repetir` : "Nuevo"}</td></tr>`
      )
      .join("")}
    </tbody></table></div>
    <div class="row mt"><button class="btn primary" id="c-traer">Traer los escogidos</button><button class="btn" id="c-cerrar">Cerrar la copia</button>
      <span class="small muted" id="c-cuantos"></span></div>
    <div id="c-avance" style="margin-top:16px"></div>`;
  const marcados = () => [...document.querySelectorAll("input[data-chat]:checked")].map((x) => Number(x.dataset.chat));
  const contar = () => ($("c-cuantos").textContent = `${marcados().length} escogido(s)`);
  document.querySelectorAll("input[data-chat]").forEach((x) => x.addEventListener("change", contar));
  contar();
  $("c-filtro").addEventListener("input", (e) => {
    const t = e.target.value.trim().toLowerCase();
    document.querySelectorAll("tr[data-id]").forEach((f) => (f.style.display = !t || f.dataset.nombre.includes(t) ? "" : "none"));
  });
  $("c-ninguno").addEventListener("click", () => {
    document.querySelectorAll("input[data-chat]").forEach((x) => (x.checked = false));
    contar();
  });
  $("c-cerrar").addEventListener("click", celularCerrar);
  $("c-traer").addEventListener("click", () => {
    const ids = marcados();
    if (!ids.length) return ($("c-avance").innerHTML = `<div class="error">Escoja al menos un chat.</div>`);
    celularTraer(ids);
  });
}

async function celularTraer(ids) {
  celularEscogidos = ids;
  try {
    await pedir("celular_traer", { chats: ids });
  } catch (e) {
    return fallo(e);
  }
  celularVerAvance();
}

async function celularCerrar() {
  try {
    await pedir("celular_cerrar");
    cerrarCajon();
    aviso("Copia cerrada: la base descifrada se borró de este PC.");
  } catch (e) {
    fallo(e);
  }
}

// Cómo va: se pregunta seguido mientras trabaja (aunque se cierre el panel; al terminar avisa).
function celularVerAvance() {
  if (!$("c-avance")) cajon("Abrir la copia del celular", `<div id="c-avance"></div>`, true);
  clearTimeout(celularSondeo);
  const mirar = async () => {
    let a;
    try {
      a = await pedir("celular_avance");
    } catch (e) {
      return fallo(e);
    }
    const t = a.totales;
    const partes = [
      `${t.nuevos} mensaje(s) nuevo(s)`,
      t.juntados ? `${t.juntados} ya estaban en el Tablero (no se repiten)` : "",
      t.ya_estaban ? `${t.ya_estaban} ya se habían traído antes` : "",
      t.archivos ? `${t.archivos} foto(s) o archivo(s) (${t.traidos} traídos del celular)` : "",
      t.archivos_faltan ? `${t.archivos_faltan} archivo(s) que no están en la copia` : "",
      t.sistema + t.eliminados ? `${t.sistema + t.eliminados} aviso(s) del sistema o mensajes eliminados, que no se guardan` : "",
      t.otros ? `${t.otros} llamada(s), ubicación(es) u otros que no se guardan` : "",
    ].filter(Boolean);
    const caja = $("c-avance");
    const fin = a.estado !== "trabajando";
    // Mientras guarda no se escoge otra cosa; al terminar bien la copia ya se cerró.
    for (const id of ["c-traer", "c-cerrar"]) if ($(id)) $(id).disabled = a.estado === "trabajando" || a.estado === "listo";
    if (!caja) {
      if (fin) aviso(a.estado === "listo" ? `Copia del celular: listo. ${partes.join("; ")}.` : `Copia del celular: ${a.error || "detenida"}.`, a.estado === "error");
    } else if (a.estado === "trabajando") {
      caja.innerHTML = `<div class="info">Chat ${a.chat} de ${a.chats}: <b>${esc(a.nombre)}</b> · ${a.mensajes} de ${a.mensajes_chat} mensajes<br>${partes.map(esc).join("; ")}</div>
        <div class="row mt"><button class="btn" id="c-detener">Detener</button><span class="small muted">Lo que ya entró se queda; después puede seguir sin repetir nada.</span></div>`;
      $("c-detener").addEventListener("click", async (ev) => {
        ev.target.disabled = true;
        ev.target.textContent = "Deteniendo…";
        await pedir("celular_detener").catch(fallo);
      });
    } else if (a.estado === "listo") {
      caja.innerHTML = `<div class="info">Listo: ${partes.map(esc).join("; ")}. La copia se cerró y su base descifrada se borró de este PC.</div>
        <div class="row mt"><button class="btn primary" id="c-ver">Ver WhatsApp</button></div>`;
      $("c-ver").addEventListener("click", () => {
        cerrarCajon();
        ir("whatsapp");
      });
    } else {
      caja.innerHTML = `<div class="${a.estado === "error" ? "error" : "info"}">${a.estado === "error" ? esc(a.error) : "Detenido."} Hasta ahora: ${partes.map(esc).join("; ")}.</div>
        <div class="row mt"><button class="btn primary" id="c-seguir">Seguir</button><button class="btn" id="c-cerrar2">Cerrar la copia</button></div>`;
      $("c-seguir").addEventListener("click", () => celularTraer(celularEscogidos));
      $("c-cerrar2").addEventListener("click", celularCerrar);
    }
    if (fin) {
      if (estado.vista === "whatsapp") verWhatsapp();
    } else celularSondeo = setTimeout(mirar, 800);
  };
  mirar();
}

// Desde el cajón del cable (cable.js): «Seguir: escoger los chats» (cable) o «Abrirla desde la carpeta».
window.escogerChatsCelular = (desde) => celularAbrir(desde === "carpeta" ? "carpeta" : "cable").catch(fallo);
