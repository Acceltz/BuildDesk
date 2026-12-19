//! Clasificación con reglas, sin Claude: contrato, prioridad P1 a P4 y el plazo que arranca un correo.
//!
//! Contrato, en este orden (el del plan): el de la cuenta, una regla del remitente o de su dominio,
//! el código del contrato en el asunto y una regla de palabra. Si nada alcanza, queda una pregunta.
//! 0.4.5: el directorio (Contratos › Directorio) entra después de la regla del remitente: la persona que escribe, si
//! está en un solo contrato vigente, lo pone; si está en varios, el código del asunto escoge uno de ellos y si no,
//! queda la pregunta con sus contratos. Después de la regla del dominio, la empresa del dominio del remitente
//! (`empresa_dominios`) hace lo mismo con sus contratos. Lo dicho a mano (la cuenta, las reglas del usuario) manda.
//!
//! Prioridad: P1 urgente, P2 pide una acción, P3 para saber, P4 ruido. Las reglas del usuario
//! mandan; luego boletines (P4), palabras urgentes y plazos cortos (P1), notificaciones automáticas
//! (P3), palabras de acción y plazos largos (P2), copias (P3) y, si no hay nada, P3.

use std::sync::LazyLock;

use chrono::NaiveDate;
use nucleo::contratos::Contrato;
use nucleo::dias_habiles::Calendario;
use regex::Regex;

use crate::CarpetaCorreo;
use crate::lectura::Leido;

/// Hora de Colombia (UTC−5 todo el año): la del núcleo.
pub use nucleo::dias_habiles::hora_colombia as colombia;

/// Cuánto del texto se mira para palabras y plazos (lo demás suele ser la conversación citada).
const TEXTO_A_MIRAR: usize = 3000;

/// Una regla del usuario (tabla `reglas`).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Regla {
    pub tipo: String,
    pub valor: String,
    pub contrato_id: Option<String>,
    pub prioridad: Option<String>,
}

/// Lo que se necesita saber para clasificar un correo de una cuenta.
pub struct Contexto<'a> {
    pub cuenta_direccion: &'a str,
    pub cuenta_contrato: Option<&'a str>,
    pub contratos: &'a [Contrato],
    pub reglas: &'a [Regla],
    /// 0.4.5: quién es quién (personas y empresas con sus contratos vigentes).
    pub directorio: &'a nucleo::directorio::Pistas,
    pub palabras_p1: &'a [String],
    pub palabras_p2: &'a [String],
    pub calendario: &'a Calendario,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plazo {
    pub dias: u32,
    pub tipo_dias: &'static str,
    pub desde: NaiveDate,
    pub vence: NaiveDate,
    pub descripcion: String,
    pub fundamento: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pregunta {
    pub texto: String,
    /// Códigos de contrato sugeridos (puede estar vacía).
    pub opciones: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Clasificacion {
    pub contrato_id: Option<String>,
    pub contrato_razon: Option<String>,
    pub prioridad: Option<&'static str>,
    pub prioridad_razon: Option<String>,
    pub plazo: Option<Plazo>,
    pub pregunta: Option<Pregunta>,
    pub estado: &'static str,
}

/// Minúsculas y sin tildes, para comparar palabras (la única forma, `nucleo::texto`).
pub use nucleo::texto::plano;

/// ¿Aparece la palabra (o frase) al comienzo de una palabra del texto? «multa» no está en «consulta».
fn contiene(texto_plano: &str, palabra: &str) -> bool {
    let palabra = plano(palabra.trim());
    if palabra.is_empty() {
        return false;
    }
    texto_plano.match_indices(&palabra).any(|(i, _)| {
        texto_plano[..i]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric())
    })
}

/// ¿Está el código como palabra completa? «C001» sí en «Oficio C001-23», no en «C0012».
fn tiene_codigo(texto_plano: &str, codigo: &str) -> bool {
    let codigo = plano(codigo.trim());
    !codigo.is_empty()
        && texto_plano.match_indices(&codigo).any(|(i, _)| {
            let antes = texto_plano[..i].chars().next_back();
            let despues = texto_plano[i + codigo.len()..].chars().next();
            antes.is_none_or(|c| !c.is_alphanumeric())
                && despues.is_none_or(|c| !c.is_alphanumeric())
        })
}

// El número no puede venir pegado a otros dígitos: en «1005 días hábiles» no hay un plazo de 5 días.
static HABILES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\D)\(?(\d{1,3})\)?\s*dias?\s+habiles").expect("regex"));
static CALENDARIO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|\D)\(?(\d{1,3})\)?\s*dias?\s+(?:calendario|corridos)").expect("regex")
});

fn menor_numero(re: &Regex, texto: &str) -> Option<u32> {
    re.captures_iter(texto)
        .filter_map(|c| c[1].parse::<u32>().ok())
        .filter(|n| *n > 0)
        .min()
}

/// Plazo explícito en el correo («3 días hábiles», «cinco (5) días calendario») o el de la Ley 1755.
fn plazo(texto: &str, desde: NaiveDate, cal: &Calendario) -> Option<Plazo> {
    let (dias, tipo_dias, descripcion, fundamento) = if let Some(n) = menor_numero(&HABILES, texto)
    {
        (
            n,
            "habiles",
            format!("Responder en {n} días hábiles"),
            "Plazo indicado en el correo",
        )
    } else if let Some(n) = menor_numero(&CALENDARIO, texto) {
        (
            n,
            "calendario",
            format!("Responder en {n} días calendario"),
            "Plazo indicado en el correo",
        )
    } else if contiene(texto, "derecho de peticion") || contiene(texto, "ley 1755") {
        let (n, que) = if contiene(texto, "consulta") {
            (30, "consulta")
        } else if ["copia", "documento", "informacion"]
            .iter()
            .any(|p| contiene(texto, p))
        {
            (10, "solicitud de documentos o información")
        } else {
            (15, "petición")
        };
        (
            n,
            "habiles",
            format!("Responder {que} (Ley 1755)"),
            "Ley 1755 de 2015, art. 14",
        )
    } else {
        return None;
    };
    let vence = if tipo_dias == "habiles" {
        cal.sumar_habiles(desde, dias).ok()?
    } else {
        desde.checked_add_days(chrono::Days::new(dias.into()))?
    };
    Some(Plazo {
        dias,
        tipo_dias,
        desde,
        vence,
        descripcion,
        fundamento: fundamento.to_string(),
    })
}

fn urgencia(p: &str) -> u8 {
    p.trim_start_matches('P').parse().unwrap_or(9)
}

fn como_estatica(p: &str) -> Option<&'static str> {
    ["P1", "P2", "P3", "P4"].into_iter().find(|x| *x == p)
}

pub fn clasificar(leido: &Leido, carpeta: CarpetaCorreo, ctx: &Contexto<'_>) -> Clasificacion {
    let asunto = plano(leido.asunto.as_deref().unwrap_or(""));
    let cuerpo: String = leido.texto.chars().take(TEXTO_A_MIRAR).collect();
    let todo = format!("{asunto}\n{}", plano(&cuerpo));
    let remitente = leido.remitente.as_deref().unwrap_or("");
    let del_remitente =
        |r: &&Regla| r.tipo == "remitente" && r.valor.trim().eq_ignore_ascii_case(remitente);
    let del_dominio = |r: &&Regla| {
        let dominio = plano(r.valor.trim().trim_start_matches('@'));
        r.tipo == "dominio"
            && !dominio.is_empty()
            && (remitente.ends_with(&format!("@{dominio}"))
                || remitente.ends_with(&format!(".{dominio}")))
    };
    let de_palabra = |r: &&Regla| r.tipo == "palabra" && contiene(&todo, &r.valor);

    // ---- Contrato
    let codigo_de = |id: &str| {
        ctx.contratos
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.codigo.clone())
            .unwrap_or_default()
    };
    let mut en_asunto: Vec<&str> = ctx
        .contratos
        .iter()
        .filter(|c| tiene_codigo(&asunto, &c.codigo))
        .map(|c| c.id.as_str())
        .chain(
            ctx.reglas
                .iter()
                .filter(|r| r.tipo == "codigo_asunto" && tiene_codigo(&asunto, &r.valor))
                .filter_map(|r| r.contrato_id.as_deref()),
        )
        .collect();
    en_asunto.sort();
    en_asunto.dedup();

    let regla_con_contrato = |filtro: &dyn Fn(&&Regla) -> bool| {
        ctx.reglas
            .iter()
            .filter(|r| r.contrato_id.is_some())
            .find(|r| filtro(r))
            .and_then(|r| r.contrato_id.clone())
    };
    let mut pregunta = None;
    // Lo que escribió la misma cuenta (en copia, o a sí misma) no está pendiente aunque llegue a Recibidos.
    let propio =
        !remitente.is_empty() && remitente.eq_ignore_ascii_case(ctx.cuenta_direccion.trim());
    // 0.4.5: los contratos de quien escribe (el directorio) y los de la empresa de su dominio; si son varios, el código
    // del asunto escoge entre ellos.
    // Solo para lo que llega de otra persona (decisión 1017): en un enviado el «remitente» es la cuenta propia.
    let de_otro = carpeta == CarpetaCorreo::Recibidos && !propio;
    let de_la_persona: &[String] = if de_otro {
        ctx.directorio.de_persona(remitente)
    } else {
        &[]
    };
    let de_la_empresa: &[String] = if de_otro {
        ctx.directorio.de_empresa(remitente)
    } else {
        &[]
    };
    let uno_de = |lista: &[String]| match lista {
        [uno] => Some((uno.clone(), false)),
        [] => None,
        varios => {
            let con_codigo: Vec<&String> = varios
                .iter()
                .filter(|c| en_asunto.contains(&c.as_str()))
                .collect();
            match con_codigo.as_slice() {
                [uno] => Some(((*uno).clone(), true)),
                _ => None,
            }
        }
    };
    let razon_con = |base: &str, por_codigo: bool| {
        if por_codigo {
            format!("{base} (está en varios: el código del asunto dice cuál)")
        } else {
            base.to_string()
        }
    };
    let (contrato_id, contrato_razon) = if let Some(c) = ctx.cuenta_contrato {
        (
            Some(c.to_string()),
            Some("contrato de la cuenta".to_string()),
        )
    } else if let Some(c) = regla_con_contrato(&del_remitente) {
        (Some(c), Some("regla del remitente".into()))
    } else if let Some((c, por_codigo)) = uno_de(de_la_persona) {
        (
            Some(c),
            Some(razon_con("persona del directorio", por_codigo)),
        )
    } else if !de_la_persona.is_empty() {
        // Está en varios contratos y el asunto no dice cuál: se le pregunta al usuario, con sus contratos.
        pregunta = Some(Pregunta {
            texto: format!(
                "¿De qué contrato es el correo «{}» de {remitente}? Está en varios contratos.",
                leido.asunto.as_deref().unwrap_or("(sin asunto)"),
            ),
            opciones: de_la_persona.iter().map(|id| codigo_de(id)).collect(),
        });
        (None, None)
    } else if let Some(c) = regla_con_contrato(&del_dominio) {
        (Some(c), Some("regla del dominio".into()))
    } else if let Some((c, por_codigo)) = uno_de(de_la_empresa) {
        (Some(c), Some(razon_con("empresa del dominio", por_codigo)))
    } else if en_asunto.len() == 1 {
        let c = en_asunto[0].to_string();
        let razon = format!("código {} en el asunto", codigo_de(&c));
        (Some(c), Some(razon))
    } else if let Some(c) = regla_con_contrato(&de_palabra) {
        (Some(c), Some("regla de palabra".into()))
    } else {
        // A un boletín o una notificación automática no se le pregunta el contrato: sobra.
        if carpeta == CarpetaCorreo::Recibidos && !leido.boletin && !leido.automatico && !propio {
            pregunta = Some(Pregunta {
                texto: format!(
                    "¿De qué contrato es el correo «{}» de {}?",
                    leido.asunto.as_deref().unwrap_or("(sin asunto)"),
                    if remitente.is_empty() {
                        "remitente desconocido"
                    } else {
                        remitente
                    }
                ),
                opciones: if en_asunto.is_empty() {
                    de_la_empresa.iter().map(|id| codigo_de(id)).collect()
                } else {
                    en_asunto.iter().map(|id| codigo_de(id)).collect()
                },
            });
        }
        (None, None)
    };

    if carpeta == CarpetaCorreo::Enviados || propio {
        return Clasificacion {
            contrato_id,
            contrato_razon,
            prioridad: None,
            prioridad_razon: None,
            plazo: None,
            pregunta: None,
            estado: "hecho",
        };
    }

    // ---- Plazo
    let desde = leido
        .fecha
        .map(|f| f.with_timezone(&colombia()).date_naive())
        .unwrap_or_else(|| chrono::Utc::now().date_naive());
    let plazo = plazo(&todo, desde, ctx.calendario);

    // ---- Prioridad
    let mas_urgente = |filtro: &dyn Fn(&&Regla) -> bool| {
        ctx.reglas
            .iter()
            .filter(|r| r.prioridad.is_some())
            .filter(|r| filtro(r))
            .filter_map(|r| r.prioridad.as_deref())
            .min_by_key(|p| urgencia(p))
            .and_then(como_estatica)
    };
    let p1 = ctx.palabras_p1.iter().find(|p| contiene(&todo, p));
    let p2 = ctx.palabras_p2.iter().find(|p| contiene(&todo, p));
    let solo_en_copia = !leido
        .para
        .iter()
        .any(|d| d.eq_ignore_ascii_case(ctx.cuenta_direccion))
        && leido
            .cc
            .iter()
            .any(|d| d.eq_ignore_ascii_case(ctx.cuenta_direccion));

    // 0.4.4 hoy: el «Nivel de este remitente» que escoge el usuario en Correo es la regla del remitente sin contrato;
    // manda sobre otra del mismo remitente que además lleva un contrato (si no, una P1 vieja taparía su P3).
    let nivel_fijo = mas_urgente(&|r: &&Regla| del_remitente(r) && r.contrato_id.is_none());
    let (prioridad, razon): (&'static str, String) =
        if let Some(p) = nivel_fijo.or_else(|| mas_urgente(&del_remitente)) {
            (p, "regla del remitente".into())
        } else if let Some(p) = mas_urgente(&del_dominio) {
            (p, "regla del dominio".into())
        } else if let Some(p) = mas_urgente(&de_palabra) {
            (p, "regla de palabra".into())
        } else if leido.boletin {
            ("P4", "boletín o lista de correo".into())
        } else if let Some(p) = p1 {
            ("P1", format!("dice «{p}»"))
        } else if let Some(pl) = plazo
            .as_ref()
            .filter(|pl| pl.dias <= 3 || pl.fundamento.starts_with("Ley"))
        {
            ("P1", pl.descripcion.to_lowercase())
        } else if leido.automatico {
            ("P3", "notificación automática".into())
        } else if let Some(p) = p2 {
            ("P2", format!("dice «{p}»"))
        } else if let Some(pl) = &plazo {
            ("P2", pl.descripcion.to_lowercase())
        } else if solo_en_copia {
            ("P3", "llegó en copia".into())
        } else {
            ("P3", "ninguna regla aplica".into())
        };

    Clasificacion {
        contrato_id,
        contrato_razon,
        prioridad: Some(prioridad),
        prioridad_razon: Some(razon),
        plazo,
        pregunta,
        estado: "nuevo",
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::lectura::leer;

    fn contratos() -> Vec<Contrato> {
        vec![
            Contrato {
                id: "id-c001".into(),
                codigo: "C001".into(),
                nombre: "Vía".into(),
                lado: "obra".into(),
            },
            Contrato {
                id: "id-c002".into(),
                codigo: "C002".into(),
                nombre: "Puente".into(),
                lado: "interventoria".into(),
            },
        ]
    }

    fn regla(tipo: &str, valor: &str, contrato: Option<&str>, prioridad: Option<&str>) -> Regla {
        Regla {
            tipo: tipo.into(),
            valor: valor.into(),
            contrato_id: contrato.map(str::to_string),
            prioridad: prioridad.map(str::to_string),
        }
    }

    fn correo(de: &str, para: &str, cc: &str, asunto: &str, cuerpo: &str, extra: &str) -> Leido {
        let crudo = format!(
            "From: {de}\r\nTo: {para}\r\nCc: {cc}\r\nSubject: {asunto}\r\n\
             Date: Mon, 14 Dec 2026 09:00:00 -0500\r\nMessage-ID: <x@y.example>\r\n{extra}\r\n{cuerpo}\r\n"
        );
        leer(crudo.as_bytes())
    }

    fn con(leido: &Leido, cuenta_contrato: Option<&str>, reglas: &[Regla]) -> Clasificacion {
        con_directorio(leido, cuenta_contrato, reglas, &Default::default())
    }

    fn con_directorio(
        leido: &Leido,
        cuenta_contrato: Option<&str>,
        reglas: &[Regla],
        directorio: &nucleo::directorio::Pistas,
    ) -> Clasificacion {
        let cal = Calendario::colombia(2026..=2027);
        let c = contratos();
        let p1: Vec<String> = nucleo::config::Correo::default().palabras_p1;
        let p2: Vec<String> = nucleo::config::Correo::default().palabras_p2;
        let ctx = Contexto {
            cuenta_direccion: "obra@propia.example",
            cuenta_contrato,
            contratos: &c,
            reglas,
            directorio,
            palabras_p1: &p1,
            palabras_p2: &p2,
            calendario: &cal,
        };
        clasificar(leido, CarpetaCorreo::Recibidos, &ctx)
    }

    /// 0.4.5: el directorio ordena solo lo que llega, sin pisar lo dicho a mano (la cuenta y las reglas del usuario).
    #[test]
    fn el_directorio_ordena_lo_que_llega_sin_pisar_lo_dicho_a_mano() {
        let mut d = nucleo::directorio::Pistas::default();
        d.por_correo
            .insert("ana@constructora.example".into(), vec!["id-c001".into()]);
        d.por_correo.insert(
            "luis@constructora.example".into(),
            vec!["id-c001".into(), "id-c002".into()],
        );
        d.por_dominio
            .insert("constructora.example".into(), vec!["id-c002".into()]);
        let de = |quien: &str, asunto: &str| {
            correo(quien, "obra@propia.example", "", asunto, "Hola", "")
        };
        // En un solo contrato: ese.
        let c = con_directorio(&de("Ana@Constructora.example", "Acta"), None, &[], &d);
        assert_eq!(
            (c.contrato_id.as_deref(), c.contrato_razon.as_deref()),
            (Some("id-c001"), Some("persona del directorio"))
        );
        assert!(c.pregunta.is_none());
        // En varios: el código del asunto escoge entre los suyos; si no, la pregunta con sus contratos.
        let c = con_directorio(
            &de("luis@constructora.example", "C002 informe"),
            None,
            &[],
            &d,
        );
        assert_eq!(c.contrato_id.as_deref(), Some("id-c002"));
        assert!(c.contrato_razon.unwrap().contains("varios"));
        let c = con_directorio(&de("luis@constructora.example", "Informe"), None, &[], &d);
        assert!(c.contrato_id.is_none());
        let p = c.pregunta.unwrap();
        assert_eq!(p.opciones, ["C001", "C002"]);
        assert!(p.texto.contains("varios contratos"), "{}", p.texto);
        // Alguien que no está, de un dominio de empresa: por la empresa.
        let c = con_directorio(
            &de("nuevo@obra.constructora.example", "Acta"),
            None,
            &[],
            &d,
        );
        assert_eq!(
            (c.contrato_id.as_deref(), c.contrato_razon.as_deref()),
            (Some("id-c002"), Some("empresa del dominio"))
        );
        // Lo dicho a mano manda: la cuenta y la regla del remitente.
        let c = con_directorio(
            &de("ana@constructora.example", "Acta"),
            Some("id-c002"),
            &[],
            &d,
        );
        assert_eq!(c.contrato_id.as_deref(), Some("id-c002"));
        let r = regla(
            "remitente",
            "ana@constructora.example",
            Some("id-c002"),
            None,
        );
        let c = con_directorio(&de("ana@constructora.example", "Acta"), None, &[r], &d);
        assert_eq!(c.contrato_razon.as_deref(), Some("regla del remitente"));
        // La regla del dominio va antes que la empresa del dominio (las dos son del usuario, la regla es más precisa).
        let r = regla("dominio", "constructora.example", Some("id-c001"), None);
        let c = con_directorio(&de("nuevo@constructora.example", "Acta"), None, &[r], &d);
        assert_eq!(c.contrato_id.as_deref(), Some("id-c001"));
        // Correo gratis: nunca por la empresa.
        d.por_dominio
            .insert("gmail.com".into(), vec!["id-c001".into()]);
        assert!(
            con_directorio(&de("alguien@gmail.com", "Hola"), None, &[], &d)
                .contrato_id
                .is_none()
        );
    }

    /// Revisión 0.4.5 (decisión 1017): la persona y la empresa del directorio solo cuentan en lo que llega de otro. Un
    /// enviado desde una cuenta del dominio de una empresa que está en un solo contrato (C001) va por su asunto (C002).
    #[test]
    fn el_directorio_no_cuenta_en_lo_enviado_ni_en_lo_propio() {
        let mut d = nucleo::directorio::Pistas::default();
        d.por_dominio
            .insert("constructora.example".into(), vec!["id-c001".into()]);
        d.por_correo
            .insert("obra@constructora.example".into(), vec!["id-c001".into()]);
        let l = correo(
            "obra@constructora.example",
            "a@entidad.example",
            "",
            "Respuesta oficio C002",
            "",
            "",
        );
        let cal = Calendario::colombia(2026..=2027);
        let c = contratos();
        let ctx = Contexto {
            cuenta_direccion: "obra@constructora.example",
            cuenta_contrato: None,
            contratos: &c,
            reglas: &[],
            directorio: &d,
            palabras_p1: &[],
            palabras_p2: &[],
            calendario: &cal,
        };
        for carpeta in [CarpetaCorreo::Enviados, CarpetaCorreo::Recibidos] {
            let r = clasificar(&l, carpeta, &ctx);
            assert_eq!(r.contrato_id.as_deref(), Some("id-c002"), "{carpeta:?}");
            assert!(r.pregunta.is_none());
        }
    }

    #[test]
    fn el_contrato_de_la_cuenta_manda() {
        let l = correo(
            "a@entidad.example",
            "obra@propia.example",
            "",
            "Oficio C002",
            "",
            "",
        );
        let c = con(&l, Some("id-c001"), &[]);
        assert_eq!(c.contrato_id.as_deref(), Some("id-c001"));
        assert!(c.pregunta.is_none());
    }

    #[test]
    fn regla_del_remitente_luego_dominio_luego_codigo() {
        let l = correo(
            "ana@entidad.example",
            "obra@propia.example",
            "",
            "Oficio C002 avance",
            "",
            "",
        );
        let remitente = regla("remitente", "Ana@Entidad.example", Some("id-c001"), None);
        let dominio = regla("dominio", "entidad.example", Some("id-c002"), None);
        assert_eq!(
            con(&l, None, &[remitente.clone(), dominio.clone()])
                .contrato_id
                .as_deref(),
            Some("id-c001")
        );
        assert_eq!(
            con(&l, None, &[dominio]).contrato_razon.as_deref(),
            Some("regla del dominio")
        );
        let por_codigo = con(&l, None, &[]);
        assert_eq!(por_codigo.contrato_id.as_deref(), Some("id-c002"));
        assert_eq!(
            por_codigo.contrato_razon.as_deref(),
            Some("código C002 en el asunto")
        );
    }

    #[test]
    fn subdominios_cuentan_para_la_regla_de_dominio() {
        let l = correo(
            "ana@correo.entidad.example",
            "obra@propia.example",
            "",
            "hola",
            "",
            "",
        );
        let dominio = regla("dominio", "@entidad.example", Some("id-c002"), None);
        assert_eq!(
            con(&l, None, &[dominio]).contrato_id.as_deref(),
            Some("id-c002")
        );
        let parecido = correo(
            "ana@otraentidad.example",
            "obra@propia.example",
            "",
            "hola",
            "",
            "",
        );
        let dominio = regla("dominio", "entidad.example", Some("id-c002"), None);
        assert!(con(&parecido, None, &[dominio]).contrato_id.is_none());
    }

    #[test]
    fn sin_contrato_o_con_dos_codigos_queda_pregunta() {
        let l = correo(
            "a@x.example",
            "obra@propia.example",
            "",
            "Acta C001 y C002",
            "",
            "",
        );
        let c = con(&l, None, &[]);
        assert!(c.contrato_id.is_none());
        let p = c.pregunta.unwrap();
        assert_eq!(p.opciones, vec!["C001", "C002"]);
        assert!(p.texto.contains("Acta C001 y C002"));
        // Un código pegado a otros caracteres no cuenta.
        let l = correo(
            "a@x.example",
            "obra@propia.example",
            "",
            "Radicado C0012",
            "",
            "",
        );
        assert!(con(&l, None, &[]).contrato_id.is_none());
    }

    #[test]
    fn requerimiento_con_plazo_corto_es_p1_y_arranca_plazo() {
        let l = correo(
            "a@entidad.example",
            "obra@propia.example",
            "",
            "Requerimiento N.º 14 · respuesta en 3 días hábiles",
            "",
            "",
        );
        let c = con(&l, Some("id-c001"), &[]);
        assert_eq!(c.prioridad, Some("P1"));
        assert_eq!(c.prioridad_razon.as_deref(), Some("dice «requerimiento»"));
        let p = c.plazo.unwrap();
        assert_eq!((p.dias, p.tipo_dias), (3, "habiles"));
        assert_eq!(p.desde.to_string(), "2026-12-14");
        assert_eq!(p.vence.to_string(), "2026-12-17");
    }

    #[test]
    fn derecho_de_peticion_ley_1755() {
        let l = correo(
            "vecino@x.example",
            "obra@propia.example",
            "",
            "Derecho de petición",
            "Solicito copia del PMT",
            "",
        );
        let c = con(&l, Some("id-c001"), &[]);
        assert_eq!(c.prioridad, Some("P1"));
        let p = c.plazo.unwrap();
        assert_eq!(p.dias, 10);
        assert_eq!(p.fundamento, "Ley 1755 de 2015, art. 14");
        assert_eq!(p.vence.to_string(), "2026-12-29");

        let l = correo(
            "vecino@x.example",
            "obra@propia.example",
            "",
            "Derecho de peticion",
            "Pido arreglar el anden",
            "",
        );
        assert_eq!(
            con(&l, Some("id-c001"), &[])
                .plazo
                .unwrap()
                .vence
                .to_string(),
            "2027-01-06"
        );
    }

    #[test]
    fn plazo_en_palabras_y_numero_entre_parentesis() {
        let l = correo(
            "a@x.example",
            "obra@propia.example",
            "",
            "Observaciones",
            "Responder en cinco (5) días hábiles.",
            "",
        );
        let c = con(&l, Some("id-c001"), &[]);
        assert_eq!(c.plazo.as_ref().unwrap().dias, 5);
        assert_eq!(c.prioridad, Some("P2"));
    }

    #[test]
    fn boletines_son_p4_y_automaticos_p3() {
        let b = correo(
            "info@tienda.example",
            "obra@propia.example",
            "",
            "Ofertas urgentes",
            "",
            "List-Unsubscribe: <mailto:x@tienda.example>\r\n",
        );
        assert_eq!(con(&b, Some("id-c001"), &[]).prioridad, Some("P4"));
        // Sin contrato, a un boletín no se le pregunta de qué contrato es (y queda como boletín).
        assert!(con(&b, None, &[]).pregunta.is_none());
        assert_eq!(b.origen(), "boletin");
        let a = correo(
            "no-reply@plataforma.example",
            "obra@propia.example",
            "",
            "Se publicó un documento",
            "",
            "",
        );
        assert_eq!(con(&a, Some("id-c001"), &[]).prioridad, Some("P3"));
        assert!(con(&a, None, &[]).pregunta.is_none());
        assert_eq!(a.origen(), "automatico");
        // Una notificación automática con palabra urgente sí sube.
        let a = correo(
            "no-reply@plataforma.example",
            "obra@propia.example",
            "",
            "Nuevo requerimiento",
            "",
            "",
        );
        assert_eq!(con(&a, Some("id-c001"), &[]).prioridad, Some("P1"));
    }

    #[test]
    fn la_regla_del_usuario_manda_sobre_todo() {
        let b = correo(
            "info@tienda.example",
            "obra@propia.example",
            "",
            "Ofertas",
            "",
            "List-Unsubscribe: <mailto:x@tienda.example>\r\n",
        );
        let r = regla("remitente", "info@tienda.example", None, Some("P2"));
        let c = con(&b, Some("id-c001"), std::slice::from_ref(&r));
        assert_eq!(
            (c.prioridad, c.prioridad_razon.as_deref()),
            (Some("P2"), Some("regla del remitente"))
        );
        // 0.4.4 hoy: el nivel fijo del remitente (sin contrato) manda sobre otra regla suya con contrato y P1.
        let con_contrato = regla(
            "remitente",
            "Info@Tienda.example",
            Some("id-c002"),
            Some("P1"),
        );
        let c = con(&b, None, &[con_contrato.clone(), r]);
        assert_eq!(
            (c.prioridad, c.contrato_id.as_deref()),
            (Some("P2"), Some("id-c002"))
        );
        assert_eq!(con(&b, None, &[con_contrato]).prioridad, Some("P1"));
        // Entre reglas de palabra, la más urgente.
        let l = correo(
            "a@x.example",
            "obra@propia.example",
            "",
            "Acta de vecindad y póliza",
            "",
            "",
        );
        let r1 = regla("palabra", "acta de vecindad", None, Some("P3"));
        let r2 = regla("palabra", "poliza", None, Some("P2"));
        assert_eq!(con(&l, Some("id-c001"), &[r1, r2]).prioridad, Some("P2"));
    }

    #[test]
    fn palabras_sin_tildes_ni_mayusculas_y_al_comienzo_de_palabra() {
        let l = correo(
            "a@x.example",
            "obra@propia.example",
            "",
            "INCUMPLIMIENTO del contrato",
            "",
            "",
        );
        assert_eq!(con(&l, Some("id-c001"), &[]).prioridad, Some("P1"));
        let l = correo(
            "a@x.example",
            "obra@propia.example",
            "",
            "Resultado de la consulta",
            "",
            "",
        );
        assert_ne!(
            con(&l, Some("id-c001"), &[]).prioridad_razon.as_deref(),
            Some("dice «multa»")
        );
    }

    #[test]
    fn en_copia_es_p3_y_lo_demas_p3_sin_regla() {
        let l = correo(
            "a@x.example",
            "otro@x.example",
            "obra@propia.example",
            "Informe semanal",
            "",
            "",
        );
        assert_eq!(
            con(&l, Some("id-c001"), &[]).prioridad_razon.as_deref(),
            Some("llegó en copia")
        );
        let l = correo(
            "a@x.example",
            "obra@propia.example",
            "",
            "Informe semanal",
            "",
            "",
        );
        let c = con(&l, Some("id-c001"), &[]);
        assert_eq!(
            (c.prioridad, c.prioridad_razon.as_deref()),
            (Some("P3"), Some("ninguna regla aplica"))
        );
    }

    #[test]
    fn enviados_no_llevan_prioridad_ni_plazo() {
        let l = correo(
            "obra@propia.example",
            "a@entidad.example",
            "",
            "Respuesta requerimiento en 3 días hábiles",
            "",
            "",
        );
        let cal = Calendario::colombia(2026..=2027);
        let c = contratos();
        let ctx = Contexto {
            cuenta_direccion: "obra@propia.example",
            cuenta_contrato: Some("id-c001"),
            contratos: &c,
            reglas: &[],
            directorio: &Default::default(),
            palabras_p1: &[],
            palabras_p2: &[],
            calendario: &cal,
        };
        let r = clasificar(&l, CarpetaCorreo::Enviados, &ctx);
        assert_eq!((r.prioridad, r.plazo, r.estado), (None, None, "hecho"));
        // El propio, aunque llegue a Recibidos (en copia o a sí mismo), tampoco queda pendiente.
        let r = clasificar(
            &l,
            CarpetaCorreo::Recibidos,
            &Contexto {
                cuenta_contrato: None,
                ..ctx
            },
        );
        assert_eq!((r.prioridad, r.plazo, r.estado), (None, None, "hecho"));
        assert!(r.pregunta.is_none());
    }
}
