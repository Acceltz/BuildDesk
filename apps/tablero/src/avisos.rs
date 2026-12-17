//! Versión 3.7 (08-decisiones n.º 467): la etiqueta y el grupo de cada aviso de Windows de BuildDesk, para quitarlos
//! de la lista de avisos de Windows cuando se borra lo que avisaban. La app los muestra (`escritorio::avisos`); el
//! borrado los quita ([`crate::borrar::hacer`]), también desde la consola.
//!
//! Grupo `whatsapp` con la etiqueta del chat, grupo `borrador` (el borrador del Vigilante) también con la del chat,
//! grupo `correo` con la del correo. Un correo o un chat suelto quita solo los suyos; una cuenta de correo, todos los
//! de correo; un número o todo WhatsApp, todos los de WhatsApp (el aviso no sabe de qué número era).

use crate::borrar::Que;

/// El nombre con que la app se registra para sus avisos.
pub const APP: &str = "BuildDesk";
/// Si Windows no reconoce a BuildDesk, el aviso sale a nombre de Windows PowerShell.
pub const POWERSHELL: &str =
    "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe";
pub const WHATSAPP: &str = "whatsapp";
pub const CORREO: &str = "correo";
pub const BORRADOR: &str = "borrador";
const DE_CHAT: &[&str] = &[WHATSAPP, BORRADOR];
const DE_CORREO: &[&str] = &[CORREO];
/// Los avisos vencen solos a las 24 horas.
pub const VIGENCIA_SEGUNDOS: i64 = 24 * 60 * 60;

/// La etiqueta de un aviso: el id del chat o del correo (Windows acepta hasta 64 caracteres).
pub fn etiqueta(id: &str) -> String {
    id.chars().take(64).collect()
}

/// Qué avisos quitar al borrar.
#[derive(Debug, PartialEq, Eq)]
pub enum Quitar {
    /// Todos los de esos grupos.
    Grupos(&'static [&'static str]),
    /// Los de estas etiquetas, en esos grupos.
    Estos(&'static [&'static str], Vec<String>),
}

pub fn que_quitar(que: &Que) -> Quitar {
    match que {
        Que::Chat(id) => Quitar::Estos(DE_CHAT, vec![etiqueta(id)]),
        Que::Correos(ids) => Quitar::Estos(DE_CORREO, ids.iter().map(|i| etiqueta(i)).collect()),
        Que::CuentaCorreo(_) => Quitar::Grupos(DE_CORREO),
        Que::Numero { .. } | Que::TodoWhatsapp => Quitar::Grupos(DE_CHAT),
    }
}

/// Quita esos avisos de la lista de Windows (los de BuildDesk y los que salieron a nombre de PowerShell). Lo que no
/// está no es error.
#[cfg(windows)]
pub fn quitar(q: &Quitar) {
    use windows::UI::Notifications::ToastNotificationManager;
    use windows::core::HSTRING;
    let Ok(historia) = ToastNotificationManager::History() else {
        return;
    };
    for app in [APP, POWERSHELL] {
        let app = HSTRING::from(app);
        match q {
            Quitar::Grupos(grupos) => {
                for g in *grupos {
                    let _ = historia.RemoveGroupWithId(&HSTRING::from(*g), &app);
                }
            }
            Quitar::Estos(grupos, ids) => {
                for (g, id) in grupos.iter().flat_map(|g| ids.iter().map(move |i| (g, i))) {
                    let _ = historia.RemoveGroupedTagWithId(
                        &HSTRING::from(id.as_str()),
                        &HSTRING::from(*g),
                        &app,
                    );
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub fn quitar(_: &Quitar) {}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cada_borrado_quita_sus_avisos() {
        // Un chat: sus mensajes y el borrador del Vigilante, con la etiqueta del chat.
        assert_eq!(
            que_quitar(&Que::Chat("chat-1")),
            Quitar::Estos(&[WHATSAPP, BORRADOR], vec!["chat-1".into()])
        );
        let ids = ["c1".to_string(), "c2".into()];
        assert_eq!(
            que_quitar(&Que::Correos(&ids)),
            Quitar::Estos(&[CORREO], vec!["c1".into(), "c2".into()])
        );
        assert_eq!(
            que_quitar(&Que::CuentaCorreo("k")),
            Quitar::Grupos(&[CORREO])
        );
        assert_eq!(
            que_quitar(&Que::TodoWhatsapp),
            Quitar::Grupos(&[WHATSAPP, BORRADOR])
        );
        assert_eq!(
            que_quitar(&Que::Numero {
                id: "n",
                sin_numero: false
            }),
            Quitar::Grupos(&[WHATSAPP, BORRADOR])
        );
        assert_eq!(etiqueta(&"x".repeat(80)).len(), 64);
    }
}
