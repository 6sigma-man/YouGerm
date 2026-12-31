// 发音体系（阶段35）：离线发音——①真人录音包 / ②系统语音（由前端兜底）;Piper 已整体移除(2026-10-25)。
// 音频文件协议：voices/<engine>/<table>_<word_id>.{ogg,mp3,wav}（四表 id 各自递增会撞号,必须带表前缀;
// table ∈ noun/verb/adjective/special,gender 功能共用 words 表故也映射 noun）。
// 查找顺序 = 用户数据目录（运行期导入生成）→ 发布包目录（存量语音扩展包）。
// 纠正发音覆盖层（阶段44）：`voices/override/<lang>/<key>.<ext>`——管理员上传的一段音频,优先级高于
// 运行期合成缓存与录音包,与引擎/音色/语速偏好无关（换回系统语音档也照样生效）。
// 本模块只提供后端能力：按词 key 探测/读取音频、语音库统计；降级链与播放由前端 utils/tts.ts 调度。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::db::{DbState, ALL_ADJECTIVES_CTE, ALL_SPECIAL_CTE, ALL_VERBS_CTE, ALL_WORDS_CTE};

/// 音频引擎目录名（与前端发音体系对应；"system" 档走 Web Speech，无需文件）。
/// supertonic=运行期合成引擎(10 音色,见 supertonic.rs)。
pub const ENGINES: [&str; 1] = ["supertonic"];
/// 德语默认 Supertonic 音色：设置页「音色 6」按 1 起编号，对应内部 sid=5（全库 @5 预渲染已就位；与前端 DEFAULT_DE_SID 对齐）。
pub const DEFAULT_DE_SID: i64 = 5;
/// 支持的音频扩展名（制包产物以 ogg 为主，兼容 wav/mp3；aac/m4a 供「纠正发音」上传）。
const EXTS: [&str; 5] = ["ogg", "mp3", "wav", "aac", "m4a"];
/// 「纠正发音」允许上传的格式（用户裁定：AAC 或 MP3 或 WAV；m4a 视为 AAC 的容器写法）。
const UPLOAD_EXTS: [&str; 4] = ["aac", "m4a", "mp3", "wav"];
/// 单段上传音频上限（base64 解码后字节数）：单词发音通常 <200KB，WAV 未压缩也绰绰有余。
const MAX_UPLOAD_BYTES: usize = 8 * 1024 * 1024;
/// 覆盖层允许的语言目录（同时充当路径白名单，防 `lang` 拼进路径造成目录穿越）。
const VOICE_LANGS: [&str; 3] = ["de", "en", "zh"];
/// 词表前缀白名单（拼入文件名,防目录穿越;与制包脚本产物命名一致）。
const TABLES: [&str; 4] = ["noun", "verb", "adjective", "special"];

/// 定位项目根：从当前工作目录逐级上溯找 `AGENT_TASK.md` 标记（dev 场景 tauri/cargo CWD 在项目内）。
/// 结果缓存于进程级 `OnceLock`：合成/渲染/overview 会对每个词多次调用本函数,若不缓存则每词都从
/// cwd 逐级 `is_file` 上溯走一遍目录树,是配置页卡顿与渲染循环额外开销的主因之一。仅在**命中**时缓存,
/// 未命中（如临时目录测试环境）保持每次重探,避免把 None 永久毒化缓存。
static PROJECT_ROOT: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn project_root() -> Option<PathBuf> {
    if let Some(r) = PROJECT_ROOT.get() {
        return Some(r.clone());
    }
    let found = (|| {
        let mut cur = std::env::current_dir().ok()?;
        loop {
            if cur.join("AGENT_TASK.md").is_file() {
                return Some(cur);
            }
            if !cur.pop() {
                return None;
            }
        }
    })();
    if let Some(r) = &found {
        let _ = PROJECT_ROOT.set(r.clone());
    }
    found
}

static CANONICAL_ROOT: OnceLock<PathBuf> = OnceLock::new();

/// 从给定目录向上找源码仓库根（标记：`app/src-tauri/Cargo.toml`）。
/// 绿色版目录同样带 `AGENT_TASK.md`，不能复用 project_root() 的标记，
/// 否则 dev 与仓库内绿色版会各读一份 voice_data，已渲染词数对不上。
fn repo_root_from(mut cur: PathBuf) -> Option<PathBuf> {
    loop {
        if cur.join("app").join("src-tauri").join("Cargo.toml").is_file() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

/// 音频数据统一根：优先源码仓库根，使 dev 与仓库内 Portable 共享同一份 `voice_data`；
/// 绿色版脱离仓库运行时回落到 project_root()（自身目录），保持可携。结果同样进程级缓存。
fn canonical_root() -> Option<PathBuf> {
    if let Some(r) = CANONICAL_ROOT.get() {
        return Some(r.clone());
    }
    let found = (|| {
        let mut starts = Vec::new();
        if let Ok(c) = std::env::current_dir() {
            starts.push(c);
        }
        if let Ok(e) = std::env::current_exe()
            && let Some(p) = e.parent()
        {
            starts.push(p.to_path_buf());
        }
        for start in starts {
            if let Some(r) = repo_root_from(start) {
                return Some(r);
            }
        }
        project_root()
    })();
    if let Some(r) = &found {
        let _ = CANONICAL_ROOT.set(r.clone());
    }
    found
}

/// 安装版语音根目录集合（启动初始化）：
/// dev / 仓库内绿色版仍以源码仓库 `<根>/voice_data` 为唯一入口；
/// 一键安装版无仓库标记，采用「用户数据目录（可写缓存/覆盖层）+ 安装包资源目录（只读预渲染语音与模型）」。
static VOICE_ROOTS: OnceLock<Vec<PathBuf>> = OnceLock::new();

/// 由 lib.rs 的 setup 调用，传入 AppHandle 解析安装版根目录；首次调用生效。
pub fn init_voice_roots(app: &AppHandle) {
    let _ = VOICE_ROOTS.set(voice_roots_of(app));
}

fn voice_roots_of(app: &AppHandle) -> Vec<PathBuf> {
    let repo = std::env::current_dir()
        .ok()
        .and_then(repo_root_from)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().and_then(|p| repo_root_from(p.to_path_buf())))
        });
    if let Some(r) = repo {
        return vec![r.join("voice_data")];
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    // 首位必须是可写目录：Program Files / /Applications 下的随包资源只读
    if let Ok(d) = app.path().app_data_dir() {
        let d = d.join("voice_data");
        let _ = std::fs::create_dir_all(&d);
        roots.push(d);
    }
    let exe_dir = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf()));
    let candidates = [
        app.path()
            .resolve("resources/voice_data", tauri::path::BaseDirectory::Resource)
            .ok(),
        app.path().resource_dir().ok().map(|r| r.join("voice_data")),
        exe_dir.as_ref().map(|d| d.join("resources").join("voice_data")),
        exe_dir.as_ref().map(|d| d.join("voice_data")),
    ];
    for p in candidates.into_iter().flatten() {
        if p.is_dir() && !roots.contains(&p) {
            roots.push(p);
        }
    }
    roots
}

/// 主语音根（dev 保持仓库内单一落点；安装版取首个可写用户数据目录）。
pub fn voice_data_dir() -> Option<PathBuf> {
    if let Some(roots) = VOICE_ROOTS.get() {
        return roots.first().cloned();
    }
    canonical_root().map(|r| r.join("voice_data"))
}

/// 全部语音根（含随包只读资源），查找模型与预渲染音频时按序遍历。
pub fn voice_data_roots() -> Vec<PathBuf> {
    if let Some(roots) = VOICE_ROOTS.get() {
        return roots.clone();
    }
    canonical_root().map(|r| vec![r.join("voice_data")]).unwrap_or_default()
}

/// 运行期生成/缓存音频目录：统一到 `<仓库根>/voice_data/voices`（不污染随包资源、不落 C 盘）。
/// 绿色版脱离仓库时回落到其自身目录，安装版回落到用户数据目录，保证仍可用。
pub fn user_voices_dir(_app: &AppHandle) -> Option<PathBuf> {
    if let Some(d) = voice_data_dir() {
        return Some(d.join("voices"));
    }
    None
}

/// 是否处于一键安装版（双根：用户数据目录 + 随包只读资源）。
/// dev / 仓库内绿色版只有单一仓库 voice_data 根，故为 false。
fn installed_mode() -> bool {
    VOICE_ROOTS.get().is_some_and(|roots| roots.len() > 1)
}

/// 发布包语音目录（只读预渲染资源）：dev 用项目内 `voice_data/voices`；
/// 安装版只查随包资源 `resources/voice_data/voices` 与 exe 同级历史路径，
/// 绝不能把 `voice_data_dir().join("voices")`（安装版即用户数据目录）当成随包资源——
/// 否则 `audio_dirs()` 会退化成 `[用户目录, 用户目录]`，随包 11,653 个 @5 预渲染音频
/// 与纠正发音全部被遮蔽，安装版只会现场合成基线音频。
pub fn resource_voices_dir(app: &AppHandle) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if !installed_mode()
        && let Some(d) = voice_data_dir()
    {
        candidates.push(d.join("voices")); // 项目内 voice_data（dev/仓库内绿色版主用·单一入口）
    }
    if let Ok(p) = app
        .path()
        .resolve("resources/voice_data/voices", tauri::path::BaseDirectory::Resource)
    {
        candidates.push(p);
    }
    if let Ok(p) = app
        .path()
        .resolve("resources/voices", tauri::path::BaseDirectory::Resource)
    {
        candidates.push(p);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("resources").join("voice_data").join("voices"));
        candidates.push(dir.join("resources").join("voices"));
        candidates.push(dir.join("voice_data").join("voices"));
    }
    candidates.push(PathBuf::from("resources/voice_data/voices"));
    candidates.push(PathBuf::from("resources/voices"));
    candidates.push(PathBuf::from("src-tauri/resources/voices"));
    candidates.into_iter().find(|p| p.is_dir())
}

/// 探测顺序：用户目录优先（新渲染的词），其次发布包目录（存量，去重防止安装版两处同指用户目录）。
pub fn audio_dirs(app: &AppHandle) -> Vec<PathBuf> {
    audio_dirs_of(user_voices_dir(app), resource_voices_dir(app))
}

fn audio_dirs_of(user: Option<PathBuf>, bundled: Option<PathBuf>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(d) = user {
        dirs.push(d);
    }
    if let Some(d) = bundled
        && !dirs.contains(&d)
    {
        dirs.push(d);
    }
    dirs
}

/// 在给定目录组中按引擎+词条 key（`<table>_<id>`）查找音频文件（多扩展名探测）。
pub fn find_word_audio(dirs: &[PathBuf], engine: &str, key: &str) -> Option<PathBuf> {
    for d in dirs {
        for ext in EXTS {
            let p = d.join(engine).join(format!("{key}.{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// 校验前端传入的词条 key：必须为 `<白名单表名>_<正整数>`。
pub fn valid_key(key: &str) -> bool {
    match key.split_once('_') {
        Some((table, id)) => {
            TABLES.contains(&table) && !id.is_empty() && id.chars().all(|c| c.is_ascii_digit())
        }
        None => false,
    }
}

/// 清除某单词 key 的全部已缓存音频（跨所有 `<lang>/<engine>` 子目录、全部音色/语速/文本指纹）。
/// 文件名匹配 `<key>@*` 及历史 flat `<key>.<ext>`；前缀带 `@` 可避免 `noun_4` 误删 `noun_42`。
/// 返回删除的文件数。配置页「指定单词渲染」覆盖重渲染前调用，把旧音频整体替换掉。
pub fn clear_word_audio_in(base: &Path, key: &str) -> i64 {
    if !valid_key(key) {
        return 0;
    }
    let variant_prefix = format!("{key}@");
    let mut removed = 0i64;
    let Ok(langs) = std::fs::read_dir(base) else {
        return 0;
    };
    for lang in langs.flatten() {
        if !lang.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        // 纠正发音覆盖层不是缓存：「覆盖重渲染」不得替管理员把用户上传的音频一并清掉
        // （否则上传过的词会被静默打回合成音）。恢复默认发音请走 delete_word_audio_override。
        if lang.file_name() == "override" {
            continue;
        }
        let Ok(engines) = std::fs::read_dir(lang.path()) else {
            continue;
        };
        for eng in engines.flatten() {
            if !eng.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let Ok(files) = std::fs::read_dir(eng.path()) else {
                continue;
            };
            for f in files.flatten() {
                let name = f.file_name().to_string_lossy().to_string();
                let hit = name.starts_with(&variant_prefix)
                    || EXTS.iter().any(|e| name.eq_ignore_ascii_case(&format!("{key}.{e}")));
                if hit && std::fs::remove_file(f.path()).is_ok() {
                    removed += 1;
                }
            }
        }
    }
    removed
}

/// 批量删词时一次清掉该 key 的缓存音频与所有语言的纠正发音覆盖。
pub fn clear_word_audio_all(base: &Path, key: &str) -> i64 {
    if !valid_key(key) {
        return 0;
    }
    let mut removed = clear_word_audio_in(base, key);
    for lang in VOICE_LANGS {
        removed += delete_override_in(base, lang, key);
    }
    removed
}

/// 清除某单词全部旧音频（配置页「指定单词渲染」勾选覆盖重渲染时调用）。
/// 仅管理员：与 add/update/delete 同口径，避免普通用户随意让全库缓存失效。
#[tauri::command]
pub fn clear_word_audio(
    app: AppHandle,
    state: State<'_, DbState>,
    user_id: i64,
    key: String,
) -> Result<i64, String> {
    if !valid_key(&key) {
        return Err("INVALID_KEY".into());
    }
    {
        let conn = state.conn.lock().map_err(|e| e.to_string())?;
        crate::commands::wm_require_admin(&conn, user_id)?;
    }
    let Some(base) = user_voices_dir(&app) else {
        return Ok(0);
    };
    Ok(clear_word_audio_in(&base, &key))
}

// ---------------- 纠正发音（阶段44）：用户上传音频覆盖某词发音 ----------------
// 目录：`<voices>/override/<lang>/<key>.<ext>`（写只写用户目录;探测走 audio_dirs,允许发布包里预置纠正包）。
// 命名不用 `<key>@...` 变体后缀：一个 (lang,key) 只保留一段音频,新上传直接替旧。

/// 语言是否合法（同时作为路径白名单）。
fn valid_lang(lang: &str) -> bool {
    VOICE_LANGS.contains(&lang)
}

/// 某 (voices 根, 语言) 的覆盖层目录。
fn override_dir(voices_root: &Path, lang: &str) -> PathBuf {
    voices_root.join("override").join(lang)
}

/// 在给定目录组中查找某 (lang,key) 的纠正发音音频（多扩展名探测;用户目录优先，其次发布包）。
pub fn find_word_override(dirs: &[PathBuf], lang: &str, key: &str) -> Option<PathBuf> {
    if !valid_key(key) || !valid_lang(lang) {
        return None;
    }
    for d in dirs {
        for ext in EXTS {
            let p = override_dir(d, lang).join(format!("{key}.{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// 列出某语言已上传过纠正音频的词条（key → 扩展名;供检索结果打标,目录不存在→空）。
pub fn override_keys_in(voices_root: &Path, lang: &str) -> HashMap<String, String> {
    let mut set = HashMap::new();
    if !valid_lang(lang) {
        return set;
    }
    if let Ok(list) = std::fs::read_dir(override_dir(voices_root, lang)) {
        for f in list.flatten() {
            let p = f.path();
            let ext = p
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if p.is_file()
                && EXTS.contains(&ext.as_str())
                && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                && valid_key(stem)
            {
                set.insert(stem.to_string(), ext);
            }
        }
    }
    set
}

/// 写入覆盖音频：先删同 (lang,key) 旧扩展名文件（保证每词仅一段）再落盘，返回最终路径。
pub fn write_override_in(
    voices_root: &Path,
    lang: &str,
    key: &str,
    ext: &str,
    bytes: &[u8],
) -> Result<PathBuf, String> {
    if !valid_key(key) {
        return Err("INVALID_KEY".into());
    }
    if !valid_lang(lang) {
        return Err("INVALID_LANG".into());
    }
    if !UPLOAD_EXTS.contains(&ext) {
        return Err("INVALID_AUDIO_FORMAT".into());
    }
    if bytes.is_empty() {
        return Err("AUDIO_EMPTY".into());
    }
    if bytes.len() > MAX_UPLOAD_BYTES {
        return Err("AUDIO_TOO_LARGE".into());
    }
    let dir = override_dir(voices_root, lang);
    std::fs::create_dir_all(&dir).map_err(|e| format!("VOICE_DIR_MISSING: {e}"))?;
    for old in EXTS.iter() {
        let p = dir.join(format!("{key}.{old}"));
        if p.is_file() {
            let _ = std::fs::remove_file(&p);
        }
    }
    let path = dir.join(format!("{key}.{ext}"));
    std::fs::write(&path, bytes).map_err(|e| format!("VOICE_WRITE_FAILED: {e}"))?;
    Ok(path)
}

/// 删除某 (lang,key) 的纠正音频（恢复默认发音）;返回删除的文件数。
pub fn delete_override_in(voices_root: &Path, lang: &str, key: &str) -> i64 {
    if !valid_key(key) || !valid_lang(lang) {
        return 0;
    }
    let dir = override_dir(voices_root, lang);
    let mut removed = 0i64;
    for ext in EXTS {
        let p = dir.join(format!("{key}.{ext}"));
        if p.is_file() && std::fs::remove_file(&p).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// 上传纠正发音（仅管理员）：base64 解码 → 写入覆盖层。返回落盘字节数。
#[tauri::command]
pub fn set_word_audio_override(
    app: AppHandle,
    state: State<'_, DbState>,
    user_id: i64,
    key: String,
    lang: Option<String>,
    data_b64: String,
    ext: String,
) -> Result<i64, String> {
    if !valid_key(&key) {
        return Err("INVALID_KEY".into());
    }
    let lang = lang.unwrap_or_else(|| "de".to_string());
    {
        let conn = state.conn.lock().map_err(|e| e.to_string())?;
        crate::commands::wm_require_admin(&conn, user_id)?;
    }
    let bytes = b64_decode(&data_b64).map_err(|e| format!("AUDIO_DECODE_FAILED: {e}"))?;
    let root = user_voices_dir(&app).ok_or("VOICE_DIR_MISSING")?;
    let path = write_override_in(&root, &lang, &key, &ext.to_ascii_lowercase(), &bytes)?;
    let size = std::fs::metadata(&path).map(|m| m.len() as i64).unwrap_or(bytes.len() as i64);
    Ok(size)
}

/// 读某词的纠正发音音频（登录用户均可，播放链路需要）;无则 None。
#[tauri::command]
pub fn get_word_audio_override(
    app: AppHandle,
    key: String,
    lang: Option<String>,
) -> Result<Option<VoiceAudio>, String> {
    if !valid_key(&key) {
        return Err("INVALID_KEY".into());
    }
    let lang = lang.unwrap_or_else(|| "de".to_string());
    let Some(path) = find_word_override(&audio_dirs(&app), &lang, &key) else {
        return Ok(None);
    };
    let bytes = std::fs::read(&path).map_err(|e| format!("读取音频失败: {e}"))?;
    Ok(Some(VoiceAudio {
        engine: "override".to_string(),
        mime: mime_of(&path).to_string(),
        data: b64(&bytes),
    }))
}

/// 取消纠正（仅管理员）：删掉覆盖层文件，该词回到引擎合成/系统语音。返回删除数。
#[tauri::command]
pub fn delete_word_audio_override(
    app: AppHandle,
    state: State<'_, DbState>,
    user_id: i64,
    key: String,
    lang: Option<String>,
) -> Result<i64, String> {
    if !valid_key(&key) {
        return Err("INVALID_KEY".into());
    }
    let lang = lang.unwrap_or_else(|| "de".to_string());
    {
        let conn = state.conn.lock().map_err(|e| e.to_string())?;
        crate::commands::wm_require_admin(&conn, user_id)?;
    }
    let Some(root) = user_voices_dir(&app) else {
        return Ok(0);
    };
    Ok(delete_override_in(&root, &lang, &key))
}

/// 扩展名 → MIME（供前端拼 data URL）。
pub fn mime_of(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("ogg")
    {
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "aac" => "audio/aac",
        "m4a" => "audio/mp4",
        _ => "audio/ogg",
    }
}

const B64CH: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// 标准 base64 编码（手写实现，避免为单个小功能新增 crate 依赖）。
pub fn b64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b1 = chunk[0];
        let b2 = chunk.get(1).copied().unwrap_or(0);
        let b3 = chunk.get(2).copied().unwrap_or(0);
        let n = (u32::from(b1) << 16) | (u32::from(b2) << 8) | u32::from(b3);
        out.push(B64CH[(n >> 18) as usize & 63] as char);
        out.push(B64CH[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { B64CH[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64CH[n as usize & 63] as char } else { '=' });
    }
    out
}

/// 标准 base64 解码（手写实现,与 `b64` 编码对称,避免为单个小功能新增 crate 依赖）。
/// 容忍 `=` 填充与换行/空白；遇非法字符即报错。（原存于 theme_bg.rs,因上传音频同样需解码而上提至此。）
pub fn b64_decode(s: &str) -> Result<Vec<u8>, String> {
    fn val(c: u8) -> Result<u32, String> {
        match c {
            b'A'..=b'Z' => Ok((c - b'A') as u32),
            b'a'..=b'z' => Ok((c - b'a') as u32 + 26),
            b'0'..=b'9' => Ok((c - b'0') as u32 + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(format!("非法 base64 字符: {}", c as char)),
        }
    }
    // 去除换行/空白（前端一般无,防御性处理）
    let bytes: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        if chunk.len() < 2 {
            return Err("base64 长度非法".to_string());
        }
        let pad = |c: Option<&u8>| -> Result<u32, String> {
            match c {
                None | Some(&b'=') => Ok(0),
                Some(&x) => val(x),
            }
        };
        let b0 = val(chunk[0])?;
        let b1 = val(chunk[1])?;
        let b2 = pad(chunk.get(2))?;
        let b3 = pad(chunk.get(3))?;
        let n = (b0 << 18) | (b1 << 12) | (b2 << 6) | b3;
        out.push((n >> 16) as u8);
        if chunk.get(2).copied().unwrap_or(b'=') != b'=' {
            out.push((n >> 8) as u8);
        }
        if chunk.get(3).copied().unwrap_or(b'=') != b'=' {
            out.push(n as u8);
        }
    }
    Ok(out)
}

/// 一段词条音频（base64 载荷,前端转 data URL 播放）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceAudio {
    pub engine: String,
    pub mime: String,
    pub data: String,
}

/// 按前端给定的引擎优先序探测词条音频；全部缺失返回 null（前端降级系统语音）。
#[tauri::command]
pub fn get_word_audio(
    app: AppHandle,
    key: String,
    engines: Vec<String>,
) -> Result<Option<VoiceAudio>, String> {
    if !valid_key(&key) {
        return Err(format!("非法音频 key: {key}"));
    }
    let dirs = audio_dirs(&app);
    for engine in &engines {
        if !ENGINES.contains(&engine.as_str()) {
            continue; // 只接受已知引擎,防目录穿越
        }
        if let Some(path) = find_word_audio(&dirs, engine, &key) {
            let bytes = std::fs::read(&path).map_err(|e| format!("读取音频失败: {e}"))?;
            return Ok(Some(VoiceAudio {
                engine: engine.clone(),
                mime: mime_of(&path).to_string(),
                data: b64(&bytes),
            }));
        }
    }
    Ok(None)
}

/// 发音评测台词条（预渲染试听清单(20 词)的一项;JSON 字段 camelCase:feature/id/germanWord）。
/// meaning_en/meaning_zh 由后端按 feature+id 从合并视图回填,供试听台英文/中文合成取词（非 words.json 字段）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestWord {
    pub feature: String,
    pub id: i64,
    pub german_word: String,
    #[serde(default)]
    pub meaning_en: Option<String>,
    #[serde(default)]
    pub meaning_zh: Option<String>,
}

/// feature(表前缀)→(合并 CTE, 视图名)。试听台回填中/英文按此查合并视图;未知前缀 None。
fn meaning_source_for_feature(feature: &str) -> Option<(&'static str, &'static str)> {
    match feature {
        "noun" => Some((ALL_WORDS_CTE, "v_all_words")),
        "verb" => Some((ALL_VERBS_CTE, "v_all_verbs")),
        "adjective" => Some((ALL_ADJECTIVES_CTE, "v_all_adjectives")),
        "special" => Some((ALL_SPECIAL_CTE, "v_all_special_words")),
        _ => None,
    }
}

/// 评测台 20 词清单：读发布包 resources/voices/_test/words.json（阶段A 预渲染脚本产出）。
/// 供前端逐词对多引擎发音对比;文件缺失时返回空数组(前端显示占位)。
/// 再按 feature+id 从合并视图回填 meaning_en/meaning_zh,支持英文/中文试听合成取词。
#[tauri::command]
pub fn get_voice_test_words(
    app: AppHandle,
    state: State<DbState>,
) -> Result<Vec<TestWord>, String> {
    let path = match resource_voices_dir(&app) {
        Some(d) => d.join("_test").join("words.json"),
        None => return Ok(Vec::new()),
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return Ok(Vec::new()),
    };
    let mut words: Vec<TestWord> =
        serde_json::from_str(&text).map_err(|e| format!("解析测试词表失败: {e}"))?;
    // 回填中/英文：按 feature 分组,每组合并视图一次拉 id→(en,zh) 映射,避免逐词重算 CTE。
    type MeaningMap = std::collections::HashMap<i64, (Option<String>, Option<String>)>;
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let mut cache: std::collections::HashMap<String, MeaningMap> = std::collections::HashMap::new();
    for w in &mut words {
        let Some((cte, view)) = meaning_source_for_feature(&w.feature) else {
            continue;
        };
        let map = cache.entry(w.feature.clone()).or_insert_with(|| {
            let sql = format!("{cte} SELECT id, meaning_en, meaning_zh FROM {view}");
            let mut m: MeaningMap = std::collections::HashMap::new();
            if let Ok(mut stmt) = conn.prepare_cached(&sql)
                && let Ok(rows) = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<String>>(2)?,
                    ))
                })
            {
                for row in rows.flatten() {
                    m.insert(row.0, (row.1, row.2));
                }
            }
            m
        });
        if let Some((en, zh)) = map.get(&w.id) {
            w.meaning_en = en.clone();
            w.meaning_zh = zh.clone();
        }
    }
    Ok(words)
}

/// 统计某引擎在两目录中的音频文件（按文件名去重,用户目录覆盖发布包同名）。
fn engine_stems(dirs: &[PathBuf], engine: &str) -> HashSet<String> {
    let mut set = HashSet::new();
    for d in dirs {
        let entries = match std::fs::read_dir(d.join(engine)) {
            Ok(rd) => rd,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let ext_ok = p
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| EXTS.contains(&x));
            if p.is_file() && ext_ok
                && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
            {
                set.insert(stem.to_string());
            }
        }
    }
    set
}

/// 词表名→音频 key 前缀（与 TABLES 白名单一致;非词表返回 None）。
/// 供「一键批量渲染」映射表名与前缀、以及单词管理检索时为命中项拼 key（阶段44）。
pub fn voice_prefix_for_table(table: &str) -> Option<&'static str> {
    match table {
        "words" => Some("noun"),
        "verbs" => Some("verb"),
        "adjectives" => Some("adjective"),
        "special_words" => Some("special"),
        _ => None,
    }
}

// (Piper 子系统已整体移除:2026-10-25 用户裁定干掉 Piper,德语仅保留 Supertonic + 系统语音)

// (Piper 多音色常量/模型定位/合成/裁剪已移除)

// (trim_leading_silence 随 Piper 一并移除)

/// 导入/编辑新词的自动补渲染已按用户 2026-10-21 第2项裁定整体废除（de/en/zh 三语导入均不渲染）；
/// 渲染统一改走配置页「一键渲染」批量通道（第3项）。曾用的 queue_render_for_new_words 已删除。

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStat {
    pub name: String,
    pub count: i64,
}

/// 语音库状态（配置页展示）：目录位置、各引擎已覆盖词数、合并词表总数。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceStatus {
    pub user_dir: String,
    pub resource_dir: Option<String>,
    pub supertonic_installed: bool,
    pub engines: Vec<EngineStat>,
    pub total_words: i64,
}

/// 词条总数:四张合并词表行数之和（覆盖率分母）。
/// 老实现逐表 query_row，合并成一条语句，避免配置页首屏在连接锁上排 4 次队。
fn total_merged_words(conn: &Connection) -> Result<i64, String> {
    let sql = format!(
        "WITH {},{},{},{} SELECT \
         (SELECT COUNT(*) FROM v_all_words) + (SELECT COUNT(*) FROM v_all_verbs) + \
         (SELECT COUNT(*) FROM v_all_adjectives) + (SELECT COUNT(*) FROM v_all_special_words)",
        ALL_WORDS_CTE.strip_prefix("WITH ").unwrap_or(ALL_WORDS_CTE),
        ALL_VERBS_CTE.strip_prefix("WITH ").unwrap_or(ALL_VERBS_CTE),
        ALL_ADJECTIVES_CTE.strip_prefix("WITH ").unwrap_or(ALL_ADJECTIVES_CTE),
        ALL_SPECIAL_CTE.strip_prefix("WITH ").unwrap_or(ALL_SPECIAL_CTE),
    );
    conn.query_row(&sql, [], |r| r.get(0)).map_err(|e| e.to_string())
}

/// 配置页统计命令：语音目录 + 各引擎覆盖词数 + 全库总词数。
#[tauri::command]
pub fn get_voice_status(app: AppHandle, state: State<DbState>) -> Result<VoiceStatus, String> {
    let dirs = audio_dirs(&app);
    let engines = ENGINES
        .iter()
        .map(|e| EngineStat {
            name: e.to_string(),
            count: engine_stems(&dirs, e).len() as i64,
        })
        .collect();
    // supertonic 运行期合成组件（exe+模型齐全才可用;缺失则前端自动降级系统语音）
    let supertonic_installed = crate::supertonic::locate_supertonic(&app).is_some();
    let total = {
        let conn = state.conn.lock().map_err(|e| e.to_string())?;
        total_merged_words(&conn)?
    };
    Ok(VoiceStatus {
        user_dir: user_voices_dir(&app)
            .map(|d| d.display().to_string())
            .unwrap_or_default(),
        resource_dir: resource_voices_dir(&app).map(|d| d.display().to_string()),
        supertonic_installed,
        engines,
        total_words: total,
    })
}

// ---------------- 第3项：每 (lang,engine) 渲染进度 + 一键批量渲染 ----------------

/// 引擎×语言是否支持运行期合成渲染。
fn engine_supported(lang: &str, engine: &str) -> bool {
    matches!(
        (engine, lang),
        ("supertonic", "de" | "en") | ("vits", "zh") | ("kokoro", "en" | "zh")
    )
}

/// 引擎渲染组件是否就位（缺失则前端禁用一键渲染）。
fn engine_installed(app: &AppHandle, engine: &str) -> bool {
    match engine {
        "supertonic" => crate::supertonic::locate_supertonic(app).is_some(),
        "vits" => crate::supertonic::locate_vits(app).is_some(),
        "kokoro" => crate::supertonic::locate_kokoro(app).is_some(),
        _ => false,
    }
}

/// 判断某 (lang,engine,sid) 的合成缓存是否已存在（命中即视为已渲染）。
fn synth_cache_hit(app: &AppHandle, lang: &str, engine: &str, key: &str, text: &str, sid: i64) -> bool {
    // 与命令端同步:Kokoro 中文折算到真实中文发音人 sid(45..52),否则文件名对不上永远判“未渲染”。
    let sid = if engine == "kokoro" { crate::supertonic::resolve_kokoro_sid(lang, sid) } else { sid };
    let fname = crate::supertonic::synth_cache_name(Some(key), lang, text, sid, 1.0);
    user_voices_dir(app)
        .map(|d| d.join(lang).join(engine).join(fname))
        .is_some_and(|p| p.is_file())
}

/// 列出目录下的文件名集合（目录不存在/不可读→空）。overview 据此把“逐词 is_file”降为“每引擎列一次目录”。
fn list_file_names(dir: &Path) -> HashSet<String> {
    let mut set = HashSet::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if let Some(n) = e.file_name().to_str() {
                set.insert(n.to_string());
            }
        }
    }
    set
}

/// 枚举全库某语言的可合成文本：(音频 key `<前缀>_<id>`, 文本);按 lang 取词列（空/NULL 跳过）。
/// de→german_word、en→meaning_en、zh→meaning_zh。
fn collect_render_texts(conn: &Connection, lang: &str) -> Result<Vec<(String, String)>, String> {
    let col = match lang {
        "de" => "german_word",
        "en" => "meaning_en",
        "zh" => "meaning_zh",
        _ => return Err(format!("不支持的渲染语言: {lang}")),
    };
    let sources: [(&str, &str, &str); 4] = [
        (ALL_WORDS_CTE, "v_all_words", "noun"),
        (ALL_VERBS_CTE, "v_all_verbs", "verb"),
        (ALL_ADJECTIVES_CTE, "v_all_adjectives", "adjective"),
        (ALL_SPECIAL_CTE, "v_all_special_words", "special"),
    ];
    let mut out = Vec::new();
    for (cte, view, prefix) in sources {
        let sql = format!("{cte} SELECT id, {col} FROM {view}");
        let mut stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?)))
            .map_err(|e| e.to_string())?;
        for row in rows.flatten() {
            if let Some(t) = row.1 {
                let t = t.trim().to_string();
                if t.is_empty() {
                    continue;
                }
                // 剔除「无实质可念文本」的词(如中文释义净化后通篇无汉字、仅剩标点/拉丁),
                // 使其不进入渲染计划、不计入未渲染——与 synth_segments 空片段判据同源。
                if crate::supertonic::synth_segments(lang, &t).join(", ").trim().is_empty() {
                    continue;
                }
                out.push((format!("{prefix}_{}", row.0), t));
            }
        }
    }
    Ok(out)
}

/// 某 (lang,engine,sid) 的渲染计划：全量清单 texts + 已缓存 rendered + 总数 total。
type RenderPlan = (Vec<(String, String)>, usize, usize);

fn render_plan(
    app: &AppHandle,
    conn: &Connection,
    lang: &str,
    engine: &str,
    sid: i64,
) -> Result<RenderPlan, String> {
    let texts = collect_render_texts(conn, lang)?;
    let total = texts.len();
    let rendered = texts.iter().filter(|(k, t)| synth_cache_hit(app, lang, engine, k, t, sid)).count();
    Ok((texts, rendered, total))
}

/// 渲染进度快照（配置页展示：支持/就位/总数/已渲染）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderStatus {
    pub lang: String,
    pub engine: String,
    pub sid: i64,
    pub supported: bool,
    pub installed: bool,
    pub total: i64,
    pub rendered: i64,
}

/// 查某 (lang,engine,sid) 的渲染进度（配置页轮询/手动刷新用）。
#[tauri::command]
pub fn get_render_status(
    app: AppHandle,
    state: State<'_, DbState>,
    lang: String,
    engine: String,
    sid: Option<i64>,
) -> Result<RenderStatus, String> {
    let sid = sid.unwrap_or(DEFAULT_DE_SID);
    let supported = engine_supported(&lang, &engine);
    let installed = engine_installed(&app, &engine);
    let (mut total, mut rendered) = (0i64, 0i64);
    if supported {
        let conn = state.conn.lock().map_err(|e| e.to_string())?;
        let (_, r, t) = render_plan(&app, &conn, &lang, &engine, sid)?;
        total = t as i64;
        rendered = r as i64;
    }
    Ok(RenderStatus { lang, engine, sid, supported, installed, total, rendered })
}

/// 并发保护：同一时刻只允许一个批量渲染任务。
static RENDERING: AtomicBool = AtomicBool::new(false);
/// 批量渲染取消标志（阶段38）：worker 每轮开头检查，命中则提前收尾并 emit `cancelled:true`。
/// `RenderGuard::drop` 与 `RENDERING` 一同复位，避免上一轮的取消请求泄漏到下一轮。
static RENDER_CANCEL: AtomicBool = AtomicBool::new(false);

/// 批量渲染“进行中”标志的 RAII 守卫：离开作用域即复位全局标志。
/// 同步段早返回、或后台 worker 线程正常结束/panic 展开时均会触发 Drop，杜绝标志泄漏导致的永久“已有任务进行中”死锁。
struct RenderGuard;
impl Drop for RenderGuard {
    fn drop(&mut self) {
        RENDERING.store(false, Ordering::Release);
        RENDER_CANCEL.store(false, Ordering::Release);
    }
}

/// 取消当前批量渲染（阶段38）：仅置标志，实际停点在 worker 的下一次循环开头。
#[tauri::command]
pub fn cancel_render() -> Result<(), String> {
    if !RENDERING.load(Ordering::Acquire) {
        return Err("NO_RENDER_JOB".into());
    }
    RENDER_CANCEL.store(true, Ordering::Release);
    Ok(())
}

/// 一键渲染剩余词：后台线程逐个调用 synthesize_word 落缓存，emit `render-progress` 事件回报进度。
/// 先同步查库算出待渲染队列（线程不能持 State 引用），再 spawn。已在渲染中则报错。
#[tauri::command]
pub fn start_render_batch(
    app: AppHandle,
    state: State<'_, DbState>,
    lang: String,
    engine: String,
    sid: Option<i64>,
) -> Result<RenderStatus, String> {
    let sid = sid.unwrap_or(DEFAULT_DE_SID);
    if !engine_supported(&lang, &engine) {
        return Err("RENDER_UNSUPPORTED".to_string());
    }
    if !engine_installed(&app, &engine) {
        return Err("RENDER_ENGINE_MISSING".to_string());
    }
    if RENDERING.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return Err("RENDER_BUSY".to_string());
    }
    // 抢占成功即持有“渲染中”所有权;由 RenderGuard 在离开作用域(同步早返回/线程结束/panic)时统一释放,无需手动 store。
    let guard = RenderGuard;
    RENDER_CANCEL.store(false, Ordering::Release);
    // 同步段：查库 + 算待渲染队列（DB 锁在块结束即释放；任一步 `?` 早返回,guard 析构复位标志）。
    let (texts, _rendered, total) = {
        let conn = state.conn.lock().map_err(|e| e.to_string())?;
        render_plan(&app, &conn, &lang, &engine, sid)?
    };
    let queue: Vec<(String, String)> = texts
        .into_iter()
        .filter(|(k, t)| !synth_cache_hit(&app, &lang, &engine, k, t, sid))
        .collect();
    // status.rendered 取「本次队列口径」已就位数,使前端进度分母 (total-rendered) 恰等于队列长度。
    let status = RenderStatus {
        lang: lang.clone(),
        engine: engine.clone(),
        sid,
        supported: true,
        installed: true,
        total: total as i64,
        rendered: (total - queue.len()) as i64,
    };
    // 全引擎统一：逐词经 synthesize_word_impl 落 `voices/<lang>/<engine>/<key>@sid-s-h.wav`(宇宙B)。
    // 与试听台/指定单词渲染/日常播放同一命名与落点,不再有 flat 单音色专线。
    // 后台线程：逐词合成落缓存（结果忽略，失败不阻断其余），定期 emit 进度。
    std::thread::spawn(move || {
        // 把渲染标志所有权移入 worker;线程正常结束或 panic 展开时,guard 析构统一复位,杜绝泄漏。
        let _guard = guard;
        let n = queue.len();
        for (i, (key, text)) in queue.into_iter().enumerate() {
            // 取消请求：立即收尾并 emit 终态（进度停在已处理数，前端据此复位 UI）
            if RENDER_CANCEL.load(Ordering::Acquire) {
                let _ = app.emit(
                    "render-progress",
                    serde_json::json!({
                        "lang": &lang, "engine": &engine, "sid": sid,
                        "processed": i, "total": n, "done": true, "cancelled": true,
                    }),
                );
                return;
            }
            // 批量渲染只生成引擎本体音频：覆盖层由交互播放命令 synthesize_word 自己优先,
            // 在此抢先返回会把用户音频当缓存写进引擎目录,「恢复默认发音」后残留副本（阶段44）。
            let _ = crate::supertonic::synthesize_word_impl(
                app.clone(),
                Some(key),
                text,
                sid,
                None,
                Some(lang.clone()),
                Some(engine.clone()),
            );
            if (i + 1) % 10 == 0 || i + 1 == n {
                let _ = app.emit(
                    "render-progress",
                    serde_json::json!({
                        "lang": &lang, "engine": &engine, "sid": sid,
                        "processed": i + 1, "total": n, "done": false,
                    }),
                );
            }
        }
        let _ = app.emit(
            "render-progress",
            serde_json::json!({
                "lang": &lang, "engine": &engine, "sid": sid,
                "processed": n, "total": n, "done": true,
            }),
        );
    });
    Ok(status)
}

// ---- 缓存统计与清理（阶段38）----

/// 单个「语言·引擎」的运行时缓存占用。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStat {
    pub lang: String,
    pub engine: String,
    pub files: i64,
    pub bytes: i64,
}

/// 整个缓存目录的汇总（dir 为绝对路径，前端直接展示）。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStats {
    pub dir: String,
    pub total_files: i64,
    pub total_bytes: i64,
    pub items: Vec<CacheStat>,
}

/// 清理结果：删除文件数与释放字节数。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearResult {
    pub removed_files: i64,
    pub freed_bytes: i64,
}

/// 运行时合成缓存判定：命名 `<key>@<sid>-s<speed>-h<hash>.wav`（含 `@` 且 `.wav` 结尾）。
/// **安全白名单**：录音包 `<table>_<id>.ogg|mp3|wav` 不含 `@`，永远不删；只清本机现合成的缓存。
fn is_runtime_cache(name: &str) -> bool {
    name.contains('@') && name.to_ascii_lowercase().ends_with(".wav")
}

/// 扫描 `<voices>/<lang>/<engine>/*` 汇总占用（目录不存在→全 0）。
fn scan_cache(root: &Path) -> CacheStats {
    let mut items: Vec<CacheStat> = Vec::new();
    let mut total_files = 0i64;
    let mut total_bytes = 0i64;
    if let Ok(langs) = std::fs::read_dir(root) {
        for lang_entry in langs.flatten() {
            let lang_dir = lang_entry.path();
            if !lang_dir.is_dir() {
                continue;
            }
            let lang = lang_entry.file_name().to_string_lossy().to_string();
            let Ok(engines) = std::fs::read_dir(&lang_dir) else { continue };
            for eng_entry in engines.flatten() {
                let eng_dir = eng_entry.path();
                if !eng_dir.is_dir() {
                    continue;
                }
                let mut files = 0i64;
                let mut bytes = 0i64;
                if let Ok(list) = std::fs::read_dir(&eng_dir) {
                    for f in list.flatten() {
                        let Ok(meta) = f.metadata() else { continue };
                        if !meta.is_file() {
                            continue;
                        }
                        files += 1;
                        bytes += meta.len() as i64;
                    }
                }
                if files > 0 {
                    total_files += files;
                    total_bytes += bytes;
                    items.push(CacheStat {
                        lang: lang.clone(),
                        engine: eng_entry.file_name().to_string_lossy().to_string(),
                        files,
                        bytes,
                    });
                }
            }
        }
    }
    items.sort_by(|a, b| a.lang.cmp(&b.lang).then(a.engine.cmp(&b.engine)));
    CacheStats {
        dir: root.to_string_lossy().to_string(),
        total_files,
        total_bytes,
        items,
    }
}

/// 缓存占用统计（阶段38）：按「语言·引擎」汇总文件数与字节数，供设置页展示。
#[tauri::command]
pub async fn get_cache_stats(app: AppHandle) -> Result<CacheStats, String> {
    let Some(root) = user_voices_dir(&app) else {
        return Ok(CacheStats {
            dir: String::new(),
            total_files: 0,
            total_bytes: 0,
            items: Vec::new(),
        });
    };
    tauri::async_runtime::spawn_blocking(move || scan_cache(&root))
        .await
        .map_err(|e| e.to_string())
}

/// 清理运行时合成缓存（仅管理员）：lang/engine 为空则清全部；只删 `is_runtime_cache` 命中的文件。
#[tauri::command]
pub fn clear_cache(
    app: AppHandle,
    state: State<'_, DbState>,
    user_id: i64,
    lang: Option<String>,
    engine: Option<String>,
) -> Result<ClearResult, String> {
    {
        let conn = state.conn.lock().map_err(|e| e.to_string())?;
        crate::commands::wm_require_admin(&conn, user_id)?;
    }
    let Some(root) = user_voices_dir(&app) else {
        return Ok(ClearResult {
            removed_files: 0,
            freed_bytes: 0,
        });
    };
    let langs: Vec<PathBuf> = match lang.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(l) => vec![root.join(l)],
        None => read_subdirs(&root),
    };
    let mut removed_files = 0i64;
    let mut freed_bytes = 0i64;
    for lang_dir in langs {
        let engs: Vec<PathBuf> = match engine.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(e) => vec![lang_dir.join(e)],
            None => read_subdirs(&lang_dir),
        };
        for eng_dir in engs {
            let Ok(list) = std::fs::read_dir(&eng_dir) else { continue };
            for f in list.flatten() {
                let path = f.path();
                if !is_runtime_cache(&f.file_name().to_string_lossy()) {
                    continue;
                }
                let size = f.metadata().map(|m| m.len() as i64).unwrap_or(0);
                if std::fs::remove_file(&path).is_ok() {
                    removed_files += 1;
                    freed_bytes += size;
                }
            }
        }
    }
    Ok(ClearResult {
        removed_files,
        freed_bytes,
    })
}

/// 列一级子目录（不存在/不可读→空）。
fn read_subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(list) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    list.flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect()
}

/// 试听/渲染仅暴露的 Kokoro 精选音色数（multi-lang v1_0 模型上限 53,只取前 N 个“音色序号”,避免试听/渲染矩阵爆炸;
/// zh 序号 0..9 会在后端折算为真实中文发音人 45..52,见 supertonic::resolve_kokoro_sid）。
const KOKORO_RENDER_VOICES: i64 = 10;

/// 某引擎参与渲染/试听的有效音色（sid）列表:Supertonic 0..9、Kokoro 前 10、VITS 仅 0。
/// zh-Kokoro 只有 8 个中文发音人（45..52）：暴露 10 个会让 sid 8/9 回绕到 45/46，
/// 与 sid 0/1 同文件同发音——既误导试听，也让“已渲染”计数虚高。
fn render_voice_sids(lang: &str, engine: &str) -> Vec<i64> {
    // 与 engine_supported 同源：不支持的 (lang,engine) 一律空集，避免概览/试听把无效组合当可渲染。
    if !engine_supported(lang, engine) {
        return Vec::new();
    }
    match engine {
        "supertonic" => (0..crate::supertonic::N_SID).collect(),
        "kokoro" => {
            let count = if lang == "zh" {
                crate::supertonic::KOKORO_ZH_VOICE_COUNT
            } else {
                KOKORO_RENDER_VOICES
            };
            (0..count.min(crate::supertonic::KOKORO_SID_MAX)).collect()
        }
        "vits" => vec![0],
        _ => Vec::new(),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderVoiceStatus {
    pub sid: i64,
    pub rendered: i64,
    pub unrendered: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderEngineStatus {
    pub engine: String,
    pub installed: bool,
    pub voices: Vec<RenderVoiceStatus>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderLangStatus {
    pub lang: String,
    pub total: i64,
    pub engines: Vec<RenderEngineStatus>,
}

/// 配置页分类渲染树:语言→发音体系→音色,每个音色在全库词表口径下的已渲染/未渲染计数。
/// 每语言只遍历一次全库 texts;每音色计数 = 按 key 命中缓存文件（引擎未就位则计 0）。
#[tauri::command]
pub async fn get_render_overview(
    app: AppHandle,
    state: State<'_, DbState>,
) -> Result<Vec<RenderLangStatus>, String> {
    // 全库哈希 + 目录列举是阻塞任务：克隆 Arc<Mutex<Connection>> 后丢进阻塞线程池，
    // 避免占主线程（否则进配置页时心跳/答题等命令全部排队）。
    let conn = state.conn.clone();
    tauri::async_runtime::spawn_blocking(move || render_overview_blocking(&app, &conn))
        .await
        .map_err(|e| format!("RENDER_OVERVIEW_JOIN: {e}"))?
}

fn render_overview_blocking(
    app: &AppHandle,
    conn: &std::sync::Arc<std::sync::Mutex<Connection>>,
) -> Result<Vec<RenderLangStatus>, String> {
    let conn = conn.lock().map_err(|e| e.to_string())?;
    // 每语言的渲染引擎按主用优先排序（zh 以 VITS 为主、Kokoro 备选）。
    let layout: [(&str, &[&str]); 3] = [
        ("de", &["supertonic"]),
        ("en", &["supertonic", "kokoro"]),
        ("zh", &["vits", "kokoro"]),
    ];
    let mut out = Vec::new();
    // 目录只解析一次复用（project_root 已缓存，避免每词重复上溯/解析）。
    let user_base = user_voices_dir(app);
    for (lang, engine_list) in layout {
        let engines: Vec<&str> = engine_list.iter().cloned().filter(|e| engine_supported(lang, e)).collect();
        if engines.is_empty() {
            continue;
        }
        let texts = collect_render_texts(&conn, lang)?;
        let total = texts.len() as i64;
        // 每词的净化文本(joined)只算一次，供该语言下所有合成引擎/音色复用（与 synth_cache_name 同规则）。
        let joined: Vec<(String, String)> = texts
            .iter()
            .map(|(k, t)| (k.clone(), crate::supertonic::synth_segments(lang, t).join(", ")))
            .collect();
        let mut eng_status = Vec::new();
        for engine in engines {
            let installed = engine_installed(app, engine);
            let sids = render_voice_sids(lang, engine);
            let voices = if !installed {
                sids.into_iter()
                    .map(|sid| RenderVoiceStatus { sid, rendered: 0, unrendered: total })
                    .collect()
            } else {
                // 全引擎统一：列一次该 (lang,engine) 缓存目录，逐词按 cache 文件名(sid+hash)判成员。
                let present = user_base
                    .as_ref()
                    .map(|u| list_file_names(&u.join(lang).join(engine)))
                    .unwrap_or_default();
                sids.into_iter()
                    .map(|sid| {
                        // Kokoro 中文文件名按真实中文发音人 sid(45..52)计算,与命令端/synth_cache_hit 同规则;展示仍用 0 基序号。
                        let fsid = if engine == "kokoro" { crate::supertonic::resolve_kokoro_sid(lang, sid) } else { sid };
                        let rendered = joined
                            .iter()
                            .filter(|(k, j)| present.contains(&crate::supertonic::cache_file_name(Some(k), j, fsid, 1.0)))
                            .count() as i64;
                        RenderVoiceStatus { sid, rendered, unrendered: total - rendered }
                    })
                    .collect()
            };
            eng_status.push(RenderEngineStatus { engine: engine.to_string(), installed, voices });
        }
        out.push(RenderLangStatus { lang: lang.to_string(), total, engines: eng_status });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "yg_voices_{tag}_{}_{:?}_{:?}",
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

    fn touch(dir: &Path, engine: &str, name: &str) {
        let d = dir.join(engine);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(name), b"fake-audio").unwrap();
    }

    #[test]
    fn find_word_audio_prefers_user_dir_then_ext_fallback() {
        let user = temp_root("user");
        let res = temp_root("res");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&res).unwrap();
        // noun_7:音频两处都有 → 用户目录优先;special_8:仅发布包有 mp3 → 扩展名兜底
        touch(&user, "supertonic", "noun_7.ogg");
        touch(&res, "supertonic", "noun_7.ogg");
        touch(&res, "supertonic", "special_8.mp3");
        let dirs = vec![user.clone(), res.clone()];
        let p = find_word_audio(&dirs, "supertonic", "noun_7").unwrap();
        assert!(p.starts_with(&user), "用户目录应优先于发布包目录");
        let p8 = find_word_audio(&dirs, "supertonic", "special_8").unwrap();
        assert_eq!(p8.to_string_lossy().rsplit('.').next().unwrap(), "mp3");
        assert!(find_word_audio(&dirs, "supertonic", "verb_999").is_none(), "缺失词条应返回 None 供前端降级");
        let _ = std::fs::remove_dir_all(&user);
        let _ = std::fs::remove_dir_all(&res);
    }
    
    #[test]
    fn installed_bundled_overrides_are_not_shadowed_by_user_dir() {
        // 安装版：用户目录只有现场合成的基线 @5 缓存，纠正发音全在随包只读资源里。
        let user = temp_root("inst_user");
        let bundled = temp_root("inst_res");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(bundled.join("override").join("de")).unwrap();
        touch(&user, "supertonic", "noun_1000008@5-s1.00-hda149c9d.wav");
        std::fs::write(
            bundled.join("override").join("de").join("noun_1000008.wav"),
            b"corrected-audio",
        )
        .unwrap();
        let dirs = audio_dirs_of(Some(user.clone()), Some(bundled.clone()));
        assert_eq!(dirs.len(), 2, "用户目录与随包资源必须是两个不同目录");
        let ovr = find_word_override(&dirs, "de", "noun_1000008").unwrap();
        assert!(ovr.starts_with(&bundled), "应命中随包纠正发音");
        // 若 resource_voices_dir 误返回用户目录，则去重后只剩一项，纠正发音将完全丢失。
        let broken = audio_dirs_of(Some(user.clone()), Some(user.clone()));
        assert_eq!(broken.len(), 1);
        assert!(find_word_override(&broken, "de", "noun_1000008").is_none());
        let _ = std::fs::remove_dir_all(&user);
        let _ = std::fs::remove_dir_all(&bundled);
    }

    #[test]
    fn valid_key_accepts_whitelisted_tables_only() {
        assert!(valid_key("noun_42"));
        assert!(valid_key("adjective_1000001"));
        assert!(!valid_key("verbs_1")); // 表名必须用白名单前缀
        assert!(!valid_key("noun_"));
        assert!(!valid_key("noun_a"));
        assert!(!valid_key("../noun_1")); // 防目录穿越
        assert!(!valid_key("noun_1/../x"));
        assert!(!valid_key("noun"));
    }

    #[test]
    fn render_voice_sids_zh_kokoro_exposes_only_mandarin_voices() {
        // 阶段37：Kokoro 中文只有 8 个发音人（真实 sid 45..52），序号再按 8 回绕会让 8/9 与 0/1 重复，
        // 故 zh 仅暴露 8 档；前端 voiceSids(engine, lang) 与本表同口径。
        assert_eq!(render_voice_sids("zh", "kokoro").len(), 8);
        assert_eq!(render_voice_sids("zh", "kokoro"), (0..8).collect::<Vec<i64>>());
        assert_eq!(render_voice_sids("en", "kokoro").len(), 10);
        assert_eq!(render_voice_sids("zh", "vits"), vec![0]);
        assert_eq!(render_voice_sids("de", "supertonic").len(), 10);
        assert!(render_voice_sids("zh", "supertonic").is_empty(), "de/en 专属引擎不得在 zh 出现");
        assert!(render_voice_sids("de", "kokoro").is_empty());
    }

    #[test]
    fn repo_root_from_skips_portable_agent_task_marker() {
        let base = temp_root("repo_root");
        let portable = base.join("app").join("release").join("YouGerm_Portable");
        std::fs::create_dir_all(base.join("app").join("src-tauri")).unwrap();
        std::fs::write(base.join("app").join("src-tauri").join("Cargo.toml"), "[package]\n").unwrap();
        std::fs::create_dir_all(&portable).unwrap();
        std::fs::write(portable.join("AGENT_TASK.md"), "portable marker").unwrap();

        assert_eq!(repo_root_from(portable.clone()), Some(base.clone()), "带 AGENT_TASK.md 的绿色版仍要认源码仓库根");
        assert_eq!(repo_root_from(portable.join("voice_data")), Some(base.clone()), "从子目录上溯同样命中");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn engine_stems_dedups_across_dirs_and_counts_exts() {
        let user = temp_root("stem_user");
        let res = temp_root("stem_res");
        touch(&user, "supertonic", "noun_1.ogg");
        touch(&res, "supertonic", "noun_1.ogg"); // 同名,去重后只算一个
        touch(&res, "supertonic", "verb_2.wav");
        touch(&res, "supertonic", "readme.txt"); // 非音频扩展名不计
        let dirs = vec![user.clone(), res.clone()];
        assert_eq!(engine_stems(&dirs, "supertonic").len(), 2);
        assert_eq!(engine_stems(&dirs, "kokoro").len(), 0);
        let _ = std::fs::remove_dir_all(&user);
        let _ = std::fs::remove_dir_all(&res);
    }

    #[test]
    fn voice_prefix_maps_tables_to_whitelist() {
        assert_eq!(voice_prefix_for_table("words"), Some("noun"));
        assert_eq!(voice_prefix_for_table("special_words"), Some("special"));
        assert_eq!(voice_prefix_for_table("users"), None);
    }

    #[test]
    fn find_word_audio_resolves_supertonic_dir() {
        // supertonic 白名单内,find_word_audio 应能发现其 wav 产物
        let res = temp_root("new_eng");
        touch(&res, "supertonic", "verb_5.wav");
        let dirs = vec![res.clone()];
        assert!(find_word_audio(&dirs, "supertonic", "verb_5").is_some());
        assert!(find_word_audio(&dirs, "supertonic", "verb_4").is_none());
        let _ = std::fs::remove_dir_all(&res);
    }

    #[test]
    fn clear_word_audio_in_purges_all_variants_without_touching_neighbors() {
        let base = temp_root("clear");
        // 同一 key 的跨语言/引擎/音色/语速/文本指纹变体（宇宙B 命名）
        touch(&base.join("zh"), "kokoro", "noun_42@45-s1.00-hab12cd34.wav");
        touch(&base.join("zh"), "kokoro", "noun_42@46-s1.00-hab12cd34.wav");
        touch(&base.join("de"), "supertonic", "noun_42@3-s0.90-hff00aa11.wav");
        touch(&base.join("en"), "kokoro", "noun_42.ogg"); // 历史 flat 命名
        // 邻居与其它词不得误删
        touch(&base.join("zh"), "kokoro", "noun_420@45-s1.00-hab12cd34.wav");
        touch(&base.join("zh"), "kokoro", "verb_42@45-s1.00-hab12cd34.wav");
        assert_eq!(clear_word_audio_in(&base, "noun_42"), 4);
        assert!(!base.join("zh").join("kokoro").join("noun_42@45-s1.00-hab12cd34.wav").exists());
        assert!(base.join("zh").join("kokoro").join("noun_420@45-s1.00-hab12cd34.wav").is_file());
        assert!(base.join("zh").join("kokoro").join("verb_42@45-s1.00-hab12cd34.wav").is_file());
        // 非法 key 不动手
        assert_eq!(clear_word_audio_in(&base, "noun_1/../x"), 0);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn clear_word_audio_all_removes_cache_and_overrides() {
        let base = temp_root("clearall");
        touch(&base.join("de"), "supertonic", "special_42@3.wav");
        touch(&base, "override/de", "special_42.ogg");
        touch(&base, "override/zh", "special_42.mp3");
        touch(&base.join("de"), "supertonic", "special_420@3.wav");
        assert_eq!(clear_word_audio_all(&base, "special_42"), 3, "1 份缓存 + 2 份覆盖应一并清掉");
        assert!(!base.join("de").join("supertonic").join("special_42@3.wav").exists());
        assert!(!base.join("override").join("de").join("special_42.ogg").exists());
        assert!(!base.join("override").join("zh").join("special_42.mp3").exists());
        assert!(base.join("de").join("supertonic").join("special_420@3.wav").is_file(), "邻居词不受影响");
        assert_eq!(clear_word_audio_all(&base, "bad/../key"), 0);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_words_json_deserializes() {
        let json = r#"[{"feature":"noun","id":7,"germanWord":"Ärztin"}]"#;
        let words: Vec<TestWord> = serde_json::from_str(json).unwrap();
        assert_eq!(words.len(), 1);
        assert_eq!(words[0].feature, "noun");
        assert_eq!(words[0].id, 7);
        assert_eq!(words[0].german_word, "Ärztin");
    }

    #[test]
    fn b64_matches_rfc4648_vectors() {
        // RFC4648 标准测试向量
        assert_eq!(b64(b""), "");
        assert_eq!(b64(b"f"), "Zg==");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert_eq!(b64(b"foo"), "Zm9v");
        assert_eq!(b64(b"foob"), "Zm9vYg==");
        assert_eq!(b64(b"fooba"), "Zm9vYmE=");
        assert_eq!(b64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn b64_decode_inverts_b64_and_accepts_padding() {
        // 与 `b64` 对称：先编再解必须逐字节还原（上传链路就是把浏览器的 base64 解回音频字节）
        for case in &[&[][..], b"f", b"fo", b"foo", b"foobar", "变音 äöü ß".as_bytes()] {
            assert_eq!(b64_decode(&b64(case)).unwrap(), case.to_vec());
        }
        assert_eq!(b64_decode("Zm9vYmFy").unwrap(), b"foobar");
        assert_eq!(b64_decode("Zm9vYg==\n").unwrap(), b"foob"); // 容忍换行拆分
        assert!(b64_decode("Zm9*YmFy").is_err()); // 非法字符
        assert!(b64_decode("A").is_err()); // 长度不足一组
    }

    /// 在任意相对路径下落一个音频文件（覆盖层目录是 `override/<lang>`，与 engine 层不同形）。
    fn touch_at(dir: &Path, name: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, b"fake-audio").unwrap();
        p
    }

    #[test]
    fn override_write_probe_list_delete_roundtrip_per_lang() {
        let root = temp_root("override");
        // 写入 de/mp3 → 探测命中 + 列表回显扩展名 + 按语言隔离
        let p = write_override_in(&root, "de", "noun_7", "mp3", b"fake-audio").unwrap();
        assert_eq!(p, root.join("override").join("de").join("noun_7.mp3"));
        let dirs = vec![root.clone()];
        assert!(find_word_override(&dirs, "de", "noun_7").is_some());
        assert!(find_word_override(&dirs, "zh", "noun_7").is_none(), "纠正只影响所在语言");
        assert_eq!(override_keys_in(&root, "de").get("noun_7").map(String::as_str), Some("mp3"));
        // 换格式重传：同一 (lang,key) 只保留一段，旧扩展名文件被替掉
        write_override_in(&root, "de", "noun_7", "aac", b"x").unwrap();
        assert!(!root.join("override").join("de").join("noun_7.mp3").exists());
        assert_eq!(override_keys_in(&root, "de").len(), 1);
        // 取消纠正：文件真的删掉
        assert_eq!(delete_override_in(&root, "de", "noun_7"), 1);
        assert!(find_word_override(&dirs, "de", "noun_7").is_none());
        // 非法入参不动手：key 越界（目录穿越）/ 非法 lang / 不在上传白名单的格式 / 空或超限
        assert!(write_override_in(&root, "de", "../noun_1", "mp3", b"x").is_err());
        assert!(write_override_in(&root, "de", "noun_1", "ogg", b"x").is_err());
        assert!(write_override_in(&root, "de-DE/../../x", "noun_1", "mp3", b"x").is_err());
        assert!(write_override_in(&root, "de", "noun_1", "mp3", b"").is_err());
        assert!(find_word_override(&dirs, "de", "users_1").is_none());
        assert_eq!(delete_override_in(&root, "de", "noun_1/../x"), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn override_wins_over_synth_cache_and_survives_clear_word_audio() {
        let root = temp_root("override_priority");
        // 同时存在：运行期合成缓存（`<lang>/<engine>/<key>@...wav`）+ 历史 flat 录音包 + 纠正覆盖层
        touch_at(&root.join("de").join("supertonic"), "noun_9@3-s1.00-hdeadbeef.wav");
        touch_at(&root.join("de").join("supertonic"), "noun_9.wav");
        write_override_in(&root, "de", "noun_9", "mp3", b"uploaded").unwrap();
        let dirs = vec![root.clone()];
        let hit = find_word_override(&dirs, "de", "noun_9").unwrap();
        assert!(hit.ends_with("noun_9.mp3"));
        // 覆盖重渲染前清缓存不得顺便删掉用户上传的发音（那不是缓存）
        assert_eq!(clear_word_audio_in(&root, "noun_9"), 2);
        assert!(find_word_override(&dirs, "de", "noun_9").is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mime_of_covers_upload_formats() {
        // 前端拿 mime 拼 data URL，错一个类型就是“上传成功但听不到声”
        assert_eq!(mime_of(Path::new("noun_1.mp3")), "audio/mpeg");
        assert_eq!(mime_of(Path::new("noun_1.wav")), "audio/wav");
        assert_eq!(mime_of(Path::new("noun_1.aac")), "audio/aac");
        assert_eq!(mime_of(Path::new("noun_1.m4a")), "audio/mp4");
        assert_eq!(mime_of(Path::new("noun_1.ogg")), "audio/ogg");
    }
}
