//! gen_voice_pack —— 阶段35 批次2：离线语音扩展包一次性制包脚本。
//! 在联网机器上运行（本脚本是唯一需要联网的环节,产物永久离线使用）；可重复运行,已有文件自动跳过（断点续传）。
//!
//! 两条流水线：
//!
//! - piper：下载 Piper 便携版（GitHub,镜像优先）+ 德语 Thorsten(high) 神经模型（HF 镜像优先）,
//!   把合并词库（base+overlay 全量）逐词合成到 `resources/voices/piper/<key>.ogg`
//!   （ffmpeg 不可用时退回 .wav,后端两种格式都能播）；
//!
//! - native：逐词查德语 Wiktionary 官方音频导出接口 Special:ExportAudio,
//!   下载母语者真人录音到 `resources/voices/native/<key>.ogg`；查不到的词跳过（运行期自动降级）。
//!
//! key 命名 = `<表名>_<id>`（noun/verb/adjective/special）,与 src/voices.rs 音频协议一致。
//!
//! 用法（CWD = src-tauri）：
//!
//! - `cargo run --release --example gen_voice_pack` 两线全做
//! - `cargo run --release --example gen_voice_pack -- piper` 只做 AI 包
//! - `cargo run --release --example gen_voice_pack -- native` 只做录音包
//!
//! 环境变量（可选,网络不佳时调整）：
//!
//! - `YG_GITHUB_MIRROR` GitHub 加速前缀,默认 `https://gh-proxy.com/`
//! - `YG_HF_MIRROR` HuggingFace 镜像域,默认 `hf-mirror.com`
//! - `YG_FFMPEG_URL` 覆盖 ffmpeg zip 地址（内置两源都失败时自救）
//!
//! 完成后把 `resources/voices/` 拷到发布目录（exe 同级 resources/voices）即可解锁配置页切换。

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use rusqlite::Connection;
use serde_json::Value;
use ureq::Agent;

const UA: &str = "YouGerm-VoicePack-Builder/1.0 (one-shot offline voice pack; runs locally, respects rate limits)";
const PIPER_ZIP_URL: &str =
    "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip";
const MODEL_BASE_URL: &str =
    "https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0/de/de_DE/thorsten/high";
const MODEL_NAME: &str = "de_DE-thorsten-high.onnx";
const FFMPEG_URLS: [&str; 2] = [
    "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
    "https://github.com/BtBN/FFmpeg/releases/download/master-main-gpl/build-ffmpeg-master-latest-win64-gpl.zip",
];
const EXPORT_AUDIO_URL: &str =
    "https://de.wiktionary.org/w/index.php?title=Special:ExportAudio&format=json&sprache=de&wort=";

/// 真人录音正确取法(2026-10-21 现网实测校正)：Special:ExportAudio 在 de.wiktionary 并不存在(404)。
/// 改用官方 MediaWiki API 的 generator=images + imageinfo,一次调用即拿到词条引用文件(含 .ogg 真人录音)的直链。
/// {}=urlencode 后的词条标题(=德语词本身)。用法:见 native_emit/native_parse。
const API_GEN_IMAGES: &str = "https://de.wiktionary.org/w/api.php?action=query&generator=images&titles={}&prop=imageinfo&iiprop=url&format=json&redirects=1&iilimit=100";

/// (音频 key 前缀, 词表名)：与 voices.rs TABLES 白名单一致。
const TABLES: [(&str, &str); 4] = [
    ("noun", "words"),
    ("verb", "verbs"),
    ("adjective", "adjectives"),
    ("special", "special_words"),
];

fn main() {
    if let Err(e) = run() {
        eprintln!("[致命] {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    // 参数：<mode> [all|piper|native,默认 all] [--scope=merged|base,默认 merged]
    // scope=base 仅收公开基础词库（发布包建议）；merged 含本机 overlay 个人导入词（需红线③单独确认）
    let mut mode = String::from("all");
    let mut scope = String::from("merged");
    for arg in std::env::args().skip(1) {
        if let Some(s) = arg.strip_prefix("--scope=") {
            scope = s.to_string();
        } else if arg == "all" || arg == "piper" || arg == "native" || arg == "native-emit" || arg == "native-parse" || arg == "native-kaikki" {
            mode = arg;
        } else {
            return Err(format!("未知参数: {arg}（用法: gen_voice_pack [all|piper|native|native-emit|native-parse|native-kaikki] [--scope=merged|base]）"));
        }
    }
    if scope != "merged" && scope != "base" {
        return Err(format!("--scope 仅支持 merged|base，收到: {scope}"));
    }
    let words = merged_word_list(scope == "merged")?;
    println!(
        "词库范围 {}：共 {} 个词（key=<表>_<id>）",
        if scope == "merged" { "merged(base+overlay 全量)" } else { "base(仅随包基础词库)" },
        words.len()
    );
    // 本地清单模式(不联网)：供 aria2 分阶段驱动。native-emit 生成 api 查询清单;native-parse 解析 JSON 生成 ogg 下载清单。
    if mode == "native-emit" {
        return native_emit(&words);
    }
    if mode == "native-parse" {
        return native_parse(&words);
    }
    if mode == "native-kaikki" {
        return native_kaikki(&words);
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(180))
        .user_agent(UA)
        .build();

    if mode == "piper" || mode == "all" {
        let (ok, skip, fail) = piper_pack(&agent, &words)?;
        println!("【Piper AI 包】新渲染 {ok} · 跳过(已存在) {skip} · 失败 {fail} → resources/voices/piper/");
    }
    if mode == "native" || mode == "all" {
        // 真人源可能整体不可达(如本机对 de.wiktionary 超时)：用短超时 + native_pack 内置连续失败熔断，避免长时间空转
        let native_agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(30))
            .user_agent(UA)
            .build();
        let (ok, skip, miss, fail) = native_pack(&native_agent, &words)?;
        println!("【真人录音包】命中 {ok} · 跳过(已存在) {skip} · 库中无录音 {miss} · 失败 {fail} → resources/voices/native/");
    }
    println!("完成。发布时把 resources/voices/ 整目录拷到 exe 同级 resources/ 下（五段确认红线另行沟通）。");
    Ok(())
}

// ---------------- 词表读取 ----------------

/// 读 base（必含）+ overlay（with_overlay 时）两库四表全量词（key 带表前缀,跨表撞号不互盖）。
/// 不做 word_edits 墓碑过滤：宁可为少数已删词多渲染一条无人引用的音频,也不冒漏词风险。
fn merged_word_list(with_overlay: bool) -> Result<BTreeMap<String, String>, String> {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    let base = find_existing(&[
        Path::new("resources/base.db"),
        Path::new("src-tauri/resources/base.db"),
    ])
    .ok_or("找不到 base.db（请在 src-tauri 目录下运行本脚本）")?;
    let conn = Connection::open(&base).map_err(|e| format!("打开 base.db 失败: {e}"))?;
    push_tables(&conn, "", &mut map)?;
    drop(conn);

    if with_overlay {
        if let Some(ov) = overlay_path() {
            let conn = Connection::open(&ov).map_err(|e| format!("打开 overlay.db 失败: {e}"))?;
            push_tables(&conn, "main.", &mut map)?;
        } else {
            println!("[提示] 未找到 overlay 库,仅按 base 词表制包（dev 机首次运行请先启动一次应用）");
        }
    }
    Ok(map)
}

fn push_tables(conn: &Connection, schema: &str, map: &mut BTreeMap<String, String>) -> Result<(), String> {
    for (prefix, table) in TABLES {
        let sql = format!("SELECT id, german_word FROM {schema}{table}");
        let mut st = conn.prepare(&sql).map_err(|e| format!("准备查询失败 {table}: {e}"))?;
        let rows = st
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| format!("查询失败 {table}: {e}"))?;
        for row in rows {
            let (id, word) = row.map_err(|e| e.to_string())?;
            map.insert(format!("{prefix}_{id}"), word);
        }
    }
    Ok(())
}

fn overlay_path() -> Option<PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    let p = Path::new(&appdata)
        .join("com.yougerm.app")
        .join("yougerm_overlay.db");
    p.is_file().then_some(p)
}

fn find_existing(cands: &[&Path]) -> Option<PathBuf> {
    cands.iter().find(|p| p.is_file()).map(|p| (*p).to_path_buf())
}

// ---------------- Piper 流水线 ----------------

fn piper_pack(agent: &Agent, words: &BTreeMap<String, String>) -> Result<(usize, usize, usize), String> {
    let tools = PathBuf::from("tools/piper");
    let (piper_exe, data_dir) = ensure_piper(agent, &tools)?;
    let model = ensure_model(agent, &tools)?;
    // YG_NO_FFMPEG=1 跳过 ffmpeg 探测/下载（gh-proxy 对大包常卡死）,直接退回 wav（后端可播,功能不受影响）。
    let no_ff = std::env::var("YG_NO_FFMPEG").map(|v| v == "1").unwrap_or(false);
    let ffmpeg: Option<PathBuf> = if no_ff { None } else { ensure_ffmpeg(agent).ok().map(|(exe, _tmp)| exe) };
    if ffmpeg.is_none() {
        println!("[提示] ffmpeg 不可用,音频将以 wav 存储（体积大 ~6 倍,功能不受影响）");
    }

    let out_dir = PathBuf::from("resources/voices/piper");
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let tmp_wav = tools.join("out.wav");

    let (mut ok, mut skip, mut fail) = (0, 0, 0);
    let total = words.len();
    for (i, (key, word)) in words.iter().enumerate() {
        if out_dir.join(format!("{key}.ogg")).is_file() || out_dir.join(format!("{key}.wav")).is_file() {
            skip += 1;
            continue;
        }
        let _ = std::fs::remove_file(&tmp_wav);
        match piper_say(&piper_exe, data_dir.as_deref(), &model, word, &tmp_wav) {
            Ok(()) => {
                let ogg = out_dir.join(format!("{key}.ogg"));
                let done = match &ffmpeg {
                    Some(ff) => match wav_to_ogg(ff, &tmp_wav, &ogg) {
                        Ok(()) => {
                            let _ = std::fs::remove_file(&tmp_wav);
                            true
                        }
                        Err(e) => {
                            eprintln!("  [转码失败] {key}: {e},保留 wav");
                            false
                        }
                    },
                    None => false,
                };
                if !done
                    && let Err(e) = std::fs::rename(&tmp_wav, out_dir.join(format!("{key}.wav")))
                {
                    eprintln!("  [写入失败] {key}: {e}");
                    fail += 1;
                    continue;
                }
                ok += 1;
            }
            Err(e) => {
                eprintln!("  [合成失败] {key}({word}): {e}");
                fail += 1;
            }
        }
        if (i + 1) % 50 == 0 {
            println!("  … {}/{total} 已处理（成功 {ok} 失败 {fail}）", ok + skip + fail);
        }
    }
    Ok((ok, skip, fail))
}

/// 调 piper 合成一词到 wav（词走 stdin 管道,避免命令行引号转义问题）。
fn piper_say(piper: &Path, data_dir: Option<&Path>, model: &Path, text: &str, wav_out: &Path) -> Result<(), String> {
    let mut cmd = Command::new(piper);
    cmd.arg("--model").arg(model).arg("--output-file").arg(wav_out);
    if let Some(d) = data_dir {
        cmd.arg("--data-dir").arg(d);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("启动 piper 失败: {e}"))?;
    if let Some(mut sin) = child.stdin.take() {
        sin.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        // drop(sin) 关闭 stdin,piper 收到 EOF 才开始处理
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() || !wav_out.is_file() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err.chars().take(160).collect());
    }
    Ok(())
}

fn wav_to_ogg(ffmpeg: &Path, wav: &Path, ogg: &Path) -> Result<(), String> {
    let st = Command::new(ffmpeg)
        .args([
            "-y", "-loglevel", "error", "-i",
            &wav.display().to_string(),
            "-c:a", "libopus", "-b:a", "48k",
            &ogg.display().to_string(),
        ])
        .status()
        .map_err(|e| e.to_string())?;
    if !st.success() {
        return Err("ffmpeg 非零退出".to_string());
    }
    Ok(())
}

fn ensure_piper(agent: &Agent, tools: &Path) -> Result<(PathBuf, Option<PathBuf>), String> {
    std::fs::create_dir_all(tools).map_err(|e| e.to_string())?;
    let exe = find_file(tools, "piper.exe").map(PathBuf::from);
    let exe = match exe {
        Some(p) => p,
        None => {
            println!("下载 Piper 便携版（GitHub 镜像优先）…");
            let zip = fetch_first(agent, &github_candidates(PIPER_ZIP_URL), 5_000_000)?;
            extract_zip(&zip, tools)?;
            find_file(tools, "piper.exe")
                .map(PathBuf::from)
                .ok_or("解压后未找到 piper.exe")?
        }
    };
    let dir = exe.parent().ok_or("piper.exe 路径异常")?.to_path_buf();
    let data = dir.join("espeak-ng-data");
    Ok((exe, data.is_dir().then_some(data)))
}

fn ensure_model(agent: &Agent, tools: &Path) -> Result<PathBuf, String> {
    let onnx = tools.join(MODEL_NAME);
    let json = tools.join(format!("{MODEL_NAME}.json"));
    if !onnx.is_file() || !json.is_file() {
        println!("下载德语 Thorsten(high) 模型（HF 镜像优先,约 110MB）…");
    }
    if !onnx.is_file() {
        let bytes = fetch_first(agent, &hf_candidates(&format!("{MODEL_BASE_URL}/{MODEL_NAME}?download=true")), 30_000_000)?;
        std::fs::write(&onnx, bytes).map_err(|e| e.to_string())?;
    }
    if !json.is_file() {
        let bytes = fetch_first(agent, &hf_candidates(&format!("{MODEL_BASE_URL}/{MODEL_NAME}.json?download=true")), 100)?;
        std::fs::write(&json, bytes).map_err(|e| e.to_string())?;
    }
    Ok(onnx)
}

/// 可选组件：任何一步失败返回 Err,调用方退回 wav 直存。
fn ensure_ffmpeg(agent: &Agent) -> Result<(PathBuf, PathBuf), String> {
    let tools = PathBuf::from("tools");
    let ff_dir = tools.join("ffmpeg");
    if let Some(p) = find_file(&tools, "ffmpeg.exe").map(PathBuf::from) {
        return Ok((p, ff_dir));
    }
    std::fs::create_dir_all(&ff_dir).map_err(|e| e.to_string())?;
    let mut urls = vec![FFMPEG_URLS[0].to_string(), FFMPEG_URLS[1].to_string()];
    if let Ok(u) = std::env::var("YG_FFMPEG_URL") {
        urls.insert(0, u);
    }
    let urls: Vec<String> = urls.iter().flat_map(|u| github_candidates(u)).collect();
    println!("下载 ffmpeg（ogg 压缩转码用,失败则退回 wav）…");
    let zip = fetch_first(agent, &urls, 10_000_000)?;
    extract_zip(&zip, &ff_dir)?;
    find_file(&ff_dir, "ffmpeg.exe")
        .map(PathBuf::from)
        .map(|p| (p, ff_dir))
        .ok_or_else(|| "解压后未找到 ffmpeg.exe".to_string())
}

/// 深度限制地查找工具文件（zip 解压后目录层级不一：piper/、ffmpeg-*/bin/）。
fn find_file(root: &Path, name: &str) -> Option<String> {
    fn walk(dir: &Path, name: &str, depth: u32) -> Option<String> {
        if depth > 3 {
            return None;
        }
        let entries = std::fs::read_dir(dir).ok()?;
        let mut subdirs = Vec::new();
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() && p.file_name().is_some_and(|n| n == name) {
                return Some(p.display().to_string());
            }
            if p.is_dir() {
                subdirs.push(p);
            }
        }
        for d in subdirs {
            if let Some(found) = walk(&d, name, depth + 1) {
                return Some(found);
            }
        }
        None
    }
    root.exists().then(|| walk(root, name, 0)).flatten()
}

// ---------------- Wikimedia 真人录音流水线 ----------------

fn native_pack(agent: &Agent, words: &BTreeMap<String, String>) -> Result<(usize, usize, usize, usize), String> {
    let out_dir = PathBuf::from("resources/voices/native");
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let (mut ok, mut skip, mut miss, mut fail) = (0, 0, 0, 0);
    // 连续网络失败熔断：de.wiktionary 不可达时快速放弃,不把 1397 词逐个打超时
    const BREAK_AFTER: usize = 12;
    let mut net_streak = 0usize;
    let total = words.len();
    for (i, (key, word)) in words.iter().enumerate() {
        if out_dir.join(format!("{key}.ogg")).is_file() || out_dir.join(format!("{key}.mp3")).is_file() {
            skip += 1;
            continue;
        }
        let api_url = format!("{EXPORT_AUDIO_URL}{}", urlencode(word));
        let info: Value = match agent.get(&api_url).call() {
            Ok(resp) => resp.into_json().unwrap_or(Value::Null),
            Err(e) => {
                eprintln!("  [查询失败] {key}({word}): {e}");
                fail += 1;
                net_streak += 1;
                if net_streak >= BREAK_AFTER {
                    eprintln!("  [熔断] 连续 {BREAK_AFTER} 次网络失败,判定 de.wiktionary 不可达,中止 native（Piper 包不受影响）");
                    break;
                }
                continue;
            }
        };
        net_streak = 0;
        let Some(ogg_url) = find_ogg_url(&info) else {
            miss += 1; // 该词维基词典无标准发音录音,留给运行期降级
            continue;
        };
        match fetch_first(agent, &[ogg_url], 1024) {
            Ok(bytes) => {
                if let Err(e) = std::fs::write(out_dir.join(format!("{key}.ogg")), bytes) {
                    eprintln!("  [写入失败] {key}: {e}");
                    fail += 1;
                } else {
                    ok += 1;
                }
            }
            Err(e) => {
                eprintln!("  [下载失败] {key}({word}): {e}");
                fail += 1;
            }
        }
        if (i + 1) % 100 == 0 {
            println!("  … {}/{total}（命中 {ok} 缺失 {miss} 失败 {fail}）", ok + skip + miss + fail);
        }
        // 限速礼貌等待（1400 词全程约 3 分钟）
        std::thread::sleep(Duration::from_millis(120));
    }
    Ok((ok, skip, miss, fail))
}

// ---------------- native aria2 阶段清单(本地生成/解析,不联网) ----------------

/// native-emit：为合并词表每个词生成一条 MediaWiki generator=images 查询 URI,
/// 写入 aria2 输入文件 tools/_dl/native/api_input.txt(out=<key>.json)。
/// aria2 负责走代理+并发+限速+断点续传把每词 JSON 落到 tools/_dl/native/api/。
fn native_emit(words: &BTreeMap<String, String>) -> Result<(), String> {
    let base = PathBuf::from("tools/_dl/native");
    std::fs::create_dir_all(base.join("api")).map_err(|e| e.to_string())?;
    let mut input = String::new();
    for (key, word) in words {
        let url = API_GEN_IMAGES.replace("{}", &urlencode(word));
        input.push_str(&url);
        input.push('\n');
        // 选项行必须缩进(aria2 输入文件约定);out 用 key 命名,与音频协议一致
        input.push_str(&format!("  out={key}.json\n"));
    }
    std::fs::write(base.join("api_input.txt"), input).map_err(|e| e.to_string())?;
    println!(
        "[native-emit] 写入 {} 条查询 URI → tools/_dl/native/api_input.txt",
        words.len()
    );
    println!("  下一步：aria2 -i api_input.txt --dir=tools/_dl/native/api --all-proxy=<代理>");
    Ok(())
}

/// native-parse：读回 tools/_dl/native/api/<key>.json,提取首个非 archive 音频直链,
/// 生成 aria2 下载清单 tools/_dl/native/ogg_input.txt(out=<key>.ogg)。同时报命中/缺失。
fn native_parse(words: &BTreeMap<String, String>) -> Result<(), String> {
    let api = PathBuf::from("tools/_dl/native/api");
    let mut input = String::new();
    let (mut hit, mut miss) = (0usize, 0usize);
    for key in words.keys() {
        let content = match std::fs::read_to_string(api.join(format!("{key}.json"))) {
            Ok(c) => c,
            Err(_) => {
                miss += 1; // 无 JSON(词页不存在/未下成) → 运行期降级
                continue;
            }
        };
        let v: Value = match serde_json::from_str(&content) {
            Ok(v) => v,
            Err(_) => {
                miss += 1;
                continue;
            }
        };
        match find_audio_url(&v) {
            Some(url) => {
                input.push_str(&url);
                input.push('\n');
                input.push_str(&format!("  out={key}.ogg\n"));
                hit += 1;
            }
            None => miss += 1, // 该词无真人录音文件
        }
    }
    let base = PathBuf::from("tools/_dl/native");
    std::fs::write(base.join("ogg_input.txt"), input).map_err(|e| e.to_string())?;
    println!("[native-parse] 命中 {hit} · 无录音/缺失 {miss} → tools/_dl/native/ogg_input.txt");
    println!("  下一步：aria2 -i ogg_input.txt --dir=resources/voices/native --all-proxy=<代理>");
    Ok(())
}

/// native-kaikki（首选、德语专属、不碰 20GB）：读本地已解压的 kaikki de-extract.jsonl（dewiktionary 提取）,
/// 预筛含 `"lang_code": "de"` 且含 `"ogg_url"` 的行,建 `小写词 → 首个德语真人音频地址` 映射,
/// 再按我们词表匹配,生成 aria2 下载清单 tools/_dl/native/kaikki_ogg_input.txt(out=<key>.ogg)。零联网。
/// 前置：先 aria2 下 de-extract.jsonl.gz 并用 gunzip_peek_de.ps1 解压为 de-extract.jsonl。
fn native_kaikki(words: &BTreeMap<String, String>) -> Result<(), String> {
    use std::io::BufRead;
    let jsonl = PathBuf::from("tools/_dl/kaikki/de-extract.jsonl");
    let file = std::fs::File::open(&jsonl)
        .map_err(|e| format!("打开 de-extract.jsonl 失败(请先解压): {e}"))?;
    let reader = std::io::BufReader::new(file);
    // 小写词 → 首个含 ogg_url 的音频地址(只取 lang_code==de)
    let mut audio_by_word: BTreeMap<String, String> = BTreeMap::new();
    let mut scanned = 0usize;
    for line in reader.lines() {
        let line = line.map_err(|e| e.to_string())?;
        scanned += 1;
        // 廉价预筛:绝大多数行不含音频/非德语,避免全量 JSON 解析
        if !line.contains("\"ogg_url\"") || !line.contains("\"lang_code\": \"de\"") {
            continue;
        }
        let v: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let word = match v.get("word").and_then(Value::as_str) {
            Some(w) => w,
            None => continue,
        };
        if let Some(sounds) = v.get("sounds").and_then(Value::as_array) {
            for s in sounds {
                if let Some(u) = s.get("ogg_url").and_then(Value::as_str)
                    && !u.is_empty()
                {
                    audio_by_word
                        .entry(word.to_lowercase())
                        .or_insert_with(|| u.to_string());
                    break;
                }
            }
        }
    }
    println!(
        "[native-kaikki] 扫描 {} 行,建立德语音频映射 {} 个词",
        scanned,
        audio_by_word.len()
    );

    let mut input = String::new();
    let mut hit = 0usize;
    let mut missed: Vec<String> = Vec::new();
    for (key, word) in words {
        match audio_by_word.get(&word.to_lowercase()) {
            Some(u) => {
                input.push_str(&pct_high_bytes(u));
                input.push('\n');
                input.push_str(&format!("  out={key}.ogg\n"));
                hit += 1;
            }
            None => missed.push(format!("{key}\t{word}")),
        }
    }
    let base = PathBuf::from("tools/_dl/native");
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    std::fs::write(base.join("kaikki_ogg_input.txt"), input).map_err(|e| e.to_string())?;
    std::fs::write(base.join("kaikki_missed.tsv"), missed.join("\n")).map_err(|e| e.to_string())?;
    println!(
        "[native-kaikki] 命中 {}/{} (未命中 {} 见 kaikki_missed.tsv) → tools/_dl/native/kaikki_ogg_input.txt",
        hit,
        words.len(),
        missed.len()
    );
    println!("  下一步：aria2 -i tools/_dl/native/kaikki_ogg_input.txt --dir=resources/voices/native --all-proxy=http://127.0.0.1:7897 -c -x8 -s8 --max-concurrent-downloads=4");
    Ok(())
}

/// 从 generator=images+imageinfo 返回 JSON 中找首个音频文件直链(.ogg/.oga/.mp3/.flac/.wav)。
/// 跳过 /archive/ 历史版本;取 query 参数前的干净 URL。
fn find_audio_url(v: &Value) -> Option<String> {
    let pages = v.get("query")?.get("pages")?.as_object()?;
    for page in pages.values() {
        let title = page.get("title").and_then(Value::as_str).unwrap_or("");
        let lower = title.to_lowercase();
        if !(lower.ends_with(".ogg")
            || lower.ends_with(".oga")
            || lower.ends_with(".mp3")
            || lower.ends_with(".flac")
            || lower.ends_with(".wav"))
        {
            continue;
        }
        let arr = page.get("imageinfo").and_then(Value::as_array)?;
        for entry in arr {
            if let Some(u) = entry.get("url").and_then(Value::as_str) {
                let clean = u.split('?').next().unwrap_or(u);
                if clean.contains("/archive/") {
                    continue; // 历史版本
                }
                return Some(normalize_wm_url(clean));
            }
        }
    }
    None
}

/// 从 ExportAudio 返回 JSON 中递归提取 .ogg 下载链接（结构曾变化,取宽松解析）。
fn find_ogg_url(v: &Value) -> Option<String> {
    match v {
        Value::Object(map) => {
            if let Some(s) = map.get("ogg").and_then(Value::as_str) {
                return Some(normalize_wm_url(s));
            }
            map.values().find_map(find_ogg_url)
        }
        Value::Array(a) => a.iter().find_map(find_ogg_url),
        _ => None,
    }
}

fn normalize_wm_url(u: &str) -> String {
    if let Some(rest) = u.strip_prefix("//") {
        format!("https://{rest}")
    } else if let Some(rest) = u.strip_prefix('/') {
        format!("https://de.wiktionary.org/{rest}")
    } else {
        u.to_string()
    }
}

// ---------------- 下载工具函数 ----------------

/// 依次尝试候选 URL,首个「体量达标」的响应即成功（体量下限防镜像返回占位页）。
fn fetch_first(agent: &Agent, urls: &[String], min_size: usize) -> Result<Vec<u8>, String> {
    let mut last = String::from("无候选地址");
    for u in urls {
        match agent.get(u).call() {
            Ok(resp) => {
                let mut buf = Vec::new();
                if resp.into_reader().read_to_end(&mut buf).is_ok() && buf.len() >= min_size {
                    return Ok(buf);
                }
                last = format!("{u}: 体量不足({}B)", buf.len());
            }
            Err(e) => last = format!("{u}: {e}"),
        }
    }
    Err(last)
}

fn extract_zip(bytes: &[u8], dest: &Path) -> Result<(), String> {
    let mut ar = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    for i in 0..ar.len() {
        let mut f = ar.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().to_string();
        if name.contains("..") {
            continue; // 防 zip 路径穿越
        }
        let out = dest.join(&name);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut dst = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut f, &mut dst).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// GitHub 直连大概率不稳：镜像前缀候选优先,直连兜底。
fn github_candidates(url: &str) -> Vec<String> {
    let mirror = std::env::var("YG_GITHUB_MIRROR")
        .unwrap_or_else(|_| "https://gh-proxy.com/".to_string());
    if mirror.is_empty() {
        vec![url.to_string()]
    } else {
        vec![format!("{mirror}{url}"), url.to_string()]
    }
}

/// HuggingFace 大陆基本不可直连：镜像域替换优先,直连兜底。
fn hf_candidates(url: &str) -> Vec<String> {
    let mirror = std::env::var("YG_HF_MIRROR").unwrap_or_else(|_| "hf-mirror.com".to_string());
    if mirror.is_empty() {
        vec![url.to_string()]
    } else {
        vec![url.replace("huggingface.co", &mirror), url.to_string()]
    }
}

/// 仅对 UTF-8 多字节(>=0x80)做百分号编码,保留 ASCII URL 结构(: / . ? = 等不动)。
/// 用于将 kaikki 里 `Special:FilePath/De-ü.ogg` 这类含变音符的链变成 aria2 可稳定取回的形式。
fn pct_high_bytes(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for b in s.as_bytes() {
        if *b >= 0x80 {
            out.push_str(&format!("%{b:02X}"));
        } else {
            out.push(*b as char);
        }
    }
    out
}

/// 极简 percent-encoding（仅保留 RFC3986 unreserved,德语变格字符必须编码）。
fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn urlencode_encodes_umlauts() {
        assert_eq!(urlencode("Hallo"), "Hallo");
        assert_eq!(urlencode("für"), "f%C3%BCr");
        assert_eq!(urlencode("Ärztin"), "%C3%84rztin");
    }

    #[test]
    fn find_ogg_url_parses_known_shapes() {
        // 真实结构：{ file, download: { file, ogg, mp3 } }
        let v = json!({"file":"Aussprache","download":{"file":"x","ogg":"//upload.wikimedia.org/a/b/De-Hallo-EGS.ogg","mp3":"//u.mp3"}});
        assert_eq!(
            find_ogg_url(&v).as_deref(),
            Some("https://upload.wikimedia.org/a/b/De-Hallo-EGS.ogg")
        );
        // 查不到词时返回 error 结构,不含 ogg
        let miss = json!({"error":{"code":"notfound"}});
        assert_eq!(find_ogg_url(&miss), None);
        // 嵌套数组也能挖到
        let arr = json!({"a":[{"ogg":"/local/x.ogg"}]});
        assert_eq!(find_ogg_url(&arr).as_deref(), Some("https://de.wiktionary.org/local/x.ogg"));
    }

    #[test]
    fn pct_high_bytes_encodes_umlaut_keeps_ascii() {
        // ASCII URL 结构不动;ü(C3 BC)/Ö(C3 96)/ß(C3 9F) 百分号编码
        assert_eq!(pct_high_bytes("https://c/Special:FilePath/De-groß.ogg"),
                   "https://c/Special:FilePath/De-gro%C3%9F.ogg");
        assert_eq!(pct_high_bytes("De-Tür.ogg"), "De-T%C3%BCr.ogg");
        assert_eq!(pct_high_bytes("plain.ogg"), "plain.ogg");
    }

    #[test]
    fn find_audio_url_picks_current_ogg_skips_archive_and_svg() {
        // 真实结构:query.pages 为对象;Datei:*.ogg 取首个非 archive 直链;svg 排除
        let v = json!({"query":{"pages":{
            "-1":{"ns":6,"title":"Datei:Disambig.svg","imageinfo":[{"url":"https://upload.wikimedia.org/x/Disambig.svg?utm=1"}]},
            "-2":{"ns":6,"title":"Datei:De-Hallo.ogg","imageinfo":[
                {"url":"https://upload.wikimedia.org/wikipedia/commons/6/6c/De-Hallo.ogg?utm_source=de"},
                {"url":"https://upload.wikimedia.org/wikipedia/commons/archive/6/6c/2019!De-Hallo.ogg"}
            ]}
        }}});
        assert_eq!(
            find_audio_url(&v).as_deref(),
            Some("https://upload.wikimedia.org/wikipedia/commons/6/6c/De-Hallo.ogg")
        );
        // 仅 svg 无音频 → None
        let noaudio = json!({"query":{"pages":{"-1":{"title":"Datei:Loudspeaker.svg","imageinfo":[{"url":"https://u/Loudspeaker.svg"}]}}}});
        assert_eq!(find_audio_url(&noaudio), None);
        // 缺页(missing,无 imageinfo) → None
        let missing = json!({"query":{"pages":{"-1":{"title":"Datei:X.ogg","missing":""}}}});
        assert_eq!(find_audio_url(&missing), None);
    }

    #[test]
    fn mirror_candidates_prefer_mirror_then_direct() {
        // SAFETY: 单线程测试内清环境变量,保证断言走默认镜像值
        unsafe {
            std::env::remove_var("YG_GITHUB_MIRROR");
            std::env::remove_var("YG_HF_MIRROR");
        }
        let g = github_candidates("https://github.com/o/r/releases/download/v/a.zip");
        assert!(g[0].starts_with("https://gh-proxy.com/https://github.com"));
        assert_eq!(g[1], "https://github.com/o/r/releases/download/v/a.zip");
        let h = hf_candidates("https://huggingface.co/x/y/resolve/v1/m.onnx");
        assert!(h[0].starts_with("https://hf-mirror.com/"));
        assert!(h[1].starts_with("https://huggingface.co/"));
    }

    #[test]
    fn table_prefixes_match_backend_whitelist() {
        // 制包 key 与 voices.rs TABLES 白名单一一对应（改名即失配,回归护栏）
        let joined = TABLES.iter().map(|t| t.0).collect::<Vec<_>>().join(",");
        assert_eq!(joined, "noun,verb,adjective,special");
    }
}
