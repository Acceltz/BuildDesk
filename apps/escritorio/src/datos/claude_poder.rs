//! 0.4.4 (agente «claude»): lo que pide la pantalla para Claude con poder total: «Hecho por Claude» en su
//! conversación, lo que envía «Por salir» (con «Cancelar»), «Agregar agente», lo que hacen los agentes y el Vigilante
//! («Pensando…») y lo que necesita un usuario nuevo (Claude Code con sesión; conectar Claude Desktop).

use super::{Datos, R, texto};
use tablero::asistente::nuevo::{Conectado, Listo};
use tablero::asistente::progreso::EnCurso;
use tablero::envio::cola::de_claude::PorSalir;

fn config_ahora(d: &Datos) -> R<nucleo::config::Config> {
    nucleo::config::Config::cargar(&d.carpeta.config()).map_err(texto)
}

/// «Hecho por Claude» en la conversación abierta con Claude (con «Deshacer»).
pub async fn hechas(d: &Datos) -> R<Vec<super::acciones::Accion>> {
    super::acciones::directas_de_la_conversacion(d).await
}

/// Lo que Claude envía a pedido del usuario: lo que espera («Por salir») y lo de las últimas 24 horas.
pub async fn por_salir(d: &Datos) -> R<Vec<PorSalir>> {
    tablero::envio::cola::de_claude::por_salir(&d.pool, d.org(), 24)
        .await
        .map_err(texto)
}

/// «Cancelar» de lo que Claude envía, mientras está «Por salir».
pub async fn cancelar_envio(d: &Datos, id: &str) -> R<()> {
    tablero::envio::cola::de_claude::cancelar(&d.pool, d.org(), id)
        .await
        .map_err(|e| format!("{e:#}"))
}

/// «Agregar agente» de la sección Claude: el mismo camino que cuando Claude lo abre (`desplegar_agente`), con los
/// mismos permisos. `etiqueta` (id) o `chats` (ids de chats que Claude lee): de qué es la tarea.
pub async fn agregar_agente(
    d: &Datos,
    tarea: &str,
    etiqueta: Option<&str>,
    chats: &[String],
) -> R<String> {
    let config = config_ahora(d)?;
    let id = tablero::asistente::agentes::desplegar(&d.pool, &config, tarea, etiqueta, chats)
        .await
        .map_err(|e| {
            // Lo dice para Claude («herramienta chats»…): aquí, para el usuario.
            let e = format!("{e:#}");
            if e.contains("diga de qué etiqueta") {
                "Escoja una etiqueta o al menos un chat: el agente solo ve eso.".to_string()
            } else if e.contains("falta la tarea") {
                "Escriba qué debe hacer el agente.".to_string()
            } else {
                e
            }
        })?;
    let _ = nucleo::base::auditar(&d.pool, d.org(), "usuario", "agente_agregado", Some(&id)).await;
    Ok(id)
}

/// Lo que hacen ahora los agentes y el Vigilante («Pensando…», en su vista).
pub fn progreso() -> Vec<EnCurso> {
    tablero::asistente::progreso::en_curso()
}

/// ¿Claude está listo para este usuario? (Hoy, la bienvenida.) No llama a Claude ni gasta.
pub async fn listo(d: &Datos) -> R<Listo> {
    Ok(tablero::asistente::nuevo::estado(&config_ahora(d)?).await)
}

/// «Conectar BuildDesk a Claude Desktop» (solo con ese toque): agrega `builddesk` a su configuración, con copia.
pub async fn conectar_desktop(d: &Datos) -> R<Conectado> {
    let archivo = tablero::asistente::nuevo::archivo_desktop()
        .ok_or("No encontré Claude Desktop en este PC. Instálelo primero (claude.ai/download).")?;
    let programa = std::path::PathBuf::from(super::conector_claude()?);
    let r = tablero::asistente::nuevo::conectar_desktop(&archivo, &programa)
        .map_err(|e| format!("{e:#}"))?;
    let _ = nucleo::base::auditar(
        &d.pool,
        d.org(),
        "usuario",
        "claude_desktop_conectado",
        None,
    )
    .await;
    Ok(r)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    async fn con_datos() -> (::pruebas::Temporal, Datos) {
        let tmp = ::pruebas::carpeta();
        // Con config.toml, como la app: «Agregar agente» y «¿Claude está?» la leen de ahí.
        let d = Datos::de_prueba(tmp.path(), |_| {})
            .await
            .con_config_guardada();
        (tmp, d)
    }

    #[tokio::test]
    async fn agregar_agente_lo_deja_en_fila_como_si_lo_abriera_claude() {
        let (_tmp, d) = con_datos().await;
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
             VALUES ('obra', ?, '120363000000000001@g.us', 'Obra', 1, 'trabajo', 'x')",
        )
        .bind(d.org())
        .execute(&d.pool)
        .await
        .unwrap();
        let e = agregar_agente(&d, "Resuma lo del acta", None, &[])
            .await
            .unwrap_err();
        assert!(e.contains("Escoja una etiqueta"), "{e}");
        let e = agregar_agente(&d, "  ", None, &["obra".into()])
            .await
            .unwrap_err();
        assert!(e.contains("Escriba qué"), "{e}");
        let id = agregar_agente(&d, "Resuma lo del acta", None, &["obra".into()])
            .await
            .unwrap();
        let (estado, tarea): (String, String) =
            sqlx::query_as("SELECT estado, tarea FROM claude_agentes WHERE id = ?")
                .bind(&id)
                .fetch_one(&d.pool)
                .await
                .unwrap();
        assert_eq!(
            (estado.as_str(), tarea.as_str()),
            ("en_fila", "Resuma lo del acta")
        );
    }

    #[tokio::test]
    async fn lo_que_claude_envia_se_ve_y_se_cancela() {
        let (_tmp, d) = con_datos().await;
        let m = tablero::envio::cola::de_claude::Mensaje {
            canal: "whatsapp".into(),
            destino: "573000000001@s.whatsapp.net".into(),
            nombre: "Obra".into(),
            texto: "Voy en camino.".into(),
            ..Default::default()
        };
        let id = tablero::envio::cola::de_claude::encolar(
            &d.pool,
            d.org(),
            &m,
            chrono::Utc::now() + chrono::Duration::seconds(30),
        )
        .await
        .unwrap();
        let l = por_salir(&d).await.unwrap();
        assert_eq!((l.len(), l[0].estado.as_str()), (1, "en_cola"));
        cancelar_envio(&d, &id).await.unwrap();
        assert_eq!(por_salir(&d).await.unwrap()[0].estado, "cancelado");
        assert!(cancelar_envio(&d, &id).await.is_err());
    }

    #[tokio::test]
    async fn claude_listo_mira_si_esta_y_si_tiene_sesion_sin_gastar() {
        let (tmp, d) = con_datos().await;
        // Un Claude Code de mentira que dice que tiene sesión.
        let falso = tmp.path().join("claude.cmd");
        std::fs::write(&falso, "@echo {\"loggedIn\": true}\r\n").unwrap();
        let mut config = config_ahora(&d).unwrap();
        config.claude.programa = falso.display().to_string();
        config.guardar(&d.carpeta.config()).unwrap();
        // Ni la configuración de Claude Desktop de verdad: ninguna.
        let ver = || async {
            tablero::asistente::nuevo::estado_con(&config_ahora(&d).unwrap(), None).await
        };
        let l = ver().await;
        assert!(l.instalado && l.sesion && !l.desktop, "{l:?}");
        std::fs::write(&falso, "@echo {\"loggedIn\": false}\r\n").unwrap();
        let l = ver().await;
        assert!(l.instalado && !l.sesion, "{l:?}");
    }

    /// Lo que Claude pidió desde BuildDesk se hace solo y queda «Hecho por Claude» con «Deshacer»; lo que el conector
    /// ya volvió tarjeta (la app tardó) espera el clic del usuario.
    #[tokio::test]
    async fn la_app_hace_solo_lo_que_sigue_siendo_directo() {
        let (_tmp, d) = con_datos().await;
        let apagar = serde_json::json!({"ajuste": "avisos_windows", "valor": false});
        let directa = tablero::acciones::dejar_como(&d.pool, d.org(), "ajuste", &apagar, &[], true)
            .await
            .unwrap();
        let tarjeta = tablero::acciones::dejar_como(
            &d.pool,
            d.org(),
            "ajuste",
            &serde_json::json!({"ajuste": "bajar_archivos", "valor": false}),
            &[],
            true,
        )
        .await
        .unwrap();
        sqlx::query("UPDATE claude_acciones SET directa = 0 WHERE id = ?")
            .bind(&tarjeta)
            .execute(&d.pool)
            .await
            .unwrap();
        let hechas = super::super::acciones::hacer_directas(&d).await.unwrap();
        assert_eq!(hechas.len(), 1);
        assert_eq!(
            (
                hechas[0].accion.id.as_str(),
                hechas[0].accion.estado.as_str()
            ),
            (directa.as_str(), "hecha")
        );
        assert!(hechas[0].accion.se_deshace && hechas[0].mostrar.is_none());
        assert!(!config_ahora(&d).unwrap().avisos.prendidos);
        // Se ve en la conversación; la otra sigue como tarjeta y no se hace sola otra vez.
        let vistas = hechas_de(&d).await;
        assert_eq!(vistas, std::slice::from_ref(&directa));
        assert!(
            super::super::acciones::hacer_directas(&d)
                .await
                .unwrap()
                .is_empty()
        );
        let pendientes = super::super::acciones::pendientes(&d).await.unwrap();
        assert_eq!(
            pendientes.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            [tarjeta.as_str()]
        );
    }

    /// 0.4.4 revisión: una directa abandonada (el conector se cortó o BuildDesk estaba cerrado) no la hace la app
    /// después: queda como tarjeta, esperando el «Sí» del usuario.
    #[tokio::test]
    async fn una_directa_abandonada_no_se_hace_sola_y_queda_como_tarjeta() {
        let (_tmp, d) = con_datos().await;
        let apagar = serde_json::json!({"ajuste": "avisos_windows", "valor": false});
        let vieja = tablero::acciones::dejar_como(&d.pool, d.org(), "ajuste", &apagar, &[], true)
            .await
            .unwrap();
        let hace_un_minuto = (chrono::Utc::now() - chrono::Duration::seconds(60))
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        sqlx::query("UPDATE claude_acciones SET creada = ? WHERE id = ?")
            .bind(hace_un_minuto)
            .bind(&vieja)
            .execute(&d.pool)
            .await
            .unwrap();
        assert!(
            super::super::acciones::hacer_directas(&d)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(config_ahora(&d).unwrap().avisos.prendidos, "no se hizo");
        let pendientes = super::super::acciones::pendientes(&d).await.unwrap();
        assert_eq!(
            pendientes.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            [vieja.as_str()]
        );
    }

    async fn hechas_de(d: &Datos) -> Vec<String> {
        hechas(d).await.unwrap().into_iter().map(|a| a.id).collect()
    }
}
