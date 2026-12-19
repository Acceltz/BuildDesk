//! Versión 3.6: los archivos de la pantalla (`ui/*.js`) se cargan uno tras otro en la misma página, así que un nombre
//! de primer nivel (`const`, `let`, `class` o `function`) no puede repetirse entre dos archivos: el navegador da
//! «Identifier … has already been declared» y no carga el segundo archivo entero. Pasó en la 3.5 con `enLista`
//! (app.js y listas.js): la sección Listas quedaba sin funcionar.

use std::collections::HashMap;
use std::path::Path;

/// El nombre declarado al principio de una línea sin sangría, si lo hay.
fn declarado(linea: &str) -> Option<&str> {
    let resto = ["const ", "let ", "class ", "function ", "async function "]
        .iter()
        .find_map(|p| linea.strip_prefix(p))?;
    let fin = resto
        .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
        .unwrap_or(resto.len());
    (fin > 0).then(|| &resto[..fin])
}

#[test]
fn ningun_nombre_de_primer_nivel_se_repite_entre_archivos() {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
    let mut vistos: HashMap<String, String> = HashMap::new();
    let mut repetidos = Vec::new();
    for e in std::fs::read_dir(&ui).unwrap() {
        let ruta = e.unwrap().path();
        if ruta.extension().is_none_or(|x| x != "js") {
            continue;
        }
        let archivo = ruta.file_name().unwrap().to_string_lossy().into_owned();
        let texto = std::fs::read_to_string(&ruta).unwrap();
        for linea in texto.lines() {
            if let Some(nombre) = declarado(linea)
                && let Some(otro) = vistos.insert(nombre.to_string(), archivo.clone())
                && otro != archivo
            {
                repetidos.push(format!("{nombre}: {otro} y {archivo}"));
            }
        }
    }
    assert!(
        repetidos.is_empty(),
        "nombres repetidos entre archivos de la pantalla:\n{}",
        repetidos.join("\n")
    );
}

/// Versión 3.6 (n.º 428): el aviso de «Borrar de todos modos» dice lo que pasa en cada caso: con el más reciente
/// sano, que habría que recuperar uno más viejo; «BuildDesk hace otro enseguida», solo si es el de hoy.
#[test]
fn el_aviso_del_respaldo_dice_lo_que_pasa_en_cada_caso() {
    let js = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("ui")
            .join("respaldos.js"),
    )
    .unwrap();
    let inicio = js
        .find("function avisoRespaldo(")
        .expect("falta avisoRespaldo");
    let funcion = &js[inicio..inicio + js[inicio..].find("\n}\n").unwrap()];
    assert!(funcion.contains("\"ultimo_completo\""));
    assert!(funcion.contains("no habrá de dónde recuperarla"));
    assert!(funcion.contains("recuperar uno más viejo y se perderían los días"));
    assert!(funcion.contains(
        "nombre === hoy ? \" Como es el de hoy, BuildDesk hace otro enseguida.\" : \"\""
    ));
    assert!(
        !js.contains("(Si es el de hoy"),
        "el aviso de antes lo decía siempre"
    );
}

/// Versión 3.9: las tarjetas de las acciones del orquestador y «Hecho por Claude» llevan nombres de chats y asuntos
/// que escribió otra persona: todo va por `esc()`, nunca suelto en el HTML.
#[test]
fn las_acciones_escapan_todo_lo_que_muestran() {
    let js = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("ui")
            .join("acciones.js"),
    )
    .unwrap();
    for campo in ["descripcion", "aviso", "resultado", "id"] {
        assert!(
            !js.contains(&format!("${{a.{campo}}}")),
            "a.{campo} sin esc() en acciones.js"
        );
        assert!(
            js.contains(&format!("esc(a.{campo})")),
            "falta esc(a.{campo})"
        );
    }
}

fn ui(archivo: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("ui")
            .join(archivo),
    )
    .unwrap()
}

/// Todos los textos entre comillas que siguen a `antes` en `texto` (p. ej. `ir("` da cada vista de `ir("…")`), sin
/// contar donde `antes` es el final de otra palabra (`pedir("` no es `ir("`).
fn citados<'a>(texto: &'a str, antes: &str) -> Vec<&'a str> {
    texto
        .match_indices(antes)
        .filter(|(i, _)| {
            !texto[..*i]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.')
        })
        .filter_map(|(i, _)| {
            let resto = &texto[i + antes.len()..];
            let fin = resto.find('"')?;
            Some(&resto[..fin])
        })
        .collect()
}

/// Versión 0.4.0: el marco (marco.js) se carga antes de app.js, que llama a `construirMarco()` donde antes armaba el
/// menú, y el menú tiene sus secciones en el orden pedido.
#[test]
fn el_marco_va_antes_de_app_js_con_las_secciones_en_orden() {
    let html = ui("index.html");
    let marco = html
        .find("src=\"marco.js\"")
        .expect("index.html no carga marco.js");
    let app = html
        .find("src=\"app.js\"")
        .expect("index.html no carga app.js");
    assert!(marco < app, "marco.js debe ir antes de app.js");
    assert!(ui("app.js").contains("\nconstruirMarco();"));
    let js = ui("marco.js");
    let secciones = &js[js.find("const SECCIONES = [").unwrap()..];
    let secciones = &secciones[..secciones.find("\n];").unwrap()];
    let orden = [
        "hoy",
        "correo",
        "whatsapp",
        "contratos",
        "claude",
        "obra",
        "financiero",
        "juridico",
        "comunidad",
        "licitaciones",
        "talento",
        "administracion",
        "sistema",
    ];
    assert_eq!(citados(secciones, "{ id: \""), orden);
    // Las pestañas de las secciones que ya funcionan, con las vistas de antes dentro.
    for (vista, seccion) in [
        ("preguntas", "hoy"),
        ("listas", "whatsapp"),
        ("directorio", "contratos"), // 0.4.5: WhatsApp › Personas pasó a Contratos › Directorio
        ("propuestas", "claude"),
    ] {
        let linea = secciones
            .lines()
            .find(|l| l.contains(&format!("{{ id: \"{seccion}\"")))
            .unwrap();
        assert!(
            linea.contains(&format!("[\"{vista}\", ")),
            "«{vista}» debe ser una pestaña de «{seccion}»"
        );
    }
    assert!(js.contains("En construcción: esta sección llega en una versión próxima"));
}

/// Versión 0.4.0: cada `ir("…")` y `data-ir="…"` de la pantalla (los avisos, los menús, Hoy…) lleva a una vista que
/// existe, a una sección del menú o a un nombre de antes (ALIAS_VISTA): ninguno cae en una vista que no está.
#[test]
fn todo_ir_lleva_a_una_vista_que_existe() {
    let marco = ui("marco.js");
    let app = ui("app.js");
    let mut validas: Vec<String> = Vec::new();
    let vistas = app
        .lines()
        .find(|l| l.starts_with("const vistas = {"))
        .expect("falta const vistas en app.js");
    for parte in vistas["const vistas = {".len()..].split(", ") {
        if let Some((nombre, _)) = parte.trim().split_once(':') {
            validas.push(nombre.trim().to_string());
        }
    }
    let mut todo = String::new();
    for e in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("ui")).unwrap() {
        let ruta = e.unwrap().path();
        if ruta.extension().is_some_and(|x| x == "js") {
            todo.push_str(&std::fs::read_to_string(&ruta).unwrap());
        }
    }
    for linea in todo.lines().filter(|l| l.starts_with("vistas.")) {
        validas.push(
            linea["vistas.".len()..]
                .split(' ')
                .next()
                .unwrap()
                .to_string(),
        );
    }
    let secciones = &marco[marco.find("const SECCIONES = [").unwrap()..];
    let secciones = &secciones[..secciones.find("\n];").unwrap()];
    validas.extend(citados(secciones, "{ id: \"").into_iter().map(String::from));
    validas.extend(citados(secciones, "[\"").into_iter().map(String::from));
    // Los nombres que sistema.js agrega a ALIAS_VISTA («configuracion», «sistema», «config»): van a una pestaña de
    // Sistema.
    let sistema = ui("sistema.js");
    let alias_sistema = sistema
        .lines()
        .find(|l| l.contains("Object.defineProperty(ALIAS_VISTA"))
        .expect("sistema.js no pone sus alias");
    let alias_sistema = &alias_sistema[..alias_sistema.find("])").unwrap()];
    validas.extend(citados(alias_sistema, "\"").into_iter().map(String::from));
    assert!(validas.iter().any(|v| v == "configuracion"));
    // 0.4.3: las pestañas de Sistema (`PESTANAS_SISTEMA`, que sistema.js agrega con `agregarPestana`) también son vistas:
    // la línea «Claude» del pie lleva a «sis-costos».
    let pestanas = &sistema[sistema.find("const PESTANAS_SISTEMA = [").unwrap()..];
    let pestanas = &pestanas[..pestanas.find("\n];").unwrap()];
    for l in pestanas.lines() {
        if let Some(r) = l.trim().strip_prefix("[\"") {
            validas.push(r[..r.find('"').unwrap()].to_string());
        }
    }
    assert!(validas.iter().any(|v| v == "sis-costos"));
    let alias = marco
        .lines()
        .find(|l| l.starts_with("const ALIAS_VISTA = {"))
        .unwrap();
    for parte in alias["const ALIAS_VISTA = {".len()..]
        .trim_end_matches(" };")
        .split(", ")
    {
        let (nombre, destino) = parte.split_once(": ").unwrap();
        let destino = destino.trim_matches('"');
        assert!(
            validas.iter().any(|v| v == destino),
            "el alias {nombre} lleva a «{destino}», que no existe"
        );
        validas.push(nombre.trim_matches('"').to_string());
    }
    let mut malos: Vec<&str> = citados(&todo, "ir(\"")
        .into_iter()
        .chain(citados(&todo, "data-ir=\""))
        .filter(|v| !v.contains('$') && !validas.iter().any(|x| x == v))
        .collect();
    malos.dedup();
    assert!(malos.is_empty(), "ir() a vistas que no existen: {malos:?}");
    // Las pestañas que existen son vistas de verdad (salvo las «En construcción», que pinta marco.js).
    for linea in secciones.lines().filter(|l| l.contains("pestanas: [")) {
        for v in citados(linea, "[\"") {
            assert!(
                validas.iter().any(|x| x == v),
                "la pestaña «{v}» no es una vista"
            );
        }
    }
}

/// 0.4.1 (n.º 710, pedido del usuario): sin el Claude de la esquina; lo que mostraba sigue a la vista (Hoy › Por
/// revisar, las tarjetas en «Continuar en Claude», «¿Salió?» en la línea «Envío»). Las secciones «En construcción» van
/// en un grupo plegable al final del menú.
#[test]
fn sin_la_esquina_y_lo_suyo_sigue_a_la_vista() {
    let todo: String = [
        "marco.js",
        "app.js",
        "acciones.js",
        "hoy.js",
        "app.css",
        "index.html",
    ]
    .iter()
    .map(|a| ui(a))
    .collect();
    for viejo in ["esquina", "Esquina", "esq-", "hoyDatos"] {
        assert!(!todo.contains(viejo), "queda «{viejo}»");
    }
    let app = ui("app.js");
    assert!(app.contains("ponerTexto($(\"b-tarjetas\"), i.tarjetas"));
    assert!(app.contains("${i.dudosos} ¿Salió?"));
    assert!(ui("index.html").contains("id=\"b-tarjetas\""));
    // 0.4.5: con data-solo-completa (en la edición -a no se ve).
    assert!(
        ui("marco.js")
            .contains("<details class=\"nav-pronto\" id=\"nav-pronto\" data-solo-completa>")
    );
}

/// Versión 0.4.0: Hoy (hoy.js) y Contratos (contratos.js) van entre marco.js y app.js (solo declaran: app.js pone
/// sus vistas), con sus pestañas nuevas, y lo que escribió otra persona (asuntos, nombres, mensajes) va con esc().
#[test]
fn hoy_y_contratos_van_antes_de_app_js_y_escapan() {
    let html = ui("index.html");
    let pos = |a: &str| {
        html.find(&format!("src=\"{a}\""))
            .unwrap_or_else(|| panic!("index.html no carga {a}"))
    };
    for archivo in ["hoy.js", "contratos.js"] {
        assert!(pos("marco.js") < pos(archivo) && pos(archivo) < pos("app.js"));
    }
    assert!(html.contains("href=\"hoy.css\""));
    let app = ui("app.js");
    for f in [
        "async function verHoy(",
        "async function verContratos(",
        "async function yaEsta(",
        "async function hechoRapido(",
    ] {
        assert!(!app.contains(f), "{f} ya no va en app.js");
    }
    let hoy = ui("hoy.js");
    for p in [
        "[\"avisos-obra\", \"Avisos a obra\"]",
        "[\"gerencia\", \"Gerencia\"]",
    ] {
        assert!(hoy.contains(p), "falta la pestaña {p}");
    }
    for e in [
        "${esc(r.que)}",
        "${esc(r.sub)}",
        "esc(r.resp)",
        "esc(r.contrato)",
    ] {
        assert!(hoy.contains(e), "la tabla de Hoy debe escapar: {e}");
    }
    for crudo in ["${r.que}", "${r.sub}", "${r.resp}", "${r.contrato}"] {
        assert!(!hoy.contains(crudo), "texto sin escapar en Hoy: {crudo}");
    }
    let contratos = ui("contratos.js");
    for e in [
        "${esc(c.nombre)}",
        "${esc(x.asunto || \"(sin asunto)\")}",
        "${esc(r.valor)}",
    ] {
        assert!(contratos.contains(e), "la ficha debe escapar: {e}");
    }
    for p in [
        "Consultas",
        "Materiales",
        "Cambios y NP",
        "Comités",
        "Entregables a la entidad",
    ] {
        assert!(
            contratos.contains(&format!("\"{p}\"]")),
            "falta la pestaña {p}"
        );
    }
}

/// Versión 0.4.0: Correo y Sistema van en sus archivos (correo.js, sistema.js) después de app.js. Sistema está en
/// pestañas: cada parte de la Configuración de antes está en una sola pestaña y tiene quién la pinte, todo
/// `estado.conf = "…"`, `irSistema("…")` y `data-ir-conf="…"` nombra una parte que existe, y nadie mira ya `estado.vista ===
/// "configuracion"` (Sistema son varias vistas: se pregunta con `enSistema()`).
#[test]
fn sistema_en_pestanas_sin_perder_ninguna_parte() {
    let html = ui("index.html");
    let pos = |a: &str| {
        html.find(a)
            .unwrap_or_else(|| panic!("index.html no carga {a}"))
    };
    for archivo in ["src=\"correo.js\"", "src=\"sistema.js\""] {
        assert!(
            pos("src=\"app.js\"") < pos(archivo),
            "{archivo} va después de app.js"
        );
    }
    assert!(pos("href=\"app.css\"") < pos("href=\"correo.css\""));
    let sis = ui("sistema.js");
    let tramo = |desde: &str| {
        let t = &sis[sis.find(desde).unwrap()..];
        let fin = [t.find("\n};"), t.find("\n];")]
            .into_iter()
            .flatten()
            .min()
            .unwrap();
        t[..fin].to_string()
    };
    let partes = tramo("const secciones = [");
    let partes: Vec<&str> = partes
        .lines()
        .filter_map(|l| l.trim().strip_prefix("[\""))
        .map(|l| &l[..l.find('"').unwrap()])
        .collect();
    assert_eq!(
        partes.len(),
        13,
        "las 12 partes de la Configuración de antes y Conexiones (0.4.5)"
    );
    let pestanas = tramo("const PESTANAS_SISTEMA = [");
    let pintan = tramo("const partesSistema = {");
    for p in &partes {
        let veces = pestanas.matches(&format!("[\"{p}\", ")).count();
        assert_eq!(
            veces, 1,
            "la parte «{p}» debe estar en una sola pestaña de Sistema"
        );
        assert!(
            pintan.contains(&format!("  {p}: ")),
            "nadie pinta la parte «{p}»"
        );
    }
    for v in ["sis-auditoria", "sis-usuarios", "sis-costos"] {
        assert!(
            pestanas.contains(&format!("[\"{v}\", ")),
            "falta la pestaña {v}"
        );
    }
    assert!(sis.contains("for (const nombre of [\"configuracion\", \"sistema\", \"config\"]) Object.defineProperty(ALIAS_VISTA"));
    assert!(
        ui("correo.js").contains(
            "agregarPestana(\"correo\", \"radicados\", \"Radicados\", verEnConstruccion)"
        )
    );
    for e in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("ui")).unwrap() {
        let ruta = e.unwrap().path();
        if ruta.extension().is_none_or(|x| x != "js") {
            continue;
        }
        let js = std::fs::read_to_string(&ruta).unwrap();
        let nombre = ruta.file_name().unwrap().to_string_lossy().to_string();
        for p in citados(&js, "estado.conf = \"")
            .into_iter()
            .chain(citados(&js, "irSistema(\""))
            .chain(citados(&js, "data-ir-conf=\""))
        {
            assert!(
                partes.contains(&p),
                "{nombre}: «{p}» no es una parte de Sistema"
            );
        }
        assert!(
            nombre == "sistema.js" || !js.contains("estado.vista === \"configuracion\""),
            "{nombre} mira estado.vista === \"configuracion\": use enSistema()"
        );
    }
}

/// El cuerpo de la función `nombre` de un archivo de la pantalla (hasta su `}` sin sangría).
fn cuerpo<'a>(js: &'a str, nombre: &str) -> &'a str {
    let i = js.find(nombre).unwrap_or_else(|| panic!("falta {nombre}"));
    &js[i..i + js[i..].find("\n}\n").unwrap()]
}

/// 0.4.0, la revisión antes de cerrar (n.º 654-662): lo que se arregló no vuelve a dañarse.
#[test]
fn lo_arreglado_en_la_revision_de_la_040_sigue_arreglado() {
    let app = ui("app.js");
    let marco = ui("marco.js");
    // N.º 654: las flechas, J/K y Enter llegan a las filas de la tabla de Hoy, y la escogida se ve.
    assert!(app.contains("#h-tabla tr[data-n]"));
    assert!(ui("hoy.css").contains(".hoy-tabla tr.sel td"));
    assert!(ui("hoy.js").contains("data-clave=\"${esc(r.clave)}\""));
    // N.º 655: el chat pedido (de un aviso, Buscar, Hoy…) sale aunque sea de otro contrato que el escogido.
    assert!(app.contains("(deContrato(c) || c.id === w.sel)"));
    // 0.4.1 (n.º 674 y 707): Chats tiene su propio filtro de contrato (no el de arriba), que solo deja fuera chats de
    // trabajo de otro contrato (personales y sin decidir salen siempre).
    assert!(ui("marco.js").contains("new Set([\"hoy\", \"correo\", \"contratos\"])"));
    // N.º 706: un solo botón de Claude por pestaña: en un chat, el de su cabecera.
    assert!(!ui("menu.js").contains("Preguntarle a Claude por este chat"));
    assert!(!ui("barra.js").contains("id=\"bc-ir\""));
    assert!(app.contains(
        "const deContrato = (c) => !estado.whatsapp.contrato || c.marca !== \"trabajo\" || c.contrato === estado.whatsapp.contrato;"
    ));
    // N.º 656: «Sistema › …», nunca «Sistema → …» (lo de Windows sí lleva flecha: Configuración → Sistema → …).
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut pendientes = vec![
        raiz.join("ui"),
        raiz.join("src"),
        raiz.join("../tablero/src"),
    ];
    let mut flechas = Vec::new();
    while let Some(dir) = pendientes.pop() {
        for e in std::fs::read_dir(&dir).unwrap() {
            let ruta = e.unwrap().path();
            if ruta.is_dir() {
                pendientes.push(ruta);
            } else if ruta
                .extension()
                .is_some_and(|x| x == "js" || x == "rs" || x == "html")
            {
                let texto = std::fs::read_to_string(&ruta).unwrap();
                for l in texto
                    .lines()
                    .filter(|l| l.contains("Sistema →") && !l.contains("Windows"))
                {
                    flechas.push(format!("{}: {}", ruta.display(), l.trim()));
                }
            }
        }
    }
    assert!(flechas.is_empty(), "dice «Sistema →»: {flechas:#?}");
    // N.º 658: un solo texto para lo que falta de un plazo (Hoy, Correo y la ficha) y una sola pastilla del lado.
    for (archivo, viejo) in [
        ("hoy.js", "function restanHabiles"),
        ("correo.js", "function plazoHabiles"),
        ("contratos.js", "const pastillaLado"),
    ] {
        assert!(
            !ui(archivo).contains(viejo),
            "{archivo} todavía tiene {viejo}"
        );
    }
    for archivo in ["hoy.js", "correo.js", "contratos.js"] {
        assert!(
            ui(archivo).contains("restanPlazo("),
            "{archivo} no usa restanPlazo"
        );
    }
    // N.º 659 y 660: en la paleta, Buscar va primero salvo con el comienzo de un nombre que funciona; lo que está en
    // construcción (también una pestaña suelta) va marcado y después de Buscar.
    assert!(cuerpo(&marco, "function destinos(").contains("vistas[v] === verEnConstruccion"));
    let paleta = cuerpo(&marco, "function pintarPaleta(");
    assert!(paleta.contains("vaPrimero") && paleta.contains("grupo: \"En construcción\""));
}

/// 0.4.2 (márgenes, pedido del usuario: «revisa que nada se salga de los márgenes de la pantalla al cambiar de tamaño
/// la ventana o la resolución»): lo que se arregló, medido con un programa en 15 tamaños y escalas, no vuelve.
#[test]
fn nada_se_sale_de_la_pantalla() {
    let css = ui("app.css");
    // Una tarjeta de la vista ya no se encoge al alto de la ventana dejando lo de abajo cortado (Registro, Contratos).
    assert!(css.contains(".vista>:not(.mail){flex-shrink:0}"));
    // Las palabras largas (direcciones, enlaces, nombres sin espacios) se parten en vez de salirse.
    assert!(css.contains("body{overflow-wrap:break-word}"));
    // Con «En construcción» abierto en una ventana baja, su título queda a la vista y el pie con Sistema no se mueve.
    assert!(css.contains(".nav-pronto>summary{position:sticky;top:0"));
    // Las vistas del correo bajan a otra línea en vez de desplazarse de lado.
    assert!(ui("correo.css").contains(".split-tabs{display:flex;flex:none;flex-wrap:wrap"));
    // Un texto cortado con «…» muestra el completo al pasar el ratón, en toda la pantalla.
    let marco = ui("marco.js");
    assert!(
        marco.contains("document.addEventListener(\"mouseover\"")
            && marco.contains("el.title = el.innerText")
    );
}

/// 0.4.2: el ayudante de Sistema (ayudante.js, pedido del usuario). Tiene de 3 a 5 consejos para cada parte y cada
/// pestaña sin partes de Sistema; nunca pide nada a Rust ni a Claude (lo de «Ahora:» sale de lo que la pantalla ya
/// tiene) y escribe los textos con textContent. Lo que se mueve sin fin solo se mueve con `.vivo.flota` (los 20 s
/// después de algo; 0.4.2, pedido del usuario), todo con transform u opacity (nada que recoloque la página, n.º 711),
/// y «Reducir movimiento» lo apaga. El ayudante, «datos nuevos», el Vigilante y Listas miran `ventanaOculta()`
/// (marco.js), que también cuenta la ventana minimizada (WebView2 no pone `document.hidden`; corrige la n.º 711).
#[test]
fn el_ayudante_de_sistema_tiene_consejos_y_no_gasta() {
    let html = ui("index.html");
    assert!(html.contains("<link rel=\"stylesheet\" href=\"ayudante.css\">"));
    assert!(html.contains("<script src=\"ayudante.js\"></script>"));
    assert!(ui("marco.js").contains("window.ayudanteSigue?.();"));
    assert!(ui("sistema.js").contains("window.ayudanteSigue?.();"));

    let sis = ui("sistema.js");
    let tramo = |t: &str, desde: &str| {
        let t = &t[t.find(desde).unwrap()..];
        t[..t.find("\n];").unwrap()].to_string()
    };
    let mut claves: Vec<String> = tramo(&sis, "const secciones = [")
        .lines()
        .filter_map(|l| l.trim().strip_prefix("[\""))
        .map(|l| l[..l.find('"').unwrap()].to_string())
        .collect();
    for l in tramo(&sis, "const PESTANAS_SISTEMA = [").lines() {
        if let Some(r) = l.trim().strip_prefix("[\"")
            && !r.contains("[[")
        {
            claves.push(r[..r.find('"').unwrap()].to_string());
        }
    }
    assert!(claves.len() >= 16, "13 partes y las pestañas sin partes");

    let js = ui("ayudante.js");
    let consejos = &js[js.find("const CONSEJOS = {").unwrap()..];
    let consejos = &consejos[..consejos.find("\n  };").unwrap()];
    for c in &claves {
        let inicio = consejos
            .find(&format!("\n    {c}: [\n"))
            .or_else(|| consejos.find(&format!("\n    \"{c}\": [\n")))
            .unwrap_or_else(|| panic!("el ayudante no tiene consejos para «{c}»"));
        let bloque = &consejos[inicio..];
        let bloque = &bloque[..bloque.find("\n    ],").unwrap()];
        let n = bloque.lines().filter(|l| l.starts_with("      \"")).count();
        assert!((3..=5).contains(&n), "«{c}» tiene {n} consejos");
    }
    assert!(!js.contains("pedir("), "el ayudante no pide nada nuevo");
    assert!(!js.to_lowercase().contains("continúe con el trabajo"));
    assert!(js.contains(".ay-consejo\").textContent = "));
    assert!(js.contains("p.lastElementChild.textContent = ahora"));

    let css = ui("ayudante.css");
    for l in css.lines().filter(|l| l.contains("infinite")) {
        assert!(
            l.starts_with("#ayudante.vivo.flota "),
            "se anima sin fin fuera de .vivo: {l}"
        );
    }
    for k in css.lines().filter(|l| l.starts_with("@keyframes")) {
        for parte in k.split(['{', ';']).filter_map(|p| p.split_once(':')) {
            assert!(
                ["transform", "opacity", "animation-timing-function"].contains(&parte.0.trim()),
                "una animación mueve algo que no es transform ni opacity: {k}"
            );
        }
    }
    assert!(css.contains(
        "@media (prefers-reduced-motion: reduce){#ayudante,#ayudante *{animation:none!important}}"
    ));
    assert!(js.contains("const FLOTAR_MS = 20000;"));

    let marco = ui("marco.js");
    assert!(marco.contains("const ventanaOculta = () => document.hidden || ventanaMinimizada;"));
    assert!(marco.contains("\n  vigilarVentana();\n"));
    for archivo in ["app.js", "vigilante.js", "listas.js", "ayudante.js"] {
        let t = ui(archivo);
        assert!(
            t.contains("ventanaOculta()"),
            "{archivo} no mira ventanaOculta()"
        );
        assert!(
            !t.contains("visibilityState") && !t.contains("document.hidden"),
            "{archivo} mira la visibilidad por su lado (al minimizar sigue «visible»)"
        );
    }
    assert!(ui("app.js").contains("document.addEventListener(\"ventana-cambio\", alLlegar);"));
}

/// 0.4.4 hoy: los anchos se ajustan con un solo archivo (anchos.js) que va por clase, no por vista: los paneles
/// `.mail`, la barra de Claude, el cajón y toda tabla de la vista y del cajón; el menú de la izquierda nunca. Lo guardado
/// se lee con cuidado (si se daña, de fábrica) y hay topes. Los menús desplegables se cierran con una sola regla
/// (marco.js): un clic afuera o Esc; «Crear» y «Filtros» de Correo la usan.
#[test]
fn anchos_ajustables_y_menus_que_se_cierran_con_una_sola_regla() {
    let html = ui("index.html");
    assert!(html.contains("<script src=\"anchos.js\"></script>"));
    let js = ui("anchos.js");
    for parte in [
        "document.querySelectorAll(\".mail\").forEach(anchoPanel)",
        "#vista table, #cajon table",
        "anchoBarra();",
        "anchoCajon();",
        "} catch {\n    return { paneles: {}, tablas: {} }; // dañado: de fábrica",
        "alReiniciar",
        "minResto",
    ] {
        assert!(js.contains(parte), "falta «{parte}» en anchos.js");
    }
    assert!(
        !js.contains("$(\"nav\").append") && !js.contains("anchoAsa($(\"nav\")"),
        "el menú de la izquierda no se ajusta"
    );
    // Nada de arreglos por vista: no pregunta en qué vista está para decidir qué hacer.
    assert!(!js.contains("estado.vista ==="));

    let marco = ui("marco.js");
    assert!(marco.contains("function cerrarDesplegables(tocado)"));
    assert!(marco.contains(
        "document.addEventListener(\"pointerdown\", (e) => cerrarDesplegables(e.target), true);"
    ));
    assert!(html.contains("id=\"crear-boton\" aria-haspopup=\"menu\" aria-controls=\"crear-menu\" aria-expanded=\"false\" data-desplegable"));
    assert!(ui("correo.js").contains("aria-controls=\"c-filtros\" data-desplegable"));

    // Descartar en Hoy, con Deshacer y lo descartado a la vista; el nivel de un remitente en Correo y en Sistema.
    let hoy = ui("hoy.js");
    for parte in [
        "pedir(\"hoy_descartar\"",
        "pedir(\"hoy_deshacer_descarte\"",
        "function avisoConDeshacer",
        "Devolver a Hoy",
    ] {
        assert!(hoy.contains(parte), "falta «{parte}» en hoy.js");
    }
    let correo = ui("correo.js");
    for parte in [
        "pedir(\"nivel_remitente\"",
        "pedir(\"deshacer_nivel\"",
        "function confNivelesRemitente",
    ] {
        assert!(correo.contains(parte), "falta «{parte}» en correo.js");
    }
    assert!(ui("menu.js").contains("sub: () => itemsNivelRemitente(x)"));
    assert!(ui("sistema.js").contains("await confNivelesRemitente();"));
}

/// 0.4.4 historial: lo que pasó al Historial se ve plegado en los tres sitios donde se habla con Claude (la sección,
/// el panel de cada chat y la barra lateral), con «Cerrar tema» en vez de «Archivar y empezar otra»; el ayudante de
/// Sistema no cambia de consejo al cambiar de pestaña y se vuelve a ubicar cuando algo aparece encima de la vista.
#[test]
fn el_historial_se_ve_plegado_y_el_ayudante_queda_quieto() {
    let html = ui("index.html");
    let pos = |a: &str| {
        html.find(&format!("src=\"{a}\""))
            .unwrap_or_else(|| panic!("index.html no carga {a}"))
    };
    assert!(pos("claude_historial.js") < pos("app.js"));
    assert!(html.contains("<link rel=\"stylesheet\" href=\"claude_historial.css\">"));
    for archivo in ["claude.js", "app.js", "barra.js"] {
        let t = ui(archivo);
        assert!(
            t.contains("plegarHistorial("),
            "{archivo} no pliega el Historial"
        );
        assert!(!t.contains(">Archivar y empezar otra<"), "{archivo}");
    }
    assert!(ui("claude.js").contains(">Cerrar tema</button>"));
    assert!(ui("app.js").contains(">Cerrar tema</button>"));
    let h = ui("claude_historial.js");
    assert!(h.contains("${esc(tituloHistorial("));

    let js = ui("ayudante.js");
    let sigue = &js[js.find("window.ayudanteSigue = () => {").unwrap()..];
    let sigue = &sigue[..sigue.find("\n  };").unwrap()];
    assert!(
        sigue.contains("if (!deConsejo) saludar();"),
        "solo saluda (y escoge consejo) la primera vez"
    );
    assert!(js.contains("new ResizeObserver("));
}

/// 0.4.5: en la edición «-a» (la del cliente) lo que no está construido queda oculto, nunca borrado, con UNA regla
/// general en marco.js (`vistaVisible`): ninguna vista «en construcción» (las siete secciones y toda pestaña que pinta
/// `verEnConstruccion`, también las que se agreguen después) sale en el menú, las pestañas, las píldoras de Hoy ni la
/// paleta, e `ir()` a una de ellas lleva a Hoy. Lo suelto que dice «en construcción» lleva `data-solo-completa`.
#[test]
fn la_edicion_a_no_muestra_nada_en_construccion() {
    let marco = ui("marco.js");
    let regla = cuerpo(&marco, "function vistaVisible(");
    assert!(regla.contains("if (!edicionA()) return true;"));
    assert!(regla.contains("fn !== verEnConstruccion") && regla.contains("construccion"));
    assert!(
        cuerpo(&marco, "async function ir(").contains("if (!vistaVisible(vista)) vista = \"hoy\";")
    );
    assert!(
        cuerpo(&marco, "function pintarPestanas(").contains("filter(([v]) => vistaVisible(v))")
    );
    assert!(cuerpo(&marco, "function destinos(").contains("vistaVisible(d.vista)"));
    assert!(marco.contains("<details class=\"nav-pronto\" id=\"nav-pronto\" data-solo-completa>"));
    assert!(ui("hoy.js").contains("HOY_PILDORAS.filter(([v]) => vistaVisible(v))"));
    assert!(
        ui("app.css")
            .contains("html[data-edicion=\"a\"] [data-solo-completa]{display:none!important}")
    );
    // Nadie pinta «en construcción» por su lado: solo como vista (que la regla esconde) o con data-solo-completa.
    let mut malos = Vec::new();
    for e in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("ui")).unwrap() {
        let ruta = e.unwrap().path();
        if ruta.extension().is_none_or(|x| x != "js") {
            continue;
        }
        let archivo = ruta.file_name().unwrap().to_string_lossy().into_owned();
        let mut texto = std::fs::read_to_string(&ruta).unwrap();
        if archivo == "marco.js" {
            let propia = cuerpo(&texto, "function verEnConstruccion(").to_string();
            texto = texto.replace(&propia, "");
        }
        for l in texto.lines() {
            let llama =
                l.contains("verEnConstruccion(") && !l.contains("function verEnConstruccion(");
            let tarjeta = l.contains("class=\"")
                && l.contains(" construccion")
                && !l.contains("data-solo-completa");
            if llama || tarjeta {
                malos.push(format!("{archivo}: {}", l.trim()));
            }
        }
    }
    assert!(
        malos.is_empty(),
        "«en construcción» a la vista en la -a: {malos:#?}"
    );
}

/// 0.4.5: el tema (Claro, Oscuro o Como Windows) se pone antes de pintar en las dos páginas, con una sola paleta oscura
/// (sin `prefers-color-scheme` repetido en el CSS), y se cambia con el botón de arriba o en Sistema › General.
#[test]
fn el_tema_se_pone_antes_de_pintar_con_una_sola_paleta() {
    for pagina in ["index.html", "clave.html"] {
        let html = ui(pagina);
        let tema = html
            .find("<script src=\"tema.js\"></script>")
            .unwrap_or_else(|| panic!("{pagina} no carga tema.js"));
        assert!(
            tema < html.find("</head>").unwrap(),
            "{pagina}: tema.js va en el <head>"
        );
        assert!(
            tema < html.find("rel=\"stylesheet\"").unwrap(),
            "{pagina}: tema.js antes de los estilos"
        );
    }
    assert!(ui("index.html").contains("id=\"tema-boton\""));
    let css = ui("app.css");
    assert_eq!(
        css.matches("html[data-tema=\"oscuro\"]{").count(),
        1,
        "una sola paleta oscura"
    );
    for e in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("ui")).unwrap() {
        let ruta = e.unwrap().path();
        if ruta.extension().is_some_and(|x| x == "css") {
            assert!(
                !std::fs::read_to_string(&ruta)
                    .unwrap()
                    .contains("prefers-color-scheme"),
                "{}: el oscuro va con html[data-tema=\"oscuro\"] (tema.js decide)",
                ruta.display()
            );
        }
    }
    let tema = ui("tema.js");
    assert!(tema.contains("matchMedia(\"(prefers-color-scheme: dark)\")"));
    assert!(tema.contains("localStorage.setItem(TEMA_CLAVE"));
    assert!(tema.contains("document.documentElement.dataset.edicion = \"a\""));
    assert!(ui("sistema.js").contains("cardTema();"));
}
