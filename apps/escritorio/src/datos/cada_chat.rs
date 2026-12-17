//! Lo que pide la pantalla de cada chat en la versión 3.3: su foto de perfil (n.º 392) y «Claude puede leer este
//! chat» (n.º 393).
//!
//! Las fotos se sirven solo desde `datos\whatsapp\fotos\`: el nombre del archivo sale de la base (`wa_fotos`), nunca
//! de la pantalla, y se revisa que quede dentro de esa carpeta. Van como `data:` (sin abrir una ruta del disco a
//! la ventana).

use std::collections::BTreeMap;
use std::path::Path;

use base64::Engine;
use whatsapp::motor::fotos;

use super::{Datos, R};

fn texto(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

/// Los chats que tienen foto (el chat para WhatsApp, sin el número propio de detrás) con su versión: la pantalla
/// pide de nuevo la foto solo si cambió.
pub async fn fotos(d: &Datos) -> R<BTreeMap<String, String>> {
    let filas: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT jid, archivo, foto_id FROM wa_fotos
         WHERE organizacion_id = ? AND archivo IS NOT NULL ORDER BY revisada",
    )
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    Ok(filas
        .into_iter()
        .map(|(jid, archivo, id)| (jid, id.unwrap_or(archivo)))
        .collect())
}

/// La foto de un chat (`jid` sin el número propio, o con él), como `data:image/jpeg;base64,…`; `None` si no tiene.
pub async fn foto(d: &Datos, jid: &str) -> R<Option<String>> {
    let jid = whatsapp::numeros::jid_de(jid);
    let filas: Vec<(String, String)> = sqlx::query_as(
        "SELECT cuenta_id, archivo FROM wa_fotos
         WHERE organizacion_id = ? AND jid = ? AND archivo IS NOT NULL ORDER BY revisada DESC",
    )
    .bind(d.org())
    .bind(jid)
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    let raiz = fotos::carpeta(&d.carpeta);
    for (cuenta, archivo) in filas {
        if let Some(bytes) = leer_dentro(&raiz, &fotos::carpeta_de(&d.carpeta, &cuenta), &archivo) {
            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            return Ok(Some(format!("data:image/jpeg;base64,{b64}")));
        }
    }
    Ok(None)
}

/// Lee `archivo` de `dir` solo si es un nombre suelto (sin carpetas ni «..») y el archivo de verdad queda dentro
/// de `raiz` (ni un enlace que salga de ella).
fn leer_dentro(raiz: &Path, dir: &Path, archivo: &str) -> Option<Vec<u8>> {
    let suelto = !archivo.is_empty()
        && Path::new(archivo).file_name().and_then(|n| n.to_str()) == Some(archivo)
        && archivo != ".."
        && !archivo.contains(['/', '\\', ':']);
    if !suelto {
        return None;
    }
    let raiz = raiz.canonicalize().ok()?;
    let ruta = dir.join(archivo).canonicalize().ok()?;
    if !ruta.starts_with(&raiz) || !ruta.is_file() {
        return None;
    }
    // Una foto chica pesa pocos KB: algo enorme no es una foto de perfil.
    if ruta.metadata().ok()?.len() > 2 * 1024 * 1024 {
        return None;
    }
    std::fs::read(ruta).ok()
}

/// «Claude puede leer este chat» (o ya no). Hallazgo 12: si ya no puede, lo que Claude dejó pendiente para ese chat
/// se descarta (con sus sesiones); devuelve cuántas propuestas se descartaron.
pub async fn claude_lee(d: &Datos, chat_id: &str, si: bool) -> R<u64> {
    claude_lee_con(
        d,
        chat_id,
        si,
        tablero::borrar::dir_de_claude_code().as_deref(),
    )
    .await
}

async fn claude_lee_con(
    d: &Datos,
    chat_id: &str,
    si: bool,
    claude: Option<&std::path::Path>,
) -> R<u64> {
    whatsapp::chats::claude_lee(&d.pool, d.org(), chat_id, si)
        .await
        .map_err(texto)?;
    tablero::propuestas::descartar_no_legibles(
        &d.pool,
        d.org(),
        Some(chat_id),
        d.config.claude.leer,
        claude,
    )
    .await
    .map_err(texto)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    async fn datos(tmp: &::pruebas::Temporal) -> Datos {
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let config = Config::de_fabrica();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        Datos {
            carpeta,
            config,
            pool,
        }
    }

    #[tokio::test]
    async fn las_fotos_salen_solo_de_su_carpeta() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        let dir = fotos::carpeta_de(&d.carpeta, "n1");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ana.jpg"), b"\xFF\xD8foto").unwrap();
        // Un archivo fuera de la carpeta de las fotos que una fila tramposa intenta alcanzar.
        std::fs::write(tmp.path().join("config.toml"), b"secreto").unwrap();
        sqlx::query(
            "INSERT INTO wa_fotos (organizacion_id, cuenta_id, jid, archivo, foto_id, revisada) VALUES
                 (?1, 'n1', '573000000001@s.whatsapp.net', 'ana.jpg', 'f1', 'x'),
                 (?1, 'n1', '573000000002@s.whatsapp.net', '../../config.toml', 'f2', 'x'),
                 (?1, 'n1', '573000000003@s.whatsapp.net', NULL, NULL, 'x'),
                 (?1, 'n1', '573000000004@s.whatsapp.net', 'no-esta.jpg', 'f4', 'x')",
        )
        .bind(d.org())
        .execute(&d.pool)
        .await
        .unwrap();
        let lista = fotos(&d).await.unwrap();
        assert_eq!(
            lista.get("573000000001@s.whatsapp.net").map(String::as_str),
            Some("f1")
        );
        assert!(
            !lista.contains_key("573000000003@s.whatsapp.net"),
            "sin foto"
        );
        let ana = foto(&d, "573000000001@s.whatsapp.net/573000000009")
            .await
            .unwrap()
            .unwrap();
        assert!(ana.starts_with("data:image/jpeg;base64,"));
        for jid in [
            "573000000002@s.whatsapp.net",
            "573000000003@s.whatsapp.net",
            "573000000004@s.whatsapp.net",
            "../config.toml",
        ] {
            assert_eq!(foto(&d, jid).await.unwrap(), None, "{jid}");
        }
    }

    #[tokio::test]
    async fn claude_lee_un_chat_personal_hasta_que_se_apague() {
        let tmp = ::pruebas::carpeta();
        let d = datos(&tmp).await;
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
             VALUES ('casa', ?1, '573000000002@s.whatsapp.net', 'Casa', 0, 'sin_decidir', 'x')",
        )
        .bind(d.org())
        .execute(&d.pool)
        .await
        .unwrap();
        let ve = || async {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM claude_chats WHERE id = 'casa'")
                .fetch_one(&d.pool)
                .await
                .unwrap()
        };
        assert_eq!(ve().await, 0);
        claude_lee(&d, "casa", true).await.unwrap();
        assert_eq!(ve().await, 1);
        let lista = super::super::chats(&d, None, None).await.unwrap();
        assert!(lista[0].claude_lee, "la lista lo muestra");
        claude_lee(&d, "casa", false).await.unwrap();
        assert_eq!(ve().await, 0);
        assert!(claude_lee(&d, "no-existe", true).await.is_err());
    }

    /// Hallazgo 12: al apagar «Claude puede leer este chat», lo que Claude dejó pendiente para ese chat (el borrador
    /// del Vigilante y una nota) se descarta, con auditoría, y la sesión del borrador se borra; la marca «Borrador»
    /// deja de salir. Lo de otro chat no se toca.
    #[tokio::test]
    async fn apagar_la_lectura_descarta_los_borradores_de_claude() {
        let tmp = ::pruebas::carpeta();
        let mut d = datos(&tmp).await;
        d.config.claude.leer = true;
        let claude = tmp.path().join("claude-code");
        let proyecto = claude.join("projects").join("x");
        std::fs::create_dir_all(&proyecto).unwrap();
        let sesion = "00000000-0000-4000-8000-000000000005";
        std::fs::write(proyecto.join(format!("{sesion}.jsonl")), "{}").unwrap();
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado) VALUES
                 ('casa', ?1, '573000000002@s.whatsapp.net', 'Casa', 0, 'sin_decidir', 'x'),
                 ('otro', ?1, '573000000003@s.whatsapp.net', 'Otro', 0, 'sin_decidir', 'x');
             INSERT INTO etiquetas (id, organizacion_id, nombre, creada) VALUES ('obra', ?1, 'Obra', 'x');
             INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado)
                 VALUES (?1, 'obra', 'wa_chat', 'casa', 'manual', 'x');
             INSERT INTO claude_vigilante_etiquetas (organizacion_id, etiqueta_id, prendida) VALUES (?1, 'obra', 'x');
             INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, creada, estado,
                                     automatica, sesion) VALUES
                 ('b1', ?1, 'wa_chat', 'casa', 'respuesta', 'Ya voy', 'x', 'pendiente', 1,
                  '00000000-0000-4000-8000-000000000005'),
                 ('n1', ?1, 'wa_chat', 'casa', 'como_hablo', 'De usted', 'x', 'pendiente', 0, NULL),
                 ('b2', ?1, 'wa_chat', 'otro', 'respuesta', 'Listo', 'x', 'pendiente', 0, NULL)",
        )
        .bind(d.org())
        .execute(&d.pool)
        .await
        .unwrap();
        claude_lee_con(&d, "otro", true, Some(&claude))
            .await
            .unwrap();
        claude_lee_con(&d, "casa", true, Some(&claude))
            .await
            .unwrap();
        let borrador = |id: &str, l: &[whatsapp::chats::FilaChat]| {
            l.iter().find(|c| c.id == id).unwrap().borrador
        };
        let l = super::super::chats(&d, None, None).await.unwrap();
        assert!(borrador("casa", &l) > 0, "con lectura, la marca sale");
        assert_eq!(
            claude_lee_con(&d, "casa", false, Some(&claude))
                .await
                .unwrap(),
            2
        );
        let estados: Vec<(String, String)> =
            sqlx::query_as("SELECT id, estado FROM propuestas ORDER BY id")
                .fetch_all(&d.pool)
                .await
                .unwrap();
        assert_eq!(
            estados,
            [
                ("b1".into(), "descartada".into()),
                ("b2".into(), "pendiente".into()),
                ("n1".into(), "descartada".into())
            ]
        );
        assert!(
            !proyecto.join(format!("{sesion}.jsonl")).exists(),
            "su sesión se borró"
        );
        let auditadas: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM auditoria WHERE accion = 'propuesta_descartada_sin_lectura'",
        )
        .fetch_one(&d.pool)
        .await
        .unwrap();
        assert_eq!(auditadas, 2);
        let l = super::super::chats(&d, None, None).await.unwrap();
        assert_eq!(borrador("casa", &l), 0, "la marca «Borrador» ya no sale");
        assert!(borrador("otro", &l) > 0);
        // Un borrador viejo que quedó pendiente en un chat que no se puede leer tampoco marca la lista.
        sqlx::query(
            "INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, creada, estado)
             VALUES ('b3', ?1, 'wa_chat', 'casa', 'respuesta', 'Viejo', 'x', 'pendiente')",
        )
        .bind(d.org())
        .execute(&d.pool)
        .await
        .unwrap();
        let l = super::super::chats(&d, None, None).await.unwrap();
        assert_eq!(borrador("casa", &l), 0);
    }

    /// Versión 3.6 (n.º 431): apagar `[claude] leer` no descarta nada (antes se perdían para siempre todos los
    /// borradores de los chats): solo no se ven, y vuelven al prenderlo.
    #[tokio::test]
    async fn apagar_la_lectura_general_solo_esconde_los_borradores() {
        let tmp = ::pruebas::carpeta();
        let mut d = datos(&tmp).await;
        let claude = tmp.path().join("claude-code");
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, claude_lee, creado)
                 VALUES ('obra', ?1, '573000000004@s.whatsapp.net', 'Obra', 0, 'trabajo', 1, 'x');
             INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, creada, estado,
                                     automatica, sesion)
                 VALUES ('b1', ?1, 'wa_chat', 'obra', 'respuesta', 'Ya voy', 'x', 'pendiente', 0, NULL)",
        )
        .bind(d.org())
        .execute(&d.pool)
        .await
        .unwrap();
        async fn ver(d: &Datos) -> (usize, i64) {
            let l = super::super::chats(d, None, None).await.unwrap();
            (
                super::super::propuestas(d).await.unwrap().len(),
                l.iter().find(|c| c.id == "obra").unwrap().borrador,
            )
        }
        d.config.claude.leer = true;
        assert_eq!(ver(&d).await, (1, 1));
        d.config.claude.leer = false;
        // Lo que corre al empezar el servicio, en la vuelta del Vigilante y al tocar un chat.
        assert_eq!(
            tablero::propuestas::descartar_no_legibles(
                &d.pool,
                d.org(),
                None,
                false,
                Some(&claude)
            )
            .await
            .unwrap(),
            0
        );
        assert_eq!(
            claude_lee_con(&d, "obra", true, Some(&claude))
                .await
                .unwrap(),
            0
        );
        assert_eq!(ver(&d).await, (0, 0), "apagado: no se ve");
        d.config.claude.leer = true;
        assert_eq!(ver(&d).await, (1, 1), "al prender vuelve");
    }
}
