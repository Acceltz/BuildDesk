//! `config.toml`: opciones de la app. Nunca lleva claves (esas van cifradas en `claves\`).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Error, Resultado, archivo};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub organizacion: Organizacion,
    #[serde(default)]
    pub respaldo: Respaldo,
    #[serde(default)]
    pub registro: Registro,
    #[serde(default)]
    pub correo: Correo,
    #[serde(default)]
    pub whatsapp: Whatsapp,
    #[serde(default)]
    pub claude: Claude,
    #[serde(default)]
    pub envio: Envio,
    #[serde(default)]
    pub propuestos: Propuestos,
    #[serde(default)]
    pub visor: Visor,
    /// Versión 3.7: los avisos de Windows de lo que llega.
    #[serde(default)]
    pub avisos: Avisos,
    // ---- 0.4.2 actualizar (paso 4.9)
    /// Cómo se pone una versión nueva de BuildDesk (`[actualizar]`).
    #[serde(default)]
    pub actualizar: Actualizar,
    // ---- fin 0.4.2 actualizar
    /// Versión 3.7: el config.toml de donde se leyó (no se guarda en él). Con él, [`Config::modelos`] vuelve a leer
    /// los modelos en cada llamada a Claude: se cambian sin reabrir BuildDesk.
    #[serde(skip)]
    archivo: Archivo,
}

/// La ruta de [`Config::archivo`]. No cuenta al comparar dos configuraciones (son las mismas opciones).
#[derive(Debug, Clone, Default)]
struct Archivo(Option<PathBuf>);

impl PartialEq for Archivo {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Versión 3.7: qué mensajes y correos nuevos salen como aviso de Windows (Sistema › Avisos). Solo lo que
/// llega en el momento, de otra persona; nunca el historial, lo importado ni la primera descarga.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Avisos {
    /// WhatsApp: «todos», «trabajo» (de trabajo y vigilados), «vigilados» o «ninguno».
    pub whatsapp: String,
    /// Correo: «personas» (lo que escribe una persona), «urgentes» (solo P1) o «ninguno». Los automáticos y los
    /// boletines nunca avisan.
    pub correo: String,
    /// 0.4.3: el interruptor «Avisos de Windows» (así viene: prendido). Apagado no sale ningún aviso de Windows: ni
    /// WhatsApp, ni correo, ni borradores de Claude, ni nada.
    pub prendidos: bool,
    /// 0.4.3: «Silenciar por…»: hasta cuándo están apagados (hora del PC, «AAAA-MM-DDTHH:MM:SS»). Vacío: hasta que el
    /// usuario los vuelva a prender.
    pub silencio_hasta: String,
}

impl Default for Avisos {
    fn default() -> Self {
        Self {
            // Versión 3.7 (n.º 467): solo los de trabajo (y los vigilados); el usuario lo puede cambiar a «todos».
            whatsapp: "trabajo".into(),
            correo: "personas".into(),
            prendidos: true,
            silencio_hasta: String::new(),
        }
    }
}

impl Avisos {
    /// 0.4.3: ¿están apagados los avisos de Windows a esa hora (la del PC)? Pasada la hora de «Silenciar por…», se
    /// vuelven a prender solos. Una hora que no se entiende cuenta como «hasta que los vuelva a prender».
    pub fn apagados_a(&self, ahora: chrono::NaiveDateTime) -> bool {
        !self.prendidos && self.hasta().is_none_or(|h| ahora < h)
    }

    /// 0.4.3: hasta cuándo están silenciados, si es por un rato.
    pub fn hasta(&self) -> Option<chrono::NaiveDateTime> {
        chrono::NaiveDateTime::parse_from_str(self.silencio_hasta.trim(), HORA_SILENCIO).ok()
    }
}

/// 0.4.3: cómo se escribe en config.toml la hora de «Silenciar por…».
pub const HORA_SILENCIO: &str = "%Y-%m-%dT%H:%M:%S";

// ---- 0.4.2 actualizar (paso 4.9)
/// Cómo se pone una versión nueva de BuildDesk (Sistema › General › Actualizaciones). Se guarda sin reabrir BuildDesk
/// y se lee de config.toml cada vez ([`Config::actualizar_actual`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Actualizar {
    /// «solo» (así viene): se baja, se revisa y se pone sola la próxima vez que se cierra BuildDesk. «avisar»: avisa
    /// y el usuario toca «Actualizar».
    pub modo: String,
}

impl Default for Actualizar {
    fn default() -> Self {
        Self {
            modo: "solo".into(),
        }
    }
}

/// Los modos de `[actualizar]`.
pub const MODOS_ACTUALIZAR: [&str; 2] = ["solo", "avisar"];
// ---- fin 0.4.2 actualizar

/// El visor de archivos (versión 2). Por defecto todo se ve dentro del Tablero (pedido del usuario: «por defecto se
/// abren dentro de la app»).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Visor {
    /// true: los PDF (adjuntos, archivos de WhatsApp y el PDF de evidencia) se abren con el programa de Windows en
    /// vez del visor del Tablero.
    pub pdf_con_windows: bool,
}

/// Chats propuestos como de trabajo por reglas fijas, sin IA (paso 4.5c).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Propuestos {
    /// Palabras de obra: en el nombre del chat o en sus mensajes, lo acercan a «de trabajo». Sin importar
    /// mayúsculas ni tildes.
    pub palabras_obra: Vec<String>,
}

impl Default for Propuestos {
    fn default() -> Self {
        Self {
            palabras_obra: [
                "obra",
                "interventoría",
                "contrato",
                "frente",
                "residente",
                "ing.",
                "ingeniero",
                "sst",
                "pmt",
                "acta",
                "comité",
                "contratista",
                "consorcio",
                "unión temporal",
                "avance",
                "cronograma",
                "presupuesto",
                "cantidades",
                "planos",
                "concreto",
                "vía",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        }
    }
}

/// Enviar WhatsApp y correo desde el Tablero (paso 4.3d). Apagado hasta que el usuario lo prenda en Sistema ›
/// Envío; apagado, nada sale (ni lo que escriba el usuario ni las respuestas automáticas).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Envio {
    pub prendido: bool,
    /// Versión 3.8 (paso 4.7e): el envío poco a poco de las listas (`[envio.cola]`).
    pub cola: Cola,
}

/// Versión 3.8 (paso 4.7e): cuándo sale lo de la cola de las listas y cuánto espera entre un mensaje y otro. Cada día
/// es `["08:00", "17:00"]` (desde y hasta, hora de este PC) o `[]` (ese día no sale nada). Sin tope de chats por día:
/// lo pidió así el usuario (08-decisiones n.º 499).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cola {
    /// De lunes a viernes.
    pub semana: Vec<String>,
    pub sabado: Vec<String>,
    pub domingo: Vec<String>,
    /// Minutos al azar entre un mensaje y otro: de `espera_minima` a `espera_maxima`.
    pub espera_minima: u32,
    pub espera_maxima: u32,
}

impl Default for Cola {
    fn default() -> Self {
        let tramo = |a: &str, b: &str| vec![a.to_string(), b.to_string()];
        Self {
            semana: tramo("08:00", "17:00"),
            sabado: tramo("08:00", "12:00"),
            domingo: Vec::new(),
            espera_minima: 2,
            espera_maxima: 6,
        }
    }
}

/// La espera más larga que se puede poner entre dos mensajes (4 horas).
pub const ESPERA_MAXIMA: u32 = 240;

impl Cola {
    /// Desde y hasta de ese día de la semana; `None`: ese día no sale nada.
    pub fn tramo(&self, dia: chrono::Weekday) -> Option<(chrono::NaiveTime, chrono::NaiveTime)> {
        use chrono::Weekday::{Sat, Sun};
        let t = match dia {
            Sat => &self.sabado,
            Sun => &self.domingo,
            _ => &self.semana,
        };
        match t.as_slice() {
            [a, b] => {
                let hora = |h: &str| chrono::NaiveTime::parse_from_str(h.trim(), "%H:%M").ok();
                Some((hora(a)?, hora(b)?)).filter(|(a, b)| a < b)
            }
            _ => None,
        }
    }

    /// Versión 3.9: también la usa el conector del orquestador antes de dejar un horario nuevo para aprobar.
    pub fn validar(&self) -> Resultado<()> {
        for (dia, t) in [
            ("semana", &self.semana),
            ("sabado", &self.sabado),
            ("domingo", &self.domingo),
        ] {
            let bien = match t.as_slice() {
                [] => true,
                [_, _] => {
                    let d = match dia {
                        "sabado" => chrono::Weekday::Sat,
                        "domingo" => chrono::Weekday::Sun,
                        _ => chrono::Weekday::Mon,
                    };
                    self.tramo(d).is_some()
                }
                _ => false,
            };
            if !bien {
                return Err(Error::Config(format!(
                    "envio.cola.{dia}: [\"HH:MM\", \"HH:MM\"] con la primera hora antes que la segunda, o [] (ese día no sale nada)"
                )));
            }
        }
        if self.espera_minima == 0
            || self.espera_minima > self.espera_maxima
            || self.espera_maxima > ESPERA_MAXIMA
        {
            return Err(Error::Config(format!(
                "envio.cola: la espera va de 1 a {ESPERA_MAXIMA} minutos y la mínima no puede pasar de la máxima"
            )));
        }
        Ok(())
    }
}

/// Claude lee el Tablero por el conector MCP (`builddesk-consola mcp`, paso 4.3a). Apagado hasta que el usuario lo prenda en
/// Sistema › Claude; aun prendido solo ve lo de trabajo y solo propone (08-decisiones, n.º 117-120).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Claude {
    pub leer: bool,
    /// Dónde está Claude Code, si el usuario lo escogió con «Buscar Claude Code…» (paso 4.5d). Vacío: se busca solo.
    pub programa: String,
    /// Versión 3.7: el modelo de cada uso (`[claude.modelos]`, Sistema › Claude).
    pub modelos: Modelos,
    /// 0.4.4 voz: la voz con que Claude dice las notas de voz (`[claude.voz]`, Sistema › Claude).
    pub voz: VozClaude,
}

/// 0.4.4 voz: la voz de Claude (Supertonic 3, diez voces). `voz` va de 0 a 9 (0 a 4 de mujer, 5 a 9 de hombre) y
/// `velocidad` de 0,7 a 1,5 (1 = normal). Lo que esté fuera se lleva al valor más cercano al usarlo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VozClaude {
    pub voz: u8,
    pub velocidad: f32,
}

impl Default for VozClaude {
    fn default() -> Self {
        Self {
            voz: 0,
            velocidad: 1.0,
        }
    }
}

impl VozClaude {
    pub const VOCES: u8 = 10;
    pub const VELOCIDAD_MINIMA: f32 = 0.7;
    pub const VELOCIDAD_MAXIMA: f32 = 1.5;

    /// La voz y la velocidad dentro de lo que se puede usar.
    pub fn al_usar(&self) -> (u8, f32) {
        let v = if self.velocidad.is_finite() {
            self.velocidad
        } else {
            1.0
        };
        (
            self.voz.min(Self::VOCES - 1),
            v.clamp(Self::VELOCIDAD_MINIMA, Self::VELOCIDAD_MAXIMA),
        )
    }
}

/// Versión 3.7: con qué modelo trabaja Claude en cada uso. Cada uno es `opus`, `sonnet`, `haiku` o vacío («El de
/// Claude Code»: sin `--model`, el que tenga escogido Claude Code). Los de fábrica son los de antes: el filtro del
/// Vigilante con Haiku, sus borradores con Opus y lo demás sin `--model`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Modelos {
    /// El Claude principal (el orquestador) y el de cada etiqueta.
    pub principal: String,
    /// Los agentes que despliega el orquestador.
    pub agentes: String,
    /// El Vigilante: lee lo nuevo y dice si hay que responder.
    pub vigilante_filtro: String,
    /// El Vigilante: escribe el borrador.
    pub vigilante_borrador: String,
    /// El resumen del día.
    pub resumen: String,
    /// Las reglas que responden solas y «Que Claude proponga» en Por clasificar.
    pub reglas: String,
    /// Las listas para escribirle a muchos.
    pub listas: String,
}

impl Default for Modelos {
    fn default() -> Self {
        Self {
            principal: String::new(),
            agentes: String::new(),
            vigilante_filtro: "haiku".into(),
            vigilante_borrador: "opus".into(),
            resumen: String::new(),
            reglas: String::new(),
            listas: String::new(),
        }
    }
}

/// Los modelos que se pueden escoger (vacío: el de Claude Code).
pub const MODELOS: [&str; 4] = ["", "opus", "sonnet", "haiku"];

/// Lo que vale en `[avisos]` (versión 3.7).
const AVISOS_WHATSAPP: [&str; 4] = ["todos", "trabajo", "vigilados", "ninguno"];
const AVISOS_CORREO: [&str; 3] = ["personas", "urgentes", "ninguno"];

impl Modelos {
    fn todos(&self) -> [(&'static str, &str); 7] {
        [
            ("principal", &self.principal),
            ("agentes", &self.agentes),
            ("vigilante_filtro", &self.vigilante_filtro),
            ("vigilante_borrador", &self.vigilante_borrador),
            ("resumen", &self.resumen),
            ("reglas", &self.reglas),
            ("listas", &self.listas),
        ]
    }
}

/// Lo que va en los argumentos de Claude Code para ese modelo: `--model <alias>`, o nada si es «El de Claude Code».
pub fn con_modelo(modelo: &str) -> Vec<String> {
    match modelo.trim() {
        "" => Vec::new(),
        m => vec!["--model".into(), m.into()],
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Organizacion {
    /// Identificador UUID; se crea una sola vez con el config.toml de fábrica.
    pub id: String,
    pub nombre: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Respaldo {
    /// Hora del respaldo diario (0 a 23).
    pub hora: u32,
    /// Cuántos respaldos diarios se guardan.
    pub conservar: usize,
    /// Carpeta en otro disco o memoria USB para la copia semanal (paso 4.4c). Vacía: sin copia.
    pub copia_externa: String,
}

impl Default for Respaldo {
    fn default() -> Self {
        Self {
            hora: 2,
            conservar: 14,
            copia_externa: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Registro {
    /// error, warn, info, debug o trace.
    pub nivel: String,
    /// Cuántos archivos diarios de registro se guardan.
    pub conservar: usize,
}

impl Default for Registro {
    fn default() -> Self {
        Self {
            nivel: "info".into(),
            conservar: 30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Correo {
    /// Cuántos meses hacia atrás baja la primera descarga de cada cuenta; 0 = todo el historial.
    pub meses_primera_descarga: u32,
    /// Cada cuántos minutos se revisa lo nuevo.
    pub minutos_entre_revisiones: u32,
    /// Cuántas cuentas se leen al mismo tiempo.
    pub cuentas_a_la_vez: usize,
    /// Palabras que vuelven un correo P1 (urgente). Sin importar mayúsculas ni tildes.
    pub palabras_p1: Vec<String>,
    /// Palabras de un correo que pide una acción concreta (P2).
    pub palabras_p2: Vec<String>,
    pub microsoft: Microsoft,
}

impl Default for Correo {
    fn default() -> Self {
        let lista = |p: &[&str]| p.iter().map(|s| s.to_string()).collect();
        Self {
            meses_primera_descarga: 0,
            minutos_entre_revisiones: 5,
            cuentas_a_la_vez: 4,
            palabras_p1: lista(&[
                "requerimiento",
                "incumplimiento",
                "sancionatorio",
                "multa",
                "tutela",
                "derecho de petición",
                "póliza",
                "siniestro",
                "caducidad",
                "urgente",
            ]),
            palabras_p2: lista(&[
                "solicitamos",
                "se solicita",
                "favor remitir",
                "allegar",
                "requerimos",
                "para su aprobación",
                "para su revisión",
                "citación",
                "convocatoria",
                "comité",
            ]),
            microsoft: Microsoft::default(),
        }
    }
}

/// Registro de la app en Microsoft Entra (se hace una sola vez; ver docs/contexto).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Microsoft {
    /// «Id. de aplicación (cliente)» del registro en Microsoft Entra. Vacío: Microsoft 365 no se puede agregar.
    pub client_id: String,
    /// «organizations» (cuentas de trabajo de cualquier empresa) o el id del inquilino.
    pub inquilino: String,
}

impl Default for Microsoft {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            inquilino: "organizations".into(),
        }
    }
}

/// WhatsApp va por el motor propio del Tablero (paso 4.2, 08-decisiones). Una config vieja con `url_conector` o
/// `carpeta_conector` (las del conector viejo, ya borrado en la 0.3.9) se sigue leyendo: esas líneas se ignoran y
/// desaparecen la próxima vez que se guarde.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Whatsapp {
    /// El motor propio del Tablero (vinculado con QR desde la app). Apagado: WhatsApp apagado.
    pub motor: bool,
    /// Versión 3.7: «Bajar archivos solos» (viene prendido). Prendido: los archivos de los chats de trabajo se bajan
    /// solos; apagado: ninguno, quedan con «Bajar». Cada chat puede decir «Siempre» o «Nunca» (`wa_chats.archivos`).
    pub bajar_archivos: bool,
}

impl Default for Whatsapp {
    fn default() -> Self {
        Self {
            motor: false,
            bajar_archivos: true,
        }
    }
}

impl Whatsapp {
    /// WhatsApp prendido: con el motor propio.
    pub fn prendido(&self) -> bool {
        self.motor
    }
}

impl Config {
    /// Valores de fábrica con un identificador de organización nuevo.
    pub fn de_fabrica() -> Self {
        Self {
            organizacion: Organizacion {
                id: uuid::Uuid::new_v4().to_string(),
                nombre: "Mi organización".into(),
            },
            respaldo: Respaldo::default(),
            registro: Registro::default(),
            correo: Correo::default(),
            whatsapp: Whatsapp::default(),
            claude: Claude::default(),
            envio: Envio::default(),
            propuestos: Propuestos::default(),
            visor: Visor::default(),
            avisos: Avisos::default(),
            actualizar: Actualizar::default(),
            archivo: Archivo::default(),
        }
    }

    /// Versión 3.7: los modelos de cada uso como están AHORA en config.toml (Sistema › Claude los guarda sin
    /// reabrir BuildDesk), o los de memoria si esta configuración no salió de un archivo o el archivo no se puede leer.
    /// Se llama en cada llamada a Claude (leer el archivo cuesta poco al lado de Claude).
    pub fn modelos(&self) -> Modelos {
        self.archivo
            .0
            .as_deref()
            .and_then(|ruta| Self::cargar(ruta).ok())
            .map(|c| c.claude.modelos)
            .unwrap_or_else(|| self.claude.modelos.clone())
    }

    /// Versión 3.8: el envío como está AHORA en config.toml (el interruptor y `[envio.cola]`, que Sistema ›
    /// Envío guarda sin reabrir BuildDesk), o el de memoria si no se puede leer. La cola lo lee en cada vuelta.
    pub fn envio_actual(&self) -> Envio {
        self.archivo
            .0
            .as_deref()
            .and_then(|ruta| Self::cargar(ruta).ok())
            .map(|c| c.envio)
            .unwrap_or_else(|| self.envio.clone())
    }

    // ---- 0.4.2 actualizar (paso 4.9)
    /// `[actualizar]` como está AHORA en config.toml (se cambia sin reabrir BuildDesk), o el de memoria.
    pub fn actualizar_actual(&self) -> Actualizar {
        self.archivo
            .0
            .as_deref()
            .and_then(|ruta| Self::cargar(ruta).ok())
            .map(|c| c.actualizar)
            .unwrap_or_else(|| self.actualizar.clone())
    }

    /// Guarda solo `[actualizar] modo` en config.toml, sobre lo que hay en el archivo en ese momento.
    pub fn guardar_actualizar(ruta: &Path, modo: &str) -> Resultado<()> {
        let mut c = Self::cargar(ruta)?;
        c.actualizar.modo = modo.to_string();
        c.guardar(ruta)
    }
    // ---- fin 0.4.2 actualizar

    /// Versión 3.8: guarda solo `[envio.cola]` en config.toml, sin tocar lo demás (ni el interruptor).
    pub fn guardar_cola(ruta: &Path, cola: Cola) -> Resultado<()> {
        cola.validar()?;
        let mut c = Self::cargar(ruta)?;
        c.envio.cola = cola;
        c.guardar(ruta)
    }

    /// 0.4.4 voz: guarda solo `[claude.voz]` en config.toml, sin tocar lo demás y sin reabrir BuildDesk (se lee al
    /// preparar cada nota).
    pub fn guardar_voz_claude(ruta: &Path, voz: VozClaude) -> Resultado<()> {
        let (v, velocidad) = voz.al_usar();
        let mut c = Self::cargar(ruta)?;
        c.claude.voz = VozClaude { voz: v, velocidad };
        c.guardar(ruta)
    }

    /// Versión 3.7: guarda solo los modelos en config.toml, sin tocar lo demás y sin reabrir BuildDesk.
    pub fn guardar_modelos(ruta: &Path, modelos: Modelos) -> Resultado<()> {
        let mut c = Self::cargar(ruta)?;
        c.claude.modelos = modelos;
        c.guardar(ruta)
    }

    /// Lee config.toml. Si falta y la base ya existe, trae el del respaldo más reciente de esa misma organización
    /// (con las cuentas, el WhatsApp y los ajustes del usuario); si no hay ninguno, lo vuelve a crear con la
    /// organización que está en la base (si no, la app abriría vacía con otra organización); sin base, el de fábrica
    /// (4.4b, punto 9).
    pub async fn cargar_o_rehacer(carpeta: &crate::carpeta::Carpeta) -> Resultado<Self> {
        let ruta = carpeta.config();
        if !ruta.exists() && carpeta.base().is_file() {
            let pool = crate::base::abrir_solo_lectura(&carpeta.base()).await?;
            // Si ya hay dos (un config.toml perdido antes de este arreglo), la que tiene más historia.
            let org: Option<(String, String)> = sqlx::query_as(
                "SELECT id, nombre FROM organizaciones o
                 ORDER BY (SELECT COUNT(*) FROM auditoria a WHERE a.organizacion_id = o.id) DESC, creada
                 LIMIT 1",
            )
            .fetch_optional(&pool)
            .await
            .unwrap_or(None);
            pool.close().await;
            let respaldado = org.as_ref().and_then(|(id, _)| {
                crate::respaldo::lista(carpeta)
                    .ok()?
                    .into_iter()
                    .filter(|c| c.completo && c.con_config)
                    .map(|c| carpeta.respaldos().join(c.nombre).join("config.toml"))
                    .find(|r| Self::cargar(r).is_ok_and(|v| v.organizacion.id == *id))
            });
            if let Some(copia) = respaldado {
                tracing::warn!(
                    "Faltaba config.toml: se trae el del respaldo {}",
                    copia.display()
                );
                fs::copy(&copia, &ruta).map_err(archivo(&ruta))?;
            } else if let Some((id, nombre)) = org {
                tracing::warn!(
                    "Faltaba config.toml: se vuelve a crear con la organización de la base"
                );
                let config = Self {
                    organizacion: Organizacion { id, nombre },
                    ..Self::de_fabrica()
                };
                config.guardar(&ruta)?;
            }
        }
        Self::cargar_o_crear(&ruta)
    }

    /// Lee config.toml; si no existe, lo crea con los valores de fábrica.
    pub fn cargar_o_crear(ruta: &Path) -> Resultado<Self> {
        if !ruta.exists() {
            let config = Self::de_fabrica();
            // create_new: si otro proceso lo creó en el mismo instante, no se pisa.
            match fs::File::create_new(ruta) {
                Ok(mut f) => {
                    f.write_all(config.a_texto().as_bytes())
                        .map_err(archivo(ruta))?;
                    return Ok(Self {
                        archivo: Archivo(Some(ruta.to_path_buf())),
                        ..config
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(archivo(ruta)(e)),
            }
        }
        Self::cargar(ruta)
    }

    pub fn cargar(ruta: &Path) -> Resultado<Self> {
        let texto = fs::read_to_string(ruta).map_err(archivo(ruta))?;
        let mut config: Self = toml::from_str(&texto).map_err(|e| Error::Config(e.to_string()))?;
        // Versión 3.7 (n.º 479): un nivel de avisos raro (escrito a mano) no deja a BuildDesk sin abrir: vale el de
        // fábrica, como dice la n.º 467.
        if !AVISOS_WHATSAPP.contains(&config.avisos.whatsapp.as_str()) {
            config.avisos.whatsapp = Avisos::default().whatsapp;
        }
        if !AVISOS_CORREO.contains(&config.avisos.correo.as_str()) {
            config.avisos.correo = Avisos::default().correo;
        }
        // 0.4.2 actualizar: un modo raro (escrito a mano) vale como el de fábrica («solo»).
        if !MODOS_ACTUALIZAR.contains(&config.actualizar.modo.as_str()) {
            config.actualizar = Actualizar::default();
        }
        // Versión 3.8: lo mismo con un horario de la cola mal escrito a mano: vale el de fábrica.
        if config.envio.cola.validar().is_err() {
            tracing::warn!("[envio.cola] mal escrito en config.toml: se usa el horario de fábrica");
            config.envio.cola = Cola::default();
        }
        config.validar()?;
        config.archivo = Archivo(Some(ruta.to_path_buf()));
        Ok(config)
    }

    fn validar(&self) -> Resultado<()> {
        if uuid::Uuid::parse_str(&self.organizacion.id).is_err() {
            return Err(Error::Config("organizacion.id debe ser un UUID".into()));
        }
        if self.respaldo.hora > 23 {
            return Err(Error::Config("respaldo.hora va de 0 a 23".into()));
        }
        if self.respaldo.conservar == 0 || self.registro.conservar == 0 {
            return Err(Error::Config("«conservar» debe ser 1 o más".into()));
        }
        if !["error", "warn", "info", "debug", "trace"].contains(&self.registro.nivel.as_str()) {
            return Err(Error::Config(
                "registro.nivel: error, warn, info, debug o trace".into(),
            ));
        }
        let c = &self.correo;
        if c.meses_primera_descarga > 600 {
            return Err(Error::Config(
                "correo.meses_primera_descarga va de 0 (todo el historial) a 600".into(),
            ));
        }
        for (uso, m) in self.claude.modelos.todos() {
            if !MODELOS.contains(&m) {
                return Err(Error::Config(format!(
                    "claude.modelos.{uso}: opus, sonnet, haiku o vacío (el de Claude Code)"
                )));
            }
        }
        if c.minutos_entre_revisiones == 0 || c.cuentas_a_la_vez == 0 {
            return Err(Error::Config(
                "correo.minutos_entre_revisiones y correo.cuentas_a_la_vez deben ser 1 o más"
                    .into(),
            ));
        }
        if !AVISOS_WHATSAPP.contains(&self.avisos.whatsapp.as_str()) {
            return Err(Error::Config(
                "avisos.whatsapp: todos, trabajo, vigilados o ninguno".into(),
            ));
        }
        if !AVISOS_CORREO.contains(&self.avisos.correo.as_str()) {
            return Err(Error::Config(
                "avisos.correo: personas, urgentes o ninguno".into(),
            ));
        }
        // 0.4.2 actualizar
        if !MODOS_ACTUALIZAR.contains(&self.actualizar.modo.as_str()) {
            return Err(Error::Config("actualizar.modo: solo o avisar".into()));
        }
        self.envio.cola.validar()
    }

    /// Guarda los cambios hechos desde la app: revisa los valores y reemplaza el archivo de una vez
    /// (se escribe aparte y se cambia de nombre, para no dejarlo a medias si se va la luz).
    pub fn guardar(&self, ruta: &Path) -> Resultado<()> {
        self.validar()?;
        let nuevo = ruta.with_extension("toml.nuevo");
        fs::write(&nuevo, self.a_texto()).map_err(archivo(&nuevo))?;
        fs::rename(&nuevo, ruta).map_err(archivo(ruta))
    }

    /// El archivo con comentarios para quien lo abra (el de fábrica y el que guarda la app).
    fn a_texto(&self) -> String {
        format!(
            r#"# Configuración de BuildDesk.
# Aquí NO van contraseñas ni tokens: esas se guardan cifradas en la carpeta «claves».

[organizacion]
# Identificador interno; no lo cambie (todas las tablas de la base lo usan).
id = "{id}"
nombre = {nombre}

[respaldo]
# Copia diaria de tablero.db en la carpeta «respaldos» (también al cerrar el servicio).
hora = {hora}
conservar = {conservar_respaldos}

# Copia semanal a otro disco o memoria USB (por ejemplo E:\Copias). Vacía: sin copia.
copia_externa = {copia_externa}

[registro]
# error, warn, info, debug o trace. El registro nunca muestra claves ni el texto de los mensajes.
nivel = {nivel}
conservar = {conservar_registro}

[correo]
# Primera lectura de cada cuenta: cuántos meses hacia atrás; 0 = todo el historial.
meses_primera_descarga = {meses}
minutos_entre_revisiones = {minutos}
cuentas_a_la_vez = {a_la_vez}
# Palabras que vuelven un correo urgente (P1) o que piden una acción (P2). No importan mayúsculas ni tildes.
palabras_p1 = {p1}
palabras_p2 = {p2}

[correo.microsoft]
# Para cuentas de Microsoft 365: el «Id. de aplicación (cliente)» del registro en Microsoft Entra.
client_id = {client_id}
inquilino = {inquilino}

[whatsapp]
# true: el motor propio de BuildDesk, vinculado con un QR desde la app (Sistema). false: WhatsApp apagado.
motor = {motor}
# true (así viene): los archivos (fotos, audios, videos, documentos) de los chats de trabajo se bajan solos.
# false: no se baja ninguno solo; cada mensaje muestra «Bajar». Cada chat puede tener su propia opción.
bajar_archivos = {bajar_archivos}

[claude]
# true: Claude puede leer lo de trabajo (correos sin la etiqueta Personal y chats de trabajo) y dejar propuestas
# que usted acepta en la app. Nada se envía.
leer = {claude_leer}
# Dónde está Claude Code (claude.exe o claude.cmd). Vacío: BuildDesk lo busca en los lugares de siempre.
programa = {claude_programa}

[claude.modelos]
# El modelo de cada uso: "opus", "sonnet", "haiku" o "" (el que tenga escogido Claude Code).
principal = {m_principal}
agentes = {m_agentes}
vigilante_filtro = {m_filtro}
vigilante_borrador = {m_borrador}
resumen = {m_resumen}
reglas = {m_reglas}
listas = {m_listas}

[claude.voz]
# 0.4.4: la voz con que Claude dice las notas de voz de WhatsApp (Sistema › Claude). voz: de 0 a 9 (0 a 4 de
# mujer, 5 a 9 de hombre). velocidad: de 0.7 a 1.5 (1.0 = normal).
voz = {voz_claude}
velocidad = {voz_velocidad:.2}

[envio]
# true: BuildDesk puede enviar WhatsApp y correo (lo que usted escribe y las respuestas automáticas que usted
# escoja). false: no sale nada.
prendido = {envio}

[envio.cola]
# El envío poco a poco de las listas: solo en estas horas (las de este PC). Cada día es ["08:00", "17:00"] o []
# (ese día no sale nada). Entre un mensaje y otro espera al azar de espera_minima a espera_maxima minutos.
semana = {cola_semana}
sabado = {cola_sabado}
domingo = {cola_domingo}
espera_minima = {cola_min}
espera_maxima = {cola_max}

[propuestos]
# Palabras de obra: en el nombre de un chat o en sus mensajes, ayudan a proponerlo como de trabajo.
palabras_obra = {palabras_obra}

[visor]
# true: los PDF se abren con el programa de Windows. false (así viene): se ven dentro de BuildDesk.
pdf_con_windows = {pdf_con_windows}

[avisos]
# Avisos de Windows de lo que llega en el momento (nunca del historial). WhatsApp: "trabajo" (así viene: de trabajo
# y vigilados), "todos", "vigilados" o "ninguno". Correo: "personas", "urgentes" (solo P1) o "ninguno".
whatsapp = {avisos_wa}
correo = {avisos_correo}
# El interruptor «Avisos de Windows» (Sistema › Avisos). false: no sale ningún aviso de Windows. Con silencio_hasta
# ("AAAA-MM-DDTHH:MM:SS", hora del PC) se vuelven a prender solos a esa hora; vacío: hasta que los vuelva a prender.
prendidos = {avisos_prendidos}
silencio_hasta = {avisos_hasta}

[actualizar]
# Versiones nuevas de BuildDesk (de GitHub, firmadas). "solo" (así viene): se bajan, se revisan y se ponen solas la
# próxima vez que cierre BuildDesk. "avisar": BuildDesk avisa y usted toca «Actualizar».
modo = {actualizar_modo}
"#,
            id = self.organizacion.id,
            nombre = toml::Value::String(self.organizacion.nombre.clone()),
            hora = self.respaldo.hora,
            conservar_respaldos = self.respaldo.conservar,
            nivel = toml::Value::String(self.registro.nivel.clone()),
            conservar_registro = self.registro.conservar,
            meses = self.correo.meses_primera_descarga,
            minutos = self.correo.minutos_entre_revisiones,
            a_la_vez = self.correo.cuentas_a_la_vez,
            p1 = lista_toml(&self.correo.palabras_p1),
            p2 = lista_toml(&self.correo.palabras_p2),
            client_id = toml::Value::String(self.correo.microsoft.client_id.clone()),
            inquilino = toml::Value::String(self.correo.microsoft.inquilino.clone()),
            motor = self.whatsapp.motor,
            claude_leer = self.claude.leer,
            claude_programa = toml::Value::String(self.claude.programa.clone()),
            m_principal = toml::Value::String(self.claude.modelos.principal.clone()),
            m_agentes = toml::Value::String(self.claude.modelos.agentes.clone()),
            m_filtro = toml::Value::String(self.claude.modelos.vigilante_filtro.clone()),
            m_borrador = toml::Value::String(self.claude.modelos.vigilante_borrador.clone()),
            m_resumen = toml::Value::String(self.claude.modelos.resumen.clone()),
            m_reglas = toml::Value::String(self.claude.modelos.reglas.clone()),
            m_listas = toml::Value::String(self.claude.modelos.listas.clone()),
            voz_claude = self.claude.voz.voz,
            voz_velocidad = self.claude.voz.velocidad,
            envio = self.envio.prendido,
            cola_semana = lista_toml(&self.envio.cola.semana),
            cola_sabado = lista_toml(&self.envio.cola.sabado),
            cola_domingo = lista_toml(&self.envio.cola.domingo),
            cola_min = self.envio.cola.espera_minima,
            cola_max = self.envio.cola.espera_maxima,
            copia_externa = toml::Value::String(self.respaldo.copia_externa.clone()),
            palabras_obra = lista_toml(&self.propuestos.palabras_obra),
            pdf_con_windows = self.visor.pdf_con_windows,
            bajar_archivos = self.whatsapp.bajar_archivos,
            avisos_wa = toml::Value::String(self.avisos.whatsapp.clone()),
            avisos_correo = toml::Value::String(self.avisos.correo.clone()),
            avisos_prendidos = self.avisos.prendidos,
            avisos_hasta = toml::Value::String(self.avisos.silencio_hasta.clone()),
            actualizar_modo = toml::Value::String(self.actualizar.modo.clone()),
        )
    }
}

fn lista_toml(palabras: &[String]) -> String {
    let partes: Vec<String> = palabras
        .iter()
        .map(|p| toml::Value::String(p.clone()).to_string())
        .collect();
    format!("[{}]", partes.join(", "))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Versión 3.7: los modelos de cada uso vienen como antes (Haiku y Opus en el Vigilante, lo demás el de Claude
    /// Code), se guardan en `[claude.modelos]`, un config.toml sin esa parte se lee con los de fábrica y uno
    /// desconocido no se guarda.
    #[test]
    fn los_modelos_de_claude() {
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("config.toml");
        let mut c = Config::cargar_o_crear(&ruta).unwrap();
        assert_eq!(c.claude.modelos, Modelos::default());
        assert_eq!(
            (
                c.claude.modelos.vigilante_filtro.as_str(),
                c.claude.modelos.vigilante_borrador.as_str(),
                c.claude.modelos.principal.as_str()
            ),
            ("haiku", "opus", "")
        );
        assert!(
            std::fs::read_to_string(&ruta)
                .unwrap()
                .contains("[claude.modelos]")
        );
        c.claude.modelos.agentes = "sonnet".into();
        c.claude.modelos.vigilante_filtro = String::new();
        c.guardar(&ruta).unwrap();
        let leida = Config::cargar(&ruta).unwrap();
        assert_eq!(leida.claude.modelos.agentes, "sonnet");
        assert_eq!(leida.claude.modelos.vigilante_filtro, "");
        c.claude.modelos.resumen = "gpt".into();
        assert!(c.guardar(&ruta).is_err());
        let vieja = tmp.path().join("vieja.toml");
        std::fs::write(
            &vieja,
            "[organizacion]\nid = \"6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5\"\nnombre = \"P\"\n[claude]\nleer = true\n",
        )
        .unwrap();
        assert_eq!(
            Config::cargar(&vieja).unwrap().claude.modelos,
            Modelos::default()
        );
        assert!(con_modelo("").is_empty());
        assert_eq!(con_modelo("opus"), ["--model", "opus"]);
    }

    /// Versión 3.7: guardar los modelos cambia lo que lee la próxima llamada a Claude con la configuración que ya
    /// estaba abierta (sin reabrir BuildDesk); sin archivo, valen los de memoria.
    #[test]
    fn los_modelos_se_leen_del_archivo_en_cada_llamada() {
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("config.toml");
        let abierta = Config::cargar_o_crear(&ruta).unwrap();
        assert_eq!(abierta.modelos().principal, "");
        let nuevos = Modelos {
            principal: "sonnet".into(),
            ..Modelos::default()
        };
        Config::guardar_modelos(&ruta, nuevos.clone()).unwrap();
        assert_eq!(abierta.modelos(), nuevos);
        assert_eq!(Config::cargar(&ruta).unwrap().modelos(), nuevos);
        let malos = Modelos {
            agentes: "gpt".into(),
            ..Modelos::default()
        };
        assert!(Config::guardar_modelos(&ruta, malos).is_err());
        assert_eq!(abierta.modelos(), nuevos, "uno desconocido no se guarda");
        let mut en_memoria = Config::de_fabrica();
        en_memoria.claude.modelos.agentes = "haiku".into();
        assert_eq!(en_memoria.modelos().agentes, "haiku");
    }

    /// Versión 3.8: el horario de la cola viene de lunes a viernes de 8 a 5 y el sábado de 8 a 12, con 2 a 6 minutos
    /// entre mensajes; se guarda sin tocar el interruptor y la configuración ya abierta lo lee en la vuelta siguiente;
    /// uno malo no se guarda, y uno mal escrito a mano no impide abrir (vale el de fábrica).
    #[test]
    fn el_horario_de_la_cola() {
        use chrono::{NaiveTime, Weekday};
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("config.toml");
        let abierta = Config::cargar_o_crear(&ruta).unwrap();
        let c = &abierta.envio.cola;
        let h = |t: &str| NaiveTime::parse_from_str(t, "%H:%M").unwrap();
        assert_eq!(c.tramo(Weekday::Fri), Some((h("08:00"), h("17:00"))));
        assert_eq!(c.tramo(Weekday::Sat), Some((h("08:00"), h("12:00"))));
        assert_eq!(c.tramo(Weekday::Sun), None);
        assert_eq!((c.espera_minima, c.espera_maxima), (2, 6));
        assert!(
            std::fs::read_to_string(&ruta)
                .unwrap()
                .contains("[envio.cola]")
        );
        let nueva = Cola {
            sabado: Vec::new(),
            espera_maxima: 10,
            ..Cola::default()
        };
        Config::guardar_cola(&ruta, nueva.clone()).unwrap();
        let ahora = abierta.envio_actual();
        assert_eq!(ahora.cola, nueva);
        assert!(!ahora.prendido, "el interruptor no se toca");
        for mala in [
            Cola {
                espera_minima: 0,
                ..Cola::default()
            },
            Cola {
                espera_minima: 7,
                espera_maxima: 6,
                ..Cola::default()
            },
            Cola {
                espera_maxima: ESPERA_MAXIMA + 1,
                ..Cola::default()
            },
            Cola {
                semana: vec!["17:00".into(), "08:00".into()],
                ..Cola::default()
            },
            Cola {
                domingo: vec!["8".into()],
                ..Cola::default()
            },
        ] {
            assert!(
                Config::guardar_cola(&ruta, mala.clone()).is_err(),
                "{mala:?}"
            );
        }
        assert_eq!(abierta.envio_actual().cola, nueva, "lo malo no se guardó");
        let a_mano = std::fs::read_to_string(&ruta)
            .unwrap()
            .replace("espera_maxima = 10", "espera_maxima = 0");
        std::fs::write(&ruta, a_mano).unwrap();
        assert_eq!(Config::cargar(&ruta).unwrap().envio.cola, Cola::default());
    }

    #[test]
    fn crea_el_de_fabrica_y_lo_vuelve_a_leer_igual() {
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("config.toml");
        let creada = Config::cargar_o_crear(&ruta).unwrap();
        assert!(ruta.exists());
        assert_eq!(
            creada.respaldo,
            Respaldo {
                hora: 2,
                conservar: 14,
                copia_externa: String::new(),
            }
        );
        // La segunda vez lee el mismo archivo: el identificador no cambia.
        assert_eq!(Config::cargar_o_crear(&ruta).unwrap(), creada);
    }

    #[test]
    fn lo_que_guarda_la_app_se_vuelve_a_leer_igual_y_lo_malo_no_se_guarda() {
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("config.toml");
        let mut config = Config::cargar_o_crear(&ruta).unwrap();
        config.organizacion.nombre = r#"Consorcio "Vías" del Norte"#.into();
        config.correo.microsoft.client_id = "11111111-2222-3333-4444-555555555555".into();
        config.correo.palabras_p1.push("acción popular".into());
        config.whatsapp.motor = true;
        config.claude.leer = true;
        config.envio.prendido = true;
        config.respaldo.copia_externa = r"E:\Copias".into();
        config.propuestos.palabras_obra = vec!["andén".into()];
        config.whatsapp.bajar_archivos = false;
        config.avisos.whatsapp = "vigilados".into();
        config.avisos.correo = "urgentes".into();
        config.guardar(&ruta).unwrap();
        assert_eq!(Config::cargar(&ruta).unwrap(), config);

        let mut malo = config.clone();
        malo.respaldo.hora = 30;
        assert!(malo.guardar(&ruta).is_err());
        assert_eq!(Config::cargar(&ruta).unwrap(), config);
    }

    #[tokio::test]
    async fn sin_config_toml_usa_la_organizacion_de_la_base() {
        let tmp = ::pruebas::carpeta();
        let carpeta = crate::carpeta::Carpeta::en(tmp.path()).unwrap();
        let primera = Config::cargar_o_rehacer(&carpeta).await.unwrap();
        let pool = crate::base::abrir(&carpeta.base()).await.unwrap();
        crate::base::asegurar_organizacion(&pool, &primera.organizacion)
            .await
            .unwrap();
        pool.close().await;
        fs::remove_file(carpeta.config()).unwrap();
        let otra_vez = Config::cargar_o_rehacer(&carpeta).await.unwrap();
        assert_eq!(otra_vez.organizacion, primera.organizacion);
        assert!(carpeta.config().is_file());
    }

    /// Si hay un respaldo de la misma organización, vuelve su config.toml entero (no uno de fábrica); el de otra
    /// organización no se usa.
    #[tokio::test]
    async fn sin_config_toml_trae_el_del_respaldo_de_la_misma_organizacion() {
        let tmp = ::pruebas::carpeta();
        let carpeta = crate::carpeta::Carpeta::en(tmp.path()).unwrap();
        let mut mia = Config::cargar_o_rehacer(&carpeta).await.unwrap();
        mia.respaldo.conservar = 9;
        mia.guardar(&carpeta.config()).unwrap();
        let pool = crate::base::abrir(&carpeta.base()).await.unwrap();
        crate::base::asegurar_organizacion(&pool, &mia.organizacion)
            .await
            .unwrap();
        let dia = |d| chrono::NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
        crate::respaldo::respaldar(&pool, &carpeta, dia(13), 14)
            .await
            .unwrap();
        // Un respaldo más nuevo, pero con config.toml de otra organización: no sirve.
        let ajena = Config::de_fabrica();
        ajena.guardar(&carpeta.config()).unwrap();
        crate::respaldo::respaldar(&pool, &carpeta, dia(14), 14)
            .await
            .unwrap();
        pool.close().await;
        fs::remove_file(carpeta.config()).unwrap();
        let vuelta = Config::cargar_o_rehacer(&carpeta).await.unwrap();
        assert_eq!(vuelta, mia);
    }

    #[test]
    fn una_ruta_de_windows_sobrevive_al_archivo() {
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("config.toml");
        let mut config = Config::de_fabrica();
        config.claude.programa = r#"C:\Usuarios\Prueba "x"\claude.exe"#.into();
        config.visor.pdf_con_windows = true;
        fs::write(&ruta, config.a_texto()).unwrap();
        assert_eq!(Config::cargar(&ruta).unwrap(), config);
    }

    /// Versión 0.3.9: una config de antes, con las dos líneas del conector viejo (ya borrado), se lee sin error; al
    /// guardarla ninguna de las dos queda en el archivo. Versión 0.4.3: igual con `[claude] escribir` (quitada).
    #[test]
    fn la_config_vieja_del_conector_se_lee_y_al_guardarla_ya_no_las_tiene() {
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("config.toml");
        fs::write(
            &ruta,
            "[organizacion]\nid = \"6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5\"\nnombre = \"Prueba\"\n\n[whatsapp]\n\
             carpeta_conector = 'C:\\Usuarios\\Prueba\\whatsapp-mcp\\whatsapp-bridge\\store'\n\
             url_conector = \"http://127.0.0.1:8080/api\"\nmotor = true\n\n[claude]\nescribir = ['C:\\Informes']\n",
        )
        .unwrap();
        let config = Config::cargar(&ruta).unwrap();
        assert!(config.whatsapp.motor);
        config.guardar(&ruta).unwrap();
        let texto = fs::read_to_string(&ruta).unwrap();
        assert!(
            !texto.contains("carpeta_conector")
                && !texto.contains("url_conector")
                && !texto.contains("escribir"),
            "{texto}"
        );
        assert_eq!(Config::cargar(&ruta).unwrap(), config);
    }

    #[test]
    fn faltan_secciones_opcionales_y_usa_las_de_fabrica() {
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("config.toml");
        fs::write(
            &ruta,
            "[organizacion]\nid = \"6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5\"\nnombre = \"Prueba\"\n",
        )
        .unwrap();
        let config = Config::cargar(&ruta).unwrap();
        assert_eq!(config.respaldo, Respaldo::default());
        assert_eq!(config.registro, Registro::default());
        assert_eq!(config.correo, Correo::default());
        assert_eq!(config.whatsapp, Whatsapp::default());
        assert!(!config.envio.prendido, "el envío viene apagado");
        assert!(
            !config.visor.pdf_con_windows,
            "los PDF se ven dentro de BuildDesk si no se dice otra cosa"
        );
        assert!(!Config::de_fabrica().visor.pdf_con_windows);
        // Versión 3.7: los archivos se bajan solos y avisan los chats de trabajo y todo correo de una persona, si no
        // se dice otra cosa (n.º 467).
        assert!(config.whatsapp.bajar_archivos);
        assert_eq!(
            (
                config.avisos.whatsapp.as_str(),
                config.avisos.correo.as_str()
            ),
            ("trabajo", "personas")
        );
        // Versión 3.4: ya no hay tope del día (n.º 397); un config.toml que todavía lo trae se lee sin error.
        fs::write(
            &ruta,
            "[organizacion]\nid = \"6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5\"\nnombre = \"P\"\n[claude]\nleer = true\ntope_dia = 0\n",
        )
        .unwrap();
        let c = Config::cargar(&ruta).unwrap();
        assert!(c.claude.leer);
        assert!(
            !c.a_texto().contains("tope_dia"),
            "al guardar ya no se escribe"
        );
    }

    #[test]
    fn rechaza_valores_malos() {
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("config.toml");
        let id = "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5";
        for malo in [
            "[organizacion]\nid = \"no-es-uuid\"\nnombre = \"P\"\n".to_string(),
            format!("[organizacion]\nid = \"{id}\"\nnombre = \"P\"\n[respaldo]\nhora = 24\n"),
            format!("[organizacion]\nid = \"{id}\"\nnombre = \"P\"\n[respaldo]\nconservar = 0\n"),
            format!(
                "[organizacion]\nid = \"{id}\"\nnombre = \"P\"\n[registro]\nnivel = \"mucho\"\n"
            ),
            "esto no es toml".to_string(),
        ] {
            fs::write(&ruta, &malo).unwrap();
            assert!(
                matches!(Config::cargar(&ruta), Err(Error::Config(_))),
                "{malo}"
            );
        }
        // N.º 479: un nivel de avisos raro no deja de abrir: vale el de fábrica.
        fs::write(
            &ruta,
            format!(
                "[organizacion]\nid = \"{id}\"\nnombre = \"P\"\n[avisos]\nwhatsapp = \"a veces\"\ncorreo = \"x\"\n"
            ),
        )
        .unwrap();
        let c = Config::cargar(&ruta).unwrap();
        assert_eq!(
            (c.avisos.whatsapp.as_str(), c.avisos.correo.as_str()),
            ("trabajo", "personas")
        );
    }

    /// 0.4.2 actualizar: de fábrica «solo»; se guarda solo `[actualizar]` sin tocar lo demás, un config.toml viejo
    /// (sin la parte) vale «solo», uno raro escrito a mano también, y uno desconocido no se guarda.
    #[test]
    fn el_modo_de_actualizar_viene_solo_y_se_guarda_sin_tocar_lo_demas() {
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("config.toml");
        let mut c = Config::de_fabrica();
        assert_eq!(c.actualizar.modo, "solo");
        c.envio.prendido = true;
        c.guardar(&ruta).unwrap();
        Config::guardar_actualizar(&ruta, "avisar").unwrap();
        let leida = Config::cargar(&ruta).unwrap();
        assert_eq!(leida.actualizar.modo, "avisar");
        assert!(leida.envio.prendido, "lo demás se queda");
        assert_eq!(c.actualizar.modo, "solo", "la de memoria no cambia");
        assert_eq!(leida.actualizar_actual().modo, "avisar");
        assert!(Config::guardar_actualizar(&ruta, "nunca").is_err());
        let id = &c.organizacion.id;
        fs::write(
            &ruta,
            format!("[organizacion]\nid = \"{id}\"\nnombre = \"P\"\n"),
        )
        .unwrap();
        assert_eq!(Config::cargar(&ruta).unwrap().actualizar.modo, "solo");
        fs::write(
            &ruta,
            format!("[organizacion]\nid = \"{id}\"\nnombre = \"P\"\n[actualizar]\nmodo = \"x\"\n"),
        )
        .unwrap();
        assert_eq!(Config::cargar(&ruta).unwrap().actualizar.modo, "solo");
    }

    /// 0.4.3: el interruptor «Avisos de Windows» viene prendido, se guarda y se lee igual, y «Silenciar por…» se
    /// vuelve a prender solo a su hora.
    #[test]
    fn el_interruptor_de_los_avisos() {
        let hora = |t: &str| chrono::NaiveDateTime::parse_from_str(t, HORA_SILENCIO).unwrap();
        let ahora = hora("2026-12-18T15:00:00");
        let mut c = Config::de_fabrica();
        assert!(c.avisos.prendidos && !c.avisos.apagados_a(ahora));
        c.avisos.prendidos = false;
        assert!(c.avisos.apagados_a(ahora), "hasta que los vuelva a prender");
        c.avisos.silencio_hasta = "2026-12-18T16:00:00".into();
        assert!(c.avisos.apagados_a(ahora));
        assert!(
            !c.avisos.apagados_a(hora("2026-12-18T16:00:00")),
            "a su hora se prenden"
        );
        c.avisos.silencio_hasta = "mañana".into();
        assert!(
            c.avisos.apagados_a(hora("2030-01-01T00:00:00")),
            "lo raro: apagados"
        );
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("config.toml");
        c.avisos.silencio_hasta = "2026-12-18T16:00:00".into();
        c.guardar(&ruta).unwrap();
        let leida = Config::cargar(&ruta).unwrap();
        assert!(!leida.avisos.prendidos);
        assert_eq!(leida.avisos.hasta(), Some(hora("2026-12-18T16:00:00")));
        // Un config.toml de antes (sin el interruptor) los tiene prendidos.
        let id = &c.organizacion.id;
        fs::write(
            &ruta,
            format!(
                "[organizacion]\nid = \"{id}\"\nnombre = \"P\"\n[avisos]\nwhatsapp = \"todos\"\n"
            ),
        )
        .unwrap();
        let vieja = Config::cargar(&ruta).unwrap();
        assert!(vieja.avisos.prendidos && vieja.avisos.silencio_hasta.is_empty());
    }

    /// 0.4.4 voz: la voz de Claude viene en la primera (Mujer 1) y a velocidad normal, se guarda en `[claude.voz]`, un
    /// config.toml sin esa parte se lee con lo de fábrica y lo que esté fuera de rango se lleva al borde al usarlo.
    #[test]
    fn la_voz_de_claude() {
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("config.toml");
        let mut c = Config::cargar_o_crear(&ruta).unwrap();
        assert_eq!(c.claude.voz, VozClaude::default());
        assert_eq!(c.claude.voz.al_usar(), (0, 1.0));
        assert!(fs::read_to_string(&ruta).unwrap().contains("[claude.voz]"));
        c.claude.voz = VozClaude {
            voz: 7,
            velocidad: 0.9,
        };
        c.guardar(&ruta).unwrap();
        let leida = Config::cargar(&ruta).unwrap();
        assert_eq!(leida.claude.voz.voz, 7);
        assert!((leida.claude.voz.velocidad - 0.9).abs() < 0.001);
        let vieja = tmp.path().join("vieja.toml");
        fs::write(
            &vieja,
            "[organizacion]\nid = \"6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5\"\nnombre = \"P\"\n[claude.voz]\nvelocidad = 1\n",
        )
        .unwrap();
        assert_eq!(
            Config::cargar(&vieja).unwrap().claude.voz,
            VozClaude::default()
        );
        let fuera = VozClaude {
            voz: 42,
            velocidad: 9.0,
        };
        assert_eq!(fuera.al_usar(), (9, VozClaude::VELOCIDAD_MAXIMA));
        let nada = VozClaude {
            voz: 0,
            velocidad: f32::NAN,
        };
        assert_eq!(nada.al_usar(), (0, 1.0));
    }
}
