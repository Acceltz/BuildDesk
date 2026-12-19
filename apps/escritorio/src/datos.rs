//! Lo que la pantalla le pide a la base. Cada función recibe [`Datos`] y devuelve algo que la pantalla
//! puede mostrar, o el error ya en palabras para el usuario. Nada de Tauri aquí, para poder probarlo.

use std::path::{Path, PathBuf};

use correo::alta;
use correo::consultas::{self, Detalle, FilaAdjunto, FilaCorreo, Filtro};
use correo::cuentas::{self, Cuenta, FilaRegla};
use correo::microsoft::{CodigoDispositivo, GraphConfig};
use correo::pendientes::{self, Cuales, DeRemitente};
use nucleo::base::SqlitePool;
use nucleo::busqueda::{self, Hallazgo};
use nucleo::carpeta::Carpeta;
use nucleo::config::Config;
use nucleo::contratos::{self, Contrato};
use nucleo::etiquetas::{self, Etiqueta, ReglaEtiqueta};
use nucleo::personas;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use tablero::asistente::pendientes::esperando;
use tablero::propuestas::{self, Propuesta};
use whatsapp::chats::{self, FilaChat, FilaMensaje};
use whatsapp::contactos;

/// Versión 3.9: lo que el orquestador le pide al usuario y la app hace con su «sí».
pub mod acciones;
/// Versión 3.7: los archivos de WhatsApp (bajar solos, qué ocupa cada chat, borrar), los avisos de Windows y el
/// correo con formato.
pub mod archivos;
/// Versión 0.4.0: Sistema › Registro (antes Auditoría) (solo leer).
pub mod auditoria;
pub mod avisos;
/// Versión 0.4.0: Correo › Bandeja (vistas, niveles y números).
pub mod bandeja;
pub mod borrar;
pub mod cable;
/// Versión 3.3: la foto de perfil de cada chat y «Claude puede leer este chat».
pub mod cada_chat;
#[cfg(test)]
mod carga;
pub mod celular;
pub mod claude;
/// 0.4.4 claude: Claude con poder total (lo hecho, lo que envía, agentes, «Pensando…», usuario nuevo).
pub mod claude_poder;
/// Versión 3.8: la cola de envío de las listas (paso 4.7e).
pub mod cola;
pub mod conexiones; // 0.4.5 conexión: «Probar» de Sistema › Cuentas › Conexiones
pub mod copia;
pub mod correo_html;
pub mod directorio; // 0.4.5: Contratos › Directorio y «¿Quién es?»
pub mod documentos;
pub mod ediciones;
pub mod espacio;
pub mod evidencia;
pub mod historial;
/// Versión 0.4.0: la tabla de «Hoy» (con días hábiles) y el registro de contratos.
pub mod hoy;
pub mod importar;
pub mod listas;
pub mod nivel; // 0.4.4 hoy: «Nivel de este remitente»
pub mod orquestador;
pub mod propuestos;
pub mod registro;
pub mod respaldos;
pub mod resumen;
pub mod sesion;
pub mod stickers;
pub mod uso;
pub mod visor;
/// 0.4.4 voz: la voz de Claude y sus notas de voz.
pub mod voz_claude;

/// Error para mostrar en pantalla.
pub type R<T> = Result<T, String>;

fn texto(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Lo mismo que usa el servicio (la misma base, en el mismo proceso).
#[derive(Clone)]
pub struct Datos {
    pub carpeta: Carpeta,
    pub config: Config,
    pub pool: SqlitePool,
}

impl Datos {
    fn org(&self) -> &str {
        &self.config.organizacion.id
    }

    fn alta(&self) -> alta::Destino<'_> {
        alta::Destino {
            pool: &self.pool,
            carpeta: &self.carpeta,
            org: self.org(),
        }
    }

    /// El id del contrato a partir de su código (vacío: ninguno).
    async fn contrato_id(&self, codigo: Option<&str>) -> R<Option<String>> {
        Ok(contrato(self, codigo).await?.map(|c| c.id))
    }
}

/// Para las pruebas (versión 0.4.1: una sola copia en vez de una por archivo). Nada real: la carpeta sale de
/// `::pruebas::carpeta()`.
#[cfg(test)]
impl Datos {
    /// La carpeta `raiz` con la base vacía y la configuración de fábrica, que `ajustar` puede cambiar antes (p. ej.
    /// `|c| c.claude.leer = true`). No escribe config.toml: ver [`Datos::con_config_guardada`].
    pub async fn de_prueba(raiz: impl AsRef<Path>, ajustar: impl FnOnce(&mut Config)) -> Datos {
        let carpeta = Carpeta::en(raiz.as_ref()).unwrap();
        let mut config = Config::de_fabrica();
        ajustar(&mut config);
        let pool = nucleo::base::abrir(&carpeta.base()).await.unwrap();
        nucleo::base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        Datos {
            carpeta,
            config,
            pool,
        }
    }

    /// Además guarda esa configuración en config.toml y la vuelve a leer de ahí, como la app (lo que se guarda sin
    /// reabrir BuildDesk, como el horario del envío, se lee del archivo).
    pub fn con_config_guardada(mut self) -> Datos {
        self.config.guardar(&self.carpeta.config()).unwrap();
        self.config = Config::cargar(&self.carpeta.config()).unwrap();
        self
    }

    /// Una consulta de prueba; su primer parámetro (`?` o `?1`) es la organización.
    pub async fn sql(&self, consulta: &'static str) {
        sqlx::query(consulta)
            .bind(self.org())
            .execute(&self.pool)
            .await
            .unwrap();
    }
}

// ---------------------------------------------------------------- inicio

#[derive(Serialize)]
pub struct Inicio {
    pub carpeta: String,
    pub cuentas: Vec<CuentaVista>,
    /// `None`: WhatsApp apagado en config.toml.
    pub whatsapp: Option<ResumenWhatsapp>,
    pub ultimo_respaldo: Option<String>,
    pub contratos: usize,
    pub preguntas: usize,
    /// Lo que Claude propuso y falta revisar (paso 4.3a).
    pub propuestas: usize,
    /// El envío está prendido (paso 4.3d).
    pub envio: bool,
    /// 0.4.1 (n.º 710, al quitar el Claude de la esquina): tarjetas del orquestador que esperan su «Sí» y mensajes
    /// «¿Salió?» de la cola de envío, para que sigan a la vista (botón de Claude de arriba y línea «Envío»).
    pub tarjetas: i64,
    pub dudosos: i64,
}

#[derive(Serialize)]
pub struct CuentaVista {
    #[serde(flatten)]
    pub cuenta: Cuenta,
    pub correos: i64,
    /// Su clave la guardó otra cuenta de Windows: aquí no se puede leer (no es un error de la cuenta).
    pub clave_ajena: bool,
    /// Correos que no se pudieron bajar (se dejaron pasar) desde su último «Reintentar».
    pub saltados: i64,
}

#[derive(Serialize)]
pub struct ResumenWhatsapp {
    pub trabajo: usize,
    pub personales: usize,
    pub sin_decidir: usize,
    /// Con el motor propio se puede pedir el historial viejo y los archivos vencidos (paso 4.2b).
    pub motor: bool,
}

pub async fn inicio(d: &Datos) -> R<Inicio> {
    let mut cuentas = Vec::new();
    for cuenta in cuentas::lista(&d.pool, d.org()).await.map_err(texto)? {
        let correos = consultas::correos_por_cuenta(&d.pool, &cuenta.id)
            .await
            .map_err(texto)?;
        let clave_ajena = nucleo::claves::es_ajena(&d.carpeta, &cuenta.clave);
        let saltados = cuentas::saltados(&d.pool, d.org(), &cuenta.direccion)
            .await
            .map_err(texto)?;
        cuentas.push(CuentaVista {
            cuenta,
            correos,
            clave_ajena,
            saltados,
        });
    }
    let whatsapp = if !d.config.whatsapp.prendido() {
        None
    } else {
        let (trabajo, personales, sin_decidir) = chats::cuantos_por_marca(&d.pool, d.org())
            .await
            .map_err(texto)?;
        Some(ResumenWhatsapp {
            trabajo,
            personales,
            sin_decidir,
            motor: d.config.whatsapp.motor,
        })
    };
    Ok(Inicio {
        carpeta: d.carpeta.raiz().display().to_string(),
        cuentas,
        whatsapp,
        ultimo_respaldo: nucleo::respaldo::ultimo(&d.carpeta).map(|f| f.to_string()),
        contratos: contratos::lista(&d.pool, d.org())
            .await
            .map_err(texto)?
            .len(),
        preguntas: pendientes::cuantas(&d.pool, d.org()).await.map_err(texto)? as usize,
        propuestas: propuestas(d).await?.len(),
        envio: d.config.envio.prendido,
        // Solo lee (los contadores corren seguido): las vencidas no cuentan, como en `acciones_pendientes`.
        tarjetas: sqlx::query_scalar(
            "SELECT COUNT(*) FROM claude_acciones
             WHERE organizacion_id = ? AND estado = 'pendiente' AND resuelta IS NULL AND creada >= ?",
        )
        .bind(d.org())
        .bind(
            (chrono::Utc::now() - chrono::TimeDelta::hours(tablero::acciones::VENCE_HORAS))
                .to_rfc3339(),
        )
        .fetch_one(&d.pool)
        .await
        .map_err(texto)?,
        dudosos: sqlx::query_scalar(
            "SELECT COUNT(*) FROM envio_cola WHERE organizacion_id = ? AND estado = 'dudoso'",
        )
        .bind(d.org())
        .fetch_one(&d.pool)
        .await
        .map_err(texto)?,
    })
}

// ---------------------------------------------------------------- Claude (paso 4.3a)

/// Lo que Claude propuso y el usuario todavía no ha revisado.
pub async fn propuestas(d: &Datos) -> R<Vec<Propuesta>> {
    let leer = d.config.claude.leer;
    Ok(propuestas::pendientes(&d.pool, d.org(), false)
        .await
        .map_err(|e| format!("{e:#}"))?
        .into_iter()
        .filter(|p| propuestas::visible(p, leer))
        .collect())
}

/// Acepta (pone el contrato, la prioridad o la etiqueta) o descarta una propuesta.
pub async fn resolver_propuesta(d: &Datos, id: &str, aceptar: bool) -> R<()> {
    let hecho = if aceptar {
        propuestas::aceptar(&d.pool, d.org(), id).await
    } else {
        propuestas::descartar(&d.pool, d.org(), id).await
    };
    hecho.map_err(|e| format!("{e:#}"))
}

/// Dónde está `builddesk-consola.exe` (junto a la app), para registrarlo en Claude como conector.
pub fn conector_claude() -> R<String> {
    let app = std::env::current_exe().map_err(texto)?;
    Ok(app
        .with_file_name(tablero::claude::PROGRAMA)
        .display()
        .to_string())
}

/// Lo que se ve en el panel de Claude de un chat: la conversación guardada, la nota del usuario sobre esa persona o
/// grupo, y los mensajes que parecen órdenes a una IA (paso 4.5d).
#[derive(Debug, Serialize)]
pub struct PanelClaude {
    pub mensajes: Vec<tablero::asistente::MensajeClaude>,
    pub nota: tablero::asistente::Nota,
    pub alertas: Vec<tablero::asistente::Alerta>,
    /// Cambios a la nota que propuso Claude, para aceptarlos o descartarlos ahí mismo.
    pub propuestas_nota: Vec<Propuesta>,
}

pub async fn panel_claude(d: &Datos, chat_id: &str) -> R<PanelClaude> {
    let org = d.org();
    let hecho = async {
        anyhow::Ok(PanelClaude {
            mensajes: tablero::asistente::conversacion(&d.pool, org, chat_id).await?,
            nota: tablero::asistente::nota(&d.pool, org, chat_id).await?,
            alertas: tablero::asistente::alertas_chat(&d.pool, org, chat_id).await?,
            propuestas_nota: propuestas::pendientes(&d.pool, org, false)
                .await?
                .into_iter()
                .filter(|p| {
                    propuestas::visible(p, d.config.claude.leer)
                        && p.objeto_tipo == "wa_chat"
                        && p.objeto_id == chat_id
                        && ["como_hablo", "que_contar"].contains(&p.tipo.as_str())
                })
                .collect(),
        })
    };
    hecho.await.map_err(|e| format!("{e:#}"))
}

/// El usuario escribe la nota «Cómo le hablo y qué le puedo contar» de un chat.
pub async fn poner_nota_claude(
    d: &Datos,
    chat_id: &str,
    como_hablo: &str,
    que_contar: &str,
) -> R<()> {
    tablero::asistente::poner_nota(
        &d.pool,
        d.org(),
        chat_id,
        Some(como_hablo),
        Some(que_contar),
    )
    .await
    .map_err(|e| format!("{e:#}"))
}

/// «Ya lo revisé»: las alertas de órdenes a la IA de ese chat quedan vistas y el chat vuelve a responderse solo.
pub async fn revisar_alertas(d: &Datos, chat_id: &str) -> R<()> {
    tablero::asistente::revisar_alertas(&d.pool, d.org(), chat_id)
        .await
        .map_err(|e| format!("{e:#}"))
}

/// Dónde está Claude Code (el escogido o el que se encuentra solo), para Sistema › Claude.
pub fn claude_programa(d: &Datos) -> R<String> {
    tablero::asistente::buscar_programa(&d.config.claude.programa)
        .map(|p| p.ruta.display().to_string())
        .map_err(|e| format!("{e:#}"))
}

pub async fn regla_claude(d: &Datos, chat_id: &str) -> R<tablero::asistente::ReglaDeChat> {
    tablero::asistente::regla(&d.pool, d.org(), chat_id)
        .await
        .map_err(|e| format!("{e:#}"))
}

pub async fn poner_regla_claude(
    d: &Datos,
    chat_id: &str,
    instruccion: &str,
    limite_dia: i64,
    activa: bool,
) -> R<()> {
    tablero::asistente::poner_regla(&d.pool, d.org(), chat_id, instruccion, limite_dia, activa)
        .await
        .map_err(|e| format!("{e:#}"))
}

// ---------------------------------------------------------------- correo

// ---------------------------------------------------------------- hoy (pantalla de entrada)

/// Lo urgente de personas se mira hasta 30 días atrás; los plazos, los que vencen en una semana o ya vencieron;
/// los chats de trabajo, los que esperan respuesta desde hace dos días o menos.
const DIAS_URGENTES: i64 = 30;
const DIAS_PLAZO: i64 = 7;
const HORAS_CHATS: i64 = 48;

/// Un chat de trabajo (o vigilado) que espera respuesta (versión 3.6: regla de `pendientes::esperando`), con el último
/// mensaje que la pide.
#[derive(Serialize, FromRow)]
pub struct ChatHoy {
    pub id: String,
    pub canal_id: String,
    pub nombre: Option<String>,
    pub es_grupo: bool,
    pub contrato: Option<String>,
    pub vigilado: bool,
    pub fecha: String,
    pub quien: Option<String>,
    pub texto: String,
    pub tipo: String,
    /// Los números propios del chat (paso 4.5a), para la etiqueta y el filtro por número.
    pub numeros: Option<String>,
}

/// Cuántos correos pendientes tiene a cargo cada uno del equipo.
#[derive(Serialize, FromRow)]
pub struct ACargo {
    pub id: String,
    pub nombre: String,
    pub correos: i64,
}

#[derive(Serialize)]
pub struct Hoy {
    pub correos: Vec<FilaCorreo>,
    pub chats: Vec<ChatHoy>,
    pub a_cargo: Vec<ACargo>,
}

/// Todo lo que pide atención, junto: correos urgentes y con plazo, chats esperando respuesta y el equipo.
pub async fn hoy(d: &Datos) -> R<Hoy> {
    let ahora = chrono::Utc::now();
    let desde = (ahora - chrono::TimeDelta::days(DIAS_URGENTES)).to_rfc3339();
    let plazo =
        (chrono::Local::now().date_naive() + chrono::TimeDelta::days(DIAS_PLAZO)).to_string();
    let correos = consultas::correos(
        &d.pool,
        d.org(),
        &Filtro {
            para_hoy: Some((desde, plazo)),
            limite: 300,
            ..Default::default()
        },
    )
    .await
    .map_err(texto)?;
    // 0.4.1 (n.º 705, corrección del usuario): «Terminado» en el resumen del día saca el correo de Hoy y nada más; en
    // Correo sigue igual (no se marca hecho). 0.4.4 hoy: «Descartar» (migración 0045, `hoy::descartar`) también lo
    // saca de Hoy, sin contarlo como hecho.
    let terminados: std::collections::HashSet<String> = sqlx::query_scalar(
        "SELECT objeto_id FROM claude_resumen_estados
         WHERE organizacion_id = ? AND objeto_tipo = 'correo' AND estado IN ('terminado', 'descartado')",
    )
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?
    .into_iter()
    .collect();
    let correos = correos
        .into_iter()
        .filter(|c| !terminados.contains(&c.id))
        .collect();
    // Versión 3.6 (n.º 418): la misma regla de lo pendiente del Claude principal y del resumen
    // (`pendientes::esperando`): no basta con que el último mensaje sea de otro.
    let desde_chats = (ahora - chrono::TimeDelta::hours(HORAS_CHATS)).to_rfc3339();
    // Versión 0.4.1: uno de trabajo con la etiqueta Personal (aunque tenga espacios de más) no sale; uno vigilado sí,
    // porque el usuario pidió que le avisara de ese chat.
    let candidatos: Vec<(String, bool)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT w.id, w.es_grupo FROM wa_chats w
         WHERE w.organizacion_id = ? AND w.ultimo_mensaje >= ?
           AND (w.vigilado = 1
                OR (w.marca = 'trabajo'
                    AND NOT EXISTS (SELECT 1 FROM etiquetados x JOIN etiquetas e ON e.id = x.etiqueta_id
                                    WHERE x.organizacion_id = w.organizacion_id AND x.objeto_tipo = 'wa_chat'
                                      AND x.objeto_id = w.id AND {})))
         ORDER BY w.ultimo_mensaje DESC LIMIT 300",
        nucleo::etiquetas::ES_PERSONAL_SQL
    )))
    .bind(d.org())
    .bind(&desde_chats)
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    let propios = esperando::Propios::leer(&d.pool, d.org())
        .await
        .map_err(texto)?;
    let mut chats: Vec<ChatHoy> = Vec::new();
    for (id, es_grupo) in candidatos {
        let Some(e) = esperando::espera(&d.pool, d.org(), &id, es_grupo, &desde_chats, &propios)
            .await
            .map_err(texto)?
        else {
            continue;
        };
        // Se muestra el último mensaje que pide respuesta (no una foto o un «ok» que llegó después).
        let fila: Option<ChatHoy> = sqlx::query_as(
            "SELECT w.id, w.canal_id, w.nombre, w.es_grupo, k.codigo AS contrato, w.vigilado, m.fecha,
                    COALESCE(m.remitente_nombre, m.remitente) AS quien, SUBSTR(m.texto, 1, 200) AS texto, m.tipo,
                    (SELECT GROUP_CONCAT(n.numero) FROM wa_chat_numeros n
                      WHERE n.organizacion_id = w.organizacion_id AND n.chat_jid = w.canal_id) AS numeros
             FROM wa_chats w JOIN wa_mensajes m ON m.id = ? AND m.chat_id = w.id
             LEFT JOIN contratos k ON k.id = w.contrato_id
             WHERE w.organizacion_id = ? AND w.id = ?",
        )
        .bind(&e.mensaje)
        .bind(d.org())
        .bind(&id)
        .fetch_optional(&d.pool)
        .await
        .map_err(texto)?;
        chats.extend(fila);
        if chats.len() >= 100 {
            break;
        }
    }
    chats.sort_by(|a, b| b.fecha.cmp(&a.fecha));
    let a_cargo = sqlx::query_as(
        "SELECT p.id, p.nombre,
                (SELECT COUNT(*) FROM correos c WHERE c.organizacion_id = p.organizacion_id AND c.a_cargo = p.id
                   AND c.estado <> 'hecho') AS correos
         FROM personas p WHERE p.organizacion_id = ? AND p.equipo = 1
         ORDER BY correos DESC, p.nombre COLLATE NOCASE",
    )
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    Ok(Hoy {
        correos,
        chats,
        a_cargo,
    })
}

/// Versión 3.6: lo que la pantalla manda al registro, en una línea y con tope (nunca texto de mensajes: solo avisos
/// propios de la pantalla).
pub fn para_el_registro(texto: &str) -> String {
    texto
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(200)
        .collect()
}

#[derive(Serialize)]
pub struct CorreoAbierto {
    #[serde(flatten)]
    pub detalle: Detalle,
    pub adjuntos: Vec<FilaAdjunto>,
}

pub async fn correo(d: &Datos, id: &str) -> R<CorreoAbierto> {
    let (detalle, adjuntos) = consultas::detalle(&d.pool, d.org(), id)
        .await
        .map_err(texto)?
        .ok_or("ese correo ya no está")?;
    // Abierto en la app: ya no es nuevo (en su correo no cambia nada). Solo cambia el «nuevo» de la lista.
    sqlx::query("UPDATE correos SET estado = 'leido' WHERE organizacion_id = ? AND id = ? AND estado = 'nuevo'")
        .bind(d.org())
        .bind(id)
        .execute(&d.pool)
        .await
        .map_err(texto)?;
    Ok(CorreoAbierto { detalle, adjuntos })
}

/// Una cuenta de Gmail u hosting, como la escribe el usuario en el formulario.
#[derive(Deserialize)]
pub struct CuentaNueva {
    pub direccion: String,
    /// `gmail` o `imap`.
    pub tipo: String,
    pub servidor: Option<String>,
    pub puerto: Option<u16>,
    pub usuario: Option<String>,
    pub clave: String,
    pub contrato: Option<String>,
}

pub async fn agregar_cuenta(d: &Datos, c: CuentaNueva) -> R<Cuenta> {
    let contrato_id = d.contrato_id(c.contrato.as_deref()).await?;
    alta::imap(
        &d.alta(),
        &alta::Imap {
            direccion: &c.direccion,
            tipo: &c.tipo,
            servidor: c.servidor.as_deref(),
            puerto: c.puerto,
            usuario: c.usuario.as_deref(),
            clave: &c.clave,
            contrato_id: contrato_id.as_deref(),
        },
    )
    .await
    .map_err(|e| correo::probar::explicar(&c.tipo, &e)) // 0.4.5 conexión: en palabras de novato
}

pub async fn agregar_microsoft(
    d: &Datos,
    direccion: &str,
    contrato: Option<&str>,
    mostrar: impl FnOnce(&CodigoDispositivo),
) -> R<Cuenta> {
    let contrato_id = d.contrato_id(contrato).await?;
    let cfg = GraphConfig::de(&d.config.correo.microsoft).map_err(texto)?;
    alta::microsoft(&d.alta(), &cfg, direccion, contrato_id.as_deref(), mostrar)
        .await
        .map_err(texto)
}

// ---------------------------------------------------------------- contratos

pub async fn contratos(d: &Datos) -> R<Vec<Contrato>> {
    contratos::lista(&d.pool, d.org()).await.map_err(texto)
}

pub async fn agregar_contrato(d: &Datos, codigo: &str, nombre: &str, lado: &str) -> R<Contrato> {
    contratos::agregar(&d.pool, d.org(), codigo, nombre, lado)
        .await
        .map_err(texto)
}

// ---------------------------------------------------------------- WhatsApp

pub async fn chats(d: &Datos, marca: Option<&str>, etiqueta: Option<&str>) -> R<Vec<FilaChat>> {
    fn nada(x: Option<&str>) -> Option<&str> {
        x.filter(|v| !v.trim().is_empty())
    }
    let mut lista = chats::lista(&d.pool, d.org(), nada(marca), nada(etiqueta))
        .await
        .map_err(texto)?;
    // n.º 431: con `[claude] leer` apagado no sale la marca «Borrador» (lo pendiente se guarda, sin verse).
    if !d.config.claude.leer {
        lista.iter_mut().for_each(|c| c.borrador = 0);
    }
    Ok(lista)
}

/// Un número de WhatsApp del motor propio para Sistema: cómo va y, si espera que lo vinculen, el QR
/// en SVG.
#[derive(Debug, Serialize)]
pub struct MotorVista {
    #[serde(flatten)]
    pub numero: whatsapp::cuentas::Numero,
    #[serde(flatten)]
    pub situacion: whatsapp::motor::Situacion,
    pub qr_svg: Option<String>,
}

pub async fn motores(d: &Datos, panel: &whatsapp::motor::Panel) -> R<Vec<MotorVista>> {
    let numeros = whatsapp::cuentas::lista(&d.pool, d.org())
        .await
        .map_err(texto)?;
    Ok(numeros
        .into_iter()
        .map(|numero| {
            let situacion = panel.tablilla(&numero.id).situacion();
            MotorVista {
                qr_svg: situacion.qr.as_deref().and_then(qr_svg),
                numero,
                situacion,
            }
        })
        .collect())
}

/// Agrega un número de WhatsApp: en segundos su QR aparece en Sistema › Cuentas.
pub async fn agregar_numero(d: &Datos, nombre: &str) -> R<()> {
    whatsapp::cuentas::agregar(&d.pool, d.org(), nombre)
        .await
        .map(drop)
        .map_err(texto)
}

/// El QR en SVG, para mostrarlo tal cual en la pantalla.
fn qr_svg(texto: &str) -> Option<String> {
    let codigo = qrcode::QrCode::new(texto.as_bytes()).ok()?;
    Some(
        codigo
            .render::<qrcode::render::svg::Color>()
            .min_dimensions(260, 260)
            .quiet_zone(true)
            .build(),
    )
}

/// Pide un archivo de WhatsApp que quedó «a pedido»: lo baja la próxima revisión.
pub async fn pedir_archivo(d: &Datos, adjunto_id: &str) -> R<()> {
    chats::pedir_archivo(&d.pool, d.org(), adjunto_id)
        .await
        .map_err(texto)
}

/// «Traer mensajes más viejos»: el motor le pide al celular propio lo anterior de ese chat (solo al tocar).
pub async fn historial_viejo(d: &Datos, panel: &whatsapp::motor::Panel, chat_id: &str) -> R<()> {
    let canal: String =
        sqlx::query_scalar("SELECT canal_id FROM wa_chats WHERE organizacion_id = ? AND id = ?")
            .bind(d.org())
            .bind(chat_id)
            .fetch_one(&d.pool)
            .await
            .map_err(texto)?;
    whatsapp::motor::pedir_historial(&d.pool, d.org(), panel, &canal)
        .await
        .map_err(texto)
}

/// «Pedir a quien lo envió» en un archivo vencido: si WhatsApp lo vuelve a subir, queda pendiente para bajarlo
/// en la próxima revisión.
pub async fn pedir_de_nuevo(d: &Datos, panel: &whatsapp::motor::Panel, adjunto_id: &str) -> R<()> {
    let (chat, mensaje): (String, String) = sqlx::query_as(
        "SELECT w.canal_id, m.canal_id FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id
             JOIN wa_chats w ON w.id = m.chat_id
         WHERE a.organizacion_id = ? AND a.id = ?",
    )
    .bind(d.org())
    .bind(adjunto_id)
    .fetch_one(&d.pool)
    .await
    .map_err(texto)?;
    whatsapp::motor::pedir_de_nuevo(&d.pool, d.org(), panel, &chat, &mensaje)
        .await
        .map_err(texto)?;
    pedir_archivo(d, adjunto_id).await
}

/// Los últimos 500 mensajes de un chat; con `hasta`, los que llegan hasta un mensaje que encontró el buscador.
pub async fn mensajes(d: &Datos, chat_id: &str, hasta: Option<&str>) -> R<Vec<FilaMensaje>> {
    chats::mensajes(&d.pool, chat_id, hasta, 500)
        .await
        .map_err(texto)
}

/// `marca`: «trabajo» (con contrato o sin él) o «personal».
pub async fn marcar(d: &Datos, canal_id: &str, marca: &str, contrato: Option<&str>) -> R<()> {
    let chat = chats::buscar(&d.pool, d.org(), canal_id)
        .await
        .map_err(texto)?;
    match marca {
        "trabajo" => {
            let contrato_id = d.contrato_id(contrato).await?;
            chats::marcar_trabajo(&d.pool, d.org(), &chat, contrato_id.as_deref()).await
        }
        "personal" => chats::marcar_personal(&d.pool, d.org(), &chat).await,
        otra => return Err(format!("marca «{otra}» no válida")),
    }
    .map_err(texto)?;
    sin_lectura(d, Some(&chat.id)).await;
    Ok(())
}

/// Versión 3.6 (n.º 414): si un chat dejó de poder leerse (marcado personal, sin su etiqueta…), lo que Claude dejó
/// pendiente ahí se descarta con sus sesiones. Lo hecho por el usuario ya quedó: si esto falla, solo se anota (el
/// Vigilante lo vuelve a intentar en su vuelta).
async fn sin_lectura(d: &Datos, chat: Option<&str>) {
    if let Err(e) = tablero::propuestas::descartar_no_legibles(
        &d.pool,
        d.org(),
        chat,
        d.config.claude.leer,
        tablero::borrar::dir_de_claude_code().as_deref(),
    )
    .await
    {
        tracing::warn!(
            "No se pudieron descartar los borradores de un chat que Claude ya no lee: {e:#}"
        );
    }
}

// ---------------------------------------------------------------- etiquetas y reglas

pub async fn etiquetas(d: &Datos) -> R<Vec<Etiqueta>> {
    etiquetas::lista(&d.pool, d.org()).await.map_err(texto)
}

pub async fn crear_etiqueta(d: &Datos, nombre: &str) -> R<String> {
    etiquetas::crear(&d.pool, d.org(), nombre)
        .await
        .map_err(texto)
}

/// Una madre con subetiquetas no se borra (el aviso lo explica): primero se borran o se mueven sus subetiquetas.
pub async fn borrar_etiqueta(d: &Datos, id: &str) -> R<()> {
    etiquetas::borrar(&d.pool, d.org(), id)
        .await
        .map_err(texto)?;
    sin_lectura(d, None).await;
    Ok(())
}

/// Versión 3.5 (n.º 400): «Agregar subetiqueta» en Sistema › Etiquetas.
pub async fn crear_subetiqueta(d: &Datos, madre_id: &str, nombre: &str) -> R<String> {
    etiquetas::crear_sub(&d.pool, d.org(), madre_id, nombre)
        .await
        .map_err(texto)
}

pub async fn renombrar_etiqueta(d: &Datos, id: &str, nombre: &str) -> R<()> {
    etiquetas::renombrar(&d.pool, d.org(), id, nombre)
        .await
        .map_err(texto)
}

/// La pone debajo de otra etiqueta o, con `madre_id` vacío, la deja de primer nivel.
pub async fn mover_etiqueta(d: &Datos, id: &str, madre_id: Option<&str>) -> R<()> {
    etiquetas::cambiar_madre(
        &d.pool,
        d.org(),
        id,
        madre_id.filter(|m| !m.trim().is_empty()),
    )
    .await
    .map_err(texto)
}

pub async fn reglas_etiqueta(d: &Datos) -> R<Vec<ReglaEtiqueta>> {
    etiquetas::reglas(&d.pool, d.org()).await.map_err(texto)
}

/// Devuelve cuántos correos guardados recibieron la etiqueta con esta regla.
pub async fn agregar_regla_etiqueta(
    d: &Datos,
    etiqueta_id: &str,
    tipo: &str,
    valor: &str,
) -> R<u64> {
    etiquetas::agregar_regla(&d.pool, d.org(), etiqueta_id, tipo, valor)
        .await
        .map_err(texto)
}

pub async fn borrar_regla_etiqueta(d: &Datos, id: &str) -> R<()> {
    etiquetas::borrar_regla(&d.pool, d.org(), id)
        .await
        .map_err(texto)
}

/// Pone (o quita) a mano una etiqueta a un correo («correo») o a un chat («wa_chat»).
pub async fn etiquetar(
    d: &Datos,
    etiqueta_id: &str,
    objeto_tipo: &str,
    objeto_id: &str,
    poner: bool,
) -> R<()> {
    if poner {
        etiquetas::poner(
            &d.pool,
            d.org(),
            etiqueta_id,
            objeto_tipo,
            objeto_id,
            "manual",
        )
        .await
    } else {
        etiquetas::quitar(&d.pool, d.org(), etiqueta_id, objeto_tipo, objeto_id).await
    }
    .map_err(texto)?;
    // Poner Personal o quitar la última etiqueta con Vigilante también le quita a Claude un chat.
    if objeto_tipo == "wa_chat" {
        sin_lectura(d, Some(objeto_id)).await;
    }
    Ok(())
}

pub async fn reglas_contrato(d: &Datos) -> R<Vec<FilaRegla>> {
    cuentas::reglas(&d.pool, d.org()).await.map_err(texto)
}

/// Regla para los correos que lleguen: a qué contrato o prioridad llevan (o las dos).
pub async fn agregar_regla_contrato(
    d: &Datos,
    tipo: &str,
    valor: &str,
    contrato: Option<&str>,
    prioridad: Option<&str>,
) -> R<()> {
    let contrato_id = d.contrato_id(contrato).await?;
    let prioridad = prioridad.filter(|p| !p.is_empty());
    cuentas::agregar_regla(
        &d.pool,
        d.org(),
        tipo,
        valor,
        contrato_id.as_deref(),
        prioridad,
    )
    .await
    .map_err(texto)
}

pub async fn quitar_regla_contrato(d: &Datos, id: &str) -> R<()> {
    cuentas::quitar_regla(&d.pool, d.org(), id)
        .await
        .map_err(texto)
}

// ---------------------------------------------------------------- pendientes del correo (paso 4.3c)

/// Las preguntas «¿de qué contrato es?» de lo de trabajo, juntas por remitente.
pub async fn preguntas(d: &Datos) -> R<Vec<DeRemitente>> {
    pendientes::por_remitente(&d.pool, d.org())
        .await
        .map_err(texto)
}

async fn contrato(d: &Datos, codigo: Option<&str>) -> R<Option<nucleo::contratos::Contrato>> {
    let Some(codigo) = codigo.map(str::trim).filter(|c| !c.is_empty()) else {
        return Ok(None);
    };
    contratos::por_codigo(&d.pool, d.org(), codigo)
        .await
        .map_err(texto)?
        .map(Some)
        .ok_or_else(|| format!("no existe el contrato {codigo}"))
}

/// Pone el contrato (vacío: ninguno) a los correos que preguntan de ese remitente; `aprender`: también a los
/// que lleguen. Devuelve cuántos correos.
pub async fn responder_contrato(
    d: &Datos,
    remitente: &str,
    codigo: Option<&str>,
    aprender: bool,
) -> R<usize> {
    let c = contrato(d, codigo).await?;
    pendientes::poner_contrato(
        &d.pool,
        d.org(),
        Cuales::Remitente(remitente),
        c.as_ref(),
        "lo escogió usted",
        aprender,
    )
    .await
    .map_err(texto)
}

/// El contrato de un solo correo (vacío: ninguno).
pub async fn contrato_correo(d: &Datos, id: &str, codigo: Option<&str>) -> R<()> {
    let c = contrato(d, codigo).await?;
    pendientes::poner_contrato(
        &d.pool,
        d.org(),
        Cuales::Correo(id),
        c.as_ref(),
        "lo escogió usted",
        false,
    )
    .await
    .map(drop)
    .map_err(texto)
}

/// Hecho (con lo anterior de su conversación) o de vuelta a pendientes. Devuelve cuántos cambiaron. No toca el
/// «Terminado» del resumen del día, ni este lo toca a él (n.º 705).
pub async fn hecho_correo(d: &Datos, id: &str, hecho: bool) -> R<u64> {
    pendientes::marcar_hecho(&d.pool, d.org(), id, hecho)
        .await
        .map_err(texto)
}

/// Saca el correo, WhatsApp o los dos juntos (paso 4.6f; solo lo de trabajo) a una carpeta de `datos\exportes`.
pub async fn exportar(d: &Datos, que: &str) -> R<tablero::exportar::Exportado> {
    let que = match que {
        "correo" => tablero::exportar::Que::Correo,
        "whatsapp" => tablero::exportar::Que::Whatsapp,
        "todo" => tablero::exportar::Que::Todo,
        _ => return Err("se exporta el correo, WhatsApp o todo junto".into()),
    };
    tablero::exportar::exportar(&d.pool, &d.carpeta, d.org(), que)
        .await
        .map_err(|e| format!("no se pudo exportar: {e:#}"))
}

// ---------------------------------------------------------------- envío (paso 4.3d)

/// Todo pasa por `tablero::envio`, que no deja salir nada con el envío apagado. `desde`: en un grupo con varios
/// números propios, el que escogió el usuario (paso 4.5a).
pub async fn enviar_whatsapp(
    d: &Datos,
    panel: &whatsapp::motor::Panel,
    chat_id: &str,
    mensaje: &str,
    desde: Option<&str>,
) -> R<()> {
    tablero::envio::whatsapp(&d.pool, &d.config, d.org(), panel, chat_id, mensaje, desde)
        .await
        .map_err(|e| format!("{e:#}"))
}

pub async fn enviar_correo(
    d: &Datos,
    cuenta_id: &str,
    borrador: &correo::envio::Borrador,
    responde_a: Option<&str>,
) -> R<correo::envio::Enviado> {
    tablero::envio::correo(
        &d.pool,
        &d.carpeta,
        &d.config,
        d.org(),
        cuenta_id,
        borrador,
        responde_a,
    )
    .await
    .map_err(|e| format!("No salió: {e:#}"))
}

pub async fn para_responder(d: &Datos, correo_id: &str) -> R<tablero::envio::ParaResponder> {
    tablero::envio::para_responder(&d.pool, d.org(), correo_id)
        .await
        .map_err(|e| format!("{e:#}"))
}

pub async fn con_respuesta(d: &Datos) -> R<Vec<tablero::envio::ConRespuesta>> {
    tablero::envio::con_respuesta(&d.pool, d.org())
        .await
        .map_err(|e| format!("{e:#}"))
}

pub async fn respuesta_auto(d: &Datos, chat_id: &str) -> R<Option<String>> {
    tablero::envio::respuesta_auto(&d.pool, d.org(), chat_id)
        .await
        .map_err(|e| format!("{e:#}"))
}

pub async fn poner_respuesta_auto(d: &Datos, chat_id: &str, texto: &str) -> R<()> {
    tablero::envio::poner_respuesta_auto(&d.pool, d.org(), chat_id, texto)
        .await
        .map_err(|e| format!("{e:#}"))
}

/// Versión 3.7 (n.º 468): un chat donde algo sale solo (con el envío prendido): una respuesta automática del usuario
/// (`que` = «respuesta») o una regla de Claude prendida (`que` = «regla»: lo escribe Claude y lo manda BuildDesk por
/// `envio::por_regla`).
#[derive(Debug, Serialize, sqlx::FromRow, PartialEq)]
pub struct SaleSolo {
    pub chat_id: String,
    pub nombre: String,
    pub que: String,
    pub texto: String,
}

/// «Lo que hoy sale solo» (Sistema › Envío).
pub async fn sale_solo(d: &Datos) -> R<Vec<SaleSolo>> {
    sqlx::query_as(
        "SELECT w.id AS chat_id, COALESCE(w.nombre, w.canal_id) AS nombre, 'respuesta' AS que, r.texto
         FROM wa_respuestas_auto r JOIN wa_chats w ON w.organizacion_id = r.organizacion_id AND w.canal_id = r.chat_jid
         WHERE r.organizacion_id = ?1
         UNION ALL
         SELECT w.id, COALESCE(w.nombre, w.canal_id), 'regla', g.instruccion
         FROM wa_reglas_claude g JOIN wa_chats w ON w.organizacion_id = g.organizacion_id AND w.canal_id = g.chat_jid
         WHERE g.organizacion_id = ?1 AND g.activa = 1
         ORDER BY 2, 3",
    )
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)
}

/// Apaga lo que sale solo en un chat, con las funciones de siempre: la respuesta automática se quita; la regla de
/// Claude queda guardada pero apagada (se vuelve a prender en el chat).
pub async fn apagar_sale_solo(d: &Datos, chat_id: &str, que: &str) -> R<()> {
    match que {
        "respuesta" => poner_respuesta_auto(d, chat_id, "").await,
        "regla" => {
            let Some(r) = regla_claude(d, chat_id).await?.regla else {
                return Ok(());
            };
            poner_regla_claude(d, chat_id, &r.instruccion, r.limite_dia, false).await
        }
        _ => Err(format!("no se sabe apagar «{que}»")),
    }
}

/// Una cuenta de Microsoft agregada antes vuelve a iniciar sesión para poder enviar.
pub async fn autorizar_envio(
    d: &Datos,
    cuenta_id: &str,
    mostrar: impl FnOnce(&CodigoDispositivo),
) -> R<()> {
    let cuenta = cuentas::lista(&d.pool, d.org())
        .await
        .map_err(texto)?
        .into_iter()
        .find(|c| c.id == cuenta_id)
        .ok_or("esa cuenta ya no está")?;
    let cfg = GraphConfig::de(&d.config.correo.microsoft).map_err(texto)?;
    alta::autorizar_envio(&d.carpeta, &cfg, &cuenta, mostrar)
        .await
        .map_err(texto)
}

// ---------------------------------------------------------------- buscar y resumen

/// Busca en todos los correos y mensajes guardados. `quien`: solo de esa persona (dirección, número o nombre).
pub async fn buscar(
    d: &Datos,
    texto_buscado: &str,
    quien: Option<&str>,
    limite: Option<i64>,
) -> R<Vec<Hallazgo>> {
    let limite = limite.unwrap_or(200).clamp(1, 100_000);
    // Versión 3.6 (n.º 429): un número de WhatsApp busca también su identificador interno («LID») y al revés: la
    // misma persona tiene mensajes guardados con los dos («Ver todo» de Gente traía solo los del número).
    let otros = match quien.map(str::trim) {
        Some(q) if !q.is_empty() && q.chars().all(|c| c.is_ascii_digit()) => sqlx::query_scalar(
            "SELECT SUBSTR(alterno, 1, INSTR(alterno, '@') - 1) FROM wa_contactos
             WHERE organizacion_id = ?1 AND jid IN (?2 || '@s.whatsapp.net', ?2 || '@lid') AND alterno IS NOT NULL
             UNION
             SELECT SUBSTR(jid, 1, INSTR(jid, '@') - 1) FROM wa_contactos
             WHERE organizacion_id = ?1 AND alterno IN (?2 || '@s.whatsapp.net', ?2 || '@lid')",
        )
        .bind(d.org())
        .bind(q)
        .fetch_all(&d.pool)
        .await
        .map_err(texto)?,
        _ => Vec::new(),
    };
    busqueda::buscar_de(&d.pool, d.org(), texto_buscado, quien, &otros, limite)
        .await
        .map_err(texto)
}

/// Quién escribe: personas que mandaron correo (sin notificaciones ni boletines) o WhatsApp. Lo que está en una
/// misma ficha sale junto (paso 4.3b), y el identificador interno de WhatsApp («LID») con el número de la misma
/// persona también (versión 0.3.6, n.º 421).
#[derive(Debug, Serialize, FromRow)]
pub struct Persona {
    /// Su ficha, si ya tiene.
    pub id: Option<String>,
    /// Uno de sus contactos: correo o wa, y la dirección o número (para abrirle ficha o juntarlo con otra). En
    /// WhatsApp, el número de teléfono si se sabe (aunque haya escrito con su LID).
    pub canal: String,
    pub quien: String,
    /// Lo que se busca en «Ver todo»: el contacto con que están guardados sus mensajes.
    pub buscar: String,
    /// Por dónde escribe: «correo», «wa» o los dos separados por coma.
    pub canales: String,
    /// Sus direcciones y números, separados por coma (los números con formato, nunca un LID crudo).
    pub contactos: String,
    #[sqlx(default)]
    pub nombre: Option<String>,
    /// Sin nombre de verdad (sale su número o «Contacto de WhatsApp (…1234)»): WhatsApp no ha mandado su nombre.
    #[sqlx(default)]
    pub sin_nombre: bool,
    pub equipo: bool,
    pub cuantos: i64,
    pub ultimo: Option<String>,
    /// El nombre de su ficha y el que traen sus mensajes (de ahí sale `nombre`).
    #[serde(skip)]
    ficha: Option<String>,
    #[serde(skip)]
    visto: Option<String>,
}

pub async fn personas(d: &Datos) -> R<Vec<Persona>> {
    let mut gente: Vec<Persona> = sqlx::query_as(
        "WITH wa AS (
             SELECT remitente AS r, MAX(remitente_nombre) AS nombre, COUNT(*) AS cuantos, MAX(fecha) AS ultimo
             FROM wa_mensajes WHERE organizacion_id = ?1 AND mio = 0 AND remitente IS NOT NULL GROUP BY remitente
         ),
         -- 0.3.6 (n.º 421): el LID y el número de la misma persona (wa_contactos.alterno) van en una sola fila, con
         -- el número.
         wa_num AS (
             SELECT w.*, COALESCE(
                 (SELECT SUBSTR(c.alterno, 1, INSTR(c.alterno, '@') - 1) FROM wa_contactos c
                  WHERE c.organizacion_id = ?1 AND c.jid = w.r || '@lid' AND c.alterno LIKE '%@s.whatsapp.net'
                  LIMIT 1),
                 (SELECT SUBSTR(c.jid, 1, INSTR(c.jid, '@') - 1) FROM wa_contactos c
                  WHERE c.organizacion_id = ?1 AND c.alterno = w.r || '@lid' AND c.jid LIKE '%@s.whatsapp.net'
                  LIMIT 1),
                 w.r) AS numero
             FROM wa w
         ),
         gente AS (
             SELECT 'correo' AS canal, LOWER(remitente) AS quien, NULL AS otro, LOWER(remitente) AS buscar,
                    MAX(remitente_nombre) AS nombre, COUNT(*) AS cuantos, MAX(fecha) AS ultimo
             FROM correos INDEXED BY correos_personas -- 0027: sale todo del índice, sin leer cada correo
             WHERE organizacion_id = ?1 AND carpeta = 'recibidos' AND origen = 'persona'
               AND remitente IS NOT NULL GROUP BY LOWER(remitente)
             UNION ALL
             SELECT 'wa', numero, MAX(NULLIF(r, numero)), CASE WHEN MAX(r = numero) THEN numero ELSE MAX(r) END,
                    MAX(nombre), SUM(cuantos), MAX(ultimo)
             FROM wa_num GROUP BY numero
         )
         SELECT id, SUBSTR(clave, 1, INSTR(clave, ':') - 1) AS canal, SUBSTR(clave, INSTR(clave, ':') + 1) AS quien,
                SUBSTR(busca, INSTR(busca, ':') + 1) AS buscar, canales, contactos, ficha, visto, equipo, cuantos,
                ultimo
         FROM (
             SELECT pc.persona_id AS id, MIN(g.canal || ':' || g.quien) AS clave,
                    MIN(g.canal || ':' || g.buscar) AS busca,
                    GROUP_CONCAT(DISTINCT g.canal) AS canales, GROUP_CONCAT(g.quien, ', ') AS contactos,
                    p.nombre AS ficha, MAX(g.nombre) AS visto, COALESCE(p.equipo, 0) AS equipo,
                    SUM(g.cuantos) AS cuantos, MAX(g.ultimo) AS ultimo
             FROM gente g
             -- La ficha puede tener el número o (si la abrieron así) el LID.
             LEFT JOIN persona_contactos pc ON pc.organizacion_id = ?1 AND pc.tipo = g.canal AND pc.valor = COALESCE(
                 (SELECT x.valor FROM persona_contactos x
                  WHERE x.organizacion_id = ?1 AND x.tipo = g.canal AND x.valor = g.quien),
                 (SELECT x.valor FROM persona_contactos x
                  WHERE x.organizacion_id = ?1 AND x.tipo = g.canal AND x.valor = g.otro),
                 g.quien)
             LEFT JOIN personas p ON p.id = pc.persona_id
             GROUP BY COALESCE(pc.persona_id, g.canal || ':' || g.quien)
         )
         ORDER BY cuantos DESC LIMIT 150",
    )
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    // Lo que se sabe de los contactos de WhatsApp, por si a alguno todavía no le llegó su nombre a los mensajes.
    let remitentes = {
        let mut con = d.pool.acquire().await.map_err(texto)?;
        contactos::Remitentes::cargar(&mut con, d.org())
            .await
            .map_err(texto)?
    };
    for p in &mut gente {
        let wa = p.canales.split(',').any(|c| c == "wa");
        let real = |n: &Option<String>| n.clone().filter(|n| !wa || !contactos::de_relleno(n));
        p.nombre = real(&p.ficha).or_else(|| real(&p.visto));
        p.sin_nombre = wa && p.nombre.is_none();
        if p.nombre.is_none() {
            p.nombre = match remitentes.nombre(&p.quien, None) {
                Some((n, de_verdad)) if p.canal == "wa" => {
                    p.sin_nombre = !de_verdad;
                    Some(n)
                }
                _ => p.ficha.clone().or_else(|| p.visto.clone()),
            };
        }
        p.contactos = p
            .contactos
            .split(", ")
            .map(contactos::legible)
            .collect::<Vec<_>>()
            .join(", ");
    }
    Ok(gente)
}

/// La ficha de alguien: por su id, o por un correo o número (si no tiene, se le abre).
pub async fn ficha_persona(
    d: &Datos,
    id: Option<&str>,
    canal: Option<&str>,
    quien: Option<&str>,
) -> R<personas::Ficha> {
    match (id, canal, quien) {
        (Some(id), _, _) => personas::por_id(&d.pool, d.org(), id).await.map_err(texto),
        (None, Some(canal), Some(quien)) => {
            let mut f = personas::ver(&d.pool, d.org(), canal, quien)
                .await
                .map_err(texto)?;
            // 0.3.6 (n.º 421): una ficha nueva de WhatsApp sale con el nombre que se le conoce (agenda, el que se
            // puso, su LID…), no con el número crudo.
            if f.id.is_empty() && canal == "wa" && contactos::de_relleno(&f.nombre) {
                f.nombre = contactos::nombre_remitente(&d.pool, d.org(), quien)
                    .await
                    .map_err(texto)?;
            }
            Ok(f)
        }
        _ => Err("falta de quién es la ficha".into()),
    }
}

/// La ficha guardada: la del id, o (si solo se había mirado, id vacío) una nueva para ese correo o número.
async fn guardada(d: &Datos, id: &str, de: Option<(&str, &str)>) -> R<String> {
    if !id.is_empty() {
        return Ok(id.into());
    }
    let (canal, quien) = de.ok_or("falta de quién es la ficha")?;
    personas::ficha(&d.pool, d.org(), canal, quien)
        .await
        .map(|f| f.id)
        .map_err(texto)
}

/// Guarda la ficha; devuelve su id (es nueva si solo se había mirado).
pub async fn guardar_persona(
    d: &Datos,
    id: &str,
    de: Option<(&str, &str)>,
    nombre: &str,
    equipo: bool,
    nota: Option<&str>,
) -> R<String> {
    let id = guardada(d, id, de).await?;
    personas::guardar(&d.pool, d.org(), &id, nombre, equipo, nota)
        .await
        .map_err(texto)?;
    nombres_de_chats(d).await?;
    Ok(id)
}

/// Versión 3.3 (n.º 389): el nombre de la ficha manda sobre el de la agenda en los chats de esa persona.
async fn nombres_de_chats(d: &Datos) -> R<()> {
    whatsapp::contactos::poner_todos(&d.pool, d.org())
        .await
        .map(drop)
        .map_err(texto)
}

/// Junta otro correo o número a la ficha (si era de otra ficha, quedan como una); devuelve su id.
pub async fn juntar_persona(
    d: &Datos,
    id: &str,
    de: Option<(&str, &str)>,
    canal: &str,
    quien: &str,
) -> R<String> {
    let id = guardada(d, id, de).await?;
    personas::juntar(&d.pool, d.org(), &id, canal, quien, "manual")
        .await
        .map_err(texto)?;
    nombres_de_chats(d).await?;
    Ok(id)
}

pub async fn separar_contacto(d: &Datos, canal: &str, quien: &str) -> R<()> {
    personas::separar(&d.pool, d.org(), canal, quien)
        .await
        .map(drop)
        .map_err(texto)?;
    nombres_de_chats(d).await
}

pub async fn equipo(d: &Datos) -> R<Vec<personas::DelEquipo>> {
    personas::equipo(&d.pool, d.org()).await.map_err(texto)
}

/// Alguien del equipo que no está entre quienes escriben (por ejemplo, un residente que solo habla en persona).
pub async fn nuevo_del_equipo(d: &Datos, nombre: &str) -> R<String> {
    personas::crear(&d.pool, d.org(), nombre, true)
        .await
        .map_err(texto)
}

/// Pone (o quita) a alguien del equipo a cargo de un correo.
pub async fn asignar_correo(d: &Datos, id: &str, persona: Option<&str>) -> R<()> {
    let persona = persona.filter(|p| !p.is_empty());
    personas::a_cargo(&d.pool, d.org(), id, persona)
        .await
        .map_err(texto)
}

/// La nota del usuario en un correo (vacía: sin nota).
pub async fn nota_correo(d: &Datos, id: &str, nota: &str) -> R<()> {
    let nota = Some(nota.trim()).filter(|n| !n.is_empty());
    sqlx::query("UPDATE correos SET nota = ? WHERE organizacion_id = ? AND id = ?")
        .bind(nota)
        .bind(d.org())
        .bind(id)
        .execute(&d.pool)
        .await
        .map(drop)
        .map_err(texto)
}

/// Vigilar un chat (o dejar de): cada mensaje nuevo de otro sale como aviso de Windows.
pub async fn vigilar_chat(d: &Datos, id: &str, si: bool) -> R<()> {
    chats::vigilar(&d.pool, d.org(), id, si)
        .await
        .map_err(texto)
}

/// Por contrato: cuánto correo y WhatsApp tiene, y lo urgente de los últimos 30 días.
#[derive(Debug, Serialize, FromRow)]
pub struct Tema {
    pub codigo: String,
    pub nombre: String,
    pub correos: i64,
    pub urgentes: i64,
    pub chats: i64,
    pub mensajes_semana: i64,
}

pub async fn temas(d: &Datos) -> R<Vec<Tema>> {
    let hace = |dias| (chrono::Utc::now() - chrono::TimeDelta::days(dias)).to_rfc3339();
    sqlx::query_as(
        "SELECT k.codigo, k.nombre,
                (SELECT COUNT(*) FROM correos c WHERE c.organizacion_id = k.organizacion_id
                   AND c.contrato_id = k.id) AS correos,
                (SELECT COUNT(*) FROM correos c WHERE c.organizacion_id = k.organizacion_id
                   AND c.contrato_id = k.id AND c.prioridad IN ('P1', 'P2') AND c.fecha >= ?) AS urgentes,
                (SELECT COUNT(*) FROM wa_chats w WHERE w.organizacion_id = k.organizacion_id
                   AND w.contrato_id = k.id) AS chats,
                -- Primero los chats del contrato y después sus mensajes (con el índice de cada uno).
                (SELECT COUNT(*) FROM wa_chats w CROSS JOIN wa_mensajes m
                  WHERE w.organizacion_id = k.organizacion_id AND w.contrato_id = k.id
                    AND m.organizacion_id = w.organizacion_id AND m.chat_id = w.id AND m.fecha >= ?)
                  AS mensajes_semana
         FROM contratos k WHERE k.organizacion_id = ? ORDER BY k.codigo",
    )
    .bind(hace(30))
    .bind(hace(7))
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)
}

/// Cuánto ocupa cada parte de la carpeta de datos, en bytes.
#[derive(Debug, Serialize)]
pub struct Espacio {
    pub correos: u64,
    pub adjuntos: u64,
    pub whatsapp: u64,
    pub base: u64,
    pub respaldos: u64,
    pub registro: u64,
}

fn ocupa(ruta: &Path) -> u64 {
    match std::fs::metadata(ruta) {
        Ok(m) if m.is_file() => m.len(),
        Ok(m) if m.is_dir() => std::fs::read_dir(ruta)
            .map(|l| l.flatten().map(|e| ocupa(&e.path())).sum())
            .unwrap_or(0),
        _ => 0,
    }
}

pub fn espacio(d: &Datos) -> Espacio {
    let raiz = d.carpeta.raiz();
    let base = d.carpeta.base();
    let con_wal = |sufijo: &str| ocupa(&PathBuf::from(format!("{}{sufijo}", base.display())));
    Espacio {
        correos: ocupa(&raiz.join("correo")),
        adjuntos: ocupa(&raiz.join("adjuntos")),
        whatsapp: ocupa(&raiz.join("whatsapp")),
        base: ocupa(&base) + con_wal("-wal"),
        respaldos: ocupa(&d.carpeta.respaldos()),
        registro: ocupa(&d.carpeta.registro()),
    }
}

// ---------------------------------------------------------------- configuración

/// Guarda config.toml con lo que se cambió en la pantalla. El identificador de la organización no
/// se toca nunca (todas las tablas lo usan). Lo nuevo vale al reabrir el servicio. Devuelve si se
/// amplió el historial del correo (entonces hay que llamar a [`releer_correo`] con el servicio quieto).
pub fn guardar_config(d: &Datos, mut nueva: Config) -> R<bool> {
    nueva.organizacion.id = d.config.organizacion.id.clone();
    nueva.guardar(&d.carpeta.config()).map_err(texto)?;
    let meses = |m: u32| if m == 0 { u32::MAX } else { m };
    Ok(meses(nueva.correo.meses_primera_descarga) > meses(d.config.correo.meses_primera_descarga))
}

/// Las cuentas ya leídas vuelven a buscar desde la nueva fecha (para traer lo más viejo). Se llama
/// con el servicio detenido, que al cerrarse cerró la base compartida: abre una conexión propia.
pub async fn releer_correo(d: &Datos) -> R<()> {
    let pool = nucleo::base::abrir(&d.carpeta.base())
        .await
        .map_err(texto)?;
    let hecho = cuentas::releer_todo(&pool, d.org()).await.map_err(texto);
    pool.close().await;
    hecho
}

// ---------------------------------------------------------------- archivos

/// Un archivo guardado (relativo a la carpeta de datos), solo si de verdad está dentro de ella.
pub fn archivo(d: &Datos, relativa: &str) -> R<PathBuf> {
    let ruta = d.carpeta.raiz().join(relativa);
    let raiz = d.carpeta.raiz().canonicalize().map_err(texto)?;
    let real = ruta
        .canonicalize()
        .map_err(|_| format!("no se encontró el archivo {relativa}"))?;
    if !real.starts_with(&raiz) {
        return Err("ese archivo no está en la carpeta de datos".into());
    }
    // La ruta sin canonizar: en Windows la canónica empieza con \\?\ y otros programas no la entienden.
    Ok(ruta)
}

#[cfg(test)]
mod pruebas {

    #[test]
    fn un_qr_se_dibuja() {
        let svg = qr_svg("2@prueba-inventada,clave,otra").unwrap();
        assert!(svg.contains("<svg") && svg.contains("</svg>"));
    }
    use super::*;
    use nucleo::base;

    /// La lista de Correo (`bandeja`, la de la pantalla) con ese filtro (versión 0.4.1: antes, el comando `correos`).
    async fn lista_correo(d: &Datos, filtro: serde_json::Value) -> Vec<FilaCorreo> {
        bandeja::bandeja(d, serde_json::from_value(filtro).unwrap())
            .await
            .unwrap()
            .correos
            .into_iter()
            .map(|c| c.fila)
            .collect()
    }

    #[tokio::test]
    async fn inicio_con_la_base_vacia() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        let i = inicio(&d).await.unwrap();
        assert!(i.cuentas.is_empty());
        assert!(i.whatsapp.is_none(), "sin el motor, WhatsApp apagado");
        assert_eq!((i.contratos, i.preguntas), (0, 0));
        assert_eq!(i.ultimo_respaldo, None);
        assert_eq!((i.tarjetas, i.dudosos), (0, 0));
    }

    #[tokio::test]
    async fn inicio_cuenta_las_tarjetas_y_los_que_no_se_sabe_si_salieron() {
        // 0.4.1 (n.º 710): lo que decía el Claude de la esquina sigue a la vista con estos dos números.
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        let ahora = chrono::Utc::now().to_rfc3339();
        for (id, creada) in [("a1", ahora.as_str()), ("a2", "2026-01-01T00:00:00Z")] {
            sqlx::query(
                "INSERT INTO claude_acciones (id, organizacion_id, tipo, datos, descripcion, creada)
                 VALUES (?, ?, 'etiqueta_crear', '{}', 'Crear una etiqueta.', ?)",
            )
            .bind(id)
            .bind(d.org())
            .bind(creada)
            .execute(&d.pool)
            .await
            .unwrap();
        }
        d.sql("INSERT INTO listas (id, organizacion_id, nombre, para_que, etiqueta_id, modelo, columnas, caminos, creada)
                 VALUES ('l1', ?1, 'Cotizar', 'Precio', 'e', 'cotizacion', '[]', '[\"existente\"]', 'x');
               INSERT INTO lista_filas (id, organizacion_id, lista_id, nombre, estado, creada)
                 VALUES ('f1', ?1, 'l1', 'Proveedor', 'listo', 'x');
               INSERT INTO envio_cola (id, organizacion_id, lista_id, fila_id, canal, destino, texto, estado, creado)
                 VALUES ('v1', ?1, 'l1', 'f1', 'whatsapp', '573000000021@s.whatsapp.net', 'Hola', 'dudoso', 'x'),
                        ('v2', ?1, 'l1', 'f1', 'whatsapp', '573000000021@s.whatsapp.net', 'Hola', 'en_cola', 'x')")
            .await;
        let i = inicio(&d).await.unwrap();
        assert_eq!((i.tarjetas, i.dudosos), (1, 1), "la vieja ya venció");
    }

    #[tokio::test]
    async fn claude_solo_con_permiso_y_en_chats_de_trabajo() {
        let tmp = ::pruebas::carpeta();
        let mut d = Datos::de_prueba(&tmp, |_| {}).await;
        d.sql("INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
                 VALUES ('obra', ?1, '573000000001@s.whatsapp.net', 'Obra', 0, 'trabajo', '2026-12-14'),
                        ('casa', ?1, '573000000002@s.whatsapp.net', 'Casa', 0, 'sin_decidir', '2026-12-14')")
        .await;
        // Sin «Dejar que Claude lea», ni se abre Claude Code (paso 4.5j: desde un chat se pregunta con
        // `claude::preguntar`, a la conversación de su etiqueta o a la principal).
        let e = claude::preguntar(&d, "principal", Some("obra"), "¿Qué falta?", &|_| {})
            .await
            .unwrap_err();
        assert!(e.contains("Sistema"), "{e}");
        d.config.claude.leer = true;
        let e = claude::preguntar(&d, "principal", Some("casa"), "¿Qué falta?", &|_| {})
            .await
            .unwrap_err();
        assert!(e.contains("trabajo"), "{e}");
        // La nota de cada chat: solo en los de trabajo; se ve en el panel con la conversación.
        assert!(poner_nota_claude(&d, "casa", "de usted", "").await.is_err());
        poner_nota_claude(&d, "obra", "De usted, formal.", "Nada de pagos.")
            .await
            .unwrap();
        let p = panel_claude(&d, "obra").await.unwrap();
        assert_eq!(p.nota.como_hablo, "De usted, formal.");
        assert!(p.mensajes.is_empty() && p.alertas.is_empty());
        // Claude propone un cambio a la nota: se ve en el panel y se acepta con un clic.
        propuestas::proponer(
            &d.pool,
            d.org(),
            "wa_chat",
            "obra",
            "que_contar",
            "Solo avances.",
            None,
        )
        .await
        .unwrap();
        let p = panel_claude(&d, "obra").await.unwrap();
        assert_eq!(p.propuestas_nota.len(), 1);
        assert_eq!(p.nota.que_contar, "Nada de pagos.", "proponer no cambia");
        resolver_propuesta(&d, &p.propuestas_nota[0].id, true)
            .await
            .unwrap();
        let p = panel_claude(&d, "obra").await.unwrap();
        assert!(p.propuestas_nota.is_empty());
        assert_eq!(p.nota.que_contar, "Solo avances.");
        assert_eq!(p.nota.como_hablo, "De usted, formal.");
        assert!(
            poner_regla_claude(&d, "casa", "Responde", 5, true)
                .await
                .is_err()
        );

        poner_regla_claude(
            &d,
            "obra",
            "Si piden el acta, di que va el viernes.",
            3,
            true,
        )
        .await
        .unwrap();
        let r = regla_claude(&d, "obra").await.unwrap();
        assert_eq!(r.regla.as_ref().map(|r| r.limite_dia), Some(3));
        assert!(
            poner_regla_claude(&d, "obra", "x", 0, true).await.is_err(),
            "límite de 1 a 50"
        );
        poner_regla_claude(&d, "obra", "", 3, true).await.unwrap();
        assert!(regla_claude(&d, "obra").await.unwrap().regla.is_none());
    }

    /// Versión 3.7 (n.º 468): Sistema › Envío dice lo que hoy sale solo (respuestas automáticas y reglas de
    /// Claude prendidas) y lo apaga chat por chat con las funciones de siempre.
    #[tokio::test]
    async fn lo_que_sale_solo_se_ve_y_se_apaga() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        d.sql("INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
                 VALUES ('obra', ?1, '573000000001@s.whatsapp.net', 'Obra', 0, 'trabajo', '2026-12-14'),
                        ('prov', ?1, '573000000003@s.whatsapp.net', 'Proveedor', 0, 'trabajo', '2026-12-14')")
        .await;
        assert!(sale_solo(&d).await.unwrap().is_empty());
        poner_respuesta_auto(&d, "prov", "Estoy en obra, le respondo luego.")
            .await
            .unwrap();
        poner_regla_claude(
            &d,
            "obra",
            "Si piden el acta, di que va el viernes.",
            3,
            true,
        )
        .await
        .unwrap();
        let l = sale_solo(&d).await.unwrap();
        assert_eq!(
            l.iter()
                .map(|s| (s.nombre.as_str(), s.que.as_str()))
                .collect::<Vec<_>>(),
            [("Obra", "regla"), ("Proveedor", "respuesta")]
        );
        apagar_sale_solo(&d, "obra", "regla").await.unwrap();
        let r = regla_claude(&d, "obra").await.unwrap().regla.unwrap();
        assert!(
            !r.activa && r.instruccion.contains("acta"),
            "queda guardada, apagada"
        );
        apagar_sale_solo(&d, "prov", "respuesta").await.unwrap();
        assert!(sale_solo(&d).await.unwrap().is_empty());
        assert!(respuesta_auto(&d, "prov").await.unwrap().is_none());
        assert!(apagar_sale_solo(&d, "prov", "otra").await.is_err());
    }

    #[tokio::test]
    async fn las_propuestas_de_claude_se_cuentan_y_se_resuelven_una_vez() {
        let tmp = ::pruebas::carpeta();
        let mut d = Datos::de_prueba(&tmp, |_| {}).await;
        // n.º 431: lo de los chats solo se ve con `[claude] leer` prendido.
        d.config.claude.leer = true;
        d.sql(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
                 VALUES ('obra', ?, 'G1@g.us', 'Obra', 1, 'trabajo', '2026-12-14')",
        )
        .await;
        let id = propuestas::proponer(
            &d.pool,
            d.org(),
            "wa_chat",
            "obra",
            "etiqueta",
            "Actas",
            None,
        )
        .await
        .unwrap();
        assert_eq!(inicio(&d).await.unwrap().propuestas, 1);
        assert_eq!(
            propuestas(&d).await.unwrap()[0].objeto.as_deref(),
            Some("Obra")
        );
        resolver_propuesta(&d, &id, false).await.unwrap();
        assert!(propuestas(&d).await.unwrap().is_empty());
        let otra_vez = resolver_propuesta(&d, &id, true).await.unwrap_err();
        assert!(otra_vez.contains("ya no está pendiente"), "{otra_vez}");
        assert!(
            etiquetas::de(&d.pool, d.org(), "wa_chat", "obra")
                .await
                .unwrap()
                .is_empty()
        );
    }

    /// Versión 3.7: lo nuevo de un chat vigilado lo avisa `datos::avisos` (con los demás avisos); aquí solo la marca.
    #[tokio::test]
    async fn un_chat_se_vigila_y_se_deja_de_vigilar() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        d.sql(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
                 VALUES ('g', ?, 'G1@g.us', 'Comité de obra', 1, '2026-12-01')",
        )
        .await;
        vigilar_chat(&d, "g", true).await.unwrap();
        assert!(chats(&d, None, None).await.unwrap()[0].vigilado);
        vigilar_chat(&d, "g", false).await.unwrap();
        assert!(!chats(&d, None, None).await.unwrap()[0].vigilado);
    }

    #[tokio::test]
    async fn un_correo_a_cargo_de_alguien_del_equipo_con_su_nota() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        d.sql("INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?, 'obra@empresa.example', 'imap', 'correo-x', '2026-12-14T00:00:00Z')").await;
        d.sql("INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, remitente_nombre,
                     asunto, fecha, texto, ruta_eml, creado)
                 VALUES ('co1', ?, 'cu1', 'm1', 'recibidos', 'Ing@Entidad.example', 'Ingeniera', 'Acta 7',
                     '2026-12-14T15:00:00Z', 'Adjunto el acta.', 'x.eml', '2026-12-14T15:00:00Z')").await;
        let residente = nuevo_del_equipo(&d, "Residente de obra").await.unwrap();
        assert_eq!(equipo(&d).await.unwrap()[0].nombre, "Residente de obra");
        asignar_correo(&d, "co1", Some(&residente)).await.unwrap();
        nota_correo(&d, "co1", "  Revisar con el residente el viernes ")
            .await
            .unwrap();
        let abierto = correo(&d, "co1").await.unwrap();
        assert_eq!(abierto.detalle.a_cargo.as_deref(), Some(residente.as_str()));
        assert_eq!(
            abierto.detalle.nota.as_deref(),
            Some("Revisar con el residente el viernes")
        );
        let suyos = lista_correo(&d, serde_json::json!({ "a_cargo": residente })).await;
        assert_eq!(suyos[0].a_cargo.as_deref(), Some("Residente de obra"));
        asignar_correo(&d, "co1", Some("")).await.unwrap();
        nota_correo(&d, "co1", " ").await.unwrap();
        let abierto = correo(&d, "co1").await.unwrap();
        assert_eq!(
            (abierto.detalle.a_cargo, abierto.detalle.nota),
            (None, None)
        );

        // Ficha desde la lista de quién escribe: sale con su nombre y luego junta su WhatsApp.
        let ficha = ficha_persona(&d, None, Some("correo"), Some("ing@entidad.example"))
            .await
            .unwrap();
        assert_eq!(ficha.nombre, "Ingeniera");
        assert_eq!(ficha.id, "", "mirar no la crea");
        let id = juntar_persona(
            &d,
            &ficha.id,
            Some(("correo", "ing@entidad.example")),
            "wa",
            "573001112233",
        )
        .await
        .unwrap();
        let gente = personas(&d).await.unwrap();
        assert_eq!(gente[0].id.as_deref(), Some(id.as_str()));
        separar_contacto(&d, "wa", "573001112233").await.unwrap();
        assert_eq!(
            ficha_persona(&d, Some(&id), None, None)
                .await
                .unwrap()
                .contactos
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn correo_con_su_texto_y_adjuntos() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        agregar_contrato(&d, "C001", "Vía de prueba", "obra")
            .await
            .unwrap();
        d.sql("INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?, 'obra@empresa.example', 'imap', 'correo-x', '2026-12-14T00:00:00Z')").await;
        d.sql("INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, para, asunto,
                     fecha, texto, ruta_eml, contrato_id, prioridad, creado)
                 SELECT 'co1', ?1, 'cu1', '<m1@empresa.example>', 'recibidos', 'ing@entidad.example',
                     'obra@empresa.example', 'Acta 7', '2026-12-14T15:00:00Z', 'Adjunto el acta.', 'correo/x.eml',
                     (SELECT id FROM contratos WHERE codigo = 'C001'), 'P2', '2026-12-14T15:00:00Z'").await;
        d.sql(
            "INSERT INTO adjuntos (id, organizacion_id, correo_id, nombre, tamano, ruta, huella)
                 VALUES ('a1', ?, 'co1', 'Acta 7.pdf', 2048, 'adjuntos/x/Acta 7.pdf', 'h')",
        )
        .await;

        let lista = lista_correo(
            &d,
            serde_json::json!({ "contrato": "c001", "cuenta": "", "vista": "personas" }),
        )
        .await;
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].inicio.as_deref(), Some("Adjunto el acta."));
        assert_eq!(lista[0].estado, "nuevo");
        let abierto = correo(&d, &lista[0].id).await.unwrap();
        assert_eq!(abierto.detalle.texto.as_deref(), Some("Adjunto el acta."));
        let otra_vez = lista_correo(&d, serde_json::json!({})).await;
        assert_eq!(otra_vez[0].estado, "leido", "abrirlo lo deja leído");
        assert_eq!(abierto.adjuntos[0].nombre, "Acta 7.pdf");
        assert!(correo(&d, "no-existe").await.is_err());
        assert!(
            lista_correo(&d, serde_json::json!({ "vista": "p1" }))
                .await
                .is_empty()
        );
    }

    #[tokio::test]
    async fn hoy_junta_lo_urgente_los_plazos_y_los_chats_que_esperan() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        let hace = |h: i64| (chrono::Utc::now() - chrono::TimeDelta::hours(h)).to_rfc3339();
        let manana = (chrono::Local::now().date_naive() + chrono::TimeDelta::days(1)).to_string();
        d.sql("INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?, 'obra@empresa.example', 'imap', 'correo-x', '2026-12-14T00:00:00Z')").await;
        for (id, prioridad, fecha, origen, estado) in [
            ("urgente", "P1", hace(2), "persona", "nuevo"),
            ("viejo", "P1", hace(24 * 40), "persona", "nuevo"),
            ("hecho", "P2", hace(3), "persona", "hecho"),
            ("boletin", "P1", hace(1), "boletin", "nuevo"),
            ("saber", "P3", hace(1), "persona", "nuevo"),
            ("plazo", "P3", hace(24 * 60), "persona", "nuevo"),
        ] {
            sqlx::query(
                "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha,
                     ruta_eml, prioridad, origen, estado, creado)
                 VALUES (?, ?, 'cu1', ?, 'recibidos', 'a@x.example', 'Asunto', ?, 'x', ?, ?, ?, 'x')",
            )
            .bind(id)
            .bind(d.org())
            .bind(id)
            .bind(fecha)
            .bind(prioridad)
            .bind(origen)
            .bind(estado)
            .execute(&d.pool)
            .await
            .unwrap();
        }
        sqlx::query(
            "INSERT INTO plazos (id, organizacion_id, origen_tipo, origen_id, descripcion, desde, dias, tipo_dias,
                 vence, creado) VALUES ('pl1', ?, 'correo', 'plazo', 'Responder', '2026-10-01', 10, 'habiles', ?, 'x')",
        )
        .bind(d.org())
        .bind(&manana)
        .execute(&d.pool)
        .await
        .unwrap();
        d.sql("UPDATE correos SET plazo_id = 'pl1' WHERE id = 'plazo' AND organizacion_id = ?")
            .await;
        let residente = nuevo_del_equipo(&d, "Residente").await.unwrap();
        asignar_correo(&d, "urgente", Some(&residente))
            .await
            .unwrap();

        // Tres chats: uno espera respuesta, en otro ya respondí, el tercero es personal. Versión 0.4.1: dos más de
        // trabajo pero con la etiqueta «Personal » (con un espacio) o una subetiqueta suya: tampoco salen.
        d.sql(
            "INSERT INTO etiquetas (id, organizacion_id, nombre, madre_id, creada) VALUES
                 ('per', ?1, 'Personal ', NULL, 'x'), ('fam', ?1, 'Familia', 'per', 'x');
             INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado) VALUES
                 (?1, 'per', 'wa_chat', 'apartado', 'manual', 'x'), (?1, 'fam', 'wa_chat', 'hijo', 'manual', 'x')",
        )
        .await;
        for (chat, marca) in [
            ("espera", "trabajo"),
            ("respondido", "trabajo"),
            ("casa", "sin_decidir"),
            ("apartado", "trabajo"),
            ("hijo", "trabajo"),
        ] {
            sqlx::query(
                "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, ultimo_mensaje, creado)
                 VALUES (?, ?, ?, ?, 0, ?, ?, 'x')",
            )
            .bind(chat)
            .bind(d.org())
            .bind(format!("{chat}@s.whatsapp.net"))
            .bind(chat)
            .bind(marca)
            .bind(hace(1))
            .execute(&d.pool)
            .await
            .unwrap();
            for (n, mio, h) in [(1, false, 3), (2, chat == "respondido", 1)] {
                sqlx::query(
                    "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto,
                         tipo, creado) VALUES (?, ?, ?, ?, '573000000000', ?, ?, 'Hola', 'texto', 'x')",
                )
                .bind(format!("{chat}{n}"))
                .bind(d.org())
                .bind(chat)
                .bind(format!("{chat}{n}"))
                .bind(mio)
                .bind(hace(h))
                .execute(&d.pool)
                .await
                .unwrap();
            }
        }

        let h = hoy(&d).await.unwrap();
        let mut ids: Vec<_> = h.correos.iter().map(|c| c.id.as_str()).collect();
        ids.sort();
        assert_eq!(
            ids,
            ["plazo", "urgente"],
            "ni lo viejo, ni lo hecho, ni boletines, ni P3 sin plazo"
        );
        assert_eq!(
            h.chats.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            ["espera"]
        );
        assert_eq!(
            (h.a_cargo[0].nombre.as_str(), h.a_cargo[0].correos),
            ("Residente", 1)
        );
        hecho_correo(&d, "urgente", true).await.unwrap();
        assert_eq!(
            hoy(&d).await.unwrap().a_cargo[0].correos,
            0,
            "lo hecho ya no cuenta"
        );
    }

    #[test]
    fn lo_de_la_pantalla_va_al_registro_en_una_linea_y_corto() {
        assert_eq!(para_el_registro("ir(): «x»\notra"), "ir(): «x» otra");
        assert_eq!(para_el_registro(&"a".repeat(500)).len(), 200);
    }

    /// Versión 3.6 (hallazgo 17): en «Hoy» solo esperan los chats donde de verdad le piden algo; «Ya está» lo saca y
    /// algo nuevo que pida respuesta lo devuelve.
    #[tokio::test]
    async fn hoy_solo_muestra_los_chats_que_piden_respuesta() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        let hace = |m: i64| (chrono::Utc::now() - chrono::TimeDelta::minutes(m)).to_rfc3339();
        d.sql(
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
                 VALUES ('n1', ?, 'Obra', '573000000001', 'x')",
        )
        .await;
        // (chat, es grupo, [(mío, tipo, texto)]) del más viejo al más nuevo.
        type Chat = (
            &'static str,
            bool,
            &'static [(bool, &'static str, &'static str)],
        );
        let chats: [Chat; 6] = [
            (
                "foto",
                true,
                &[(false, "texto", "Buenos días"), (false, "image", "")],
            ),
            (
                "sticker",
                false,
                &[
                    (true, "texto", "Ya le mandé el acta"),
                    (false, "sticker", ""),
                ],
            ),
            (
                "ok",
                false,
                &[(true, "texto", "Mañana voy"), (false, "texto", "listo 👍")],
            ),
            (
                "pregunta",
                false,
                &[
                    (false, "texto", "¿Cuándo manda el plano?"),
                    (false, "image", ""),
                ],
            ),
            (
                "mencion",
                true,
                &[
                    (false, "texto", "@573000000001 revise el informe"),
                    (false, "image", ""),
                ],
            ),
            (
                "grupo",
                true,
                &[
                    (false, "texto", "Fundida la placa"),
                    (false, "texto", "listo"),
                ],
            ),
        ];
        for (chat, grupo, mensajes) in chats {
            sqlx::query(
                "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, ultimo_mensaje, creado)
                 VALUES (?1, ?2, ?1 || '@g.us', ?1, ?3, 'trabajo', ?4, 'x')",
            )
            .bind(chat)
            .bind(d.org())
            .bind(grupo)
            .bind(hace(1))
            .execute(&d.pool)
            .await
            .unwrap();
            for (n, (mio, tipo, texto)) in mensajes.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto,
                         tipo, creado) VALUES (?1 || ?2, ?3, ?1, ?1 || ?2, '573000000099', ?4, ?5, ?6, ?7, 'x')",
                )
                .bind(chat)
                .bind(n as i64)
                .bind(d.org())
                .bind(mio)
                .bind(hace(30 - n as i64))
                .bind(texto)
                .bind(tipo)
                .execute(&d.pool)
                .await
                .unwrap();
            }
        }
        let esperan = || async {
            let mut v: Vec<(String, String)> = hoy(&d)
                .await
                .unwrap()
                .chats
                .into_iter()
                .map(|c| (c.id, c.texto))
                .collect();
            v.sort();
            v
        };
        let par = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            esperan().await,
            [
                par("mencion", "@573000000001 revise el informe"),
                par("pregunta", "¿Cuándo manda el plano?")
            ],
            "se muestra el mensaje que pide respuesta, no la foto que llegó después"
        );

        // «Ya está» lo saca; un sticker después no lo devuelve; una pregunta nueva sí.
        resumen::estado_fuente(&d, "wa_chat", "pregunta", Some("terminado"))
            .await
            .unwrap();
        assert_eq!(esperan().await.len(), 1);
        let nuevo = |id: &'static str, tipo: &'static str, texto: &'static str| {
            sqlx::query(
                "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                     creado) VALUES (?1, ?2, 'pregunta', ?1, '573000000099', 0, ?3, ?4, ?5, 'x')",
            )
            .bind(id)
            .bind(d.org())
            .bind((chrono::Utc::now() + chrono::TimeDelta::seconds(5)).to_rfc3339())
            .bind(texto)
            .bind(tipo)
            .execute(&d.pool)
        };
        nuevo("p8", "sticker", "").await.unwrap();
        assert_eq!(esperan().await.len(), 1);
        nuevo("p9", "texto", "¿Y el plano?").await.unwrap();
        assert_eq!(esperan().await[1], par("pregunta", "¿Y el plano?"));
        assert!(
            resumen::estado_fuente(&d, "wa_chat", "no-existe", Some("terminado"))
                .await
                .is_err()
        );
        assert!(
            resumen::estado_fuente(&d, "persona", "x", Some("terminado"))
                .await
                .is_err()
        );
    }

    /// Versión 3.6 (n.º 420): un correo urgente marcado «Hecho» sigue en la lista de correo, sale con el filtro «Hecho»
    /// y deja de contar en Hoy (de donde sale el número rojo del menú «Correo», `b-correo`) y en lo que tiene a cargo
    /// cada uno.
    #[tokio::test]
    async fn el_correo_hecho_se_queda_en_la_lista_pero_no_cuenta() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        let hace_rato = (chrono::Utc::now() - chrono::TimeDelta::hours(1)).to_rfc3339();
        sqlx::query(
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?1, 'obra@empresa.example', 'imap', 'correo-x', 'x');
             INSERT INTO personas (id, organizacion_id, nombre, equipo, creada) VALUES ('pe1', ?1, 'Residente', 1, 'x');
             INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha, ruta_eml,
                     hilo, estado, prioridad, origen, a_cargo, creado) VALUES
                 ('u1', ?1, 'cu1', 'm1', 'recibidos', 'a@x.example', 'Urgente uno', ?2, 'x', 'h1', 'nuevo', 'P1',
                  'persona', 'pe1', 'x'),
                 ('u2', ?1, 'cu1', 'm2', 'recibidos', 'b@x.example', 'Urgente dos', ?2, 'x', 'h2', 'nuevo', 'P1',
                  'persona', 'pe1', 'x')",
        )
        .bind(d.org())
        .bind(&hace_rato)
        .execute(&d.pool)
        .await
        .unwrap();
        let ids = |l: Vec<FilaCorreo>| {
            let mut v = l.into_iter().map(|c| c.id).collect::<Vec<_>>();
            v.sort();
            v
        };
        let urgentes_de_hoy = || async {
            hoy(&d)
                .await
                .unwrap()
                .correos
                .into_iter()
                .filter(|c| c.prioridad.as_deref() == Some("P1"))
                .count()
        };
        let a_cargo = || async {
            hoy(&d)
                .await
                .unwrap()
                .a_cargo
                .iter()
                .map(|a| a.correos)
                .sum::<i64>()
        };
        assert_eq!(urgentes_de_hoy().await, 2);
        assert_eq!(a_cargo().await, 2);
        hecho_correo(&d, "u1", true).await.unwrap();
        assert_eq!(
            ids(lista_correo(&d, serde_json::json!({})).await),
            ["u1", "u2"],
            "marcarlo hecho no lo saca de la lista"
        );
        let hechos = serde_json::json!({ "hechos": "solo" });
        assert_eq!(ids(lista_correo(&d, hechos).await), ["u1"]);
        assert_eq!(
            urgentes_de_hoy().await,
            1,
            "Hoy y el número del menú no cuentan el hecho"
        );
        assert_eq!(a_cargo().await, 1, "ni lo que tiene a cargo cada uno");
    }

    #[tokio::test]
    async fn hecho_es_una_etiqueta_y_ver_mas_trae_lo_siguiente() {
        // N.º 423: marcar hecho no lo saca de la lista; «Hecho» y «Por hacer» son filtros, como una etiqueta.
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        d.sql("INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?, 'obra@empresa.example', 'imap', 'correo-x', '2026-12-14T00:00:00Z')").await;
        d.sql("INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha,
                     ruta_eml, hilo, estado, creado) VALUES
                 ('r1', ?1, 'cu1', 'm1', 'recibidos', 'a@x.example', 'Uno', '2026-12-01', 'x', 'h1', 'nuevo', 'x'),
                 ('r2', ?1, 'cu1', 'm2', 'recibidos', 'a@x.example', 'Dos', '2026-12-02', 'x', 'h2', 'nuevo', 'x'),
                 ('e1', ?1, 'cu1', 'm3', 'enviados', 'obra@empresa.example', 'Re: Uno', '2026-12-03', 'x', 'h1', 'hecho', 'x')").await;
        let ids = |l: Vec<FilaCorreo>| l.into_iter().map(|c| c.id).collect::<Vec<_>>();
        let todos = || lista_correo(&d, serde_json::json!({}));
        let con = |hechos: bool| {
            lista_correo(
                &d,
                serde_json::json!({ "hechos": if hechos { "solo" } else { "por_hacer" } }),
            )
        };
        assert_eq!(ids(todos().await), ["e1", "r2", "r1"], "lo enviado se ve");
        assert_eq!(hecho_correo(&d, "r2", true).await.unwrap(), 1);
        let lista = todos().await;
        assert_eq!(
            lista
                .iter()
                .map(|c| (c.id.as_str(), c.estado.as_str()))
                .collect::<Vec<_>>(),
            [("e1", "hecho"), ("r2", "hecho"), ("r1", "nuevo")],
            "el hecho sigue en la lista, con su marca"
        );
        assert_eq!(ids(con(true).await), ["r2"], "lo enviado no es «Hecho»");
        assert_eq!(ids(con(false).await), ["r1"], "por hacer: solo recibidos");
        let dos = serde_json::json!({ "limite": 2 });
        assert_eq!(ids(lista_correo(&d, dos).await), ["e1", "r2"]);
        hecho_correo(&d, "r2", false).await.unwrap();
        assert!(con(true).await.is_empty(), "se quitó la marca");
        assert_eq!(ids(con(false).await), ["r2", "r1"]);
        // Hoy (y lo que cuenta) sigue sin los hechos.
        hecho_correo(&d, "r1", true).await.unwrap();
        let hoy = consultas::correos(
            &d.pool,
            d.org(),
            &Filtro {
                limite: 10,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(ids(hoy), ["e1", "r2"]);
    }

    #[tokio::test]
    async fn terminado_en_el_resumen_saca_de_hoy_y_no_toca_correo() {
        // 0.4.1 (n.º 705, corrección del usuario): «Terminado» en el resumen del día saca el correo de Hoy; en Correo
        // sigue igual (por hacer, sin «Hecho»). «Hecho» en Correo no lo marca «Terminado». Archivar no lo saca de Hoy.
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        let ahora = chrono::Utc::now().to_rfc3339();
        d.sql("INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?, 'obra@empresa.example', 'imap', 'correo-x', '2026-12-14T00:00:00Z')").await;
        for (id, hilo) in [("r1", "h1"), ("r2", "h2")] {
            sqlx::query(
                "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha,
                     ruta_eml, hilo, estado, prioridad, creado)
                 VALUES (?, ?, 'cu1', ?, 'recibidos', 'a@x.example', 'Asunto', ?, 'x', ?, 'nuevo', 'P1', 'x')",
            )
            .bind(id)
            .bind(d.org())
            .bind(id)
            .bind(&ahora)
            .bind(hilo)
            .execute(&d.pool)
            .await
            .unwrap();
        }
        let ids = |l: Vec<FilaCorreo>| {
            let mut v = l.into_iter().map(|c| c.id).collect::<Vec<_>>();
            v.sort();
            v
        };
        let por_hacer = || lista_correo(&d, serde_json::json!({ "hechos": "por_hacer" }));
        let en_hoy = || async { ids(hoy(&d).await.unwrap().correos) };
        let estado = |id: &'static str| esperando::estado_correo(&d.pool, d.org(), id);
        assert_eq!(en_hoy().await, ["r1", "r2"]);
        esperando::marcar(&d.pool, d.org(), "correo", "r1", Some("terminado"))
            .await
            .unwrap();
        assert_eq!(en_hoy().await, ["r2"], "terminado sale de Hoy");
        assert_eq!(
            ids(por_hacer().await),
            ["r1", "r2"],
            "en Correo sigue por hacer"
        );
        // Deshacer lo devuelve a Hoy.
        esperando::marcar(&d.pool, d.org(), "correo", "r1", None)
            .await
            .unwrap();
        assert_eq!(en_hoy().await, ["r1", "r2"]);
        // «Hecho» en Correo no lo marca «Terminado» en el resumen, y quitarlo no toca una marca.
        hecho_correo(&d, "r2", true).await.unwrap();
        assert_eq!(estado("r2").await.unwrap(), None);
        esperando::marcar(&d.pool, d.org(), "correo", "r1", Some("terminado"))
            .await
            .unwrap();
        hecho_correo(&d, "r1", true).await.unwrap();
        hecho_correo(&d, "r1", false).await.unwrap();
        assert_eq!(estado("r1").await.unwrap().as_deref(), Some("terminado"));
        assert_eq!(ids(por_hacer().await), ["r1"]);
        // Archivar no lo saca de Hoy ni de Correo.
        hecho_correo(&d, "r2", false).await.unwrap();
        esperando::marcar(&d.pool, d.org(), "correo", "r2", Some("archivado"))
            .await
            .unwrap();
        assert_eq!(en_hoy().await, ["r2"]);
        assert_eq!(ids(por_hacer().await), ["r1", "r2"]);
    }

    #[tokio::test]
    async fn con_el_envio_apagado_la_pantalla_no_deja_salir_nada() {
        let tmp = ::pruebas::carpeta();
        let mut d = Datos::de_prueba(&tmp, |_| {}).await;
        assert!(!inicio(&d).await.unwrap().envio, "viene apagado");
        d.sql(
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?, 'obra@empresa.example', 'imap', 'correo-x', 'x')",
        )
        .await;
        d.sql("INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado) VALUES
                 ('w1', ?1, '573000000049@s.whatsapp.net', 'Proveedor', 0, 'trabajo', 'x')").await;
        let panel = whatsapp::motor::Panel::default();
        let b = correo::envio::Borrador {
            para: "ing@entidad.example".into(),
            texto: "Recibido".into(),
            ..Default::default()
        };
        for e in [
            enviar_whatsapp(&d, &panel, "w1", "Hola", None)
                .await
                .unwrap_err(),
            enviar_correo(&d, "cu1", &b, None).await.unwrap_err(),
        ] {
            assert!(e.contains("apagado"), "{e}");
        }
        // La respuesta automática se puede dejar escrita, aunque no salga hasta prender el envío.
        poner_respuesta_auto(&d, "w1", "Recibido, le respondo pronto")
            .await
            .unwrap();
        assert_eq!(
            respuesta_auto(&d, "w1").await.unwrap().as_deref(),
            Some("Recibido, le respondo pronto")
        );
        assert_eq!(
            con_respuesta(&d).await.unwrap()[0].nombre.as_deref(),
            Some("Proveedor")
        );
        // Prendido, WhatsApp pide el motor; y sin el motor conectado no sale (nunca se conecta en una prueba).
        d.config.envio.prendido = true;
        assert!(
            enviar_whatsapp(&d, &panel, "w1", "Hola", None)
                .await
                .unwrap_err()
                .contains("motor")
        );
        d.config.whatsapp.motor = true;
        d.sql(
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
                 VALUES ('n1', ?, 'Obra', '573000000002', 'x')",
        )
        .await;
        let e = enviar_whatsapp(&d, &panel, "w1", "Hola", None)
            .await
            .unwrap_err();
        assert!(e.contains("no está conectado"), "{e}");
    }

    #[tokio::test]
    async fn exportar_saca_solo_lo_de_trabajo_con_sus_archivos() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        agregar_contrato(&d, "C001", "Vía; de \"prueba\"", "obra")
            .await
            .unwrap();
        d.sql("INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?, 'obra@empresa.example', 'imap', 'correo-clave-secreta', '2026-12-14T00:00:00Z')").await;
        d.sql("INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, fecha,
                     texto, ruta_eml, hilo, creado) VALUES
                 ('co1', ?1, 'cu1', 'm1', 'recibidos', 'ing@entidad.example', 'Acta 7', '2026-12-01',
                     'Línea uno\nLínea dos', 'correo/co1.eml', 'h1', 'x'),
                 ('co2', ?1, 'cu1', 'm2', 'recibidos', 'tia@familia.example', 'Cumpleaños', '2026-12-02',
                     'Hola', 'correo/co2.eml', 'h2', 'x')").await;
        d.sql("INSERT INTO adjuntos (id, organizacion_id, correo_id, nombre, tamano, ruta, huella) VALUES
                 ('a1', ?1, 'co1', 'Acta 7.pdf', 2048, 'adjuntos/h/Acta 7.pdf', 'h'),
                 ('a2', ?1, 'co2', 'foto.jpg', 10, 'adjuntos/f/foto.jpg', 'f')").await;
        d.sql("INSERT INTO etiquetas (id, organizacion_id, nombre, creada) VALUES ('per', ?1, 'Personal', 'x')").await;
        d.sql("INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado) VALUES
                 (?1, 'per', 'correo', 'co2', 'manual', 'x')").await;
        d.sql("INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado) VALUES
                 ('w1', ?1, '120000000000000001@g.us', 'Obra', 1, 'trabajo', 'x'),
                 ('w2', ?1, '573000000049@s.whatsapp.net', 'Familia', 0, 'sin_decidir', 'x')").await;
        d.sql("INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado) VALUES
                 ('m1', ?1, 'w1', 'x1', '573001112233', 0, '2026-12-01', 'Vamos', 'texto', 'x'),
                 ('m2', ?1, 'w2', 'x2', '573000000049', 0, '2026-12-01', 'Te quiero', 'texto', 'x')").await;
        for (ruta, texto) in [
            ("correo/co1.eml", "eml de trabajo"),
            ("correo/co2.eml", "eml personal"),
            ("adjuntos/f/foto.jpg", "foto personal"),
        ] {
            let ruta = d.carpeta.raiz().join(ruta);
            std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
            std::fs::write(ruta, texto).unwrap();
        }

        // Versión 3.5: las subetiquetas salen con su madre.
        d.sql(
            "INSERT INTO etiquetas (id, organizacion_id, nombre, creada, madre_id) VALUES
                 ('cot', ?1, 'Cotizaciones', 'x', NULL), ('sub-a', ?1, 'Empresa A', 'x', 'cot')",
        )
        .await;

        let hecho = exportar(&d, "correo").await.unwrap();
        let carpeta = d.carpeta.raiz().join(&hecho.carpeta);
        let leer = |f: &str| std::fs::read_to_string(carpeta.join(f)).unwrap();
        let etiquetas_csv = leer("etiquetas.csv");
        assert!(etiquetas_csv.contains("\"madre_id\""), "{etiquetas_csv}");
        assert!(
            etiquetas_csv.contains("\"Empresa A\";\"x\";\"cot\""),
            "{etiquetas_csv}"
        );
        let correos_csv = leer("correos.csv");
        assert!(correos_csv.starts_with("\u{feff}\"id\";\"organizacion_id\""));
        assert!(correos_csv.contains("\"Línea uno\nLínea dos\""));
        assert!(!correos_csv.contains("Cumpleaños"), "lo personal no sale");
        assert!(
            leer("adjuntos.csv").contains(";\"2048\";"),
            "los números como texto"
        );
        assert!(
            !leer("cuentas_correo.csv").contains("clave"),
            "la clave no sale"
        );
        assert!(leer("contratos.csv").contains("\"Vía; de \"\"prueba\"\"\""));
        assert_eq!(leer("archivos/correo/co1.eml"), "eml de trabajo");
        assert!(!carpeta.join("archivos/correo/co2.eml").exists());
        assert!(!carpeta.join("archivos/adjuntos/f/foto.jpg").exists());
        assert_eq!((hecho.archivos, hecho.faltan), (1, 1), "el pdf no estaba");
        assert!(leer("LEEME.txt").contains("Faltan 1"));

        let wa = exportar(&d, "whatsapp").await.unwrap();
        assert_ne!(wa.carpeta, hecho.carpeta);
        let mensajes =
            std::fs::read_to_string(d.carpeta.raiz().join(&wa.carpeta).join("wa_mensajes.csv"))
                .unwrap();
        assert!(mensajes.contains("Vamos") && !mensajes.contains("Te quiero"));
        assert!(exportar(&d, "otro").await.is_err());

        // Paso 4.6f: todo junto es igual a los dos por separado (cada tabla y cada archivo), más la tabla de qué hay.
        let todo = exportar(&d, "todo").await.unwrap();
        let junto = d.carpeta.raiz().join(&todo.carpeta);
        for (parte, sola) in [("correo", &hecho), ("whatsapp", &wa)] {
            let sola = d.carpeta.raiz().join(&sola.carpeta);
            assert_eq!(
                archivos_de(&junto.join(parte)),
                archivos_de(&sola),
                "{parte}: lo mismo que por separado"
            );
        }
        assert_eq!(
            (todo.archivos, todo.faltan),
            (hecho.archivos + wa.archivos, hecho.faltan + wa.faltan)
        );
        assert_eq!(todo.tablas.len(), hecho.tablas.len() + wa.tablas.len());
        assert!(todo.tablas.contains(&("correo/correos".into(), 1)));
        assert!(todo.tablas.contains(&("whatsapp/wa_mensajes".into(), 1)));
        let contenido = std::fs::read_to_string(junto.join("contenido.csv")).unwrap();
        assert!(
            contenido.contains("\"correo\";\"correos.csv\";\"1\""),
            "{contenido}"
        );
        assert!(
            contenido.contains("\"whatsapp\";\"wa_mensajes.csv\";\"1\""),
            "{contenido}"
        );
        assert!(
            contenido.contains("\"correo\";\"archivos\";\"1\""),
            "{contenido}"
        );
        assert!(junto.join("LEEME.txt").exists());
    }

    /// Cada archivo de una carpeta exportada (ruta relativa) con su contenido, sin el LEEME (lleva la hora).
    fn archivos_de(raiz: &std::path::Path) -> Vec<(String, Vec<u8>)> {
        let mut todos = Vec::new();
        let mut pendientes = vec![raiz.to_path_buf()];
        while let Some(dir) = pendientes.pop() {
            for e in std::fs::read_dir(&dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    pendientes.push(p);
                } else if p.file_name().is_some_and(|n| n != "LEEME.txt") {
                    let rel = p.strip_prefix(raiz).unwrap().display().to_string();
                    todos.push((rel, std::fs::read(&p).unwrap()));
                }
            }
        }
        todos.sort();
        todos
    }

    /// Versión 3.6 (n.º 414): marcar personal un chat (o ponerle Personal) descarta lo que Claude dejó pendiente ahí.
    #[tokio::test]
    async fn marcar_personal_descarta_lo_pendiente_de_claude() {
        let tmp = ::pruebas::carpeta();
        let mut d = Datos::de_prueba(&tmp, |_| {}).await;
        d.config.claude.leer = true;
        d.sql("INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado) VALUES
                 ('w1', ?1, '120000000000000001@g.us', 'Obra', 1, 'trabajo', 'x'),
                 ('w2', ?1, '120000000000000002@g.us', 'Otra obra', 1, 'trabajo', 'x');
             INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, creada) VALUES
                 ('p1', ?1, 'wa_chat', 'w1', 'respuesta', 'Listo', 'x'),
                 ('p2', ?1, 'wa_chat', 'w2', 'respuesta', 'Listo', 'x')")
        .await;
        let estado = |id: &'static str| {
            let pool = d.pool.clone();
            async move {
                sqlx::query_scalar::<_, String>("SELECT estado FROM propuestas WHERE id = ?")
                    .bind(id)
                    .fetch_one(&pool)
                    .await
                    .unwrap()
            }
        };
        marcar(&d, "120000000000000001@g.us", "personal", None)
            .await
            .unwrap();
        assert_eq!(estado("p1").await, "descartada");
        assert_eq!(estado("p2").await, "pendiente");
        let personal = crear_etiqueta(&d, "Personal").await.unwrap();
        etiquetar(&d, &personal, "wa_chat", "w2", true)
            .await
            .unwrap();
        assert_eq!(estado("p2").await, "descartada");
    }

    #[tokio::test]
    async fn marcar_chats_desde_la_app() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        agregar_contrato(&d, "C001", "Vía de prueba", "obra")
            .await
            .unwrap();
        d.sql(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado) VALUES
                 ('w1', ?1, '120000000000000001@g.us', 'Obra de prueba', 1, '2026-12-14T00:00:00Z'),
                 ('w2', ?1, '573000000049@s.whatsapp.net', 'Familia', 0, '2026-12-14T00:00:00Z')",
        )
        .await;

        let canal = "120000000000000001@g.us";
        assert!(marcar(&d, canal, "trabajo", Some("C999")).await.is_err());
        marcar(&d, canal, "trabajo", Some("C001")).await.unwrap();
        marcar(&d, "573000000049@s.whatsapp.net", "personal", None)
            .await
            .unwrap();
        assert!(marcar(&d, canal, "otra", None).await.is_err());

        let trabajo = chats(&d, Some("trabajo"), None).await.unwrap();
        assert_eq!(trabajo.len(), 1);
        assert_eq!(trabajo[0].contrato.as_deref(), Some("C001"));
        let personales = chats(&d, Some("personal"), Some("")).await.unwrap();
        assert_eq!(personales[0].nombre.as_deref(), Some("Familia"));
        assert_eq!(inicio(&d).await.unwrap().cuentas.len(), 0);
        assert!(mensajes(&d, &trabajo[0].id, None).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn varios_numeros_de_whatsapp_cada_uno_con_su_estado() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        let panel = whatsapp::motor::Panel::default();
        agregar_numero(&d, "Celular de obra").await.unwrap();
        agregar_numero(&d, "Personal").await.unwrap();
        let lista = motores(&d, &panel).await.unwrap();
        assert_eq!(lista.len(), 2);
        assert!(
            lista
                .iter()
                .all(|m| m.situacion.fase == "apagado" && m.qr_svg.is_none())
        );
        // El nombre lo pone siempre el usuario.
        assert!(agregar_numero(&d, " ").await.is_err());
        assert_eq!(motores(&d, &panel).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn pedidos_a_mano_del_motor_sin_conexion_avisan_y_no_cambian_nada() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        let panel = whatsapp::motor::Panel::default();
        d.sql(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
                 VALUES ('w1', ?, '573000000049@s.whatsapp.net', 'Ana Ruiz', 0, '2026-12-14')",
        )
        .await;
        d.sql("INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                     creado)
                 VALUES ('m1', ?, 'w1', 'M1', '573000000049', 0, '2026-12-01T00:00:00Z', '', 'image', '2026-12-14')").await;
        d.sql("INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, ruta, error, intentos)
                 VALUES ('a1', ?, 'm1', 'foto.jpg', 'image', 'x/foto.jpg', 'ya no está', 5)").await;

        let e = historial_viejo(&d, &panel, "w1").await.unwrap_err();
        assert!(e.contains("no está conectado"), "{e}");
        let e = pedir_de_nuevo(&d, &panel, "a1").await.unwrap_err();
        assert!(e.contains("conector"), "{e}");
        let intentos: i64 = sqlx::query_scalar("SELECT intentos FROM wa_adjuntos")
            .fetch_one(&d.pool)
            .await
            .unwrap();
        assert_eq!(
            intentos, 5,
            "si no se pudo pedir, el archivo queda como estaba"
        );
    }

    #[tokio::test]
    async fn etiquetas_buscar_personas_y_temas() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        agregar_contrato(&d, "C001", "Vía de prueba", "obra")
            .await
            .unwrap();
        d.sql("INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
                 VALUES ('cu1', ?, 'yo@empresa.example', 'imap', 'correo-x', '2026-12-14T00:00:00Z')").await;
        d.sql("INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, remitente_nombre,
                     asunto, fecha, texto, ruta_eml, contrato_id, prioridad, creado)
                 SELECT 'co1', ?1, 'cu1', 'm1', 'recibidos', 'Ana@Banco.example', 'Ana Ruiz', 'Extracto de diciembre',
                     '2099-01-01T00:00:00Z', 'Su extracto está listo', 'x.eml',
                     (SELECT id FROM contratos WHERE codigo = 'C001'), 'P2', '2026-12-14'").await;
        d.sql(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
                 VALUES ('w1', ?, '573000000049@s.whatsapp.net', 'Ana Ruiz', 0, '2026-12-14')",
        )
        .await;
        d.sql("INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, remitente_nombre, mio,
                     fecha, texto, tipo, creado)
                 VALUES ('m1', ?, 'w1', 'M1', '573000000049', 'Ana Ruiz', 0, '2099-01-02T00:00:00Z',
                     'Le mandé el extracto por correo', 'texto', '2026-12-14')").await;

        // Una etiqueta con una regla: etiqueta lo guardado y sirve de filtro.
        let bancos = crear_etiqueta(&d, "Bancos").await.unwrap();
        assert_eq!(
            agregar_regla_etiqueta(&d, &bancos, "dominio", "banco.example")
                .await
                .unwrap(),
            1
        );
        let lista = lista_correo(&d, serde_json::json!({ "etiqueta": bancos })).await;
        assert_eq!(lista[0].etiquetas.as_deref(), Some("Bancos"));
        etiquetar(&d, &bancos, "wa_chat", "w1", true).await.unwrap();
        assert_eq!(chats(&d, None, Some(&bancos)).await.unwrap().len(), 1);
        etiquetar(&d, &bancos, "wa_chat", "w1", false)
            .await
            .unwrap();
        assert!(chats(&d, None, Some(&bancos)).await.unwrap().is_empty());
        assert_eq!(reglas_etiqueta(&d).await.unwrap().len(), 1);

        // Reglas de contrato para lo que llegue.
        assert!(
            agregar_regla_contrato(&d, "dominio", "x.example", None, Some(""))
                .await
                .is_err()
        );
        agregar_regla_contrato(&d, "dominio", "entidad.example", Some("C001"), None)
            .await
            .unwrap();
        let reglas = reglas_contrato(&d).await.unwrap();
        assert_eq!(reglas[0].contrato.as_deref(), Some("C001"));
        quitar_regla_contrato(&d, &reglas[0].id).await.unwrap();
        assert!(reglas_contrato(&d).await.unwrap().is_empty());

        // Buscar en todo, y lo de una persona junto (por su nombre, en correo y WhatsApp).
        assert_eq!(buscar(&d, "extracto", None, None).await.unwrap().len(), 2);
        assert_eq!(
            buscar(&d, "", Some("Ana Ruiz"), None).await.unwrap().len(),
            2
        );
        let gente = personas(&d).await.unwrap();
        assert_eq!(gente.len(), 2);
        assert!(
            gente
                .iter()
                .any(|p| p.canal == "correo" && p.quien == "ana@banco.example" && p.id.is_none())
        );
        let t = temas(&d).await.unwrap();
        assert_eq!((t[0].correos, t[0].urgentes, t[0].chats), (1, 1, 0));

        d.carpeta.escribir("adjuntos/x/a.pdf", b"12345").unwrap();
        let e = espacio(&d);
        assert_eq!(e.adjuntos, 5);
        assert!(e.base > 0);
        borrar_etiqueta(&d, &bancos).await.unwrap();
        assert!(etiquetas(&d).await.unwrap().is_empty());
    }

    /// Versión 3.5 (n.º 400): subetiquetas desde la pantalla. Filtrar por la madre trae lo de sus subetiquetas sin
    /// repetir filas; la marca dice «Madre › Sub»; una madre con hijas no se borra; un solo nivel; Personal aparte.
    #[tokio::test]
    async fn subetiquetas_desde_la_pantalla() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        d.sql(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
                 VALUES ('w1', ?1, '573000000001@s.whatsapp.net', 'Proveedor A', 0, 'x'),
                        ('w2', ?1, '573000000002@s.whatsapp.net', 'Proveedor B', 0, 'x')",
        )
        .await;
        let cot = crear_etiqueta(&d, "Cotizaciones").await.unwrap();
        let a = crear_subetiqueta(&d, &cot, "Empresa A").await.unwrap();
        let b = crear_subetiqueta(&d, &cot, "Empresa B").await.unwrap();
        assert!(
            crear_subetiqueta(&d, &a, "Sede 1").await.is_err(),
            "un solo nivel"
        );
        assert!(crear_subetiqueta(&d, &cot, "Personal").await.is_err());
        etiquetar(&d, &a, "wa_chat", "w1", true).await.unwrap();
        etiquetar(&d, &cot, "wa_chat", "w1", true).await.unwrap();
        etiquetar(&d, &b, "wa_chat", "w2", true).await.unwrap();
        let mut ids: Vec<String> = chats(&d, None, Some(&cot))
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        ids.sort();
        assert_eq!(
            ids,
            ["w1", "w2"],
            "la madre trae sus subetiquetas, sin repetir"
        );
        let w2 = chats(&d, None, Some(&b)).await.unwrap();
        assert_eq!(w2.len(), 1);
        assert_eq!(w2[0].etiquetas.as_deref(), Some("Cotizaciones › Empresa B"));
        // La lista: cada madre seguida de sus subetiquetas.
        let l = etiquetas(&d).await.unwrap();
        assert_eq!(
            l.iter().map(|e| e.ruta.as_str()).collect::<Vec<_>>(),
            [
                "Cotizaciones",
                "Cotizaciones › Empresa A",
                "Cotizaciones › Empresa B"
            ]
        );
        // No se borra una madre con hijas; se renombra y se mueve.
        let e = borrar_etiqueta(&d, &cot).await.unwrap_err();
        assert!(e.contains("subetiqueta"), "{e}");
        renombrar_etiqueta(&d, &b, "Empresa Beta").await.unwrap();
        mover_etiqueta(&d, &b, Some("")).await.unwrap();
        assert_eq!(chats(&d, None, Some(&cot)).await.unwrap().len(), 1);
        assert!(
            mover_etiqueta(&d, &cot, Some(&b)).await.is_err(),
            "una madre no baja de nivel"
        );
        borrar_etiqueta(&d, &a).await.unwrap();
        borrar_etiqueta(&d, &cot).await.unwrap();
    }

    #[tokio::test]
    async fn solo_se_abren_archivos_de_la_carpeta_de_datos() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        d.carpeta
            .escribir("whatsapp/medios/x/foto.jpg", b"jpg")
            .unwrap();
        let ruta = archivo(&d, "whatsapp/medios/x/foto.jpg").unwrap();
        assert_eq!(std::fs::read(ruta).unwrap(), b"jpg");
        assert!(archivo(&d, "whatsapp/medios/x/no-esta.jpg").is_err());
        // Un archivo que existe pero fuera de la carpeta: en otra carpeta de prueba, junto a la de datos.
        let otra = ::pruebas::carpeta();
        let fuera = otra.path().join("afuera.jpg");
        std::fs::write(&fuera, b"jpg").unwrap();
        let nombre = otra.path().file_name().unwrap().to_string_lossy();
        let rel = format!("../{nombre}/afuera.jpg");
        assert!(
            d.carpeta.raiz().join(&rel).is_file(),
            "la ruta relativa llega al archivo de afuera"
        );
        assert!(archivo(&d, &rel).is_err());
        assert!(archivo(&d, fuera.to_str().unwrap()).is_err());
    }

    #[tokio::test]
    async fn la_configuracion_se_guarda_sin_cambiar_la_organizacion() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        d.config.guardar(&d.carpeta.config()).unwrap();
        let mut nueva = d.config.clone();
        nueva.organizacion.id = "otra".into();
        nueva.correo.microsoft.client_id = "11111111-2222-3333-4444-555555555555".into();
        nueva.correo.meses_primera_descarga = 3;
        assert!(
            !guardar_config(&d, nueva.clone()).unwrap(),
            "de todo a 3 meses no amplía"
        );
        let mut d = d;
        d.config.correo.meses_primera_descarga = 3;
        nueva.correo.meses_primera_descarga = 0;
        assert!(
            guardar_config(&d, nueva).unwrap(),
            "de 3 meses a todo sí amplía"
        );
        let leida = Config::cargar(&d.carpeta.config()).unwrap();
        assert_eq!(leida.organizacion.id, d.config.organizacion.id);
        assert_eq!(
            leida.correo.microsoft.client_id,
            "11111111-2222-3333-4444-555555555555"
        );

        let mut mala = leida.clone();
        mala.correo.minutos_entre_revisiones = 0;
        assert!(
            guardar_config(&d, mala)
                .unwrap_err()
                .contains("minutos_entre_revisiones")
        );

        // Con la base compartida ya cerrada (como queda al detener el servicio), las cuentas olvidan
        // hasta dónde leyeron.
        d.sql("INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada) VALUES ('k', ?, 'a@b.example', 'gmail', 'k', '2026-01-01')").await;
        d.sql("INSERT INTO cuentas_carpetas (cuenta_id, organizacion_id, carpeta, ultimo_uid, actualizada) VALUES ('k', ?, 'recibidos', 99, '2026-01-01')").await;
        d.pool.close().await;
        releer_correo(&d).await.unwrap();
        let pool = base::abrir(&d.carpeta.base()).await.unwrap();
        let quedan: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cuentas_carpetas")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(quedan, 0);
    }

    /// Versión 0.3.6 (n.º 421): en Personas nadie sale con su código. El LID y el número de la misma persona van en
    /// una sola fila con el nombre de la agenda; un LID del que no se sabe nada sale como «Contacto de WhatsApp
    /// (…1234)» y cuenta entre los que no tienen nombre; su ficha nueva sale con el nombre que se le conoce.
    #[tokio::test]
    async fn personas_junta_el_lid_con_su_numero_y_nunca_muestra_el_codigo() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        d.sql(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
                 VALUES ('g', ?, '120363000000000001@g.us', 'Obra · comité', 1, '2026-12-01')",
        )
        .await;
        d.sql("INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                     creado) VALUES
                 ('a1', ?1, 'g', 'A1', '100000000000011', 0, '2026-12-16T10:00:00Z', 'hola', 'texto', 'x'),
                 ('a2', ?1, 'g', 'A2', '100000000000011', 0, '2026-12-16T10:01:00Z', 'hola', 'texto', 'x'),
                 ('a3', ?1, 'g', 'A3', '573000000011', 0, '2026-12-16T10:02:00Z', 'hola', 'texto', 'x'),
                 ('x1', ?1, 'g', 'X1', '100000000000042', 0, '2026-12-16T10:03:00Z', 'hola', 'texto', 'x')").await;
        d.sql("INSERT INTO wa_contactos (organizacion_id, propio, jid, alterno, agenda, actualizado)
                 VALUES (?, '573000000002', '573000000011@s.whatsapp.net', '100000000000011@lid', 'Ana Ruiz', 'x')").await;
        // Sin haber pasado todavía el nombre a los mensajes: igual sale bien.
        for vuelta in 0..2 {
            let gente = personas(&d).await.unwrap();
            assert_eq!(gente.len(), 2, "vuelta {vuelta}");
            let ana = gente.iter().find(|p| p.quien == "573000000011").unwrap();
            assert_eq!(ana.nombre.as_deref(), Some("Ana Ruiz"));
            assert_eq!((ana.cuantos, ana.sin_nombre), (3, false));
            assert_eq!(ana.contactos, "+57 300 000 0011");
            assert_eq!(ana.buscar, "573000000011");
            let otro = gente.iter().find(|p| p.quien == "100000000000042").unwrap();
            assert_eq!(otro.nombre.as_deref(), Some("Contacto de WhatsApp (…0042)"));
            assert_eq!(otro.contactos, "Contacto de WhatsApp (…0042)");
            assert!(otro.sin_nombre);
            for p in &gente {
                let a_la_vista = format!("{:?} {}", p.nombre, p.contactos);
                assert!(
                    !a_la_vista.contains("1000000000000"),
                    "nunca el código crudo: {a_la_vista}"
                );
            }
            whatsapp::contactos::poner_todos(&d.pool, d.org())
                .await
                .unwrap();
        }
        // Su ficha nueva sale con su nombre y guarda el número (no el LID).
        let ficha = ficha_persona(&d, None, Some("wa"), Some("573000000011"))
            .await
            .unwrap();
        assert_eq!(ficha.nombre, "Ana Ruiz");
        let id = guardar_persona(
            &d,
            "",
            Some(("wa", "573000000011")),
            &ficha.nombre,
            false,
            None,
        )
        .await
        .unwrap();
        let gente = personas(&d).await.unwrap();
        assert_eq!(gente.len(), 2, "con ficha sigue siendo una sola fila");
        let ana = gente
            .iter()
            .find(|p| p.id.as_deref() == Some(id.as_str()))
            .unwrap();
        assert_eq!((ana.cuantos, ana.nombre.as_deref()), (3, Some("Ana Ruiz")));
        // Una ficha vieja abierta con el LID también junta las dos formas.
        d.sql(
            "UPDATE persona_contactos SET valor = '100000000000011' WHERE valor = '573000000011'",
        )
        .await;
        let gente = personas(&d).await.unwrap();
        assert_eq!(gente.len(), 2);
        assert_eq!(
            gente
                .iter()
                .find(|p| p.id.as_deref() == Some(id.as_str()))
                .unwrap()
                .cuantos,
            3
        );
    }

    /// Versión 3.6 (n.º 429): «Ver todo» de una persona que escribió con su número y con su LID trae los mensajes de
    /// las dos formas (antes, solo los del número), buscando por cualquiera de las dos.
    #[tokio::test]
    async fn ver_todo_trae_lo_del_lid_y_lo_del_numero() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        d.sql(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
                 VALUES ('g', ?, '120363000000000001@g.us', 'Obra · comité', 1, '2026-12-01')",
        )
        .await;
        d.sql("INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo,
                     creado) VALUES
                 ('a1', ?1, 'g', 'A1', '100000000000011', 0, '2026-12-16T10:00:00Z', 'hola', 'texto', 'x'),
                 ('a2', ?1, 'g', 'A2', '573000000011', 0, '2026-12-16T10:02:00Z', 'hola', 'texto', 'x'),
                 ('x1', ?1, 'g', 'X1', '100000000000042', 0, '2026-12-16T10:03:00Z', 'hola', 'texto', 'x')").await;
        d.sql("INSERT INTO wa_contactos (organizacion_id, propio, jid, alterno, agenda, actualizado)
                 VALUES (?, '573000000002', '573000000011@s.whatsapp.net', '100000000000011@lid', 'Ana Ruiz', 'x')").await;
        let ana = personas(&d)
            .await
            .unwrap()
            .into_iter()
            .find(|p| p.quien == "573000000011")
            .unwrap();
        for quien in [ana.buscar.as_str(), "100000000000011"] {
            let mut ids: Vec<String> = buscar(&d, "", Some(quien), None)
                .await
                .unwrap()
                .into_iter()
                .map(|h| h.objeto_id)
                .collect();
            ids.sort();
            assert_eq!(ids, ["a1", "a2"], "buscando {quien}");
        }
        // Sin pareja conocida, solo lo suyo.
        let solo: Vec<String> = buscar(&d, "", Some("100000000000042"), None)
            .await
            .unwrap()
            .into_iter()
            .map(|h| h.objeto_id)
            .collect();
        assert_eq!(solo, ["x1"]);
    }
}
