//! Buzón IMAP (Gmail con contraseña de aplicación y hosting). Lee sin cambiar nada: abre las carpetas con
//! EXAMINE (solo lectura) y pide los correos con BODY.PEEK, así no los marca como leídos. Lo único que escribe es
//! la copia en Enviados de lo que el Tablero envía (paso 4.3d, con el envío prendido).

use std::fmt;
use std::time::Duration;

use async_imap::types::NameAttribute;
use chrono::NaiveDate;
use futures::TryStreamExt;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::time::timeout;

use crate::guardar::Guardados;
use crate::{Buzon, CarpetaCorreo, Cursor, Error, Lote, Mensaje, Resultado};

/// Correos por lote: cada lote se guarda con su cursor antes de pedir el siguiente.
const POR_LOTE: usize = 25;
/// Tiempo máximo para cualquier paso con el servidor (al descargar, para cada correo: un lote de correos
/// pesados por una conexión lenta tarda más que esto y no debe fallar siempre en el mismo lote).
const ESPERA: Duration = Duration::from_secs(120);
/// Nombres comunes de la carpeta de enviados, si el servidor no la marca como \Sent.
const ENVIADOS: &[&str] = &[
    "sent",
    "sent items",
    "sent mail",
    "sent messages",
    "enviados",
    "elementos enviados",
    "correo enviado",
    "mensajes enviados",
];

pub trait Flujo: AsyncRead + AsyncWrite + Unpin + Send + fmt::Debug {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + fmt::Debug> Flujo for T {}
type Sesion = async_imap::Session<Box<dyn Flujo>>;

/// Cómo conectarse. `tls = false` solo se acepta contra el mismo PC (pruebas).
#[derive(Clone)]
pub struct ImapConfig {
    pub servidor: String,
    pub puerto: u16,
    pub usuario: String,
    pub clave: String,
    pub tls: bool,
}

// A mano para que la clave nunca salga en un registro.
impl fmt::Debug for ImapConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImapConfig")
            .field("servidor", &self.servidor)
            .field("puerto", &self.puerto)
            .field("usuario", &self.usuario)
            .field("tls", &self.tls)
            .finish_non_exhaustive()
    }
}

async fn a_tiempo<T, E: fmt::Display>(
    paso: &str,
    espera: Duration,
    f: impl Future<Output = Result<T, E>>,
    error: fn(String) -> Error,
) -> Resultado<T> {
    match timeout(espera, f).await {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(error(format!("{paso}: {e}"))),
        Err(_) => Err(Error::Conexion(format!(
            "{paso}: el servidor no respondió a tiempo"
        ))),
    }
}

/// El mismo PC: el único lugar donde se permite IMAP sin cifrar (pruebas).
pub fn es_local(servidor: &str) -> bool {
    matches!(servidor, "127.0.0.1" | "localhost" | "::1")
}

/// Conecta e inicia sesión.
pub async fn conectar(cfg: &ImapConfig) -> Resultado<Sesion> {
    conectar_con(cfg, ESPERA).await
}

async fn conectar_con(cfg: &ImapConfig, espera: Duration) -> Resultado<Sesion> {
    if !cfg.tls && !es_local(&cfg.servidor) {
        return Err(Error::Config(
            "IMAP sin cifrar solo se permite en pruebas locales".into(),
        ));
    }
    let tcp = a_tiempo(
        "conectar",
        espera,
        TcpStream::connect((cfg.servidor.as_str(), cfg.puerto)),
        Error::Conexion,
    )
    .await?;
    let flujo: Box<dyn Flujo> = if cfg.tls {
        Box::new(
            a_tiempo(
                "cifrar la conexión",
                espera,
                async_native_tls::connect(cfg.servidor.as_str(), tcp),
                Error::Conexion,
            )
            .await?,
        )
    } else {
        Box::new(tcp)
    };
    let mut cliente = async_imap::Client::new(flujo);
    match timeout(espera, cliente.read_response()).await {
        Ok(Ok(Some(_))) => {}
        _ => {
            return Err(Error::Conexion(
                "el servidor no saludó como un servidor IMAP".into(),
            ));
        }
    }
    match timeout(espera, cliente.login(&cfg.usuario, &cfg.clave)).await {
        Ok(Ok(sesion)) => Ok(sesion),
        Ok(Err((e, _))) => Err(Error::Autenticacion(e.to_string())),
        Err(_) => Err(Error::Conexion(
            "iniciar sesión: el servidor no respondió a tiempo".into(),
        )),
    }
}

/// Prueba la conexión y la clave (para `builddesk-consola correo agregar`).
pub async fn probar(cfg: &ImapConfig) -> Resultado<()> {
    probar_con(cfg, ESPERA).await
}

/// 0.4.5 conexión: como [`probar`], con otro tiempo máximo por paso («Probar» de Sistema no espera dos minutos a un
/// servidor que no contesta).
pub async fn probar_con(cfg: &ImapConfig, espera: Duration) -> Resultado<()> {
    let mut s = conectar_con(cfg, espera).await?;
    a_tiempo(
        "abrir Recibidos",
        espera,
        s.examine("INBOX"),
        Error::Servidor,
    )
    .await?;
    let _ = timeout(Duration::from_secs(10), s.logout()).await;
    Ok(())
}

/// Paso 4.3d: deja en Enviados la copia de un correo que salió por SMTP (los hosting no la guardan solos; Gmail
/// sí, por eso a Gmail no se le pide). `false`: el servidor no tiene carpeta de enviados.
pub async fn guardar_enviado(cfg: &ImapConfig, mime: &[u8]) -> Resultado<bool> {
    let mut s = conectar(cfg).await?;
    let enviados = ImapBuzon::especiales(&mut s, ESPERA).await?.enviados;
    if let Some(carpeta) = &enviados {
        a_tiempo(
            "guardar la copia en Enviados",
            ESPERA,
            s.append(carpeta, Some("(\\Seen)"), None, mime),
            Error::Servidor,
        )
        .await?;
    }
    let _ = timeout(Duration::from_secs(10), s.logout()).await;
    Ok(enviados.is_some())
}

/// Carpetas que no se llaman igual en todos los servidores (None: no tiene).
#[derive(Clone, Default)]
struct Especiales {
    enviados: Option<String>,
    archivo: Option<String>,
    /// El archivo es «Todos» de Gmail: trae también lo de Recibidos y Enviados, que se excluye al buscar.
    gmail: bool,
}

pub struct ImapBuzon {
    cfg: ImapConfig,
    sesion: Option<Sesion>,
    especiales: Option<Especiales>,
    /// Carpeta abierta y su uidvalidity.
    abierta: Option<(CarpetaCorreo, u32)>,
    pendientes: Vec<u32>,
    buscado: bool,
    /// La carpeta se reinició (otro uidvalidity): antes de bajar cada tanda se miran sus Message-ID y no se baja
    /// lo que ya está guardado (4.4b, punto 16).
    cuadrando: bool,
    espera: Duration,
}

impl ImapBuzon {
    pub fn nuevo(cfg: ImapConfig) -> Self {
        Self {
            cfg,
            sesion: None,
            especiales: None,
            abierta: None,
            pendientes: Vec::new(),
            buscado: false,
            cuadrando: false,
            espera: ESPERA,
        }
    }

    /// Otro tiempo máximo por paso (las pruebas no esperan dos minutos a un servidor que no contesta).
    pub fn con_espera(mut self, espera: Duration) -> Self {
        self.espera = espera;
        self
    }

    async fn especiales(sesion: &mut Sesion, espera: Duration) -> Resultado<Especiales> {
        let nombres: Vec<async_imap::types::Name> = a_tiempo(
            "listar carpetas",
            espera,
            async { sesion.list(Some(""), Some("*")).await?.try_collect().await },
            Error::Servidor,
        )
        .await?;
        let con = |marca: NameAttribute<'static>| {
            nombres
                .iter()
                .find(|n| n.attributes().contains(&marca))
                .map(|n| n.name().to_string())
        };
        let enviados = con(NameAttribute::Sent).or_else(|| {
            nombres
                .iter()
                .find(|n| {
                    let ultimo = n
                        .name()
                        .rsplit(['/', '.'])
                        .next()
                        .unwrap_or("")
                        .to_lowercase();
                    ENVIADOS.contains(&ultimo.as_str())
                })
                .map(|n| n.name().to_string())
        });
        let (archivo, gmail) = match con(NameAttribute::Archive) {
            Some(a) => (Some(a), false),
            None => match con(NameAttribute::All) {
                // «Todos» sin poder excluir Recibidos y Enviados traería todo otra vez: no se lee.
                Some(todos) => {
                    let capacidades = a_tiempo(
                        "pedir capacidades",
                        espera,
                        sesion.capabilities(),
                        Error::Servidor,
                    )
                    .await?;
                    if capacidades.has_str("X-GM-EXT-1") {
                        (Some(todos), true)
                    } else {
                        (None, false)
                    }
                }
                None => (None, false),
            },
        };
        Ok(Especiales {
            enviados,
            archivo,
            gmail,
        })
    }
}

impl Buzon for ImapBuzon {
    async fn lote(
        &mut self,
        carpeta: CarpetaCorreo,
        cursor: &Cursor,
        desde: NaiveDate,
        ya: &Guardados<'_>,
    ) -> Resultado<Lote> {
        let r = self.leer_lote(carpeta, cursor, desde, ya).await;
        if r.is_err() {
            // Tras un error la conexión puede quedar a medias: la próxima vez se empieza limpio.
            self.sesion = None;
            self.abierta = None;
            self.pendientes.clear();
            self.buscado = false;
        }
        r
    }

    async fn cerrar(&mut self) {
        if let Some(mut s) = self.sesion.take() {
            let _ = timeout(Duration::from_secs(10), s.logout()).await;
        }
    }
}

impl ImapBuzon {
    async fn leer_lote(
        &mut self,
        carpeta: CarpetaCorreo,
        cursor: &Cursor,
        desde: NaiveDate,
        ya: &Guardados<'_>,
    ) -> Resultado<Lote> {
        if self.sesion.is_none() {
            self.sesion = Some(conectar_con(&self.cfg, self.espera).await?);
        }
        let sesion = self.sesion.as_mut().expect("conectada");
        if self.especiales.is_none() {
            self.especiales = Some(Self::especiales(sesion, self.espera).await?);
        }
        let especiales = self.especiales.clone().expect("leídas");
        let nombre = match carpeta {
            CarpetaCorreo::Recibidos => Some("INBOX".to_string()),
            CarpetaCorreo::Enviados => especiales.enviados,
            CarpetaCorreo::Archivo => especiales.archivo,
        };
        let Some(nombre) = nombre else {
            return Ok(Lote {
                cursor: cursor.clone(),
                ..Lote::default()
            });
        };
        if self.abierta.map(|(c, _)| c) != Some(carpeta) {
            let buzon = a_tiempo(
                "abrir la carpeta",
                self.espera,
                sesion.examine(&nombre),
                Error::Servidor,
            )
            .await?;
            self.abierta = Some((carpeta, buzon.uid_validity.unwrap_or(0)));
            self.pendientes.clear();
            self.buscado = false;
        }
        let uidvalidity = self.abierta.expect("abierta").1;
        let reiniciada = cursor
            .uidvalidity
            .is_some_and(|v| v != i64::from(uidvalidity));
        let base = if reiniciada || cursor.uidvalidity.is_none() {
            0
        } else {
            cursor.ultimo_uid.unwrap_or(0).clamp(0, i64::from(u32::MAX)) as u32
        };

        if !self.buscado {
            let mut consulta = if base == 0 {
                format!("SINCE {}", desde.format("%d-%b-%Y"))
            } else {
                format!("UID {}:*", base.saturating_add(1))
            };
            if carpeta == CarpetaCorreo::Archivo && especiales.gmail {
                consulta = format!("X-GM-RAW \"-in:inbox -in:sent -in:drafts\" {consulta}");
            }
            let encontrados = a_tiempo(
                "buscar correos",
                self.espera,
                sesion.uid_search(consulta),
                Error::Servidor,
            )
            .await?;
            // «UID n:*» devuelve el último aunque sea menor que n: se descarta.
            let mut uids: Vec<u32> = encontrados.into_iter().filter(|u| *u > base).collect();
            uids.sort_unstable();
            self.pendientes = uids;
            self.buscado = true;
            self.cuadrando = reiniciada;
        }

        let tanda: Vec<u32> = self
            .pendientes
            .drain(..self.pendientes.len().min(POR_LOTE))
            .collect();
        let por_bajar = if self.cuadrando && !tanda.is_empty() {
            self.sin_guardar(&tanda, ya).await?
        } else {
            tanda.clone()
        };
        // Primero la tanda entera; si falla, de a uno: el que falla dos veces con el servidor respondiendo se deja
        // pasar (anotado), así un solo correo no para la cuenta para siempre (4.4b, punto 4).
        let (mensajes, saltados) = match self.bajar(&por_bajar).await {
            Ok(m) => (m, Vec::new()),
            Err(e) => {
                tracing::warn!(
                    "{}: la tanda no bajó ({e}); se prueba de a uno",
                    self.cfg.usuario
                );
                self.sesion = None;
                self.de_a_uno(carpeta, &nombre, uidvalidity, &por_bajar)
                    .await?
            }
        };
        let ultimo = tanda.iter().copied().max().unwrap_or(0).max(base);
        let hay_mas = !self.pendientes.is_empty();
        if !hay_mas {
            self.buscado = false;
            self.cuadrando = false;
        }
        Ok(Lote {
            mensajes,
            cursor: Cursor {
                uidvalidity: Some(i64::from(uidvalidity)),
                ultimo_uid: Some(i64::from(ultimo)),
                enlace: None,
            },
            hay_mas,
            reiniciada,
            saltados,
        })
    }

    /// Vuelve a conectar y abrir la carpeta (después de una falla). Si la carpeta cambió entretanto, error: la
    /// próxima revisión empieza de nuevo.
    async fn reabrir(
        &mut self,
        carpeta: CarpetaCorreo,
        nombre: &str,
        uidvalidity: u32,
    ) -> Resultado<()> {
        let mut s = conectar_con(&self.cfg, self.espera).await?;
        let b = a_tiempo(
            "abrir la carpeta",
            self.espera,
            s.examine(nombre),
            Error::Servidor,
        )
        .await?;
        if b.uid_validity.unwrap_or(0) != uidvalidity {
            return Err(Error::Servidor("la carpeta cambió en el servidor".into()));
        }
        self.sesion = Some(s);
        self.abierta = Some((carpeta, uidvalidity));
        Ok(())
    }

    /// Baja los correos de a uno, hasta dos intentos cada uno. Si no se puede volver a conectar, o no bajó ninguno
    /// (Gmail «Temporary System Error», Exchange «authenticated but not connected»), es el servidor y no un correo:
    /// error, y nada se deja pasar. Solo se deja pasar uno que falla cuando otro de la tanda sí bajó.
    async fn de_a_uno(
        &mut self,
        carpeta: CarpetaCorreo,
        nombre: &str,
        uidvalidity: u32,
        uids: &[u32],
    ) -> Resultado<(Vec<Mensaje>, Vec<String>)> {
        let (mut mensajes, mut saltados) = (Vec::new(), Vec::new());
        let mut ultimo_error = None;
        for &uid in uids {
            let mut bajado = None;
            for _ in 0..2 {
                if self.sesion.is_none() {
                    self.reabrir(carpeta, nombre, uidvalidity).await?;
                }
                match self.bajar(&[uid]).await {
                    Ok(m) => {
                        bajado = Some(m);
                        break;
                    }
                    Err(e) => {
                        tracing::warn!("{}: el correo {uid} no bajó: {e}", self.cfg.usuario);
                        self.sesion = None;
                        ultimo_error = Some(e);
                    }
                }
            }
            match bajado {
                Some(m) => mensajes.extend(m),
                None => saltados.push(uid.to_string()),
            }
        }
        if mensajes.is_empty()
            && let Some(e) = ultimo_error
        {
            return Err(e);
        }
        Ok((mensajes, saltados))
    }

    /// De la tanda, los que no están guardados desde esta cuenta (por su Message-ID; sin él, se bajan).
    async fn sin_guardar(&mut self, uids: &[u32], ya: &Guardados<'_>) -> Resultado<Vec<u32>> {
        let sesion = self.sesion.as_mut().expect("conectada");
        let lista = uids
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let mut respuestas = a_tiempo(
            "leer los encabezados",
            self.espera,
            sesion.uid_fetch(lista, "(UID BODY.PEEK[HEADER.FIELDS (MESSAGE-ID)])"),
            Error::Servidor,
        )
        .await?;
        let mut ids = std::collections::HashMap::new();
        loop {
            match timeout(self.espera, respuestas.try_next()).await {
                Ok(Ok(Some(r))) => {
                    if let (Some(uid), Some(h)) = (r.uid, r.header()) {
                        let l = crate::lectura::leer(h);
                        if !l.message_id.starts_with("sin-id-") {
                            ids.insert(uid, l.message_id);
                        }
                    }
                }
                Ok(Ok(None)) => break,
                Ok(Err(e)) => return Err(Error::Servidor(format!("leer los encabezados: {e}"))),
                Err(_) => {
                    return Err(Error::Conexion(
                        "leer los encabezados: el servidor no respondió a tiempo".into(),
                    ));
                }
            }
        }
        drop(respuestas);
        let mut faltan = Vec::new();
        for &uid in uids {
            match ids.get(&uid) {
                Some(id) if ya.tiene(id).await? => {}
                _ => faltan.push(uid),
            }
        }
        Ok(faltan)
    }

    /// Baja esos correos (con la sesión abierta en su carpeta).
    async fn bajar(&mut self, tanda: &[u32]) -> Resultado<Vec<Mensaje>> {
        let sesion = self.sesion.as_mut().expect("conectada");
        let mut mensajes = Vec::with_capacity(tanda.len());
        if !tanda.is_empty() {
            let lista = tanda
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let mut respuestas = a_tiempo(
                "descargar correos",
                self.espera,
                sesion.uid_fetch(lista, "(UID BODY.PEEK[])"),
                Error::Servidor,
            )
            .await?;
            // El tiempo máximo es por correo y no por lote: 25 correos pesados por una conexión lenta no caben
            // en dos minutos, y el lote fallaría igual en cada revisión sin avanzar nunca.
            loop {
                let r = match timeout(self.espera, respuestas.try_next()).await {
                    Ok(Ok(Some(r))) => r,
                    Ok(Ok(None)) => break,
                    Ok(Err(e)) => return Err(Error::Servidor(format!("descargar correos: {e}"))),
                    Err(_) => {
                        return Err(Error::Conexion(
                            "descargar correos: el servidor no respondió a tiempo".into(),
                        ));
                    }
                };
                if let (Some(uid), Some(cuerpo)) = (r.uid, r.body())
                    && tanda.contains(&uid)
                {
                    mensajes.push(Mensaje {
                        id_servidor: uid.to_string(),
                        crudo: cuerpo.to_vec(),
                        enlace_web: None,
                    });
                }
            }
            drop(respuestas);
            // Si la conexión se cierra a mitad, o el servidor contesta «NO» (Gmail «Temporary System Error»), la
            // descarga termina «bien» pero con menos correos, y el cursor pasaría por encima de los que faltan: se
            // perderían para siempre. Faltar también puede ser que los borraron entre la búsqueda y la descarga; se
            // distingue preguntando si siguen allí (y así también si la conexión sigue viva).
            let faltan: Vec<String> = tanda
                .iter()
                .filter(|u| !mensajes.iter().any(|m| m.id_servidor == u.to_string()))
                .map(u32::to_string)
                .collect();
            if !faltan.is_empty() {
                let siguen = a_tiempo(
                    "descargar correos",
                    self.espera,
                    sesion.uid_search(format!("UID {}", faltan.join(","))),
                    |e| Error::Conexion(format!("se cortó a mitad de la descarga ({e})")),
                )
                .await?;
                if faltan
                    .iter()
                    .any(|u| siguen.contains(&u.parse::<u32>().unwrap_or(0)))
                {
                    return Err(Error::Servidor(
                        "el servidor no dejó bajar algunos correos".into(),
                    ));
                }
            }
        }
        Ok(mensajes)
    }
}
