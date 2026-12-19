// Versión 0.4.3: el uso de tokens de Claude (pedido del usuario: «haz que BuildDesk también monitoree el uso de
// tokens»). El panel en Sistema › Costos y plazos y la línea «Claude» del pie del menú (como Correo, WhatsApp y
// Envío). Los números salen de Rust (`uso_claude`, `uso_claude_pie`); aquí solo se escriben.

// Números en español: 1.234.567, «3,2 M», «US$ 1.234,56».
const milesES = (n) => String(Math.round(Number(n) || 0)).replace(/\B(?=(\d{3})+(?!\d))/g, ".");
const decimalES = (n, d = 1) => {
  const [e, f] = (Number(n) || 0).toFixed(d).split(".");
  return `${milesES(e)}${f ? `,${f}` : ""}`;
};
function tokensCorto(n) {
  n = Number(n) || 0;
  if (n >= 100e6) return `${milesES(n / 1e6)} M`;
  if (n >= 1e6) return `${decimalES(n / 1e6)} M`;
  if (n >= 10e3) return `${milesES(n / 1e3)} mil`;
  return milesES(n);
}
const dolares = (x) => `US$ ${decimalES(x, x > 0 && x < 0.01 ? 4 : 2)}`;
// Lo que equivaldría en dólares (y si parte no tiene precio conocido).
function equivale(s) {
  if (!s.total) return "";
  if (s.sin_precio >= s.total) return "sin precio conocido";
  return `≈ ${dolares(s.usd)}${s.sin_precio ? " (y una parte sin precio conocido)" : ""}`;
}

// «claude-opus-5-5-20260101» → «Opus 5.5».
function nombreModelo(m) {
  const p = String(m).replace(/^claude-/, "").split("-");
  if (!p[0] || p[0].startsWith("<")) return String(m);
  return `${p[0][0].toUpperCase()}${p[0].slice(1)} ${p.slice(1).join(".")}`.trim();
}
const QUIEN = {
  orquestador: "Claude principal (orquestador)",
  etiqueta: "Claude de las etiquetas",
  agente: "Agentes del orquestador",
  vigilante: "Vigilante",
  lista: "Listas",
  reglas: "Reglas",
  resumen: "Resumen del día",
  clasificar: "«Que Claude proponga» (Por clasificar)",
  terminal: "Terminal",
};
const nombreQuien = (g) => (g.clave === "terminal" ? `Terminal · ${g.carpeta || "sin carpeta"}` : QUIEN[g.clave] || g.clave);

// Una fecha ISO como «lunes 21 de diciembre, 3:00 p. m.».
const cuandoLargo = (iso) => (iso ? new Date(iso).toLocaleString("es-CO", { weekday: "long", day: "numeric", month: "long", hour: "numeric", minute: "2-digit" }) : "");

// Un solo punto al final: «3:00 p. m.» ya termina en punto.
const cerrarFrase = (t) => (t.endsWith(".") ? t : `${t}.`);

// ---------------------------------------------------------------- la línea «Claude» del pie

async function pintarPieClaude() {
  if (!$("est-claude") || ventanaOculta()) return;
  let p;
  try {
    p = await pedir("uso_claude_pie");
  } catch {
    return;
  }
  let punto = "ok";
  let texto;
  let titulo;
  if (p.porcentaje != null) {
    const pc = p.porcentaje;
    punto = pc >= 90 ? "mal" : pc >= 75 ? "medio" : "ok";
    texto = `${decimalES(pc, pc % 1 ? 1 : 0)} % semana`;
    titulo = `${p.nombre}: lleva el ${decimalES(pc, 1)} % del límite semanal de su plan.${p.renueva ? `\nSe renueva: ${cuandoLargo(p.renueva)}` : ""}\nLo dijo Claude Code: ${cuandoLargo(p.visto)}`;
  } else {
    texto = `${tokensCorto(p.semana.total)} tokens`;
    titulo = `${p.nombre}: ${milesES(p.semana.total)} tokens esta semana (de lunes a hoy). Claude Code todavía no ha dicho el porcentaje del límite semanal.`;
  }
  if (p.sin_cupo) {
    punto = "mal";
    titulo = `${p.nombre}: Claude avisó que se llegó al límite de uso del plan. ${titulo}`;
  }
  linea("est-claude", punto, texto, `${titulo}\nToque para ver el uso de tokens.`); // app.js
}
$("est-claude")?.addEventListener("click", () => ir("sis-costos"));
setTimeout(pintarPieClaude, 3000);

// ---------------------------------------------------------------- el panel de Sistema › Costos y plazos

const usoVista = { cuenta: "", periodo: "semana", mes: "" };

// 0.4.4 historial: «2026-11» → «noviembre de 2026».
const mesLargo = (m) => {
  const [a, n] = String(m).split("-").map(Number);
  return a && n ? new Date(a, n - 1, 1).toLocaleDateString("es-CO", { month: "long", year: "numeric" }) : String(m);
};

// 0.4.4 historial (pedido del usuario: «me gustaria ver hacia atras lo que me he gastado»): todo lo guardado, mes por
// mes; al tocar un mes, sus días y quién gastó en él. Lo guardado no se borra aunque Claude Code borre sus archivos.
function barrasDeDias(dias) {
  const maximo = Math.max(1, ...dias.map((d) => d.total));
  return dias
    .map((d) => {
      const alto = d.total ? Math.max(2, Math.round((d.total / maximo) * 100)) : 0;
      return `<div class="uso-barra" title="${esc(diaLargo(d.fecha))}: ${milesES(d.total)} tokens${d.total ? ` (≈ ${dolares(d.usd)})` : ""}"><i style="height:${alto}%"></i></div>`;
    })
    .join("");
}
function filasUso(lista, nombre) {
  return lista.length
    ? lista.map((g) => `<tr><td>${esc(nombre(g))}</td><td class="num">${milesES(g.total)}</td><td class="num">${esc(equivale(g)) || "—"}</td></tr>`).join("")
    : `<tr><td colspan="3" class="faint">Nada en este periodo.</td></tr>`;
}
function pintarHistorialUso(u) {
  const caja = $("uso-historial");
  if (!caja) return;
  if (!u.meses.length) {
    caja.innerHTML = `<p class="small faint">Todavía no hay nada guardado.</p>`;
    return;
  }
  if (!u.meses.some((m) => m.mes === usoVista.mes)) usoVista.mes = "";
  const filas = u.meses
    .map((m) => `<tr class="uso-mes${m.mes === usoVista.mes ? " sel" : ""}" data-mes="${esc(m.mes)}" tabindex="0" title="Ver los días de ${esc(mesLargo(m.mes))}"><td>${esc(mesLargo(m.mes))}</td><td class="num">${milesES(m.total)}</td><td class="num">${esc(equivale(m)) || "—"}</td></tr>`)
    .join("");
  caja.innerHTML = `
    <div class="dtw"><table class="uso-tabla"><thead><tr><th>Mes</th><th class="num">Tokens</th><th class="num">Equivaldría a</th></tr></thead><tbody>${filas}</tbody></table></div>
    <div id="uso-mes"></div>`;
  caja.querySelectorAll(".uso-mes").forEach((tr) => {
    const abrir = () => {
      usoVista.mes = usoVista.mes === tr.dataset.mes ? "" : tr.dataset.mes;
      pintarHistorialUso(u);
    };
    tr.addEventListener("click", abrir);
    tr.addEventListener("keydown", (e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), abrir()));
  });
  if (usoVista.mes) pintarMesUso(usoVista.mes);
}
async function pintarMesUso(mes) {
  const caja = $("uso-mes");
  caja.innerHTML = `<p class="small faint mt">Contando ${esc(mesLargo(mes))}…</p>`;
  let m;
  try {
    m = await pedir("uso_claude_mes", { cuenta: usoVista.cuenta || null, mes });
  } catch (e) {
    caja.innerHTML = `<div class="error">${esc(e)}</div>`;
    return;
  }
  if (usoVista.mes !== mes || !$("uso-mes")) return; // escogió otro mes mientras contaba
  caja.innerHTML = `
    <h3 class="mt">${esc(mesLargo(mes))}, día por día</h3>
    <div class="uso-barras" role="img" aria-label="Tokens por día de ${esc(mesLargo(mes))}">${barrasDeDias(m.dias)}</div>
    <div class="uso-ejes small faint"><span>${esc(diaLargo(m.dias[0].fecha))}</span><span>${esc(diaLargo(m.dias[m.dias.length - 1].fecha))}</span></div>
    <h3 class="mt">Quién gastó en ${esc(mesLargo(mes))}</h3>
    <div class="dtw"><table class="uso-tabla"><thead><tr><th>Quién</th><th class="num">Tokens</th><th class="num">Equivaldría a</th></tr></thead><tbody>${filasUso(m.quien, nombreQuien)}</tbody></table></div>`;
}

async function verUsoClaude() {
  $("vista").innerHTML = `<div class="card uso"><h2>Uso de tokens de Claude</h2><p class="muted">Contando…</p></div>`;
  let u, pie;
  try {
    [u, pie] = await Promise.all([pedir("uso_claude", { cuenta: usoVista.cuenta || null }), pedir("uso_claude_pie").catch(() => null)]);
  } catch (e) {
    $("vista").innerHTML = `<div class="error">${esc(e)}</div>`;
    return;
  }
  if (estado.vista !== "sis-costos") return; // se fue a otra parte mientras contaba
  subtitulo("Uso de tokens de Claude");
  pintarPieClaude(); // lo recién leído también en el pie
  const opciones = [`<option value="">Todas las cuentas de Claude</option>`]
    .concat(u.cuentas.map((c) => `<option value="${esc(c.id)}" ${c.id === u.cuenta ? "selected" : ""}>${esc(c.nombre)}${c.id === u.actual ? " (la de ahora)" : ""}</option>`))
    .join("");
  const tarjeta = (titulo, p) => `<div class="uso-dato"><div class="small faint">${titulo}</div><b>${tokensCorto(p.suma.total)}</b><span class="small">tokens</span><div class="small">${esc(equivale(p.suma)) || "&nbsp;"}</div></div>`;
  const barras = barrasDeDias(u.dias);
  const limite = pie?.porcentaje != null && (!u.cuenta || u.cuenta === u.actual)
    ? `<p class="small">Límite semanal del plan (${esc(pie.nombre)}): <b>${decimalES(pie.porcentaje, 1)} % usado</b>${pie.renueva ? esc(cerrarFrase(`; se renueva el ${cuandoLargo(pie.renueva)}`)) : "."} ${esc(cerrarFrase(`Lo dijo Claude Code el ${cuandoLargo(pie.visto)}`))}</p>`
    : "";
  $("vista").innerHTML = `
    <div class="card uso">
      <div class="row"><h2 class="grow" style="margin:0">Uso de tokens de Claude</h2><select id="uso-cuenta" aria-label="Cuenta de Claude">${opciones}</select><button class="btn sm" id="uso-otra">Actualizar</button></div>
      ${u.falta ? `<p class="small">Todavía estoy leyendo el historial de Claude Code; en un momento salen los números completos.</p>` : ""}
      ${limite}
      <div class="uso-datos">${tarjeta("Hoy", u.hoy)}${tarjeta("Últimos 7 días", u.semana)}${tarjeta("Este mes", u.mes)}</div>
      <div class="small faint mt">Últimos 30 días</div>
      <div class="uso-barras" role="img" aria-label="Tokens por día, últimos 30 días">${barras}</div>
      <div class="uso-ejes small faint"><span>${esc(diaLargo(u.dias[0].fecha))}</span><span>hoy</span></div>
    </div>
    <div class="card uso mt">
      <div class="row"><h2 class="grow" style="margin:0">Quién gastó</h2><div id="uso-periodo"></div></div>
      <div id="uso-tablas"></div>
    </div>
    <div class="card uso mt">
      <h2 style="margin:0">Todo el historial</h2>
      <p class="small faint">Mes por mes, desde lo más viejo que tenía Claude Code. Toque un mes para ver sus días y quién gastó.</p>
      <div id="uso-historial"></div>
    </div>
    <div class="card uso mt">
      <p class="small">Cuenta todo lo de Claude Code en esta cuenta de Windows: lo que pide BuildDesk y lo que usted usa en la terminal. Solo guarda números (fecha, modelo y tokens), nunca lo que se habló, y no los borra: Claude Code borra sus archivos viejos, pero aquí lo gastado se sigue viendo. Claude Desktop (el chat) no se puede contar, y lo de la otra cuenta de Windows solo se ve cuando BuildDesk se abre allá.</p>
      <p class="small">«Equivaldría a» es lo que costaría con el precio público de cada modelo (precios del ${esc(diaLargo(u.precios_fecha, true))}). <b>Su suscripción no le cobra esa cantidad:</b> es solo para darse una idea del tamaño.</p>
    </div>`;
  $("uso-cuenta").addEventListener("change", (e) => {
    usoVista.cuenta = e.target.value;
    verUsoClaude();
  });
  $("uso-otra").addEventListener("click", verUsoClaude);
  const pintarTablas = () => {
    const p = u[usoVista.periodo];
    const filas = filasUso;
    $("uso-tablas").innerHTML = `
      <div class="dtw"><table class="uso-tabla"><thead><tr><th>Quién</th><th class="num">Tokens</th><th class="num">Equivaldría a</th></tr></thead><tbody>${filas(p.quien, nombreQuien)}</tbody></table></div>
      <h3 class="mt">Por modelo</h3>
      <div class="dtw"><table class="uso-tabla"><thead><tr><th>Modelo</th><th class="num">Tokens</th><th class="num">Equivaldría a</th></tr></thead><tbody>${filas(p.modelos, (g) => nombreModelo(g.clave))}</tbody></table></div>`;
  };
  pildoras($("uso-periodo"), [["hoy", "Hoy"], ["semana", "7 días"], ["mes", "Este mes"]], usoVista.periodo, (k) => {
    usoVista.periodo = k;
    pintarTablas();
  });
  pintarTablas();
  pintarHistorialUso(u);
  // Lo que falta por leer sale en la próxima vuelta (una sola, y solo si se sigue mirando).
  if (u.falta) setTimeout(() => estado.vista === "sis-costos" && !ventanaOculta() && verUsoClaude(), 8000);
}
