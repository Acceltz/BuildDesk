//! Turnos de WhatsApp: una revisión a la vez, cada pocos segundos (lee el buzón del motor, es barato) y además
//! apenas el motor recibe algo; si algo falla, se espera más (1, 2, 4… minutos hasta una hora) y el error se anota
//! una sola vez, no en cada vuelta. Y, una sola vez al arrancar, lo que faltaba del conector viejo (paso 4.5h).

use std::sync::Arc;

use correo::sincronizar::espera;
use nucleo::base::SqlitePool;
use nucleo::carpeta::Carpeta;
use nucleo::config::Config;
use std::collections::HashMap;
use tokio::task::{JoinError, JoinSet};
use tokio::time::Instant;
use tracing::{error, info};

use whatsapp::cuentas;
use whatsapp::motor::{Buzon, Motor, Panel};
use whatsapp::sincronizar::{Destino, Opciones, Resumen, revisar_con};

use std::time::Duration;

/// Tiempo entre revisiones cuando todo va bien: casi en tiempo real.
const CADA: Duration = Duration::from_secs(10);

pub struct Turnos {
    proxima: Instant,
    errores: i64,
    ultimo_error: Option<String>,
    /// Versión 0.3.6 (n.º 422): las fallas de la última línea del registro (no repetir la misma cuenta en cada
    /// vuelta).
    fallas_dichas: (usize, usize),
    pub tareas: JoinSet<whatsapp::Resultado<Resumen>>,
}

impl Default for Turnos {
    fn default() -> Self {
        Self {
            proxima: Instant::now(),
            errores: 0,
            ultimo_error: None,
            fallas_dichas: (0, 0),
            tareas: JoinSet::new(),
        }
    }
}

/// Una revisión completa del buzón del motor. `Ok(None)` si WhatsApp está apagado (sin el motor).
pub async fn una_revision(
    pool: &SqlitePool,
    carpeta: &Carpeta,
    config: &Config,
    buzon: Option<Buzon>,
) -> whatsapp::Resultado<Option<Resumen>> {
    let destino = Destino {
        pool,
        datos: carpeta,
        org: &config.organizacion.id,
    };
    if !config.whatsapp.motor {
        return Ok(None);
    }
    let mut buzon = buzon.unwrap_or_else(|| {
        Buzon::nuevo(pool.clone(), config.organizacion.id.clone(), Arc::default())
    });
    // Versión 3.7: «Bajar archivos solos» se cambia en la app sin reabrirla: se lee del archivo en cada vuelta (es
    // chico); si no se puede leer, vale el de cuando arrancó el servicio.
    let opciones = Opciones {
        bajar_solos: Config::cargar(&carpeta.config())
            .map(|c| c.whatsapp.bajar_archivos)
            .unwrap_or(config.whatsapp.bajar_archivos),
    };
    revisar_con(&destino, &mut buzon, opciones).await.map(Some)
}

/// Paso 4.5h: lo que faltaba del conector viejo, una sola vez (ver `whatsapp::conector_viejo`). Si no se puede, se
/// anota (sin el texto de ningún mensaje) y se intenta la próxima vez que arranque el servicio.
pub async fn conector_viejo(pool: &SqlitePool, carpeta: &Carpeta, org: &str) {
    let destino = Destino {
        pool,
        datos: carpeta,
        org,
    };
    if let Err(e) = whatsapp::conector_viejo::al_arrancar(&destino).await {
        error!(
            "WhatsApp: no se pudo traer lo que faltaba del conector viejo (se intenta la próxima vez): {e}"
        );
    }
}

/// Los motores corriendo, uno por número de WhatsApp (tabla `wa_cuentas`). Se ponen al día solos: un número
/// agregado en Configuración arranca (y muestra su QR) en segundos; uno quitado se cierra y se borra su sesión.
#[derive(Default)]
pub struct Motores {
    corriendo: HashMap<String, Motor>,
    /// Los que no pudieron arrancar: se reintenta en un rato, y el error se anota una vez.
    fallidos: HashMap<String, (Instant, String)>,
}

impl Motores {
    pub async fn al_dia(
        &mut self,
        pool: &SqlitePool,
        carpeta: &Carpeta,
        buzon: &Buzon,
        org: &str,
        panel: &Panel,
    ) {
        let numeros = match cuentas::lista(pool, org).await {
            Ok(n) => n,
            Err(e) => {
                error!("WhatsApp: no se pudo leer la lista de números: {e}");
                return;
            }
        };
        self.pedidos(carpeta, panel).await;
        for n in &numeros {
            if self.corriendo.contains_key(&n.id)
                || self
                    .fallidos
                    .get(&n.id)
                    .is_some_and(|(cuando, _)| Instant::now() < *cuando)
            {
                continue;
            }
            match Motor::arrancar(carpeta, buzon, &n.id).await {
                Ok(m) => {
                    info!("WhatsApp: motor de «{}» arrancado", n.nombre);
                    self.fallidos.remove(&n.id);
                    self.corriendo.insert(n.id.clone(), m);
                }
                Err(e) => {
                    let texto = e.to_string();
                    if self.fallidos.get(&n.id).map(|(_, t)| t) != Some(&texto) {
                        error!("WhatsApp: el motor de «{}» no arrancó: {texto}", n.nombre);
                    }
                    self.fallidos.insert(
                        n.id.clone(),
                        (Instant::now() + Duration::from_secs(60), texto),
                    );
                }
            }
        }
        // Los quitados, estuvieran corriendo o no (uno que no arrancó también tiene su sesión).
        let quitados: Vec<String> = self
            .corriendo
            .keys()
            .chain(self.fallidos.keys())
            .filter(|id| !numeros.iter().any(|n| &n.id == *id))
            .cloned()
            .collect();
        for id in quitados {
            if let Some(m) = self.corriendo.remove(&id) {
                m.cerrar().await;
            }
            self.fallidos.remove(&id);
            panel.olvidar(&id);
            if let Err(e) = borrar_sesion(carpeta, &id).await {
                error!("WhatsApp: no se pudo borrar la sesión de un número quitado: {e}");
            }
            info!("WhatsApp: número quitado; se cerró su motor y se borró su sesión");
        }
    }

    /// Paso 4.5b: «Volver a vincular» (sin su sesión: sale un QR nuevo) o «Volver a conectar». Lo guardado se
    /// queda. El motor cerrado arranca otra vez en esta misma vuelta.
    async fn pedidos(&mut self, carpeta: &Carpeta, panel: &Panel) {
        for (id, borrar) in panel.tomar_pedidos() {
            if let Some(m) = self.corriendo.remove(&id) {
                m.cerrar().await;
            }
            self.fallidos.remove(&id);
            if !borrar {
                continue;
            }
            match borrar_sesion(carpeta, &id).await {
                Ok(()) => {
                    info!("WhatsApp: se borró la sesión de un número para volver a vincularlo")
                }
                // Con la sesión vieja no se arranca: se quedaría con ella.
                Err(e) => {
                    error!("WhatsApp: no se pudo borrar la sesión de un número: {e}");
                    panel.sesion_no_borrada(&id);
                    self.fallidos.insert(
                        id,
                        (Instant::now() + Duration::from_secs(365 * 24 * 3600), e),
                    );
                }
            }
        }
    }

    /// Cierra el motor de un número (o todos, con `None`) antes de borrarlo, sin borrar su sesión (la borra quien
    /// borra, si el borrado sale bien). Mientras el número siga en la base, `al_dia` lo vuelve a arrancar.
    pub async fn parar(&mut self, id: Option<&str>, panel: &Panel) {
        let ids: Vec<String> = self
            .corriendo
            .keys()
            .chain(self.fallidos.keys())
            .filter(|x| id.is_none_or(|id| id == x.as_str()))
            .cloned()
            .collect();
        for x in ids {
            if let Some(m) = self.corriendo.remove(&x) {
                m.cerrar().await;
            }
            self.fallidos.remove(&x);
            panel.olvidar(&x);
        }
    }

    pub async fn cerrar(self) {
        for (_, m) in self.corriendo {
            m.cerrar().await;
        }
    }
}

/// Borra la sesión de un número (sus llaves); lo que ya llegó sigue en la base. El motor recién cerrado puede
/// tener todavía el archivo abierto (Windows no deja borrarlo): se insiste unos segundos.
async fn borrar_sesion(carpeta: &Carpeta, cuenta_id: &str) -> Result<(), String> {
    let ruta = whatsapp::motor::sesion(carpeta, cuenta_id);
    for extra in ["", "-wal", "-shm"] {
        let archivo = format!("{}{extra}", ruta.display());
        let mut intento = 0;
        loop {
            match std::fs::remove_file(&archivo) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    if intento == 10 {
                        return Err(e.to_string());
                    }
                    intento += 1;
                    tokio::time::sleep(Duration::from_millis(300)).await;
                }
                _ => break,
            }
        }
    }
    Ok(())
}

impl Turnos {
    pub fn lanzar(
        &mut self,
        pool: &SqlitePool,
        carpeta: &Carpeta,
        config: &Arc<Config>,
        buzon: Option<Buzon>,
    ) {
        if !config.whatsapp.prendido() || !self.tareas.is_empty() || Instant::now() < self.proxima {
            return;
        }
        let (pool, carpeta, config) = (pool.clone(), carpeta.clone(), config.clone());
        self.tareas.spawn(async move {
            una_revision(&pool, &carpeta, &config, buzon)
                .await
                .map(Option::unwrap_or_default)
        });
    }

    /// Corta la revisión que esté leyendo (antes de borrar un número): la próxima vuelta empieza otra (cada lote se
    /// guarda con su cursor).
    pub async fn parar(&mut self) {
        self.tareas.abort_all();
        while self.tareas.join_next().await.is_some() {}
        self.proxima = Instant::now();
    }

    /// «Traer ahora»: la próxima revisión es ya (si hay una leyendo, sigue esa).
    pub fn ya(&mut self) {
        self.proxima = Instant::now();
    }

    /// Una revisión terminó: cuándo toca la próxima. Devuelve si trajo algo nuevo.
    pub fn terminada(&mut self, hecha: Result<whatsapp::Resultado<Resumen>, JoinError>) -> bool {
        let resultado =
            hecha.unwrap_or_else(|e| Err(whatsapp::Error::Datos(format!("falla interna: {e}"))));
        let nuevo = match resultado {
            Ok(r) => {
                if self.ultimo_error.take().is_some() {
                    info!("WhatsApp: volvió a andar");
                }
                self.errores = 0;
                // Una vuelta que solo tuvo las mismas fallas que la anterior no se repite en el registro.
                let fallas = (r.adjuntos_fallidos, r.adjuntos_vencidos);
                if r.trajo_algo() || (fallas != (0, 0) && fallas != self.fallas_dichas) {
                    info!("WhatsApp: {}", r.texto());
                    self.fallas_dichas = fallas;
                }
                r.trajo_algo()
            }
            Err(e) => {
                self.errores += 1;
                let texto = e.to_string();
                if self.ultimo_error.as_deref() != Some(texto.as_str()) {
                    error!("WhatsApp: {texto}");
                    self.ultimo_error = Some(texto);
                }
                false
            }
        };
        self.proxima = Instant::now()
            + match self.errores {
                0 => CADA,
                n => espera(n, 1),
            };
        nuevo
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn apagado() -> Result<whatsapp::Resultado<Resumen>, JoinError> {
        Ok(Err(whatsapp::Error::Canal("apagado".into())))
    }

    #[tokio::test]
    async fn volver_a_vincular_borra_solo_la_sesion_de_ese_numero() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let panel = Panel::default();
        let sesiones = ["n1", "n2"].map(|n| whatsapp::motor::sesion(&carpeta, n));
        std::fs::create_dir_all(sesiones[0].parent().unwrap()).unwrap();
        for s in &sesiones {
            std::fs::write(s, b"llaves de mentira").unwrap();
        }
        let mut m = Motores::default();
        m.fallidos.insert(
            "n1".into(),
            (Instant::now() + CADA * 6, "no arrancó".into()),
        );
        // «Volver a conectar» no borra nada; «Volver a vincular» borra solo la de ese número.
        panel.pedir_reinicio("n2", false);
        panel.pedir_reinicio("n1", true);
        assert_eq!(panel.tablilla("n1").situacion().fase, "arrancando");
        m.pedidos(&carpeta, &panel).await;
        assert!(!sesiones[0].exists() && sesiones[1].exists());
        assert!(m.fallidos.is_empty(), "arranca ya, sin esperar el minuto");
        assert!(panel.tomar_pedidos().is_empty());
        // Si no se puede borrar (aquí: es una carpeta), no arranca con la vieja y la pantalla lo dice.
        std::fs::create_dir_all(&sesiones[0]).unwrap();
        panel.pedir_reinicio("n1", true);
        m.pedidos(&carpeta, &panel).await;
        assert!(m.fallidos.contains_key("n1"));
        let s = panel.tablilla("n1").situacion();
        assert!(s.detalle.unwrap().contains("cierre y abra"));
        std::fs::remove_dir(&sesiones[0]).unwrap();
    }

    #[test]
    fn si_whatsapp_no_contesta_espera_mas_y_avisa_una_vez() {
        let mut t = Turnos::default();
        t.terminada(apagado());
        t.terminada(apagado());
        assert_eq!(t.errores, 2);
        let espera = t.proxima - Instant::now();
        assert!(
            espera > Duration::from_secs(100) && espera <= Duration::from_secs(120),
            "{espera:?}"
        );
        assert!(t.ultimo_error.as_deref().unwrap().contains("apagado"));

        assert!(!t.terminada(Ok(Ok(Resumen::default()))), "nada nuevo");
        assert_eq!((t.errores, t.ultimo_error.is_none()), (0, true));
        assert!(t.proxima - Instant::now() <= CADA);

        let llego = Resumen {
            mensajes: 2,
            ..Resumen::default()
        };
        assert!(
            t.terminada(Ok(Ok(llego))),
            "algo nuevo: la pantalla se pone al día"
        );
        t.ya();
        assert!(
            t.proxima <= Instant::now(),
            "«traer ahora» no espera el turno"
        );
    }

    /// Versión 0.3.6 (n.º 422): la misma cuenta de fallas no se repite en el registro en cada vuelta.
    #[test]
    fn la_misma_cuenta_de_fallas_no_se_repite() {
        let mut t = Turnos::default();
        let vencidos = Resumen {
            adjuntos_vencidos: 28,
            ..Resumen::default()
        };
        assert_eq!(
            vencidos.texto(),
            "0 chats nuevos, 0 mensajes, 0 archivos (28 ya no están en WhatsApp)"
        );
        assert!(
            !t.terminada(Ok(Ok(vencidos))),
            "solo fallas no es nada nuevo"
        );
        assert_eq!(t.fallas_dichas, (0, 28), "la primera vez se dice");
        t.fallas_dichas = (9, 9);
        t.terminada(Ok(Ok(vencidos)));
        assert_eq!(t.fallas_dichas, (0, 28), "si cambia, se dice otra vez");
        // Igual: no se vuelve a decir (la marca no cambia porque no se escribió nada).
        t.terminada(Ok(Ok(vencidos)));
        assert_eq!(t.fallas_dichas, (0, 28));
        let uno = Resumen {
            mensajes: 1,
            adjuntos_fallidos: 1,
            ..Resumen::default()
        };
        assert_eq!(
            uno.texto(),
            "0 chats nuevos, 1 mensajes, 0 archivos (1 no se pudieron bajar)"
        );
    }
}
