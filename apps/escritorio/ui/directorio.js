// Versión 0.4.5: Contratos › Directorio y «¿Quién es?» (pedido del usuario: «¿voy a poder conectar personas,
// correos y contratos de manera clara?»). Lo de antes en WhatsApp › Personas (quién le escribe, su equipo, por
// contrato y por etiqueta) está aquí, en la píldora «Quién le escribe»; `ir("resumen")` y `ir("personas")` llegan
// aquí (ALIAS_VISTA en marco.js).
// - Personas: cada una con su empresa, sus contratos y el rol en cada uno; un clic abre su ficha en el cajón (nombre,
//   empresa, correos y números, y en qué contratos está y con qué rol: agregar, cambiar, quitar).
// - Empresas: nombre, NIT, tipo (empresa, consorcio, unión temporal) y sus dominios de correo (nunca correo gratis).
// - «¿Quién es?» desde un correo abierto (correo.js) y desde un chat (app.js): una persona que ya está o una nueva,
//   su empresa y sus contratos con su rol. Lo que llega de ella se ordena solo (datos/directorio.rs).
// Va DESPUÉS de app.js (usa vistas, estado, pedir…). Lo de otras personas (nombres, correos) va siempre con esc().
"use strict";

vistas.directorio = verDirectorio;

const TIPOS_EMPRESA = [["empresa", "Empresa"], ["consorcio", "Consorcio"], ["union_temporal", "Unión temporal"]];

// Versión 0.3.6: un número de WhatsApp a la vista; el identificador interno («LID», 14 dígitos o más) nunca crudo.
function numeroLegible(v) {
  return /^\d{14,}$/.test(v) ? `Contacto de WhatsApp (…${v.slice(-4)})` : `+${v}`;
}

// Lo del directorio (personas, participaciones, empresas y roles), fresco.
async function datosDirectorio() {
  estado.directorioDatos = await pedir("directorio");
  return estado.directorioDatos;
}

// Las listas para escoger un rol o una empresa escribiendo (o escribir uno nuevo). Van una vez en el cajón.
function listasDirectorio(v) {
  return `<datalist id="dl-roles">${v.roles.map((r) => `<option value="${esc(r.nombre)}"></option>`).join("")}</datalist>
    <datalist id="dl-empresas">${v.empresas.map((e) => `<option value="${esc(e.nombre)}"></option>`).join("")}</datalist>`;
}

const contactoLegible = (c) => (c.tipo === "correo" ? c.valor : numeroLegible(c.valor));
const fechasParticipacion = (p) => (p.desde || p.hasta ? ` <span class="faint">(${esc(p.desde || "…")} a ${esc(p.hasta || "hoy")})</span>` : "");

async function verDirectorio() {
  const e = (estado.directorio ||= { pildora: "personas", buscar: "" });
  let v;
  try {
    v = await datosDirectorio();
  } catch (err) {
    $("vista").innerHTML = `<div class="error">${esc(err)}</div>`;
    return;
  }
  if (estado.vista !== "directorio") return; // el usuario ya se fue a otra sección
  const buscable = e.pildora !== "escriben";
  $("vista").innerHTML = `
    <p class="sub">Quién es quién en cada contrato: cada persona con su empresa, sus correos y números, y su rol en cada contrato. Lo que llega de alguien del directorio se ordena solo a su contrato.</p>
    <div class="row wrap mb" style="gap:10px">
      <div id="d-pildoras"></div><span class="grow"></span>
      ${buscable ? `<input id="d-buscar" type="search" value="${esc(e.buscar)}" placeholder="Buscar nombre, empresa, correo, contrato o rol" style="flex:1 1 220px;min-width:0;max-width:360px">` : ""}
      ${e.pildora === "personas" ? `<button class="btn primary" id="d-nueva">Agregar persona</button>` : e.pildora === "empresas" ? `<button class="btn primary" id="d-nueva">Agregar empresa</button>` : ""}
    </div>
    <div id="d-cuerpo"></div>`;
  pildoras($("d-pildoras"), [["personas", "Personas", String(v.personas.length)], ["empresas", "Empresas", String(v.empresas.length)], ["escriben", "Quién le escribe"]], e.pildora, (k) => {
    e.pildora = k;
    verDirectorio();
  });
  if (e.pildora === "empresas") pintarEmpresasDir(v);
  else if (e.pildora === "escriben") await pintarQuienEscribe($("d-cuerpo"));
  else pintarPersonasDir(v);
  $("d-nueva")?.addEventListener("click", () => (e.pildora === "empresas" ? abrirEmpresa(null) : personaNueva()));
  const buscar = $("d-buscar");
  if (buscar) {
    const filtrar = () => {
      e.buscar = buscar.value;
      const q = sinAcentos(buscar.value.trim()); // marco.js
      let vistos = 0;
      document.querySelectorAll("#d-cuerpo tr[data-buscar]").forEach((tr) => {
        const si = !q || tr.dataset.buscar.includes(q);
        tr.style.display = si ? "" : "none";
        vistos += si;
      });
      const nada = $("d-nada");
      if (nada) nada.style.display = vistos ? "none" : "";
    };
    buscar.addEventListener("input", filtrar);
    filtrar();
  }
}

function pintarPersonasDir(v) {
  const caja = $("d-cuerpo");
  if (!v.personas.length) {
    caja.innerHTML = `<div class="card"><div class="empty">Todavía no hay nadie en el directorio. Toque «Agregar persona», o abra un correo o un chat y toque «¿Quién es?».</div></div>`;
    return;
  }
  const suyas = (id) => v.participaciones.filter((p) => p.persona_id === id);
  // Primero quien está en algún contrato; después los demás.
  const orden = [...v.personas].sort((a, b) => (suyas(b.id).length > 0) - (suyas(a.id).length > 0));
  const fila = (p) => {
    const ps = suyas(p.id);
    const contactos = [...(p.correos ? p.correos.split(", ") : []), ...(p.numeros ? p.numeros.split(", ").map(numeroLegible) : [])];
    const buscar = sinAcentos([p.nombre, p.empresa, p.correos, p.numeros, ...ps.flatMap((x) => [x.contrato, x.rol, x.empresa])].filter(Boolean).join(" "));
    return `<tr class="clic" tabindex="0" data-persona="${esc(p.id)}" data-buscar="${esc(buscar)}">
      <td><div class="row" style="flex-wrap:nowrap">${avatar(p.nombre, true)}<b class="corta">${esc(p.nombre)}</b>${p.equipo ? ` <span class="pill OK">Equipo</span>` : ""}</div></td>
      <td>${p.empresa ? esc(p.empresa) : `<span class="faint">—</span>`}</td>
      <td>${ps.length ? ps.map((x) => `<div class="${x.activa ? "" : "faint"}" title="${x.activa ? "" : "Contrato terminado o fuera de sus fechas"}"><b>${esc(x.contrato)}</b> ${x.rol ? esc(x.rol) : `<span class="faint">sin rol</span>`}${x.empresa && x.empresa !== p.empresa ? ` <span class="faint">· ${esc(x.empresa)}</span>` : ""}</div>`).join("") : `<span class="faint">Ningún contrato</span>`}</td>
      <td class="small">${contactos.length ? `<span title="${esc(contactos.join("\n"))}">${esc(contactos[0])}${contactos.length > 1 ? ` <span class="faint">y ${contactos.length - 1} más</span>` : ""}</span>` : `<span class="faint">—</span>`}</td>
    </tr>`;
  };
  caja.innerHTML = `<div class="card sinpad">
      <table><thead><tr><th>Persona</th><th>Empresa</th><th>Contratos y rol</th><th>Correos y números</th></tr></thead>
      <tbody>${orden.map(fila).join("")}</tbody></table>
      <div class="empty" id="d-nada" style="display:none">Nadie coincide con lo que busca.</div>
    </div>`;
  caja.querySelectorAll("tr[data-persona]").forEach((tr) => {
    tr.addEventListener("click", () => abrirFichaPersona({ id: tr.dataset.persona }));
    tr.addEventListener("keydown", (ev) => ev.key === "Enter" && ev.target === tr && abrirFichaPersona({ id: tr.dataset.persona }));
  });
}

function pintarEmpresasDir(v) {
  const caja = $("d-cuerpo");
  if (!v.empresas.length) {
    caja.innerHTML = `<div class="card"><div class="empty">Todavía no hay empresas. Toque «Agregar empresa», o escriba la empresa en la ficha de una persona o de un contrato.</div></div>`;
    return;
  }
  const tipo = (t) => TIPOS_EMPRESA.find(([k]) => k === t)?.[1] || t;
  caja.innerHTML = `<div class="card sinpad">
      <table><thead><tr><th>Empresa</th><th>Tipo</th><th>NIT</th><th>Dominios de correo</th><th>Contratos</th><th>Personas</th></tr></thead>
      <tbody>${v.empresas
        .map(
          (x) => `<tr class="clic" tabindex="0" data-empresa="${esc(x.id)}" data-buscar="${esc(sinAcentos([x.nombre, x.nit, x.dominios, x.contratos].filter(Boolean).join(" ")))}">
          <td><b>${esc(x.nombre)}</b></td><td>${esc(tipo(x.tipo))}</td><td>${x.nit ? esc(x.nit) : `<span class="faint">—</span>`}</td>
          <td class="small">${x.dominios ? esc(x.dominios) : `<span class="faint">ninguno</span>`}</td>
          <td class="small">${x.contratos ? esc(x.contratos) : `<span class="faint">—</span>`}</td><td>${x.personas}</td></tr>`
        )
        .join("")}</tbody></table>
      <div class="empty" id="d-nada" style="display:none">Ninguna empresa coincide con lo que busca.</div>
    </div>`;
  caja.querySelectorAll("tr[data-empresa]").forEach((tr) => {
    tr.addEventListener("click", () => abrirEmpresa(tr.dataset.empresa));
    tr.addEventListener("keydown", (ev) => ev.key === "Enter" && ev.target === tr && abrirEmpresa(tr.dataset.empresa));
  });
}

// Lo que se vuelve a pintar después de un cambio en el cajón: el directorio si está abierto, si no la vista abierta
// (la ficha de un contrato, Correo, WhatsApp) se queda como está.
function alCambiarDirectorio() {
  if (estado.vista === "directorio") verDirectorio();
  window.alCambiarDirectorioExtra?.();
}

// ------------------------------------------------------------------ la ficha de una persona

// `quien`: { id } o { canal, quien } (sin ficha todavía: se guarda al tocar algo).
async function abrirFichaPersona(quien) {
  cajon("Ficha", `<div class="empty">Abriendo…</div>`);
  let f, v;
  try {
    [f, v] = await Promise.all([pedir("ficha_directorio", { id: quien.id || null, canal: quien.canal || null, quien: quien.quien || null }), datosDirectorio()]);
  } catch (e) {
    $("cajon-cuerpo").innerHTML = `<div class="error">${esc(e)}</div>`;
    return;
  }
  $("cajon-titulo").textContent = f.nombre;
  // Una ficha que solo se miró no está guardada (id vacío): se guarda al tocar Guardar, Agregar o Juntar.
  const de = f.id ? null : [f.contactos[0].tipo, f.contactos[0].valor];
  let quitarConfirmado = false;
  const origen = { auto: "lo juntó BuildDesk (firma del correo)", manual: "", claude: "propuesta de Claude" };
  const otros = v.personas.filter((p) => p.id !== f.id && (p.correos || p.numeros));
  const empresaSugerida = f.empresa || f.empresa_del_dominio?.[1] || "";
  $("cajon-cuerpo").innerHTML = `${listasDirectorio(v)}
    <div class="form">
      <label for="p-nombre">Nombre</label><input id="p-nombre" value="${esc(f.nombre)}">
      <label for="p-empresa">Empresa</label><input id="p-empresa" list="dl-empresas" value="${esc(f.empresa || "")}" placeholder="${esc(empresaSugerida ? `Por ejemplo ${empresaSugerida}` : "La empresa, el consorcio o la unión temporal")}">
      <label for="p-equipo">Mi equipo</label><span class="row" style="gap:8px"><input type="checkbox" id="p-equipo" style="width:auto" ${f.equipo ? "checked" : ""}><span class="small">Es de mi equipo (se le pueden poner correos a cargo)</span></span>
      <label for="p-nota">Nota</label><textarea id="p-nota" rows="2" placeholder="Cómo prefiere que le escriban, lo que conviene recordar…">${esc(f.nota || "")}</textarea>
    </div>
    <div class="row mt"><span class="small" id="p-aviso"></span><span class="grow"></span><button class="btn primary" id="p-guardar">Guardar</button></div>
    <h3 class="mt">En qué contratos está</h3>
    ${f.participaciones.length ? f.participaciones.map((p, n) => `<div class="row wrap mb" style="gap:6px"><span class="grow ${p.activa ? "" : "faint"}" style="min-width:0"><b>${esc(p.contrato)}</b> · ${p.rol ? esc(p.rol) : `<span class="faint">sin rol</span>`}${p.empresa ? ` · ${esc(p.empresa)}` : ""}${fechasParticipacion(p)}</span><button class="btn sm" data-cambiar="${n}">Cambiar</button><button class="btn sm fantasma" data-quitar="${n}">Quitar</button></div>`).join("") : `<p class="small faint">Todavía en ninguno.</p>`}
    <div class="card mt" id="p-contrato-caja" style="padding:12px">
      <div class="small muted mb" id="p-contrato-titulo">Agregar a un contrato</div>
      <div class="row wrap" style="gap:6px">
        <select id="p-k" style="flex:1 1 160px;min-width:0">${opcionesContrato("", "Escoja el contrato")}</select>
        <input id="p-rol" list="dl-roles" placeholder="Rol: escoja o escriba uno" style="flex:1 1 160px;min-width:0">
        <input id="p-k-empresa" list="dl-empresas" value="${esc(empresaSugerida)}" placeholder="Por qué empresa" style="flex:1 1 160px;min-width:0">
      </div>
      <div class="row wrap mt" style="gap:6px"><label class="small muted" for="p-desde">Desde</label><input type="date" id="p-desde"><label class="small muted" for="p-hasta">Hasta</label><input type="date" id="p-hasta"><span class="grow"></span><button class="btn sm fantasma" id="p-k-cancelar" hidden>Cancelar</button><button class="btn sm primary" id="p-k-guardar">Agregar</button></div>
      ${estado.contratos.length ? "" : `<p class="small faint" style="margin-bottom:0">Primero cree el contrato en Contratos › Registro.</p>`}
    </div>
    <h3 class="mt">Correos y números</h3>
    ${f.contactos.length ? f.contactos.map((c, n) => `<div class="row mb"><span class="corta">${c.tipo === "correo" ? "✉️ " : "💬 "}${esc(contactoLegible(c))}</span><span class="small faint">${esc(origen[c.origen] || "")}</span><span class="grow"></span>${f.id && f.contactos.length > 1 ? `<button class="btn sm" data-separar="${n}" title="Lo saca de esta ficha y le deja una propia">Quitar</button>` : ""}</div>`).join("") : `<p class="small faint">Ninguno todavía.</p>`}
    <div class="row wrap" style="gap:6px"><input id="p-contacto" placeholder="Otro correo o número de WhatsApp" style="flex:1 1 200px;min-width:0"><button class="btn sm" id="p-contacto-agregar">Agregar</button></div>
    <p class="small faint">Si ese correo o número ya era de otra ficha, las dos quedan como una.</p>
    <h3 class="mt">Es la misma persona que…</h3>
    <div class="row wrap"><select id="p-otro" style="flex:1;min-width:0"><option value="">Escoja quién</option>${otros.map((p, n) => `<option value="${n}">${esc(p.nombre)} — ${esc([p.correos, p.numeros ? p.numeros.split(", ").map(numeroLegible).join(", ") : ""].filter(Boolean).join(", "))}</option>`).join("")}</select><button class="btn" id="p-juntar">Juntar</button></div>
    <p class="small faint">Al juntar, las dos fichas quedan como una (con sus correos, números, contratos, notas y correos a cargo).</p>`;
  const reabrir = (id) => {
    alCambiarDirectorio();
    return abrirFichaPersona({ id });
  };
  $("p-guardar").addEventListener("click", async () => {
    if (f.a_cargo && !$("p-equipo").checked && !quitarConfirmado) {
      quitarConfirmado = true;
      $("p-aviso").textContent = `Tiene ${f.a_cargo} correo(s) a cargo: al sacarla del equipo quedan sin nadie a cargo. Toque «Guardar» otra vez para guardar y quitárselos.`;
      return;
    }
    try {
      const id = await pedir("guardar_persona", { id: f.id, de, nombre: $("p-nombre").value, equipo: $("p-equipo").checked, nota: $("p-nota").value });
      await pedir("persona_empresa", { id, de: null, empresa: $("p-empresa").value || null });
      aviso("Ficha guardada.");
      reabrir(id);
    } catch (e) {
      fallo(e);
    }
  });
  // Agregar a un contrato, o cambiar una (con «Cambiar» el formulario se llena con lo suyo).
  let cambiando = null;
  const caja = $("cajon-cuerpo");
  caja.querySelectorAll("[data-cambiar]").forEach((b) =>
    b.addEventListener("click", () => {
      const p = f.participaciones[b.dataset.cambiar];
      cambiando = p;
      $("p-k").value = p.contrato;
      $("p-rol").value = p.rol || "";
      $("p-k-empresa").value = p.empresa || "";
      $("p-desde").value = p.desde || "";
      $("p-hasta").value = p.hasta || "";
      $("p-contrato-titulo").textContent = `Cambiar ${p.contrato}`;
      $("p-k-guardar").textContent = "Guardar cambio";
      $("p-k-cancelar").hidden = false;
      $("p-contrato-caja").scrollIntoView({ block: "nearest" });
    })
  );
  $("p-k-cancelar").addEventListener("click", () => reabrir(f.id));
  $("p-k-guardar").addEventListener("click", async () => {
    if (!$("p-k").value) return aviso("Escoja el contrato.", true);
    try {
      const r = await pedir("poner_participacion", {
        persona_id: f.id,
        de,
        nombre: null,
        id: cambiando?.id || null,
        contrato: $("p-k").value,
        rol: $("p-rol").value || null,
        empresa: $("p-k-empresa").value || null,
        desde: $("p-desde").value || null,
        hasta: $("p-hasta").value || null,
      });
      aviso(ordenadoEnPalabras(r, cambiando ? "Cambio guardado." : `Listo: quedó en ${$("p-k").value}.`));
      reabrir(r.persona_id);
    } catch (e) {
      fallo(e);
    }
  });
  caja.querySelectorAll("[data-quitar]").forEach((b) =>
    b.addEventListener("click", async () => {
      const p = f.participaciones[b.dataset.quitar];
      try {
        await pedir("quitar_participacion", { id: p.id });
        aviso(`Listo: salió de ${p.contrato}.`);
        reabrir(f.id);
      } catch (e) {
        fallo(e);
      }
    })
  );
  $("p-contacto-agregar").addEventListener("click", async () => {
    const t = $("p-contacto").value.trim();
    if (!t) return aviso("Escriba un correo o un número.", true);
    const canal = t.includes("@") ? "correo" : "wa";
    if (canal === "wa" && t.replace(/\D/g, "").length < 7) return aviso("Ese número parece incompleto: escríbalo con el indicativo, por ejemplo 57 300 000 0000.", true);
    try {
      const id = await pedir("juntar_persona", { id: f.id, de, canal, quien: t });
      aviso("Agregado a la ficha.");
      reabrir(id);
    } catch (e) {
      fallo(e);
    }
  });
  $("p-juntar").addEventListener("click", async () => {
    const p = otros[$("p-otro").value];
    if (!p) return aviso("Escoja con quién juntarla.");
    const [canal, quien] = p.correos ? ["correo", p.correos.split(", ")[0]] : ["wa", p.numeros.split(", ")[0]];
    try {
      const id = await pedir("juntar_persona", { id: f.id, de, canal, quien });
      aviso("Juntadas en una sola ficha.");
      reabrir(id);
    } catch (e) {
      fallo(e);
    }
  });
  caja.querySelectorAll("[data-separar]").forEach((b) =>
    b.addEventListener("click", async () => {
      const c = f.contactos[b.dataset.separar];
      try {
        await pedir("separar_contacto", { canal: c.tipo, quien: c.valor });
        aviso("Quitado: ese correo o número ahora tiene su propia ficha.");
        reabrir(f.id);
      } catch (e) {
        fallo(e);
      }
    })
  );
}

// «Listo… y se ordenaron 3 correos y 1 chat suyos que esperaban su contrato».
function ordenadoEnPalabras(r, base) {
  const partes = [r.correos ? `${r.correos} correo${r.correos === 1 ? "" : "s"}` : "", r.chats ? `${r.chats} chat${r.chats === 1 ? "" : "s"}` : ""].filter(Boolean);
  const uno = (r.correos || 0) + (r.chats || 0) === 1;
  return partes.length ? `${base} ${partes.join(" y ")} que ${uno ? "esperaba su contrato ya quedó" : "esperaban su contrato ya quedaron"} en él.` : base;
}

// Alguien nuevo desde el directorio: con un correo o número (queda su ficha) o al menos un contrato.
async function personaNueva() {
  let v;
  try {
    v = await datosDirectorio();
  } catch (e) {
    return fallo(e);
  }
  cajon(
    "Agregar persona",
    `${listasDirectorio(v)}
    <div class="form">
      <label for="n-nombre">Nombre</label><input id="n-nombre" placeholder="Ing. Pérez, Residente de obra…">
      <label for="n-contacto">Correo o número</label><input id="n-contacto" placeholder="ana@constructora.com o 57 300 000 0000 (opcional)">
      <label for="n-empresa">Empresa</label><input id="n-empresa" list="dl-empresas" placeholder="La empresa, el consorcio o la unión temporal">
      <label for="n-k">Contrato</label><select id="n-k">${opcionesContrato("", "Ninguno por ahora")}</select>
      <label for="n-rol">Rol</label><input id="n-rol" list="dl-roles" placeholder="Escoja o escriba uno">
    </div>
    <p class="small faint">Escriba un correo o número, o escoja un contrato (o las dos cosas).</p>
    <div class="row"><span class="grow"></span><button class="btn primary" id="n-guardar">Agregar</button></div>`
  );
  $("n-guardar").addEventListener("click", async () => {
    const nombre = $("n-nombre").value.trim();
    const contacto = $("n-contacto").value.trim();
    const contrato = $("n-k").value;
    if (!nombre) return aviso("Escriba el nombre.", true);
    if (!contacto && !contrato) return aviso("Escriba un correo o número, o escoja un contrato.", true);
    try {
      const r = contacto
        ? await pedir("quien_es", { canal: contacto.includes("@") ? "correo" : "wa", quien: contacto, persona_id: null, nombre, empresa: $("n-empresa").value || null, dominio: false, contratos: contrato ? [{ contrato, rol: $("n-rol").value || null }] : [] })
        : await pedir("poner_participacion", { persona_id: "", de: null, nombre, id: null, contrato, rol: $("n-rol").value || null, empresa: $("n-empresa").value || null, desde: null, hasta: null });
      aviso(ordenadoEnPalabras(r, "Agregada al directorio."));
      alCambiarDirectorio();
      abrirFichaPersona({ id: r.persona_id });
    } catch (e) {
      fallo(e);
    }
  });
}

// ------------------------------------------------------------------ una empresa

async function abrirEmpresa(id) {
  let v;
  try {
    v = await datosDirectorio();
  } catch (e) {
    return fallo(e);
  }
  const x = v.empresas.find((e) => e.id === id) || { id: null, nombre: "", nit: "", tipo: "empresa", dominios: "", contratos: "" };
  const dominios = x.dominios ? x.dominios.split(", ") : [];
  const suyas = v.personas.filter((p) => p.empresa_id === x.id || v.participaciones.some((q) => q.persona_id === p.id && q.empresa === x.nombre && x.id));
  cajon(
    x.id ? x.nombre : "Agregar empresa",
    `<div class="form">
      <label for="e-nombre">Nombre</label><input id="e-nombre" value="${esc(x.nombre)}" placeholder="Constructora…, Consorcio…">
      <label for="e-nit">NIT</label><input id="e-nit" value="${esc(x.nit || "")}" placeholder="Opcional">
      <label for="e-tipo">Tipo</label><select id="e-tipo">${TIPOS_EMPRESA.map(([k, n]) => `<option value="${k}" ${x.tipo === k ? "selected" : ""}>${n}</option>`).join("")}</select>
    </div>
    <div class="row mt"><span class="grow"></span><button class="btn primary" id="e-guardar">${x.id ? "Guardar" : "Agregar"}</button></div>
    ${x.id
      ? `<h3 class="mt">Dominios de correo</h3>
    <p class="small muted">Un correo que llega de estos dominios se reconoce por la empresa aunque la persona no esté en el directorio (si la empresa está en un solo contrato, va a ese contrato). Gmail, Hotmail y los demás de correo gratis no sirven: los usa cualquiera.</p>
    ${dominios.length ? dominios.map((d) => `<div class="row mb"><span class="grow">@${esc(d)}</span><button class="btn sm fantasma" data-quitar-dominio="${esc(d)}">Quitar</button></div>`).join("") : `<p class="small faint">Ninguno todavía.</p>`}
    <div class="row wrap" style="gap:6px"><input id="e-dominio" placeholder="constructora.com" style="flex:1 1 200px;min-width:0"><button class="btn sm" id="e-dominio-agregar">Agregar dominio</button></div>
    <h3 class="mt">Contratos</h3><p class="small">${x.contratos ? esc(x.contratos) : `<span class="faint">Ninguno todavía: se pone en la ficha de cada persona o del contrato.</span>`}</p>
    <h3 class="mt">Personas</h3>
    ${suyas.length ? suyas.map((p) => `<div class="row mb clic" data-persona="${esc(p.id)}" style="cursor:pointer">${avatar(p.nombre, true)}<span class="grow corta">${esc(p.nombre)}</span><span class="small faint">Abrir</span></div>`).join("") : `<p class="small faint">Nadie todavía.</p>`}`
      : ""}`
  );
  const caja = $("cajon-cuerpo");
  $("e-guardar").addEventListener("click", async () => {
    try {
      const nuevo = await pedir("guardar_empresa", { id: x.id, nombre: $("e-nombre").value, nit: $("e-nit").value || null, tipo: $("e-tipo").value });
      aviso(x.id ? "Empresa guardada." : "Empresa agregada: ahora puede ponerle sus dominios de correo.");
      alCambiarDirectorio();
      abrirEmpresa(nuevo);
    } catch (e) {
      fallo(e);
    }
  });
  $("e-dominio-agregar")?.addEventListener("click", async () => {
    try {
      await pedir("dominio_empresa", { empresa_id: x.id, dominio: $("e-dominio").value, poner: true });
      aviso("Dominio agregado: vale para los correos que lleguen.");
      alCambiarDirectorio();
      abrirEmpresa(x.id);
    } catch (e) {
      fallo(e);
    }
  });
  caja.querySelectorAll("[data-quitar-dominio]").forEach((b) =>
    b.addEventListener("click", async () => {
      try {
        await pedir("dominio_empresa", { empresa_id: x.id, dominio: b.dataset.quitarDominio, poner: false });
        alCambiarDirectorio();
        abrirEmpresa(x.id);
      } catch (e) {
        fallo(e);
      }
    })
  );
  caja.querySelectorAll("[data-persona]").forEach((el) => el.addEventListener("click", () => abrirFichaPersona({ id: el.dataset.persona })));
}

// ------------------------------------------------------------------ «¿Quién es?» desde un correo o un chat

// `canal`: «correo» o «wa»; `quien`: la dirección o el chat (su canal_id). Si ya tiene ficha, se abre la ficha.
async function quienEs(canal, quien) {
  cajon("¿Quién es?", `<div class="empty">Abriendo…</div>`);
  let f, v;
  try {
    [f, v] = await Promise.all([pedir("ficha_directorio", { id: null, canal, quien }), datosDirectorio()]);
  } catch (e) {
    $("cajon-cuerpo").innerHTML = `<div class="error">${esc(e)}</div>`;
    return;
  }
  if (f.id) return abrirFichaPersona({ id: f.id });
  const contacto = contactoLegible(f.contactos[0]);
  const conDominio = f.dominio && !f.empresa_del_dominio;
  $("cajon-cuerpo").innerHTML = `${listasDirectorio(v)}
    <p>Diga quién es <b>${esc(contacto)}</b>: lo que llegue de esta persona se ordena solo a su contrato.</p>
    <div class="form">
      <label><input type="radio" name="q-quien" value="nueva" checked style="width:auto"> Alguien nuevo</label><input id="q-nombre" value="${esc(f.nombre)}" placeholder="Su nombre">
      <label><input type="radio" name="q-quien" value="ya" style="width:auto" ${v.personas.length ? "" : "disabled"}> Ya está</label><select id="q-persona" ${v.personas.length ? "" : "disabled"}><option value="">${v.personas.length ? "Escoja quién (otro correo o número suyo)" : "Todavía no hay nadie en el directorio"}</option>${v.personas.map((p) => `<option value="${esc(p.id)}">${esc(p.nombre)}${p.empresa ? ` — ${esc(p.empresa)}` : ""}</option>`).join("")}</select>
      <label for="q-empresa">Empresa</label><input id="q-empresa" list="dl-empresas" value="${esc(f.empresa_del_dominio?.[1] || "")}" placeholder="La empresa, el consorcio o la unión temporal">
      ${conDominio ? `<span></span><label class="small" style="display:flex;gap:6px;align-items:center"><input type="checkbox" id="q-dominio" checked style="width:auto"> Los correos de @${esc(f.dominio)} son de esta empresa</label>` : ""}
    </div>
    <h3 class="mt">Sus contratos</h3>
    <div id="q-contratos"></div>
    <button class="btn sm" id="q-otro">+ Otro contrato</button>
    ${estado.contratos.length ? "" : `<p class="small faint">Todavía no hay contratos: créelos en Contratos › Registro. Puede guardar a la persona y su empresa igual.</p>`}
    <div class="row mt"><span class="grow"></span><button class="btn primary" id="q-guardar">Guardar</button></div>`;
  const filaContrato = () => {
    $("q-contratos").insertAdjacentHTML(
      "beforeend",
      `<div class="row wrap mb q-contrato" style="gap:6px"><select data-k style="flex:1 1 160px;min-width:0">${opcionesContrato(estado.contratos.length === 1 ? estado.contratos[0].codigo : "", "Escoja el contrato")}</select><input data-rol list="dl-roles" placeholder="Rol: escoja o escriba uno" style="flex:1 1 160px;min-width:0"><button class="btn sm fantasma" data-quitar title="Quitar esta fila">×</button></div>`
    );
    const fila = $("q-contratos").lastElementChild;
    fila.querySelector("[data-quitar]").addEventListener("click", () => fila.remove());
  };
  if (estado.contratos.length) filaContrato();
  $("q-otro").addEventListener("click", filaContrato);
  $("q-persona").addEventListener("change", () => {
    document.querySelector('[name="q-quien"][value="ya"]').checked = true;
    const p = v.personas.find((x) => x.id === $("q-persona").value);
    if (p?.empresa && !$("q-empresa").value) $("q-empresa").value = p.empresa;
  });
  $("q-guardar").addEventListener("click", async () => {
    const ya = document.querySelector('[name="q-quien"]:checked').value === "ya";
    if (ya && !$("q-persona").value) return aviso("Escoja quién es, o marque «Alguien nuevo».", true);
    const contratos = [...document.querySelectorAll("#q-contratos .q-contrato")].map((x) => ({ contrato: x.querySelector("[data-k]").value, rol: x.querySelector("[data-rol]").value || null })).filter((x) => x.contrato);
    try {
      const r = await pedir("quien_es", { canal, quien, persona_id: ya ? $("q-persona").value : null, nombre: ya ? null : $("q-nombre").value, empresa: $("q-empresa").value || null, dominio: !!$("q-dominio")?.checked, contratos });
      aviso(ordenadoEnPalabras(r, "Listo: quedó en el directorio."));
      alCambiarDirectorio();
      abrirFichaPersona({ id: r.persona_id });
    } catch (e) {
      fallo(e);
    }
  });
}

// El botón en un correo abierto (correo.js lo llama al pintarlo): «¿Quién es?», o su nombre y rol si ya está.
window.quienEsCorreo = async function quienEsCorreo(lector, x) {
  const remite = lector.querySelector(".remite");
  if (!remite || !x.remitente || x.carpeta !== "recibidos") return;
  const sitio = remite.querySelector(".dir") || remite.lastElementChild;
  sitio.insertAdjacentHTML("afterend", `<button class="btn sm" data-quien-es style="margin-top:4px;max-width:100%" title="Decir quién es esta persona: su empresa y sus contratos (Contratos › Directorio)">¿Quién es?</button>`);
  const b = remite.querySelector("[data-quien-es]");
  b.addEventListener("click", () => quienEs("correo", x.remitente));
  try {
    const f = await pedir("ficha_directorio", { id: null, canal: "correo", quien: x.remitente });
    const p = f.participaciones.filter((q) => q.activa);
    if (f.id && (p.length || f.empresa)) {
      b.innerHTML = `<span class="corta">${esc(p.length ? p.map((q) => `${q.contrato}${q.rol ? ` · ${q.rol}` : ""}`).join(", ") : f.empresa)}</span>`;
      b.title = "Su ficha en el directorio (Contratos › Directorio)";
    }
  } catch {
    // Sin la ficha, queda «¿Quién es?».
  }
};

// El botón en un chat de una persona (app.js lo llama al abrir el chat; los grupos no).
window.botonQuienEs = function botonQuienEs(c) {
  const fila = document.querySelector("#w-panel .chatcab .row");
  if (!fila || c.es_grupo) return;
  fila.insertAdjacentHTML("beforeend", `<button class="btn sm" id="w-quien-es" title="Decir quién es esta persona: su empresa y sus contratos (Contratos › Directorio)">¿Quién es?</button>`);
  $("w-quien-es").addEventListener("click", () => quienEs("wa", c.canal_id));
};

// ------------------------------------------------------------------ la ficha de un contrato (contratos.js)

// «Personas del contrato» (quién, por qué empresa, con qué rol) con «Agregar persona», y «Chats del contrato» (los
// de trabajo que tienen este contrato). `caja` está en el cajón de la ficha del contrato.
window.personasDelContrato = async function personasDelContrato(caja, codigo) {
  let v, chats;
  try {
    [v, chats] = await Promise.all([datosDirectorio(), pedir("chats", { marca: "trabajo", etiqueta: null })]);
  } catch (e) {
    caja.innerHTML = `<div class="error mb">${esc(e)}</div>`;
    return;
  }
  if (!caja.isConnected) return;
  const suyas = v.participaciones.filter((p) => p.contrato === codigo);
  const persona = (id) => v.personas.find((p) => p.id === id) || { nombre: "?" };
  chats = chats.filter((c) => c.contrato === codigo);
  caja.innerHTML = `${listasDirectorio(v)}
    <div class="grid g2 mb">
      <div class="card sinpad"><div class="card-cab"><h2>Personas del contrato</h2><span class="faint small">${suyas.length || ""}</span></div>
        ${suyas.length ? `<table><tbody>${suyas.map((p) => `<tr class="clic" tabindex="0" data-persona="${esc(p.persona_id)}"><td><div class="row" style="flex-wrap:nowrap">${avatar(persona(p.persona_id).nombre, true)}<span class="corta ${p.activa ? "" : "faint"}">${esc(persona(p.persona_id).nombre)}</span></div></td><td class="small">${p.rol ? esc(p.rol) : `<span class="faint">sin rol</span>`}${p.empresa ? `<div class="faint">${esc(p.empresa)}</div>` : ""}</td></tr>`).join("")}</tbody></table>` : `<div class="small faint" style="padding:14px 16px">Todavía nadie. Agregue a quienes trabajan en este contrato: lo que llegue de ellos se ordena solo aquí.</div>`}
        <div class="row wrap" style="gap:6px;padding:10px 16px">
          <select id="fp-persona" style="flex:1 1 150px;min-width:0"><option value="">Escoja quién</option>${v.personas.map((p) => `<option value="${esc(p.id)}">${esc(p.nombre)}</option>`).join("")}<option value="__nueva">+ Alguien nuevo…</option></select>
          <input id="fp-rol" list="dl-roles" placeholder="Rol" style="flex:1 1 120px;min-width:0">
          <button class="btn sm primary" id="fp-agregar">Agregar persona</button>
        </div>
      </div>
      <div class="card sinpad"><div class="card-cab"><h2>Chats del contrato</h2><span class="faint small">${chats.length || ""}</span></div>
        ${chats.length ? chats.map((c, n) => `<div class="plazo" data-chat-k="${n}"><span style="color:var(--wa)">${ico("whatsapp")}</span><span class="grow corta">${esc(c.nombre || c.canal_id.split("@")[0])}</span><span class="small faint">${esc(c.ultimo_mensaje ? hace(c.ultimo_mensaje) : "")}</span></div>`).join("") : `<div class="small faint" style="padding:14px 16px">Ningún chat de trabajo tiene este contrato. Se le pone en WhatsApp, en el chat («Contrato»).</div>`}
      </div>
    </div>`;
  caja.querySelectorAll("tr[data-persona]").forEach((tr) => {
    tr.addEventListener("click", () => abrirFichaPersona({ id: tr.dataset.persona }));
    tr.addEventListener("keydown", (ev) => ev.key === "Enter" && ev.target === tr && abrirFichaPersona({ id: tr.dataset.persona }));
  });
  caja.querySelectorAll("[data-chat-k]").forEach((el) =>
    el.addEventListener("click", () => {
      cerrarCajon();
      irAlChat(chats[el.dataset.chatK].id);
    })
  );
  $("fp-agregar").addEventListener("click", async () => {
    const quien = $("fp-persona").value;
    if (!quien) return aviso("Escoja quién, o «Alguien nuevo».", true);
    if (quien === "__nueva") return personaNueva();
    try {
      const r = await pedir("poner_participacion", { persona_id: quien, de: null, nombre: null, id: null, contrato: codigo, rol: $("fp-rol").value || null, empresa: null, desde: null, hasta: null });
      aviso(ordenadoEnPalabras(r, `Listo: quedó en ${codigo}.`));
      alCambiarDirectorio();
      personasDelContrato(caja, codigo);
    } catch (e) {
      fallo(e);
    }
  });
};

// ------------------------------------------------------------------ «Quién le escribe» (lo de WhatsApp › Personas)

async function pintarQuienEscribe(caja) {
  const [temas, gente, equipo] = await Promise.all([pedir("temas"), pedir("personas"), pedir("equipo")]);
  if (!caja.isConnected) return;
  const mayor = Math.max(1, ...gente.map((p) => p.cuantos));
  const donde = (c) => (c.includes(",") ? "Correo y WhatsApp" : c === "correo" ? "Correo" : "WhatsApp");
  caja.innerHTML = `
    <div class="grid g2 mb">
      <div class="card"><h2>Por contrato</h2>
        ${temas.length ? `<table><thead><tr><th>Contrato</th><th>Correos</th><th title="P1 y P2 de los últimos 30 días">Urgentes (30 días)</th><th>Chats</th><th>Mensajes (7 días)</th></tr></thead><tbody>
          ${temas.map((t) => `<tr><td><b>${esc(t.codigo)}</b> <span class="muted">${esc(t.nombre)}</span></td><td>${t.correos}</td><td>${t.urgentes ? `<span class="pill P2">${t.urgentes}</span>` : 0}</td><td>${t.chats}</td><td>${t.mensajes_semana}</td></tr>`).join("")}
        </tbody></table>` : `<div class="empty">Todavía no hay contratos.</div>`}
      </div>
      <div class="card"><h2>Por etiqueta</h2>
        ${estado.etiquetas.length ? `<table><thead><tr><th>Etiqueta</th><th>Correos</th><th>Chats</th></tr></thead><tbody>
          ${estado.etiquetas.map((e) => `<tr><td>${e.madre_id ? "\u2003" : ""}<span class="tag">${esc(rutaEtiqueta(e))}</span></td><td><button class="btn sm" data-correo="${esc(e.id)}">${e.correos}</button></td><td><button class="btn sm" data-chats="${esc(e.id)}">${e.chats}</button></td></tr>`).join("")}
        </tbody></table>` : `<div class="empty">Todavía no hay etiquetas. Créelas en Sistema › Etiquetas.</div>`}
      </div>
    </div>
    <div class="card mb"><h2>Mi equipo</h2>
      <p class="small muted">A quienes les pone correos a cargo (en cada correo, «A cargo de»). No se les avisa nada: BuildDesk no envía.</p>
      <div class="row wrap mb">${equipo.length ? equipo.map((p) => `<button class="btn" data-ficha-id="${esc(p.id)}" style="padding-left:4px" title="${esc(p.nombre)}">${avatar(p.nombre, true)}<span class="corta">${esc(p.nombre)}</span></button>`).join("") : `<span class="small faint">Todavía nadie. Agregue a alguien aquí, o abra la ficha de quien le escribe y marque «Es de mi equipo».</span>`}</div>
      <div class="row wrap"><input id="r-nuevo" placeholder="Nombre: Residente de obra, Ing. Pérez…" style="flex:1;min-width:0"><button class="btn primary" id="r-agregar">Agregar a mi equipo</button></div>
    </div>
    <div class="card"><h2>Quién le escribe más</h2>
      <p class="small muted">Personas (no notificaciones ni boletines). Cuando alguien pone su celular en la firma de sus correos y también le escribe por WhatsApp, BuildDesk lo junta solo en una ficha; lo demás lo junta usted en la ficha (o Claude lo propone).</p>
      ${(() => { const n = gente.filter((p) => p.sin_nombre).length; return n ? `<p class="small faint">${n} ${n === 1 ? "contacto" : "contactos"} sin nombre: WhatsApp no ha mandado su nombre todavía.</p>` : ""; })()}
      ${gente.length ? `<table><thead><tr><th>Nombre</th><th>Dónde</th><th>Mensajes</th><th></th><th>Último</th><th></th></tr></thead><tbody>
        ${gente.map((p, n) => `<tr><td><div class="row" style="align-items:flex-start">${avatar(p.nombre || p.quien, true)}<div><b>${esc(p.nombre || p.quien)}</b>${p.equipo ? ` <span class="pill OK">Equipo</span>` : ""}<div class="small faint">${esc(p.contactos)}</div></div></div></td><td>${donde(p.canales)}</td><td>${p.cuantos}</td><td style="width:26%"><div class="barra" style="width:${Math.round((100 * p.cuantos) / mayor)}%"></div></td><td class="small">${esc(fechaCorta(p.ultimo))}</td><td style="white-space:nowrap"><button class="btn sm" data-ficha="${n}">Ficha</button> <button class="btn sm" data-persona="${n}">Ver todo</button></td></tr>`).join("")}
      </tbody></table>` : `<div class="empty">Todavía no hay correos ni mensajes de personas.</div>`}
    </div>`;
  caja.querySelectorAll("[data-correo]").forEach((b) =>
    b.addEventListener("click", () => {
      Object.assign(estado.correo, { etiqueta: b.dataset.correo, origen: "", cuenta: "", prioridad: "", contrato: "", a_cargo: "", sel: null });
      ir("correo");
    })
  );
  caja.querySelectorAll("[data-chats]").forEach((b) =>
    b.addEventListener("click", () => {
      Object.assign(estado.whatsapp, { etiqueta: b.dataset.chats, marca: "", sel: null });
      ir("whatsapp");
    })
  );
  caja.querySelectorAll("[data-persona]").forEach((b) =>
    b.addEventListener("click", () => {
      const p = gente[b.dataset.persona];
      estado.buscar = { texto: "", quien: p.buscar || p.quien };
      ir("buscar");
    })
  );
  caja.querySelectorAll("[data-ficha]").forEach((b) =>
    b.addEventListener("click", () => {
      const p = gente[b.dataset.ficha];
      abrirFichaPersona(p.id ? { id: p.id } : { canal: p.canal, quien: p.quien });
    })
  );
  caja.querySelectorAll("[data-ficha-id]").forEach((b) => b.addEventListener("click", () => abrirFichaPersona({ id: b.dataset.fichaId })));
  $("r-agregar").addEventListener("click", async () => {
    try {
      await pedir("nuevo_del_equipo", { nombre: $("r-nuevo").value });
      aviso("Agregado a su equipo.");
      estado.equipo = await pedir("equipo");
      await pintarQuienEscribe(caja);
    } catch (e) {
      fallo(e);
    }
  });
}
