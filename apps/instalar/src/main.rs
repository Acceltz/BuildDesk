//! 0.4.3 instalador: `BuildDesk-instalar.exe`, para que otras personas instalen BuildDesk sin saber de programas.
//!
//! - Es un programa pequeño con el zip de la versión pegado al final (lo arma `tools/publicar.py`): el mismo zip que
//!   usa la actualización sola.
//! - **Instalar:** un cuadro «Instalar BuildDesk» con el botón «Instalar»; pone `BuildDesk.exe` y
//!   `builddesk-consola.exe` en `%LOCALAPPDATA%\Programs\BuildDesk` (de este usuario de Windows, sin pedir
//!   administrador), los accesos en el menú Inicio y el escritorio, y la entrada en «Aplicaciones instaladas» para
//!   desinstalar. Si falta WebView2 (viene con Windows 10 y 11 al día), lo baja de Microsoft. Al final, «Abrir
//!   BuildDesk». Los datos no van junto al programa sino en `C:\Users\<usuario>\BuildDesk\datos` (la regla de
//!   `nucleo::carpeta::ruta_de_datos`), que BuildDesk crea al abrir.
//! - **Desinstalar** (`desinstalar.exe`, el mismo programa sin el zip): quita el programa, los accesos y la entrada,
//!   y **nunca los datos**: dice dónde quedan.
//! - Para quien sabe: `/S` (sin cuadros) y `/D=<carpeta>` (otra carpeta), como los instaladores de siempre.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod archivos;
#[cfg(windows)]
mod sistema;

#[cfg(not(windows))]
fn main() {
    eprintln!("BuildDesk-instalar.exe es solo para Windows.");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let silencio = args.iter().any(|a| a.eq_ignore_ascii_case("/S"));
    let carpeta = args
        .iter()
        .find_map(|a| a.strip_prefix("/D="))
        .map(std::path::PathBuf::from);
    let exe = std::env::current_exe().unwrap_or_default();
    let desinstalar = args.iter().any(|a| a.eq_ignore_ascii_case("/desinstalar"))
        || exe
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(archivos::DESINSTALAR));
    let cuadros = Cuadros { silencio };
    let carpeta = carpeta.or_else(|| {
        // El desinstalador quita la carpeta en la que está.
        desinstalar
            .then(|| exe.parent().map(std::path::Path::to_path_buf))
            .flatten()
    });
    let r = match sistema::lugares(carpeta) {
        Ok(l) if desinstalar => quitar(&l, &cuadros),
        Ok(l) => instalar(&exe, &l, &cuadros),
        Err(e) => Err(e),
    };
    if let Err(e) = r {
        cuadros.avisar("No se pudo terminar", &e);
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// Los cuadros de Windows, o nada con `/S`.
#[cfg(windows)]
struct Cuadros {
    silencio: bool,
}

#[cfg(windows)]
impl Cuadros {
    fn preguntar(&self, instruccion: &str, texto: &str, si: &str, no: &str) -> bool {
        self.silencio || sistema::preguntar(instruccion, texto, si, no)
    }
    fn avisar(&self, instruccion: &str, texto: &str) {
        if !self.silencio {
            sistema::preguntar(instruccion, texto, "Cerrar", "");
        }
    }
}

/// Dónde quedan los datos de quien instala en `programa` (la misma regla de BuildDesk).
#[cfg(windows)]
fn datos_de(programa: &std::path::Path) -> std::path::PathBuf {
    nucleo::carpeta::ruta_de_datos(None, Some(programa.to_path_buf()), nucleo::carpeta::casa())
        .unwrap_or_else(|_| programa.join(nucleo::carpeta::NOMBRE))
}

/// Espera a que BuildDesk esté cerrado (o el usuario cancela).
#[cfg(windows)]
fn esperar_cerrado(l: &sistema::Lugares, c: &Cuadros, para: &str) -> Result<(), String> {
    while archivos::abierto(&l.programa.join(archivos::PROGRAMAS[0])) {
        if c.silencio
            || !c.preguntar(
                "BuildDesk está abierto",
                &format!("Ciérrelo (la X de su ventana) y toque «Reintentar» para {para}."),
                "Reintentar",
                "Cancelar",
            )
        {
            return Err("BuildDesk está abierto: ciérrelo y vuelva a intentarlo.".into());
        }
    }
    Ok(())
}

#[cfg(windows)]
fn abrir(l: &sistema::Lugares) {
    let mut orden = std::process::Command::new(l.programa.join(archivos::PROGRAMAS[0]));
    orden.current_dir(&l.programa);
    {
        use std::os::windows::process::CommandExt;
        orden.creation_flags(0x0800_0000); // CREATE_NO_WINDOW (BuildDesk es una ventana; esto solo evita una consola)
    }
    let _ = orden.spawn();
}

#[cfg(windows)]
fn instalar(exe: &std::path::Path, l: &sistema::Lugares, c: &Cuadros) -> Result<(), String> {
    let version = env!("CARGO_PKG_VERSION");
    let mut paquete = archivos::paquete(exe)?;
    let ya = archivos::version_instalada(&l.programa);
    if archivos::instalada_mas_nueva(ya.as_deref(), version) {
        if c.preguntar(
            "Ya tiene BuildDesk, más nuevo que este",
            "BuildDesk ya está instalado en este PC y se actualiza solo. No hace falta instalar nada.",
            "Abrir BuildDesk",
            "Cerrar",
        ) && !c.silencio
        {
            abrir(l);
        }
        return Ok(());
    }
    let datos = datos_de(&l.programa);
    if !c.preguntar(
        &format!("Instalar BuildDesk {version}"),
        &format!(
            "BuildDesk se instala solo para su usuario de Windows: no pide permisos de administrador ni hace \
             preguntas.\n\nSus correos, chats y claves se guardan en este PC, en:\n{}",
            datos.display()
        ),
        "Instalar",
        "Cancelar",
    ) {
        return Ok(());
    }
    esperar_cerrado(l, c, "instalar la versión nueva")?;
    if !sistema::webview2() {
        c.avisar(
            "Falta una pieza de Microsoft",
            "BuildDesk necesita WebView2, de Microsoft (viene con Windows al día). Toque «Cerrar» y espere: se baja \
             e instala sola, puede tardar unos minutos.",
        );
        sistema::poner_webview2(&l.programa)?;
    }
    archivos::poner(exe, &mut paquete, &l.programa)?;
    for carpeta in [&l.menu, &l.escritorio] {
        sistema::acceso(carpeta, &l.programa).map_err(|e| {
            format!("BuildDesk quedó instalado, pero no se pudo crear su acceso ({e}).")
        })?;
    }
    let pesa = std::fs::metadata(exe).map(|m| m.len()).unwrap_or(0);
    sistema::registrar(l, pesa)?;
    if c.preguntar(
        "Listo: BuildDesk quedó instalado",
        "Tiene un acceso «BuildDesk» en el escritorio y en el menú Inicio. La primera vez le ayuda a conectar su \
         WhatsApp y su correo.",
        "Abrir BuildDesk",
        "Cerrar",
    ) && !c.silencio
    {
        abrir(l);
    }
    Ok(())
}

#[cfg(windows)]
fn quitar(l: &sistema::Lugares, c: &Cuadros) -> Result<(), String> {
    let datos = datos_de(&l.programa);
    if !c.preguntar(
        "¿Quitar BuildDesk de este PC?",
        &format!(
            "Se quitan el programa y sus accesos.\n\nSus datos (correos, chats, claves y respaldos) NO se borran: \
             quedan en\n{}\n\nSi vuelve a instalar BuildDesk, los encuentra ahí. Si ya no los necesita, puede borrar \
             esa carpeta usted mismo.",
            datos.display()
        ),
        "Quitar BuildDesk",
        "Cancelar",
    ) {
        return Ok(());
    }
    esperar_cerrado(l, c, "quitarlo")?;
    sistema::quitar_acceso(&l.menu);
    sistema::quitar_acceso(&l.escritorio);
    sistema::quitar_registro(&l.clave);
    archivos::quitar(&l.programa, &datos.join("temporal"))?;
    c.avisar(
        "BuildDesk se quitó de este PC",
        &format!("Sus datos siguen en\n{}", datos.display()),
    );
    Ok(())
}
