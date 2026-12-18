//! Avisos de Windows (paso 4.3b, al principio solo de los chats vigilados; desde la 3.7, lo nuevo de otra persona
//! según `avisar.rs` y `datos::avisos`, n.º 452-456 y 467): un recuadro en la esquina con el chat, quién escribió y
//! el comienzo del mensaje; al tocarlo se abre ese chat. Solo mientras la app está abierta (08-decisiones, n.º 125).
//!
//! Windows muestra avisos de una app que se registra con un nombre (AUMID). La app se registra al abrir, en el
//! registro del usuario; si Windows no la reconoce, el aviso sale a nombre de Windows PowerShell (lo mismo que
//! hacen otras apps sin instalador). Si el usuario apagó los avisos de BuildDesk en Windows, no sale nada.
//!
//! Versión 3.2: la app se llama BuildDesk; el nombre de antes (`TableroDeObras.Tablero`) se borra del registro al
//! registrar el nuevo, para que en la configuración de Windows no quede una app «Tablero de obras» suelta.
//!
//! Versión 3.7: el aviso lleva la foto de perfil de quien escribe (recortada en círculo) y una etiqueta por chat o
//! correo: el aviso nuevo de un chat reemplaza al anterior («3 mensajes nuevos») en vez de apilarse. N.º 467: la
//! etiqueta va en un grupo (`tablero::avisos`: whatsapp, borrador o correo) para quitarlo al borrar lo que avisaba,
//! y cada aviso vence solo a las 24 horas.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{
    NotificationSetting, ToastNotification, ToastNotificationManager,
};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, REG_SZ, RegDeleteTreeW, RegSetKeyValueW,
};
use windows::core::{HSTRING, w};

const APP: &str = tablero::avisos::APP;
/// El nombre que mostraba antes de la versión 3.2.
const APP_VIEJA: &str = "TableroDeObras.Tablero";
const NOMBRE: &str = "BuildDesk";
const CLASES: &str = "Software\\Classes\\AppUserModelId\\";
const POWERSHELL: &str = tablero::avisos::POWERSHELL;

/// Los avisos en pantalla: se guardan para que al tocarlos todavía llegue el clic (los últimos 20).
static VIVOS: Mutex<VecDeque<ToastNotification>> = Mutex::new(VecDeque::new());

/// 0.4.3: el config.toml de donde se lee el interruptor «Avisos de Windows» antes de cada aviso.
static CONFIG: OnceLock<PathBuf> = OnceLock::new();

/// Registra el nombre de la app para sus avisos (una vez al abrir; si falla, se usa el de PowerShell). 0.4.3: y
/// dónde está config.toml, para el interruptor.
pub fn preparar(config: PathBuf) {
    let _ = CONFIG.set(config);
    let _ = registrar(HKEY_CURRENT_USER);
}

/// 0.4.3: ¿apagó el usuario los avisos de Windows (Sistema › Avisos, «Avisos de Windows» o «Silenciar por…»)? Se lee
/// config.toml cada vez (se cambia sin reabrir BuildDesk). Si no se puede leer, se avisa como siempre.
fn apagados() -> bool {
    CONFIG
        .get()
        .and_then(|r| nucleo::config::Config::cargar(r).ok())
        .is_some_and(|c| c.avisos.apagados_a(chrono::Local::now().naive_local()))
}

/// Deja en `raiz` (el registro del usuario; en las pruebas, uno de mentira en un archivo) el nombre de la app para
/// sus avisos y quita el de antes.
fn registrar(raiz: HKEY) -> windows::core::Result<()> {
    let nombre: Vec<u16> = format!("{NOMBRE}\0").encode_utf16().collect();
    let nueva = HSTRING::from(format!("{CLASES}{APP}"));
    let vieja = HSTRING::from(format!("{CLASES}{APP_VIEJA}"));
    // SAFETY: cadenas terminadas en cero que viven durante las llamadas; el tamaño va en bytes.
    unsafe {
        RegSetKeyValueW(
            raiz,
            &nueva,
            w!("DisplayName"),
            REG_SZ.0,
            Some(nombre.as_ptr().cast()),
            (nombre.len() * 2) as u32,
        )
        .ok()?;
        let borrada = RegDeleteTreeW(raiz, &vieja);
        if borrada != ERROR_FILE_NOT_FOUND {
            borrada.ok()?;
        }
    }
    Ok(())
}

fn xml(texto: &str) -> String {
    // Un carácter de control haría fallar el aviso entero.
    texto
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\t' | '\n'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Versión 3.7: la dirección `file:///` de una imagen del disco, para el aviso.
fn archivo_uri(ruta: &std::path::Path) -> String {
    let mut uri = String::from("file:///");
    for c in ruta.to_string_lossy().chars() {
        match c {
            '\\' => uri.push('/'),
            ' ' => uri.push_str("%20"),
            '%' => uri.push_str("%25"),
            '#' => uri.push_str("%23"),
            otro => uri.push(otro),
        }
    }
    uri
}

/// El XML del aviso: título, texto y, si hay, la foto de perfil en círculo en lugar del logo de la app.
fn xml_aviso(titulo: &str, texto: &str, foto: Option<&std::path::Path>) -> String {
    let imagen = foto.map_or(String::new(), |f| {
        format!(
            "<image placement=\"appLogoOverride\" hint-crop=\"circle\" src=\"{}\"/>",
            xml(&archivo_uri(f))
        )
    });
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text>{imagen}</binding></visual></toast>",
        xml(titulo),
        xml(texto)
    )
}

/// Versión 3.7: un aviso con la foto de quien escribe (`foto`, un archivo de `datos\whatsapp\fotos`) y su grupo y
/// etiqueta (`etiqueta`: `(grupo, id del chat o del correo)`): otro aviso con la misma etiqueta reemplaza a este, y
/// borrar ese chat o correo lo quita (n.º 467).
pub fn mostrar_con(
    titulo: &str,
    texto: &str,
    foto: Option<&std::path::Path>,
    etiqueta: Option<(&str, &str)>,
    al_tocar: impl Fn() + Send + Sync + 'static,
) -> windows::core::Result<()> {
    // 0.4.3: el interruptor «Avisos de Windows». Todo aviso de Windows de BuildDesk pasa por aquí
    // (`ningun_aviso_sale_por_fuera`): apagado, no sale ninguno (WhatsApp, correo, borradores de Claude, la prueba…).
    if apagados() {
        return Ok(());
    }
    // 0.4.2 clave (paso 4.8): mientras falta la clave, ningún aviso dice el chat, quién ni qué (todos pasan por aquí).
    let (titulo, texto, foto) = crate::clave::aviso(!crate::clave::abierta(), titulo, texto, foto);
    let contenido = XmlDocument::new()?;
    contenido.LoadXml(&HSTRING::from(xml_aviso(titulo, texto, foto)))?;
    let aviso = ToastNotification::CreateToastNotification(&contenido)?;
    if let Some((grupo, id)) = etiqueta {
        aviso.SetTag(&HSTRING::from(tablero::avisos::etiqueta(id)))?;
        aviso.SetGroup(&HSTRING::from(grupo))?;
    }
    aviso.SetExpirationTime(&windows::Foundation::IReference::from(vence(
        std::time::SystemTime::now(),
    )))?;
    aviso.Activated(&TypedEventHandler::new(move |_, _| {
        al_tocar();
        Ok(())
    }))?;
    let propio = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP))?;
    match propio.Setting() {
        Ok(NotificationSetting::Enabled) => propio.Show(&aviso)?,
        // Apagados por el usuario (o por la empresa) en Windows: se respeta.
        Ok(_) => return Ok(()),
        Err(_) => ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(POWERSHELL))?
            .Show(&aviso)?,
    }
    let mut vivos = VIVOS.lock().unwrap_or_else(|e| e.into_inner());
    vivos.push_back(aviso);
    if vivos.len() > 20 {
        vivos.pop_front();
    }
    Ok(())
}

/// N.º 467: cuándo vence un aviso mostrado `ahora` (Windows lo quita solo de la lista).
fn vence(ahora: std::time::SystemTime) -> windows::Foundation::DateTime {
    let segundos = ahora
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    windows::Foundation::DateTime::from_unix_secs(segundos + tablero::avisos::VIGENCIA_SEGUNDOS)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// 0.4.3: ningún aviso de Windows sale por fuera de `mostrar_con`, y `mostrar_con` mira el interruptor antes de
    /// armar nada. Si alguien muestra un aviso por otro camino (otra llamada a Windows o un complemento de Tauri),
    /// esta prueba falla.
    #[test]
    fn ningun_aviso_sale_por_fuera() {
        fn recorrer(dir: &std::path::Path, v: &mut Vec<(PathBuf, String)>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    if p.file_name().is_some_and(|n| n != "target") {
                        recorrer(&p, v);
                    }
                } else if p
                    .extension()
                    .is_some_and(|x| x == "rs" || x == "toml" || x == "js")
                {
                    v.push((p.clone(), std::fs::read_to_string(&p).unwrap_or_default()));
                }
            }
        }
        let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut archivos = Vec::new();
        for d in ["apps", "crates"] {
            recorrer(&raiz.join(d), &mut archivos);
        }
        assert!(archivos.len() > 50, "no encontró el código");
        let llamadas = [
            "CreateToastNotification",
            // Sin un «notifier» no se puede mostrar nada (quitar avisos con `History`, en tablero::avisos, sí vale).
            "CreateToastNotifier",
            "tauri-plugin-notification",
            "tauri_plugin_notification",
            "BurntToast",
        ];
        let propio = std::path::Path::new(file!())
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        for (ruta, texto) in &archivos {
            let es_este = ruta.ends_with(std::path::Path::new("src").join(&propio))
                && ruta.to_string_lossy().contains("escritorio");
            for l in llamadas {
                assert!(
                    es_este || !texto.contains(l),
                    "{} muestra avisos por fuera de avisos::mostrar_con ({l})",
                    ruta.display()
                );
            }
        }
        let este = include_str!("avisos.rs");
        let cuerpo = &este[este.find("pub fn mostrar_con(").unwrap()..];
        let interruptor = cuerpo.find("if apagados()").unwrap();
        assert!(interruptor < cuerpo.find("CreateToastNotification").unwrap());
        let fuera = &este[..este.find("pub fn mostrar_con(").unwrap()];
        assert!(!fuera.contains("CreateToastNotification") && !fuera.contains(".Show("));
    }

    #[test]
    fn los_avisos_vencen_en_un_dia() {
        let ahora = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000);
        assert_eq!(vence(ahora).unix_secs(), 1_800_000_000 + 24 * 60 * 60);
    }
    use windows::Win32::System::Registry::{
        KEY_ALL_ACCESS, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW, RegLoadAppKeyW,
    };

    /// El DisplayName de `app` en `raiz`, si está.
    fn nombre(raiz: HKEY, app: &str) -> Option<String> {
        let mut buf = [0u16; 128];
        let mut largo = (buf.len() * 2) as u32;
        // SAFETY: el búfer y su tamaño (en bytes) viven durante la llamada.
        let r = unsafe {
            RegGetValueW(
                raiz,
                &HSTRING::from(format!("{CLASES}{app}")),
                w!("DisplayName"),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut largo),
            )
        };
        r.is_ok()
            .then(|| String::from_utf16_lossy(&buf[..(largo as usize / 2).saturating_sub(1)]))
    }

    /// Versión 3.7: la foto va en círculo, con su ruta como dirección de archivo (espacios y tildes incluidos), y el
    /// texto de otros nunca rompe el XML.
    #[test]
    fn el_aviso_lleva_la_foto_en_circulo() {
        let x = xml_aviso(
            "Comité <obra>",
            "Ana: \"listo\" & ya",
            Some(std::path::Path::new(
                r"C:\Datos de prueba\whatsapp\fotos\n1\ana#1.jpg",
            )),
        );
        assert!(
            x.contains("placement=\"appLogoOverride\" hint-crop=\"circle\""),
            "{x}"
        );
        assert!(
            x.contains("src=\"file:///C:/Datos%20de%20prueba/whatsapp/fotos/n1/ana%231.jpg\""),
            "{x}"
        );
        assert!(x.contains("Comité &lt;obra&gt;") && x.contains("&quot;listo&quot; &amp; ya"));
        let doc = XmlDocument::new().unwrap();
        doc.LoadXml(&HSTRING::from(x)).unwrap();
        assert!(!xml_aviso("a", "b", None).contains("<image"));
    }

    /// Versión 3.2: los avisos salen a nombre de BuildDesk y el nombre de antes se borra. Se prueba en un registro de
    /// mentira (un archivo de la carpeta de la prueba, `RegLoadAppKeyW`): el del usuario no se toca.
    #[test]
    fn registra_builddesk_y_borra_el_nombre_de_antes() {
        let tmp = ::pruebas::carpeta();
        let archivo = HSTRING::from(tmp.path().join("registro.dat").as_os_str());
        let mut raiz = HKEY::default();
        // SAFETY: `raiz` vive durante la llamada; se cierra al final.
        unsafe { RegLoadAppKeyW(&archivo, &mut raiz, KEY_ALL_ACCESS.0, 0, None) }
            .ok()
            .unwrap();
        let viejo: Vec<u16> = "Tablero de obras\0".encode_utf16().collect();
        // SAFETY: como en `registrar`.
        unsafe {
            RegSetKeyValueW(
                raiz,
                &HSTRING::from(format!("{CLASES}{APP_VIEJA}")),
                w!("DisplayName"),
                REG_SZ.0,
                Some(viejo.as_ptr().cast()),
                (viejo.len() * 2) as u32,
            )
        }
        .ok()
        .unwrap();
        assert_eq!(nombre(raiz, APP_VIEJA).as_deref(), Some("Tablero de obras"));

        registrar(raiz).unwrap();
        assert_eq!(nombre(raiz, APP).as_deref(), Some("BuildDesk"));
        assert_eq!(nombre(raiz, APP_VIEJA), None);
        // Las veces siguientes (ya sin el de antes) tampoco falla.
        registrar(raiz).unwrap();
        assert_eq!(nombre(raiz, APP).as_deref(), Some("BuildDesk"));
        // SAFETY: se abrió arriba y no se vuelve a usar.
        let _ = unsafe { RegCloseKey(raiz) };
    }
}
