//! `tablero.db`: SQLite en modo WAL. Solo el servicio escribe; la app abre en solo lectura.

use std::path::Path;
use std::time::Duration;

pub use sqlx::SqlitePool;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

use crate::Resultado;
use crate::config::Organizacion;

/// Migraciones de `crates/nucleo/migraciones/`, metidas en el ejecutable al compilar.
pub static MIGRACIONES: Migrator = sqlx::migrate!("./migraciones");

/// Espera máxima cuando otro proceso tiene la base ocupada.
const ESPERA: Duration = Duration::from_secs(10);

/// Abre (o crea) la base para escribir, en modo WAL, y corre las migraciones pendientes.
pub async fn abrir(ruta: &Path) -> Resultado<SqlitePool> {
    let pool = abrir_sin_migrar(ruta).await?;
    MIGRACIONES.run(&pool).await?;
    Ok(pool)
}

/// Abre la base para escribir sin tocar su estructura (el conector de Claude: las migraciones las corre la app).
pub async fn abrir_sin_migrar(ruta: &Path) -> Resultado<SqlitePool> {
    let opciones = SqliteConnectOptions::new()
        .filename(ruta)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(ESPERA)
        .foreign_keys(true)
        // Lo borrado se sobrescribe con ceros: borrar un número o una cuenta no deja sus textos en el archivo de la
        // base (pedido del usuario del 2026-12-16: «asegurate que … si borre todo»).
        .pragma("secure_delete", "on");
    Ok(SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(opciones)
        .await?)
}

/// Abre la base existente sin poder escribir (lo que usan la app y `builddesk-consola estado`).
pub async fn abrir_solo_lectura(ruta: &Path) -> Resultado<SqlitePool> {
    let opciones = SqliteConnectOptions::new()
        .filename(ruta)
        .read_only(true)
        .busy_timeout(ESPERA);
    Ok(SqlitePoolOptions::new()
        .max_connections(2)
        .connect_with(opciones)
        .await?)
}

/// Cuántas migraciones están aplicadas en la base.
pub async fn migraciones_aplicadas(pool: &SqlitePool) -> Resultado<i64> {
    Ok(
        sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations WHERE success")
            .fetch_one(pool)
            .await?,
    )
}

/// Fecha y hora actual en ISO 8601 (UTC), como se guardan todas las fechas con hora.
pub fn ahora() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Crea la fila de la organización de config.toml si no existe; si cambió el nombre, lo actualiza.
pub async fn asegurar_organizacion(pool: &SqlitePool, org: &Organizacion) -> Resultado<()> {
    sqlx::query(
        "INSERT INTO organizaciones (id, nombre, creada) VALUES (?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET nombre = excluded.nombre",
    )
    .bind(&org.id)
    .bind(&org.nombre)
    .bind(ahora())
    .execute(pool)
    .await?;
    Ok(())
}

/// Agrega una línea a la auditoría (nunca se cambia ni se borra).
pub async fn auditar(
    pool: &SqlitePool,
    organizacion_id: &str,
    actor: &str,
    accion: &str,
    detalle: Option<&str>,
) -> Resultado<()> {
    sqlx::query(
        "INSERT INTO auditoria (id, organizacion_id, fecha, actor, accion, detalle)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(organizacion_id)
    .bind(ahora())
    .bind(actor)
    .bind(accion)
    .bind(detalle)
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn org() -> Organizacion {
        Organizacion {
            id: "6f1c1d2e-3a4b-4c5d-8e6f-708192a3b4c5".into(),
            nombre: "Organización de prueba".into(),
        }
    }

    #[tokio::test]
    async fn base_vacia_corre_todas_las_migraciones_en_wal() {
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("tablero.db");
        let pool = abrir(&ruta).await.unwrap();

        let modo: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(modo, "wal");

        let corridas: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations WHERE success")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(corridas as usize, MIGRACIONES.iter().count());

        for tabla in [
            "organizaciones",
            "empresas",
            "contratos",
            "festivos",
            "preguntas",
            "plazos",
            "auditoria",
            "propuestas",
            "personas",
            "persona_contactos",
        ] {
            let hay: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?",
            )
            .bind(tabla)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(hay, 1, "falta la tabla {tabla}");
        }
        pool.close().await;

        // Abrir otra vez no vuelve a correr nada ni falla.
        let pool = abrir(&ruta).await.unwrap();
        pool.close().await;
    }

    /// La 0004 sobre una base que ya tenía correos: les pone su origen y descarta las preguntas sobrantes.
    #[tokio::test]
    async fn la_0004_separa_los_correos_que_ya_estaban() {
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("tablero.db");
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(&ruta)
                .create_if_missing(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(3, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
             VALUES ('k', ?1, 'a@b.example', 'gmail', 'k', '2026-01-01')",
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, ruta_eml, prioridad, prioridad_razon, creado) VALUES
             ('b', ?1, 'k', 'mb', 'recibidos', 'x', 'P4', 'boletín o lista de correo', '2026-01-01'),
             ('a', ?1, 'k', 'ma', 'recibidos', 'x', 'P3', 'notificación automática', '2026-01-01'),
             ('p', ?1, 'k', 'mp', 'recibidos', 'x', 'P3', 'ninguna regla aplica', '2026-01-01')",
            "INSERT INTO preguntas (id, organizacion_id, tipo, objeto_tipo, objeto_id, texto, creada) VALUES
             ('qb', ?1, 'contrato_de_correo', 'correo', 'b', '¿?', '2026-01-01'),
             ('qp', ?1, 'contrato_de_correo', 'correo', 'p', '¿?', '2026-01-01')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let origenes: Vec<(String, String)> =
            sqlx::query_as("SELECT id, origen FROM correos ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
        let esperado = [("a", "automatico"), ("b", "boletin"), ("p", "persona")];
        assert_eq!(
            origenes,
            esperado.map(|(i, o)| (i.to_string(), o.to_string()))
        );
        let abiertas: Vec<String> =
            sqlx::query_scalar("SELECT id FROM preguntas WHERE estado = 'abierta'")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(abiertas, vec!["qp".to_string()]);
    }

    /// La 0022 (paso 4.5h) conserva lo juntado y deja anotar lo que trae el conector viejo; un origen inventado sigue
    /// sin entrar, y borrar el mensaje sigue borrando lo suyo.
    #[tokio::test]
    async fn la_0022_conserva_lo_juntado_y_acepta_el_conector_viejo() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(21, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, creado) VALUES ('w', ?1, 'g@g.us', 1, 'x')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m', ?1, 'w', 'M', '57', 0, '2026-01-03', 'hola', 'texto', 'x')",
            "INSERT INTO wa_juntados VALUES (?1, 'w', 'exportacion', 'k1', 'm', 'x')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        sqlx::query("INSERT INTO wa_juntados VALUES (?1, 'w', 'conector', 'M', 'm', 'x')")
            .bind(&o)
            .execute(&pool)
            .await
            .unwrap();
        let malo = sqlx::query("INSERT INTO wa_juntados VALUES (?1, 'w', 'otro', 'z', 'm', 'x')")
            .bind(&o)
            .execute(&pool)
            .await;
        assert!(malo.is_err(), "solo los orígenes conocidos");
        let filas: Vec<String> =
            sqlx::query_scalar("SELECT origen FROM wa_juntados ORDER BY origen")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(filas, ["conector", "exportacion"]);
        sqlx::query("DELETE FROM wa_mensajes WHERE id = 'm'")
            .execute(&pool)
            .await
            .unwrap();
        let quedan: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM wa_juntados")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(quedan, 0);
    }

    /// 0.4.3 (0044): una base de la 0.4.2 (hasta la 0042) con datos inventados migra sin perder nada. Claude ya no ve
    /// lo de « Personal » (con espacios) ni de sus subetiquetas, ni el Claude de esas etiquetas existe; lo pedido a
    /// mano con «Bajar» pasa a su columna; la auditoría queda sin las dos columnas que nunca se usaron.
    #[tokio::test]
    async fn una_base_de_la_0042_migra_a_la_limpieza() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(42, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
             VALUES ('k', ?1, 'yo@propia.example', 'gmail', 'k', 'x')",
            "INSERT INTO etiquetas (id, organizacion_id, nombre, creada, madre_id) VALUES
                 ('per', ?1, ' Personal ', 'x', NULL), ('fam', ?1, 'Familia', 'x', 'per'),
                 ('obra', ?1, 'Obra', 'x', NULL)",
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, asunto, texto,
                                  ruta_eml, hilo, fecha, creado) VALUES
                 ('c-per', ?1, 'k', 'm1', 'recibidos', 'tia@familia.example', 'Hola', 'x', 'x', 'h1', 'x', 'x'),
                 ('c-hilo', ?1, 'k', 'm2', 'enviados', 'yo@propia.example', 'Re: Hola', 'x', 'x', 'h1', 'x', 'x'),
                 ('c-fam', ?1, 'k', 'm3', 'recibidos', 'primo@familia.example', 'Fin', 'x', 'x', 'h2', 'x', 'x'),
                 ('c-obra', ?1, 'k', 'm4', 'recibidos', 'ing@obra.example', 'Acta', 'x', 'x', 'h3', 'x', 'x')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, marca, creado) VALUES
                 ('w-per', ?1, '573000000001@s.whatsapp.net', 0, 'trabajo', 'x'),
                 ('w-fam', ?1, '573000000002@s.whatsapp.net', 0, 'trabajo', 'x'),
                 ('w-obra', ?1, '120000000000000001@g.us', 1, 'trabajo', 'x')",
            "INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado) VALUES
                 (?1, 'per', 'correo', 'c-per', 'manual', 'x'), (?1, 'fam', 'correo', 'c-fam', 'manual', 'x'),
                 (?1, 'per', 'wa_chat', 'w-per', 'manual', 'x'), (?1, 'fam', 'wa_chat', 'w-fam', 'manual', 'x'),
                 (?1, 'obra', 'wa_chat', 'w-obra', 'manual', 'x')",
            "INSERT INTO claude_etiquetas (organizacion_id, etiqueta_id, prendida) VALUES
                 (?1, 'per', 'x'), (?1, 'obra', 'x')",
            "INSERT INTO claude_vigilante_etiquetas (organizacion_id, etiqueta_id, prendida) VALUES
                 (?1, 'per', 'x'), (?1, 'obra', 'x')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m', ?1, 'w-obra', 'M', '573000000003', 0, '2026-01-03', '', 'image', 'x')",
            "INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, ruta, a_pedido, intentos, proximo)
             VALUES ('a-mano', ?1, 'm', 'a.jpg', 'image', 'whatsapp/a.jpg', 0, 0, '2000-01-01T00:00:00Z'),
                    ('a-solo', ?1, 'm', 'b.jpg', 'image', 'whatsapp/b.jpg', 1, 0, NULL)",
            "INSERT INTO auditoria (id, organizacion_id, fecha, actor, accion, objeto_tipo, objeto_id, detalle)
             VALUES ('au', ?1, '2026-01-01', 'usuario', 'prueba', 'correo', 'c-obra', 'de antes')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let ids = |sql: &'static str| {
            let pool = pool.clone();
            async move {
                sqlx::query_scalar::<_, String>(sql)
                    .fetch_all(&pool)
                    .await
                    .unwrap()
            }
        };
        assert_eq!(
            ids("SELECT id FROM claude_correos ORDER BY id").await,
            ["c-obra"]
        );
        assert_eq!(
            ids("SELECT id FROM claude_chats ORDER BY id").await,
            ["w-obra"]
        );
        assert_eq!(
            ids("SELECT etiqueta_id FROM claude_etiquetas_activas").await,
            ["obra"]
        );
        assert_eq!(
            ids("SELECT etiqueta_id FROM claude_vigilante_activas").await,
            ["obra"]
        );
        let a_mano: Vec<(String, bool, Option<String>)> =
            sqlx::query_as("SELECT id, pedido_a_mano, proximo FROM wa_adjuntos ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            a_mano,
            [
                ("a-mano".into(), true, None),
                ("a-solo".into(), false, None)
            ]
        );
        let columnas = ids("SELECT name FROM pragma_table_info('auditoria') ORDER BY cid").await;
        assert_eq!(
            columnas,
            [
                "id",
                "organizacion_id",
                "fecha",
                "actor",
                "accion",
                "detalle"
            ]
        );
        assert_eq!(
            ids("SELECT detalle FROM auditoria").await,
            ["de antes"],
            "lo anotado se queda"
        );
        // La auditoría sigue sin dejarse cambiar.
        assert!(
            sqlx::query("UPDATE auditoria SET detalle = 'x'")
                .execute(&pool)
                .await
                .is_err()
        );
    }

    /// Versión 3 de punta a punta: una base como la de main (hasta la 0021, con chats, lo juntado, una conversación de
    /// Claude abierta y respuestas de reglas) migra hasta la última sin error y sin perder nada.
    #[tokio::test]
    async fn una_base_de_la_version_2_migra_hasta_la_ultima() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(21, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, creado) VALUES ('w', ?1, 'g@g.us', 1, 'x')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m', ?1, 'w', 'M', '57', 0, '2026-01-03', 'hola', 'texto', 'x')",
            "INSERT INTO wa_juntados VALUES (?1, 'w', 'exportacion', 'k1', 'm', 'x')",
            "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, creada) VALUES ('c', ?1, 'w', 'x')",
            "INSERT INTO wa_claude_respuestas (id, organizacion_id, chat_jid, decision, texto, fecha)
             VALUES ('r', ?1, 'g@g.us', 'enviada', 'listo', 'x')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        assert_eq!(
            migraciones_aplicadas(&pool).await.unwrap() as usize,
            MIGRACIONES.iter().count()
        );
        let ultima = MIGRACIONES.iter().map(|m| m.version).max().unwrap();
        assert_eq!(
            ultima, 49,
            "0022 conector, 0023 historial, 0024 stickers, 0025 Claude, 0026 listas, 0027 rapidez de la pantalla, \
             0028 nombres, fotos y «Claude puede leer este chat», 0029 Claude por chat y borradores, 0030 subetiquetas, \
             0031 terminado y archivado, 0032 el orquestador y sus agentes, 0033 archivos, avisos y correo con formato, \
             0034 el agente de una lista, 0035 la cola de envío de las listas, \
             0036 lo que Claude leyó de los archivos, 0037 la cola ante un contacto nuevo y de quién es cada resumen, 0038 listas desde documentos y «Sale desde», 0039 la cola ante el WhatsApp mirado, \
             0040 las acciones que el orquestador le pide al usuario, 0041 la clave para abrir, \
             0042 «reabrir sin pedir la clave» atado al BuildDesk que se reabre, \
             0043 qué Claude está conectado y el uso de tokens, \
             0044 la limpieza (Personal en las vistas, «Bajar» pedido a mano, columnas sin uso), \
             0045 «Descartar» en Hoy, \
             0047 el historial de las conversaciones con Claude y el uso de tokens sin borrar, \
             0048 la voz de Claude (notas de voz por la cola de envío), \
             0049 el directorio (roles, participaciones y dominios de empresa)"
        );
        // 0033: el chat viejo queda «Como lo general» y sin silenciar; solo «siempre» o «nunca».
        let (archivos, silenciado): (Option<String>, bool) =
            sqlx::query_as("SELECT archivos, silenciado FROM wa_chats WHERE id = 'w'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!((archivos, silenciado), (None, false));
        for (modo, vale) in [("siempre", true), ("nunca", true), ("a veces", false)] {
            let r = sqlx::query("UPDATE wa_chats SET archivos = ? WHERE id = 'w'")
                .bind(modo)
                .execute(&pool)
                .await;
            assert_eq!(r.is_ok(), vale, "{modo}");
        }
        // Lo de antes sigue: lo juntado, la conversación del chat (ahora tipo «chat») y la respuesta de la regla.
        let juntado: String = sqlx::query_scalar("SELECT origen FROM wa_juntados")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(juntado, "exportacion");
        let tipo: String =
            sqlx::query_scalar("SELECT tipo FROM claude_conversaciones WHERE id = 'c'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(tipo, "chat");
        // 0033: la conversación de antes no tiene huella de instrucciones ni contexto (el primer turno los lleva).
        let (huella, contexto): (Option<String>, Option<String>) = sqlx::query_as(
            "SELECT instrucciones, ultimo_contexto FROM claude_conversaciones WHERE id = 'c'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((huella, contexto), (None, None));
        let mensaje: Option<String> =
            sqlx::query_scalar("SELECT mensaje FROM wa_claude_respuestas WHERE id = 'r'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(mensaje, None);
        // Lo nuevo se puede usar: la principal abierta junto a la del chat, una lista y un pedido de historial.
        for sql in [
            "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, creada, tipo) VALUES ('p', ?1, '', 'x', 'principal')",
            "INSERT INTO claude_consultas VALUES ('q', ?1, 'x', 'lista')",
            "INSERT INTO listas (id, organizacion_id, nombre, etiqueta_id, modelo, columnas, caminos, creada)
             VALUES ('l', ?1, 'Cotizaciones', 'e', 'cotizacion', '[]', '[]', 'x')",
            "INSERT INTO wa_historial_pedidos (chat_id, organizacion_id, hasta, estado, creado, actualizado)
             VALUES ('w', ?1, '2025-01-01', 'trayendo', 'x', 'x')",
            "INSERT INTO wa_reglas_stickers VALUES (?1, 'g@g.us', 'listo', 'h', x'00', 'x')",
            "INSERT INTO correo_imagenes_permitidas VALUES (?1, 'ana@entidad.example', 'x')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
    }

    /// Versión 3.8: la 0034 sobre una base de la 0.3.7 (hasta la 0033) con una lista, sus filas y un agente: todo se
    /// queda; la lista no es «por cosas», el agente no es de ninguna lista y la fila no tiene aviso. Una lista tiene
    /// un solo agente.
    #[tokio::test]
    async fn la_0034_deja_lo_de_antes_y_un_agente_por_lista() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(33, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO listas (id, organizacion_id, nombre, etiqueta_id, modelo, columnas, caminos, creada)
             VALUES ('l', ?1, 'Cotizaciones', 'e', 'cotizacion', '[\"Valor\"]', '[]', 'x')",
            "INSERT INTO lista_filas (id, organizacion_id, lista_id, nombre, estado, enviado, creada)
             VALUES ('f', ?1, 'l', 'Ferretería Uno', 'enviado', '2026-12-01T15:00:00Z', 'x')",
            "INSERT INTO claude_agentes (id, organizacion_id, chats, tarea, estado, creado)
             VALUES ('a', ?1, '[\"w\"]', 'Revisar', 'terminado', 'x')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let (cosas, columnas): (bool, String) =
            sqlx::query_as("SELECT por_cosas, columnas FROM listas WHERE id = 'l'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!((cosas, columnas.as_str()), (false, "[\"Valor\"]"));
        let (estado, avisado): (String, Option<String>) =
            sqlx::query_as("SELECT estado, avisado_hasta FROM lista_filas WHERE id = 'f'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!((estado.as_str(), avisado), ("enviado", None));
        let (lista, aviso, chats): (Option<String>, bool, String) =
            sqlx::query_as("SELECT lista_id, aviso, chats FROM claude_agentes WHERE id = 'a'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!((lista, aviso, chats.as_str()), (None, false, "[\"w\"]"));
        // Uno por lista; los que no son de una lista, los que sean.
        for (id, lista, vale) in [
            ("b", Some("l"), true),
            ("c", Some("l"), false),
            ("d", None, true),
        ] {
            let r = sqlx::query(
                "INSERT INTO claude_agentes (id, organizacion_id, tarea, estado, creado, lista_id)
                 VALUES (?, ?, 't', 'en_fila', 'x', ?)",
            )
            .bind(id)
            .bind(&o)
            .bind(lista)
            .execute(&pool)
            .await;
            assert_eq!(r.is_ok(), vale, "{id}");
        }
        assert!(
            sqlx::query("UPDATE claude_agentes SET aviso = 2 WHERE id = 'a'")
                .execute(&pool)
                .await
                .is_err()
        );
    }

    /// La 0035 (versión 3.8) sobre una base hasta la 0033 con una lista: la lista y sus filas siguen igual, la cola
    /// empieza vacía y andando, solo acepta los estados y canales conocidos, y borrar una fila o la lista quita sus
    /// mensajes de la cola.
    #[tokio::test]
    async fn la_0035_trae_la_cola_de_envio_sin_tocar_las_listas() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(33, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO listas (id, organizacion_id, nombre, etiqueta_id, modelo, columnas, caminos, creada)
             VALUES ('l', ?1, 'Cotizaciones', 'e', 'cotizacion', '[]', '[]', 'x')",
            "INSERT INTO lista_filas (id, organizacion_id, lista_id, nombre, estado, camino, mensaje, whatsapp, creada)
             VALUES ('f1', ?1, 'l', 'Ferretería', 'listo', 'whatsapp', 'Hola', '573000000001', 'x'),
                    ('f2', ?1, 'l', 'Concretos', 'enviado', 'correo', 'Hola', NULL, 'x')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let filas: Vec<(String, String)> =
            sqlx::query_as("SELECT id, estado FROM lista_filas ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            filas,
            [
                ("f1".into(), "listo".into()),
                ("f2".into(), "enviado".into())
            ]
        );
        let (cola, marcha): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM envio_cola), (SELECT COUNT(*) FROM envio_cola_marcha)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((cola, marcha), (0, 0), "empieza vacía y sin pausa");
        let poner = |id: &'static str,
                     fila: &'static str,
                     canal: &'static str,
                     estado: &'static str| {
            let (pool, o) = (pool.clone(), o.clone());
            async move {
                sqlx::query(
                    "INSERT INTO envio_cola (id, organizacion_id, lista_id, fila_id, canal, destino, texto, estado,
                                             creado)
                     VALUES (?, ?, 'l', ?, ?, 'x', 'Hola', ?, 'x')",
                )
                .bind(id)
                .bind(&o)
                .bind(fila)
                .bind(canal)
                .bind(estado)
                .execute(&pool)
                .await
            }
        };
        assert!(poner("a", "f1", "whatsapp", "en_cola").await.is_ok());
        assert!(poner("b", "f2", "correo", "dudoso").await.is_ok());
        assert!(
            poner("c", "f1", "sms", "en_cola").await.is_err(),
            "canal raro"
        );
        assert!(
            poner("d", "f1", "whatsapp", "volando").await.is_err(),
            "estado raro"
        );
        assert!(
            poner("e", "nada", "whatsapp", "en_cola").await.is_err(),
            "fila que no existe"
        );
        sqlx::query("DELETE FROM lista_filas WHERE id = 'f1'")
            .execute(&pool)
            .await
            .unwrap();
        let quedan: Vec<String> = sqlx::query_scalar("SELECT id FROM envio_cola")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(quedan, ["b"]);
        for sql in ["DELETE FROM lista_filas", "DELETE FROM listas"] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let quedan: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM envio_cola")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(quedan, 0);
    }

    /// Versión 3.8: la 0036 sobre una base de la 0.3.7 (hasta la 0033) con un chat y sus archivos: no toca lo de antes,
    /// guarda lo que Claude leyó y resumió de un archivo, y se va con el archivo (borrar su fila borra lo de Claude).
    #[tokio::test]
    async fn la_0036_guarda_lo_que_claude_leyo_y_se_va_con_el_archivo() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(33, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, marca, creado)
             VALUES ('w', ?1, '573000000001@s.whatsapp.net', 0, 'trabajo', 'x')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m', ?1, 'w', 'M', '57', 1, '2026-12-17T15:00:00Z', '', 'document', 'x')",
            "INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, ruta, huella)
             VALUES ('a', ?1, 'm', 'acta.pdf', 'document', 'whatsapp/medios/x/acta.pdf', 'h1'),
                    ('b', ?1, 'm', 'foto.jpg', 'image', 'whatsapp/medios/x/foto.jpg', 'h2')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let adjuntos: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM wa_adjuntos")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(adjuntos, 2, "lo de antes sigue");
        for sql in [
            "INSERT INTO claude_archivos (adjunto_id, organizacion_id, huella, paginas, extraido, resumen, resumido)
             VALUES ('a', ?1, 'h1', '{}', 'x', 'Acta de vecindad del tramo 2', 'x')",
            "INSERT INTO claude_archivos (adjunto_id, organizacion_id, resumen, resumido)
             VALUES ('b', ?1, 'Foto del andén', 'x')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        let otro = sqlx::query(
            "INSERT INTO claude_archivos (adjunto_id, organizacion_id) VALUES ('no-existe', ?1)",
        )
        .bind(&o)
        .execute(&pool)
        .await;
        assert!(otro.is_err(), "solo de archivos que existen");
        sqlx::query("DELETE FROM wa_adjuntos WHERE id = 'a'")
            .execute(&pool)
            .await
            .unwrap();
        let quedan: Vec<String> = sqlx::query_scalar("SELECT adjunto_id FROM claude_archivos")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(quedan, ["b"]);
    }

    /// Versión 3.8 (n.º 552-556): la 0038 sobre una base hasta la 0037: las listas y lo de la cola siguen igual, sin
    /// lectura pedida ni número escogido, y se pueden anotar.
    #[tokio::test]
    async fn la_0038_agrega_la_lectura_pedida_y_sale_desde() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(37, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO listas (id, organizacion_id, nombre, etiqueta_id, modelo, columnas, caminos, creada)
             VALUES ('l', ?1, 'Cotizaciones', 'e', 'cotizacion', '[]', '[]', 'x')",
            "INSERT INTO lista_filas (id, organizacion_id, lista_id, nombre, estado, camino, mensaje, telefonos, creada)
             VALUES ('f1', ?1, 'l', 'Ferretería', 'listo', 'whatsapp', 'Hola', '573000000001', 'x')",
            "INSERT INTO envio_cola (id, organizacion_id, lista_id, fila_id, canal, destino, texto, estado, creado)
             VALUES ('a', ?1, 'l', 'f1', 'whatsapp', '573000000001@s.whatsapp.net', 'Hola', 'en_cola', 'x')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let l: (Option<String>, Option<String>, Option<String>) =
            sqlx::query_as("SELECT leer_pedido, leer_resultado, sale_desde FROM listas")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(l, (None, None, None));
        let c: (String, Option<String>) = sqlx::query_as("SELECT estado, desde FROM envio_cola")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(c, ("en_cola".into(), None));
        sqlx::query("UPDATE listas SET sale_desde = '573000000099', leer_pedido = 'x'")
            .execute(&pool)
            .await
            .unwrap();
    }

    /// Versión 3.9: la 0040 sobre una base hasta la 0039 con datos: lo de antes queda igual y las acciones del
    /// orquestador empiezan vacías, pendientes por defecto y solo con los estados que se usan.
    #[tokio::test]
    async fn la_0040_agrega_las_acciones_sin_tocar_lo_de_antes() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(39, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO etiquetas (id, organizacion_id, nombre, creada) VALUES ('e', ?1, 'Proveedores', 'x')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
             VALUES ('c', ?1, '573000000001@s.whatsapp.net', 'Ferretería', 0, 'x')",
            "INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado)
             VALUES (?1, 'e', 'wa_chat', 'c', 'manual', 'x')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let (chats, etiquetados, acciones): (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM wa_chats), (SELECT COUNT(*) FROM etiquetados),
                    (SELECT COUNT(*) FROM claude_acciones)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((chats, etiquetados, acciones), (1, 1, 0));
        sqlx::query(
            "INSERT INTO claude_acciones (id, organizacion_id, tipo, datos, creada) VALUES ('a', ?, 'etiquetar', '{}', 'x')",
        )
        .bind(&o)
        .execute(&pool)
        .await
        .unwrap();
        let (estado, objetos, avisada): (String, String, bool) =
            sqlx::query_as("SELECT estado, objetos, avisada FROM claude_acciones WHERE id = 'a'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            (estado.as_str(), objetos.as_str(), avisada),
            ("pendiente", "[]", false)
        );
        assert!(
            sqlx::query("UPDATE claude_acciones SET estado = 'otra' WHERE id = 'a'")
                .execute(&pool)
                .await
                .is_err()
        );
    }

    /// Versión 0.4.2 (paso 4.8): la 0041 sobre una base hasta la 0040 con datos: lo de antes queda igual, no hay
    /// clave (BuildDesk abre sin pedirla) y la fila de la clave es una por organización.
    #[tokio::test]
    async fn la_0041_agrega_la_clave_para_abrir_sin_tocar_lo_de_antes() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(40, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO claude_acciones (id, organizacion_id, tipo, datos, creada) VALUES ('a', ?1, 'etiquetar', '{}', 'x')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let (acciones, claves): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM claude_acciones), (SELECT COUNT(*) FROM clave_abrir)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((acciones, claves), (1, 0));
        sqlx::query("INSERT INTO clave_abrir (organizacion_id) VALUES (?)")
            .bind(&o)
            .execute(&pool)
            .await
            .unwrap();
        let (huella, fallidos, preguntada): (Option<String>, i64, bool) =
            sqlx::query_as("SELECT huella, fallidos, preguntada FROM clave_abrir")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!((huella, fallidos, preguntada), (None, 0, false));
        assert!(
            sqlx::query("INSERT INTO clave_abrir (organizacion_id) VALUES (?)")
                .bind(&o)
                .execute(&pool)
                .await
                .is_err(),
            "una sola fila por organización"
        );
    }

    /// Versión 0.4.2, arreglo de la revisión (n.º 772): la 0042 sobre una base hasta la 0041 con una clave puesta y
    /// una marca de reabrir: lo de antes queda igual y la huella del reabrir nueva queda vacía (la marca vieja, sin
    /// huella, ya no abre nada sin la clave).
    #[tokio::test]
    async fn la_0042_agrega_la_huella_del_reabrir_sin_tocar_la_clave() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(41, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO clave_abrir (organizacion_id, huella, fallidos, preguntada, reabrir_hasta)
             VALUES (?1, '$argon2id$x', 2, 1, '2026-12-18T10:00:00Z')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let fila: (Option<String>, i64, bool, Option<String>, Option<String>) = sqlx::query_as(
            "SELECT huella, fallidos, preguntada, reabrir_hasta, reabrir_huella FROM clave_abrir",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            fila,
            (
                Some("$argon2id$x".into()),
                2,
                true,
                Some("2026-12-18T10:00:00Z".into()),
                None
            )
        );
    }

    /// Versión 0.4.3: la 0043 sobre una base hasta la 0042. Una cuenta de Claude por organización y cuenta (el uuid de
    /// Claude), el estado de una sola fila, cada mensaje de uso una vez y las sesiones apartadas por tabla y dueño.
    #[tokio::test]
    async fn la_0043_guarda_las_cuentas_de_claude_y_su_uso_sin_repetir() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(42, &pool).await.unwrap();
        let o = org().id;
        sqlx::query("INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')")
            .bind(&o)
            .execute(&pool)
            .await
            .unwrap();
        MIGRACIONES.run(&pool).await.unwrap();
        let una = |sql: &'static str| {
            let (pool, o) = (pool.clone(), o.clone());
            async move { sqlx::query(sql).bind(&o).execute(&pool).await.is_ok() }
        };
        let cuenta = "INSERT INTO claude_cuentas (id, organizacion_id, correo, visto, creada)
                      VALUES ('c1', ?1, 'a@b.example', 'x', 'x')";
        assert!(una(cuenta).await);
        assert!(!una(cuenta).await, "una fila por cuenta de Claude");
        let estado =
            "INSERT INTO claude_cuenta_estado (organizacion_id, activa) VALUES (?1, 'c1|w')";
        assert!(una(estado).await);
        assert!(!una(estado).await, "una sola fila por organización");
        let uso = "INSERT INTO claude_uso (id, organizacion_id, fecha, modelo, entrada, tipo)
                   VALUES ('msg:req', ?1, '2026-12-18T10:00:00Z', 'claude-opus-5-5', 3, 'terminal')";
        assert!(una(uso).await);
        assert!(!una(uso).await, "cada mensaje se cuenta una vez");
        assert!(
            !una(
                "INSERT INTO claude_sesiones_apartadas VALUES (?1, 'otra', 'f', 'c1|w', 's', 'x')"
            )
            .await,
            "solo conversaciones, agentes y propuestas"
        );
        assert!(
            una(
                "INSERT INTO claude_sesiones_apartadas VALUES (?1, 'agente', 'f', 'c1|w', 's', 'x')"
            )
            .await
        );
    }

    /// 0.4.4 historial: la 0047 sobre una base hasta la 0044. Cada .jsonl ya leído se vuelve a leer desde el
    /// principio (lo guardado se queda), los mensajes quedan en el tema abierto y el historial solo acepta «cerrar» o
    /// «compactar».
    #[tokio::test]
    async fn la_0047_relee_el_uso_y_guarda_el_historial_de_claude() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(44, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO claude_uso_archivos (organizacion_id, ruta, leido, tamano, modificado) VALUES (?1, 'a.jsonl', 500, 500, 'x')",
            "INSERT INTO claude_uso (id, organizacion_id, fecha, modelo, entrada, tipo)
             VALUES ('m', ?1, '2026-01-01T10:00:00Z', 'claude-opus-5-5', 3, 'terminal')",
            "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, tipo, creada) VALUES ('c', ?1, '', 'principal', 'x')",
            "INSERT INTO claude_mensajes (id, organizacion_id, conversacion_id, rol, texto, fecha)
             VALUES ('m1', ?1, 'c', 'usuario', 'hola', 'x')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let leido: i64 = sqlx::query_scalar("SELECT leido FROM claude_uso_archivos")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(leido, 0);
        let uso: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM claude_uso")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(uso, 1, "lo guardado se queda");
        let h: Option<String> = sqlx::query_scalar("SELECT historial_id FROM claude_mensajes")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(h, None);
        let historial = |motivo: &'static str| {
            let (pool, o) = (pool.clone(), o.clone());
            async move {
                sqlx::query(
                    "INSERT INTO claude_historial (id, organizacion_id, conversacion_id, motivo, archivo, desde, hasta, creado)
                     VALUES (?2, ?1, 'c', ?2, 'claude-historial/principal/x.md', 'x', 'x', 'x')",
                )
                .bind(&o)
                .bind(motivo)
                .execute(&pool)
                .await
                .is_ok()
            }
        };
        assert!(historial("cerrar").await);
        assert!(historial("compactar").await);
        assert!(!historial("borrar").await);
    }

    /// Versión 3.8, segunda revisión (n.º 565): la 0039 sobre una base hasta la 0038. Anotar que un teléfono que ya
    /// estaba en la fila tiene WhatsApp no cancela lo de la cola; anotar otro número, o cambiar el que había, sí.
    #[tokio::test]
    async fn la_0039_no_cancela_al_anotar_el_whatsapp_de_un_telefono_de_la_fila() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(38, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO listas (id, organizacion_id, nombre, etiqueta_id, modelo, columnas, caminos, creada)
             VALUES ('l', ?1, 'Cotizaciones', 'e', 'cotizacion', '[]', '[]', 'x')",
            "INSERT INTO lista_filas (id, organizacion_id, lista_id, nombre, estado, camino, mensaje, telefonos, creada)
             VALUES ('f1', ?1, 'l', 'Ferretería', 'listo', 'whatsapp', 'Hola', '601 000 0001, +57 300 000-0001', 'x'),
                    ('f2', ?1, 'l', 'Concretos', 'listo', 'whatsapp', 'Hola', '573000000002', 'x')",
            "INSERT INTO envio_cola (id, organizacion_id, lista_id, fila_id, canal, destino, texto, estado, creado)
             VALUES ('a', ?1, 'l', 'f1', 'whatsapp', '573000000001@s.whatsapp.net', 'Hola', 'en_cola', 'x'),
                    ('c', ?1, 'l', 'f2', 'whatsapp', '573000000002@s.whatsapp.net', 'Hola', 'en_cola', 'x')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let estado = |id: &'static str| {
            let pool = pool.clone();
            async move {
                sqlx::query_scalar::<_, String>("SELECT estado FROM envio_cola WHERE id = ?")
                    .bind(id)
                    .fetch_one(&pool)
                    .await
                    .unwrap()
            }
        };
        let cambiar = |sql: &'static str| {
            let pool = pool.clone();
            async move { sqlx::query(sql).execute(&pool).await.unwrap() }
        };
        // Se miró: el celular de la fila tiene WhatsApp (de nada a un número que ya estaba). No cancela.
        cambiar("UPDATE lista_filas SET whatsapp = '573000000001' WHERE id = 'f1'").await;
        assert_eq!(estado("a").await, "en_cola");
        // Otro número que no estaba en los teléfonos, sí.
        cambiar("UPDATE lista_filas SET whatsapp = '573000000077' WHERE id = 'f2'").await;
        assert_eq!(estado("c").await, "cancelado");
        // Cambiar el que ya había, también.
        cambiar("UPDATE envio_cola SET estado = 'en_cola' WHERE id = 'a'").await;
        cambiar("UPDATE lista_filas SET whatsapp = '573000000003' WHERE id = 'f1'").await;
        assert_eq!(estado("a").await, "cancelado");
        // Y que se miró y no tiene WhatsApp (queda vacío), también.
        cambiar("UPDATE envio_cola SET estado = 'en_cola' WHERE id = 'c'").await;
        cambiar("UPDATE lista_filas SET whatsapp = NULL WHERE id = 'f2'").await;
        cambiar("UPDATE envio_cola SET estado = 'en_cola' WHERE id = 'c'").await;
        cambiar("UPDATE lista_filas SET whatsapp = '' WHERE id = 'f2'").await;
        assert_eq!(estado("c").await, "cancelado");
    }

    /// Versión 3.8 (n.º 535 y 549-551): la 0037 sobre una base hasta la 0036 con una lista en la cola y un resumen. Si
    /// cambia el contacto o el camino de una fila, lo suyo que esperaba en la cola queda cancelado (lo que ya salió o
    /// está en duda, no); cambiar otra cosa (el mensaje, el nombre) no lo toca. El resumen de antes queda con la huella
    /// del archivo y sin autor.
    #[tokio::test]
    async fn la_0037_cancela_lo_de_la_cola_si_cambia_el_contacto() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(36, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO listas (id, organizacion_id, nombre, etiqueta_id, modelo, columnas, caminos, creada)
             VALUES ('l', ?1, 'Cotizaciones', 'e', 'cotizacion', '[]', '[]', 'x')",
            "INSERT INTO lista_filas (id, organizacion_id, lista_id, nombre, estado, camino, mensaje, telefonos, creada)
             VALUES ('f1', ?1, 'l', 'Ferretería', 'listo', 'whatsapp', 'Hola', '573000000001', 'x'),
                    ('f2', ?1, 'l', 'Concretos', 'listo', 'whatsapp', 'Hola', '573000000002', 'x')",
            "INSERT INTO envio_cola (id, organizacion_id, lista_id, fila_id, canal, destino, texto, estado, creado)
             VALUES ('a', ?1, 'l', 'f1', 'whatsapp', '573000000001@s.whatsapp.net', 'Hola', 'en_cola', 'x'),
                    ('b', ?1, 'l', 'f1', 'whatsapp', '573000000001@s.whatsapp.net', 'Hola', 'dudoso', 'x'),
                    ('c', ?1, 'l', 'f2', 'whatsapp', '573000000002@s.whatsapp.net', 'Hola', 'en_cola', 'x')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, marca, creado)
             VALUES ('w', ?1, '573000000001@s.whatsapp.net', 0, 'trabajo', 'x')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m', ?1, 'w', 'M', '57', 1, '2026-12-17T15:00:00Z', '', 'document', 'x')",
            "INSERT INTO wa_adjuntos (id, organizacion_id, mensaje_id, nombre, tipo, ruta, huella)
             VALUES ('ad', ?1, 'm', 'acta.pdf', 'document', 'whatsapp/medios/x/acta.pdf', 'h1')",
            "INSERT INTO claude_archivos (adjunto_id, organizacion_id, huella, paginas, extraido, resumen, resumido)
             VALUES ('ad', ?1, 'h1', '{}', 'x', 'Acta', 'x')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let estados = || async {
            sqlx::query_as::<_, (String, String)>("SELECT id, estado FROM envio_cola ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap()
        };
        let par = |a: &str, b: &str| (a.to_string(), b.to_string());
        // Cambiar el mensaje o el nombre no toca la cola (eso lo mira la cola misma antes de mandar).
        sqlx::query("UPDATE lista_filas SET nombre = 'Ferretería Sur', mensaje = 'Hola 2', camino = 'whatsapp'")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            estados().await,
            [par("a", "en_cola"), par("b", "dudoso"), par("c", "en_cola")]
        );
        sqlx::query("UPDATE lista_filas SET telefonos = '573000000009' WHERE id = 'f1'")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE lista_filas SET camino = 'correo' WHERE id = 'f2'")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            estados().await,
            [
                par("a", "cancelado"),
                par("b", "dudoso"),
                par("c", "cancelado")
            ]
        );
        let error: String = sqlx::query_scalar("SELECT error FROM envio_cola WHERE id = 'a'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(error.contains("Se cambió el contacto"), "{error}");
        let (huella, por): (Option<String>, Option<String>) = sqlx::query_as(
            "SELECT resumen_huella, resumido_por FROM claude_archivos WHERE adjunto_id = 'ad'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((huella.as_deref(), por), (Some("h1"), None));
    }

    /// 0.4.4 claude (0046): la cola se rehace sin perder nada (con su disparador, que sigue cancelando si cambia el
    /// contacto), acepta lo que Claude envía a pedido del usuario (sin lista ni fila, con `sale`) y una de lista sigue
    /// necesitando su lista y su fila; las acciones de antes quedan como no directas.
    #[tokio::test]
    async fn la_0046_cola_de_claude_y_acciones_directas() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(44, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO listas (id, organizacion_id, nombre, etiqueta_id, modelo, columnas, caminos, creada)
             VALUES ('l', ?1, 'Cotizaciones', 'e', 'cotizacion', '[]', '[]', 'x')",
            "INSERT INTO lista_filas (id, organizacion_id, lista_id, nombre, estado, camino, mensaje, telefonos, creada)
             VALUES ('f1', ?1, 'l', 'Ferretería', 'listo', 'whatsapp', 'Hola', '573000000001', 'x')",
            "INSERT INTO envio_cola (id, organizacion_id, lista_id, fila_id, canal, destino, texto, estado, creado, desde)
             VALUES ('a', ?1, 'l', 'f1', 'whatsapp', '573000000001@s.whatsapp.net', 'Hola', 'en_cola', 'x', '573000000099'),
                    ('b', ?1, 'l', 'f1', 'whatsapp', '573000000001@s.whatsapp.net', 'Hola', 'enviado', 'x', NULL)",
            "INSERT INTO claude_acciones (id, organizacion_id, tipo, datos, creada) VALUES ('ac', ?1, 'chats', '{}', 'x')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let filas: Vec<(String, String, Option<String>, Option<String>)> =
            sqlx::query_as("SELECT id, estado, desde, sale FROM envio_cola ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            filas,
            [
                (
                    "a".into(),
                    "en_cola".into(),
                    Some("573000000099".into()),
                    None
                ),
                ("b".into(), "enviado".into(), None, None)
            ]
        );
        let directa: i64 = sqlx::query_scalar("SELECT directa FROM claude_acciones")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(directa, 0);
        // Lo de Claude: sin lista ni fila. Uno de lista sin su fila no entra.
        sqlx::query(
            "INSERT INTO envio_cola (id, organizacion_id, origen, canal, destino, texto, creado, sale)
             VALUES ('c', ?1, 'claude', 'whatsapp', '573000000002@s.whatsapp.net', 'Voy tarde', 'x', 'y')",
        )
        .bind(&o)
        .execute(&pool)
        .await
        .unwrap();
        assert!(
            sqlx::query(
                "INSERT INTO envio_cola (id, organizacion_id, canal, destino, texto, creado)
                 VALUES ('d', ?1, 'whatsapp', '573000000003@s.whatsapp.net', 'x', 'x')",
            )
            .bind(&o)
            .execute(&pool)
            .await
            .is_err()
        );
        // El disparador sigue: cambiar el contacto de la fila cancela lo suyo que esperaba (no lo de Claude).
        sqlx::query("UPDATE lista_filas SET telefonos = '573000000009' WHERE id = 'f1'")
            .execute(&pool)
            .await
            .unwrap();
        let estados: Vec<String> = sqlx::query_scalar("SELECT estado FROM envio_cola ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(estados, ["cancelado", "enviado", "en_cola"]);
        // Borrar la lista (sus filas y ella, como la app) se lleva lo suyo, no lo de Claude.
        for sql in [
            "DELETE FROM lista_filas WHERE lista_id = 'l'",
            "DELETE FROM listas WHERE id = 'l'",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let quedan: Vec<String> = sqlx::query_scalar("SELECT id FROM envio_cola")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(quedan, ["c"]);
    }

    /// La 0015 sobre una base con propuestas: las conserva, acepta las de la nota de cada chat y deja una sola
    /// conversación abierta de Claude por chat.
    #[tokio::test]
    async fn la_0015_conserva_las_propuestas_y_una_conversacion_abierta_por_chat() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(14, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, creada)
             VALUES ('p1', ?1, 'wa_chat', 'c1', 'persona', 'a@b.example', '2026-01-01')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let valor: String = sqlx::query_scalar("SELECT valor FROM propuestas WHERE id = 'p1'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(valor, "a@b.example");
        for sql in [
            "INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, creada)
             VALUES ('p2', ?1, 'wa_chat', 'c1', 'como_hablo', 'De usted', '2026-01-02')",
            "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, creada) VALUES ('v1', ?1, 'c1', 'x')",
            "INSERT INTO claude_notas (organizacion_id, chat_id, como_hablo, actualizada) VALUES (?1, 'c1', 'De tú', 'x')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        let otra = "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, creada) VALUES ('v2', ?1, 'c1', 'x')";
        assert!(
            sqlx::query(otra).bind(&o).execute(&pool).await.is_err(),
            "una abierta por chat"
        );
        sqlx::query("UPDATE claude_conversaciones SET cerrada = 'y'")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(otra).bind(&o).execute(&pool).await.unwrap();
    }

    /// La 0005 sobre una base con correos, mensajes y puntos de lectura: todo queda en el buscador y los
    /// puntos de lectura siguen (no se vuelve a bajar nada).
    #[tokio::test]
    async fn la_0005_pone_lo_guardado_en_el_buscador_y_conserva_los_puntos_de_lectura() {
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("tablero.db");
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(&ruta)
                .create_if_missing(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(4, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
             VALUES ('k', ?1, 'a@b.example', 'gmail', 'k', '2026-01-01')",
            "INSERT INTO cuentas_carpetas VALUES ('k', ?1, 'recibidos', 7, 3376, NULL, '2026-01-01')",
            "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, asunto, texto, ruta_eml, fecha, creado)
             VALUES ('c', ?1, 'k', 'm', 'recibidos', 'Interventoría', 'cronograma', 'x', '2026-01-02', '2026-01-01')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
             VALUES ('w', ?1, 'g@g.us', 'Comité', 1, '2026-01-01')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m', ?1, 'w', 'M', '57', 0, '2026-01-03', 'Cronogramas listos', 'texto', '2026-01-01')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let cursor: i64 = sqlx::query_scalar("SELECT ultimo_uid FROM cuentas_carpetas")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(cursor, 3376);
        let hallados: Vec<String> = sqlx::query_scalar(
            "SELECT objeto_id FROM busqueda WHERE busqueda MATCH '\"cronograma\"*' ORDER BY fecha",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(hallados, ["c", "m"]);
        let por_titulo: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM busqueda WHERE busqueda MATCH 'interventoria'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(por_titulo, 1, "sin tildes");
    }

    /// La 0020 (reemplaza lo de la 0006): un chat que cambia de nombre se encuentra por el nombre nuevo, sin reescribir
    /// el buscador de todos sus mensajes.
    #[tokio::test]
    async fn la_0020_el_nombre_de_los_chats_va_en_su_propio_buscador() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(16, &pool).await.unwrap();
        let o = org().id;
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
             VALUES ('w', ?1, 'g@g.us', 'Comité', 1, '2026-01-01')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m', ?1, 'w', 'M', '57', 0, '2026-01-03', 'listos', 'texto', '2026-01-01')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let cuenta = |sql: &'static str| {
            let pool = pool.clone();
            async move {
                sqlx::query_scalar::<_, i64>(sql)
                    .fetch_one(&pool)
                    .await
                    .unwrap()
            }
        };
        // El chat, en su buscador; los mensajes que ya estaban, en la tabla de filas con su fecha.
        assert_eq!(
            cuenta("SELECT COUNT(*) FROM busqueda_chats WHERE busqueda_chats MATCH 'comite'").await,
            1
        );
        assert_eq!(
            cuenta(
                "SELECT COUNT(*) FROM busqueda_filas f JOIN busqueda b ON b.rowid = f.fila
                    WHERE f.objeto_id = 'm' AND f.tipo = 'wa' AND f.fecha = b.fecha"
            )
            .await,
            1
        );
        // Cambiar el nombre toca una sola fila; un chat nuevo entra solo y uno borrado sale.
        for sql in [
            "UPDATE wa_chats SET nombre = 'Obra C002' WHERE id = 'w'",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
             VALUES ('w2', ?1, '57@s.whatsapp.net', 'Residente', 0, '2026-01-01')",
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m2', ?1, 'w2', 'M2', '57', 0, '2026-01-04', 'hola', 'texto', '2026-01-01')",
        ] {
            sqlx::query(sql).bind(&o).execute(&pool).await.unwrap();
        }
        assert_eq!(
            cuenta("SELECT COUNT(*) FROM busqueda_chats WHERE busqueda_chats MATCH 'comite'").await,
            0
        );
        assert_eq!(
            cuenta("SELECT COUNT(*) FROM busqueda_chats WHERE busqueda_chats MATCH 'c002'").await,
            1
        );
        // Un mensaje nuevo entra con el nombre de su chat: «nombre del chat + palabra» lo encuentra.
        assert_eq!(
            cuenta("SELECT COUNT(*) FROM busqueda WHERE busqueda MATCH 'residente'").await,
            1
        );
        // Lo nuevo entra también en la tabla de filas, con la fila que le tocó en el buscador.
        assert_eq!(
            cuenta(
                "SELECT COUNT(*) FROM busqueda_filas f JOIN busqueda b ON b.rowid = f.fila
                    WHERE f.objeto_id = 'm2' AND b.objeto_id = 'm2'"
            )
            .await,
            1
        );
        let r = crate::busqueda::buscar(&pool, &o, "c002", None, 50)
            .await
            .unwrap();
        assert_eq!(
            r.iter()
                .map(|h| (h.chat_id.as_deref(), h.titulo.as_str()))
                .collect::<Vec<_>>(),
            [(Some("w"), "Obra C002")]
        );
        let r = crate::busqueda::buscar(&pool, &o, "listos", None, 50)
            .await
            .unwrap();
        assert_eq!(r[0].titulo, "Obra C002", "el nombre de hoy del chat");
        sqlx::query(
            "INSERT INTO wa_mensajes (id, organizacion_id, chat_id, canal_id, remitente, mio, fecha, texto, tipo, creado)
             VALUES ('m3', ?1, 'w', 'M3', '57', 0, '2026-01-05', 'acta lista', 'texto', '2026-01-01')",
        )
        .bind(&o)
        .execute(&pool)
        .await
        .unwrap();
        let r = crate::busqueda::buscar(&pool, &o, "obra acta", None, 50)
            .await
            .unwrap();
        assert_eq!(
            r.iter().map(|h| h.objeto_id.as_str()).collect::<Vec<_>>(),
            ["m3"],
            "el nombre del chat y una palabra del mensaje"
        );
        sqlx::query("DELETE FROM wa_mensajes WHERE id = 'm3'")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM wa_mensajes WHERE chat_id = 'w2'")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM wa_chats WHERE id = 'w2'")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(cuenta("SELECT COUNT(*) FROM busqueda_chats").await, 1);
    }

    /// 0028 (versión 3.3): los nombres de los contactos (por número propio), las fotos y «Claude puede leer este
    /// chat», que abre un chat personal a Claude aunque cambie la marca, hasta que el usuario lo apague.
    #[tokio::test]
    async fn la_0028_contactos_fotos_y_chats_que_claude_puede_leer() {
        let tmp = ::pruebas::carpeta();
        let pool = abrir(&tmp.path().join("tablero.db")).await.unwrap();
        for sql in [
            "INSERT INTO organizaciones VALUES ('o', 'x', '2026-01-01')",
            "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada) VALUES ('n1', 'o', 'Obra', '573000000002', 'x')",
            "INSERT INTO wa_contactos (organizacion_id, propio, jid, agenda, actualizado)
             VALUES ('o', '573000000002', '573000000001@s.whatsapp.net', 'Ana', 'x'),
                    ('o', '573000000003', '573000000001@s.whatsapp.net', 'Prima Ana', 'x')",
            "INSERT INTO wa_fotos (organizacion_id, cuenta_id, jid, revisada) VALUES ('o', 'n1', 'g@g.us', 'x')",
            "UPDATE wa_cuentas SET contactos_repasados = '2026-12-17T00:00:00Z'",
            "INSERT INTO etiquetas (id, organizacion_id, nombre, creada) VALUES ('p', 'o', 'Personal', 'x')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, marca, creado) VALUES
                 ('t', 'o', 't@g.us', 1, 'trabajo', 'x'), ('s', 'o', 's@g.us', 1, 'sin_decidir', 'x')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let vistos = || async {
            sqlx::query_scalar::<_, String>("SELECT id FROM claude_chats ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap()
        };
        assert_eq!(vistos().await, ["t"], "viene apagado");
        sqlx::query("UPDATE wa_chats SET claude_lee = 1 WHERE id = 's'")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(vistos().await, ["s", "t"]);
        // Sigue aunque lo marquen personal.
        sqlx::query(
            "INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado)
             VALUES ('o', 'p', 'wa_chat', 's', 'manual', 'x')",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(vistos().await, ["s", "t"]);
        assert!(
            sqlx::query("UPDATE wa_chats SET claude_lee = 2 WHERE id = 's'")
                .execute(&pool)
                .await
                .is_err()
        );
    }

    /// 0029 (versión 3.4): cada mensaje de Claude sabe desde qué chat se preguntó (los de las conversaciones viejas de
    /// cada chat lo recuperan; los de la principal quedan sin chat), los borradores saben dónde se pidieron y si los
    /// dejó el Vigilante, el Vigilante tiene su interruptor general y uno por etiqueta, y sus consultas se cuentan (lo
    /// contado antes se conserva).
    #[tokio::test]
    async fn la_0029_claude_por_chat_y_borradores() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(28, &pool).await.unwrap();
        for sql in [
            "INSERT INTO organizaciones VALUES ('o', 'x', '2026-01-01')",
            "INSERT INTO claude_conversaciones (id, organizacion_id, chat_id, creada, tipo) VALUES
                 ('vieja', 'o', 'w1', 'x', 'chat'), ('p', 'o', '', 'x', 'principal')",
            "INSERT INTO claude_mensajes (id, organizacion_id, conversacion_id, rol, texto, fecha) VALUES
                 ('m1', 'o', 'vieja', 'usuario', 'hola', 'x'), ('m2', 'o', 'p', 'usuario', 'hola', 'x')",
            "INSERT INTO claude_consultas VALUES ('q', 'o', 'x', 'panel')",
            "INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, creada)
             VALUES ('pr', 'o', 'wa_chat', 'w1', 'respuesta', 'Listo', 'x')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let chats: Vec<(String, Option<String>)> =
            sqlx::query_as("SELECT id, chat_id FROM claude_mensajes ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            chats,
            [
                ("m1".to_string(), Some("w1".to_string())),
                ("m2".into(), None)
            ]
        );
        let (pedido, automatica): (Option<String>, i64) =
            sqlx::query_as("SELECT pedido_en, automatica FROM propuestas")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!((pedido, automatica), (None, 0));
        for sql in [
            "INSERT INTO claude_consultas VALUES ('q2', 'o', 'x', 'borrador')",
            "INSERT INTO claude_vigilante (organizacion_id, prendido, actualizado) VALUES ('o', 0, 'x')",
            "INSERT INTO claude_vigilante_etiquetas VALUES ('o', 'e1', 'x')",
            "UPDATE propuestas SET urgente = 1",
            "INSERT INTO claude_revisados VALUES ('o', 'w1', '2026-12-16T10:00:00Z')",
            "UPDATE propuestas SET automatica = 1, pedido_en = 'w2'",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let consultas: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM claude_consultas")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(consultas, 2);
        for malo in [
            "INSERT INTO claude_consultas VALUES ('q3', 'o', 'x', 'otra')",
            "UPDATE propuestas SET automatica = 2",
            "UPDATE claude_vigilante SET avisar = 3",
            "INSERT INTO claude_vigilante_etiquetas VALUES ('o', 'e1', 'y')",
        ] {
            assert!(sqlx::query(malo).execute(&pool).await.is_err(), "{malo}");
        }
    }

    /// 0030 (versión 3.5): las subetiquetas cuelgan de su madre; filtrar por la madre trae también lo de sus
    /// subetiquetas sin repetir; el Claude de una madre prende el de sus subetiquetas (Personal nunca); el Vigilante
    /// de la madre vale para sus subetiquetas; las carpetas de cada etiqueta y la sesión de cada borrador se guardan.
    #[tokio::test]
    async fn la_0030_subetiquetas() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(29, &pool).await.unwrap();
        for sql in [
            "INSERT INTO organizaciones VALUES ('o', 'x', '2026-01-01')",
            "INSERT INTO etiquetas (id, organizacion_id, nombre, creada) VALUES
                 ('cot', 'o', 'Cotizaciones', 'x'), ('per', 'o', 'Personal', 'x')",
            "INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado) VALUES
                 ('o', 'cot', 'wa_chat', 'w0', 'manual', 'x')",
            "INSERT INTO propuestas (id, organizacion_id, objeto_tipo, objeto_id, tipo, valor, creada)
             VALUES ('pr', 'o', 'wa_chat', 'w1', 'respuesta', 'Listo', 'x')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        // Lo de antes sigue: sin madre, y la propuesta sin sesión.
        let madre: Option<String> =
            sqlx::query_scalar("SELECT madre_id FROM etiquetas WHERE id = 'cot'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(madre, None);
        let sesion: Option<String> = sqlx::query_scalar("SELECT sesion FROM propuestas")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(sesion, None);
        for sql in [
            "INSERT INTO etiquetas (id, organizacion_id, nombre, creada, madre_id) VALUES
                 ('a', 'o', 'Empresa A', 'x', 'cot'), ('b', 'o', 'Empresa B', 'x', 'cot')",
            "INSERT INTO etiquetados (organizacion_id, etiqueta_id, objeto_tipo, objeto_id, origen, creado) VALUES
                 ('o', 'a', 'wa_chat', 'w1', 'manual', 'x'), ('o', 'b', 'wa_chat', 'w2', 'manual', 'x'),
                 ('o', 'cot', 'wa_chat', 'w1', 'manual', 'x')",
            "INSERT INTO claude_etiqueta_carpetas VALUES ('o', 'a', 'C:\\Cotizaciones\\A', 'x')",
            "UPDATE propuestas SET sesion = '00000000-0000-4000-8000-000000000001'",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let de = |etiqueta: &'static str| {
            let pool = pool.clone();
            async move {
                sqlx::query_scalar::<_, String>(
                    "SELECT objeto_id FROM etiquetados_con_madre WHERE etiqueta_id = ? ORDER BY objeto_id",
                )
                .bind(etiqueta)
                .fetch_all(&pool)
                .await
                .unwrap()
            }
        };
        assert_eq!(
            de("cot").await,
            ["w0", "w1", "w2"],
            "la madre trae lo suyo y lo de sus subetiquetas, sin repetir"
        );
        assert_eq!(de("a").await, ["w1"]);
        let activas = |vista: &'static str| {
            let pool = pool.clone();
            async move {
                sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(format!(
                    "SELECT etiqueta_id FROM {vista} ORDER BY etiqueta_id"
                )))
                .fetch_all(&pool)
                .await
                .unwrap()
            }
        };
        assert!(activas("claude_etiquetas_activas").await.is_empty());
        sqlx::query("INSERT INTO claude_etiquetas VALUES ('o', 'cot', 'x'), ('o', 'per', 'x')")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            activas("claude_etiquetas_activas").await,
            ["a", "b", "cot"],
            "Personal nunca"
        );
        // Una subetiqueta con su propia fila no se prende sola: va con su madre.
        for sql in [
            "DELETE FROM claude_etiquetas WHERE etiqueta_id = 'cot'",
            "INSERT INTO claude_etiquetas VALUES ('o', 'a', 'x')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        assert!(activas("claude_etiquetas_activas").await.is_empty());
        sqlx::query("INSERT INTO claude_vigilante_etiquetas VALUES ('o', 'b', 'x')")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(activas("claude_vigilante_activas").await, ["b"]);
        sqlx::query("INSERT INTO claude_vigilante_etiquetas VALUES ('o', 'cot', 'x')")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            activas("claude_vigilante_activas").await,
            ["a", "b", "cot"],
            "la madre vale para sus subetiquetas"
        );
        for malo in [
            "INSERT INTO etiquetas (id, organizacion_id, nombre, creada, madre_id) VALUES ('x', 'o', 'X', 'x', 'no-existe')",
            "INSERT INTO claude_etiqueta_carpetas VALUES ('o', 'a', 'C:\\Cotizaciones\\A', 'y')",
        ] {
            assert!(sqlx::query(malo).execute(&pool).await.is_err(), "{malo}");
        }
    }

    /// 0031 (versión 3.6): un correo o un chat se marca terminado o archivado una sola vez (marcar otra vez lo
    /// cambia); nada de otros estados ni otros tipos.
    #[tokio::test]
    async fn la_0031_terminado_y_archivado() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(30, &pool).await.unwrap();
        sqlx::query("INSERT INTO organizaciones VALUES ('o', 'x', '2026-01-01')")
            .execute(&pool)
            .await
            .unwrap();
        MIGRACIONES.run(&pool).await.unwrap();
        for sql in [
            "INSERT INTO claude_resumen_estados VALUES ('o', 'wa_chat', 'w', 'terminado', '2026-12-16T10:00:00Z')",
            "INSERT INTO claude_resumen_estados VALUES ('o', 'correo', 'c', 'archivado', '2026-12-16T10:00:00Z')",
            "INSERT INTO claude_resumen_estados VALUES ('o', 'wa_chat', 'w', 'archivado', '2026-12-17T10:00:00Z')
             ON CONFLICT (organizacion_id, objeto_tipo, objeto_id) DO UPDATE SET estado = excluded.estado,
                 fecha = excluded.fecha",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let w: (String, String) = sqlx::query_as(
            "SELECT estado, fecha FROM claude_resumen_estados WHERE objeto_tipo = 'wa_chat' AND objeto_id = 'w'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(w, ("archivado".into(), "2026-12-17T10:00:00Z".into()));
        for malo in [
            "INSERT INTO claude_resumen_estados VALUES ('o', 'wa_chat', 'x', 'pendiente', 'x')",
            "INSERT INTO claude_resumen_estados VALUES ('o', 'persona', 'x', 'terminado', 'x')",
            "INSERT INTO claude_resumen_estados VALUES ('o', 'correo', 'c', 'terminado', 'x')",
            "INSERT INTO claude_resumen_estados VALUES ('no-existe', 'correo', 'y', 'terminado', 'x')",
        ] {
            assert!(sqlx::query(malo).execute(&pool).await.is_err(), "{malo}");
        }
    }

    /// 0032 (versión 3.7): los agentes del orquestador, con su estado de una lista fija y lo hablado con cada uno
    /// (se borra con el agente); las consultas de los agentes y de «Que Claude proponga» se cuentan y las de antes
    /// siguen.
    #[tokio::test]
    async fn la_0032_agentes_del_orquestador() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(31, &pool).await.unwrap();
        for sql in [
            "INSERT INTO organizaciones VALUES ('o', 'x', '2026-01-01')",
            "INSERT INTO claude_consultas VALUES ('q1', 'o', '2026-12-17T10:00:00Z', 'borrador')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        for sql in [
            "INSERT INTO claude_agentes (id, organizacion_id, etiqueta_id, tarea, creado)
             VALUES ('a', 'o', 'e', 'Revisar cotizaciones', '2026-12-17T10:00:00Z')",
            "INSERT INTO claude_agentes (id, organizacion_id, chats, tarea, estado, creado, modelo)
             VALUES ('b', 'o', '[\"w1\"]', 'Responder', 'trabajando', '2026-12-17T10:00:00Z', 'sonnet')",
            "INSERT INTO claude_agentes_mensajes VALUES ('m', 'o', 'a', 'usuario', 'Revisar cotizaciones', 'x')",
            "INSERT INTO claude_consultas VALUES ('q2', 'o', '2026-12-17T10:00:00Z', 'agente')",
            "INSERT INTO claude_consultas VALUES ('q3', 'o', '2026-12-17T10:00:00Z', 'clasificar')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let a: (String, String, String) =
            sqlx::query_as("SELECT estado, chats, modelo FROM claude_agentes WHERE id = 'a'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(a, ("en_fila".into(), "[]".into(), String::new()));
        let consultas: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM claude_consultas")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(consultas, 3, "la de antes sigue");
        sqlx::query("DELETE FROM claude_agentes WHERE id = 'a'")
            .execute(&pool)
            .await
            .unwrap();
        let quedan: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM claude_agentes_mensajes")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(quedan, 0, "lo hablado se va con el agente");
        for malo in [
            "INSERT INTO claude_agentes (id, organizacion_id, tarea, estado, creado) VALUES ('c', 'o', 't', 'otro', 'x')",
            "INSERT INTO claude_agentes (id, organizacion_id, tarea, creado) VALUES ('d', 'no-existe', 't', 'x')",
            "INSERT INTO claude_agentes_mensajes VALUES ('n', 'o', 'no-hay', 'claude', 'x', 'x')",
            "INSERT INTO claude_agentes_mensajes VALUES ('n', 'o', 'b', 'sistema', 'x', 'x')",
            "INSERT INTO claude_consultas VALUES ('q4', 'o', 'x', 'otro')",
        ] {
            assert!(sqlx::query(malo).execute(&pool).await.is_err(), "{malo}");
        }
    }

    /// 0027 (versión 3.1, «se nota demasiado lag»): «Personas» y la cola de archivos salen de índices que tienen
    /// todo lo que piden, sin leer cada correo o mensaje (con su texto).
    #[tokio::test]
    async fn la_0027_personas_y_la_cola_leen_solo_indices() {
        let tmp = ::pruebas::carpeta();
        let pool = abrir(&tmp.path().join("tablero.db")).await.unwrap();
        for (sql, indice) in [
            (
                "SELECT LOWER(remitente), MAX(remitente_nombre), COUNT(*), MAX(fecha)
                 FROM correos INDEXED BY correos_personas
                 WHERE organizacion_id = 'o' AND carpeta = 'recibidos' AND origen = 'persona'
                   AND remitente IS NOT NULL GROUP BY LOWER(remitente)",
                "COVERING INDEX correos_personas",
            ),
            (
                "SELECT remitente, MAX(remitente_nombre), COUNT(*), MAX(fecha)
                 FROM wa_mensajes WHERE organizacion_id = 'o' AND mio = 0 AND remitente IS NOT NULL
                 GROUP BY remitente",
                "COVERING INDEX wa_mensajes_personas",
            ),
            (
                "SELECT chat_id, fecha, canal_id FROM wa_mensajes INDEXED BY wa_mensajes_cola WHERE id = 'm'",
                "COVERING INDEX wa_mensajes_cola",
            ),
        ] {
            let filas: Vec<(i64, i64, i64, String)> =
                sqlx::query_as(sqlx::AssertSqlSafe(format!("EXPLAIN QUERY PLAN {sql}")))
                    .fetch_all(&pool)
                    .await
                    .unwrap();
            let p = filas
                .into_iter()
                .map(|f| f.3)
                .collect::<Vec<_>>()
                .join(" | ");
            assert!(p.contains(indice), "{sql}: {p}");
        }
    }

    #[tokio::test]
    async fn la_0012_las_consultas_lentas_usan_su_indice() {
        let tmp = ::pruebas::carpeta();
        let pool = abrir(&tmp.path().join("tablero.db")).await.unwrap();
        let plan = |sql: &'static str| {
            let pool = pool.clone();
            async move {
                let filas: Vec<(i64, i64, i64, String)> =
                    sqlx::query_as(sqlx::AssertSqlSafe(format!("EXPLAIN QUERY PLAN {sql}")))
                        .fetch_all(&pool)
                        .await
                        .unwrap();
                filas
                    .into_iter()
                    .map(|f| f.3)
                    .collect::<Vec<_>>()
                    .join(" | ")
            }
        };
        for (sql, indice) in [
            (
                "SELECT COUNT(*) FROM correo_copias WHERE cuenta_id = 'k'",
                "correo_copias_por_cuenta",
            ),
            (
                "SELECT MAX(remitente_nombre) FROM correos WHERE organizacion_id = 'o' AND LOWER(remitente) = 'a'",
                "correos_por_remitente",
            ),
            (
                "SELECT id FROM wa_mensajes WHERE chat_id = 'w' ORDER BY fecha",
                "wa_mensajes_por_chat",
            ),
            (
                "SELECT id FROM correos WHERE organizacion_id = 'o' ORDER BY fecha DESC LIMIT 300",
                "correos_para_listas", // desde la 0020 (antes correos_por_fecha)
            ),
            (
                "SELECT COUNT(*) FROM claude_correos WHERE organizacion_id = 'o'",
                "correos_por_hilo",
            ),
            // 0021: «¿alguien más usa este archivo?» antes de borrarlo.
            (
                "SELECT 1 FROM correos WHERE ruta_eml = 'x'",
                "correos_por_ruta",
            ),
            (
                "SELECT 1 FROM adjuntos WHERE ruta = 'x'",
                "adjuntos_por_ruta",
            ),
            (
                "SELECT 1 FROM wa_adjuntos WHERE ruta = 'x'",
                "wa_adjuntos_por_ruta",
            ),
        ] {
            let p = plan(sql).await;
            assert!(p.contains(indice), "{sql}: {p}");
        }
        // La vista ya no recorre todas las etiquetas por cada correo.
        let p = plan("SELECT COUNT(*) FROM claude_correos WHERE organizacion_id = 'o'").await;
        assert!(!p.contains("SCAN x"), "{p}");
    }

    #[tokio::test]
    async fn todas_las_tablas_salvo_organizaciones_tienen_organizacion_id() {
        let tmp = ::pruebas::carpeta();
        let pool = abrir(&tmp.path().join("tablero.db")).await.unwrap();
        let tablas: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_master WHERE type = 'table'
             AND name NOT LIKE 'sqlite_%' AND name NOT IN ('_sqlx_migrations', 'organizaciones')
             AND name NOT LIKE 'busqueda_%'", // tablas internas del buscador (FTS5)
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert!(!tablas.is_empty());
        for tabla in tablas {
            let columnas: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?)")
                .bind(&tabla)
                .fetch_all(&pool)
                .await
                .unwrap();
            assert!(
                columnas.iter().any(|c| c == "organizacion_id"),
                "{tabla} sin organizacion_id"
            );
        }
    }

    #[tokio::test]
    async fn la_auditoria_solo_se_agrega() {
        let tmp = ::pruebas::carpeta();
        let pool = abrir(&tmp.path().join("tablero.db")).await.unwrap();
        asegurar_organizacion(&pool, &org()).await.unwrap();
        auditar(&pool, &org().id, "servicio", "prueba", None)
            .await
            .unwrap();
        assert!(
            sqlx::query("UPDATE auditoria SET accion = 'otra'")
                .execute(&pool)
                .await
                .is_err()
        );
        assert!(
            sqlx::query("DELETE FROM auditoria")
                .execute(&pool)
                .await
                .is_err()
        );
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM auditoria")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(n, 1);
    }

    #[tokio::test]
    async fn las_claves_foraneas_se_cumplen() {
        let tmp = ::pruebas::carpeta();
        let pool = abrir(&tmp.path().join("tablero.db")).await.unwrap();
        let sin_org = sqlx::query("INSERT INTO festivos (organizacion_id, fecha, nombre) VALUES ('no-existe', '2026-01-01', 'x')")
            .execute(&pool)
            .await;
        assert!(sin_org.is_err());
    }

    #[tokio::test]
    async fn solo_lectura_lee_pero_no_escribe() {
        let tmp = ::pruebas::carpeta();
        let ruta = tmp.path().join("tablero.db");
        let escritor = abrir(&ruta).await.unwrap();
        asegurar_organizacion(&escritor, &org()).await.unwrap();

        let lector = abrir_solo_lectura(&ruta).await.unwrap();
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM organizaciones")
            .fetch_one(&lector)
            .await
            .unwrap();
        assert_eq!(n, 1);
        assert!(
            sqlx::query("DELETE FROM organizaciones")
                .execute(&lector)
                .await
                .is_err()
        );

        // Con el escritor abierto, el lector sigue leyendo (WAL).
        asegurar_organizacion(
            &escritor,
            &Organizacion {
                nombre: "Otro nombre".into(),
                ..org()
            },
        )
        .await
        .unwrap();
        let nombre: String = sqlx::query_scalar("SELECT nombre FROM organizaciones")
            .fetch_one(&lector)
            .await
            .unwrap();
        assert_eq!(nombre, "Otro nombre");
    }

    /// 0045 (0.4.4 hoy, «Descartar» en Hoy): la tabla de marcas acepta `descartado` y conserva lo que tenía; los otros
    /// estados y tipos siguen sin valer.
    #[tokio::test]
    async fn la_0045_descartar_en_hoy() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(44, &pool).await.unwrap();
        for sql in [
            "INSERT INTO organizaciones VALUES ('o', 'x', '2026-01-01')",
            "INSERT INTO claude_resumen_estados VALUES ('o', 'wa_chat', 'w', 'terminado', '2026-12-16T10:00:00Z')",
            "INSERT INTO claude_resumen_estados VALUES ('o', 'correo', 'c', 'archivado', '2026-12-17T10:00:00Z')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        assert!(
            sqlx::query(
                "INSERT INTO claude_resumen_estados VALUES ('o', 'correo', 'd', 'descartado', 'x')"
            )
            .execute(&pool)
            .await
            .is_err(),
            "antes de la 0045 no existe"
        );
        MIGRACIONES.run(&pool).await.unwrap();
        let antes: Vec<(String, String, String, String)> = sqlx::query_as(
            "SELECT objeto_tipo, objeto_id, estado, fecha FROM claude_resumen_estados ORDER BY objeto_id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            antes,
            [
                (
                    "correo".into(),
                    "c".into(),
                    "archivado".into(),
                    "2026-12-17T10:00:00Z".into()
                ),
                (
                    "wa_chat".into(),
                    "w".into(),
                    "terminado".into(),
                    "2026-12-16T10:00:00Z".into()
                ),
            ]
        );
        sqlx::query(
            "INSERT INTO claude_resumen_estados VALUES ('o', 'correo', 'd', 'descartado', 'x')",
        )
        .execute(&pool)
        .await
        .unwrap();
        for malo in [
            "INSERT INTO claude_resumen_estados VALUES ('o', 'wa_chat', 'x', 'pendiente', 'x')",
            "INSERT INTO claude_resumen_estados VALUES ('o', 'persona', 'x', 'descartado', 'x')",
            "INSERT INTO claude_resumen_estados VALUES ('o', 'correo', 'c', 'descartado', 'x')",
            "INSERT INTO claude_resumen_estados VALUES ('no-existe', 'correo', 'y', 'descartado', 'x')",
        ] {
            assert!(sqlx::query(malo).execute(&pool).await.is_err(), "{malo}");
        }
    }

    /// 0.4.4 voz (0048): la cola de envío se rehace sin perder lo que tenía (una fila de una lista sigue igual y su
    /// disparador sigue cancelando si cambia el contacto); acepta notas de voz (`origen` 'voz', sin lista ni fila,
    /// solo por WhatsApp) y lo de Claude ('claude', como la 0046); una de una lista sigue pidiendo su lista y su fila.
    /// Borrar el chat borra sus notas y la cola se queda sin la nota.
    #[tokio::test]
    async fn la_0048_rehace_la_cola_para_las_notas_de_voz() {
        let tmp = ::pruebas::carpeta();
        let pool = SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(tmp.path().join("tablero.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
        MIGRACIONES.run_to(44, &pool).await.unwrap();
        let o = org().id;
        let correr = |sql: &'static str| {
            let (pool, o) = (pool.clone(), o.clone());
            async move { sqlx::query(sql).bind(&o).execute(&pool).await }
        };
        for sql in [
            "INSERT INTO organizaciones VALUES (?1, 'x', '2026-01-01')",
            "INSERT INTO listas (id, organizacion_id, nombre, etiqueta_id, modelo, columnas, caminos, creada)
             VALUES ('l', ?1, 'Proveedores', 'e', 'cotizacion', '[]', '[]', 'x')",
            "INSERT INTO lista_filas (id, organizacion_id, lista_id, nombre, telefonos, creada)
             VALUES ('f', ?1, 'l', 'Ferretería', '573000000001', 'x')",
            "INSERT INTO envio_cola (id, organizacion_id, lista_id, fila_id, canal, destino, nombre, texto, creado, desde)
             VALUES ('c1', ?1, 'l', 'f', 'whatsapp', '573000000001@s.whatsapp.net', 'Ferretería', 'Hola', 'x',
                     '573000000099')",
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, es_grupo, creado)
             VALUES ('w', ?1, '573000000002@s.whatsapp.net', 0, 'x')",
        ] {
            correr(sql).await.unwrap();
        }
        MIGRACIONES.run(&pool).await.unwrap();
        let antes: (String, String, String, Option<String>, String) = sqlx::query_as(
            "SELECT origen, lista_id, texto, desde, estado FROM envio_cola WHERE id = 'c1'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            antes,
            (
                "lista".into(),
                "l".into(),
                "Hola".into(),
                Some("573000000099".into()),
                "en_cola".into()
            )
        );
        for sql in [
            "INSERT INTO voz_audios (id, organizacion_id, chat_id, archivo, texto, voz, velocidad, segundos, forma, creado)
             VALUES ('a', ?1, 'w', 'voz-claude/audios/a.ogg', 'Buenos días', 0, 1.0, 3, x'00', 'x')",
            "INSERT INTO envio_cola (id, organizacion_id, origen, canal, destino, chat_id, texto, creado, sale, audio_id)
             VALUES ('v', ?1, 'voz', 'whatsapp', '573000000002@s.whatsapp.net', 'w', 'Buenos días', 'x', 'x', 'a')",
            "INSERT INTO envio_cola (id, organizacion_id, origen, canal, destino, texto, creado, sale)
             VALUES ('k', ?1, 'claude', 'correo', 'a@b.example', 'Hola', 'x', 'x')",
        ] {
            correr(sql).await.unwrap();
        }
        for sql in [
            // Una nota de voz no sale por correo; una de una lista necesita su lista y su fila.
            "INSERT INTO envio_cola (id, organizacion_id, origen, canal, destino, texto, creado)
             VALUES ('m1', ?1, 'voz', 'correo', 'a@b.example', 'x', 'x')",
            "INSERT INTO envio_cola (id, organizacion_id, canal, destino, texto, creado)
             VALUES ('m2', ?1, 'whatsapp', '573000000002@s.whatsapp.net', 'x', 'x')",
            "INSERT INTO envio_cola (id, organizacion_id, origen, canal, destino, texto, creado)
             VALUES ('m3', ?1, 'otro', 'whatsapp', '573000000002@s.whatsapp.net', 'x', 'x')",
        ] {
            assert!(correr(sql).await.is_err(), "{sql}");
        }
        // El disparador de la 0039 sigue: cambia el contacto de la fila y lo que esperaba se cancela.
        correr("UPDATE lista_filas SET telefonos = '573000000003' WHERE id = 'f'")
            .await
            .unwrap();
        let estado: String = sqlx::query_scalar("SELECT estado FROM envio_cola WHERE id = 'c1'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(estado, "cancelado");
        // Borrar el chat borra su nota; la fila de la cola queda sin ella.
        correr("DELETE FROM wa_chats WHERE id = 'w'").await.unwrap();
        let notas: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM voz_audios")
            .fetch_one(&pool)
            .await
            .unwrap();
        let audio: Option<String> =
            sqlx::query_scalar("SELECT audio_id FROM envio_cola WHERE id = 'v'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!((notas, audio), (0, None));
    }
}
