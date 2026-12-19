//! Versión 0.4.5: Contratos › Directorio y «¿Quién es?» (pedido del usuario: «¿voy a poder conectar personas,
//! correos y contratos de manera clara?»). Las personas con su empresa, sus correos y números (la ficha de siempre,
//! `nucleo::personas`) y en qué contratos está cada una y con qué rol (`nucleo::directorio`).
//!
//! Lo que se dice aquí ordena solo lo que llega (`correo::clasificar` con `directorio::Pistas`) y, en el momento de
//! decirlo, lo que ya estaba esperando: los correos de esa persona que preguntan de qué contrato son y sus chats de
//! trabajo sin contrato, si está en un solo contrato vigente ([`ordenar`]). Nunca marca un chat de trabajo (eso
//! agranda lo que Claude lee) ni cambia el contrato que ya tiene un correo o un chat.

use nucleo::directorio::{self as dir, Nueva};
use nucleo::personas;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use super::{Datos, R, texto};

/// Una persona en la lista del directorio.
#[derive(Debug, Serialize, FromRow, PartialEq)]
pub struct PersonaDirectorio {
    pub id: String,
    pub nombre: String,
    pub equipo: bool,
    pub empresa_id: Option<String>,
    pub empresa: Option<String>,
    /// Sus correos, separados por «, ».
    pub correos: String,
    /// Sus números de WhatsApp (solo dígitos), separados por «, ».
    pub numeros: String,
}

/// Todo lo del directorio de una vez (la pantalla lo cruza: es poco).
#[derive(Debug, Serialize)]
pub struct Directorio {
    pub personas: Vec<PersonaDirectorio>,
    pub participaciones: Vec<dir::Participacion>,
    pub empresas: Vec<dir::Empresa>,
    pub roles: Vec<dir::Rol>,
}

pub async fn directorio(d: &Datos) -> R<Directorio> {
    let personas = sqlx::query_as(
        "SELECT p.id, p.nombre, p.equipo, p.empresa_id, e.nombre AS empresa,
                COALESCE((SELECT GROUP_CONCAT(valor, ', ') FROM (SELECT c.valor FROM persona_contactos c
                          WHERE c.persona_id = p.id AND c.tipo = 'correo' ORDER BY c.valor)), '') AS correos,
                COALESCE((SELECT GROUP_CONCAT(valor, ', ') FROM (SELECT c.valor FROM persona_contactos c
                          WHERE c.persona_id = p.id AND c.tipo = 'wa' ORDER BY c.valor)), '') AS numeros
         FROM personas p LEFT JOIN empresas e ON e.id = p.empresa_id
         WHERE p.organizacion_id = ? ORDER BY p.nombre COLLATE NOCASE",
    )
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    Ok(Directorio {
        personas,
        participaciones: dir::todas(&d.pool, d.org()).await.map_err(texto)?,
        empresas: dir::empresas(&d.pool, d.org()).await.map_err(texto)?,
        roles: dir::roles(&d.pool, d.org()).await.map_err(texto)?,
    })
}

/// La ficha de una persona para el directorio: la de siempre, su empresa y sus contratos.
#[derive(Debug, Serialize)]
pub struct FichaDirectorio {
    #[serde(flatten)]
    pub ficha: personas::Ficha,
    pub empresa_id: Option<String>,
    pub empresa: Option<String>,
    pub participaciones: Vec<dir::Participacion>,
    /// La empresa (id, nombre) del dominio de su correo, si hay una con ese dominio (para proponerla).
    pub empresa_del_dominio: Option<(String, String)>,
    /// El dominio de su correo, si no es de correo gratis (para «los correos de @… son de esta empresa»).
    pub dominio: Option<String>,
}

/// Por su id, o por un correo o número (sin ficha todavía: una sin guardar, con id vacío, como `ficha_persona`).
pub async fn ficha_directorio(
    d: &Datos,
    id: Option<&str>,
    canal: Option<&str>,
    quien: Option<&str>,
) -> R<FichaDirectorio> {
    let ficha = super::ficha_persona(d, id, canal, quien).await?;
    let (empresa_id, empresa): (Option<String>, Option<String>) = if ficha.id.is_empty() {
        (None, None)
    } else {
        sqlx::query_as(
            "SELECT p.empresa_id, e.nombre FROM personas p LEFT JOIN empresas e ON e.id = p.empresa_id
             WHERE p.organizacion_id = ? AND p.id = ?",
        )
        .bind(d.org())
        .bind(&ficha.id)
        .fetch_optional(&d.pool)
        .await
        .map_err(texto)?
        .unwrap_or_default()
    };
    let participaciones = if ficha.id.is_empty() {
        Vec::new()
    } else {
        dir::de_persona(&d.pool, d.org(), &ficha.id)
            .await
            .map_err(texto)?
    };
    let dominio = ficha
        .contactos
        .iter()
        .filter(|c| c.tipo == "correo")
        .filter_map(|c| dir::dominio_de(&c.valor))
        .find(|x| !dir::es_gratis(x));
    let empresa_del_dominio = match &dominio {
        Some(x) => dir::empresa_del_dominio(&d.pool, d.org(), x)
            .await
            .map_err(texto)?,
        None => None,
    };
    Ok(FichaDirectorio {
        ficha,
        empresa_id,
        empresa,
        participaciones,
        empresa_del_dominio,
        dominio,
    })
}

fn con_texto(t: Option<&str>) -> Option<&str> {
    t.map(str::trim).filter(|t| !t.is_empty())
}

async fn empresa_id(d: &Datos, nombre: Option<&str>) -> R<Option<String>> {
    match con_texto(nombre) {
        Some(n) => dir::empresa_con_nombre(&d.pool, d.org(), n)
            .await
            .map(Some)
            .map_err(texto),
        None => Ok(None),
    }
}

/// La empresa habitual de una persona (vacía: sin). Si solo se había mirado (id vacío), se le crea la ficha.
/// Devuelve su id.
pub async fn persona_empresa(
    d: &Datos,
    id: &str,
    de: Option<(&str, &str)>,
    empresa: Option<&str>,
) -> R<String> {
    let id = super::guardada(d, id, de).await?;
    let empresa = empresa_id(d, empresa).await?;
    dir::poner_empresa_persona(&d.pool, d.org(), &id, empresa.as_deref())
        .await
        .map_err(texto)?;
    Ok(id)
}

/// Cuánto se ordenó solo después de decir quién es alguien.
#[derive(Debug, Serialize, PartialEq)]
pub struct Ordenado {
    pub persona_id: String,
    /// Correos suyos que esperaban su contrato y ya lo tienen.
    pub correos: usize,
    /// Chats de trabajo suyos sin contrato que ya lo tienen.
    pub chats: u64,
    /// Revisión 0.4.5: cuáles (para que «Deshacer» de Claude los devuelva) y a qué contrato.
    #[serde(skip)]
    pub contrato_id: Option<String>,
    #[serde(skip)]
    pub correos_ids: Vec<String>,
    #[serde(skip)]
    pub chats_ids: Vec<String>,
}

/// Lo que ya estaba esperando de esa persona: si está en un solo contrato vigente, sus correos que preguntan de qué
/// contrato son y sus chats de trabajo sin contrato (no los grupos) quedan de ese contrato. Lo que ya tiene contrato
/// no se toca, y un chat que no es de trabajo tampoco (no se agranda lo que Claude lee).
pub async fn ordenar(d: &Datos, persona_id: &str) -> R<Ordenado> {
    let mut hecho = Ordenado {
        persona_id: persona_id.to_string(),
        correos: 0,
        chats: 0,
        contrato_id: None,
        correos_ids: Vec::new(),
        chats_ids: Vec::new(),
    };
    let vigentes = dir::contratos_vigentes(&d.pool, d.org(), persona_id)
        .await
        .map_err(texto)?;
    let [contrato_id] = vigentes.as_slice() else {
        return Ok(hecho);
    };
    let Some(contrato) = nucleo::contratos::lista(&d.pool, d.org())
        .await
        .map_err(texto)?
        .into_iter()
        .find(|c| &c.id == contrato_id)
    else {
        return Ok(hecho);
    };
    let correos: Vec<String> = sqlx::query_scalar(
        "SELECT valor FROM persona_contactos WHERE organizacion_id = ? AND persona_id = ? AND tipo = 'correo'",
    )
    .bind(d.org())
    .bind(persona_id)
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    // Los mismos que tomaría `poner_contrato` por remitente (preguntas abiertas de lo de trabajo), uno por uno para
    // saber cuáles.
    for c in correos {
        let ids: Vec<String> = sqlx::query_scalar(
            "SELECT p.objeto_id FROM preguntas p
             JOIN claude_correos c ON c.organizacion_id = p.organizacion_id AND c.id = p.objeto_id
             WHERE p.organizacion_id = ? AND p.estado = 'abierta' AND p.tipo = 'contrato_de_correo'
               AND p.objeto_tipo = 'correo' AND LOWER(COALESCE(c.remitente, '')) = LOWER(?)",
        )
        .bind(d.org())
        .bind(&c)
        .fetch_all(&d.pool)
        .await
        .map_err(texto)?;
        for id in ids {
            if correo::pendientes::poner_contrato(
                &d.pool,
                d.org(),
                correo::pendientes::Cuales::Correo(&id),
                Some(&contrato),
                "persona del directorio",
                false,
            )
            .await
            .map_err(texto)?
                > 0
            {
                hecho.correos_ids.push(id);
            }
        }
    }
    hecho.correos = hecho.correos_ids.len();
    hecho.chats_ids = ordenar_chats(d, persona_id, &contrato.id).await?;
    hecho.chats = hecho.chats_ids.len() as u64;
    hecho.contrato_id = Some(contrato.id);
    Ok(hecho)
}

async fn ordenar_chats(d: &Datos, persona_id: &str, contrato_id: &str) -> R<Vec<String>> {
    sqlx::query_scalar(
        "WITH suyos AS (SELECT valor FROM persona_contactos WHERE organizacion_id = ?2 AND persona_id = ?3
                          AND tipo = 'wa')
         UPDATE wa_chats SET contrato_id = ?1
         WHERE organizacion_id = ?2 AND marca = 'trabajo' AND contrato_id IS NULL AND es_grupo = 0
           AND (SUBSTR(canal_id, 1, INSTR(canal_id, '@') - 1) IN (SELECT valor FROM suyos)
                OR EXISTS (SELECT 1 FROM wa_contactos c WHERE c.organizacion_id = ?2
                             AND ((c.jid = wa_chats.canal_id
                                   AND SUBSTR(c.alterno, 1, INSTR(c.alterno, '@') - 1) IN (SELECT valor FROM suyos))
                               OR (c.alterno = wa_chats.canal_id
                                   AND SUBSTR(c.jid, 1, INSTR(c.jid, '@') - 1) IN (SELECT valor FROM suyos)))))
         RETURNING id",
    )
    .bind(contrato_id)
    .bind(d.org())
    .bind(persona_id)
    .fetch_all(&d.pool)
    .await
    .map_err(texto)
}

/// Pone a alguien en un contrato con su rol y su empresa (o cambia eso, con `id`). La persona: `persona_id`; o una
/// sin guardar (`de`: su correo o número); o una nueva sin contactos (`nombre`). El rol y la empresa van por nombre:
/// uno nuevo se crea. Si la persona no tenía empresa, esta queda como la suya.
#[allow(clippy::too_many_arguments)]
pub async fn poner_participacion(
    d: &Datos,
    persona_id: &str,
    de: Option<(&str, &str)>,
    nombre: Option<&str>,
    id: Option<&str>,
    contrato: &str,
    rol: Option<&str>,
    empresa: Option<&str>,
    desde: Option<&str>,
    hasta: Option<&str>,
    origen: &str,
) -> R<Ordenado> {
    let persona = poner_sin_ordenar(
        d, persona_id, de, nombre, id, contrato, rol, empresa, desde, hasta, origen,
    )
    .await?;
    ordenar(d, &persona).await
}

/// [`poner_participacion`] sin ordenar lo que esperaba (quien pone varias, ordena una vez al final). Devuelve el id
/// de la persona.
#[allow(clippy::too_many_arguments)]
async fn poner_sin_ordenar(
    d: &Datos,
    persona_id: &str,
    de: Option<(&str, &str)>,
    nombre: Option<&str>,
    id: Option<&str>,
    contrato: &str,
    rol: Option<&str>,
    empresa: Option<&str>,
    desde: Option<&str>,
    hasta: Option<&str>,
    origen: &str,
) -> R<String> {
    let persona = match (con_texto(Some(persona_id)), de, con_texto(nombre)) {
        (Some(p), _, _) => p.to_string(),
        (None, Some(_), _) => super::guardada(d, "", de).await?,
        (None, None, Some(n)) => personas::crear(&d.pool, d.org(), n, false)
            .await
            .map_err(texto)?,
        _ => return Err("falta quién es la persona".into()),
    };
    let contrato_id = d
        .contrato_id(Some(contrato))
        .await?
        .ok_or("escoja el contrato")?;
    let rol_id = match con_texto(rol) {
        Some(r) => Some(
            dir::rol_con_nombre(&d.pool, d.org(), r)
                .await
                .map_err(texto)?,
        ),
        None => None,
    };
    let empresa_id = empresa_id(d, empresa).await?;
    dir::poner(
        &d.pool,
        d.org(),
        &Nueva {
            id: con_texto(id),
            persona_id: &persona,
            contrato_id: &contrato_id,
            empresa_id: empresa_id.as_deref(),
            rol_id: rol_id.as_deref(),
            desde,
            hasta,
            origen,
        },
    )
    .await
    .map_err(texto)?;
    if let Some(e) = &empresa_id {
        sqlx::query(
            "UPDATE personas SET empresa_id = ? WHERE organizacion_id = ? AND id = ? AND empresa_id IS NULL",
        )
        .bind(e)
        .bind(d.org())
        .bind(&persona)
        .execute(&d.pool)
        .await
        .map_err(texto)?;
    }
    Ok(persona)
}

pub async fn quitar_participacion(d: &Datos, id: &str) -> R<()> {
    dir::quitar(&d.pool, d.org(), id)
        .await
        .map_err(texto)?
        .then_some(())
        .ok_or_else(|| "eso ya no estaba en el directorio".into())
}

/// Crea o cambia una empresa (nombre, NIT y tipo). Devuelve su id.
pub async fn guardar_empresa(
    d: &Datos,
    id: Option<&str>,
    nombre: &str,
    nit: Option<&str>,
    tipo: &str,
) -> R<String> {
    dir::guardar_empresa(&d.pool, d.org(), con_texto(id), nombre, nit, tipo)
        .await
        .map_err(texto)
}

/// Pone o quita un dominio de correo de una empresa (nunca uno de correo gratis).
pub async fn dominio_empresa(d: &Datos, empresa_id: &str, dominio: &str, poner: bool) -> R<()> {
    dir::dominio(&d.pool, d.org(), empresa_id, dominio, poner)
        .await
        .map_err(texto)
}

/// Un contrato y el rol en él, como los manda «¿Quién es?».
#[derive(Debug, Deserialize)]
pub struct EnContrato {
    pub contrato: String,
    pub rol: Option<String>,
}

/// «¿Quién es?» desde un correo abierto o un chat: ese correo o número es de una persona que ya está (`persona_id`)
/// o de una nueva (`nombre`), de esa empresa (con `dominio`, los correos de su dominio también quedan de ella) y de
/// esos contratos con su rol. Después se ordena lo que ya estaba esperando ([`ordenar`]).
#[allow(clippy::too_many_arguments)]
pub async fn quien_es(
    d: &Datos,
    canal: &str,
    quien: &str,
    persona_id: Option<&str>,
    nombre: Option<&str>,
    empresa: Option<&str>,
    dominio: bool,
    contratos: &[EnContrato],
) -> R<Ordenado> {
    let persona = match con_texto(persona_id) {
        Some(p) => {
            personas::juntar(&d.pool, d.org(), p, canal, quien, "manual")
                .await
                .map_err(texto)?;
            p.to_string()
        }
        None => {
            let f = personas::ficha(&d.pool, d.org(), canal, quien)
                .await
                .map_err(texto)?;
            if let Some(n) = con_texto(nombre) {
                personas::guardar(&d.pool, d.org(), &f.id, n, f.equipo, f.nota.as_deref())
                    .await
                    .map_err(texto)?;
            }
            f.id
        }
    };
    let empresa_id = empresa_id(d, empresa).await?;
    if let Some(e) = &empresa_id {
        dir::poner_empresa_persona(&d.pool, d.org(), &persona, Some(e))
            .await
            .map_err(texto)?;
        if dominio
            && canal == "correo"
            && let Some(x) = dir::dominio_de(quien).filter(|x| !dir::es_gratis(x))
        {
            // Si ese dominio ya es de otra empresa, se queda como estaba (lo decide el usuario en Empresas).
            let _ = dir::dominio(&d.pool, d.org(), e, &x, true).await;
        }
    }
    for c in contratos {
        poner_sin_ordenar(
            d,
            &persona,
            None,
            None,
            None,
            &c.contrato,
            c.rol.as_deref(),
            empresa,
            None,
            None,
            "manual",
        )
        .await?;
    }
    super::nombres_de_chats(d).await?;
    ordenar(d, &persona).await
}

#[cfg(test)]
mod pruebas {
    use super::*;

    async fn con_contratos(tmp: &::pruebas::Temporal) -> Datos {
        let d = Datos::de_prueba(tmp.path(), |_| {}).await;
        super::super::agregar_contrato(&d, "OB-01", "Puente", "obra")
            .await
            .unwrap();
        super::super::agregar_contrato(&d, "IN-02", "Vía", "interventoria")
            .await
            .unwrap();
        d
    }

    #[tokio::test]
    async fn el_directorio_junta_personas_empresas_contratos_y_roles() {
        let tmp = ::pruebas::carpeta();
        let d = con_contratos(&tmp).await;
        let v = directorio(&d).await.unwrap();
        assert!(v.personas.is_empty() && v.participaciones.is_empty() && v.empresas.is_empty());
        assert_eq!(v.roles.len(), dir::ROLES_DE_FABRICA.len());

        // Alguien nuevo sin correo ni número, puesto en un contrato desde la ficha del contrato.
        let r = poner_participacion(
            &d,
            "",
            None,
            Some("Ing. Residente"),
            None,
            "OB-01",
            Some("Residente de obra"),
            Some("Constructora Ejemplo"),
            None,
            None,
            "manual",
        )
        .await
        .unwrap();
        let v = directorio(&d).await.unwrap();
        assert_eq!(v.personas.len(), 1);
        assert_eq!(
            v.personas[0].empresa.as_deref(),
            Some("Constructora Ejemplo"),
            "su empresa habitual"
        );
        assert_eq!(v.participaciones[0].persona_id, r.persona_id);
        assert_eq!(v.participaciones[0].contrato, "OB-01");
        assert_eq!(
            v.participaciones[0].rol.as_deref(),
            Some("Residente de obra")
        );
        // Un rol escrito por el usuario queda en la lista.
        poner_participacion(
            &d,
            &r.persona_id,
            None,
            None,
            None,
            "IN-02",
            Some("Almacenista"),
            None,
            None,
            None,
            "manual",
        )
        .await
        .unwrap();
        let v = directorio(&d).await.unwrap();
        assert!(
            v.roles
                .iter()
                .any(|x| x.nombre == "Almacenista" && !x.de_fabrica)
        );
        assert_eq!(v.participaciones.len(), 2);
        // Cambiar el rol de una y quitar la otra.
        let p = v
            .participaciones
            .iter()
            .find(|p| p.contrato == "IN-02")
            .unwrap();
        poner_participacion(
            &d,
            &r.persona_id,
            None,
            None,
            Some(&p.id),
            "IN-02",
            Some("SST"),
            None,
            Some("2026-01-01"),
            None,
            "manual",
        )
        .await
        .unwrap();
        let ficha = ficha_directorio(&d, Some(&r.persona_id), None, None)
            .await
            .unwrap();
        let p = ficha
            .participaciones
            .iter()
            .find(|p| p.contrato == "IN-02")
            .unwrap();
        assert_eq!(
            (p.rol.as_deref(), p.desde.as_deref()),
            (Some("SST"), Some("2026-01-01"))
        );
        quitar_participacion(&d, &p.id).await.unwrap();
        assert!(quitar_participacion(&d, &p.id).await.is_err());
        assert!(
            poner_participacion(
                &d,
                &r.persona_id,
                None,
                None,
                None,
                "NO-EXISTE",
                None,
                None,
                None,
                None,
                "manual"
            )
            .await
            .is_err()
        );
        assert!(
            poner_participacion(
                &d, "", None, None, None, "OB-01", None, None, None, None, "manual"
            )
            .await
            .is_err()
        );

        // Empresas: NIT, tipo y dominios (nunca correo gratis).
        let e = guardar_empresa(&d, None, "Consorcio Vial", Some("900000001"), "consorcio")
            .await
            .unwrap();
        dominio_empresa(&d, &e, "consorcio.example", true)
            .await
            .unwrap();
        assert!(dominio_empresa(&d, &e, "hotmail.com", true).await.is_err());
        let v = directorio(&d).await.unwrap();
        let cv = v.empresas.iter().find(|x| x.id == e).unwrap();
        assert_eq!(
            (cv.tipo.as_str(), cv.dominios.as_str()),
            ("consorcio", "consorcio.example")
        );
        dominio_empresa(&d, &e, "consorcio.example", false)
            .await
            .unwrap();
        assert!(
            directorio(&d)
                .await
                .unwrap()
                .empresas
                .iter()
                .any(|x| x.id == e && x.dominios.is_empty())
        );
        // La empresa habitual se cambia o se quita.
        persona_empresa(&d, &r.persona_id, None, Some("Consorcio Vial"))
            .await
            .unwrap();
        let f = ficha_directorio(&d, Some(&r.persona_id), None, None)
            .await
            .unwrap();
        assert_eq!(f.empresa_id.as_deref(), Some(e.as_str()));
        persona_empresa(&d, &r.persona_id, None, Some(" "))
            .await
            .unwrap();
        assert!(
            ficha_directorio(&d, Some(&r.persona_id), None, None)
                .await
                .unwrap()
                .empresa_id
                .is_none()
        );
    }

    /// «¿Quién es?» desde un correo: lo que esperaba su contrato queda en él, sin tocar lo que ya tenía, y un chat solo
    /// si ya es de trabajo.
    #[tokio::test]
    async fn quien_es_ordena_lo_que_esperaba_sin_pisar_nada() {
        let tmp = ::pruebas::carpeta();
        let d = con_contratos(&tmp).await;
        let ob = nucleo::contratos::por_codigo(&d.pool, d.org(), "OB-01")
            .await
            .unwrap()
            .unwrap();
        let inn = nucleo::contratos::por_codigo(&d.pool, d.org(), "IN-02")
            .await
            .unwrap()
            .unwrap();
        sqlx::query(
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada) VALUES
                 ('cu', ?1, 'obra@propia.example', 'imap', 'x', 'x');
             INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha,
                 ruta_eml, contrato_id, estado, creado) VALUES
                 ('c1', ?1, 'cu', 'c1', 'recibidos', 'Ana@Constructora.example', 'Acta', 'x', 'x', NULL, 'nuevo', 'x'),
                 ('c2', ?1, 'cu', 'c2', 'recibidos', 'ana@constructora.example', 'Otro', 'x', 'x', ?2, 'nuevo', 'x');
             INSERT INTO preguntas (id, organizacion_id, tipo, objeto_tipo, objeto_id, texto, creada) VALUES
                 ('p1', ?1, 'contrato_de_correo', 'correo', 'c1', '¿?', 'x');
             INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, contrato_id, creado) VALUES
                 ('w1', ?1, '573000000001@s.whatsapp.net', 'Ana', 0, 'trabajo', NULL, 'x'),
                 ('w2', ?1, '573000000001@s.whatsapp.net-x', 'Ana personal', 0, 'sin_decidir', NULL, 'x'),
                 ('w3', ?1, '100000000000077@lid', 'Ana (LID)', 0, 'trabajo', NULL, 'x'),
                 ('w4', ?1, '573000000002@s.whatsapp.net', 'Otro', 0, 'trabajo', NULL, 'x');
             INSERT INTO wa_contactos (organizacion_id, propio, jid, alterno, actualizado) VALUES
                 (?1, '', '100000000000077@lid', '573000000001@s.whatsapp.net', 'x');",
        )
        .bind(d.org())
        .bind(&inn.id)
        .execute(&d.pool)
        .await
        .unwrap();
        let r = quien_es(
            &d,
            "correo",
            "Ana@Constructora.example",
            None,
            Some("Ana Ejemplo"),
            Some("Constructora Ejemplo"),
            true,
            &[EnContrato {
                contrato: "OB-01".into(),
                rol: Some("Residente de obra".into()),
            }],
        )
        .await
        .unwrap();
        assert_eq!(r.correos, 1);
        let contrato = |id: &'static str| {
            let pool = d.pool.clone();
            async move {
                sqlx::query_scalar::<_, Option<String>>(
                    "SELECT contrato_id FROM correos WHERE id = ?",
                )
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap()
            }
        };
        assert_eq!(contrato("c1").await.as_deref(), Some(ob.id.as_str()));
        assert_eq!(
            contrato("c2").await.as_deref(),
            Some(inn.id.as_str()),
            "lo que ya tenía contrato se queda"
        );
        let f = ficha_directorio(&d, None, Some("correo"), Some("ana@constructora.example"))
            .await
            .unwrap();
        assert_eq!(f.ficha.nombre, "Ana Ejemplo");
        assert_eq!(f.empresa.as_deref(), Some("Constructora Ejemplo"));
        assert_eq!(f.dominio.as_deref(), Some("constructora.example"));
        assert_eq!(
            f.empresa_del_dominio.map(|x| x.1).as_deref(),
            Some("Constructora Ejemplo")
        );

        // Su WhatsApp, juntado a la misma persona desde el chat: el chat de trabajo (y el de su LID) queda del
        // contrato; el que no es de trabajo y el de otra persona, no.
        let r = quien_es(
            &d,
            "wa",
            "573000000001@s.whatsapp.net",
            Some(&f.ficha.id),
            None,
            None,
            false,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(r.chats, 2);
        let chats: Vec<(String, Option<String>)> =
            sqlx::query_as("SELECT id, contrato_id FROM wa_chats ORDER BY id")
                .fetch_all(&d.pool)
                .await
                .unwrap();
        assert_eq!(chats[0].1.as_deref(), Some(ob.id.as_str()));
        assert_eq!(chats[1].1, None);
        assert_eq!(chats[2].1.as_deref(), Some(ob.id.as_str()));
        assert_eq!(chats[3].1, None);
        let marca: String = sqlx::query_scalar("SELECT marca FROM wa_chats WHERE id = 'w2'")
            .fetch_one(&d.pool)
            .await
            .unwrap();
        assert_eq!(marca, "sin_decidir", "nunca se marca un chat de trabajo");

        // En dos contratos ya no ordena solo (queda la pregunta en Por revisar).
        sqlx::query("UPDATE wa_chats SET contrato_id = NULL WHERE id = 'w1'")
            .execute(&d.pool)
            .await
            .unwrap();
        let r = poner_participacion(
            &d,
            &f.ficha.id,
            None,
            None,
            None,
            "IN-02",
            None,
            None,
            None,
            None,
            "manual",
        )
        .await
        .unwrap();
        assert_eq!((r.correos, r.chats), (0, 0));
        // Un correo gratis no deja su dominio en la empresa.
        quien_es(
            &d,
            "correo",
            "alguien@gmail.com",
            None,
            None,
            Some("Constructora Ejemplo"),
            true,
            &[],
        )
        .await
        .unwrap();
        let v = directorio(&d).await.unwrap();
        assert_eq!(v.empresas[0].dominios, "constructora.example");
    }

    /// Revisión 0.4.5: Ana ya es Residente en OB-01 por Consorcio Vías desde 2026-02-01; «¿Quién es?» otra vez, sin
    /// empresa, no le borra la empresa ni la fecha.
    #[tokio::test]
    async fn quien_es_otra_vez_no_borra_empresa_ni_fecha() {
        let tmp = ::pruebas::carpeta();
        let d = con_contratos(&tmp).await;
        let r = poner_participacion(
            &d,
            "",
            Some(("correo", "ana@vias.example")),
            None,
            None,
            "OB-01",
            Some("Residente de obra"),
            Some("Consorcio Vías"),
            Some("2026-02-01"),
            None,
            "manual",
        )
        .await
        .unwrap();
        quien_es(
            &d,
            "correo",
            "ana@vias.example",
            Some(&r.persona_id),
            None,
            None,
            false,
            &[EnContrato {
                contrato: "OB-01".into(),
                rol: Some("Residente de obra".into()),
            }],
        )
        .await
        .unwrap();
        let f = ficha_directorio(&d, Some(&r.persona_id), None, None)
            .await
            .unwrap();
        assert_eq!(f.participaciones.len(), 1);
        let p = &f.participaciones[0];
        assert_eq!(p.empresa.as_deref(), Some("Consorcio Vías"));
        assert_eq!(p.desde.as_deref(), Some("2026-02-01"));
    }
}
