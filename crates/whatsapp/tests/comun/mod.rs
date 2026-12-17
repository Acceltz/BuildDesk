//! Ayudas para las pruebas de WhatsApp. Carpetas temporales y chats inventados; nada real.
#![allow(dead_code)]

pub mod store;

use std::collections::HashMap;

use chrono::{DateTime, SubsecRound, TimeDelta, Utc};
use nucleo::carpeta::Carpeta;
use nucleo::config::Organizacion;
use sqlx::SqlitePool;
use whatsapp::{Canal, Chat, Error, Medio, Mensaje, Resultado};

pub const ORG: &str = "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5";

pub struct Banco {
    pub _tmp: ::pruebas::Temporal,
    pub datos: Carpeta,
    pub pool: SqlitePool,
}

impl Banco {
    pub fn destino(&self) -> whatsapp::sincronizar::Destino<'_> {
        whatsapp::sincronizar::Destino {
            pool: &self.pool,
            datos: &self.datos,
            org: ORG,
        }
    }

    pub async fn contar(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    /// Pasó el rato que espera un archivo que no se pudo bajar antes de volver a intentarlo.
    #[allow(dead_code)]
    pub async fn paso_el_tiempo(&self) {
        sqlx::query("UPDATE wa_adjuntos SET proximo = NULL")
            .execute(&self.pool)
            .await
            .unwrap();
    }

    pub async fn contrato(&self, codigo: &str) -> String {
        nucleo::contratos::por_codigo(&self.pool, ORG, codigo)
            .await
            .unwrap()
            .unwrap()
            .id
    }
}

/// Carpeta de datos temporal con la base, la organización y el contrato C001.
pub async fn banco() -> Banco {
    let tmp = ::pruebas::carpeta();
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
    nucleo::contratos::agregar(&pool, ORG, "C001", "Vía de prueba", "obra")
        .await
        .unwrap();
    Banco {
        _tmp: tmp,
        datos,
        pool,
    }
}

/// Fechas contadas desde ahora, para que las pruebas no venzan con el calendario.
pub fn hace(dias: i64, horas: i64) -> DateTime<Utc> {
    (Utc::now() - TimeDelta::days(dias) - TimeDelta::hours(horas)).trunc_subsecs(0)
}

pub fn texto(id: &str, dias: i64, horas: i64, texto: &str) -> Mensaje {
    Mensaje {
        id: id.into(),
        remitente: "573000000041".into(),
        remitente_nombre: Some("Residente de prueba".into()),
        mio: false,
        fecha: hace(dias, horas),
        texto: texto.into(),
        medio: None,
        citado: None,
    }
}

pub fn con_medio(id: &str, dias: i64, tipo: &str, nombre: Option<&str>) -> Mensaje {
    Mensaje {
        medio: Some(Medio {
            tipo: tipo.into(),
            nombre: nombre.map(Into::into),
            tamano: Some(4),
            huella: None,
        }),
        ..texto(id, dias, 0, "")
    }
}

/// Un canal en memoria.
#[derive(Default)]
pub struct Falso {
    pub chats: Vec<Chat>,
    pub mensajes: HashMap<String, Vec<Mensaje>>,
    /// Archivos por id de mensaje; si falta, «ya no está en WhatsApp».
    pub archivos: HashMap<String, Vec<u8>>,
    /// Como el motor desconectado: los mensajes se leen, los archivos esperan.
    pub archivos_despues: bool,
    /// Archivos que WhatsApp ya borró de sus servidores (el 410 del motor), por id de mensaje.
    pub vencidos: Vec<String>,
    /// Cuántas veces se pidió cada archivo.
    pub bajados: HashMap<String, usize>,
    /// Desde cuándo pidió mensajes cada chat (para revisar la relectura).
    pub pedidos: Vec<(String, DateTime<Utc>)>,
}

impl Falso {
    pub fn chat(&mut self, id: &str, nombre: &str, mensajes: Vec<Mensaje>) {
        self.chats.push(Chat {
            id: id.into(),
            nombre: Some(nombre.into()),
            es_grupo: id.ends_with("@g.us"),
            ultimo: mensajes.iter().map(|m| m.fecha).max(),
        });
        self.mensajes.insert(id.into(), mensajes);
    }
}

impl Canal for Falso {
    async fn chats(&mut self) -> Resultado<Vec<Chat>> {
        Ok(self.chats.clone())
    }

    async fn mensajes(&mut self, chat: &str, desde: DateTime<Utc>) -> Resultado<Vec<Mensaje>> {
        self.pedidos.push((chat.into(), desde));
        let mut lista: Vec<Mensaje> = self
            .mensajes
            .get(chat)
            .into_iter()
            .flatten()
            .filter(|m| m.fecha >= desde)
            .cloned()
            .collect();
        lista.sort_by_key(|m| m.fecha);
        Ok(lista)
    }

    async fn medio(&mut self, _chat: &str, mensaje: &str) -> Resultado<Vec<u8>> {
        *self.bajados.entry(mensaje.into()).or_default() += 1;
        if self.vencidos.iter().any(|v| v == mensaje) {
            return Err(Error::Vencido("el servidor dijo 410".into()));
        }
        if self.archivos_despues {
            return Err(Error::Despues("desconectado en la prueba".into()));
        }
        self.archivos
            .get(mensaje)
            .cloned()
            .ok_or_else(|| Error::Canal("el archivo ya no está en WhatsApp".into()))
    }
}
