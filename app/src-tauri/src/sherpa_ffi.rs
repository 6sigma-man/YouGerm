// 常驻 sherpa-onnx TTS 引擎（运行期 FFI）：动态加载 voice_data 内的 sherpa-onnx C-API 库,
// 按实测 v1.13.8 权威 c-api.h 逐字段复刻结构体,创建一次 OfflineTts 句柄并进程内常驻复用,
// 彻底消除「每个词冷启动子进程重载 ONNX 模型」这一渲染主耗时。
//
// 设计红线:
// - 仅“增强不破坏”:本模块只在命中缓存后的一段合成上提供“优先出字节”路径;
//   任何失败(缺库/符号缺失/句柄创建失败/生成空)一律返回 None,由调用方原样回落子进程渲染。
// - Supertonic/Kokoro/VITS 三引擎均已接入(共用同一 C-API 库与 bin 目录);各引擎字段严格对齐子进程命令行。
// - 引擎句柄按“组件签名”缓存于进程内,首次创建后复用;并发以全局 Mutex 串行化生成(sherpa
//   单句柄非线程安全),批量/交互均为低频串行,不损失吞吐。
// - 跨平台:Windows 走 SetDllDirectoryW 让 c-api.dll 找到同目录 onnxruntime.dll;非 Windows
//   仅编译通过、运行期因无对应库自然降级(mac 尚未落地 Supertonic)。

use std::collections::{HashMap, HashSet};
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use libloading::{Library, Symbol};

use crate::supertonic::{KokoroTools, SupertonicTools, VitsTools};

// ===== v1.13.8 C API 结构体（字段顺序/类型须与 c-api.h 完全一致,否则 supertonic 偏移错位） =====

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

/// 生成期参数(v1.13.8 `SherpaOnnxGenerationConfig`,字段顺序/类型须与 c-api.h 完全一致,否则错位静默损坏)。
/// Supertonic 的 lang/seed 走 `extra`(模型专用 JSON),故经此结构在"每次生成"时下发——
/// 修复此前废弃的 plain generate 不传 lang(→ C++ 侧 `GetExtraString("lang","en")` 缺省英语)导致德语漂移。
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

/// Supertonic 常驻合成的固定随机种子:C++ 侧 seed 缺省 -1(每次随机)会致同词输出轻微漂移;
/// 钉死为固定值使同词恒定可复现,亦让常驻/子进程出音比对不受随机干扰。
const SUPERTONIC_SEED: i32 = 42;

/// OfflineTtsConfig.silence_scale 显式取 sherpa 文档默认 0.2(结构体 `Default` 会给 0.0)。
/// 0.0 会让常驻引擎与「CLI 未传 --silence-scale(取自身默认)」的子进程产出不同的句间停顿,双路口径不一;
/// 统一钉为 0.2 使冷/常驻一致。单字词无内部断句,不受影响(仅多句片段间生效)。
const SHERPA_DEFAULT_SILENCE_SCALE: f32 = 0.2;

// ===== 动态符号类型 =====

type CreateFn = unsafe extern "C" fn(*const OfflineTtsConfig) -> *const c_void;
type GenFn = unsafe extern "C" fn(*const c_void, *const c_char, i32, f32) -> *const GeneratedAudio;
/// v1.13.8 推荐入口(可缺):末两参为可选进度回调 + 用户指针,本模块恒传 NULL(c-api.h 示例即 `NULL, NULL`)。
type GenWithConfigFn = unsafe extern "C" fn(
    *const c_void,
    *const c_char,
    *const GenerationConfig,
    *const c_void,
    *const c_void,
) -> *const GeneratedAudio;
type FreeAudioFn = unsafe extern "C" fn(*const GeneratedAudio);
type RateFn = unsafe extern "C" fn(*const c_void) -> i32;

/// `open_capi` 产物元组:库句柄(保活) + create + plain generate + 可选 with-config generate + free + sample-rate。
/// 命名以缓解 clippy `type_complexity`(六元组含嵌套 `Option<fn>` 易触发)。
type CapiFns = (Library, CreateFn, GenFn, Option<GenWithConfigFn>, FreeAudioFn, RateFn);

/// 常驻引擎句柄 + 其所需函数指针。持有 `Library` 保证 DLL 在进程内不被卸载。
struct Engine {
    _lib: Library,
    tts: *const c_void,
    generate: GenFn,
    /// v1.13.8 带 config 的生成入口(Supertonic 下发 lang/seed 用);取为 Option:
    /// 缺符号仅让 Supertonic 少一条增强路径(回落 plain/子进程),不牵连 Kokoro/VITS。
    generate_with_config: Option<GenWithConfigFn>,
    free_audio: FreeAudioFn,
    sample_rate: i32,
}
// 原始指针默认非 Send;句柄访问由全局 Mutex 串行化,故手动声明 Send 使其可入静态缓存。
unsafe impl Send for Engine {}

/// 进程内引擎池:键为“组件签名”(DLL 路径 + 该引擎模型路径 [+ 语言]),值为其常驻句柄。
static POOL: OnceLock<Mutex<HashMap<String, Engine>>> = OnceLock::new();
/// 已确认“建引擎失败”的签名集合:命中即跳过重试(避免每词重复加载/建句柄的开销)。
/// 按签名隔离——某引擎初始化失败只让它自己走子进程,不波及正常引擎(取代旧的全局 DISABLED)。
static FAILED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

#[cfg(windows)]
const CAPI_LIB: &str = "sherpa-onnx-c-api.dll";
#[cfg(target_os = "macos")]
const CAPI_LIB: &str = "libsherpa-onnx-c-api.dylib";
#[cfg(all(not(windows), not(target_os = "macos")))]
const CAPI_LIB: &str = "libsherpa-onnx-c-api.so";

/// 推理线程数:默认 4(优于子进程的 2),可用环境变量覆盖(1..16)。
fn num_threads() -> i32 {
    std::env::var("YOUGERM_TTS_THREADS")
        .ok()
        .and_then(|v| v.trim().parse::<i32>().ok())
        .filter(|n| (1..=16).contains(n))
        .unwrap_or(4)
}

/// 把宽字符目录经 SetDllDirectoryW 加入 DLL 搜索路径,使 c-api.dll 能找到同目录 onnxruntime.dll。
#[cfg(windows)]
fn prepare_lib_search(dir: &Path) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetDllDirectoryW(path: *const u16) -> i32;
    }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    unsafe { SetDllDirectoryW(wide.as_ptr()) };
}

#[cfg(not(windows))]
fn prepare_lib_search(_dir: &Path) {
    // 非 Windows:Supertonic 尚未落地,运行期因找不到库自动降级;此处仅保证编译通过。
}

fn cstring(p: &Path) -> Option<CString> {
    CString::new(p.as_os_str().to_string_lossy().as_bytes()).ok()
}

/// 组件签名:tag 前缀隔离引擎 + DLL 绝对路径 + 该引擎全部模型路径(+ 语言),任一变化即新建引擎。
fn engine_key(tag: &str, parts: &[&Path]) -> String {
    let mut s = String::from(tag);
    for p in parts {
        s.push('\u{1}');
        s.push_str(&p.to_string_lossy());
    }
    s
}

/// 打开 C-API 库并取出公共符号(模型加载之外的部分);三引擎共用。
/// GenerateWithConfig 取为 Option:v1.13.8 起提供,缺则仅让 Supertonic 少一条增强路径,绝不失败整库加载。
fn open_capi(dll: &Path) -> Result<CapiFns, String> {
    unsafe {
        let dir = dll.parent().ok_or("DLL 无父目录")?;
        prepare_lib_search(dir);
        let lib = Library::new(dll).map_err(|e| format!("加载 {CAPI_LIB} 失败: {e}"))?;
        let create: Symbol<CreateFn> = lib
            .get(b"SherpaOnnxCreateOfflineTts")
            .map_err(|e| format!("缺符号 CreateOfflineTts: {e}"))?;
        let generate: Symbol<GenFn> = lib
            .get(b"SherpaOnnxOfflineTtsGenerate")
            .map_err(|e| format!("缺符号 OfflineTtsGenerate: {e}"))?;
        let free: Symbol<FreeAudioFn> = lib
            .get(b"SherpaOnnxDestroyOfflineTtsGeneratedAudio")
            .map_err(|e| format!("缺符号 DestroyGeneratedAudio: {e}"))?;
        let rate: Symbol<RateFn> = lib
            .get(b"SherpaOnnxOfflineTtsSampleRate")
            .map_err(|e| format!("缺符号 OfflineTtsSampleRate: {e}"))?;
        // 带 config 的生成入口(Supertonic 下发 lang/seed 用);符号缺失不视为致命,置 None 让上层回落。
        let gwc: Option<GenWithConfigFn> = lib
            .get(b"SherpaOnnxOfflineTtsGenerateWithConfig")
            .ok()
            .map(|s: Symbol<GenWithConfigFn>| *s);
        // 先把必需符号解引用成 owned 函数指针(拷贝),结束 Symbol 对 lib 的借用,lib 才能 move 回调用方保活。
        let create_f = *create;
        let generate_f = *generate;
        let free_f = *free;
        let rate_f = *rate;
        Ok((lib, create_f, generate_f, gwc, free_f, rate_f))
    }
}

/// 用填好的 cfg 创建 OfflineTts 句柄并封成 Engine(模型仅此一次载入)。
unsafe fn make_engine(
    lib: Library,
    create: CreateFn,
    generate: GenFn,
    generate_with_config: Option<GenWithConfigFn>,
    free: FreeAudioFn,
    rate: RateFn,
    cfg: &OfflineTtsConfig,
) -> Result<Engine, String> {
    unsafe {
        let tts = create(cfg);
        if tts.is_null() {
            return Err("CreateOfflineTts 返回 NULL(引擎初始化失败)".to_string());
        }
        let sample_rate = rate(tts);
        Ok(Engine {
            _lib: lib,
            tts,
            generate,
            generate_with_config,
            free_audio: free,
            sample_rate: if sample_rate > 0 { sample_rate } else { 44100 },
        })
    }
}

/// Supertonic 引擎:7 模型路径 + cpu provider + num_threads。
fn create_supertonic(dll: &Path, t: &SupertonicTools) -> Result<Engine, String> {
    let (lib, create, generate, gwc, free, rate) = open_capi(dll)?;
    let c_dur = cstring(&t.duration_predictor).ok_or("路径含内嵌 NUL")?;
    let c_txt = cstring(&t.text_encoder).ok_or("路径含内嵌 NUL")?;
    let c_vec = cstring(&t.vector_estimator).ok_or("路径含内嵌 NUL")?;
    let c_voc = cstring(&t.vocoder).ok_or("路径含内嵌 NUL")?;
    let c_json = cstring(&t.tts_json).ok_or("路径含内嵌 NUL")?;
    let c_idx = cstring(&t.unicode_indexer).ok_or("路径含内嵌 NUL")?;
    let c_voice = cstring(&t.voice_style).ok_or("路径含内嵌 NUL")?;
    let c_provider = CString::new("cpu").unwrap();
    let mut cfg = OfflineTtsConfig::default(); // 全零,等价 memset(0)
    cfg.model.supertonic = SupertonicModelConfig {
        duration_predictor: c_dur.as_ptr(),
        text_encoder: c_txt.as_ptr(),
        vector_estimator: c_vec.as_ptr(),
        vocoder: c_voc.as_ptr(),
        tts_json: c_json.as_ptr(),
        unicode_indexer: c_idx.as_ptr(),
        voice_style: c_voice.as_ptr(),
    };
    cfg.model.num_threads = num_threads();
    cfg.model.debug = 0;
    cfg.model.provider = c_provider.as_ptr();
    cfg.max_num_sentences = 1;
    // 句间静音钉为 sherpa 默认 0.2(见 SHERPA_DEFAULT_SILENCE_SCALE),对齐常驻与子进程双路径。
    cfg.silence_scale = SHERPA_DEFAULT_SILENCE_SCALE;
    unsafe { make_engine(lib, create, generate, gwc, free, rate, &cfg) }
}

/// Kokoro 引擎:model/voices/tokens/data_dir/lexicon(逗号连接)/lang。
/// `length_scale` 置 1.0(中性),语速经 generate 的 speed 参数换算(等效子进程 1/speed)。
fn create_kokoro(dll: &Path, t: &KokoroTools, lang: &str) -> Result<Engine, String> {
    let (lib, create, generate, gwc, free, rate) = open_capi(dll)?;
    let lex = t
        .lexicons
        .iter()
        .map(|p| p.to_string_lossy())
        .collect::<Vec<_>>()
        .join(",");
    let c_model = cstring(&t.model).ok_or("路径含内嵌 NUL")?;
    let c_voices = cstring(&t.voices).ok_or("路径含内嵌 NUL")?;
    let c_tokens = cstring(&t.tokens).ok_or("路径含内嵌 NUL")?;
    let c_data = cstring(&t.data_dir).ok_or("路径含内嵌 NUL")?;
    let c_lex = CString::new(lex).map_err(|_| "lexicon 含内嵌 NUL")?;
    let c_lang = CString::new(lang).map_err(|_| "lang 含内嵌 NUL")?;
    let c_provider = CString::new("cpu").unwrap();
    let mut cfg = OfflineTtsConfig::default();
    cfg.model.kokoro = KokoroModelConfig {
        model: c_model.as_ptr(),
        voices: c_voices.as_ptr(),
        tokens: c_tokens.as_ptr(),
        data_dir: c_data.as_ptr(),
        length_scale: 1.0,
        dict_dir: std::ptr::null(), // 实测 --kokoro-dict-dir “Not used”,留空
        lexicon: c_lex.as_ptr(),
        lang: c_lang.as_ptr(),
    };
    cfg.model.num_threads = num_threads();
    cfg.model.debug = 0;
    cfg.model.provider = c_provider.as_ptr();
    cfg.max_num_sentences = 1;
    // 句间静音钉为 sherpa 默认 0.2(见 SHERPA_DEFAULT_SILENCE_SCALE),对齐常驻与子进程双路径。
    cfg.silence_scale = SHERPA_DEFAULT_SILENCE_SCALE;
    unsafe { make_engine(lib, create, generate, gwc, free, rate, &cfg) }
}

/// VITS 引擎:model/tokens/lexicon(可选)。noise_scale/noise_scale_w 显式取 sherpa 默认
/// (0.667/0.8),与子进程命令行未传时的行为一致;置 0 会变单调(与子进程不一致)。length_scale=1.0 中性。
fn create_vits(dll: &Path, t: &VitsTools) -> Result<Engine, String> {
    let (lib, create, generate, gwc, free, rate) = open_capi(dll)?;
    let c_model = cstring(&t.model).ok_or("路径含内嵌 NUL")?;
    let c_tokens = cstring(&t.tokens).ok_or("路径含内嵌 NUL")?;
    let c_lex = match &t.lexicon {
        Some(p) => cstring(p).ok_or("路径含内嵌 NUL")?,
        None => CString::new("").unwrap(),
    };
    let c_provider = CString::new("cpu").unwrap();
    let mut cfg = OfflineTtsConfig::default();
    cfg.model.vits = VitsModelConfig {
        model: c_model.as_ptr(),
        lexicon: c_lex.as_ptr(),
        tokens: c_tokens.as_ptr(),
        data_dir: std::ptr::null(),
        noise_scale: 0.667,
        noise_scale_w: 0.8,
        length_scale: 1.0,
        dict_dir: std::ptr::null(),
    };
    cfg.model.num_threads = num_threads();
    cfg.model.debug = 0;
    cfg.model.provider = c_provider.as_ptr();
    cfg.max_num_sentences = 1;
    // 句间静音钉为 sherpa 默认 0.2(见 SHERPA_DEFAULT_SILENCE_SCALE),对齐常驻与子进程双路径。
    cfg.silence_scale = SHERPA_DEFAULT_SILENCE_SCALE;
    unsafe { make_engine(lib, create, generate, gwc, free, rate, &cfg) }
}

/// f32 单声道 → 16-bit PCM wav 字节(与子进程产物同格式,供 concat_wavs 拼接)。
fn pcm_to_wav(samples: &[f32], rate: i32) -> Vec<u8> {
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
    out.extend_from_slice(&(rate as u32).to_le_bytes());
    out.extend_from_slice(&((rate as u32) * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    hdr(&mut out, "data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// 常驻合成公共流程:锁池→缺则用 `make` 建→generate→转 wav。
/// 任何前置/初始化/生成失败返回 None,调用方回落子进程(永不产出坏音频)。
fn render_common(
    key: String,
    make: impl FnOnce() -> Result<Engine, String>,
    text: &str,
    sid: i64,
    speed: f32,
    extra: Option<&CStr>,
) -> Option<Vec<u8>> {
    if text.is_empty() {
        return None;
    }
    let mut pool = POOL.get_or_init(|| Mutex::new(HashMap::new())).lock().ok()?;
    if !pool.contains_key(&key) {
        // 该签名此前已确认建引擎失败则不再重试(免每词重建开销),直接回落;仅影响该签名。
        {
            let failed = FAILED.get_or_init(Default::default).lock().ok()?;
            if failed.contains(&key) {
                return None;
            }
        }
        match make() {
            Ok(eng) => {
                log::info!("sherpa 常驻引擎已就绪(线程 {}),后续词免重载", num_threads());
                pool.insert(key.clone(), eng);
            }
            Err(e) => {
                log::warn!("sherpa 常驻引擎初始化失败,本签名回落子进程: {e}");
                if let Ok(mut f) = FAILED.get_or_init(Default::default).lock() {
                    f.insert(key);
                }
                return None;
            }
        }
    }
    let eng = pool.get(&key)?;
    let ctext = CString::new(text).ok()?;
    unsafe {
        // Supertonic(带 extra)走 v1.13.8 推荐入口 GenerateWithConfig,lang/seed 经 extra 下发,
        // 免废弃 plain generate 的 `lang` 缺省 en;无 extra(Kokoro/VITS)或 DLL 缺该符号则回落
        // plain generate,与其旧行为逐字节一致。
        let a = match (extra, eng.generate_with_config) {
            (Some(x), Some(gwc)) => {
                let gcfg = GenerationConfig {
                    silence_scale: 0.0,
                    speed,
                    sid: sid as i32,
                    reference_audio: std::ptr::null(),
                    reference_audio_len: 0,
                    reference_sample_rate: 0,
                    reference_text: std::ptr::null(),
                    num_steps: 0,
                    extra: x.as_ptr(),
                };
                (gwc)(eng.tts, ctext.as_ptr(), &gcfg, std::ptr::null(), std::ptr::null())
            }
            _ => (eng.generate)(eng.tts, ctext.as_ptr(), sid as i32, speed),
        };
        if a.is_null() {
            return None;
        }
        let au = &*a;
        let n = au.n.max(0) as usize;
        if n == 0 {
            (eng.free_audio)(a);
            return None;
        }
        let samples = std::slice::from_raw_parts(au.samples, n);
        let rate = if au.sample_rate > 0 { au.sample_rate } else { eng.sample_rate };
        let wav = pcm_to_wav(samples, rate);
        (eng.free_audio)(a);
        Some(wav)
    }
}

/// Supertonic 常驻合成单片段(已净化的短词/短句)。
/// `lang` 经生成期 `extra` 下发(与子进程 `--lang` 对齐),修此前常驻不传 lang 使德语按 en 默认发音而漂移;
/// 并钉固定 seed 消除默认随机漂移。lang 属生成期参数,不进引擎键(同一套常驻模型服务所有语言)。
pub fn render_supertonic(
    t: &SupertonicTools,
    text: &str,
    sid: i64,
    speed: f32,
    lang: &str,
) -> Option<Vec<u8>> {
    let dll = t.exe.parent()?.join(CAPI_LIB);
    if !dll.is_file() {
        return None; // 未随组件发布 C-API 库:静默走子进程
    }
    let key = engine_key(
        "supertonic",
        &[
            &dll,
            &t.duration_predictor,
            &t.text_encoder,
            &t.vector_estimator,
            &t.vocoder,
            &t.tts_json,
            &t.unicode_indexer,
            &t.voice_style,
        ],
    );
    // lang 与子进程同值(如 "de"/"en"),C++ 侧 kSupertonicAvailableLangs 会校验;非法值会令生成返回空→上层回落。
    let seed = SUPERTONIC_SEED;
    let extra = CString::new(format!(r#"{{"lang":"{lang}","seed":{seed}}}"#)).ok()?;
    render_common(key, || create_supertonic(&dll, t), text, sid, speed, Some(extra.as_c_str()))
}

/// Kokoro 常驻合成;`lang` 进引擎键(en/zh 各一常驻引擎),`speed` 经 generate 换算语速。
pub fn render_kokoro(
    t: &KokoroTools,
    text: &str,
    sid: i64,
    speed: f32,
    lang: &str,
) -> Option<Vec<u8>> {
    let dll = t.exe.parent()?.join(CAPI_LIB);
    if !dll.is_file() {
        return None;
    }
    let mut parts: Vec<&Path> = vec![&dll, &t.model, &t.voices, &t.tokens, &t.data_dir];
    parts.extend(t.lexicons.iter().map(|p| p.as_path()));
    let mut key = engine_key("kokoro", &parts);
    key.push('\u{1}');
    key.push_str(lang);
    render_common(key, || create_kokoro(&dll, t, lang), text, sid, speed, None)
}

/// VITS 常驻合成(zh 单语言,lang 不进键);`speed` 经 generate 换算。
pub fn render_vits(t: &VitsTools, text: &str, sid: i64, speed: f32) -> Option<Vec<u8>> {
    let dll = t.exe.parent()?.join(CAPI_LIB);
    if !dll.is_file() {
        return None;
    }
    let mut parts: Vec<&Path> = vec![&dll, &t.model, &t.tokens];
    if let Some(l) = &t.lexicon {
        parts.push(l);
    }
    let key = engine_key("vits", &parts);
    render_common(key, || create_vits(&dll, t), text, sid, speed, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fake_tools(root: &Path) -> SupertonicTools {
        let bin = root.join("bin");
        let data = root.join("data");
        SupertonicTools {
            exe: bin.join("sherpa-onnx-offline-tts.exe"),
            duration_predictor: data.join("duration_predictor.int8.onnx"),
            text_encoder: data.join("text_encoder.int8.onnx"),
            vector_estimator: data.join("vector_estimator.int8.onnx"),
            vocoder: data.join("vocoder.int8.onnx"),
            tts_json: data.join("tts.json"),
            unicode_indexer: data.join("unicode_indexer.bin"),
            voice_style: data.join("voice.bin"),
        }
    }

    #[test]
    fn render_returns_none_when_library_absent_no_panic() {
        // 指向不存在目录:缺 DLL 应安静返回 None(回落子进程),绝不解引用空指针。
        let root = PathBuf::from("__no_such_yg_ffi_dir__");
        let t = fake_tools(&root);
        assert!(render_supertonic(&t, "Apfel", 0, 1.0, "de").is_none());
    }

    #[test]
    fn pcm_to_wav_has_valid_header_and_size() {
        let wav = pcm_to_wav(&[0.0, 0.5, -0.5], 44100);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        // 44 头 + 3 采样 *2 字节
        assert_eq!(wav.len(), 44 + 6);
    }

    /// 真实集成测试:走生产代码路径(非探针重复实现),用本机已落地的 Supertonic 组件
    /// 经常驻引擎渲几个短词,验证产出合法且足长的 wav(模型仅首次加载、后续复用)。
    /// 需本机 voice_data/supertonic 齐全;默认 #[ignore],手动跑:cargo test --lib -- --ignored
    #[test]
    #[ignore = "需本机已落地 Supertonic 组件;手动验证常驻引擎真实出音"]
    fn real_supertonic_resident_render_produces_wav() {
        let mut cur = std::env::current_dir().unwrap();
        loop {
            if cur.join("AGENT_TASK.md").is_file() {
                break;
            }
            if !cur.pop() {
                panic!("找不到项目根(AGENT_TASK.md)");
            }
        }
        let root = cur.join("voice_data").join("supertonic");
        let t = crate::supertonic::supertonic_from_dir(&root)
            .expect("需已落地 Supertonic 组件(bin+data 齐全)");
        for word in ["guten", "Tag", "good", "morning"] {
            let wav = render_supertonic(&t, word, 0, 1.0, "de").expect("常驻引擎应出音");
            assert_eq!(&wav[0..4], b"RIFF", "{word} 非合法 wav");
            let n = (wav.len().saturating_sub(44)) / 2; // mono 16-bit
            assert!(n > 5000, "{word} 样本过少: {n}");
        }
    }

    /// 诊断探针(非破坏性):走生产常驻 FFI 路径渲染英文词,打印每词的首静音/语音时长/尾静音,
    /// 并把 wav 落 _koktest/ffi_<词>.wav,用于对照子进程产物定位“Kokoro 英文词首音缺失”。手动跑:
    /// cargo test --lib real_kokoro_resident_front_probe -- --ignored --nocapture --test-threads=1
    #[test]
    #[ignore = "需本机已落地 Kokoro 组件;手动验证常驻 FFI 出音的词首完整性"]
    fn real_kokoro_resident_front_probe() {
        let mut cur = std::env::current_dir().unwrap();
        loop {
            if cur.join("AGENT_TASK.md").is_file() {
                break;
            }
            if !cur.pop() {
                panic!("找不到项目根(AGENT_TASK.md)");
            }
        }
        let exe = cur.join("voice_data").join("supertonic").join("bin").join("sherpa-onnx-offline-tts.exe");
        let kd = cur.join("voice_data").join("kokoro-multi-lang-v1_0");
        let t = crate::supertonic::kokoro_from_dir(&exe, &kd).expect("需已落地 Kokoro 组件");
        let outdir = cur.join("_koktest");
        std::fs::create_dir_all(&outdir).unwrap();
        println!("== Kokoro 常驻 FFI 词首完整性探针 (plain generate, 与子进程对照) ==");
        for (name, word) in
            [("speciality", "speciality"), ("Steinbach", "Steinbach"), ("cherry_juice", "cherry juice")]
        {
            let wav = render_kokoro(&t, word, 0, 1.0, "en").expect("Kokoro 常驻应出音");
            std::fs::write(outdir.join(format!("ffi_{name}.wav")), &wav).unwrap();
            let rate = u32::from_le_bytes(wav[24..28].try_into().unwrap()) as f32;
            let n = (wav.len() - 44) / 2;
            let samp = |i: usize| i16::from_le_bytes([wav[44 + i * 2], wav[44 + i * 2 + 1]]);
            let thr: i16 = 1500;
            let first = (0..n).find(|&i| samp(i).abs() > thr).unwrap_or(n);
            let last = (0..n).rev().find(|&i| samp(i).abs() > thr).unwrap_or(0);
            println!(
                "{word:<14} total={:.2}s lead={:.0}ms speech={:.0}ms tail={:.0}ms",
                n as f32 / rate,
                first as f32 / rate * 1000.0,
                (last - first) as f32 / rate * 1000.0,
                (n - last) as f32 / rate * 1000.0
            );
        }
    }

    /// 定论探针(非破坏性):固定 seed=42、同一常驻引擎、只对同批德语词切换 extra.lang=de/en,各渲两遍。
    /// 同 lang 两遍逐字节相同 ⇒ 固定 seed 确实可复现;de 与 en 逐字节相同 ⇒ lang 是空操作(此前差异源自随机 seed)。
    /// 建议单线程跑(排除多线程浮点不确定性):YOUGERM_TTS_THREADS=1 cargo test --lib -- --ignored --nocapture real_supertonic_lang_effect_probe
    #[test]
    #[ignore = "定论 lang 是否真影响 Supertonic 出音;手动跑并置 YOUGERM_TTS_THREADS=1"]
    fn real_supertonic_lang_effect_probe() {
        let mut cur = std::env::current_dir().unwrap();
        loop {
            if cur.join("AGENT_TASK.md").is_file() {
                break;
            }
            if !cur.pop() {
                panic!("找不到项目根(AGENT_TASK.md)");
            }
        }
        let root = cur.join("voice_data").join("supertonic");
        let t = crate::supertonic::supertonic_from_dir(&root)
            .expect("需已落地 Supertonic 组件(bin+data 齐全)");
        println!("== Supertonic lang 效应探针(固定 seed=42,同引擎仅变 extra.lang) ==");
        let mut changes = 0usize;
        let mut noop = 0usize;
        let mut de_repro_all = true;
        let mut en_repro_all = true;
        for word in ["Sprache", "guten Morgen", "Wasser", "Rechnung", "Buch"] {
            let de1 = render_supertonic(&t, word, 0, 1.0, "de").expect("de 应出音");
            let de2 = render_supertonic(&t, word, 0, 1.0, "de").expect("de 二次应出音");
            let en1 = render_supertonic(&t, word, 0, 1.0, "en").expect("en 应出音");
            let en2 = render_supertonic(&t, word, 0, 1.0, "en").expect("en 二次应出音");
            let de_repro = de1 == de2;
            let en_repro = en1 == en2;
            let de_eq_en = de1 == en1;
            de_repro_all &= de_repro;
            en_repro_all &= en_repro;
            if de_eq_en {
                noop += 1;
            } else {
                changes += 1;
            }
            let dlen = de1.len();
            let elen = en1.len();
            println!(
                "{word:<14} len(de)={dlen:<7} len(en)={elen:<7} de可复现={de_repro:<5} en可复现={en_repro:<5} de==en(即lang无效)={de_eq_en}"
            );
        }
        println!("-- 汇总: lang 改变出音词数={changes}, lang 无影响(逐字节相同)词数={noop} --");
        println!(
            "可复现性(固定 seed 是否真锁死): de全部一致={de_repro_all}, en全部一致={en_repro_all}"
        );
        println!(
            "结论: {}",
            if changes > 0 {
                "lang 确会影响 Supertonic 出音(至少部分词 de≠en)"
            } else {
                "固定 seed 下 lang 对出音逐字节无影响 → 此前差异源自随机 seed"
            }
        );
    }

    #[test]
    fn kokoro_vits_render_none_when_library_absent() {
        // 缺 DLL 时 Kokoro/VITS 也应安静返回 None(回落子进程),绝不 panic。
        let root = PathBuf::from("__no_such_yg_ffi_dir2__");
        let k = KokoroTools {
            exe: root.join("bin/sherpa-onnx-offline-tts.exe"),
            model: root.join("kokoro/model.onnx"),
            voices: root.join("kokoro/voices.bin"),
            tokens: root.join("kokoro/tokens.txt"),
            data_dir: root.join("kokoro/espeak-ng-data"),
            lexicons: vec![root.join("kokoro/lexicon-us-en.txt")],
        };
        assert!(render_kokoro(&k, "hello", 0, 1.0, "en").is_none());
        let v = VitsTools {
            exe: root.join("bin/sherpa-onnx-offline-tts.exe"),
            model: root.join("vits/model.onnx"),
            tokens: root.join("vits/tokens.txt"),
            lexicon: Some(root.join("vits/lexicon.txt")),
        };
        assert!(render_vits(&v, "你好", 0, 1.0).is_none());
    }

    /// 真实集成测试:用本机已落地的 Kokoro(en)/VITS(zh) 组件经常驻引擎渲一个短词,
    /// 验证产出合法且有声的 wav。需 voice_data 下 supertonic/bin(共用 exe+c-api 库)且对应模型就位;
    /// 缺件则逐项安静跳过。默认 #[ignore]:cargo test --lib -- --ignored
    #[test]
    #[ignore = "需本机已落地 Kokoro/VITS + supertonic/bin 的 c-api 库;验证二者常驻真实出音"]
    fn real_kokoro_vits_resident_render_produces_wav() {
        let Some(root) = crate::voices::voice_data_dir() else { return };
        let bin = root.join("supertonic").join("bin");
        if !bin.join(CAPI_LIB).is_file() {
            return; // 共用 bin 缺 C-API 库,无法常驻
        }
        let Some(exe) = find_sherpa_exe(&bin) else { return };

        // Kokoro(en):目录名以 kokoro 开头
        if let Some(kd) = find_dir_starting(&root, "kokoro")
            .and_then(|d| crate::supertonic::kokoro_from_dir(&exe, &d))
        {
            let wav = render_kokoro(&kd, "hello", 0, 1.0, "en").expect("Kokoro 常驻应出音");
            assert_eq!(&wav[0..4], b"RIFF");
            let n = (wav.len().saturating_sub(44)) / 2;
            assert!(n > 3000, "Kokoro hello 样本过少: {n}");
        }
        // VITS(zh):vits_melo 目录(含一层解压子目录)
        if let Some(t) = find_vits(&exe, &root.join("vits_melo")) {
            let wav = render_vits(&t, "你好", 0, 1.0).expect("VITS 常驻应出音");
            assert_eq!(&wav[0..4], b"RIFF");
            let n = (wav.len().saturating_sub(44)) / 2;
            assert!(n > 3000, "VITS 你好 样本过少: {n}");
        }
    }

    fn find_sherpa_exe(bin: &Path) -> Option<PathBuf> {
        ["sherpa-onnx-offline-tts.exe", "sherpa-onnx-offline-tts"]
            .iter()
            .map(|n| bin.join(n))
            .find(|p| p.is_file())
    }
    fn find_dir_starting(root: &Path, prefix: &str) -> Option<PathBuf> {
        let rd = std::fs::read_dir(root).ok()?;
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir()
                && p.file_name()
                    .and_then(|s| s.to_str())
                    .map(|n| n.starts_with(prefix))
                    .unwrap_or(false)
            {
                return Some(p);
            }
        }
        None
    }
    fn find_vits(exe: &Path, base: &Path) -> Option<VitsTools> {
        if let Some(t) = crate::supertonic::vits_from_dir(exe, base) {
            return Some(t);
        }
        if let Ok(rd) = std::fs::read_dir(base) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir()
                    && let Some(t) = crate::supertonic::vits_from_dir(exe, &p)
                {
                    return Some(t);
                }
            }
        }
        None
    }
}
