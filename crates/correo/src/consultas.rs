//! Consultas de solo lectura para los comandos (`builddesk-consola correo lista`, `builddesk-consola preguntas`) y la app.

use sqlx::{FromRow, SqlitePool};

use crate::Resultado;

#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct FilaCorreo {
    pub id: String,
    pub fecha: Option<String>,
    pub carpeta: String,
    pub cuenta: String,
    pub contrato: Option<String>,
    pub contrato_razon: Option<String>,
    pub prioridad: Option<String>,
    pub prioridad_razon: Option<String>,
    /// persona, automatico o boletin.
    pub origen: String,
    pub remitente: Option<String>,
    pub remitente_nombre: Option<String>,
    pub asunto: Option<String>,
    /// El comienzo del texto, para la lista.
    pub inicio: Option<String>,
    pub vence: Option<String>,
    pub adjuntos: i64,
    pub enlace_web: Option<String>,
    pub ruta_eml: String,
    /// Sus etiquetas, separadas por coma.
    pub etiquetas: Option<String>,
    /// Quién del equipo lo tiene a cargo (su nombre).
    pub a_cargo: Option<String>,
    /// nuevo, leido o hecho.
    pub estado: String,
    /// Todavía pregunta de qué contrato es.
    pub pregunta: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Filtro {
    pub contrato: Option<String>,
    pub cuenta: Option<String>,
    pub prioridad: Option<String>,
    /// persona, automatico o boletin.
    pub origen: Option<String>,
    /// Id de una etiqueta.
    pub etiqueta: Option<String>,
    /// Id de la persona del equipo que lo tiene a cargo.
    pub a_cargo: Option<String>,
    /// Qué hacer con los recibidos marcados como hechos (por defecto, no salen).
    pub hechos: Hechos,
    /// Solo lo de hoy (pantalla «Hoy»): lo urgente de personas desde esta fecha (P1 y P2) y lo que tiene un
    /// plazo que vence hasta este día (AAAA-MM-DD), aunque sea más viejo.
    pub para_hoy: Option<(String, String)>,
    /// Versión 0.4.0 (Correo › Bandeja): solo estos niveles, separados por coma («P1,P2»). Lo enviado (sin nivel)
    /// pasa siempre; para verlo solo, `vista = "enviados"`.
    pub prioridades: Option<String>,
    /// Versión 0.4.0: una de las vistas de arriba de la bandeja que no es un campo de los de antes: «plazo» (con un
    /// plazo abierto), «sin_contrato» (falta decir de qué contrato es) o «enviados».
    pub vista: Option<String>,
    pub limite: i64,
}

/// «Hecho» es una marca de los recibidos (columna `estado`), no una etiqueta guardada: la lista de correo la muestra
/// como una etiqueta más (n.º 420) y la usa de filtro.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Hechos {
    /// Todo menos los recibidos hechos (lo enviado sí): Hoy y `builddesk-consola correo lista`.
    #[default]
    Fuera,
    /// Todos, hechos o no (la lista de correo).
    Todos,
    /// Solo los recibidos hechos (etiqueta «Hecho»).
    Solo,
    /// Solo los recibidos que no están hechos («Por hacer»).
    PorHacer,
}

/// Versión 0.4.1: las condiciones que comparten la lista y los números de la bandeja (el correo es `c` y su plazo
/// `p`), para que cada número cuente lo mismo que muestra su vista. «Todavía pregunta de qué contrato es».
#[macro_export]
macro_rules! sql_pregunta_abierta {
    () => {
        "EXISTS (SELECT 1 FROM preguntas q WHERE q.organizacion_id = c.organizacion_id
                   AND q.objeto_tipo = 'correo' AND q.objeto_id = c.id AND q.estado = 'abierta')"
    };
}

/// Un plazo abierto (por revisar o confirmado).
#[macro_export]
macro_rules! sql_plazo_vigente {
    () => {
        "(p.vence IS NOT NULL AND p.estado IN ('por_revisar', 'confirmado'))"
    };
}

/// Lo recibido que falta por hacer («Por hacer»).
#[macro_export]
macro_rules! sql_por_hacer {
    () => {
        "(c.carpeta = 'recibidos' AND c.estado <> 'hecho')"
    };
}

/// Las columnas de una `FilaCorreo` (el correo es `c`); van con `uniones_correo!`. Una sola copia para la lista y
/// para abrir uno desde el resumen del día.
macro_rules! fila_correo {
    () => {
        concat!("SELECT c.id, c.fecha, c.carpeta, cu.direccion AS cuenta, ct.codigo AS contrato, c.contrato_razon,
                c.prioridad, c.prioridad_razon, c.origen, c.remitente, c.remitente_nombre, c.asunto,
                SUBSTR(c.texto, 1, 200) AS inicio, p.vence,
                (SELECT COUNT(*) FROM adjuntos a WHERE a.correo_id = c.id) AS adjuntos,
                c.enlace_web, c.ruta_eml,
                (SELECT GROUP_CONCAT(COALESCE(m.nombre || ' › ', '') || e.nombre, ', ')
                  FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id LEFT JOIN etiquetas m ON m.id = e.madre_id
                  WHERE x.organizacion_id = c.organizacion_id AND x.objeto_tipo = 'correo'
                    AND x.objeto_id = c.id) AS etiquetas,
                (SELECT nombre FROM personas WHERE id = c.a_cargo) AS a_cargo, c.estado, ",
        $crate::sql_pregunta_abierta!(),
        " AS pregunta")
    };
}

macro_rules! uniones_correo {
    () => {
        " JOIN cuentas_correo cu ON cu.id = c.cuenta_id
         LEFT JOIN contratos ct ON ct.id = c.contrato_id
         LEFT JOIN plazos p ON p.id = c.plazo_id "
    };
}

/// Un correo de trabajo (por la vista de Claude: sin la etiqueta Personal), como fila de la lista. Para abrir el de
/// un punto del resumen del día (paso 4.7b); `None` si ya no está o ya no es de trabajo.
pub async fn de_trabajo(pool: &SqlitePool, org: &str, id: &str) -> Resultado<Option<FilaCorreo>> {
    Ok(sqlx::query_as(concat!(
        fila_correo!(),
        " FROM claude_correos c ",
        uniones_correo!(),
        " WHERE c.organizacion_id = ? AND c.id = ?"
    ))
    .bind(org)
    .bind(id)
    .fetch_optional(pool)
    .await?)
}

pub async fn correos(pool: &SqlitePool, org: &str, f: &Filtro) -> Resultado<Vec<FilaCorreo>> {
    Ok(sqlx::query_as(concat!(
        // Primero se escogen los correos (solo con el índice por fecha) y después se arman sus filas: así las
        // columnas de cada fila no se calculan para toda la tabla (prueba de carga, n.º 145).
        "WITH sel AS (
         SELECT c.id
         FROM correos c
            JOIN cuentas_correo cu ON cu.id = c.cuenta_id
            LEFT JOIN contratos ct ON ct.id = c.contrato_id
            LEFT JOIN plazos p ON p.id = c.plazo_id
            WHERE c.organizacion_id = ?
              AND (? IS NULL OR UPPER(ct.codigo) = UPPER(?))
              AND (? IS NULL OR cu.direccion = LOWER(?))
              AND (? IS NULL OR c.prioridad = UPPER(?))
              AND (? IS NULL OR c.origen = ?)
              AND (? IS NULL OR EXISTS (SELECT 1 FROM etiquetados_con_madre x WHERE x.organizacion_id = c.organizacion_id
                                          AND x.etiqueta_id = ? AND x.objeto_tipo = 'correo' AND x.objeto_id = c.id))
              AND (? IS NULL OR c.a_cargo = ?)
              AND (? IS NULL OR (c.carpeta = 'recibidos' AND c.origen = 'persona'
                   AND ((c.prioridad IN ('P1', 'P2') AND c.fecha >= ?)
                        OR (p.vence <= ? AND ",
        sql_plazo_vigente!(),
        "))))
              AND (CASE ? WHEN 1 THEN 1
                          WHEN 2 THEN c.carpeta = 'recibidos' AND c.estado = 'hecho'
                          WHEN 3 THEN ",
        sql_por_hacer!(),
        "
                          ELSE c.carpeta <> 'recibidos' OR c.estado <> 'hecho' END)
              AND (? IS NULL OR c.prioridad IS NULL OR INSTR(',' || ? || ',', ',' || c.prioridad || ',') > 0)
              AND (CASE ? WHEN 'plazo' THEN ",
        sql_plazo_vigente!(),
        "
                          WHEN 'sin_contrato' THEN ",
        sql_pregunta_abierta!(),
        "
                          WHEN 'enviados' THEN c.carpeta <> 'recibidos'
                          ELSE 1 END)
         ORDER BY c.fecha DESC
         LIMIT ?)
         ",
        fila_correo!(),
        " FROM sel JOIN correos c ON c.id = sel.id ",
        uniones_correo!(),
        " ORDER BY c.fecha DESC"
    ))
    .bind(org)
    .bind(&f.contrato)
    .bind(&f.contrato)
    .bind(&f.cuenta)
    .bind(&f.cuenta)
    .bind(&f.prioridad)
    .bind(&f.prioridad)
    .bind(&f.origen)
    .bind(&f.origen)
    .bind(&f.etiqueta)
    .bind(&f.etiqueta)
    .bind(&f.a_cargo)
    .bind(&f.a_cargo)
    .bind(f.para_hoy.as_ref().map(|h| &h.0))
    .bind(f.para_hoy.as_ref().map(|h| &h.0))
    .bind(f.para_hoy.as_ref().map(|h| &h.1))
    .bind(match f.hechos {
        Hechos::Fuera => 0,
        Hechos::Todos => 1,
        Hechos::Solo => 2,
        Hechos::PorHacer => 3,
    })
    .bind(&f.prioridades)
    .bind(&f.prioridades)
    .bind(&f.vista)
    .bind(f.limite)
    .fetch_all(pool)
    .await?)
}

/// Lo que muestra la app al abrir un correo.
#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct Detalle {
    pub para: Option<String>,
    pub cc: Option<String>,
    pub texto: Option<String>,
    /// Id de la persona del equipo que lo tiene a cargo.
    pub a_cargo: Option<String>,
    /// La nota del usuario.
    pub nota: Option<String>,
}

#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct FilaAdjunto {
    pub nombre: String,
    pub tamano: i64,
    /// Relativa a la carpeta de datos.
    pub ruta: String,
}

/// El texto completo y los adjuntos de un correo (`None` si no existe).
pub async fn detalle(
    pool: &SqlitePool,
    org: &str,
    id: &str,
) -> Resultado<Option<(Detalle, Vec<FilaAdjunto>)>> {
    let Some(d) = sqlx::query_as(
        "SELECT para, cc, texto, a_cargo, nota FROM correos WHERE organizacion_id = ? AND id = ?",
    )
    .bind(org)
    .bind(id)
    .fetch_optional(pool)
    .await?
    else {
        return Ok(None);
    };
    let adjuntos = sqlx::query_as(
        "SELECT nombre, tamano, ruta FROM adjuntos WHERE correo_id = ? ORDER BY nombre",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    Ok(Some((d, adjuntos)))
}

/// Cuántos correos tiene cada cuenta.
pub async fn correos_por_cuenta(pool: &SqlitePool, cuenta_id: &str) -> Resultado<i64> {
    Ok(
        sqlx::query_scalar("SELECT COUNT(*) FROM correo_copias WHERE cuenta_id = ?")
            .bind(cuenta_id)
            .fetch_one(pool)
            .await?,
    )
}

#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct FilaPregunta {
    pub creada: String,
    pub texto: String,
    pub opciones: Option<String>,
}

pub async fn preguntas_abiertas(pool: &SqlitePool, org: &str) -> Resultado<Vec<FilaPregunta>> {
    Ok(sqlx::query_as(
        "SELECT creada, texto, opciones FROM preguntas WHERE organizacion_id = ? AND estado = 'abierta' ORDER BY creada",
    )
    .bind(org)
    .fetch_all(pool)
    .await?)
}
