//! 0.4.4 voz: de las muestras de la voz a una nota de voz de WhatsApp: Ogg Opus, mono, 48 kHz (como las que graba el
//! celular), con su duración en segundos y su forma de onda (64 valores de 0 a 100, lo que WhatsApp dibuja en la nota).
//! El codificador es libopus, dentro del programa (crate `opus`, estático).

use anyhow::{Context, Result, bail};
use ogg::PacketWriteEndInfo;

/// Lo más largo de una nota (pedido: «un tope razonable»).
pub const TOPE_SEGUNDOS: u32 = 120;
const TASA: u32 = 48_000;
/// 20 ms por paquete, lo de siempre en voz.
const MARCO: usize = 960;
/// Lo que pesa por segundo: voz clara sin pesar mucho (WhatsApp usa algo parecido).
const BITS: i32 = 24_000;
/// Cuántas barras tiene la forma de onda de WhatsApp.
pub const BARRAS: usize = 64;

/// Una nota de voz lista para mandar.
#[derive(Debug, Clone, PartialEq)]
pub struct Nota {
    /// El archivo .ogg (Ogg Opus).
    pub ogg: Vec<u8>,
    pub segundos: u32,
    /// [`BARRAS`] valores de 0 a 100.
    pub forma: Vec<u8>,
}

/// La nota de `muestras` (de -1 a 1) a `tasa` Hz. Error si dura más de [`TOPE_SEGUNDOS`] o está vacía.
pub fn de_muestras(muestras: &[f32], tasa: u32) -> Result<Nota> {
    if muestras.is_empty() || tasa == 0 {
        bail!("la voz no dijo nada");
    }
    let duracion = muestras.len() as f64 / f64::from(tasa);
    if duracion > f64::from(TOPE_SEGUNDOS) {
        bail!(
            "La nota duraría {} s y el tope es de {} minutos: acorte el texto.",
            duracion.round(),
            TOPE_SEGUNDOS / 60
        );
    }
    let pcm = a_48k(muestras, tasa);
    let segundos = (pcm.len() as f64 / f64::from(TASA)).ceil().max(1.0) as u32;
    Ok(Nota {
        ogg: ogg_opus(&pcm)?,
        segundos,
        forma: forma_de(&pcm),
    })
}

/// Pasa a 48 kHz con un filtro sinc con ventana (32 puntos): lo que se pierde está por encima de lo que se oye en una
/// nota de voz.
fn a_48k(x: &[f32], tasa: u32) -> Vec<f32> {
    if tasa == TASA {
        return x.to_vec();
    }
    const MEDIO: isize = 16;
    let paso = f64::from(tasa) / f64::from(TASA);
    let corte = 0.475 * (f64::from(TASA) / f64::from(tasa)).min(1.0);
    let n = (x.len() as f64 / paso).floor() as usize;
    let largo = x.len() as isize;
    (0..n)
        .map(|i| {
            let t = i as f64 * paso;
            let centro = t.floor() as isize;
            let mut s = 0.0f64;
            for k in (centro - MEDIO + 1)..=(centro + MEDIO) {
                if k < 0 || k >= largo {
                    continue;
                }
                let d = t - k as f64;
                let ventana = 0.5 * (1.0 + (std::f64::consts::PI * d / MEDIO as f64).cos());
                let arg = 2.0 * corte * d;
                let sinc = if arg.abs() < 1e-9 {
                    1.0
                } else {
                    (std::f64::consts::PI * arg).sin() / (std::f64::consts::PI * arg)
                };
                s += f64::from(x[k as usize]) * 2.0 * corte * sinc * ventana;
            }
            s.clamp(-1.0, 1.0) as f32
        })
        .collect()
}

/// La forma de onda: el pico de cada tramo, de 0 a 100 frente al pico más alto.
fn forma_de(pcm: &[f32]) -> Vec<u8> {
    let tramo = pcm.len().div_ceil(BARRAS).max(1);
    let mut picos: Vec<f32> = pcm
        .chunks(tramo)
        .map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs())))
        .collect();
    picos.resize(BARRAS, 0.0);
    let mayor = picos.iter().cloned().fold(0.0f32, f32::max);
    picos
        .iter()
        .map(|p| {
            if mayor > 0.0 {
                (p / mayor * 100.0).round() as u8
            } else {
                0
            }
        })
        .collect()
}

/// Ogg Opus (RFC 7845): la cabecera «OpusHead», las etiquetas «OpusTags» y un paquete de 20 ms por página llena.
fn ogg_opus(pcm: &[f32]) -> Result<Vec<u8>> {
    let mut cod = opus::Encoder::new(TASA, opus::Channels::Mono, opus::Application::Voip)
        .context("no se pudo preparar el codificador de la nota")?;
    cod.set_bitrate(opus::Bitrate::Bits(BITS))?;
    let previo = cod.get_lookahead().unwrap_or(312).max(0) as u16;
    let serie = (uuid::Uuid::new_v4().as_u128() & 0xffff_ffff) as u32;
    let mut salida = Vec::new();
    {
        let mut w = ogg::PacketWriter::new(&mut salida);
        let mut cabeza = Vec::with_capacity(19);
        cabeza.extend_from_slice(b"OpusHead");
        cabeza.push(1); // versión
        cabeza.push(1); // un canal
        cabeza.extend_from_slice(&previo.to_le_bytes());
        cabeza.extend_from_slice(&TASA.to_le_bytes());
        cabeza.extend_from_slice(&0i16.to_le_bytes()); // sin cambiar el volumen
        cabeza.push(0); // mono/estéreo simple
        w.write_packet(cabeza, serie, PacketWriteEndInfo::EndPage, 0)?;
        let quien = b"BuildDesk";
        let mut etiquetas = Vec::new();
        etiquetas.extend_from_slice(b"OpusTags");
        etiquetas.extend_from_slice(&(quien.len() as u32).to_le_bytes());
        etiquetas.extend_from_slice(quien);
        etiquetas.extend_from_slice(&0u32.to_le_bytes());
        w.write_packet(etiquetas, serie, PacketWriteEndInfo::EndPage, 0)?;
        let marcos = pcm.len().div_ceil(MARCO).max(1);
        let mut marco = vec![0f32; MARCO];
        for i in 0..marcos {
            let desde = i * MARCO;
            let hasta = (desde + MARCO).min(pcm.len());
            marco.fill(0.0);
            if desde < hasta {
                marco[..hasta - desde].copy_from_slice(&pcm[desde..hasta]);
            }
            let paquete = cod
                .encode_vec_float(&marco, 4000)
                .context("no se pudo codificar la nota")?;
            let ultimo = i + 1 == marcos;
            // La posición del final de cada paquete, a 48 kHz y contando lo de antes; el último marca el largo
            // exacto (lo que se rellenó con silencio no se oye).
            let posicion = u64::from(previo)
                + if ultimo {
                    pcm.len() as u64
                } else {
                    ((i + 1) * MARCO) as u64
                };
            let fin = if ultimo {
                PacketWriteEndInfo::EndStream
            } else {
                PacketWriteEndInfo::NormalPacket
            };
            w.write_packet(paquete, serie, fin, posicion)?;
        }
    }
    Ok(salida)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn tono(segundos: f32, tasa: u32) -> Vec<f32> {
        (0..(segundos * tasa as f32) as usize)
            .map(|i| 0.5 * (i as f32 * 440.0 * std::f32::consts::TAU / tasa as f32).sin())
            .collect()
    }

    /// Lo que sale se lee como un Ogg Opus de verdad (con el mismo lector de los audios de WhatsApp) y dura lo mismo.
    #[test]
    fn la_nota_es_un_ogg_opus_que_dura_lo_que_dijo_la_voz() {
        let n = de_muestras(&tono(2.0, 44_100), 44_100).unwrap();
        assert!(n.ogg.starts_with(b"OggS"));
        assert!(crate::whisper::es_opus(&n.ogg));
        assert_eq!(n.segundos, 2);
        assert_eq!(n.forma.len(), BARRAS);
        assert!(n.forma.iter().all(|v| *v <= 100));
        assert!(n.forma.contains(&100));
        // 24 kbit/s: unos 6 KB por 2 segundos (con margen).
        assert!(
            n.ogg.len() > 2_000 && n.ogg.len() < 12_000,
            "{}",
            n.ogg.len()
        );
        let leido = crate::whisper::opus_a_muestras(&n.ogg).unwrap();
        let segundos = leido.len() as f32 / 16_000.0;
        assert!((segundos - 2.0).abs() < 0.1, "{segundos}");
        let energia = leido.iter().map(|v| v * v).sum::<f32>() / leido.len() as f32;
        assert!(energia > 0.01, "se oye: {energia}");
    }

    #[test]
    fn pasa_a_48k_sin_cambiar_el_largo_ni_el_tono() {
        let x = tono(1.0, 44_100);
        let y = a_48k(&x, 44_100);
        assert_eq!(y.len(), 48_000);
        // El tono sigue en 440 Hz: cruces por cero (de subida) en un segundo.
        let cruces = y.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((438..=442).contains(&cruces), "{cruces}");
        assert_eq!(a_48k(&y, 48_000), y);
    }

    #[test]
    fn el_tope_y_lo_vacio() {
        let e = de_muestras(&[], 44_100).unwrap_err();
        assert!(e.to_string().contains("nada"), "{e}");
        let largo = vec![0.0f32; (TOPE_SEGUNDOS as usize + 1) * 8_000];
        let e = de_muestras(&largo, 8_000).unwrap_err();
        assert!(e.to_string().contains("tope"), "{e}");
        // Silencio: se puede, con la forma en cero.
        let n = de_muestras(&vec![0.0f32; 4_800], 48_000).unwrap();
        assert_eq!((n.segundos, n.forma.iter().all(|v| *v == 0)), (1, true));
    }
}
