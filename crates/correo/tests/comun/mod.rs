//! Ayudas para las pruebas del correo. Todo en carpetas temporales y con correos inventados.
#![allow(dead_code)]

pub mod imap_hostil;
pub mod servidor_imap;
pub mod servidor_smtp;

use std::path::PathBuf;

use correo::cuentas::{self, Cuenta, Nueva};
use correo::sincronizar::Entorno;
use correo::{Buzon, CarpetaCorreo, Cursor, Error, Lote, Mensaje, Resultado};
use nucleo::carpeta::Carpeta;
use nucleo::config::{Correo as CorreoConfig, Organizacion};
use sqlx::SqlitePool;

pub const ORG: &str = "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5";

pub fn correo(nombre: &str) -> Vec<u8> {
    let ruta = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/correos")
        .join(nombre);
    std::fs::read(ruta).unwrap()
}

pub struct Banco {
    pub _tmp: tempfile::TempDir,
    pub datos: Carpeta,
    pub pool: SqlitePool,
    pub config: CorreoConfig,
}

/// Carpeta de datos temporal con la base, la organización, festivos y dos contratos (C001 obra, C002 interventoría).
pub async fn banco() -> Banco {
    let tmp = tempfile::tempdir().unwrap();
    let datos = Carpeta::en(tmp.path().join("TableroObras")).unwrap();
    let pool = nucleo::base::abrir(&datos.base()).await.unwrap();
    nucleo::base::asegurar_organizacion(
        &pool,
        &Organizacion {
            id: ORG.into(),
            nombre: "Prueba".into(),
        },
    )
    .await
    .unwrap();
    nucleo::dias_habiles::guardar_festivos(&pool, ORG, 2026..=2027)
        .await
        .unwrap();
    nucleo::contratos::agregar(&pool, ORG, "C001", "Vía de prueba", "obra")
        .await
        .unwrap();
    nucleo::contratos::agregar(
        &pool,
        ORG,
        "C002",
        "Interventoría de prueba",
        "interventoria",
    )
    .await
    .unwrap();
    Banco {
        _tmp: tmp,
        datos,
        pool,
        config: CorreoConfig::default(),
    }
}

impl Banco {
    pub async fn entorno(&self) -> Entorno<'_> {
        Entorno::cargar(&self.pool, &self.datos, ORG, &self.config)
            .await
            .unwrap()
    }

    pub async fn cuenta(&self, direccion: &str, proveedor: &str, contrato: Option<&str>) -> Cuenta {
        let contrato_id = match contrato {
            Some(c) => Some(
                nucleo::contratos::por_codigo(&self.pool, ORG, c)
                    .await
                    .unwrap()
                    .unwrap()
                    .id,
            ),
            None => None,
        };
        cuentas::agregar(
            &self.pool,
            ORG,
            &Nueva {
                direccion,
                proveedor,
                servidor: Some("127.0.0.1"),
                puerto: Some(993),
                usuario: None,
                contrato_id: contrato_id.as_deref(),
            },
        )
        .await
        .unwrap()
    }

    pub async fn contar(&self, consulta: &'static str) -> i64 {
        sqlx::query_scalar(consulta)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

/// Buzón falso en memoria: lotes de 2, UID = posición + 1.
pub struct Falso {
    pub recibidos: Vec<Vec<u8>>,
    pub enviados: Vec<Vec<u8>>,
    pub uidvalidity: i64,
    pub falla: bool,
    /// Solo esa carpeta falla.
    pub falla_en: Option<CarpetaCorreo>,
}

impl Falso {
    pub fn con(recibidos: Vec<Vec<u8>>) -> Self {
        Self {
            recibidos,
            enviados: vec![],
            uidvalidity: 1,
            falla: false,
            falla_en: None,
        }
    }
}

impl Buzon for Falso {
    async fn lote(
        &mut self,
        carpeta: CarpetaCorreo,
        cursor: &Cursor,
        _desde: chrono::NaiveDate,
        _ya: &correo::guardar::Guardados<'_>,
    ) -> Resultado<Lote> {
        if self.falla || self.falla_en == Some(carpeta) {
            return Err(Error::Conexion("servidor de prueba apagado".into()));
        }
        let lista = match carpeta {
            CarpetaCorreo::Recibidos => &self.recibidos,
            CarpetaCorreo::Enviados => &self.enviados,
            CarpetaCorreo::Archivo => &Vec::new(),
        };
        let reiniciada = cursor.uidvalidity.is_some_and(|v| v != self.uidvalidity);
        let base = if reiniciada {
            0
        } else {
            cursor.ultimo_uid.unwrap_or(0) as usize
        };
        let tanda: Vec<Mensaje> = lista
            .iter()
            .enumerate()
            .skip(base)
            .take(2)
            .map(|(i, c)| Mensaje {
                id_servidor: (i + 1).to_string(),
                crudo: c.clone(),
                enlace_web: None,
            })
            .collect();
        let ultimo = base + tanda.len();
        Ok(Lote {
            hay_mas: ultimo < lista.len(),
            mensajes: tanda,
            cursor: Cursor {
                uidvalidity: Some(self.uidvalidity),
                ultimo_uid: Some(ultimo as i64),
                enlace: None,
            },
            reiniciada,
            saltados: vec![],
        })
    }

    async fn cerrar(&mut self) {}
}
