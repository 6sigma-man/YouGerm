//! 发布烘焙：把指定目录下的全部词库 JSON 烘焙进 Base 只读库 `resources/base.db`，
//! 使安装包自带完整词库（装机即用；运行时导入只作增量）。
//! 运行：在 src-tauri 目录执行
//!   cargo run --example bake_base_db -- "<目录1>" ["<目录2>" ...]
//! 表归类优先按对象字段判定（gender→words / verb_type|conjugation|auxiliary→verbs /
//! adjective_type|comparative→adjectives / word_class|special_detail→special_words），
//! 无法判定的回退按文件名尾缀 -n/-v/-a/-o；同表按 UNIQUE 约束 INSERT OR IGNORE 去重。
//! ⚠ 本脚本整体重建 base.db，禁止与 gen_base_db（旧 a1 种子）混用。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::Value;

// 名词联想句的版本化映射：外部种子 JSON 多数不带 gender_recog，烘焙时按词形补全。
static RECOG_MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
fn recog_for(word: &str) -> Option<String> {
    let map = RECOG_MAP.get_or_init(|| {
        serde_json::from_str(include_str!("../../json_data/gender_recog_map.json"))
            .expect("gender_recog_map.json 解析失败")
    });
    map.get(word).cloned()
}

// ============ 四表种子结构（与 gen_base_db/运行时导入一致） ============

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

// ============ 建表（沿用 gen_base_db 的 base schema，含 UNIQUE 去重约束） ============

fn create_tables(conn: &Connection) {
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
        );
        CREATE TABLE verbs (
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
        );
        CREATE TABLE adjectives (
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
        );
        CREATE TABLE special_words (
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
    .expect("建 base 四表失败");
}

// ============ 归类与写入 ============

/// 依据对象字段判定归属表；判不出返回 None（由调用方按文件名尾缀回退）。
fn classify(v: &Value) -> Option<&'static str> {
    let obj = v.as_object()?;
    let has = |k: &str| obj.contains_key(k);
    if has("gender") {
        Some("words")
    } else if has("verb_type") || has("conjugation") || has("auxiliary") || has("past_participle") {
        Some("verbs")
    } else if has("adjective_type") || has("comparative") || has("superlative") {
        Some("adjectives")
    } else if has("word_class") || has("special_detail") {
        Some("special_words")
    } else {
        None
    }
}

/// 文件名尾缀回退表：…-n/-v/-a/-o（大小写不敏感，容忍尾随空格）。
fn fallback_table(file: &Path) -> Option<&'static str> {
    let stem = file.file_stem()?.to_string_lossy().to_lowercase();
    match stem.split('-').next_back()?.trim() {
        "n" => Some("words"),
        "v" => Some("verbs"),
        "a" => Some("adjectives"),
        "o" => Some("special_words"),
        _ => None,
    }
}

fn insert_row(conn: &Connection, table: &str, v: &Value, stats: &mut Stats) {
    match table {
        "words" => {
            let s: NounSeed = serde_json::from_value(v.clone()).expect("名词结构解析失败");
            let ex = s.example.as_ref();
            let changed = conn
                .execute(
                    "INSERT OR IGNORE INTO words(german_word, gender, gender_recog, phonetic, meaning_zh, meaning_en, single_format, plural_format, module, example_de, example_phonetic, example_zh, example_en)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
                    params![
                        s.german_word, s.gender,
                        s.gender_recog.clone().or_else(|| recog_for(&s.german_word)),
                        s.phonetic, s.meaning_zh, s.meaning_en,
                        s.single_format, s.plural_format, s.module,
                        ex.and_then(|e| e.de.clone()), ex.and_then(|e| e.phonetic.clone()),
                        ex.and_then(|e| e.zh.clone()), ex.and_then(|e| e.en.clone()),
                    ],
                )
                .expect("插入 words 失败");
            stats.tally("words", changed == 1, &s.german_word);
        }
        "verbs" => {
            let s: VerbSeed = serde_json::from_value(v.clone()).expect("动词结构解析失败");
            let ex = s.example.as_ref();
            let c = s.conjugation.clone().unwrap_or_default();
            let changed = conn
                .execute(
                    "INSERT OR IGNORE INTO verbs(german_word, module, phonetic, meaning_zh, meaning_en, verb_type, separable, auxiliary, past_participle, third_person_singular_present, third_person_singular_past, original_format, example_de, example_phonetic, example_zh, example_en, conj_present_ich, conj_present_du, conj_present_er_es_sie, conj_present_ihr, conj_present_wir_sie_Sie, conj_past_ich, conj_past_du, conj_past_er_es_sie, conj_past_ihr, conj_past_wir_sie_Sie)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26)",
                    params![
                        s.german_word, s.module, s.phonetic, s.meaning_zh, s.meaning_en,
                        s.verb_type, s.separable, s.auxiliary, s.past_participle,
                        s.third_person_singular_present, s.third_person_singular_past, s.original_format,
                        ex.and_then(|e| e.de.clone()), ex.and_then(|e| e.phonetic.clone()),
                        ex.and_then(|e| e.zh.clone()), ex.and_then(|e| e.en.clone()),
                        c.present.ich, c.present.du, c.present.er_es_sie, c.present.ihr, c.present.wir_sie_sie,
                        c.past.ich, c.past.du, c.past.er_es_sie, c.past.ihr, c.past.wir_sie_sie,
                    ],
                )
                .expect("插入 verbs 失败");
            stats.tally("verbs", changed == 1, &s.german_word);
        }
        "adjectives" => {
            let s: AdjSeed = serde_json::from_value(v.clone()).expect("形容词结构解析失败");
            let ex = s.example.as_ref();
            let changed = conn
                .execute(
                    "INSERT OR IGNORE INTO adjectives(german_word, module, phonetic, meaning_zh, meaning_en, adjective_type, comparative, superlative, original_format, example_de, example_phonetic, example_zh, example_en)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
                    params![
                        s.german_word, s.module, s.phonetic, s.meaning_zh, s.meaning_en,
                        s.adjective_type, s.comparative, s.superlative, s.original_format,
                        ex.and_then(|e| e.de.clone()), ex.and_then(|e| e.phonetic.clone()),
                        ex.and_then(|e| e.zh.clone()), ex.and_then(|e| e.en.clone()),
                    ],
                )
                .expect("插入 adjectives 失败");
            stats.tally("adjectives", changed == 1, &s.german_word);
        }
        "special_words" => {
            let s: SpecialSeed = serde_json::from_value(v.clone()).expect("特殊词结构解析失败");
            let ex = s.example.as_ref();
            let d = s.special_detail.clone().unwrap_or_default();
            let changed = conn
                .execute(
                    "INSERT OR IGNORE INTO special_words(german_word, word_class, module, phonetic, meaning_zh, meaning_en, single_format, example_de, example_phonetic, example_zh, example_en, special_original, special_comparative, special_superlative, special_origin, special_note_zh, special_note_en)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
                    params![
                        s.german_word, s.word_class, s.module, s.phonetic, s.meaning_zh,
                        s.meaning_en, s.single_format,
                        ex.and_then(|e| e.de.clone()), ex.and_then(|e| e.phonetic.clone()),
                        ex.and_then(|e| e.zh.clone()), ex.and_then(|e| e.en.clone()),
                        d.original, d.comparative, d.superlative, d.origin, d.note_zh, d.note_en,
                    ],
                )
                .expect("插入 special_words 失败");
            stats.tally("special_words", changed == 1, &s.german_word);
        }
        _ => unreachable!("未知表 {table}"),
    }
}

#[derive(Default)]
struct Stats {
    parsed: u64,
    inserted: u64,
    skipped_dup: u64,
    per_table: std::collections::BTreeMap<String, u64>,
    skipped_names: Vec<String>,
}

impl Stats {
    fn tally(&mut self, table: &str, fresh: bool, word: &str) {
        self.parsed += 1;
        if fresh {
            self.inserted += 1;
            *self.per_table.entry(table.to_string()).or_default() += 1;
        } else {
            self.skipped_dup += 1;
            if self.skipped_names.len() < 40 {
                self.skipped_names.push(format!("{table}:{word}"));
            }
        }
    }
}

fn collect_json_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("读目录失败").flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_json_files(&p, out);
        } else if p.extension().map(|e| e == "json").unwrap_or(false)
            && std::fs::metadata(&p).map(|m| m.len() > 0).unwrap_or(false)
        {
            out.push(p);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        panic!("用法: cargo run --example bake_base_db -- <词库JSON目录1> [目录2 ...]");
    }
    let mut files = Vec::new();
    for a in &args {
        let p = Path::new(a);
        if p.is_dir() {
            collect_json_files(p, &mut files);
        } else if p.is_file() {
            files.push(p.to_path_buf());
        } else {
            panic!("路径不存在: {a}");
        }
    }
    files.sort();

    let db_path = Path::new("resources").join("base.db");
    std::fs::create_dir_all("resources").expect("创建 resources 目录失败");
    let _ = std::fs::remove_file(&db_path);
    let conn = Connection::open(&db_path).expect("创建 base.db 失败");
    create_tables(&conn);
    conn.execute_batch("BEGIN").unwrap();

    let mut stats = Stats::default();
    let mut seen_unclassified: HashSet<String> = HashSet::new();
    for f in &files {
        let raw = std::fs::read_to_string(f).unwrap_or_else(|e| panic!("读 {} 失败: {e}", f.display()));
        let arr: Vec<Value> = serde_json::from_str(&raw)
            .unwrap_or_else(|e| panic!("解析 {} 失败: {e}", f.display()));
        for v in &arr {
            let table = classify(v).or_else(|| fallback_table(f));
            match table {
                Some(t) => insert_row(&conn, t, v, &mut stats),
                None => {
                    let word = v.get("german_word").and_then(|w| w.as_str()).unwrap_or("?").to_string();
                    if seen_unclassified.insert(word.clone()) {
                        eprintln!("⚠ 无法归类（缺全部特征字段）: {} in {}", word, f.display());
                    }
                }
            }
        }
        println!("  已处理 {}", f.file_name().unwrap().to_string_lossy());
    }
    conn.execute_batch("COMMIT").unwrap();
    conn.execute_batch("VACUUM").unwrap();

    println!("\n✅ bake 完成: {}（{} 个文件）", db_path.display(), files.len());
    for (t, c) in &stats.per_table {
        let real: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
            .unwrap();
        println!("   {t}: 新增 {c}（表内实际 {real} 行）");
    }
    println!(
        "   解析 {} 条 | 入库 {} | 去重跳过 {} | 无法归类词数 {}",
        stats.parsed, stats.inserted, stats.skipped_dup, seen_unclassified.len()
    );
    if !stats.skipped_names.is_empty() {
        println!("   去重跳过样例(≤40): {}", stats.skipped_names.join(", "));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baked_schema_matches_runtime_cte_columns() {
        let conn = Connection::open_in_memory().unwrap();
        create_tables(&conn);
        for (table, wants) in [
            ("words", vec!["word_class", "gender_recog"]),
            ("verbs", vec!["word_class"]),
            ("adjectives", vec!["word_class"]),
        ] {
            let cols: Vec<String> = conn
                .prepare(&format!("PRAGMA table_info({table})"))
                .unwrap()
                .query_map([], |r| r.get::<_, String>(1))
                .unwrap()
                .filter_map(|x| x.ok())
                .collect();
            for want in wants {
                assert!(cols.iter().any(|c| c == want), "{table} 缺列 {want}");
            }
        }
    }

    #[test]
    fn recog_map_covers_real_words() {
        for w in ["Angst", "Haus", "Deutschland", "Verletzte"] {
            let v = recog_for(w).unwrap_or_else(|| panic!("映射缺词: {w}"));
            assert!(v.contains(';'), "{w} 的联想句格式错误: {v}");
        }
    }
}
