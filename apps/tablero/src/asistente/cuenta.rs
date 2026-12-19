//! Versión 0.4.3: qué Claude está conectado. BuildDesk puede abrirse desde dos cuentas de Windows de este PC y cada
//! una tiene su propio Claude Code con su propia cuenta de Claude.
//!
//! - La cuenta se lee del `oauthAccount` de `.claude.json` (el de `CLAUDE_CONFIG_DIR` o el de la carpeta del usuario):
//!   solo su id, el correo y el nombre de la organización. **Nunca** se lee `.credentials.json` ni ningún token.
//! - Cada cuenta vista queda en `claude_cuentas` con un nombre que pone el usuario («Claude de la oficina»).
//! - Las sesiones de Claude Code guardadas en la base quedan atadas a quien las creó («cuenta de Claude|cuenta de
//!   Windows», porque sus archivos viven en la carpeta de esa cuenta de Windows): al cambiar, se apartan en
//!   `claude_sesiones_apartadas` y las conversaciones siguen con lo hablado guardado en la base (el camino de siempre,
//!   `con_historial`); al volver, cada una retoma la suya. Así nunca se hace `--resume` de una sesión ajena.
//! - Si la cuenta de Claude de ahora no es la de la última vez, la pantalla lo avisa con una franja y «Reconectar».

use anyhow::{Context, Result, bail};
use nucleo::base::{SqlitePool, ahora};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// Dónde guarda Claude Code lo suyo en esta cuenta de Windows.
#[derive(Debug, Clone, PartialEq)]
pub struct Lugar {
    /// `.claude.json` (la cuenta conectada; se lee solo `oauthAccount`).
    pub config: PathBuf,
    /// La carpeta `.claude` (o `CLAUDE_CONFIG_DIR`), con `projects\` y sus `.jsonl`.
    pub dir: PathBuf,
}

/// La carpeta de Claude Code de esta cuenta de Windows. En la copia de pruebas (`debug`, también las pruebas) solo
/// vale `TABLERO_CLAUDE_CASA`, una casa inventada con su `.claude.json` y su `.claude\`: sin ella no hay ninguna, y
/// así ninguna prueba lee la de verdad.
#[cfg(debug_assertions)]
pub fn lugar() -> Option<Lugar> {
    let casa = PathBuf::from(std::env::var_os("TABLERO_CLAUDE_CASA")?);
    Some(Lugar {
        config: casa.join(".claude.json"),
        dir: casa.join(".claude"),
    })
}

/// La carpeta de Claude Code de esta cuenta de Windows: `CLAUDE_CONFIG_DIR` o la carpeta del usuario.
#[cfg(not(debug_assertions))]
pub fn lugar() -> Option<Lugar> {
    if let Some(d) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        let d = PathBuf::from(d);
        return Some(Lugar {
            config: d.join(".claude.json"),
            dir: d,
        });
    }
    let casa = PathBuf::from(std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?);
    Some(Lugar {
        config: casa.join(".claude.json"),
        dir: casa.join(".claude"),
    })
}

/// La cuenta de Windows que abrió BuildDesk (solo su nombre corto; se guarda en la base, nunca en el repositorio).
pub fn windows() -> String {
    std::env::var("USERNAME").unwrap_or_default()
}

/// La cuenta de Claude con que entró Claude Code en esta cuenta de Windows.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CuentaClaude {
    #[serde(rename = "accountUuid")]
    pub id: String,
    #[serde(rename = "emailAddress", default)]
    pub correo: String,
    #[serde(rename = "organizationName", default)]
    pub organizacion: String,
}

#[derive(Deserialize)]
struct Archivo {
    #[serde(rename = "oauthAccount")]
    cuenta: Option<CuentaClaude>,
}

/// Lee la cuenta de un `.claude.json` (solo `oauthAccount`). `None`: no está o Claude Code no tiene sesión.
pub fn leer(archivo: &Path) -> Option<CuentaClaude> {
    let texto = std::fs::read(archivo).ok()?;
    let a: Archivo = serde_json::from_slice(&texto).ok()?;
    a.cuenta.filter(|c| !c.id.trim().is_empty())
}

/// Lo leído la última vez: el archivo no se vuelve a leer si no cambió (se mira al empezar cada conversación).
type Leido = (PathBuf, u64, Option<SystemTime>, Option<CuentaClaude>);
static ULTIMA: Mutex<Option<Leido>> = Mutex::new(None);

/// La cuenta de Claude de ahora (con lo leído antes si `.claude.json` no cambió).
pub fn de_ahora() -> Option<CuentaClaude> {
    let l = lugar()?;
    let meta = std::fs::metadata(&l.config).ok()?;
    let (largo, cambio) = (meta.len(), meta.modified().ok());
    let mut u = ULTIMA.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((ruta, n, m, c)) = u.as_ref()
        && *ruta == l.config
        && *n == largo
        && *m == cambio
    {
        return c.clone();
    }
    let c = leer(&l.config);
    *u = Some((l.config, largo, cambio, c.clone()));
    c
}

/// De quién son las sesiones de Claude Code: la cuenta de Claude y la cuenta de Windows donde viven sus archivos.
pub fn dueno(cuenta: &str, windows: &str) -> String {
    format!("{cuenta}|{windows}")
}

// ---------------------------------------------------------------- la base

/// Las tablas con una sesión de Claude Code (`--resume`): [nombre en `claude_sesiones_apartadas`, tabla].
const CON_SESION: [(&str, &str); 3] = [
    ("conversacion", "claude_conversaciones"),
    ("agente", "claude_agentes"),
    ("propuesta", "propuestas"),
];

/// Anota la cuenta de Claude de ahora (correo, cuenta de Windows, cuándo) y ata las sesiones a ella
/// ([`atar_sesiones`]). La primera vez queda como la reconocida (sin franja). Devuelve la cuenta, si hay.
pub async fn mirar(pool: &SqlitePool, org: &str) -> Result<Option<CuentaClaude>> {
    let Some(c) = de_ahora() else {
        return Ok(None);
    };
    anotar(pool, org, &c, &windows()).await?;
    Ok(Some(c))
}

/// Lo de [`mirar`] con una cuenta dada (las pruebas no leen ningún `.claude.json`).
pub async fn anotar(pool: &SqlitePool, org: &str, c: &CuentaClaude, windows: &str) -> Result<()> {
    let hora = ahora();
    sqlx::query(
        "INSERT INTO claude_cuentas (id, organizacion_id, correo, organizacion_claude, windows, visto, creada)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
         ON CONFLICT DO UPDATE SET correo = excluded.correo, organizacion_claude = excluded.organizacion_claude,
             windows = excluded.windows, visto = excluded.visto",
    )
    .bind(&c.id)
    .bind(org)
    .bind(&c.correo)
    .bind(&c.organizacion)
    .bind(windows)
    .bind(&hora)
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO claude_cuenta_estado (organizacion_id, reconocida) VALUES (?1, ?2)
         ON CONFLICT DO UPDATE SET reconocida = COALESCE(reconocida, excluded.reconocida)",
    )
    .bind(org)
    .bind(&c.id)
    .execute(pool)
    .await?;
    atar_sesiones(pool, org, &dueno(&c.id, windows)).await?;
    Ok(())
}

/// Al empezar una conversación de Claude: mira la cuenta y ata las sesiones. Nunca la frena: si algo falla, queda
/// en el registro.
pub async fn al_empezar(pool: &SqlitePool, org: &str) {
    if let Err(e) = mirar(pool, org).await {
        tracing::warn!("Claude: no se pudo mirar la cuenta conectada: {e:#}");
    }
}

/// Las sesiones guardadas en la base son de `dueno`. Si eran de otro, las de ese otro se apartan y se recuperan las
/// que `dueno` tenía apartadas (si la fila sigue ahí y no empezó otra). Devuelve si hubo cambio.
pub async fn atar_sesiones(pool: &SqlitePool, org: &str, dueno: &str) -> Result<bool> {
    let mut tx = pool.begin().await?;
    let activa: Option<Option<String>> =
        sqlx::query_scalar("SELECT activa FROM claude_cuenta_estado WHERE organizacion_id = ?")
            .bind(org)
            .fetch_optional(&mut *tx)
            .await?;
    let activa = activa.flatten();
    if activa.as_deref() == Some(dueno) {
        return Ok(false);
    }
    let hora = ahora();
    if let Some(vieja) = &activa {
        for (nombre, tabla) in CON_SESION {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "INSERT INTO claude_sesiones_apartadas (organizacion_id, tabla, fila_id, dueno, sesion, apartada)
                 SELECT organizacion_id, '{nombre}', id, ?2, sesion, ?3 FROM {tabla}
                 WHERE organizacion_id = ?1 AND sesion IS NOT NULL
                 ON CONFLICT DO UPDATE SET sesion = excluded.sesion, apartada = excluded.apartada"
            )))
            .bind(org)
            .bind(vieja)
            .bind(&hora)
            .execute(&mut *tx)
            .await?;
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE {tabla} SET sesion = NULL WHERE organizacion_id = ? AND sesion IS NOT NULL"
            )))
            .bind(org)
            .execute(&mut *tx)
            .await?;
        }
    }
    for (nombre, tabla) in CON_SESION {
        let suya = format!(
            "SELECT a.sesion FROM claude_sesiones_apartadas a WHERE a.organizacion_id = {tabla}.organizacion_id
             AND a.tabla = '{nombre}' AND a.fila_id = {tabla}.id AND a.dueno = ?2"
        );
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {tabla} SET sesion = ({suya}) WHERE organizacion_id = ?1 AND sesion IS NULL AND EXISTS ({suya})"
        )))
        .bind(org)
        .bind(dueno)
        .execute(&mut *tx)
        .await?;
        // Lo apartado de filas que ya no existen (un chat o un agente borrado) no sirve.
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM claude_sesiones_apartadas WHERE organizacion_id = ? AND tabla = '{nombre}'
             AND fila_id NOT IN (SELECT id FROM {tabla})"
        )))
        .bind(org)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("DELETE FROM claude_sesiones_apartadas WHERE organizacion_id = ? AND dueno = ?")
        .bind(org)
        .bind(dueno)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO claude_cuenta_estado (organizacion_id, activa) VALUES (?1, ?2)
         ON CONFLICT DO UPDATE SET activa = excluded.activa",
    )
    .bind(org)
    .bind(dueno)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    if let Some(vieja) = activa {
        let cuenta = |d: &str| d.split('|').next().unwrap_or_default().to_string();
        tracing::info!(
            "Claude: cambió la cuenta conectada; las sesiones de la anterior quedan apartadas (misma cuenta de \
             Claude: {})",
            cuenta(&vieja) == cuenta(dueno)
        );
    }
    Ok(true)
}

/// Olvida las sesiones cuyos archivos no están en esta cuenta de Windows (`en_el_pc`): esas conversaciones siguen
/// con lo hablado guardado en la base. Devuelve cuántas olvidó.
pub async fn olvidar_ajenas(
    pool: &SqlitePool,
    org: &str,
    en_el_pc: &std::collections::HashSet<String>,
) -> Result<u64> {
    let mut olvidadas = 0;
    for (_, tabla) in CON_SESION {
        let sesiones: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT DISTINCT sesion FROM {tabla} WHERE organizacion_id = ? AND sesion IS NOT NULL"
        )))
        .bind(org)
        .fetch_all(pool)
        .await?;
        for s in sesiones.iter().filter(|s| !en_el_pc.contains(*s)) {
            olvidadas += sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE {tabla} SET sesion = NULL WHERE organizacion_id = ? AND sesion = ?"
            )))
            .bind(org)
            .bind(s)
            .execute(pool)
            .await?
            .rows_affected();
        }
    }
    Ok(olvidadas)
}

// ---------------------------------------------------------------- lo que ve la pantalla

/// Una cuenta de Claude vista, para la pantalla. El correo va pequeño, debajo del nombre.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, PartialEq)]
pub struct CuentaVista {
    pub id: String,
    /// El que puso el usuario o, si no puso ninguno, «Claude de <cuenta de Windows>».
    pub nombre: String,
    /// Si el usuario le puso nombre (si no, `nombre` es el de fábrica).
    pub con_nombre: bool,
    pub correo: String,
    pub windows: String,
    pub visto: String,
}

/// El nombre de una cuenta: el que puso el usuario o «Claude de <cuenta de Windows>».
pub fn nombre_de(nombre: &str, windows: &str) -> String {
    match (nombre.trim(), windows.trim()) {
        ("", "") => "Claude".to_string(),
        ("", w) => format!("Claude de {w}"),
        (n, _) => n.to_string(),
    }
}

const CUENTAS: &str =
    "SELECT id, nombre, nombre <> '' AS con_nombre, correo, windows, visto FROM claude_cuentas
                       WHERE organizacion_id = ? ORDER BY visto DESC";

/// Todas las cuentas de Claude vistas, la más reciente primero.
pub async fn cuentas(pool: &SqlitePool, org: &str) -> Result<Vec<CuentaVista>> {
    let mut l: Vec<CuentaVista> = sqlx::query_as(CUENTAS).bind(org).fetch_all(pool).await?;
    for c in &mut l {
        c.nombre = nombre_de(&c.nombre, &c.windows);
    }
    Ok(l)
}

/// La tarjeta «Claude conectado» de Sistema › Claude.
#[derive(Debug, Serialize)]
pub struct Tarjeta {
    /// La cuenta de Windows que abrió BuildDesk.
    pub windows: String,
    /// Claude Code está en el PC (si no, por qué).
    pub instalado: bool,
    pub sin_programa: Option<String>,
    /// Claude Code tiene sesión en esta cuenta de Windows (hay una cuenta en `.claude.json`).
    pub con_sesion: bool,
    pub actual: Option<CuentaVista>,
    /// Las demás cuentas de Claude que BuildDesk ha visto.
    pub otras: Vec<CuentaVista>,
    /// La cuenta de Claude de la última vez, si la de ahora es otra (sale la franja «¿Reconectar?»).
    pub antes: Option<CuentaVista>,
}

/// La tarjeta con la cuenta de ahora (`actual`, ya anotada con [`mirar`] o [`anotar`]).
pub async fn tarjeta(
    pool: &SqlitePool,
    org: &str,
    actual: Option<&CuentaClaude>,
    sin_programa: Option<String>,
) -> Result<Tarjeta> {
    let todas = cuentas(pool, org).await?;
    let reconocida: Option<String> =
        sqlx::query_scalar("SELECT reconocida FROM claude_cuenta_estado WHERE organizacion_id = ?")
            .bind(org)
            .fetch_optional(pool)
            .await?
            .flatten();
    let id = actual.map(|c| c.id.as_str());
    let antes = match (&reconocida, id) {
        (Some(r), Some(a)) if r != a => todas.iter().find(|c| &c.id == r).cloned(),
        _ => None,
    };
    Ok(Tarjeta {
        windows: windows(),
        instalado: sin_programa.is_none(),
        sin_programa,
        con_sesion: actual.is_some(),
        actual: todas.iter().find(|c| Some(c.id.as_str()) == id).cloned(),
        otras: todas
            .iter()
            .filter(|c| Some(c.id.as_str()) != id)
            .cloned()
            .collect(),
        antes,
    })
}

/// El nombre de la cuenta de Claude de ahora (o «Claude» si no hay), para el título de la sección Claude y el pie.
pub async fn nombre_actual(pool: &SqlitePool, org: &str) -> Result<String> {
    let Some(c) = de_ahora() else {
        return Ok("Claude".into());
    };
    let fila: Option<(String, String)> = sqlx::query_as(
        "SELECT nombre, windows FROM claude_cuentas WHERE organizacion_id = ? AND id = ?",
    )
    .bind(org)
    .bind(&c.id)
    .fetch_optional(pool)
    .await?;
    Ok(fila.map_or_else(|| nombre_de("", &windows()), |(n, w)| nombre_de(&n, &w)))
}

/// Lo más largo de un nombre propio.
pub const LARGO_NOMBRE: usize = 40;

/// Le pone (o le quita, vacío) el nombre propio a una cuenta de Claude vista.
pub async fn poner_nombre(pool: &SqlitePool, org: &str, id: &str, nombre: &str) -> Result<()> {
    let nombre = nombre.trim();
    if nombre.chars().count() > LARGO_NOMBRE {
        bail!("El nombre es muy largo (hasta {LARGO_NOMBRE} letras).");
    }
    let n =
        sqlx::query("UPDATE claude_cuentas SET nombre = ? WHERE organizacion_id = ? AND id = ?")
            .bind(nombre)
            .bind(org)
            .bind(id)
            .execute(pool)
            .await?
            .rows_affected();
    if n == 0 {
        bail!("Esa cuenta de Claude ya no está en BuildDesk.");
    }
    Ok(())
}

/// «Reconectar Claude» (lo que no necesita Claude Code; ver [`reconectar`]): anota la cuenta de ahora, ata las
/// sesiones a ella, olvida las que no están en esta cuenta de Windows y la deja como la reconocida (se va la franja).
pub async fn reconectar_con(
    pool: &SqlitePool,
    org: &str,
    c: &CuentaClaude,
    windows: &str,
    en_el_pc: &std::collections::HashSet<String>,
) -> Result<u64> {
    anotar(pool, org, c, windows).await?;
    let olvidadas = olvidar_ajenas(pool, org, en_el_pc).await?;
    sqlx::query("UPDATE claude_cuenta_estado SET reconocida = ? WHERE organizacion_id = ?")
        .bind(&c.id)
        .bind(org)
        .execute(pool)
        .await?;
    Ok(olvidadas)
}

/// «Reconectar Claude»: revisa que Claude Code responda y tenga sesión (`claude auth status`, sin ventana y sin
/// gastar), y luego [`reconectar_con`]. Devuelve cuántas conversaciones siguen con lo guardado en la base.
pub async fn reconectar(pool: &SqlitePool, org: &str, p: &super::Programa) -> Result<u64> {
    if !con_sesion(p).await? {
        bail!(
            "Claude Code no tiene la sesión iniciada en esta cuenta de Windows. Ábralo una vez (por ejemplo con \
             «Abrir en terminal») y entre con su cuenta de Claude; después toque «Reconectar Claude» otra vez."
        );
    }
    let c = de_ahora().context(
        "Claude Code responde, pero no encontré con qué cuenta de Claude entró. Ábralo una vez en esta cuenta de \
         Windows y vuelva a intentarlo.",
    )?;
    let en_el_pc = lugar()
        .map(|l| super::sesiones::en_el_pc(&l.dir))
        .unwrap_or_default();
    reconectar_con(pool, org, &c, &windows(), &en_el_pc).await
}

/// Lo que tarda como mucho `claude auth status`.
const ESPERA_ESTADO: Duration = Duration::from_secs(30);

/// ¿Claude Code responde y tiene la sesión iniciada? Corre `claude auth status` (no llama a Claude ni gasta) y solo
/// mira `loggedIn`: lo demás que dice (como el correo) no se guarda.
pub(crate) async fn con_sesion(p: &super::Programa) -> Result<bool> {
    let mut orden = tokio::process::Command::new(&p.exe);
    orden
        .args(&p.antes)
        .args(["auth", "status"])
        .env_remove("CLAUDECODE")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    orden.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let salida = tokio::time::timeout(ESPERA_ESTADO, orden.output())
        .await
        .context("Claude Code no contestó a tiempo")?
        .context("no se pudo abrir Claude Code")?;
    let dijo: serde_json::Value = serde_json::from_slice(&salida.stdout).unwrap_or_default();
    Ok(dijo["loggedIn"].as_bool().unwrap_or(false))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::prueba::{base, sql};

    fn cuenta(id: &str) -> CuentaClaude {
        CuentaClaude {
            id: id.into(),
            correo: format!("{id}@correo.example"),
            organizacion: "Org de prueba".into(),
        }
    }

    async fn sesion_de(pool: &SqlitePool, tabla: &str, id: &str) -> Option<String> {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT sesion FROM {tabla} WHERE id = ?"
        )))
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    /// Solo `oauthAccount`: el id, el correo y la organización. Sin cuenta (o sin el archivo), nada.
    #[test]
    fn lee_solo_la_cuenta_de_claude_json() {
        let tmp = ::pruebas::carpeta();
        let f = tmp.path().join(".claude.json");
        std::fs::write(
            &f,
            r#"{"numStartups":3,"oauthAccount":{"accountUuid":"u-1","emailAddress":"ana@correo.example",
                "organizationName":"Org","displayName":"x"},"projects":{}}"#,
        )
        .unwrap();
        assert_eq!(
            leer(&f),
            Some(CuentaClaude {
                id: "u-1".into(),
                correo: "ana@correo.example".into(),
                organizacion: "Org".into(),
            })
        );
        std::fs::write(&f, r#"{"numStartups":3}"#).unwrap();
        assert_eq!(leer(&f), None);
        assert_eq!(leer(&tmp.path().join("no-esta.json")), None);
        assert_eq!(nombre_de("", "oficina"), "Claude de oficina");
        assert_eq!(
            nombre_de("  Claude personal ", "oficina"),
            "Claude personal"
        );
    }

    /// Al cambiar de cuenta, ninguna conversación, agente ni borrador sigue con una sesión ajena; al volver, cada
    /// uno retoma la suya (si no empezó otra mientras tanto). La primera vez no se aparta nada.
    #[tokio::test]
    async fn las_sesiones_quedan_atadas_a_su_cuenta() {
        let (_tmp, _, pool, config) = base(|_| {}).await;
        let org = config.organizacion.id.as_str();
        for q in [
            "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, sesion, creada)
             VALUES ('conv', ?1, 'principal', 's-conv-a', 'x')",
            "INSERT INTO claude_agentes (id, organizacion_id, tarea, sesion, creado)
             VALUES ('ag', ?1, 't', 's-ag-a', 'x')",
            "INSERT INTO claude_agentes (id, organizacion_id, tarea, sesion, creado)
             VALUES ('ag2', ?1, 't', 's-ag2-a', 'x')",
        ] {
            sql(&pool, org, q).await;
        }
        let (a, b) = (cuenta("a"), cuenta("b"));
        // La primera vez: las sesiones de antes son de la cuenta de ahora.
        anotar(&pool, org, &a, "oficina").await.unwrap();
        assert_eq!(
            sesion_de(&pool, "claude_conversaciones", "conv")
                .await
                .as_deref(),
            Some("s-conv-a")
        );
        // Otra cuenta: nada se sigue con la sesión de «a».
        anotar(&pool, org, &b, "oficina").await.unwrap();
        assert_eq!(
            sesion_de(&pool, "claude_conversaciones", "conv").await,
            None
        );
        assert_eq!(sesion_de(&pool, "claude_agentes", "ag").await, None);
        // Con «b» el agente empieza otra sesión; el otro agente se borra.
        sql(
            &pool,
            org,
            "UPDATE claude_agentes SET sesion = 's-ag-b' WHERE id = 'ag'",
        )
        .await;
        sql(&pool, org, "DELETE FROM claude_agentes WHERE id = 'ag2'").await;
        // Se vuelve a «a»: la conversación retoma la suya, el agente la de «a» y «b» queda apartada.
        anotar(&pool, org, &a, "oficina").await.unwrap();
        assert_eq!(
            sesion_de(&pool, "claude_conversaciones", "conv")
                .await
                .as_deref(),
            Some("s-conv-a")
        );
        assert_eq!(
            sesion_de(&pool, "claude_agentes", "ag").await.as_deref(),
            Some("s-ag-a")
        );
        let apartadas: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT fila_id, dueno, sesion FROM claude_sesiones_apartadas ORDER BY fila_id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            apartadas,
            [("ag".into(), "b|oficina".into(), "s-ag-b".into())],
            "lo del agente borrado ya no está"
        );
        // La misma cuenta de Claude en otra cuenta de Windows también aparta: los archivos están en otra carpeta.
        anotar(&pool, org, &a, "casa").await.unwrap();
        assert_eq!(
            sesion_de(&pool, "claude_conversaciones", "conv").await,
            None
        );
        // Mirar otra vez con la misma no cambia nada.
        assert!(!atar_sesiones(&pool, org, "a|casa").await.unwrap());
    }

    /// La tarjeta: la cuenta de ahora con su nombre, las otras, y la de antes si la de ahora es otra; «Reconectar»
    /// quita la franja y olvida las sesiones que no están en esta cuenta de Windows.
    #[tokio::test]
    async fn la_tarjeta_el_nombre_y_reconectar() {
        let (_tmp, _, pool, config) = base(|_| {}).await;
        let org = config.organizacion.id.as_str();
        let (a, b) = (cuenta("a"), cuenta("b"));
        anotar(&pool, org, &a, "oficina").await.unwrap();
        poner_nombre(&pool, org, "a", "  Claude de la oficina ")
            .await
            .unwrap();
        assert!(
            poner_nombre(&pool, org, "a", &"x".repeat(41))
                .await
                .is_err()
        );
        assert!(poner_nombre(&pool, org, "nadie", "x").await.is_err());
        let t = tarjeta(&pool, org, Some(&a), None).await.unwrap();
        assert_eq!(t.actual.as_ref().unwrap().nombre, "Claude de la oficina");
        assert!(t.antes.is_none() && t.otras.is_empty() && t.instalado && t.con_sesion);
        // Llega otra cuenta: sale «antes» (la franja) con el nombre de la de antes.
        anotar(&pool, org, &b, "casa").await.unwrap();
        let t = tarjeta(&pool, org, Some(&b), Some("no está".into()))
            .await
            .unwrap();
        assert_eq!(t.actual.as_ref().unwrap().nombre, "Claude de casa");
        assert!(!t.actual.as_ref().unwrap().con_nombre);
        assert_eq!(t.antes.as_ref().unwrap().nombre, "Claude de la oficina");
        assert_eq!(t.otras.len(), 1);
        assert!(!t.instalado);
        // Reconectar: una sesión que no está en el PC se olvida; la que sí, se queda.
        sql(
            &pool,
            org,
            "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, sesion, creada)
             VALUES ('c1', ?1, 'principal', 'aqui', 'x'), ('c2', ?1, 'etiqueta:e', 'lejos', 'x')",
        )
        .await;
        let en_pc = ["aqui".to_string()].into_iter().collect();
        assert_eq!(
            reconectar_con(&pool, org, &b, "casa", &en_pc)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            sesion_de(&pool, "claude_conversaciones", "c1")
                .await
                .as_deref(),
            Some("aqui")
        );
        assert_eq!(sesion_de(&pool, "claude_conversaciones", "c2").await, None);
        assert!(
            tarjeta(&pool, org, Some(&b), None)
                .await
                .unwrap()
                .antes
                .is_none()
        );
    }
}
