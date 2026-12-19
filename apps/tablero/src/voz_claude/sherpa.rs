//! 0.4.4 voz: la voz de verdad, con la C API de sherpa-onnx 2.0.4 (`sherpa-onnx-c-api.dll`, que usa `onnxruntime.dll`).
//!
//! Las DLL se cargan **al usarlas** (nunca al arrancar BuildDesk) desde `datos\voz-claude\motor`, y solo si su sha256
//! es el de [`HUELLAS`]: una DLL cambiada en esa carpeta no se carga. Quedan cargadas mientras BuildDesk esté abierto
//! (descargar onnxruntime a mitad de camino no es seguro). Las declaraciones son las de `c-api.h` de esa versión
//! (solo lo de texto a voz) y deben seguir igual a ese archivo si cambia la versión.

use std::ffi::{CString, c_char, c_float, c_void};
use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};

pub const API: &str = "sherpa-onnx-c-api.dll";
pub const ONNXRUNTIME: &str = "onnxruntime.dll";

/// El sha256 de cada DLL de [`super::MOTOR`]: solo estas se cargan.
const HUELLAS: [(&str, &str); 2] = [
    (
        ONNXRUNTIME,
        "7f66f939a881baf4f46a2216496798edf4a1429878b646d12674aa62f27d8a25",
    ),
    (
        API,
        "31e8f5556639c8688dee865499f7684f40751bf4b7ffbc506bfdd5d1181991e4",
    ),
];

// ---- c-api.h (sherpa-onnx 2.0.4): las estructuras de texto a voz, en el mismo orden.

#[repr(C)]
struct Vits {
    model: *const c_char,
    lexicon: *const c_char,
    tokens: *const c_char,
    data_dir: *const c_char,
    noise_scale: c_float,
    noise_scale_w: c_float,
    length_scale: c_float,
    dict_dir: *const c_char,
}

#[repr(C)]
struct Matcha {
    acoustic_model: *const c_char,
    vocoder: *const c_char,
    lexicon: *const c_char,
    tokens: *const c_char,
    data_dir: *const c_char,
    noise_scale: c_float,
    length_scale: c_float,
    dict_dir: *const c_char,
}

#[repr(C)]
struct Kokoro {
    model: *const c_char,
    voices: *const c_char,
    tokens: *const c_char,
    data_dir: *const c_char,
    length_scale: c_float,
    dict_dir: *const c_char,
    lexicon: *const c_char,
    lang: *const c_char,
}

#[repr(C)]
struct Kitten {
    model: *const c_char,
    voices: *const c_char,
    tokens: *const c_char,
    data_dir: *const c_char,
    length_scale: c_float,
    lexicon: *const c_char,
}

#[repr(C)]
struct Zipvoice {
    tokens: *const c_char,
    encoder: *const c_char,
    decoder: *const c_char,
    vocoder: *const c_char,
    data_dir: *const c_char,
    lexicon: *const c_char,
    feat_scale: c_float,
    t_shift: c_float,
    target_rms: c_float,
    guidance_scale: c_float,
}

#[repr(C)]
struct Pocket {
    lm_flow: *const c_char,
    lm_main: *const c_char,
    encoder: *const c_char,
    decoder: *const c_char,
    text_conditioner: *const c_char,
    vocab_json: *const c_char,
    token_scores_json: *const c_char,
    voice_embedding_cache_capacity: i32,
}

#[repr(C)]
struct Supertonic {
    duration_predictor: *const c_char,
    text_encoder: *const c_char,
    vector_estimator: *const c_char,
    vocoder: *const c_char,
    tts_json: *const c_char,
    unicode_indexer: *const c_char,
    voice_style: *const c_char,
}

#[repr(C)]
struct ModelConfig {
    vits: Vits,
    num_threads: i32,
    debug: i32,
    provider: *const c_char,
    matcha: Matcha,
    kokoro: Kokoro,
    kitten: Kitten,
    zipvoice: Zipvoice,
    pocket: Pocket,
    supertonic: Supertonic,
}

#[repr(C)]
struct TtsConfig {
    model: ModelConfig,
    rule_fsts: *const c_char,
    max_num_sentences: i32,
    rule_fars: *const c_char,
    silence_scale: c_float,
}

#[repr(C)]
struct GenerationConfig {
    silence_scale: c_float,
    speed: c_float,
    sid: i32,
    reference_audio: *const c_float,
    reference_audio_len: i32,
    reference_sample_rate: i32,
    reference_text: *const c_char,
    num_steps: i32,
    extra: *const c_char,
    phoneme_codepoints: *const i32,
    phoneme_codepoints_lens: *const i32,
    phoneme_codepoints_num_sentences: i32,
    tokens: *const *const c_char,
    tokens_lens: *const i32,
    tokens_num_sentences: i32,
}

#[repr(C)]
struct GeneratedAudio {
    samples: *const c_float,
    n: i32,
    sample_rate: i32,
}

type Crear = unsafe extern "C" fn(*const TtsConfig) -> *const c_void;
type Destruir = unsafe extern "C" fn(*const c_void);
type Generar = unsafe extern "C" fn(
    *const c_void,
    *const c_char,
    *const GenerationConfig,
    *const c_void,
    *mut c_void,
) -> *const GeneratedAudio;
type DestruirAudio = unsafe extern "C" fn(*const GeneratedAudio);

/// Las dos DLL cargadas y las cuatro funciones que se usan.
struct Biblioteca {
    crear: Crear,
    destruir: Destruir,
    generar: Generar,
    destruir_audio: DestruirAudio,
    // Se guardan para que no se descarguen: las funciones de arriba viven en ellas.
    _api: libloading::Library,
    _ort: libloading::Library,
}

// Las funciones son de C y no guardan nada del hilo que las cargó; el uso va de a uno (GENERANDO).
unsafe impl Send for Biblioteca {}
unsafe impl Sync for Biblioteca {}

static CARGADA: Mutex<Option<Arc<Biblioteca>>> = Mutex::new(None);
/// Una nota a la vez (el modelo usa varios núcleos y bastante memoria).
static GENERANDO: Mutex<()> = Mutex::new(());

/// ¿Ya se cargaron las DLL en este programa? (entonces no se pueden borrar hasta cerrarlo).
pub fn cargada() -> bool {
    CARGADA.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

fn sha256_de(ruta: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let datos = std::fs::read(ruta)?;
    Ok(hex::encode(Sha256::digest(&datos)))
}

fn biblioteca(motor: &Path) -> Result<Arc<Biblioteca>> {
    let mut c = CARGADA.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(b) = c.as_ref() {
        return Ok(b.clone());
    }
    for (nombre, huella) in HUELLAS {
        let ruta = motor.join(nombre);
        let h = sha256_de(&ruta).with_context(|| {
            format!("falta {nombre} de la voz: vuelva a bajarla (Sistema › Claude)")
        })?;
        if h != huella {
            bail!(
                "{nombre} de la voz no es el esperado: quite la voz y bájela otra vez (Sistema › Claude)"
            );
        }
    }
    let b = Arc::new(cargar(motor)?);
    *c = Some(b.clone());
    Ok(b)
}

#[cfg(windows)]
fn cargar(motor: &Path) -> Result<Biblioteca> {
    use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};
    // onnxruntime primero y por su ruta completa: así sherpa-onnx-c-api.dll la encuentra ya cargada y nunca busca otra
    // en las carpetas de Windows.
    // SAFETY: son las DLL de la versión fija, revisadas por su sha256 justo antes; al cargarlas solo corre su
    // inicialización.
    let ort: libloading::Library =
        unsafe { Library::load_with_flags(motor.join(ONNXRUNTIME), LOAD_WITH_ALTERED_SEARCH_PATH) }
            .context("no se pudo cargar el motor de la voz (onnxruntime)")?
            .into();
    // SAFETY: igual que arriba.
    let api: libloading::Library =
        unsafe { Library::load_with_flags(motor.join(API), LOAD_WITH_ALTERED_SEARCH_PATH) }
            .context("no se pudo cargar el motor de la voz (sherpa-onnx)")?
            .into();
    // SAFETY: los tipos son los de c-api.h de sherpa-onnx 2.0.4; los punteros quedan válidos mientras `api` esté
    // cargada, y se guarda en la misma estructura.
    unsafe {
        let crear = *api.get::<Crear>(b"SherpaOnnxCreateOfflineTts\0")?;
        let destruir = *api.get::<Destruir>(b"SherpaOnnxDestroyOfflineTts\0")?;
        let generar = *api.get::<Generar>(b"SherpaOnnxOfflineTtsGenerateWithConfig\0")?;
        let destruir_audio =
            *api.get::<DestruirAudio>(b"SherpaOnnxDestroyOfflineTtsGeneratedAudio\0")?;
        Ok(Biblioteca {
            crear,
            destruir,
            generar,
            destruir_audio,
            _api: api,
            _ort: ort,
        })
    }
}

#[cfg(not(windows))]
fn cargar(_: &Path) -> Result<Biblioteca> {
    bail!("la voz de Claude solo está en Windows")
}

fn c(texto: &str) -> Result<CString> {
    CString::new(texto).context("texto con un carácter nulo")
}

fn ruta_c(ruta: &Path) -> Result<CString> {
    c(ruta
        .to_str()
        .context("la carpeta de la voz tiene caracteres que el motor no lee")?)
}

/// Dice `texto` (ya limpio) y devuelve las muestras (de -1 a 1) y su frecuencia (44.100 Hz en Supertonic 3).
pub fn decir(
    motor: &Path,
    modelo: &Path,
    texto: &str,
    voz: u8,
    velocidad: f32,
) -> Result<(Vec<f32>, u32)> {
    let _turno = GENERANDO.lock().unwrap_or_else(|e| e.into_inner());
    let b = biblioteca(motor)?;
    let archivo = |n: &str| ruta_c(&modelo.join(n));
    let (dp, te, ve, vo, tj, ui, vs) = (
        archivo("duration_predictor.int8.onnx")?,
        archivo("text_encoder.int8.onnx")?,
        archivo("vector_estimator.int8.onnx")?,
        archivo("vocoder.int8.onnx")?,
        archivo("tts.json")?,
        archivo("unicode_indexer.bin")?,
        archivo("voice.bin")?,
    );
    let cpu = c("cpu")?;
    let hilos = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4)) as i32;
    // SAFETY: todas las estructuras son punteros, enteros y decimales: en cero valen «sin poner», como el memset de los
    // ejemplos de sherpa-onnx.
    let mut config: TtsConfig = unsafe { std::mem::zeroed() };
    config.model.num_threads = hilos;
    config.model.provider = cpu.as_ptr();
    config.model.supertonic = Supertonic {
        duration_predictor: dp.as_ptr(),
        text_encoder: te.as_ptr(),
        vector_estimator: ve.as_ptr(),
        vocoder: vo.as_ptr(),
        tts_json: tj.as_ptr(),
        unicode_indexer: ui.as_ptr(),
        voice_style: vs.as_ptr(),
    };
    config.max_num_sentences = 1;
    // SAFETY: `config` y sus textos viven hasta el final de la función; un NULL es error del modelo.
    let tts = unsafe { (b.crear)(&config) };
    if tts.is_null() {
        bail!("el modelo de la voz no abrió: quite la voz y bájela otra vez (Sistema › Claude)");
    }
    let texto_c = c(texto)?;
    let extra = c(r#"{"lang":"es"}"#)?;
    // SAFETY: igual que `config`.
    let mut g: GenerationConfig = unsafe { std::mem::zeroed() };
    g.silence_scale = 0.2;
    g.speed = velocidad;
    g.sid = i32::from(voz);
    g.num_steps = 8;
    g.extra = extra.as_ptr();
    // SAFETY: `tts` es de `crear` y se destruye una sola vez abajo; `audio`, si no es NULL, trae `n` muestras.
    let r = unsafe {
        let audio = (b.generar)(
            tts,
            texto_c.as_ptr(),
            &g,
            std::ptr::null(),
            std::ptr::null_mut(),
        );
        let r = if audio.is_null() {
            None
        } else {
            let a = &*audio;
            let muestras = if a.samples.is_null() || a.n <= 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(a.samples, a.n as usize).to_vec()
            };
            let tasa = a.sample_rate;
            (b.destruir_audio)(audio);
            Some((muestras, tasa))
        };
        (b.destruir)(tts);
        r
    };
    match r {
        Some((m, tasa)) if !m.is_empty() && tasa > 0 => Ok((m, tasa as u32)),
        _ => bail!("la voz no pudo decir ese texto"),
    }
}
