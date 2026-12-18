//! Comandos de consola. Los que escriben se niegan si el servicio está corriendo (un solo escritor).

pub mod whatsapp;

use std::io::{BufRead, IsTerminal, Write};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, FixedOffset, Local};
use correo::alta;
use correo::consultas::{self, Filtro};
use correo::cuentas;
use correo::microsoft::GraphConfig;
use correo::sincronizar::{Entorno, abrir, revisar};
use nucleo::contratos;
use nucleo::dias_habiles::Calendario;

use crate::AgregarCuenta;
use tablero::sesion::{escritor, lector};

pub async fn estado() -> Result<()> {
    let carpeta = nucleo::carpeta::Carpeta::ubicar()?;
    println!("Carpeta de datos: {}", carpeta.raiz().display());
    if !carpeta.base().is_file() {
        println!(
            "Todavía no hay base de datos: corra «builddesk-consola servicio» una vez para crearla."
        );
        return Ok(());
    }
    let corriendo = carpeta.servicio_corriendo();
    let l = lector().await?;
    println!(
        "Servicio: {}",
        if corriendo { "corriendo" } else { "detenido" }
    );
    let migraciones = nucleo::base::migraciones_aplicadas(&l.pool).await?;
    println!("Base: tablero.db, {migraciones} migraciones aplicadas");
    let cal = Calendario::desde_base(&l.pool, l.org()).await?;
    let anios: Vec<String> = cal.anios().iter().map(i32::to_string).collect();
    println!(
        "Festivos cargados: {}",
        if anios.is_empty() {
            "ninguno".into()
        } else {
            anios.join(", ")
        }
    );
    println!(
        "Último respaldo: {}",
        nucleo::respaldo::ultimo(&carpeta).map_or("ninguno".into(), |d| d.to_string())
    );
    let cuentas = cuentas::lista(&l.pool, l.org()).await?;
    let con_error = cuentas.iter().filter(|c| c.estado == "error").count();
    println!(
        "Cuentas de correo: {} ({con_error} con error)",
        cuentas.len()
    );
    if !l.config.whatsapp.prendido() {
        println!("WhatsApp: apagado (falta whatsapp.motor = true en config.toml)");
    } else {
        let chats = ::whatsapp::chats::lista(&l.pool, l.org(), None, None).await?;
        let cuantos = |m: &str| chats.iter().filter(|c| c.marca == m).count();
        println!(
            "WhatsApp: {} chats de trabajo, {} personales, {} sin decidir",
            cuantos("trabajo"),
            cuantos("personal"),
            cuantos("sin_decidir")
        );
    }
    l.pool.close().await;
    Ok(())
}

// ---------------------------------------------------------------- contratos

pub async fn contrato_agregar(codigo: &str, nombre: &str, lado: &str) -> Result<()> {
    let s = escritor("comando").await?;
    let c = contratos::agregar(
        &s.pool,
        s.org(),
        codigo,
        nombre,
        &lado.to_lowercase().replace('í', "i"),
    )
    .await?;
    println!("Contrato {} agregado: {} ({})", c.codigo, c.nombre, c.lado);
    Ok(())
}

pub async fn contrato_lista() -> Result<()> {
    let l = lector().await?;
    let lista = contratos::lista(&l.pool, l.org()).await?;
    if lista.is_empty() {
        println!(
            "No hay contratos. Agregue uno con: builddesk-consola contrato agregar --codigo C001 --nombre \"…\" --lado obra"
        );
    }
    for c in lista {
        println!("{:<10} {:<14} {}", c.codigo, c.lado, c.nombre);
    }
    Ok(())
}

// ---------------------------------------------------------------- correo

fn preguntar(texto: &str) -> Result<String> {
    print!("{texto}");
    std::io::stdout().flush()?;
    let mut linea = String::new();
    std::io::stdin().lock().read_line(&mut linea)?;
    Ok(linea.trim().to_string())
}

/// La contraseña sin mostrarla en pantalla (o de la entrada estándar si no hay consola).
fn preguntar_clave(texto: &str) -> Result<String> {
    let clave = if std::io::stdin().is_terminal() {
        rpassword::prompt_password(texto)?
    } else {
        preguntar(texto)?
    };
    if clave.trim().is_empty() {
        bail!("no se escribió la contraseña");
    }
    Ok(clave.trim().to_string())
}

pub async fn correo_agregar(a: AgregarCuenta) -> Result<()> {
    let s = escritor("comando").await?;
    let d = alta::Destino {
        pool: &s.pool,
        carpeta: &s.carpeta,
        org: s.org(),
    };
    let direccion = match a.direccion {
        Some(d) => d,
        None => preguntar("Dirección de correo: ")?,
    };
    let direccion = alta::direccion_nueva(&d, &direccion).await?;
    let tipo = match a.tipo {
        Some(t) => t.to_lowercase(),
        None if direccion.ends_with("@gmail.com") || direccion.ends_with("@googlemail.com") => {
            "gmail".into()
        }
        None => match preguntar(
            "Tipo de cuenta: 1) Microsoft 365  2) Gmail  3) Otro (hosting con IMAP): ",
        )?
        .as_str()
        {
            "1" => "microsoft".into(),
            "2" => "gmail".into(),
            "3" => "imap".into(),
            otro => bail!("opción «{otro}» no válida"),
        },
    };
    let contrato_id = match a.contrato.filter(|c| !c.trim().is_empty()) {
        Some(c) => Some(
            contratos::por_codigo(&s.pool, s.org(), &c)
                .await?
                .with_context(|| format!("no existe el contrato {c}: agréguelo primero con «builddesk-consola contrato agregar»"))?
                .id,
        ),
        None => None,
    };

    if tipo == "microsoft" {
        let cfg = GraphConfig::de(&s.config.correo.microsoft)?;
        alta::microsoft(&d, &cfg, &direccion, contrato_id.as_deref(), |codigo| {
            println!(
                "Abra {} en el navegador, escriba el código {} e inicie sesión con {direccion}.",
                codigo.verification_uri, codigo.user_code
            );
            println!("Esperando…");
        })
        .await?;
        println!("Inicio de sesión correcto.");
    } else {
        let servidor = match (tipo.as_str(), a.servidor) {
            ("imap", None) => Some(preguntar(
                "Servidor IMAP (por ejemplo mail.suempresa.com): ",
            )?),
            (_, sv) => sv,
        };
        let clave = preguntar_clave(if tipo == "gmail" {
            "Contraseña de aplicación de Gmail (16 letras; no la contraseña normal): "
        } else {
            "Contraseña del correo: "
        })?;
        println!("Probando la conexión…");
        alta::imap(
            &d,
            &alta::Imap {
                direccion: &direccion,
                tipo: &tipo,
                servidor: servidor.as_deref(),
                puerto: a.puerto,
                usuario: a.usuario.as_deref(),
                clave: &clave,
                contrato_id: contrato_id.as_deref(),
            },
        )
        .await
        .context("la cuenta no se agregó")?;
        println!("Conexión correcta.");
    }
    println!(
        "Cuenta {direccion} agregada. La primera lectura baja {} cuando corra el servicio \
         (o ahora con «builddesk-consola correo revisar»).",
        match s.config.correo.meses_primera_descarga {
            0 => "todo el historial".to_string(),
            m => format!("los últimos {m} meses"),
        }
    );
    Ok(())
}

pub fn fecha_local(iso: Option<&str>) -> String {
    iso.and_then(|f| DateTime::<FixedOffset>::parse_from_rfc3339(f).ok())
        .map(|f| f.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "—".into())
}

pub async fn correo_cuentas() -> Result<()> {
    let l = lector().await?;
    let lista = cuentas::lista(&l.pool, l.org()).await?;
    if lista.is_empty() {
        println!("No hay cuentas. Agregue una con: builddesk-consola correo agregar");
    }
    let contratos = contratos::lista(&l.pool, l.org()).await?;
    for c in lista {
        let contrato = c
            .contrato_id
            .as_deref()
            .and_then(|id| contratos.iter().find(|x| x.id == id))
            .map_or("varios", |x| x.codigo.as_str());
        let total = consultas::correos_por_cuenta(&l.pool, &c.id).await?;
        println!(
            "{}  [{}]  contrato {contrato}  {}  {total} correos  última lectura {}",
            c.direccion,
            c.proveedor,
            c.estado,
            fecha_local(c.ultima_sincronizacion.as_deref())
        );
        if let Some(e) = c.ultimo_error {
            println!("    último error ({} seguidos): {e}", c.errores_seguidos);
        }
    }
    Ok(())
}

pub async fn correo_revisar() -> Result<()> {
    let s = escritor("comando").await?;
    let e = Entorno::cargar(&s.pool, &s.carpeta, s.org(), &s.config.correo).await?;
    let lista = cuentas::lista(&s.pool, s.org()).await?;
    if lista.is_empty() {
        println!("No hay cuentas. Agregue una con: builddesk-consola correo agregar");
    }
    let hoy = Local::now().date_naive();
    let mut fallas = 0;
    for cuenta in lista.iter().filter(|c| c.estado != "pausada") {
        println!("Leyendo {}…", cuenta.direccion);
        match revisar(&e, cuenta, abrir(cuenta, &s.carpeta, &s.config.correo), hoy).await {
            Ok(r) => println!(
                "  {} nuevos, {} ya estaban en otra cuenta propia, {} ya guardados",
                r.nuevos, r.copias, r.ya_estaban
            ),
            Err(err) => {
                fallas += 1;
                println!("  falló: {err}");
            }
        }
    }
    if fallas > 0 {
        bail!("{fallas} cuenta(s) con error (las demás se leyeron bien)");
    }
    Ok(())
}

pub async fn correo_lista(
    contrato: Option<String>,
    cuenta: Option<String>,
    prioridad: Option<String>,
    limite: i64,
) -> Result<()> {
    let l = lector().await?;
    let filas = consultas::correos(
        &l.pool,
        l.org(),
        &Filtro {
            contrato,
            cuenta,
            prioridad,
            origen: None,
            etiqueta: None,
            a_cargo: None,
            hechos: Default::default(),
            para_hoy: None,
            prioridades: None,
            vista: None,
            limite,
        },
    )
    .await?;
    if filas.is_empty() {
        println!("No hay correos con ese filtro.");
    }
    for f in filas {
        let asunto: String = f
            .asunto
            .as_deref()
            .unwrap_or("(sin asunto)")
            .chars()
            .take(70)
            .collect();
        let prioridad = match (&f.prioridad, &f.prioridad_razon) {
            (Some(p), Some(r)) => format!("{p} ({r})"),
            _ => "enviado".to_string(),
        };
        println!(
            "{}  {}  {}  {}",
            fecha_local(f.fecha.as_deref()),
            f.contrato.as_deref().unwrap_or("¿contrato?"),
            prioridad,
            f.remitente.as_deref().unwrap_or("")
        );
        println!("    {asunto}");
        let mut detalles = vec![format!("cuenta {}", f.cuenta)];
        if let Some(v) = &f.vence {
            detalles.push(format!("vence {v} (por revisar)"));
        }
        if f.adjuntos > 0 {
            detalles.push(format!("{} adjunto(s)", f.adjuntos));
        }
        if let Some(r) = &f.contrato_razon {
            detalles.push(format!("contrato por {r}"));
        }
        println!("    {}", detalles.join(" · "));
        println!(
            "    {}",
            f.enlace_web
                .as_deref()
                .unwrap_or(&l.carpeta.raiz().join(&f.ruta_eml).display().to_string())
        );
    }
    Ok(())
}

// ---------------------------------------------------------------- reglas y preguntas

pub async fn regla_agregar(
    tipo: &str,
    valor: &str,
    contrato: Option<&str>,
    prioridad: Option<&str>,
) -> Result<()> {
    let s = escritor("comando").await?;
    let contrato_id = match contrato {
        Some(c) => Some(
            contratos::por_codigo(&s.pool, s.org(), c)
                .await?
                .with_context(|| format!("no existe el contrato {c}"))?
                .id,
        ),
        None => None,
    };
    let prioridad = prioridad.map(str::to_uppercase);
    cuentas::agregar_regla(
        &s.pool,
        s.org(),
        tipo,
        valor,
        contrato_id.as_deref(),
        prioridad.as_deref(),
    )
    .await?;
    println!("Regla agregada. Aplica a los correos que lleguen desde ahora.");
    Ok(())
}

pub async fn regla_lista() -> Result<()> {
    let l = lector().await?;
    let reglas = cuentas::reglas_activas(&l.pool, l.org()).await?;
    let contratos = contratos::lista(&l.pool, l.org()).await?;
    if reglas.is_empty() {
        println!("No hay reglas.");
    }
    for r in reglas {
        let contrato = r
            .contrato_id
            .as_deref()
            .and_then(|id| contratos.iter().find(|c| c.id == id))
            .map(|c| format!("contrato {}", c.codigo));
        let lleva: Vec<String> = contrato
            .into_iter()
            .chain(r.prioridad.map(|p| format!("prioridad {p}")))
            .collect();
        println!("{:<14} {:<40} → {}", r.tipo, r.valor, lleva.join(", "));
    }
    Ok(())
}

pub async fn preguntas() -> Result<()> {
    let l = lector().await?;
    let lista = consultas::preguntas_abiertas(&l.pool, l.org()).await?;
    if lista.is_empty() {
        println!("No hay preguntas pendientes.");
    }
    for p in lista {
        println!("{}  {}", fecha_local(Some(&p.creada)), p.texto);
        if let Some(o) = p.opciones.filter(|o| o != "[]") {
            println!("    opciones: {o}");
        }
    }
    Ok(())
}

pub async fn exportar(que: tablero::exportar::Que) -> Result<()> {
    let l = lector().await?;
    let hecho = tablero::exportar::exportar(&l.pool, &l.carpeta, l.org(), que).await?;
    println!("Listo: {}", l.carpeta.raiz().join(&hecho.carpeta).display());
    for (tabla, filas) in &hecho.tablas {
        println!("  {tabla}.csv: {filas} filas");
    }
    println!("  archivos: {}", hecho.archivos);
    if hecho.faltan > 0 {
        println!("  faltan {} archivos que la base nombra", hecho.faltan);
    }
    Ok(())
}
