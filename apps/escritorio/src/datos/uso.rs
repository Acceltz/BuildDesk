//! Versión 0.4.3: lo que pide la pantalla del Claude conectado (Sistema › Claude: la tarjeta, su nombre y
//! «Reconectar Claude»; la franja al abrir con otra cuenta), del panel de uso de tokens (Sistema › Costos y plazos) y
//! de la línea «Claude» del pie del menú. Lo que hacen está en `tablero::asistente::{cuenta, uso}`, con sus pruebas.

use chrono::Local;
use serde::Serialize;
use tablero::asistente::cuenta::{self, CuentaClaude, CuentaVista, Tarjeta};
use tablero::asistente::uso::{self, Panel, Pie, Suma};

use super::{Datos, R};

fn texto(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// Por qué no se encuentra Claude Code (o nada si está).
fn sin_programa(d: &Datos) -> Option<String> {
    tablero::asistente::buscar_programa(&d.config.claude.programa)
        .err()
        .map(texto)
}

/// La tarjeta «Claude conectado» con la cuenta de ahora (se anota al pedirla).
pub async fn tarjeta(d: &Datos) -> R<Tarjeta> {
    let actual = cuenta::mirar(&d.pool, d.org()).await.map_err(texto)?;
    tarjeta_con(d, actual.as_ref()).await
}

async fn tarjeta_con(d: &Datos, actual: Option<&CuentaClaude>) -> R<Tarjeta> {
    cuenta::tarjeta(&d.pool, d.org(), actual, sin_programa(d))
        .await
        .map_err(texto)
}

/// Le pone (o le quita, vacío) el nombre propio a una cuenta de Claude.
pub async fn poner_nombre(d: &Datos, id: &str, nombre: &str) -> R<Tarjeta> {
    cuenta::poner_nombre(&d.pool, d.org(), id, nombre)
        .await
        .map_err(texto)?;
    tarjeta(d).await
}

/// Cómo quedó «Reconectar Claude».
#[derive(Debug, Serialize)]
pub struct Reconectado {
    /// Cuántas conversaciones siguen con lo guardado en la base (su sesión era de otra cuenta de Windows).
    pub olvidadas: u64,
    pub tarjeta: Tarjeta,
}

/// «Reconectar Claude»: revisa que Claude responda, ata las conversaciones a la cuenta de ahora (las de otra cuenta
/// siguen con lo guardado en la base) y quita la franja.
pub async fn reconectar(d: &Datos) -> R<Reconectado> {
    let programa = tablero::asistente::buscar_programa(&d.config.claude.programa).map_err(texto)?;
    let olvidadas = cuenta::reconectar(&d.pool, d.org(), &programa)
        .await
        .map_err(texto)?;
    Ok(Reconectado {
        olvidadas,
        tarjeta: tarjeta(d).await?,
    })
}

/// El panel de Sistema › Costos y plazos, con lo que hace falta para el selector de cuentas.
#[derive(Debug, Serialize)]
pub struct PanelVista {
    #[serde(flatten)]
    pub panel: Panel,
    /// Las cuentas de Claude vistas (con su nombre), para «Todas» y una por una.
    pub cuentas: Vec<CuentaVista>,
    /// El id de la cuenta de ahora (si hay).
    pub actual: Option<String>,
    /// Lo que la pantalla escogió: el id de una cuenta o `None` para todas.
    pub cuenta: Option<String>,
    /// Quedó algo por leer (se ve «Contando…»).
    pub falta: bool,
}

/// El panel de una cuenta (`""` o `None`: todas). Antes lee lo nuevo, si no se leyó hace poco.
pub async fn panel(d: &Datos, cuenta_escogida: Option<String>) -> R<PanelVista> {
    let falta = if uso::leido_hace_poco(30) {
        false
    } else {
        uso::poner_al_dia(&d.pool, d.org(), 8)
            .await
            .map_err(texto)?
            .falta
    };
    panel_sin_leer(d, cuenta_escogida, falta).await
}

async fn panel_sin_leer(d: &Datos, cuenta_escogida: Option<String>, falta: bool) -> R<PanelVista> {
    let escogida = cuenta_escogida.filter(|c| !c.is_empty());
    let hecho = async {
        anyhow::Ok(PanelVista {
            panel: uso::panel(
                &d.pool,
                d.org(),
                escogida.as_deref(),
                Local::now().date_naive(),
            )
            .await?,
            cuentas: cuenta::cuentas(&d.pool, d.org()).await?,
            actual: cuenta::de_ahora().map(|c| c.id),
            cuenta: escogida,
            falta,
        })
    };
    hecho.await.map_err(texto)
}

/// 0.4.4 historial: un mes de todo el historial (`AAAA-MM`) de una cuenta (`""` o `None`: todas). Solo la base.
pub async fn mes(d: &Datos, cuenta: Option<String>, mes: &str) -> R<uso::DetalleMes> {
    let escogida = cuenta.filter(|c| !c.is_empty());
    uso::mes(
        &d.pool,
        d.org(),
        escogida.as_deref(),
        mes,
        Local::now().date_naive(),
    )
    .await
    .map_err(texto)
}

/// La línea «Claude» del pie del menú (cada minuto, con los demás estados): solo la base, sin leer archivos.
pub async fn pie(d: &Datos) -> R<Pie> {
    let actual = cuenta::de_ahora().map(|c| c.id);
    let hecho = async {
        uso::guardar_suelto(&d.pool, d.org(), actual.as_deref()).await?;
        let nombre = cuenta::nombre_actual(&d.pool, d.org()).await?;
        uso::pie(&d.pool, d.org(), actual.as_deref(), nombre, Local::now()).await
    };
    hecho.await.map_err(texto)
}

/// Lo de hoy de la cuenta de ahora, para la sección Claude («Hoy: X tokens (≈ US$ Y)»).
pub async fn de_hoy(d: &Datos) -> anyhow::Result<(String, Suma)> {
    let actual = cuenta::de_ahora().map(|c| c.id);
    Ok((
        cuenta::nombre_actual(&d.pool, d.org()).await?,
        uso::de_hoy(&d.pool, d.org(), actual.as_deref()).await?,
    ))
}

/// Mientras BuildDesk está abierto: mira la cuenta y lee el uso nuevo al abrir y cada 5 minutos.
pub async fn vigilar(d: Datos) {
    uso::vigilar(d.pool.clone(), d.org().to_string()).await
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Sin la casa de Claude de pruebas no se lee la de verdad: sin cuenta, la tarjeta lo dice; el nombre se pone
    /// a una cuenta vista y el panel y el pie salen vacíos.
    #[tokio::test]
    async fn la_tarjeta_el_nombre_el_panel_y_el_pie_sin_cuenta_real() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(tmp.path(), |_| {}).await;
        let c = CuentaClaude {
            id: "u1".into(),
            correo: "u1@correo.example".into(),
            organizacion: String::new(),
        };
        cuenta::anotar(&d.pool, d.org(), &c, "oficina")
            .await
            .unwrap();
        let t = poner_nombre(&d, "u1", "Claude de la oficina")
            .await
            .unwrap();
        assert!(
            !t.con_sesion,
            "sin TABLERO_CLAUDE_CASA no hay cuenta de ahora"
        );
        assert_eq!(t.otras[0].nombre, "Claude de la oficina");
        assert!(poner_nombre(&d, "u1", &"x".repeat(80)).await.is_err());
        let p = panel_sin_leer(&d, Some(String::new()), false)
            .await
            .unwrap();
        assert_eq!((p.cuenta, p.panel.hoy.suma.total), (None, 0));
        assert_eq!(p.cuentas.len(), 1);
        let pie = pie(&d).await.unwrap();
        assert_eq!((pie.porcentaje, pie.semana.total), (None, 0));
        assert_eq!(de_hoy(&d).await.unwrap().0, "Claude");
        // 0.4.4 historial: un mes sin nada sale con sus días en cero; un mes mal escrito, error.
        let m = mes(&d, None, "2026-02").await.unwrap();
        assert_eq!((m.dias.len(), m.periodo.suma.total), (28, 0));
        assert!(mes(&d, None, "febrero").await.is_err());
        assert!(p.panel.meses.is_empty());
    }
}
