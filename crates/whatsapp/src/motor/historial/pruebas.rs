//! Pruebas del paso 4.6b con un celular de mentira: responde por tandas desde el mensaje que se le dice, se queda
//! sin más, responde vacío, repite la misma tanda o no responde. Ninguna prueba conecta un número.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use nucleo::carpeta::Carpeta;

use super::super::{Buzon, Fila, anotar_historial, armar, guardar, wa};
use super::*;
use crate::juntar::{self, Entrante, Origen};
use crate::sincronizar::{self, Destino};

const ORG: &str = "00000000-0000-4000-8000-000000000001";
const ANA: &str = "573000000001@s.whatsapp.net";
const OTRA: &str = "573000000002@s.whatsapp.net";
const GRUPO: &str = "120363000000000009@g.us";

struct Banco {
    _tmp: tempfile::TempDir,
    carpeta: Carpeta,
    pool: SqlitePool,
}

async fn banco() -> Banco {
    let tmp = tempfile::tempdir().unwrap();
    let carpeta = Carpeta::en(tmp.path()).unwrap();
    let pool = nucleo::base::abrir(&tmp.path().join("tablero.db"))
        .await
        .unwrap();
    sqlx::query("INSERT INTO organizaciones VALUES (?, 'x', '2026-01-01')")
        .bind(ORG)
        .execute(&pool)
        .await
        .unwrap();
    Banco {
        _tmp: tmp,
        carpeta,
        pool,
    }
}

impl Banco {
    /// La revisión de siempre: pasa el buzón a los chats (y junta con lo importado).
    async fn revisar(&self) {
        let destino = Destino {
            pool: &self.pool,
            datos: &self.carpeta,
            org: ORG,
        };
        let mut buzon = Buzon::nuevo(self.pool.clone(), ORG.into(), Arc::default());
        sincronizar::revisar(&destino, &mut buzon).await.unwrap();
    }

    async fn chat_id(&self, canal: &str) -> String {
        sqlx::query_scalar("SELECT id FROM wa_chats WHERE canal_id = ?")
            .bind(canal)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn vista(&self, canal: &str) -> Vista {
        ver(&self.pool, ORG, &self.chat_id(canal).await)
            .await
            .unwrap()
            .unwrap()
    }

    async fn mensajes(&self, canal: &str) -> Vec<(String, String, String)> {
        sqlx::query_as(
            "SELECT m.canal_id, m.texto, m.origen FROM wa_mensajes m JOIN wa_chats w ON w.id = m.chat_id
             WHERE w.canal_id = ? ORDER BY m.fecha",
        )
        .bind(canal)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn pendientes(&self) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM wa_historial_pedidos WHERE pedido_en IS NOT NULL")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// El botón, sin el motor (que en las pruebas nunca se conecta).
    async fn tocar(&self, canal: &str, ahora: DateTime<Utc>) {
        anotar(&self.pool, ORG, &self.chat_id(canal).await, canal, ahora)
            .await
            .unwrap();
    }
}

fn f(t: &str) -> DateTime<Utc> {
    fecha(t)
}

fn fila(chat: &str, id: &str, cuando: DateTime<Utc>, texto: &str) -> Fila {
    Fila {
        chat: chat.into(),
        chat_nombre: None,
        es_grupo: chat.ends_with("@g.us"),
        id: id.into(),
        remitente: "573000000001".into(),
        remitente_nombre: None,
        mio: false,
        fecha: cuando,
        texto: texto.into(),
        citado: None,
        medio: None,
        remitente_jid: None,
    }
}

/// Lo que llegó en vivo (lo primero del chat) y la revisión que arma el chat.
async fn chat_con_uno(b: &Banco, chat: &str, cuando: &str) {
    let uno = fila(chat, &format!("{chat}-VIVO"), f(cuando), "lo último");
    guardar(&b.pool, ORG, "n1", &[uno]).await.unwrap();
    b.revisar().await;
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Modo {
    Responde,
    Mudo,
    Vacio,
    Repite,
}

/// El celular: guarda en el buzón lo que respondería el de verdad (como el gancho del historial) y avisa.
struct Celular {
    pool: SqlitePool,
    tiene: Vec<Fila>,
    conectado: AtomicBool,
    respuestas: AtomicU64,
    modo: Mutex<Modo>,
    pedidos: Mutex<Vec<String>>,
    ultima: Mutex<Vec<Fila>>,
    /// Cuántos pedidos fallan antes de llegar al celular (con el número todavía «conectado»).
    fallan: AtomicU64,
}

impl Celular {
    fn nuevo(b: &Banco, tiene: Vec<Fila>) -> Celular {
        Celular {
            pool: b.pool.clone(),
            tiene,
            conectado: AtomicBool::new(true),
            respuestas: AtomicU64::new(0),
            modo: Mutex::new(Modo::Responde),
            pedidos: Mutex::default(),
            ultima: Mutex::default(),
            fallan: AtomicU64::new(0),
        }
    }

    fn modo(&self, m: Modo) {
        *self.modo.lock().unwrap() = m;
    }

    fn pedidos(&self) -> Vec<String> {
        self.pedidos.lock().unwrap().clone()
    }

    /// Los 50 anteriores al más viejo guardado, como el celular de verdad.
    async fn responder(&self, chat: &str) {
        let (_, _, viejo) = mas_viejo(&self.pool, ORG, chat).await.unwrap().unwrap();
        let mut lote: Vec<Fila> = self
            .tiene
            .iter()
            .filter(|m| m.chat == chat && m.fecha < fecha(&viejo))
            .cloned()
            .collect();
        lote.sort_by_key(|m| std::cmp::Reverse(m.fecha));
        lote.truncate(50);
        guardar(&self.pool, ORG, "n1", &lote).await.unwrap();
        *self.ultima.lock().unwrap() = lote;
    }
}

/// `n` mensajes de un chat, uno cada `dias` días hacia atrás desde `desde`.
fn historia(chat: &str, desde: &str, n: usize, dias: i64) -> Vec<Fila> {
    (0..n)
        .map(|i| {
            let cuando = f(desde) - TimeDelta::days(dias * i as i64);
            fila(
                chat,
                &format!("{chat}-{i:04}"),
                cuando,
                &format!("mensaje {i}"),
            )
        })
        .collect()
}

impl Pedidor for Celular {
    async fn conectado(&self, _chat: &str) -> bool {
        self.conectado.load(Ordering::SeqCst)
    }

    fn respuestas(&self) -> u64 {
        self.respuestas.load(Ordering::SeqCst)
    }

    async fn pedir(&self, chat: &str) -> Resultado<()> {
        self.pedidos.lock().unwrap().push(chat.into());
        if self
            .fallan
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err(Error::Canal("se cortó el internet".into()));
        }
        let modo = *self.modo.lock().unwrap();
        match modo {
            Modo::Mudo => return Ok(()),
            Modo::Vacio => {}
            Modo::Repite => {
                let lote = self.ultima.lock().unwrap().clone();
                guardar(&self.pool, ORG, "n1", &lote).await.unwrap();
            }
            Modo::Responde => self.responder(chat).await,
        }
        self.respuestas.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

fn ritmo() -> Ritmo {
    Ritmo {
        pausa: TimeDelta::seconds(10),
        azar: TimeDelta::zero(),
        espera: TimeDelta::seconds(30),
        intentos: 3,
    }
}

/// Vueltas del servicio cada 5 segundos hasta que no quede nada trayendo (o `tope` vueltas). Nunca hay dos pedidos
/// esperando a la vez.
async fn andar(b: &Banco, cel: &Celular, t: &mut Trabajo, ahora: &mut DateTime<Utc>, tope: usize) {
    for _ in 0..tope {
        vuelta(&b.pool, ORG, t, cel, &ritmo(), *ahora)
            .await
            .unwrap();
        assert!(b.pendientes().await <= 1, "una tanda a la vez");
        *ahora += TimeDelta::seconds(5);
        let trayendo: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM wa_historial_pedidos WHERE estado = 'trayendo'",
        )
        .fetch_one(&b.pool)
        .await
        .unwrap();
        if trayendo == 0 {
            return;
        }
    }
}

const HOY: &str = "2026-12-16T12:00:00Z";

#[tokio::test]
async fn trae_por_tandas_hasta_un_anio_y_cada_toque_suma_otro() {
    let b = banco().await;
    chat_con_uno(&b, ANA, "2026-06-01T12:00:00Z").await;
    chat_con_uno(&b, OTRA, "2026-06-02T12:00:00Z").await;
    // El celular tiene 400 mensajes de Ana (uno cada 2 días, unos dos años) y otros de otra persona.
    let mut tiene = historia(ANA, "2026-05-31T09:00:00Z", 400, 2);
    tiene.extend(historia(OTRA, "2026-05-31T09:00:00Z", 100, 1));
    let cel = Celular::nuevo(&b, tiene);
    let (mut t, mut ahora) = (Trabajo::default(), f(HOY));

    b.tocar(ANA, ahora).await;
    assert_eq!(b.vista(ANA).await.hasta, "2025-06-01T12:00:00Z");
    andar(&b, &cel, &mut t, &mut ahora, 200).await;
    let v = b.vista(ANA).await;
    assert_eq!(v.estado, "listo", "{v:?}");
    // 183 mensajes en el año: cuatro tandas de 50, ni una más.
    assert_eq!((v.tandas, cel.pedidos().len()), (4, 4));
    assert!(f(v.llego.as_deref().unwrap()) <= f(&v.hasta));
    assert!(!v.esperando);
    b.revisar().await;
    let ana = b.mensajes(ANA).await;
    assert_eq!(ana.len(), 201);
    let ids: std::collections::BTreeSet<_> = ana.iter().map(|m| &m.0).collect();
    assert_eq!(ids.len(), 201, "sin repetidos");
    assert!(ana.iter().all(|m| m.2 == "motor"));
    // Solo el chat escogido: del otro no se pidió ni llegó nada.
    assert!(cel.pedidos().iter().all(|c| c == ANA));
    assert_eq!(b.mensajes(OTRA).await.len(), 1);

    // Tocar otra vez: otro año desde lo más viejo que ya hay.
    let llego = v.llego.clone().unwrap();
    b.tocar(ANA, ahora).await;
    let v = b.vista(ANA).await;
    assert_eq!(
        (v.estado.as_str(), v.tandas),
        ("trayendo", 0),
        "empieza otra cuenta"
    );
    assert_eq!(f(&v.hasta), un_anio_antes(f(&llego)));
    andar(&b, &cel, &mut t, &mut ahora, 200).await;
    assert_eq!(b.vista(ANA).await.estado, "listo");

    // Y otra: el celular ya no tiene más (responde vacío tres veces) y lo dice.
    let antes = cel.pedidos().len();
    b.tocar(ANA, ahora).await;
    andar(&b, &cel, &mut t, &mut ahora, 200).await;
    let v = b.vista(ANA).await;
    assert_eq!(v.estado, "sin_mas", "{v:?}");
    assert_eq!(v.detalle.as_deref(), Some(SIN_MAS));
    assert_eq!(cel.pedidos().len() - antes, 3);
    b.revisar().await;
    assert_eq!(b.mensajes(ANA).await.len(), 401);
    b.pool.close().await;
}

#[tokio::test]
async fn tocar_mientras_trae_suma_otro_anio_y_detener_no_pide_mas() {
    let b = banco().await;
    chat_con_uno(&b, ANA, "2026-06-01T12:00:00Z").await;
    let cel = Celular::nuevo(&b, historia(ANA, "2026-05-31T09:00:00Z", 400, 2));
    let (mut t, mut ahora) = (Trabajo::default(), f(HOY));
    b.tocar(ANA, ahora).await;
    andar(&b, &cel, &mut t, &mut ahora, 4).await;
    let v = b.vista(ANA).await;
    assert_eq!((v.estado.as_str(), v.tandas), ("trayendo", 1), "{v:?}");
    b.tocar(ANA, ahora).await;
    let v = b.vista(ANA).await;
    assert_eq!(v.hasta, "2024-06-01T12:00:00Z");
    assert_eq!(v.tandas, 1, "sigue la misma cuenta");

    let chat = b.chat_id(ANA).await;
    assert!(detener(&b.pool, ORG, &chat).await.unwrap());
    assert!(!detener(&b.pool, ORG, &chat).await.unwrap());
    let antes = cel.pedidos().len();
    andar(&b, &cel, &mut t, &mut ahora, 20).await;
    assert_eq!(cel.pedidos().len(), antes);
    let v = b.vista(ANA).await;
    assert_eq!((v.estado.as_str(), v.esperando), ("detenido", false));
    b.pool.close().await;
}

#[tokio::test]
async fn sin_respuesta_vacia_o_repetida_dice_que_el_celular_no_tiene_mas() {
    for modo in [Modo::Mudo, Modo::Vacio, Modo::Repite] {
        let b = banco().await;
        chat_con_uno(&b, ANA, "2026-06-01T12:00:00Z").await;
        let cel = Celular::nuevo(&b, historia(ANA, "2026-05-31T09:00:00Z", 400, 2));
        let (mut t, mut ahora) = (Trabajo::default(), f(HOY));
        b.tocar(ANA, ahora).await;
        if modo == Modo::Repite {
            // Primero una tanda buena; después manda siempre la misma.
            andar(&b, &cel, &mut t, &mut ahora, 2).await;
        }
        cel.modo(modo);
        let empieza = ahora;
        andar(&b, &cel, &mut t, &mut ahora, 200).await;
        let v = b.vista(ANA).await;
        assert_eq!(v.estado, "sin_mas", "{modo:?}: {v:?}");
        let tandas = i64::from(modo == Modo::Repite);
        assert_eq!(v.tandas, tandas, "{modo:?}");
        assert_eq!(cel.pedidos().len() as i64, 3 + tandas, "{modo:?}");
        if modo == Modo::Mudo {
            // Sin respuesta se espera cada vez antes de volver a pedir.
            assert!(ahora - empieza >= TimeDelta::seconds(3 * 30), "{modo:?}");
        }
        b.revisar().await;
        assert_eq!(b.mensajes(ANA).await.len() as i64, 1 + 50 * tandas);
        b.pool.close().await;
    }
}

#[tokio::test]
async fn un_corte_a_mitad_sigue_al_reabrir_sin_contar_lo_que_no_pudo_responder() {
    let b = banco().await;
    chat_con_uno(&b, ANA, "2026-06-01T12:00:00Z").await;
    let cel = Celular::nuevo(&b, historia(ANA, "2026-05-31T09:00:00Z", 400, 2));
    let (mut t, mut ahora) = (Trabajo::default(), f(HOY));
    b.tocar(ANA, ahora).await;
    cel.modo(Modo::Mudo);
    andar(&b, &cel, &mut t, &mut ahora, 1).await;
    assert!(b.vista(ANA).await.esperando);
    // Se cierra la app; el celular alcanzó a responder antes (queda en el buzón).
    cel.responder(ANA).await;

    // Se abre otra vez, todavía sin conexión: espera, sin pedir ni contar nada.
    reanudar(&b.pool, ORG).await.unwrap();
    t = Trabajo::default(); // lo que recordaba el servicio se pierde al cerrar
    cel.conectado.store(false, Ordering::SeqCst);
    cel.modo(Modo::Responde);
    andar(&b, &cel, &mut t, &mut ahora, 30).await;
    let v = b.vista(ANA).await;
    assert_eq!(v.estado, "trayendo");
    assert_eq!(v.tandas, 1, "lo que llegó antes del cierre cuenta");
    assert_eq!(v.detalle.as_deref(), Some(ESPERA_NUMERO));
    assert_eq!(cel.pedidos().len(), 1);
    let sin: i64 = sqlx::query_scalar("SELECT sin_respuesta FROM wa_historial_pedidos")
        .fetch_one(&b.pool)
        .await
        .unwrap();
    assert_eq!(sin, 0);

    // Se conecta y sigue sola hasta el año.
    cel.conectado.store(true, Ordering::SeqCst);
    andar(&b, &cel, &mut t, &mut ahora, 200).await;
    let v = b.vista(ANA).await;
    assert_eq!((v.estado.as_str(), v.tandas), ("listo", 4), "{v:?}");
    b.revisar().await;
    assert_eq!(b.mensajes(ANA).await.len(), 201);
    b.pool.close().await;
}

#[tokio::test]
async fn lo_que_ya_vino_en_la_exportacion_no_se_repite_y_toma_su_id() {
    let b = banco().await;
    chat_con_uno(&b, ANA, "2026-06-01T12:00:00Z").await;
    let tiene = historia(ANA, "2026-05-31T09:00:20Z", 400, 2);
    // Ya se importó el «Exportar chat» con 30 de esos mensajes (sin segundos ni id de WhatsApp).
    let entrantes: Vec<Entrante> = tiene[10..40]
        .iter()
        .map(|m| Entrante {
            clave: format!("exp-{}", m.id),
            id_whatsapp: None,
            fecha: m.fecha - TimeDelta::seconds(20),
            con_segundos: false,
            mio: false,
            remitente: "573000000001".into(),
            remitente_nombre: Some("Ana".into()),
            conocido: true,
            texto: m.texto.clone(),
            tipo: "texto".into(),
            editado: false,
            archivo: None,
        })
        .collect();
    let chat = b.chat_id(ANA).await;
    let r = juntar::juntar(&b.pool, ORG, &chat, Origen::Exportacion, entrantes)
        .await
        .unwrap();
    assert_eq!(r.nuevos, 30);
    assert_eq!(b.mensajes(ANA).await.len(), 31);

    let cel = Celular::nuevo(&b, tiene);
    let (mut t, mut ahora) = (Trabajo::default(), f(HOY));
    b.tocar(ANA, ahora).await;
    // La meta sale de lo más viejo guardado, también de lo importado.
    let mas_viejo_importado = f("2026-05-31T09:00:00Z") - TimeDelta::days(2 * 39);
    assert_eq!(
        f(&b.vista(ANA).await.hasta),
        un_anio_antes(mas_viejo_importado)
    );
    // Como lo haría el servicio: la revisión pasa cada tanda mientras se trae lo demás.
    for _ in 0..60 {
        andar(&b, &cel, &mut t, &mut ahora, 3).await;
        b.revisar().await;
    }
    let v = b.vista(ANA).await;
    assert_eq!(v.estado, "listo", "{v:?}");
    let ana = b.mensajes(ANA).await;
    let textos: std::collections::BTreeSet<_> = ana.iter().map(|m| &m.1).collect();
    assert_eq!(textos.len(), ana.len(), "ningún mensaje dos veces");
    // Lo importado quedó con su id de WhatsApp (ya no con el de la exportación) y su origen.
    let importados: Vec<_> = ana.iter().filter(|m| m.2 == "exportacion").collect();
    assert_eq!(importados.len(), 30);
    assert!(
        importados.iter().all(|m| !m.0.contains(':')),
        "{importados:?}"
    );
    b.pool.close().await;
}

#[tokio::test]
async fn en_un_grupo_y_con_dos_chats_a_la_vez_va_de_a_una_tanda() {
    let b = banco().await;
    chat_con_uno(&b, GRUPO, "2026-06-01T12:00:00Z").await;
    chat_con_uno(&b, ANA, "2026-06-01T12:00:00Z").await;
    chat_con_uno(&b, OTRA, "2026-06-01T12:00:00Z").await;
    let mut tiene = historia(GRUPO, "2026-05-31T09:00:00Z", 400, 1);
    tiene.extend(historia(ANA, "2026-05-31T09:00:00Z", 200, 3));
    tiene.extend(historia(OTRA, "2026-05-31T09:00:00Z", 120, 3));
    let cel = Celular::nuevo(&b, tiene);
    let (mut t, mut ahora) = (Trabajo::default(), f(HOY));
    b.tocar(GRUPO, ahora).await;
    b.tocar(ANA, ahora).await;
    andar(&b, &cel, &mut t, &mut ahora, 400).await;
    let (g, a) = (b.vista(GRUPO).await, b.vista(ANA).await);
    assert_eq!((g.estado.as_str(), g.tandas), ("listo", 8), "{g:?}");
    assert_eq!((a.estado.as_str(), a.tandas), ("listo", 3), "{a:?}");
    // Se turnan: el primero no termina antes de que empiece el otro.
    let pedidos = cel.pedidos();
    assert_eq!(pedidos.len(), 11);
    assert_ne!(pedidos[0], pedidos[1]);
    b.revisar().await;
    assert_eq!(b.mensajes(GRUPO).await.len(), 401);
    assert_eq!(b.mensajes(ANA).await.len(), 151);
    assert_eq!(
        b.mensajes(OTRA).await.len(),
        1,
        "los demás chats no cambian"
    );
    b.pool.close().await;
}

#[tokio::test]
async fn el_boton_sin_motor_o_en_un_chat_que_no_es_de_whatsapp_no_deja_nada() {
    let b = banco().await;
    chat_con_uno(&b, ANA, "2026-06-01T12:00:00Z").await;
    let panel = Panel::default();
    let chat = b.chat_id(ANA).await;
    let e = empezar(&b.pool, ORG, &panel, &chat).await.unwrap_err();
    assert!(e.to_string().contains("no está conectado"), "{e}");
    assert!(ver(&b.pool, ORG, &chat).await.unwrap().is_none());

    // Un chat de una exportación (WhatsApp no lo conoce) y uno sin mensajes.
    for (id, canal) in [("i1", "importado:abc"), ("v1", OTRA)] {
        sqlx::query(
            "INSERT INTO wa_chats (id, organizacion_id, canal_id, nombre, es_grupo, marca, creado)
             VALUES (?, ?, ?, 'x', 0, 'sin_decidir', '2026-01-01')",
        )
        .bind(id)
        .bind(ORG)
        .bind(canal)
        .execute(&b.pool)
        .await
        .unwrap();
        let e = empezar(&b.pool, ORG, &panel, id).await.unwrap_err();
        assert!(
            e.to_string().contains("exportación") || e.to_string().contains("desde dónde"),
            "{e}"
        );
        assert!(ver(&b.pool, ORG, id).await.unwrap().is_none());
    }
    assert!(empezar(&b.pool, ORG, &panel, "no-existe").await.is_err());

    // Al borrar el chat se va su pedido.
    b.tocar(ANA, f(HOY)).await;
    sqlx::query("DELETE FROM wa_mensajes WHERE chat_id = ?")
        .bind(&chat)
        .execute(&b.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM wa_chats WHERE id = ?")
        .bind(&chat)
        .execute(&b.pool)
        .await
        .unwrap();
    let quedan: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM wa_historial_pedidos")
        .fetch_one(&b.pool)
        .await
        .unwrap();
    assert_eq!(quedan, 0);
    b.pool.close().await;
}

#[tokio::test]
async fn un_pedido_que_falla_se_vuelve_a_intentar_sin_detener_el_trabajo() {
    let b = banco().await;
    chat_con_uno(&b, ANA, "2026-06-01T12:00:00Z").await;
    let cel = Celular::nuevo(&b, historia(ANA, "2026-05-31T09:00:00Z", 400, 2));
    let (mut t, mut ahora) = (Trabajo::default(), f(HOY));
    b.tocar(ANA, ahora).await;
    let hasta = b.vista(ANA).await.hasta;
    // Falla una vez con el número todavía conectado (un corte corto del wifi) y luego responde.
    cel.fallan.store(1, Ordering::SeqCst);
    andar(&b, &cel, &mut t, &mut ahora, 1).await;
    let v = b.vista(ANA).await;
    assert_eq!(v.estado, "trayendo", "{v:?}");
    assert_eq!(
        v.detalle.as_deref(),
        Some("no se pudo pedir al celular; se vuelve a intentar")
    );
    andar(&b, &cel, &mut t, &mut ahora, 200).await;
    let v = b.vista(ANA).await;
    assert_eq!((v.estado.as_str(), v.tandas), ("listo", 4), "{v:?}");
    assert_eq!(v.hasta, hasta, "la meta no cambió");
    assert_eq!(cel.pedidos().len(), 5);

    // Si falla siempre, al tercero queda «el celular no tiene más» (como sin respuesta), no detenido.
    b.tocar(ANA, ahora).await;
    cel.fallan.store(u64::MAX, Ordering::SeqCst);
    andar(&b, &cel, &mut t, &mut ahora, 200).await;
    let v = b.vista(ANA).await;
    assert_eq!(v.estado, "sin_mas", "{v:?}");
    assert_eq!(cel.pedidos().len(), 8);
    b.pool.close().await;
}

/// Una respuesta del celular con dos mensajes de texto de cada chat (como llega un historial pedido).
fn respuesta(chats: &[&str]) -> wa::HistorySync {
    use whatsapp_rust::protobuf::MessageField;
    let mut h = wa::HistorySync::default();
    for (n, chat) in chats.iter().enumerate() {
        let mut conv = wa::Conversation::default();
        conv.id = chat.to_string();
        for i in 0..2 {
            let mut k = wa::MessageKey::default();
            k.id = Some(format!("TARDE-{n}-{i}"));
            k.remote_jid = Some(chat.to_string());
            k.from_me = Some(false);
            let mut m = wa::Message::default();
            m.conversation = Some(format!("viejo {i}"));
            let mut w = wa::WebMessageInfo::default();
            w.key = MessageField::some(k);
            w.message_timestamp = Some(1_780_000_000 + i);
            w.message = MessageField::some(m);
            let mut hm = wa::HistorySyncMsg::default();
            hm.message = MessageField::some(w);
            conv.messages.push(hm);
        }
        h.conversations.push(conv);
    }
    h
}

#[tokio::test]
async fn la_respuesta_que_llega_despues_de_borrar_el_chat_no_lo_hace_volver() {
    let b = banco().await;
    chat_con_uno(&b, ANA, "2026-06-01T12:00:00Z").await;
    chat_con_uno(&b, OTRA, "2026-06-01T12:00:00Z").await;
    b.tocar(ANA, f(HOY)).await;
    // Se borra el chat de Ana (como lo hace «Borrar»: el chat, sus mensajes, su buzón y su pedido).
    let chat = b.chat_id(ANA).await;
    for q in [
        "DELETE FROM wa_mensajes WHERE chat_id = ?1",
        "DELETE FROM wa_chats WHERE id = ?1",
        "DELETE FROM wa_motor_mensajes WHERE chat_jid = ?2",
        "DELETE FROM wa_motor_chats WHERE jid = ?2",
    ] {
        sqlx::query(q)
            .bind(&chat)
            .bind(ANA)
            .execute(&b.pool)
            .await
            .unwrap();
    }
    // La respuesta que ya iba en camino llega después: lo de Ana no se guarda, lo del chat que sigue sí.
    let buzon = Buzon::nuevo(b.pool.clone(), ORG.into(), Arc::default());
    let bot = armar(&b._tmp.path().join("sesion-prueba.db"), &buzon, "n1")
        .await
        .unwrap();
    let cliente = bot.client();
    anotar_historial(&buzon, "n1", &cliente, &respuesta(&[ANA, OTRA]), true)
        .await
        .unwrap();
    b.revisar().await;
    let vuelve: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM wa_chats WHERE canal_id = ?")
        .bind(ANA)
        .fetch_one(&b.pool)
        .await
        .unwrap();
    assert_eq!(vuelve, 0, "el chat borrado no vuelve");
    assert_eq!(b.mensajes(OTRA).await.len(), 3);

    // El historial que manda el celular al vincular (no pedido) sí trae chats nuevos.
    anotar_historial(&buzon, "n1", &cliente, &respuesta(&[ANA]), false)
        .await
        .unwrap();
    b.revisar().await;
    assert_eq!(b.mensajes(ANA).await.len(), 2);
    b.pool.close().await;
}
