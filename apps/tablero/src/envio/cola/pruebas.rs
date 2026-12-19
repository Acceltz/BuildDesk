//! Pruebas de la cola de envío. NINGUNA envía de verdad: WhatsApp sale por la salida de mentira
//! (`motor::salida::Mentira`) a través de `envio::por_cola`, y el correo queda anotado en una lista.

use std::sync::Mutex;

use chrono::{NaiveDate, NaiveTime, Weekday};
use whatsapp::motor::salida::{Forma, Hecho, Mentira, Salida, Salio};

use super::*;

const CHAT: &str = "573000000001@s.whatsapp.net";

/// La salida de mentira, que además puede fallar con los textos que se le den (uno por mensaje).
#[derive(Default)]
struct ConFallas {
    mentira: Mentira,
    fallas: Mutex<Vec<String>>,
}

impl ConFallas {
    fn fallar(&self, e: &str) {
        self.fallas.lock().unwrap().push(e.to_string());
    }
}

impl Salida for ConFallas {
    async fn texto(
        &self,
        chat: &str,
        texto: &str,
        desde: Option<&str>,
    ) -> whatsapp::Resultado<Salio> {
        let falla = {
            let mut f = self.fallas.lock().unwrap();
            (!f.is_empty()).then(|| f.remove(0))
        };
        match falla {
            Some(e) => Err(whatsapp::Error::Canal(e)),
            None => self.mentira.texto(chat, texto, desde).await,
        }
    }
    async fn sticker(&self, c: &str, w: &[u8], d: Option<&str>) -> whatsapp::Resultado<Salio> {
        self.mentira.sticker(c, w, d).await
    }
    async fn gif(
        &self,
        c: &str,
        m: &[u8],
        f: Forma,
        d: Option<&str>,
    ) -> whatsapp::Resultado<Salio> {
        self.mentira.gif(c, m, f, d).await
    }
    async fn editar(&self, c: &str, m: &str, t: &str, d: &str) -> whatsapp::Resultado<Salio> {
        self.mentira.editar(c, m, t, d).await
    }
    async fn borrar(&self, c: &str, m: &str, d: &str) -> whatsapp::Resultado<Salio> {
        self.mentira.borrar(c, m, d).await
    }
    async fn reaccionar(
        &self,
        c: &str,
        m: &str,
        mio: bool,
        e: &str,
        d: Option<&str>,
    ) -> whatsapp::Resultado<Salio> {
        self.mentira.reaccionar(c, m, mio, e, d).await
    }
}

/// Los canales de las pruebas: WhatsApp por `envio::por_cola` con la salida de mentira; el correo se anota (y mira
/// el interruptor, como `envio::correo`).
struct Prueba {
    pool: SqlitePool,
    salida: ConFallas,
    correos: Mutex<Vec<(String, Borrador)>>,
    aviso: Mutex<Option<String>>,
    /// Desde qué número propio salió cada WhatsApp (n.º 554).
    desdes: Mutex<Vec<Option<String>>>,
}

impl Canales for Prueba {
    async fn aviso_whatsapp(&self, _: &str, _: Option<&str>) -> Option<String> {
        self.aviso.lock().unwrap().clone()
    }
    async fn whatsapp(
        &self,
        config: &Config,
        jid: &str,
        texto: &str,
        desde: Option<&str>,
    ) -> Result<()> {
        super::super::por_cola(&self.pool, config, &self.salida, jid, texto, desde).await?;
        self.desdes.lock().unwrap().push(desde.map(String::from));
        Ok(())
    }
    async fn correo(&self, config: &Config, cuenta_id: &str, b: &Borrador) -> Result<()> {
        super::super::permitido(config)?;
        self.correos
            .lock()
            .unwrap()
            .push((cuenta_id.to_string(), b.clone()));
        Ok(())
    }
}

impl Prueba {
    fn whatsapps(&self) -> Vec<(String, String)> {
        self.salida
            .mentira
            .hechos()
            .into_iter()
            .filter_map(|h| match h {
                Hecho::Texto { chat, texto } => Some((chat, texto)),
                _ => None,
            })
            .collect()
    }
}

/// Una lista inventada: una fila por cada camino (chat, número nuevo, correo, correo con el que ya se habló,
/// llamar), una sin aprobar y una ya enviada. El envío prendido solo en esta copia de la configuración.
async fn base() -> (::pruebas::Temporal, SqlitePool, Config, Prueba) {
    let (tmp, _, pool, config) = crate::prueba::base(|c| {
        c.envio.prendido = true;
        c.whatsapp.motor = true;
    })
    .await;
    let org = config.organizacion.id.clone();
    for sql in [
        "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, creado)
         VALUES ('c1', ?1, '573000000001@s.whatsapp.net', 'Concretos del Norte', 0, 'x')",
        "INSERT INTO cuentas_correo (id, organizacion_id, direccion, proveedor, clave, creada)
         VALUES ('cu1', ?1, 'obra@empresa.example', 'imap', 'correo-x', '2026-01-01'),
                ('cu2', ?1, 'otra@empresa.example', 'imap', 'correo-y', '2026-01-02')",
        "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, para, asunto, fecha,
                              ruta_eml, creado)
         VALUES ('m1', ?1, 'cu2', 'id1', 'recibidos', 'Ventas <ventas@concretos.example>', 'otra@empresa.example',
                 'Cotización', '2026-03-01T00:00:00Z', 'x', 'x')",
        "INSERT INTO listas (id, organizacion_id, nombre, etiqueta_id, modelo, columnas, caminos, creada)
         VALUES ('l1', ?1, 'Cotizaciones de concreto', 'e', 'cotizacion', '[]', '[]', 'x'),
                ('l2', ?1, 'Otra lista', 'e', 'cotizacion', '[]', '[]', 'x')",
        "INSERT INTO lista_filas (id, organizacion_id, lista_id, nombre, estado, camino, mensaje, chat_id, whatsapp,
                                  telefonos, correos, correo_existente, creada) VALUES
           ('f1', ?1, 'l1', 'Concretos del Norte', 'listo', 'chat', ' Hola, ¿nos actualiza el precio? ', 'c1', NULL,
            '', '', NULL, '2026-01-01T00:00:01Z'),
           ('f2', ?1, 'l1', 'Ferretería Sur', 'listo', 'whatsapp', 'Buenos días', NULL, '573000000002', '', '', NULL,
            '2026-01-01T00:00:02Z'),
           ('f3', ?1, 'l1', 'Agregados', 'listo', 'correo', 'Cordial saludo', NULL, NULL, '',
            'compras@agregados.example, otro@agregados.example', NULL, '2026-01-01T00:00:03Z'),
           ('f4', ?1, 'l1', 'Concretos Ventas', 'listo', 'correo_existente', 'Buenas tardes', NULL, NULL, '', '',
            'ventas@concretos.example', '2026-01-01T00:00:04Z'),
           ('f5', ?1, 'l1', 'Sin WhatsApp', 'listo', 'llamar', 'Hola', NULL, NULL, '573000000005', '', NULL,
            '2026-01-01T00:00:05Z'),
           ('f6', ?1, 'l1', 'Por revisar', 'por_revisar', 'whatsapp', 'Hola', NULL, '573000000006', '', '', NULL,
            '2026-01-01T00:00:06Z'),
           ('f7', ?1, 'l1', 'Ya enviado', 'enviado', 'whatsapp', 'Hola', NULL, '573000000007', '', '', NULL,
            '2026-01-01T00:00:07Z'),
           ('g1', ?1, 'l2', 'De la otra lista', 'listo', 'whatsapp', 'Hola', NULL, '573000000008', '', '', NULL,
            '2026-01-01T00:00:08Z')",
    ] {
        crate::prueba::sql(&pool, &org, sql).await;
    }
    let p = Prueba {
        pool: pool.clone(),
        salida: ConFallas::default(),
        correos: Mutex::new(Vec::new()),
        aviso: Mutex::new(None),
        desdes: Mutex::new(Vec::new()),
    };
    (tmp, pool, config, p)
}

/// Una hora de Colombia (UTC-5), la del PC en las pruebas. El 2026-12-18 es viernes.
fn a(t: &str) -> DateTime<FixedOffset> {
    DateTime::parse_from_rfc3339(&format!("{t}-05:00")).unwrap()
}

async fn estado(pool: &SqlitePool, fila: &str) -> (String, Option<String>) {
    sqlx::query_as("SELECT estado, enviado FROM lista_filas WHERE id = ?")
        .bind(fila)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn en_cola(pool: &SqlitePool, fila: &str) -> (String, i64) {
    sqlx::query_as(
        "SELECT estado, intentos FROM envio_cola WHERE fila_id = ? ORDER BY creado DESC, rowid DESC LIMIT 1",
    )
    .bind(fila)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[test]
fn el_horario_espera_al_dia_siguiente_con_horario() {
    let c = Cola::default();
    let t = |d: u32, h: &str| {
        NaiveDate::from_ymd_opt(2026, 12, d)
            .unwrap()
            .and_time(NaiveTime::parse_from_str(h, "%H:%M").unwrap())
    };
    assert_eq!(t(18, "10:00").weekday(), Weekday::Fri);
    assert!(en_horario(&c, t(18, "08:00")));
    assert!(en_horario(&c, t(18, "16:59")));
    assert!(!en_horario(&c, t(18, "17:00")));
    // Un viernes a las 17:01 espera hasta el sábado a las 8; el sábado a las 12:30, hasta el lunes.
    assert_eq!(proxima_apertura(&c, t(18, "17:01")), Some(t(19, "08:00")));
    assert!(en_horario(&c, t(19, "11:59")));
    assert_eq!(proxima_apertura(&c, t(19, "12:30")), Some(t(21, "08:00")));
    // Un domingo, hasta el lunes; muy temprano, hasta las 8 del mismo día.
    assert_eq!(proxima_apertura(&c, t(20, "10:00")), Some(t(21, "08:00")));
    assert_eq!(proxima_apertura(&c, t(21, "06:30")), Some(t(21, "08:00")));
    assert_eq!(proxima_apertura(&c, t(21, "09:15")), Some(t(21, "09:15")));
    // Sin ningún día con horario no sale nunca.
    let nunca = Cola {
        semana: Vec::new(),
        sabado: Vec::new(),
        ..Cola::default()
    };
    assert_eq!(proxima_apertura(&nunca, t(21, "09:15")), None);
}

#[test]
fn la_espera_al_azar_queda_dentro_del_rango() {
    let c = Cola::default();
    let esperas: Vec<i64> = (0..300).map(|_| espera(&c).num_seconds()).collect();
    assert!(
        esperas.iter().all(|s| (120..=360).contains(s)),
        "{esperas:?}"
    );
    let distintas: std::collections::BTreeSet<_> = esperas.iter().collect();
    assert!(distintas.len() > 20, "es al azar");
    let fija = Cola {
        espera_minima: 5,
        espera_maxima: 5,
        ..Cola::default()
    };
    assert_eq!(espera(&fija).num_seconds(), 300);
}

#[tokio::test]
async fn encolar_una_lista_pone_cada_fila_lista_una_sola_vez() {
    let (_tmp, pool, config, _) = base().await;
    let org = config.organizacion.id.clone();
    assert_eq!(
        encolar_lista(&pool, &config, "l1").await.unwrap().puestas,
        4
    );
    assert_eq!(
        encolar_lista(&pool, &config, "l1").await.unwrap().puestas,
        0,
        "sin repetir"
    );
    type FilaCola = (
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
    );
    let filas: Vec<FilaCola> =
        sqlx::query_as(
            "SELECT fila_id, canal, destino, chat_id, cuenta_id, asunto, texto FROM envio_cola ORDER BY creado, rowid",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
    let corto: Vec<_> = filas
        .iter()
        .map(|f| (f.0.as_str(), f.1.as_str(), f.2.as_str(), f.4.as_deref()))
        .collect();
    assert_eq!(
        corto,
        [
            ("f1", "whatsapp", CHAT, None),
            ("f2", "whatsapp", "573000000002@s.whatsapp.net", None),
            // Un correo nuevo sale por la primera cuenta (no se ha enviado nada); uno con el que ya se habló, por la
            // cuenta de esa conversación.
            ("f3", "correo", "compras@agregados.example", Some("cu1")),
            ("f4", "correo", "ventas@concretos.example", Some("cu2")),
        ]
    );
    assert_eq!(filas[0].3.as_deref(), Some("c1"));
    assert_eq!(filas[0].6, "Hola, ¿nos actualiza el precio?");
    assert_eq!(filas[2].5.as_deref(), Some("Cotizaciones de concreto"));
    assert_eq!(filas[0].5, None);
    let estados = estado_de_filas(&pool, &org, "l1").await.unwrap();
    assert_eq!(estados.len(), 4);
    assert!(estados.values().all(|e| e.estado == "en_cola"));
    assert!(!estados.contains_key("f5"), "«llamar» no va");
    // Una fila aprobada después entra en la vuelta siguiente; una que falló puede volver a encolarse.
    sqlx::query("UPDATE lista_filas SET estado = 'listo' WHERE id = 'f6'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE envio_cola SET estado = 'fallo' WHERE fila_id = 'f2'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        encolar_lista(&pool, &config, "l1").await.unwrap().puestas,
        2
    );
    assert_eq!(
        estado_de_filas(&pool, &org, "l1").await.unwrap()["f2"].estado,
        "en_cola"
    );
    assert!(encolar_lista(&pool, &config, "no-existe").await.is_err());
}

#[tokio::test]
async fn sale_de_a_uno_con_espera_y_la_fila_queda_enviada() {
    let (_tmp, pool, config, p) = base().await;
    encolar_lista(&pool, &config, "l1").await.unwrap();
    let primera = una_vuelta(&pool, &config, &p, a("2026-12-18T10:00:00"))
        .await
        .unwrap();
    assert!(matches!(primera, Vuelta::Salio(_)), "{primera:?}");
    assert_eq!(
        p.whatsapps(),
        [(
            CHAT.to_string(),
            "Hola, ¿nos actualiza el precio?".to_string()
        )]
    );
    let (e, cuando) = estado(&pool, "f1").await;
    assert_eq!(
        (e.as_str(), cuando.as_deref()),
        ("enviado", Some("2026-12-18T15:00:00Z"))
    );
    assert_eq!(en_cola(&pool, "f1").await, ("enviado".into(), 1));
    // Enseguida no sale otro: espera entre 2 y 6 minutos.
    let Vuelta::Esperando(hasta) = una_vuelta(&pool, &config, &p, a("2026-12-18T10:00:30"))
        .await
        .unwrap()
    else {
        panic!("debía esperar");
    };
    let espera = hasta - a("2026-12-18T10:00:00").with_timezone(&Utc);
    assert!((120..=360).contains(&espera.num_seconds()), "{espera}");
    assert_eq!(p.whatsapps().len(), 1);
    // Después de la espera sale el siguiente, a un número nuevo; luego los dos correos.
    for (i, hora) in ["10:07", "10:14", "10:21"].iter().enumerate() {
        let v = una_vuelta(&pool, &config, &p, a(&format!("2026-12-18T{hora}:00")))
            .await
            .unwrap();
        assert!(matches!(v, Vuelta::Salio(_)), "{i} {v:?}");
    }
    assert_eq!(p.whatsapps()[1].0, "573000000002@s.whatsapp.net");
    let correos = p.correos.lock().unwrap().clone();
    assert_eq!(correos.len(), 2);
    assert_eq!(correos[0].0, "cu1");
    assert_eq!(
        (
            correos[0].1.para.as_str(),
            correos[0].1.asunto.as_str(),
            correos[0].1.texto.as_str()
        ),
        (
            "compras@agregados.example",
            "Cotizaciones de concreto",
            "Cordial saludo"
        )
    );
    for f in ["f1", "f2", "f3", "f4"] {
        assert_eq!(estado(&pool, f).await.0, "enviado", "{f}");
    }
    assert_eq!(estado(&pool, "f5").await.0, "listo", "«llamar» no se tocó");
    assert_eq!(
        una_vuelta(&pool, &config, &p, a("2026-12-18T11:00:00"))
            .await
            .unwrap(),
        Vuelta::Vacia
    );
    // Queda en la auditoría (el chat, nunca el texto).
    let auditado: Vec<String> = sqlx::query_scalar(
        "SELECT COALESCE(detalle, '') FROM auditoria WHERE accion = 'lista_whatsapp_enviado'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(auditado, [CHAT, "573000000002@s.whatsapp.net"]);
}

#[tokio::test]
async fn con_el_envio_apagado_o_fuera_de_horario_no_sale_nada() {
    let (_tmp, pool, mut config, p) = base().await;
    encolar_lista(&pool, &config, "l1").await.unwrap();
    // Un viernes a las 17:01 espera al sábado a las 8; un domingo, al lunes.
    assert_eq!(
        una_vuelta(&pool, &config, &p, a("2026-12-18T17:01:00"))
            .await
            .unwrap(),
        Vuelta::FueraDeHorario(Some(a("2026-12-19T08:00:00").naive_local()))
    );
    assert_eq!(
        una_vuelta(&pool, &config, &p, a("2026-12-20T10:00:00"))
            .await
            .unwrap(),
        Vuelta::FueraDeHorario(Some(a("2026-12-21T08:00:00").naive_local()))
    );
    config.envio.prendido = false;
    assert_eq!(
        una_vuelta(&pool, &config, &p, a("2026-12-18T10:00:00"))
            .await
            .unwrap(),
        Vuelta::Apagado
    );
    let v = vista(&pool, &config, a("2026-12-18T10:00:00"))
        .await
        .unwrap();
    assert!(!v.prendido);
    assert_eq!(v.faltan, 4);
    assert_eq!(v.proximo, None, "apagado no hay hora estimada");
    // El camino de la cola por WhatsApp tampoco deja salir nada con el interruptor apagado.
    let e = super::super::por_cola(&pool, &config, &p.salida, CHAT, "x", None)
        .await
        .unwrap_err();
    assert!(e.to_string().contains("apagado"), "{e}");
    // Si el interruptor se apaga justo entre la revisión y el envío, el mensaje vuelve a la cola y la cola queda en
    // pausa diciendo por qué.
    assert_eq!(
        freno("whatsapp", &e.to_string()),
        Some("El envío está apagado.")
    );
    // N.º 662: sin el motor propio de WhatsApp la cola también se frena (con cualquiera de sus dos textos).
    let mut sin_motor = config.clone();
    sin_motor.envio.prendido = true;
    sin_motor.whatsapp.motor = false;
    let e = super::super::por_cola(&pool, &sin_motor, &p.salida, CHAT, "x", None)
        .await
        .unwrap_err();
    let motor = Some("WhatsApp está apagado en BuildDesk (Sistema › Cuentas › WhatsApp).");
    assert_eq!(freno("whatsapp", &e.to_string()), motor, "{e}");
    assert_eq!(
        freno(
            "whatsapp",
            "Para enviar, WhatsApp debe ir por el motor propio de BuildDesk (Sistema › Cuentas › WhatsApp)."
        ),
        motor
    );
    // Un correo que el servidor rechaza no es una señal de WhatsApp: cuenta como fallo, no frena.
    assert_eq!(freno("correo", "El servidor rechazó la clave"), None);
    assert!(p.whatsapps().is_empty() && p.correos.lock().unwrap().is_empty());
    assert!(
        estado_de_filas(&pool, &config.organizacion.id, "l1")
            .await
            .unwrap()
            .values()
            .all(|e| e.estado == "en_cola")
    );
}

#[tokio::test]
async fn se_frena_con_el_motor_desconectado_y_sigue_con_el_boton() {
    let (_tmp, pool, config, p) = base().await;
    let org = config.organizacion.id.clone();
    encolar_lista(&pool, &config, "l1").await.unwrap();
    // El número que lo mandaría está desconectado: no se intenta y la cola queda en pausa.
    *p.aviso.lock().unwrap() = Some("El número +573000000099 no está conectado a WhatsApp.".into());
    let v = una_vuelta(&pool, &config, &p, a("2026-12-18T10:00:00"))
        .await
        .unwrap();
    assert!(
        matches!(&v, Vuelta::Frenada(m) if m.contains("no está conectado")),
        "{v:?}"
    );
    assert_eq!(en_cola(&pool, "f1").await, ("en_cola".into(), 0));
    assert_eq!(
        una_vuelta(&pool, &config, &p, a("2026-12-18T10:30:00"))
            .await
            .unwrap(),
        Vuelta::EnPausa
    );
    let vista_pausa = vista(&pool, &config, a("2026-12-18T10:30:00"))
        .await
        .unwrap();
    assert!(vista_pausa.pausa.unwrap().contains("no está conectado"));
    assert!(p.whatsapps().is_empty());
    // «Seguir»: ahora el aviso no se ve, pero el envío dice que se cortó la conexión: vuelve a frenar y el mensaje
    // sigue de primero en la cola (no salió).
    *p.aviso.lock().unwrap() = None;
    seguir(&pool, &org).await.unwrap();
    p.salida.fallar(
        "Se cortó la conexión con WhatsApp: el mensaje no salió. Vuelva a enviarlo cuando Sistema › Cuentas › WhatsApp diga «Conectado».",
    );
    let v = una_vuelta(&pool, &config, &p, a("2026-12-18T10:31:00"))
        .await
        .unwrap();
    assert!(
        matches!(&v, Vuelta::Frenada(m) if m.contains("desconectado")),
        "{v:?}"
    );
    assert_eq!(en_cola(&pool, "f1").await, ("en_cola".into(), 1));
    assert_eq!(estado(&pool, "f1").await.0, "listo");
    // Un rechazo de WhatsApp (límite o bloqueo) también frena.
    seguir(&pool, &org).await.unwrap();
    p.salida.fallar("WhatsApp rechazó el mensaje (código 429). No salió: lo escrito no se perdió. Pruebe más tarde.");
    let v = una_vuelta(&pool, &config, &p, a("2026-12-18T10:32:00"))
        .await
        .unwrap();
    assert!(
        matches!(&v, Vuelta::Frenada(m) if m.contains("bloqueo")),
        "{v:?}"
    );
    // Y sigue bien con el botón.
    seguir(&pool, &org).await.unwrap();
    let v = una_vuelta(&pool, &config, &p, a("2026-12-18T10:33:00"))
        .await
        .unwrap();
    assert!(matches!(v, Vuelta::Salio(_)), "{v:?}");
    assert_eq!(en_cola(&pool, "f1").await, ("enviado".into(), 3));
    // «Pausar» del usuario.
    pausar(&pool, &org).await.unwrap();
    assert_eq!(
        una_vuelta(&pool, &config, &p, a("2026-12-18T12:00:00"))
            .await
            .unwrap(),
        Vuelta::EnPausa
    );
}

#[tokio::test]
async fn tres_fallos_seguidos_frenan_la_cola() {
    let (_tmp, pool, config, p) = base().await;
    encolar_lista(&pool, &config, "l1").await.unwrap();
    for _ in 0..3 {
        p.salida.fallar(
            "El mensaje no salió por un error del motor de WhatsApp. Lo escrito no se perdió.",
        );
    }
    let v1 = una_vuelta(&pool, &config, &p, a("2026-12-18T10:00:00"))
        .await
        .unwrap();
    assert!(matches!(v1, Vuelta::NoSalio(_)), "{v1:?}");
    let v2 = una_vuelta(&pool, &config, &p, a("2026-12-18T10:07:00"))
        .await
        .unwrap();
    assert!(matches!(v2, Vuelta::NoSalio(_)), "{v2:?}");
    // El tercero es un correo que falla.
    struct CorreoMalo<'a>(&'a Prueba);
    impl Canales for CorreoMalo<'_> {
        async fn aviso_whatsapp(&self, j: &str, d: Option<&str>) -> Option<String> {
            self.0.aviso_whatsapp(j, d).await
        }
        async fn whatsapp(&self, c: &Config, j: &str, t: &str, d: Option<&str>) -> Result<()> {
            self.0.whatsapp(c, j, t, d).await
        }
        async fn correo(&self, _: &Config, _: &str, _: &Borrador) -> Result<()> {
            bail!("el servidor de correo no contestó")
        }
    }
    let v3 = una_vuelta(&pool, &config, &CorreoMalo(&p), a("2026-12-18T10:14:00"))
        .await
        .unwrap();
    assert!(
        matches!(&v3, Vuelta::Frenada(m) if m.contains("3 mensajes seguidos")),
        "{v3:?}"
    );
    for f in ["f1", "f2", "f3"] {
        assert_eq!(en_cola(&pool, f).await.0, "fallo", "{f}");
        assert_eq!(estado(&pool, f).await.0, "listo", "la fila sigue lista");
    }
    assert!(p.whatsapps().is_empty());
    // Uno que salió en medio vuelve a cero la cuenta.
    seguir(&pool, &config.organizacion.id).await.unwrap();
    let v = una_vuelta(&pool, &config, &p, a("2026-12-18T10:30:00"))
        .await
        .unwrap();
    assert!(matches!(v, Vuelta::Salio(_)), "{v:?}");
    assert_eq!(
        marcha(&pool, &config.organizacion.id)
            .await
            .unwrap()
            .fallos_seguidos,
        0
    );
    // Lo que falló puede volver a la cola, al final.
    let id: String = sqlx::query_scalar("SELECT id FROM envio_cola WHERE fila_id = 'f1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    volver_a_la_cola(&pool, &config.organizacion.id, &id)
        .await
        .unwrap();
    assert_eq!(en_cola(&pool, "f1").await.0, "en_cola");
    assert!(
        volver_a_la_cola(&pool, &config.organizacion.id, &id)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn lo_que_quedo_a_medias_no_se_reenvia_solo() {
    let (_tmp, pool, config, p) = base().await;
    let org = config.organizacion.id.clone();
    encolar_lista(&pool, &config, "l1").await.unwrap();
    // BuildDesk se cerró mientras se mandaban los dos primeros.
    sqlx::query("UPDATE envio_cola SET estado = 'enviando', intentos = 1, intentado = '2026-12-18T14:00:00Z'
                 WHERE fila_id IN ('f1', 'f2')")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(soltar_enviando(&pool, &org).await.unwrap(), 2);
    assert_eq!(en_cola(&pool, "f1").await.0, "dudoso");
    let v = vista(&pool, &config, a("2026-12-18T10:00:00"))
        .await
        .unwrap();
    assert_eq!(v.dudosos.len(), 2);
    assert_eq!(v.faltan, 2);
    // La vuelta sigue con los demás, nunca con los dudosos.
    let v = una_vuelta(&pool, &config, &p, a("2026-12-18T10:00:00"))
        .await
        .unwrap();
    assert!(matches!(v, Vuelta::Salio(_)));
    assert!(p.whatsapps().is_empty(), "salió el correo, no los dudosos");
    assert_eq!(
        encolar_lista(&pool, &config, "l1").await.unwrap().puestas,
        0,
        "un dudoso no se vuelve a encolar"
    );
    // El usuario decide: uno salió (lo vio en el celular), el otro vuelve a la cola.
    let id = |f: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT id FROM envio_cola WHERE fila_id = ?")
                .bind(f)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    marcar_enviado(&pool, &org, &id("f1").await).await.unwrap();
    assert_eq!(
        estado(&pool, "f1").await,
        (
            "enviado".to_string(),
            Some("2026-12-18T14:00:00Z".to_string())
        )
    );
    assert!(marcar_enviado(&pool, &org, &id("f1").await).await.is_err());
    volver_a_la_cola(&pool, &org, &id("f2").await)
        .await
        .unwrap();
    assert_eq!(en_cola(&pool, "f2").await.0, "en_cola");
}

#[tokio::test]
async fn si_la_fila_cambia_en_la_lista_el_mensaje_no_sale() {
    let (_tmp, pool, config, p) = base().await;
    let org = config.organizacion.id.clone();
    encolar_lista(&pool, &config, "l1").await.unwrap();
    // El usuario cambió el mensaje (vuelve a «por revisar») y envió otro a mano.
    sqlx::query(
        "UPDATE lista_filas SET mensaje = 'Otro texto', estado = 'por_revisar' WHERE id = 'f1'",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE lista_filas SET estado = 'enviado' WHERE id = 'f2'")
        .execute(&pool)
        .await
        .unwrap();
    let v = una_vuelta(&pool, &config, &p, a("2026-12-18T10:00:00"))
        .await
        .unwrap();
    assert!(matches!(v, Vuelta::Cancelado(_)), "{v:?}");
    let v = una_vuelta(&pool, &config, &p, a("2026-12-18T10:00:01"))
        .await
        .unwrap();
    assert!(matches!(v, Vuelta::Cancelado(_)), "{v:?}");
    assert!(p.whatsapps().is_empty());
    assert_eq!(en_cola(&pool, "f1").await.0, "cancelado");
    // «Cancelar lo que falta».
    assert_eq!(cancelar_lo_que_falta(&pool, &org).await.unwrap(), 2);
    assert_eq!(
        una_vuelta(&pool, &config, &p, a("2026-12-18T10:10:00"))
            .await
            .unwrap(),
        Vuelta::Vacia
    );
    let v = vista(&pool, &config, a("2026-12-18T10:10:00"))
        .await
        .unwrap();
    assert_eq!((v.faltan, v.ultimos.len()), (0, 4));
}

#[tokio::test]
async fn la_hora_estimada_respeta_el_horario() {
    let (_tmp, pool, config, _) = base().await;
    encolar_lista(&pool, &config, "l1").await.unwrap();
    // Un viernes a las 16:50: el primero sale ya; con 4 minutos de promedio el último pasa de las 17:00 y queda para
    // el sábado a las 8.
    let v = vista(&pool, &config, a("2026-12-18T16:50:00"))
        .await
        .unwrap();
    assert_eq!(v.faltan, 4);
    assert_eq!(v.siguen[0].nombre, "Concretos del Norte");
    assert_eq!(v.siguen[0].lista, "Cotizaciones de concreto");
    assert_eq!(v.proximo.as_deref(), Some("2026-12-18T21:50:00Z"));
    assert_eq!(v.ultimo.as_deref(), Some("2026-12-19T13:00:00Z"));
    // Un domingo: el próximo, el lunes a las 8.
    let v = vista(&pool, &config, a("2026-12-20T10:00:00"))
        .await
        .unwrap();
    assert_eq!(v.proximo.as_deref(), Some("2026-12-21T13:00:00Z"));
}

#[tokio::test]
async fn borrar_la_fila_o_la_lista_la_saca_de_la_cola() {
    let (_tmp, pool, config, _) = base().await;
    encolar_lista(&pool, &config, "l1").await.unwrap();
    encolar_lista(&pool, &config, "l2").await.unwrap();
    sqlx::query("DELETE FROM lista_filas WHERE id = 'f1'")
        .execute(&pool)
        .await
        .unwrap();
    let quedan = |pool: SqlitePool| async move {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM envio_cola")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    assert_eq!(quedan(pool.clone()).await, 4);
    // «Borrar lista» borra sus filas y la lista: sus mensajes salen de la cola; los de otra lista se quedan.
    sqlx::query("DELETE FROM lista_filas WHERE lista_id = 'l1'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM listas WHERE id = 'l1'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(quedan(pool.clone()).await, 1);
}

/// N.º 533: el camino «whatsapp» sale solo al número que se miró que tiene WhatsApp o, sin mirar, a un celular de
/// Colombia. Un fijo (que saldría a otro país) o una fila que se miró y no tiene, no entran, y se dice por qué. La
/// pantalla ve el número exacto.
#[tokio::test]
async fn el_camino_whatsapp_solo_sale_a_un_numero_valido() {
    let (_tmp, pool, config, _) = base().await;
    let org = config.organizacion.id.clone();
    sqlx::query(
        "INSERT INTO lista_filas (id, organizacion_id, lista_id, nombre, estado, camino, mensaje, whatsapp, telefonos,
                                  creada) VALUES
           ('h1', ?1, 'l2', 'Fijo', 'listo', 'whatsapp', 'Hola', NULL, '6012345678', '2026-01-02'),
           ('h2', ?1, 'l2', 'Miró y no tiene', 'listo', 'whatsapp', 'Hola', '', '573000000021', '2026-01-03'),
           ('h3', ?1, 'l2', 'Celular sin mirar', 'listo', 'whatsapp', 'Hola', NULL, '6012345678, 573000000022',
            '2026-01-04')",
    )
    .bind(&org)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(crate::listas::numero_whatsapp(None, "601 234 5678"), None);
    assert_eq!(
        crate::listas::numero_whatsapp(Some(""), "573000000021"),
        None
    );
    assert_eq!(
        crate::listas::numero_whatsapp(Some("+57 300 000 0002"), ""),
        Some("573000000002".into())
    );
    let r = encolar_lista(&pool, &config, "l2").await.unwrap();
    assert_eq!(r.puestas, 2, "g1 (miró y tiene) y h3 (celular)");
    assert_eq!(
        r.fuera,
        [
            (
                "Fijo".to_string(),
                "sin un número de WhatsApp válido".to_string()
            ),
            (
                "Miró y no tiene".to_string(),
                "sin un número de WhatsApp válido".to_string()
            ),
        ]
    );
    let destinos_en_cola: Vec<String> =
        sqlx::query_scalar("SELECT destino FROM envio_cola WHERE lista_id = 'l2' ORDER BY destino")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        destinos_en_cola,
        ["573000000008@s.whatsapp.net", "573000000022@s.whatsapp.net"]
    );
    assert!(destinos_en_cola.iter().all(|d| !d.starts_with("60")));
    let vistos = destinos(&pool, &org, "l2").await.unwrap();
    assert_eq!(vistos["h3"], "+573000000022");
    assert_eq!(vistos["g1"], "+573000000008");
    assert!(!vistos.contains_key("h1") && !vistos.contains_key("h2"));
    let vistos = destinos(&pool, &org, "l1").await.unwrap();
    assert_eq!(vistos["f1"], "+573000000001", "el chat que ya existe");
    assert_eq!(vistos["f3"], "compras@agregados.example");
    assert!(!vistos.contains_key("f5"), "a «llamar» no sale nada");
}

/// N.º 534 y 535: si cambia el contacto de una fila, lo suyo que esperaba en la cola se cancela («vuelva a enviar»);
/// y si el destino cambió sin tocar la fila (el chat que ya existía cambió de número), justo antes de mandar se
/// compara y tampoco sale.
#[tokio::test]
async fn si_cambia_el_contacto_no_sale_al_de_antes() {
    let (_tmp, pool, config, p) = base().await;
    encolar_lista(&pool, &config, "l1").await.unwrap();
    sqlx::query("UPDATE lista_filas SET whatsapp = '573000000099' WHERE id = 'f2'")
        .execute(&pool)
        .await
        .unwrap();
    let (estado_f2, error): (String, Option<String>) =
        sqlx::query_as("SELECT estado, error FROM envio_cola WHERE fila_id = 'f2'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(estado_f2, "cancelado");
    assert!(error.unwrap().contains("Se cambió el contacto"));
    sqlx::query("UPDATE wa_chats SET canal_id = '573000000077@s.whatsapp.net' WHERE id = 'c1'")
        .execute(&pool)
        .await
        .unwrap();
    let v = una_vuelta(&pool, &config, &p, a("2026-12-18T10:00:00"))
        .await
        .unwrap();
    assert!(matches!(v, Vuelta::Cancelado(_)), "{v:?}");
    let (estado_f1, error): (String, Option<String>) =
        sqlx::query_as("SELECT estado, error FROM envio_cola WHERE fila_id = 'f1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(estado_f1, "cancelado");
    assert!(error.unwrap().contains("Se cambió el contacto"));
    assert!(p.whatsapps().is_empty(), "nada salió al número de antes");
    // Vuelto a enviar, sale al de ahora.
    cancelar_lo_que_falta(&pool, &config.organizacion.id)
        .await
        .unwrap();
    assert_eq!(
        encolar_lista(&pool, &config, "l1").await.unwrap().puestas,
        4
    );
    let v = una_vuelta(&pool, &config, &p, a("2026-12-18T10:00:01"))
        .await
        .unwrap();
    assert!(matches!(v, Vuelta::Salio(_)), "{v:?}");
    assert_eq!(p.whatsapps()[0].0, "573000000077@s.whatsapp.net");
}

/// N.º 537: mientras un mensaje está «¿Salió?», su fila no se cambia, no se reescribe ni se vuelve a enviar; si el
/// usuario dice que salió, la fila queda enviada aunque estuviera por revisar.
#[tokio::test]
async fn con_un_mensaje_en_duda_la_fila_no_se_toca() {
    let (_tmp, pool, config, _) = base().await;
    let org = config.organizacion.id.clone();
    encolar_lista(&pool, &config, "l1").await.unwrap();
    sqlx::query("UPDATE envio_cola SET estado = 'dudoso', intentado = '2026-12-18T14:00:00Z' WHERE fila_id = 'f2'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(en_duda(&pool, "f2").await.unwrap());
    assert!(!en_duda(&pool, "f3").await.unwrap());
    sqlx::query("UPDATE listas SET revisada = 'x' WHERE id = 'l1'")
        .execute(&pool)
        .await
        .unwrap();
    // El agente de la lista no lo reescribe (aunque la fila estuviera por revisar).
    sqlx::query("UPDATE lista_filas SET estado = 'por_revisar' WHERE id = 'f2'")
        .execute(&pool)
        .await
        .unwrap();
    let e = crate::listas::escribir_mensaje(&pool, &org, "l1", "f2", "Otro texto")
        .await
        .unwrap_err();
    assert!(e.to_string().contains("¿Salió?"), "{e}");
    assert_eq!(
        encolar_lista(&pool, &config, "l1").await.unwrap().puestas,
        0,
        "ni vuelve a la cola"
    );
    // «Sí salió»: la fila queda enviada aunque estuviera por revisar.
    let id: String = sqlx::query_scalar("SELECT id FROM envio_cola WHERE fila_id = 'f2'")
        .fetch_one(&pool)
        .await
        .unwrap();
    marcar_enviado(&pool, &org, &id).await.unwrap();
    assert_eq!(
        estado(&pool, "f2").await,
        ("enviado".into(), Some("2026-12-18T14:00:00Z".into()))
    );
    // N.º 538: el agente tampoco reescribe uno que el usuario ya aprobó.
    let e = crate::listas::escribir_mensaje(&pool, &org, "l1", "f3", "Otro texto")
        .await
        .unwrap_err();
    assert!(e.to_string().contains("aprobada"), "{e}");
}

/// N.º 544: el correo sale por la cuenta de la última conversación con esa dirección EXACTA: un correo más nuevo con
/// «otro.ventas@…» (que contiene «ventas@…») no cuenta.
#[tokio::test]
async fn la_cuenta_del_correo_es_la_de_esa_direccion_exacta() {
    let (_tmp, pool, config, _) = base().await;
    sqlx::query(
        "INSERT INTO correos (id, organizacion_id, cuenta_id, message_id, carpeta, remitente, para, asunto, fecha,
                              ruta_eml, creado)
         VALUES ('m2', ?1, 'cu1', 'id2', 'recibidos', 'Otro <otro.ventas@concretos.example>', 'obra@empresa.example',
                 'Hola', '2026-06-01T00:00:00Z', 'x', 'x')",
    )
    .bind(&config.organizacion.id)
    .execute(&pool)
    .await
    .unwrap();
    encolar_lista(&pool, &config, "l1").await.unwrap();
    let cuenta: Option<String> =
        sqlx::query_scalar("SELECT cuenta_id FROM envio_cola WHERE fila_id = 'f4'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(cuenta.as_deref(), Some("cu2"));
    assert_eq!(
        direcciones("Ana <ANA@x.example>; b@y.example, sin arroba").collect::<Vec<_>>(),
        ["ana@x.example", "b@y.example"]
    );
}

/// N.º 543: un correo al que el servidor no contestó a tiempo queda «¿Salió?» (pudo haber salido), no «No salió».
#[tokio::test]
async fn un_correo_sin_respuesta_del_servidor_queda_en_duda() {
    let (_tmp, pool, config, p) = base().await;
    sqlx::query("UPDATE lista_filas SET estado = 'por_revisar' WHERE id IN ('f1', 'f2')")
        .execute(&pool)
        .await
        .unwrap();
    encolar_lista(&pool, &config, "l1").await.unwrap();
    struct SinRespuesta<'a>(&'a Prueba);
    impl Canales for SinRespuesta<'_> {
        async fn aviso_whatsapp(&self, j: &str, d: Option<&str>) -> Option<String> {
            self.0.aviso_whatsapp(j, d).await
        }
        async fn whatsapp(&self, c: &Config, j: &str, t: &str, d: Option<&str>) -> Result<()> {
            self.0.whatsapp(c, j, t, d).await
        }
        async fn correo(&self, _: &Config, _: &str, _: &Borrador) -> Result<()> {
            bail!(
                "el servidor de salida smtp.x.example no respondió a tiempo: el correo pudo haber salido (timed out)"
            )
        }
    }
    let v = una_vuelta(&pool, &config, &SinRespuesta(&p), a("2026-12-18T10:00:00"))
        .await
        .unwrap();
    assert!(matches!(v, Vuelta::NoSalio(_)), "{v:?}");
    assert_eq!(en_cola(&pool, "f3").await.0, "dudoso");
    assert!(en_duda(&pool, "f3").await.unwrap());
}

/// N.º 546: dos «Enviar poco a poco» a la vez no ponen nada dos veces (lee y pone en la misma transacción).
#[tokio::test]
async fn dos_toques_seguidos_no_ponen_dos_veces() {
    let (_tmp, pool, config, _) = base().await;
    let (a1, a2) = tokio::join!(
        encolar_lista(&pool, &config, "l1"),
        encolar_lista(&pool, &config, "l1")
    );
    assert_eq!(a1.unwrap().puestas + a2.unwrap().puestas, 4);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM envio_cola")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 4);
}

/// N.º 554: con dos números propios vinculados, un número nuevo no entra en la cola hasta escoger en la lista
/// «Sale desde»; después sale desde ese. Si el usuario lo cambia, lo que esperaba con el de antes no sale. El chat que
/// ya existía sale por su número (sin «Sale desde»).
#[tokio::test]
async fn con_dos_numeros_sale_desde_el_escogido() {
    let (_tmp, pool, config, p) = base().await;
    let org = config.organizacion.id.clone();
    sqlx::query(
        "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
         VALUES ('n1', ?1, 'Obra', '573000000091', 'x'), ('n2', ?1, 'Oficina', '573000000092', 'x')",
    )
    .bind(&org)
    .execute(&pool)
    .await
    .unwrap();
    let r = encolar_lista(&pool, &config, "l1").await.unwrap();
    assert_eq!(r.puestas, 3, "f1 (chat), f3 y f4 (correo)");
    assert_eq!(
        r.fuera,
        [
            (
                "Ferretería Sur".to_string(),
                "escoja en la lista desde qué número suyo sale («Sale desde»)".to_string()
            ),
            (
                "Sin WhatsApp".to_string(),
                "su camino es llamar".to_string()
            )
        ]
    );
    let propios = numeros_propios(&mut pool.acquire().await.unwrap(), &org)
        .await
        .unwrap();
    assert_eq!(propios, ["573000000091", "573000000092"]);
    sqlx::query("UPDATE listas SET sale_desde = '573000000092' WHERE id = 'l1'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        encolar_lista(&pool, &config, "l1").await.unwrap().puestas,
        1
    );
    let desde: Option<String> =
        sqlx::query_scalar("SELECT desde FROM envio_cola WHERE fila_id = 'f2'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(desde.as_deref(), Some("573000000092"));
    let desde_chat: Option<String> =
        sqlx::query_scalar("SELECT desde FROM envio_cola WHERE fila_id = 'f1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        desde_chat, None,
        "el chat que ya existía sale por su número"
    );
    // Sale f1 (chat) y luego f2 desde el escogido.
    let mut hora = a("2026-12-18T10:00:00");
    for _ in 0..4 {
        let v = una_vuelta(&pool, &config, &p, hora).await.unwrap();
        hora += Duration::minutes(10);
        if p.whatsapps().len() == 2 {
            break;
        }
        assert!(matches!(v, Vuelta::Salio(_)), "{v:?}");
    }
    assert_eq!(
        p.desdes.lock().unwrap().clone(),
        [None, Some("573000000092".to_string())]
    );
    // Cambió «Sale desde» con algo esperando: no sale desde el de antes.
    sqlx::query("UPDATE listas SET sale_desde = '573000000091' WHERE id = 'l2'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        encolar_lista(&pool, &config, "l2").await.unwrap().puestas,
        1
    );
    sqlx::query("UPDATE listas SET sale_desde = '573000000092' WHERE id = 'l2'")
        .execute(&pool)
        .await
        .unwrap();
    let v = una_vuelta(&pool, &config, &p, hora + Duration::minutes(30))
        .await
        .unwrap();
    assert!(matches!(v, Vuelta::Cancelado(_)), "{v:?}");
    let (e, error): (String, Option<String>) = sqlx::query_as(
        "SELECT estado, error FROM envio_cola WHERE fila_id = 'g1' ORDER BY creado DESC, rowid DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(e, "cancelado");
    assert!(error.unwrap().contains("número desde el que sale"));
    assert_eq!(p.whatsapps().len(), 2, "no salió desde el de antes");
}

/// Versión 3.8, segunda revisión (n.º 561 y 566): con dos números propios, un chat que ya existe sale desde el número
/// que está en él, aunque «Sale desde» diga otro (el chat del camino «chat» y el de un número que ya tenía chat). Y
/// mirar antes de mandar si el número está conectado no anota un chat nuevo como de ningún número.
#[tokio::test]
async fn un_chat_que_ya_existe_sale_desde_su_numero() {
    let (tmp, pool, config, p) = base().await;
    let org = config.organizacion.id.clone();
    for sql in [
        "INSERT INTO wa_cuentas (id, organizacion_id, nombre, numero, creada)
         VALUES ('n1', ?1, 'Obra', '573000000091', 'x'), ('n2', ?1, 'Oficina', '573000000092', 'x')",
        "INSERT INTO wa_chat_numeros (organizacion_id, chat_jid, numero)
         VALUES (?1, '573000000001@s.whatsapp.net', '573000000091'),
                (?1, '573000000002@s.whatsapp.net', '573000000091')",
        "UPDATE listas SET sale_desde = '573000000092' WHERE id = 'l1'",
    ] {
        crate::prueba::sql(&pool, &org, sql).await;
    }
    assert_eq!(
        encolar_lista(&pool, &config, "l1").await.unwrap().puestas,
        4
    );
    let desdes: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT fila_id, desde FROM envio_cola WHERE canal = 'whatsapp' ORDER BY fila_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let del_chat = Some("573000000091".to_string());
    assert_eq!(
        desdes,
        [
            ("f1".to_string(), del_chat.clone()),
            ("f2".to_string(), del_chat.clone())
        ]
    );
    let mut hora = a("2026-12-18T10:00:00");
    for _ in 0..6 {
        if p.whatsapps().len() == 2 {
            break;
        }
        let v = una_vuelta(&pool, &config, &p, hora).await.unwrap();
        hora += Duration::minutes(10);
        assert!(matches!(v, Vuelta::Salio(_)), "{v:?}");
    }
    assert_eq!(
        p.desdes.lock().unwrap().clone(),
        [del_chat.clone(), del_chat]
    );

    // N.º 566: el aviso de antes de mandar solo mira.
    let carpeta = Carpeta::en(tmp.path()).unwrap();
    let panel = Panel::default();
    let reales = Reales {
        pool: &pool,
        carpeta: &carpeta,
        org: &org,
        panel: &panel,
    };
    let nuevo = "573000000044@s.whatsapp.net";
    for desde in [Some("573000000092"), None] {
        let _ = reales.aviso_whatsapp(nuevo, desde).await;
    }
    sqlx::query("DELETE FROM wa_cuentas WHERE id = 'n1'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        reales.aviso_whatsapp(nuevo, None).await.is_some(),
        "un solo número, sin conectar"
    );
    let anotados: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM wa_chat_numeros WHERE chat_jid = ?")
            .bind(nuevo)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(anotados, 0);
}

/// 0.4.4 claude: lo que Claude envía a pedido del usuario espera su «Por salir» (y se puede cancelar), sale primero
/// que las listas sin mirar el horario, nunca con el interruptor apagado, y queda en el Registro.
#[tokio::test]
async fn lo_de_claude_espera_su_hora_y_respeta_el_interruptor() {
    let (_tmp, pool, mut config, p) = base().await;
    let org = config.organizacion.id.clone();
    encolar_lista(&pool, &config, "l1").await.unwrap();
    let ahora = a("2026-12-18T21:00:00"); // fuera del horario de las listas
    let utc = ahora.with_timezone(&Utc);
    let m = de_claude::Mensaje {
        canal: "whatsapp".into(),
        destino: CHAT.into(),
        chat_id: Some("c1".into()),
        nombre: "Concretos del Norte".into(),
        texto: "Mañana paso por la obra.".into(),
        ..Default::default()
    };
    let id = de_claude::encolar(&pool, &org, &m, utc + de_claude::POR_SALIR)
        .await
        .unwrap();
    let otro = de_claude::Mensaje {
        texto: "Mejor el jueves.".into(),
        ..m.clone()
    };
    let cancelado = de_claude::encolar(&pool, &org, &otro, utc + de_claude::POR_SALIR)
        .await
        .unwrap();
    de_claude::cancelar(&pool, &org, &cancelado).await.unwrap();
    // Antes de su hora no sale (y lo de las listas está fuera de horario).
    assert!(matches!(
        una_vuelta(&pool, &config, &p, ahora).await.unwrap(),
        Vuelta::FueraDeHorario(_)
    ));
    assert_eq!(
        de_claude::proxima(&pool, &org).await.unwrap(),
        Some(utc + de_claude::POR_SALIR)
    );
    let despues = ahora + Duration::seconds(31);
    // Con el envío apagado, tampoco.
    config.envio.prendido = false;
    assert_eq!(
        una_vuelta(&pool, &config, &p, despues).await.unwrap(),
        Vuelta::Apagado
    );
    assert!(p.whatsapps().is_empty());
    config.envio.prendido = true;
    assert_eq!(
        una_vuelta(&pool, &config, &p, despues).await.unwrap(),
        Vuelta::Salio(id.clone())
    );
    assert_eq!(
        p.whatsapps(),
        [(CHAT.to_string(), "Mañana paso por la obra.".to_string())]
    );
    // Lo cancelado no sale nunca; lo de las listas sigue esperando su horario.
    assert!(matches!(
        una_vuelta(&pool, &config, &p, despues).await.unwrap(),
        Vuelta::FueraDeHorario(_)
    ));
    assert_eq!(p.whatsapps().len(), 1);
    let registro: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM auditoria WHERE accion = 'enviado_por_claude'
           AND detalle LIKE 'Enviado por Claude a pedido del usuario%'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(registro, 1);
    // En la cola de la pantalla se ve como de Claude.
    let v = vista(&pool, &config, despues).await.unwrap();
    let linea = v.ultimos.iter().find(|l| l.id == id).unwrap();
    assert_eq!(
        (linea.origen.as_str(), linea.lista.as_str()),
        ("claude", "Claude, a pedido suyo")
    );
    let lista = de_claude::por_salir(&pool, &org, 24).await.unwrap();
    assert_eq!(lista.len(), 2);
}

/// 0.4.4 revisión: lo mismo a la misma persona no se pone dos veces en la cola (ni mientras espera, ni si salió hace
/// menos de 10 minutos); otra cosa, u otra persona, sí; y lo que el usuario canceló se puede volver a pedir.
#[tokio::test]
async fn lo_de_claude_no_se_pone_dos_veces() {
    let (_tmp, pool, config, _p) = base().await;
    let org = config.organizacion.id.clone();
    let m = de_claude::Mensaje {
        canal: "whatsapp".into(),
        destino: CHAT.into(),
        chat_id: Some("c1".into()),
        nombre: "Concretos del Norte".into(),
        texto: "Mañana paso por la obra.".into(),
        ..Default::default()
    };
    let sale = Utc::now() + de_claude::POR_SALIR;
    let id = de_claude::encolar(&pool, &org, &m, sale).await.unwrap();
    let e = de_claude::encolar(&pool, &org, &m, sale)
        .await
        .unwrap_err()
        .to_string();
    assert!(e.contains("no lo repita"), "{e}");
    // Ya salió hace un momento: tampoco.
    sqlx::query("UPDATE envio_cola SET estado = 'enviado', enviado = ? WHERE id = ?")
        .bind(fecha(Utc::now() - Duration::minutes(2)))
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(de_claude::encolar(&pool, &org, &m, sale).await.is_err());
    // Hace más de 10 minutos, sí.
    sqlx::query("UPDATE envio_cola SET enviado = ? WHERE id = ?")
        .bind(fecha(Utc::now() - Duration::minutes(11)))
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();
    let otra_vez = de_claude::encolar(&pool, &org, &m, sale).await.unwrap();
    // Otro texto u otra persona, sí; y lo cancelado se puede volver a pedir.
    let otro_texto = de_claude::Mensaje {
        texto: "Paso el viernes.".into(),
        ..m.clone()
    };
    de_claude::encolar(&pool, &org, &otro_texto, sale)
        .await
        .unwrap();
    let otra_persona = de_claude::Mensaje {
        destino: "573000000099@s.whatsapp.net".into(),
        chat_id: None,
        ..m.clone()
    };
    de_claude::encolar(&pool, &org, &otra_persona, sale)
        .await
        .unwrap();
    de_claude::cancelar(&pool, &org, &otra_vez).await.unwrap();
    de_claude::encolar(&pool, &org, &m, sale).await.unwrap();
}

/// 0.4.4 revisión: lo de Claude (y una nota de voz) que se quedó esperando más de 30 minutos después de su hora (la
/// cola en pausa o el envío apagado) no sale tarde: se cancela, con el motivo a la vista. Lo que todavía está a
/// tiempo sigue esperando.
#[tokio::test]
async fn lo_de_claude_que_no_salio_a_tiempo_se_cancela() {
    let (_tmp, pool, mut config, p) = base().await;
    let org = config.organizacion.id.clone();
    let ahora = a("2026-12-18T10:00:00");
    let utc = ahora.with_timezone(&Utc);
    let m = de_claude::Mensaje {
        canal: "whatsapp".into(),
        destino: CHAT.into(),
        chat_id: Some("c1".into()),
        nombre: "Concretos del Norte".into(),
        texto: "Mañana paso por la obra.".into(),
        ..Default::default()
    };
    let viejo = de_claude::encolar(&pool, &org, &m, utc - Duration::minutes(31))
        .await
        .unwrap();
    let a_tiempo = de_claude::encolar(
        &pool,
        &org,
        &de_claude::Mensaje {
            texto: "Otra cosa.".into(),
            ..m.clone()
        },
        utc - Duration::minutes(5),
    )
    .await
    .unwrap();
    // Una nota de voz vieja (sin su archivo: no hace falta, se cancela antes de mirarlo).
    sqlx::query(
        "INSERT INTO envio_cola (id, organizacion_id, origen, canal, destino, chat_id, nombre, texto, estado, creado,
                                 sale)
         VALUES ('voz-vieja', ?, 'voz', 'whatsapp', ?, 'c1', 'x', 'Hola', 'en_cola', ?, ?)",
    )
    .bind(&org)
    .bind(CHAT)
    .bind(fecha(utc - Duration::hours(2)))
    .bind(fecha(utc - Duration::hours(1)))
    .execute(&pool)
    .await
    .unwrap();
    // Con el envío apagado: lo viejo se cancela igual, lo demás espera.
    config.envio.prendido = false;
    assert_eq!(
        una_vuelta(&pool, &config, &p, ahora).await.unwrap(),
        Vuelta::Apagado
    );
    // Con la cola en pausa, también se cancela lo viejo.
    super::pausar(&pool, &org).await.unwrap();
    assert_eq!(
        una_vuelta(&pool, &config, &p, ahora).await.unwrap(),
        Vuelta::EnPausa
    );
    let estados: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, estado, error FROM envio_cola WHERE origen <> 'lista' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    for (id, estado, error) in &estados {
        if *id == a_tiempo {
            assert_eq!(estado, "en_cola");
        } else {
            assert!([viejo.as_str(), "voz-vieja"].contains(&id.as_str()), "{id}");
            assert_eq!(
                (estado.as_str(), error.as_deref()),
                ("cancelado", Some(de_claude::VENCIDO))
            );
        }
    }
    assert_eq!(estados.len(), 3);
    assert!(p.whatsapps().is_empty());
}
