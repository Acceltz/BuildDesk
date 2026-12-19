// Versión 0.4.0: «Contratos» como el prototipo del usuario (solo el diseño, nunca sus datos de ejemplo).
// - Pestañas: Registro, y en construcción Consultas, Materiales, Cambios y NP, Comités y Entregables a la entidad.
// - Registro: la tabla de contratos con las columnas del prototipo que BuildDesk sabe llenar (comando
//   `registro_contratos`); un clic abre la ficha del contrato al lado (el cajón), con lo pendiente, sus cuentas de
//   correo y sus reglas. Agregar un contrato sigue igual (comando `agregar_contrato`).
// Va ANTES de app.js (como marco.js): aquí solo se declara. Lo de otras personas (asuntos, nombres) va con esc().
"use strict";

const CONTRATOS_PRONTO = [["contratos-consultas", "Consultas"], ["contratos-materiales", "Materiales"], ["contratos-cambios", "Cambios y NP"], ["contratos-comites", "Comités"], ["contratos-entregables", "Entregables a la entidad"]];
{
  SECCIONES.find((x) => x.id === "contratos").pestanas.push(...CONTRATOS_PRONTO);
  document.addEventListener("DOMContentLoaded", () => {
    for (const [v, n] of CONTRATOS_PRONTO) agregarPestana("contratos", v, n, verEnConstruccion); // marco.js
  });
}

const ESTADOS_CONTRATO = { activo: ["Activo", "ok"], terminado: ["Terminado", "none"], liquidado: ["Liquidado", "none"] };
const estadoContrato = (e) => {
  const [t, k] = ESTADOS_CONTRATO[e] || [e, "none"];
  return `<span class="st ${k}">${esc(t)}</span>`;
};

async function verContratos() {
  const registro = await pedir("registro_contratos");
  if (estado.vista !== "contratos") return; // el usuario ya se fue a otra sección
  const filas = registro.filter((c) => !contratoFiltro() || c.codigo === contratoFiltro()); // el filtro de arriba (marco.js)
  const conEmpresa = registro.some((c) => c.empresa);
  const cols = ["Contrato", "Lado", ...(conEmpresa ? ["Empresa"] : []), "Estado", "Cuentas de correo", ""];
  const cuentas = (c) => {
    const l = c.cuentas ? c.cuentas.split(", ") : [];
    if (!l.length) return `<span class="faint">—</span>`;
    return `<span title="${esc(l.join("\n"))}">${esc(l[0])}${l.length > 1 ? ` <span class="faint">y ${l.length - 1} más</span>` : ""}</span>`;
  };
  const fila = (c) => `<tr class="clic" data-codigo="${esc(c.codigo)}" tabindex="0">
      <td><b>${esc(c.codigo)}</b> ${esc(c.nombre)}</td>
      <td>${pastillaLado(c.lado)}</td>
      ${conEmpresa ? `<td>${c.empresa ? esc(c.empresa) : `<span class="faint">—</span>`}</td>` : ""}
      <td>${estadoContrato(c.estado)}</td>
      <td class="small">${cuentas(c)}</td>
      <td><button class="btn sm" data-abrir>Abrir</button></td>
    </tr>`;
  const formulario = `
    <div class="card" id="k-agregar">
      <h2>Agregar contrato</h2>
      <div class="form">
        <label for="k-cod">Código</label><input id="k-cod" placeholder="Por ejemplo OB-01">
        <label for="k-nom">Nombre</label><input id="k-nom" placeholder="Nombre corto de la obra">
        <label for="k-lado">Lado</label><select id="k-lado"><option value="obra">Obra (contratista)</option><option value="interventoria">Interventoría</option></select>
        <span></span><div><button class="btn primary" id="k-guardar">Agregar</button></div>
      </div>
    </div>`;
  $("vista").innerHTML = !registro.length
    ? `<div class="info mb">Todavía no hay contratos. Agregue el primero: después se escoge en el filtro «Contrato» de arriba, en las reglas y en cada correo o chat.</div>${formulario}`
    : `<div class="card mb sinpad">
        <div class="card-cab"><h2>Registro de contratos</h2><span class="faint small">${filas.length === registro.length ? `${registro.length} contrato(s)` : `${filas.length} de ${registro.length}`}</span><span class="grow"></span>
          ${contratoFiltro() ? `<span class="chipf">Contrato: ${esc(contratoFiltro())}<button id="k-todos" title="Ver todos">×</button></span>` : ""}</div>
        <table><thead><tr>${cols.map((c) => `<th>${esc(c)}</th>`).join("")}</tr></thead><tbody>${filas.map(fila).join("")}</tbody></table>
      </div>
      ${formulario}`;
  $("k-todos")?.addEventListener("click", () => ponerContrato(""));
  document.querySelectorAll("#vista tr[data-codigo]").forEach((tr) => {
    tr.addEventListener("click", () => abrirFichaContrato(tr.dataset.codigo));
    tr.addEventListener("keydown", (ev) => ev.key === "Enter" && ev.target === tr && abrirFichaContrato(tr.dataset.codigo));
  });
  $("k-guardar").addEventListener("click", async () => {
    try {
      await pedir("agregar_contrato", { codigo: $("k-cod").value, nombre: $("k-nom").value, lado: $("k-lado").value });
      aviso("Contrato agregado.");
      ir("contratos");
    } catch (e) {
      fallo(e);
    }
  });
}

// La ficha de un contrato, al lado (el «drawer» del prototipo): qué es, lo pendiente, sus cuentas y sus reglas.
async function abrirFichaContrato(codigo) {
  let registro, hoy, reglas;
  try {
    [registro, hoy, reglas] = await Promise.all([pedir("registro_contratos"), pedir("hoy_tabla"), pedir("reglas_contrato")]);
  } catch (e) {
    return fallo(e);
  }
  const c = registro.find((x) => x.codigo === codigo);
  if (!c) return aviso("Ese contrato ya no está.");
  // Primero lo vencido o más cercano, luego lo P1 sin plazo, luego lo demás.
  const correos = hoy.correos
    .filter((x) => x.contrato === codigo)
    .sort((a, b) => (a.vence || "9999").localeCompare(b.vence || "9999") || String(a.prioridad || "P9").localeCompare(String(b.prioridad || "P9")));
  const chats = hoy.chats.filter((x) => x.contrato === codigo);
  const suyas = reglas.filter((r) => r.contrato === codigo);
  const tiposRegla = [["dominio", "Viene del dominio"], ["remitente", "Viene de (correo exacto)"], ["palabra", "Dice la palabra"], ["codigo_asunto", "El asunto tiene el código"]];
  const lista = c.cuentas ? c.cuentas.split(", ") : [];
  const pendiente = [
    ...correos.map((x, n) => {
      const plazo = x.vence ? x.vence.slice(0, 10) : "";
      return `<div class="plazo" data-correo="${n}">${x.prioridad ? `<span class="pill ${esc(x.prioridad)}">${esc(x.prioridad)}</span>` : ""}<span class="grow">${esc(x.asunto || "(sin asunto)")}<div class="small faint">${esc(x.remitente_nombre || x.remitente || "")}${plazo ? ` · ${esc(fechaTabla(plazo))}` : ""}</div></span>${plazo ? restanPlazo(hoy.habiles[plazo] ?? null, plazo) : ""}</div>`;
    }),
    ...chats.map((x, n) => `<div class="plazo" data-chat="${n}"><span style="color:var(--wa)">${ico("whatsapp")}</span><span class="grow">${esc(x.nombre || x.canal_id.split("@")[0])}<div class="small faint">${esc(x.texto || "")}</div></span><span class="small faint">${esc(hace(x.fecha))}</span></div>`),
  ].join("");
  cajon(
    "Ficha del contrato",
    `<div class="ficha-cab mb">
      <div class="row wrap">${pastillaLado(c.lado)}<span class="src">${esc([ESTADOS_CONTRATO[c.estado]?.[0] || c.estado, c.empresa].filter(Boolean).join(" · "))}</span></div>
      <h1>${esc(c.codigo)} · ${esc(c.nombre)}</h1>
      <div class="kline small">${[[c.por_atender, "correo por atender", "correos por atender"], [c.correos, "correo", "correos"], [c.chats, "chat", "chats"], [c.reglas, "regla", "reglas"]].map(([n, uno, varios]) => `<span><b>${n}</b> ${n === 1 ? uno : varios}</span>`).join("")}</div>
      <div class="row wrap mt"><label class="small muted" for="f-empresa">Empresa</label><input id="f-empresa" value="${esc(c.empresa || "")}" placeholder="La empresa o el consorcio del contrato" style="flex:1;min-width:200px"><button class="btn sm" id="f-empresa-guardar">Guardar</button></div>
      <div class="row wrap mt"><button class="btn" id="f-correo">${ico("correo")}Ver su correo</button><button class="btn" id="f-solo">Ver solo este contrato</button><button class="btn primary" id="f-claude">Continuar en Claude</button></div>
    </div>
    <div class="card mb sinpad"><div class="card-cab"><h2>Lo pendiente</h2><span class="faint small">lo mismo que en Hoy</span></div>
      ${pendiente || `<div class="small faint" style="padding:14px 16px">Nada pendiente de este contrato.</div>`}</div>
    <div id="f-personas"></div>
    <div class="grid g2 mb">
      <div class="card"><h2>Cuentas de correo</h2>
        ${lista.length ? lista.map((d) => `<div class="small" style="padding:3px 0">${esc(d)}</div>`).join("") : `<div class="small faint">Ninguna cuenta tiene este contrato por defecto.</div>`}
        <p class="small faint" style="margin-bottom:0">Las cuentas se agregan en Sistema › Cuentas.</p></div>
      <div class="card"><h2>Reglas de contrato</h2>
        ${suyas.length ? suyas.map((r) => `<div class="row" style="padding:3px 0"><span class="grow small">${esc(tiposRegla.find(([t]) => t === r.tipo)?.[1] || r.tipo)}: <b>${esc(r.valor)}</b>${r.prioridad ? ` <span class="pill ${esc(r.prioridad)}">${esc(r.prioridad)}</span>` : ""}</span><button class="btn sm" data-quitar-regla="${esc(r.id)}">Quitar</button></div>`).join("") : `<div class="small faint">Ninguna regla lleva correos a este contrato.</div>`}
        <div class="row wrap mt" style="gap:6px"><select id="f-tipo">${tiposRegla.map(([v, t]) => `<option value="${v}">${t}</option>`).join("")}</select><input id="f-valor" placeholder="entidad.gov.co, ana@empresa.com…" style="flex:1;min-width:140px"><button class="btn sm primary" id="f-regla">Agregar regla</button></div>
        <p class="small faint" style="margin-bottom:0">Valen para los correos que lleguen de ahora en adelante.</p></div>
    </div>`
  );
  const caja = $("cajon-cuerpo");
  $("f-correo").addEventListener("click", () => {
    cerrarCajon();
    ponerContrato(codigo); // marco.js: el filtro de arriba; Correo lo sigue
    ir("correo");
  });
  $("f-solo").addEventListener("click", () => {
    cerrarCajon();
    ponerContrato(codigo);
  });
  $("f-claude").addEventListener("click", seguirEnClaude);
  window.personasDelContrato?.($("f-personas"), codigo); // directorio.js (0.4.5): quién es quién y sus chats
  // 0.4.1 (n.º 700): la empresa se escribe aquí (la misma con otro modo de escribirla se reusa; vacía, el contrato queda sin).
  const guardarEmpresa = async () => {
    const nombre = $("f-empresa").value;
    try {
      await pedir("poner_empresa", { codigo, nombre });
      aviso(nombre.trim() ? "Listo: la empresa quedó en el contrato." : "Listo: el contrato quedó sin empresa.");
    } catch (e) {
      return fallo(e);
    }
    if (estado.vista === "contratos") verContratos();
    abrirFichaContrato(codigo);
  };
  $("f-empresa-guardar").addEventListener("click", guardarEmpresa);
  $("f-empresa").addEventListener("keydown", (ev) => ev.key === "Enter" && guardarEmpresa());
  caja.querySelectorAll("[data-correo]").forEach((el) => el.addEventListener("click", () => abrirCorreoAparte(correos[el.dataset.correo], () => estado.vista === "contratos" && verContratos())));
  caja.querySelectorAll("[data-chat]").forEach((el) =>
    el.addEventListener("click", () => {
      cerrarCajon();
      irAlChat(chats[el.dataset.chat].id); // app.js
    })
  );
  caja.querySelectorAll("[data-quitar-regla]").forEach((b) =>
    b.addEventListener("click", async () => {
      try {
        await pedir("quitar_regla_contrato", { id: b.dataset.quitarRegla });
      } catch (e) {
        return fallo(e);
      }
      abrirFichaContrato(codigo);
    })
  );
  $("f-regla").addEventListener("click", async () => {
    try {
      await pedir("agregar_regla_contrato", { tipo: $("f-tipo").value, valor: $("f-valor").value, contrato: codigo, prioridad: null });
      aviso("Regla agregada: vale para los correos que lleguen.");
    } catch (e) {
      return fallo(e);
    }
    abrirFichaContrato(codigo);
  });
}
