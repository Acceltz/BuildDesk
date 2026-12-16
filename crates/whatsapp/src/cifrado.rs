//! Paso 4.6d: abrir la copia de seguridad de WhatsApp Android cifrada de extremo a extremo
//! (`Databases/msgstore.db.crypt15`) con la clave de 64 dígitos que el usuario escribe en el Tablero.
//!
//! Cómo es el archivo (sacado de documentación pública y de proyectos de código abierto, ver
//! `docs/contexto/decisiones-v3-copia-cifrada.md`; no se copió código de ninguno):
//!
//! - Al comienzo, el largo de la cabecera (un número «varint» de protobuf) y la cabecera (`BackupPrefix`, protobuf).
//!   El campo 3 de la cabecera (`C15IV`) trae en su campo 1 el vector inicial de 16 bytes.
//! - Después, los datos cifrados con AES-256-GCM (vector de 16 bytes, sin datos adicionales).
//! - Al final, la etiqueta de GCM (16 bytes) y, en la copia de los mensajes, un MD5 de todo lo anterior (16 bytes).
//!   Si el MD5 no cuadra, la etiqueta es lo último (copias de varios archivos, sin MD5).
//! - Lo descifrado es la base `msgstore.db` comprimida con zlib.
//! - La llave de AES sale de la clave de 64 dígitos (32 bytes) con HKDF-SHA256 sin sal y el texto
//!   «backup encryption»: `HMAC(HMAC(0³², clave), "backup encryption" ‖ 0x01)`.
//!
//! Todo se hace por partes (64 KB a la vez), sin cargar la copia entera en memoria: una copia de años puede pesar
//! varios GB. La clave y la llave se borran de la memoria apenas se usan ([`zeroize`]).

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use aes::Aes256;
use aes::cipher::{BlockCipherEncrypt, KeyInit, KeyIvInit, StreamCipher};
use ghash::GHash;
use ghash::universal_hash::UniversalHash;
use md5::{Digest, Md5};
use zeroize::{Zeroize, Zeroizing};

type Ctr = ctr::Ctr32BE<Aes256>;

/// Lo que dice el Tablero si la clave no es la de esa copia (sin más detalle, a propósito).
pub const CLAVE_MALA: &str = "La clave no abre esta copia";

/// La clave de 64 dígitos. No se muestra nunca (ni en los registros) y se borra de la memoria al soltarla.
pub struct Clave(Zeroizing<[u8; 32]>);

impl std::fmt::Debug for Clave {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Clave(…)")
    }
}

impl Clave {
    /// La clave como la escribe el usuario: 64 dígitos hexadecimales (0-9, a-f), con o sin espacios o guiones.
    pub fn de_texto(texto: &str) -> Result<Clave, ErrorCopia> {
        let mut digitos: Zeroizing<Vec<u8>> = Zeroizing::new(
            texto
                .bytes()
                .filter(|b| !b.is_ascii_whitespace() && *b != b'-')
                .collect(),
        );
        let mut clave = Zeroizing::new([0u8; 32]);
        if digitos.len() != 64 || hex::decode_to_slice(&digitos[..], &mut clave[..]).is_err() {
            digitos.zeroize();
            return Err(ErrorCopia::ClaveIncompleta);
        }
        Ok(Clave(clave))
    }

    /// Para las pruebas: la clave con estos 32 bytes.
    pub fn de_bytes(bytes: [u8; 32]) -> Clave {
        Clave(Zeroizing::new(bytes))
    }

    /// La llave de AES-256 de la copia (HKDF-SHA256, sin sal, «backup encryption»).
    fn llave(&self) -> Zeroizing<[u8; 32]> {
        let mut llave = Zeroizing::new([0u8; 32]);
        hkdf::Hkdf::<sha2::Sha256>::new(None, &self.0[..])
            .expand(b"backup encryption", &mut llave[..])
            .expect("32 bytes caben en HKDF-SHA256");
        llave
    }
}

/// Por qué no se pudo abrir la copia. Ninguno lleva la clave ni nada de su contenido.
#[derive(Debug, thiserror::Error)]
pub enum ErrorCopia {
    #[error(
        "La clave debe tener 64 dígitos (números del 0 al 9 y letras de la a a la f), como la muestra WhatsApp"
    )]
    ClaveIncompleta,
    #[error("{CLAVE_MALA}")]
    ClaveMala,
    #[error(
        "Esta copia no está cifrada con la clave de 64 dígitos: en WhatsApp prenda la copia cifrada de extremo a extremo con «Usar clave de 64 dígitos» y haga una copia nueva"
    )]
    OtroTipo,
    #[error("La copia está dañada o incompleta: cópiela otra vez del celular")]
    Danada,
    #[error("no se pudo leer o escribir la copia: {0}")]
    Archivo(#[from] io::Error),
    #[error(
        "No se pudo escribir la copia abierta en este PC: revise que quede espacio en el disco ({0})"
    )]
    Escribir(io::Error),
}

/// Un error al pasarle datos a zlib: si los datos no son zlib (otra clave), `mala`; si falló el escribir en el
/// disco (lleno, por ejemplo), eso.
fn de_zlib(e: io::Error, mala: ErrorCopia) -> ErrorCopia {
    match e.kind() {
        io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData => mala,
        _ => ErrorCopia::Escribir(e),
    }
}

/// Lee un número «varint» de protobuf. `None` si se acaba o es demasiado largo.
fn varint(datos: &[u8], pos: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for i in 0..10 {
        let b = *datos.get(*pos)?;
        *pos += 1;
        v |= u64::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// El campo `numero` de tipo «bytes» (o mensaje) de un mensaje protobuf, si está.
fn campo(mensaje: &[u8], numero: u64) -> Option<&[u8]> {
    let mut pos = 0;
    while pos < mensaje.len() {
        let llave = varint(mensaje, &mut pos)?;
        match llave & 7 {
            0 => {
                varint(mensaje, &mut pos)?;
            }
            1 => pos += 8,
            5 => pos += 4,
            2 => {
                let largo = usize::try_from(varint(mensaje, &mut pos)?).ok()?;
                let fin = pos.checked_add(largo)?;
                let valor = mensaje.get(pos..fin)?;
                if llave >> 3 == numero {
                    return Some(valor);
                }
                pos = fin;
            }
            _ => return None,
        }
    }
    None
}

/// La cabecera: dónde empiezan los datos cifrados y el vector inicial.
fn cabecera(f: &mut impl Read) -> Result<(u64, [u8; 16]), ErrorCopia> {
    let mut primeros = [0u8; 5];
    let leidos = leer_lo_que_haya(f, &mut primeros)?;
    let mut pos = 0;
    let largo = varint(&primeros[..leidos], &mut pos).ok_or(ErrorCopia::OtroTipo)?;
    if largo == 0 || largo > 64 * 1024 {
        return Err(ErrorCopia::OtroTipo);
    }
    let mut proto = vec![0u8; largo as usize];
    let ya = (leidos - pos).min(proto.len());
    proto[..ya].copy_from_slice(&primeros[pos..pos + ya]);
    if ya < proto.len() {
        f.read_exact(&mut proto[ya..])
            .map_err(|_| ErrorCopia::OtroTipo)?;
    }
    // Campo 3 (`C15IV`), y en él el campo 1: el vector inicial.
    let iv = campo(&proto, 3)
        .and_then(|c15| campo(c15, 1))
        .filter(|iv| iv.len() == 16)
        .ok_or(ErrorCopia::OtroTipo)?;
    let mut v = [0u8; 16];
    v.copy_from_slice(iv);
    Ok((pos as u64 + largo, v))
}

fn leer_lo_que_haya(f: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

/// GHASH por partes (los bloques que no se completan esperan a la parte siguiente).
struct Ghash {
    g: GHash,
    resto: [u8; 16],
    en_resto: usize,
    largo: u64,
}

impl Ghash {
    fn new(h: &ghash::Key) -> Self {
        Ghash {
            g: GHash::new(h),
            resto: [0; 16],
            en_resto: 0,
            largo: 0,
        }
    }

    fn agregar(&mut self, mut datos: &[u8]) {
        self.largo += datos.len() as u64;
        if self.en_resto > 0 {
            let n = (16 - self.en_resto).min(datos.len());
            self.resto[self.en_resto..self.en_resto + n].copy_from_slice(&datos[..n]);
            self.en_resto += n;
            datos = &datos[n..];
            if self.en_resto < 16 {
                return;
            }
            self.g.update_padded(&self.resto);
            self.en_resto = 0;
        }
        let enteros = datos.len() / 16 * 16;
        self.g.update_padded(&datos[..enteros]);
        let sobra = &datos[enteros..];
        self.resto[..sobra.len()].copy_from_slice(sobra);
        self.en_resto = sobra.len();
    }

    /// La etiqueta de GCM: GHASH de los datos cifrados (sin datos adicionales) y sus largos, con la máscara.
    fn etiqueta(mut self, mascara: &[u8; 16]) -> [u8; 16] {
        self.g.update_padded(&self.resto[..self.en_resto]);
        let mut largos = ghash::Block::default();
        largos[8..].copy_from_slice(&(self.largo * 8).to_be_bytes());
        self.g.update(&[largos]);
        let mut t = [0u8; 16];
        for ((t, a), b) in t.iter_mut().zip(self.g.finalize().iter()).zip(mascara) {
            *t = a ^ b;
        }
        t
    }
}

/// AES-256-GCM con vector de 16 bytes, por partes: el GHASH inicial, el contador y la máscara de la etiqueta.
fn gcm(llave: &[u8; 32], iv: &[u8; 16]) -> (Ctr, Ghash, [u8; 16]) {
    let aes = Aes256::new_from_slice(llave).expect("llave de 32 bytes");
    let mut h = ghash::Key::default();
    aes.encrypt_block(&mut h);
    // Con un vector que no es de 12 bytes, el contador inicial es GHASH(vector ‖ largo del vector).
    let mut j0 = GHash::new(&h);
    j0.update_padded(iv);
    let mut largo = ghash::Block::default();
    largo[8..].copy_from_slice(&(16u64 * 8).to_be_bytes());
    j0.update(&[largo]);
    let j0 = j0.finalize();
    let mut ctr = Ctr::new_from_slices(llave, &j0).expect("llave y contador de su tamaño");
    let mut mascara = [0u8; 16];
    ctr.apply_keystream(&mut mascara);
    let gh = Ghash::new(&h);
    h.zeroize();
    (ctr, gh, mascara)
}

/// Compara sin cortar en la primera diferencia.
fn iguales(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |x, (p, q)| x | (p ^ q)) == 0
}

/// Dónde termina lo cifrado y cuál es la etiqueta: con MD5 al final (la copia de los mensajes) o sin él.
fn final_de(f: &mut File, total: u64, inicio: u64) -> Result<(u64, [u8; 16]), ErrorCopia> {
    if total < inicio + 32 + 2 {
        return Err(ErrorCopia::Danada);
    }
    let mut ultimos = [0u8; 32];
    f.seek(SeekFrom::Start(total - 32))?;
    f.read_exact(&mut ultimos)?;
    // MD5 de todo lo anterior (la cabecera incluida) y, por si acaso, solo de lo cifrado con su etiqueta.
    let mut todo = Md5::new();
    let mut sin_cabecera = Md5::new();
    f.seek(SeekFrom::Start(0))?;
    let mut lector = BufReader::with_capacity(1 << 16, (&mut *f).take(total - 16));
    let mut buf = vec![0u8; 1 << 16];
    let mut pos = 0u64;
    loop {
        let n = lector.read(&mut buf)?;
        if n == 0 {
            break;
        }
        todo.update(&buf[..n]);
        let desde = inicio.saturating_sub(pos).min(n as u64) as usize;
        sin_cabecera.update(&buf[desde..n]);
        pos += n as u64;
    }
    let md5 = &ultimos[16..];
    let mut etiqueta = [0u8; 16];
    if iguales(&todo.finalize(), md5) || iguales(&sin_cabecera.finalize(), md5) {
        etiqueta.copy_from_slice(&ultimos[..16]);
        Ok((total - 32, etiqueta))
    } else {
        etiqueta.copy_from_slice(md5);
        Ok((total - 16, etiqueta))
    }
}

/// Descifra la copia `origen` y deja la base (`msgstore.db`) en `destino`. Con la clave equivocada (o una copia
/// de otro celular) devuelve [`ErrorCopia::ClaveMala`] y no deja nada en `destino`.
pub fn descifrar(origen: &Path, destino: &Path, clave: &Clave) -> Result<(), ErrorCopia> {
    let r = descifrar_en(origen, destino, clave);
    if r.is_err() {
        let _ = std::fs::remove_file(destino);
    }
    r
}

fn descifrar_en(origen: &Path, destino: &Path, clave: &Clave) -> Result<(), ErrorCopia> {
    let f = File::open(origen)?;
    let salida = BufWriter::with_capacity(
        1 << 16,
        File::create(destino).map_err(ErrorCopia::Escribir)?,
    );
    let mut salida = descifrar_hacia(f, clave, salida)?;
    salida.flush().map_err(ErrorCopia::Escribir)?;
    drop(salida);
    let mut inicio_base = [0u8; 16];
    let n = leer_lo_que_haya(&mut File::open(destino)?, &mut inicio_base)?;
    if &inicio_base[..n] != b"SQLite format 3\0" {
        return Err(ErrorCopia::Danada);
    }
    Ok(())
}

/// Descifra y descomprime la copia `f` hacia `salida` (y la devuelve, para vaciarla).
fn descifrar_hacia<W: Write>(mut f: File, clave: &Clave, salida: W) -> Result<W, ErrorCopia> {
    let total = f.metadata()?.len();
    let (inicio, iv) = cabecera(&mut BufReader::new(&mut f))?;
    let (fin, etiqueta) = final_de(&mut f, total, inicio)?;
    let llave = clave.llave();
    let (mut ctr, mut ghash, mascara) = gcm(&llave, &iv);
    drop(llave);

    f.seek(SeekFrom::Start(inicio))?;
    let mut lector = BufReader::with_capacity(1 << 16, f.take(fin - inicio));
    let mut zlib = flate2::write::ZlibDecoder::new(salida);
    let mut buf = vec![0u8; 1 << 16];
    let mut primero = true;
    loop {
        let n = lector.read(&mut buf)?;
        if n == 0 {
            break;
        }
        ghash.agregar(&buf[..n]);
        ctr.apply_keystream(&mut buf[..n]);
        // Lo descifrado empieza con la cabecera de zlib (0x78): con otra clave sale cualquier cosa.
        if primero && buf[0] != 0x78 {
            buf.zeroize();
            return Err(ErrorCopia::ClaveMala);
        }
        primero = false;
        if let Err(e) = zlib.write_all(&buf[..n]) {
            buf.zeroize();
            return Err(de_zlib(e, ErrorCopia::ClaveMala));
        }
    }
    buf.zeroize();
    if !iguales(&ghash.etiqueta(&mascara), &etiqueta) {
        // La clave no es (casi seguro) o el archivo se dañó: no hay forma de saber cuál, y no se dice más.
        return Err(ErrorCopia::ClaveMala);
    }
    zlib.finish().map_err(|e| de_zlib(e, ErrorCopia::Danada))
}

/// Cifra una base como lo hace WhatsApp (para las pruebas: así se arma una copia inventada). `extra`: bytes de
/// relleno en la cabecera (campo 4), para que la cabecera pase de 127 bytes como en las copias reales.
pub fn cifrar(base: &[u8], clave: &Clave, iv: [u8; 16], extra: usize) -> Vec<u8> {
    let mut comprimido =
        flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    comprimido.write_all(base).expect("en memoria");
    let mut datos = comprimido.finish().expect("en memoria");

    let mut proto = vec![0x08, 0x01]; // campo 1 (tipo de llave): 1
    proto.extend([0x1a, 18, 0x0a, 16]); // campo 3 → campo 1: el vector inicial
    proto.extend(iv);
    proto.push(0x22); // campo 4: relleno
    poner_varint(&mut proto, extra as u64);
    proto.extend(std::iter::repeat_n(0x2a, extra));
    let mut archivo = Vec::new();
    poner_varint(&mut archivo, proto.len() as u64);
    archivo.extend(proto);

    let llave = clave.llave();
    let (mut ctr, mut ghash, mascara) = gcm(&llave, &iv);
    ctr.apply_keystream(&mut datos);
    ghash.agregar(&datos);
    archivo.extend(datos);
    archivo.extend(ghash.etiqueta(&mascara));
    let md5 = Md5::digest(&archivo);
    archivo.extend(md5);
    archivo
}

fn poner_varint(v: &mut Vec<u8>, mut n: u64) {
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            v.push(b);
            return;
        }
        v.push(b | 0x80);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use aes_gcm::aead::AeadInOut;

    /// Una clave inventada (no es la de nadie).
    const CLAVE: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

    #[test]
    fn la_clave_se_escribe_con_espacios_y_sin_letras_raras() {
        assert!(Clave::de_texto(&CLAVE.to_uppercase()).is_ok());
        let con_espacios: String = CLAVE
            .as_bytes()
            .chunks(4)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(Clave::de_texto(&con_espacios).is_ok());
        assert!(matches!(
            Clave::de_texto(&CLAVE[..60]),
            Err(ErrorCopia::ClaveIncompleta)
        ));
        assert!(matches!(
            Clave::de_texto(&CLAVE.replace('a', "g")),
            Err(ErrorCopia::ClaveIncompleta)
        ));
        assert_eq!(format!("{:?}", Clave::de_texto(CLAVE).unwrap()), "Clave(…)");
    }

    #[test]
    fn la_llave_es_hmac_de_hmac_como_dice_la_documentacion() {
        use hmac::Mac;
        type H = hmac::Hmac<sha2::Sha256>;
        let clave = Clave::de_texto(CLAVE).unwrap();
        let mut a = <H as hmac::KeyInit>::new_from_slice(&[0u8; 32]).unwrap();
        a.update(&clave.0[..]);
        let intermedia = a.finalize().into_bytes();
        let mut b = <H as hmac::KeyInit>::new_from_slice(&intermedia).unwrap();
        b.update(b"backup encryption\x01");
        assert_eq!(&b.finalize().into_bytes()[..], &clave.llave()[..]);
    }

    #[test]
    fn el_gcm_por_partes_da_lo_mismo_que_la_libreria_aes_gcm() {
        type Gcm16 = aes_gcm::AesGcm<Aes256, aes_gcm::aead::consts::U16>;
        let llave = [7u8; 32];
        let iv = [9u8; 16];
        for largo in [0usize, 1, 15, 16, 17, 100_000] {
            let claro: Vec<u8> = (0..largo).map(|i| (i * 31 % 251) as u8).collect();
            let mut esperado = claro.clone();
            let etiqueta = Gcm16::new_from_slice(&llave)
                .unwrap()
                .encrypt_inout_detached(&iv.into(), &[], esperado.as_mut_slice().into())
                .unwrap();
            let (mut ctr, mut gh, mascara) = gcm(&llave, &iv);
            let mut propio = claro.clone();
            // Por partes desparejas, como cuando se lee el archivo.
            for parte in propio.chunks_mut(4099) {
                ctr.apply_keystream(parte);
                gh.agregar(parte);
            }
            assert_eq!(propio, esperado, "largo {largo}");
            assert_eq!(&gh.etiqueta(&mascara)[..], &etiqueta[..], "largo {largo}");
        }
    }

    fn base_de_mentira() -> Vec<u8> {
        let mut b = b"SQLite format 3\0".to_vec();
        b.extend((0..50_000u32).flat_map(|i| i.to_le_bytes()));
        b
    }

    #[test]
    fn clave_buena_abre_y_clave_mala_no() {
        let dir = tempfile::tempdir().unwrap();
        let clave = Clave::de_texto(CLAVE).unwrap();
        let base = base_de_mentira();
        let copia = dir.path().join("msgstore.db.crypt15");
        std::fs::write(&copia, cifrar(&base, &clave, [3u8; 16], 200)).unwrap();
        let salida = dir.path().join("msgstore.db");
        descifrar(&copia, &salida, &clave).unwrap();
        assert_eq!(std::fs::read(&salida).unwrap(), base);

        let otra = Clave::de_bytes([0x55; 32]);
        let e = descifrar(&copia, &salida, &otra).unwrap_err();
        assert_eq!(e.to_string(), CLAVE_MALA);
        assert!(!salida.exists(), "con la clave mala no queda nada");

        // Sin el MD5 al final (copias de varios archivos): la etiqueta es lo último.
        let mut sin_md5 = std::fs::read(&copia).unwrap();
        sin_md5.truncate(sin_md5.len() - 16);
        std::fs::write(&copia, &sin_md5).unwrap();
        descifrar(&copia, &salida, &clave).unwrap();
        assert_eq!(std::fs::read(&salida).unwrap(), base);

        // Un byte cambiado en lo cifrado: no abre (la etiqueta no cuadra).
        let mut danada = sin_md5.clone();
        let medio = danada.len() / 2;
        danada[medio] ^= 1;
        std::fs::write(&copia, &danada).unwrap();
        assert!(descifrar(&copia, &salida, &clave).is_err());
        assert!(!salida.exists());

        // Una copia que no es crypt15 (otra cabecera).
        std::fs::write(
            &copia,
            b"\x05\x08\x01\x10\x02\x00 cualquier cosa de relleno para el largo",
        )
        .unwrap();
        assert!(matches!(
            descifrar(&copia, &salida, &clave),
            Err(ErrorCopia::OtroTipo)
        ));
    }

    /// Un disco que se llena después de `cabe` bytes.
    struct DiscoLleno {
        cabe: usize,
    }
    impl Write for DiscoLleno {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            if self.cabe == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::StorageFull,
                    "no queda espacio",
                ));
            }
            let n = b.len().min(self.cabe);
            self.cabe -= n;
            Ok(n)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn el_disco_lleno_no_se_confunde_con_la_clave_mala() {
        let dir = tempfile::tempdir().unwrap();
        let clave = Clave::de_texto(CLAVE).unwrap();
        let copia = dir.path().join("msgstore.db.crypt15");
        std::fs::write(&copia, cifrar(&base_de_mentira(), &clave, [3u8; 16], 0)).unwrap();
        for cabe in [0, 1000, 150_000] {
            let e = descifrar_hacia(File::open(&copia).unwrap(), &clave, DiscoLleno { cabe })
                .err()
                .expect("con el disco lleno no se abre");
            assert!(matches!(e, ErrorCopia::Escribir(_)), "{cabe}: {e}");
            assert!(e.to_string().contains("espacio en el disco"), "{e}");
            assert_ne!(e.to_string(), CLAVE_MALA);
        }
        // Con espacio, abre.
        let r = descifrar_hacia(File::open(&copia).unwrap(), &clave, Vec::new()).unwrap();
        assert_eq!(r, base_de_mentira());
    }
}
