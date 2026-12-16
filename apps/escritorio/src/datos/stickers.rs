//! Lo que pide la pantalla del paso 4.6e, segunda parte: stickers y GIF «recientes», una foto, un .gif o un video
//! propio, editar y borrar «para todos» lo propio, reaccionar, y los stickers que el usuario le deja a Claude en una
//! regla. Todo lo que sale pasa por `tablero::envio` (APAGADO de fábrica: con él apagado, nada sale y los botones
//! dicen lo mismo que «Enviar»). `salida` es el motor; las pruebas usan el canal de mentira.

use std::path::Path;

use tablero::envio;
use tablero::stickers::{self, Permitido, Propio, Reciente};
use whatsapp::motor::salida::Salida;

use super::{Datos, R};

fn texto(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

pub async fn recientes(d: &Datos) -> R<Vec<Reciente>> {
    stickers::recientes(&d.pool, &d.carpeta, d.org())
        .await
        .map_err(|e| format!("{e:#}"))
}

/// Manda un sticker o GIF de «recientes», tal cual llegó (animado, y el GIF con su sonido).
pub async fn enviar_reciente<S: Salida>(
    d: &Datos,
    salida: &S,
    chat_id: &str,
    huella: &str,
    desde: Option<&str>,
) -> R<()> {
    // Apagado, se dice antes de buscar el archivo.
    envio::permitido(&d.config).map_err(texto)?;
    let a = stickers::archivo(&d.pool, &d.carpeta, d.org(), huella)
        .await
        .map_err(texto)?;
    match a.gif {
        Some(forma) => {
            envio::gif(
                &d.pool,
                &d.config,
                d.org(),
                salida,
                chat_id,
                &a.bytes,
                forma,
                desde,
            )
            .await
        }
        None => {
            envio::sticker(
                &d.pool,
                &d.config,
                d.org(),
                salida,
                chat_id,
                &a.bytes,
                desde,
            )
            .await
        }
    }
    .map_err(texto)
}

/// Qué es el archivo que escogió el usuario (foto, .gif o video, y si el video trae sonido).
/// Aparte del hilo de la ventana: un video se lee para ver si trae sonido.
pub async fn revisar_propio(ruta: &str) -> R<Propio> {
    let ruta = Path::new(ruta).to_path_buf();
    tokio::task::spawn_blocking(move || stickers::revisar_propio(&ruta))
        .await
        .map_err(texto)?
        .map_err(texto)
}

/// Manda una foto o un .gif propio como sticker (`como` = «sticker»), o un video como GIF (`como` = «gif»).
pub async fn enviar_propio<S: Salida>(
    d: &Datos,
    salida: &S,
    chat_id: &str,
    ruta: &str,
    como: &str,
    desde: Option<&str>,
) -> R<()> {
    envio::permitido(&d.config).map_err(texto)?;
    let ruta = Path::new(ruta).to_path_buf();
    if como == "gif" {
        let (mp4, forma) = tokio::task::spawn_blocking(move || stickers::gif_propio(&ruta))
            .await
            .map_err(texto)?
            .map_err(texto)?;
        return envio::gif(
            &d.pool,
            &d.config,
            d.org(),
            salida,
            chat_id,
            &mp4,
            forma,
            desde,
        )
        .await
        .map_err(texto);
    }
    // Pasarla a .webp toma un momento: fuera del hilo de la base.
    let webp = tokio::task::spawn_blocking(move || stickers::sticker_propio(&ruta))
        .await
        .map_err(texto)?
        .map_err(texto)?;
    envio::sticker(&d.pool, &d.config, d.org(), salida, chat_id, &webp, desde)
        .await
        .map_err(texto)
}

pub async fn editar<S: Salida>(d: &Datos, salida: &S, mensaje_id: &str, nuevo: &str) -> R<()> {
    envio::editar(&d.pool, &d.config, d.org(), salida, mensaje_id, nuevo)
        .await
        .map_err(texto)
}

pub async fn borrar<S: Salida>(d: &Datos, salida: &S, mensaje_id: &str) -> R<()> {
    envio::borrar(&d.pool, &d.config, d.org(), salida, mensaje_id)
        .await
        .map_err(texto)
}

pub async fn reaccionar<S: Salida>(
    d: &Datos,
    salida: &S,
    mensaje_id: &str,
    emoji: &str,
    desde: Option<&str>,
) -> R<()> {
    envio::reaccionar(
        &d.pool,
        &d.config,
        d.org(),
        salida,
        mensaje_id,
        emoji,
        desde,
    )
    .await
    .map_err(texto)
}

/// Los mensajes de un chat que son «GIF» de WhatsApp (se ven en movimiento y en bucle, sin sonido hasta tocarlos).
pub async fn gifs_chat(d: &Datos, chat_id: &str) -> R<Vec<String>> {
    stickers::gifs_de_chat(&d.pool, d.org(), chat_id)
        .await
        .map_err(texto)
}

pub async fn permitidos(d: &Datos, chat_id: &str) -> R<Vec<Permitido>> {
    stickers::permitidos(&d.pool, d.org(), chat_id)
        .await
        .map_err(texto)
}

pub async fn permitir(d: &Datos, chat_id: &str, huella: &str, nombre: &str) -> R<()> {
    stickers::permitir(&d.pool, &d.carpeta, d.org(), chat_id, huella, nombre)
        .await
        .map_err(texto)
}

pub async fn quitar(d: &Datos, chat_id: &str, nombre: &str) -> R<()> {
    stickers::quitar(&d.pool, d.org(), chat_id, nombre)
        .await
        .map_err(texto)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;
    use whatsapp::motor::salida::{Forma, Hecho, Mentira, proto_video};

    const CHAT: &str = "573000000001@s.whatsapp.net";

    /// Un chat de trabajo con dos stickers iguales (uno animado), uno «Lottie» (no es .webp), un GIF con sonido, un
    /// video normal y un mensaje propio de hace 5 minutos. Todo inventado, en una carpeta temporal.
    async fn base(prendido: bool) -> (tempfile::TempDir, Datos, Vec<u8>, Vec<u8>) {
        let tmp = tempfile::tempdir().unwrap();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let mut config = Config::de_fabrica();
        config.envio.prendido = prendido;
        config.whatsapp.motor = true;
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        let d = Datos {
            carpeta,
            config,
            pool,
        };
        let org = d.org().to_string();
        let animado = {
            let tmp2 = tempfile::tempdir().unwrap();
            let g = tmp2.path().join("a.gif");
            std::fs::write(&g, tablero_gif()).unwrap();
            stickers::sticker_propio(&g).unwrap()
        };
        let mp4 = mp4_con_sonido();
        let lottie = b"PK\x03\x04 lottie".to_vec();
        let gif_proto = proto_video(Some(Forma {
            ancho: 480,
            alto: 270,
            segundos: 3,
        }));
        let video_proto = proto_video(None);
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
             VALUES ('c1', ?, ?, 'Residente', 0, 'trabajo', 'x')",
        )
        .bind(&org)
        .bind(CHAT)
        .execute(&d.pool)
        .await
        .unwrap();
        // (id, tipo, minutos atrás, archivo, medio_proto)
        type Fila<'a> = (&'a str, &'a str, i64, &'a [u8], Option<&'a [u8]>);
        let filas: [Fila; 6] = [
            ("s1", "sticker", 60, &animado, None),
            ("s2", "sticker", 30, &animado, None), // el mismo sticker otra vez: sale una sola vez
            ("lo", "sticker", 20, &lottie, None),
            ("g1", "video", 10, &mp4, Some(&gif_proto)),
            ("v1", "video", 8, b"otro video", Some(&video_proto)),
            ("yo", "texto", 5, b"", None),
        ];
        for (id, tipo, min, archivo, proto) in filas {
            let fecha = (chrono::Utc::now() - chrono::Duration::minutes(min))
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
            sqlx::query(
                "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                     creado) VALUES (?, ?, 'c1', ?, '573000000099', 1, ?, 'Hola', ?, 'x')",
            )
            .bind(id)
            .bind(&org)
            .bind(format!("W{id}"))
            .bind(&fecha)
            .bind(tipo)
            .execute(&d.pool)
            .await
            .unwrap();
            if tipo == "texto" {
                continue;
            }
            let ruta = format!("whatsapp/medios/{id}.bin");
            std::fs::create_dir_all(d.carpeta.raiz().join("whatsapp/medios")).unwrap();
            std::fs::write(d.carpeta.raiz().join(&ruta), archivo).unwrap();
            sqlx::query(
                "INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, ruta, huella)
                 VALUES (?, ?, ?, 'x', ?, ?, ?)",
            )
            .bind(format!("a{id}"))
            .bind(&org)
            .bind(id)
            .bind(tipo)
            .bind(&ruta)
            .bind(stickers::huella(archivo))
            .execute(&d.pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO wa_motor_mensajes (organizacion_id, chat_jid, id, remitente, mio, fecha, recibido,
                     medio_proto) VALUES (?, ?, ?, '573000000099', 1, ?, 'x', ?)",
            )
            .bind(&org)
            .bind(CHAT)
            .bind(format!("W{id}"))
            .bind(&fecha)
            .bind(proto)
            .execute(&d.pool)
            .await
            .unwrap();
        }
        (tmp, d, animado, mp4)
    }

    fn tablero_gif() -> Vec<u8> {
        use image::codecs::gif::GifEncoder;
        use image::{Delay, Frame, Rgba, RgbaImage};
        let mut b = Vec::new();
        {
            let mut e = GifEncoder::new(&mut b);
            for i in 0..3u8 {
                let img = RgbaImage::from_pixel(30, 30, Rgba([i * 80, 50, 90, 255]));
                e.encode_frame(Frame::from_parts(
                    img,
                    0,
                    0,
                    Delay::from_numer_denom_ms(120, 1),
                ))
                .unwrap();
            }
        }
        b
    }

    /// Las cajas de un .mp4 con una pista de video (480×270, 3 s) y una de sonido (no se puede ver; solo se lee).
    fn mp4_con_sonido() -> Vec<u8> {
        fn caja(t: &[u8; 4], datos: &[u8]) -> Vec<u8> {
            let mut v = ((datos.len() + 8) as u32).to_be_bytes().to_vec();
            v.extend_from_slice(t);
            v.extend_from_slice(datos);
            v
        }
        let hdlr = |t: &[u8; 4]| caja(b"hdlr", &[&[0u8; 8][..], t, &[0u8; 12]].concat());
        let mut tkhd = vec![0u8; 84];
        tkhd[76..80].copy_from_slice(&(480u32 << 16).to_be_bytes());
        tkhd[80..84].copy_from_slice(&(270u32 << 16).to_be_bytes());
        let mut mvhd = vec![0u8; 100];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&3000u32.to_be_bytes());
        let moov = [
            caja(b"mvhd", &mvhd),
            caja(
                b"trak",
                &[caja(b"tkhd", &tkhd), caja(b"mdia", &hdlr(b"vide"))].concat(),
            ),
            caja(
                b"trak",
                &[caja(b"tkhd", &[0u8; 84]), caja(b"mdia", &hdlr(b"soun"))].concat(),
            ),
        ]
        .concat();
        [caja(b"ftyp", b"isomiso2"), caja(b"moov", &moov)].concat()
    }

    #[tokio::test]
    async fn recientes_sin_repetir_y_salen_tal_cual_llegaron() {
        let (tmp, d, animado, mp4) = base(true).await;
        let r = recientes(&d).await.unwrap();
        // El GIF (más nuevo) y el sticker animado una sola vez; ni el «Lottie» ni el video normal.
        assert_eq!(r.len(), 2, "{r:?}");
        assert_eq!((r[0].clase.as_str(), r[0].animado), ("gif", true));
        assert_eq!((r[1].clase.as_str(), r[1].animado), ("sticker", true));
        assert_eq!(gifs_chat(&d, "c1").await.unwrap(), ["g1"]);

        let s = Mentira::default();
        enviar_reciente(&d, &s, "c1", &r[1].huella, None)
            .await
            .unwrap();
        enviar_reciente(&d, &s, "c1", &r[0].huella, None)
            .await
            .unwrap();
        assert!(
            enviar_reciente(&d, &s, "c1", "no-existe", None)
                .await
                .is_err()
        );
        // Una foto propia y un .gif propio pasan a sticker; un video con sonido no, pero sale como GIF.
        let gif = tmp.path().join("baile.gif");
        std::fs::write(&gif, tablero_gif()).unwrap();
        let video = tmp.path().join("obra.mp4");
        std::fs::write(&video, &mp4).unwrap();
        assert!(
            revisar_propio(video.to_str().unwrap())
                .await
                .unwrap()
                .sonido
        );
        enviar_propio(&d, &s, "c1", gif.to_str().unwrap(), "sticker", None)
            .await
            .unwrap();
        let e = enviar_propio(&d, &s, "c1", video.to_str().unwrap(), "sticker", None)
            .await
            .unwrap_err();
        assert!(e.contains("GIF"), "{e}");
        enviar_propio(&d, &s, "c1", video.to_str().unwrap(), "gif", None)
            .await
            .unwrap();

        let h = s.hechos();
        assert_eq!(h.len(), 4);
        assert_eq!(
            h[0],
            Hecho::Sticker {
                chat: CHAT.into(),
                webp: animado
            },
            "el animado, tal cual"
        );
        let forma = Forma {
            ancho: 480,
            alto: 270,
            segundos: 3,
        };
        assert_eq!(
            h[1],
            Hecho::Gif {
                chat: CHAT.into(),
                mp4: mp4.clone(),
                forma
            },
            "con su sonido"
        );
        assert!(matches!(&h[2], Hecho::Sticker { webp, .. } if stickers::es_animado(webp)));
        assert_eq!(
            h[3],
            Hecho::Gif {
                chat: CHAT.into(),
                mp4,
                forma
            }
        );

        // Editar, borrar y reaccionar, desde la pantalla.
        editar(&d, &s, "yo", "Hola, ¿cómo va?").await.unwrap();
        reaccionar(&d, &s, "g1", "😂", None).await.unwrap();
        borrar(&d, &s, "yo").await.unwrap();
        assert_eq!(s.hechos().len(), 7);
    }

    #[tokio::test]
    async fn con_el_envio_apagado_los_botones_dicen_lo_mismo_que_enviar() {
        let (_tmp, d, _, _) = base(false).await;
        let s = Mentira::default();
        let huella = recientes(&d).await.unwrap()[0].huella.clone();
        for e in [
            enviar_reciente(&d, &s, "c1", &huella, None)
                .await
                .unwrap_err(),
            enviar_propio(&d, &s, "c1", "x.gif", "sticker", None)
                .await
                .unwrap_err(),
            editar(&d, &s, "yo", "otro").await.unwrap_err(),
            borrar(&d, &s, "yo").await.unwrap_err(),
            reaccionar(&d, &s, "yo", "👍", None).await.unwrap_err(),
        ] {
            assert!(e.contains("El envío está apagado"), "{e}");
        }
        assert!(s.hechos().is_empty());
    }

    #[tokio::test]
    async fn los_stickers_de_la_regla_de_claude() {
        let (_tmp, d, animado, _) = base(false).await;
        let r = recientes(&d).await.unwrap();
        let sticker = r.iter().find(|x| x.clase == "sticker").unwrap();
        let gif = r.iter().find(|x| x.clase == "gif").unwrap();
        let e = permitir(&d, "c1", &sticker.huella, "gracias")
            .await
            .unwrap_err();
        assert!(e.contains("instrucción"), "sin regla, no: {e}");
        tablero::asistente::poner_regla(
            &d.pool,
            d.org(),
            "c1",
            "Agradece si mandan el acta.",
            5,
            true,
        )
        .await
        .unwrap();
        assert!(permitir(&d, "c1", &sticker.huella, "  ").await.is_err());
        assert!(
            permitir(&d, "c1", &gif.huella, "risa").await.is_err(),
            "a Claude solo stickers"
        );
        permitir(&d, "c1", &sticker.huella, " gracias ")
            .await
            .unwrap();
        // El mismo sticker con otro nombre: se cambia el nombre, no se repite.
        permitir(&d, "c1", &sticker.huella, "listo").await.unwrap();
        let p = permitidos(&d, "c1").await.unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(
            (p[0].nombre.as_str(), p[0].huella.as_str()),
            ("listo", sticker.huella.as_str())
        );
        assert!(p[0].ruta.is_some());
        let guardado = tablero::envio::sticker_permitido(&d.pool, d.org(), CHAT, "LISTO")
            .await
            .unwrap();
        assert_eq!(guardado, animado, "el archivo queda en la base, tal cual");
        quitar(&d, "c1", "listo").await.unwrap();
        assert!(permitidos(&d, "c1").await.unwrap().is_empty());
        // Quitar la regla quita sus stickers.
        permitir(&d, "c1", &sticker.huella, "gracias")
            .await
            .unwrap();
        tablero::asistente::poner_regla(&d.pool, d.org(), "c1", "", 5, true)
            .await
            .unwrap();
        assert!(permitidos(&d, "c1").await.unwrap().is_empty());
    }
}
