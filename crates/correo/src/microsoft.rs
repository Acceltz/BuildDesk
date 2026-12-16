//! Buzón de Microsoft 365 por Microsoft Graph (Microsoft ya no acepta contraseñas de aplicación por IMAP).
//!
//! Inicio de sesión con código de dispositivo: la app muestra una página de Microsoft y un código; la
//! persona inicia sesión en el navegador y la app guarda el token de actualización cifrado. Después
//! se lee por consulta delta (solo lo nuevo) y cada correo se baja completo (MIME) con `$value`.
//! Permisos que pide: Mail.Read (leer), User.Read, offline_access y Mail.Send (paso 4.3d: enviar, solo si el usuario
//! prendió el envío). Para leer se renueva sin Mail.Send, así una cuenta agregada antes sigue leyendo igual.

use std::fmt;
use std::time::Duration;

use chrono::NaiveDate;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::StatusCode;
use serde::Deserialize;

use crate::guardar::Guardados;
use crate::{Buzon, CarpetaCorreo, Cursor, Error, Lote, Mensaje, Resultado};

const ALCANCE: &str =
    "offline_access https://graph.microsoft.com/Mail.Read https://graph.microsoft.com/User.Read";
/// «Autorizar envío» pide leer y enviar (paso 4.3d); agregar una cuenta pide solo leer.
const ALCANCE_INICIO: &str = "offline_access https://graph.microsoft.com/Mail.Read https://graph.microsoft.com/User.Read \
     https://graph.microsoft.com/Mail.Send";
/// Para enviar.
const ALCANCE_ENVIO: &str = "offline_access https://graph.microsoft.com/Mail.Send";
const ID_SEGURO: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_');
const POR_PAGINA: u32 = 25;
/// Cuántas veces se espera lo que pide Microsoft (Retry-After) antes de dejarlo para la próxima revisión, y la
/// espera más larga que se acepta (más que eso, mejor la espera normal entre revisiones).
const ESPERAS_MAXIMAS: u32 = 3;
const ESPERA_MAXIMA_SEGUNDOS: u64 = 30;

#[derive(Debug, Clone)]
pub struct GraphConfig {
    pub client_id: String,
    pub inquilino: String,
    /// https://login.microsoftonline.com (otra en pruebas).
    pub url_login: String,
    /// https://graph.microsoft.com/v1.0 (otra en pruebas).
    pub url_graph: String,
}

impl GraphConfig {
    pub fn de(config: &nucleo::config::Microsoft) -> Resultado<Self> {
        if config.client_id.trim().is_empty() {
            return Err(Error::Config(
                "Falta el registro de la app en Microsoft Entra: ponga su «Id. de aplicación (cliente)» en \
                 config.toml, sección [correo.microsoft], client_id (ver docs/contexto/10-microsoft-365.md)"
                    .into(),
            ));
        }
        Ok(Self {
            client_id: config.client_id.trim().to_string(),
            inquilino: config.inquilino.trim().to_string(),
            url_login: "https://login.microsoftonline.com".into(),
            url_graph: "https://graph.microsoft.com/v1.0".into(),
        })
    }

    fn url_token(&self) -> String {
        format!("{}/{}/oauth2/v2.0/token", self.url_login, self.inquilino)
    }
}

pub fn cliente_http() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .expect("cliente HTTP")
}

/// Lo que se le muestra a la persona para iniciar sesión.
#[derive(Debug, Clone, Deserialize)]
pub struct CodigoDispositivo {
    pub user_code: String,
    pub verification_uri: String,
    #[serde(default = "cinco")]
    pub interval: u64,
    pub expires_in: u64,
    device_code: String,
}

fn cinco() -> u64 {
    5
}

#[derive(Clone, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
}

impl fmt::Debug for Tokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Tokens { .. }")
    }
}

#[derive(Debug, Deserialize)]
struct ErrorOauth {
    error: String,
}

fn red(e: reqwest::Error) -> Error {
    Error::Conexion(format!("Microsoft: {}", e.without_url()))
}

/// Paso 1 del inicio de sesión: pide el código que la persona escribe en la página de Microsoft.
/// `enviar`: pedir también el permiso de enviar («Autorizar envío»).
pub async fn pedir_codigo(
    http: &reqwest::Client,
    cfg: &GraphConfig,
    enviar: bool,
) -> Resultado<CodigoDispositivo> {
    let alcance = if enviar { ALCANCE_INICIO } else { ALCANCE };
    let r = http
        .post(format!(
            "{}/{}/oauth2/v2.0/devicecode",
            cfg.url_login, cfg.inquilino
        ))
        .form(&[("client_id", cfg.client_id.as_str()), ("scope", alcance)])
        .send()
        .await
        .map_err(red)?;
    if !r.status().is_success() {
        let detalle = r
            .json::<ErrorOauth>()
            .await
            .map(|e| e.error)
            .unwrap_or_default();
        return Err(Error::Autenticacion(format!(
            "Microsoft no dio el código ({detalle})"
        )));
    }
    r.json().await.map_err(red)
}

/// Paso 2: espera a que la persona inicie sesión (pregunta cada `interval` segundos).
pub async fn esperar_inicio(
    http: &reqwest::Client,
    cfg: &GraphConfig,
    codigo: &CodigoDispositivo,
) -> Resultado<Tokens> {
    let limite = tokio::time::Instant::now() + Duration::from_secs(codigo.expires_in);
    let mut intervalo = codigo.interval;
    loop {
        tokio::time::sleep(Duration::from_secs(intervalo)).await;
        let r = http
            .post(cfg.url_token())
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", cfg.client_id.as_str()),
                ("device_code", codigo.device_code.as_str()),
            ])
            .send()
            .await
            .map_err(red)?;
        if r.status().is_success() {
            return r.json().await.map_err(red);
        }
        let error = r
            .json::<ErrorOauth>()
            .await
            .map(|e| e.error)
            .unwrap_or_default();
        match error.as_str() {
            "authorization_pending" => {}
            "slow_down" => intervalo += 5,
            "expired_token" => {
                return Err(Error::Autenticacion(
                    "el código venció; vuelva a intentarlo".into(),
                ));
            }
            "access_denied" => {
                return Err(Error::Autenticacion(
                    "se canceló el inicio de sesión".into(),
                ));
            }
            otro => {
                return Err(Error::Autenticacion(format!(
                    "Microsoft respondió «{otro}»"
                )));
            }
        }
        if tokio::time::Instant::now() > limite {
            return Err(Error::Autenticacion(
                "el código venció; vuelva a intentarlo".into(),
            ));
        }
    }
}

/// Cambia el token de actualización por uno de acceso para leer (y a veces uno de actualización nuevo).
pub async fn renovar(
    http: &reqwest::Client,
    cfg: &GraphConfig,
    refresh: &str,
) -> Resultado<Tokens> {
    renovar_para(http, cfg, refresh, ALCANCE).await
}

async fn renovar_para(
    http: &reqwest::Client,
    cfg: &GraphConfig,
    refresh: &str,
    alcance: &str,
) -> Resultado<Tokens> {
    let r = http
        .post(cfg.url_token())
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", cfg.client_id.as_str()),
            ("refresh_token", refresh),
            ("scope", alcance),
        ])
        .send()
        .await
        .map_err(red)?;
    if r.status().is_success() {
        return r.json().await.map_err(red);
    }
    let error = r
        .json::<ErrorOauth>()
        .await
        .map(|e| e.error)
        .unwrap_or_default();
    Err(Error::Autenticacion(format!(
        "Microsoft no renovó el acceso ({error}): en Configuración → Cuentas de correo toque «Volver a iniciar sesión» \
         en esta cuenta"
    )))
}

/// Dirección de la cuenta que inició sesión.
pub async fn quien_soy(
    http: &reqwest::Client,
    cfg: &GraphConfig,
    acceso: &str,
) -> Resultado<String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Yo {
        mail: Option<String>,
        user_principal_name: Option<String>,
    }
    let r = http
        .get(format!(
            "{}/me?$select=mail,userPrincipalName",
            cfg.url_graph
        ))
        .bearer_auth(acceso)
        .send()
        .await
        .map_err(red)?;
    if !r.status().is_success() {
        return Err(Error::Servidor(format!(
            "Microsoft Graph /me respondió {}",
            r.status()
        )));
    }
    let yo: Yo = r.json().await.map_err(red)?;
    yo.mail
        .or(yo.user_principal_name)
        .map(|d| d.to_lowercase())
        .ok_or_else(|| Error::Servidor("la cuenta no tiene dirección de correo".into()))
}

/// Paso 4.3d: envía un correo ya armado (MIME) por Graph `sendMail`; Microsoft guarda la copia en Elementos
/// enviados. Devuelve el token de actualización nuevo, si Microsoft dio uno (hay que guardarlo).
pub async fn enviar(
    http: &reqwest::Client,
    cfg: &GraphConfig,
    refresh: &str,
    mime: &[u8],
) -> Resultado<Option<String>> {
    use base64::Engine;
    let t = renovar_para(http, cfg, refresh, ALCANCE_ENVIO)
        .await
        .map_err(|e| match e {
            Error::Autenticacion(_) => Error::Autenticacion(
                "Microsoft no dio permiso para enviar desde esta cuenta: en Configuración → Envío toque «Autorizar \
                 envío» junto a la cuenta"
                    .into(),
            ),
            otro => otro,
        })?;
    let r = http
        .post(format!("{}/me/sendMail", cfg.url_graph))
        .bearer_auth(&t.access_token)
        .header(reqwest::header::CONTENT_TYPE, "text/plain")
        .body(base64::engine::general_purpose::STANDARD.encode(mime))
        .send()
        .await
        .map_err(red)?;
    if !r.status().is_success() {
        return Err(estado_malo(&r, "enviar el correo"));
    }
    Ok(t.refresh_token.filter(|n| n != refresh))
}

/// Se llama cuando Microsoft entrega un token de actualización nuevo, para guardarlo cifrado.
pub type AlRenovar = Box<dyn Fn(&str) -> Resultado<()> + Send + Sync>;

pub struct GraphBuzon {
    http: reqwest::Client,
    cfg: GraphConfig,
    refresh: String,
    acceso: Option<String>,
    al_renovar: AlRenovar,
}

#[derive(Deserialize)]
struct Pagina {
    value: Vec<Item>,
    #[serde(rename = "@odata.nextLink")]
    siguiente: Option<String>,
    #[serde(rename = "@odata.deltaLink")]
    delta: Option<String>,
}

#[derive(Deserialize)]
struct Item {
    id: String,
    #[serde(rename = "webLink")]
    enlace: Option<String>,
    #[serde(rename = "internetMessageId")]
    message_id: Option<String>,
    #[serde(rename = "@removed")]
    borrado: Option<serde_json::Value>,
}

impl GraphBuzon {
    pub fn nuevo(cfg: GraphConfig, refresh: String, al_renovar: AlRenovar) -> Self {
        Self {
            http: cliente_http(),
            cfg,
            refresh,
            acceso: None,
            al_renovar,
        }
    }

    async fn acceso(&mut self, forzar: bool) -> Resultado<String> {
        if forzar || self.acceso.is_none() {
            let t = renovar(&self.http, &self.cfg, &self.refresh).await?;
            if let Some(nuevo) = t.refresh_token.filter(|n| *n != self.refresh) {
                (self.al_renovar)(&nuevo)?;
                self.refresh = nuevo;
            }
            self.acceso = Some(t.access_token);
        }
        Ok(self.acceso.clone().expect("acceso"))
    }

    /// GET con el token; si venció, se renueva una vez. Si Microsoft pide esperar un rato corto (429 o 503 con
    /// Retry-After), se espera y se repite: en una primera descarga grande pasa a menudo, y fallar ahí deja la
    /// cuenta en error y la descarga avanzando a pedazos con esperas de minutos.
    async fn traer(&mut self, url: &str, pagina: bool) -> Resultado<reqwest::Response> {
        let mut renovado = false;
        let mut esperas = 0;
        loop {
            let token = self.acceso(renovado).await?;
            let mut pedido = self.http.get(url).bearer_auth(&token);
            if pagina {
                pedido = pedido.header("Prefer", format!("odata.maxpagesize={POR_PAGINA}"));
            }
            let r = pedido.send().await.map_err(red)?;
            if r.status() == StatusCode::UNAUTHORIZED && !renovado {
                renovado = true;
                continue;
            }
            if matches!(
                r.status(),
                StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE
            ) && esperas < ESPERAS_MAXIMAS
            {
                let segundos = r
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .filter(|s| *s <= ESPERA_MAXIMA_SEGUNDOS);
                if let Some(segundos) = segundos {
                    esperas += 1;
                    tokio::time::sleep(Duration::from_secs(segundos)).await;
                    continue;
                }
            }
            return Ok(r);
        }
    }

    /// Un correo completo (MIME); `None` si ya no está.
    async fn bajar(&mut self, url: &str) -> Resultado<Option<Vec<u8>>> {
        let r = self.traer(url, false).await?;
        if r.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !r.status().is_success() {
            return Err(estado_malo(&r, "descargar un correo"));
        }
        Ok(Some(r.bytes().await.map_err(red)?.to_vec()))
    }

    fn inicial(&self, carpeta: CarpetaCorreo, desde: NaiveDate) -> String {
        let nombre = match carpeta {
            CarpetaCorreo::Recibidos => "inbox",
            CarpetaCorreo::Enviados => "sentitems",
            CarpetaCorreo::Archivo => "archive",
        };
        format!(
            "{}/me/mailFolders/{nombre}/messages/delta?$select=internetMessageId,webLink,receivedDateTime\
             &$filter=receivedDateTime%20ge%20{desde}T00:00:00Z",
            self.cfg.url_graph
        )
    }
}

fn estado_malo(r: &reqwest::Response, que: &str) -> Error {
    match r.status() {
        // Conexión, no Servidor: es Microsoft el que no está, nunca un correo (no se deja pasar ninguno).
        StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => {
            Error::Conexion(format!("Microsoft pidió esperar al {que}"))
        }
        StatusCode::FORBIDDEN => {
            Error::Autenticacion(format!("Microsoft no dio permiso para {que}"))
        }
        otro => Error::Servidor(format!("Microsoft respondió {otro} al {que}")),
    }
}

impl Buzon for GraphBuzon {
    async fn lote(
        &mut self,
        carpeta: CarpetaCorreo,
        cursor: &Cursor,
        desde: NaiveDate,
        ya: &Guardados<'_>,
    ) -> Resultado<Lote> {
        let mut reiniciada = false;
        let mut url = cursor
            .enlace
            .clone()
            .unwrap_or_else(|| self.inicial(carpeta, desde));
        let mut r = self.traer(&url, true).await?;
        // El enlace delta venció: se vuelve a leer desde el principio (los repetidos se descartan).
        if r.status() == StatusCode::GONE && cursor.enlace.is_some() {
            reiniciada = true;
            url = self.inicial(carpeta, desde);
            r = self.traer(&url, true).await?;
        }
        // Un buzón sin carpeta «Archivo» no tiene nada archivado.
        if r.status() == StatusCode::NOT_FOUND && carpeta == CarpetaCorreo::Archivo {
            return Ok(Lote {
                cursor: cursor.clone(),
                ..Lote::default()
            });
        }
        if !r.status().is_success() {
            return Err(estado_malo(&r, "pedir la lista de correos"));
        }
        let pagina: Pagina = r.json().await.map_err(red)?;

        let (mut mensajes, mut saltados) = (Vec::new(), Vec::new());
        for item in pagina.value.into_iter().filter(|i| i.borrado.is_none()) {
            // Ya guardado (Microsoft lo vuelve a listar al marcarlo leído o moverlo en Outlook): no se baja otra vez.
            if let Some(id) = &item.message_id
                && ya.tiene(id).await?
            {
                continue;
            }
            let url = format!(
                "{}/me/messages/{}/$value",
                self.cfg.url_graph,
                utf8_percent_encode(&item.id, ID_SEGURO)
            );
            // Dos intentos. Sin permiso, sin red o «espere» (429/503) es Microsoft, no el correo: error, nada se salta.
            let mut fallo = None;
            let mut bajado = None;
            for _ in 0..2 {
                match self.bajar(&url).await {
                    Ok(b) => {
                        bajado = Some(b);
                        break;
                    }
                    Err(e @ (Error::Autenticacion(_) | Error::Conexion(_))) => return Err(e),
                    Err(e) => fallo = Some(e),
                }
            }
            match bajado {
                Some(Some(crudo)) => mensajes.push(Mensaje {
                    id_servidor: item.id,
                    crudo,
                    enlace_web: item.enlace,
                }),
                Some(None) => {} // lo borraron entre la lista y la descarga
                None => saltados.push((item.id, fallo)),
            }
        }
        // Un correo que falla se deja pasar (anotado) solo si otro de la página sí bajó; si ninguno bajó, es
        // Microsoft: error y la página se repite en la próxima revisión.
        if mensajes.is_empty()
            && let Some((_, Some(e))) = saltados.pop()
        {
            return Err(e);
        }
        let saltados = saltados.into_iter().map(|(id, _)| id).collect();
        let hay_mas = pagina.siguiente.is_some();
        Ok(Lote {
            mensajes,
            cursor: Cursor {
                uidvalidity: None,
                ultimo_uid: None,
                enlace: pagina.siguiente.or(pagina.delta).or(Some(url)),
            },
            hay_mas,
            reiniciada,
            saltados,
        })
    }

    async fn cerrar(&mut self) {}
}
