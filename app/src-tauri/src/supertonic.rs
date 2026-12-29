// Supertonic 3 运行期合成引擎：子进程调用 `sherpa-onnx-offline-tts.exe`。
// 10 音色用 `--sid 0..9` 选择。
// 运行库/模型统一落地项目内 `voice_data/supertonic/{bin,data}`（严禁写 C 盘 %APPDATA%）；
// 合成产物按 (语言,引擎) 命名空间缓存 `voice_data/voices/<lang>/<engine>/<key>@<sid>.wav`,命中即读、免重复合成。
// 本模块兼作离线 TTS 引擎分发器:Supertonic→de/en(`--lang`)、VITS(MeloTTS zh_en)→zh(`--vits-*`)、
// Kokoro(multi-lang v1_0)→en/zh(`--kokoro-lang=en|zh`;自带 lexicon-zh.txt/dict/phone-zh.fst,zh 实测出音)——三者均实测出音。组件缺失/语言不支持/进程失败一律返回 Ok(None),由前端按降级链回落其他引擎 → 系统语音,绝不断音。
// ⚠️ Supertonic 3 英文模型对「多词/多义项」输入会截断尾词(实测 'consideration, regard' 仅 ~2.0s、远短于两词之和 ~2.9s),
// 故 en 净化后按分号拆成多段、逐段单独合成再拼接 PCM,保证每个义项词都读完整。
// ⚠️ 中文 meaning_zh 常含全角括号夹注(如「德国的；德语的（deutsch 的变格形式）」),实测 VITS/Kokoro 会把括号内
// 注释连同德语词一并朗读(时长近乎翻倍),故 zh 渲染前用 clean_zh_text 剔除括号夹注;多义项「；」不截断,保留为停顿。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use tauri::{AppHandle, Manager};

use crate::voices::{
    VoiceAudio, audio_dirs, b64, find_word_override, mime_of, user_voices_dir, valid_key,
    voice_data_roots,
};

/// Supertonic 3 说话人数量（实测 voice.bin num_speakers=10;有效 sid 为 0..N_SID）。
pub const N_SID: i64 = 10;

/// 缓存文件名里的 sid 分隔符（规避与存量文件的 key 冲突）。
const SID_SEP: char = '@';

/// 合成语速下限/上限（0.5~2.0 倍;超出钳制,防前端误传导致 CLI 异常）。
const SPEED_MIN: f32 = 0.5;
const SPEED_MAX: f32 = 2.0;

/// 单词文本最大字符数（评测台词均短词,给足冗余上限防滥用）。
const TEXT_MAX_CHARS: usize = 200;

/// 落地判据所需的模型文件（缺一即视为组件不齐全）。
const MODEL_FILES: [&str; 7] = [
    "duration_predictor.int8.onnx",
    "text_encoder.int8.onnx",
    "vector_estimator.int8.onnx",
    "vocoder.int8.onnx",
    "tts.json",
    "unicode_indexer.bin",
    "voice.bin",
];

/// Supertonic 渲染组件（exe + 各模型文件绝对路径,齐全才构造）。
#[derive(Debug, Clone)]
pub struct SupertonicTools {
    pub exe: PathBuf,
    pub duration_predictor: PathBuf,
    pub text_encoder: PathBuf,
    pub vector_estimator: PathBuf,
    pub vocoder: PathBuf,
    pub tts_json: PathBuf,
    pub unicode_indexer: PathBuf,
    pub voice_style: PathBuf,
}

impl SupertonicTools {
    /// 组装单次合成命令行参数（实测确认的 `--supertonic-*` 精确参数名;`--lang` 按传入语言取 de/en）。
    fn args_for(&self, text: &str, sid: i64, speed: f32, out: &Path, lang: &str) -> Vec<String> {
        vec![
            "--num-threads=2".to_string(),
            format!("--supertonic-duration-predictor={}", self.duration_predictor.display()),
            format!("--supertonic-text-encoder={}", self.text_encoder.display()),
            format!("--supertonic-vector-estimator={}", self.vector_estimator.display()),
            format!("--supertonic-vocoder={}", self.vocoder.display()),
            format!("--supertonic-tts-json={}", self.tts_json.display()),
            format!("--supertonic-unicode-indexer={}", self.unicode_indexer.display()),
            format!("--supertonic-voice-style={}", self.voice_style.display()),
            format!("--sid={sid}"),
            format!("--lang={lang}"),
            format!("--speed={speed}"),
            format!("--output-filename={}", out.display()),
            text.to_string(),
        ]
    }
}

/// 判断某目录是否为「齐全」的 Supertonic 组件根（bin/exe + data/模型全在）;齐全则返回组件。
pub fn supertonic_from_dir(d: &Path) -> Option<SupertonicTools> {
    let exe = d.join("bin").join("sherpa-onnx-offline-tts.exe");
    if !exe.is_file() {
        return None;
    }
    let data = d.join("data");
    if !MODEL_FILES.iter().all(|f| data.join(f).is_file()) {
        return None;
    }
    Some(SupertonicTools {
        exe,
        duration_predictor: data.join("duration_predictor.int8.onnx"),
        text_encoder: data.join("text_encoder.int8.onnx"),
        vector_estimator: data.join("vector_estimator.int8.onnx"),
        vocoder: data.join("vocoder.int8.onnx"),
        tts_json: data.join("tts.json"),
        unicode_indexer: data.join("unicode_indexer.bin"),
        voice_style: data.join("voice.bin"),
    })
}

/// 候选目录：首位为项目内 `voice_data/supertonic`（dev 主用）,次为发布扩展位;
/// 绝不列入 %APPDATA%（C 盘易误删,全项目音频/模型统一走 voice_data）。
fn supertonic_candidate_dirs(app: &AppHandle) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    for root in voice_data_roots() {
        v.push(root.join("supertonic")); // 项目内统一落点 + 安装版随包资源
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        v.push(dir.join("resources").join("supertonic"));
        v.push(dir.join("supertonic"));
    }
    if let Ok(p) = app
        .path()
        .resolve("resources/supertonic", tauri::path::BaseDirectory::Resource)
    {
        v.push(p);
    }
    v
}

/// 查找 Supertonic 渲染组件（配置页 supertonic_installed 的唯一口径）。
pub fn locate_supertonic(app: &AppHandle) -> Option<SupertonicTools> {
    supertonic_candidate_dirs(app)
        .iter()
        .find_map(|d| supertonic_from_dir(d))
}

/// 复用同一 sherpa-onnx 离线 TTS 二进制：Supertonic/Kokoro/VITS 共享 `voice_data/supertonic/bin`。
fn sherpa_exe(app: &AppHandle) -> Option<PathBuf> {
    supertonic_candidate_dirs(app)
        .into_iter()
        .map(|d| d.join("bin").join("sherpa-onnx-offline-tts.exe"))
        .find(|p| p.is_file())
}

/// VITS(MeloTTS zh_en)说话人数（实测单说话人,有效 sid 仅 0）。
pub const VITS_SID_MAX: i64 = 1;

/// VITS 渲染组件（共享 exe + 模型目录内文件;齐全才构造）。
#[derive(Debug, Clone)]
pub struct VitsTools {
    pub exe: PathBuf,
    pub model: PathBuf,
    pub tokens: PathBuf,
    pub lexicon: Option<PathBuf>,
}

impl VitsTools {
    /// 组装单次合成命令行参数（实测确认:`--vits-model/--vits-lexicon/--vits-tokens` + `--sid` +
    /// `--vits-length-scale`(越大越慢,故上层用 1/speed 折算) + 尾参文本）。
    fn args_for(&self, text: &str, sid: i64, length_scale: f32, out: &Path) -> Vec<String> {
        let mut v = vec![
            "--num-threads=2".to_string(),
            format!("--vits-model={}", self.model.display()),
        ];
        if let Some(l) = &self.lexicon {
            v.push(format!("--vits-lexicon={}", l.display()));
        }
        v.push(format!("--vits-tokens={}", self.tokens.display()));
        v.push(format!("--sid={sid}"));
        v.push(format!("--vits-length-scale={length_scale}"));
        v.push(format!("--output-filename={}", out.display()));
        v.push(text.to_string());
        v
    }
}

/// 某目录是否为齐全的 VITS 模型目录（model.onnx 有效体积 + tokens.txt）。
/// MeloTTS zh_en 无 espeak-ng-data,中文靠 lexicon.txt + dict/,`*.fst` 由 sherpa 从模型目录自动加载。
/// 体积门槛规避解压残留的占位/损坏 `model.int8.onnx`（本机仅 133 字节）。
pub(crate) fn vits_from_dir(exe: &Path, d: &Path) -> Option<VitsTools> {
    let big = |p: &Path| p.is_file() && std::fs::metadata(p).map(|m| m.len() > 1_000_000).unwrap_or(false);
    let model = ["model.onnx", "model.int8.onnx"]
        .iter()
        .map(|f| d.join(f))
        .find(|p| big(p))?;
    let tokens = d.join("tokens.txt");
    if !tokens.is_file() {
        return None;
    }
    let lexicon = d.join("lexicon.txt");
    Some(VitsTools {
        exe: exe.to_path_buf(),
        model,
        tokens,
        lexicon: lexicon.is_file().then_some(lexicon),
    })
}

/// 查找 VITS 渲染组件:候选 `voice_data/vits_melo` 本身及其一层子目录（实际模型在解压子目录内）。
pub fn locate_vits(app: &AppHandle) -> Option<VitsTools> {
    let exe = sherpa_exe(app)?;
    let mut dirs = Vec::new();
    for root in voice_data_roots() {
        let base = root.join("vits_melo");
        dirs.push(base.clone());
        if let Ok(rd) = std::fs::read_dir(&base) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    dirs.push(p);
                }
            }
        }
    }
    dirs.into_iter().find_map(|d| vits_from_dir(&exe, &d))
}

/// Kokoro 说话人数上限（multi-lang v1_0 实测 53 个,有效 sid 0..52;官方 speaker map 到 52 为止,
/// 若换 multi-lang v1_1(103 个)再上调此值。渲染/试听台仅暴露前 10 个“音色序号”,见 voices.rs::KOKORO_RENDER_VOICES）。
pub const KOKORO_SID_MAX: i64 = 53;

/// Kokoro v1.0 中文发音人区间:官方 speaker map 中 45..52 为 Mandarin(zf_xiaobei/xiaoni/xiaoxiao/xiaoyi、
/// zm_yunjian/yunxi/yunxia/yunyang),共 8 个;0..27 为英/美音,其余为法/意/日/葡等。
const KOKORO_ZH_SID_BASE: i64 = 45;
pub(crate) const KOKORO_ZH_VOICE_COUNT: i64 = 8;

/// 把前端 0 基“音色序号”折算为 Kokoro 模型真实 sid:zh → 45..52(中文发音人),
/// 修正此前用美式英语音色(sid 0..9)念中文导致的缺字/乱语/读不完整;en 等原样返回。
/// zh 仅 8 个音色,序号按 8 取模回绕(请求 0..9 → 落 45..52)。
pub fn resolve_kokoro_sid(lang: &str, idx: i64) -> i64 {
    if lang == "zh" {
        KOKORO_ZH_SID_BASE + idx.rem_euclid(KOKORO_ZH_VOICE_COUNT)
    } else {
        idx
    }
}

/// Kokoro 渲染组件（共享 exe + 模型目录内文件;齐全才构造）。
#[derive(Debug, Clone)]
pub struct KokoroTools {
    pub exe: PathBuf,
    pub model: PathBuf,
    pub voices: PathBuf,
    pub tokens: PathBuf,
    pub data_dir: PathBuf,
    pub lexicons: Vec<PathBuf>,
}

impl KokoroTools {
    /// 组装单次合成命令行参数（实测确认:`--kokoro-model/voices/tokens/data-dir/lexicon(多文件逗号接)` +
    /// `--kokoro-lang=en|zh` + `--sid` + `--kokoro-length-scale`(越大越慢) + 尾参文本）。
    /// `--kokoro-dict-dir` 实测标注“Not used”,不传。
    fn args_for(&self, text: &str, sid: i64, length_scale: f32, lang: &str, out: &Path) -> Vec<String> {
        let lex = self
            .lexicons
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(",");
        vec![
            "--num-threads=2".to_string(),
            format!("--kokoro-model={}", self.model.display()),
            format!("--kokoro-voices={}", self.voices.display()),
            format!("--kokoro-tokens={}", self.tokens.display()),
            format!("--kokoro-data-dir={}", self.data_dir.display()),
            format!("--kokoro-lexicon={lex}"),
            format!("--kokoro-lang={lang}"),
            format!("--sid={sid}"),
            format!("--kokoro-length-scale={length_scale}"),
            format!("--output-filename={}", out.display()),
            text.to_string(),
        ]
    }
}

/// 某目录是否为齐全的 Kokoro multi-lang 组件根（model/voices/tokens/espeak-ng-data + 至少一份 lexicon）。
pub(crate) fn kokoro_from_dir(exe: &Path, d: &Path) -> Option<KokoroTools> {
    let model = d.join("model.onnx");
    let voices = d.join("voices.bin");
    let tokens = d.join("tokens.txt");
    let data_dir = d.join("espeak-ng-data");
    if !(model.is_file() && voices.is_file() && tokens.is_file() && data_dir.is_dir()) {
        return None;
    }
    let lexicons: Vec<PathBuf> = ["lexicon-us-en.txt", "lexicon-gb-en.txt", "lexicon-zh.txt"]
        .iter()
        .map(|f| d.join(f))
        .filter(|p| p.is_file())
        .collect();
    if lexicons.is_empty() {
        return None;
    }
    Some(KokoroTools {
        exe: exe.to_path_buf(),
        model,
        voices,
        tokens,
        data_dir,
        lexicons,
    })
}

/// 查找 Kokoro 渲染组件:候选 `voice_data` 下以 `kokoro` 开头的目录（实际解压为 kokoro-multi-lang-v1_0）。
pub fn locate_kokoro(app: &AppHandle) -> Option<KokoroTools> {
    let exe = sherpa_exe(app)?;
    let mut dirs = Vec::new();
    for root in voice_data_roots() {
        dirs.push(root.join("kokoro-multi-lang-v1_0"));
        if let Ok(rd) = std::fs::read_dir(&root) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir()
                    && p
                        .file_name()
                        .and_then(|s| s.to_str())
                        .is_some_and(|n| n.starts_with("kokoro"))
                {
                    dirs.push(p);
                }
            }
        }
    }
    dirs.into_iter().find_map(|d| kokoro_from_dir(&exe, &d))
}

/// FNV-1a 64 位哈希（前端未传合法 key 时,用文本短哈希兜底命名缓存）。
fn short_hash(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_1000_0000_01b3);
    }
    format!("{h:016x}")
}

/// 组装合成缓存文件名 `<key>@<sid>-s<语速>-h<文本指纹>.wav`。
/// key 为合法 `<表>_<id>` 直接用,否则用文本短哈希兜底;末尾附语速与(净化后)文本指纹:
/// 同 key 不同语速/文本各自独立,改词义或净化规则自动失效,杜绝脏缓存与跨语速串音。
pub fn cache_file_name(key: Option<&str>, text: &str, sid: i64, speed: f32) -> String {
    let base = match key {
        Some(k) if valid_key(k) => k.to_string(),
        _ => format!("t_{}", short_hash(text)),
    };
    let full = short_hash(text);
    let h = &full[..8];
    format!("{base}{SID_SEP}{sid}-s{speed:.2}-h{h}.wav")
}

/// 德语发音校正映射（音色 6 = 内部 sid=5 基线；只改合成文本，不改词库词面）。
/// 每条均经本地 Supertonic `--lang=de --sid=5` 重合成，并由 Kroko DE + Whisper(base, de)
/// 两套独立离线 ASR 比对确认 CER 下降后收录；未收录的词不做改动。
/// 文本变化会通过 synth_cache_name 自动使对应词的旧 @5 缓存失效，实现定向重渲染。
pub const DE_PRONUNCIATION_MAP: &[(&str, &str)] = &[
    ("Airbus", "Air-Bus"),
    ("Bad", "Bahd"),
    ("Bestseller", "Best-Seller"),
    ("Bosheit", "Boßheit"),
    ("Buggy", "Bagi"),
    ("Café", "Cafe"),
    ("Caféteria", "Cafeteria"),
    ("Chipkarte", "Tschipkarte"),
    ("Coiffeur", "Koffeur"),
    ("Couch", "Kautsch"),
    ("Couvert", "Kovert"),
    ("Diskothek", "Dis-co-thek"),
    ("E-Mail-Anhang", "Email-Anhang"),
    ("Endorphin", "Endor-phin"),
    ("Exil", "Exiil"),
    ("Fan", "Faan"),
    ("Flyer", "Fly-er"),
    ("Hotelübernachtung", "Hotel-Übernachtung"),
    ("Marketingabteilung", "Marketing Abteilung"),
    ("Mountainbiking", "Mountain-Biking"),
    ("Nordseeküste", "Nordsee-Küste"),
    ("Oldtimer", "Olt-Taimer"),
    ("Quelle", "Kwelle"),
    ("Refrain", "Re-frain"),
    ("Reisetrend", "Reise Trend"),
    ("Schadstoffemission", "Schadstoff Emission"),
    ("Schuh-Discounter", "Schuh-Discount-er"),
    ("Sandwich", "Sentwitsch"),
    ("Ski", "Schii"),
    ("St. Petersburg", "Sankt Petersburg"),
    ("Steak", "Stek"),
    ("Steward", "Stew-ard"),
    ("Taxifahrer", "Taksi-Fahrer"),
    ("Tatzeit", "Tat Zeit"),
    ("Teamregelung", "Team-Regelung"),
    ("User", "Yuser"),
    ("blendend", "blen-dend"),
    ("ca.", "circa"),
    ("ggf", "G G F"),
    ("klauen", "klau-en"),
    ("krächzen", "kräch-zen"),
    ("naiv", "Na-iiv"),
    ("powern", "Pauern"),
    ("quellen", "kwellen"),
    ("quer", "kwer"),
    ("skypen", "Skaipen"),
    ("surreal", "Sur-real"),
];

/// 德语文本前端：先查逐词发音校正表，再把 Supertonic unicode_indexer 不收录的
/// 拉丁重音字符（如 Café 的 é 会被错映射为西里尔字符 Cafиж）折为对应 ASCII 字母。
/// 德语自身变音符号 ä/ö/ü/ß 必须保留，不参与折叠。
pub fn de_pronunciation_text(raw: &str) -> String {
    let s = raw.trim();
    if let Some((_, mapped)) = DE_PRONUNCIATION_MAP.iter().find(|(w, _)| *w == s) {
        return (*mapped).to_string();
    }
    s.chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'á' | 'à' | 'â' => 'a',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'û' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            _ => c,
        })
        .collect()
}

/// 依语言把原文净化为待合成片段列表（en 按分号拆义项、zh 去空白并规整标点、de 应用发音校正表）。
/// 英文取 meaning_en,内含 IPA 音标(如 "fear [fɪə]",音标会被误读)与圆括号用法注释,先净化为纯词组;英文模型会截断多词输入,故按分号拆多段逐段合成。
/// 中文取 meaning_zh,含全角括号夹注(实测会被连德语词一并朗读),净化剔除;多义项「；」中文引擎不截断,保留为单片段形成自然停顿。德语词面本身无需净化。
/// 中文特殊处理：剔除括号夹注后若正文已无汉字(如「iPod（苹果音乐播放器）」只剩拉丁),回落到「保留括号内中文」的版本;
/// 若通篇均无汉字可念(纯标点/纯拉丁,如「……」),返回空片段——渲染计划据此剔除该词、不计入未渲染(避免永久卡在"未渲染")。
pub fn synth_segments(lang: &str, raw: &str) -> Vec<String> {
    let raw = raw.trim();
    match lang {
        "de" => vec![de_pronunciation_text(raw)],
        "en" => {
            let segs = clean_en_segments(raw);
            if segs.is_empty() { vec![raw.to_string()] } else { segs }
        }
        "zh" => {
            let cleaned = clean_zh_text(raw);
            if has_cjk(&cleaned) {
                vec![cleaned]
            } else {
                // 兜底1：净化剔除夹注后已无汉字,回落到保留括号内中文的版本(如 iPod（苹果音乐播放器）→ 苹果音乐播放器)。
                let cjk = extract_cjk(raw);
                // 兜底2：通篇无汉字可念(纯标点/纯拉丁)→空片段,供渲染计划剔除该词、不计入未渲染。
                if cjk.is_empty() { Vec::new() } else { vec![cjk] }
            }
        }
        _ => vec![raw.to_string()],
    }
}

/// 合成缓存文件名（与 synthesize_word 落盘同规则）：批量渲染据此判断“是否已渲染”,必须与命令端逐字节一致。
pub fn synth_cache_name(key: Option<&str>, lang: &str, raw: &str, sid: i64, speed: f32) -> String {
    let joined = synth_segments(lang, raw).join(", ");
    cache_file_name(key, &joined, sid, speed)
}

/// 剔除半/全角尖括号、圆括号、方括号内的内容（IPA 音标、用法/变格注释等），返回保留文本。
/// `skip` 为当前括号嵌套深度;若开括号未闭合,其后内容会被整段吞掉——调用方需按需回落原文。
/// 覆盖 `[ ] ( )` 与全角 `（ ） 【 】 ［ ］`（中文释义常用全角括号夹注德语原形/变格说明）。
fn strip_bracketed(raw: &str) -> String {
    let mut kept = String::new();
    let mut skip = 0usize;
    for c in raw.chars() {
        match c {
            '[' | '(' | '\u{ff08}' | '\u{3010}' | '\u{ff3b}' => skip += 1, // （ ［ 【
            ']' | ')' | '\u{ff09}' | '\u{3011}' | '\u{ff3d}' => skip = skip.saturating_sub(1), // ） ］ 】
            _ if skip == 0 => kept.push(c),
            _ => {}
        }
    }
    kept
}

/// 英文合成文本拆分：`meaning_en` 形如 `consideration [kənˌsɪdəˈreɪʃn]; regard [rɪˈɡɑːd]`、
/// `to answer [tuː ˈɑːnsə]`、`flown [fləʊn] (past participle of fliegen)`。
/// 方括号内为 IPA 音标、圆括号内为用法注释，直接送 TTS 会被逐符号误读，故剔除二者仅保留单词/词组本体。
/// 因 Supertonic 英文模型对多词输入会截断尾词，这里按义项分隔符把多个义项拆成**独立片段**，
/// 由调用方逐段单独合成再拼接，确保每个义项都完整发音。半角 `;` 与全角 `；`(U+FF1B) 都认，
/// 防数据手滑混入中文分号导致多词落到单段而被截断。
fn clean_en_segments(raw: &str) -> Vec<String> {
    strip_bracketed(raw)
        .split([';', '\u{ff1b}']) // 半角 ; 与全角 ；均作义项分隔
        .map(|seg| seg.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|seg| !seg.is_empty())
        .collect()
}

/// 中文合成文本净化：`meaning_zh` 形如 `德国的；德语的（deutsch 的变格形式）`、`到；在；太`。
/// 全角括号内为夹注(德语原形/变格说明)，实测 VITS 与 Kokoro 都会把「（deutsch 的变格形式）」连同德语词
/// 一并朗读(实测时长近乎翻倍)，必须剔除；多义项以 `；`/`;` 分隔,中文引擎均能完整朗读且无截断
/// (实测「到；在；太」三段全出),故保留分隔符形成自然停顿,不拆段。
/// 额外规整：顿号「、」→逗号「，」——实测 VITS 下顿号停顿(1.46s)短于逗号(1.86s),换逗号并列停顿更清晰;
/// Kokoro 无差异。中文无词间空格,空白一律移除(避免多余停顿)。
/// 另剔裸拉丁字母：夹注剥除后仍可能残留裸德/英语 token(如「做；干；Es tut mir leid」去空格成「Estutmirleid」),
/// espeak-ng 'zh' 无法音素化而静音→句中外语空白(听感「读不完整」),故一并剔除,并顺带吞掉其遗留的悬挂/重复分隔符。
fn clean_zh_text(raw: &str) -> String {
    let is_sep = |c: char| matches!(c, '\u{ff1b}' | ';' | '\u{ff0c}' | ','); // 并列分隔符(不含。，不影响句号)
    let mut out = String::new();
    let mut pending_sep: Option<char> = None; // 暂存分隔符,仅在其后确有正文时才落地(自动合并连续/吞掉悬挂分号)
    let mut has_body = false;
    for c in strip_bracketed(raw).chars() {
        if c.is_ascii_alphabetic() || c.is_whitespace() {
            continue; // 裸拉丁 token(espeak zh 无法发音→句中静音)与词间空格一并剔除
        }
        let norm = if c == '\u{3001}' { '\u{ff0c}' } else { c }; // 、(U+3001) → ，(U+FF0C)
        if is_sep(norm) {
            if has_body && pending_sep.is_none() {
                pending_sep = Some(norm);
            }
        } else {
            if let Some(s) = pending_sep.take() {
                out.push(s);
            }
            out.push(norm);
            has_body = true;
        }
    }
    out
}

/// 文本是否含汉字（CJK 统一表意文字基本区 + 扩展 A）。
fn has_cjk(s: &str) -> bool {
    s.chars().any(|c| matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF))
}

/// 仅保留原文中的汉字（丢弃拉丁/标点/空白/括号），供「净化后无汉字」的中文兜底：
/// 如「iPod（苹果音乐播放器）」→「苹果音乐播放器」、「（引导从句）……」→「引导从句」。
fn extract_cjk(raw: &str) -> String {
    raw.chars()
        .filter(|c| matches!(*c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF))
        .collect()
}

/// 定位 wav 内 'data' 块：返回 (data 块 ID 偏移, PCM 起始偏移, PCM 字节数)。非合法 RIFF/WAVE 返回 None。
fn wav_data(clip: &[u8]) -> Option<(usize, usize, usize)> {
    if clip.len() < 12 || &clip[0..4] != b"RIFF" || &clip[8..12] != b"WAVE" {
        return None;
    }
    let mut i = 12usize;
    while i + 8 <= clip.len() {
        let id = &clip[i..i + 4];
        let size = u32::from_le_bytes(clip[i + 4..i + 8].try_into().ok()?) as usize;
        if id == b"data" {
            let start = i + 8;
            let len = size.min(clip.len().saturating_sub(start));
            return Some((i, start, len));
        }
        i += 8 + size + (size & 1); // 块按偶数字节对齐
    }
    None
}

/// 读取 wav 的 fmt 块关键参数 (声道数, 采样率, 位深),供拼接前的格式一致性校验。
/// fmt 块数据起点后:channels=u16@+2、sample_rate=u32@+4、bits_per_sample=u16@+14。
/// 非合法 RIFF/WAVE/fmt 返回 None。
fn wav_fmt(clip: &[u8]) -> Option<(u16, u32, u16)> {
    if clip.len() < 12 || &clip[0..4] != b"RIFF" || &clip[8..12] != b"WAVE" {
        return None;
    }
    let mut i = 12usize;
    while i + 8 <= clip.len() {
        let id = &clip[i..i + 4];
        let size = u32::from_le_bytes(clip[i + 4..i + 8].try_into().ok()?) as usize;
        if id == b"fmt " {
            let d = i + 8;
            let channels = u16::from_le_bytes(clip.get(d + 2..d + 4)?.try_into().ok()?);
            let rate = u32::from_le_bytes(clip.get(d + 4..d + 8)?.try_into().ok()?);
            let bits = u16::from_le_bytes(clip.get(d + 14..d + 16)?.try_into().ok()?);
            return Some((channels, rate, bits));
        }
        i += 8 + size + (size & 1);
    }
    None
}

/// 拼接同引擎格式的多段 wav：保留首段头部，依序追加各段 PCM，回写 data 与 RIFF 尺寸。
/// 单段直接透传；任一段非合法 wav 返回 None（调用方兜底降级）。
fn concat_wavs(clips: &[Vec<u8>]) -> Option<Vec<u8>> {
    if clips.is_empty() {
        return None;
    }
    if clips.len() == 1 {
        return Some(clips[0].clone());
    }
    let first = &clips[0];
    // 跨格式护栏:常驻 FFI 与子进程混用时,若 fmt(声道/采样率/位深)不一致则拒绝拼接
    // (返回 None→上层降级),避免把不同率的 PCM 硬拼成一段导致时长/音调错乱(修 A)。
    let base_fmt = wav_fmt(first)?;
    for c in &clips[1..] {
        if wav_fmt(c)? != base_fmt {
            return None;
        }
    }
    let (id_off, pcm_start, pcm_len) = wav_data(first)?;
    let mut out = first.get(0..pcm_start)?.to_vec(); // 含至 data 块头（其尺寸稍后回写）
    let mut total = pcm_len;
    out.extend_from_slice(first.get(pcm_start..pcm_start + pcm_len)?);
    for c in &clips[1..] {
        let (_, s, l) = wav_data(c)?;
        out.extend_from_slice(c.get(s..s + l)?);
        if l % 2 == 1 {
            out.push(0); // 补齐偶数字节保持对齐（PCM 一般为偶数，稳妥兜底）
        }
        total += l;
    }
    let size_off = id_off + 4;
    let riff_size = (out.len() - 8) as u32;
    out.get_mut(size_off..size_off + 4)?
        .copy_from_slice(&(total as u32).to_le_bytes());
    out.get_mut(4..8)?.copy_from_slice(&riff_size.to_le_bytes());
    Some(out)
}

/// 各引擎合成结果统一补齐的**最小起音留白**(毫秒)。
/// 动机:WebView2 的 `new Audio(dataURL).play()` 存在启动延迟(叠加 24kHz→设备采样率重采样群延迟),
/// 实测 Kokoro 英文输出原生仅 ~55–90ms 起音静音,首辅音(s/ch/st 等清音)会被启动延迟吃掉→听感“词首缺音”;
/// 而 Supertonic 德语自带 ~320–490ms 留白故无恙。把各引擎起音留白抬到此下限即消除词首截断。
/// 取 400ms：实测 en 补 200ms 仍听感“词首音节消失”、而 de 自带 ~325–490ms 无恙,
/// 说明 WebView2 播放启动延迟落在 200–325ms 区间。抬到 400ms 进入“德语已验证安全区”,
/// 既盖住启动延迟又不致短词拖拍(德语 450ms 可接受)。
const MIN_LEAD_MS: u32 = 400;

/// 若首个有声帧之前的静音短于 `min_lead_ms`,则在 PCM 头部补零样点抬到该下限,并回写 data/RIFF 尺寸。
/// 仅处理本管线恒定的 16-bit PCM;头不合法/已达下限/位深非 16 均原样返回(绝不臆造坏音频)。
fn pad_leading_silence(wav: Vec<u8>, min_lead_ms: u32) -> Vec<u8> {
    let Some((id_off, pcm_start, pcm_len)) = wav_data(&wav) else {
        return wav;
    };
    let Some((channels, rate, bits)) = wav_fmt(&wav) else {
        return wav;
    };
    if rate == 0 || channels == 0 || bits != 16 {
        return wav;
    }
    let bytes_per_frame = channels as usize * 2;
    let n_frames = pcm_len / bytes_per_frame;
    // 扫描首个“任一声道幅值超阈”的帧,得现有起音静音帧数(16-bit 小端)。
    let is_loud = |f: usize| -> bool {
        let base = pcm_start + f * bytes_per_frame;
        (0..channels as usize).any(|ch| {
            let o = base + ch * 2;
            wav.get(o..o + 2).is_some_and(|b| i16::from_le_bytes([b[0], b[1]]).abs() > 1500)
        })
    };
    let lead_frames = (0..n_frames).find(|&f| is_loud(f)).unwrap_or(n_frames);
    let lead_ms = lead_frames as u64 * 1000 / rate as u64;
    if lead_ms >= min_lead_ms as u64 {
        return wav; // 起音留白已足够(如 Supertonic 德语),不动
    }
    let pad_frames = (min_lead_ms as u64 * rate as u64 / 1000) as usize - lead_frames;
    let pad_bytes = pad_frames * bytes_per_frame;
    let mut out = Vec::with_capacity(wav.len() + pad_bytes);
    out.extend_from_slice(&wav[..pcm_start]); // 头部(含 data 块 id,size 稍后回写)
    out.resize(pcm_start + pad_bytes, 0u8); // 补前导静音(零)
    out.extend_from_slice(&wav[pcm_start..]); // 原 PCM(含可能的尾块)
    let new_pcm_len = (pcm_len + pad_bytes) as u32;
    out[id_off + 4..id_off + 8].copy_from_slice(&new_pcm_len.to_le_bytes());
    let riff_size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&riff_size.to_le_bytes());
    out
}

/// 统一目标峰值(响度归一化用):略低于满幅 32767,留 ~2dB 余量避免重采样/播放削波。
const TARGET_PEAK: i32 = 26000;

/// 把合成结果按峰值归一到 `target_peak` 附近:修正 Kokoro 各音色响度悬殊
/// (实测 sid7 峰值仅 ~8000、其余 ~13000–21000,相差 3–4 倍),使轻音色的弱起音不再跌到听阈以下。
/// 仅处理 16-bit PCM;纯静音/头不合法原样返回。峰值高于目标时会衰减到目标(避免削波)。
fn normalize_peak(wav: Vec<u8>, target_peak: i32) -> Vec<u8> {
    let Some((_, pcm_start, pcm_len)) = wav_data(&wav) else {
        return wav;
    };
    let Some((_channels, _rate, bits)) = wav_fmt(&wav) else {
        return wav;
    };
    if bits != 16 {
        return wav;
    }
    let n = pcm_len / 2;
    let mut peak: i32 = 0;
    for i in 0..n {
        let o = pcm_start + i * 2;
        let v = i16::from_le_bytes([wav[o], wav[o + 1]]) as i32;
        let a = if v < 0 { -v } else { v };
        if a > peak {
            peak = a;
        }
    }
    if peak == 0 {
        return wav; // 纯静音,不动
    }
    let gain = target_peak as f32 / peak as f32;
    let mut out = wav;
    for i in 0..n {
        let o = pcm_start + i * 2;
        let v = i16::from_le_bytes([out[o], out[o + 1]]) as f32;
        let s = (v * gain).clamp(-32768.0, 32767.0).round() as i16;
        let b = s.to_le_bytes();
        out[o] = b[0];
        out[o + 1] = b[1];
    }
    out
}

/// 落盘/返回前的统一收尾:响度归一 + 起音留白下限。命令与批量渲染均经此,保证试听/日常同口径。
fn finalize_synth_wav(wav: Vec<u8>) -> Vec<u8> {
    let wav = normalize_peak(wav, TARGET_PEAK);
    pad_leading_silence(wav, MIN_LEAD_MS)
}

/// 运行期合成一段音频：缓存优先命中直接读;未命中跑子进程合成 → 落缓存 → base64 返回。
/// `lang` ∈ de|en|zh（缺省 de）;`engine` ∈ supertonic|kokoro|vits（缺省 supertonic）。
/// 支持矩阵：Supertonic→de/en、VITS(MeloTTS)→zh;其余组合（Kokoro 待模型落地接入）一律 Ok(None),由前端降级。
/// 参数非法返回 Err;组件缺失/进程失败/写盘失败返回 Ok(None)（前端降级,绝不断音）。
#[tauri::command]
pub async fn synthesize_word(
    app: AppHandle,
    key: Option<String>,
    text: String,
    sid: i64,
    speed: Option<f32>,
    lang: Option<String>,
    engine: Option<String>,
) -> Result<Option<VoiceAudio>, String> {
    // 交互播放:同步渲染较重(常驻 generate + 首词模型加载),放 spawn_blocking 线程池,
    // 避免在 Tauri 主线程执行时阻塞 webview(点词时整窗冻结)。真正逻辑在 synthesize_word_impl。
    tauri::async_runtime::spawn_blocking(move || {
        // —— 纠正发音覆盖层优先（阶段44）：管理员代本词上传过音频就直接用,与引擎/音色/语速偏好无关 ——
        // 只在本命令（交互播放）里判定,不写进 synthesize_word_impl:批量渲染也调那个实现,
        // 若让覆盖层抢先返回,用户音频会被当成引擎缓存写进 `voices/<lang>/<engine>/`,
        // 「恢复默认发音」之后就会残留一份纠正音的副本。
        let lang = lang.unwrap_or_else(|| "de".to_string());
        if let Some(path) = key
            .as_deref()
            .filter(|k| valid_key(k))
            .and_then(|k| find_word_override(&audio_dirs(&app), &lang, k))
            && let Ok(bytes) = std::fs::read(&path)
        {
            return Ok(Some(VoiceAudio {
                engine: "override".to_string(),
                mime: mime_of(&path).to_string(),
                data: b64(&bytes),
            }));
        }
        synthesize_word_impl(app, key, text, sid, speed, Some(lang), engine)
    })
    .await
    .map_err(|e| format!("synth 任务调度失败: {e}"))?
}

/// 同步合成实现:缓存优先→常驻/子进程逐段渲染→拼接→落缓存。
/// 供命令(spawn_blocking)与批量渲染后台线程直接同步调用。
/// 注：纠正发音覆盖层**不在本函数**判定（它属于交互播放）,批量渲染因此只生产引擎本体音频。
pub(crate) fn synthesize_word_impl(
    app: AppHandle,
    key: Option<String>,
    text: String,
    sid: i64,
    speed: Option<f32>,
    lang: Option<String>,
    engine: Option<String>,
) -> Result<Option<VoiceAudio>, String> {
    let lang = lang.unwrap_or_else(|| "de".to_string());
    let engine = engine.unwrap_or_else(|| "supertonic".to_string());
    // 支持矩阵 → 说话人上限;未落地的引擎/语言组合直接降级,交由前端回落。
    let sid_max = match (engine.as_str(), lang.as_str()) {
        ("supertonic", "de" | "en") => N_SID,
        ("vits", "zh") => VITS_SID_MAX,
        ("kokoro", "en" | "zh") => KOKORO_SID_MAX,
        _ => return Ok(None),
    };
    // —— 校验 ——
    // 越界 sid(脏 localStorage / 跨引擎残留音色号)不硬失败:回落 0 号音色,仍由本引擎出音,
    // 避免整条降级到系统语音(修 C:en/zh 点词因存量越界 sid 报错)。
    let sid = if (0..sid_max).contains(&sid) {
        sid
    } else {
        log::warn!("{engine}/{lang} 越界 sid={sid}（应 0..{}），回落 0", sid_max - 1);
        0
    };
    // Kokoro 中文按模型真实中文发音人区间折算(45..52),修正此前用美式英语音色(sid 0..9)念中文的缺字/乱语;
    // 集中在文件名与渲染共用入口折算,与 voices.rs synth_cache_hit/get_render_overview 同规则,保证缓存命中一致。
    let sid = if engine == "kokoro" { resolve_kokoro_sid(&lang, sid) } else { sid };
    // 依语言净化 + 分段(与批量渲染 synth_cache_name 共用同一规则,确保缓存文件名逐字节一致)。
    let segments = synth_segments(&lang, &text);
    let joined = segments.join(", ");
    if joined.trim().is_empty() {
        return Err("合成文本为空".to_string());
    }
    if joined.chars().count() > TEXT_MAX_CHARS {
        return Err(format!("合成文本过长（>{} 字符）", TEXT_MAX_CHARS));
    }
    let speed = speed.unwrap_or(1.0).clamp(SPEED_MIN, SPEED_MAX);
    let fname = cache_file_name(key.as_deref(), &joined, sid, speed);

    // —— 缓存优先：遍历 audio_dirs 的 `<lang>/<engine>` 子目录（用户目录在前） ——
    for d in audio_dirs(&app) {
        let hit = d.join(&lang).join(&engine).join(&fname);
        if hit.is_file()
            && let Ok(bytes) = std::fs::read(&hit)
        {
            return Ok(Some(VoiceAudio {
                engine: engine.clone(),
                mime: mime_of(&hit).to_string(),
                data: b64(&bytes),
            }));
        }
    }

    // —— 未命中：按引擎定位渲染组件;缺失则优雅降级 ——
    let renderer = match engine.as_str() {
        "supertonic" => locate_supertonic(&app).map(Renderer::Supertonic),
        "vits" => locate_vits(&app).map(Renderer::Vits),
        "kokoro" => locate_kokoro(&app).map(Renderer::Kokoro),
        _ => None,
    };
    let Some(renderer) = renderer else {
        log::info!("未检测到 {engine} 组件（lang={lang}）：走降级链");
        return Ok(None);
    };
    let Some(out_dir) = user_voices_dir(&app).map(|d| d.join(&lang).join(&engine)) else {
        return Ok(None); // 无法定位项目内缓存目录,不写 C 盘,直接降级
    };
    let final_path = out_dir.join(&fname);

    static SEQ: AtomicU64 = AtomicU64::new(0);
    // 逐段(英文多义项)合成 → 收集 PCM → 拼接为单段音频(非英文/单段时 clips.len()==1,直接透传)。
    let mut clips: Vec<Vec<u8>> = Vec::with_capacity(segments.len());
    for seg in &segments {
        let tmp = std::env::temp_dir().join(format!(
            "yg_st_{}_{}.wav",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_file(&tmp);
        match renderer.render(seg, sid, speed, &tmp, &lang) {
            Ok(()) => match std::fs::read(&tmp) {
                Ok(bytes) => {
                    let _ = std::fs::remove_file(&tmp);
                    clips.push(bytes);
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(format!("读取合成结果失败: {e}"));
                }
            },
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                log::warn!("{engine} 合成失败({seg} sid{sid}): {e}");
                return Ok(None);
            }
        }
    }
    let wav = concat_wavs(&clips).ok_or_else(|| "拼接合成音频失败".to_string())?;
    // 统一收尾:响度归一(修音色忽大忽小、轻音色弱起音听不见)+ 起音留白下限(修词首被播放启动延迟截断)。
    let wav = finalize_synth_wav(wav);
    if std::fs::create_dir_all(&out_dir).is_ok() {
        // 落缓存(失败则直接用内存音频返回,不阻断播放)
        if std::fs::write(&final_path, &wav).is_err() {
            log::warn!("写入缓存失败: {}", final_path.display());
        }
    }
    Ok(Some(VoiceAudio {
        engine,
        mime: "audio/wav".to_string(),
        data: b64(&wav),
    }))
}

/// 引擎分发器：把「用哪套组件 + 如何拼参数」收敛到一个 render 入口。
enum Renderer {
    Supertonic(SupertonicTools),
    Vits(VitsTools),
    Kokoro(KokoroTools),
}

impl Renderer {
    fn render(&self, text: &str, sid: i64, speed: f32, out: &Path, lang: &str) -> Result<(), String> {
        match self {
            Renderer::Supertonic(t) => {
                // 常驻引擎优先:命中即写出 wav 字节,免去本段冷加载模型;
                // 传 lang(与下方子进程 args_for 同值)经 extra 下发,修此前常驻不传 lang 致德语按 en 默认发音漂移。
                // 缺库/引擎异常等一律 None,原样回落子进程(仅增强,不改分段/拼接语义)。
                if let Some(bytes) = crate::sherpa_ffi::render_supertonic(t, text, sid, speed, lang)
                    && std::fs::write(out, &bytes).is_ok()
                {
                    return Ok(());
                }
                let args = t.args_for(text, sid, speed, out, lang);
                run_child(&t.exe, &args, out, "Supertonic")
            }
            Renderer::Vits(t) => {
                // 常驻优先:命中即写出 wav 字节,免本段冷加载模型;失败一律 None 回落子进程。
                if let Some(bytes) = crate::sherpa_ffi::render_vits(t, text, sid, speed)
                    && std::fs::write(out, &bytes).is_ok()
                {
                    return Ok(());
                }
                // VITS 用 length-scale(越大越慢),故取 speed 的倒数折算。
                let length_scale = 1.0 / speed;
                let args = t.args_for(text, sid, length_scale, out);
                run_child(&t.exe, &args, out, "VITS")
            }
            Renderer::Kokoro(t) => {
                // 常驻优先:命中即写出 wav 字节,免本段冷加载模型;失败一律 None 回落子进程。
                if let Some(bytes) = crate::sherpa_ffi::render_kokoro(t, text, sid, speed, lang)
                    && std::fs::write(out, &bytes).is_ok()
                {
                    return Ok(());
                }
                let length_scale = 1.0 / speed;
                let args = t.args_for(text, sid, length_scale, lang, out);
                run_child(&t.exe, &args, out, "Kokoro")
            }
        }
    }
}

/// 通用子进程合成：跑 sherpa-onnx-offline-tts.exe(命令由具体引擎拼好)写 wav 到 out（词走尾参,各语种单句无转义顾虑）。
fn run_child(exe: &Path, args: &[String], out: &Path, label: &str) -> Result<(), String> {
    let child = std::process::Command::new(exe)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("启动 {label} 失败: {e}"))?;
    let out_ok = child
        .wait_with_output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !out_ok || !out.is_file() {
        return Err("合成进程未成功产出 wav".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "yg_st_{tag}_{}_{:?}_{:?}",
            std::process::id(),
            std::thread::current().id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn resolve_kokoro_sid_maps_zh_to_mandarin_range() {
        // zh:0..9 → 45..52(官方 v1.0 中文发音人 8 个,超出按 8 取模回绕);en 原样返回。
        assert_eq!(resolve_kokoro_sid("zh", 0), 45);
        assert_eq!(resolve_kokoro_sid("zh", 7), 52);
        assert_eq!(resolve_kokoro_sid("zh", 8), 45, "第 9 个序号应回绕到 45");
        assert_eq!(resolve_kokoro_sid("zh", 9), 46);
        assert_eq!(resolve_kokoro_sid("en", 3), 3, "en 不动");
        // 折算后必须始终落在模型有效区间 [0, KOKORO_SID_MAX)。
        for i in 0..30 {
            assert!((0..KOKORO_SID_MAX).contains(&resolve_kokoro_sid("zh", i)), "zh 折算越界 i={i}");
        }
    }

    #[test]
    fn clean_zh_text_strips_bare_latin_and_dangling_separators() {
        // 裸德语 token 剔除 + 吞掉其悬挂分号(修 verb_223「做；干；Es tut mir leid」句中外语静音)
        assert_eq!(clean_zh_text("做；干；Es tut mir leid（对不起）"), "做；干");
        // 拉丁夹在中文里也剔除,仅留中文
        assert_eq!(clean_zh_text("CD光盘"), "光盘");
        // 去括号后只剩拉丁 → 空(交由 synth_segments 走 extract_cjk 兜底取括号内中文)
        assert_eq!(clean_zh_text("iPod（苹果音乐播放器）"), "");
        assert_eq!(synth_segments("zh", "iPod（苹果音乐播放器）"), vec!["苹果音乐播放器".to_string()]);
        // 正常多义项与顿号规整不受影响(不产生悬挂/重复合并副作用)
        assert_eq!(clean_zh_text("到；在；太"), "到；在；太");
        assert_eq!(clean_zh_text("德国的、德语的"), "德国的，德语的");
    }

    #[test]
    fn cache_file_name_uses_key_when_valid_else_text_hash() {
        // 合法 key → 前缀直接用;末尾附语速与文本指纹(同 key 不同语速/文本各自独立)
        let f = cache_file_name(Some("noun_42"), "Apfel", 3, 1.0);
        assert!(f.starts_with("noun_42@3-s1.00-h"), "应含 key+sid+语速+文本指纹: {f}");
        assert!(f.ends_with(".wav"));
        // 非法/缺失 key → 文本短哈希兜底前缀(同文本同 sid 同语速稳定,不同 sid 不同名)
        let a = cache_file_name(None, "Apfel", 0, 1.0);
        let b = cache_file_name(None, "Apfel", 0, 1.0);
        let c = cache_file_name(None, "Apfel", 1, 1.0);
        assert_eq!(a, b, "同文本同 sid 同语速应得同一缓存名");
        assert_ne!(a, c, "sid 不同应得不同缓存名");
        assert!(a.starts_with("t_") && a.contains("@0-s1.00-h"));
        // 语速不同 → 不同缓存名(修 Bug1:语速不再与正常朗读共用同一文件)
        assert_ne!(
            cache_file_name(Some("noun_42"), "Apfel", 3, 1.0),
            cache_file_name(Some("noun_42"), "Apfel", 3, 0.7),
            "语速不同应得不同缓存名"
        );
        // 文本不同 → 不同缓存名(修 Issue3:改词义/净化规则自动失效,不读脏缓存)
        assert_ne!(
            cache_file_name(Some("noun_42"), "Apfel", 3, 1.0),
            cache_file_name(Some("noun_42"), "Apfelbaum", 3, 1.0),
            "文本不同应得不同缓存名"
        );
        // 非法 key(目录穿越)也走兜底,绝不把原始串拼进文件名
        assert!(cache_file_name(Some("../etc/x"), "Apfel", 0, 1.0).starts_with("t_"));
    }

    #[test]
    fn synth_cache_name_matches_command_side_cleaning() {
        // 批量渲染判据(synth_cache_name,传原始 DB 文本)须与命令端(synthesize_word 净化后 joined 落盘)一致
        // en:含 IPA 括号,净化后 joined 去掉音标;zh:全角括号夹注被剔除
        let en_raw = "doctor [\u{02c8}d\u{0252}kt\u{0259}]";
        assert_eq!(
            synth_cache_name(Some("noun_1"), "en", en_raw, 0, 1.0),
            cache_file_name(Some("noun_1"), &clean_en_segments(en_raw).join(", "), 0, 1.0),
            "en 缓存名须基于净化分段"
        );
        let zh_raw = "苹果（水果）";
        assert_eq!(
            synth_cache_name(Some("noun_2"), "zh", zh_raw, 0, 1.0),
            cache_file_name(Some("noun_2"), &clean_zh_text(zh_raw), 0, 1.0),
            "zh 缓存名须基于净化文本"
        );
    }

    #[test]
    fn clean_en_segments_strips_ipa_and_splits_senses() {
        // 单个词：剔除方括号 IPA
        assert_eq!(
            clean_en_segments("doctor [\u{02c8}d\u{0252}kt\u{0259}]"),
            vec!["doctor".to_string()]
        );
        // 动词不定式保留 to（单片段内部空格保留）
        assert_eq!(
            clean_en_segments("to answer [tu\u{02d0} \u{02c8}\u{0251}\u{026e}s\u{0259}]"),
            vec!["to answer".to_string()]
        );
        // 多词专名：保留为一整个短语
        assert_eq!(
            clean_en_segments("Dominican Republic [d\u{0259}\u{02c8}m\u{026a}n\u{026a}k\u{0259}n]"),
            vec!["Dominican Republic".to_string()]
        );
        // 多个义项分号分隔 → 拆成独立片段（供逐段合成再拼接）
        assert_eq!(
            clean_en_segments("consideration [k\u{0259}n]; regard [r\u{026a}\u{02c8}\u{0261}\u{0251}\u{02d0}d]"),
            vec!["consideration".to_string(), "regard".to_string()]
        );
        assert_eq!(
            clean_en_segments("big [b\u{026a}\u{0261}]; large [l\u{0251}\u{02d0}d\u{0292}]"),
            vec!["big".to_string(), "large".to_string()]
        );
        // 圆括号用法注释一并剔除
        assert_eq!(
            clean_en_segments("flown [fl\u{0259}\u{028a}n] (past participle of fliegen)"),
            vec!["flown".to_string()]
        );
        // 已无音标的纯文本不受影响
        assert_eq!(clean_en_segments("Bahamas"), vec!["Bahamas".to_string()]);
        // 全角中文分号「；」与半角「;」混用也都能拆段(防数据手滑混入中文分号)
        assert_eq!(
            clean_en_segments("to answer; regard； consent [kənˈsent]"),
            vec!["to answer".to_string(), "regard".to_string(), "consent".to_string()]
        );
    }

    #[test]
    fn clean_zh_text_strips_fullwidth_annotations() {
        // 全角括号夹注（含内嵌德语词与全角逗号）整体剔除，多义项「；」保留
        assert_eq!(
            clean_zh_text("德国的；德语的（deutsch 的变格形式）"),
            "德国的；德语的".to_string()
        );
        // 半角括号与方括号同样剔除
        assert_eq!(clean_zh_text("好的(gut 的变格) [note]"), "好的".to_string());
        // 多义项分号(全角/半角)不受影响,不拆段;多余空白移除
        assert_eq!(clean_zh_text("到；在；太"), "到；在；太".to_string());
        assert_eq!(clean_zh_text("美洲; 美国"), "美洲;美国".to_string());
        // 多余空白一律移除
        assert_eq!(clean_zh_text("  大的   ；  高的  "), "大的；高的".to_string());
        // 未闭合开括号：保留括号前的正文、丢弃悬空注释(整段空则由 synth_segments 兜底提取汉字/剔除)
        assert_eq!(clean_zh_text("错的（未闭合"), "错的".to_string());
        assert_eq!(clean_zh_text("（整段都在括号内"), "".to_string());
        // 顿号「、」→逗号「，」规整(括号外的并列顿号)
        assert_eq!(clean_zh_text("苹果、香蕉、橘子"), "苹果，香蕉，橘子".to_string());
    }

    #[test]
    fn synth_segments_zh_falls_back_to_bracketed_chinese_or_empty() {
        // 兜底1：净化剔除夹注后正文无汉字 → 回落保留括号内中文
        assert_eq!(
            synth_segments("zh", "iPod（苹果音乐播放器）"),
            vec!["苹果音乐播放器".to_string()]
        );
        assert_eq!(
            synth_segments("zh", "（引导从句）……"),
            vec!["引导从句".to_string()]
        );
        // 兜底2：通篇无汉字可念(纯标点/纯拉丁) → 空片段,供渲染计划剔除
        assert!(synth_segments("zh", "……").is_empty());
        assert!(synth_segments("zh", "ABC").is_empty());
        // 正常含汉字 → 净化文本(与旧行为一致)
        assert_eq!(synth_segments("zh", "苹果（水果）"), vec!["苹果".to_string()]);
        assert_eq!(
            synth_segments("zh", "德国的；德语的（deutsch 的变格形式）"),
            vec!["德国的；德语的".to_string()]
        );
    }

    /// 构造规范 44 字节头的单声道 16bit PCM wav（仅用于拼接逻辑单测）。
    fn make_wav(pcm: &[u8]) -> Vec<u8> {
        let mut v: Vec<u8> = Vec::with_capacity(44 + pcm.len());
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&((36 + pcm.len()) as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
        v.extend_from_slice(&1u16.to_le_bytes()); // PCM
        v.extend_from_slice(&1u16.to_le_bytes()); // mono
        v.extend_from_slice(&44100u32.to_le_bytes()); // rate
        v.extend_from_slice(&88200u32.to_le_bytes()); // byte rate
        v.extend_from_slice(&2u16.to_le_bytes()); // block align
        v.extend_from_slice(&16u16.to_le_bytes()); // bits
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        v.extend_from_slice(pcm);
        v
    }

    #[test]
    fn wav_data_locates_pcm_chunk() {
        let w = make_wav(&[7u8; 100]);
        let (id_off, start, len) = wav_data(&w).expect("data 块");
        assert_eq!(id_off, 36);
        assert_eq!(start, 44);
        assert_eq!(len, 100);
        // 非 wav 拒绝
        assert!(wav_data(b"not a wav file at all").is_none());
    }

    #[test]
    fn concat_wavs_joins_pcm_and_fixes_sizes() {
        let a = make_wav(&[0u8; 100]);
        let b = make_wav(&[0u8; 60]);
        // 单段透传
        assert_eq!(concat_wavs(std::slice::from_ref(&a)).unwrap(), a);
        // 两段拼接：头部(44) + 100 + 60
        let c = concat_wavs(&[a.clone(), b]).expect("拼接");
        assert_eq!(c.len(), 44 + 100 + 60);
        // data 块尺寸回写为总 PCM 长
        assert_eq!(u32::from_le_bytes(c[40..44].try_into().unwrap()), 160);
        // RIFF 尺寸 = 文件长 - 8
        assert_eq!(u32::from_le_bytes(c[4..8].try_into().unwrap()), (c.len() - 8) as u32);
        // 空 → None
        assert!(concat_wavs(&[]).is_none());
    }

    #[test]
    fn concat_wavs_rejects_mismatched_sample_rate() {
        // 修 A 回归:两段采样率不同(44100 vs 24000)应拒绝拼接返回 None,而非硬拼出变速错乱音频
        let a = make_wav(&[0u8; 100]);
        let mut b = make_wav(&[0u8; 60]);
        b[24..28].copy_from_slice(&24000u32.to_le_bytes()); // 改写 fmt sample_rate
        assert!(concat_wavs(&[a, b]).is_none(), "采样率不一致应拒绝拼接");
        // 声道数不一致同样拒绝
        let c = make_wav(&[0u8; 100]);
        let mut d = make_wav(&[0u8; 100]);
        d[22..24].copy_from_slice(&2u16.to_le_bytes()); // 改写 fmt channels 为立体声
        assert!(concat_wavs(&[c, d]).is_none(), "声道数不一致应拒绝拼接");
    }

    #[test]
    fn pad_leading_silence_raises_short_lead_and_keeps_long() {
        // 短起音(~50ms 静音 + 工作样点)应被补到 ≥ 下限
        let mut pcm = vec![0u8; 4410]; // 2205 帧 @44100 ≈ 50ms 静音
        pcm.extend_from_slice(&6000i16.to_le_bytes()); // 首个超阈样点
        let w = make_wav(&pcm);
        let p = pad_leading_silence(w.clone(), 200);
        assert!(p.len() > w.len(), "50ms<200ms 应补前导静音");
        // 头尺寸自洽
        assert_eq!(u32::from_le_bytes(p[4..8].try_into().unwrap()) as usize, p.len() - 8);
        let (id_off, ps, pl) = wav_data(&p).unwrap();
        assert_eq!(pl, p.len() - ps);
        assert_eq!(u32::from_le_bytes(p[id_off + 4..id_off + 8].try_into().unwrap()) as usize, pl);
        // 补后起音留白 ≈ 200ms
        let lead = (0..(pl / 2))
            .find(|&f| i16::from_le_bytes([p[ps + f * 2], p[ps + f * 2 + 1]]).abs() > 1500)
            .unwrap();
        let lead_ms = lead as f64 / 44100.0 * 1000.0;
        assert!((195.0..=210.0).contains(&lead_ms), "补后起音应≈200ms,实测 {lead_ms}");
        // 长起音(全静音 227ms≥200)不动
        let long = make_wav(&vec![0u8; 20000]);
        assert_eq!(pad_leading_silence(long.clone(), 200).len(), long.len(), "已达下限不改");
    }

    #[test]
    fn normalize_peak_equalizes_quiet_voice_to_target() {
        // 轻音色模拟:峰值仅 ~6000,归一到 26000 应被放大到接近目标且长度不变
        let mut pcm = Vec::new();
        for i in 0..2000i32 {
            let v = (i % 7) * 900 - 3000; // 幅值域 [-3000,2700] 的锯齿,峰但不过大
            pcm.extend_from_slice(&(v.clamp(-6000, 6000) as i16).to_le_bytes());
        }
        let w = make_wav(&pcm);
        let n = normalize_peak(w.clone(), 26000);
        assert_eq!(n.len(), w.len(), "归一不改长度");
        let (_, ps, pl) = wav_data(&n).unwrap();
        let peak = (0..pl / 2).map(|i| (i16::from_le_bytes([n[ps + i * 2], n[ps + i * 2 + 1]]) as i32).abs()).max().unwrap();
        assert!((25000..=26100).contains(&peak), "峰值应归一到 ~26000,实测 {peak}");
        // 纯静音(峰 0)应原样返回,不产生放大噪声
        let sil = make_wav(&vec![0u8; 4000]);
        assert_eq!(normalize_peak(sil.clone(), 26000), sil, "纯静音不动");
    }

    #[test]
    fn short_hash_is_stable_and_distinct() {
        assert_eq!(short_hash("Guten Tag"), short_hash("Guten Tag"));
        assert_ne!(short_hash("Guten Tag"), short_hash("Guten Nacht"));
        assert_eq!(short_hash("Guten Tag").len(), 16);
    }

    #[test]
    fn de_pronunciation_map_and_accent_folding() {
        assert_eq!(synth_segments("de", "Café"), vec!["Cafe"]);
        assert_eq!(synth_segments("de", "Café-Kette"), vec!["Cafe-Kette"]);
        assert_eq!(synth_segments("de", "klauen"), vec!["klau-en"]);
        assert_eq!(synth_segments("de", "Bad"), vec!["Bahd"]);
        // 德语自身变音符号与 ß 必须保留
        assert_eq!(de_pronunciation_text("Brücke Öl Äpfel Straße"), "Brücke Öl Äpfel Straße");
        // 映射改变缓存文件名，便于定向重渲染且不污染全库
        assert_ne!(
            synth_cache_name(Some("noun_1"), "de", "klauen", 5, 1.0),
            format!("noun_1@5-s1.00-h{}.wav", &short_hash("klauen")[..8])
        );
    }

    #[test]
    fn supertonic_from_dir_requires_exe_and_all_models() {
        let d = temp_root("locate");
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::create_dir_all(d.join("data")).unwrap();
        // 全缺 → None
        assert!(supertonic_from_dir(&d).is_none());
        // 有 exe 缺模型 → None
        std::fs::write(d.join("bin/sherpa-onnx-offline-tts.exe"), b"x").unwrap();
        assert!(supertonic_from_dir(&d).is_none(), "缺模型不算齐全");
        // 补齐全部模型 → Some
        for f in MODEL_FILES {
            std::fs::write(d.join("data").join(f), b"m").unwrap();
        }
        let t = supertonic_from_dir(&d).expect("exe+模型齐全");
        assert!(t.exe.ends_with("sherpa-onnx-offline-tts.exe"));
        assert!(t.voice_style.ends_with("voice.bin"));
        // 抽掉任一模型又变 None
        std::fs::remove_file(d.join("data/tts.json")).unwrap();
        assert!(supertonic_from_dir(&d).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn real_dev_layout_is_discoverable_when_present() {
        // 开发机装好扩展后:项目内 voice_data/supertonic 应被 supertonic_from_dir 认全。
        // 未安装则安静跳过(不依赖资源存在)。
        let Some(root) = crate::voices::voice_data_dir() else { return };
        let dir = root.join("supertonic");
        if !dir.join("bin/sherpa-onnx-offline-tts.exe").is_file() {
            return; // 本机未落地组件,跳过
        }
        let t = supertonic_from_dir(&dir).expect("dev 已摆放齐全,应被发现");
        assert!(t.exe.is_file());
        assert!(t.voice_style.is_file());
    }

    #[test]
    fn cli_args_carry_sid_lang_and_output() {
        let t = SupertonicTools {
            exe: PathBuf::from("bin/sherpa-onnx-offline-tts.exe"),
            duration_predictor: PathBuf::from("data/duration_predictor.int8.onnx"),
            text_encoder: PathBuf::from("data/text_encoder.int8.onnx"),
            vector_estimator: PathBuf::from("data/vector_estimator.int8.onnx"),
            vocoder: PathBuf::from("data/vocoder.int8.onnx"),
            tts_json: PathBuf::from("data/tts.json"),
            unicode_indexer: PathBuf::from("data/unicode_indexer.bin"),
            voice_style: PathBuf::from("data/voice.bin"),
        };
        let args = t.args_for("Übermorgen", 7, 1.0, Path::new("out/x.wav"), "de");
        let joined = args.join(" ");
        assert!(joined.contains("--sid=7"));
        assert!(joined.contains("--lang=de"));
        assert!(joined.contains("--speed=1"));
        assert!(joined.contains("--output-filename=out/x.wav") || joined.contains("out\\x.wav"));
        assert!(joined.contains("--supertonic-voice-style="));
        assert_eq!(args.last().unwrap(), "Übermorgen", "文本作为尾参");
        // 英文传 lang="en" 应拼出 --lang=en
        let args_en = t.args_for("Apple", 3, 1.0, Path::new("out/y.wav"), "en");
        assert!(args_en.join(" ").contains("--lang=en"), "英文应传 --lang=en");
    }

    #[test]
    fn vits_args_carry_model_tokens_sid_and_length_scale() {
        let t = VitsTools {
            exe: PathBuf::from("bin/sherpa-onnx-offline-tts.exe"),
            model: PathBuf::from("vits/model.onnx"),
            tokens: PathBuf::from("vits/tokens.txt"),
            lexicon: Some(PathBuf::from("vits/lexicon.txt")),
        };
        let args = t.args_for("你好", 0, 1.0, Path::new("out/z.wav"));
        let joined = args.join(" ");
        assert!(joined.contains("--vits-model=") && (joined.contains("vits/model.onnx") || joined.contains("vits\\model.onnx")));
        assert!(joined.contains("--vits-tokens="));
        assert!(joined.contains("--vits-lexicon="));
        assert!(joined.contains("--sid=0"));
        assert!(joined.contains("--vits-length-scale=1"));
        assert_eq!(args.last().unwrap(), "你好", "文本作为尾参");
        // 无 lexicon 时不应拼 --vits-lexicon
        let t2 = VitsTools { lexicon: None, ..t };
        assert!(!t2.args_for("哈", 0, 1.0, Path::new("o.wav")).join(" ").contains("--vits-lexicon"));
    }

    #[test]
    fn vits_from_dir_requires_big_model_and_tokens() {
        let d = temp_root("vits");
        std::fs::create_dir_all(&d).unwrap();
        let exe = PathBuf::from("bin/sherpa-onnx-offline-tts.exe");
        // 缺模型 → None
        assert!(vits_from_dir(&exe, &d).is_none());
        // 小占位模型 → 视为不齐全(规避损坏的 model.int8.onnx)
        std::fs::write(d.join("model.int8.onnx"), b"tiny").unwrap();
        std::fs::write(d.join("tokens.txt"), b"t").unwrap();
        assert!(vits_from_dir(&exe, &d).is_none(), "体积过小模型不算齐全");
        // 真实体积 model.onnx + tokens → Some(优先 model.onnx)
        std::fs::write(d.join("model.onnx"), vec![0u8; 1_000_001]).unwrap();
        let t = vits_from_dir(&exe, &d).expect("齐全");
        assert!(t.model.ends_with("model.onnx"));
        assert!(t.lexicon.is_none(), "无 lexicon 则 None");
        // 补 lexicon → Some
        std::fs::write(d.join("lexicon.txt"), b"l").unwrap();
        assert!(vits_from_dir(&exe, &d).expect("含 lexicon").lexicon.is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn kokoro_args_join_lexicons_and_carry_lang_sid_scale() {
        let t = KokoroTools {
            exe: PathBuf::from("bin/sherpa-onnx-offline-tts.exe"),
            model: PathBuf::from("kokoro/model.onnx"),
            voices: PathBuf::from("kokoro/voices.bin"),
            tokens: PathBuf::from("kokoro/tokens.txt"),
            data_dir: PathBuf::from("kokoro/espeak-ng-data"),
            lexicons: vec![
                PathBuf::from("kokoro/lexicon-us-en.txt"),
                PathBuf::from("kokoro/lexicon-zh.txt"),
            ],
        };
        let args = t.args_for("hello", 0, 1.0, "en", Path::new("out/k.wav"));
        let joined = args.join(" ");
        assert!(joined.contains("--kokoro-model="));
        assert!(joined.contains("--kokoro-voices="));
        assert!(joined.contains("--kokoro-data-dir="));
        assert!(joined.contains("--kokoro-lexicon="), "多 lexicon 应拼入 --kokoro-lexicon");
        assert!(joined.contains(","), "lexicon 列表以逗号连接");
        assert!(joined.contains("--kokoro-lang=en"));
        assert!(joined.contains("--sid=0"));
        assert!(joined.contains("--kokoro-length-scale=1"));
        assert_eq!(args.last().unwrap(), "hello", "文本作为尾参");
        assert!(!joined.contains("--kokoro-dict-dir"), "dict-dir 实测不用");
    }

    #[test]
    fn kokoro_from_dir_requires_all_parts() {
        let d = temp_root("kokoro");
        std::fs::create_dir_all(&d).unwrap();
        let exe = PathBuf::from("bin/sherpa-onnx-offline-tts.exe");
        assert!(kokoro_from_dir(&exe, &d).is_none());
        // 部分就绪(缺 espeak-ng-data 目录)仍 → None
        std::fs::write(d.join("model.onnx"), b"m").unwrap();
        std::fs::write(d.join("voices.bin"), b"v").unwrap();
        std::fs::write(d.join("tokens.txt"), b"t").unwrap();
        assert!(kokoro_from_dir(&exe, &d).is_none(), "缺 espeak-ng-data 不算齐全");
        std::fs::create_dir_all(d.join("espeak-ng-data")).unwrap();
        std::fs::write(d.join("lexicon-us-en.txt"), b"l").unwrap();
        let t = kokoro_from_dir(&exe, &d).expect("齐全");
        assert_eq!(t.lexicons.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 客观端到端验证(不靠耳朵):多义项英文词经生产分段 → 逐段常驻渲染 → concat_wavs 拼接,
    /// 校验 ① 每段非空且有声(峰值>静音阈)② 拼接后 PCM 总长 = 各段之和(装配无丢失/丢段)
    /// ③ 采样率有效。需本机 Supertonic 组件;默认 #[ignore]:cargo test --lib -- --ignored
    #[test]
    #[ignore = "需本机 Supertonic 组件;客观验证常驻渲染+拼接装配"]
    fn resident_supertonic_multiseg_assembly_is_audible_and_lossless() {
        let Some(root) = crate::voices::voice_data_dir() else { return };
        let dir = root.join("supertonic");
        if !dir.join("bin/sherpa-onnx-c-api.dll").is_file() {
            return; // 本机未落地 C-API 库,跳过
        }
        let t = supertonic_from_dir(&dir).expect("组件齐全");

        // mono16 峰值(绝对值最大样本),用于判定是否真有声
        fn peak(wav: &[u8]) -> i32 {
            let (_, s, l) = wav_data(wav).expect("data 块");
            let mut p = 0i32;
            let mut i = s;
            while i + 2 <= s + l {
                let v = i16::from_le_bytes([wav[i], wav[i + 1]]).unsigned_abs() as i32;
                if v > p {
                    p = v;
                }
                i += 2;
            }
            p
        }
        fn pcm_len(wav: &[u8]) -> usize {
            let (_, _, l) = wav_data(wav).expect("data 块");
            l
        }

        // en 多义项:synth_segments 按分号拆为独立片段
        let segs = synth_segments("en", "big [bɪɡ]; large [lɑːdʒ]");
        assert_eq!(segs, vec!["big".to_string(), "large".to_string()], "应先拆成两段");

        let mut clips: Vec<Vec<u8>> = Vec::new();
        let mut sum = 0usize;
        for seg in &segs {
            let wav = crate::sherpa_ffi::render_supertonic(&t, seg, 0, 1.0, "en")
                .unwrap_or_else(|| panic!("段「{seg}」常驻渲染失败"));
            assert!(wav.len() > 1000, "{seg} 音频过小");
            assert!(peak(&wav) > 500, "{seg} 近乎静音(峰值过低)");
            sum += pcm_len(&wav);
            clips.push(wav);
        }

        let joined = concat_wavs(&clips).expect("拼接");
        assert_eq!(pcm_len(&joined), sum, "拼接后 PCM 总长应=各段之和(装配无丢失)");
        assert!(peak(&joined) > 500, "拼接结果应有声");
        // 采样率有效(mono16 header)
        let sr = u32::from_le_bytes(joined[24..28].try_into().unwrap());
        assert!((8000..=48000).contains(&sr), "采样率异常: {sr}");
    }

    /// 生成任务:用修好的 lang=de 常驻路径,为「试听台 20 词」×10 个德语 Supertonic 音色(sid 0..9)
    /// 重生成音频,按与 synthesize_word 完全一致的命名/分段/拼接落 voice_data/voices/de/supertonic/,
    /// 使试听台直接缓存命中秒播。默认 #[ignore]:cargo test --lib -- --ignored gen_supertonic_de_audition20
    #[test]
    #[ignore = "批量生成试听台 20 词×10 音色(写盘 200 个 wav);手动跑"]
    fn gen_supertonic_de_audition20() {
        let root = crate::voices::voice_data_dir().expect("定位不到项目内 voice_data");
        let tools = supertonic_from_dir(&root.join("supertonic"))
            .expect("需已落地 Supertonic 组件(bin+data 齐全)");
        let words_path = root.join("voices").join("_test").join("words.json");
        let text = std::fs::read_to_string(&words_path).expect("读 _test/words.json 失败");
        let words: Vec<crate::voices::TestWord> =
            ::serde_json::from_str(&text).expect("解析 words.json 失败");
        let out_dir = root.join("voices").join("de").join("supertonic");
        std::fs::create_dir_all(&out_dir).expect("建 de/supertonic 缓存目录失败");
        let renderer = Renderer::Supertonic(tools);
        let speed: f32 = 1.0;
        let mut done = 0usize;
        let mut fail = 0usize;
        let total = words.len() * N_SID as usize;
        println!("== 生成 Supertonic 德语 20词×10音色 → {} ==", out_dir.display());
        for w in &words {
            let key = format!("{}_{}", w.feature, w.id);
            // 与 synthesize_word_impl 一致:先净化分段,joined 文本作缓存名指纹,逐段合成再拼接。
            let segments = synth_segments("de", &w.german_word);
            let joined = segments.join(", ");
            if joined.trim().is_empty() {
                println!("SKIP {key}(「{}」净化后为空)", w.german_word);
                fail += N_SID as usize;
                continue;
            }
            for sid in 0..N_SID {
                let fname = cache_file_name(Some(&key), &joined, sid, speed);
                let final_path = out_dir.join(&fname);
                let mut clips: Vec<Vec<u8>> = Vec::with_capacity(segments.len());
                let mut ok = true;
                for (si, seg) in segments.iter().enumerate() {
                    let tmp = out_dir.join(format!(".tmp_{}_{sid}_{si}.wav", std::process::id()));
                    let _ = std::fs::remove_file(&tmp);
                    match renderer.render(seg, sid, speed, &tmp, "de") {
                        Ok(()) => match std::fs::read(&tmp) {
                            Ok(b) => {
                                let _ = std::fs::remove_file(&tmp);
                                clips.push(b);
                            }
                            Err(_) => {
                                let _ = std::fs::remove_file(&tmp);
                                ok = false;
                                break;
                            }
                        },
                        Err(e) => {
                            let _ = std::fs::remove_file(&tmp);
                            println!("FAIL {key} sid{sid} seg「{seg}」: {e}");
                            ok = false;
                            break;
                        }
                    }
                }
                if ok && let Some(wav) = concat_wavs(&clips) && std::fs::write(&final_path, &wav).is_ok() {
                    done += 1;
                } else {
                    fail += 1;
                }
                if (done + fail).is_multiple_of(50) {
                    println!("…进度 {}/{total}(成功 {done} 失败 {fail})", done + fail);
                }
            }
        }
        println!("== 完成:成功 {done}/{total},失败 {fail} ==");
        assert!(done > 0, "应至少生成一段音频");
    }

    /// 生成任务:为「试听台 20 词」的英文(meaning_en)与中文(meaning_zh),用 Kokoro 引擎
    /// ×10 音色(sid 0..9)重生成音频,按与 synthesize_word 完全一致的命名/分段/拼接 + 统一收尾
    /// (finalize_synth_wav:响度归一 + 起音留白下限),分别落 voice_data/voices/{en,zh}/kokoro/,使 试听台缓存命中秒播且
    /// 词首不被播放启动延迟截断。meaning_* 直接从只读 base.db 回填(试听词均为标准词,不涉及用户 overlay 改写)。
    /// 默认 #[ignore]:cargo test --lib -- --ignored --test-threads=1 gen_kokoro_audition20
    #[test]
    #[ignore = "批量生成试听台 20 词×(en+zh)×10 音色(写盘约 400 个 wav);手动跑"]
    fn gen_kokoro_audition20() {
        let root = crate::voices::voice_data_dir().expect("定位不到项目内 voice_data");
        let exe = root.join("supertonic").join("bin").join("sherpa-onnx-offline-tts.exe");
        let kd = root.join("kokoro-multi-lang-v1_0");
        let tools = kokoro_from_dir(&exe, &kd).expect("需已落地 Kokoro 组件");
        let renderer = Renderer::Kokoro(tools);
        let words_path = root.join("voices").join("_test").join("words.json");
        let jtext = std::fs::read_to_string(&words_path).expect("读 _test/words.json 失败");
        let mut words: Vec<crate::voices::TestWord> =
            ::serde_json::from_str(&jtext).expect("解析 words.json 失败");

        // 定位只读 base.db(cargo test cwd = src-tauri;兼容 dev 将资源拷至 target/*/resources)。
        let base_db = [
            "resources/base.db",
            "target/debug/resources/base.db",
            "target/release/resources/base.db",
        ]
        .iter()
        .map(|p| std::path::Path::new(p).to_path_buf())
        .find(|p| p.is_file())
        .expect("找不到 base.db");
        let conn = rusqlite::Connection::open_with_flags(
            &base_db,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .expect("打开 base.db 失败");
        // feature(表前缀)→ base 基表名(对应视图 v_all_* 的基表)。
        let table_of = |f: &str| match f {
            "noun" => Some("words"),
            "verb" => Some("verbs"),
            "adjective" => Some("adjectives"),
            "special" => Some("special_words"),
            _ => None,
        };
        // 回填中/英文释义(直查基表 meaning_en/meaning_zh)。
        for w in &mut words {
            let Some(tbl) = table_of(&w.feature) else { continue };
            let sql = format!("SELECT meaning_en, meaning_zh FROM {tbl} WHERE id = ?1");
            if let Ok((en, zh)) = conn.prepare_cached(&sql).and_then(|mut st| {
                st.query_row([w.id], |r| {
                    Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?))
                })
            }) {
                w.meaning_en = en;
                w.meaning_zh = zh;
            }
        }

        let speed: f32 = 1.0;
        let n_voices = 10i64; // 与 voices.rs KOKORO_RENDER_VOICES 一致(渲染/试听暴露前 10 个)
        let total = words.len() * 2 * n_voices as usize; // en+zh × 10 音色
        let mut done = 0usize;
        let mut fail = 0usize;
        println!("== 生成 Kokoro 试听 20词×(en+zh)×10音色 → voice_data/voices/{{en,zh}}/kokoro/ ==");
        for (lang, use_en) in [("en", true), ("zh", false)] {
            let out_dir = root.join("voices").join(lang).join("kokoro");
            std::fs::create_dir_all(&out_dir).expect("建缓存目录失败");
            for w in &words {
                let raw = if use_en { w.meaning_en.clone() } else { w.meaning_zh.clone() };
                let Some(raw) = raw.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) else {
                    fail += n_voices as usize;
                    continue;
                };
                let key = format!("{}_{}", w.feature, w.id);
                let segments = synth_segments(lang, &raw);
                let joined = segments.join(", ");
                if joined.trim().is_empty() {
                    println!("SKIP {key} {lang}(「{raw}」净化后为空)");
                    fail += n_voices as usize;
                    continue;
                }
                for idx in 0..n_voices {
                    let sid = resolve_kokoro_sid(lang, idx); // zh → 45..52(中文发音人), en → 0..9
                    let fname = cache_file_name(Some(&key), &joined, sid, speed);
                    let final_path = out_dir.join(&fname);
                    if final_path.is_file() {
                        done += 1; // 幂等:已存在则跳过(清缓存后全新生成)
                        continue;
                    }
                    let mut clips: Vec<Vec<u8>> = Vec::with_capacity(segments.len());
                    let mut ok = true;
                    for (si, seg) in segments.iter().enumerate() {
                        let tmp = out_dir.join(format!(".tmp_{}_{lang}_{sid}_{si}.wav", std::process::id()));
                        let _ = std::fs::remove_file(&tmp);
                        match renderer.render(seg, sid, speed, &tmp, lang) {
                            Ok(()) => match std::fs::read(&tmp) {
                                Ok(b) => {
                                    let _ = std::fs::remove_file(&tmp);
                                    clips.push(b);
                                }
                                Err(_) => {
                                    let _ = std::fs::remove_file(&tmp);
                                    ok = false;
                                    break;
                                }
                            },
                            Err(e) => {
                                let _ = std::fs::remove_file(&tmp);
                                println!("FAIL {key} {lang} sid{sid} seg「{seg}」: {e}");
                                ok = false;
                                break;
                            }
                        }
                    }
                    if ok && let Some(wav) = concat_wavs(&clips) {
                        let wav = finalize_synth_wav(wav);
                        if std::fs::write(&final_path, &wav).is_ok() {
                            done += 1;
                        } else {
                            fail += 1;
                        }
                    } else {
                        fail += 1;
                    }
                    if (done + fail).is_multiple_of(100) {
                        println!("…进度 {}/{total}(成功 {done} 失败 {fail})", done + fail);
                    }
                }
            }
        }
        println!("== 完成:成功 {done}/{total},失败 {fail} ==");
        assert!(done > 0, "应至少生成一段音频");
    }

    /// 诊断:Supertonic 英文模型对「多词输入」是否截断——逐条渲染单词 vs 词组,比对时长。
    /// 若词组时长≈其首词(尾词被吞)即为截断(=日常 en 默认引擎的发音缺失根因)。
    /// cargo test --lib -- --ignored --test-threads=1 supertonic_en_truncation_probe
    #[test]
    #[ignore = "诊断:Supertonic 英文多词截断探测"]
    fn supertonic_en_truncation_probe() {
        let root = crate::voices::voice_data_dir().expect("voice_data");
        let tools =
            supertonic_from_dir(&root.join("supertonic")).expect("需 Supertonic 组件(bin+data 齐全)");
        let renderer = Renderer::Supertonic(tools);
        fn dur_ms(wav: &[u8]) -> f64 {
            let Some((_, _ps, pl)) = wav_data(wav) else { return -1.0 };
            let Some((_, rate, _)) = wav_fmt(wav) else { return -1.0 };
            if rate == 0 {
                return -1.0;
            }
            (pl / 2) as f64 / rate as f64 * 1000.0
        }
        // 单词→词组对照:若“词组”≈“首词”时长,则尾词被截。
        let cases = [
            "cherry", "juice", "cherry juice",
            "come", "back", "to come back", "to come",
            "please", "to please",
            "sign", "to sign",
            "understand", "to understand",
        ];
        let mut ok_cnt = 0usize;
        for seg in cases {
            let tmp = std::env::temp_dir()
                .join(format!("yg_supen_{}_{}.wav", std::process::id(), seg.replace(' ', "_")));
            let _ = std::fs::remove_file(&tmp);
            match renderer.render(seg, 0, 1.0, &tmp, "en") {
                Ok(()) => {
                    let b = std::fs::read(&tmp).unwrap_or_default();
                    println!("SUP-EN「{seg}」 dur={:.0}ms", dur_ms(&b));
                    ok_cnt += 1;
                    let _ = std::fs::remove_file(&tmp);
                }
                Err(e) => println!("SUP-EN「{seg}」 失败: {e}"),
            }
        }
        assert!(ok_cnt > 0, "至少应渲染成功一条");
    }

    /// 诊断:同一英文文本分别走「常驻 FFI」与「子进程」合成,逐段对比时长——若 FFI 明显短于子进程即为丢音。
    /// 同时打印试听词表中 meaning_en 命中关键字的真实文本,确认实际喂给引擎的字符串。
    /// cargo test --lib -- --ignored --test-threads=1 kokoro_ffi_vs_child_probe
    #[test]
    #[ignore = "诊断:FFI vs 子进程时长对比 + 真实文本打印"]
    fn kokoro_ffi_vs_child_probe() {
        let root = crate::voices::voice_data_dir().expect("voice_data");
        let exe = root.join("supertonic").join("bin").join("sherpa-onnx-offline-tts.exe");
        let kd = root.join("kokoro-multi-lang-v1_0");
        let tools = kokoro_from_dir(&exe, &kd).expect("需 Kokoro 组件");

        fn dur_ms(wav: &[u8]) -> f64 {
            let Some((_, _ps, pl)) = wav_data(wav) else { return -1.0 };
            let Some((_, rate, _)) = wav_fmt(wav) else { return -1.0 };
            if rate == 0 { return -1.0; }
            (pl / 2) as f64 / rate as f64 * 1000.0
        }

        // (1) 真实文本:列出 meaning_en 含关键字的试听词
        let words_path = root.join("voices").join("_test").join("words.json");
        let jtext = std::fs::read_to_string(&words_path).unwrap_or_default();
        let mut words: Vec<crate::voices::TestWord> = serde_json::from_str(&jtext).unwrap_or_default();
        if let Some(base_db) = [
            "resources/base.db",
            "target/debug/resources/base.db",
            "target/release/resources/base.db",
        ]
        .iter()
        .map(std::path::PathBuf::from)
        .find(|p| p.is_file())
        {
            let conn = rusqlite::Connection::open_with_flags(
                &base_db,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .expect("打开 base.db 失败");
            let table_of = |f: &str| match f {
                "noun" => Some("words"),
                "verb" => Some("verbs"),
                "adjective" => Some("adjectives"),
                "special" => Some("special_words"),
                _ => None,
            };
            for w in &mut words {
                let Some(tbl) = table_of(&w.feature) else { continue };
                let sql = format!("SELECT meaning_en, meaning_zh FROM {tbl} WHERE id = ?1");
                if let Ok((en, zh)) = conn.prepare_cached(&sql).and_then(|mut st| {
                    st.query_row([w.id], |r| {
                        Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?))
                    })
                }) {
                    w.meaning_en = en;
                    w.meaning_zh = zh;
                }
            }
        }
        for w in &words {
            if let Some(en) = &w.meaning_en {
                let l = en.to_lowercase();
                if l.contains("special") || l.contains("cherry") || l.contains("juice") || en.contains("Stein") {
                    println!("REAL [{}_{}] meaning_en=「{en}」", w.feature, w.id);
                }
            }
        }

        // (2) FFI vs 子进程:对代表文本逐段比对时长
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        for text in ["speciality", "cherry juice", "Steinbach", "banana apple"] {
            for seg in synth_segments("en", text) {
                let ffi = crate::sherpa_ffi::render_kokoro(&tools, &seg, 0, 1.0, "en");
                let tmp = std::env::temp_dir().join(format!(
                    "yg_probe_{}_{}.wav",
                    std::process::id(),
                    SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                ));
                let _ = std::fs::remove_file(&tmp);
                let args = tools.args_for(&seg, 0, 1.0, "en", &tmp);
                let child = if run_child(&exe, &args, &tmp, "Kokoro").is_ok() {
                    std::fs::read(&tmp).unwrap_or_default()
                } else {
                    Vec::new()
                };
                let _ = std::fs::remove_file(&tmp);
                let f = ffi.as_ref().map(|b| dur_ms(b)).unwrap_or(-1.0);
                let c = dur_ms(&child);
                println!("SEG「{seg}」  FFI={f:.0}ms  CHILD={c:.0}ms  Δ={:.0}ms", f - c);
            }
        }
    }
}
