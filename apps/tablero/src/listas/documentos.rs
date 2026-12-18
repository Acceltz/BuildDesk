//! Versión 3.8 (n.º 552): los documentos de una lista (cotizaciones viejas, hojas de vida, listados), que se copian a
//! `datos\listas\<lista>\` para que la lista no dependa de la carpeta original. Lo usan la pantalla («Agregar
//! carpetas…», «Que Claude busque») y el orquestador (`agregar_a_lista` con `documentos`, `archivos` o
//! `correos`); antes vivía solo en la pantalla y se pasó aquí tal cual. Leerlos (Claude saca las filas) sigue en la
//! pantalla (`escritorio::datos::listas::leer_documentos`): el orquestador deja el pedido en `listas.leer_pedido` y la
//! app lo lee ([`pedir_lectura`]).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use nucleo::base::{self, SqlitePool};
use serde::Serialize;

use crate::documentos::leer::sirve;

/// Lo más de documentos en una lista.
pub const MAX_ARCHIVOS: i64 = 500;
/// Lo más que pesa cada documento.
pub const MAX_ARCHIVO: u64 = 60 * 1024 * 1024;
/// N.º 562: lo más que se copia en una llamada (todos los documentos juntos).
pub const MAX_POR_VEZ: u64 = 2 * 1024 * 1024 * 1024;
/// Lo más de documentos que el orquestador agrega de una vez (n.º 552).
pub const MAX_DEL_ORQUESTADOR: usize = 200;
/// Lo más de entradas (archivos y carpetas) que se miran al recorrer una carpeta que nombró el orquestador: una
/// carpeta muy grande (todo un disco) no se recorre entera.
pub const MAX_RECORRIDO: usize = 20_000;

#[derive(Debug, Serialize, Default, PartialEq)]
pub struct Agregados {
    pub copiados: usize,
    /// Archivos que no se leen (otras extensiones), muy grandes, repetidos, que Claude no puede leer o que pasan el
    /// tope.
    pub saltados: usize,
}

/// Lo que se cuida al copiar documentos a una lista, uno por uno (n.º 562): el tope de la lista, el de la llamada
/// (cuántos y cuánto pesan juntos), el espacio en el disco antes de cada copia y los repetidos (el mismo nombre y
/// tamaño, o el mismo contenido, que uno que ya está en la lista).
struct Copiador<'a> {
    pool: &'a SqlitePool,
    raiz: &'a Path,
    org: &'a str,
    lista: &'a str,
    /// Los que ya están en la lista: nombre, tamaño y dónde está la copia.
    hay: Vec<(String, u64, PathBuf)>,
    tope: Option<usize>,
    pesado: u64,
    hecho: Agregados,
}

impl<'a> Copiador<'a> {
    async fn nuevo(
        pool: &'a SqlitePool,
        raiz: &'a Path,
        org: &'a str,
        lista: &'a str,
        tope: Option<usize>,
    ) -> Result<Self> {
        let hay: Vec<(String, String)> =
            sqlx::query_as("SELECT nombre, ruta FROM lista_archivos WHERE lista_id = ?")
                .bind(lista)
                .fetch_all(pool)
                .await?;
        let hay = hay
            .into_iter()
            .filter_map(|(nombre, ruta)| {
                let p = dentro(raiz, &ruta)?;
                let tamano = std::fs::metadata(&p).ok()?.len();
                Some((nombre, tamano, p))
            })
            .collect();
        Ok(Copiador {
            pool,
            raiz,
            org,
            lista,
            hay,
            tope,
            pesado: 0,
            hecho: Agregados::default(),
        })
    }

    fn repetido(&self, origen: &Path, nombre: &str, tamano: u64) -> bool {
        let iguales: Vec<&(String, u64, PathBuf)> =
            self.hay.iter().filter(|h| h.1 == tamano).collect();
        if iguales.is_empty() {
            return false;
        }
        if iguales.iter().any(|h| h.0.eq_ignore_ascii_case(nombre)) {
            return true;
        }
        let Some(esta) = huella(origen) else {
            return false;
        };
        iguales.iter().any(|h| huella(&h.2).as_ref() == Some(&esta))
    }

    async fn uno(
        &mut self,
        origen: &Path,
        nombre: &str,
        de_donde: &str,
        fecha: Option<&str>,
    ) -> Result<()> {
        let tamano = std::fs::metadata(origen).map_or(u64::MAX, |m| m.len());
        if !sirve(nombre)
            || nombre.starts_with("~$")
            || tamano > MAX_ARCHIVO
            || self.hay.len() as i64 >= MAX_ARCHIVOS
            || self.tope.is_some_and(|t| self.hecho.copiados >= t)
            || self.pesado + tamano > MAX_POR_VEZ
            || self.repetido(origen, nombre, tamano)
        {
            self.hecho.saltados += 1;
            return Ok(());
        }
        if nucleo::disco::poco_para_bajar(self.raiz) {
            bail!(
                "Queda muy poco espacio en el disco: libere espacio antes de agregar documentos."
            );
        }
        let copia = copiar(
            self.pool, self.raiz, self.org, self.lista, origen, nombre, de_donde, fecha,
        )
        .await?;
        self.hay.push((nombre.to_string(), tamano, copia));
        self.pesado += tamano;
        self.hecho.copiados += 1;
        Ok(())
    }
}

/// La huella (SHA-256) de un archivo, leyéndolo de a pedazos.
fn huella(ruta: &Path) -> Option<Vec<u8>> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(ruta).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => h.update(&buf[..n]),
            Err(_) => return None,
        }
    }
    Some(h.finalize().to_vec())
}

/// Copia a la lista los documentos de estas carpetas (con sus subcarpetas) o archivos. Las carpetas se recorren sin
/// seguir enlaces ni uniones (n.º 557: podrían llevar a la carpeta de BuildDesk). `orquestador`: lo que Claude no
/// lee (`programa::no_se_leen`) cuando lo pide el Claude principal, que además tiene tope de cuántos de una vez
/// ([`MAX_DEL_ORQUESTADOR`]) y de cuánto recorre; cada archivo hallado se revisa ya resuelto. La pantalla (lo
/// escogió el usuario en la ventana de Windows) no tiene esos topes.
pub async fn agregar_archivos(
    pool: &SqlitePool,
    raiz: &Path,
    org: &str,
    lista: &str,
    rutas: &[PathBuf],
    orquestador: Option<&[PathBuf]>,
) -> Result<Agregados> {
    use crate::asistente::programa::se_puede_leer;
    let mut hallados: Vec<(PathBuf, String)> = Vec::new();
    let mut mirados = 0usize;
    let mut fuera = 0usize;
    for r in rutas {
        let tipo = std::fs::symlink_metadata(r).map(|m| m.file_type());
        match tipo {
            Ok(t) if t.is_dir() => {
                let carpeta = r
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| r.display().to_string());
                let mut pendientes = vec![r.clone()];
                'recorrido: while let Some(dir) = pendientes.pop() {
                    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                        mirados += 1;
                        if orquestador.is_some() && mirados > MAX_RECORRIDO {
                            break 'recorrido;
                        }
                        // N.º 557: `file_type` de la entrada no sigue enlaces ni uniones (se saltan).
                        let Ok(t) = e.file_type() else { continue };
                        let p = e.path();
                        if let Some(prohibidas) = orquestador
                            && !std::fs::canonicalize(&p)
                                .is_ok_and(|c| se_puede_leer(prohibidas, &c))
                        {
                            fuera += 1;
                            continue;
                        }
                        if t.is_dir() {
                            pendientes.push(p);
                        } else if t.is_file() {
                            hallados.push((p, format!("la carpeta «{carpeta}»")));
                        }
                    }
                }
            }
            Ok(t) if t.is_file() => hallados.push((r.clone(), "un archivo escogido".into())),
            Ok(_) if orquestador.is_some() => fuera += 1,
            Ok(_) if r.is_file() => hallados.push((r.clone(), "un archivo escogido".into())),
            _ => bail!("No se encontró {}.", r.display()),
        }
    }
    hallados.sort();
    let mut c = Copiador::nuevo(
        pool,
        raiz,
        org,
        lista,
        orquestador.map(|_| MAX_DEL_ORQUESTADOR),
    )
    .await?;
    c.hecho.saltados += fuera;
    for (p, de_donde) in hallados {
        let nombre = p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let fecha = std::fs::metadata(&p)
            .and_then(|m| m.modified())
            .ok()
            .map(|t| {
                chrono::DateTime::<chrono::Utc>::from(t)
                    .format("%Y-%m-%d")
                    .to_string()
            });
        c.uno(&p, &nombre, &de_donde, fecha.as_deref()).await?;
    }
    Ok(c.hecho)
}

/// Copia un archivo a `listas\<lista>\` y lo anota. Devuelve dónde quedó la copia.
#[allow(clippy::too_many_arguments)]
pub async fn copiar(
    pool: &SqlitePool,
    raiz: &Path,
    org: &str,
    lista: &str,
    origen: &Path,
    nombre: &str,
    de_donde: &str,
    fecha: Option<&str>,
) -> Result<PathBuf> {
    let id = uuid::Uuid::new_v4().to_string();
    let relativa = format!(
        "listas/{lista}/{}-{}",
        &id[..8],
        nucleo::carpeta::nombre_seguro(nombre, "archivo")
    );
    let destino = raiz.join(&relativa);
    if let Some(p) = destino.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::copy(origen, &destino).with_context(|| format!("No se pudo copiar «{nombre}»"))?;
    // n.º 434: viene de un correo o de un chat (lo mandó otra persona).
    nucleo::carpeta::marcar_de_internet(&destino);
    let r = sqlx::query(
        "INSERT INTO lista_archivos (id, organizacion_id, lista_id, nombre, ruta, de_donde, fecha, creado)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(org)
    .bind(lista)
    .bind(nombre)
    .bind(&relativa)
    .bind(de_donde)
    .bind(fecha)
    .bind(base::ahora())
    .execute(pool)
    .await;
    if let Err(e) = r {
        let _ = std::fs::remove_file(&destino);
        return Err(e.into());
    }
    Ok(destino)
}

/// Una ruta de la base dentro de la carpeta de datos (nada de «..» ni rutas completas).
pub fn dentro(raiz: &Path, ruta: &str) -> Option<PathBuf> {
    let p = Path::new(ruta);
    p.components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
        .then(|| raiz.join(p))
}

/// N.º 552 y 557: una carpeta o un archivo del PC que el orquestador quiere agregar a una lista. Debe existir, no
/// puede ser, tener adentro ni estar dentro del programa, de los datos de BuildDesk ni del código, ni estar dentro de
/// nada que Claude no lee (`prohibidas`, de `programa::no_se_leen`: la copia externa de los respaldos, la carpeta del
/// conector viejo, `~\.claude`, las llaves de otros programas…), ni ser una copia `.builddesk`. Devuelve la ruta
/// completa (n.º 563: una de red como `\\servidor\carpeta`).
pub fn ruta_para_lista(
    programa: &Path,
    datos: &Path,
    prohibidas: &[PathBuf],
    ruta: &str,
) -> Result<PathBuf> {
    use crate::asistente::programa as p;
    let r = std::fs::canonicalize(ruta.trim())
        .with_context(|| format!("No encontré «{}».", ruta.trim()))?;
    if p::fuera_de_buildesk(programa, datos, &r).is_err() || !p::se_puede_leer(prohibidas, &r) {
        bail!(
            "«{}» es o tiene adentro algo de BuildDesk, o es algo que Claude no puede leer: de ahí no se toman documentos.",
            ruta.trim()
        );
    }
    Ok(p::a_la_vista(r))
}

/// N.º 552: los archivos de WhatsApp (ids de `archivos_del_chat`) y los adjuntos de unos correos (ids de correos)
/// que el orquestador escogió, siempre por las vistas de lo que Claude puede leer. Los que no están en el PC o no
/// se leen se saltan.
pub async fn agregar_de_chats_y_correos(
    pool: &SqlitePool,
    raiz: &Path,
    org: &str,
    lista: &str,
    archivos: &[String],
    correos: &[String],
) -> Result<Agregados> {
    #[derive(sqlx::FromRow)]
    struct Uno {
        nombre: String,
        ruta: String,
        fecha: Option<String>,
        quien: String,
        tipo: String,
    }
    let mut hallados: Vec<Uno> = Vec::new();
    let mut saltados = 0;
    for id in archivos.iter().take(MAX_DEL_ORQUESTADOR) {
        let uno: Option<Uno> = sqlx::query_as(
            "SELECT a.nombre, a.ruta, m.fecha, COALESCE(m.remitente_nombre, m.remitente, '') AS quien, 'wa' AS tipo
             FROM wa_adjuntos a JOIN wa_mensajes m ON m.id = a.mensaje_id JOIN claude_chats w ON w.id = m.chat_id
             WHERE a.id = ? AND a.organizacion_id = ? AND a.huella IS NOT NULL",
        )
        .bind(id)
        .bind(org)
        .fetch_optional(pool)
        .await?;
        match uno {
            Some(u) => hallados.push(u),
            None => saltados += 1,
        }
    }
    for id in correos.iter().take(MAX_DEL_ORQUESTADOR) {
        let de_este: Vec<Uno> = sqlx::query_as(
            "SELECT a.nombre, a.ruta, c.fecha, COALESCE(c.remitente_nombre, c.remitente, '') AS quien,
                    'correo' AS tipo
             FROM adjuntos a JOIN claude_correos c ON c.id = a.correo_id
             WHERE c.id = ? AND a.organizacion_id = ?",
        )
        .bind(id)
        .bind(org)
        .fetch_all(pool)
        .await?;
        if de_este.is_empty() {
            saltados += 1;
        }
        hallados.extend(de_este);
    }
    let mut c = Copiador::nuevo(pool, raiz, org, lista, Some(MAX_DEL_ORQUESTADOR)).await?;
    c.hecho.saltados += saltados;
    for u in hallados {
        let Some(origen) = dentro(raiz, &u.ruta).filter(|p| p.is_file()) else {
            c.hecho.saltados += 1;
            continue;
        };
        let de_donde = format!(
            "un adjunto {} de «{}»",
            if u.tipo == "correo" {
                "de un correo"
            } else {
                "de WhatsApp"
            },
            crate::asistente::nombre_seguro(&u.quien)
        );
        let fecha: Option<String> = u.fecha.as_deref().map(|f| f.chars().take(10).collect());
        c.uno(&origen, &u.nombre, &de_donde, fecha.as_deref())
            .await?;
    }
    Ok(c.hecho)
}

/// N.º 552: deja pedido que la app lea los documentos que faltan de la lista (lo hace la app, que es la que llama a
/// Claude para sacar las filas; el conector nunca llama a Claude).
pub async fn pedir_lectura(pool: &SqlitePool, org: &str, lista: &str) -> Result<()> {
    // N.º 560: cada pedido es distinto (la hora y un id), para no borrar uno que llegó mientras se leía el anterior.
    sqlx::query(
        "UPDATE listas SET leer_pedido = ?, leer_resultado = NULL WHERE id = ? AND organizacion_id = ?",
    )
    .bind(format!("{} {}", base::ahora(), uuid::Uuid::new_v4()))
    .bind(lista)
    .bind(org)
    .execute(pool)
    .await?;
    Ok(())
}

/// Las listas con lectura pedida por el orquestador, con su pedido.
pub async fn lecturas_pedidas(pool: &SqlitePool, org: &str) -> Result<Vec<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT id, leer_pedido FROM listas WHERE organizacion_id = ? AND leer_pedido IS NOT NULL ORDER BY leer_pedido",
    )
    .bind(org)
    .fetch_all(pool)
    .await?)
}

/// La lectura pedida terminó (bien o mal): lo que pasó queda para que el orquestador lo vea con `listas`. N.º 560:
/// el pedido se borra solo si es el mismo que se leyó; si llegó otro mientras tanto, queda para la vuelta siguiente.
pub async fn lectura_hecha(
    pool: &SqlitePool,
    lista: &str,
    pedido: &str,
    resultado: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE listas SET leer_resultado = ?1,
                leer_pedido = CASE WHEN leer_pedido = ?3 THEN NULL ELSE leer_pedido END
         WHERE id = ?2",
    )
    .bind(resultado)
    .bind(lista)
    .bind(pedido)
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::asistente::programa::{no_se_leen, se_puede_leer};
    use nucleo::config::Config;
    use std::ffi::OsString;

    async fn con_lista(raiz: &Path) -> (SqlitePool, String) {
        let config = Config::de_fabrica();
        let pool = nucleo::base::abrir(&raiz.join("tablero.db")).await.unwrap();
        nucleo::base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO listas (id, organizacion_id, nombre, etiqueta_id, modelo, columnas, caminos, creada)
             VALUES ('l', ?, 'Cotizaciones', 'e', 'cotizacion', '[]', '[]', 'x')",
        )
        .bind(&config.organizacion.id)
        .execute(&pool)
        .await
        .unwrap();
        (pool, config.organizacion.id)
    }

    fn escribir(ruta: &Path, texto: &str) {
        std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        std::fs::write(ruta, texto).unwrap();
    }

    /// Una unión de NTFS (no pide ser administrador). `false` si Windows no la deja crear.
    fn union(enlace: &Path, destino: &Path) -> bool {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(enlace)
            .arg(destino)
            .creation_flags(0x0800_0000)
            .output()
            .is_ok_and(|o| o.status.success())
            && enlace.exists()
    }

    /// Versión 3.8, segunda revisión (n.º 557): el orquestador no copia a una lista nada que Claude no lee: ni la
    /// copia externa de los respaldos, ni `~\.claude`, ni `.ssh`, ni `CLAUDE_CONFIG_DIR`, ni un `.builddesk`, ni lo que
    /// está detrás de una unión que lleva a los datos (no se sigue). Lo demás de la carpeta, sí.
    #[tokio::test]
    async fn el_orquestador_no_copia_lo_que_claude_no_lee() {
        let datos = ::pruebas::carpeta();
        let raiz = datos.path();
        let (pool, org) = con_lista(raiz).await;
        escribir(&raiz.join("secreto.pdf"), "de BuildDesk");
        let fuera = ::pruebas::carpeta();
        let f = fuera.path();
        let programa = f.join("programa");
        std::fs::create_dir_all(&programa).unwrap();
        let casa = f.join("casa");
        let mut config = Config::de_fabrica();
        config.respaldo.copia_externa = f.join("respaldo").display().to_string();
        let respaldo = f
            .join("respaldo")
            .join(nucleo::respaldo::CARPETA_EXTERNA)
            .join("copia.pdf");
        escribir(&respaldo, "la base entera");
        escribir(
            &casa.join(".claude").join("tool-results").join("salida.pdf"),
            "sesión",
        );
        escribir(&casa.join(".ssh").join("clave.pdf"), "llave");
        escribir(&casa.join("otra-config").join("ajustes.pdf"), "ajustes");
        escribir(&casa.join("respaldo.builddesk"), "copia completa");
        escribir(&casa.join("cotizacion.pdf"), "Cemento gris");
        let hay_union = union(&casa.join("enlace"), raiz);
        let entorno = |k: &str| -> Option<OsString> {
            match k {
                "USERPROFILE" => Some(casa.clone().into()),
                "CLAUDE_CONFIG_DIR" => Some(casa.join("otra-config").into()),
                _ => None,
            }
        };
        let prohibidas = no_se_leen(&programa, raiz, &config, &entorno);
        let ruta =
            |r: &Path| ruta_para_lista(&programa, raiz, &prohibidas, &r.display().to_string());
        // Nombrarlas directamente no sirve.
        for r in [
            f.join("respaldo").join(nucleo::respaldo::CARPETA_EXTERNA),
            respaldo.clone(),
            casa.join(".claude"),
            casa.join(".ssh").join("clave.pdf"),
            casa.join("otra-config"),
            casa.join("respaldo.builddesk"),
            raiz.to_path_buf(),
        ] {
            assert!(ruta(&r).is_err(), "{}", r.display());
        }
        if hay_union {
            assert!(
                ruta(&casa.join("enlace")).is_err(),
                "la unión lleva a los datos"
            );
        }
        assert!(!se_puede_leer(
            &prohibidas,
            &casa.join("respaldo.builddesk")
        ));
        // La carpeta de la casa sí, pero de adentro solo sale la cotización.
        let r = ruta(&casa).unwrap();
        let hecho = agregar_archivos(&pool, raiz, &org, "l", &[r], Some(&prohibidas))
            .await
            .unwrap();
        assert_eq!(hecho.copiados, 1, "{hecho:?}");
        let nombres: Vec<String> = sqlx::query_scalar("SELECT nombre FROM lista_archivos")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(nombres, ["cotizacion.pdf"]);
        // La pantalla (lo escogió el usuario) tampoco sigue la unión.
        if hay_union {
            let hecho =
                agregar_archivos(&pool, raiz, &org, "l", &[casa.join("enlace")], None).await;
            assert!(hecho.is_err() || hecho.unwrap().copiados == 0);
        }
    }

    /// N.º 562: lo que ya está en la lista no se copia otra vez (el mismo nombre y tamaño, o el mismo contenido con
    /// otro nombre).
    #[tokio::test]
    async fn no_se_copian_repetidos() {
        let datos = ::pruebas::carpeta();
        let raiz = datos.path();
        let (pool, org) = con_lista(raiz).await;
        let fuera = ::pruebas::carpeta();
        let f = fuera.path();
        escribir(&f.join("a").join("cotizacion.pdf"), "Cemento gris 50 kg");
        escribir(&f.join("a").join("otra.pdf"), "Arena lavada");
        let hecho = agregar_archivos(&pool, raiz, &org, "l", &[f.join("a")], None)
            .await
            .unwrap();
        assert_eq!((hecho.copiados, hecho.saltados), (2, 0));
        escribir(
            &f.join("b").join("copia de cotizacion.pdf"),
            "Cemento gris 50 kg",
        );
        escribir(&f.join("b").join("nueva.pdf"), "Arena de peña");
        let mut rutas = vec![f.join("a"), f.join("b")];
        rutas.push(f.join("b").join("nueva.pdf"));
        let hecho = agregar_archivos(&pool, raiz, &org, "l", &rutas, None)
            .await
            .unwrap();
        assert_eq!(
            (hecho.copiados, hecho.saltados),
            (1, 4),
            "solo «nueva.pdf», una vez"
        );
    }

    /// N.º 560: un segundo pedido de lectura que llega mientras se lee el primero no se pierde.
    #[tokio::test]
    async fn un_segundo_pedido_de_lectura_no_se_pierde() {
        let datos = ::pruebas::carpeta();
        let (pool, org) = con_lista(datos.path()).await;
        pedir_lectura(&pool, &org, "l").await.unwrap();
        let pedidas = lecturas_pedidas(&pool, &org).await.unwrap();
        let (id, primero) = pedidas[0].clone();
        pedir_lectura(&pool, &org, "l").await.unwrap();
        lectura_hecha(&pool, &id, &primero, "Se leyeron 2")
            .await
            .unwrap();
        let quedan = lecturas_pedidas(&pool, &org).await.unwrap();
        assert_eq!(quedan.len(), 1, "el segundo sigue pedido");
        assert_ne!(quedan[0].1, primero);
        lectura_hecha(&pool, &id, &quedan[0].1, "Se leyeron 3")
            .await
            .unwrap();
        assert!(lecturas_pedidas(&pool, &org).await.unwrap().is_empty());
    }
}
