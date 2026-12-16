//! Paso 4.6e: ediciones, borrados «para todos» y reacciones que llegan, con un canal en memoria. Nada real.

mod comun;

use chrono::{DateTime, Utc};
use comun::{Falso, ORG, banco, hace, texto};
use whatsapp::chats;
use whatsapp::ediciones::{self, Cambio, Tipo, versiones};
use whatsapp::sincronizar::revisar;

const GRUPO: &str = "120000000000000001@g.us";
const RESIDENTE: &str = "570000000001";
const OTRO: &str = "570000000003";

fn cambio(
    id: &str,
    mensaje: &str,
    tipo: Tipo,
    texto: &str,
    autor: &str,
    fecha: DateTime<Utc>,
) -> Cambio {
    Cambio {
        chat: GRUPO.into(),
        id: id.into(),
        mensaje: mensaje.into(),
        tipo,
        texto: texto.into(),
        autor: autor.into(),
        autor_alterno: None,
        mio: false,
        fecha,
    }
}

async fn estado(b: &comun::Banco, id: &str) -> String {
    sqlx::query_scalar("SELECT estado FROM wa_cambios WHERE id = ?")
        .bind(id)
        .fetch_one(&b.pool)
        .await
        .unwrap()
}

async fn mensaje(
    b: &comun::Banco,
    canal_id: &str,
) -> (String, Option<String>, Option<String>, Option<String>) {
    sqlx::query_as(
        "SELECT texto, texto_original, editado, eliminado FROM wa_mensajes WHERE canal_id = ?",
    )
    .bind(canal_id)
    .fetch_one(&b.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn una_edicion_que_llega_antes_que_su_mensaje_se_aplica_cuando_el_mensaje_llega() {
    let b = banco().await;
    // La edición llega primero: queda pendiente, nada se rompe.
    ediciones::anotar(
        &b.pool,
        ORG,
        None,
        &[cambio(
            "E1",
            "M1",
            Tipo::Editado,
            "Fundida el martes",
            RESIDENTE,
            hace(0, 1),
        )],
    )
    .await
    .unwrap();
    let mut c = Falso::default();
    c.chat(GRUPO, "Obra C001", vec![]);
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(estado(&b, "E1").await, "pendiente");

    let mut c = Falso::default();
    c.chat(
        GRUPO,
        "Obra C001",
        vec![texto("M1", 0, 2, "Fundida el lunes")],
    );
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(estado(&b, "E1").await, "aplicado");
    let (t, original, editado, eliminado) = mensaje(&b, "M1").await;
    assert_eq!(t, "Fundida el martes");
    assert_eq!(original.as_deref(), Some("Fundida el lunes"));
    assert!(editado.is_some() && eliminado.is_none());

    // El buscador encuentra el texto nuevo y ya no el viejo.
    let r = nucleo::busqueda::buscar(&b.pool, ORG, "martes", None, 10)
        .await
        .unwrap();
    assert_eq!(r.len(), 1);
    assert!(
        nucleo::busqueda::buscar(&b.pool, ORG, "lunes", None, 10)
            .await
            .unwrap()
            .is_empty()
    );
    // Volver a revisar no la aplica otra vez ni repite el mensaje.
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_mensajes").await, 1);
    assert_eq!(
        mensaje(&b, "M1").await.1.as_deref(),
        Some("Fundida el lunes")
    );
}

#[tokio::test]
async fn en_un_grupo_solo_el_autor_edita_y_un_administrador_puede_borrar() {
    let b = banco().await;
    let mut c = Falso::default();
    c.chat(
        GRUPO,
        "Obra C001",
        vec![
            texto("M1", 0, 5, "Llegan 8 m3"),
            texto("M2", 0, 4, "Llegan 6 m3"),
        ],
    );
    revisar(&b.destino(), &mut c).await.unwrap();
    ediciones::anotar(
        &b.pool,
        ORG,
        None,
        &[
            // Otro del grupo no puede cambiar lo que escribió el residente.
            cambio("E1", "M1", Tipo::Editado, "Llegan 80 m3", OTRO, hace(0, 3)),
            // Pero un administrador sí puede borrarlo para todos.
            cambio("B1", "M2", Tipo::Eliminado, "", OTRO, hace(0, 3)),
            cambio("R1", "M2", Tipo::Reaccion, "👍", OTRO, hace(0, 3)),
            cambio("R2", "M2", Tipo::Reaccion, "❤️", RESIDENTE, hace(0, 3)),
            // El residente borra lo suyo.
            cambio("B2", "M1", Tipo::Eliminado, "", RESIDENTE, hace(0, 3)),
            // El mismo cambia su reacción: cuenta la última.
            cambio("R3", "M2", Tipo::Reaccion, "😮", OTRO, hace(0, 2)),
            // Y quitar la reacción la quita.
            cambio("R4", "M2", Tipo::Reaccion, "", RESIDENTE, hace(0, 1)),
        ],
    )
    .await
    .unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(estado(&b, "E1").await, "ignorado");
    assert_eq!(mensaje(&b, "M1").await.0, "Llegan 8 m3");
    // Quién lo borró: nadie anotado si fue el autor; el otro, si fue otro (un administrador).
    let por = |canal: &'static str| {
        sqlx::query_scalar::<_, Option<String>>(
            "SELECT eliminado_por FROM wa_mensajes WHERE canal_id = ? AND eliminado IS NOT NULL",
        )
        .bind(canal)
        .fetch_one(&b.pool)
    };
    assert_eq!(por("M1").await.unwrap(), None);
    assert_eq!(por("M2").await.unwrap().as_deref(), Some(OTRO));
    let (t, _, _, eliminado) = mensaje(&b, "M2").await;
    assert_eq!(t, "Llegan 6 m3", "lo borrado se conserva para el registro");
    assert!(eliminado.is_some());

    let chat = chats::buscar(&b.pool, ORG, "C001").await.unwrap();
    let lista = chats::mensajes(&b.pool, &chat.id, None, 50).await.unwrap();
    assert_eq!(lista[1].reacciones.as_deref(), Some("😮"));
    assert_eq!(lista[1].eliminado, eliminado);
    assert_eq!(lista[1].eliminado_por.as_deref(), Some(OTRO));
    assert!(lista[0].eliminado.is_some() && lista[0].eliminado_por.is_none());
    assert!(lista[0].editado.is_none() && lista[0].reacciones.is_none());
}

#[tokio::test]
async fn dos_ediciones_en_desorden_y_borrar_un_editado() {
    let b = banco().await;
    let mut c = Falso::default();
    c.chat(GRUPO, "Obra C001", vec![texto("M1", 0, 5, "Versión 1")]);
    revisar(&b.destino(), &mut c).await.unwrap();
    // La segunda edición llega antes que la primera.
    ediciones::anotar(
        &b.pool,
        ORG,
        None,
        &[cambio(
            "E2",
            "M1",
            Tipo::Editado,
            "Versión 3",
            RESIDENTE,
            hace(0, 3),
        )],
    )
    .await
    .unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();
    ediciones::anotar(
        &b.pool,
        ORG,
        None,
        &[
            cambio(
                "E1",
                "M1",
                Tipo::Editado,
                "Versión 2",
                RESIDENTE,
                hace(0, 4),
            ),
            cambio("B1", "M1", Tipo::Eliminado, "", RESIDENTE, hace(0, 2)),
        ],
    )
    .await
    .unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();
    let (t, original, _, eliminado) = mensaje(&b, "M1").await;
    assert_eq!(t, "Versión 3", "la vieja que llegó tarde no pisa la nueva");
    assert_eq!(original.as_deref(), Some("Versión 1"));
    assert!(eliminado.is_some(), "borrado después de editado");

    let id: String = sqlx::query_scalar("SELECT id FROM wa_mensajes WHERE canal_id = 'M1'")
        .fetch_one(&b.pool)
        .await
        .unwrap();
    let v = versiones(&b.pool, ORG, &id).await.unwrap();
    let textos: Vec<&str> = v.iter().map(|x| x.texto.as_str()).collect();
    assert_eq!(textos, ["Versión 1", "Versión 2", "Versión 3"]);
    assert!(v[2].actual && !v[0].actual);
}

#[tokio::test]
async fn en_un_chat_de_persona_nadie_cambia_lo_que_escribio_el_otro() {
    let b = banco().await;
    let persona = "570000000002@s.whatsapp.net";
    let mut c = Falso::default();
    let mut mio = texto("M1", 0, 5, "Mañana a las 7");
    mio.mio = true;
    mio.remitente = "573000000002".into();
    c.chat(persona, "Proveedor", vec![mio, texto("M2", 0, 4, "Listo")]);
    revisar(&b.destino(), &mut c).await.unwrap();
    let en_persona = |c: Cambio| Cambio {
        chat: persona.into(),
        ..c
    };
    ediciones::anotar(
        &b.pool,
        ORG,
        None,
        &[
            // La otra persona no puede borrar ni editar lo mío.
            en_persona(cambio(
                "B1",
                "M1",
                Tipo::Eliminado,
                "",
                RESIDENTE,
                hace(0, 3),
            )),
            en_persona(cambio(
                "E1",
                "M1",
                Tipo::Editado,
                "A las 9",
                RESIDENTE,
                hace(0, 3),
            )),
            // Ni yo lo de ella.
            Cambio {
                mio: true,
                ..en_persona(cambio(
                    "E2",
                    "M2",
                    Tipo::Editado,
                    "No",
                    "573000000002",
                    hace(0, 3),
                ))
            },
        ],
    )
    .await
    .unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();
    for id in ["B1", "E1", "E2"] {
        assert_eq!(estado(&b, id).await, "ignorado", "{id}");
    }
    assert_eq!(
        mensaje(&b, "M1").await,
        ("Mañana a las 7".into(), None, None, None)
    );
    assert_eq!(mensaje(&b, "M2").await, ("Listo".into(), None, None, None));
}

#[tokio::test]
async fn en_un_grupo_lo_mio_no_cambia_lo_del_residente() {
    let b = banco().await;
    let mut c = Falso::default();
    c.chat(GRUPO, "Obra C001", vec![texto("M1", 0, 5, "Llegan 8 m3")]);
    revisar(&b.destino(), &mut c).await.unwrap();
    ediciones::anotar(
        &b.pool,
        ORG,
        None,
        &[Cambio {
            mio: true,
            ..cambio(
                "E1",
                "M1",
                Tipo::Editado,
                "Llegan 80 m3",
                "573000000002",
                hace(0, 3),
            )
        }],
    )
    .await
    .unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(estado(&b, "E1").await, "ignorado");
    assert_eq!(mensaje(&b, "M1").await.0, "Llegan 8 m3");
}

/// El mensaje quedó con el identificador nuevo de WhatsApp («LID») del residente y su edición llega con el número.
#[tokio::test]
async fn la_edicion_del_autor_vale_aunque_su_numero_saliera_en_otra_forma() {
    let b = banco().await;
    let lid = "100000000000001";
    let mut m = texto("M1", 0, 5, "Llegan 8 m3");
    m.remitente = lid.into();
    let mut c = Falso::default();
    c.chat(GRUPO, "Obra C001", vec![m]);
    revisar(&b.destino(), &mut c).await.unwrap();
    ediciones::anotar(
        &b.pool,
        ORG,
        None,
        &[Cambio {
            autor_alterno: Some(lid.into()),
            ..cambio(
                "E1",
                "M1",
                Tipo::Editado,
                "Llegan 80 m3",
                RESIDENTE,
                hace(0, 3),
            )
        }],
    )
    .await
    .unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(estado(&b, "E1").await, "aplicado");
    assert_eq!(mensaje(&b, "M1").await.0, "Llegan 80 m3");
}

#[tokio::test]
async fn lo_que_nunca_llega_caduca_y_borrar_o_restablecer_un_chat_limpia_sus_avisos() {
    let b = banco().await;
    let mut c = Falso::default();
    c.chat(GRUPO, "Obra C001", vec![texto("M1", 0, 5, "Llegan 8 m3")]);
    revisar(&b.destino(), &mut c).await.unwrap();
    ediciones::anotar(
        &b.pool,
        ORG,
        None,
        &[
            cambio(
                "E1",
                "M1",
                Tipo::Editado,
                "Llegan 80 m3",
                RESIDENTE,
                hace(0, 3),
            ),
            cambio(
                "E9",
                "M9",
                Tipo::Editado,
                "nunca llega",
                RESIDENTE,
                hace(0, 3),
            ),
            cambio("R1", "M1", Tipo::Reaccion, "👍", OTRO, hace(0, 3)),
        ],
    )
    .await
    .unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(estado(&b, "E9").await, "pendiente");
    sqlx::query("UPDATE wa_cambios SET recibido = '2026-01-01T00:00:00Z' WHERE id = 'E9'")
        .execute(&b.pool)
        .await
        .unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(estado(&b, "E9").await, "caducado");

    // «Restablecer»: los mensajes vuelven como llegaron y la edición se aplica otra vez.
    sqlx::query(
        "UPDATE wa_mensajes SET texto = 'Llegan 8 m3', texto_original = NULL, editado = NULL",
    )
    .execute(&b.pool)
    .await
    .unwrap();
    ediciones::rehacer_de_chat(&mut b.pool.acquire().await.unwrap(), ORG, GRUPO)
        .await
        .unwrap();
    assert_eq!(
        estado(&b, "R1").await,
        "aplicado",
        "las reacciones no se tocan"
    );
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(mensaje(&b, "M1").await.0, "Llegan 80 m3");

    // «Borrar» el chat se lleva también sus ediciones y reacciones.
    ediciones::borrar_de_chat(&mut b.pool.acquire().await.unwrap(), ORG, GRUPO)
        .await
        .unwrap();
    assert_eq!(b.contar("SELECT COUNT(*) FROM wa_cambios").await, 0);
}

#[tokio::test]
async fn editar_un_mensaje_conserva_en_el_buscador_lo_que_dice_su_audio() {
    let b = banco().await;
    let mut c = Falso::default();
    c.chat(
        GRUPO,
        "Obra C001",
        vec![texto("M1", 0, 2, "Fundida el lunes")],
    );
    revisar(&b.destino(), &mut c).await.unwrap();
    // Whisper deja el texto del audio en la misma fila del buscador (disparador `busqueda_wa_audio`, migración 0020).
    sqlx::query(
        "UPDATE wa_mensajes SET transcripcion = 'formaleta lista', transcripcion_estado = 'hecha'
         WHERE canal_id = 'M1'",
    )
    .execute(&b.pool)
    .await
    .unwrap();
    ediciones::anotar(
        &b.pool,
        ORG,
        None,
        &[cambio(
            "E1",
            "M1",
            Tipo::Editado,
            "Fundida el martes",
            RESIDENTE,
            hace(0, 1),
        )],
    )
    .await
    .unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(estado(&b, "E1").await, "aplicado");
    let buscar = async |palabra: &str| {
        nucleo::busqueda::buscar(&b.pool, ORG, palabra, None, 10)
            .await
            .unwrap()
            .len()
    };
    assert_eq!(buscar("martes").await, 1, "el texto nuevo");
    assert_eq!(buscar("formaleta").await, 1, "lo que dice el audio");
    assert_eq!(buscar("lunes").await, 0, "el texto viejo ya no");
    assert_eq!(
        b.contar("SELECT COUNT(*) FROM busqueda WHERE tipo = 'wa'")
            .await,
        1,
        "una sola fila por mensaje"
    );
}

/// Un audio pasado a texto y una edición cambian solo la fila de su mensaje, encontrada por `busqueda_filas`
/// (migración 0020), no por `objeto_id` (que obligaba a recorrer el buscador entero).
#[tokio::test]
async fn un_audio_y_una_edicion_tocan_solo_la_fila_de_su_mensaje() {
    let b = banco().await;
    let mut c = Falso::default();
    c.chat(
        GRUPO,
        "Obra C001",
        vec![
            texto("M1", 0, 3, "Fundida el lunes"),
            texto("M2", 0, 2, "Llega el acero"),
        ],
    );
    revisar(&b.destino(), &mut c).await.unwrap();
    // Una fila del buscador con el mismo objeto_id que no es la del mensaje (no está en busqueda_filas): si se
    // buscara por objeto_id, también cambiaría.
    sqlx::query(
        "INSERT INTO busqueda (organizacion_id, tipo, objeto_id, fecha, quien, titulo, texto)
         SELECT organizacion_id, 'wa', id, fecha, '', '', 'fila ajena' FROM wa_mensajes WHERE canal_id = 'M1'",
    )
    .execute(&b.pool)
    .await
    .unwrap();
    let textos = async || -> Vec<String> {
        sqlx::query_scalar("SELECT texto FROM busqueda WHERE tipo = 'wa' ORDER BY rowid")
            .fetch_all(&b.pool)
            .await
            .unwrap()
    };
    sqlx::query(
        "UPDATE wa_mensajes SET transcripcion = 'formaleta lista', transcripcion_estado = 'hecha'
         WHERE canal_id = 'M1'",
    )
    .execute(&b.pool)
    .await
    .unwrap();
    let despues_del_audio = textos().await;
    assert!(
        despues_del_audio.contains(&"Fundida el lunes formaleta lista".to_string()),
        "{despues_del_audio:?}"
    );
    assert!(
        despues_del_audio.contains(&"Llega el acero".to_string()),
        "{despues_del_audio:?}"
    );
    assert!(
        despues_del_audio.contains(&"fila ajena".to_string()),
        "{despues_del_audio:?}"
    );
    ediciones::anotar(
        &b.pool,
        ORG,
        None,
        &[cambio(
            "E1",
            "M1",
            Tipo::Editado,
            "Fundida el martes",
            RESIDENTE,
            hace(0, 1),
        )],
    )
    .await
    .unwrap();
    revisar(&b.destino(), &mut c).await.unwrap();
    assert_eq!(estado(&b, "E1").await, "aplicado");
    let mut despues = textos().await;
    despues.sort();
    assert_eq!(
        despues,
        [
            "Fundida el martes formaleta lista",
            "Llega el acero",
            "fila ajena"
        ],
        "solo cambió la fila del mensaje editado, con su audio"
    );
}
