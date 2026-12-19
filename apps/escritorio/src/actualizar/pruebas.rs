//! Pruebas de las actualizaciones: un GitHub de mentira (wiremock en 127.0.0.1), llaves de prueba y programas de
//! mentira en carpetas de `::pruebas::carpeta()`. Nunca internet de verdad.

use super::*;
use ed25519_dalek::{Signer, SigningKey};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn llave_de_prueba() -> SigningKey {
    SigningKey::from_bytes(&[7u8; 32])
}

/// Un zip con esos archivos (nombre, contenido).
fn zip_con(archivos: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
    for (nombre, datos) in archivos {
        z.start_file(
            *nombre,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
        z.write_all(datos).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn zip_bueno(version: &str) -> Vec<u8> {
    zip_con(&[
        ("BuildDesk.exe", format!("app {version}").as_bytes()),
        (
            "builddesk-consola.exe",
            format!("consola {version}").as_bytes(),
        ),
        ("LEAME.txt", b"nota"),
    ])
}

/// `latest.json` firmado con `llave` para ese zip, servido en `servidor`.
fn ultima(llave: &SigningKey, version: &str, zip: &[u8], servidor: &MockServer) -> Ultima {
    let sha256 = hex::encode(Sha256::digest(zip));
    let notas = format!("Lo nuevo de la {version}.");
    let firma = base64::engine::general_purpose::STANDARD.encode(
        llave
            .sign(mensaje(version, &sha256, &notas).as_bytes())
            .to_bytes(),
    );
    Ultima {
        version: version.into(),
        notas,
        zip: format!("{}/descargas/builddesk.zip", servidor.uri()),
        sha256,
        firma,
    }
}

/// Monta `latest.json` y el zip; el zip debe pedirse `veces_zip` veces.
async fn montar(servidor: &MockServer, u: &Ultima, zip: Vec<u8>, veces_zip: u64) {
    Mock::given(method("GET"))
        .and(path("/latest.json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(u))
        .mount(servidor)
        .await;
    Mock::given(method("GET"))
        .and(path("/descargas/builddesk.zip"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(zip))
        .expect(veces_zip)
        .mount(servidor)
        .await;
}

async fn revisar_en(servidor: &MockServer, instalada: &str, carpeta: &Path) -> R<Revisado> {
    revisar(
        &cliente().unwrap(),
        &servidor.uri(),
        &llave_de_prueba().verifying_key(),
        instalada,
        carpeta,
        None,
    )
    .await
}

#[test]
fn las_versiones_se_comparan_como_numeros() {
    assert_eq!(numero("0.4.2"), Some((0, 4, 2)));
    assert_eq!(numero("v0.10.0"), Some((0, 10, 0)));
    assert!(numero("0.10.0") > numero("0.9.9"));
    assert_eq!(numero("0.4"), None);
    assert_eq!(numero("0.4.2.1"), None);
    assert_eq!(numero("0.4.x"), None);
    // 0.4.5: la edición -a se compara con el mismo número; otra cosa detrás no es una versión.
    assert_eq!(numero("0.4.5-a"), Some((0, 4, 5)));
    assert_eq!(numero("0.4.5-b"), None);
}

/// 0.4.5: `latest.json` (o `latest-a.json`) y su zip en `servidor`, con esos nombres.
async fn montar_como(servidor: &MockServer, json: &str, u: &Ultima, zip_en: &str, zip: Vec<u8>) {
    Mock::given(method("GET"))
        .and(path(format!("/{json}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(u))
        .mount(servidor)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/descargas/{zip_en}")))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(zip))
        .mount(servidor)
        .await;
}

/// 0.4.5: las dos ediciones van en la misma versión de GitHub y cada una se pone al día solo con lo suyo: la completa
/// con `latest.json` y su zip, la -a con `latest-a.json` y el suyo.
#[tokio::test]
async fn cada_edicion_se_actualiza_solo_con_lo_suyo() {
    let tmp = ::pruebas::carpeta();
    let servidor = MockServer::start().await;
    let llave = llave_de_prueba();
    let (zip, zip_a) = (zip_bueno("0.5.0"), zip_bueno("0.5.0-a"));
    let u = ultima(&llave, "0.5.0", &zip, &servidor);
    let mut u_a = ultima(&llave, "0.5.0-a", &zip_a, &servidor);
    u_a.zip = format!("{}/descargas/builddesk-a.zip", servidor.uri());
    montar_como(&servidor, "latest.json", &u, "builddesk.zip", zip).await;
    montar_como(&servidor, "latest-a.json", &u_a, "builddesk-a.zip", zip_a).await;
    for (instalada, debe) in [("0.4.5", "0.5.0"), ("0.4.5-a", "0.5.0-a")] {
        let carpeta = tmp.path().join(instalada);
        let Revisado::Lista(l) = revisar_en(&servidor, instalada, &carpeta).await.unwrap() else {
            panic!("debía quedar lista para la {instalada}");
        };
        assert_eq!(l.version, debe);
        assert_eq!(
            fs::read(l.carpeta.join("BuildDesk.exe")).unwrap(),
            format!("app {debe}").as_bytes()
        );
        assert!(
            carpeta
                .join(format!("builddesk-{debe}-windows.zip"))
                .is_file()
        );
        // Al día con la misma versión de su edición.
        assert_eq!(
            revisar_en(&servidor, debe, &carpeta).await.unwrap(),
            Revisado::AlDia(debe.into())
        );
    }
}

/// 0.4.5: aunque la descripción de una edición quedara en el archivo de la otra (bien firmada), no se pone: la -a nunca
/// instala un zip de la completa, ni al revés. Y la firma de una no sirve para la otra.
#[tokio::test]
async fn una_edicion_nunca_instala_la_otra() {
    let tmp = ::pruebas::carpeta();
    let llave = llave_de_prueba();
    let servidor = MockServer::start().await;
    let (zip, zip_a) = (zip_bueno("0.5.0"), zip_bueno("0.5.0-a"));
    let u = ultima(&llave, "0.5.0", &zip, &servidor);
    let u_a = ultima(&llave, "0.5.0-a", &zip_a, &servidor);
    // Cruzadas: la completa en latest-a.json y la -a en latest.json.
    montar_como(&servidor, "latest-a.json", &u, "builddesk.zip", zip).await;
    montar_como(&servidor, "latest.json", &u_a, "builddesk.zip", zip_a).await;
    for instalada in ["0.4.5-a", "0.4.5"] {
        let carpeta = tmp.path().join(instalada);
        let e = revisar_en(&servidor, instalada, &carpeta)
            .await
            .unwrap_err();
        assert!(e.contains("otra edición"), "{instalada}: {e}");
        assert!(!carpeta.exists(), "no se bajó nada para la {instalada}");
    }
    // Ponerle o quitarle el «-a» a una versión firmada rompe la firma.
    let publica = llave.verifying_key();
    assert!(firma_buena(&publica, &u) && firma_buena(&publica, &u_a));
    for cambiada in [
        Ultima {
            version: "0.5.0-a".into(),
            ..u.clone()
        },
        Ultima {
            version: "0.5.0".into(),
            ..u_a.clone()
        },
    ] {
        assert!(!firma_buena(&publica, &cambiada), "{cambiada:?}");
    }
}

#[test]
fn la_llave_publica_se_lee_sin_los_comentarios() {
    let publica = base64::engine::general_purpose::STANDARD
        .encode(llave_de_prueba().verifying_key().to_bytes());
    let texto = format!("# comentario\n\n{publica}\n");
    assert_eq!(llave_de(&texto), Some(llave_de_prueba().verifying_key()));
    assert_eq!(llave_de("# sin llave todavía\n"), None);
    assert_eq!(llave_de("no-es-base64"), None);
    // La que va dentro del programa, si ya está, se lee bien (si no, el programa no acepta ninguna versión).
    let propia = LLAVE
        .lines()
        .any(|l| !l.trim().is_empty() && !l.starts_with('#'));
    assert_eq!(llave_de(LLAVE).is_some(), propia);
}

#[test]
fn la_firma_cubre_la_version_el_sha_y_las_notas() {
    let servidor_falso = "http://127.0.0.1:1";
    let llave = llave_de_prueba();
    let sha = hex::encode(Sha256::digest(b"zip"));
    let firma = base64::engine::general_purpose::STANDARD.encode(
        llave
            .sign(mensaje("0.5.0", &sha, "Notas").as_bytes())
            .to_bytes(),
    );
    let u = Ultima {
        version: "0.5.0".into(),
        notas: "Notas".into(),
        zip: format!("{servidor_falso}/z.zip"),
        sha256: sha.clone(),
        firma,
    };
    let publica = llave.verifying_key();
    assert!(firma_buena(&publica, &u));
    for cambiada in [
        Ultima {
            version: "0.6.0".into(),
            ..u.clone()
        },
        Ultima {
            notas: "Otras notas".into(),
            ..u.clone()
        },
        Ultima {
            sha256: hex::encode(Sha256::digest(b"otro")),
            ..u.clone()
        },
        Ultima {
            firma: "AAAA".into(),
            ..u.clone()
        },
    ] {
        assert!(!firma_buena(&publica, &cambiada), "{cambiada:?}");
    }
    // Otra llave no sirve.
    assert!(!firma_buena(
        &SigningKey::from_bytes(&[9u8; 32]).verifying_key(),
        &u
    ));
}

#[tokio::test]
async fn una_version_mayor_se_baja_se_revisa_y_queda_lista() {
    let tmp = ::pruebas::carpeta();
    let carpeta = tmp.path().join("actualizar");
    let servidor = MockServer::start().await;
    let zip = zip_bueno("0.5.0");
    let u = ultima(&llave_de_prueba(), "0.5.0", &zip, &servidor);
    montar(&servidor, &u, zip, 1).await;
    let Revisado::Lista(l) = revisar_en(&servidor, "0.4.2", &carpeta).await.unwrap() else {
        panic!("debía quedar lista");
    };
    assert_eq!(l.version, "0.5.0");
    assert_eq!(l.notas, "Lo nuevo de la 0.5.0.");
    assert_eq!(
        fs::read(l.carpeta.join("BuildDesk.exe")).unwrap(),
        b"app 0.5.0"
    );
    assert_eq!(
        fs::read(l.carpeta.join("builddesk-consola.exe")).unwrap(),
        b"consola 0.5.0"
    );
    assert!(
        !l.carpeta.join("LEAME.txt").exists(),
        "solo los dos programas"
    );
    // Una segunda revisión no la vuelve a bajar (el zip ya estaba): `expect(1)` lo revisa al soltar el servidor.
    let otra = revisar_en(&servidor, "0.4.2", &carpeta).await.unwrap();
    assert_eq!(otra, Revisado::Lista(l));
}

/// 0.4.3: la versión que no abrió bien en este PC no se vuelve a bajar ni a poner sola; una más nueva, sí.
#[tokio::test]
async fn la_version_que_no_abrio_no_se_vuelve_a_poner_sola() {
    let tmp = ::pruebas::carpeta();
    let carpeta = tmp.path().join("actualizar");
    let servidor = MockServer::start().await;
    let zip = zip_bueno("0.5.0");
    let u = ultima(&llave_de_prueba(), "0.5.0", &zip, &servidor);
    montar(&servidor, &u, zip, 0).await;
    let r = revisar(
        &cliente().unwrap(),
        &servidor.uri(),
        &llave_de_prueba().verifying_key(),
        "0.4.3",
        &carpeta,
        Some("0.5.0"),
    )
    .await
    .unwrap();
    assert_eq!(r, Revisado::Descartada("0.5.0".into()));
    assert!(!carpeta.exists(), "no se bajó nada");
    let servidor = MockServer::start().await;
    let zip = zip_bueno("0.5.1");
    let u = ultima(&llave_de_prueba(), "0.5.1", &zip, &servidor);
    montar(&servidor, &u, zip, 1).await;
    let r = revisar(
        &cliente().unwrap(),
        &servidor.uri(),
        &llave_de_prueba().verifying_key(),
        "0.4.3",
        &carpeta,
        Some("0.5.0"),
    )
    .await
    .unwrap();
    assert!(matches!(r, Revisado::Lista(l) if l.version == "0.5.1"));
}

#[tokio::test]
async fn una_version_igual_o_menor_no_se_baja() {
    let tmp = ::pruebas::carpeta();
    let carpeta = tmp.path().join("actualizar");
    for (publicada, instalada) in [("0.4.2", "0.4.2"), ("0.4.1", "0.4.2"), ("0.3.9", "0.10.0")] {
        let servidor = MockServer::start().await;
        let zip = zip_bueno(publicada);
        let u = ultima(&llave_de_prueba(), publicada, &zip, &servidor);
        montar(&servidor, &u, zip, 0).await;
        assert_eq!(
            revisar_en(&servidor, instalada, &carpeta).await.unwrap(),
            Revisado::AlDia(publicada.into())
        );
    }
    assert!(!carpeta.exists(), "no se bajó nada");
}

#[tokio::test]
async fn con_firma_mala_no_se_baja_nada() {
    let tmp = ::pruebas::carpeta();
    let carpeta = tmp.path().join("actualizar");
    let servidor = MockServer::start().await;
    let zip = zip_bueno("0.5.0");
    // Firmada con otra llave.
    let u = ultima(
        &SigningKey::from_bytes(&[9u8; 32]),
        "0.5.0",
        &zip,
        &servidor,
    );
    montar(&servidor, &u, zip, 0).await;
    let e = revisar_en(&servidor, "0.4.2", &carpeta).await.unwrap_err();
    assert!(e.contains("no tiene una firma válida"), "{e}");
    assert!(!carpeta.exists());
}

#[tokio::test]
async fn con_otro_sha256_se_descarta_sin_dejar_nada() {
    let tmp = ::pruebas::carpeta();
    let carpeta = tmp.path().join("actualizar");
    let servidor = MockServer::start().await;
    let zip = zip_bueno("0.5.0");
    // Firmado el zip bueno, pero el servidor entrega otro.
    let u = ultima(&llave_de_prueba(), "0.5.0", &zip, &servidor);
    montar(&servidor, &u, zip_bueno("0.6.6"), 1).await;
    let e = revisar_en(&servidor, "0.4.2", &carpeta).await.unwrap_err();
    assert!(e.contains("sha256"), "{e}");
    assert_eq!(fs::read_dir(&carpeta).unwrap().count(), 0, "ni el .parte");
}

#[tokio::test]
async fn un_zip_sin_los_dos_programas_se_descarta() {
    let tmp = ::pruebas::carpeta();
    let carpeta = tmp.path().join("actualizar");
    let servidor = MockServer::start().await;
    let zip = zip_con(&[("BuildDesk.exe", b"app"), ("LEAME.txt", b"nota")]);
    let u = ultima(&llave_de_prueba(), "0.5.0", &zip, &servidor);
    montar(&servidor, &u, zip, 1).await;
    let e = revisar_en(&servidor, "0.4.2", &carpeta).await.unwrap_err();
    assert!(e.contains("no trae builddesk-consola.exe"), "{e}");
    assert_eq!(fs::read_dir(&carpeta).unwrap().count(), 0);
}

#[tokio::test]
async fn sin_internet_o_repositorio_privado_falla_con_su_porque() {
    let tmp = ::pruebas::carpeta();
    let servidor = MockServer::start().await;
    // Repositorio privado: GitHub responde 404.
    Mock::given(method("GET"))
        .and(path("/latest.json"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&servidor)
        .await;
    let e = revisar_en(&servidor, "0.4.2", tmp.path())
        .await
        .unwrap_err();
    assert!(e.contains("404"), "{e}");
    // Sin nadie escuchando.
    let e = revisar(
        &cliente().unwrap(),
        "http://127.0.0.1:9",
        &llave_de_prueba().verifying_key(),
        "0.4.2",
        tmp.path(),
        None,
    )
    .await
    .unwrap_err();
    assert!(e.contains("no se pudo llegar"), "{e}");
}

/// Programas «instalados» y «nuevos» de mentira.
fn programas_de_mentira(raiz: &Path) -> (PathBuf, PathBuf) {
    let (programa, nuevos) = (raiz.join("programa"), raiz.join("nuevos"));
    fs::create_dir_all(&programa).unwrap();
    fs::create_dir_all(&nuevos).unwrap();
    for p in PROGRAMAS {
        fs::write(programa.join(p), format!("viejo {p}")).unwrap();
        fs::write(nuevos.join(p), format!("nuevo {p}")).unwrap();
    }
    fs::create_dir_all(programa.join("datos")).unwrap();
    fs::write(programa.join("datos").join("tablero.db"), b"base").unwrap();
    (programa, nuevos)
}

/// Lo que hay en la carpeta del programa (nombre y contenido), sin `datos`.
fn foto(programa: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<_> = fs::read_dir(programa)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| {
            (
                e.file_name().to_string_lossy().to_string(),
                fs::read(e.path()).unwrap(),
            )
        })
        .collect();
    v.sort();
    v
}

#[test]
fn poner_cambia_los_dos_programas_y_al_abrir_se_borran_los_viejos() {
    let tmp = ::pruebas::carpeta();
    let (programa, nuevos) = programas_de_mentira(tmp.path());
    poner(&programa, &nuevos).unwrap();
    for p in PROGRAMAS {
        assert_eq!(
            fs::read_to_string(programa.join(p)).unwrap(),
            format!("nuevo {p}")
        );
        assert_eq!(
            fs::read_to_string(programa.join(format!("{p}.viejo"))).unwrap(),
            format!("viejo {p}")
        );
    }
    assert_eq!(
        fs::read(programa.join("datos").join("tablero.db")).unwrap(),
        b"base"
    );
    assert!(queda_conector_viejo(&programa));
    assert_eq!(borrar_viejos(&programa), 2);
    assert!(
        !queda_conector_viejo(&programa),
        "n.º 774: se borró: no hay que reiniciar nada"
    );
    let nombres: Vec<String> = foto(&programa).into_iter().map(|(n, _)| n).collect();
    assert_eq!(nombres, ["BuildDesk.exe", "builddesk-consola.exe"]);
}

/// Un `.viejo` que todavía no se pudo borrar (el conector de antes seguía abierto) no frena la siguiente.
#[cfg(windows)]
#[test]
fn un_viejo_que_sigue_tomado_no_frena_la_siguiente() {
    let tmp = ::pruebas::carpeta();
    let (programa, nuevos) = programas_de_mentira(tmp.path());
    let tomado = programa.join("builddesk-consola.exe.viejo");
    fs::write(&tomado, b"mas viejo").unwrap();
    // Abierto sin dejar borrarlo (como un .exe que corre).
    let _abierto = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(1) // FILE_SHARE_READ: ni borrar ni cambiar el nombre
            .open(&tomado)
            .unwrap()
    };
    poner(&programa, &nuevos).unwrap();
    assert_eq!(
        fs::read_to_string(programa.join("builddesk-consola.exe")).unwrap(),
        "nuevo builddesk-consola.exe"
    );
    assert_eq!(
        fs::read_to_string(programa.join("builddesk-consola.exe.2.viejo")).unwrap(),
        "viejo builddesk-consola.exe"
    );
    // N.º 774: al abrir, el conector de antes sigue tomado (Claude Desktop lo tiene abierto): no se borra y se pide
    // reiniciar Claude Desktop.
    borrar_viejos(&programa);
    assert!(tomado.exists());
    assert!(queda_conector_viejo(&programa));
}

/// Falle donde falle, el programa queda exactamente como estaba: nunca un BuildDesk a medias.
#[test]
fn si_falla_a_mitad_todo_queda_como_estaba() {
    let tmp = ::pruebas::carpeta();
    let (programa, nuevos) = programas_de_mentira(tmp.path());
    let antes = foto(&programa);
    let mut pasos_totales = Vec::new();
    poner_con(&programa, &nuevos, &mut |p: &str| -> io::Result<()> {
        pasos_totales.push(p.to_string());
        Ok(())
    })
    .unwrap();
    assert_eq!(pasos_totales.len(), 6, "{pasos_totales:?}");
    for (falla, nombre) in pasos_totales.iter().enumerate() {
        let tmp = ::pruebas::carpeta();
        let (programa, nuevos) = programas_de_mentira(tmp.path());
        let mut n = 0;
        let r = poner_con(&programa, &nuevos, &mut |_: &str| -> io::Result<()> {
            n += 1;
            if n > falla {
                Err(io::Error::other("falla de prueba"))
            } else {
                Ok(())
            }
        });
        assert!(r.is_err());
        assert_eq!(foto(&programa), antes, "falló en el paso {falla}: {nombre}");
    }
    // Y si falta un programa nuevo (la copia falla de verdad), tampoco cambia nada.
    fs::remove_file(nuevos.join("builddesk-consola.exe")).unwrap();
    let tmp2 = ::pruebas::carpeta();
    let (programa2, _) = programas_de_mentira(tmp2.path());
    assert!(poner(&programa2, &nuevos).is_err());
    assert_eq!(foto(&programa2), antes);
}

fn lista_de_prueba() -> Lista {
    Lista {
        version: "0.5.0".into(),
        notas: String::new(),
        carpeta: PathBuf::from("no-importa"),
    }
}

#[tokio::test]
async fn solo_se_pone_al_cerrar_en_modo_solo_o_si_el_usuario_lo_pidio() {
    let tmp = ::pruebas::carpeta();
    let solo = Datos::de_prueba(tmp.path().join("solo"), |_| {})
        .await
        .con_config_guardada();
    let avisar = Datos::de_prueba(tmp.path().join("avisar"), |c| {
        c.actualizar.modo = "avisar".into()
    })
    .await
    .con_config_guardada();
    assert!(
        decidir(None, &solo, false).await.is_none(),
        "sin nada bajado"
    );
    assert!(
        decidir(Some(lista_de_prueba()), &solo, false)
            .await
            .is_some()
    );
    assert!(
        decidir(Some(lista_de_prueba()), &avisar, false)
            .await
            .is_none()
    );
    let pedida = decidir(Some(lista_de_prueba()), &avisar, true)
        .await
        .unwrap();
    assert!(pedida.reabrir, "al tocar «Actualizar» se vuelve a abrir");
    // El modo se lee de config.toml en el momento: cambiarlo no pide reabrir BuildDesk.
    guardar_modo(&avisar, "solo").unwrap();
    assert!(
        decidir(Some(lista_de_prueba()), &avisar, false)
            .await
            .is_some()
    );
    assert!(guardar_modo(&avisar, "nunca").is_err());
}

#[tokio::test]
async fn espera_si_la_cola_esta_enviando_o_hay_un_salio() {
    let tmp = ::pruebas::carpeta();
    let d = Datos::de_prueba(tmp.path(), |_| {})
        .await
        .con_config_guardada();
    d.sql(
        "INSERT INTO listas (id, organizacion_id, nombre, para_que, etiqueta_id, modelo, columnas, caminos, creada)
           VALUES ('l1', ?1, 'Cotizar', 'Precio', 'e', 'cotizacion', '[]', '[\"existente\"]', 'x');
         INSERT INTO lista_filas (id, organizacion_id, lista_id, nombre, estado, creada)
           VALUES ('f1', ?1, 'l1', 'Proveedor', 'listo', 'x');
         INSERT INTO envio_cola (id, organizacion_id, lista_id, fila_id, canal, destino, texto, estado, creado)
           VALUES ('v1', ?1, 'l1', 'f1', 'whatsapp', '573000000021@s.whatsapp.net', 'Hola', 'en_cola', 'x'),
                  ('v2', ?1, 'l1', 'f1', 'whatsapp', '573000000021@s.whatsapp.net', 'Hola', 'enviado', 'x')",
    )
    .await;
    // Lo que espera su turno o ya salió no frena nada.
    assert_eq!(envio_ocupado(&d).await.unwrap(), None);
    assert!(decidir(Some(lista_de_prueba()), &d, true).await.is_some());
    for (estado, dice) in [("dudoso", "¿Salió?"), ("enviando", "se está enviando")] {
        sqlx::query("UPDATE envio_cola SET estado = ? WHERE id = 'v1'")
            .bind(estado)
            .execute(&d.pool)
            .await
            .unwrap();
        assert_eq!(envio_ocupado(&d).await.unwrap().as_deref(), Some(estado));
        assert!(decidir(Some(lista_de_prueba()), &d, false).await.is_none());
        assert!(decidir(Some(lista_de_prueba()), &d, true).await.is_none());
        assert!(por_que_espera(estado).contains(dice));
    }
}

#[test]
fn sin_el_respaldo_del_cierre_no_se_pone() {
    let tmp = ::pruebas::carpeta();
    let carpeta = nucleo::carpeta::Carpeta::en(tmp.path()).unwrap();
    let desde = SystemTime::now();
    assert!(!respaldo_desde(&carpeta, desde));
    let dia = carpeta
        .respaldos()
        .join(chrono::Local::now().format("%Y-%m-%d").to_string());
    fs::create_dir_all(&dia).unwrap();
    fs::write(dia.join("tablero.db"), b"base").unwrap();
    assert!(respaldo_desde(&carpeta, desde));
    // Uno de antes de empezar a cerrar no cuenta.
    assert!(!respaldo_desde(
        &carpeta,
        SystemTime::now() + Duration::from_secs(60)
    ));
}

#[test]
fn solo_https_o_este_pc() {
    assert!(direccion_permitida("https://github.com/x.zip"));
    assert!(direccion_permitida("http://127.0.0.1:8080/x.zip"));
    assert!(!direccion_permitida("http://github.com/x.zip"));
    assert!(!direccion_permitida("file:///C:/x.zip"));
}

/// N.º 780: en la copia instalada solo se pide a `https://github.com/`, y GitHub solo puede redirigir a sus servidores
/// de archivos.
#[test]
fn en_la_copia_instalada_solo_github() {
    let base = "https://github.com/Acceltz/BuildDesk/releases/latest/download/latest.json";
    assert!(permitida(base, false, false));
    assert!(permitida(BASE, false, false));
    for (u, dice) in [
        (
            "https://objects.githubusercontent.com/x",
            "redirección de GitHub",
        ),
        (
            "https://release-assets.githubusercontent.com/x",
            "redirección de GitHub",
        ),
    ] {
        assert!(!permitida(u, false, false), "{dice}: no se pide directo");
        assert!(permitida(u, false, true), "{dice}: sí al redirigir");
    }
    for u in [
        "http://github.com/x.zip",
        "https://github.com.ejemplo.example/x.zip",
        "https://ejemplo.example/github.com/x.zip",
        "https://usuario@github.com/x.zip",
        "https://github.com:8443/x.zip",
        "http://127.0.0.1:8080/x.zip",
        "https://otra.example/x.zip",
        "file:///C:/x.zip",
        "no es una dirección",
    ] {
        assert!(!permitida(u, false, false), "{u}");
        assert!(!permitida(u, false, true), "{u} (redirigido)");
    }
    // La copia de pruebas además deja el GitHub de mentira de este PC.
    assert!(permitida("http://127.0.0.1:8080/x.zip", true, false));
    assert!(permitida("http://localhost:8080/x.zip", true, true));
    assert!(!permitida("http://otra.example/x.zip", true, false));
}

/// N.º 779: una descripción sin firma buena no dice «al día» (aunque sea de una versión igual o menor).
#[tokio::test]
async fn sin_firma_buena_tampoco_dice_al_dia() {
    let tmp = ::pruebas::carpeta();
    let carpeta = tmp.path().join("actualizar");
    let servidor = MockServer::start().await;
    let zip = zip_bueno("0.4.1");
    let u = ultima(
        &SigningKey::from_bytes(&[9u8; 32]),
        "0.4.1",
        &zip,
        &servidor,
    );
    montar(&servidor, &u, zip, 0).await;
    let e = revisar_en(&servidor, "0.4.2", &carpeta).await.unwrap_err();
    assert!(e.contains("no tiene una firma válida"), "{e}");
}

/// N.º 778: `latest.json` se lee por trozos y con tope (256 KB).
#[tokio::test]
async fn una_descripcion_enorme_se_corta_sin_leerla_entera() {
    let tmp = ::pruebas::carpeta();
    let servidor = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/latest.json"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![b' '; TOPE_JSON + 1]))
        .mount(&servidor)
        .await;
    let e = revisar_en(&servidor, "0.4.2", tmp.path())
        .await
        .unwrap_err();
    assert!(e.contains("demasiado grande"), "{e}");
}

/// N.º 773: tras «Actualizar» BuildDesk siempre se vuelve a abrir, se haya podido poner la versión o no (la cola
/// empezó a enviar, o no se pudo mirar); al cerrar la ventana sin tocarlo, no.
#[test]
fn tras_actualizar_siempre_se_vuelve_a_abrir() {
    assert!(hay_que_reabrir(None, true));
    assert!(!hay_que_reabrir(None, false));
    let tmp = ::pruebas::carpeta();
    let a = AlCerrar {
        lista: lista_de_prueba(),
        carpeta: nucleo::carpeta::Carpeta::en(tmp.path()).unwrap(),
        desde: SystemTime::now(),
        reabrir: false,
    };
    assert!(!hay_que_reabrir(Some(&a), false), "modo «solo» al cerrar");
    assert!(hay_que_reabrir(Some(&a), true));
}
