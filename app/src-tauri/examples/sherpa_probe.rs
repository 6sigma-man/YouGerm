// dev-only probe; Windows-only (uses SetDllDirectoryW + std::os::windows) → 非 Windows 编空,不拖 mac CI 编译。
#![cfg(windows)]
#![allow(clippy::field_reassign_with_default)]
// Supertonic resident-engine "language feasibility" probe (dev only, NOT in shipped app).
//
// Goal: use libloading to load the local voice_data/supertonic/bin/sherpa-onnx-c-api.dll
// (measured v1.13.8), faithfully reproduce the v1.13.8 c-api.h structs byte-for-byte, build a
// Supertonic OfflineTts engine, and synthesize a German word and an English word into wav files
// for human listening. The C API has NO supertonic `lang` field (only kokoro has one). So how is
// de/en disambiguated? Is the model multilingual by default, or must we pass {"lang":".."} via
// GenerationConfig.extra? This probe answers that.
//
// Run (in app/src-tauri): cargo run --example sherpa_probe
// Output: voice_data/_sherpa_probe/{de_plain,en_plain,de_extra,en_extra}.wav + durations.

use std::ffi::{c_char, c_void, CString};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Instant;

use libloading::{Library, Symbol};

// ===== v1.13.8 C API structs (field order MUST match c-api.h exactly, or supertonic offset shifts) =====

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VitsModelConfig {
    model: *const c_char,
    lexicon: *const c_char,
    tokens: *const c_char,
    data_dir: *const c_char,
    noise_scale: f32,
    noise_scale_w: f32,
    length_scale: f32,
    dict_dir: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MatchaModelConfig {
    acoustic_model: *const c_char,
    vocoder: *const c_char,
    lexicon: *const c_char,
    tokens: *const c_char,
    data_dir: *const c_char,
    noise_scale: f32,
    length_scale: f32,
    dict_dir: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct KokoroModelConfig {
    model: *const c_char,
    voices: *const c_char,
    tokens: *const c_char,
    data_dir: *const c_char,
    length_scale: f32,
    dict_dir: *const c_char,
    lexicon: *const c_char,
    lang: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct KittenModelConfig {
    model: *const c_char,
    voices: *const c_char,
    tokens: *const c_char,
    data_dir: *const c_char,
    length_scale: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ZipvoiceModelConfig {
    tokens: *const c_char,
    encoder: *const c_char,
    decoder: *const c_char,
    vocoder: *const c_char,
    data_dir: *const c_char,
    lexicon: *const c_char,
    feat_scale: f32,
    t_shift: f32,
    target_rms: f32,
    guidance_scale: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PocketModelConfig {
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
#[derive(Clone, Copy, Default)]
struct SupertonicModelConfig {
    duration_predictor: *const c_char,
    text_encoder: *const c_char,
    vector_estimator: *const c_char,
    vocoder: *const c_char,
    tts_json: *const c_char,
    unicode_indexer: *const c_char,
    voice_style: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct TtsModelConfig {
    vits: VitsModelConfig,
    num_threads: i32,
    debug: i32,
    provider: *const c_char,
    matcha: MatchaModelConfig,
    kokoro: KokoroModelConfig,
    kitten: KittenModelConfig,
    zipvoice: ZipvoiceModelConfig,
    pocket: PocketModelConfig,
    supertonic: SupertonicModelConfig,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct OfflineTtsConfig {
    model: TtsModelConfig,
    rule_fsts: *const c_char,
    max_num_sentences: i32,
    rule_fars: *const c_char,
    silence_scale: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GeneratedAudio {
    samples: *const f32,
    n: i32,
    sample_rate: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GenerationConfig {
    silence_scale: f32,
    speed: f32,
    sid: i32,
    reference_audio: *const f32,
    reference_audio_len: i32,
    reference_sample_rate: i32,
    reference_text: *const c_char,
    num_steps: i32,
    extra: *const c_char,
}

type ProgressCb = Option<unsafe extern "C" fn(*const f32, i32, f32, *mut c_void) -> i32>;

// ===== Locate the project's Supertonic components =====

fn project_root() -> Option<PathBuf> {
    let mut cur = std::env::current_dir().ok()?;
    loop {
        if cur.join("AGENT_TASK.md").is_file() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

fn abs(p: &Path) -> CString {
    CString::new(p.to_string_lossy().as_bytes()).expect("path contains interior NUL")
}

// Add a wide-char dir to the DLL search path via SetDllDirectoryW so c-api.dll resolves
// its sibling onnxruntime.dll.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetDllDirectoryW(path: *const u16) -> i32;
}

fn add_dll_dir(dir: &Path) {
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let ok = unsafe { SetDllDirectoryW(wide.as_ptr()) };
    println!("[probe] SetDllDirectoryW({}) -> {}", dir.display(), ok);
}

// f32 mono -> 16-bit PCM wav on disk.
fn write_wav(path: &Path, samples: &[f32], sample_rate: i32) -> std::io::Result<()> {
    let data_len = (samples.len() * 2) as u32;
    let mut out: Vec<u8> = Vec::with_capacity(44 + samples.len() * 2);
    fn hdr(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(s.as_bytes());
    }
    hdr(&mut out, "RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    hdr(&mut out, "WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&(sample_rate as u32).to_le_bytes());
    out.extend_from_slice(&((sample_rate as u32) * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits
    hdr(&mut out, "data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, out)
}

fn report(
    a: *const GeneratedAudio,
    tag: &str,
    out_dir: &Path,
    free: &Symbol<unsafe extern "C" fn(*const GeneratedAudio)>,
) {
    if a.is_null() {
        println!("[probe] {tag}: generate returned NULL (failed)");
        return;
    }
    let audio = unsafe { &*a };
    let n = audio.n.max(0) as usize;
    let samples = unsafe { std::slice::from_raw_parts(audio.samples, n) };
    let dur = if audio.sample_rate > 0 {
        n as f32 / audio.sample_rate as f32
    } else {
        0.0
    };
    println!(
        "[probe] {tag}: samples={n}  sample_rate={}  dur={:.2}s",
        audio.sample_rate, dur
    );
    if n > 0 {
        let p = out_dir.join(format!("{tag}.wav"));
        match write_wav(&p, samples, audio.sample_rate) {
            Ok(()) => println!("        -> {}", p.display()),
            Err(e) => println!("        write wav failed: {e}"),
        }
    }
    unsafe { free(a) };
}

fn main() {
    let root = match project_root() {
        Some(r) => r,
        None => {
            eprintln!("[probe] project root (AGENT_TASK.md) not found; cwd={:?}", std::env::current_dir());
            std::process::exit(2);
        }
    };
    let st = root.join("voice_data").join("supertonic");
    let bin = st.join("bin");
    let data = st.join("data");
    let dll = bin.join("sherpa-onnx-c-api.dll");

    println!("[probe] project_root = {}", root.display());
    println!("[probe] dll          = {} (exists={})", dll.display(), dll.is_file());
    println!("[probe] model dir    = {} (exists={})", data.display(), data.is_dir());

    if !dll.is_file() {
        eprintln!("[probe] C-API DLL missing, abort.");
        std::process::exit(3);
    }
    add_dll_dir(&bin);

    // Verify all 7 model files present (missing any -> CreateOfflineTts fails).
    let files = [
        "duration_predictor.int8.onnx",
        "text_encoder.int8.onnx",
        "vector_estimator.int8.onnx",
        "vocoder.int8.onnx",
        "tts.json",
        "unicode_indexer.bin",
        "voice.bin",
    ];
    for f in files {
        let p = data.join(f);
        if !p.is_file() {
            eprintln!("[probe] missing model file: {}", p.display());
            std::process::exit(4);
        }
    }

    // Keep every CString alive until create/generate finish.
    let cs = |name: &str| abs(&data.join(name));
    let c_dur = cs("duration_predictor.int8.onnx");
    let c_txt = cs("text_encoder.int8.onnx");
    let c_vec = cs("vector_estimator.int8.onnx");
    let c_voc = cs("vocoder.int8.onnx");
    let c_json = cs("tts.json");
    let c_idx = cs("unicode_indexer.bin");
    let c_voice = cs("voice.bin");
    let c_provider = CString::new("cpu").unwrap();

    let mut cfg = OfflineTtsConfig::default(); // all zero (equivalent to memset)
    cfg.model.supertonic = SupertonicModelConfig {
        duration_predictor: c_dur.as_ptr(),
        text_encoder: c_txt.as_ptr(),
        vector_estimator: c_vec.as_ptr(),
        vocoder: c_voc.as_ptr(),
        tts_json: c_json.as_ptr(),
        unicode_indexer: c_idx.as_ptr(),
        voice_style: c_voice.as_ptr(),
    };
    cfg.model.num_threads = 2;
    cfg.model.debug = 0;
    cfg.model.provider = c_provider.as_ptr();
    cfg.max_num_sentences = 1;

    let out_dir = root.join("voice_data").join("_sherpa_probe");
    let _ = std::fs::create_dir_all(&out_dir);

    unsafe {
        let lib = match Library::new(&dll) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[probe] failed to load DLL: {e}");
                std::process::exit(5);
            }
        };

        let create: Symbol<unsafe extern "C" fn(*const OfflineTtsConfig) -> *const c_void> =
            match lib.get(b"SherpaOnnxCreateOfflineTts") {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("[probe] symbol SherpaOnnxCreateOfflineTts not found: {e}");
                    std::process::exit(6);
                }
            };
        let tts = create(&cfg);
        if tts.is_null() {
            eprintln!("[probe] CreateOfflineTts returned NULL (Supertonic engine init failed).");
            std::process::exit(7);
        }
        println!("[probe] Supertonic engine created (model loaded once).");

        let sample_rate_fn: Symbol<unsafe extern "C" fn(*const c_void) -> i32> =
            lib.get(b"SherpaOnnxOfflineTtsSampleRate").unwrap();
        let num_speakers: Symbol<unsafe extern "C" fn(*const c_void) -> i32> =
            lib.get(b"SherpaOnnxOfflineTtsNumSpeakers").unwrap();
        println!(
            "[probe] sample_rate={}  num_speakers={}",
            sample_rate_fn(tts),
            num_speakers(tts)
        );

        let gen_simple: Symbol<
            unsafe extern "C" fn(*const c_void, *const c_char, i32, f32) -> *const GeneratedAudio,
        > = lib.get(b"SherpaOnnxOfflineTtsGenerate").unwrap();
        let gen_cfg: Symbol<
            unsafe extern "C" fn(
                *const c_void,
                *const c_char,
                *const GenerationConfig,
                ProgressCb,
                *mut c_void,
            ) -> *const GeneratedAudio,
        > = lib.get(b"SherpaOnnxOfflineTtsGenerateWithConfig").unwrap();
        let free: Symbol<unsafe extern "C" fn(*const GeneratedAudio)> =
            lib.get(b"SherpaOnnxDestroyOfflineTtsGeneratedAudio").unwrap();
        let destroy: Symbol<unsafe extern "C" fn(*const c_void)> =
            lib.get(b"SherpaOnnxDestroyOfflineTts").unwrap();

        let de_word = CString::new("guten Tag").unwrap();
        let en_word = CString::new("good morning").unwrap();
        let extra_de = CString::new("{\"lang\":\"de\"}").unwrap();
        let extra_en = CString::new("{\"lang\":\"en\"}").unwrap();

        // A) plain Generate (no lang): does the model default correctly distinguish de/en?
        let a_de = gen_simple(tts, de_word.as_ptr(), 0, 1.0);
        report(a_de, "de_plain", &out_dir, &free);
        let a_en = gen_simple(tts, en_word.as_ptr(), 0, 1.0);
        report(a_en, "en_plain", &out_dir, &free);

        // B) GenerateWithConfig + extra {"lang":..}: can extra explicitly set supertonic language?
        let mut gc = GenerationConfig::default();
        gc.sid = 0;
        gc.speed = 1.0;
        gc.extra = extra_de.as_ptr();
        let b_de = gen_cfg(tts, de_word.as_ptr(), &gc, None, std::ptr::null_mut());
        report(b_de, "de_extra", &out_dir, &free);

        let mut gc2 = GenerationConfig::default();
        gc2.sid = 0;
        gc2.speed = 1.0;
        gc2.extra = extra_en.as_ptr();
        let b_en = gen_cfg(tts, en_word.as_ptr(), &gc2, None, std::ptr::null_mut());
        report(b_en, "en_extra", &out_dir, &free);

        // C) word-by-word segmentation -> concat PCM + per-segment timing: proves short
        // segments are NOT truncated, and measures resident-engine per-word latency (warm).
        for (label, text) in [("de_seg", "guten Tag"), ("en_seg", "good morning")] {
            let mut all: Vec<f32> = Vec::new();
            let mut parts: Vec<String> = Vec::new();
            for w in text.split_whitespace() {
                let cw = CString::new(w).unwrap();
                let t0 = Instant::now();
                let a = gen_simple(tts, cw.as_ptr(), 0, 1.0);
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                if !a.is_null() {
                    let au = &*a;
                    let n = au.n.max(0) as usize;
                    let s = std::slice::from_raw_parts(au.samples, n);
                    all.extend_from_slice(s);
                    parts.push(format!("{w} {:.0}ms/{n}smp", ms));
                    free(a);
                } else {
                    parts.push(format!("{w} NULL"));
                }
            }
            let rate = sample_rate_fn(tts);
            let p = out_dir.join(format!("{label}.wav"));
            let _ = write_wav(&p, &all, rate);
            println!(
                "[probe] {label}: {}  total={}smp  -> {}",
                parts.join(" | "),
                all.len(),
                p.display()
            );
        }

        destroy(tts);
        println!("[probe] engine destroyed. Listen to voice_data/_sherpa_probe/*.wav to judge language.");
    }
}
