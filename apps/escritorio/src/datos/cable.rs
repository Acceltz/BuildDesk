//! WhatsApp → «Traer historial del celular por cable» (paso 4.6d, mitad «cable»): conectar el celular Android por
//! USB, dentro del programa (`whatsapp::cable`). Mientras el cajón está abierto la pantalla pregunta cada segundo
//! cómo va (`estado`): buscando, esperando que acepte en el celular, conectado (con su modelo y si está la copia
//! cifrada), o el error en español. La otra mitad (abrir la copia y escoger los chats) pide el celular conectado
//! con [`celular`].

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use whatsapp::cable::{self, Avance, Cable, Copia, Falla, Fase};
use whatsapp::celular::Celular;

use super::{Datos, R};

/// Cuánto se busca el celular antes de rendirse (el usuario vuelve a tocar «Buscar»).
const BUSCAR_HASTA: Duration = Duration::from_secs(10 * 60);
/// Cada cuánto se vuelve a mirar si ya conectó el cable.
const OTRA_VEZ: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Conexion {
    /// Cada búsqueda tiene su número: «Desconectar» o una búsqueda nueva dejan sin efecto la anterior.
    vuelta: u64,
    buscando: bool,
    fase: Option<Fase>,
    error: Option<String>,
    cable: Option<Cable>,
    copia: Option<Copia>,
    avance: Option<Avance>,
}

type Puesto = Arc<Mutex<Conexion>>;

/// La conexión de la app (una sola: un celular a la vez).
static PUESTO: LazyLock<Puesto> = LazyLock::new(Puesto::default);

fn tomar(p: &Puesto) -> std::sync::MutexGuard<'_, Conexion> {
    p.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lo que muestra la pantalla.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EstadoCable {
    /// quieto, buscando, esperando o conectado.
    pub fase: &'static str,
    pub modelo: Option<String>,
    pub error: Option<String>,
    /// Lo que hay de la copia de WhatsApp en el celular (solo conectado).
    pub copia: Option<Copia>,
    /// Lo que se está trayendo ahora, si algo.
    pub avance: Option<Avance>,
}

/// Dónde se guarda la llave de este PC para el celular (dentro de datos\, fuera de los respaldos y del repositorio).
pub fn carpeta_llave(datos: &Path) -> PathBuf {
    datos.join("whatsapp").join("cable")
}

/// «Buscar el celular»: empieza a buscar (si no está buscando ya o conectado) y dice cómo va.
pub fn buscar(d: &Datos) -> EstadoCable {
    let llaves = carpeta_llave(d.carpeta.raiz());
    buscar_con(&PUESTO, move |fase| {
        let llaves = llaves.clone();
        async move { cable::conectar(&llaves, &*fase).await }
    })
}

/// Cómo va.
pub fn estado() -> EstadoCable {
    estado_de(&PUESTO)
}

/// «Desconectar» (o cerrar el cajón): suelta el celular y detiene la búsqueda.
pub fn soltar() {
    soltar_de(&PUESTO);
}

/// «Revisar otra vez» la copia (después de hacer una copia nueva en WhatsApp).
pub async fn revisar_copia() -> R<EstadoCable> {
    revisar_de(&PUESTO).await
}

/// **Para la otra mitad del 4.6d**: el celular conectado por cable, para listar y traer la copia y sus archivos.
/// Sus métodos bloquean: llamarlos dentro de `spawn_blocking`. El avance de `traer` se ve en este mismo cajón.
#[allow(dead_code)] // la llama la otra mitad del 4.6d (abrir la copia y escoger los chats) al juntar
pub fn celular() -> R<Box<dyn Celular>> {
    celular_de(&PUESTO)
}

/// El paso a paso de la búsqueda; `conectar` es `whatsapp::cable::conectar` (en las pruebas, uno de mentira).
fn buscar_con<F, Fut>(p: &Puesto, conectar: F) -> EstadoCable
where
    F: Fn(Arc<dyn Fn(Fase) + Send + Sync>) -> Fut + Send + 'static,
    Fut: Future<Output = Result<Cable, Falla>> + Send,
{
    {
        let mut c = tomar(p);
        let conectado = c.cable.as_ref().is_some_and(Cable::vivo);
        if c.buscando || conectado {
            drop(c);
            return estado_de(p);
        }
        c.vuelta += 1;
        c.buscando = true;
        c.cable = None;
        c.copia = None;
        c.avance = None;
        c.error = None;
        c.fase = Some(Fase::Buscando);
    }
    let vuelta = tomar(p).vuelta;
    let puesto = p.clone();
    tokio::spawn(async move {
        let empezo = Instant::now();
        let vigente = |c: &Conexion| c.vuelta == vuelta;
        loop {
            if !vigente(&tomar(&puesto)) {
                return;
            }
            let p2 = puesto.clone();
            let fase: Arc<dyn Fn(Fase) + Send + Sync> = Arc::new(move |f| {
                let mut c = tomar(&p2);
                if c.vuelta == vuelta {
                    c.fase = Some(f);
                }
            });
            let hecho = conectar(fase).await;
            // Lo que sigue se decide con el candado tomado y se suelta antes de esperar (no cruza un `await`).
            let conectado = {
                let mut c = tomar(&puesto);
                if !vigente(&c) {
                    return; // la cancelaron (si alcanzó a conectar, el cable se suelta aquí)
                }
                match hecho {
                    Ok(cable) => {
                        let p3 = puesto.clone();
                        cable.al_avanzar(Some(Arc::new(move |a: &Avance| {
                            tomar(&p3).avance = Some(a.clone());
                        })));
                        c.fase = Some(Fase::Conectado {
                            modelo: cable.modelo().to_string(),
                        });
                        c.cable = Some(cable);
                        c.buscando = false;
                        c.error = None;
                        true
                    }
                    Err(f @ (Falla::SinCelular | Falla::SinPermiso))
                        if empezo.elapsed() < BUSCAR_HASTA =>
                    {
                        // Se sigue buscando; el aviso de no tener permiso sí se muestra (para que mire el celular).
                        c.error = matches!(f, Falla::SinPermiso).then(|| f.to_string());
                        c.fase = Some(Fase::Buscando);
                        false
                    }
                    Err(f) => {
                        let mut t = f.to_string();
                        if matches!(f, Falla::SinCelular | Falla::SinPermiso) {
                            t = format!(
                                "Se dejó de buscar después de 10 minutos. {t} Luego toque «Buscar el celular»."
                            );
                        }
                        c.error = Some(t);
                        c.fase = None;
                        c.buscando = false;
                        return;
                    }
                }
            };
            if conectado {
                let _ = revisar_de(&puesto).await;
                return;
            }
            tokio::time::sleep(OTRA_VEZ).await;
        }
    });
    estado_de(p)
}

fn estado_de(p: &Puesto) -> EstadoCable {
    let mut c = tomar(p);
    if c.cable.as_ref().is_some_and(|k| !k.vivo()) {
        c.cable = None;
        c.copia = None;
        c.fase = None;
        c.error = Some(
            "Se desconectó el celular (¿se soltó el cable?). Conéctelo otra vez y toque «Buscar el celular».".into(),
        );
    }
    let (fase, modelo) = match &c.fase {
        None => ("quieto", None),
        Some(Fase::Buscando) => ("buscando", None),
        Some(Fase::Esperando) => ("esperando", None),
        Some(Fase::Conectado { modelo }) => ("conectado", Some(modelo.clone())),
    };
    EstadoCable {
        fase,
        modelo,
        error: c.error.clone(),
        copia: c.copia.clone(),
        avance: c.avance.clone(),
    }
}

fn soltar_de(p: &Puesto) {
    let mut c = tomar(p);
    let vuelta = c.vuelta + 1;
    *c = Conexion {
        vuelta,
        ..Conexion::default()
    };
}

async fn revisar_de(p: &Puesto) -> R<EstadoCable> {
    let Some(cable) = tomar(p).cable.clone() else {
        return Err("Conecte primero el celular por cable.".into());
    };
    let copia = tokio::task::spawn_blocking(move || cable.copia())
        .await
        .map_err(|e| e.to_string())?;
    {
        let mut c = tomar(p);
        match copia {
            Ok(k) => {
                c.copia = Some(k);
                c.error = None;
            }
            Err(e) => {
                c.error = Some(format!(
                    "No se pudo mirar la copia de WhatsApp en el celular: {e}"
                ))
            }
        }
    }
    Ok(estado_de(p))
}

fn celular_de(p: &Puesto) -> R<Box<dyn Celular>> {
    match tomar(p).cable.clone() {
        Some(k) if k.vivo() => Ok(Box::new(k)),
        _ => Err(
            "Conecte primero el celular por cable (WhatsApp → «Traer del celular por cable»)."
                .into(),
        ),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    async fn esperar(p: &Puesto, hasta: impl Fn(&EstadoCable) -> bool) -> EstadoCable {
        for _ in 0..1000 {
            let e = estado_de(p);
            if hasta(&e) {
                return e;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("no llegó: {:?}", estado_de(p));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn busca_espera_conecta_y_entrega_el_celular() {
        let p = Puesto::default();
        assert_eq!(estado_de(&p).fase, "quieto");
        assert!(celular_de(&p).err().unwrap().contains("Conecte primero"));
        // Las dos primeras veces no hay celular; la tercera, pregunta y conecta.
        let veces = Arc::new(AtomicUsize::new(0));
        let v = veces.clone();
        let e = buscar_con(&p, move |fase| {
            let n = v.fetch_add(1, Ordering::SeqCst);
            async move {
                fase(Fase::Buscando);
                if n < 2 {
                    return Err(Falla::SinCelular);
                }
                fase(Fase::Esperando);
                fase(Fase::Conectado {
                    modelo: "Celular de prueba".into(),
                });
                Ok(cable::de_mentira(&[(
                    "Databases/msgstore.db.crypt15",
                    b"cifrada",
                )]))
            }
        });
        assert_eq!(e.fase, "buscando");
        let e = esperar(&p, |e| e.copia.is_some()).await;
        assert_eq!(veces.load(Ordering::SeqCst), 3);
        assert_eq!(
            (e.fase, e.modelo.as_deref(), e.error),
            ("conectado", Some("Celular de prueba"), None)
        );
        assert_eq!(e.copia.unwrap().cifrada.unwrap().tamano, 7);
        // Otra vez «Buscar» con el celular ya conectado: no vuelve a conectar.
        buscar_con(&p, |_| async {
            Err(Falla::Otra("no debía llamarse".into()))
        });
        assert_eq!(estado_de(&p).fase, "conectado");
        // La otra mitad lo pide y trae; el avance se ve aquí.
        let tmp = tempfile::tempdir().unwrap();
        let destino = tmp.path().join("msgstore.db.crypt15");
        let cel = celular_de(&p).unwrap();
        let d2 = destino.clone();
        tokio::task::spawn_blocking(move || cel.traer("Databases/msgstore.db.crypt15", &d2))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(std::fs::read(&destino).unwrap(), b"cifrada");
        let a = estado_de(&p).avance.unwrap();
        assert_eq!(
            (a.archivo.as_str(), a.hecho, a.total),
            ("Databases/msgstore.db.crypt15", 7, 7)
        );
        // Desconectar.
        soltar_de(&p);
        assert_eq!(estado_de(&p).fase, "quieto");
        assert!(celular_de(&p).is_err());
        assert!(revisar_de(&p).await.is_err());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn un_error_de_verdad_para_la_busqueda_y_desconectar_la_cancela() {
        let p = Puesto::default();
        buscar_con(&p, |_| async {
            Err(Falla::Otra("Otro programa está usando la conexión".into()))
        });
        let e = esperar(&p, |e| e.fase == "quieto").await;
        assert!(e.error.unwrap().contains("Otro programa"));
        // Sin permiso: sigue buscando y lo dice; «Desconectar» la detiene.
        buscar_con(&p, |_| async { Err(Falla::SinPermiso) });
        let e = esperar(&p, |e| e.error.is_some()).await;
        assert_eq!(e.fase, "buscando");
        assert!(e.error.unwrap().contains("Permitir"));
        soltar_de(&p);
        tokio::time::sleep(OTRA_VEZ + Duration::from_millis(300)).await;
        let e = estado_de(&p);
        assert_eq!(
            (e.fase, e.error),
            ("quieto", None),
            "la búsqueda vieja no vuelve a escribir"
        );
    }

    #[test]
    fn la_llave_queda_en_datos() {
        let d = Path::new("datos");
        assert_eq!(carpeta_llave(d), d.join("whatsapp").join("cable"));
    }
}
