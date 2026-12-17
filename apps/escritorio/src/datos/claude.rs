//! Paso 4.5i: la sección «Claude» de la pantalla (la conversación principal y una por etiqueta, la cuenta de consultas
//! del día, «Abrir en terminal») y la conversación de la etiqueta de un chat. Lo que hacen está en
//! `tablero::asistente::fijas`, con sus pruebas; aquí lo que pide la pantalla.

use serde::Serialize;
use tablero::asistente::carpetas;
use tablero::asistente::consultas::{self, Cuenta};
use tablero::asistente::fijas::{self, Ambito, Anterior, Conversacion, EtiquetaClaude};
use tablero::asistente::pendientes::{self, Pendiente};
use tablero::asistente::vigilante::{self, Barra, Interruptor};
use tablero::asistente::{Charla, MensajeClaude, terminal};

use super::{Datos, R};

fn texto(e: anyhow::Error) -> String {
    format!("{e:#}")
}

fn ambito(a: &str) -> R<Ambito> {
    Ambito::leer(a).map_err(texto)
}

/// Lo que se ve al abrir la sección Claude.
#[derive(Debug, Serialize)]
pub struct SeccionClaude {
    /// Si Claude puede leer (Configuración → Claude).
    pub prendido: bool,
    /// La principal primero y luego las de cada etiqueta con Claude.
    pub conversaciones: Vec<Conversacion>,
    /// Todas las etiquetas (menos Personal), para prender o apagar «Claude para esta etiqueta».
    pub etiquetas: Vec<EtiquetaClaude>,
    /// «Hoy: 23 consultas» (sin tope desde la versión 3.4).
    pub cuenta: Cuenta,
    /// Versión 3.4: el interruptor general del Vigilante y su aviso de Windows.
    pub vigilante: Interruptor,
    /// Las que ya no se siguen (cerradas y las de cada chat de antes): solo para leer.
    pub anteriores: Vec<Anterior>,
    /// Si no se encuentra Claude Code, por qué (el botón «Abrir en terminal» lo dice).
    pub sin_claude: Option<String>,
    /// Versión 3.5 (n.º 402): las carpetas de referencia de cada etiqueta y subetiqueta.
    pub carpetas: Vec<carpetas::Carpeta>,
    /// Versión 3.6: «Usar en Claude Desktop» de cada etiqueta (lo que el usuario pega en Claude Desktop o corre en
    /// una terminal para Claude Code; BuildDesk no lo escribe).
    pub conectores: Vec<tablero::claude::ConectorDeEtiqueta>,
}

/// Los bloques de «Usar en Claude Desktop» de esas etiquetas, con el programa que corre junto a la app.
fn conectores(etiquetas: &[EtiquetaClaude]) -> R<Vec<tablero::claude::ConectorDeEtiqueta>> {
    let lista: Vec<(String, String)> = etiquetas
        .iter()
        .map(|e| (e.id.clone(), e.ruta.clone()))
        .collect();
    Ok(tablero::claude::conectores_de_etiquetas(
        &lista,
        &super::conector_claude()?,
    ))
}

pub async fn seccion(d: &Datos) -> R<SeccionClaude> {
    let org = d.org();
    let hecho = async {
        let etiquetas = fijas::etiquetas(&d.pool, org).await?;
        anyhow::Ok(SeccionClaude {
            prendido: d.config.claude.leer,
            conversaciones: fijas::lista(&d.pool, org).await?,
            conectores: conectores(&etiquetas).map_err(anyhow::Error::msg)?,
            etiquetas,
            cuenta: consultas::de_hoy(&d.pool, &d.config).await?,
            vigilante: vigilante::interruptor(&d.pool, org).await?,
            anteriores: fijas::anteriores(&d.pool, org).await?,
            carpetas: carpetas::lista(&d.pool, org).await?,
            sin_claude: tablero::asistente::buscar_programa(&d.config.claude.programa)
                .err()
                .map(texto),
        })
    };
    hecho.await.map_err(texto)
}

/// Lo hablado en una conversación. Con `chat_id` (el panel de un chat, versión 3.4), solo lo que se preguntó desde
/// ese chat y lo que Claude contestó a eso.
pub async fn mensajes(d: &Datos, a: &str, chat_id: Option<&str>) -> R<Vec<MensajeClaude>> {
    fijas::mensajes(
        &d.pool,
        d.org(),
        &ambito(a)?,
        chat_id.filter(|c| !c.is_empty()),
    )
    .await
    .map_err(texto)
}

/// Una pregunta a la principal o a la de una etiqueta (desde la sección, o desde un chat con `chat_id`). Desde la
/// versión 3.7 la pantalla usa [`preguntar_con`]; esta queda para las pruebas.
#[cfg(test)]
pub async fn preguntar(
    d: &Datos,
    a: &str,
    chat_id: Option<&str>,
    pregunta: &str,
    paso: &(dyn Fn(String) + Send + Sync),
) -> R<Charla> {
    preguntar_con(d, a, chat_id, None, pregunta, paso).await
}

/// Versión 3.7: como [`preguntar`], con lo que el usuario mira en la pantalla (la barra lateral) en el bloque del
/// turno.
pub async fn preguntar_con(
    d: &Datos,
    a: &str,
    chat_id: Option<&str>,
    pantalla: Option<&str>,
    pregunta: &str,
    paso: &(dyn Fn(String) + Send + Sync),
) -> R<Charla> {
    let tablero = std::path::PathBuf::from(super::conector_claude()?);
    fijas::charla(
        &d.pool,
        &d.carpeta,
        &d.config,
        &tablero,
        &ambito(a)?,
        chat_id.filter(|c| !c.is_empty()),
        pantalla,
        pregunta,
        paso,
    )
    .await
    .map_err(texto)
}

/// «Archivar y empezar otra»: la abierta queda guardada (en «Guardadas» de la sección Claude).
pub async fn otra(d: &Datos, a: &str) -> R<()> {
    fijas::nueva(&d.pool, d.org(), &ambito(a)?)
        .await
        .map_err(texto)
}

/// Prende o apaga «Claude para esta etiqueta» y deja al día la carpeta de cada conversación (cada una con la suya y
/// sin leer las de las otras etiquetas).
pub async fn prender_etiqueta(d: &Datos, etiqueta_id: &str, prender: bool) -> R<()> {
    fijas::prender(&d.pool, d.org(), etiqueta_id, prender)
        .await
        .map_err(texto)?;
    let tablero = std::path::PathBuf::from(super::conector_claude()?);
    fijas::preparar(&d.pool, &d.carpeta, &d.config, &tablero, &Ambito::Principal)
        .await
        .map(|_| ())
        .map_err(texto)
}

/// Versión 3.2: al abrir la app, deja al día los ajustes de las carpetas de las conversaciones (los que leen Claude
/// Desktop y la terminal), que niegan el conector con su nombre de ahora y el de antes. Solo si ya se usó Claude (si
/// no, no crea nada).
pub async fn al_abrir(d: &Datos) -> R<()> {
    if !d.carpeta.raiz().join("claude-fijas").is_dir() {
        return Ok(());
    }
    let tablero = std::path::PathBuf::from(super::conector_claude()?);
    fijas::preparar(&d.pool, &d.carpeta, &d.config, &tablero, &Ambito::Principal)
        .await
        .map(|_| ())
        .map_err(texto)
}

/// Versión 3.4: lo que muestra la barra de abajo sobre el Vigilante de Claude.
pub async fn barra_vigilante(d: &Datos) -> R<Barra> {
    vigilante::barra(&d.pool, &d.config).await.map_err(texto)
}

/// El interruptor general del Vigilante o su aviso de Windows (`None`: como estaba).
pub async fn poner_vigilante(d: &Datos, prendido: Option<bool>, avisar: Option<bool>) -> R<()> {
    vigilante::poner(&d.pool, d.org(), prendido, avisar)
        .await
        .map_err(texto)
}

/// El Vigilante de una etiqueta (junto a «Claude para esta etiqueta» y donde se editan las etiquetas).
pub async fn vigilante_etiqueta(d: &Datos, etiqueta_id: &str, prender: bool) -> R<()> {
    vigilante::prender_etiqueta(&d.pool, d.org(), etiqueta_id, prender)
        .await
        .map_err(texto)
}

/// Las etiquetas con Claude de un chat (para el botón de Claude del chat: una, varias o ninguna).
pub async fn de_chat(d: &Datos, chat_id: &str) -> R<Vec<EtiquetaClaude>> {
    fijas::de_chat(&d.pool, d.org(), chat_id)
        .await
        .map_err(texto)
}

pub async fn leer_anterior(d: &Datos, id: &str) -> R<Vec<MensajeClaude>> {
    fijas::leer(&d.pool, d.org(), id).await.map_err(texto)
}

/// Versión 3.5 (n.º 402): agrega las carpetas que escogió el usuario a una etiqueta o subetiqueta; deja al día los
/// ajustes de las conversaciones. Devuelve cuántas quedaron.
pub async fn agregar_carpetas(
    d: &Datos,
    etiqueta_id: &str,
    rutas: &[std::path::PathBuf],
) -> R<usize> {
    for r in rutas {
        carpetas::agregar(&d.pool, d.org(), etiqueta_id, &r.display().to_string())
            .await
            .map_err(texto)?;
    }
    Ok(rutas.len())
}

/// «Quitar» una carpeta de referencia (la carpeta no se toca).
pub async fn quitar_carpeta(d: &Datos, etiqueta_id: &str, ruta: &str) -> R<()> {
    carpetas::quitar(&d.pool, d.org(), etiqueta_id, ruta)
        .await
        .map_err(texto)
}

/// Lo pendiente que mira el Claude principal (en «Hoy» y en su conversación).
pub async fn pendientes(d: &Datos) -> R<Vec<Pendiente>> {
    if !d.config.claude.leer {
        return Ok(Vec::new());
    }
    pendientes::armar(&d.pool, &d.config).await.map_err(texto)
}

/// La orden para «Abrir en terminal» (sin abrir nada).
pub async fn orden_terminal(d: &Datos, a: &str) -> R<terminal::Orden> {
    let tablero = std::path::PathBuf::from(super::conector_claude()?);
    fijas::orden_terminal(&d.pool, &d.carpeta, &d.config, &tablero, &ambito(a)?)
        .await
        .map_err(texto)
}

/// «Abrir en terminal»: la única ventana que abre el Tablero, y solo con este botón.
pub async fn abrir_terminal(d: &Datos, a: &str) -> R<()> {
    let orden = orden_terminal(d, a).await?;
    terminal::abrir(&orden).map_err(texto)
}

/// Versión 3.5 (n.º 401): «Abrir en terminal» en un borrador del Vigilante: su sesión, con los mismos permisos de
/// solo lectura (sin abrir nada).
pub async fn orden_terminal_borrador(d: &Datos, propuesta: &str) -> R<terminal::Orden> {
    let tablero = std::path::PathBuf::from(super::conector_claude()?);
    vigilante::orden_terminal(&d.pool, d.carpeta.raiz(), &d.config, &tablero, propuesta)
        .await
        .map_err(texto)
}

/// La abre: la ventana pedida con el botón (`terminal::abrir`, la única que abre el programa).
pub async fn abrir_terminal_borrador(d: &Datos, propuesta: &str) -> R<()> {
    let orden = orden_terminal_borrador(d, propuesta).await?;
    terminal::abrir(&orden).map_err(texto)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    async fn datos(tmp: &::pruebas::Temporal, leer: bool) -> Datos {
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let mut config = Config::de_fabrica();
        config.claude.leer = leer;
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO etiquetas (id, organizacion_id, nombre, creada) VALUES
                 ('cot', ?1, 'Cotizaciones', 'x'), ('per', ?1, 'Personal', 'x');
             INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado) VALUES
                 ('prov', ?1, '573000000001@s.whatsapp.net', 'Proveedor', 0, 'trabajo', 'x');
             INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado) VALUES
                 (?1, 'cot', 'wa_chat', 'prov', 'manual', 'x')",
        )
        .bind(&config.organizacion.id)
        .execute(&pool)
        .await
        .unwrap();
        Datos {
            carpeta,
            config,
            pool,
        }
    }

    /// Versión 3.6: el bloque de «Usar en Claude Desktop» de cada etiqueta lleva su `TABLERO_ETIQUETA`, el programa
    /// junto a la app y un nombre sin tildes ni espacios (con el comienzo del id: n.º 435); Personal no tiene.
    #[tokio::test]
    async fn cada_etiqueta_tiene_su_bloque_para_claude_desktop() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp, true).await;
        sqlx::query(
            "INSERT INTO etiquetas (id, organizacion_id, nombre, creada, madre_id) VALUES
                 ('a', ?1, 'Empresa Á', 'x', 'cot'), ('otra', ?1, 'Cotizaciónes!', 'x', NULL)",
        )
        .bind(d.org())
        .execute(&d.pool)
        .await
        .unwrap();
        let s = seccion(&d).await.unwrap();
        let exe = super::super::conector_claude().unwrap();
        assert!(exe.ends_with(tablero::claude::PROGRAMA));
        let mut nombres: Vec<(&str, &str)> = s
            .conectores
            .iter()
            .map(|c| (c.etiqueta_id.as_str(), c.nombre.as_str()))
            .collect();
        nombres.sort();
        assert_eq!(
            nombres,
            [
                ("a", "builddesk-cotizaciones-empresa-a-a"),
                ("cot", "builddesk-cotizaciones-cot"),
                ("otra", "builddesk-cotizaciones-otra"),
            ],
            "sin Personal; cada uno con el comienzo de su id"
        );
        // n.º 435: si se borra una etiqueta, las demás no cambian de nombre (antes «otra» pasaba de `-2` a sin número).
        let sin_cot = tablero::claude::conectores_de_etiquetas(
            &[("otra".into(), "Cotizaciónes!".into())],
            "x.exe",
        );
        assert_eq!(sin_cot[0].nombre, "builddesk-cotizaciones-otra");
        let uuid = tablero::claude::conectores_de_etiquetas(
            &[("3F2A9c1e-0000-4000-8000-000000000001".into(), "Obra".into())],
            "x.exe",
        );
        assert_eq!(uuid[0].nombre, "builddesk-obra-3f2a");
        for c in &s.conectores {
            let json: serde_json::Value = serde_json::from_str(&c.escritorio).unwrap();
            let entrada = &json["mcpServers"][&c.nombre];
            assert_eq!(entrada["env"]["TABLERO_ETIQUETA"], c.etiqueta_id.as_str());
            assert_eq!(entrada["command"], exe.as_str());
            assert_eq!(entrada["args"], serde_json::json!(["mcp"]));
            assert!(
                c.agregar
                    .contains(&format!("-e TABLERO_ETIQUETA={} ", c.etiqueta_id))
            );
            assert!(
                c.agregar
                    .starts_with(&format!("claude mcp add {} --scope user", c.nombre))
            );
            assert_eq!(
                c.quitar,
                format!("claude mcp remove {} --scope user", c.nombre)
            );
        }
    }

    #[tokio::test]
    async fn la_seccion_claude_y_la_etiqueta_de_un_chat() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp, true).await;
        let s = seccion(&d).await.unwrap();
        assert!(s.prendido);
        assert_eq!(s.conversaciones.len(), 1, "solo la principal");
        assert_eq!(s.conversaciones[0].ambito, "principal");
        assert_eq!(s.etiquetas.len(), 1, "sin Personal");
        assert_eq!(s.cuenta.hoy, 0);
        assert!(de_chat(&d, "prov").await.unwrap().is_empty());
        assert!(prender_etiqueta(&d, "per", true).await.is_err());
        prender_etiqueta(&d, "cot", true).await.unwrap();
        assert_eq!(de_chat(&d, "prov").await.unwrap()[0].nombre, "Cotizaciones");
        let s = seccion(&d).await.unwrap();
        assert_eq!(s.conversaciones[1].ambito, "etiqueta:cot");
        assert!(mensajes(&d, "etiqueta:cot", None).await.unwrap().is_empty());
        otra(&d, "principal").await.unwrap();
        assert!(leer_anterior(&d, "no-hay").await.unwrap().is_empty());
        assert!(pendientes(&d).await.unwrap().is_empty());
        assert!(mensajes(&d, "chat:prov", None).await.is_err());
        prender_etiqueta(&d, "cot", false).await.unwrap();
        assert_eq!(seccion(&d).await.unwrap().conversaciones.len(), 1);
    }

    /// Versión 3.5 (n.º 400 y 402): cada subetiqueta tiene su Claude, que va con el de su madre; el panel de un chat
    /// con subetiqueta escoge primero el de la subetiqueta y después el coordinador; las carpetas de referencia.
    #[tokio::test]
    async fn las_subetiquetas_y_sus_carpetas_en_la_seccion() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp, true).await;
        let org = d.org().to_string();
        let a = nucleo::etiquetas::crear_sub(&d.pool, &org, "cot", "Empresa A")
            .await
            .unwrap();
        nucleo::etiquetas::poner(&d.pool, &org, &a, "wa_chat", "prov", "manual")
            .await
            .unwrap();
        assert!(
            prender_etiqueta(&d, &a, true).await.is_err(),
            "sin interruptor propio"
        );
        prender_etiqueta(&d, "cot", true).await.unwrap();
        let s = seccion(&d).await.unwrap();
        let sub = s.etiquetas.iter().find(|e| e.id == a).unwrap();
        assert!(sub.prendida && sub.ruta == "Cotizaciones › Empresa A");
        let del_chat = de_chat(&d, "prov").await.unwrap();
        assert_eq!(
            del_chat
                .iter()
                .map(|e| (e.id.as_str(), e.coordinador))
                .collect::<Vec<_>>(),
            [(a.as_str(), false), ("cot", true)],
            "primero la subetiqueta; la madre como coordinador"
        );
        // Apagar la madre apaga sus subetiquetas.
        prender_etiqueta(&d, "cot", false).await.unwrap();
        assert!(de_chat(&d, "prov").await.unwrap().is_empty());
        // Carpetas: se agregan, una que ya no existe se marca, «Quitar».
        let dir = tmp.path().join("Empresa A");
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            agregar_carpetas(&d, &a, std::slice::from_ref(&dir))
                .await
                .unwrap(),
            1
        );
        assert!(
            agregar_carpetas(&d, "per", std::slice::from_ref(&dir))
                .await
                .is_err()
        );
        std::fs::remove_dir(&dir).unwrap();
        let c = seccion(&d).await.unwrap().carpetas;
        assert_eq!((c.len(), c[0].existe), (1, false));
        quitar_carpeta(&d, &a, &c[0].ruta).await.unwrap();
        assert!(seccion(&d).await.unwrap().carpetas.is_empty());
        // Un borrador sin sesión no abre terminal.
        assert!(orden_terminal_borrador(&d, "no-hay").await.is_err());
    }

    /// Versión 3.4 (n.º 394): el panel de un chat pide solo lo que se preguntó desde ese chat; la sección, todo (con
    /// el nombre del chat de cada pregunta).
    #[tokio::test]
    async fn el_panel_de_un_chat_ve_solo_lo_suyo() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp, true).await;
        sqlx::query(
            "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, tipo, creada)
                 VALUES ('p', ?1, '', 'principal', '2026-12-17T10:00:00Z');
             INSERT INTO claude_mensajes (id, organizacion_id, conversacion_id, rol, texto, fecha, chat_id) VALUES
                 ('1', ?1, 'p', 'usuario', '¿Qué cotizó?', '2026-12-17T10:01:00Z', 'prov'),
                 ('2', ?1, 'p', 'claude', 'Cemento', '2026-12-17T10:02:00Z', 'prov'),
                 ('3', ?1, 'p', 'usuario', '¿Qué hay pendiente?', '2026-12-17T10:03:00Z', NULL),
                 ('4', ?1, 'p', 'claude', 'Nada', '2026-12-17T10:04:00Z', NULL)",
        )
        .bind(d.org())
        .execute(&d.pool)
        .await
        .unwrap();
        let del_chat = mensajes(&d, "principal", Some("prov")).await.unwrap();
        assert_eq!(
            del_chat
                .iter()
                .map(|m| m.texto.as_str())
                .collect::<Vec<_>>(),
            ["¿Qué cotizó?", "Cemento"]
        );
        assert_eq!(del_chat[0].chat.as_deref(), Some("Proveedor"));
        let todo = mensajes(&d, "principal", None).await.unwrap();
        assert_eq!(todo.len(), 4);
        assert_eq!(
            todo,
            mensajes(&d, "principal", Some("")).await.unwrap(),
            "vacío: todo"
        );
        assert!(todo[2].chat_id.is_none());
        assert!(
            mensajes(&d, "principal", Some("otro"))
                .await
                .unwrap()
                .is_empty()
        );
    }

    /// Versión 3.4: el Vigilante viene prendido en general y apagado en cada etiqueta; se prende por etiqueta (nunca
    /// Personal), el general lo apaga todo sin olvidarlas y la barra lo cuenta.
    #[tokio::test]
    async fn el_vigilante_y_sus_interruptores() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp, true).await;
        let s = seccion(&d).await.unwrap();
        assert!(s.vigilante.prendido && !s.vigilante.avisar);
        assert!(s.etiquetas.iter().all(|e| !e.vigilante));
        let b = barra_vigilante(&d).await.unwrap();
        assert_eq!((b.puede, b.prendido, b.etiquetas), (true, true, 0));
        assert!(vigilante_etiqueta(&d, "per", true).await.is_err());
        vigilante_etiqueta(&d, "cot", true).await.unwrap();
        assert!(seccion(&d).await.unwrap().etiquetas[0].vigilante);
        poner_vigilante(&d, Some(false), None).await.unwrap();
        poner_vigilante(&d, None, Some(true)).await.unwrap();
        let b = barra_vigilante(&d).await.unwrap();
        assert_eq!((b.prendido, b.etiquetas, b.haciendo), (false, 1, None));
        let s = seccion(&d).await.unwrap();
        assert!(!s.vigilante.prendido && s.vigilante.avisar);
        vigilante_etiqueta(&d, "cot", false).await.unwrap();
        assert_eq!(barra_vigilante(&d).await.unwrap().etiquetas, 0);
        // Sin «Claude puede leer», la barra lo dice.
        let tmp2 = ::pruebas::carpeta();
        assert!(
            !barra_vigilante(&datos(&tmp2, false).await)
                .await
                .unwrap()
                .puede
        );
    }

    /// Versión 3.2: al abrir, los ajustes que ya estaban (de antes del nombre BuildDesk) se reescriben y niegan el
    /// conector con los dos nombres; si nunca se usó Claude, no se crea nada.
    #[tokio::test]
    async fn al_abrir_se_ponen_al_dia_los_ajustes_de_las_conversaciones() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp, true).await;
        al_abrir(&d).await.unwrap();
        assert!(!d.carpeta.raiz().join("claude-fijas").exists());
        let ajustes = d
            .carpeta
            .raiz()
            .join("claude-fijas/principal/.claude/settings.json");
        std::fs::create_dir_all(ajustes.parent().unwrap()).unwrap();
        std::fs::write(&ajustes, r#"{"permissions":{"deny":["mcp__tablero"]}}"#).unwrap();
        al_abrir(&d).await.unwrap();
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&ajustes).unwrap()).unwrap();
        let niega = v["permissions"]["deny"].as_array().unwrap();
        for c in ["mcp__builddesk", "mcp__tablero"] {
            assert!(niega.iter().any(|x| x == c), "{c}");
        }
    }

    #[tokio::test]
    async fn sin_permiso_claude_no_abre_nada() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp, false).await;
        assert!(!seccion(&d).await.unwrap().prendido);
        assert!(pendientes(&d).await.unwrap().is_empty());
        // Ni se busca Claude Code (ninguna prueba lo llama).
        let e = preguntar(&d, "principal", None, "Hola", &|_| {})
            .await
            .unwrap_err();
        assert!(e.contains("Configuración → Claude"), "{e}");
        let e = orden_terminal(&d, "principal").await.unwrap_err();
        assert!(e.contains("Configuración → Claude"), "{e}");
    }
}
