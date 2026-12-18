//! Versión 0.4.0: el registro de contratos (Contratos › Registro, como el del prototipo) con lo que BuildDesk sabe de
//! cada uno: su empresa si la tiene, su estado, las cuentas de correo que tienen ese contrato por defecto, cuántas
//! reglas lo ponen y cuánto correo y WhatsApp hay de él. Nada inventado: lo que no está en la base no sale.

use serde::Serialize;
use sqlx::FromRow;

use super::{Datos, R, texto};

#[derive(Debug, Serialize, FromRow)]
pub struct FilaRegistro {
    pub codigo: String,
    pub nombre: String,
    /// obra o interventoria.
    pub lado: String,
    /// activo, terminado o liquidado.
    pub estado: String,
    pub empresa: Option<String>,
    /// Las cuentas de correo que tienen este contrato por defecto, separadas por «, ».
    pub cuentas: Option<String>,
    /// Reglas de contrato que llevan correos a este contrato.
    pub reglas: i64,
    pub correos: i64,
    /// Correos recibidos P1 o P2 que no están hechos.
    pub por_atender: i64,
    pub chats: i64,
}

pub async fn registro_contratos(d: &Datos) -> R<Vec<FilaRegistro>> {
    sqlx::query_as(
        "SELECT k.codigo, k.nombre, k.lado, k.estado, e.nombre AS empresa,
                (SELECT GROUP_CONCAT(c.direccion, ', ') FROM cuentas_correo c
                  WHERE c.organizacion_id = k.organizacion_id AND c.contrato_id = k.id) AS cuentas,
                (SELECT COUNT(*) FROM reglas r WHERE r.organizacion_id = k.organizacion_id AND r.contrato_id = k.id
                    AND r.activa = 1) AS reglas,
                (SELECT COUNT(*) FROM correos c WHERE c.organizacion_id = k.organizacion_id AND c.contrato_id = k.id)
                    AS correos,
                (SELECT COUNT(*) FROM correos c WHERE c.organizacion_id = k.organizacion_id AND c.contrato_id = k.id
                    AND c.carpeta = 'recibidos' AND c.estado <> 'hecho' AND c.prioridad IN ('P1', 'P2'))
                    AS por_atender,
                (SELECT COUNT(*) FROM wa_chats w WHERE w.organizacion_id = k.organizacion_id AND w.contrato_id = k.id)
                    AS chats
         FROM contratos k LEFT JOIN empresas e ON e.id = k.empresa_id AND e.organizacion_id = k.organizacion_id
         WHERE k.organizacion_id = ? ORDER BY k.codigo",
    )
    .bind(d.org())
    .fetch_all(&d.pool)
    .await
    .map_err(texto)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::base;
    use nucleo::carpeta::Carpeta;
    use nucleo::config::Config;

    #[tokio::test]
    async fn el_registro_junta_lo_de_cada_contrato() {
        let tmp = ::pruebas::carpeta();
        let carpeta = Carpeta::en(tmp.path()).unwrap();
        let config = Config::de_fabrica();
        let pool = base::abrir(&carpeta.base()).await.unwrap();
        base::asegurar_organizacion(&pool, &config.organizacion)
            .await
            .unwrap();
        let d = Datos {
            carpeta,
            config,
            pool,
        };
        assert!(
            registro_contratos(&d).await.unwrap().is_empty(),
            "sin contratos, nada"
        );
        let ob = super::super::agregar_contrato(&d, "OB-01", "Puente", "obra")
            .await
            .unwrap();
        super::super::agregar_contrato(&d, "IN-02", "Vía", "interventoria")
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO empresas (id, organizacion_id, nombre, creada) VALUES ('em1', ?1, 'Constructora Ejemplo', 'x');
             UPDATE contratos SET empresa_id = 'em1' WHERE id = ?2;
             INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, contrato_id, creada) VALUES
                 ('cu1', ?1, 'obra@empresa.example', 'imap', 'x', ?2, 'x'),
                 ('cu2', ?1, 'otra@empresa.example', 'imap', 'x', ?2, 'x'),
                 ('cu3', ?1, 'sin@empresa.example', 'imap', 'x', NULL, 'x');
             INSERT INTO reglas (id, organizacion_id, tipo, valor, contrato_id, creada) VALUES
                 ('r1', ?1, 'dominio', 'entidad.example', ?2, 'x');
             INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, asunto, fecha, ruta_eml,
                 contrato_id, prioridad, estado, creado) VALUES
                 ('c1', ?1, 'cu1', 'c1', 'recibidos', 'A', 'x', 'x', ?2, 'P1', 'nuevo', 'x'),
                 ('c2', ?1, 'cu1', 'c2', 'recibidos', 'B', 'x', 'x', ?2, 'P2', 'hecho', 'x'),
                 ('c3', ?1, 'cu1', 'c3', 'recibidos', 'C', 'x', 'x', ?2, 'P3', 'nuevo', 'x');
             INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, contrato_id, creado) VALUES
                 ('w1', ?1, '573000000001@s.whatsapp.net', 'Residente', 0, 'trabajo', ?2, 'x')",
        )
        .bind(d.org())
        .bind(&ob.id)
        .execute(&d.pool)
        .await
        .unwrap();
        let r = registro_contratos(&d).await.unwrap();
        assert_eq!(r.len(), 2);
        let (inn, obra) = (&r[0], &r[1]);
        assert_eq!(
            (inn.codigo.as_str(), inn.lado.as_str()),
            ("IN-02", "interventoria")
        );
        assert_eq!(
            (inn.empresa.as_deref(), inn.cuentas.as_deref()),
            (None, None)
        );
        assert_eq!(
            (inn.reglas, inn.correos, inn.por_atender, inn.chats),
            (0, 0, 0, 0)
        );
        assert_eq!(obra.codigo, "OB-01");
        assert_eq!(obra.estado, "activo");
        assert_eq!(obra.empresa.as_deref(), Some("Constructora Ejemplo"));
        let mut cuentas: Vec<&str> = obra.cuentas.as_deref().unwrap().split(", ").collect();
        cuentas.sort();
        assert_eq!(cuentas, ["obra@empresa.example", "otra@empresa.example"]);
        assert_eq!(
            (obra.reglas, obra.correos, obra.por_atender, obra.chats),
            (1, 3, 1, 1),
            "por atender: solo el P1 sin hacer"
        );
    }
}
