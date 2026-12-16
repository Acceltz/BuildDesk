//! WhatsApp → «Abrir la copia del celular» (paso 4.6d, la mitad de la copia): el usuario escoge la carpeta WhatsApp
//! que copió del celular, escribe la clave de 64 dígitos (no se guarda en ningún lado), ve los chats de la copia y
//! escoge cuáles entran. Se guardan por detrás, con su avance en pantalla, y se pueden detener y seguir. Todo el
//! trabajo está en `whatsapp::copia`; aquí solo el estado de la pantalla (la copia abierta y cómo va).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use serde::Serialize;
use whatsapp::celular::{Carpeta, Celular};
use whatsapp::cifrado::Clave;
use whatsapp::copia::{self, Avance, ChatCopia, Copia, Pedido, Totales};
use whatsapp::sincronizar::Destino;
use zeroize::Zeroize;

use super::{Datos, R, texto};

/// La copia abierta y de qué celular salió.
struct Abierta {
    copia: Arc<Copia>,
    celular: Arc<dyn Celular>,
    numero: Option<String>,
}

/// Lo de la pantalla: una copia abierta a la vez y cómo va lo que se está guardando.
pub struct Estado {
    /// Dónde va la base descifrada mientras la copia está abierta (se borra al cerrarla).
    temporal: PathBuf,
    abierta: tokio::sync::Mutex<Option<Abierta>>,
    avance: Mutex<Avance>,
    parar: AtomicBool,
    trabajando: AtomicBool,
}

impl Estado {
    pub fn en(temporal: PathBuf) -> Estado {
        Estado {
            temporal,
            abierta: tokio::sync::Mutex::new(None),
            avance: Mutex::new(Avance::default()),
            parar: AtomicBool::new(false),
            trabajando: AtomicBool::new(false),
        }
    }
}

/// Donde se abre la copia: la carpeta temporal del proceso, que `main` ya cambió a `datos\temporal` (nunca la de
/// Windows, pedido del 2026-12-16).
fn temporal_del_pc() -> PathBuf {
    std::env::temp_dir().join("tablero-copia-celular")
}

/// El de la app.
pub static ESTADO: LazyLock<Estado> = LazyLock::new(|| Estado::en(temporal_del_pc()));

/// Al abrir la app: lo que haya quedado de una copia abierta cuando se cerró la app.
pub fn limpiar_restos() {
    copia::limpiar_restos(&temporal_del_pc());
}

fn destino(d: &Datos) -> Destino<'_> {
    Destino {
        pool: &d.pool,
        datos: &d.carpeta,
        org: d.org(),
    }
}

/// La carpeta WhatsApp a partir del archivo que escogió el usuario (`…\WhatsApp\Databases\msgstore.db.crypt15`).
pub fn carpeta_de(archivo: &Path) -> PathBuf {
    let dir = archivo.parent().unwrap_or(archivo);
    if dir
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("Databases"))
    {
        dir.parent().unwrap_or(dir).to_path_buf()
    } else {
        dir.to_path_buf()
    }
}

/// Lo que se ve al abrir la copia.
#[derive(Debug, Serialize)]
pub struct Vista {
    pub archivo: String,
    /// El número propio en que quedan los chats.
    pub numero: Option<String>,
    pub chats: Vec<ChatCopia>,
}

/// El número propio: el escogido (debe ser uno de los vinculados) o, si hay uno solo, ese.
async fn numero_propio(d: &Datos, escogido: Option<String>) -> R<Option<String>> {
    let vinculados: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT numero FROM wa_cuentas WHERE organizacion_id = ? AND numero IS NOT NULL ORDER BY numero",
    )
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)?;
    match escogido
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
    {
        Some(n) if vinculados.contains(&n) => Ok(Some(n)),
        Some(_) => Err("ese número no es uno de sus números de WhatsApp".into()),
        None => match vinculados.as_slice() {
            [uno] => Ok(Some(uno.clone())),
            [] => Ok(None),
            _ => Err("Escoja de cuál de sus números es este celular".into()),
        },
    }
}

/// De dónde se abre la copia: la carpeta WhatsApp que el usuario copió a mano o el celular conectado por cable
/// (`datos::cable`). Es el mismo camino para los dos: solo cambia el [`Celular`].
pub enum Fuente<'a> {
    Carpeta(&'a str),
    Cable,
}

/// Abre la copia con la clave. La clave se borra de la memoria aquí mismo (después de pasarla a bytes, que también
/// se borran al terminar de abrir).
pub async fn abrir(
    e: &Estado,
    d: &Datos,
    fuente: Fuente<'_>,
    mut clave: String,
    numero: Option<String>,
) -> R<Vista> {
    let leida = Clave::de_texto(&clave);
    clave.zeroize();
    let clave = leida.map_err(texto)?;
    let celular: Arc<dyn Celular> = match fuente {
        Fuente::Carpeta(carpeta) => {
            let carpeta = PathBuf::from(carpeta.trim());
            if carpeta.as_os_str().is_empty() || !carpeta.is_dir() {
                return Err("Escoja la carpeta WhatsApp que copió del celular".into());
            }
            Arc::new(Carpeta(carpeta))
        }
        Fuente::Cable => Arc::from(super::cable::celular()?),
    };
    abrir_de(e, d, celular, clave, numero).await
}

async fn abrir_de(
    e: &Estado,
    d: &Datos,
    celular: Arc<dyn Celular>,
    clave: Clave,
    numero: Option<String>,
) -> R<Vista> {
    if e.trabajando.load(Ordering::SeqCst) {
        return Err(
            "Todavía se están guardando chats de la copia: espere o toque «Detener»".into(),
        );
    }
    let numero = numero_propio(d, numero).await?;
    cerrar(e).await?;
    copia::limpiar_restos(&e.temporal);
    std::fs::create_dir_all(&e.temporal).map_err(texto)?;
    let c = copia::abrir(celular.clone(), clave, &e.temporal)
        .await
        .map_err(texto)?;
    let chats = match c.chats(&destino(d), numero.as_deref()).await {
        Ok(x) => x,
        Err(x) => {
            c.cerrar().await;
            return Err(x.to_string());
        }
    };
    let vista = Vista {
        archivo: c.archivo.clone(),
        numero: numero.clone(),
        chats,
    };
    *e.avance.lock().unwrap_or_else(|x| x.into_inner()) = Avance::default();
    *e.abierta.lock().await = Some(Abierta {
        copia: Arc::new(c),
        celular,
        numero,
    });
    Ok(vista)
}

/// Lo que necesita el trabajo de guardar, ya revisado.
pub struct Trabajo {
    copia: Arc<Copia>,
    celular: Arc<dyn Celular>,
    numero: Option<String>,
}

fn poner(e: &Estado, f: impl FnOnce(&mut Avance)) {
    f(&mut e.avance.lock().unwrap_or_else(|x| x.into_inner()));
}

/// Revisa que se pueda empezar (la copia abierta, nada más guardando) y deja el avance en «trabajando». Va antes de
/// mandar el trabajo por detrás, así la pantalla ve enseguida si no se puede.
pub async fn empezar(e: &Estado) -> R<Trabajo> {
    let t = {
        let a = e.abierta.lock().await;
        let a = a
            .as_ref()
            .ok_or("La copia ya no está abierta: ábrala otra vez con la clave")?;
        Trabajo {
            copia: a.copia.clone(),
            celular: a.celular.clone(),
            numero: a.numero.clone(),
        }
    };
    if e.trabajando.swap(true, Ordering::SeqCst) {
        return Err("Ya se están guardando chats de la copia".into());
    }
    e.parar.store(false, Ordering::SeqCst);
    poner(e, |a| {
        *a = Avance {
            estado: "trabajando".into(),
            ..Avance::default()
        }
    });
    Ok(t)
}

/// Guarda los chats escogidos (hasta terminar, detenerse o fallar). Al terminar bien, cierra la copia (borra la base
/// descifrada). Lo que pasa queda en [`avance`].
pub async fn trabajar(e: &Estado, d: &Datos, t: Trabajo, chats: Vec<i64>) -> R<(Totales, bool)> {
    let pedido = Pedido {
        chats,
        numero: t.numero,
    };
    let r = t
        .copia
        .traer(&destino(d), t.celular, &pedido, &e.avance, &e.parar)
        .await;
    drop(t.copia);
    match &r {
        Ok((_, true)) => poner(e, |a| a.estado = "listo".into()),
        Ok((_, false)) => poner(e, |a| a.estado = "detenido".into()),
        Err(x) => poner(e, |a| {
            a.estado = "error".into();
            a.error = Some(x.to_string());
        }),
    }
    e.trabajando.store(false, Ordering::SeqCst);
    if matches!(r, Ok((_, true))) {
        cerrar(e).await?;
    }
    r.map_err(texto)
}

/// [`empezar`] y [`trabajar`] seguidos.
#[cfg(test)]
pub async fn traer(e: &Estado, d: &Datos, chats: Vec<i64>) -> R<(Totales, bool)> {
    let t = empezar(e).await?;
    trabajar(e, d, t, chats).await
}

pub fn avance(e: &Estado) -> Avance {
    e.avance.lock().unwrap_or_else(|x| x.into_inner()).clone()
}

/// «Detener»: para al terminar la tanda en que va (lo guardado se queda).
pub fn detener(e: &Estado) {
    e.parar.store(true, Ordering::SeqCst);
}

/// Cierra la copia y borra la base descifrada. Mientras se guardan chats no se puede (primero «Detener»).
pub async fn cerrar(e: &Estado) -> R<()> {
    if e.trabajando.load(Ordering::SeqCst) {
        return Err("Primero toque «Detener» y espere a que se detenga".into());
    }
    let Some(a) = e.abierta.lock().await.take() else {
        return Ok(());
    };
    match Arc::try_unwrap(a.copia) {
        Ok(c) => c.cerrar().await,
        // No debería pasar (nadie más la usa): al soltarla se borra lo que se pueda, y el resto al abrir la app.
        Err(c) => drop(c),
    }
    Ok(())
}

/// Al cerrar la app: aunque se estén guardando chats, para, cierra la copia y borra la base descifrada de este PC
/// (`ESTADO` vive hasta el final del proceso y nunca se suelta solo).
pub async fn cerrar_al_salir(e: &Estado) {
    e.parar.store(true, Ordering::SeqCst);
    let abierta = e.abierta.lock().await.take();
    if let Some(a) = abierta {
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), a.copia.soltar()).await;
    }
    copia::limpiar_restos(&e.temporal);
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta as Datos_;
    use nucleo::config::Config;
    use whatsapp::cifrado::cifrar;

    const CLAVE: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0";

    async fn datos(tmp: &Path) -> Datos {
        let carpeta = Datos_::en(tmp).unwrap();
        let config = Config::de_fabrica();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        Datos {
            carpeta,
            config,
            pool,
        }
    }

    /// Una copia inventada: un chat con dos mensajes y una foto que no está en la carpeta.
    async fn celular(dir: &Path) -> PathBuf {
        let wa = dir.join("WhatsApp");
        std::fs::create_dir_all(wa.join("Databases")).unwrap();
        let ruta = dir.join("armada.db");
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(&ruta)
                    .create_if_missing(true),
            )
            .await
            .unwrap();
        sqlx::raw_sql(copia::de_prueba::ESQUEMA)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO jid (_id, user, server) VALUES (1, '573000000001', 's.whatsapp.net');
             INSERT INTO chat (_id, jid_row_id) VALUES (1, 1);
             INSERT INTO message (_id, chat_row_id, from_me, key_id, sender_jid_row_id, timestamp, message_type, text_data)
                 VALUES (1, 1, 0, 'K1', 0, 1796130000000, 0, 'Hola, ingeniero'),
                        (2, 1, 1, 'K2', 0, 1796130060000, 0, 'Buenos días'),
                        (3, 1, 0, 'K3', 0, 1796130120000, 1, NULL);
             INSERT INTO message_media (message_row_id, file_path) VALUES (3, 'Media/WhatsApp Images/IMG-1.jpg');",
        )
        .execute(&pool)
        .await
        .unwrap();
        pool.close().await;
        let base = std::fs::read(&ruta).unwrap();
        std::fs::remove_file(&ruta).unwrap();
        std::fs::write(
            wa.join("Databases/msgstore.db.crypt15"),
            cifrar(&base, &Clave::de_texto(CLAVE).unwrap(), [1; 16], 140),
        )
        .unwrap();
        wa
    }

    #[test]
    fn la_carpeta_sale_del_archivo_escogido() {
        assert_eq!(
            carpeta_de(Path::new("C:/x/WhatsApp/Databases/msgstore.db.crypt15")),
            PathBuf::from("C:/x/WhatsApp")
        );
        assert_eq!(
            carpeta_de(Path::new("C:/x/copia/msgstore.db.crypt15")),
            PathBuf::from("C:/x/copia")
        );
    }

    #[tokio::test]
    async fn abrir_escoger_traer_y_cerrar() {
        let tmp = tempfile::tempdir().unwrap();
        let d = datos(&tmp.path().join("datos")).await;
        let wa = celular(tmp.path()).await;
        let e = Estado::en(tmp.path().join("temporal"));
        let carpeta = wa.display().to_string();

        // Clave mala, incompleta, carpeta vacía.
        let mala = "1".repeat(64);
        assert_eq!(
            abrir(&e, &d, Fuente::Carpeta(&carpeta), mala, None)
                .await
                .unwrap_err(),
            "La clave no abre esta copia"
        );
        assert!(
            abrir(&e, &d, Fuente::Carpeta(&carpeta), "123".into(), None)
                .await
                .unwrap_err()
                .contains("64 dígitos")
        );
        assert!(
            abrir(&e, &d, Fuente::Carpeta(" "), CLAVE.into(), None)
                .await
                .is_err()
        );
        assert!(traer(&e, &d, vec![1]).await.is_err(), "sin copia abierta");

        let v = abrir(&e, &d, Fuente::Carpeta(&carpeta), CLAVE.into(), None)
            .await
            .unwrap();
        assert_eq!(v.chats.len(), 1);
        assert_eq!(v.chats[0].mensajes, 3);
        assert!(v.chats[0].en_tablero.is_none());
        assert!(
            std::fs::read_dir(tmp.path().join("temporal"))
                .unwrap()
                .next()
                .is_some()
        );

        // Detenido antes de empezar: queda abierta para seguir.
        detener(&e);
        e.parar.store(true, Ordering::SeqCst);
        let (t, listo) = traer_detenido(&e, &d).await;
        assert!(!listo && t.nuevos == 0);

        let (t, listo) = traer(&e, &d, vec![v.chats[0].id]).await.unwrap();
        assert!(listo);
        assert_eq!((t.nuevos, t.archivos_faltan), (3, 1));
        assert_eq!(avance(&e).estado, "listo");
        // Al terminar se cierra sola: la base descifrada ya no está.
        assert!(
            std::fs::read_dir(tmp.path().join("temporal"))
                .unwrap()
                .next()
                .is_none()
        );
        let chats = super::super::chats(&d, None, None).await.unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].mensajes, 3);
        assert!(traer(&e, &d, vec![1]).await.is_err(), "ya cerrada");
        cerrar(&e).await.unwrap();
    }

    #[tokio::test]
    async fn al_cerrar_la_app_se_borra_la_base_descifrada_aunque_este_guardando() {
        let tmp = tempfile::tempdir().unwrap();
        let d = datos(&tmp.path().join("datos")).await;
        let wa = celular(tmp.path()).await;
        let e = Estado::en(tmp.path().join("temporal"));
        abrir(
            &e,
            &d,
            Fuente::Carpeta(&wa.display().to_string()),
            CLAVE.into(),
            None,
        )
        .await
        .unwrap();
        let hay = || {
            std::fs::read_dir(tmp.path().join("temporal"))
                .unwrap()
                .next()
                .is_some()
        };
        assert!(hay());
        // Como si estuviera guardando (así `cerrar` no deja).
        let trabajo = empezar(&e).await.unwrap();
        assert!(cerrar(&e).await.is_err());
        cerrar_al_salir(&e).await;
        assert!(!hay(), "la base descifrada se borró");
        assert!(
            e.parar.load(Ordering::SeqCst),
            "lo que estaba guardando para"
        );
        assert!(e.abierta.lock().await.is_none());
        // Lo que seguía usándola falla sin romper nada.
        assert!(trabajar(&e, &d, trabajo, vec![1]).await.is_err());
        cerrar_al_salir(&e).await;
    }

    /// Al juntar la versión 3: la misma copia se abre desde el celular conectado por cable (aquí uno de mentira con
    /// la copia y sin la foto) y se traen sus chats igual que desde la carpeta. Sin cable conectado, lo dice.
    #[tokio::test]
    async fn la_copia_se_abre_tambien_desde_el_cable() {
        let tmp = tempfile::tempdir().unwrap();
        let d = datos(&tmp.path().join("datos")).await;
        let wa = celular(tmp.path()).await;
        let e = Estado::en(tmp.path().join("temporal"));
        let sin_cable = abrir(&e, &d, Fuente::Cable, CLAVE.into(), None)
            .await
            .unwrap_err();
        assert!(
            sin_cable.contains("Conecte primero el celular"),
            "{sin_cable}"
        );
        let cifrada = std::fs::read(wa.join("Databases/msgstore.db.crypt15")).unwrap();
        let cable = whatsapp::cable::de_mentira(&[("Databases/msgstore.db.crypt15", &cifrada)]);
        let clave = Clave::de_texto(CLAVE).unwrap();
        let v = abrir_de(&e, &d, Arc::new(cable), clave, None)
            .await
            .unwrap();
        assert_eq!((v.chats.len(), v.chats[0].mensajes), (1, 3));
        let (t, listo) = traer(&e, &d, vec![v.chats[0].id]).await.unwrap();
        assert!(listo);
        assert_eq!((t.nuevos, t.archivos_faltan), (3, 1));
    }

    /// `traer` con «Detener» ya tocado (como si lo hubieran tocado apenas empezó).
    async fn traer_detenido(e: &Estado, d: &Datos) -> (Totales, bool) {
        let (copia, celular, numero) = {
            let a = e.abierta.lock().await;
            let a = a.as_ref().unwrap();
            (a.copia.clone(), a.celular.clone(), a.numero.clone())
        };
        copia
            .traer(
                &destino(d),
                celular,
                &Pedido {
                    chats: vec![1],
                    numero,
                },
                &e.avance,
                &e.parar,
            )
            .await
            .unwrap()
    }
}
