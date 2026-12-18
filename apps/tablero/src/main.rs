//! `builddesk-consola.exe`: un solo ejecutable.
//!
//! - `builddesk-consola servicio`: prepara la carpeta y la base, lee las cuentas de correo cada pocos minutos y
//!   hace el respaldo diario. Es el único proceso que escribe en la base (la app corre el mismo servicio mientras
//!   está abierta).
//! - `builddesk-consola estado`: cómo está la carpeta de datos, sin escribir nada.
//! - `builddesk-consola contrato …`, `… correo …`, `… regla …`, `… preguntas`, `… whatsapp …`, `… exportar …`,
//!   `… mcp` (el conector de Claude): ver `--help`.

mod comandos;

use tablero::{servicio, sesion};

use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "builddesk-consola",
    version,
    about = "BuildDesk: correo y WhatsApp guardados en una carpeta del PC"
)]
struct Cli {
    #[command(subcommand)]
    comando: Comando,
}

#[derive(Subcommand)]
enum Comando {
    /// Corre el servicio: lee el correo, hace el respaldo diario. Ctrl+C para cerrar.
    Servicio,
    /// Muestra cómo está la carpeta de datos (no cambia nada).
    Estado,
    /// Contratos: agregar y ver.
    #[command(subcommand)]
    Contrato(Contrato),
    /// Cuentas de correo y correos guardados.
    #[command(subcommand)]
    Correo(Correo),
    /// Reglas de contrato y prioridad (lo que se corrige se vuelve regla).
    #[command(subcommand)]
    Regla(Regla),
    /// Lo que la app no pudo decidir sola (de qué contrato es un correo).
    Preguntas,
    /// WhatsApp: qué chats son de trabajo y sus mensajes (llegan por el motor propio).
    #[command(subcommand)]
    Whatsapp(Whatsapp),
    /// El conector MCP para Claude (Claude Desktop o Claude Code lo arrancan solos; no es para usarlo a mano).
    Mcp,
    /// Saca el correo o WhatsApp (solo lo de trabajo) a una carpeta en datos\exportes, en tablas CSV con sus archivos.
    Exportar {
        #[arg(value_enum)]
        que: tablero::exportar::Que,
    },
}

#[derive(Subcommand)]
enum Whatsapp {
    /// Lista los chats: de trabajo, personales y sin decidir.
    Chats {
        /// sin_decidir, trabajo o personal. Sin esto, todos.
        #[arg(long)]
        marca: Option<String>,
        #[arg(long, default_value_t = 40)]
        limite: usize,
    },
    /// Marca un chat de trabajo (con su contrato, si es de uno solo) o personal.
    Marcar {
        /// Un pedazo del nombre del chat, o su identificador.
        #[arg(long)]
        chat: String,
        #[arg(
            long,
            conflicts_with = "personal",
            required_unless_present = "personal"
        )]
        trabajo: bool,
        /// Personal: le pone la etiqueta Personal (sus mensajes se guardan; sus archivos, si se piden).
        #[arg(long)]
        personal: bool,
        #[arg(long, requires = "trabajo")]
        contrato: Option<String>,
    },
    /// Guarda ahora lo que el motor dejó en su buzón (con el servicio cerrado).
    Revisar,
    /// Borra TODOS los números y todo lo de WhatsApp (chats, mensajes, archivos, sesiones), con un respaldo de la base
    /// antes. Con la app cerrada. Pide escribir BORRAR para confirmar.
    BorrarTodo {
        /// No pregunta (ya se confirmó de otra forma).
        #[arg(long)]
        si: bool,
    },
    /// Muestra los últimos mensajes guardados de un chat.
    Mensajes {
        #[arg(long)]
        chat: String,
        #[arg(long, default_value_t = 30)]
        limite: i64,
    },
}

#[derive(Subcommand)]
enum Contrato {
    /// Agrega un contrato.
    Agregar {
        /// Código corto, por ejemplo C001 (es el que se busca en el asunto de los correos).
        #[arg(long)]
        codigo: String,
        #[arg(long)]
        nombre: String,
        /// obra o interventoria.
        #[arg(long)]
        lado: String,
    },
    /// Lista los contratos.
    Lista,
}

#[derive(Subcommand)]
enum Correo {
    /// Agrega una cuenta: pide lo que falte (la contraseña nunca se escribe en la línea de comando).
    Agregar(AgregarCuenta),
    /// Lista las cuentas con su estado y su último error.
    Cuentas,
    /// Lee ahora todas las cuentas una vez (con el servicio cerrado).
    Revisar,
    /// Lista los correos guardados, del más reciente al más viejo.
    Lista {
        #[arg(long)]
        contrato: Option<String>,
        #[arg(long)]
        cuenta: Option<String>,
        /// P1, P2, P3 o P4.
        #[arg(long)]
        prioridad: Option<String>,
        #[arg(long, default_value_t = 30)]
        limite: i64,
    },
}

#[derive(Args)]
pub struct AgregarCuenta {
    #[arg(long)]
    pub direccion: Option<String>,
    /// microsoft, gmail o imap (hosting).
    #[arg(long)]
    pub tipo: Option<String>,
    /// Servidor IMAP (solo hosting).
    #[arg(long)]
    pub servidor: Option<String>,
    #[arg(long)]
    pub puerto: Option<u16>,
    /// Usuario de inicio de sesión si no es la dirección.
    #[arg(long)]
    pub usuario: Option<String>,
    /// Código del contrato de la cuenta (vacío si atiende varios).
    #[arg(long)]
    pub contrato: Option<String>,
}

#[derive(Subcommand)]
enum Regla {
    /// Agrega una regla: a qué contrato o prioridad lleva un remitente, un dominio, una palabra o un código.
    Agregar {
        /// remitente, dominio, palabra o codigo_asunto.
        #[arg(long)]
        tipo: String,
        #[arg(long)]
        valor: String,
        #[arg(long)]
        contrato: Option<String>,
        /// P1, P2, P3 o P4.
        #[arg(long)]
        prioridad: Option<String>,
    },
    /// Lista las reglas activas.
    Lista,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    // `estado` no escribe nada (ni la carpeta temporal).
    if !matches!(cli.comando, Comando::Estado)
        && let Ok(c) = nucleo::carpeta::Carpeta::ubicar()
    {
        // SAFETY: todavía no hay otros hilos (tokio arranca justo después).
        let _ = unsafe { c.usar_temporal_propia() };
    }
    let tiempo = tokio::runtime::Runtime::new().expect("arranca tokio");
    let resultado = tiempo.block_on(async {
        match cli.comando {
            Comando::Servicio => {
                let s = sesion::escritor("servicio").await?;
                println!("Ctrl+C para cerrar.");
                servicio::correr(s, servicio::esperar_cierre(), Default::default()).await
            }
            Comando::Estado => comandos::estado().await,
            Comando::Mcp => {
                let ctx = sesion::para_claude().await?;
                let entrada = tokio::io::BufReader::new(tokio::io::stdin());
                tablero::claude::servir(&ctx, entrada, tokio::io::stdout()).await
            }
            Comando::Contrato(Contrato::Agregar {
                codigo,
                nombre,
                lado,
            }) => comandos::contrato_agregar(&codigo, &nombre, &lado).await,
            Comando::Contrato(Contrato::Lista) => comandos::contrato_lista().await,
            Comando::Correo(Correo::Agregar(a)) => comandos::correo_agregar(a).await,
            Comando::Correo(Correo::Cuentas) => comandos::correo_cuentas().await,
            Comando::Correo(Correo::Revisar) => comandos::correo_revisar().await,
            Comando::Correo(Correo::Lista {
                contrato,
                cuenta,
                prioridad,
                limite,
            }) => comandos::correo_lista(contrato, cuenta, prioridad, limite).await,
            Comando::Regla(Regla::Agregar {
                tipo,
                valor,
                contrato,
                prioridad,
            }) => {
                comandos::regla_agregar(&tipo, &valor, contrato.as_deref(), prioridad.as_deref())
                    .await
            }
            Comando::Regla(Regla::Lista) => comandos::regla_lista().await,
            Comando::Preguntas => comandos::preguntas().await,
            Comando::Exportar { que } => comandos::exportar(que).await,
            Comando::Whatsapp(Whatsapp::Chats { marca, limite }) => {
                comandos::whatsapp::chats(marca.as_deref(), limite).await
            }
            Comando::Whatsapp(Whatsapp::Marcar {
                chat,
                trabajo,
                contrato,
                ..
            }) => comandos::whatsapp::marcar(&chat, trabajo, contrato.as_deref()).await,
            Comando::Whatsapp(Whatsapp::Revisar) => comandos::whatsapp::revisar().await,
            Comando::Whatsapp(Whatsapp::BorrarTodo { si }) => {
                comandos::whatsapp::borrar_todo(si).await
            }
            Comando::Whatsapp(Whatsapp::Mensajes { chat, limite }) => {
                comandos::whatsapp::mensajes(&chat, limite).await
            }
        }
    });
    match resultado {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e:#}");
            ExitCode::FAILURE
        }
    }
}
