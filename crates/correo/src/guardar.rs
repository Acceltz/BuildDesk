//! Guardar un correo: el .eml y los adjuntos en la carpeta de datos, los campos en la base.
//! Un correo se guarda una sola vez por su Message-ID, aunque esté en dos buzones propios.

use nucleo::base::ahora;
use nucleo::carpeta::{Carpeta, invisible, nombre_seguro};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use sqlx::SqlitePool;

use crate::clasificar::{Clasificacion, Contexto, clasificar, colombia};
use crate::cuentas::Cuenta;
use crate::lectura::{Leido, huella, leer};
use crate::{CarpetaCorreo, Error, Mensaje, Resultado};

/// Qué pasó con un mensaje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guardado {
    /// Correo nuevo: archivos y fila en la base.
    Nuevo,
    /// Ya estaba (de otra cuenta propia o de otra carpeta): solo se anotó dónde más está.
    Copia,
    /// Ya estaba guardado desde esta misma cuenta y carpeta.
    YaEstaba,
}

/// Dónde se guarda.
pub struct Destino<'a> {
    pub pool: &'a SqlitePool,
    pub datos: &'a Carpeta,
    pub org: &'a str,
}

/// Lo que ya está guardado desde una cuenta, para no volver a bajarlo (al marcar leído en Outlook, Microsoft lo
/// vuelve a listar; al reiniciarse una carpeta IMAP cambian todos los UID). 4.4b, punto 16.
pub struct Guardados<'a> {
    pub pool: &'a SqlitePool,
    pub org: &'a str,
    pub cuenta_id: &'a str,
}

impl Guardados<'_> {
    /// ¿Ya está guardado ese Message-ID (con o sin «<>») desde esta cuenta? También cuenta como guardado uno que el
    /// usuario borró suelto (paso 4.5i): no se vuelve a bajar.
    pub async fn tiene(&self, message_id: &str) -> Resultado<bool> {
        let id = crate::lectura::limpiar_id(message_id);
        if id.is_empty() {
            return Ok(false);
        }
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM correos c JOIN correo_copias k ON k.correo_id = c.id
                            WHERE c.organizacion_id = ?1 AND c.message_id = ?2 AND k.cuenta_id = ?3)
                 OR EXISTS (SELECT 1 FROM correos_borrados WHERE organizacion_id = ?1 AND huella = ?4)",
        )
        .bind(self.org)
        .bind(&id)
        .bind(self.cuenta_id)
        .bind(huella_de_borrado(&id))
        .fetch_one(self.pool)
        .await?)
    }
}

/// Paso 4.5i: lo que queda de un correo borrado suelto (`correos_borrados`), para no volver a bajarlo: el SHA-256
/// de su Message-ID (sin «<>»), nada legible.
pub fn huella_de_borrado(message_id: &str) -> String {
    huella(crate::lectura::limpiar_id(message_id).as_bytes())
}

async fn borrado(d: &Destino<'_>, message_id: &str) -> Resultado<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM correos_borrados WHERE organizacion_id = ? AND huella = ?)",
    )
    .bind(d.org)
    .bind(huella_de_borrado(message_id))
    .fetch_one(d.pool)
    .await?)
}

/// Nombre de carpeta seguro para una cuenta (la dirección sin caracteres raros).
pub fn carpeta_de_cuenta(direccion: &str) -> String {
    direccion
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '@') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Largo máximo del nombre de un adjunto en unidades de UTF-16 (como cuenta Windows), con espacio para el
/// número que se le antepone si se repite.
const LARGO_ADJUNTO: usize = 120;

/// Nombre del archivo de un adjunto: sin caracteres invisibles, seguro para Windows y, si es muy largo, cortado
/// por el nombre y no por la extensión (que el archivo siga abriendo con su programa).
fn nombre_de_adjunto(original: &str, respaldo: &str) -> String {
    let visible: String = original.chars().filter(|c| !invisible(*c)).collect();
    let visible = match visible.rsplit_once('.') {
        Some((nombre, ext))
            if visible.encode_utf16().count() > LARGO_ADJUNTO
                && !ext.trim().is_empty()
                && ext.chars().count() <= 10 =>
        {
            let mut largo = ext.encode_utf16().count() + 1;
            let corto: String = nombre
                .chars()
                .take_while(|c| {
                    largo += c.len_utf16();
                    largo <= LARGO_ADJUNTO
                })
                .collect();
            format!("{}.{ext}", corto.trim_end_matches(['.', ' ']))
        }
        _ => visible,
    };
    nombre_seguro(&visible, respaldo)
}

/// Enlace de Gmail que busca el correo por su Message-ID (sirve sin volver a iniciar sesión).
fn enlace_gmail(cuenta: &Cuenta, message_id: &str) -> Option<String> {
    (cuenta.proveedor == "gmail" && !message_id.starts_with("sin-id-")).then(|| {
        format!(
            "https://mail.google.com/mail/u/{}/#search/rfc822msgid%3A{}",
            cuenta.direccion,
            utf8_percent_encode(message_id, NON_ALPHANUMERIC)
        )
    })
}

/// Guarda un mensaje de `cuenta`. Se puede llamar dos veces con el mismo mensaje sin duplicar nada.
pub async fn guardar(
    destino: &Destino<'_>,
    cuenta: &Cuenta,
    carpeta: CarpetaCorreo,
    mensaje: &Mensaje,
    ctx: &Contexto<'_>,
) -> Resultado<Guardado> {
    let leido = leer(&mensaje.crudo).sin_fecha_futura(chrono::Utc::now());
    // Borrado suelto por el usuario: no vuelve (paso 4.5i).
    if borrado(destino, &leido.message_id).await? {
        return Ok(Guardado::YaEstaba);
    }
    // Lo archivado se guarda como recibido, salvo lo que escribió la misma cuenta (también se archiva lo enviado).
    let carpeta = match carpeta {
        CarpetaCorreo::Archivo
            if leido
                .remitente
                .as_deref()
                .is_some_and(|r| r.trim().eq_ignore_ascii_case(cuenta.direccion.trim())) =>
        {
            CarpetaCorreo::Enviados
        }
        CarpetaCorreo::Archivo => CarpetaCorreo::Recibidos,
        otra => otra,
    };
    let enlace = mensaje
        .enlace_web
        .clone()
        .or_else(|| enlace_gmail(cuenta, &leido.message_id));

    // Dos tandas: si otra cuenta guardó el mismo correo en el mismo instante, la segunda lo ve como copia.
    for _ in 0..2 {
        if let Some(r) = como_copia(
            destino,
            cuenta,
            carpeta,
            mensaje,
            &leido,
            enlace.as_deref(),
            ctx,
        )
        .await?
        {
            return Ok(r);
        }
        match nuevo(
            destino,
            cuenta,
            carpeta,
            mensaje,
            &leido,
            enlace.as_deref(),
            ctx,
        )
        .await
        {
            Err(Error::Base(e))
                if e.as_database_error()
                    .is_some_and(|d| d.is_unique_violation()) =>
            {
                continue;
            }
            otro => return otro,
        }
    }
    Err(Error::Config(format!(
        "no se pudo guardar el correo {}",
        leido.message_id
    )))
}

async fn como_copia(
    d: &Destino<'_>,
    cuenta: &Cuenta,
    carpeta: CarpetaCorreo,
    mensaje: &Mensaje,
    leido: &Leido,
    enlace: Option<&str>,
    ctx: &Contexto<'_>,
) -> Resultado<Option<Guardado>> {
    let existente: Option<(String, String, String)> = sqlx::query_as(
        "SELECT id, carpeta, cuenta_id FROM correos WHERE organizacion_id = ? AND message_id = ?",
    )
    .bind(d.org)
    .bind(&leido.message_id)
    .fetch_optional(d.pool)
    .await?;
    let Some((correo_id, carpeta_antes, cuenta_antes)) = existente else {
        return Ok(None);
    };

    // IMMEDIATE: toma el turno de escribir al empezar y, si otro escribe (la pantalla, otra cuenta), espera. Con un
    // BEGIN normal, el INSERT en correos (que por su disparador también escribe en el buscador) fallaba enseguida
    // con «database is locked» y la revisión entera se caía.
    let mut tx = d.pool.begin_with("BEGIN IMMEDIATE").await?;
    let nueva = sqlx::query(
        "INSERT INTO correo_copias (correo_id, organizacion_id, cuenta_id, carpeta, id_servidor, enlace_web, creada)
         VALUES (?, ?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
    )
    .bind(&correo_id)
    .bind(d.org)
    .bind(&cuenta.id)
    .bind(carpeta.como_texto())
    .bind(&mensaje.id_servidor)
    .bind(enlace)
    .bind(ahora())
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;

    // Salió de una cuenta propia y llegó a otra: el nivel y el plazo son del lado que lo recibe.
    if nueva
        && carpeta_antes == "enviados"
        && carpeta == CarpetaCorreo::Recibidos
        && cuenta_antes != cuenta.id
    {
        let c = clasificar(leido, carpeta, ctx);
        let plazo_id = insertar_plazo(&mut tx, d.org, &correo_id, &c).await?;
        sqlx::query(
            "UPDATE correos SET cuenta_id = ?, carpeta = 'recibidos', contrato_id = ?, contrato_razon = ?,
                 prioridad = ?, prioridad_razon = ?, plazo_id = ?, estado = ?, enlace_web = COALESCE(?, enlace_web)
             WHERE id = ?",
        )
        .bind(&cuenta.id)
        .bind(&c.contrato_id)
        .bind(&c.contrato_razon)
        .bind(c.prioridad)
        .bind(&c.prioridad_razon)
        .bind(plazo_id)
        .bind(c.estado)
        .bind(enlace)
        .bind(&correo_id)
        .execute(&mut *tx)
        .await?;
        insertar_pregunta(&mut tx, d.org, &correo_id, &c).await?;
    }
    tx.commit().await?;
    Ok(Some(if nueva {
        Guardado::Copia
    } else {
        Guardado::YaEstaba
    }))
}

async fn nuevo(
    d: &Destino<'_>,
    cuenta: &Cuenta,
    carpeta: CarpetaCorreo,
    mensaje: &Mensaje,
    leido: &Leido,
    enlace: Option<&str>,
    ctx: &Contexto<'_>,
) -> Resultado<Guardado> {
    let dia = leido
        .fecha
        .unwrap_or_else(chrono::Utc::now)
        .with_timezone(&colombia())
        .date_naive();
    let cuenta_dir = carpeta_de_cuenta(&cuenta.direccion);
    let mes = dia.format("%Y-%m");
    let corto = &huella(leido.message_id.as_bytes())[..16];

    // Archivos primero: si algo falla después, la próxima lectura los vuelve a escribir igual.
    let ruta_eml = format!(
        "correo/{cuenta_dir}/{mes}/{}_{corto}.eml",
        dia.format("%Y-%m-%d")
    );
    d.datos.escribir(&ruta_eml, &mensaje.crudo)?;
    let mut adjuntos = Vec::new();
    let mut usados: Vec<String> = Vec::new();
    for (i, a) in leido.adjuntos.iter().enumerate() {
        let base = nombre_de_adjunto(&a.nombre, &format!("adjunto-{}", i + 1));
        let mut nombre = base.clone();
        // Windows no distingue mayúsculas: «Acta.pdf» y «acta.pdf» serían el mismo archivo.
        let mut n = i + 1;
        while usados.contains(&nombre.to_lowercase()) {
            nombre = format!("{n}-{base}");
            n += 1;
        }
        usados.push(nombre.to_lowercase());
        // El mismo archivo en otro correo (una firma, un formato que circula) se guarda una sola vez.
        let igual: Option<String> = sqlx::query_scalar(
            "SELECT ruta FROM adjuntos WHERE organizacion_id = ? AND huella = ? LIMIT 1",
        )
        .bind(d.org)
        .bind(huella(&a.contenido))
        .fetch_optional(d.pool)
        .await?;
        let ruta = match igual.filter(|r| d.datos.raiz().join(r).is_file()) {
            Some(r) => r,
            None => {
                let ruta = format!("adjuntos/{cuenta_dir}/{mes}/{corto}/{nombre}");
                d.datos.escribir(&ruta, &a.contenido)?;
                ruta
            }
        };
        adjuntos.push((a, nombre, ruta));
    }

    let c = clasificar(leido, carpeta, ctx);
    let correo_id = uuid::Uuid::new_v4().to_string();
    // IMMEDIATE: ver `como_copia`.
    let mut tx = d.pool.begin_with("BEGIN IMMEDIATE").await?;
    let plazo_id = insertar_plazo(&mut tx, d.org, &correo_id, &c).await?;
    sqlx::query(
        "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, remitente_nombre,
             para, cc, asunto, fecha, texto, ruta_eml, enlace_web, hilo, contrato_id, contrato_razon,
             prioridad, prioridad_razon, plazo_id, estado, origen, creado, html)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&correo_id)
    .bind(d.org)
    .bind(&cuenta.id)
    .bind(&leido.message_id)
    .bind(carpeta.como_texto())
    .bind(&leido.remitente)
    .bind(&leido.remitente_nombre)
    .bind(leido.para.join(", "))
    .bind(leido.cc.join(", "))
    .bind(&leido.asunto)
    .bind(leido.fecha.map(|f| f.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)))
    .bind(&leido.texto)
    .bind(&ruta_eml)
    .bind(enlace)
    .bind(&leido.hilo)
    .bind(&c.contrato_id)
    .bind(&c.contrato_razon)
    .bind(c.prioridad)
    .bind(&c.prioridad_razon)
    .bind(&plazo_id)
    .bind(c.estado)
    .bind(leido.origen())
    .bind(ahora())
    // Versión 3.7: el HTML tal como llegó; se limpia al mostrarlo.
    .bind(&leido.html)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO correo_copias (correo_id, organizacion_id, cuenta_id, carpeta, id_servidor, enlace_web, creada)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&correo_id)
    .bind(d.org)
    .bind(&cuenta.id)
    .bind(carpeta.como_texto())
    .bind(&mensaje.id_servidor)
    .bind(enlace)
    .bind(ahora())
    .execute(&mut *tx)
    .await?;
    for (a, nombre, ruta) in adjuntos {
        sqlx::query(
            "INSERT INTO adjuntos (id, organizacion_id, correo_id, nombre, tamano, tipo, ruta, huella, content_id)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(d.org)
        .bind(&correo_id)
        .bind(nombre)
        .bind(a.contenido.len() as i64)
        .bind(&a.tipo)
        .bind(ruta)
        .bind(huella(&a.contenido))
        .bind(&a.content_id)
        .execute(&mut *tx)
        .await?;
    }
    insertar_pregunta(&mut tx, d.org, &correo_id, &c).await?;
    tx.commit().await?;
    Ok(Guardado::Nuevo)
}

async fn insertar_plazo(
    tx: &mut sqlx::SqliteConnection,
    org: &str,
    correo_id: &str,
    c: &Clasificacion,
) -> Resultado<Option<String>> {
    let Some(p) = &c.plazo else { return Ok(None) };
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO plazos (id, organizacion_id, contrato_id, origen_tipo, origen_id, descripcion, fundamento,
             desde, dias, tipo_dias, vence, creado)
         VALUES (?, ?, ?, 'correo', ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(org)
    .bind(&c.contrato_id)
    .bind(correo_id)
    .bind(&p.descripcion)
    .bind(&p.fundamento)
    .bind(p.desde.to_string())
    .bind(i64::from(p.dias))
    .bind(p.tipo_dias)
    .bind(p.vence.to_string())
    .bind(ahora())
    .execute(&mut *tx)
    .await?;
    Ok(Some(id))
}

async fn insertar_pregunta(
    tx: &mut sqlx::SqliteConnection,
    org: &str,
    correo_id: &str,
    c: &Clasificacion,
) -> Resultado<()> {
    let Some(p) = &c.pregunta else { return Ok(()) };
    sqlx::query(
        "INSERT INTO preguntas (id, organizacion_id, tipo, objeto_tipo, objeto_id, texto, opciones, creada)
         VALUES (?, ?, 'contrato_de_correo', 'correo', ?, ?, ?, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(org)
    .bind(correo_id)
    .bind(&p.texto)
    .bind(serde_json::to_string(&p.opciones).expect("lista de texto"))
    .bind(ahora())
    .execute(&mut *tx)
    .await?;
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn carpeta_de_cuenta_sin_caracteres_raros() {
        assert_eq!(
            carpeta_de_cuenta(" Obra@Ejemplo.invalid"),
            "obra@ejemplo.invalid"
        );
        assert_eq!(carpeta_de_cuenta("a\\b@c"), "a_b@c");
    }

    /// Hallazgo 9: el nombre de un adjunto se limpia con la misma lista de invisibles que los demás nombres (la de
    /// `nucleo`, más completa: también U+0890, U+110BD y los de formato de jeroglíficos). Antes, esos invisibles
    /// contaban para el largo y el nombre se cortaba de más.
    #[test]
    fn el_adjunto_usa_la_lista_de_invisibles_de_nucleo() {
        let nombre = nombre_de_adjunto("fac\u{890}tu\u{110BD}ra\u{13430}\u{202E}.pdf", "adjunto");
        assert_eq!(nombre, "factura.pdf");
        let largo = format!("{}{}fin.pdf", "b".repeat(110), "\u{13430}".repeat(20));
        assert_eq!(
            nombre_de_adjunto(&largo, "adjunto"),
            format!("{}fin.pdf", "b".repeat(110))
        );
    }
}
