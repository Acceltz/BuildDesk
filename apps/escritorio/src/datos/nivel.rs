//! 0.4.4 hoy: «Nivel de este remitente» (pedido del usuario: «permiteme cambiar los remitentes de nivel por si se
//! clasificaron mal»). No es una forma nueva de clasificar: es la regla del remitente de siempre (tabla `reglas`, tipo
//! `remitente`, con prioridad y sin contrato; `correo::clasificar` la hace mandar sobre otras del mismo remitente).
//! Al ponerla, además se reclasifican los correos de ese remitente que siguen por hacer (sin leer, leídos o
//! pospuestos); los hechos no se tocan. «Como lo decida BuildDesk» quita la regla y vuelve a clasificar esos correos
//! con las reglas de siempre (leyendo el correo original). Todo se puede deshacer con lo que devuelve
//! [`nivel_remitente`]. Sistema › Etiquetas › Reglas de contrato lista los remitentes con nivel fijo
//! ([`remitentes_con_nivel`]) para quitarlos.

use correo::CarpetaCorreo;
use correo::clasificar::{Contexto, clasificar};
use nucleo::dias_habiles::Calendario;
use serde::{Deserialize, Serialize};

use super::{Datos, R};

/// La razón que se ve en «Por qué está aquí», la misma que pone `correo::clasificar` a lo que llega después.
const RAZON: &str = "regla del remitente";
const NIVELES: [&str; 4] = ["P1", "P2", "P3", "P4"];

/// Un correo al que se le cambió el nivel, con lo que tenía (para deshacer).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CorreoCambiado {
    pub id: String,
    pub antes: Option<String>,
    pub razon_antes: Option<String>,
    pub ahora: Option<String>,
}

/// Lo que cambió al poner el nivel de un remitente. Se devuelve tal cual a [`deshacer_nivel`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CambioNivel {
    pub remitente: String,
    /// El nivel fijo que tenía antes (`None`: lo decidía BuildDesk).
    pub antes: Option<String>,
    /// El nivel puesto (`None`: «Como lo decida BuildDesk»).
    pub nivel: Option<String>,
    pub correos: Vec<CorreoCambiado>,
}

/// Un remitente con nivel fijo, para Sistema.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct RemitenteConNivel {
    pub remitente: String,
    pub nivel: String,
    /// Cuándo se puso (UTC).
    pub desde: String,
}

fn texto(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn normalizar(remitente: &str) -> R<String> {
    let r = remitente.trim().to_lowercase();
    if r.is_empty() || r.chars().any(char::is_whitespace) {
        return Err("Ese correo no tiene un remitente al que ponerle nivel.".into());
    }
    Ok(r)
}

/// El nivel fijo de un remitente (la regla más nueva), si tiene.
async fn nivel_fijo(d: &Datos, remitente: &str) -> R<Option<String>> {
    sqlx::query_scalar(
        "SELECT prioridad FROM reglas
         WHERE organizacion_id = ? AND tipo = 'remitente' AND activa = 1 AND contrato_id IS NULL
           AND prioridad IS NOT NULL AND LOWER(TRIM(valor)) = ?
         ORDER BY creada DESC LIMIT 1",
    )
    .bind(d.org())
    .bind(remitente)
    .fetch_optional(&d.pool)
    .await
    .map_err(texto)
}

/// Deja una sola regla de nivel para el remitente (o ninguna): las de antes quedan apagadas, como «Quitar».
async fn poner_regla(d: &Datos, remitente: &str, nivel: Option<&str>) -> R<()> {
    let mut tx = d.pool.begin_with("BEGIN IMMEDIATE").await.map_err(texto)?;
    sqlx::query(
        "UPDATE reglas SET activa = 0
         WHERE organizacion_id = ? AND tipo = 'remitente' AND activa = 1 AND contrato_id IS NULL
           AND prioridad IS NOT NULL AND LOWER(TRIM(valor)) = ?",
    )
    .bind(d.org())
    .bind(remitente)
    .execute(&mut *tx)
    .await
    .map_err(texto)?;
    if let Some(n) = nivel {
        sqlx::query(
            "INSERT INTO reglas (id, organizacion_id, tipo, valor, contrato_id, prioridad, creada)
             VALUES (?, ?, 'remitente', ?, NULL, ?, ?)",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(d.org())
        .bind(remitente)
        .bind(n)
        .bind(nucleo::base::ahora())
        .execute(&mut *tx)
        .await
        .map_err(texto)?;
    }
    tx.commit().await.map_err(texto)
}

#[derive(sqlx::FromRow)]
struct PorHacer {
    id: String,
    prioridad: Option<String>,
    prioridad_razon: Option<String>,
    ruta_eml: String,
    cuenta: String,
    cuenta_contrato: Option<String>,
    message_id: String,
    remitente: Option<String>,
    remitente_nombre: Option<String>,
    para: Option<String>,
    cc: Option<String>,
    asunto: Option<String>,
    fecha: Option<String>,
    texto: Option<String>,
    hilo: Option<String>,
}

impl PorHacer {
    /// El correo como al llegar: del original si está; si no, de lo guardado en la base (sin adjuntos ni las marcas
    /// de boletín, que solo trae el original).
    fn leido(&self, raiz: &std::path::Path) -> correo::lectura::Leido {
        if let Some(crudo) =
            nucleo::carpeta::dentro(raiz, &self.ruta_eml).and_then(|r| std::fs::read(r).ok())
        {
            return correo::lectura::leer(&crudo);
        }
        let lista = |v: &Option<String>| {
            v.as_deref()
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect()
        };
        let fecha = self
            .fecha
            .as_deref()
            .and_then(|f| chrono::DateTime::parse_from_rfc3339(f).ok())
            .map(|f| f.with_timezone(&chrono::Utc));
        correo::lectura::Leido {
            message_id: self.message_id.clone(),
            remitente: self.remitente.clone(),
            remitente_nombre: self.remitente_nombre.clone(),
            para: lista(&self.para),
            cc: lista(&self.cc),
            asunto: self.asunto.clone(),
            fecha,
            llegada: fecha,
            texto: self.texto.clone().unwrap_or_default(),
            html: None,
            hilo: self.hilo.clone().unwrap_or_else(|| self.message_id.clone()),
            adjuntos: Vec::new(),
            boletin: false,
            automatico: false,
        }
    }
}

/// Pone el nivel de un remitente (`P1`…`P4`) o lo deja en manos de BuildDesk (`None`), y reclasifica sus correos por
/// hacer. Lo que devuelve sirve para deshacerlo.
pub async fn nivel_remitente(d: &Datos, remitente: &str, nivel: Option<&str>) -> R<CambioNivel> {
    let remitente = normalizar(remitente)?;
    let nivel = nivel.filter(|n| !n.is_empty() && *n != "auto");
    if nivel.is_some_and(|n| !NIVELES.contains(&n)) {
        return Err("El nivel es P1, P2, P3, P4 o «Como lo decida BuildDesk».".into());
    }
    let antes = nivel_fijo(d, &remitente).await?;
    poner_regla(d, &remitente, nivel).await?;
    let correos = reclasificar(d, &remitente, nivel).await?;
    Ok(CambioNivel {
        remitente,
        antes,
        nivel: nivel.map(str::to_string),
        correos,
    })
}

/// Cambia el nivel de los correos por hacer del remitente: al puesto o, sin nivel, al que dan las reglas de siempre
/// (con el original del correo; si ya no está, con lo guardado en la base).
async fn reclasificar(d: &Datos, remitente: &str, nivel: Option<&str>) -> R<Vec<CorreoCambiado>> {
    let lista: Vec<PorHacer> = sqlx::query_as(
        "SELECT c.id, c.prioridad, c.prioridad_razon, c.ruta_eml, k.direccion AS cuenta,
                k.contrato_id AS cuenta_contrato, c.message_id, c.remitente, c.remitente_nombre, c.para,
                c.cc, c.asunto, c.fecha, c.texto, c.hilo
         FROM correos c JOIN cuentas_correo k ON k.id = c.cuenta_id
         WHERE c.organizacion_id = ? AND LOWER(TRIM(c.remitente)) = ? AND c.carpeta <> 'enviados'
           AND c.estado <> 'hecho'",
    )
    .bind(d.org())
    .bind(remitente)
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    if lista.is_empty() {
        return Ok(Vec::new());
    }
    // Lo que hace falta para clasificar como al llegar (se usa solo si BuildDesk decide).
    let contratos = nucleo::contratos::lista(&d.pool, d.org())
        .await
        .map_err(texto)?;
    let reglas = correo::cuentas::reglas_activas(&d.pool, d.org())
        .await
        .map_err(texto)?;
    let calendario = Calendario::desde_base(&d.pool, d.org())
        .await
        .map_err(texto)?;
    let sin_directorio = nucleo::directorio::Pistas::default();
    let mut cambios = Vec::new();
    for c in lista {
        let (nueva, razon) = match nivel {
            Some(n) => (Some(n.to_string()), Some(RAZON.to_string())),
            None => {
                let ctx = Contexto {
                    cuenta_direccion: &c.cuenta,
                    cuenta_contrato: c.cuenta_contrato.as_deref(),
                    contratos: &contratos,
                    reglas: &reglas,
                    // Solo cambia el nivel: el contrato no se mira aquí.
                    directorio: &sin_directorio,
                    palabras_p1: &d.config.correo.palabras_p1,
                    palabras_p2: &d.config.correo.palabras_p2,
                    calendario: &calendario,
                };
                let x = clasificar(&c.leido(d.carpeta.raiz()), CarpetaCorreo::Recibidos, &ctx);
                (x.prioridad.map(str::to_string), x.prioridad_razon)
            }
        };
        if nueva.is_none() || (nueva == c.prioridad && razon == c.prioridad_razon) {
            continue;
        }
        sqlx::query("UPDATE correos SET prioridad = ?, prioridad_razon = ? WHERE id = ?")
            .bind(&nueva)
            .bind(&razon)
            .bind(&c.id)
            .execute(&d.pool)
            .await
            .map_err(texto)?;
        cambios.push(CorreoCambiado {
            id: c.id,
            antes: c.prioridad,
            razon_antes: c.prioridad_razon,
            ahora: nueva,
        });
    }
    Ok(cambios)
}

/// «Deshacer»: vuelve la regla a como estaba y a cada correo el nivel que tenía (solo si nadie le cambió el nivel
/// después). Si el nivel del remitente ya se cambió otra vez, no hace nada y lo dice. Devuelve cuántos correos volvieron.
pub async fn deshacer_nivel(d: &Datos, cambio: &CambioNivel) -> R<u64> {
    let remitente = normalizar(&cambio.remitente)?;
    if nivel_fijo(d, &remitente).await? != cambio.nivel {
        return Err("El nivel de ese remitente ya se cambió otra vez: no se deshizo nada.".into());
    }
    if cambio
        .antes
        .as_deref()
        .is_some_and(|n| !NIVELES.contains(&n))
    {
        return Err("El nivel es P1, P2, P3 o P4.".into());
    }
    poner_regla(d, &remitente, cambio.antes.as_deref()).await?;
    let mut n = 0;
    for c in &cambio.correos {
        n += sqlx::query(
            "UPDATE correos SET prioridad = ?, prioridad_razon = ?
             WHERE organizacion_id = ? AND id = ? AND prioridad IS ? AND LOWER(TRIM(remitente)) = ?",
        )
        .bind(&c.antes)
        .bind(&c.razon_antes)
        .bind(d.org())
        .bind(&c.id)
        .bind(&c.ahora)
        .bind(&remitente)
        .execute(&d.pool)
        .await
        .map_err(texto)?
        .rows_affected();
    }
    Ok(n)
}

/// Los remitentes con nivel fijo (para Sistema, donde se quitan con `nivel_remitente(…, None)`).
pub async fn remitentes_con_nivel(d: &Datos) -> R<Vec<RemitenteConNivel>> {
    sqlx::query_as(
        "SELECT LOWER(TRIM(valor)) AS remitente, prioridad AS nivel, MAX(creada) AS desde FROM reglas
         WHERE organizacion_id = ? AND tipo = 'remitente' AND activa = 1 AND contrato_id IS NULL
           AND prioridad IS NOT NULL
         GROUP BY LOWER(TRIM(valor)) ORDER BY remitente",
    )
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Un correo de prueba en la carpeta (con su original) y en la base.
    async fn correo_de(d: &Datos, id: &str, de: &str, asunto: &str, prio: &str, estado: &str) {
        let ruta = format!("correo/prueba/{id}.eml");
        let crudo = format!(
            "From: {de}\r\nTo: obra@propia.example\r\nSubject: {asunto}\r\n\
             Date: Mon, 14 Dec 2026 09:00:00 -0500\r\nMessage-ID: <{id}@x.example>\r\n\r\nBuenos días\r\n"
        );
        d.carpeta.escribir(&ruta, crudo.as_bytes()).unwrap();
        sqlx::query(
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha,
                 ruta_eml, hilo, prioridad, prioridad_razon, origen, estado, creado)
             VALUES (?, ?, 'cu1', ?, 'recibidos', ?, ?, '2026-12-14T14:00:00Z', ?, ?, ?, 'ninguna regla aplica',
                     'persona', ?, 'x')",
        )
        .bind(id)
        .bind(d.org())
        .bind(id)
        .bind(de)
        .bind(asunto)
        .bind(&ruta)
        .bind(id)
        .bind(prio)
        .bind(estado)
        .execute(&d.pool)
        .await
        .unwrap();
    }

    async fn nivel_de(d: &Datos, id: &str) -> (String, String) {
        sqlx::query_as("SELECT prioridad, prioridad_razon FROM correos WHERE id = ?")
            .bind(id)
            .fetch_one(&d.pool)
            .await
            .unwrap()
    }

    /// Poner el nivel deja una regla y reclasifica lo por hacer (no lo hecho ni a otros remitentes); lo que llega
    /// después sale con ese nivel; cambiarlo otra vez deja una sola regla; «Deshacer» vuelve todo; «Como lo decida
    /// BuildDesk» quita la regla y vuelve a clasificar con las reglas de siempre (leyendo el original).
    #[tokio::test]
    async fn el_nivel_de_un_remitente_se_pone_se_deshace_y_se_quita() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        d.sql(
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?, 'obra@propia.example', 'imap', 'correo-x', 'x')",
        )
        .await;
        correo_de(&d, "a1", "Ana@Tienda.example", "Ofertas", "P3", "nuevo").await;
        correo_de(&d, "a2", "ana@tienda.example", "Más ofertas", "P3", "leido").await;
        correo_de(&d, "a3", "ana@tienda.example", "Viejo", "P3", "hecho").await;
        correo_de(&d, "b1", "otro@tienda.example", "Otro", "P3", "nuevo").await;

        let cambio = nivel_remitente(&d, " ANA@tienda.example ", Some("P4"))
            .await
            .unwrap();
        assert_eq!(cambio.remitente, "ana@tienda.example");
        assert_eq!(
            (cambio.antes.as_deref(), cambio.nivel.as_deref()),
            (None, Some("P4"))
        );
        let mut ids: Vec<_> = cambio.correos.iter().map(|c| c.id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["a1", "a2"], "solo lo por hacer de ese remitente");
        assert_eq!(nivel_de(&d, "a1").await, ("P4".into(), RAZON.into()));
        assert_eq!(nivel_de(&d, "a3").await.0, "P3", "lo hecho no se toca");
        assert_eq!(nivel_de(&d, "b1").await.0, "P3");
        let lista = remitentes_con_nivel(&d).await.unwrap();
        assert_eq!(lista.len(), 1);
        assert_eq!(
            (lista[0].remitente.as_str(), lista[0].nivel.as_str()),
            ("ana@tienda.example", "P4")
        );
        // Lo que llegue después: la regla vale para clasificar.
        let reglas = correo::cuentas::reglas_activas(&d.pool, d.org())
            .await
            .unwrap();
        assert!(reglas.iter().any(|r| r.tipo == "remitente"
            && r.valor == "ana@tienda.example"
            && r.prioridad.as_deref() == Some("P4")));

        // Cambiarlo otra vez: una sola regla, y lo de antes queda para deshacer.
        let otra = nivel_remitente(&d, "ana@tienda.example", Some("P2"))
            .await
            .unwrap();
        assert_eq!(otra.antes.as_deref(), Some("P4"));
        assert_eq!(remitentes_con_nivel(&d).await.unwrap()[0].nivel, "P2");
        // El primer cambio ya no se puede deshacer (el nivel cambió después).
        assert!(deshacer_nivel(&d, &cambio).await.is_err());
        // Deshacer el segundo: vuelve a P4.
        assert_eq!(deshacer_nivel(&d, &otra).await.unwrap(), 2);
        assert_eq!(nivel_de(&d, "a2").await, ("P4".into(), RAZON.into()));
        assert_eq!(remitentes_con_nivel(&d).await.unwrap()[0].nivel, "P4");
        // Y el primero, ahora sí: sin regla y con lo de antes.
        assert_eq!(deshacer_nivel(&d, &cambio).await.unwrap(), 2);
        assert_eq!(
            nivel_de(&d, "a1").await,
            ("P3".into(), "ninguna regla aplica".into())
        );
        assert!(remitentes_con_nivel(&d).await.unwrap().is_empty());

        // «Como lo decida BuildDesk»: quita la regla y vuelve a clasificar leyendo el original (y, si el original ya
        // no está, con lo guardado en la base).
        nivel_remitente(&d, "ana@tienda.example", Some("P1"))
            .await
            .unwrap();
        std::fs::remove_file(d.carpeta.raiz().join("correo/prueba/a2.eml")).unwrap();
        let auto = nivel_remitente(&d, "ana@tienda.example", None)
            .await
            .unwrap();
        assert_eq!(
            (auto.antes.as_deref(), auto.nivel.as_deref()),
            (Some("P1"), None)
        );
        assert!(remitentes_con_nivel(&d).await.unwrap().is_empty());
        assert_eq!(
            nivel_de(&d, "a1").await,
            ("P3".into(), "ninguna regla aplica".into()),
            "las reglas de siempre"
        );
        assert_eq!(
            nivel_de(&d, "a2").await,
            ("P3".into(), "ninguna regla aplica".into()),
            "sin el original, con lo de la base"
        );
        // Deshacer «Como lo decida BuildDesk» vuelve a poner P1.
        deshacer_nivel(&d, &auto).await.unwrap();
        assert_eq!(nivel_de(&d, "a1").await.0, "P1");

        // Lo que no vale.
        assert!(
            nivel_remitente(&d, "ana@tienda.example", Some("P5"))
                .await
                .is_err()
        );
        assert!(nivel_remitente(&d, "  ", Some("P1")).await.is_err());
    }
    /// 0.4.4: lo mismo pedido a Claude (acción `correos` con `nivel_remitente`, directa desde BuildDesk): una regla
    /// por remitente aunque nombre dos correos suyos, y «Deshacer» la quita y devuelve sus niveles. «descartado»
    /// saca el correo de Hoy y «Deshacer» lo devuelve.
    #[tokio::test]
    async fn claude_pone_el_nivel_del_remitente_y_descarta_con_deshacer() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        d.sql(
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?, 'obra@propia.example', 'imap', 'correo-x', 'x')",
        )
        .await;
        correo_de(&d, "a1", "ana@tienda.example", "Ofertas", "P3", "nuevo").await;
        correo_de(&d, "a2", "ana@tienda.example", "Más ofertas", "P3", "nuevo").await;
        correo_de(&d, "b1", "otro@tienda.example", "Otro", "P2", "nuevo").await;
        let hacer = |datos: serde_json::Value| {
            let d = &d;
            async move {
                let id =
                    tablero::acciones::dejar_como(&d.pool, d.org(), "correos", &datos, &[], true)
                        .await
                        .unwrap();
                let hechas = super::super::acciones::hacer_directas(d).await.unwrap();
                assert_eq!(hechas.len(), 1);
                assert_eq!(hechas[0].accion.estado, "hecha", "{:?}", hechas[0].accion);
                id
            }
        };
        let nivel = hacer(serde_json::json!(
            {"correos": ["a1", "a2"], "cambio": "nivel_remitente", "nivel": "P4"}
        ))
        .await;
        assert_eq!(nivel_de(&d, "a1").await.0, "P4");
        assert_eq!(nivel_de(&d, "a2").await.0, "P4");
        assert_eq!(remitentes_con_nivel(&d).await.unwrap().len(), 1);
        super::super::acciones::deshacer(&d, &nivel).await.unwrap();
        assert_eq!(nivel_de(&d, "a1").await.0, "P3");
        assert_eq!(nivel_de(&d, "a2").await.0, "P3");
        assert!(remitentes_con_nivel(&d).await.unwrap().is_empty());

        let marca = || async {
            tablero::asistente::pendientes::esperando::marca(&d.pool, d.org(), "correo", "b1")
                .await
                .unwrap()
                .map(|m| m.0)
        };
        let descarte = hacer(serde_json::json!({"correos": ["b1"], "cambio": "descartado"})).await;
        assert_eq!(marca().await.as_deref(), Some("descartado"));
        super::super::acciones::deshacer(&d, &descarte)
            .await
            .unwrap();
        assert_eq!(marca().await, None);
    }
}
