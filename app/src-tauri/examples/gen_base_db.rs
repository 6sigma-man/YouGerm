//! 一次性生成 Base 只读库 `resources/base.db`（含五功能的初始词库）。
//! 运行：在 src-tauri 目录执行 `cargo run --example gen_base_db`
//!
//! 数据来源（app/json_data/）：
//! - words（阴阳识别+名词识记共用）：`json_formal_country_noun.json`
//! - verbs（动词识记）：            `json_formal_1018_verb.json`
//! - adjectives（形容词识记）：      `json_formal_1018_adj.json`
//! - special_words（少数词识记）：   `json_formal_1018_other.json`
//!
//! Base 库各表 ID 从 1 起，供 exe 打包；Overlay 增量从 1,000,000 起。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rusqlite::{params, Connection};
use serde::Deserialize;

static RECOG_MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
fn recog_for(word: &str) -> Option<String> {
    let map = RECOG_MAP.get_or_init(|| {
        serde_json::from_str(include_str!("../../json_data/gender_recog_map.json"))
            .expect("gender_recog_map.json 解析失败")
    });
    map.get(word).cloned()
}

/// 例句子对象（de/phonetic/zh/en），与 JSON `example` 字段对应。
#[derive(Debug, Deserialize)]
struct Example {
    #[serde(default)]
    de: Option<String>,
    #[serde(default)]
    phonetic: Option<String>,
    #[serde(default)]
    zh: Option<String>,
    #[serde(default)]
    en: Option<String>,
}

/// 定位初始数据 JSON（相对 example 运行时 cwd 的多候选路径，数据实际位于 app/json_data）。
fn locate_json(file: &str) -> PathBuf {
    let candidates = [
        Path::new("../json_data").join(file),
        Path::new("json_data").join(file),
        Path::new("app/json_data").join(file),
    ];
    for c in candidates {
        if c.exists() {
            return c;
        }
    }
    panic!("找不到 {file}，请在 src-tauri 目录运行本示例（数据位于 app/json_data/）");
}

fn read_seeds<T: serde::de::DeserializeOwned>(file: &str) -> Vec<T> {
    let path = locate_json(file);
    let raw = std::fs::read_to_string(&path).expect("读取 JSON 失败");
    serde_json::from_str(&raw).expect("JSON 解析失败")
}

// ============ words（名词：阴阳识别 + 名词识记）============

#[derive(Debug, Deserialize)]
struct NounSeed {
    german_word: String,
    gender: String,
    #[serde(default)]
    gender_recog: Option<String>,
    #[serde(default)]
    module: Option<String>,
    #[serde(default)]
    phonetic: Option<String>,
    #[serde(default)]
    meaning_zh: Option<String>,
    #[serde(default)]
    meaning_en: Option<String>,
    #[serde(default)]
    single_format: Option<String>,
    #[serde(default)]
    plural_format: Option<String>,
    #[serde(default)]
    example: Option<Example>,
}

fn build_words(conn: &Connection) {
    conn.execute_batch(
        "CREATE TABLE words (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            german_word TEXT NOT NULL,
            gender TEXT NOT NULL CHECK(gender IN ('der', 'die', 'das')),
            phonetic TEXT,
            meaning_zh TEXT,
            meaning_en TEXT,
            single_format TEXT,
            plural_format TEXT,
            module TEXT,
            example_de TEXT,
            example_phonetic TEXT,
            example_zh TEXT,
            example_en TEXT,
            word_class TEXT NOT NULL DEFAULT 'noun',
            gender_recog TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(german_word, gender)
        );",
    )
    .expect("建 words 表失败");
    let seeds: Vec<NounSeed> = read_seeds("json_formal_country_noun.json");
    let mut stmt = conn
        .prepare_cached(
            "INSERT OR IGNORE INTO words(german_word, gender, gender_recog, phonetic, meaning_zh, meaning_en, single_format, plural_format, module, example_de, example_phonetic, example_zh, example_en)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
        )
        .expect("准备 words 插入失败");
    for s in &seeds {
        let ex = s.example.as_ref();
        stmt.execute(params![
            s.german_word,
            s.gender,
            s.gender_recog.clone().or_else(|| recog_for(&s.german_word)),
            s.phonetic,
            s.meaning_zh,
            s.meaning_en,
            s.single_format,
            s.plural_format,
            s.module,
            ex.and_then(|e| e.de.clone()),
            ex.and_then(|e| e.phonetic.clone()),
            ex.and_then(|e| e.zh.clone()),
            ex.and_then(|e| e.en.clone()),
        ])
        .expect("插入 words 失败");
    }
    println!("  words: {} 条", seeds.len());
}

// ============ verbs（动词识记）============

/// 变位人称集（现在/过去各 5 键）。
#[derive(Debug, Deserialize, Default, Clone)]
struct PersonSet {
    #[serde(default)]
    ich: Option<String>,
    #[serde(default)]
    du: Option<String>,
    #[serde(default)]
    er_es_sie: Option<String>,
    #[serde(default)]
    ihr: Option<String>,
    #[serde(default, rename = "wir_sie_Sie")]
    wir_sie_sie: Option<String>,
}

#[derive(Debug, Deserialize, Default, Clone)]
struct Conjugation {
    #[serde(default)]
    present: PersonSet,
    #[serde(default)]
    past: PersonSet,
}

#[derive(Debug, Deserialize)]
struct VerbSeed {
    german_word: String,
    #[serde(default)]
    module: Option<String>,
    #[serde(default)]
    phonetic: Option<String>,
    #[serde(default)]
    meaning_zh: Option<String>,
    #[serde(default)]
    meaning_en: Option<String>,
    #[serde(default)]
    verb_type: Option<String>,
    #[serde(default)]
    separable: bool,
    #[serde(default)]
    auxiliary: Option<String>,
    #[serde(default)]
    past_participle: Option<String>,
    #[serde(default)]
    third_person_singular_present: Option<String>,
    #[serde(default)]
    third_person_singular_past: Option<String>,
    #[serde(default)]
    original_format: Option<String>,
    #[serde(default)]
    example: Option<Example>,
    #[serde(default)]
    conjugation: Option<Conjugation>,
}

fn build_verbs(conn: &Connection) {
    conn.execute_batch(
        "CREATE TABLE verbs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            german_word TEXT NOT NULL,
            module TEXT,
            phonetic TEXT,
            meaning_zh TEXT,
            meaning_en TEXT,
            verb_type TEXT,
            separable INTEGER,
            auxiliary TEXT,
            past_participle TEXT,
            third_person_singular_present TEXT,
            third_person_singular_past TEXT,
            original_format TEXT,
            example_de TEXT,
            example_phonetic TEXT,
            example_zh TEXT,
            example_en TEXT,
            conj_present_ich TEXT,
            conj_present_du TEXT,
            conj_present_er_es_sie TEXT,
            conj_present_ihr TEXT,
            conj_present_wir_sie_Sie TEXT,
            conj_past_ich TEXT,
            conj_past_du TEXT,
            conj_past_er_es_sie TEXT,
            conj_past_ihr TEXT,
            conj_past_wir_sie_Sie TEXT,
            word_class TEXT NOT NULL DEFAULT 'verb',
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(german_word)
        );",
    )
    .expect("建 verbs 表失败");
    let seeds: Vec<VerbSeed> = read_seeds("json_formal_1018_verb.json");
    let mut stmt = conn
        .prepare_cached(
            "INSERT OR IGNORE INTO verbs(german_word, module, phonetic, meaning_zh, meaning_en, verb_type, separable, auxiliary, past_participle, third_person_singular_present, third_person_singular_past, original_format, example_de, example_phonetic, example_zh, example_en, conj_present_ich, conj_present_du, conj_present_er_es_sie, conj_present_ihr, conj_present_wir_sie_Sie, conj_past_ich, conj_past_du, conj_past_er_es_sie, conj_past_ihr, conj_past_wir_sie_Sie)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26)",
        )
        .expect("准备 verbs 插入失败");
    for s in &seeds {
        let ex = s.example.as_ref();
        let c = s.conjugation.clone().unwrap_or_default();
        stmt.execute(params![
            s.german_word,
            s.module,
            s.phonetic,
            s.meaning_zh,
            s.meaning_en,
            s.verb_type,
            s.separable,
            s.auxiliary,
            s.past_participle,
            s.third_person_singular_present,
            s.third_person_singular_past,
            s.original_format,
            ex.and_then(|e| e.de.clone()),
            ex.and_then(|e| e.phonetic.clone()),
            ex.and_then(|e| e.zh.clone()),
            ex.and_then(|e| e.en.clone()),
            c.present.ich,
            c.present.du,
            c.present.er_es_sie,
            c.present.ihr,
            c.present.wir_sie_sie,
            c.past.ich,
            c.past.du,
            c.past.er_es_sie,
            c.past.ihr,
            c.past.wir_sie_sie,
        ])
        .expect("插入 verbs 失败");
    }
    println!("  verbs: {} 条", seeds.len());
}

// ============ adjectives（形容词识记）============

#[derive(Debug, Deserialize)]
struct AdjSeed {
    german_word: String,
    #[serde(default)]
    module: Option<String>,
    #[serde(default)]
    phonetic: Option<String>,
    #[serde(default)]
    meaning_zh: Option<String>,
    #[serde(default)]
    meaning_en: Option<String>,
    #[serde(default)]
    adjective_type: Option<String>,
    #[serde(default)]
    comparative: Option<String>,
    #[serde(default)]
    superlative: Option<String>,
    #[serde(default)]
    original_format: Option<String>,
    #[serde(default)]
    example: Option<Example>,
}

fn build_adjectives(conn: &Connection) {
    conn.execute_batch(
        "CREATE TABLE adjectives (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            german_word TEXT NOT NULL,
            module TEXT,
            phonetic TEXT,
            meaning_zh TEXT,
            meaning_en TEXT,
            adjective_type TEXT,
            comparative TEXT,
            superlative TEXT,
            original_format TEXT,
            example_de TEXT,
            example_phonetic TEXT,
            example_zh TEXT,
            example_en TEXT,
            word_class TEXT NOT NULL DEFAULT 'adjective',
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(german_word)
        );",
    )
    .expect("建 adjectives 表失败");
    let seeds: Vec<AdjSeed> = read_seeds("json_formal_1018_adj.json");
    let mut stmt = conn
        .prepare_cached(
            "INSERT OR IGNORE INTO adjectives(german_word, module, phonetic, meaning_zh, meaning_en, adjective_type, comparative, superlative, original_format, example_de, example_phonetic, example_zh, example_en)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
        )
        .expect("准备 adjectives 插入失败");
    for s in &seeds {
        let ex = s.example.as_ref();
        stmt.execute(params![
            s.german_word,
            s.module,
            s.phonetic,
            s.meaning_zh,
            s.meaning_en,
            s.adjective_type,
            s.comparative,
            s.superlative,
            s.original_format,
            ex.and_then(|e| e.de.clone()),
            ex.and_then(|e| e.phonetic.clone()),
            ex.and_then(|e| e.zh.clone()),
            ex.and_then(|e| e.en.clone()),
        ])
        .expect("插入 adjectives 失败");
    }
    println!("  adjectives: {} 条", seeds.len());
}

// ============ special_words（少数词识记）============

#[derive(Debug, Deserialize, Default, Clone)]
struct SpecialDetail {
    #[serde(default)]
    original: Option<String>,
    #[serde(default)]
    comparative: Option<String>,
    #[serde(default)]
    superlative: Option<String>,
    #[serde(default)]
    origin: Option<String>,
    #[serde(default)]
    note_zh: Option<String>,
    #[serde(default)]
    note_en: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SpecialSeed {
    german_word: String,
    #[serde(default)]
    word_class: Option<String>,
    #[serde(default)]
    module: Option<String>,
    #[serde(default)]
    phonetic: Option<String>,
    #[serde(default)]
    meaning_zh: Option<String>,
    #[serde(default)]
    meaning_en: Option<String>,
    #[serde(default)]
    single_format: Option<String>,
    #[serde(default)]
    example: Option<Example>,
    #[serde(default)]
    special_detail: Option<SpecialDetail>,
}

fn build_special(conn: &Connection) {
    conn.execute_batch(
        "CREATE TABLE special_words (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            german_word TEXT NOT NULL,
            word_class TEXT,
            module TEXT,
            phonetic TEXT,
            meaning_zh TEXT,
            meaning_en TEXT,
            single_format TEXT,
            example_de TEXT,
            example_phonetic TEXT,
            example_zh TEXT,
            example_en TEXT,
            special_original TEXT,
            special_comparative TEXT,
            special_superlative TEXT,
            special_origin TEXT,
            special_note_zh TEXT,
            special_note_en TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(german_word)
        );",
    )
    .expect("建 special_words 表失败");
    let seeds: Vec<SpecialSeed> = read_seeds("json_formal_1018_other.json");
    let mut stmt = conn
        .prepare_cached(
            "INSERT OR IGNORE INTO special_words(german_word, word_class, module, phonetic, meaning_zh, meaning_en, single_format, example_de, example_phonetic, example_zh, example_en, special_original, special_comparative, special_superlative, special_origin, special_note_zh, special_note_en)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
        )
        .expect("准备 special_words 插入失败");
    for s in &seeds {
        let ex = s.example.as_ref();
        let d = s.special_detail.clone().unwrap_or_default();
        stmt.execute(params![
            s.german_word,
            s.word_class,
            s.module,
            s.phonetic,
            s.meaning_zh,
            s.meaning_en,
            s.single_format,
            ex.and_then(|e| e.de.clone()),
            ex.and_then(|e| e.phonetic.clone()),
            ex.and_then(|e| e.zh.clone()),
            ex.and_then(|e| e.en.clone()),
            d.original,
            d.comparative,
            d.superlative,
            d.origin,
            d.note_zh,
            d.note_en,
        ])
        .expect("插入 special_words 失败");
    }
    println!("  special_words: {} 条", seeds.len());
}

fn main() {
    let out_dir = std::path::Path::new("resources");
    std::fs::create_dir_all(out_dir).expect("创建 resources 目录失败");
    let db_path = out_dir.join("base.db");
    let _ = std::fs::remove_file(&db_path);

    let conn = Connection::open(&db_path).expect("创建 base.db 失败");
    conn.execute_batch("BEGIN").unwrap();
    build_words(&conn);
    build_verbs(&conn);
    build_adjectives(&conn);
    build_special(&conn);
    conn.execute_batch("COMMIT").unwrap();

    let mut report = Vec::new();
    for t in ["words", "verbs", "adjectives", "special_words"] {
        let c: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
            .unwrap();
        report.push(format!("{t}={c}"));
    }
    println!(
        "✅ base.db 生成完成: {} | {}",
        db_path.display(),
        report.join(", ")
    );
}
