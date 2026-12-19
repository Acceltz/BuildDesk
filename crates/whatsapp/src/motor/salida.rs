//! Paso 4.6e, segunda parte: lo que sale además del texto (un sticker, editar o borrar «para todos» un mensaje
//! propio, reaccionar). Lo llama solo `tablero::envio`, que mira antes el interruptor de envío (APAGADO) y las reglas
//! (15 minutos para editar, 2 días para borrar, Claude solo lo suyo). [`Salida`] deja cambiar el motor por un canal de
//! mentira ([`Mentira`]) en las pruebas: nada sale de este PC.
//!
//! Con whatsapp-rust 0.8: el sticker se sube con `upload` (tipo Sticker) y va en un `stickerMessage`; la edición es
//! `edit_message` (un aviso MESSAGE_EDIT con el texto nuevo, solo de lo propio); el borrado para todos es
//! `revoke_message` (REVOKE, lo propio) y la reacción `send_reaction` (vacía = quitarla).

use std::future::Future;
use std::sync::Mutex;

use whatsapp_rust::download::MediaType;
use whatsapp_rust::protobuf::MessageField;
use whatsapp_rust::{EditRequest, MessageId, MessageRef, UploadOptions};

use super::*;

/// Lo que salió: el id del mensaje (o del aviso) en WhatsApp y el número propio por el que salió.
#[derive(Debug, Clone, PartialEq)]
pub struct Salio {
    pub id: String,
    pub numero: String,
}

/// Por dónde sale. `desde`: el número propio (en un grupo con varios, el que escogió el usuario; para editar o
/// borrar, el que mandó el mensaje).
pub trait Salida: Sync {
    fn texto(
        &self,
        chat: &str,
        texto: &str,
        desde: Option<&str>,
    ) -> impl Future<Output = Resultado<Salio>> + Send;
    /// Un sticker (.webp de 512×512).
    fn sticker(
        &self,
        chat: &str,
        webp: &[u8],
        desde: Option<&str>,
    ) -> impl Future<Output = Resultado<Salio>> + Send;
    /// Un «GIF» de WhatsApp: un video corto (.mp4) que se ve en bucle; si trae sonido, sale con su sonido.
    fn gif(
        &self,
        chat: &str,
        mp4: &[u8],
        forma: Forma,
        desde: Option<&str>,
    ) -> impl Future<Output = Resultado<Salio>> + Send;
    fn editar(
        &self,
        chat: &str,
        mensaje: &str,
        texto: &str,
        desde: &str,
    ) -> impl Future<Output = Resultado<Salio>> + Send;
    fn borrar(
        &self,
        chat: &str,
        mensaje: &str,
        desde: &str,
    ) -> impl Future<Output = Resultado<Salio>> + Send;
    /// 0.4.4 voz: una nota de voz (PTT): `ogg` es Ogg Opus mono de 48 kHz, con su duración y su forma de onda (64
    /// valores de 0 a 100). Quien no la sabe mandar dice que no.
    fn nota_de_voz(
        &self,
        _chat: &str,
        _ogg: &[u8],
        _segundos: u32,
        _forma: &[u8],
        _desde: Option<&str>,
    ) -> impl Future<Output = Resultado<Salio>> + Send {
        async { Err(Error::Canal("este canal no manda notas de voz".into())) }
    }
    /// `mio`: el mensaje es propio (si no, en un grupo hay que decir quién lo escribió).
    fn reaccionar(
        &self,
        chat: &str,
        mensaje: &str,
        mio: bool,
        emoji: &str,
        desde: Option<&str>,
    ) -> impl Future<Output = Resultado<Salio>> + Send;
}

/// Ancho, alto y segundos de un GIF (0 si no se sabe).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Forma {
    pub ancho: u32,
    pub alto: u32,
    pub segundos: u32,
}

/// Si el archivo de un mensaje (lo que guardó el motor para bajarlo) es un «GIF» de WhatsApp (video con
/// reproducción en bucle), su forma.
pub fn gif_de(medio_proto: &[u8]) -> Option<Forma> {
    let m = wa::Message::decode_from_slice(medio_proto).ok()?;
    let v = m.video_message.as_option()?;
    v.gif_playback.filter(|g| *g).map(|_| Forma {
        ancho: v.width.unwrap_or(0),
        alto: v.height.unwrap_or(0),
        segundos: v.seconds.unwrap_or(0),
    })
}

/// Lo que el motor guarda para bajar el archivo de un video (un GIF si trae `forma`). Para las pruebas de quien
/// necesite un GIF o un video inventado en el buzón.
pub fn proto_video(forma: Option<Forma>) -> Vec<u8> {
    let mut v = wa::message::VideoMessage::default();
    if let Some(f) = forma {
        v.gif_playback = Some(true);
        v.width = Some(f.ancho);
        v.height = Some(f.alto);
        v.seconds = Some(f.segundos);
    }
    let mut m = wa::Message::default();
    m.video_message = MessageField::some(v);
    m.encode_to_vec()
}

/// La salida de verdad: el motor del número del chat. Si ese número no está conectado, no sale por otro.
pub struct PorMotor<'a> {
    pub pool: &'a SqlitePool,
    pub org: &'a str,
    pub panel: &'a Panel,
}

fn fallo(que: &str, e: impl std::fmt::Display) -> Error {
    Error::Canal(format!("WhatsApp no recibió {que}: {e}"))
}

impl PorMotor<'_> {
    async fn cliente(
        &self,
        chat: &str,
        desde: Option<&str>,
    ) -> Resultado<(String, String, Arc<Client>)> {
        let numero = numeros::para_enviar(self.pool, self.org, chat, desde).await?;
        let cuentas = numeros::cuentas_de(self.pool, self.org, &numero).await?;
        let (cuenta, cliente) = self.panel.conectado(&cuentas).ok_or_else(|| {
            Error::Canal(format!(
                "el número +{numero} de este chat no está conectado: no salió nada (mire Sistema › Cuentas › WhatsApp)"
            ))
        })?;
        Ok((numero, cuenta, cliente))
    }
}

fn id_de(mensaje: &str) -> Resultado<MessageId> {
    MessageId::new(mensaje).map_err(|e| Error::Canal(format!("mensaje raro: {e}")))
}

impl Salida for PorMotor<'_> {
    async fn texto(&self, chat: &str, texto: &str, desde: Option<&str>) -> Resultado<Salio> {
        // Versión 3.8 (n.º 543): el número se averigua ANTES de mandar; si fallara después, un mensaje que sí salió
        // quedaría como «No salió» y se podría mandar dos veces.
        let numero = numeros::para_enviar(self.pool, self.org, chat, desde).await?;
        let id = enviar(self.pool, self.org, self.panel, chat, texto, desde).await?;
        Ok(Salio { id, numero })
    }

    async fn sticker(&self, chat: &str, webp: &[u8], desde: Option<&str>) -> Resultado<Salio> {
        let (numero, cuenta, cliente) = self.cliente(chat, desde).await?;
        let jid = jid_whatsapp(chat)?;
        let subido = cliente
            .upload(webp.to_vec(), MediaType::Sticker, UploadOptions::default())
            .await
            .map_err(|e| fallo("el sticker", e))?;
        let mut s = wa::message::StickerMessage::default();
        s.url = Some(subido.url);
        s.direct_path = Some(subido.direct_path);
        s.media_key = Some(subido.media_key.to_vec());
        s.file_sha256 = Some(subido.file_sha256.to_vec());
        s.file_enc_sha256 = Some(subido.file_enc_sha256.to_vec());
        s.file_length = Some(subido.file_length);
        s.media_key_timestamp = Some(subido.media_key_timestamp);
        s.mimetype = Some("image/webp".into());
        s.width = Some(512);
        s.height = Some(512);
        s.is_animated = Some(animado(webp));
        let mut msg = wa::Message::default();
        msg.sticker_message = MessageField::some(s);
        let id = self
            .mandar_medio(&cliente, &cuenta, chat, jid, msg, "el sticker")
            .await?;
        Ok(Salio { id, numero })
    }

    async fn gif(
        &self,
        chat: &str,
        mp4: &[u8],
        forma: Forma,
        desde: Option<&str>,
    ) -> Resultado<Salio> {
        let (numero, cuenta, cliente) = self.cliente(chat, desde).await?;
        let jid = jid_whatsapp(chat)?;
        let subido = cliente
            .upload(mp4.to_vec(), MediaType::Video, UploadOptions::default())
            .await
            .map_err(|e| fallo("el GIF", e))?;
        let mut v = wa::message::VideoMessage::default();
        v.url = Some(subido.url);
        v.direct_path = Some(subido.direct_path);
        v.media_key = Some(subido.media_key.to_vec());
        v.file_sha256 = Some(subido.file_sha256.to_vec());
        v.file_enc_sha256 = Some(subido.file_enc_sha256.to_vec());
        v.file_length = Some(subido.file_length);
        v.media_key_timestamp = Some(subido.media_key_timestamp);
        v.streaming_sidecar = subido.streaming_sidecar;
        v.mimetype = Some("video/mp4".into());
        v.gif_playback = Some(true);
        v.width = (forma.ancho > 0).then_some(forma.ancho);
        v.height = (forma.alto > 0).then_some(forma.alto);
        v.seconds = Some(forma.segundos);
        let mut msg = wa::Message::default();
        msg.video_message = MessageField::some(v);
        let id = self
            .mandar_medio(&cliente, &cuenta, chat, jid, msg, "el GIF")
            .await?;
        Ok(Salio { id, numero })
    }

    // 0.4.4 voz: la nota se sube como PTT (las claves de los audios) y va en un `audioMessage` con `ptt`, sus segundos
    // y su forma de onda, como las que graba el celular.
    async fn nota_de_voz(
        &self,
        chat: &str,
        ogg: &[u8],
        segundos: u32,
        forma: &[u8],
        desde: Option<&str>,
    ) -> Resultado<Salio> {
        let (numero, cuenta, cliente) = self.cliente(chat, desde).await?;
        let jid = jid_whatsapp(chat)?;
        let subido = cliente
            .upload(ogg.to_vec(), MediaType::Ptt, UploadOptions::default())
            .await
            .map_err(|e| fallo("la nota de voz", e))?;
        let mut a = wa::message::AudioMessage::default();
        a.url = Some(subido.url);
        a.direct_path = Some(subido.direct_path);
        a.media_key = Some(subido.media_key.to_vec());
        a.file_sha256 = Some(subido.file_sha256.to_vec());
        a.file_enc_sha256 = Some(subido.file_enc_sha256.to_vec());
        a.file_length = Some(subido.file_length);
        a.media_key_timestamp = Some(subido.media_key_timestamp);
        a.mimetype = Some("audio/ogg; codecs=opus".into());
        a.seconds = Some(segundos);
        a.ptt = Some(true);
        a.waveform = (!forma.is_empty()).then(|| forma.to_vec());
        let mut msg = wa::Message::default();
        msg.audio_message = MessageField::some(a);
        let id = self
            .mandar_medio(&cliente, &cuenta, chat, jid, msg, "la nota de voz")
            .await?;
        Ok(Salio { id, numero })
    }

    async fn editar(
        &self,
        chat: &str,
        mensaje: &str,
        texto: &str,
        desde: &str,
    ) -> Resultado<Salio> {
        let (numero, _, cliente) = self.cliente(chat, Some(desde)).await?;
        let jid = jid_whatsapp(chat)?;
        let destino = MessageRef::new(&jid, id_de(mensaje)?, None, true)
            .map_err(|e| fallo("la edición", e))?;
        let r = cliente
            .edit_message(EditRequest::new(destino, wa::Message::text(texto)))
            .await
            .map_err(|e| fallo("la edición", e))?;
        info!("WhatsApp: se editó un mensaje propio");
        Ok(Salio {
            id: r.message_id.to_string(),
            numero,
        })
    }

    async fn borrar(&self, chat: &str, mensaje: &str, desde: &str) -> Resultado<Salio> {
        let (numero, _, cliente) = self.cliente(chat, Some(desde)).await?;
        let jid = jid_whatsapp(chat)?;
        let destino = MessageRef::new(&jid, id_de(mensaje)?, None, true)
            .map_err(|e| fallo("el borrado", e))?;
        let r = cliente
            .revoke_message(&destino)
            .await
            .map_err(|e| fallo("el borrado", e))?;
        info!("WhatsApp: se borró para todos un mensaje propio");
        Ok(Salio {
            id: r.message_id.to_string(),
            numero,
        })
    }

    async fn reaccionar(
        &self,
        chat: &str,
        mensaje: &str,
        mio: bool,
        emoji: &str,
        desde: Option<&str>,
    ) -> Resultado<Salio> {
        let (numero, _, cliente) = self.cliente(chat, desde).await?;
        let jid = jid_whatsapp(chat)?;
        // En un grupo, lo de otro va con su autor, como lo nombró WhatsApp (igual que «Pedir a quien lo envió»).
        let autor: Option<Jid> = if jid.server.as_str() == "g.us" && !mio {
            let fila: Option<(String, Option<String>)> = sqlx::query_as(
                "SELECT remitente, remitente_jid FROM wa_motor_mensajes
                 WHERE organizacion_id = ? AND chat_jid = ? AND id = ?",
            )
            .bind(self.org)
            .bind(chat)
            .bind(mensaje)
            .fetch_optional(self.pool)
            .await?;
            match fila {
                Some((_, Some(j))) => j.parse().ok(),
                Some((r, None)) => Some(autor_viejo(&cliente, &r).await),
                None => None,
            }
        } else {
            None
        };
        let destino = MessageRef::new(&jid, id_de(mensaje)?, autor.as_ref(), mio)
            .map_err(|e| fallo("la reacción", e))?;
        let r = cliente
            .send_reaction(&destino, emoji)
            .await
            .map_err(|e| fallo("la reacción", e))?;
        info!("WhatsApp: se envió una reacción");
        Ok(Salio {
            id: r.message_id.to_string(),
            numero,
        })
    }
}

impl PorMotor<'_> {
    /// Manda un archivo ya subido y lo anota en el buzón como cualquiera que llega: la revisión lo pasa al chat y
    /// baja su archivo.
    async fn mandar_medio(
        &self,
        cliente: &Client,
        cuenta: &str,
        chat: &str,
        jid: Jid,
        msg: wa::Message,
        que: &str,
    ) -> Resultado<String> {
        let enviado = cliente
            .send_message(jid, msg.clone())
            .await
            .map_err(|e| fallo(que, e))?;
        let id = enviado.message_id.to_string();
        if let Some((texto, medio, _)) = contenido(&msg) {
            let fila = Fila {
                chat: chat.to_string(),
                chat_nombre: None,
                es_grupo: chat.ends_with("@g.us"),
                id: id.clone(),
                remitente: String::new(),
                remitente_nombre: None,
                mio: true,
                fecha: Utc::now(),
                texto,
                citado: None,
                medio,
                remitente_jid: None,
            };
            match guardar(self.pool, self.org, cuenta, &[fila]).await {
                Ok(()) => self.panel.llego.notify_one(),
                Err(e) => warn!("WhatsApp: salió {que}, pero no se pudo anotar en el buzón: {e}"),
            }
        }
        info!("WhatsApp: se envió {que} a un chat");
        Ok(id)
    }
}

/// Un .webp animado trae el bloque «ANIM».
fn animado(webp: &[u8]) -> bool {
    webp.windows(4).take(64).any(|w| w == b"ANIM")
}

/// Lo que «salió» por el canal de mentira de las pruebas.
#[derive(Debug, Clone, PartialEq)]
pub enum Hecho {
    Texto {
        chat: String,
        texto: String,
    },
    Sticker {
        chat: String,
        webp: Vec<u8>,
    },
    Gif {
        chat: String,
        mp4: Vec<u8>,
        forma: Forma,
    },
    /// 0.4.4 voz.
    NotaDeVoz {
        chat: String,
        ogg: Vec<u8>,
        segundos: u32,
    },
    Editar {
        chat: String,
        mensaje: String,
        texto: String,
    },
    Borrar {
        chat: String,
        mensaje: String,
    },
    Reaccion {
        chat: String,
        mensaje: String,
        emoji: String,
    },
}

/// El canal de mentira para las pruebas: no se conecta a nada, solo anota lo que habría salido. Sale siempre por el
/// número `numero` (o el que se le pida).
pub struct Mentira {
    pub numero: String,
    pub hechos: Mutex<Vec<Hecho>>,
}

impl Default for Mentira {
    fn default() -> Self {
        Mentira {
            numero: "573000000099".into(),
            hechos: Mutex::new(Vec::new()),
        }
    }
}

impl Mentira {
    pub fn hechos(&self) -> Vec<Hecho> {
        self.hechos
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn anotar(&self, h: Hecho, desde: Option<&str>) -> Salio {
        let mut hechos = self.hechos.lock().unwrap_or_else(|e| e.into_inner());
        hechos.push(h);
        Salio {
            id: format!("MENTIRA{}", hechos.len()),
            numero: desde.unwrap_or(&self.numero).to_string(),
        }
    }
}

impl Salida for Mentira {
    async fn texto(&self, chat: &str, texto: &str, desde: Option<&str>) -> Resultado<Salio> {
        let h = Hecho::Texto {
            chat: chat.into(),
            texto: texto.into(),
        };
        Ok(self.anotar(h, desde))
    }

    async fn sticker(&self, chat: &str, webp: &[u8], desde: Option<&str>) -> Resultado<Salio> {
        let h = Hecho::Sticker {
            chat: chat.into(),
            webp: webp.to_vec(),
        };
        Ok(self.anotar(h, desde))
    }

    async fn gif(
        &self,
        chat: &str,
        mp4: &[u8],
        forma: Forma,
        desde: Option<&str>,
    ) -> Resultado<Salio> {
        let h = Hecho::Gif {
            chat: chat.into(),
            mp4: mp4.to_vec(),
            forma,
        };
        Ok(self.anotar(h, desde))
    }

    async fn nota_de_voz(
        &self,
        chat: &str,
        ogg: &[u8],
        segundos: u32,
        _forma: &[u8],
        desde: Option<&str>,
    ) -> Resultado<Salio> {
        let h = Hecho::NotaDeVoz {
            chat: chat.into(),
            ogg: ogg.to_vec(),
            segundos,
        };
        Ok(self.anotar(h, desde))
    }

    async fn editar(
        &self,
        chat: &str,
        mensaje: &str,
        texto: &str,
        desde: &str,
    ) -> Resultado<Salio> {
        let h = Hecho::Editar {
            chat: chat.into(),
            mensaje: mensaje.into(),
            texto: texto.into(),
        };
        Ok(self.anotar(h, Some(desde)))
    }

    async fn borrar(&self, chat: &str, mensaje: &str, desde: &str) -> Resultado<Salio> {
        let h = Hecho::Borrar {
            chat: chat.into(),
            mensaje: mensaje.into(),
        };
        Ok(self.anotar(h, Some(desde)))
    }

    async fn reaccionar(
        &self,
        chat: &str,
        mensaje: &str,
        _mio: bool,
        emoji: &str,
        desde: Option<&str>,
    ) -> Resultado<Salio> {
        let h = Hecho::Reaccion {
            chat: chat.into(),
            mensaje: mensaje.into(),
            emoji: emoji.into(),
        };
        Ok(self.anotar(h, desde))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reconoce_un_gif_de_whatsapp() {
        let f = Forma {
            ancho: 480,
            alto: 270,
            segundos: 3,
        };
        assert_eq!(gif_de(&proto_video(Some(f))), Some(f));
        assert_eq!(
            gif_de(&proto_video(None)),
            None,
            "un video normal no es GIF"
        );
        assert_eq!(gif_de(b"basura"), None);
    }

    #[test]
    fn reconoce_un_sticker_animado() {
        assert!(animado(b"RIFF\0\0\0\0WEBPVP8X\0\0\0\0\0\0\0\0\0\0ANIM"));
        assert!(!animado(b"RIFF\0\0\0\0WEBPVP8L\0\0\0\0"));
    }
}
