//! App de escritorio del Tablero (Tauri). Al abrirse toma la carpeta de datos y corre el servicio
//! (correo y WhatsApp) en este mismo proceso; al cerrarse lo detiene con su respaldo final
//! (decisiones 33 y 34). La pantalla está en `ui/` y le pide los datos a [`datos`].

// Sin ventana de consola detrás de la app (en la versión de pruebas sí, para ver el registro).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// 0.4.2 actualizar (paso 4.9): actualizarse solo desde GitHub.
mod actualizar;
mod avisar;
#[cfg(windows)]
mod avisos;
// --- 0.4.2 clave (paso 4.8): la clave para abrir.
mod clave;
mod comandos_clave;
// --- fin 0.4.2 clave
mod comandos_acciones;
// 0.4.2 actualizar
mod comandos_actualizar;
mod comandos_avisos;
mod comandos_bandeja;
mod comandos_borrar;
mod comandos_cable;
mod comandos_cada_chat;
mod comandos_celular;
mod comandos_claude;
mod comandos_claude_poder; // 0.4.4 claude
mod comandos_cola;
mod comandos_conexiones; // 0.4.5 conexión
mod comandos_copia;
mod comandos_correo;
mod comandos_directorio; // 0.4.5: Contratos › Directorio
mod comandos_documentos;
mod comandos_ediciones;
mod comandos_evidencia;
mod comandos_historial;
mod comandos_hoy;
mod comandos_listas;
mod comandos_orquestador;
mod comandos_stickers;
mod comandos_uso;
mod comandos_visor;
mod datos;
// 0.4.5: la edición completa o la «-a» (la del cliente), escogida al armar el programa.
mod edicion;
#[cfg(windows)]
mod elegir;
mod importar;
// 0.4.3: BuildDesk abierto en la otra cuenta de Windows.
mod otra_cuenta;
mod vida;
mod vincular;
// 0.4.3 instalador: el modelo de voz se baja solo.
mod voz;
// 0.4.4 voz: la voz de Claude (se baja solo cuando el usuario la pide) y sus comandos.
mod comandos_voz;
mod voz_claude;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use datos::{Datos, R};
use serde::Serialize;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tokio::sync::{Notify, oneshot};

struct Estado {
    /// Si no se pudo abrir la carpeta (por ejemplo, el servicio ya corre en una consola), el porqué. Vacío mientras
    /// se abre (si la vez anterior todavía se está cerrando, se espera a que termine).
    datos: OnceLock<Result<Datos, String>>,
    /// La carpeta de datos (para el registro de la app y la marca de «abierta»).
    registro: Option<std::path::PathBuf>,
    /// Si el servicio se cayó por dentro, el porqué (la pantalla deja de decir «Conectado»).
    caido: Arc<Mutex<Option<String>>>,
    /// Si la vez anterior la app no se cerró bien, el aviso.
    anterior: Mutex<Option<String>>,
    /// Para pedirle al servicio que se cierre (con el porqué: «app cerrada» o [`tablero::servicio::PAUSA`]), y
    /// esperarlo.
    servicio: Mutex<Option<(oneshot::Sender<&'static str>, JoinHandle<()>)>>,
    /// El candado de la carpeta, mientras la app esté abierta: si el servicio se cae, otra app no puede abrir la
    /// base y escribir a la vez.
    candado: Mutex<Option<std::fs::File>>,
    /// El servicio se detuvo bien (estaba andando y hizo su respaldo final): solo así se quita la marca de «abierta».
    cerrado_bien: std::sync::atomic::AtomicBool,
    /// Botón «Traer ahora».
    ahora: Arc<Notify>,
    /// Cómo va el motor propio de cada número de WhatsApp (el QR para vincular).
    motor: Arc<whatsapp::motor::Panel>,
    /// Versión 3.1: para pedirle al servicio que corre que borre una cuenta o un número (sin reiniciar la app).
    ordenes: Mutex<Option<tablero::servicio::cuentas::Ordenes>>,
    /// Versión 3.1: lo largo que se está haciendo (la copia completa o borrar una cuenta entera), uno a la vez.
    ocupado: Mutex<Option<&'static str>>,
    /// 0.4.3: BuildDesk está abierto en la otra cuenta de Windows (se espera «Intentar de nuevo»).
    otra_cuenta: otra_cuenta::Espera,
}

/// Mientras vive, lo largo de [`Estado::tomar`] sigue en curso.
struct Ocupado<'a>(&'a Mutex<Option<&'static str>>);

impl Drop for Ocupado<'_> {
    fn drop(&mut self) {
        *self.0.lock().unwrap_or_else(|x| x.into_inner()) = None;
    }
}

impl Estado {
    /// Versión 3.1: exportar o cargar la copia completa y borrar una cuenta o un número entero no van a la vez (la
    /// pausa de la copia y el borrado se pisarían): el segundo se niega y dice por qué.
    fn tomar(&self, que: &'static str) -> R<Ocupado<'_>> {
        let mut o = self.ocupado.lock().unwrap_or_else(|x| x.into_inner());
        if let Some(otro) = *o {
            return Err(format!(
                "{otro}: espere a que termine y vuelva a intentarlo."
            ));
        }
        *o = Some(que);
        Ok(Ocupado(&self.ocupado))
    }

    fn datos(&self) -> R<&Datos> {
        match self.datos.get() {
            Some(d) => d.as_ref().map_err(Clone::clone),
            None if self.otra_cuenta.cuenta().is_some() => Err(tablero::sesion::en_otra_cuenta(
                &self.otra_cuenta.cuenta().unwrap_or_default(),
            )),
            None => Err("Abriendo BuildDesk… Si la vez anterior todavía se está cerrando (guarda el respaldo \
                 final) o el programa se acaba de actualizar, puede tardar unos minutos: no lo cierre, se abre solo."
                .into()),
        }
    }
}

/// Toma la carpeta de datos sin trabar la ventana: si la vez anterior todavía se está cerrando, espera a que
/// termine (paso 4.4b, punto 14). Al final avisa a la pantalla (`listo`).
async fn arrancar(app: AppHandle) {
    let e = app.state::<Estado>();
    // Paso 4.6d: si la app se cerró con la copia del celular abierta, su base descifrada no se queda.
    datos::celular::limpiar_restos();
    let hecho = match nucleo::carpeta::Carpeta::preparar() {
        // 0.4.3: si lo tiene abierto la otra cuenta de Windows, no se espera: se dice y se espera «Intentar de nuevo».
        Ok(carpeta) => loop {
            let r = vida::esperar_candado(
                || otra_cuenta::abrir(carpeta.clone()),
                Duration::from_secs(180),
            )
            .await;
            // ---- 0.4.3 actualizar: la carpeta tomada por otro BuildDesk no cuenta como intento fallido.
            if let Err(e) = &r {
                actualizar::prueba::si_tomada(e);
            }
            match otra_cuenta::cual(&r) {
                Some(cuenta) => e.otra_cuenta.esperar(&app, cuenta).await,
                None => break r.map_err(|e| format!("{e:#}")),
            }
        },
        Err(e) => Err(e.to_string()),
    }
    .and_then(|escritor| arrancar_con(&app, &e, escritor).map_err(|e| e.to_string()));
    if let Err(error) = &hecho {
        vida::anotar(&format!("No se pudo abrir la carpeta: {error}"));
    }
    // 0.4.2 clave: sin clave (o al reabrirse solo con ella escrita) la pantalla abre sin pedirla. Antes de dejar los
    // datos a la vista, para que la pantalla de la clave nunca vea «hay datos pero falta la clave» sin clave puesta.
    if let Ok(d) = &hecho {
        comandos_clave::al_abrir(&app, d).await;
    }
    // ---- 0.4.3 actualizar: con el servicio andando y la página cargada, a los 60 s la versión abrió bien.
    actualizar::prueba::al_arrancar(hecho.is_ok(), e.caido.clone());
    // ---- fin 0.4.3 actualizar
    let _ = e.datos.set(hecho);
    let _ = app.emit("listo", ());
}

fn arrancar_con(
    app: &AppHandle,
    e: &Estado,
    escritor: tablero::sesion::Escritor,
) -> Result<Datos, Box<dyn std::error::Error>> {
    if let Some(r) = &e.registro {
        let avisos: Vec<String> = [vida::marcar_abierta(r), vida::tomar_aviso(r)]
            .into_iter()
            .flatten()
            .collect();
        *e.anterior.lock().unwrap() = (!avisos.is_empty()).then(|| avisos.join(" "));
    }
    *e.candado.lock().unwrap() = Some(escritor.candado()?);
    // 0.4.2 clave: las carpetas de fotos y adjuntos se le abren a la pantalla con la clave escrita
    // (`permitir_archivos`, desde `comandos_clave`).
    let datos = Datos {
        carpeta: escritor.carpeta.clone(),
        config: escritor.config.clone(),
        pool: escritor.pool.clone(),
    };
    #[cfg(windows)]
    avisos::preparar(datos.carpeta.config());
    // Versión 3.7: el correo avisa lo que entre desde ahora.
    let para_marca = datos.clone();
    tauri::async_runtime::spawn(async move { avisar::preparar(&para_marca).await });
    let para_claude = datos.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = datos::claude::al_abrir(&para_claude).await {
            tracing::warn!("Claude: no se pudieron poner al día los ajustes de sus carpetas: {e}");
        }
    });
    // Versión 3.8 (n.º 552): los documentos que el Claude principal agregó a una lista se leen aquí (el conector no
    // llama a Claude).
    let para_listas = datos.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            comandos_listas::leer_lo_pedido(&para_listas).await;
        }
    });
    // Versión 0.4.3: qué Claude está conectado y el uso de tokens (al abrir y cada 5 minutos).
    tauri::async_runtime::spawn(datos::uso::vigilar(datos.clone()));
    // ---- 0.4.2 actualizar: a los 2 minutos y cada 6 horas, ¿hay una versión nueva en GitHub?
    let para_actualizar = datos.clone();
    tauri::async_runtime::spawn(actualizar::vigilar(app.clone(), para_actualizar));
    // ---- fin 0.4.2 actualizar
    // ---- 0.4.3 instalador: si falta el modelo de voz, se baja solo (por detrás, desde el minuto).
    tauri::async_runtime::spawn(voz::vigilar(datos.carpeta.raiz().to_path_buf()));
    // ---- fin 0.4.3 instalador
    lanzar(app, e, escritor, &datos);
    Ok(datos)
}

// --- 0.4.2 clave (paso 4.8)
/// Las fotos de WhatsApp y de los correos se muestran directo de su carpeta; la pantalla no puede leer nada más (ni
/// la base ni las claves). 0.4.2: solo con la clave escrita (o sin clave), para que sin ella no se vea ninguna foto.
pub(crate) fn permitir_archivos(
    app: &AppHandle,
    d: &Datos,
) -> Result<(), Box<dyn std::error::Error>> {
    for carpeta in [
        d.carpeta.raiz().join("whatsapp").join("medios"),
        d.carpeta.raiz().join("adjuntos"),
    ] {
        app.asset_protocol_scope().allow_directory(carpeta, true)?;
    }
    // Los PDF de evidencia que arma el Tablero (paso 4.7a) se ven en el visor: solo los archivos sueltos de
    // `exportes` (las exportaciones a CSV van en carpetas y no entran).
    let exportes = d.carpeta.raiz().join("exportes");
    std::fs::create_dir_all(&exportes)?;
    app.asset_protocol_scope()
        .allow_directory(exportes, false)?;
    // Versión 0.3.9: lo sacado de un .zip para verlo (PDF, video, audio), en `datos\temporal\visor-zip`.
    let zip = d.carpeta.temporal().join("visor-zip");
    std::fs::create_dir_all(&zip)?;
    app.asset_protocol_scope().allow_directory(zip, true)?;
    // 0.4.4 voz: las notas de voz de Claude y las muestras de «Escuchar» (solo esas dos carpetas, no el motor ni el
    // modelo).
    for sub in [tablero::voz_claude::AUDIOS, tablero::voz_claude::MUESTRAS] {
        let dir = tablero::voz_claude::carpeta(d.carpeta.raiz()).join(sub);
        std::fs::create_dir_all(&dir)?;
        app.asset_protocol_scope().allow_directory(dir, false)?;
    }
    Ok(())
}
// --- fin 0.4.2 clave

/// Corre el servicio por detrás y lo deja en `e.servicio` (para detenerlo). Versión 3.1: también lo vuelve a
/// arrancar después de la pausa de «Exportar todo» (`comandos_copia`), sin cerrar el Tablero.
fn lanzar(app: &AppHandle, e: &Estado, escritor: tablero::sesion::Escritor, datos: &Datos) {
    let (cerrar, cierre) = oneshot::channel::<&'static str>();
    // Versión 3.1: las órdenes de borrar una cuenta o un número van al servicio que corre (también al que arranca
    // de nuevo tras «Exportar todo»).
    let (ordenes, escuchar) = tablero::servicio::cuentas::Ordenes::nuevas();
    *e.ordenes.lock().unwrap() = Some(ordenes);
    let (ahora, motor) = (e.ahora.clone(), e.motor.clone());
    let ventana = app.clone();
    let para_avisos = datos.clone();
    let para_motor = motor.clone();
    let enlace = tablero::servicio::Enlace {
        ahora: ahora.clone(),
        motor: motor.clone(),
        // Llegó algo: la pantalla se pone al día sola (evento `datos-nuevos`), y lo nuevo de otras personas sale
        // como aviso de Windows (versión 3.7, `avisar`).
        aviso: Some(Box::new(move |que| {
            let _ = ventana.emit("datos-nuevos", que);
            if que == "whatsapp" || que == "correo" {
                tauri::async_runtime::spawn(avisar::al_llegar(
                    ventana.clone(),
                    para_avisos.clone(),
                    para_motor.clone(),
                    que,
                ));
            }
            // Versión 3.4: un borrador nuevo del Vigilante de Claude (aviso de Windows solo si el usuario lo prendió).
            if que == "borrador" {
                avisar_borradores(&ventana);
            }
        })),
        ordenes: Some(escuchar),
    };
    let (caido, aviso) = (e.caido.clone(), app.clone());
    let tarea = tauri::async_runtime::spawn(async move {
        let cierre = async { cierre.await.unwrap_or("app cerrada") };
        // Aparte, para enterarse también si se cae con una falla (panic) y avisar a la pantalla (punto 13).
        let servicio =
            tauri::async_runtime::spawn(tablero::servicio::correr(escritor, cierre, enlace));
        let error = match servicio.await {
            Ok(Ok(())) => return,
            Ok(Err(e)) => format!("{e:#}"),
            Err(_) => "falló por dentro (ver registro\\app.log)".to_string(),
        };
        vida::anotar(&format!("El servicio se detuvo solo: {error}"));
        *caido.lock().unwrap() = Some(error.clone());
        let _ = aviso.emit("servicio-caido", error);
    });
    *e.servicio.lock().unwrap() = Some((cerrar, tarea));
}

/// Versión 3.4: un aviso de Windows por cada borrador nuevo del Vigilante (si es urgente, lo dice); al tocarlo, se
/// abre ese chat. Solo hay avisos si el usuario los prendió en Sistema › Claude.
fn avisar_borradores(app: &AppHandle) {
    for a in tablero::asistente::vigilante::tomar_avisos() {
        let titulo = if a.urgente {
            format!("URGENTE · {}", a.chat)
        } else {
            a.chat.clone()
        };
        let (app, chat_id) = (app.clone(), a.chat_id.clone());
        let al_tocar = move || {
            if let Some(v) = app.get_webview_window("main") {
                let _ = v.unminimize();
                let _ = v.show();
                let _ = v.set_focus();
            }
            let _ = app.emit("abrir-chat", &chat_id);
        };
        #[cfg(windows)]
        // N.º 467: en el grupo «borrador» con la etiqueta del chat (borrar el chat lo quita).
        if let Err(e) = avisos::mostrar_con(
            &titulo,
            "Claude le dejó un borrador de respuesta (no se ha enviado nada).",
            None,
            Some((tablero::avisos::BORRADOR, a.chat_id.as_str())),
            al_tocar,
        ) {
            tracing::error!("No se pudo mostrar el aviso de un borrador: {e}");
        }
        #[cfg(not(windows))]
        let _ = (titulo, al_tocar);
    }
}

fn main() {
    // ---- 0.4.3 actualizar: la versión anterior prueba que este programa arranca (responde y sale, sin tocar nada).
    if actualizar::prueba::es_prueba_de_arranque() {
        return;
    }
    // ---- fin 0.4.3 actualizar
    // El registro de la app va en la carpeta de datos, desde antes de abrirla (para anotar también las fallas).
    let carpeta = nucleo::carpeta::Carpeta::ubicar().ok();
    if let Some(c) = &carpeta {
        // 0.4.3 instalador: la primera vez (la carpeta del usuario todavía no existe) se crea ya, para que lo temporal
        // vaya a `datos\temporal` desde el primer arranque y no a la carpeta temporal de Windows.
        let _ = std::fs::create_dir_all(c.raiz());
        // SAFETY: es lo primero de `main`, todavía no hay otros hilos.
        if unsafe { c.usar_temporal_propia() }.is_ok() {
            c.limpiar_temporal();
        }
    }
    // SAFETY: sigue sin haber otros hilos (n.º 772: el valor de «reabrir sin pedir la clave», si lo trae).
    unsafe { clave::tomar_del_entorno() };
    let registro = carpeta.as_ref().map(|c| c.registro());
    if let Some(r) = &registro {
        vida::empezar(r);
    }
    // 0.4.3: ya abierto en esta misma cuenta de Windows: se trae esa ventana y este no abre otra.
    #[cfg(windows)]
    if carpeta.as_ref().is_some_and(otra_cuenta::traer_al_frente) {
        return;
    }
    // ---- 0.4.3 actualizar: cuenta el intento de la versión a prueba; al tercero sin quedar bien vuelve a la anterior.
    if let Some(c) = &carpeta {
        actualizar::prueba::al_abrir_proceso(c);
    }
    // ---- fin 0.4.3 actualizar
    let mut app = tauri::Builder::default().plugin(comandos_visor::solo_la_app());
    // 0.4.5: en la edición -a, la marca de la edición en cada página, antes de pintar.
    if let Some(p) = edicion::plugin() {
        app = app.plugin(p);
    }
    let app = app
        // ---- 0.4.3 actualizar: la ventana cargó index.html o clave.html.
        .on_page_load(|_, p| {
            if p.event() == tauri::webview::PageLoadEvent::Finished {
                actualizar::prueba::pagina(p.url());
            }
        })
        .setup(move |app| {
            app.manage(Estado {
                datos: OnceLock::new(),
                registro,
                caido: Arc::default(),
                anterior: Mutex::new(None),
                servicio: Mutex::new(None),
                candado: Mutex::new(None),
                cerrado_bien: Default::default(),
                ahora: Arc::new(Notify::new()),
                motor: Arc::default(),
                ordenes: Mutex::new(None),
                ocupado: Mutex::new(None),
                otra_cuenta: Default::default(),
            });
            if let Some(v) = app.get_webview_window("main") {
                vida::acomodar(&v);
                #[cfg(windows)]
                vida::escuchar_windows(&v);
            }
            tauri::async_runtime::spawn(arrancar(app.handle().clone()));
            Ok(())
        })
        // 0.4.2 clave (paso 4.8): todo comando pasa antes por `clave::revisar` («Bloqueado» sin la clave).
        .invoke_handler(con_clave(tauri::generate_handler![
            // --- 0.4.2 clave: los de la clave para abrir.
            comandos_clave::clave_estado,
            comandos_clave::clave_abrir,
            comandos_clave::clave_con_windows,
            comandos_clave::clave_poner,
            comandos_clave::clave_quitar,
            comandos_clave::clave_ahora_no,
            comandos_clave::reintentar_abrir,
            // --- fin 0.4.2 clave
            inicio,
            correo,
            agregar_cuenta,
            agregar_microsoft,
            contratos,
            agregar_contrato,
            chats,
            motor_whatsapp,
            agregar_numero,
            historial_viejo,
            pedir_de_nuevo,
            reiniciar_numero,
            codigo_numero,
            mensajes,
            marcar,
            ruta,
            abrir,
            traer_ahora,
            config,
            guardar_config,
            pedir_archivo,
            etiquetas,
            crear_etiqueta,
            borrar_etiqueta,
            crear_subetiqueta,
            renombrar_etiqueta,
            mover_etiqueta,
            reglas_etiqueta,
            agregar_regla_etiqueta,
            borrar_regla_etiqueta,
            etiquetar,
            reglas_contrato,
            agregar_regla_contrato,
            quitar_regla_contrato,
            buscar,
            personas,
            temas,
            espacio,
            propuestas,
            resolver_propuesta,
            conector_claude,
            ficha_persona,
            guardar_persona,
            juntar_persona,
            separar_contacto,
            equipo,
            nuevo_del_equipo,
            asignar_correo,
            nota_correo,
            vigilar_chat,
            preguntas,
            responder_contrato,
            contrato_correo,
            hecho_correo,
            exportar,
            comandos_copia::copia_destino,
            comandos_copia::copia_elegir,
            comandos_copia::copia_avance,
            comandos_copia::copia_exportar,
            comandos_copia::copia_revisar,
            comandos_copia::copia_cargar,
            comandos_copia::copia_reanudar,
            enviar_whatsapp,
            enviar_correo,
            respuesta_auto,
            poner_respuesta_auto,
            panel_claude,
            poner_nota_claude,
            revisar_alertas,
            claude_programa,
            buscar_claude,
            salud,
            regla_claude,
            poner_regla_claude,
            para_responder,
            con_respuesta,
            sale_solo,
            apagar_sale_solo,
            autorizar_envio,
            comandos_borrar::cuanto_borrar,
            comandos_borrar::borrar_suelto,
            comandos_borrar::borrar_cuenta,
            comandos_borrar::espacio_whatsapp,
            comandos_borrar::disco,
            comandos_correo::respaldos,
            comandos_correo::recuperar_respaldo,
            comandos_correo::borrar_respaldo,
            comandos_correo::copia_externa,
            comandos_correo::copiar_ahora,
            comandos_correo::chats_propuestos,
            comandos_correo::responder_propuesto,
            comandos_correo::volver_a_entrar,
            comandos_correo::reintentar_saltados,
            comandos_visor::texto_archivo,
            comandos_visor::es_pdf,
            comandos_visor::audios_a_texto,
            comandos_evidencia::pdf_chat,
            comandos_evidencia::resumen_dia,
            comandos_evidencia::actualizar_resumen,
            comandos_evidencia::correo_del_resumen,
            comandos_evidencia::estado_fuente,
            anotar_pantalla,
            comandos_ediciones::versiones_mensaje,
            comandos_historial::historial_anio,
            comandos_historial::traer_anio,
            comandos_historial::detener_anio,
            comandos_stickers::stickers_recientes,
            comandos_stickers::enviar_reciente,
            comandos_stickers::elegir_propio,
            comandos_stickers::revisar_propio,
            comandos_stickers::enviar_propio,
            comandos_stickers::editar_mensaje,
            comandos_stickers::borrar_mensaje,
            comandos_stickers::reaccionar_mensaje,
            comandos_stickers::gifs_chat,
            comandos_stickers::stickers_regla,
            comandos_stickers::permitir_sticker,
            comandos_stickers::quitar_sticker,
            importar::importar_elegir,
            importar::importar_revisar,
            importar::importar_chat,
            comandos_celular::celular_elegir,
            comandos_celular::celular_abrir,
            comandos_celular::celular_traer,
            comandos_celular::celular_avance,
            comandos_celular::celular_detener,
            comandos_celular::celular_cerrar,
            comandos_documentos::ver_documento,
            comandos_documentos::ver_en_zip,
            comandos_documentos::sacar_de_zip,
            comandos_cable::cable_buscar,
            comandos_cable::cable_estado,
            comandos_cable::cable_soltar,
            comandos_cable::cable_revisar,
            comandos_cada_chat::fotos_chats,
            comandos_cada_chat::foto_chat,
            comandos_cada_chat::claude_lee_chat,
            comandos_bandeja::bandeja,
            comandos_bandeja::auditoria,
            comandos_cola::cola_vista,
            comandos_cola::cola_encolar_lista,
            comandos_cola::cola_guardar_horario,
            comandos_cola::cola_pausar,
            comandos_cola::cola_seguir,
            comandos_cola::cola_cancelar,
            comandos_cola::cola_marcar_enviado,
            comandos_cola::cola_volver,
            comandos_cola::cola_filas_lista,
            // 0.4.4 voz.
            comandos_voz::voz_claude_estado,
            comandos_voz::voz_claude_guardar,
            comandos_voz::voz_claude_bajar,
            comandos_voz::voz_claude_quitar,
            comandos_voz::voz_claude_escuchar,
            comandos_voz::voz_claude_preparar,
            comandos_voz::voz_claude_mandar,
            comandos_voz::voz_claude_en_cola,
            comandos_voz::voz_claude_cancelar,
            comandos_avisos::archivos_por_chat,
            comandos_avisos::archivos_cuanto_libera,
            comandos_avisos::archivos_borrar_de_chat,
            comandos_avisos::ajustes_avisos,
            comandos_avisos::bajar_archivos_solos,
            comandos_avisos::archivos_de_chat,
            comandos_avisos::silenciar_chat,
            comandos_avisos::poner_avisos,
            comandos_avisos::avisos_windows,
            comandos_avisos::poner_avisos_windows,
            comandos_avisos::probar_aviso,
            comandos_avisos::chat_abierto,
            comandos_avisos::fotos_remitentes,
            comandos_avisos::correo_html,
            comandos_avisos::permitir_imagenes,
            comandos_claude::claude_seccion,
            comandos_claude::claude_mensajes,
            comandos_claude::claude_preguntar,
            // 0.4.4 claude
            comandos_claude_poder::acciones_directas,
            comandos_claude_poder::claude_por_salir,
            comandos_claude_poder::claude_cancelar_envio,
            comandos_claude_poder::agregar_agente,
            comandos_claude_poder::claude_progreso,
            comandos_claude_poder::claude_listo,
            comandos_claude_poder::conectar_claude_desktop,
            comandos_conexiones::probar_correo, // 0.4.5 conexión
            comandos_claude::claude_otra,
            comandos_claude::claude_etiqueta,
            comandos_claude::claude_de_chat,
            comandos_claude::claude_pendientes,
            comandos_claude::claude_terminal,
            comandos_claude::claude_terminal_borrador,
            comandos_claude::claude_agregar_carpetas,
            comandos_claude::claude_quitar_carpeta,
            comandos_claude::vigilante_barra,
            comandos_claude::vigilante_poner,
            comandos_claude::vigilante_etiqueta,
            comandos_uso::claude_cuenta,
            comandos_uso::claude_cuenta_nombre,
            comandos_uso::claude_reconectar,
            comandos_uso::uso_claude,
            comandos_uso::uso_claude_pie,
            comandos_uso::uso_claude_mes, // 0.4.4 historial
            comandos_orquestador::orquestador_lista,
            comandos_orquestador::orquestador_abrir,
            comandos_orquestador::orquestador_archivar,
            comandos_orquestador::agente_escribir,
            comandos_orquestador::agente_detener,
            comandos_orquestador::agente_borrar,
            comandos_orquestador::agente_terminal,
            comandos_orquestador::guardar_modelos,
            comandos_orquestador::modelos_claude,
            comandos_hoy::hoy_tabla,
            comandos_hoy::registro_contratos,
            comandos_hoy::poner_empresa,
            // 0.4.5: Contratos › Directorio y «¿Quién es?»
            comandos_directorio::directorio,
            comandos_directorio::ficha_directorio,
            comandos_directorio::persona_empresa,
            comandos_directorio::poner_participacion,
            comandos_directorio::quitar_participacion,
            comandos_directorio::guardar_empresa,
            comandos_directorio::dominio_empresa,
            comandos_directorio::quien_es,
            // 0.4.4 hoy: Descartar en Hoy y el nivel de un remitente
            comandos_hoy::hoy_descartar,
            comandos_hoy::hoy_deshacer_descarte,
            comandos_hoy::nivel_remitente,
            comandos_hoy::deshacer_nivel,
            comandos_hoy::remitentes_con_nivel,
            comandos_acciones::acciones_pendientes,
            comandos_acciones::acciones_hechas,
            comandos_acciones::accion_responder,
            comandos_acciones::acciones_responder_todas,
            comandos_acciones::accion_deshacer,
            comandos_orquestador::clasificar_por_correo,
            comandos_orquestador::clasificar_contrato,
            comandos_orquestador::clasificar_con_claude,
            comandos_orquestador::clasificar_aceptar_todas,
            comandos_listas::modelos_lista,
            comandos_listas::sale_desde_lista,
            comandos_listas::listas,
            comandos_listas::crear_lista,
            comandos_listas::ver_lista,
            comandos_listas::agregar_a_lista,
            comandos_listas::agregar_etiqueta_lista,
            comandos_listas::buscar_adjuntos_lista,
            comandos_listas::leer_lista,
            comandos_listas::guardar_fila_lista,
            comandos_listas::quitar_fila_lista,
            comandos_listas::juntar_filas_lista,
            comandos_listas::escoger_fila_lista,
            comandos_listas::revisada_lista,
            comandos_listas::buscar_otra_vez_lista,
            comandos_listas::caminos_lista,
            comandos_listas::camino_fila_lista,
            comandos_listas::mensaje_base_lista,
            comandos_listas::base_claude_lista,
            comandos_listas::adaptar_lista,
            comandos_listas::editar_mensaje_lista,
            comandos_listas::aprobar_lista,
            comandos_listas::enviado_lista,
            comandos_listas::respuestas_lista,
            comandos_listas::cuadro_lista,
            comandos_listas::borrar_lista,
            // ---- 0.4.2 actualizar
            comandos_actualizar::actualizar_estado,
            comandos_actualizar::actualizar_buscar,
            comandos_actualizar::actualizar_modo,
            comandos_actualizar::actualizar_ahora,
            // ---- fin 0.4.2 actualizar
            // ---- 0.4.3 actualizar
            comandos_actualizar::actualizar_entendido,
            // ---- fin 0.4.3 actualizar
        ]))
        .build(tauri::generate_context!())
        .expect("no se pudo abrir la ventana de BuildDesk");

    app.run(|app, evento| {
        // Cerraron la ventana: antes de salir, el servicio hace el respaldo final.
        if let RunEvent::ExitRequested {
            ref api,
            code: None,
            ..
        } = evento
        {
            let e = app.state::<Estado>();
            let andando = e.servicio.lock().unwrap().is_some() || comandos_copia::exportando(&e);
            match al_cerrar_la_ventana(CERRANDO_APP.load(Ordering::SeqCst), andando) {
                AlCerrarVentana::Esperar => {
                    vida::anotar(
                        "Cerraron la ventana mientras BuildDesk ya se cerraba en orden: se espera a que termine.",
                    );
                    api.prevent_exit();
                }
                AlCerrarVentana::CerrarEnOrden => {
                    vida::anotar(
                        "Cerraron la ventana: se detiene el servicio con su respaldo final.",
                    );
                    api.prevent_exit();
                    tauri::async_runtime::spawn(cerrar(app.clone()));
                }
                AlCerrarVentana::Salir => {}
            }
        } else if let RunEvent::Exit = evento {
            // El último momento: llega también cuando Windows cierra la sesión o se apaga (sin pasar por lo de
            // arriba). Si el servicio sigue, se espera su respaldo final aquí (punto 15).
            let e = app.state::<Estado>();
            if e.servicio.lock().unwrap().is_some() || comandos_copia::exportando(&e) {
                vida::anotar(
                    "La app se cierra con el servicio andando: se espera el respaldo final.",
                );
                #[cfg(windows)]
                vida::guardando();
                let a_tiempo = tauri::async_runtime::block_on(tokio::time::timeout(
                    Duration::from_secs(90),
                    detener_servicio(&e),
                ));
                if a_tiempo.is_err() {
                    vida::anotar("El servicio no terminó en 90 segundos: la app se cierra igual.");
                }
            }
            // La copia del celular abierta: su base descifrada no puede quedar en la carpeta temporal.
            tauri::async_runtime::block_on(datos::celular::cerrar_al_salir(
                &datos::celular::ESTADO,
            ));
            if let Some(r) = &e.registro
                && e.cerrado_bien.load(std::sync::atomic::Ordering::SeqCst)
            {
                vida::marcar_cerrada(r);
            } else if e.datos.get().is_some_and(Result::is_ok) {
                vida::anotar(
                    "La app se cerró sin el respaldo final: el servicio ya no estaba andando.",
                );
            }
            // ---- 0.4.3 actualizar: cerrada en orden con la página y el servicio, la versión abrió bien.
            // Cerrada mientras todavía abría (la carpeta sin abrir y sin falla): ese intento no cuenta (n.º 884).
            let abriendo = e.datos.get().is_none() && e.caido.lock().unwrap().is_none();
            actualizar::prueba::al_salir(
                e.cerrado_bien.load(std::sync::atomic::Ordering::SeqCst),
                abriendo,
            );
            // ---- fin 0.4.3 actualizar
            #[cfg(windows)]
            vida::listo_para_apagar();
        }
    });
}

// --- 0.4.2 clave (paso 4.8)
/// Envuelve a todos los comandos de la pantalla: cada uno pasa antes por [`clave::revisar`], el único sitio donde se
/// mira si la clave ya se escribió. Una prueba de `clave.rs` falla si `main.rs` registra comandos sin ella.
fn con_clave<R: tauri::Runtime>(
    todos: impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    move |pedido| clave::revisar(pedido, &todos)
}
// --- fin 0.4.2 clave

/// Cómo está la app por dentro, para la pantalla: si el servicio se cayó, y si la vez anterior no se cerró bien.
#[derive(Serialize)]
struct Salud {
    abriendo: bool,
    caido: Option<String>,
    anterior: Option<String>,
}

#[tauri::command(rename_all = "snake_case")]
fn salud(e: Pedido<'_>) -> Salud {
    Salud {
        abriendo: e.datos.get().is_none(),
        caido: e.caido.lock().unwrap().clone(),
        anterior: e.anterior.lock().unwrap().take(),
    }
}

/// Versión 0.4.2, arreglo de la revisión (n.º 771): BuildDesk ya se está cerrando en orden ([`cerrar`], también desde
/// «Actualizar»). Si cierran la ventana entonces, solo se espera: un segundo cierre o salir de una vez cortaría el
/// respaldo final o el cambio de los programas.
static CERRANDO_APP: AtomicBool = AtomicBool::new(false);

/// Qué hacer cuando cierran la ventana (n.º 771).
#[derive(Debug, PartialEq)]
enum AlCerrarVentana {
    /// Nada andando: sale de una vez.
    Salir,
    /// Detener el servicio con su respaldo final (y poner la versión nueva si toca), y después salir.
    CerrarEnOrden,
    /// Ya se está cerrando en orden: no salir todavía ni empezar otro cierre.
    Esperar,
}

fn al_cerrar_la_ventana(cerrando: bool, andando: bool) -> AlCerrarVentana {
    if cerrando {
        AlCerrarVentana::Esperar
    } else if andando {
        AlCerrarVentana::CerrarEnOrden
    } else {
        AlCerrarVentana::Salir
    }
}

/// Cierra BuildDesk en orden: detiene el servicio (con su respaldo final) y sale. 0.4.2 actualizar: si hay una
/// versión nueva lista (y toca ponerla), la pone después de detener el servicio; también lo usa «Actualizar». Una
/// sola vez por proceso (n.º 771): si ya empezó, no hace nada.
async fn cerrar(app: AppHandle) {
    if CERRANDO_APP.swap(true, Ordering::SeqCst) {
        return;
    }
    let e = app.state::<Estado>();
    // ---- 0.4.2 actualizar: se decide con la base abierta (mira la cola de envío).
    let poner = actualizar::antes_de_cerrar(e.datos().ok()).await;
    // ---- fin 0.4.2 actualizar
    detener_servicio(&e).await;
    // ---- 0.4.2 actualizar
    actualizar::al_cerrar(
        poner,
        e.cerrado_bien.load(std::sync::atomic::Ordering::SeqCst),
    );
    // ---- fin 0.4.2 actualizar
    app.exit(0);
}

/// Detiene el servicio (con su respaldo) y espera a que suelte la base.
async fn detener_servicio(e: &Estado) {
    // Versión 3.1: si está exportando la copia completa, se deja sin terminar y se espera a que suelte.
    comandos_copia::dejar_exportar(e).await;
    let pendiente = e.servicio.lock().unwrap().take();
    if let Some((cerrar, tarea)) = pendiente {
        // Si ya se había caído, no hay a quién avisar (o queda anotado en `caido`): no es un cierre bien hecho.
        let avisado = cerrar.send("app cerrada").is_ok();
        let termino = tarea.await.is_ok();
        if avisado && termino && e.caido.lock().unwrap().is_none() {
            e.cerrado_bien
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

// ---------------------------------------------------------------- comandos de la pantalla

type Pedido<'a> = State<'a, Estado>;

/// Botón «Traer ahora»: el servicio revisa ya el correo y WhatsApp.
#[tauri::command(rename_all = "snake_case")]
fn traer_ahora(e: Pedido<'_>) -> R<()> {
    e.datos()?;
    e.ahora.notify_one();
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
fn config(e: Pedido<'_>) -> R<nucleo::config::Config> {
    // Versión 3.7: lo que hay en config.toml ahora (algunos ajustes se guardan sin reabrir la app).
    let d = e.datos()?;
    Ok(nucleo::config::Config::cargar(&d.carpeta.config()).unwrap_or_else(|_| d.config.clone()))
}

/// Guarda la configuración y reabre la app para que el servicio arranque con ella (si algo falla
/// después de guardar, igual se reabre: la app nunca queda sin servicio).
#[tauri::command(rename_all = "snake_case")]
async fn guardar_config(app: AppHandle, e: Pedido<'_>, config: nucleo::config::Config) -> R<()> {
    let d = e.datos()?;
    let amplio = datos::guardar_config(d, config)?;
    // 0.4.2 clave: se reabre solo con la clave ya escrita; no la vuelve a pedir. N.º 772: solo el BuildDesk que se
    // reabre, que hereda el valor en su variable (Tauri lo abre desde este proceso, con sus variables).
    match clave::reabrir_sin_pedir(d).await {
        // SAFETY: en Windows cambiar una variable del proceso es seguro también con otros hilos (lo dice la
        // documentación de `std::env::set_var`); BuildDesk solo corre en Windows.
        Ok(Some(valor)) => unsafe { std::env::set_var(clave::VARIABLE_REABRIR, valor) },
        Ok(None) => {}
        Err(error) => tracing::warn!("Clave: no se pudo anotar que se reabre sola: {error}"),
    }
    detener_servicio(&e).await;
    if amplio && let Err(error) = datos::releer_correo(d).await {
        tracing::error!("No se pudo volver a leer el historial del correo: {error}");
    }
    app.request_restart();
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
async fn inicio(e: Pedido<'_>) -> R<datos::Inicio> {
    datos::inicio(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
async fn correo(e: Pedido<'_>, id: String) -> R<datos::CorreoAbierto> {
    datos::correo(e.datos()?, &id).await
}

#[tauri::command(rename_all = "snake_case")]
async fn agregar_cuenta(e: Pedido<'_>, cuenta: datos::CuentaNueva) -> R<()> {
    datos::agregar_cuenta(e.datos()?, cuenta).await.map(drop)
}

#[derive(Clone, Serialize)]
struct CodigoMicrosoft {
    pagina: String,
    codigo: String,
}

/// Le muestra a la pantalla el código de Microsoft (evento `codigo-microsoft`) y espera el inicio de sesión.
#[tauri::command(rename_all = "snake_case")]
async fn agregar_microsoft(
    app: AppHandle,
    e: Pedido<'_>,
    direccion: String,
    contrato: Option<String>,
) -> R<()> {
    datos::agregar_microsoft(e.datos()?, &direccion, contrato.as_deref(), |c| {
        let _ = app.emit(
            "codigo-microsoft",
            CodigoMicrosoft {
                pagina: c.verification_uri.clone(),
                codigo: c.user_code.clone(),
            },
        );
    })
    .await
    .map(drop)
}

/// Paso 4.3d: una cuenta de Microsoft vuelve a iniciar sesión para dar el permiso de enviar (se puede dar con el
/// envío apagado: solo es el permiso; nada sale hasta prenderlo).
#[tauri::command(rename_all = "snake_case")]
async fn autorizar_envio(app: AppHandle, e: Pedido<'_>, cuenta_id: String) -> R<()> {
    datos::autorizar_envio(e.datos()?, &cuenta_id, |c| {
        let _ = app.emit(
            "codigo-microsoft",
            CodigoMicrosoft {
                pagina: c.verification_uri.clone(),
                codigo: c.user_code.clone(),
            },
        );
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
async fn enviar_whatsapp(
    e: Pedido<'_>,
    chat_id: String,
    mensaje: String,
    desde: Option<String>,
) -> R<()> {
    datos::enviar_whatsapp(e.datos()?, &e.motor, &chat_id, &mensaje, desde.as_deref()).await
}

/// Lo enviado entra al Tablero en la revisión que se pide aquí mismo (desde Enviados).
#[tauri::command(rename_all = "snake_case")]
async fn enviar_correo(
    e: Pedido<'_>,
    cuenta_id: String,
    borrador: correo::envio::Borrador,
    responde_a: Option<String>,
) -> R<correo::envio::Enviado> {
    let r = datos::enviar_correo(e.datos()?, &cuenta_id, &borrador, responde_a.as_deref()).await?;
    e.ahora.notify_one();
    Ok(r)
}

#[tauri::command(rename_all = "snake_case")]
async fn para_responder(e: Pedido<'_>, id: String) -> R<tablero::envio::ParaResponder> {
    datos::para_responder(e.datos()?, &id).await
}

#[tauri::command(rename_all = "snake_case")]
async fn con_respuesta(e: Pedido<'_>) -> R<Vec<tablero::envio::ConRespuesta>> {
    datos::con_respuesta(e.datos()?).await
}

/// Versión 3.7 (n.º 468): lo que hoy sale solo, y apagarlo chat por chat.
#[tauri::command(rename_all = "snake_case")]
async fn sale_solo(e: Pedido<'_>) -> R<Vec<datos::SaleSolo>> {
    datos::sale_solo(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
async fn apagar_sale_solo(e: Pedido<'_>, chat_id: String, que: String) -> R<()> {
    datos::apagar_sale_solo(e.datos()?, &chat_id, &que).await
}

#[tauri::command(rename_all = "snake_case")]
async fn respuesta_auto(e: Pedido<'_>, chat_id: String) -> R<Option<String>> {
    datos::respuesta_auto(e.datos()?, &chat_id).await
}

#[tauri::command(rename_all = "snake_case")]
async fn poner_respuesta_auto(e: Pedido<'_>, chat_id: String, texto: String) -> R<()> {
    datos::poner_respuesta_auto(e.datos()?, &chat_id, &texto).await
}

#[tauri::command(rename_all = "snake_case")]
async fn panel_claude(e: Pedido<'_>, chat_id: String) -> R<datos::PanelClaude> {
    datos::panel_claude(e.datos()?, &chat_id).await
}

#[tauri::command(rename_all = "snake_case")]
async fn poner_nota_claude(
    e: Pedido<'_>,
    chat_id: String,
    como_hablo: String,
    que_contar: String,
) -> R<()> {
    datos::poner_nota_claude(e.datos()?, &chat_id, &como_hablo, &que_contar).await
}

#[tauri::command(rename_all = "snake_case")]
async fn revisar_alertas(e: Pedido<'_>, chat_id: String) -> R<()> {
    datos::revisar_alertas(e.datos()?, &chat_id).await
}

#[tauri::command(rename_all = "snake_case")]
async fn claude_programa(e: Pedido<'_>) -> R<String> {
    datos::claude_programa(e.datos()?)
}

/// «Buscar Claude Code…»: el usuario escoge el archivo y se prueba con `--version` antes de guardarlo (la pantalla
/// lo guarda en la configuración).
#[tauri::command(rename_all = "snake_case")]
async fn buscar_claude() -> R<Option<(String, String)>> {
    #[cfg(windows)]
    {
        let Some(ruta) = tauri::async_runtime::spawn_blocking(elegir::archivo_claude)
            .await
            .map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        let programa =
            tablero::asistente::desde_archivo(&ruta, std::env::var_os("PATH").as_deref());
        let version = tablero::asistente::version(&programa)
            .await
            .map_err(|e| format!("Ese archivo no respondió como Claude Code: {e:#}"))?;
        Ok(Some((ruta.display().to_string(), version)))
    }
    #[cfg(not(windows))]
    Err("solo en Windows".into())
}

#[tauri::command(rename_all = "snake_case")]
async fn regla_claude(e: Pedido<'_>, chat_id: String) -> R<tablero::asistente::ReglaDeChat> {
    datos::regla_claude(e.datos()?, &chat_id).await
}

#[tauri::command(rename_all = "snake_case")]
async fn poner_regla_claude(
    e: Pedido<'_>,
    chat_id: String,
    instruccion: String,
    limite_dia: i64,
    activa: bool,
) -> R<()> {
    datos::poner_regla_claude(e.datos()?, &chat_id, &instruccion, limite_dia, activa).await
}

#[tauri::command(rename_all = "snake_case")]
async fn contratos(e: Pedido<'_>) -> R<Vec<nucleo::contratos::Contrato>> {
    datos::contratos(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
async fn agregar_contrato(e: Pedido<'_>, codigo: String, nombre: String, lado: String) -> R<()> {
    datos::agregar_contrato(e.datos()?, &codigo, &nombre, &lado)
        .await
        .map(drop)
}

#[tauri::command(rename_all = "snake_case")]
async fn chats(
    e: Pedido<'_>,
    marca: Option<String>,
    etiqueta: Option<String>,
) -> R<Vec<whatsapp::chats::FilaChat>> {
    datos::chats(e.datos()?, marca.as_deref(), etiqueta.as_deref()).await
}

/// Pide un archivo «a pedido» y despierta al servicio para que lo baje ya.
#[tauri::command(rename_all = "snake_case")]
async fn pedir_archivo(e: Pedido<'_>, adjunto_id: String) -> R<()> {
    datos::pedir_archivo(e.datos()?, &adjunto_id).await?;
    e.ahora.notify_one();
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
async fn ficha_persona(
    e: Pedido<'_>,
    id: Option<String>,
    canal: Option<String>,
    quien: Option<String>,
) -> R<nucleo::personas::Ficha> {
    datos::ficha_persona(
        e.datos()?,
        id.as_deref(),
        canal.as_deref(),
        quien.as_deref(),
    )
    .await
}

#[tauri::command(rename_all = "snake_case")]
async fn guardar_persona(
    e: Pedido<'_>,
    id: String,
    de: Option<(String, String)>,
    nombre: String,
    equipo: bool,
    nota: Option<String>,
) -> R<String> {
    let de = de.as_ref().map(|(c, q)| (c.as_str(), q.as_str()));
    datos::guardar_persona(e.datos()?, &id, de, &nombre, equipo, nota.as_deref()).await
}

#[tauri::command(rename_all = "snake_case")]
async fn juntar_persona(
    e: Pedido<'_>,
    id: String,
    de: Option<(String, String)>,
    canal: String,
    quien: String,
) -> R<String> {
    let de = de.as_ref().map(|(c, q)| (c.as_str(), q.as_str()));
    datos::juntar_persona(e.datos()?, &id, de, &canal, &quien).await
}

#[tauri::command(rename_all = "snake_case")]
async fn separar_contacto(e: Pedido<'_>, canal: String, quien: String) -> R<()> {
    datos::separar_contacto(e.datos()?, &canal, &quien).await
}

#[tauri::command(rename_all = "snake_case")]
async fn equipo(e: Pedido<'_>) -> R<Vec<nucleo::personas::DelEquipo>> {
    datos::equipo(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
async fn nuevo_del_equipo(e: Pedido<'_>, nombre: String) -> R<String> {
    datos::nuevo_del_equipo(e.datos()?, &nombre).await
}

#[tauri::command(rename_all = "snake_case")]
async fn asignar_correo(e: Pedido<'_>, id: String, persona: Option<String>) -> R<()> {
    datos::asignar_correo(e.datos()?, &id, persona.as_deref()).await
}

#[tauri::command(rename_all = "snake_case")]
async fn nota_correo(e: Pedido<'_>, id: String, nota: String) -> R<()> {
    datos::nota_correo(e.datos()?, &id, &nota).await
}

#[tauri::command(rename_all = "snake_case")]
async fn preguntas(e: Pedido<'_>) -> R<Vec<correo::pendientes::DeRemitente>> {
    datos::preguntas(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
async fn responder_contrato(
    e: Pedido<'_>,
    remitente: String,
    contrato: Option<String>,
    aprender: bool,
) -> R<usize> {
    datos::responder_contrato(e.datos()?, &remitente, contrato.as_deref(), aprender).await
}

#[tauri::command(rename_all = "snake_case")]
async fn contrato_correo(e: Pedido<'_>, id: String, contrato: Option<String>) -> R<()> {
    datos::contrato_correo(e.datos()?, &id, contrato.as_deref()).await
}

/// Versión 3.6 (hallazgo 14): algo raro que vio la pantalla (una sección que no existe) queda en el registro.
#[tauri::command(rename_all = "snake_case")]
fn anotar_pantalla(texto: String) {
    tracing::warn!("Pantalla: {}", datos::para_el_registro(&texto));
}

#[tauri::command(rename_all = "snake_case")]
async fn hecho_correo(e: Pedido<'_>, id: String, hecho: bool) -> R<u64> {
    datos::hecho_correo(e.datos()?, &id, hecho).await
}

#[tauri::command(rename_all = "snake_case")]
async fn exportar(e: Pedido<'_>, que: String) -> R<tablero::exportar::Exportado> {
    datos::exportar(e.datos()?, &que).await
}

#[tauri::command(rename_all = "snake_case")]
async fn vigilar_chat(e: Pedido<'_>, id: String, si: bool) -> R<()> {
    datos::vigilar_chat(e.datos()?, &id, si).await
}

#[tauri::command(rename_all = "snake_case")]
async fn propuestas(e: Pedido<'_>) -> R<Vec<tablero::propuestas::Propuesta>> {
    datos::propuestas(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
async fn resolver_propuesta(e: Pedido<'_>, id: String, aceptar: bool) -> R<()> {
    datos::resolver_propuesta(e.datos()?, &id, aceptar).await
}

#[tauri::command(rename_all = "snake_case")]
fn conector_claude() -> R<String> {
    datos::conector_claude()
}

#[tauri::command(rename_all = "snake_case")]
async fn etiquetas(e: Pedido<'_>) -> R<Vec<nucleo::etiquetas::Etiqueta>> {
    datos::etiquetas(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
async fn crear_etiqueta(e: Pedido<'_>, nombre: String) -> R<String> {
    datos::crear_etiqueta(e.datos()?, &nombre).await
}

#[tauri::command(rename_all = "snake_case")]
async fn borrar_etiqueta(e: Pedido<'_>, id: String) -> R<()> {
    datos::borrar_etiqueta(e.datos()?, &id).await
}

/// Versión 3.5 (n.º 400): las subetiquetas.
#[tauri::command(rename_all = "snake_case")]
async fn crear_subetiqueta(e: Pedido<'_>, madre_id: String, nombre: String) -> R<String> {
    datos::crear_subetiqueta(e.datos()?, &madre_id, &nombre).await
}

#[tauri::command(rename_all = "snake_case")]
async fn renombrar_etiqueta(e: Pedido<'_>, id: String, nombre: String) -> R<()> {
    datos::renombrar_etiqueta(e.datos()?, &id, &nombre).await
}

#[tauri::command(rename_all = "snake_case")]
async fn mover_etiqueta(e: Pedido<'_>, id: String, madre_id: Option<String>) -> R<()> {
    datos::mover_etiqueta(e.datos()?, &id, madre_id.as_deref()).await
}

#[tauri::command(rename_all = "snake_case")]
async fn reglas_etiqueta(e: Pedido<'_>) -> R<Vec<nucleo::etiquetas::ReglaEtiqueta>> {
    datos::reglas_etiqueta(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
async fn agregar_regla_etiqueta(
    e: Pedido<'_>,
    etiqueta_id: String,
    tipo: String,
    valor: String,
) -> R<u64> {
    datos::agregar_regla_etiqueta(e.datos()?, &etiqueta_id, &tipo, &valor).await
}

#[tauri::command(rename_all = "snake_case")]
async fn borrar_regla_etiqueta(e: Pedido<'_>, id: String) -> R<()> {
    datos::borrar_regla_etiqueta(e.datos()?, &id).await
}

#[tauri::command(rename_all = "snake_case")]
async fn etiquetar(
    e: Pedido<'_>,
    etiqueta_id: String,
    objeto_tipo: String,
    objeto_id: String,
    poner: bool,
) -> R<()> {
    datos::etiquetar(e.datos()?, &etiqueta_id, &objeto_tipo, &objeto_id, poner).await
}

#[tauri::command(rename_all = "snake_case")]
async fn reglas_contrato(e: Pedido<'_>) -> R<Vec<correo::cuentas::FilaRegla>> {
    datos::reglas_contrato(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
async fn agregar_regla_contrato(
    e: Pedido<'_>,
    tipo: String,
    valor: String,
    contrato: Option<String>,
    prioridad: Option<String>,
) -> R<()> {
    datos::agregar_regla_contrato(
        e.datos()?,
        &tipo,
        &valor,
        contrato.as_deref(),
        prioridad.as_deref(),
    )
    .await
}

#[tauri::command(rename_all = "snake_case")]
async fn quitar_regla_contrato(e: Pedido<'_>, id: String) -> R<()> {
    datos::quitar_regla_contrato(e.datos()?, &id).await
}

#[tauri::command(rename_all = "snake_case")]
async fn buscar(
    e: Pedido<'_>,
    texto: String,
    quien: Option<String>,
    limite: Option<i64>,
) -> R<Vec<nucleo::busqueda::Hallazgo>> {
    datos::buscar(e.datos()?, &texto, quien.as_deref(), limite).await
}

#[tauri::command(rename_all = "snake_case")]
async fn personas(e: Pedido<'_>) -> R<Vec<datos::Persona>> {
    datos::personas(e.datos()?).await
}

#[tauri::command(rename_all = "snake_case")]
async fn temas(e: Pedido<'_>) -> R<Vec<datos::Tema>> {
    datos::temas(e.datos()?).await
}

/// Recorre la carpeta de datos (miles de archivos): fuera del hilo de la ventana.
#[tauri::command(rename_all = "snake_case")]
async fn espacio(e: Pedido<'_>) -> R<datos::Espacio> {
    let d = e.datos()?.clone();
    tauri::async_runtime::spawn_blocking(move || datos::espacio(&d))
        .await
        .map_err(|e| e.to_string())
}

/// Los números de WhatsApp del motor propio: cómo va cada uno, con el QR si espera que lo vinculen.
#[tauri::command]
async fn motor_whatsapp(e: Pedido<'_>) -> R<Vec<datos::MotorVista>> {
    datos::motores(e.datos()?, &e.motor).await
}

#[tauri::command(rename_all = "snake_case")]
async fn historial_viejo(e: Pedido<'_>, chat_id: String) -> R<()> {
    datos::historial_viejo(e.datos()?, &e.motor, &chat_id).await
}

#[tauri::command(rename_all = "snake_case")]
async fn pedir_de_nuevo(e: Pedido<'_>, adjunto_id: String) -> R<()> {
    datos::pedir_de_nuevo(e.datos()?, &e.motor, &adjunto_id).await?;
    e.ahora.notify_one();
    Ok(())
}

#[tauri::command]
async fn agregar_numero(e: Pedido<'_>, nombre: String) -> R<()> {
    datos::agregar_numero(e.datos()?, &nombre).await
}

/// Paso 4.5b: «Volver a vincular» (`borrar`) o «Volver a conectar» un número, sin quitarlo.
#[tauri::command]
async fn reiniciar_numero(e: Pedido<'_>, id: String, borrar: bool) -> R<()> {
    vincular::reiniciar_numero(e.datos()?, &e.motor, &id, borrar).await
}

/// Paso 4.5b: el código de 8 letras para vincular con el número de teléfono.
#[tauri::command]
async fn codigo_numero(e: Pedido<'_>, id: String, telefono: String) -> R<whatsapp::motor::Codigo> {
    e.datos()?;
    vincular::codigo_numero(&e.motor, &id, &telefono).await
}

#[tauri::command(rename_all = "snake_case")]
async fn mensajes(
    e: Pedido<'_>,
    chat_id: String,
    hasta: Option<String>,
) -> R<Vec<whatsapp::chats::FilaMensaje>> {
    datos::mensajes(e.datos()?, &chat_id, hasta.as_deref()).await
}

#[tauri::command(rename_all = "snake_case")]
async fn marcar(e: Pedido<'_>, canal_id: String, marca: String, contrato: Option<String>) -> R<()> {
    datos::marcar(e.datos()?, &canal_id, &marca, contrato.as_deref()).await
}

/// La ruta completa de un archivo guardado, para mostrar fotos en la pantalla.
#[tauri::command(rename_all = "snake_case")]
async fn ruta(e: Pedido<'_>, relativa: String) -> R<String> {
    Ok(datos::archivo(e.datos()?, &relativa)?.display().to_string())
}

/// Abre un archivo guardado con su programa (PDF, foto, .eml) o el correo en Outlook web o Gmail.
/// Aparte de la ventana: Windows puede tardar en abrir el programa y la ventana no debe trabarse (punto 17).
#[tauri::command(rename_all = "snake_case")]
async fn abrir(e: Pedido<'_>, relativa: Option<String>, enlace: Option<String>) -> R<()> {
    let destino = match (relativa, enlace) {
        (Some(r), _) => {
            let ruta = datos::archivo(e.datos()?, &r)?;
            // Versión 3.6 (hallazgo 5): lo que mandó otra persona se abre con la marca de internet (por si se guardó
            // antes de esta versión o la perdió); si no se puede poner, se abre igual.
            if nucleo::carpeta::es_de_otros(&r) {
                nucleo::carpeta::marcar_de_internet(&ruta);
            }
            ruta.into_os_string()
        }
        (None, Some(u)) if u.starts_with("https://") => u.into(),
        _ => return Err("no hay nada que abrir".into()),
    };
    tauri::async_runtime::spawn_blocking(move || {
        // ShellExecute pide COM iniciado en el hilo que lo llama.
        // SAFETY: se inicia COM en este hilo de trabajo; si ya estaba, no pasa nada.
        let _ = unsafe {
            windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            )
        };
        abrir_con_windows(&destino)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Lo que hace Windows con doble clic: cada archivo con su programa, los enlaces con el navegador.
/// (No con `explorer`, que se confunde con las comas en el nombre del archivo.)
fn abrir_con_windows(destino: &std::ffi::OsStr) -> R<()> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};
    let nombre = destino.to_string_lossy().into_owned();
    let destino = HSTRING::from(destino);
    // SAFETY: las cadenas terminan en cero y viven mientras dura la llamada.
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &destino,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Windows devuelve un número mayor que 32 si pudo.
    if r.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!(
            "Windows no pudo abrirlo (¿hay un programa para este tipo de archivo?): {nombre}"
        ))
    }
}

#[cfg(test)]
mod pruebas_cierre {
    use super::*;

    /// N.º 771: cerrar la ventana mientras BuildDesk ya se cierra en orden (por ejemplo tras «Actualizar») solo espera:
    /// ni sale de una vez (cortaría el respaldo o el cambio de los programas) ni empieza otro cierre.
    #[test]
    fn cerrar_la_ventana_mientras_se_cierra_no_corta_el_cierre() {
        assert_eq!(al_cerrar_la_ventana(true, false), AlCerrarVentana::Esperar);
        assert_eq!(al_cerrar_la_ventana(true, true), AlCerrarVentana::Esperar);
        assert_eq!(
            al_cerrar_la_ventana(false, true),
            AlCerrarVentana::CerrarEnOrden
        );
        assert_eq!(al_cerrar_la_ventana(false, false), AlCerrarVentana::Salir);
        // `cerrar` prende la marca antes que nada y una segunda llamada no hace nada.
        let main = include_str!("main.rs");
        let cuerpo = &main[main.find("async fn cerrar(app: AppHandle) {").unwrap()..];
        assert!(
            cuerpo
                .trim_start_matches("async fn cerrar(app: AppHandle) {")
                .trim_start()
                .starts_with("if CERRANDO_APP.swap(true, Ordering::SeqCst) {\n        return;")
        );
    }
}
