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

/// 0.4.1 (n.º 700): la empresa de un contrato, escrita en su ficha (Contratos › Registro). Una empresa con el mismo nombre (sin
/// tildes, mayúsculas ni espacios de más) se reusa en vez de repetirla; vacío le quita la empresa al contrato (la
/// empresa se queda en `empresas`: la pueden tener otros contratos o cuentas).
pub async fn poner_empresa(d: &Datos, codigo: &str, nombre: &str) -> R<()> {
    let contrato = d
        .contrato_id(Some(codigo))
        .await?
        .ok_or("falta el código del contrato")?;
    let nombre = nombre.split_whitespace().collect::<Vec<_>>().join(" ");
    let empresa = if nombre.is_empty() {
        None
    } else {
        let mismas: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, nombre FROM empresas WHERE organizacion_id = ? ORDER BY creada, id",
        )
        .bind(d.org())
        .fetch_all(&d.pool)
        .await
        .map_err(texto)?;
        let clave =
            |n: &str| nucleo::busqueda::plano(&n.split_whitespace().collect::<Vec<_>>().join(" "));
        match mismas.into_iter().find(|(_, n)| clave(n) == clave(&nombre)) {
            Some((id, _)) => Some(id),
            None => {
                let id = uuid::Uuid::new_v4().to_string();
                sqlx::query("INSERT INTO empresas (id, organizacion_id, nombre, creada) VALUES (?, ?, ?, ?)")
                    .bind(&id)
                    .bind(d.org())
                    .bind(&nombre)
                    .bind(nucleo::base::ahora())
                    .execute(&d.pool)
                    .await
                    .map_err(texto)?;
                Some(id)
            }
        }
    };
    sqlx::query("UPDATE contratos SET empresa_id = ? WHERE organizacion_id = ? AND id = ?")
        .bind(empresa)
        .bind(d.org())
        .bind(&contrato)
        .execute(&d.pool)
        .await
        .map_err(texto)?;
    Ok(())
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

    #[tokio::test]
    async fn la_empresa_se_escribe_en_la_ficha_y_se_reusa() {
        let tmp = ::pruebas::carpeta();
        let d = Datos::de_prueba(&tmp, |_| {}).await;
        for (codigo, nombre) in [("OB-01", "Puente"), ("IN-02", "Vía"), ("IN-03", "Andén")] {
            super::super::agregar_contrato(&d, codigo, nombre, "obra")
                .await
                .unwrap();
        }
        let empresa = |codigo: &'static str| {
            let d = &d;
            async move {
                registro_contratos(d)
                    .await
                    .unwrap()
                    .into_iter()
                    .find(|f| f.codigo == codigo)
                    .unwrap()
                    .empresa
            }
        };
        let empresas = || async {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM empresas")
                .fetch_one(&d.pool)
                .await
                .unwrap()
        };
        poner_empresa(&d, "OB-01", "  Constructora   Ñandú  ")
            .await
            .unwrap();
        assert_eq!(
            empresa("OB-01").await.as_deref(),
            Some("Constructora Ñandú")
        );
        // El mismo nombre sin tildes ni mayúsculas: la misma empresa.
        poner_empresa(&d, "IN-02", "constructora nandu")
            .await
            .unwrap();
        assert_eq!(
            empresa("IN-02").await.as_deref(),
            Some("Constructora Ñandú")
        );
        assert_eq!(empresas().await, 1);
        // Otra: se crea; cambiarla no toca la de los otros contratos.
        poner_empresa(&d, "IN-02", "Consorcio Vial").await.unwrap();
        assert_eq!(empresa("IN-02").await.as_deref(), Some("Consorcio Vial"));
        assert_eq!(
            empresa("OB-01").await.as_deref(),
            Some("Constructora Ñandú")
        );
        assert_eq!(empresas().await, 2);
        // Vacía: el contrato queda sin empresa (la empresa se queda).
        poner_empresa(&d, "OB-01", "  ").await.unwrap();
        assert_eq!(empresa("OB-01").await, None);
        assert_eq!(empresa("IN-03").await, None);
        assert_eq!(empresas().await, 2);
        assert!(poner_empresa(&d, "NO-EXISTE", "X").await.is_err());
        assert!(poner_empresa(&d, " ", "X").await.is_err());
    }
}
