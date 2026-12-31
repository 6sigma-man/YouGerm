//! Tauri 命令层。数据库访问统一走 `DbState`（overlay 连接，ATTACH 了 base）。
//! 五功能通用引擎：所有命令按 `feature` 选择对应词表 / 视图 / 题型，并给行为表加 feature 维度。

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Row};
use tauri::AppHandle;
use tauri::Emitter;
use tauri::Manager;
use tauri::State;

use crate::db::{
    all_cross_cte, DbState, ALL_ADJECTIVES_CTE, ALL_PLURAL_CTE, ALL_SPECIAL_CTE, ALL_VERBS_CTE,
    ALL_WORDS_CTE,
};
use crate::models::{
    ContentItem, DetailItem, Example, Feature, FeatureCount, HistoryRecord, ImportHistoryRow,
    ImportStats, LearningCounts, AuditCounts, MistakeWordDto, SceneMainInfo, SceneSelection, WordSceneInfo,
    Capsule, GrowthProfile, LeaderboardEntry, MemoryEntry, ModuleInfo, Question,
    QuizOption, RandomWord, Section, Entry, TestDetailDto, TestResult, UsageInfo, User, WordMapItem,
    WordMapTableHits, WordSearchHit, WordTableCounts, ModuleTypeCount,
};
use crate::scene;

// ============ feature → 表/视图 映射 ============

pub(crate) fn cte(f: Feature) -> &'static str {
    match f {
        Feature::Gender | Feature::Noun => ALL_WORDS_CTE,
        Feature::Plural => ALL_PLURAL_CTE,
        Feature::Verb => ALL_VERBS_CTE,
        Feature::Adjective => ALL_ADJECTIVES_CTE,
        Feature::Special => ALL_SPECIAL_CTE,
    }
}

pub(crate) fn view(f: Feature) -> &'static str {
    match f {
        Feature::Gender | Feature::Noun => "v_all_words",
        Feature::Plural => "v_all_plural",
        Feature::Verb => "v_all_verbs",
        Feature::Adjective => "v_all_adjectives",
        Feature::Special => "v_all_special_words",
    }
}

/// 复数识别只能从「有复数词形的名词」视图取词：跨表统一视图含其它三表（无 plural_format）
/// 和无复数名词，会让 assemble_plural 把单数原词当正确复数出题，故对该功能一律禁用跨表。
/// 阴阳识别同理禁用：跨表行的 gender=''（动词/形容词/其他词），der/die/das 题无正确答案必判错，
/// 且会把非 words 表 id 写进 gender 台账，与 words 表同号词撞 id 污染单表口径。
fn cross_allowed(f: Feature) -> bool {
    f != Feature::Plural && f != Feature::Gender
}

/// 跨表场景查询改用四表统一视图；关闭（或功能不支持跨表）时保持单表合并 CTE。
fn cte_of(f: Feature, cross_table: bool) -> String {
    if cross_allowed(f) && cross_table {
        all_cross_cte()
    } else {
        cte(f).to_string()
    }
}

fn view_of(f: Feature, cross_table: bool) -> &'static str {
    if cross_allowed(f) && cross_table {
        "v_cross_all"
    } else {
        view(f)
    }
}

/// 跨表只在“按场景取词”时生效：全部/模块范围仍保持当前功能对应单表口径；复数识别恒不跨表。
fn cross_active(f: Feature, cross_table: bool, scenes: Option<&[String]>) -> bool {
    cross_allowed(f) && cross_table && scenes.is_some_and(|s| !s.is_empty())
}

/// feature 的字符串键（与 serde 序列化一致），供 import_history 记录。
fn feature_key(f: Feature) -> &'static str {
    match f {
        Feature::Gender => "gender",
        Feature::Plural => "plural",
        Feature::Noun => "noun",
        Feature::Verb => "verb",
        Feature::Adjective => "adjective",
        Feature::Special => "special",
    }
}

/// 物理表对应的全部台账 feature 键：words 表被 gender/plural/noun 三功能共享，
/// 删词必须清全，否则 gender/plural 的 srs_plan/listen_progress 悬空致复习红点虚高（审计修复·中危3）。
fn feature_keys_of_table(table: &str) -> &'static [&'static str] {
    match table {
        "words" => &["gender", "plural", "noun"],
        "verbs" => &["verb"],
        "adjectives" => &["adjective"],
        "special_words" => &["special"],
        _ => &[],
    }
}

/// “已学过”词 id 子查询：仅计学习模式作答标记（learned_words），且按 feature 隔离。
/// 位置参 ?1 = user_id。
fn learned_sub(f: Feature) -> String {
    format!(
        "SELECT lw.word_id FROM main.learned_words lw WHERE lw.user_id = ?1 AND lw.feature = '{}'",
        f.as_str()
    )
}

/// “已测试过”词 id 子查询：历史测试作答明细（test_details⋈test_records），按 feature 隔离。
/// 阶段31：测试模式选块口径。位置参 ?1 = user_id。
/// 阶段35：叠加「一键重置」基线；cleared_record_id>0 时优先按自增 id 判定，
/// 避免 CURRENT_TIMESTAMP 秒级精度导致「重置后同秒作答」被误排除（历史基线仍兼容 cleared_at）。
fn tested_sub(f: Feature) -> String {
    let feat = f.as_str();
    format!(
        "SELECT d.word_id FROM main.test_details d JOIN main.test_records r ON r.id = d.record_id \
         WHERE r.user_id = ?1 AND d.feature = '{feat}' \
         AND ((COALESCE((SELECT cleared_record_id FROM main.test_scope_reset WHERE user_id = ?1 AND feature = '{feat}'), 0) > 0 \
              AND r.id > (SELECT cleared_record_id FROM main.test_scope_reset WHERE user_id = ?1 AND feature = '{feat}')) \
              OR r.created_at > COALESCE((SELECT cleared_at FROM main.test_scope_reset WHERE user_id = ?1 AND feature = '{feat}'), '0000-01-01 00:00:00'))"
    )
}

/// 各模式选围（用户 2026-10-20;改双屏后 listened/unlistened 为第一屏选块,可叠加自选模块限定）：
/// source 自带模式前缀 `listen_*` / `dictate_*` / `flash_*` / `test_*` / `learn_*`，
/// kind ∈ listened（已练）/ unlistened（未练）/ mistake（该模式错题本）。
/// test/learn 仅用 mistake（其 listened/unlistened 块另走 tested/untested、learned/unlearned）。
/// 不合法返 None。
fn parse_mode_source(source: &str) -> Option<(&'static str, &'static str)> {
    for m in ["listen", "dictate", "flash", "test", "learn"] {
        for k in ["listened", "unlistened", "mistake"] {
            if source == format!("{m}_{k}") {
                return Some((m, k));
            }
        }
    }
    None
}

/// listen_progress 台账词 id 子查询：位置参 ?1 = user_id；only_wrong 时仅当前错（last_wrong 非空）。
fn mode_seen_sub(f: Feature, mode: &str, only_wrong: bool) -> String {
    let extra = if only_wrong { " AND p.last_wrong <> ''" } else { "" };
    format!(
        "SELECT p.word_id FROM main.listen_progress p \
         WHERE p.user_id = ?1 AND p.feature = '{}' AND p.mode = '{}'{extra}",
        f.as_str(),
        mode
    )
}

/// 听力/听写作答记账 SQL（命令与单测共用，防口径漂移）。
pub(crate) fn mode_answer_sql() -> &'static str {
    "INSERT INTO main.listen_progress(user_id, word_id, feature, mode, last_wrong, updated_at) \
     VALUES(?1,?2,?3,?4,?5, CURRENT_TIMESTAMP) \
     ON CONFLICT(user_id, word_id, feature, mode) \
     DO UPDATE SET last_wrong = excluded.last_wrong, updated_at = CURRENT_TIMESTAMP"
}

/// 把模块列表拼成安全的 WHERE 片段（单引号转义防注入）；空列表→恒不匹配 `0=1`。
fn module_where(modules: &[String]) -> String {
    if modules.is_empty() {
        return "0=1".to_string();
    }
    let list = modules
        .iter()
        .map(|m| format!("'{}'", m.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(",");
    format!("module IN ({list})")
}

/// 把子场景 id 列表拼成安全的 EXISTS 片段（表别名固定为 w）；空列表→恒不匹配。
/// cross_table=true 时按统一视图的 src_table 精确匹配来源表，实现跨表取关联词。
fn scene_where(f: Feature, scenes: &[String], cross_table: bool) -> String {
    if scenes.is_empty() {
        return "0=1".to_string();
    }
    let cross = cross_allowed(f) && cross_table;
    let table_cond = if cross {
        "ws.table_name = w.src_table".to_string()
    } else {
        format!("ws.table_name = '{}'", table_of_feature(f))
    };
    let list = scenes
        .iter()
        .map(|s| format!("'{}'", s.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "EXISTS (SELECT 1 FROM main.word_scene ws WHERE {table_cond} AND ws.row_id = w.id AND ws.sub_id IN ({list}))"
    )
}

/// 可选模块过滤片段（带前导 AND）。Some(空列表)=用户未选任何模块 → 恒不匹配，
/// 与 module_where/计数路口径一致；None 才是不加过滤（审计修复·中危4）。
fn module_filter(modules: Option<&[String]>) -> String {
    match modules {
        Some(ms) if ms.is_empty() => " AND 0=1".to_string(),
        Some(ms) => format!(" AND {}", module_where(ms)),
        None => String::new(),
    }
}

/// 可选场景过滤片段（带前导 AND）；与模块过滤可叠加，前端同一时刻只启用一种。
/// Some(空列表) 同 module_filter：恒不匹配（scene_where 内部已处理空→0=1）。
fn scene_filter(f: Feature, scenes: Option<&[String]>, cross_table: bool) -> String {
    match scenes {
        Some(ss) => format!(" AND {}", scene_where(f, ss, cross_table)),
        None => String::new(),
    }
}

// ============ 轻量洗牌（无 rand 依赖）============

pub(crate) struct Xor(u64);
impl Xor {
    pub(crate) fn new() -> Self {
        let s = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Xor(if s == 0 { 1 } else { s })
    }
    pub(crate) fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

pub(crate) fn shuffle<T>(v: &mut [T], r: &mut Xor) {
    for i in (1..v.len()).rev() {
        let j = (r.next() % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
}

// ============ 行 → 通用内容项 ============

fn ec(row: &Row, key: &str, col: &str) -> rusqlite::Result<Entry> {
    Ok(Entry {
        key: key.to_string(),
        value: row.get::<_, Option<String>>(col)?.unwrap_or_default(),
    })
}

fn ebool(row: &Row, key: &str, col: &str) -> rusqlite::Result<Entry> {
    let v: Option<i64> = row.get(col)?;
    Ok(Entry {
        key: key.to_string(),
        value: if v.unwrap_or(0) != 0 { "1" } else { "0" }.to_string(),
    })
}

fn build_example(row: &Row) -> rusqlite::Result<Option<Example>> {
    let de: Option<String> = row.get("example_de")?;
    let phonetic: Option<String> = row.get("example_phonetic")?;
    let zh: Option<String> = row.get("example_zh")?;
    let en: Option<String> = row.get("example_en")?;
    if de.is_none() && phonetic.is_none() && zh.is_none() && en.is_none() {
        Ok(None)
    } else {
        Ok(Some(Example {
            de,
            phonetic,
            zh,
            en,
        }))
    }
}

pub(crate) fn build_item(f: Feature, row: &Row) -> rusqlite::Result<ContentItem> {
    // 跨表统一视图行带 src_table：按其还原原生 feature——sections 取对应表的列组装，
    // 台账/音频 key 也用原生 feature，避免四表自增 id 撞号交叉污染（审计修复·高危1）。
    let eff = match row.get::<_, Option<String>>("src_table").ok().flatten().as_deref() {
        Some("verbs") => Feature::Verb,
        Some("adjectives") => Feature::Adjective,
        Some("special_words") => Feature::Special,
        _ => f, // words 行或单表查询（无该列）：维持当前功能（gender/plural/noun 同源）
    };
    let (gender, sections): (Option<String>, Vec<Section>) = match eff {
        Feature::Gender | Feature::Noun => {
            let g: String = row.get("gender")?;
            let mut sections = vec![Section {
                group: "number".into(),
                entries: vec![
                    ec(row, "single_format", "single_format")?,
                    ec(row, "plural_format", "plural_format")?,
                ],
            }];
            let recog = ec(row, "gender_recog", "gender_recog")?;
            if !recog.value.trim().is_empty() {
                sections.push(Section {
                    group: "recog".into(),
                    entries: vec![recog],
                });
            }
            (Some(g), sections)
        }
        Feature::Plural => {
            let g: String = row.get("gender")?;
            (
                Some(g),
                vec![Section {
                    group: "number".into(),
                    entries: vec![
                        ec(row, "single_format", "single_format")?,
                        ec(row, "plural_format", "plural_format")?,
                    ],
                }],
            )
        }
        Feature::Verb => (
            None,
            vec![
                Section {
                    group: "info".into(),
                    entries: vec![
                        ec(row, "verb_type", "verb_type")?,
                        ebool(row, "separable", "separable")?,
                        ec(row, "auxiliary", "auxiliary")?,
                        ec(row, "past_participle", "past_participle")?,
                        ec(row, "third_person_singular_present", "third_person_singular_present")?,
                        ec(row, "third_person_singular_past", "third_person_singular_past")?,
                        ec(row, "original_format", "original_format")?,
                    ],
                },
                Section {
                    group: "conjugation".into(),
                    entries: vec![
                        ec(row, "present.ich", "conj_present_ich")?,
                        ec(row, "present.du", "conj_present_du")?,
                        ec(row, "present.er_es_sie", "conj_present_er_es_sie")?,
                        ec(row, "present.ihr", "conj_present_ihr")?,
                        ec(row, "present.wir_sie_Sie", "conj_present_wir_sie_Sie")?,
                        ec(row, "past.ich", "conj_past_ich")?,
                        ec(row, "past.du", "conj_past_du")?,
                        ec(row, "past.er_es_sie", "conj_past_er_es_sie")?,
                        ec(row, "past.ihr", "conj_past_ihr")?,
                        ec(row, "past.wir_sie_Sie", "conj_past_wir_sie_Sie")?,
                    ],
                },
            ],
        ),
        Feature::Adjective => (
            None,
            vec![
                Section {
                    group: "info".into(),
                    entries: vec![ec(row, "adjective_type", "adjective_type")?],
                },
                // 比较级/最高级/原级：同值同色的比较组（测试模式也常显，不泄露含义答案）
                Section {
                    group: "degree".into(),
                    entries: vec![
                        ec(row, "comparative", "comparative")?,
                        ec(row, "superlative", "superlative")?,
                        ec(row, "original_format", "original_format")?,
                    ],
                },
            ],
        ),
        Feature::Special => (
            None,
            vec![
                Section {
                    group: "info".into(),
                    entries: vec![
                        ec(row, "word_class", "word_class")?,
                        ec(row, "single_format", "single_format")?,
                    ],
                },
                Section {
                    group: "detail".into(),
                    entries: vec![
                        ec(row, "original", "special_original")?,
                        ec(row, "comparative", "special_comparative")?,
                        ec(row, "superlative", "special_superlative")?,
                        ec(row, "origin", "special_origin")?,
                        ec(row, "note_zh", "special_note_zh")?,
                        ec(row, "note_en", "special_note_en")?,
                    ],
                },
            ],
        ),
    };
    Ok(ContentItem {
        id: row.get("id")?,
        feature: eff,
        german_word: row.get("german_word")?,
        phonetic: row.get("phonetic")?,
        module: row.get("module")?,
        meaning_zh: row.get("meaning_zh")?,
        meaning_en: row.get("meaning_en")?,
        gender,
        example: build_example(row)?,
        sections,
    })
}

/// 在 feature 对应视图上跑一条 `SELECT w.* ...` 取回内容项。uid=Some 时 ?1=user_id。
pub(crate) fn query_items(
    conn: &Connection,
    f: Feature,
    sql: &str,
    uid: Option<i64>,
) -> Result<Vec<ContentItem>, String> {
    let mut stmt = conn.prepare_cached(sql).map_err(|e| e.to_string())?;
    let items: Vec<ContentItem> = match uid {
        Some(u) => stmt
            .query_map(params![u], |row| build_item(f, row))
            .map_err(|e| e.to_string())?
            .filter_map(|x| x.ok())
            .collect(),
        None => stmt
            .query_map([], |row| build_item(f, row))
            .map_err(|e| e.to_string())?
            .filter_map(|x| x.ok())
            .collect(),
    };
    Ok(items)
}

/// 含义题干扰项候选（只需 id + 中英含义；整池一次读入，避免每题一次全库 SQL）。
#[derive(Clone)]
struct DistractorCandidate {
    id: i64,
    zh: String,
    en: String,
}

/// 每次组卷只扫一次合并词表，取回全部有中文含义的候选。
/// 旧实现每题跑一次 `ORDER BY RANDOM() LIMIT 12`，模块 100+ 词时要做 100+ 次全表扫描，
/// 在学习模式尤其明显；这里把 N 次 SQL 降为 1 次，随机性移到下面的内存抽样。
fn load_distractor_pool(conn: &Connection, f: Feature) -> Result<Vec<DistractorCandidate>, String> {
    let sql = format!(
        "{} SELECT id, meaning_zh, meaning_en FROM {} WHERE meaning_zh IS NOT NULL AND meaning_zh <> ''",
        cte(f),
        view(f)
    );
    let mut stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(DistractorCandidate {
                id: r.get(0)?,
                zh: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                en: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(|x| x.ok()).collect())
}

/// 从内存候选池为当前题抽 2 个干扰项：排除自身、与正确含义完全相同的行、重复候选项。
/// 先做 12 次随机抽样（沿用旧口径），不足则从随机起点顺序补齐，保证小词池也能凑齐。
fn pick_distractors(
    pool: &[DistractorCandidate],
    item_id: i64,
    correct_zh: &str,
    correct_en: &str,
    rng: &mut Xor,
) -> Vec<QuizOption> {
    let mut out: Vec<QuizOption> = Vec::with_capacity(2);
    if pool.is_empty() {
        return out;
    }
    let eligible = |c: &DistractorCandidate| {
        c.id != item_id && !(c.zh == correct_zh && c.en == correct_en)
    };
    let push_if_ok = |out: &mut Vec<QuizOption>, c: &DistractorCandidate| {
        if !eligible(c) || out.iter().any(|o| o.text_zh == c.zh && o.text_en == c.en) {
            return;
        }
        out.push(QuizOption {
            text_zh: c.zh.clone(),
            text_en: c.en.clone(),
            correct: false,
        });
    };

    for _ in 0..12 {
        let idx = (rng.next() % pool.len() as u64) as usize;
        push_if_ok(&mut out, &pool[idx]);
        if out.len() == 2 {
            return out;
        }
    }

    let start = (rng.next() % pool.len() as u64) as usize;
    for k in 0..pool.len() {
        push_if_ok(&mut out, &pool[(start + k) % pool.len()]);
        if out.len() == 2 {
            break;
        }
    }
    out
}

// ---- 复数识别题型 ----

/// 从库内原文取纯词形：`die Kontakte [kɔnˈtaktə]` → `Kontakte`。
/// 无复数（`-` / 空）或解析为空返回 None；规则与前端 nounPlural.parseNounForm 对齐。
fn parse_plural_word(raw: &str) -> Option<String> {
    let mut s = raw.trim();
    if s.is_empty() || matches!(s, "-" | "—" | "–" | "−") {
        return None;
    }
    // 去掉末尾音标（仅当确实以 ] 结尾，避免误删词内方括号）
    if s.ends_with(']') && let Some(i) = s.rfind('[') {
        s = s[..i].trim();
    }
    // 并列复数写法（如 `die Strauße; die Sträuße`）只取首项作标准答案，
    // 必须放在去音标之后：音标内部本身可能含分号。
    if let Some(i) = s.find(|c| c == ';' || c == ',') {
        s = s[..i].trim();
    }
    let mut it = s.splitn(2, ' ');
    let head = it.next().unwrap_or("");
    let rest = it.next();
    // 冠词前缀可能是双性别写法 der/die
    let is_article = !head.is_empty()
        && head
            .split('/')
            .all(|a| matches!(a.to_ascii_lowercase().as_str(), "der" | "die" | "das" | "den" | "des" | "dem"));
    let word = match (is_article, rest) {
        (true, Some(r)) if !r.trim().is_empty() => r.trim(),
        _ => s,
    };
    if word.is_empty() || matches!(word, "-" | "—" | "–" | "−") {
        None
    } else {
        Some(word.to_string())
    }
}

/// 取某题的复数词形（build_item 已把 plural_format 放进 number 组）。
pub(crate) fn plural_word_of(item: &ContentItem) -> Option<String> {
    item.sections
        .iter()
        .find(|s| s.group == "number")?
        .entries
        .iter()
        .find(|e| e.key == "plural_format")
        .and_then(|e| parse_plural_word(&e.value))
}

/// 德语复数常见词尾（由长到短匹配，便于从正确复数到出词干）。
const PLURAL_TAILS: [&str; 6] = ["nen", "en", "er", "s", "e", "n"];

/// 复数词干：剥掉正确复数的常见词尾（`Kontakte`→`Kontakt`、`Bücher`→`Büch`）。
/// 后缀判定用 **ASCII** 小写：`to_lowercase()` 会把 ẞ 扩成两字节的 ß，
/// 而下面按 `correct.len() - t.len()` 字节切片，只有字节长度不变才保证必落字符边界。
fn plural_stem(correct: &str) -> &str {
    let lower = correct.to_ascii_lowercase();
    for t in PLURAL_TAILS {
        if lower.ends_with(t) && correct.len() > t.len() + 1 {
            return &correct[..correct.len() - t.len()];
        }
    }
    correct
}

/// 拼词尾：末字母与词尾首字母相同则不拼（避免 Leutee / Bahamass）；
/// 单 `n` 只接在以 e 结尾的词干上、`nen` 只接 -in 名词、`s` 不接咝音结尾，
/// 避免造出根本不像复数的拼写。
fn join_tail(stem: &str, tail: &str) -> Option<String> {
    let last = stem.chars().last()?;
    let first = tail.chars().next()?;
    if last.eq_ignore_ascii_case(&first) {
        return None;
    }
    match tail {
        "n" if !last.eq_ignore_ascii_case(&'e') => return None,
        "nen" if !stem.to_lowercase().ends_with("in") => return None,
        "s" if matches!(last, 's' | 'ß' | 'x' | 'z') => return None,
        _ => {}
    }
    Some(format!("{stem}{tail}"))
}

/// 去变音：`Büch` → `Buch`（用来造一个「忘了变音」的错误复数）。
fn fold_umlaut(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ä' => 'a',
            'ö' => 'o',
            'ü' => 'u',
            'Ä' => 'A',
            'Ö' => 'O',
            'Ü' => 'U',
            'ß' => 's',
            other => other,
        })
        .collect()
}

fn add_variants(out: &mut Vec<String>, base: &str, tails: &[&str], correct: &str, single: &str) {
    let ckey = correct.to_lowercase();
    let skey = single.to_lowercase();
    for t in tails {
        let Some(w) = join_tail(base, t) else { continue };
        if w.chars().count() < 3 {
            continue;
        }
        let key = w.to_lowercase();
        if key == ckey || key == skey || out.iter().any(|e| e.to_lowercase() == key) {
            continue;
        }
        out.push(w);
    }
}

/// 一道复数题的干扰池：全部是**目标词自身**的变形（疑似复数但不正确），
/// 例如 Kontakt → Kontakten / Kontakter / Kontakts。
/// 不取库里其它词的复数——那样「只有一个是这个词的亲戚」，用户一眼就能排除。
fn plural_variants(correct: &str, single: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let stem = plural_stem(correct);
    if correct.eq_ignore_ascii_case(single) {
        // 本身已是复数（Bahamas / Leute）：只能在原形后续尾
        add_variants(&mut out, correct, &["n", "en", "s", "e", "er"], correct, single);
    } else if stem.len() < correct.len() {
        // 主路径：保留正确词干，换词尾（含教材高频 -e/-en/-er/-s）
        add_variants(&mut out, stem, &["e", "en", "er", "s", "n", "nen"], correct, single);
        let folded = fold_umlaut(stem);
        if folded != stem {
            add_variants(&mut out, &folded, &["e", "en", "er", "s"], correct, single);
        }
    } else {
        add_variants(&mut out, correct, &["n", "en", "s", "e", "er"], correct, single);
    }
    out
}

/// 复数题干扰项：从目标词自身的变体池随机取 2 个。
/// `existing` 是该功能全部词条拼写：变体若撞上别的词条（如 Buchs）就排到最后，
/// 优先用库里不存在的拼写，彻底避开「把另外一个单词当选项」。
fn plural_distractors(
    existing: &HashSet<String>,
    correct: &str,
    single: &str,
    rng: &mut Xor,
) -> Vec<QuizOption> {
    let mut fresh: Vec<String> = Vec::new();
    let mut clash: Vec<String> = Vec::new();
    for w in plural_variants(correct, single) {
        if existing.contains(&w.to_lowercase()) {
            clash.push(w);
        } else {
            fresh.push(w);
        }
    }
    shuffle(&mut fresh, rng);
    shuffle(&mut clash, rng);
    fresh.extend(clash);
    // 兜底：变体池不足 2 个时（如 Katze→Katzen / Kaffee→Kaffees 这类词尾与题干重叠的词）
    // 继续在正确复数后续尾，宁可略生硬也不能少一张卡
    for t in ["s", "en", "e", "er"] {
        if fresh.len() >= 2 {
            break;
        }
        let Some(w) = join_tail(correct, t) else { continue };
        let key = w.to_lowercase();
        if key == correct.to_lowercase()
            || key == single.to_lowercase()
            || fresh.iter().any(|e| e.to_lowercase() == key)
        {
            continue;
        }
        fresh.push(w);
    }
    fresh
        .into_iter()
        .take(2)
        .map(|w| QuizOption {
            text_zh: w,
            text_en: String::new(),
            correct: false,
        })
        .collect()
}

/// 复数题组装：正确项=该词复数词形（本身已是复数时即选自身）；
/// 干扰项=同一个词的错误变形（Kontakten / Kontakter / Kontakts），不是别的单词。
fn assemble_plural(conn: &Connection, items: Vec<ContentItem>) -> Result<Vec<Question>, String> {
    // 词条拼写集合：用于把干扰变体排除在「其它单词」之外。
    // 取整张 words 合并表（不只 v_all_plural 的 460 个有复数词——236 个无复数名词同样可能被撞形），
    // 并额外纳入每词的复数词形，避免造出的变体正好是别的词的复数（用户仍能一眼认出「这是另一个词」）。
    let sql = format!(
        "{} SELECT german_word, plural_format FROM {}",
        cte(Feature::Noun),
        view(Feature::Noun)
    );
    let existing: HashSet<String> = {
        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        stmt.query_map([], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            ))
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .flat_map(|(w, pf)| {
            let plural = parse_plural_word(&pf).unwrap_or_default();
            [w, plural]
        })
        .map(|w| w.trim().to_lowercase())
        .filter(|w| !w.is_empty())
        .collect()
    };
    let mut rng = Xor::new();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        // CTE 已过滤无复数词；解析失败兜底用题干自身，保证题数不缩水
        let correct_word = plural_word_of(&item).unwrap_or_else(|| item.german_word.clone());
        let mut options = vec![QuizOption {
            text_zh: correct_word.clone(),
            text_en: String::new(),
            correct: true,
        }];
        options.extend(plural_distractors(
            &existing,
            &correct_word,
            &item.german_word,
            &mut rng,
        ));
        shuffle(&mut options, &mut rng);
        out.push(Question { item, options });
    }
    Ok(out)
}

/// 冠词题：options 空。复数题：正确复数词形 + 2 个同词干错误变形。含义题：每题独立随机抽 2 个干扰含义，共 3 张卡并打乱。
pub(crate) fn assemble(f: Feature, conn: &Connection, items: Vec<ContentItem>) -> Result<Vec<Question>, String> {
    if f.is_article_quiz() {
        return Ok(items
            .into_iter()
            .map(|item| Question {
                item,
                options: vec![],
            })
            .collect());
    }
    if f.is_plural_quiz() {
        return assemble_plural(conn, items);
    }
    let mut rng = Xor::new();
    let pool = load_distractor_pool(conn, f)?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let correct = QuizOption {
            text_zh: item.meaning_zh.clone().unwrap_or_default(),
            text_en: item.meaning_en.clone().unwrap_or_default(),
            correct: true,
        };
        let dis = pick_distractors(
            &pool,
            item.id,
            &correct.text_zh,
            &correct.text_en,
            &mut rng,
        );
        let mut options = vec![correct];
        options.extend(dis);
        shuffle(&mut options, &mut rng);
        out.push(Question {
            item,
            options,
        });
    }
    Ok(out)
}

// ============ 用户 / 健康 ============

/// 登录：按用户名取 hash，bcrypt 校验。失败返回 LOGIN_FAILED。返回含 isAdmin 角色。
/// 注：注册功能已关闭，账号仅由种子产生（5 个永久管理员 + 5 个 30 分钟临时管理员）。
#[tauri::command]
pub fn login_user(
    state: State<DbState>,
    username: String,
    password: String,
) -> Result<User, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let row: Option<(i64, String, i64)> = conn
        .query_row(
            "SELECT id, password_hash, is_admin FROM main.users WHERE username = ?1",
            params![username.trim()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok();
    let (id, hash, is_admin) = row.ok_or("LOGIN_FAILED")?;
    let ok = bcrypt::verify(&password, &hash).map_err(|e| e.to_string())?;
    if !ok {
        return Err("LOGIN_FAILED".into());
    }
    Ok(User {
        id,
        username: username.trim().to_string(),
        is_admin: is_admin != 0,
    })
}

/// 按 id 查单用户（阶段34·管理员持久登录恢复）：**仅管理员账号可返回**，
/// 不存在/非管理员一律 NOT_ADMIN——防前端 localStorage 被篡改成普通用户 id 后免登录。
#[tauri::command]
pub fn get_user(state: State<DbState>, user_id: i64) -> Result<User, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let row: Option<(String, i64)> = conn
        .query_row(
            "SELECT username, is_admin FROM main.users WHERE id = ?1",
            params![user_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    let (username, is_admin) = row.ok_or("NOT_ADMIN")?;
    if is_admin == 0 {
        return Err("NOT_ADMIN".into());
    }
    Ok(User { id: user_id, username, is_admin: true })
}

/// 首页鲸鱼泡泡（阶段34）：从四张合并词表等概率随机抽一个单词。
/// 先经 SQLite random() 随机选表再表内随机一行（避免全量 UNION 后大表稀释小表）。
pub(crate) fn get_random_word_core(conn: &Connection) -> Result<RandomWord, String> {
    // (feature 标签, 查询 SQL)：gender 仅 words 表有,其余行置 NULL；word_class 四表皆有列；
    // id 列供发音体系定位预渲染音频（阶段35）
    let tables: [(&str, String); 4] = [
        ("noun", format!("{ALL_WORDS_CTE} SELECT id, german_word, phonetic, word_class, gender, meaning_zh, meaning_en, gender_recog FROM v_all_words ORDER BY RANDOM() LIMIT 1")),
        ("verb", format!("{ALL_VERBS_CTE} SELECT id, german_word, phonetic, word_class, NULL, meaning_zh, meaning_en FROM v_all_verbs ORDER BY RANDOM() LIMIT 1")),
        ("adjective", format!("{ALL_ADJECTIVES_CTE} SELECT id, german_word, phonetic, word_class, NULL, meaning_zh, meaning_en FROM v_all_adjectives ORDER BY RANDOM() LIMIT 1")),
        ("special", format!("{ALL_SPECIAL_CTE} SELECT id, german_word, phonetic, word_class, NULL, meaning_zh, meaning_en FROM v_all_special_words ORDER BY RANDOM() LIMIT 1")),
    ];
    let idx: i64 = conn
        .query_row("SELECT abs(random()) % 4", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let (feature, sql) = &tables[usize::try_from(idx).unwrap_or(0)];
    conn.query_row(sql, [], |r| {
        Ok(RandomWord {
            feature: feature.to_string(),
            id: r.get(0)?,
            german_word: r.get(1)?,
            phonetic: r.get(2)?,
            word_class: r.get(3)?,
            gender: r.get(4)?,
            meaning_zh: r.get(5)?,
            meaning_en: r.get(6)?,
            gender_recog: if &**feature == "noun" { r.get(7)? } else { None },
        })
    })
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_random_word(state: State<DbState>) -> Result<RandomWord, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    get_random_word_core(&conn)
}

// ============ 使用时长（阶段28）============

/// 普通账号与临时管理员累计使用上限（秒）；永久管理员不受限（但仍记录时长）。
const USAGE_LIMIT_SECONDS: i64 = 30 * 60;

fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// 累计已用秒数：已结算行取 duration_seconds；未结算行（进程被强杀）按心跳 last_tick - started 计。
pub(crate) fn used_seconds(conn: &Connection, user_id: i64) -> Result<i64, String> {
    conn.query_row(
        "SELECT COALESCE(SUM(CASE WHEN duration_seconds IS NOT NULL THEN duration_seconds \
         ELSE MAX(last_tick_at - started_at, 0) END), 0) \
         FROM main.usage_sessions WHERE user_id = ?1",
        params![user_id],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

/// 当前活跃会话 id（阶段28加固）：供窗口关闭/进程退出等非前端路径在 Rust 端兜底结算，
/// 堵住“短于心跳周期的会话计时不增长”白嫖漏洞。
#[derive(Default)]
pub struct ActiveSession(pub std::sync::Mutex<Option<i64>>);

/// 结算一条会话（幂等：已结算行不变）。结算时长 = now - started，覆盖全量自然时间。
pub(crate) fn settle_core(conn: &Connection, session_id: i64, now: i64) -> Result<(), String> {
    conn.execute(
        "UPDATE main.usage_sessions SET ended_at = ?2, duration_seconds = MAX(?2 - started_at, 0) \
         WHERE id = ?1 AND ended_at IS NULL",
        params![session_id, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Rust 端兜底：进程以任何路径退出（点✕关窗、exit_app、到时关闭）都立即结算活跃会话。
/// 前端 end_usage 已结算过时 active 已清空，不会重复结算；强杀进程仍按心跳截止。
pub fn settle_active_session(app: &tauri::AppHandle) {
    use tauri::Manager;
    let (Some(active), Some(db)) = (app.try_state::<ActiveSession>(), app.try_state::<DbState>()) else { return };
    let sid = active.0.lock().ok().and_then(|mut g| g.take());
    let Some(sid) = sid else { return };
    if let Ok(conn) = db.conn.lock() {
        let _ = settle_core(&conn, sid, now_ts());
    }
}

/// 开启一次使用会话（登录后调用）：永久管理员免检；普通用户与临时管理员达上限返 TIME_LIMIT_EXCEEDED。
/// 返回 (会话 id, 是否管理员, 是否受时长限制, 开启前已用秒数)。
pub(crate) fn begin_usage_core(
    conn: &Connection,
    user_id: i64,
    now: i64,
) -> Result<(i64, bool, bool, i64), String> {
    let (is_admin_i, is_temp_i): (i64, i64) = conn
        .query_row(
            "SELECT is_admin, COALESCE(is_temp_admin, 0) FROM main.users WHERE id = ?1",
            params![user_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| "USER_NOT_FOUND".to_string())?;
    let is_admin = is_admin_i != 0;
    let limited = !is_admin || is_temp_i != 0;
    let used = used_seconds(conn, user_id)?;
    if limited && used >= USAGE_LIMIT_SECONDS {
        return Err("TIME_LIMIT_EXCEEDED".into());
    }
    conn.execute(
        "INSERT INTO main.usage_sessions(user_id, started_at, last_tick_at) VALUES(?1, ?2, ?2)",
        params![user_id, now],
    )
    .map_err(|e| e.to_string())?;
    Ok((conn.last_insert_rowid(), is_admin, limited, used))
}

fn usage_info(session_id: i64, is_admin: bool, limited: bool, used: i64) -> UsageInfo {
    UsageInfo {
        session_id,
        is_admin,
        limit_seconds: USAGE_LIMIT_SECONDS,
        used_seconds: used,
        remaining_seconds: if limited { (USAGE_LIMIT_SECONDS - used).max(0) } else { -1 },
    }
}

/// 登录成功后开启使用会话；超限返错 TIME_LIMIT_EXCEEDED。返回剩余/已用信息。
#[tauri::command]
pub fn begin_usage(
    state: State<DbState>,
    active: State<'_, ActiveSession>,
    user_id: i64,
) -> Result<UsageInfo, String> {
    let now = now_ts();
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    // 防御：若存在未结算的旧活跃会话（异常路径遗留），先按自然时长结算掉
    if let Ok(mut g) = active.0.lock()
        && let Some(prev) = g.take() {
            let _ = settle_core(&conn, prev, now);
        }
    let (sid, is_admin, limited, used) = begin_usage_core(&conn, user_id, now)?;
    drop(conn);
    if let Ok(mut g) = active.0.lock() {
        *g = Some(sid);
    }
    Ok(usage_info(sid, is_admin, limited, used))
}

/// 查累计使用情况（不开会话）：预留对账/前置校验。
#[tauri::command]
pub fn get_usage_info(state: State<DbState>, user_id: i64) -> Result<UsageInfo, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let (is_admin_i, is_temp_i): (i64, i64) = conn
        .query_row(
            "SELECT is_admin, COALESCE(is_temp_admin, 0) FROM main.users WHERE id = ?1",
            params![user_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| "USER_NOT_FOUND".to_string())?;
    let is_admin = is_admin_i != 0;
    let limited = !is_admin || is_temp_i != 0;
    let used = used_seconds(&conn, user_id)?;
    Ok(usage_info(0, is_admin, limited, used))
}

/// 心跳：前端每 10s 刷新 last_tick，进程被强杀时时长按此截止结算。
#[tauri::command]
pub fn touch_usage(state: State<DbState>, session_id: i64) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE main.usage_sessions SET last_tick_at = ?2 WHERE id = ?1",
        params![session_id, now_ts()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// 结算会话（退出登录/到时退出前调用）：本次使用时长 = now - started。
#[tauri::command]
pub fn end_usage(
    state: State<DbState>,
    active: State<'_, ActiveSession>,
    session_id: i64,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    settle_core(&conn, session_id, now_ts())?;
    if let Ok(mut g) = active.0.lock()
        && *g == Some(session_id) {
            *g = None;
        }
    Ok(())
}

/// 立即退出应用进程（到时/登录超限校验后由前端调用）；退出前兜底结算活跃会话。
#[tauri::command]
pub fn exit_app(app: tauri::AppHandle) {
    settle_active_session(&app);
    app.exit(0);
}

/// 冒烟：返回 base/overlay/合并 三处名词总数，验证双层架构是否生效。
#[tauri::command]
pub fn db_health(state: State<DbState>) -> Result<serde_json::Value, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let base: i64 = conn
        .query_row("SELECT COUNT(*) FROM base.words", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let overlay: i64 = conn
        .query_row("SELECT COUNT(*) FROM main.words", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let all: i64 = conn
        .query_row(
            &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words"),
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "baseCount": base,
        "overlayCount": overlay,
        "allCount": all,
    }))
}

// ============ 词库统计 / 模块 ============

/// 单词总数。source: "db"(全部) | "modules"(选中模块)
/// | "tested"/"untested"(指定用户历史测试已答/未答，阶段31) | "{mode}_mistake"(该模式错题本，mode∈test/learn/listen/dictate/flash)。
#[tauri::command]
pub fn get_word_count(
    state: State<DbState>,
    feature: Feature,
    source: String,
    user_id: Option<i64>,
    modules: Option<Vec<String>>,
    scenes: Option<Vec<String>>,
    cross_table: Option<bool>,
) -> Result<i64, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    get_word_count_core(
        &conn,
        feature,
        &source,
        user_id,
        modules.as_deref(),
        scenes.as_deref(),
        cross_table.unwrap_or(false),
    )
}

/// 词数统计核心（与命令同口径，供回归测试直接验证选块 × 模块/场景计数）。
fn get_word_count_core(
    conn: &Connection,
    feature: Feature,
    source: &str,
    user_id: Option<i64>,
    modules: Option<&[String]>,
    scenes: Option<&[String]>,
    cross_table: bool,
) -> Result<i64, String> {
    let cross = cross_active(feature, cross_table, scenes);
    let (v, c) = (view_of(feature, cross), cte_of(feature, cross));
    // None=不加过滤、Some(空)=恒不匹配：直接透传，勿把 None 归一成 Some(&[])（审计修复·中危4）。
    let mod_frag = module_filter(modules);
    let scene_frag = scene_filter(feature, scenes, cross);
    if source == "tested" || source == "untested" {
        // 测试选块（阶段31;阶段35 对齐学习模式二屏）：按历史作答明细分区,可叠加自选模块/场景
        let uid = user_id.ok_or("tested/untested 来源需要 user_id")?;
        let op = if source == "tested" { "IN" } else { "NOT IN" };
        let sub = tested_sub(feature);
        let sql = format!("{c} SELECT COUNT(*) FROM {v} w WHERE w.id {op} ({sub}){mod_frag}{scene_frag}");
        conn.query_row(&sql, params![uid], |r| r.get(0))
            .map_err(|e| e.to_string())
    } else if source == "scenes" {
        // 与 fetch_test_words(source="scenes") 口径一致：场景筛选可叠加模块筛选
        let scs = scenes.unwrap_or(&[]);
        let sql = format!(
            "{c} SELECT COUNT(*) FROM {v} w WHERE {}{mod_frag}",
            scene_where(feature, &scs, cross)
        );
        conn.query_row(&sql, [], |r| r.get(0))
            .map_err(|e| e.to_string())
    } else if source == "modules" {
        let frag = module_where(modules.unwrap_or(&[]));
        let sql = format!("{c} SELECT COUNT(*) FROM {v} w WHERE {frag}{scene_frag}");
        conn.query_row(&sql, [], |r| r.get(0))
            .map_err(|e| e.to_string())
    } else if let Some((mode, kind)) = parse_mode_source(source) {
        // 听力/听写选围词数（listen_*/dictate_*）：块口径 + 可叠加自选模块/场景
        let uid = user_id.ok_or("听力/听写选围需要 user_id")?;
        let op = if kind == "unlistened" { "NOT IN" } else { "IN" };
        let sub = mode_seen_sub(feature, mode, kind == "mistake");
        let sql = format!("{c} SELECT COUNT(*) FROM {v} w WHERE w.id {op} ({sub}){mod_frag}{scene_frag}");
        conn.query_row(&sql, params![uid], |r| r.get(0))
            .map_err(|e| e.to_string())
    } else {
        let extra = format!("{mod_frag}{scene_frag}");
        let where_clause = if extra.is_empty() {
            String::new()
        } else {
            format!(" WHERE 1=1{extra}")
        };
        // scene_frag 的 EXISTS 子查询以 w.id 关联当前视图，必须给 {v} 起别名 w
        conn.query_row(&format!("{c} SELECT COUNT(*) FROM {v} w{where_clause}"), [], |r| r.get(0))
            .map_err(|e| e.to_string())
    }
}

/// 模块列表（跨 base+overlay）：非空 module 去重 + 词数，按名排序。
#[tauri::command]
pub fn list_modules(state: State<DbState>, feature: Feature) -> Result<Vec<ModuleInfo>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let sql = format!(
        "{} SELECT module, COUNT(*) FROM {} w WHERE module IS NOT NULL AND module <> '' GROUP BY module ORDER BY module",
        cte(feature),
        view(feature)
    );
    let mut stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
    let items = stmt
        .query_map([], |r| {
            Ok(ModuleInfo {
                name: r.get(0)?,
                count: r.get(1)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(items)
}

/// 场景主/子列表（含当前功能下的词数），供「自选场景」与单词管理编辑使用。
#[tauri::command]
pub fn list_scenes(
    state: State<DbState>,
    feature: Feature,
    cross_table: Option<bool>,
) -> Result<Vec<SceneMainInfo>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    // 复数识别按 v_all_plural 统计子场景词数（与可出题词一致），且不接受跨表视图。
    let cte_view = if feature == Feature::Plural {
        Some((ALL_PLURAL_CTE, "v_all_plural"))
    } else {
        scene::cte_view_of(table_of_feature(feature))
    };
    let cross = cross_allowed(feature) && cross_table.unwrap_or(false);
    scene::list_scenes_of(&conn, table_of_feature(feature), cross, cte_view)
}

/// 按场景查看单词：传 main_id 时可只看某主类，传 sub_ids 时限定子类；返回通用内容项。
#[tauri::command]
pub fn list_scene_words(
    state: State<DbState>,
    feature: Feature,
    main_id: String,
    sub_ids: Option<Vec<String>>,
    cross_table: Option<bool>,
) -> Result<Vec<ContentItem>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    // 跨表守卫与 cte_of/view_of 内部一致（plural/gender 恒不跨表），防 v_all_plural 无 src_table 列报错（审计修复·低危5）。
    let cross = cross_allowed(feature) && cross_table.unwrap_or(false);
    let (c, v) = (cte_of(feature, cross), view_of(feature, cross));
    let subs = sub_ids.unwrap_or_default();
    let sub_frag = if subs.is_empty() {
        String::new()
    } else {
        let list = subs.iter()
            .map(|s| format!("'{}'", s.replace('\'', "''")))
            .collect::<Vec<_>>()
            .join(",");
        format!(" AND ws.sub_id IN ({list})")
    };
    let table_join = if cross {
        "ws.table_name = w.src_table".to_string()
    } else {
        format!("ws.table_name = '{}'", table_of_feature(feature))
    };
    let main = main_id.replace('\'', "''");
    let sql = format!(
        "{c} SELECT w.* FROM {v} w JOIN main.word_scene ws \
         ON {table_join} AND ws.row_id = w.id \
         WHERE ws.main_id = '{main}'{sub_frag} ORDER BY ws.sub_id, w.id"
    );
    query_items(&conn, feature, &sql, None)
}

/// 按模块批量取词条（只读）：供各页面「自选模块 → 查看模块词条」使用。
fn list_module_entries_core(
    conn: &Connection,
    feature: Feature,
    modules: &[String],
) -> Result<Vec<ContentItem>, String> {
    let (c, v) = (cte(feature), view(feature));
    let sql = format!(
        "{c} SELECT w.* FROM {v} w WHERE {} ORDER BY w.id",
        module_where(modules)
    );
    query_items(conn, feature, &sql, None)
}

#[tauri::command]
pub fn list_module_entries(
    state: State<DbState>,
    feature: Feature,
    modules: Vec<String>,
) -> Result<Vec<ContentItem>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    list_module_entries_core(&conn, feature, &modules)
}

/// 按子场景批量取词条（只读）：跨主场景，传多个子场景 id 时取并集。
fn list_scene_entries_core(
    conn: &Connection,
    feature: Feature,
    scene_ids: &[String],
    cross_table: bool,
) -> Result<Vec<ContentItem>, String> {
    let (c, v) = (cte_of(feature, cross_table), view_of(feature, cross_table));
    let sql = format!(
        "{c} SELECT w.* FROM {v} w WHERE {} ORDER BY w.id",
        scene_where(feature, scene_ids, cross_table)
    );
    query_items(conn, feature, &sql, None)
}

#[tauri::command]
pub fn list_scene_entries(
    state: State<DbState>,
    feature: Feature,
    scene_ids: Vec<String>,
    cross_table: Option<bool>,
) -> Result<Vec<ContentItem>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    list_scene_entries_core(&conn, feature, &scene_ids, cross_table.unwrap_or(false))
}

/// 查询某词在同一子场景下的对照词（同义/近义/反义）；relation_type 为空表示全部。
#[tauri::command]
pub fn list_related_words(
    state: State<DbState>,
    feature: Feature,
    id: i64,
    relation_type: Option<String>,
) -> Result<Vec<ContentItem>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let (c, v) = (cte(feature), view(feature));
    let table = table_of_feature(feature);
    let rel_frag = match relation_type.as_deref() {
        Some(t @ ("synonym" | "near_synonym" | "antonym")) => format!(" AND wr.relation_type = '{t}'"),
        _ => String::new(),
    };
    let sql = format!(
        "{c} SELECT w.* FROM {v} w JOIN main.word_relation wr \
         ON wr.table_name = '{table}' AND wr.word_id = {id} AND wr.related_id = w.id \
         WHERE 1=1{rel_frag} ORDER BY wr.relation_type, w.id"
    );
    query_items(&conn, feature, &sql, None)
}

/// 读取单词当前场景（名称与来源）。source 仅为兼容单词管理传参，实际按物理表定位。
#[tauri::command]
pub fn get_word_scenes(
    state: State<DbState>,
    table: String,
    source: String,
    id: i64,
) -> Result<Vec<WordSceneInfo>, String> {
    let _ = source;
    if wm_conf(&table).is_none() {
        return Err("INVALID_TABLE".into());
    }
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    scene::get_scenes(&conn, &table, id)
}

/// 手动重选场景（仅管理员）：整体替换，空数组表示恢复自动匹配。
#[tauri::command]
pub fn set_word_scenes(
    state: State<DbState>,
    user_id: i64,
    table: String,
    source: String,
    id: i64,
    scenes: Vec<SceneSelection>,
) -> Result<(), String> {
    let _ = source;
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    wm_require_admin(&conn, user_id)?;
    if wm_conf(&table).is_none() {
        return Err("INVALID_TABLE".into());
    }
    if !wm_row_in_layer(&conn, "main", &table, id) && !wm_row_in_layer(&conn, "base", &table, id) {
        return Err("WORD_NOT_FOUND".into());
    }
    scene::set_scenes(&conn, &table, id, &scenes)
}

/// 重新按语义自动匹配（仅管理员）：会清除当前自动结果，但保留手动选择。
#[tauri::command]
pub fn auto_match_word_scenes(
    state: State<DbState>,
    user_id: i64,
    table: String,
    source: String,
    id: i64,
) -> Result<(), String> {
    let _ = source;
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    wm_require_admin(&conn, user_id)?;
    if wm_conf(&table).is_none() {
        return Err("INVALID_TABLE".into());
    }
    if !wm_row_in_layer(&conn, "main", &table, id) && !wm_row_in_layer(&conn, "base", &table, id) {
        return Err("WORD_NOT_FOUND".into());
    }
    scene::auto_match(&conn, &table, id)
}

/// 导出结果：词数 + 落盘文件绝对路径。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub count: i64,
    pub path: String,
}

/// 根据运行时根推导导出根目录：
/// - 源码开发环境（root/app/src-tauri 存在）写 `<repo>/app/exports`；
/// - 绿色版运行时 root 就是 Portable 目录，写 `<Portable>/exports`。
fn export_base_from_root(root: &std::path::Path) -> std::path::PathBuf {
    if root.join("app").join("src-tauri").is_dir() {
        root.join("app").join("exports")
    } else {
        root.join("exports")
    }
}

/// 用户导出根目录；定位不到项目根时回落到 app_data/exports，保证命令不因路径缺失直接失败。
fn export_base_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    if let Some(root) = crate::voices::project_root() {
        return Ok(export_base_from_root(&root));
    }
    app.path()
        .app_data_dir()
        .map(|p| p.join("exports"))
        .map_err(|e| format!("app_data_dir 获取失败: {e}"))
}

/// 按类型取子目录：words 放单词 JSON，backups 放用户导出的 SQLite 快照。
fn export_sub_dir(app: &AppHandle, kind: &str) -> Result<std::path::PathBuf, String> {
    Ok(export_base_dir(app)?.join(kind))
}

/// 原子写导出文件：先写临时文件再替换，写失败不破坏上一次成功导出的 JSON。
fn write_export_file(
    dir: &std::path::Path,
    name: &str,
    json: &str,
) -> Result<std::path::PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("创建目录 {}: {e}", dir.display()))?;
    let target = dir.join(name);
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let tmp = dir.join(format!(".{name}.tmp-{}-{millis}", std::process::id()));
    let write = (|| -> std::io::Result<()> {
        std::fs::write(&tmp, json)?;
        if std::fs::rename(&tmp, &target).is_err() && target.exists() {
            // Windows 上 rename 到已存在目标可能失败；先移除旧目标再替换。
            std::fs::remove_file(&target)?;
            std::fs::rename(&tmp, &target)?;
        }
        Ok(())
    })();
    if let Err(e) = write {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("写入 {}: {e}", target.display()));
    }
    Ok(target)
}

/// 组装导出 JSON（可只导出指定 module）；抽成纯函数便于验证过滤口径。
fn export_words_core(
    conn: &Connection,
    feature: Feature,
    modules: Option<Vec<String>>,
    scenes: Option<Vec<String>>,
    cross_table: bool,
) -> Result<(String, i64), String> {
    let cross = cross_active(feature, cross_table, scenes.as_deref());
    let (v, c) = (view_of(feature, cross), cte_of(feature, cross));
    let mod_frag = module_filter(modules.as_deref());
    let scene_frag = scene_filter(feature, scenes.as_deref(), cross_table);
    let extra = format!("{mod_frag}{scene_frag}");
    let where_frag = if extra.is_empty() {
        String::new()
    } else {
        format!(" WHERE 1=1{extra}")
    };
    let (src_col, order_by) = if cross {
        ("w.src_table", "w.src_table, w.id")
    } else {
        ("'' AS src_table", "w.id")
    };
    let mut stmt = conn
        .prepare_cached(&format!(
            "{c} SELECT w.id, w.german_word, {src_col} FROM {v} w{where_frag} ORDER BY {order_by}"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })
        .map_err(|e| e.to_string())?;
    // 单表导出保持「数字 id → 德文拼写」；跨表时四张表 id 空间重叠，
    // 改用 "<表名>:<id>" 作为键，避免 BTreeMap<id, _> 撞号覆盖丢词。
    let mut out = std::collections::BTreeMap::new();
    for row in rows {
        let (id, word, src_table) = row.map_err(|e| e.to_string())?;
        let key = if cross {
            format!("{src_table}:{id}")
        } else {
            id.to_string()
        };
        out.insert(key, word);
    }
    let count = out.len() as i64;
    let json = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
    Ok((json, count))
}

/// 一键导出词表：按 feature 导出合并视图（base⊕overlay），可按 module 多选过滤；
/// `modules=None` 或空数组表示全部。写 JSON 到导出目录的 `words` 子目录。
/// 文件内容只有一层：`数字 id → 德文拼写`，不含音标/释义/模块等任何其它内容。
#[tauri::command]
pub fn export_words(
    app: tauri::AppHandle,
    state: State<DbState>,
    feature: Feature,
    modules: Option<Vec<String>>,
    scenes: Option<Vec<String>>,
    cross_table: Option<bool>,
) -> Result<ExportResult, String> {
    let (json, count) = {
        let conn = state.conn.lock().map_err(|e| e.to_string())?;
        export_words_core(&conn, feature, modules, scenes, cross_table.unwrap_or(false))?
    };
    let name = format!("yougerm_{}_words.json", feature_key(feature));
    let dir = export_sub_dir(&app, "words")?;
    let path = write_export_file(&dir, &name, &json)?;
    Ok(ExportResult {
        count,
        path: path.to_string_lossy().to_string(),
    })
}

/// 单词比对结果条目：上传的拼写 + 全部命中词表（可能同时属于多类；未命中为空数组）。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareHit {
    pub word: String,
    pub tables: Vec<String>,
}

fn compare_hits_core(
    sets: &[(&str, std::collections::HashSet<String>)],
    words: Vec<String>,
) -> Vec<CompareHit> {
    words
        .into_iter()
        .map(|w| CompareHit {
            tables: sets
                .iter()
                .filter(|(_, set)| set.contains(&w))
                .map(|(t, _)| (*t).to_string())
                .collect(),
            word: w,
        })
        .collect()
}

/// 单词比对（阶段50）：把用户上传的一批拼写与四类词库（名词/动词/形容词/少数词）比对。
/// 按 german_word 精确匹配（SQLite `=` 大小写敏感，与去重口径一致），返回每个词及命中的词表。
#[tauri::command]
pub fn compare_words(state: State<DbState>, words: Vec<String>) -> Result<Vec<CompareHit>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let specs: [(&str, &str, &str); 4] = [
        ("words", "v_all_words", ALL_WORDS_CTE),
        ("verbs", "v_all_verbs", ALL_VERBS_CTE),
        ("adjectives", "v_all_adjectives", ALL_ADJECTIVES_CTE),
        ("special_words", "v_all_special_words", ALL_SPECIAL_CTE),
    ];
    // 一次性把四张合并视图的拼写装入集合，逐词查表（避免 N×4 次 SQL）。
    let mut sets: Vec<(&str, std::collections::HashSet<String>)> = Vec::with_capacity(4);
    for (table, view, cte) in specs {
        let mut stmt = conn
            .prepare_cached(&format!("{cte} SELECT german_word FROM {view}"))
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        let mut set = std::collections::HashSet::new();
        for r in rows {
            set.insert(r.map_err(|e| e.to_string())?);
        }
        sets.push((table, set));
    }
    Ok(compare_hits_core(&sets, words))
}

// ============ 测试抽题 ============

/// 从合并词库随机抽题（source: db / modules / tested / untested / {mode}_mistake），返回带选项的 Question 列表。
#[tauri::command]
pub fn fetch_test_words(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
    source: String,
    count: Option<i64>,
    modules: Option<Vec<String>>,
    scenes: Option<Vec<String>>,
    cross_table: Option<bool>,
) -> Result<Vec<Question>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let cross = cross_active(feature, cross_table.unwrap_or(false), scenes.as_deref());
    let (v, c) = (view_of(feature, cross), cte_of(feature, cross));
    let limit = match count {
        Some(x) if x > 0 => format!("LIMIT {x}"),
        _ => String::new(),
    };
    let mod_frag = module_filter(modules.as_deref());
    let scene_frag = scene_filter(feature, scenes.as_deref(), cross);
    let (sql, uid): (String, Option<i64>) = if source == "tested" || source == "untested" {
        // 测试选块：历史明细分区 + 可选模块/场景限定
        let op = if source == "tested" { "IN" } else { "NOT IN" };
        let sub = tested_sub(feature);
        (
            format!("{c} SELECT w.* FROM {v} w WHERE w.id {op} ({sub}){mod_frag}{scene_frag} ORDER BY RANDOM() {limit}"),
            Some(user_id),
        )
    } else if source == "scenes" {
        (
            format!("{c} SELECT w.* FROM {v} w WHERE {}{} ORDER BY RANDOM() {limit}", scene_where(feature, scenes.as_deref().unwrap_or(&[]), cross), mod_frag),
            None,
        )
    } else if source == "modules" {
        let extra = format!("{mod_frag}{scene_frag}");
        let where_frag = if extra.is_empty() { String::new() } else { format!(" WHERE 1=1{extra}") };
        (
            format!("{c} SELECT w.* FROM {v} w{where_frag} ORDER BY RANDOM() {limit}"),
            None,
        )
    } else if let Some((mode, kind)) = parse_mode_source(&source) {
        // 听力/听写选围：已听过/未听过块 + 可选模块/场景限定，基于 listen_progress 台账
        let op = if kind == "unlistened" { "NOT IN" } else { "IN" };
        let sub = mode_seen_sub(feature, mode, kind == "mistake");
        (
            format!("{c} SELECT w.* FROM {v} w WHERE w.id {op} ({sub}){mod_frag}{scene_frag} ORDER BY RANDOM() {limit}"),
            Some(user_id),
        )
    } else {
        let extra = format!("{mod_frag}{scene_frag}");
        let where_frag = if extra.is_empty() { String::new() } else { format!(" WHERE 1=1{extra}") };
        (
            format!("{c} SELECT w.* FROM {v} w{where_frag} ORDER BY RANDOM() {limit}"),
            None,
        )
    };
    let items = query_items(&conn, feature, &sql, uid)?;
    assemble(feature, &conn, items)
}

/// 听力/听写/闪卡/学习/单词审查作答后记账（选围台账）：标已练 + 更新当前错项；答对传空串清除错标记。
/// mode 白名单 listen|dictate|flash|learn|audit|audit_voice|audit_write，其余归 listen；
/// wrong_text 为用户错选文本/错误拼写（审查：错题本记该词拼写）。
/// （测试模式错题由 submit_test 内部直接写 listen_progress mode='test'，不经此命令。）
#[tauri::command]
pub fn record_mode_answer(
    state: State<DbState>,
    user_id: i64,
    feature: Feature,
    word_id: i64,
    mode: String,
    wrong_text: String,
) -> Result<(), String> {
    let mode = match mode.as_str() {
        "dictate" => "dictate",
        "flash" => "flash",
        "learn" => "learn",
        "audit" => "audit",
        "audit_voice" => "audit_voice",
        "audit_write" => "audit_write",
        _ => "listen",
    };
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        mode_answer_sql(),
        params![user_id, word_id, feature.as_str(), mode, wrong_text],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ============ 学习模式 ============

/// 学习模式：按 status（"learned"/"unlearned"/"mistake"）+ scope（"all"/"modules"）取词。
/// status=mistake → 取该模式错题本（listen_progress mode='learn' 且 last_wrong 非空）。
#[tauri::command]
pub fn fetch_learning_words(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
    status: String,
    scope: Option<String>,
    modules: Option<Vec<String>>,
    scenes: Option<Vec<String>>,
    cross_table: Option<bool>,
) -> Result<Vec<Question>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let cross = cross_active(feature, cross_table.unwrap_or(false), scenes.as_deref());
    let (v, c) = (view_of(feature, cross), cte_of(feature, cross));
    let (op, sub) = if status == "mistake" {
        ("IN", mode_seen_sub(feature, "learn", true))
    } else {
        let op = if status == "learned" { "IN" } else { "NOT IN" };
        (op, learned_sub(feature))
    };
    let scope_frag = match scope.as_deref() {
        Some("modules") => module_filter(modules.as_deref()),
        Some("scenes") => scene_filter(feature, scenes.as_deref(), cross),
        _ => format!("{}{}", module_filter(modules.as_deref()), scene_filter(feature, scenes.as_deref(), cross)),
    };
    let sql = format!("{c} SELECT w.* FROM {v} w WHERE w.id {op} ({sub}){scope_frag} ORDER BY RANDOM()");
    let items = query_items(&conn, feature, &sql, Some(user_id))?;
    assemble(feature, &conn, items)
}

/// 学习模式“已学过 / 未学过 / 错题本”三块的词数（可按 scope=modules + 选中模块限定范围）。
#[tauri::command]
pub fn get_learning_counts(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
    scope: Option<String>,
    modules: Option<Vec<String>>,
    scenes: Option<Vec<String>>,
    cross_table: Option<bool>,
) -> Result<LearningCounts, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let cross = cross_active(feature, cross_table.unwrap_or(false), scenes.as_deref());
    let (v, c) = (view_of(feature, cross), cte_of(feature, cross));
    let scope_frag = match scope.as_deref() {
        Some("modules") => module_filter(modules.as_deref()),
        Some("scenes") => scene_filter(feature, scenes.as_deref(), cross),
        _ => format!("{}{}", module_filter(modules.as_deref()), scene_filter(feature, scenes.as_deref(), cross)),
    };
    // 老实现按总/已学/错题三条 COUNT 串行抢同一把连接锁；合并为一条语句。
    // 三个子查询统一用 ?1 绑定 user_id，SQLite 会复用同一个编号参数。
    let sub = learned_sub(feature);
    let msub = mode_seen_sub(feature, "learn", true);
    let sql = format!(
        "{c} SELECT \
         (SELECT COUNT(*) FROM {v} w WHERE 1=1{scope_frag}), \
         (SELECT COUNT(*) FROM {v} w WHERE w.id IN ({sub}){scope_frag}), \
         (SELECT COUNT(*) FROM {v} w WHERE w.id IN ({msub}){scope_frag})"
    );
    let (total, learned, mistake): (i64, i64, i64) = conn
        .query_row(&sql, params![user_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .map_err(|e| e.to_string())?;
    Ok(LearningCounts {
        learned,
        unlearned: total - learned,
        mistake,
    })
}

/// 学习模式作答后幂等标记该词已学（主键 user_id+word_id+feature）。
#[tauri::command]
pub fn mark_word_learned(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
    word_id: i64,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR IGNORE INTO main.learned_words(user_id, feature, word_id) VALUES(?1, ?2, ?3)",
        params![user_id, feature.as_str(), word_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ============ 单词审查（阶段51） ============

/// 审查台账 mode 常量：audit=已审查台账；audit_voice/audit_write=发音/书写错题本。
/// 三本共用 listen_progress（PK 含 word_id），错题本天然按词去重。
fn audit_scope_frag(
    feature: Feature,
    scope: Option<&str>,
    modules: Option<&[String]>,
    scenes: Option<&[String]>,
    cross: bool,
) -> String {
    match scope {
        Some("modules") => module_filter(modules),
        Some("scenes") => scene_filter(feature, scenes, cross),
        _ => format!("{}{}", module_filter(modules), scene_filter(feature, scenes, cross)),
    }
}

/// 单词审查：四块词数（未审查/已审查/发音错题/书写错题），选围口径与学习模式一致。
/// 四条 COUNT 合并为一条语句（同 get_learning_counts 的锁竞争考量），?1 = user_id。
#[tauri::command]
pub fn get_audit_counts(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
    scope: Option<String>,
    modules: Option<Vec<String>>,
    scenes: Option<Vec<String>>,
    cross_table: Option<bool>,
) -> Result<AuditCounts, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let cross = cross_active(feature, cross_table.unwrap_or(false), scenes.as_deref());
    let (v, c) = (view_of(feature, cross), cte_of(feature, cross));
    let scope_frag = audit_scope_frag(
        feature,
        scope.as_deref(),
        modules.as_deref(),
        scenes.as_deref(),
        cross,
    );
    let seen = mode_seen_sub(feature, "audit", false);
    let vsub = mode_seen_sub(feature, "audit_voice", true);
    let wsub = mode_seen_sub(feature, "audit_write", true);
    let sql = format!(
        "{c} SELECT \
         (SELECT COUNT(*) FROM {v} w WHERE 1=1{scope_frag}), \
         (SELECT COUNT(*) FROM {v} w WHERE w.id IN ({seen}){scope_frag}), \
         (SELECT COUNT(*) FROM {v} w WHERE w.id IN ({vsub}){scope_frag}), \
         (SELECT COUNT(*) FROM {v} w WHERE w.id IN ({wsub}){scope_frag})"
    );
    let (total, reviewed, voice_wrong, write_wrong): (i64, i64, i64, i64) = conn
        .query_row(&sql, params![user_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .map_err(|e| e.to_string())?;
    Ok(AuditCounts {
        reviewed,
        unreviewed: total - reviewed,
        voice_wrong,
        write_wrong,
    })
}

/// 单词审查：按 status（"unreviewed"/"reviewed"）+ scope（all/modules/scenes）取词，
/// 台账口径 = listen_progress mode='audit'（判完即已审查，重判覆盖不重复计数）。
#[tauri::command]
pub fn fetch_audit_words(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
    status: String,
    book: Option<String>,
    scope: Option<String>,
    modules: Option<Vec<String>>,
    scenes: Option<Vec<String>>,
    cross_table: Option<bool>,
) -> Result<Vec<Question>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let cross = cross_active(feature, cross_table.unwrap_or(false), scenes.as_deref());
    let (v, c) = (view_of(feature, cross), cte_of(feature, cross));
    // 已审查块可按子集重审：book=voice/write → 只取对应错题本内的词（last_wrong 非空）；
    // 其余（含未审查）沿用 audit 台账口径。
    let (op, sub) = if status == "reviewed" {
        match book.as_deref() {
            Some("voice") => ("IN", mode_seen_sub(feature, "audit_voice", true)),
            Some("write") => ("IN", mode_seen_sub(feature, "audit_write", true)),
            _ => ("IN", mode_seen_sub(feature, "audit", false)),
        }
    } else {
        ("NOT IN", mode_seen_sub(feature, "audit", false))
    };
    let scope_frag = audit_scope_frag(
        feature,
        scope.as_deref(),
        modules.as_deref(),
        scenes.as_deref(),
        cross,
    );
    let sql = format!("{c} SELECT w.* FROM {v} w WHERE w.id {op} ({sub}){scope_frag} ORDER BY RANDOM()");
    let items = query_items(&conn, feature, &sql, Some(user_id))?;
    assemble(feature, &conn, items)
}

// ============ 提交测试 / 结果 ============

/// 提交测试：写 test_records + test_details（含 feature），并将错题按模式幂等写入 listen_progress(mode='test')。
#[tauri::command]
#[allow(clippy::too_many_arguments)] // Tauri 命令固有形态:题量/双计时/来源/明细均平铺传参
pub fn submit_test(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
    question_count: i32,
    duration_seconds: i64,
    duration_ms: i64,
    source: String,
    details: Vec<TestDetailDto>,
) -> Result<TestResult, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    submit_test_core(
        &conn,
        feature,
        user_id,
        question_count,
        duration_seconds,
        duration_ms,
        &source,
        &details,
    )
}

/// 提交核心（纯函数，供单测）：主记录 + 明细 + SRS + 错题反馈全在一事务内，
/// 任一题失败整体回滚，避免“题数 N 但明细 N-1”的不一致记录污染历史/排行榜。
#[allow(clippy::too_many_arguments)] // 与命令层同形：拆结构体只会把同一组入参搬远
fn submit_test_core(
    conn: &Connection,
    feature: Feature,
    user_id: i64,
    question_count: i32,
    duration_seconds: i64,
    duration_ms: i64,
    source: &str,
    details: &[TestDetailDto],
) -> Result<TestResult, String> {
    let correct_count = details.iter().filter(|d| d.is_correct).count() as i32;
    let qc = if question_count > 0 {
        question_count
    } else {
        details.len() as i32
    };
    let accuracy = if qc > 0 {
        correct_count as f64 / qc as f64
    } else {
        0.0
    };
    let duration_ms = if duration_ms > 0 {
        duration_ms
    } else {
        duration_seconds * 1000
    };
    let feat = feature.as_str();
    let now: i64 = conn
        .query_row("SELECT CAST(strftime('%s','now') AS INTEGER)", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;

    conn.execute_batch("BEGIN")
        .map_err(|e| format!("BEGIN_FAILED: {e}"))?;
    let out = (|| -> Result<i64, String> {
        conn.execute(
            "INSERT INTO main.test_records(user_id, feature, question_count, correct_count, accuracy, duration_seconds, duration_ms)
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![user_id, feat, qc, correct_count, accuracy, duration_seconds, duration_ms],
        )
        .map_err(|e| e.to_string())?;
        let record_id = conn.last_insert_rowid();

        for d in details {
            // 跨表测试按题的原生 feature 记账（单表测试 d.feature=None 回退整卷 feat）。
            let dfeat = d.feature.as_deref().unwrap_or(feat);
            conn.execute(
                "INSERT INTO main.test_details(record_id, feature, word_id, user_answer, is_correct, answer_ms)
                 VALUES(?1,?2,?3,?4,?5,?6)",
                params![record_id, dfeat, d.word_id, d.user_answer, d.is_correct as i64, d.answer_ms],
            )
            .map_err(|e| e.to_string())?;
            // SRS（阶段33）：测试每题作答同步驱动复习计划
            apply_srs_at(conn, user_id, dfeat, d.word_id, d.is_correct, now)?;
            if !d.is_correct {
                conn.execute(
                    mode_answer_sql(),
                    params![user_id, d.word_id, dfeat, "test", d.user_answer],
                )
                .map_err(|e| e.to_string())?;
            } else if source == "test_mistake" {
                conn.execute(
                    "UPDATE main.listen_progress SET last_wrong = '' WHERE user_id = ?1 AND word_id = ?2 AND feature = ?3 AND mode = 'test'",
                    params![user_id, d.word_id, dfeat],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        Ok(record_id)
    })();
    let record_id = match out {
        Ok(id) => {
            conn.execute_batch("COMMIT")
                .map_err(|e| format!("COMMIT_FAILED: {e}"))?;
            id
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(e);
        }
    };

    Ok(TestResult {
        record_id,
        question_count: qc,
        correct_count,
        accuracy,
        duration_seconds,
        duration_ms,
    })
}

// ============ SRS 间隔复习（阶段33） ============

/// 艾宾浩斯间隔（天）：答对进入下一档；无计划行时答错→建 stage0 次日重来；过 15 天档再答对→毕业。
pub(crate) const SRS_DAYS: [i64; 5] = [1, 2, 4, 7, 15];

/// 作答事件核心（学习/测试/复习统一入口；submit_test 内部也走此函数）。
/// 时间口径：unix 秒（`strftime('%s','now')`，UTC）。
pub(crate) fn apply_srs(
    conn: &Connection,
    user_id: i64,
    feat: &str,
    word_id: i64,
    correct: bool,
) -> Result<(), String> {
    let now: i64 = conn
        .query_row("SELECT CAST(strftime('%s','now') AS INTEGER)", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    apply_srs_at(conn, user_id, feat, word_id, correct, now)
}

/// SRS 推进核心；`now`（unix 秒）由调用方提供——批量提交只取一次时间，避免逐题重查（审计修复·N+1#1）。
pub(crate) fn apply_srs_at(
    conn: &Connection,
    user_id: i64,
    feat: &str,
    word_id: i64,
    correct: bool,
    now: i64,
) -> Result<(), String> {
    if !correct {
        // 答错：无行则入计划，有行则重置 stage0，明天再来
        conn.execute(
            "INSERT INTO main.srs_plan(user_id, feature, word_id, stage, next_due, updated_at)
             VALUES(?1,?2,?3,0,?4,?4)
             ON CONFLICT(user_id, word_id, feature)
               DO UPDATE SET stage = 0, next_due = ?4, updated_at = ?4",
            params![user_id, feat, word_id, now + SRS_DAYS[0] * 86_400],
        )
        .map_err(|e| e.to_string())?;
        return Ok(());
    }
    let stage: Option<i64> = conn
        .query_row(
            "SELECT stage FROM main.srs_plan WHERE user_id=?1 AND word_id=?2 AND feature=?3",
            params![user_id, word_id, feat],
            |r| r.get(0),
        )
        .ok();
    let Some(stage) = stage else { return Ok(()); }; // 不在计划且答对：不建行
    let next = stage + 1;
    if next >= SRS_DAYS.len() as i64 {
        // 连续过完 1/2/4/7/15 全部档 → 毕业：删计划行并记录（供水族馆/成长统计）
        conn.execute(
            "DELETE FROM main.srs_plan WHERE user_id=?1 AND word_id=?2 AND feature=?3",
            params![user_id, word_id, feat],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO main.srs_graduated(user_id, feature, word_id) VALUES(?1,?2,?3)",
            params![user_id, feat, word_id],
        )
        .map_err(|e| e.to_string())?;
    } else {
        let due = now + SRS_DAYS[next as usize] * 86_400;
        conn.execute(
            "UPDATE main.srs_plan SET stage=?1, next_due=?2, updated_at=?2
             WHERE user_id=?3 AND word_id=?4 AND feature=?5",
            params![next, due, user_id, word_id, feat],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 前端（学习/复习等逐题作答）统一上报入口。
#[tauri::command]
pub fn srs_on_answer(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
    word_id: i64,
    correct: bool,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    apply_srs(&conn, user_id, feature.as_str(), word_id, correct)
}

/// 当前功能今日到期待复习数（工作区复习卡红点）。
#[tauri::command]
pub fn srs_due_count(state: State<DbState>, feature: Feature, user_id: i64) -> Result<i64, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    conn.query_row(
        "SELECT COUNT(*) FROM main.srs_plan WHERE user_id=?1 AND feature=?2 AND next_due <= CAST(strftime('%s','now') AS INTEGER)",
        params![user_id, feature.as_str()],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

/// 各功能到期数（功能选择页每卡红点，一条 GROUP BY 全部拿回）。
#[tauri::command]
pub fn srs_due_counts(state: State<DbState>, user_id: i64) -> Result<Vec<FeatureCount>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare_cached(
            "SELECT feature, COUNT(*) FROM main.srs_plan WHERE user_id=?1 AND next_due <= CAST(strftime('%s','now') AS INTEGER) GROUP BY feature",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![user_id], |r| {
            Ok(FeatureCount {
                feature: r.get(0)?,
                count: r.get(1)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(rows)
}

/// 到期词组卷（单次上限 50，按到期先后）：复用 CTE+assemble 三选一管线。
#[tauri::command]
pub fn fetch_srs_words(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
) -> Result<Vec<Question>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let (v, c) = (view(feature), cte(feature));
    let sql = format!(
        "{c} SELECT w.* FROM {v} w JOIN main.srs_plan p ON p.word_id = w.id AND p.user_id = ?1 AND p.next_due <= CAST(strftime('%s','now') AS INTEGER) WHERE p.feature = '{}' ORDER BY p.next_due ASC LIMIT 50",
        feature.as_str()
    );
    let items = query_items(&conn, feature, &sql, Some(user_id))?;
    assemble(feature, &conn, items)
}

/// 某条测试记录的全部作答明细（含内容项），供结果页/历史详情查看。
#[tauri::command]
pub fn get_record_details(
    state: State<DbState>,
    feature: Feature,
    record_id: i64,
) -> Result<Vec<DetailItem>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let (v, c) = (view(feature), cte(feature));
    let sql = format!(
        "{c} SELECT w.*, d.user_answer, d.is_correct, d.answer_ms FROM main.test_details d
         JOIN {v} w ON w.id = d.word_id
         WHERE d.record_id = ?1 AND d.feature = '{}'
         ORDER BY d.id ASC",
        feature.as_str()
    );
    let mut stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![record_id], |row| {
            Ok(DetailItem {
                item: build_item(feature, row)?,
                user_answer: row.get::<_, Option<String>>("user_answer")?.unwrap_or_default(),
                is_correct: row.get::<_, i64>("is_correct")? == 1,
                answer_ms: row.get::<_, i64>("answer_ms")?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(rows)
}

/// 选围「一键重置」：清空当前功能+当前模式的选块台账，使已做完→0、未做完→全部。
/// mode ∈ learn|listen|dictate|flash|audit|audit_voice|audit_write；
/// learn 删 learned_words，其余删 listen_progress 对应 mode。
/// 仅影响选围块口径，不动 SRS/测试历史（listen/dictate/flash 该模式错题本 last_wrong 存于 listen_progress，会随之清零；learn/test 错题本靠答对毕业自然清除，不随选围重置清零）。
#[tauri::command]
pub fn reset_mode_progress(
    state: State<DbState>,
    feature: Feature,
    mode: String,
    user_id: i64,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    match mode.as_str() {
        "learn" => conn.execute(
            "DELETE FROM main.learned_words WHERE user_id = ?1 AND feature = ?2",
            params![user_id, feature.as_str()],
        ),
        "listen" | "dictate" | "flash" | "audit" | "audit_voice" | "audit_write" => conn.execute(
            "DELETE FROM main.listen_progress WHERE user_id = ?1 AND feature = ?2 AND mode = ?3",
            params![user_id, feature.as_str(), mode],
        ),
        other => return Err(format!("未知重置模式: {other}")),
    }
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// 复习模块「一键重置」核心：清空当前用户、当前功能的全部 SRS 复习计划行，使待复习到期数归零。
/// 不动 srs_graduated 毕业记录与测试历史/排行榜。
pub(crate) fn reset_srs_progress_core(
    conn: &Connection,
    feat: &str,
    user_id: i64,
) -> Result<(), String> {
    conn.execute(
        "DELETE FROM main.srs_plan WHERE user_id = ?1 AND feature = ?2",
        params![user_id, feat],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn reset_srs_progress(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    reset_srs_progress_core(&conn, feature.as_str(), user_id)
}

/// 错题本「一键重置」核心：清空当前用户、当前功能、当前模式在错题本中的错题标记（last_wrong=''），
/// 保留 listen_progress 的“已练/已听过”台账与 SRS/测试历史。
/// mode ∈ learn|test|listen|dictate|flash|audit_voice|audit_write。
pub(crate) fn reset_mistake_book_core(
    conn: &Connection,
    feat: &str,
    mode: &str,
    user_id: i64,
) -> Result<(), String> {
    if !matches!(
        mode,
        "learn" | "test" | "listen" | "dictate" | "flash" | "audit_voice" | "audit_write"
    ) {
        return Err(format!("未知错题本模式: {mode}"));
    }
    conn.execute(
        "UPDATE main.listen_progress SET last_wrong = '', updated_at = CURRENT_TIMESTAMP \
         WHERE user_id = ?1 AND feature = ?2 AND mode = ?3 AND last_wrong <> ''",
        params![user_id, feat, mode],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn reset_mistake_book(
    state: State<DbState>,
    feature: Feature,
    mode: String,
    user_id: i64,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    reset_mistake_book_core(&conn, feature.as_str(), &mode, user_id)
}

/// 查看某模式错题本清单（与选块计数/出题完全同口径）：
/// listen_progress(user_id, feature, mode, last_wrong<>'') ⋈ 当前功能合并词表。
/// 返回词形、音标、释义与最近一次错答文本，供前端查看与一键复制。
#[tauri::command]
pub fn list_mistake_words(
    state: State<DbState>,
    feature: Feature,
    mode: String,
    user_id: i64,
) -> Result<Vec<MistakeWordDto>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    list_mistake_words_core(&conn, feature, &mode, user_id)
}

fn list_mistake_words_core(
    conn: &Connection,
    feature: Feature,
    mode: &str,
    user_id: i64,
) -> Result<Vec<MistakeWordDto>, String> {
    if !matches!(
        mode,
        "learn" | "test" | "listen" | "dictate" | "flash" | "audit_voice" | "audit_write"
    ) {
        return Err("INVALID_MODE".into());
    }
    let (c, v) = (cte(feature), view(feature));
    let gender_col = if matches!(feature, Feature::Gender | Feature::Noun | Feature::Plural) {
        "w.gender"
    } else {
        "NULL"
    };
    let sql = format!(
        "{c} SELECT w.id, w.german_word, {gender_col}, w.phonetic, w.meaning_zh, w.meaning_en, \
         w.module, p.last_wrong, p.updated_at \
         FROM {v} w JOIN main.listen_progress p \
           ON p.word_id = w.id AND p.user_id = ?1 AND p.feature = ?2 AND p.mode = ?3 \
          AND p.last_wrong <> '' \
         ORDER BY p.updated_at DESC, w.id"
    );
    let mut stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![user_id, feature.as_str(), mode], |r| {
            Ok(MistakeWordDto {
                id: r.get(0)?,
                german_word: r.get(1)?,
                gender: r.get(2)?,
                phonetic: r.get(3)?,
                meaning_zh: r.get(4)?,
                meaning_en: r.get(5)?,
                module: r.get(6)?,
                last_wrong: r.get(7)?,
                updated_at: r.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// 测试选围「一键重置」（非破坏）：写下当前功能的时间基线，此后「已测试」仅统计晚于该时刻的测试记录；
/// 不删 test_records/test_details（历史/排行榜/SRS 均保留）。
#[tauri::command]
pub fn reset_test_scope(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    reset_test_scope_core(&conn, feature, user_id)
}

fn reset_test_scope_core(
    conn: &Connection,
    feature: Feature,
    user_id: i64,
) -> Result<(), String> {
    // 记录重置瞬间最大记录 id，用于同秒边界的精确判定（不依赖秒级时间戳）
    let cleared_record_id: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(id), 0) FROM main.test_records WHERE user_id = ?1 AND feature = ?2",
            params![user_id, feature.as_str()],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO main.test_scope_reset(user_id, feature, cleared_at, cleared_record_id) \
         VALUES(?1, ?2, CURRENT_TIMESTAMP, ?3) \
         ON CONFLICT(user_id, feature) DO UPDATE SET cleared_at = CURRENT_TIMESTAMP, \
         cleared_record_id = excluded.cleared_record_id",
        params![user_id, feature.as_str(), cleared_record_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ============ 历史 / 排行榜 ============

/// 个人答题历史记录（按 feature，时间倒序）。
#[tauri::command]
pub fn get_history(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
) -> Result<Vec<HistoryRecord>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare_cached(
            "SELECT id, question_count, correct_count, accuracy, duration_seconds, duration_ms, created_at
             FROM main.test_records WHERE user_id = ?1 AND feature = ?2 ORDER BY created_at DESC, id DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![user_id, feature.as_str()], |r| {
            Ok(HistoryRecord {
                id: r.get(0)?,
                question_count: r.get(1)?,
                correct_count: r.get(2)?,
                accuracy: r.get(3)?,
                duration_seconds: r.get(4)?,
                duration_ms: r.get(5)?,
                created_at: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(rows)
}

/// 排行榜（按 feature）：指定题量维度，每用户取最佳成绩，再取前 10 名。
#[tauri::command]
pub fn get_leaderboard(
    state: State<DbState>,
    feature: Feature,
    question_count: i64,
) -> Result<Vec<LeaderboardEntry>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let sql = "
        SELECT username, accuracy, duration_seconds, duration_ms, created_at
        FROM (
            SELECT u.username AS username, tr.accuracy AS accuracy,
                   tr.duration_seconds AS duration_seconds, tr.duration_ms AS duration_ms, tr.created_at AS created_at,
                   ROW_NUMBER() OVER (
                       PARTITION BY tr.user_id
                       ORDER BY tr.accuracy DESC, tr.duration_ms ASC, tr.id ASC
                   ) AS rn
            FROM main.test_records tr
            JOIN main.users u ON u.id = tr.user_id
            WHERE tr.question_count = ?1 AND tr.feature = ?2
        )
        WHERE rn = 1
        ORDER BY accuracy DESC, duration_ms ASC
        LIMIT 10";
    let mut stmt = conn.prepare_cached(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![question_count, feature.as_str()], |r| {
            Ok(LeaderboardEntry {
                rank: 0,
                username: r.get(0)?,
                accuracy: r.get(1)?,
                duration_seconds: r.get(2)?,
                duration_ms: r.get(3)?,
                created_at: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect::<Vec<_>>();
    let mut out = rows;
    for (i, e) in out.iter_mut().enumerate() {
        e.rank = (i + 1) as i64;
    }
    Ok(out)
}

// ============ 消消乐词义配对（阶段33 批次4，娱乐分区） ============

/// 随机抽 n 个词做配对卡面（只要词形+含义,不需选项,避开 assemble 开销）。
#[tauri::command]
pub fn fetch_memory_words(
    state: State<DbState>,
    feature: Feature,
    count: Option<i64>,
) -> Result<Vec<ContentItem>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let n = count.unwrap_or(8).clamp(4, 12);
    let sql = format!("{} SELECT w.* FROM {} w ORDER BY RANDOM() LIMIT {n}", cte(feature), view(feature));
    query_items(&conn, feature, &sql, None)
}

/// 通关存档：一局一条（用时秒+对数）。
#[tauri::command]
pub fn save_memory_record(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
    elapsed_sec: i64,
    pairs: i64,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO main.memory_records(user_id, feature, elapsed_sec, pairs) VALUES(?1,?2,?3,?4)",
        params![user_id, feature.as_str(), elapsed_sec.max(0), pairs],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// 本人该功能最快通关用时（无记录返回 None）。
#[tauri::command]
pub fn get_memory_best(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
) -> Result<Option<i64>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    conn.query_row(
        "SELECT MIN(elapsed_sec) FROM main.memory_records WHERE user_id=?1 AND feature=?2",
        params![user_id, feature.as_str()],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

/// 娱乐榜：该功能每用户最佳（最快）成绩前 10，用时升序。
#[tauri::command]
pub fn get_memory_leaderboard(
    state: State<DbState>,
    feature: Feature,
) -> Result<Vec<MemoryEntry>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let sql = "
        SELECT username, elapsed_sec, pairs, created_at
        FROM (
            SELECT u.username AS username, m.elapsed_sec AS elapsed_sec, m.pairs AS pairs, m.created_at AS created_at,
                   ROW_NUMBER() OVER (PARTITION BY m.user_id ORDER BY m.elapsed_sec ASC, m.id ASC) AS rn
            FROM main.memory_records m
            JOIN main.users u ON u.id = m.user_id
            WHERE m.feature = ?1
        )
        WHERE rn = 1
        ORDER BY elapsed_sec ASC
        LIMIT 10";
    let mut stmt = conn.prepare_cached(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![feature.as_str()], |r| {
            Ok(MemoryEntry {
                rank: 0,
                username: r.get(0)?,
                elapsed_sec: r.get(1)?,
                pairs: r.get(2)?,
                created_at: r.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect::<Vec<_>>();
    let mut out = rows;
    for (i, e) in out.iter_mut().enumerate() {
        e.rank = (i + 1) as i64;
    }
    Ok(out)
}

// ============ 词库地图可视化（阶段33 批次5） ============

/// 地图节点查询核心（单测直接验证 SQL）：全量词 + CASE 四态（due > wrong > learned > new）。
pub(crate) fn word_map_items(
    conn: &Connection,
    f: Feature,
    user_id: i64,
) -> Result<Vec<WordMapItem>, String> {
    let feat = f.as_str();
    let sql = format!(
        "{c} SELECT w.*, CASE \
           WHEN EXISTS (SELECT 1 FROM main.srs_plan p WHERE p.user_id=?1 AND p.feature='{feat}' AND p.word_id=w.id AND p.next_due <= CAST(strftime('%s','now') AS INTEGER)) THEN 'due' \
           WHEN EXISTS (SELECT 1 FROM main.listen_progress p WHERE p.user_id=?1 AND p.feature='{feat}' AND p.word_id=w.id AND p.last_wrong <> '') THEN 'wrong' \
           WHEN w.id IN (SELECT lw.word_id FROM main.learned_words lw WHERE lw.user_id=?1 AND lw.feature='{feat}') THEN 'learned' \
           ELSE 'new' END AS map_status \
         FROM {v} w ORDER BY w.module, w.german_word",
        c = cte(f),
        v = view(f)
    );
    let mut stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
    let items = stmt
        .query_map(params![user_id], |row| {
            Ok(WordMapItem {
                item: build_item(f, row)?,
                status: row.get("map_status")?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(items)
}

/// 该功能全部词的地图数据（单 feature 几百词,一次给全前端分组渲染）。
#[tauri::command]
pub fn get_word_map(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
) -> Result<Vec<WordMapItem>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    word_map_items(&conn, feature, user_id)
}

/// 功能→物理词表映射（阴阳识别 / 复数识别 / 名词识记同为 words 表）。
pub(crate) fn table_of_feature(f: Feature) -> &'static str {
    match f {
        Feature::Gender | Feature::Plural | Feature::Noun => "words",
        Feature::Verb => "verbs",
        Feature::Adjective => "adjectives",
        Feature::Special => "special_words",
    }
}

/// 四张合并表词数与合计（单测直接验证,命令层只加锁包壳）。
pub(crate) fn word_table_counts_of(conn: &Connection) -> Result<WordTableCounts, String> {
    // 老实现按 5 张合并视图逐条 query_row；合并为一条语句，避免同一把连接锁上排 5 次队。
    let cte_body = |f: Feature| cte(f).strip_prefix("WITH ").unwrap_or_else(|| cte(f));
    let sql = format!(
        "WITH {},{},{},{},{} SELECT \
         (SELECT COUNT(*) FROM {}), (SELECT COUNT(*) FROM {}), \
         (SELECT COUNT(*) FROM {}), (SELECT COUNT(*) FROM {}), (SELECT COUNT(*) FROM {})",
        cte_body(Feature::Gender),
        cte_body(Feature::Plural),
        cte_body(Feature::Verb),
        cte_body(Feature::Adjective),
        cte_body(Feature::Special),
        view(Feature::Gender),
        view(Feature::Plural),
        view(Feature::Verb),
        view(Feature::Adjective),
        view(Feature::Special),
    );
    let (words, plural, verbs, adjectives, special): (i64, i64, i64, i64, i64) = conn
        .query_row(&sql, [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .map_err(|e| e.to_string())?;
    Ok(WordTableCounts {
        words,
        // 复数识别范围是 words 的子集（有复数词形的名词），单独计数供地图徽标显示真实题量；
        // 不计入 total，否则同源 words 的词会被双计。
        plural,
        verbs,
        adjectives,
        special,
        total: words + verbs + adjectives + special,
    })
}

/// 词库地图饼图总览：四张合并表（gender/noun 同源 words）词数与全库合计。
#[tauri::command]
pub fn get_word_table_counts(state: State<DbState>) -> Result<WordTableCounts, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    word_table_counts_of(&conn)
}

/// 四张合并表按模块分组的词数（单条 UNION ALL 语句；等级由前端 wordLevel(module) 派生聚合）。
/// 不含 plural——复数识别是 words 子集，等级矩阵按四类词口径与饼图一致。
pub(crate) fn module_type_counts_of(conn: &Connection) -> Result<Vec<ModuleTypeCount>, String> {
    let cte_body = |f: Feature| cte(f).strip_prefix("WITH ").unwrap_or_else(|| cte(f));
    let sql = format!(
        "WITH {g},{p},{v},{a},{s} \
         SELECT 'words', module, COUNT(*) FROM {vg} GROUP BY module \
         UNION ALL SELECT 'verbs', module, COUNT(*) FROM {vv} GROUP BY module \
         UNION ALL SELECT 'adjectives', module, COUNT(*) FROM {va} GROUP BY module \
         UNION ALL SELECT 'special_words', module, COUNT(*) FROM {vs} GROUP BY module",
        g = cte_body(Feature::Gender),
        p = cte_body(Feature::Plural),
        v = cte_body(Feature::Verb),
        a = cte_body(Feature::Adjective),
        s = cte_body(Feature::Special),
        vg = view(Feature::Gender),
        vv = view(Feature::Verb),
        va = view(Feature::Adjective),
        vs = view(Feature::Special),
    );
    let mut stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(ModuleTypeCount {
                table: r.get(0)?,
                module: r.get(1)?,
                count: r.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(rows)
}

/// 词库地图顶部等级矩阵数据源。
#[tauri::command]
pub fn get_module_type_counts(state: State<DbState>) -> Result<Vec<ModuleTypeCount>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    module_type_counts_of(&conn)
}

/// 四表真实检索核心（单测直接验证）：**单条 UNION ALL** 查四张合并表（此前每表一次全量 CTE 扫描，
/// 审计修复·N+1#5），返回每表 id 集（gender/noun 同源只查一次）。
pub(crate) fn word_map_search_items(
    conn: &Connection,
    q: &str,
) -> Result<Vec<WordMapTableHits>, String> {
    let strip = |f: Feature| cte(f).strip_prefix("WITH ").unwrap_or_else(|| cte(f));
    let cond = "german_word LIKE '%' || ?1 || '%' OR meaning_zh LIKE '%' || ?1 || '%' OR meaning_en LIKE '%' || ?1 || '%'";
    let sql = format!(
        "WITH {g},{v},{a},{sp} \
         SELECT 'words', id FROM (SELECT id FROM v_all_words WHERE {cond} LIMIT 400) \
         UNION ALL SELECT 'verbs', id FROM (SELECT id FROM v_all_verbs WHERE {cond} LIMIT 400) \
         UNION ALL SELECT 'adjectives', id FROM (SELECT id FROM v_all_adjectives WHERE {cond} LIMIT 400) \
         UNION ALL SELECT 'special_words', id FROM (SELECT id FROM v_all_special_words WHERE {cond} LIMIT 400)",
        g = strip(Feature::Gender),
        v = strip(Feature::Verb),
        a = strip(Feature::Adjective),
        sp = strip(Feature::Special),
    );
    let mut stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
    let rows: Vec<(String, i64)> = stmt
        .query_map(params![q], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    let mut out = Vec::new();
    for (table, feat) in [
        ("words", Feature::Gender),
        ("verbs", Feature::Verb),
        ("adjectives", Feature::Adjective),
        ("special_words", Feature::Special),
    ] {
        let _ = feat;
        let ids = rows.iter().filter(|(t, _)| t == table).map(|(_, i)| *i).collect();
        out.push(WordMapTableHits { table: table.to_string(), ids });
    }
    Ok(out)
}

/// 词库地图搜索：一次查四表;前端据此点亮有命中的模块图标并高亮当前模块点阵。
#[tauri::command]
pub fn search_word_map(
    state: State<DbState>,
    query: String,
) -> Result<Vec<WordMapTableHits>, String> {
    let q = query.trim().to_string();
    if q.is_empty() {
        return Ok(vec![]);
    }
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    word_map_search_items(&conn, &q)
}

// ============ 鲸鱼成长系统（阶段33 批次6） ============

/// 成长档案查询核心（单测直接验证口径）：跨 feature 汇总。
/// 累计答对口径（阶段33 批次7扩展）：测试/复习答对数 + 卡牌对战胜场数（每过一关 +1）。
pub(crate) fn growth_profile_of(conn: &Connection, user_id: i64) -> Result<GrowthProfile, String> {
    let total_correct: i64 = conn
        .query_row(
            "SELECT (SELECT COUNT(*) FROM main.test_details d \
                    JOIN main.test_records r ON r.id = d.record_id \
                    WHERE r.user_id = ?1 AND d.is_correct = 1) \
                  + (SELECT COALESCE(SUM(wins), 0) FROM main.battle_progress WHERE user_id = ?1)",
            params![user_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    // 按「物理表:词 id」去重：gender/plural/noun 同号是同一个词应去重，
    // 跨表同号（noun#42 vs verb#42）是两个词不能去重（审计修复·低危6）。
    let tbl_key = "CASE feature WHEN 'verb' THEN 'v:' WHEN 'adjective' THEN 'a:' WHEN 'special' THEN 's:' ELSE 'w:' END";
    let learned_words: i64 = conn
        .query_row(
            &format!("SELECT COUNT(DISTINCT {tbl_key} || word_id) FROM main.learned_words WHERE user_id = ?1"),
            params![user_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let graduated_words: i64 = conn
        .query_row(
            &format!("SELECT COUNT(DISTINCT {tbl_key} || word_id) FROM main.srs_graduated WHERE user_id = ?1"),
            params![user_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(GrowthProfile {
        total_correct,
        learned_words,
        graduated_words,
    })
}

/// 成长档案（跨 feature 汇总）：累计答对/已掌握词/错题毕业。
#[tauri::command]
pub fn get_growth_profile(state: State<DbState>, user_id: i64) -> Result<GrowthProfile, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    growth_profile_of(&conn, user_id)
}

/// 已展示过的鲸鱼形态（进化庆祝弹窗防重复,未记录返回 None）。
#[tauri::command]
pub fn get_seen_growth_stage(state: State<DbState>, user_id: i64) -> Result<Option<i64>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    conn.query_row(
        "SELECT stage FROM main.growth_stage WHERE user_id = ?1",
        params![user_id],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

/// 记录形态为“已见过”（庆祝弹窗弹后即写）。
#[tauri::command]
pub fn set_seen_growth_stage(state: State<DbState>, user_id: i64, stage: i64) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO main.growth_stage(user_id, stage) VALUES(?1,?2) \
         ON CONFLICT(user_id) DO UPDATE SET stage = ?2, updated_at = CURRENT_TIMESTAMP",
        params![user_id, stage],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ============ 卡牌对战（阶段33 批次7） ============

/// 关卡元信息：1~10 关，第 5/10 关为 BOSS（10 题取最长词）；普通关 5~7 题循环。
pub(crate) fn battle_level_info(level: i64) -> (i64, bool) {
    let lvl = level.clamp(1, 10);
    let boss = lvl == 5 || lvl == 10;
    if boss {
        (10, true)
    } else {
        (5 + (lvl - 1) % 3, false)
    }
}

/// 对战组卷核心（单测直接验证）：BOSS 关取该 feature 最长的 n 个词，普通关随机。
pub(crate) fn battle_words_of(
    conn: &Connection,
    f: Feature,
    level: i64,
) -> Result<Vec<Question>, String> {
    let (count, boss) = battle_level_info(level);
    let (v, c) = (view(f), cte(f));
    let order = if boss {
        "ORDER BY LENGTH(w.german_word) DESC"
    } else {
        "ORDER BY RANDOM()"
    };
    let sql = format!(
        "{c} SELECT w.* FROM {v} w {order} LIMIT {count}",
        c = c,
        v = v,
        order = order,
        count = count
    );
    let items = query_items(conn, f, &sql, None)?;
    assemble(f, conn, items)
}

/// 本关题目（不带用户维度：词库公共；复用三选一/冠词题管线,gender 也可战）。
#[tauri::command]
pub fn fetch_battle_words(
    state: State<DbState>,
    feature: Feature,
    level: i64,
) -> Result<Vec<Question>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    battle_words_of(&conn, feature, level)
}

/// 存档进度：已通关最高关卡（无记录 None=0）。
#[tauri::command]
pub fn get_battle_progress(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
) -> Result<Option<i64>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    conn.query_row(
        "SELECT level FROM main.battle_progress WHERE user_id = ?1 AND feature = ?2",
        params![user_id, feature.as_str()],
        |r| r.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

/// 过关结算：level 只单调推高（MAX 老值/新值）；win=true 时胜场 +1（计入鲸鱼成长）。
#[tauri::command]
pub fn save_battle_progress(
    state: State<DbState>,
    feature: Feature,
    user_id: i64,
    level: i64,
    win: bool,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO main.battle_progress(user_id, feature, level, wins) VALUES(?1,?2,?3,?4) \
         ON CONFLICT(user_id, feature) DO UPDATE SET \
           level = MAX(battle_progress.level, excluded.level), \
           wins  = battle_progress.wins + ?4, \
           updated_at = CURRENT_TIMESTAMP",
        params![user_id, feature.as_str(), level.clamp(0, 10), win as i64],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ============ 时间胶囊（阶段33 批次9） ============

/// 埋下胶囊：正文非空,open_at 为 unix 秒。
#[tauri::command]
pub fn create_capsule(state: State<DbState>, user_id: i64, note: String, open_at: i64) -> Result<i64, String> {
    let note = note.trim().to_string();
    if note.is_empty() {
        return Err("capsule_empty".into());
    }
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO main.capsules(user_id, note, open_at) VALUES(?1,?2,?3)",
        params![user_id, note, open_at],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

/// 到期未拆胶囊（登录后弹窗队列）：时间口径 CAST AS INTEGER（同 SRS）。
#[tauri::command]
pub fn get_due_capsules(state: State<DbState>, user_id: i64) -> Result<Vec<Capsule>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare_cached(
            "SELECT id, note, open_at, opened, created_at FROM main.capsules \
             WHERE user_id = ?1 AND opened = 0 AND open_at <= CAST(strftime('%s','now') AS INTEGER) \
             ORDER BY open_at ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![user_id], capsule_row)
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(rows)
}

/// 全部胶囊（历史回看页）：新埋的在前。
#[tauri::command]
pub fn get_capsules(state: State<DbState>, user_id: i64) -> Result<Vec<Capsule>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare_cached(
            "SELECT id, note, open_at, opened, created_at FROM main.capsules \
             WHERE user_id = ?1 ORDER BY open_at DESC LIMIT 200",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![user_id], capsule_row)
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(rows)
}

/// 拆封后标记（庆祝弹窗只弹一次的关键）。
#[tauri::command]
pub fn mark_capsule_opened(state: State<DbState>, user_id: i64, capsule_id: i64) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE main.capsules SET opened = 1 WHERE id = ?1 AND user_id = ?2",
        params![capsule_id, user_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn capsule_row(row: &Row) -> rusqlite::Result<Capsule> {
    Ok(Capsule {
        id: row.get("id")?,
        note: row.get("note")?,
        open_at: row.get("open_at")?,
        opened: row.get::<_, i64>("opened")? != 0,
        created_at: row.get("created_at")?,
    })
}

// ============ 导入（分功能格式）============

#[derive(Debug, serde::Deserialize)]
struct ImportExample {
    #[serde(default)]
    de: Option<String>,
    #[serde(default)]
    phonetic: Option<String>,
    #[serde(default)]
    zh: Option<String>,
    #[serde(default)]
    en: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
struct ImportNoun {
    german_word: String,
    gender: String,
    #[serde(default)]
    gender_recog: Option<String>,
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
    plural_format: Option<String>,
    #[serde(default)]
    example: Option<ImportExample>,
}

#[derive(Debug, serde::Deserialize, Default, Clone)]
struct ImportPerson {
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

#[derive(Debug, serde::Deserialize, Default, Clone)]
struct ImportConj {
    #[serde(default)]
    present: ImportPerson,
    #[serde(default)]
    past: ImportPerson,
}

#[derive(Debug, serde::Deserialize)]
struct ImportVerb {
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
    example: Option<ImportExample>,
    #[serde(default)]
    conjugation: Option<ImportConj>,
}

#[derive(Debug, serde::Deserialize)]
struct ImportAdj {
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
    adjective_type: Option<String>,
    #[serde(default)]
    comparative: Option<String>,
    #[serde(default)]
    superlative: Option<String>,
    #[serde(default)]
    original_format: Option<String>,
    #[serde(default)]
    example: Option<ImportExample>,
}

#[derive(Debug, serde::Deserialize, Default, Clone)]
struct ImportDetail {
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

#[derive(Debug, serde::Deserialize)]
struct ImportSpecial {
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
    example: Option<ImportExample>,
    #[serde(default)]
    special_detail: Option<ImportDetail>,
}

/// 载入某 feature 视图已有的去重键：所有表均按 german_word 拼字面去重（区分大小写），
/// 跨 base ∪ overlay 合并层比对；拼写完全一致即视为同一单词不再录入。
fn load_seen(conn: &Connection, f: Feature) -> Result<std::collections::HashSet<String>, String> {
    let mut seen = std::collections::HashSet::new();
    let sql = format!("{} SELECT german_word FROM {}", cte(f), view(f));
    let mut stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(r.get::<_, Option<String>>(0)?
                .unwrap_or_default()
                .trim()
                .to_string())
        })
        .map_err(|e| e.to_string())?;
    for w in rows.flatten() {
        seen.insert(w);
    }
    Ok(seen)
}

fn ex_cols(ex: Option<&ImportExample>) -> [Option<String>; 4] {
    match ex {
        Some(e) => [
            e.de.clone(),
            e.phonetic.clone(),
            e.zh.clone(),
            e.en.clone(),
        ],
        None => [None, None, None, None],
    }
}

/// 导入过程计数器：即使中途失败，已解析/已处理数也会写入 import_history。
#[derive(Debug, Default, Clone, Copy)]
struct RunStats {
    total: usize,
    inserted: usize,
    skipped: usize,
}

/// 导入时的查重判定：关闭去重时一律不跳过（允许同拼写重复录入）。
fn is_duplicate(
    dedupe: bool,
    seen: &std::collections::HashSet<String>,
    german_word: &str,
) -> bool {
    dedupe && seen.contains(german_word)
}

/// 单条未能匹配语义场景的新词；整批导入失败时一次性返回，便于用户定位 JSON 中的问题词。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportSceneIssue {
    /// 在本次 JSON 数组中的 1-based 序号。
    index: usize,
    /// 实际写入的词表：words / verbs / adjectives / special_words。
    table: String,
    german_word: String,
    meaning_zh: String,
    meaning_en: String,
    /// auto_match 的原始报错（含参与匹配的三语文本）。
    reason: String,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct ImportSceneIssueReport {
    count: usize,
    issues: Vec<ImportSceneIssue>,
}

const NO_SCENE_MATCH_PREFIX: &str = "NO_SCENE_MATCH:";

/// 结构化错误负载放在错误码后面：`NO_SCENE_MATCH:{json}`。
/// 前端既能按错误码做本地化，也能解析出完整问题词列表；import_history.error_msg 同样保存该串。
fn scene_issue_error(issues: Vec<ImportSceneIssue>) -> String {
    let report = ImportSceneIssueReport {
        count: issues.len(),
        issues,
    };
    match serde_json::to_string(&report) {
        Ok(json) => format!("{NO_SCENE_MATCH_PREFIX}{json}"),
        Err(_) => format!("{NO_SCENE_MATCH_PREFIX}count={}", report.count),
    }
}

fn make_scene_issue(
    index: usize,
    table: &str,
    german_word: &str,
    meaning_zh: &Option<String>,
    meaning_en: &Option<String>,
    reason: String,
) -> ImportSceneIssue {
    ImportSceneIssue {
        index,
        table: table.to_string(),
        german_word: german_word.to_string(),
        meaning_zh: meaning_zh.as_deref().unwrap_or_default().to_string(),
        meaning_en: meaning_en.as_deref().unwrap_or_default().to_string(),
        reason,
    }
}

/// 管理员增量导入：按 feature 解析 → 跨库幂等校验 → 写 overlay 表；
/// 无论成功/失败均写入一行 import_history（用户/时间/文件名/状态/三个计数）。
/// `dedupe`：是否开启单词去重（默认开）；关闭时同拼写一律新增（overlay 已无唯一约束）。
/// `auto_match`：导入后是否立即做语义场景匹配（默认关）；开启时仍沿用未匹配整批回滚口径。
#[tauri::command]
pub fn import_json(
    state: State<DbState>,
    app: tauri::AppHandle,
    user_id: i64,
    feature: Feature,
    file_name: String,
    dedupe: Option<bool>,
    auto_match: Option<bool>,
    json: String,
) -> Result<ImportStats, String> {
    let dedupe = dedupe.unwrap_or(true);
    let auto_match = auto_match.unwrap_or(false);
    // plural 不是可导入功能（v_all_plural 只是 words 的有复数子集，去重集退化会重复插词）——归并为 noun（审计修复·低危7）。
    let feature = if feature == Feature::Plural { Feature::Noun } else { feature };
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    // 权限：仅管理员（非法调用不写历史）
    let is_admin: i64 = conn
        .query_row(
            "SELECT COALESCE(is_admin,0) FROM main.users WHERE id = ?1",
            params![user_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if is_admin != 1 {
        return Err("FORBIDDEN".into());
    }
    let username: String = conn
        .query_row(
            "SELECT username FROM main.users WHERE id = ?1",
            params![user_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;

    let mut st = RunStats::default();
    // 阶段35 批次3：收集本次新导入词 (音频key, 德语词)，提交成功后交后台渲染队列
    let mut new_words: Vec<(String, String)> = Vec::new();
    let outcome = run_import(
        &conn,
        &app,
        feature,
        &json,
        dedupe,
        auto_match,
        &mut st,
        &mut new_words,
    );
    let (status, error_msg): (&str, Option<String>) = match &outcome {
        Ok(()) => ("success", None),
        Err(e) => ("failed", Some(e.clone())),
    };
    // 历史写入失败不影响主流程结果
    let _ = conn.execute(
        "INSERT INTO main.import_history(user_id, username, feature, file_name, status, total, skipped, inserted, dedupe, error_msg)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![
            user_id,
            username,
            feature_key(feature),
            file_name,
            status,
            st.total as i64,
            st.skipped as i64,
            st.inserted as i64,
            if dedupe { 1i64 } else { 0i64 },
            error_msg
        ],
    );
    // 用户 2026-10-21（第2项）：导入不再自动渲染任何语言的音频（de/en/zh 均不渲染）。
    // 音频改由配置页「一键渲染」按需生成（见第3项）。历史 new_words 采集保留但不再消费。
    let _ = &new_words;
    outcome.map(|_| ImportStats {
        total: st.total,
        inserted: st.inserted,
        skipped: st.skipped,
    })
}

/// 导入主体（在 import_json 的权限检查后调用）：同一事务内写入 overlay 表。
/// dedupe=false 时不载入去重集，也不会把本批写入的词记进去——同文件内重复同样一律录入。
fn run_import(
    conn: &Connection,
    app: &tauri::AppHandle,
    feature: Feature,
    json: &str,
    dedupe: bool,
    auto_match: bool,
    st: &mut RunStats,
    new_words: &mut Vec<(String, String)>,
) -> Result<(), String> {
    run_import_with(conn, feature, json, dedupe, auto_match, st, new_words, |payload| {
        let _ = app.emit("import-progress", payload);
    })
}

/// 与 Tauri AppHandle 解耦的导入主体，便于单测直接验证整批回滚与问题词汇总。
fn run_import_with<F>(
    conn: &Connection,
    feature: Feature,
    json: &str,
    dedupe: bool,
    auto_match: bool,
    st: &mut RunStats,
    new_words: &mut Vec<(String, String)>,
    emit: F,
) -> Result<(), String>
where
    F: Fn(serde_json::Value),
{
    emit(serde_json::json!({ "stage": "parsing", "processed": 0, "total": 0 }));
    let mut seen = if dedupe {
        load_seen(conn, feature)?
    } else {
        std::collections::HashSet::new()
    };
    // ⚠ 先解析再开事务：格式错误直接报错返回，绝不在连接上留下未结束的事务
    enum Parsed {
        Nouns(Vec<ImportNoun>),
        Verbs(Vec<ImportVerb>),
        Adjs(Vec<ImportAdj>),
        Specials(Vec<ImportSpecial>),
    }
    let parsed = match feature {
        Feature::Gender | Feature::Plural | Feature::Noun => Parsed::Nouns(
            serde_json::from_str(json).map_err(|e| format!("JSON 解析失败: {e}"))?,
        ),
        Feature::Verb => Parsed::Verbs(
            serde_json::from_str(json).map_err(|e| format!("JSON 解析失败: {e}"))?,
        ),
        Feature::Adjective => Parsed::Adjs(
            serde_json::from_str(json).map_err(|e| format!("JSON 解析失败: {e}"))?,
        ),
        Feature::Special => Parsed::Specials(
            serde_json::from_str(json).map_err(|e| format!("JSON 解析失败: {e}"))?,
        ),
    };
    st.total = match &parsed {
        Parsed::Nouns(v) => v.len(),
        Parsed::Verbs(v) => v.len(),
        Parsed::Adjs(v) => v.len(),
        Parsed::Specials(v) => v.len(),
    };
    // 以下写入全部在同一事务内：任一条 INSERT 失败即 ROLLBACK（全有或全无，不留半截数据）
    conn.execute_batch("BEGIN").map_err(|e| e.to_string())?;

    let step_emit = |processed: usize, total: usize| {
        emit(serde_json::json!({ "stage": "writing", "processed": processed, "total": total }));
    };
    // 未命中语义场景的词先收集，全部处理完再统一回滚：用户一次就能看到所有问题词，
    // 而不是修一个再导入一次才暴露下一个。
    let mut scene_issues: Vec<ImportSceneIssue> = Vec::new();

    match parsed {
        Parsed::Nouns(items) => {
            for (i, w) in items.iter().enumerate() {
                let gw = w.german_word.trim().to_string();
                let g = w.gender.trim().to_string();
                let valid = !gw.is_empty() && (g == "der" || g == "die" || g == "das");
                // 去重只看拼字（区分大小写）：库内已有同拼写单词即视为重复，不再录；关闭去重时一概录入
                if !valid || is_duplicate(dedupe, &seen, &gw) {
                    st.skipped += 1;
                } else {
                    let [d, p, z, e] = ex_cols(w.example.as_ref());
                    let recog = w
                        .gender_recog
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);
                    conn.execute(
                        "INSERT INTO main.words(german_word, gender, gender_recog, phonetic, meaning_zh, meaning_en, single_format, plural_format, module, example_de, example_phonetic, example_zh, example_en, word_class)
                         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13, COALESCE(?14, 'noun'))",
                        params![gw, g, recog, w.phonetic, w.meaning_zh, w.meaning_en, w.single_format, w.plural_format, w.module, d, p, z, e, w.word_class],
                    )
                    .map_err(|e| { let _ = conn.execute_batch("ROLLBACK"); format!("写入失败: {e}") })?;
                    let row_id = conn.last_insert_rowid();
                    if dedupe {
                        seen.insert(gw.clone());
                    }
                    if auto_match {
                        match scene::auto_match(conn, "words", row_id) {
                            Ok(()) => {
                                new_words.push((format!("noun_{row_id}"), gw));
                                st.inserted += 1;
                            }
                            Err(e) if e.starts_with(NO_SCENE_MATCH_PREFIX) => {
                                scene_issues.push(make_scene_issue(
                                    i + 1, "words", &gw, &w.meaning_zh, &w.meaning_en, e,
                                ));
                            }
                            Err(e) => {
                                let _ = conn.execute_batch("ROLLBACK");
                                return Err(format!("AUTO_SCENE_FAILED: {e}"));
                            }
                        }
                    } else {
                        new_words.push((format!("noun_{row_id}"), gw));
                        st.inserted += 1;
                    }
                }
                if i + 1 == st.total || (i + 1) % ((st.total / 20).max(1)) == 0 {
                    step_emit(i + 1, st.total);
                }
            }
        }
        Parsed::Verbs(items) => {
            for (i, w) in items.iter().enumerate() {
                let gw = w.german_word.trim().to_string();
                if gw.is_empty() || is_duplicate(dedupe, &seen, &gw) {
                    st.skipped += 1;
                    if i + 1 == st.total || (i + 1) % ((st.total / 20).max(1)) == 0 {
                        step_emit(i + 1, st.total);
                    }
                    continue;
                }
                let [d, p, z, e] = ex_cols(w.example.as_ref());
                let c = w.conjugation.clone().unwrap_or_default();
                conn.execute(
                    "INSERT INTO main.verbs(german_word, module, phonetic, meaning_zh, meaning_en, verb_type, separable, auxiliary, past_participle, third_person_singular_present, third_person_singular_past, original_format, example_de, example_phonetic, example_zh, example_en, conj_present_ich, conj_present_du, conj_present_er_es_sie, conj_present_ihr, conj_present_wir_sie_Sie, conj_past_ich, conj_past_du, conj_past_er_es_sie, conj_past_ihr, conj_past_wir_sie_Sie, word_class)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26, COALESCE(?27, 'verb'))",
                    params![gw, w.module, w.phonetic, w.meaning_zh, w.meaning_en, w.verb_type, w.separable, w.auxiliary, w.past_participle, w.third_person_singular_present, w.third_person_singular_past, w.original_format, d, p, z, e,
                            c.present.ich, c.present.du, c.present.er_es_sie, c.present.ihr, c.present.wir_sie_sie,
                            c.past.ich, c.past.du, c.past.er_es_sie, c.past.ihr, c.past.wir_sie_sie, w.word_class],
                )
                .map_err(|e| { let _ = conn.execute_batch("ROLLBACK"); format!("写入失败: {e}") })?;
                let row_id = conn.last_insert_rowid();
                if dedupe {
                    seen.insert(gw.clone());
                }
                if auto_match {
                    match scene::auto_match(conn, "verbs", row_id) {
                        Ok(()) => {
                            new_words.push((format!("verb_{row_id}"), gw));
                            st.inserted += 1;
                        }
                        Err(e) if e.starts_with(NO_SCENE_MATCH_PREFIX) => {
                            scene_issues.push(make_scene_issue(
                                i + 1, "verbs", &gw, &w.meaning_zh, &w.meaning_en, e,
                            ));
                        }
                        Err(e) => {
                            let _ = conn.execute_batch("ROLLBACK");
                            return Err(format!("AUTO_SCENE_FAILED: {e}"));
                        }
                    }
                } else {
                    new_words.push((format!("verb_{row_id}"), gw));
                    st.inserted += 1;
                }
                if i + 1 == st.total || (i + 1) % ((st.total / 20).max(1)) == 0 {
                    step_emit(i + 1, st.total);
                }
            }
        }
        Parsed::Adjs(items) => {
            for (i, w) in items.iter().enumerate() {
                let gw = w.german_word.trim().to_string();
                if gw.is_empty() || is_duplicate(dedupe, &seen, &gw) {
                    st.skipped += 1;
                    if i + 1 == st.total || (i + 1) % ((st.total / 20).max(1)) == 0 {
                        step_emit(i + 1, st.total);
                    }
                    continue;
                }
                let [d, p, z, e] = ex_cols(w.example.as_ref());
                conn.execute(
                    "INSERT INTO main.adjectives(german_word, module, phonetic, meaning_zh, meaning_en, adjective_type, comparative, superlative, original_format, example_de, example_phonetic, example_zh, example_en, word_class)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13, COALESCE(?14, 'adjective'))",
                    params![gw, w.module, w.phonetic, w.meaning_zh, w.meaning_en, w.adjective_type, w.comparative, w.superlative, w.original_format, d, p, z, e, w.word_class],
                )
                .map_err(|e| { let _ = conn.execute_batch("ROLLBACK"); format!("写入失败: {e}") })?;
                let row_id = conn.last_insert_rowid();
                if dedupe {
                    seen.insert(gw.clone());
                }
                if auto_match {
                    match scene::auto_match(conn, "adjectives", row_id) {
                        Ok(()) => {
                            new_words.push((format!("adjective_{row_id}"), gw));
                            st.inserted += 1;
                        }
                        Err(e) if e.starts_with(NO_SCENE_MATCH_PREFIX) => {
                            scene_issues.push(make_scene_issue(
                                i + 1, "adjectives", &gw, &w.meaning_zh, &w.meaning_en, e,
                            ));
                        }
                        Err(e) => {
                            let _ = conn.execute_batch("ROLLBACK");
                            return Err(format!("AUTO_SCENE_FAILED: {e}"));
                        }
                    }
                } else {
                    new_words.push((format!("adjective_{row_id}"), gw));
                    st.inserted += 1;
                }
                if i + 1 == st.total || (i + 1) % ((st.total / 20).max(1)) == 0 {
                    step_emit(i + 1, st.total);
                }
            }
        }
        Parsed::Specials(items) => {
            for (i, w) in items.iter().enumerate() {
                let gw = w.german_word.trim().to_string();
                if gw.is_empty() || is_duplicate(dedupe, &seen, &gw) {
                    st.skipped += 1;
                    if i + 1 == st.total || (i + 1) % ((st.total / 20).max(1)) == 0 {
                        step_emit(i + 1, st.total);
                    }
                    continue;
                }
                let [d, p, z, e] = ex_cols(w.example.as_ref());
                let det = w.special_detail.clone().unwrap_or_default();
                conn.execute(
                    "INSERT INTO main.special_words(german_word, word_class, module, phonetic, meaning_zh, meaning_en, single_format, example_de, example_phonetic, example_zh, example_en, special_original, special_comparative, special_superlative, special_origin, special_note_zh, special_note_en)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
                    params![gw, w.word_class, w.module, w.phonetic, w.meaning_zh, w.meaning_en, w.single_format, d, p, z, e,
                            det.original, det.comparative, det.superlative, det.origin, det.note_zh, det.note_en],
                )
                .map_err(|e| { let _ = conn.execute_batch("ROLLBACK"); format!("写入失败: {e}") })?;
                let row_id = conn.last_insert_rowid();
                if dedupe {
                    seen.insert(gw.clone());
                }
                if auto_match {
                    match scene::auto_match(conn, "special_words", row_id) {
                        Ok(()) => {
                            new_words.push((format!("special_{row_id}"), gw));
                            st.inserted += 1;
                        }
                        Err(e) if e.starts_with(NO_SCENE_MATCH_PREFIX) => {
                            scene_issues.push(make_scene_issue(
                                i + 1, "special_words", &gw, &w.meaning_zh, &w.meaning_en, e,
                            ));
                        }
                        Err(e) => {
                            let _ = conn.execute_batch("ROLLBACK");
                            return Err(format!("AUTO_SCENE_FAILED: {e}"));
                        }
                    }
                } else {
                    new_words.push((format!("special_{row_id}"), gw));
                    st.inserted += 1;
                }
                if i + 1 == st.total || (i + 1) % ((st.total / 20).max(1)) == 0 {
                    step_emit(i + 1, st.total);
                }
            }
        }
    }
    if auto_match && !scene_issues.is_empty() {
        // 仅在显式开启 auto_match 时执行：全有或全无，所有未匹配词一次性报告，本批一个都不保留。
        let _ = conn.execute_batch("ROLLBACK");
        st.skipped += scene_issues.len();
        st.inserted = 0;
        new_words.clear();
        return Err(scene_issue_error(scene_issues));
    }
    conn.execute_batch("COMMIT").map_err(|e| {
        let _ = conn.execute_batch("ROLLBACK");
        format!("提交失败: {e}")
    })?;
    Ok(())
}

/// 查询全部导入历史（含失败记录），最新在前；仅管理员可调。
#[tauri::command]
pub fn list_import_history(
    state: State<DbState>,
    user_id: i64,
) -> Result<Vec<ImportHistoryRow>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let is_admin: i64 = conn
        .query_row(
            "SELECT COALESCE(is_admin,0) FROM main.users WHERE id = ?1",
            params![user_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if is_admin != 1 {
        return Err("FORBIDDEN".into());
    }
    let mut stmt = conn
        .prepare_cached(
            "SELECT id, user_id, username, feature, file_name, status, total, skipped, inserted, dedupe, error_msg, created_at
             FROM main.import_history ORDER BY id DESC LIMIT 500",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(ImportHistoryRow {
                id: r.get(0)?,
                user_id: r.get(1)?,
                username: r.get(2)?,
                feature: r.get(3)?,
                file_name: r.get(4)?,
                status: r.get(5)?,
                total: r.get(6)?,
                skipped: r.get(7)?,
                inserted: r.get(8)?,
                dedupe: r.get::<_, i64>(9)? != 0,
                error_msg: r.get(10)?,
                created_at: r.get(11)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

// ============ 单词管理（阶段31）============

/// 可编辑词表白名单（table_name → 库名/可编辑列）；列名一律经此校验后才拼进 SQL。
const WM_TABLES: [(&str, &str, &[&str]); 4] = [
    (
        "words",
        "main",
        &[
            "german_word", "gender", "gender_recog", "word_class", "phonetic", "meaning_zh", "meaning_en",
            "single_format", "plural_format", "module", "example_de", "example_phonetic", "example_zh", "example_en",
        ],
    ),
    (
        "verbs",
        "main",
        &[
            "german_word", "word_class", "module", "phonetic", "meaning_zh", "meaning_en", "verb_type",
            "separable", "auxiliary", "past_participle", "third_person_singular_present",
            "third_person_singular_past", "original_format", "example_de", "example_phonetic",
            "example_zh", "example_en", "conj_present_ich", "conj_present_du",
            "conj_present_er_es_sie", "conj_present_ihr", "conj_present_wir_sie_Sie",
            "conj_past_ich", "conj_past_du", "conj_past_er_es_sie", "conj_past_ihr",
            "conj_past_wir_sie_Sie",
        ],
    ),
    (
        "adjectives",
        "main",
        &[
            "german_word", "word_class", "module", "phonetic", "meaning_zh", "meaning_en", "adjective_type",
            "comparative", "superlative", "original_format", "example_de", "example_phonetic",
            "example_zh", "example_en",
        ],
    ),
    (
        "special_words",
        "main",
        &[
            "german_word", "word_class", "module", "phonetic", "meaning_zh", "meaning_en",
            "single_format", "example_de", "example_phonetic", "example_zh", "example_en",
            "special_original", "special_comparative", "special_superlative", "special_origin",
            "special_note_zh", "special_note_en",
        ],
    ),
];

fn wm_conf(table: &str) -> Option<(&'static str, &'static [&'static str])> {
    WM_TABLES
        .iter()
        .find(|(t, _, _)| *t == table)
        .map(|(_, db, cols)| (*db, *cols))
}

/// 判断某 id 在当前连接里实际位于哪一层。发布底包会把 overlay 行按原 id（≥ 1e6）烘进 base，
/// 干净安装的 overlay 为空，不能再按 id 阈值猜层；必须查物理表。
fn wm_row_in_layer(conn: &Connection, layer: &str, table: &str, id: i64) -> bool {
    conn.query_row(
        &format!("SELECT 1 FROM {layer}.{table} WHERE id = ?1"),
        params![id],
        |_| Ok(()),
    )
    .is_ok()
}

#[cfg(test)]
fn wm_layer_of_conn(conn: &Connection, table: &str, id: i64) -> &'static str {
    if wm_row_in_layer(conn, "main", table, id) {
        "overlay"
    } else {
        "base"
    }
}

/// 物理层对应的 SQLite schema 名：`main`（overlay 数据）或 `base`（发布底包）。
/// 与 wm_layer_of_conn 的 UI 层名不同：后者返回 "overlay"，不能直接拼进 `FROM {schema}.{table}`。
fn wm_schema_of_conn(conn: &Connection, table: &str, id: i64) -> &'static str {
    if wm_row_in_layer(conn, "main", table, id) {
        "main"
    } else {
        "base"
    }
}

/// 仅管理员可操作（与 import_json 同口径）；pub(crate) 供 voices.rs 等模块复用。
pub(crate) fn wm_require_admin(conn: &Connection, user_id: i64) -> Result<(), String> {
    let is_admin: i64 = conn
        .query_row(
            "SELECT COALESCE(is_admin,0) FROM main.users WHERE id = ?1",
            params![user_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if is_admin != 1 {
        return Err("FORBIDDEN".into());
    }
    Ok(())
}

/// 把列 map 按白名单过滤为 (列名, 值) 有序列表；白名单外列直接丢弃。
fn wm_columns(table: &str, fields: &std::collections::HashMap<String, String>) -> Vec<(String, Option<String>)> {
    let cols: &[&str] = match WM_TABLES.iter().find(|(t, _, _)| *t == table) {
        Some((_, _, c)) => c,
        None => return vec![],
    };
    cols.iter()
        .filter(|c| fields.contains_key(**c))
        .map(|c| {
            let v = fields[*c].trim();
            ((*c).to_string(), if v.is_empty() { None } else { Some(v.to_string()) })
        })
        .collect()
}

/// 读取一行全部可编辑列（list of (col, value)，NULL → None）。
fn wm_fetch_row(
    conn: &Connection,
    layer: &str,
    table: &str,
    id: i64,
) -> Result<Vec<(String, Option<String>)>, String> {
    let cols = wm_columns_all(table)?;
    let sql = format!(
        "SELECT {} FROM {layer}.{table} WHERE id = ?1",
        cols.join(", ")
    );
    let mut stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
    let out = stmt.query_row(params![id], |r| {
        cols.iter()
            .enumerate()
            .map(|(i, c)| {
                // 列可能是 INTEGER（verbs.separable：0/1）；r.get::<Option<String>>
                // 遇到整数会抛 InvalidColumnType，旧实现把它吞成 WORD_NOT_FOUND，
                // 导致所有动词点编辑都报「未找到该单词」。按存储类型读取后归一成文本。
                let v: rusqlite::types::Value = r.get(i)?;
                let text = match v {
                    rusqlite::types::Value::Null => None,
                    rusqlite::types::Value::Text(s) => Some(s),
                    rusqlite::types::Value::Integer(n) => Some(n.to_string()),
                    rusqlite::types::Value::Real(f) => Some(f.to_string()),
                    rusqlite::types::Value::Blob(_) => None,
                };
                Ok((c.to_string(), text))
            })
            .collect::<rusqlite::Result<Vec<_>>>()
    });
    out.map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => "WORD_NOT_FOUND".to_string(),
        _ => format!("WM_FETCH_FAILED: {e}"),
    })
}

/// 白名单列名列表（按表）。
fn wm_columns_all(table: &str) -> Result<&'static [&'static str], String> {
    wm_conf(table)
        .map(|(_, cols)| cols)
        .ok_or_else(|| "INVALID_TABLE".to_string())
}

/// 检索结果分页（阶段38）：命中列表 + 四表命中总数 + 是否还有下一页。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub hits: Vec<WordSearchHit>,
    pub total: i64,
    pub has_more: bool,
}

/// 构造某张合并表的检索 SQL（`?1` 检索词、`?2` limit、`?3` offset）。抽成纯函数便于单测防语法回归。
/// 固定 `ORDER BY id`：分页必须稳定，否则翻页会重复/丢行。
fn wm_search_sql(feat: Feature, table: &str, extra_sel: &str, is_exact: bool) -> String {
    let op = if is_exact { "= ?1" } else { "LIKE '%' || ?1 || '%'" };
    // layer 随结果行按主键 EXISTS 判定（一次 CTE 扫描），不再逐表全量读 overlay id 集合。
    format!(
        "{} SELECT w.id, w.german_word, w.phonetic, w.meaning_zh, w.meaning_en{}, \
         CASE WHEN EXISTS(SELECT 1 FROM main.{table} o WHERE o.id = w.id) THEN 'overlay' ELSE 'base' END AS layer \
         FROM {} w WHERE w.german_word {} ORDER BY w.id LIMIT ?2 OFFSET ?3",
        cte(feat),
        extra_sel,
        view(feat),
        op
    )
}

/// 检索单词：在四张合并表（base⊕overlay，已剔除被覆盖/删除行）中按拼写检索。
/// exact=true 精确匹配（忽略大小写），否则包含匹配；`limit` 默认 50 上限 200，按四表固定顺序跨表连续分页。
/// 命中项额外标记该词是否已有「纠正发音」音频（阶段44：列一次 override 目录，不逐词 is_file）。
#[tauri::command]
pub fn search_words(
    app: tauri::AppHandle,
    state: State<DbState>,
    user_id: i64,
    query: String,
    exact: Option<bool>,
    offset: Option<i64>,
    limit: Option<i64>,
) -> Result<SearchResult, String> {
    let _ = user_id; // 登录用户均可查（写操作另限管理员）
    let q = query.trim().to_string();
    let limit = limit.unwrap_or(50).clamp(1, 200);
    let offset = offset.unwrap_or(0).max(0);
    if q.is_empty() {
        return Ok(SearchResult {
            hits: vec![],
            total: 0,
            has_more: false,
        });
    }
    let is_exact = exact.unwrap_or(false);
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    // 1) 先算各表命中数：total 与“全局 offset 落到哪张表”都靠它。
    //    单条语句 4 个标量子查询（此前 4 次独立全量 CTE 扫描，审计修复·N+1#4）。
    let op = if is_exact { "= ?1" } else { "LIKE '%' || ?1 || '%'" };
    let strip = |f: Feature| cte(f).strip_prefix("WITH ").unwrap_or_else(|| cte(f));
    let counts_sql = format!(
        "WITH {g},{v},{a},{sp} SELECT \
         (SELECT COUNT(*) FROM v_all_words WHERE german_word {op}), \
         (SELECT COUNT(*) FROM v_all_verbs WHERE german_word {op}), \
         (SELECT COUNT(*) FROM v_all_adjectives WHERE german_word {op}), \
         (SELECT COUNT(*) FROM v_all_special_words WHERE german_word {op})",
        g = strip(Feature::Gender),
        v = strip(Feature::Verb),
        a = strip(Feature::Adjective),
        sp = strip(Feature::Special),
    );
    let counts: Vec<(&str, Feature, Option<&str>, i64)> = {
        let mut stmt = conn.prepare_cached(&counts_sql).map_err(|e| e.to_string())?;
        let (nw, nv, na, ns) = stmt
            .query_row(params![q], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map_err(|e| e.to_string())?;
        vec![
            ("words", Feature::Gender, Some("gender"), nw),
            ("verbs", Feature::Verb, None, nv),
            ("adjectives", Feature::Adjective, None, na),
            ("special_words", Feature::Special, Some("word_class"), ns),
        ]
    };
    let total: i64 = counts.iter().map(|c| c.3).sum();
    // 2) 按全局 offset/limit 跨表切窗：跳过整表；落到某表后取局部窗口，直到凑满 limit
    let mut skip = offset;
    let mut take = limit;
    let mut hits: Vec<WordSearchHit> = Vec::new();
    for (table, feat, extra_col, n) in counts {
        if take <= 0 {
            break;
        }
        if skip >= n {
            skip -= n;
            continue;
        }
        let local_offset = skip;
        skip = 0;
        let local_limit = (n - local_offset).min(take);
        let (extra_sel, extra_key, with_recog) = match extra_col {
            Some(c) if table == "words" => (format!(", {c}, gender_recog"), Some(c), true),
            Some(c) => (format!(", {c}"), Some(c), false),
            None => (String::new(), None, false),
        };
        let sql = wm_search_sql(feat, table, &extra_sel, is_exact);
        let mut stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
        let layer_idx = stmt.column_count() - 1;
        let rows = stmt
            .query_map(params![q, local_limit, local_offset], |r| {
                let id: i64 = r.get(0)?;
                let layer: String = r.get(layer_idx)?;
                Ok(WordSearchHit {
                    id,
                    source: layer,
                    table: table.to_string(),
                    german_word: r.get(1)?,
                    phonetic: r.get::<_, Option<String>>(2)?.filter(|s| !s.is_empty()),
                    meaning_zh: r.get::<_, Option<String>>(3)?.filter(|s| !s.is_empty()),
                    meaning_en: r.get::<_, Option<String>>(4)?.filter(|s| !s.is_empty()),
                    extra_key: extra_key.map(|k| k.to_string()),
                    extra_value: match extra_key {
                        Some(_) => r.get::<_, Option<String>>(5)?.filter(|s| !s.is_empty()),
                        None => None,
                    },
                    gender_recog: if with_recog {
                        r.get::<_, Option<String>>(6)?.filter(|s| !s.is_empty())
                    } else {
                        None
                    },
                    voice_override: None,
                })
            })
            .map_err(|e| e.to_string())?;
        hits.extend(rows.filter_map(|x| x.ok()));
        take -= local_limit;
    }
    // 纠正发音打标：只扫一次 `voices/override/de`，按 `<前缀>_<id>` 回查（前缀映射与音频落盘同源）
    if let Some(root) = crate::voices::user_voices_dir(&app) {
        let overrides = crate::voices::override_keys_in(&root, "de");
        for h in &mut hits {
            if let Some(prefix) = crate::voices::voice_prefix_for_table(&h.table)
                && let Some(ext) = overrides.get(&format!("{prefix}_{}", h.id))
            {
                h.voice_override = Some(ext.clone());
            }
        }
    }
    let has_more = (offset + hits.len() as i64) < total;
    Ok(SearchResult {
        hits,
        total,
        has_more,
    })
}

/// 取单词全部字段的核心逻辑（供编辑表单）。source 仅作旧客户端兼容，实际层以物理表为准。
fn get_word_fields_core(
    conn: &Connection,
    user_id: i64,
    table: &str,
    _source: &str,
    id: i64,
) -> Result<Vec<(String, Option<String>)>, String> {
    wm_require_admin(conn, user_id)?;
    let schema = wm_schema_of_conn(conn, table, id);
    wm_fetch_row(conn, schema, table, id)
}

/// 取单词全部字段（供编辑表单）。source: base | overlay。
#[tauri::command]
pub fn get_word_fields(
    state: State<DbState>,
    user_id: i64,
    table: String,
    source: String,
    id: i64,
) -> Result<Vec<(String, Option<String>)>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    get_word_fields_core(&conn, user_id, &table, &source, id)
}

/// 编辑单词（仅管理员）。base 行不可变：首次编辑复制全字段到 overlay 新行，
/// word_edits 登记覆盖（tombstone=0）合并视图屏蔽原行；再编辑直接更新副本。
/// overlay 行就地 UPDATE。gender 只接受 DDL 允许的 der/die/das，其余列任意文本（空串存 NULL）。
#[tauri::command]
pub fn update_word(
    state: State<DbState>,
    user_id: i64,
    table: String,
    source: String,
    id: i64,
    fields: std::collections::HashMap<String, String>,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    update_word_core(&conn, user_id, &table, &source, id, &fields)
}

/// 词表 → 该表对应的 feature（words 同时服务 gender/plural/noun，其余一对一）。
/// 四张词表 id 各自递增会撞号，迁移/清理行为表时必须按 feature 收窄，否则会误伤其它词表的同号行。
/// ⚠ 新增 feature 必须同步这张白名单：漏一个（如曾漏 plural）会让该功能的已学/SRS/错题/明细
/// 在 base 行被复制成 overlay 副本后仍指向旧 id，从此对全体的合并视图不可见（进度静默丢失）。
fn wm_features_of(table: &str) -> &'static [&'static str] {
    match table {
        "words" => &["gender", "plural", "noun"],
        "verbs" => &["verb"],
        "adjectives" => &["adjective"],
        _ => &["special"],
    }
}

/// base 行被复制为 overlay 副本后，把用户进度从旧 id 迁到新 id（调用方保证处于事务中）。
/// 不迁移会让该词对全体的已学/SRS/错题/听力进度与历史明细全部失去关联（旧 base id 不再出现在合并视图）。
fn migrate_word_progress(
    conn: &Connection,
    table: &str,
    old_id: i64,
    new_id: i64,
) -> Result<(), String> {
    // feature 取自静态白名单，拼进 IN 列表无注入风险。
    let feats = wm_features_of(table)
        .iter()
        .map(|f| format!("'{f}'"))
        .collect::<Vec<_>>()
        .join(",");
    for tbl in [
        "learned_words",
        "srs_plan",
        "srs_graduated",
        "mistake_book",
        "listen_progress",
        "test_details",
    ] {
        conn.execute(
            &format!(
                "UPDATE main.{tbl} SET word_id = ?1 WHERE word_id = ?2 AND feature IN ({feats})"
            ),
            params![new_id, old_id],
        )
        .map_err(|e| format!("MIGRATE_FAILED({tbl}): {e}"))?;
    }
    Ok(())
}

/// 编辑核心（纯函数，供单测）：校验 → 事务内（必要时复制副本 + 登记覆盖 + 迁移进度）→ UPDATE。
/// 任一步失败整体 ROLLBACK，避免“副本已建而更新失败”导致词 id 已被换掉的半途状态。
fn update_word_core(
    conn: &Connection,
    user_id: i64,
    table: &str,
    source: &str,
    id: i64,
    fields: &std::collections::HashMap<String, String>,
) -> Result<(), String> {
    wm_require_admin(conn, user_id)?;
    if wm_conf(table).is_none() {
        return Err("INVALID_TABLE".into());
    }
    let mut cols = wm_columns(table, fields);
    if cols.is_empty() {
        return Err("NO_FIELDS".into());
    }
    // gender 以 DDL 为唯一真源（base/overlay 都是 CHECK(der,die,das)）：
    // 放行 des/dem/den 会在 UPDATE 阶段撞 CHECK，留下“副本已建但更新失败”的半途状态。
    if table == "words"
        && let Some((_, Some(g))) = cols.iter().find(|(c, _)| c == "gender")
        && !matches!(g.as_str(), "der" | "die" | "das")
    {
        return Err("INVALID_GENDER".into());
    }
    // 德语单词是 NOT NULL：清空提交直接拒绝，避免撞约束后回滚整次编辑。
    if let Some((_, None)) = cols.iter().find(|(c, _)| c == "german_word") {
        return Err("GERMAN_WORD_REQUIRED".into());
    }
    // words/verbs/adjectives 的 word_class 是 NOT NULL DEFAULT（'noun'/'verb'/'adjective'）：
    // 清空时回落到表默认值而非写 NULL（UPDATE SET NULL 会撞 NOT NULL 约束）；special_words.word_class 可空,保持 None。
    if let Some(row) = cols.iter_mut().find(|(c, _)| c == "word_class")
        && row.1.is_none()
    {
        let default = match table {
            "words" => Some("noun"),
            "verbs" => Some("verb"),
            "adjectives" => Some("adjective"),
            _ => None,
        };
        if let Some(d) = default {
            row.1 = Some(d.to_string());
        }
    }
    let _ = source; // 旧客户端可能按 id 猜层传错；实际层以物理表为准
    if !wm_row_in_layer(conn, "main", table, id) && !wm_row_in_layer(conn, "base", table, id) {
        return Err("WORD_NOT_FOUND".into());
    }
    let schema = wm_schema_of_conn(conn, table, id);
    let is_base = schema == "base";
    // 编辑改拼写时与新增/导入同口径查重；未改拼写则放行（自身也在去重集里）。
    let current_word: Option<String> = conn
        .query_row(
            &format!("SELECT german_word FROM {schema}.{table} WHERE id = ?1"),
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let (Some(new), Some(old)) = (
        cols.iter().find(|(c, _)| c == "german_word").and_then(|(_, v)| v.as_deref()),
        current_word.as_deref(),
    ) {
        let new = new.trim();
        if !new.is_empty() && new != old && load_seen(conn, wm_feature(table)?)?.contains(new) {
            return Err("DUPLICATE_WORD".into());
        }
    }

    conn.execute_batch("BEGIN")
        .map_err(|e| format!("BEGIN_FAILED: {e}"))?;
    let out = (|| -> Result<(), String> {
        let target_id: i64 = if is_base {
            // 已被软删除的 base 行不得再编辑：否则会新建副本却撞 UNIQUE(base_rowid)，
            // 或把“已删除”状态改成“已展开”，两种都是脏数据。
            let deleted: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM main.word_edits WHERE table_name = ?1 AND base_rowid = ?2 AND tombstone = 1",
                    params![table, id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if deleted > 0 {
                return Err("WORD_DELETED".into());
            }
            // base 行：找现有覆盖副本；没有则复制原行到 overlay 并登记覆盖
            let existing: Option<i64> = conn
                .query_row(
                    "SELECT overlay_rowid FROM main.word_edits WHERE table_name = ?1 AND base_rowid = ?2 AND tombstone = 0",
                    params![table, id],
                    |r| r.get(0),
                )
                .ok();
            match existing {
                Some(oid) => oid,
                None => {
                    let rows = wm_fetch_row(conn, "base", table, id)?;
                    let names: Vec<&str> = rows.iter().map(|(c, _)| c.as_str()).collect();
                    conn.execute(
                        &format!(
                            "INSERT INTO main.{table}({}) SELECT {} FROM base.{table} WHERE id = ?1",
                            names.join(", "),
                            names.join(", ")
                        ),
                        params![id],
                    )
                    .map_err(|e| format!("COPY_FAILED: {e}"))?;
                    let oid = conn.last_insert_rowid();
                    conn.execute(
                        "INSERT INTO main.word_edits(table_name, base_rowid, overlay_rowid, tombstone) VALUES(?1,?2,?3,0)",
                        params![table, id, oid],
                    )
                    .map_err(|e| format!("EDIT_REGISTER_FAILED: {e}"))?;
                    // 身份连续性：合并视图从此只见新 id，用户进度与场景关系必须随之迁移
                    migrate_word_progress(conn, table, id, oid)?;
                    scene::migrate_scenes(conn, table, id, oid)?;
                    oid
                }
            }
        } else {
            id
        };
        let sets = cols.iter().map(|(c, _)| format!("{c} = ?")).collect::<Vec<_>>().join(", ");
        let sql = format!("UPDATE main.{table} SET {sets} WHERE id = ?");
        let mut stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
        let pv: Vec<&dyn rusqlite::types::ToSql> = cols
            .iter()
            .map(|(_, v)| v as &dyn rusqlite::types::ToSql)
            .chain(std::iter::once(&target_id as &dyn rusqlite::types::ToSql))
            .collect();
        stmt.execute(pv.as_slice()).map_err(|e| format!("UPDATE_FAILED: {e}"))?;
        drop(stmt);
        // 释义/拼写变化后同步场景与对照词关系；手动场景保持不变。
        scene::refresh_after_edit(conn, table, target_id)?;
        Ok(())
    })();
    match out {
        Ok(()) => conn.execute_batch("COMMIT").map_err(|e| format!("COMMIT_FAILED: {e}")),
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

/// 删除单词（仅管理员）。阶段38 起进**回收站**（可还原）：
/// overlay 行先做整行 JSON 快照再物理删除——留着隐藏行会把「去重集/统计」算进去，
/// 且阶段41 前还挤占 `UNIQUE(german_word, gender)`，删掉的词再也录不回来；base 行写墓碑屏蔽原行，已有编辑副本则连副本一起快照删除。
#[tauri::command]
pub fn delete_word(
    state: State<DbState>,
    user_id: i64,
    table: String,
    source: String,
    id: i64,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    delete_word_core(&conn, user_id, &table, &source, id)
}

/// 删除核心（纯函数，供单测）：快照 + 删行 + 登记墓碑，整段在事务内。
/// 四种情况的语义见 db.rs 中 word_edits 的“阶段38 软删除约定”注释。
fn delete_word_core(
    conn: &Connection,
    user_id: i64,
    table: &str,
    source: &str,
    id: i64,
) -> Result<(), String> {
    wm_require_admin(conn, user_id)?;
    if wm_conf(table).is_none() {
        return Err("INVALID_TABLE".into());
    }
    let _ = source; // 旧客户端可能按 id 猜层传错；实际层以物理表为准
    conn.execute_batch("BEGIN")
        .map_err(|e| format!("BEGIN_FAILED: {e}"))?;
    // 与 batch_delete_words_core 同口径：单条删除也清理该用户对本词的进度/错题，避免悬空引用；
    // words 表需清 gender/plural/noun 三 feature 台账（审计修复·中危3）。
    let out = delete_word_tx(conn, table, id).and_then(|()| {
        for fk in feature_keys_of_table(table) {
            clear_word_progress(conn, fk, user_id, &[id])?;
        }
        Ok(())
    });
    match out {
        Ok(()) => conn.execute_batch("COMMIT").map_err(|e| format!("COMMIT_FAILED: {e}")),
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

/// 不带事务的单条删除主体；供单条命令与批量命令共用（批量在外层只开一个事务）。
fn delete_word_tx(conn: &Connection, table: &str, id: i64) -> Result<(), String> {
    let in_overlay = wm_row_in_layer(conn, "main", table, id);
    let in_base = wm_row_in_layer(conn, "base", table, id);
    if !in_overlay && !in_base {
        return Ok(()); // 已删除/不存在的行：保持旧的幂等行为
    }
    let is_base = !in_overlay; // main 有行就是 overlay 副本，否则是 base（含高 id 烘焙词）
    {
        if is_base {
            let copy: Option<i64> = conn
                .query_row(
                    "SELECT overlay_rowid FROM main.word_edits WHERE table_name = ?1 AND base_rowid = ?2 AND tombstone = 0",
                    params![table, id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            match copy {
                Some(oid) if oid > 0 => {
                    // 先把副本整行存成快照，再删行；还原时按原 id 回插，进度不丢
                    let snap = snapshot_overlay_row(conn, table, oid)?;
                    conn.execute(
                        &format!("DELETE FROM main.{table} WHERE id = ?1"),
                        params![oid],
                    )
                    .map_err(|e| e.to_string())?;
                    scene::delete_scenes(conn, table, oid)?;
                    conn.execute(
                        "UPDATE main.word_edits SET tombstone = 1, overlay_rowid = 0,
                             deleted_at = datetime('now'), row_snapshot = ?3
                         WHERE table_name = ?1 AND base_rowid = ?2",
                        params![table, id, snap],
                    )
                    .map_err(|e| e.to_string())?;
                }
                _ => {
                    // 无副本：墓碑本身就是屏蔽手段，快照为空（还原 = 删墓碑）
                    // ON CONFLICT：重复删除幂等（不报错、只刷新删除时间）
                    conn.execute(
                        "INSERT INTO main.word_edits(table_name, base_rowid, overlay_rowid, tombstone, deleted_at, row_snapshot)
                         VALUES(?1,?2,0,1,datetime('now'),NULL)
                         ON CONFLICT(table_name, base_rowid) DO UPDATE SET tombstone = 1, overlay_rowid = 0,
                             deleted_at = datetime('now'), row_snapshot = NULL",
                        params![table, id],
                    )
                    .map_err(|e| e.to_string())?;
                    scene::delete_scenes(conn, table, id)?;
                }
            }
        } else {
            // 已是删除状态（重复操作）→ 幂等返回，不再尝试快照不存在的行
            let exists: i64 = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM main.{table} WHERE id = ?1 AND id >= 1000000"),
                    params![id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if exists == 0 {
                return Ok(());
            }
            let snap = snapshot_overlay_row(conn, table, id)?;
            conn.execute(
                &format!("DELETE FROM main.{table} WHERE id = ?1 AND id >= 1000000"),
                params![id],
            )
            .map_err(|e| e.to_string())?;
            scene::delete_scenes(conn, table, id)?;
            // 是 base 的编辑副本：保留 base_rowid 关联；纯增量词：base_rowid = -id 表示无底库来源
            let n = conn
                .execute(
                    "UPDATE main.word_edits SET tombstone = 1, overlay_rowid = 0,
                         deleted_at = datetime('now'), row_snapshot = ?3
                     WHERE table_name = ?1 AND overlay_rowid = ?2",
                    params![table, id, snap],
                )
                .map_err(|e| e.to_string())?;
            if n == 0 {
                conn.execute(
                    "INSERT INTO main.word_edits(table_name, base_rowid, overlay_rowid, tombstone, deleted_at, row_snapshot)
                     VALUES(?1,?2,0,1,datetime('now'),?3)
                     ON CONFLICT(table_name, base_rowid) DO UPDATE SET tombstone = 1, overlay_rowid = 0,
                         deleted_at = datetime('now'), row_snapshot = ?3",
                    params![table, -id, snap],
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

/// 批量删除结果：deleted/missing 均按用户输入的拼写去重保序；后两项为清理计数。
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct BatchDeleteResult {
    pub deleted: Vec<String>,
    pub missing: Vec<String>,
    pub progress_cleared: i64,
    pub audio_cleared: i64,
}

/// 四类词义功能各自只许操作自己的单张词表：gender/plural 与 noun 同源，明确排除。
fn batch_delete_table(f: Feature) -> Option<(&'static str, &'static str)> {
    match f {
        Feature::Noun => Some(("words", "noun")),
        Feature::Verb => Some(("verbs", "verb")),
        Feature::Adjective => Some(("adjectives", "adjective")),
        Feature::Special => Some(("special_words", "special")),
        _ => None,
    }
}

/// 按 feature + 当前用户清掉这些词的全部行为记录；test_details 经 test_records 归属用户。
fn clear_word_progress(
    conn: &Connection,
    feature: &str,
    user_id: i64,
    ids: &[i64],
) -> Result<i64, String> {
    if ids.is_empty() {
        return Ok(0);
    }
    // id 全部来自库内整数，拼进 IN 列表无注入风险，也避免动态绑定参数个数。
    let in_ids = ids
        .iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let mut removed = 0usize;
    for tbl in [
        "learned_words",
        "srs_plan",
        "srs_graduated",
        "mistake_book",
        "listen_progress",
    ] {
        removed += conn
            .execute(
                &format!("DELETE FROM main.{tbl} WHERE user_id = ?1 AND feature = ?2 AND word_id IN ({in_ids})"),
                params![user_id, feature],
            )
            .map_err(|e| format!("PROGRESS_CLEAR_FAILED({tbl}): {e}"))?;
    }
    removed += conn
        .execute(
            &format!(
                "DELETE FROM main.test_details WHERE feature = ?1 AND word_id IN ({in_ids})
                 AND record_id IN (SELECT id FROM main.test_records WHERE user_id = ?2)"
            ),
            params![feature, user_id],
        )
        .map_err(|e| format!("PROGRESS_CLEAR_FAILED(test_details): {e}"))?;
    Ok(removed as i64)
}

/// 批量删除核心（纯函数，供单测）：一次事务内复用单条回收站删除，清进度后整体提交。
fn batch_delete_words_core(
    conn: &Connection,
    user_id: i64,
    feature: Feature,
    words: Vec<String>,
) -> Result<(BatchDeleteResult, Vec<String>), String> {
    wm_require_admin(conn, user_id)?;
    let Some((table, prefix)) = batch_delete_table(feature) else {
        return Err("INVALID_TABLE".into());
    };

    let mut wanted: Vec<String> = Vec::new();
    for word in words {
        let w = word.trim().to_string();
        if w.is_empty() || wanted.contains(&w) {
            continue;
        }
        wanted.push(w);
    }

    // 单次 CTE 扫描取全部命中词，避免逐词一次合并视图查询（N+1）。
    let placeholders = vec!["?"; wanted.len()].join(",");
    let sql = format!(
        "{} SELECT w.id, w.german_word FROM {} w WHERE w.german_word IN ({placeholders}) ORDER BY w.id",
        cte(feature),
        view(feature)
    );
    let params: Vec<&dyn rusqlite::types::ToSql> =
        wanted.iter().map(|s| s as &dyn rusqlite::types::ToSql).collect();
    let mut stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
    let mut targets: Vec<(i64, String)> = stmt
        .query_map(params.as_slice(), |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    drop(stmt);
    // 保留用户给定词序（同拼字多条按 id 升序），与旧实现逐词查询输出一致
    let wanted_pos: HashMap<&str, usize> = wanted
        .iter()
        .enumerate()
        .map(|(i, w)| (w.as_str(), i))
        .collect();
    targets.sort_by_key(|(_, w)| wanted_pos.get(w.as_str()).copied().unwrap_or(usize::MAX));
    let found: HashSet<&str> = targets.iter().map(|(_, w)| w.as_str()).collect();
    let missing: Vec<String> = wanted.iter().filter(|w| !found.contains(w.as_str())).cloned().collect();

    if targets.is_empty() {
        let result = BatchDeleteResult {
            deleted: vec![],
            missing,
            progress_cleared: 0,
            audio_cleared: 0,
        };
        return Ok((result, vec![]));
    }

    conn.execute_batch("BEGIN")
        .map_err(|e| format!("BEGIN_FAILED: {e}"))?;
    let out = (|| -> Result<(BatchDeleteResult, Vec<String>), String> {
        let mut deleted = Vec::new();
        let mut seen_spelling: HashSet<&str> = HashSet::new();
        let mut ids = Vec::new();
        let mut keys = Vec::new();
        for (id, spelling) in &targets {
            delete_word_tx(conn, table, *id)?;
            if seen_spelling.insert(spelling.as_str()) {
                deleted.push(spelling.clone());
            }
            ids.push(*id);
            keys.push(format!("{prefix}_{id}"));
        }
        let mut progress_cleared = 0;
        for fk in feature_keys_of_table(table) {
            progress_cleared += clear_word_progress(conn, fk, user_id, &ids)?;
        }
        Ok((
            BatchDeleteResult {
                deleted,
                missing,
                progress_cleared,
                audio_cleared: 0,
            },
            keys,
        ))
    })();
    match out {
        Ok(v) => {
            conn.execute_batch("COMMIT")
                .map_err(|e| format!("COMMIT_FAILED: {e}"))?;
            Ok(v)
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

/// 批量删除单词（仅管理员，四类词义功能各限单表）：删已找到、报缺失，并清当前用户进度/音频。
#[tauri::command]
pub fn batch_delete_words(
    app: AppHandle,
    state: State<DbState>,
    user_id: i64,
    feature: Feature,
    words: Vec<String>,
) -> Result<BatchDeleteResult, String> {
    let (mut result, keys) = {
        let conn = state.conn.lock().map_err(|e| e.to_string())?;
        batch_delete_words_core(&conn, user_id, feature, words)?
    };
    if let Some(root) = crate::voices::user_voices_dir(&app) {
        for key in &keys {
            result.audio_cleared += crate::voices::clear_word_audio_all(&root, key);
        }
    }
    Ok(result)
}

/// 把 overlay 某行整行导成 JSON（列名→值），供回收站还原。
/// 词表无 BLOB 列；出现 BLOB 直接报错，不静默丢列。
fn snapshot_overlay_row(conn: &Connection, table: &str, id: i64) -> Result<String, String> {
    let mut stmt = conn
        .prepare(&format!("SELECT * FROM main.{table} WHERE id = ?1"))
        .map_err(|e| e.to_string())?;
    let cols: Vec<String> = stmt.column_names().iter().map(|c| c.to_string()).collect();
    let mut rows = stmt.query(params![id]).map_err(|e| e.to_string())?;
    let Some(row) = rows.next().map_err(|e| e.to_string())? else {
        return Err("WORD_NOT_FOUND".into());
    };
    let mut map = serde_json::Map::new();
    for (i, name) in cols.iter().enumerate() {
        let v: rusqlite::types::Value = row.get(i).map_err(|e| e.to_string())?;
        let json = match v {
            rusqlite::types::Value::Null => serde_json::Value::Null,
            rusqlite::types::Value::Integer(n) => serde_json::Value::from(n),
            rusqlite::types::Value::Real(f) => serde_json::Value::from(f),
            rusqlite::types::Value::Text(s) => serde_json::Value::from(s),
            rusqlite::types::Value::Blob(_) => return Err("SNAPSHOT_UNSUPPORTED".into()),
        };
        map.insert(name.clone(), json);
    }
    serde_json::to_string(&serde_json::Value::Object(map)).map_err(|e| e.to_string())
}

/// 按 JSON 快照把行插回 main（含原 id）：显式 id 让用户进度（已学/SRS/错题）继续挂在同一 word_id 上。
/// 返回回插后的行 id。
fn restore_overlay_row(conn: &Connection, table: &str, snapshot: &str) -> Result<i64, String> {
    let obj: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(snapshot).map_err(|e| format!("SNAPSHOT_INVALID: {e}"))?;
    let row_id = obj
        .get("id")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| "SNAPSHOT_INVALID".to_string())?;
    if obj.is_empty() {
        return Err("SNAPSHOT_INVALID".into());
    }
    let mut names: Vec<String> = Vec::with_capacity(obj.len());
    let mut vals: Vec<rusqlite::types::Value> = Vec::with_capacity(obj.len());
    for (k, v) in &obj {
        let val = match v {
            serde_json::Value::Null => rusqlite::types::Value::Null,
            serde_json::Value::Bool(b) => rusqlite::types::Value::Integer(i64::from(*b)),
            serde_json::Value::Number(n) => match n.as_i64() {
                Some(i) => rusqlite::types::Value::Integer(i),
                None => rusqlite::types::Value::Real(n.as_f64().unwrap_or(0.0)),
            },
            serde_json::Value::String(s) => rusqlite::types::Value::Text(s.clone()),
            _ => return Err("SNAPSHOT_UNSUPPORTED".into()),
        };
        names.push(k.clone());
        vals.push(val);
    }
    let holes: Vec<String> = (1..=names.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "INSERT INTO main.{table}({}) VALUES({})",
        names.join(", "),
        holes.join(", ")
    );
    let refs: Vec<&dyn rusqlite::types::ToSql> =
        vals.iter().map(|v| v as &dyn rusqlite::types::ToSql).collect();
    conn.execute(&sql, refs.as_slice())
        .map_err(|e| format!("RESTORE_FAILED: {e}"))?;
    Ok(row_id)
}

/// 词表 → 合并视图对应的 Feature（words 服务 gender/noun 两功能，共用同一张表与视图）。
fn wm_feature(table: &str) -> Result<Feature, String> {
    match table {
        "words" => Ok(Feature::Noun),
        "verbs" => Ok(Feature::Verb),
        "adjectives" => Ok(Feature::Adjective),
        "special_words" => Ok(Feature::Special),
        _ => Err("INVALID_TABLE".into()),
    }
}

/// 回收站条目：只带展示与操作所需字段。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletedWordDto {
    /// word_edits.id：还原/彻底删除都用它定位（唯一且不受双库 id 段影响）
    pub record_id: i64,
    pub table: String,
    /// 原行 id（仅展示/调试用）
    pub id: i64,
    pub german_word: String,
    pub deleted_at: String,
    /// "base" | "overlay"
    pub source: String,
    /// 仅纯 overlay 增量词可彻底删除（base 行的墓碑还承担屏蔽职责）
    pub purgeable: bool,
}

/// 回收站列表（仅管理员，最新删除在前，最多 1000 条）。
#[tauri::command]
pub fn list_deleted_words(
    state: State<DbState>,
    user_id: i64,
) -> Result<Vec<DeletedWordDto>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    list_deleted_words_core(&conn, user_id)
}

fn list_deleted_words_core(conn: &Connection, user_id: i64) -> Result<Vec<DeletedWordDto>, String> {
    wm_require_admin(conn, user_id)?;
    // table_name 受 DDL CHECK 约束，只可能是四张白名单表，拼进 SQL 无注入风险。
    let mut stmt = conn
        .prepare(
            "SELECT id, table_name, base_rowid, COALESCE(deleted_at, updated_at, ''), row_snapshot
             FROM main.word_edits WHERE tombstone = 1 ORDER BY id DESC LIMIT 1000",
        )
        .map_err(|e| e.to_string())?;
    type TrashRow = (i64, String, i64, String, Option<String>);
    let rows: Vec<TrashRow> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();
    // 批量预取 base 词形与 base id 集合，避免每条墓碑一次 SQL（最多 1000 行 N+1）。
    let mut base_words: HashMap<String, HashMap<i64, String>> = HashMap::new();
    let mut base_ids: HashMap<String, HashSet<i64>> = HashMap::new();
    let need_words: HashSet<(String, i64)> = rows
        .iter()
        .filter(|(_, _, base_id, _, snap)| snap.is_none() && *base_id > 0)
        .map(|(_, table, base_id, _, _)| (table.clone(), *base_id))
        .collect();
    let need_baked: HashSet<String> = rows
        .iter()
        .filter(|(_, _, base_id, _, _)| *base_id < 0)
        .map(|(_, table, _, _, _)| table.clone())
        .collect();
    for table in ["words", "verbs", "adjectives", "special_words"] {
        let words_for_table: Vec<i64> = need_words
            .iter()
            .filter(|(t, _)| t == table)
            .map(|(_, id)| *id)
            .collect();
        if !words_for_table.is_empty() {
            let placeholders = vec!["?"; words_for_table.len()].join(",");
            let sql = format!("SELECT id, german_word FROM base.{table} WHERE id IN ({placeholders})");
            let params: Vec<&dyn rusqlite::types::ToSql> = words_for_table
                .iter()
                .map(|x| x as &dyn rusqlite::types::ToSql)
                .collect();
            let mut s = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let mut map = HashMap::new();
            for r in s.query_map(params.as_slice(), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                .map_err(|e| e.to_string())?
            {
                let (id, w) = r.map_err(|e| e.to_string())?;
                map.insert(id, w);
            }
            base_words.insert(table.to_string(), map);
        }
        if need_baked.contains(table) {
            let mut s = conn
                .prepare(&format!("SELECT id FROM base.{table}"))
                .map_err(|e| e.to_string())?;
            let ids: HashSet<i64> = s
                .query_map([], |r| r.get::<_, i64>(0))
                .map_err(|e| e.to_string())?
                .filter_map(|x| x.ok())
                .collect();
            base_ids.insert(table.to_string(), ids);
        }
    }

    let mut out = Vec::new();
    for (record_id, table, base_id, deleted_at, snap) in rows {
        // 有快照 = 删的是 overlay 行（词形与原 id 都在快照里）；无快照 = base 行未编辑就删
        let (row_id, german_word) = match snap
            .as_deref()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
        {
            Some(v) => (
                v.get("id").and_then(|x| x.as_i64()).unwrap_or(0),
                v.get("german_word")
                    .and_then(|x| x.as_str())
                    .unwrap_or_default()
                    .to_string(),
            ),
            None => (
                base_id,
                base_words.get(&table).and_then(|m| m.get(&base_id)).cloned().unwrap_or_default(),
            ),
        };
        // 孤立墓碑（行与快照都没了）不再展示
        if german_word.is_empty() {
            continue;
        }
        // 阶段47：发布底包把 overlay 行按原 id 烘进 base。这类墓碑（base_rowid<0）虽然
        // 标的是 overlay 行，但 base 里仍有一份同 id 的副本；彻底删除墓碑会让副本复活。
        // 因此只有「base 里确实没有同 id 行」时才允许 purge。
        let purgeable = if base_id < 0 {
            !base_ids.get(&table).is_some_and(|ids| ids.contains(&(-base_id)))
        } else {
            false
        };
        out.push(DeletedWordDto {
            record_id,
            table,
            id: row_id,
            german_word,
            deleted_at,
            source: if base_id > 0 { "base" } else { "overlay" }.to_string(),
            purgeable,
        });
    }
    Ok(out)
}

/// 从回收站还原（仅管理员）。入参为回收站条目 id（`DeletedWordDto.recordId`）。
#[tauri::command]
pub fn restore_word(
    state: State<DbState>,
    user_id: i64,
    record_id: i64,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    restore_word_core(&conn, user_id, record_id)
}

/// 还原核心：有快照 → 按原 id 回插 overlay 行（保留编辑内容与原进度，base 仍被墓碑遮挡）；
/// 无快照 → base 行本就未编辑，删掉墓碑记录让原行重新可见。还原前查重，避免同拼字出现两行。
fn restore_word_core(conn: &Connection, user_id: i64, record_id: i64) -> Result<(), String> {
    wm_require_admin(conn, user_id)?;
    let rec: Option<(String, i64, Option<String>)> = conn
        .query_row(
            "SELECT table_name, base_rowid, row_snapshot FROM main.word_edits
             WHERE id = ?1 AND tombstone = 1",
            params![record_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((table, base_id, snap)) = rec else {
        return Err("WORD_NOT_DELETED".into());
    };
    if wm_conf(&table).is_none() {
        return Err("INVALID_TABLE".into());
    }

    // 词形：有快照取快照（编辑后的名字），否则回 base 原行
    let german: String = match snap
        .as_deref()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
    {
        Some(v) => v
            .get("german_word")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        None => conn
            .query_row(
                &format!("SELECT german_word FROM base.{table} WHERE id = ?1"),
                params![base_id],
                |r| r.get(0),
            )
            .map_err(|_| "RESTORE_COPY_MISSING".to_string())?,
    };
    if german.is_empty() {
        return Err("SNAPSHOT_INVALID".into());
    }
    // 去重：合并视图里已有同拼字（删除后重新录入过）则拒绝还原，否则同词会显示两行
    let feat = wm_feature(&table)?;
    let dup: i64 = conn
        .query_row(
            &format!(
                "{} SELECT COUNT(*) FROM {} WHERE german_word = ?1",
                cte(feat),
                view(feat)
            ),
            params![german],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if dup > 0 {
        return Err("DUPLICATE_WORD".into());
    }

    conn.execute_batch("BEGIN")
        .map_err(|e| format!("BEGIN_FAILED: {e}"))?;
    let out = (|| -> Result<(), String> {
        let restored_id: i64;
        match snap.as_deref() {
            Some(s) => {
                let row_id = restore_overlay_row(conn, &table, s)?;
                restored_id = row_id;
                if base_id > 0 {
                    // 编辑副本回来了：墓碑改回 0，让副本重新可见（base 分支继续被 NOT EXISTS(tombstone=0) 遮挡）
                    conn.execute(
                        "UPDATE main.word_edits SET tombstone = 0, overlay_rowid = ?2,
                             deleted_at = NULL, row_snapshot = NULL WHERE id = ?1",
                        params![record_id, row_id],
                    )
                    .map_err(|e| e.to_string())?;
                } else {
                    // 纯增量词：记录本身只为屏蔽而存在，行回来了直接丢掉
                    conn.execute(
                        "DELETE FROM main.word_edits WHERE id = ?1",
                        params![record_id],
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
            None => {
                conn.execute(
                    "DELETE FROM main.word_edits WHERE id = ?1",
                    params![record_id],
                )
                .map_err(|e| e.to_string())?;
                restored_id = base_id;
            }
        }
        scene::refresh_after_edit(conn, &table, restored_id)?;
        Ok(())
    })();
    match out {
        Ok(()) => conn.execute_batch("COMMIT").map_err(|e| format!("COMMIT_FAILED: {e}")),
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

/// 从回收站彻底删除（仅管理员）。入参为回收站条目 id。
/// 只对纯 overlay 增量词开放：base 行的墓碑还承担“屏蔽只读底库原行”的职责，
/// 删掉墓碑会让被删的 base 词复活。
#[tauri::command]
pub fn purge_deleted_word(
    state: State<DbState>,
    user_id: i64,
    record_id: i64,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    purge_deleted_word_core(&conn, user_id, record_id)
}

fn purge_deleted_word_core(conn: &Connection, user_id: i64, record_id: i64) -> Result<(), String> {
    wm_require_admin(conn, user_id)?;
    let base_id: Option<i64> = conn
        .query_row(
            "SELECT base_rowid FROM main.word_edits WHERE id = ?1 AND tombstone = 1",
            params![record_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(base_id) = base_id else {
        return Err("WORD_NOT_DELETED".into());
    };
    if base_id >= 0 {
        return Err("PURGE_NOT_ALLOWED".into());
    }
    // 阶段47：烘焙底包里的同 id 副本靠墓碑遮挡；有副本时彻底删除 = 放回已删词。
    let table: String = conn
        .query_row(
            "SELECT table_name FROM main.word_edits WHERE id = ?1 AND tombstone = 1",
            params![record_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let baked: i64 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM base.{table} WHERE id = ?1"),
            params![-base_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if baked > 0 {
        return Err("PURGE_NOT_ALLOWED".into());
    }
    // 物理行在删除时已移除，彻底删除只需丢掉快照/墓碑
    conn.execute(
        "DELETE FROM main.word_edits WHERE id = ?1 AND base_rowid < 0",
        params![record_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// 备份文件条目（设置页“数据备份”区块展示）。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFileDto {
    pub path: String,
    pub name: String,
    pub bytes: i64,
    /// 修改时间（epoch 秒，前端本地化展示）
    pub created_at: u64,
    /// "auto"（启动滚动备份） | "manual"（手动导出） | "pre_restore"（还原前自动留存）
    pub kind: String,
}

/// 列出用户导出备份目录 + 旧自动备份目录中的备份文件（最新在前）。
/// 手动导出改到 `exports/backups` 后，仍要能看到 `%APPDATA%/backups` 里的历史/自动备份。
#[tauri::command]
pub fn list_backups(app: tauri::AppHandle) -> Result<Vec<BackupFileDto>, String> {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(d) = export_sub_dir(&app, "backups") {
        dirs.push(d);
    }
    if let Ok(d) = app.path().app_data_dir() {
        let legacy = d.join("backups");
        if !dirs.contains(&legacy) {
            dirs.push(legacy);
        }
    }

    let mut out: Vec<BackupFileDto> = Vec::new();
    let mut seen = HashSet::new();
    for dir in dirs {
        if !dir.exists() {
            continue;
        }
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("db") {
                continue;
            }
            let path_str = path.to_string_lossy().to_string();
            if !seen.insert(path_str.clone()) {
                continue;
            }
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let created_at = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let name = entry.file_name().to_string_lossy().to_string();
            let kind = if name.starts_with("overlay_backup_") {
                "auto"
            } else if name.starts_with("overlay_pre_restore_") {
                "pre_restore"
            } else {
                "manual"
            };
            out.push(BackupFileDto {
                path: path_str,
                name,
                bytes: meta.len() as i64,
                created_at,
                kind: kind.to_string(),
            });
        }
    }
    out.sort_by_key(|b| std::cmp::Reverse(b.created_at));
    Ok(out)
}

/// 导出 overlay 快照。`dest` 为空时写到导出目录下的 `backups/overlay_export_<epoch>.db`
/// （dev 为 `<repo>/app/exports/backups`，绿色版为 `<Portable>/exports/backups`）。
/// 返回最终文件路径。`VACUUM INTO` 在 WAL 下也能得到一致快照，无需停服。
#[tauri::command]
pub async fn export_overlay_backup(
    app: tauri::AppHandle,
    state: State<'_, DbState>,
    dest: Option<String>,
) -> Result<String, String> {
    let path = match dest.map(|d| d.trim().to_string()).filter(|d| !d.is_empty()) {
        Some(d) => std::path::PathBuf::from(d),
        None => {
            let dir = export_sub_dir(&app, "backups")?;
            std::fs::create_dir_all(&dir).map_err(|e| format!("创建备份目录失败: {e}"))?;
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            dir.join(format!("overlay_export_{secs}.db"))
        }
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建目录失败: {e}"))?;
    }
    // VACUUM INTO 要求目标文件不存在，先删旧文件
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("覆盖已有文件失败: {e}"))?;
    }
    let out = path.to_string_lossy().to_string();
    let conn = state.conn.clone();
    let target = path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let conn = conn.lock().map_err(|e| e.to_string())?;
        let lit = target.to_string_lossy().replace('\'', "''");
        conn.execute_batch(&format!("VACUUM INTO '{lit}'"))
            .map_err(|e| format!("EXPORT_FAILED: {e}"))
    })
    .await
    .map_err(|e| format!("EXPORT_JOIN: {e}"))??;
    Ok(out)
}

/// 校验并暂存“待还原备份”（阶段38）：真正替换发生在下次启动（init_db 先备份再覆盖），
/// 避免热替换正在被连接持有（WAL 未落盘）的库。
#[tauri::command]
pub fn stage_restore(app: tauri::AppHandle, dest: String) -> Result<(), String> {
    let src = std::path::PathBuf::from(dest);
    if !src.exists() {
        return Err("BACKUP_NOT_FOUND".into());
    }
    // 结构校验：必须是一个含 users 表的 SQLite 库，避免把别的文件写进去
    let probe = Connection::open(&src).map_err(|_| "BACKUP_INVALID".to_string())?;
    let has_users: i64 = probe
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='users'",
            [],
            |r| r.get(0),
        )
        .map_err(|_| "BACKUP_INVALID".to_string())?;
    drop(probe);
    if has_users == 0 {
        return Err("BACKUP_INVALID".into());
    }
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("app_data_dir 获取失败: {e}"))?;
    let pending = app_data.join("restore_pending.db");
    if pending.exists() {
        let _ = std::fs::remove_file(&pending);
    }
    std::fs::copy(&src, &pending).map_err(|e| format!("STAGE_RESTORE_FAILED: {e}"))?;
    Ok(())
}

/// 立即重启应用：还原备份 / 切换主题后让 init_db 重新接管
#[tauri::command]
pub fn restart_app(app: tauri::AppHandle) {
    app.restart();
}

/// 新增单词结果：overlay 新行 id + 该词音频 key（`<表前缀>_<id>`）。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddWordResult {
    pub id: i64,
    pub key: String,
}

/// 新增单个单词核心（仅管理员）：先选 4 类词性 → words/verbs/adjectives/special_words，再按白名单列写入 overlay。
/// 去重与批量导入同口径：按 german_word 拼字（区分大小写）跨 base∪overlay 比对。
/// words 额外要求 gender ∈ der/die/das；word_class 留空交表默认值（special 可空）。
/// 抽成纯函数（不依赖 Tauri State），便于 `setup_layered_db` 直接单测。
fn add_word_core(
    conn: &Connection,
    user_id: i64,
    table: &str,
    fields: &std::collections::HashMap<String, String>,
) -> Result<AddWordResult, String> {
    wm_require_admin(conn, user_id)?;
    let feat = match table {
        "words" => Feature::Noun,
        "verbs" => Feature::Verb,
        "adjectives" => Feature::Adjective,
        "special_words" => Feature::Special,
        _ => return Err("INVALID_TABLE".into()),
    };
    let mut cols = wm_columns(table, fields);
    // 必填：德语单词（wm_columns 已 trim，空串→None）
    let german = cols
        .iter()
        .find(|(c, _)| c == "german_word")
        .and_then(|(_, v)| v.clone())
        .ok_or_else(|| "GERMAN_WORD_REQUIRED".to_string())?;
    // 名词表 gender NOT NULL + CHECK(der/die/das)
    if table == "words" {
        let g = cols
            .iter()
            .find(|(c, _)| c == "gender")
            .and_then(|(_, v)| v.clone())
            .unwrap_or_default();
        if !matches!(g.as_str(), "der" | "die" | "das") {
            return Err("GENDER_REQUIRED".into());
        }
    }
    // word_class 是 NOT NULL DEFAULT：留空时剔除该列，让表默认值生效；special_words 可空则保留。
    if table != "special_words" {
        cols.retain(|(c, v)| !(c == "word_class" && v.is_none()));
    }
    // 去重（与导入同口径：只看拼字、区分大小写，跨 base∪overlay）
    let seen = load_seen(conn, feat)?;
    if seen.contains(&german) {
        return Err("DUPLICATE_WORD".into());
    }
    let names: Vec<&str> = cols.iter().map(|(c, _)| c.as_str()).collect();
    let holes: Vec<String> = (1..=names.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "INSERT INTO main.{table}({}) VALUES({})",
        names.join(", "),
        holes.join(", ")
    );
    let vals: Vec<&dyn rusqlite::types::ToSql> = cols
        .iter()
        .map(|(_, v)| v as &dyn rusqlite::types::ToSql)
        .collect();
    // 同一事务内写入新词 + 自动场景归类：场景匹配失败（如 NO_SCENE_MATCH）时回滚新词，
    // 避免留下没有场景关联的孤儿词。
    let id = {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute(&sql, vals.as_slice())
            .map_err(|e| format!("INSERT_FAILED: {e}"))?;
        let new_id = tx.last_insert_rowid();
        scene::auto_match(&tx, table, new_id)
            .map_err(|e| format!("AUTO_SCENE_FAILED: {e}"))?;
        tx.commit().map_err(|e| e.to_string())?;
        new_id
    };
    let prefix = match table {
        "words" => "noun",
        "verbs" => "verb",
        "adjectives" => "adjective",
        _ => "special",
    };
    Ok(AddWordResult { id, key: format!("{prefix}_{id}") })
}

/// 新增单个单词（仅管理员）：前端先选 4 类词性（决定落哪张表），再填写对应字段提交。
/// 写 overlay（id ≥ 1,000,000）；重复/缺必填/非管理员分别返回固定错误码供前端本地化。
#[tauri::command]
pub fn add_word(
    state: State<DbState>,
    user_id: i64,
    table: String,
    fields: std::collections::HashMap<String, String>,
) -> Result<AddWordResult, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    add_word_core(&conn, user_id, &table, &fields)
}

/// 返回某词表的可编辑列白名单（前端据此动态渲染新增表单，避免前后端列清单漂移）。
#[tauri::command]
pub fn word_columns(table: String) -> Result<Vec<String>, String> {
    wm_columns_all(&table).map(|cols| cols.iter().map(|c| (*c).to_string()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static DISTRACTOR_POOL_SQL_CALLS: AtomicUsize = AtomicUsize::new(0);

    /// 只统计实际执行的干扰项池 SQL；旧实现每题执行一次，新实现每次组卷执行一次。
    unsafe extern "C" fn count_distractor_pool_sql(
        typ: std::os::raw::c_uint,
        _ctx: *mut std::os::raw::c_void,
        stmt: *mut std::os::raw::c_void,
        _x: *mut std::os::raw::c_void,
    ) -> std::os::raw::c_int {
        use rusqlite::ffi;
        if typ == ffi::SQLITE_TRACE_STMT as std::os::raw::c_uint {
            let sql_ptr = unsafe { ffi::sqlite3_sql(stmt.cast::<ffi::sqlite3_stmt>()) };
            if !sql_ptr.is_null() {
                let sql = unsafe { std::ffi::CStr::from_ptr(sql_ptr) }.to_string_lossy();
                if sql.contains("SELECT id, meaning_zh, meaning_en FROM v_all_words")
                    && sql.contains("meaning_zh IS NOT NULL")
                {
                    DISTRACTOR_POOL_SQL_CALLS.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        0
    }

    // ---- 阶段42 · 复数识别 ----

    /// 词形解析：去冠词、去音标；无复数占位符返回 None。
    #[test]
    fn parse_plural_word_strips_article_and_ipa() {
        assert_eq!(parse_plural_word("die Kontakte [kɔnˈtaktə]").as_deref(), Some("Kontakte"));
        assert_eq!(parse_plural_word("den Leuten [ˈlɔʏtn̩]").as_deref(), Some("Leuten"));
        assert_eq!(parse_plural_word("der/die Bekannten [bəˈkantn̩]").as_deref(), Some("Bekannten"));
        assert_eq!(parse_plural_word("Bahamas [baˈhaːmas]").as_deref(), Some("Bahamas"));
        assert_eq!(parse_plural_word("-"), None);
        assert_eq!(parse_plural_word("  "), None);
    }

    /// 复数题：3 选 1，正确项=词条复数词形；干扰不重复、不等于题干。
    #[test]
    fn plural_quiz_builds_three_distinct_plural_options() {
        let conn = crate::db::tests::setup_layered_db();
        let item = plural_test_item(7, "Kontakt", "der Kontakt [kɔnˈtakt]", "die Kontakte [kɔnˈtaktə]");
        let qs = assemble(Feature::Plural, &conn, vec![item]).unwrap();
        assert_eq!(qs.len(), 1);
        let opts = &qs[0].options;
        assert_eq!(opts.len(), 3, "应有 3 个选项（正确项 + 2 个同词干干扰）");
        let correct: Vec<_> = opts.iter().filter(|o| o.correct).collect();
        assert_eq!(correct.len(), 1);
        assert_eq!(correct[0].text_zh, "Kontakte");
        let texts: std::collections::HashSet<&str> = opts.iter().map(|o| o.text_zh.as_str()).collect();
        assert_eq!(texts.len(), 3, "选项词形不得重复");
        assert!(!texts.contains("Kontakt"), "题干（单数）不得作为选项");
    }

    /// 干扰项必须是目标词自己的变形，不能拿库里其它词的复数（否则用户一眼排除）。
    #[test]
    fn plural_quiz_distractors_are_variants_of_the_target_word() {
        let conn = crate::db::tests::setup_layered_db();
        let item = plural_test_item(9, "Kontakt", "der Kontakt [kɔnˈtakt]", "die Kontakte [kɔnˈtaktə]");
        let qs = assemble(Feature::Plural, &conn, vec![item]).unwrap();
        let wrong: Vec<&str> = qs[0]
            .options
            .iter()
            .filter(|o| !o.correct)
            .map(|o| o.text_zh.as_str())
            .collect();
        assert_eq!(wrong.len(), 2);
        for w in wrong {
            assert!(w.starts_with("Kontakt"), "干扰项必须共享目标词干：{w}");
            assert!(
                matches!(w, "Kontakten" | "Kontakter" | "Kontakts"),
                "干扰项应是把正确复数的词尾换错：{w}"
            );
        }
    }

    /// 变体池要相得住：去变音、不双写、不造「Kontaktn」这类奇怪的形态。
    #[test]
    fn plural_variants_keep_stem_and_valid_tails() {
        let v = plural_variants("Kontakte", "Kontakt");
        assert_eq!(v, vec!["Kontakten", "Kontakter", "Kontakts"]);
        let v = plural_variants("Bücher", "Buch");
        assert!(v.iter().all(|w| w.starts_with("Büch") || w.starts_with("Buch")));
        assert!(v.contains(&"Büchen".to_string()));
        // 短词也要能凑够 2 个
        assert!(plural_variants("Leute", "Leute").len() >= 2);
        assert!(plural_variants("Bahamas", "Bahamas").len() >= 2);
    }

    /// 「已经是复数的单词，选择自身即可」：正确项与题干同形，且只出现一次。
    #[test]
    fn plural_quiz_accepts_word_itself_when_already_plural() {
        let conn = crate::db::tests::setup_layered_db();
        let item = plural_test_item(8, "Bahamas", "die Bahamas [baˈhaːmas]", "die Bahamas [baˈhaːmas]");
        let qs = assemble(Feature::Plural, &conn, vec![item]).unwrap();
        let opts = &qs[0].options;
        let correct = opts.iter().find(|o| o.correct).unwrap();
        assert_eq!(correct.text_zh, "Bahamas");
        assert_eq!(opts.iter().filter(|o| o.text_zh == "Bahamas").count(), 1, "一题不得有两个自身");
        for o in opts.iter().filter(|o| !o.correct) {
            assert!(o.text_zh.starts_with("Bahamas"), "干扰项也必须是这个词的变形：{}", o.text_zh);
        }
    }

    /// 词条集合要能盖住「其它单词」：变体撞库内任一拼写（主形或复数形）就当干扰候选排到最后。
    /// 旧实现只收 v_all_plural（460 个有复数词），无复数名词与它词复数形都不在集合里。
    #[test]
    fn plural_distractors_avoid_spellings_that_are_other_entries() {
        let existing: std::collections::HashSet<String> =
            ["kontakt", "kontakten"].iter().map(|s| s.to_string()).collect();
        let mut rng = Xor::new();
        let dis = plural_distractors(&existing, "Kontakte", "Kontakt", &mut rng);
        assert_eq!(dis.len(), 2);
        for d in &dis {
            assert_ne!(d.text_zh.to_lowercase(), "kontakten", "撞库内拼写的变体不应被选中：{}", d.text_zh);
            assert!(d.text_zh.starts_with("Kontakt"), "干扰项仍须共享词干：{}", d.text_zh);
        }
    }

    /// 复数练习范围只含有复数的名词（无复数词不能出题）。
    #[test]
    fn plural_cte_excludes_words_without_plural() {
        let conn = crate::db::tests::setup_layered_db();
        let total: i64 = conn
            .query_row(&format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words"), [], |r| r.get(0))
            .unwrap();
        let with_plural: i64 = conn
            .query_row(&format!("{ALL_PLURAL_CTE} SELECT COUNT(*) FROM v_all_plural"), [], |r| r.get(0))
            .unwrap();
        assert!(with_plural > 0 && with_plural < total, "复数词表应是名词表的真子集");
        let bad: i64 = conn
            .query_row(
                &format!(
                    "{ALL_PLURAL_CTE} SELECT COUNT(*) FROM v_all_plural WHERE TRIM(COALESCE(plural_format,'')) IN ('','-')"
                ),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(bad, 0);
    }

    /// 复数识别不得被跨表查询污染：其它表词条与无复数名词都不能进入取词/计数口径；
    /// 场景卡片词数也必须按 v_all_plural 而非整张 v_all_words 统计。
    #[test]
    fn plural_feature_disables_cross_table_and_counts_eligible_nouns() {
        let conn = crate::db::tests::setup_layered_db();
        let (sub, main): (String, String) = conn
            .query_row(
                "SELECT id,main_id FROM main.scene_sub ORDER BY sort_order LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO main.words(id,german_word,gender,single_format,plural_format,meaning_zh)
             VALUES(100021,'Haus','das','das Haus','die Häuser','房子')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.words(id,german_word,gender,single_format,plural_format,meaning_zh)
             VALUES(100022,'Wasser','das','das Wasser','-','水')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.special_words(id,german_word,word_class,meaning_zh)
             VALUES(100023,'Haus','noun','房子别名')",
            [],
        )
        .unwrap();
        for (table, id) in [("words", 100021), ("words", 100022), ("special_words", 100023)] {
            conn.execute(
                &format!(
                    "INSERT INTO main.word_scene(table_name,row_id,main_id,sub_id,source)
                     VALUES('{table}',?1,?2,?3,'auto')"
                ),
                params![id, main, sub],
            )
            .unwrap();
        }
        assert!(!cross_allowed(Feature::Plural));
        assert!(!cross_active(Feature::Plural, true, Some(std::slice::from_ref(&sub))));
        assert_eq!(cte_of(Feature::Plural, true), ALL_PLURAL_CTE);
        assert_eq!(view_of(Feature::Plural, true), "v_all_plural");

        let entries = list_scene_entries_core(&conn, Feature::Plural, std::slice::from_ref(&sub), true).unwrap();
        assert_eq!(entries.len(), 1, "复数场景取词只应有有复数的名词");
        assert_eq!(entries[0].german_word, "Haus");
        assert_eq!(entries[0].meaning_zh.as_deref(), Some("房子"));

        let scenes_all = scene::list_scenes_of(&conn, "words", false, scene::cte_view_of("words")).unwrap();
        let scenes_plural =
            scene::list_scenes_of(&conn, "words", false, Some((ALL_PLURAL_CTE, "v_all_plural"))).unwrap();
        let count_of = |list: &[crate::models::SceneMainInfo]| -> i64 {
            list.iter().find(|m| m.id == main).unwrap().subs.iter().find(|s| s.id == sub).unwrap().count
        };
        assert_eq!(count_of(&scenes_all), 2, "名词场景卡片统计两张 words 行");
        assert_eq!(count_of(&scenes_plural), 1, "复数场景卡片只统计可出复数题的词");
    }

    /// 选范围底部「本范围共 X 词」必须与单个场景卡片词数一致；
    /// 「当前「块」Y 词」是该范围的块内子集，不能出现卡片 131 而底部 0/0 的错位。
    #[test]
    fn scene_scope_count_matches_scene_card_and_dictate_block_is_subset() {
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(id,username,password_hash,is_admin) VALUES(1,'u1','x',0)",
            [],
        )
        .unwrap();
        let sub: String = conn
            .query_row("SELECT id FROM scene_sub ORDER BY sort_order LIMIT 1", [], |r| r.get(0))
            .unwrap();
        let main: String = conn
            .query_row("SELECT main_id FROM scene_sub WHERE id=?1", [&sub], |r| r.get(0))
            .unwrap();
        for i in 0..3 {
            conn.execute(
                "INSERT INTO main.words(id,german_word,gender,meaning_zh) VALUES(?1,?2,'der','基数词回归')",
                params![1000500 + i, format!("Zahl{i}")],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO main.word_scene(table_name,row_id,main_id,sub_id,source) VALUES('words',?1,?2,?3,'auto')",
                params![1000500 + i, main, sub],
            )
            .unwrap();
        }
        // 一条跨表关联词（形容词），用于验证跨表开关下卡片与底部总数同步
        conn.execute(
            "INSERT INTO main.adjectives(id,german_word,meaning_zh) VALUES(1000600,'ZahlAdj','基数词回归')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.word_scene(table_name,row_id,main_id,sub_id,source) VALUES('adjectives',1000600,?1,?2,'auto')",
            params![main, sub],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.listen_progress(user_id,word_id,feature,mode) VALUES(1,1000500,'noun','dictate')",
            [],
        )
        .unwrap();

        let card_count = |cross: bool| -> i64 {
            let list = scene::list_scenes_of(&conn, "words", cross, scene::cte_view_of("words")).unwrap();
            list.iter()
                .find(|m| m.id == main)
                .unwrap()
                .subs
                .iter()
                .find(|s| s.id == sub)
                .unwrap()
                .count
        };
        let scs = [sub.clone()];
        assert_eq!(card_count(false), 3, "单表场景卡片应统计 3 个名词");
        assert_eq!(get_word_count_core(&conn, Feature::Noun, "db", None, None, Some(&scs), false).unwrap(), 3);
        assert_eq!(
            get_word_count_core(&conn, Feature::Noun, "dictate_unlistened", Some(1), None, Some(&scs), false).unwrap(),
            2
        );
        assert_eq!(
            get_word_count_core(&conn, Feature::Noun, "dictate_listened", Some(1), None, Some(&scs), false).unwrap(),
            1
        );
        assert_eq!(card_count(true), 4, "跨表场景卡片应统计 4 个关联词");
        assert_eq!(get_word_count_core(&conn, Feature::Noun, "db", None, None, Some(&scs), true).unwrap(), 4);
    }

    /// 并列复数词形只取首项，且与解析空/占位值口径一致。
    #[test]
    fn parse_plural_word_takes_first_alternative_and_rejects_placeholders() {
        assert_eq!(
            parse_plural_word("die Strauße; die Sträuße [diː ˈʃtʁaʊ̯sə; diː ˈʃtʁɔɪ̯sə]").as_deref(),
            Some("Strauße")
        );
        assert_eq!(parse_plural_word("die Kontakte, die Contacte [kɔnˈtaktə]").as_deref(), Some("Kontakte"));
        assert_eq!(parse_plural_word("die - [diː]"), None);
        assert_eq!(parse_plural_word("—"), None);
        assert_eq!(parse_plural_word(""), None);
    }

    fn plural_test_item(id: i64, word: &str, single: &str, plural: &str) -> ContentItem {
        ContentItem {
            id,
            feature: Feature::Plural,
            german_word: word.into(),
            phonetic: None,
            module: None,
            meaning_zh: None,
            meaning_en: None,
            gender: Some("die".into()),
            example: None,
            sections: vec![Section {
                group: "number".into(),
                entries: vec![
                    Entry { key: "single_format".into(), value: single.into() },
                    Entry { key: "plural_format".into(), value: plural.into() },
                ],
            }],
        }
    }

    /// 新增单词：四类词性各落对应表；名词缺 gender/重复/非管理员分别拦截；word_class 留空走默认。
    #[test]
    fn add_word_core_writes_each_table_with_dedupe_and_admin_gate() {
        let conn = crate::db::tests::setup_layered_db();
        conn.execute("INSERT INTO main.users(username,password_hash,is_admin) VALUES('adm','h',1)", []).unwrap();
        conn.execute("INSERT INTO main.users(username,password_hash,is_admin) VALUES('std','h',0)", []).unwrap();
        let adm: i64 = conn.query_row("SELECT id FROM main.users WHERE username='adm'", [], |r| r.get(0)).unwrap();
        let std: i64 = conn.query_row("SELECT id FROM main.users WHERE username='std'", [], |r| r.get(0)).unwrap();

        let mut noun = std::collections::HashMap::new();
        noun.insert("german_word".to_string(), "Pruefwort".to_string());
        noun.insert("gender".to_string(), "das".to_string());
        noun.insert("meaning_zh".to_string(), "测试词".to_string());

        // 非管理员 → FORBIDDEN
        assert_eq!(add_word_core(&conn, std, "words", &noun).unwrap_err(), "FORBIDDEN");
        // 缺合法 gender → GENDER_REQUIRED
        let mut no_gender = noun.clone();
        no_gender.remove("gender");
        assert_eq!(add_word_core(&conn, adm, "words", &no_gender).unwrap_err(), "GENDER_REQUIRED");
        // 非法表名 → INVALID_TABLE
        assert_eq!(add_word_core(&conn, adm, "nope", &noun).unwrap_err(), "INVALID_TABLE");

        // 正常新增 → overlay id 段 + 合并视图可见 + word_class 默认 'noun'
        let r = add_word_core(&conn, adm, "words", &noun).unwrap();
        assert!(r.id >= 1_000_000, "overlay id 应从 1,000,000 起");
        assert_eq!(r.key, format!("noun_{}", r.id));
        let (gw, mz, wc): (String, Option<String>, String) = conn
            .query_row(
                "SELECT german_word, meaning_zh, word_class FROM main.words WHERE id=?1",
                params![r.id],
                |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?)),
            )
            .unwrap();
        assert_eq!((gw.as_str(), mz.as_deref(), wc.as_str()), ("Pruefwort", Some("测试词"), "noun"));
        // 重复（同拼字）→ DUPLICATE_WORD
        assert_eq!(add_word_core(&conn, adm, "words", &noun).unwrap_err(), "DUPLICATE_WORD");

        // 动词/形容词/特殊词：仅填 german_word 即可落表，key 前缀与表对应；word_class 默认生效
        for (table, word, key_prefix, default_wc) in [
            ("verbs", "pruefmachen", "verb", "verb"),
            ("adjectives", "pruefhaft", "adjective", "adjective"),
        ] {
            let mut f = std::collections::HashMap::new();
            f.insert("german_word".to_string(), word.to_string());
            f.insert("meaning_zh".to_string(), "测试词".to_string());
            let out = add_word_core(&conn, adm, table, &f).unwrap();
            assert_eq!(out.key, format!("{key_prefix}_{}", out.id));
            let wc: String = conn
                .query_row(&format!("SELECT word_class FROM main.{table} WHERE id=?1"), params![out.id], |x| x.get(0))
                .unwrap();
            assert_eq!(wc, default_wc, "{table}.word_class 应走表默认值");
        }
        // special_words.word_class 可空：不传则为 NULL
        let mut sp = std::collections::HashMap::new();
        sp.insert("german_word".to_string(), "pruefum".to_string());
        sp.insert("meaning_zh".to_string(), "测试词".to_string());
        let out = add_word_core(&conn, adm, "special_words", &sp).unwrap();
        assert_eq!(out.key, format!("special_{}", out.id));
        let wc: Option<String> = conn
            .query_row("SELECT word_class FROM main.special_words WHERE id=?1", params![out.id], |x| x.get(0))
            .unwrap();
        assert!(wc.is_none(), "special word_class 留空应为 NULL");
    }

    #[test]
    fn bcrypt_hash_verify_roundtrip() {
        let hash = bcrypt::hash("secret123", 10).unwrap();
        assert_ne!(hash, "secret123");
        assert!(bcrypt::verify("secret123", &hash).unwrap());
        assert!(!bcrypt::verify("wrongpass", &hash).unwrap());
    }

    #[test]
    fn usage_limit_blocks_regular_user_but_not_admin() {
        let conn = crate::db::tests::setup_layered_db();
        conn.execute("INSERT INTO main.users(username, password_hash, is_admin) VALUES('u_std','h',0)", []).unwrap();
        conn.execute("INSERT INTO main.users(username, password_hash, is_admin) VALUES('u_adm','h',1)", []).unwrap();
        let std_id = conn
            .query_row("SELECT id FROM main.users WHERE username='u_std'", [], |r| r.get::<_, i64>(0))
            .unwrap();
        let adm_id = conn
            .query_row("SELECT id FROM main.users WHERE username='u_adm'", [], |r| r.get::<_, i64>(0))
            .unwrap();
        // 普通用户已用满上限 → 再开会话被拒（重登/重开程序同样拦）
        conn.execute(
            "INSERT INTO main.usage_sessions(user_id, started_at, last_tick_at, ended_at, duration_seconds) VALUES(?1, 0, 0, 0, ?2)",
            params![std_id, USAGE_LIMIT_SECONDS],
        )
        .unwrap();
        assert_eq!(used_seconds(&conn, std_id).unwrap(), USAGE_LIMIT_SECONDS);
        assert_eq!(begin_usage_core(&conn, std_id, 5000).unwrap_err(), "TIME_LIMIT_EXCEEDED");
        // 差 1 秒未超限→允许开会话
        conn.execute("UPDATE main.usage_sessions SET duration_seconds = ?2 WHERE user_id = ?1", params![std_id, USAGE_LIMIT_SECONDS - 1]).unwrap();
        let (sid, is_admin, limited, used) = begin_usage_core(&conn, std_id, 5000).unwrap();
        assert!(!is_admin);
        assert!(limited);
        assert_eq!(used, USAGE_LIMIT_SECONDS - 1);
        // 未结算新会话心跳口径：last_tick - started 计入累计
        conn.execute("UPDATE main.usage_sessions SET last_tick_at = 5120 WHERE id = ?1", params![sid]).unwrap();
        assert_eq!(used_seconds(&conn, std_id).unwrap(), USAGE_LIMIT_SECONDS - 1 + 120);
        // 结算后改取 duration（再心跳也不重复增长）：模拟退出前测算本次时长
        conn.execute(
            "UPDATE main.usage_sessions SET ended_at = 5130, duration_seconds = MAX(5130 - started_at, 0) WHERE id = ?1",
            params![sid],
        )
        .unwrap();
        assert_eq!(used_seconds(&conn, std_id).unwrap(), USAGE_LIMIT_SECONDS - 1 + 130);
        // 管理员：已用远超上限仍可开会话（不限时，仅记录）
        conn.execute(
            "INSERT INTO main.usage_sessions(user_id, started_at, last_tick_at, ended_at, duration_seconds) VALUES(?1, 0, 0, 0, 999999)",
            params![adm_id],
        )
        .unwrap();
        let (_, is_admin, limited, _) = begin_usage_core(&conn, adm_id, 7000).unwrap();
        assert!(is_admin, "永久管理员应全功能");
        assert!(!limited, "永久管理员不受时长限制");

        // 临时管理员：is_admin=1 且 is_temp_admin=1，全功能但同样受 30 分钟上限
        conn.execute(
            "INSERT INTO main.users(username, password_hash, is_admin, is_temp_admin) VALUES('u_temp','h',1,1)",
            [],
        )
        .unwrap();
        let temp_id: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='u_temp'", [], |r| r.get(0))
            .unwrap();
        let (_, is_admin, limited, _) = begin_usage_core(&conn, temp_id, 7000).unwrap();
        assert!(is_admin, "临时管理员应为管理员（全功能）");
        assert!(limited, "临时管理员应受 30 分钟限制");
        conn.execute(
            "INSERT INTO main.usage_sessions(user_id, started_at, last_tick_at, ended_at, duration_seconds) VALUES(?1, 0, 0, 0, ?2)",
            params![temp_id, USAGE_LIMIT_SECONDS],
        )
        .unwrap();
        assert_eq!(begin_usage_core(&conn, temp_id, 8000).unwrap_err(), "TIME_LIMIT_EXCEEDED");
        assert_eq!(usage_info(0, true, limited, USAGE_LIMIT_SECONDS).remaining_seconds, 0);
    }

    #[test]
    fn short_sessions_settled_on_close_are_fully_counted() {
        // 阶段28加固回归：多次短于心跳周期的会话，靠关窗兜底结算全额计时，累计不被清零
        let conn = crate::db::tests::setup_layered_db();
        conn.execute("INSERT INTO main.users(username, password_hash, is_admin) VALUES('u_short','h',0)", []).unwrap();
        let uid = conn
            .query_row("SELECT id FROM main.users WHERE username='u_short'", [], |r| r.get::<_, i64>(0))
            .unwrap();
        for i in 0..3_i64 {
            let (sid, _, _, _) = begin_usage_core(&conn, uid, 1000 + i * 20).unwrap();
            settle_core(&conn, sid, 1000 + i * 20 + 15).unwrap();
        }
        assert_eq!(used_seconds(&conn, uid).unwrap(), 45, "3次×15秒短会话应全量计入");
        // 重复结算幂等：已结算行不变（前端 end_usage + Rust 兜底不会双计）
        let (sid, _, _, _) = begin_usage_core(&conn, uid, 2000).unwrap();
        settle_core(&conn, sid, 2010).unwrap();
        settle_core(&conn, sid, 2100).unwrap();
        assert_eq!(used_seconds(&conn, uid).unwrap(), 55);
    }

    #[test]
    fn feature_serde_roundtrip_lowercase() {
        assert_eq!(serde_json::to_string(&Feature::Adjective).unwrap(), "\"adjective\"");
        let f: Feature = serde_json::from_str("\"verb\"").unwrap();
        assert_eq!(f, Feature::Verb);
        assert!(Feature::Gender.is_article_quiz());
        assert!(!Feature::Noun.is_article_quiz());
    }

    #[test]
    fn import_noun_deserialize_tolerates_missing_optional_fields() {
        let json = r#"[{"german_word":"Haus","gender":"das"}]"#;
        let words: Vec<ImportNoun> = serde_json::from_str(json).unwrap();
        assert_eq!(words.len(), 1);
        assert_eq!(words[0].german_word, "Haus");
        assert!(words[0].meaning_zh.is_none());
    }

    #[test]
    fn gender_recog_survives_import_deserialize_and_add_word() {
        let cue = "测试联想是绿色的;The cue is green";
        let json = format!(
            r#"[{{"german_word":"RecogWort","gender":"das","gender_recog":"{cue}"}}]"#
        );
        let words: Vec<ImportNoun> = serde_json::from_str(&json).unwrap();
        assert_eq!(words[0].gender_recog.as_deref(), Some(cue));

        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username,password_hash,is_admin) VALUES('recog_adm','h',1)",
            [],
        )
        .unwrap();
        let uid: i64 = conn.last_insert_rowid();
        let mut fields = std::collections::HashMap::new();
        fields.insert("german_word".to_string(), "RecogWort".to_string());
        fields.insert("gender".to_string(), "das".to_string());
        fields.insert("meaning_zh".to_string(), "测试词".to_string());
        fields.insert("gender_recog".to_string(), cue.to_string());
        add_word_core(&conn, uid, "words", &fields).unwrap();
        let stored: Option<String> = conn
            .query_row(
                "SELECT gender_recog FROM main.words WHERE german_word='RecogWort'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stored.as_deref(), Some(cue));
    }

    #[test]
    fn import_dedup_is_word_spelling_case_sensitive_across_layers() {
        // 导入幂等去重：按纯拼字（区分大小写）、跨 base ∪ overlay 比对
        // （base 四表已清空·阶段25：去重集验证改由 overlay 自造数据承担）
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.words(german_word, gender) VALUES('Haus','das'),('Mann','der')",
            [],
        )
        .unwrap();
        let seen = load_seen(&conn, Feature::Gender).unwrap();
        assert!(seen.contains("Haus"), "overlay 词应入去重集");
        assert!(seen.contains("Mann"), "多条增量词均应入去重集");
        assert!(!seen.contains("haus"), "大小写不同算不同单词");
        assert!(
            !seen.iter().any(|k| k.contains('\u{1}')),
            "去重键应为纯拼字，不再拼 word+冠词"
        );
    }

    /// 阶段41：去重开关只是“是否跳过已存在词”，不影响必填校验（空词/非法冠词仍计 skipped）。
    #[test]
    fn is_duplicate_respects_dedupe_switch() {
        let mut seen = std::collections::HashSet::new();
        seen.insert("Haus".to_string());
        assert!(is_duplicate(true, &seen, "Haus"), "开启去重时应跳过已存在词");
        assert!(!is_duplicate(true, &seen, "haus"), "大小写不同算不同单词");
        assert!(!is_duplicate(false, &seen, "Haus"), "关闭去重时一律录入");
    }

    #[test]
    fn list_module_entries_filters_selected_modules() {
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.words(id,german_word,gender,module,meaning_zh,meaning_en) VALUES \
             (100001,'Haus','das','recog-a1-1','房子','house'), \
             (100002,'Hund','der','recog-a1-2','狗','dog'), \
             (100003,'Katze','die','recog-a1-1','猫','cat')",
            [],
        )
        .unwrap();
        let items = list_module_entries_core(&conn, Feature::Noun, &["recog-a1-1".to_string()])
            .unwrap();
        let words: Vec<&str> = items.iter().map(|x| x.german_word.as_str()).collect();
        assert_eq!(words, vec!["Haus", "Katze"]);
        assert!(items[0].meaning_zh.as_deref() == Some("房子"));
        assert!(list_module_entries_core(&conn, Feature::Noun, &[])
            .unwrap()
            .is_empty());
    }

    #[test]
    fn list_scene_entries_filters_selected_sub_scenes() {
        let conn = crate::db::tests::setup_layered_db();
        let (sub, main): (String, String) = conn
            .query_row(
                "SELECT id,main_id FROM main.scene_sub ORDER BY sort_order LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO main.words(id,german_word,gender,meaning_zh) VALUES \
             (100011,'Haus','das','房子'),(100012,'Hund','der','狗')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.word_scene(table_name,row_id,main_id,sub_id,source) VALUES('words',100011,?1,?2,'auto')",
            params![main, sub],
        )
        .unwrap();
        let items = list_scene_entries_core(&conn, Feature::Noun, &[sub.clone()], false).unwrap();
        let words: Vec<&str> = items.iter().map(|x| x.german_word.as_str()).collect();
        assert_eq!(words, vec!["Haus"]);
        assert!(items[0].meaning_zh.as_deref() == Some("房子"));
        assert!(list_scene_entries_core(&conn, Feature::Noun, &[], false)
            .unwrap()
            .is_empty());
    }

    /// 跨表开关关闭时仅取功能对应单表；开启时按 word_scene 来源表跨四表全取。
    #[test]
    fn cross_table_scene_query_reads_all_four_tables() {
        let conn = crate::db::tests::setup_layered_db();
        let (sub, main): (String, String) = conn
            .query_row(
                "SELECT id,main_id FROM main.scene_sub ORDER BY sort_order LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO main.words(id,german_word,gender,meaning_zh) VALUES(100011,'Haus','das','房子')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.special_words(id,german_word,word_class,meaning_zh) VALUES(100012,'Haus','noun','房子别名')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.word_scene(table_name,row_id,main_id,sub_id,source) VALUES('words',100011,?1,?2,'auto')",
            params![main, sub],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.word_scene(table_name,row_id,main_id,sub_id,source) VALUES('special_words',100012,?1,?2,'auto')",
            params![main, sub],
        )
        .unwrap();
        let single = list_scene_entries_core(&conn, Feature::Noun, &[sub.clone()], false).unwrap();
        assert_eq!(single.len(), 1, "关闭跨表时名词识记仅取 words 表");
        assert_eq!(single[0].meaning_zh.as_deref(), Some("房子"));

        let cross = list_scene_entries_core(&conn, Feature::Noun, &[sub.clone()], true).unwrap();
        assert_eq!(cross.len(), 2, "开启跨表时同 ID 的两张表词条都应取到");
        assert!(cross
            .iter()
            .any(|x| x.meaning_zh.as_deref() == Some("房子别名")));

        let (_, count) =
            export_words_core(&conn, Feature::Noun, None, Some(vec![sub]), true).unwrap();
        assert_eq!(count, 2, "导出按同一跨表口径计数");
    }

    /// 未命中语义场景时必须一次列全所有问题词，并保持整批回滚（不留半截数据）。
    #[test]
    fn import_reports_all_no_scene_matches_and_rolls_back_batch() {
        let conn = crate::db::tests::setup_layered_db();
        let json = r#"[
            {"german_word":"ZzqUnmatchedA","gender":"der","meaning_zh":"qzxvqzxv","meaning_en":"qzxvqzxv"},
            {"german_word":"ZzqUnmatchedB","gender":"die","meaning_zh":"qzxvqzxy","meaning_en":"qzxvqzxy"},
            {"german_word":"ZzqUnmatchedC","gender":"das","meaning_zh":"qzxvqzxz","meaning_en":"qzxvqzxz"}
        ]"#;
        let mut st = RunStats::default();
        let mut new_words = Vec::new();
        let err = run_import_with(&conn, Feature::Noun, json, true, true, &mut st, &mut new_words, |_| {})
            .unwrap_err();
        assert!(err.starts_with(NO_SCENE_MATCH_PREFIX), "错误应以固定错误码开头: {err}");
        let payload = err.strip_prefix(NO_SCENE_MATCH_PREFIX).unwrap();
        assert!(
            payload.contains("\"germanWord\""),
            "前端按 camelCase 读取，后端负载字段必须一致"
        );
        let report: ImportSceneIssueReport = serde_json::from_str(payload).unwrap();
        assert_eq!(report.count, 3);
        let words: Vec<&str> = report
            .issues
            .iter()
            .map(|i| i.german_word.as_str())
            .collect();
        assert_eq!(
            words,
            vec!["ZzqUnmatchedA", "ZzqUnmatchedB", "ZzqUnmatchedC"]
        );
        assert!(report
            .issues
            .iter()
            .all(|i| i.table == "words" && i.reason.starts_with("NO_SCENE_MATCH:")));
        assert_eq!(report.issues[0].index, 1);
        assert_eq!(report.issues[2].index, 3);
        assert_eq!(st.total, 3);
        assert_eq!(st.inserted, 0, "整批回滚后不应有成功录入计数");
        assert_eq!(st.skipped, 3, "未匹配词应计入跳过数");
        assert!(new_words.is_empty());
        let left: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.words WHERE german_word LIKE 'ZzqUnmatched%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 0, "任一词未匹配时整批不得落库");
    }

    /// 默认导入不做语义场景匹配：无语义命中的词也能正常入库，且不写 word_scene / word_relation。
    #[test]
    fn import_default_skips_scene_matching() {
        let conn = crate::db::tests::setup_layered_db();
        let json = r#"[
            {"german_word":"ZzqUnmatchedA","gender":"der","meaning_zh":"qzxvqzxv","meaning_en":"qzxvqzxv"},
            {"german_word":"ZzqUnmatchedB","gender":"die","meaning_zh":"qzxvqzxy","meaning_en":"qzxvqzxy"}
        ]"#;
        let mut st = RunStats::default();
        let mut new_words = Vec::new();
        run_import_with(&conn, Feature::Noun, json, true, false, &mut st, &mut new_words, |_| {})
            .unwrap();
        assert_eq!(st.total, 2);
        assert_eq!(st.inserted, 2, "默认不因场景未命中而回滚");
        assert_eq!(st.skipped, 0);
        let left: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.words WHERE german_word LIKE 'ZzqUnmatched%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 2);
        let scenes: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.word_scene ws JOIN main.words w ON w.id = ws.row_id \
                 WHERE ws.table_name='words' AND w.german_word LIKE 'ZzqUnmatched%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(scenes, 0, "默认导入不得自动写入场景关系");
    }

    #[test]
    fn compare_hits_keep_all_matching_tables() {
        let h = |s: &str| std::collections::HashSet::from([s.to_string()]);
        let sets = [("words", h("Deutsch")), ("adjectives", h("Deutsch"))];
        let hits = compare_hits_core(&sets, vec!["Deutsch".into(), "Unknown".into()]);
        assert_eq!(hits[0].tables, vec!["words", "adjectives"]);
        assert!(hits[1].tables.is_empty());
    }

    #[test]
    fn write_export_file_is_atomic_and_overwrites() {
        let dir = std::env::temp_dir().join(format!("yougerm_export_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = write_export_file(&dir, "words.json", "{}").unwrap();
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "{}");
        let second = write_export_file(&dir, "words.json", r#"{"x":1}"#).unwrap();
        assert_eq!(std::fs::read_to_string(&second).unwrap(), r#"{"x":1}"#);
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).count(),
            1,
            "临时文件必须被清理"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_base_from_root_distinguishes_dev_and_portable_layout() {
        let root = std::env::temp_dir().join(format!("yougerm_export_root_test_{}", std::process::id()));
        let dev = root.join("dev");
        let portable = root.join("portable");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(dev.join("app").join("src-tauri")).unwrap();
        std::fs::create_dir_all(&portable).unwrap();

        assert_eq!(export_base_from_root(&dev), dev.join("app").join("exports"));
        assert_eq!(export_base_from_root(&portable), portable.join("exports"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn import_verb_deserialize_parses_conjugation() {
        let json = r#"[{"german_word":"hören","meaning_en":"to hear","separable":false,"conjugation":{"present":{"ich":"höre"},"past":{"ich":"hörte"}}}]"#;
        let items: Vec<ImportVerb> = serde_json::from_str(json).unwrap();
        assert!(!items[0].separable);
        assert_eq!(
            items[0].conjugation.as_ref().unwrap().present.ich.as_deref(),
            Some("höre")
        );
        assert_eq!(
            items[0].conjugation.as_ref().unwrap().past.ich.as_deref(),
            Some("hörte")
        );
    }

    #[test]
    fn get_user_lookup_admin_only_semantics() {
        // 阶段34：持久登录恢复查询口径——管理员可取，普通用户/不存在均视同 NOT_ADMIN。
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username, password_hash, is_admin) VALUES('gu_adm','h',1)",
            [],
        )
        .unwrap();
        let adm_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO main.users(username, password_hash, is_admin) VALUES('gu_norm','h',0)",
            [],
        )
        .unwrap();
        let norm_id = conn.last_insert_rowid();
        // 与 get_user 同口径 SQL
        let lookup = |id: i64| -> Option<(String, i64)> {
            conn.query_row(
                "SELECT username, is_admin FROM main.users WHERE id = ?1",
                rusqlite::params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()
        };
        let admin = lookup(adm_id).expect("管理员应查到");
        assert_eq!((admin.0.as_str(), admin.1), ("gu_adm", 1));
        // 普通用户：查到但 is_admin=0 → 命令层拒绝；不存在 → None 也拒绝
        assert_eq!(lookup(norm_id).map(|u| u.1), Some(0));
        assert_eq!(lookup(999999).map(|u| u.1), None);
    }

    #[test]
    fn random_word_covers_tables_and_invariants() {
        // 阶段34：随机泡泡——四表皆能返回合法行；名词必带 gender；多次抽样覆盖多表。
        let conn = crate::db::tests::setup_layered_db();
        let mut feats = std::collections::HashSet::new();
        for _ in 0..60 {
            let w = get_random_word_core(&conn).expect("随机词应可取（四表均有数据）");
            assert!(w.id > 0, "随机词应携带表内 id（发音音频定位用）");
            assert!(!w.german_word.is_empty());
            assert!(["noun", "verb", "adjective", "special"].contains(&w.feature.as_str()));
            if w.feature == "noun" {
                let g = w.gender.unwrap_or_default();
                assert!(["der", "die", "das"].contains(&g.as_str()), "名词行 gender 必为三冠词之一");
            }
            feats.insert(w.feature.clone());
        }
        assert!(feats.len() >= 2, "60 次抽样应覆盖至少两张表（等概率选表）");
    }

    #[test]
    fn listen_scope_partitions_and_wrong_clear() {
        // 听力/听写选围（用户 2026-10-20）：听过/未听过/模式错题本三分区，答对消错、模式隔离
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username, password_hash) VALUES('lscope_u','h')",
            [],
        )
        .unwrap();
        let uid = conn.last_insert_rowid();
        // 自造 3 个 overlay 名词（动态断言：不依赖 base 具体词集）
        let mut ids: Vec<i64> = Vec::new();
        for w in ["scopeA", "scopeB", "scopeC"] {
            conn.execute(
                "INSERT INTO main.words(german_word, gender, meaning_zh) VALUES(?1,'der',?2)",
                params![w, w],
            )
            .unwrap();
            ids.push(conn.last_insert_rowid());
        }
        let rec = |word_id: i64, mode: &str, wrong: &str| {
            conn.execute(
                mode_answer_sql(),
                params![uid, word_id, "noun", mode, wrong],
            )
            .unwrap();
        };
        // 记账：listen 下 A 听过对、B 听过错；C 未碰；dictate 完全未动
        rec(ids[0], "listen", "");
        rec(ids[1], "listen", "错误含义");
        let cnt = |op: &str, sub: &str| -> i64 {
            let sql = format!(
                "SELECT COUNT(*) FROM main.words w WHERE w.id {op} ({sub})",
                sub = sub
            );
            conn.query_row(&sql, params![uid], |r| r.get(0)).unwrap()
        };
        let l_sub = mode_seen_sub(Feature::Noun, "listen", false);
        let m_sub = mode_seen_sub(Feature::Noun, "listen", true);
        assert_eq!(cnt("IN", &l_sub), 2, "听过=A+B");
        // C 未听过：精确断言单词（不把 overlay 总行数固化进测试）
        let c_unseen: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM main.words w WHERE w.id = ?2 AND w.id NOT IN ({l_sub})"),
                params![uid, ids[2]],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(c_unseen, 1, "C 未听过");
        assert_eq!(cnt("IN", &m_sub), 1, "listen 错题本只含 B");
        // B 再听答对 → 错标记清除、仍在听过集
        rec(ids[1], "listen", "");
        assert_eq!(cnt("IN", &m_sub), 0, "答对后错题本清空");
        assert_eq!(cnt("IN", &l_sub), 2, "听过标记保留");
        // dictate 模式隔离：dictate 台账下三词全未听过
        let dd_sub = mode_seen_sub(Feature::Noun, "dictate", false);
        assert_eq!(cnt("IN", &dd_sub), 0, "dictate 池独立");
        // flash 模式隔离：闪卡台账独立记账,不串听力/听写池
        rec(ids[0], "flash", "");
        let fl_sub = mode_seen_sub(Feature::Noun, "flash", false);
        assert_eq!(cnt("IN", &fl_sub), 1, "flash 独立池记一词");
        assert_eq!(cnt("IN", &dd_sub), 0, "flash 记账不污染 dictate 池");
        // source 解析：listen/dictate/flash 各三态合法,非法串拒
        assert_eq!(parse_mode_source("listen_mistake"), Some(("listen", "mistake")));
        assert_eq!(parse_mode_source("dictate_unlistened"), Some(("dictate", "unlistened")));
        assert_eq!(parse_mode_source("flash_listened"), Some(("flash", "listened")));
        assert!(parse_mode_source("tested").is_none());
        assert!(parse_mode_source("listen_all").is_none());
        // 双屏结构（对齐测试模式）：listen_listened 可叠加自选模块限定
        conn.execute(
            "UPDATE main.words SET module='M1' WHERE id IN (?1, ?2)",
            params![ids[0], ids[1]],
        )
        .unwrap();
        let frags = module_where(&["M1".to_string()]);
        let stacked: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM main.words w WHERE w.id IN ({l_sub}) AND {frags}"),
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stacked, 2, "已听过×模块M1 = A+B");
        let unstacked: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM main.words w WHERE w.id NOT IN ({l_sub}) AND {frags}"),
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(unstacked, 0, "未听过×模块M1 无词（C 不属 M1）");
    }

    #[test]
    fn capsule_due_list_and_open_once() {
        // 阶段33 批次9：到期未拆才弹；拆过不再弹；未到期不弹（open_at  unix 秒）
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username, password_hash) VALUES('cap_u','h')",
            [],
        )
        .unwrap();
        let uid = conn.last_insert_rowid();
        let now: i64 = conn
            .query_row("SELECT CAST(strftime('%s','now') AS INTEGER)", [], |r| r.get(0))
            .unwrap();
        let ins = |note: &str, open_at: i64, opened: i64| -> i64 {
            conn.execute(
                "INSERT INTO main.capsules(user_id, note, open_at, opened) VALUES(?1,?2,?3,?4)",
                params![uid, note, open_at, opened],
            )
            .unwrap();
            conn.last_insert_rowid()
        };
        let due = ins("写给过去的我", now - 3600, 0); // 到期未拆
        ins("还没到", now + 86400 * 30, 0); // 未到期
        ins("已拆过", now - 100, 1); // 已拆
        // 另一用户的到期胶囊：验证用户隔离
        conn.execute(
            "INSERT INTO main.users(username, password_hash) VALUES('cap_u2','h')",
            [],
        )
        .unwrap();
        let uid2 = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO main.capsules(user_id, note, open_at, opened) VALUES(?1,'别人家',?2,0)",
            params![uid2, now - 100],
        )
        .unwrap();
        // 到期集只含 due
        let dues: Vec<Capsule> = {
            let mut stmt = conn
                .prepare(
                    "SELECT id, note, open_at, opened, created_at FROM main.capsules \
                     WHERE user_id = ?1 AND opened = 0 AND open_at <= CAST(strftime('%s','now') AS INTEGER) \
                     ORDER BY open_at ASC",
                )
                .unwrap();
            stmt.query_map(params![uid], capsule_row)
                .unwrap()
                .filter_map(|x| x.ok())
                .collect()
        };
        assert_eq!(dues.len(), 1);
        assert_eq!(dues[0].id, due);
        assert_eq!(dues[0].note, "写给过去的我");
        // 拆封后不再到期
        conn.execute(
            "UPDATE main.capsules SET opened = 1 WHERE id = ?1",
            params![due],
        )
        .unwrap();
        let cnt: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.capsules WHERE user_id=?1 AND opened=0 AND open_at <= CAST(strftime('%s','now') AS INTEGER)",
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cnt, 0, "弹窗只弹一次");
    }

    #[test]
    fn battle_progress_monotonic_and_boss_words() {
        // 阶段33 批次7：关卡题量/BOSS 判定;BOSS 卷含最长词;进度只推高、胜场累计并计入成长
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username, password_hash) VALUES('bat_u','h')",
            [],
        )
        .unwrap();
        let uid = conn.last_insert_rowid();

        // 纯逻辑：1~4/6~9 关 5~7 题循环，5/10 关 BOSS 10 题
        assert_eq!(battle_level_info(1), (5, false));
        assert_eq!(battle_level_info(2), (6, false));
        assert_eq!(battle_level_info(3), (7, false));
        assert_eq!(battle_level_info(4), (5, false));
        assert_eq!(battle_level_info(5), (10, true));
        assert_eq!(battle_level_info(10), (10, true));

        // 组卷：10 个短词 + 2 个超长词 → BOSS 卷必含两个长词且首题最长
        for i in 0..10 {
            conn.execute(
                "INSERT INTO main.words(german_word, gender, meaning_zh) VALUES(?1,'der','m')",
                params![format!("wort{i}")],
            )
            .unwrap();
        }
        for w in ["Donaudampfschifffahrt", "Rindfleischeintopf"] {
            conn.execute(
                "INSERT INTO main.words(german_word, gender, meaning_zh) VALUES(?1,'der','m')",
                params![w],
            )
            .unwrap();
        }
        let boss = battle_words_of(&conn, Feature::Noun, 5).unwrap();
        assert_eq!(boss.len(), 10);
        let boss_words: Vec<&str> = boss.iter().map(|q| q.item.german_word.as_str()).collect();
        assert!(boss_words.contains(&"Donaudampfschifffahrt"), "BOSS 卷含最长词");
        // 按长度降序（对 base 种子词数量不敏感：只验单调+首题不短于已知最长）
        let lens: Vec<usize> = boss.iter().map(|q| q.item.german_word.chars().count()).collect();
        assert!(lens.windows(2).all(|w| w[0] >= w[1]), "长度降序:{:?}", lens);
        assert!(lens[0] >= "Donaudampfschifffahrt".chars().count());

        // 进度：无档 None；胜场推高;回头重打低关不降级
        assert_eq!(get_battle_level(&conn, uid, "noun").unwrap(), None);
        save_battle(&conn, uid, "noun", 3, true).unwrap();
        assert_eq!(get_battle_level(&conn, uid, "noun").unwrap(), Some(3));
        save_battle(&conn, uid, "noun", 2, true).unwrap();
        save_battle(&conn, uid, "noun", 3, false).unwrap();
        assert_eq!(get_battle_level(&conn, uid, "noun").unwrap(), Some(3), "单调推高");
        let wins: i64 = conn
            .query_row(
                "SELECT wins FROM main.battle_progress WHERE user_id=?1 AND feature='noun'",
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(wins, 2, "只算胜场");
        // 其它 feature 隔离
        assert_eq!(get_battle_level(&conn, uid, "verb").unwrap(), None);

        // 鲸鱼成长：胜场计入累计答对（无测试明细时 total_correct = wins 合计）
        let p = growth_profile_of(&conn, uid).unwrap();
        assert_eq!(p.total_correct, 2);
    }

    /// 测试辅助：与 get_battle_progress 同口径的单查询
    fn get_battle_level(conn: &Connection, uid: i64, feat: &str) -> Result<Option<i64>, String> {
        conn.query_row(
            "SELECT level FROM main.battle_progress WHERE user_id = ?1 AND feature = ?2",
            params![uid, feat],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    /// 测试辅助：与 save_battle_progress 同口径的 upsert
    fn save_battle(conn: &Connection, uid: i64, feat: &str, level: i64, win: bool) -> Result<(), String> {
        conn.execute(
            "INSERT INTO main.battle_progress(user_id, feature, level, wins) VALUES(?1,?2,?3,?4) \
             ON CONFLICT(user_id, feature) DO UPDATE SET \
               level = MAX(battle_progress.level, excluded.level), \
               wins  = battle_progress.wins + ?4, \
               updated_at = CURRENT_TIMESTAMP",
            params![uid, feat, level.clamp(0, 10), win as i64],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[test]
    fn growth_profile_cross_feature_counts() {
        // 阶段33 批次6：累计答对只算 is_correct=1；掌握/毕业按 word_id 去重（跨 feature 汇总）
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username, password_hash) VALUES('grow_u','h')",
            [],
        )
        .unwrap();
        let uid = conn.last_insert_rowid();
        let wid = |w: &str| -> i64 {
            conn.execute(
                "INSERT INTO main.words(german_word, gender, meaning_zh) VALUES(?1,'der','m')",
                params![w],
            )
            .unwrap();
            conn.last_insert_rowid()
        };
        let w1 = wid("gw1");
        let w2 = wid("gw2");
        let w3 = wid("gw3");
        conn.execute(
            "INSERT INTO main.test_records(user_id, feature, question_count, correct_count, accuracy, duration_seconds) \
             VALUES(?1,'noun',3,2,0.67,30)",
            params![uid],
        )
        .unwrap();
        let rid = conn.last_insert_rowid();
        for (w, ok) in [(w1, 1), (w2, 1), (w3, 0)] {
            conn.execute(
                "INSERT INTO main.test_details(record_id, feature, word_id, is_correct) VALUES(?1,'noun',?2,?3)",
                params![rid, w, ok],
            )
            .unwrap();
        }
        // 同一词在两个 feature 下重复学 → 去重只计 1
        for feat in ["noun", "gender"] {
            conn.execute(
                "INSERT INTO main.learned_words(user_id, feature, word_id) VALUES(?1,?2,?3)",
                params![uid, feat, w1],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO main.learned_words(user_id, feature, word_id) VALUES(?1,'noun',?2)",
            params![uid, w2],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.srs_graduated(user_id, feature, word_id) VALUES(?1,'noun',?2)",
            params![uid, w2],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.srs_graduated(user_id, feature, word_id) VALUES(?1,'gender',?2)",
            params![uid, w2],
        )
        .unwrap();

        let p = growth_profile_of(&conn, uid).unwrap();
        assert_eq!(p.total_correct, 2, "只算答对题");
        assert_eq!(p.learned_words, 2, "w1+w2 去重");
        assert_eq!(p.graduated_words, 1, "w2 两次毕业只计 1");

        // 形态已见记录：upsert 不重复
        conn.execute(
            "INSERT INTO main.growth_stage(user_id, stage) VALUES(?1,1)",
            params![uid],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.growth_stage(user_id, stage) VALUES(?1,2) \
             ON CONFLICT(user_id) DO UPDATE SET stage = 2",
            params![uid],
        )
        .unwrap();
        let stage: i64 = conn
            .query_row(
                "SELECT stage FROM main.growth_stage WHERE user_id = ?1",
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stage, 2);
    }

    #[test]
    fn word_map_four_states_with_priority() {
        // 阶段33 批次5：new/learned/wrong/due 四态标记;优先级 due > wrong > learned
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username, password_hash) VALUES('map_u','h')",
            [],
        )
        .unwrap();
        let uid = conn.last_insert_rowid();
        let wid = |w: &str| -> i64 {
            conn.execute(
                "INSERT INTO main.words(german_word, gender, meaning_zh) VALUES(?1,'der','m')",
                params![w],
            )
            .unwrap();
            conn.last_insert_rowid()
        };
        let w_new = wid("znu");
        let w_learned = wid("zler");
        let w_wrong = wid("zwrg");
        let w_due = wid("zdue");
        let w_mix = wid("zmix"); // learned+wrong+due 全叠 → 显 due
        conn.execute(
            "INSERT INTO main.learned_words(user_id, feature, word_id) VALUES(?1,'noun',?2)",
            params![uid, w_learned],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.listen_progress(user_id, word_id, feature, mode, last_wrong) VALUES(?1,?2,'noun','test','x')",
            params![uid, w_wrong],
        )
        .unwrap();
        for w in [w_due, w_mix] {
            conn.execute(
                "INSERT INTO main.srs_plan(user_id, feature, word_id, stage, next_due, updated_at) VALUES(?1,'noun',?2,0,1000,1000)",
                params![uid, w],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO main.listen_progress(user_id, word_id, feature, mode, last_wrong) VALUES(?1,?2,'noun','learn','y')",
            params![uid, w_mix],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.learned_words(user_id, feature, word_id) VALUES(?1,'noun',?2)",
            params![uid, w_mix],
        )
        .unwrap();

        let items = word_map_items(&conn, Feature::Noun, uid).unwrap();
        let status = |id: i64| -> String {
            items
                .iter()
                .find(|x| x.item.id == id)
                .unwrap_or_else(|| panic!("词 {id} 未在地图中"))
                .status
                .clone()
        };
        assert_eq!(status(w_new), "new");
        assert_eq!(status(w_learned), "learned");
        assert_eq!(status(w_wrong), "wrong");
        assert_eq!(status(w_due), "due");
        assert_eq!(status(w_mix), "due", "叠加态取最高优先级");
    }

    #[test]
    fn memory_records_best_and_leaderboard() {
        // 阶段33 批次4：存档/本人最佳/娱乐榜每用户取最快且 feature 隔离
        let conn = crate::db::tests::setup_layered_db();
        let mk_user = |name: String| -> i64 {
            conn.execute(
                "INSERT INTO main.users(username, password_hash) VALUES(?1,'h')",
                params![name],
            )
            .unwrap();
            conn.last_insert_rowid()
        };
        let u1 = mk_user("mem_a".into());
        let u2 = mk_user("mem_b".into());
        let ins = |u: i64, feat: &str, sec: i64| {
            conn.execute(
                "INSERT INTO main.memory_records(user_id, feature, elapsed_sec, pairs) VALUES(?1,?2,?3,8)",
                params![u, feat, sec],
            )
            .unwrap();
        };
        ins(u1, "noun", 90);
        ins(u1, "noun", 42); // 同用户取最快 42
        ins(u1, "noun", 70);
        ins(u2, "noun", 55);
        ins(u2, "verb", 10); // 另一功能不串榜

        let best: Option<i64> = conn
            .query_row(
                "SELECT MIN(elapsed_sec) FROM main.memory_records WHERE user_id=?1 AND feature='noun'",
                params![u1],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(best, Some(42), "本人最佳取最快");
        let none: Option<i64> = conn
            .query_row(
                "SELECT MIN(elapsed_sec) FROM main.memory_records WHERE user_id=?1 AND feature='gender'",
                params![u1],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(none, None, "无记录返回 None");

        // 榜：每人一行 rn=1，用时升序（mem_a 42 在前,mem_b 55 在后）
        let mut stmt = conn
            .prepare_cached(
                "SELECT username, elapsed_sec FROM (
                    SELECT u.username AS username, m.elapsed_sec AS elapsed_sec,
                           ROW_NUMBER() OVER (PARTITION BY m.user_id ORDER BY m.elapsed_sec ASC, m.id ASC) AS rn
                    FROM main.memory_records m JOIN main.users u ON u.id = m.user_id
                    WHERE m.feature = ?1
                ) WHERE rn = 1 ORDER BY elapsed_sec ASC LIMIT 10",
            )
            .unwrap();
        let rows: Vec<(String, i64)> = stmt
            .query_map(params!["noun"], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .filter_map(|x| x.ok())
            .collect();
        assert_eq!(rows, vec![("mem_a".into(), 42), ("mem_b".into(), 55)]);
    }

    #[test]
    fn srs_progression_reset_and_graduation() {
        // 阶段33 SRS：答错入档 stage0(+1d)；逐次答对推进 2/4/7/15d 档；过全部档再答对→毕业删行+记录；毕业后答错重新入档
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username, password_hash) VALUES('srs_u','h')",
            [],
        )
        .unwrap();
        let uid = conn.last_insert_rowid();
        let feat = "noun";
        let wid = 424_242i64;
        let now = || -> i64 {
            conn.query_row("SELECT CAST(strftime('%s','now') AS INTEGER)", [], |r| r.get(0)).unwrap()
        };
        let plan = || -> Option<(i64, i64)> {
            conn.query_row(
                "SELECT stage, next_due FROM main.srs_plan WHERE user_id=?1 AND word_id=?2 AND feature=?3",
                params![uid, wid, feat],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()
        };

        // 不在计划且答对：不建行
        apply_srs(&conn, uid, feat, wid, true).unwrap();
        assert!(plan().is_none(), "答对但无计划行不创建");

        // 答错→入档 stage0，+1 天后到期（今日内 due 计数为 0）
        apply_srs(&conn, uid, feat, wid, false).unwrap();
        let (stage, due) = plan().unwrap();
        assert_eq!(stage, 0);
        assert!(due - now() > 86_000 && due - now() <= 86_400, "约 +1 天");

        // 逐次答对：stage 1..4，间隔 2/4/7/15 天
        for (k, day) in [2i64, 4, 7, 15].iter().enumerate() {
            apply_srs(&conn, uid, feat, wid, true).unwrap();
            let (stage, due) = plan().unwrap();
            assert_eq!(stage, (k + 1) as i64, "第 {} 次答对", k + 1);
            assert!(due - now() > day * 86_400 - 60 && due - now() <= day * 86_400, "+{day} 天");
        }

        // 过完 15 天档再答对→毕业：计划行删除 + graduated 记录 1 行
        apply_srs(&conn, uid, feat, wid, true).unwrap();
        assert!(plan().is_none(), "毕业后删计划行");
        let grad: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.srs_graduated WHERE user_id=?1 AND word_id=?2 AND feature=?3",
                params![uid, wid, feat],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(grad, 1, "毕业应记录");

        // 毕业后又答错→重新入档 stage0
        apply_srs(&conn, uid, feat, wid, false).unwrap();
        let (stage, _) = plan().unwrap();
        assert_eq!(stage, 0, "重新答错重置入档");

        // 推进中答错→重置回 stage0（+1d）
        apply_srs(&conn, uid, feat, wid, true).unwrap();
        apply_srs(&conn, uid, feat, wid, true).unwrap();
        apply_srs(&conn, uid, feat, wid, false).unwrap();
        let (stage, due) = plan().unwrap();
        assert_eq!(stage, 0, "答错重置");
        assert!(due - now() <= 86_400, "重置后 +1 天");

        // 到期口径：手动把 next_due 改到过去 → due 命中且 feature 隔离（gender 不串）
        conn.execute(
            "UPDATE main.srs_plan SET next_due = 1000 WHERE user_id=?1 AND word_id=?2",
            params![uid, wid],
        )
        .unwrap();
        let due_cnt: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.srs_plan WHERE user_id=?1 AND feature='noun' AND next_due <= CAST(strftime('%s','now') AS INTEGER)",
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(due_cnt, 1, "到期命中");
        let other_cnt: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.srs_plan WHERE user_id=?1 AND feature='gender' AND next_due <= CAST(strftime('%s','now') AS INTEGER)",
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(other_cnt, 0, "feature 隔离");
    }

    #[test]
    fn distractors_are_random_per_question() {
        // 阶段31：每题干扰独立随机抽——不再是固定池前 2 条；恒为 3 项且含唯一正确项
        let conn = crate::db::tests::setup_layered_db();
        for i in 0..40_i64 {
            conn.execute(
                "INSERT INTO main.words(german_word, gender, meaning_zh, meaning_en) VALUES(?1,'der',?2,'en')",
                params![format!("W{i}"), format!("中文{i}")],
            )
            .unwrap();
        }
        let sql = format!("{ALL_WORDS_CTE} SELECT w.* FROM v_all_words w ORDER BY w.id LIMIT 3");
        let items = query_items(&conn, Feature::Noun, &sql, None).unwrap();
        assert_eq!(items.len(), 3);
        let qs1 = assemble(Feature::Noun, &conn, items.clone()).unwrap();
        let qs2 = assemble(Feature::Noun, &conn, items.clone()).unwrap();
        for q in &qs1 {
            assert_eq!(q.options.len(), 3, "每题应恰 3 个选项");
            assert_eq!(q.options.iter().filter(|o| o.correct).count(), 1);
            assert!(
                q.options.iter().any(|o| o.text_zh == q.item.meaning_zh.clone().unwrap()),
                "正确项应在选项中"
            );
            // 干扰项不得与本词含义完全相同（避免歧义）
            for o in q.options.iter().filter(|o| !o.correct) {
                assert!(
                    !(o.text_zh == q.item.meaning_zh.clone().unwrap_or_default()
                        && o.text_en == q.item.meaning_en.clone().unwrap_or_default()),
                    "干扰项不应与正确项完全相同"
                );
            }
        }
        let sig = |qs: &[Question]| -> Vec<Vec<String>> {
            qs.iter()
                .map(|q| q.options.iter().map(|o| o.text_zh.clone()).collect())
                .collect()
        };
        let s1 = sig(&qs1);
        let s2 = sig(&qs2);
        assert_ne!(s1, s2, "两次取题的干扰应随机变化（40 词池下全同概率≈0）");
    }

    #[test]
    fn pick_distractors_excludes_self_same_meaning_and_duplicates() {
        // 内存抽样必须保留旧 SQL 的三条口径：排除自身、排除同义行、干扰项互不重复。
        let pool = vec![
            DistractorCandidate { id: 1, zh: "正确".into(), en: "right".into() },
            DistractorCandidate { id: 2, zh: "正确".into(), en: "right".into() },
            DistractorCandidate { id: 3, zh: "甲".into(), en: "a".into() },
            DistractorCandidate { id: 4, zh: "甲".into(), en: "a".into() },
            DistractorCandidate { id: 5, zh: "乙".into(), en: "b".into() },
        ];
        let mut rng = Xor::new();
        let picked = pick_distractors(&pool, 1, "正确", "right", &mut rng);

        assert_eq!(picked.len(), 2, "应补足 2 个合法干扰项");
        assert!(picked.iter().all(|o| !o.correct));
        let mut pairs: Vec<(&str, &str)> = picked
            .iter()
            .map(|o| (o.text_zh.as_str(), o.text_en.as_str()))
            .collect();
        pairs.sort_unstable();
        assert_eq!(pairs, vec![("乙", "b"), ("甲", "a")], "去重且不得取自身/同义行");
    }

    #[test]
    fn assemble_loads_distractor_pool_once_per_call() {
        // 回归性能修复：6 道题只应触发 1 次候选池 SQL（旧 N+1 实现会触发 6 次）。
        let conn = crate::db::tests::setup_layered_db();
        for i in 0..40_i64 {
            conn.execute(
                "INSERT INTO main.words(german_word, gender, meaning_zh, meaning_en) VALUES(?1,'der',?2,'en')",
                params![format!("W{i}"), format!("中文{i}")],
            )
            .unwrap();
        }
        let sql = format!("{ALL_WORDS_CTE} SELECT w.* FROM v_all_words w ORDER BY w.id LIMIT 6");
        let items = query_items(&conn, Feature::Noun, &sql, None).unwrap();
        assert_eq!(items.len(), 6);

        DISTRACTOR_POOL_SQL_CALLS.store(0, Ordering::Relaxed);
        let db = unsafe { conn.handle() };
        unsafe {
            rusqlite::ffi::sqlite3_trace_v2(
                db,
                rusqlite::ffi::SQLITE_TRACE_STMT as std::os::raw::c_uint,
                Some(count_distractor_pool_sql),
                std::ptr::null_mut(),
            );
        }
        let qs = assemble(Feature::Noun, &conn, items).unwrap();
        unsafe {
            rusqlite::ffi::sqlite3_trace_v2(db, 0, None, std::ptr::null_mut());
        }

        assert_eq!(
            DISTRACTOR_POOL_SQL_CALLS.load(Ordering::Relaxed),
            1,
            "每次 assemble 只应扫一次干扰项候选池"
        );
        assert_eq!(qs.len(), 6);
        for q in &qs {
            assert_eq!(q.options.len(), 3);
            assert_eq!(q.options.iter().filter(|o| o.correct).count(), 1);
            assert!(q.options.iter().any(|o| o.correct
                && o.text_zh == q.item.meaning_zh.clone().unwrap_or_default()));
            assert!(q.options.iter().filter(|o| !o.correct).all(|o| {
                !(o.text_zh == q.item.meaning_zh.clone().unwrap_or_default()
                    && o.text_en == q.item.meaning_en.clone().unwrap_or_default())
            }));
        }
    }

    #[test]
    fn tested_untested_partition_by_history_details() {
        // 阶段31：测试选块口径——“已测试”=历史明细答过，“未测试”=其余
        let conn = crate::db::tests::setup_layered_db();
        conn.execute("INSERT INTO main.users(username,password_hash) VALUES('TU','h')", []).unwrap();
        let uid: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='TU'", [], |r| r.get(0))
            .unwrap();
        for w in ["T1", "T2", "T3"] {
            conn.execute(
                "INSERT INTO main.words(german_word,gender) VALUES(?1,'der')",
                params![w],
            )
            .unwrap();
        }
        let wid: i64 = conn
            .query_row("SELECT id FROM main.words WHERE german_word='T1'", [], |r| r.get(0))
            .unwrap();
        conn.execute(
            "INSERT INTO main.test_records(user_id,feature,question_count,correct_count,accuracy,duration_seconds) VALUES(?1,'noun',1,1,1.0,5)",
            params![uid],
        )
        .unwrap();
        let rid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO main.test_details(record_id,feature,word_id,user_answer,is_correct) VALUES(?1,'noun',?2,'der',1)",
            params![rid, wid],
        )
        .unwrap();
        let sub = tested_sub(Feature::Noun);
        let total: i64 = conn
            .query_row(&format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words"), [], |r| r.get(0))
            .unwrap();
        let tested: i64 = conn
            .query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words w WHERE w.id IN ({sub})"),
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        let untested: i64 = conn
            .query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words w WHERE w.id NOT IN ({sub})"),
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!((tested, untested), (1, total - 1), "已测试=1，未测试=总数-1（阶段29 后 base 含词，动态计数）");
        // feature 隔离：gender 维度从未测过 → tested=0
        let sub_g = tested_sub(Feature::Gender);
        let tested_g: i64 = conn
            .query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words w WHERE w.id IN ({sub_g})"),
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tested_g, 0, "按 feature 隔离：gender 无已测试词");

        // 一键重置（非破坏基线）：写入 cleared_at 晚于该测试记录 → 已测试→0、未测试→全部；历史不删
        conn.execute(
            "INSERT INTO main.test_scope_reset(user_id, feature, cleared_at) VALUES(?1, 'noun', datetime('now','+1 second'))",
            params![uid],
        )
        .unwrap();
        let tested_reset: i64 = conn
            .query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words w WHERE w.id IN ({sub})"),
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        let untested_reset: i64 = conn
            .query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words w WHERE w.id NOT IN ({sub})"),
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tested_reset, 0, "重置基线后已测试→0");
        assert_eq!(untested_reset, total, "重置基线后未测试→全部");
        // 非破坏：test_records/test_details 仍在（仅块口径移动，历史/排行榜保留）
        let recs: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.test_records WHERE user_id = ?1", params![uid], |r| r.get(0))
            .unwrap();
        assert_eq!(recs, 1, "重置不删测试历史");
    }

    /// 选围一键重置的删行口径（与 reset_mode_progress 命令 SQL 一致）：learn 删 learned_words、
    /// listen 删 listen_progress，均按 (user,feature[,mode]) 精确隔离，不误伤其它 feature/mode。
    #[test]
    fn reset_mode_progress_clears_learn_and_listen_only_target_slice() {
        let conn = crate::db::tests::setup_layered_db();
        conn.execute("INSERT INTO main.users(username,password_hash) VALUES('TU','h')", []).unwrap();
        let uid: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='TU'", [], |r| r.get(0))
            .unwrap();
        for w in ["R1", "R2", "R3"] {
            conn.execute("INSERT INTO main.words(german_word,gender) VALUES(?1,'der')", params![w]).unwrap();
        }
        let ids: Vec<i64> = ["R1", "R2", "R3"]
            .iter()
            .map(|w| conn.query_row("SELECT id FROM main.words WHERE german_word=?1", params![*w], |r| r.get::<_, i64>(0)).unwrap())
            .collect();
        // learned：noun 两条 + gender 一条（gender 不应被 noun 重置误删）
        conn.execute("INSERT INTO main.learned_words(user_id,feature,word_id) VALUES(?1,'noun',?2)", params![uid, ids[0]]).unwrap();
        conn.execute("INSERT INTO main.learned_words(user_id,feature,word_id) VALUES(?1,'noun',?2)", params![uid, ids[1]]).unwrap();
        conn.execute("INSERT INTO main.learned_words(user_id,feature,word_id) VALUES(?1,'gender',?2)", params![uid, ids[2]]).unwrap();
        // listen_progress：noun/listen 两条 + noun/dictate 一条（dictate 不应被 listen 重置误删）
        conn.execute("INSERT INTO main.listen_progress(user_id,word_id,feature,mode) VALUES(?1,?2,'noun','listen')", params![uid, ids[0]]).unwrap();
        conn.execute("INSERT INTO main.listen_progress(user_id,word_id,feature,mode) VALUES(?1,?2,'noun','listen')", params![uid, ids[1]]).unwrap();
        conn.execute("INSERT INTO main.listen_progress(user_id,word_id,feature,mode) VALUES(?1,?2,'noun','dictate')", params![uid, ids[2]]).unwrap();

        // learn 重置 noun（复刻命令 SQL）
        conn.execute("DELETE FROM main.learned_words WHERE user_id = ?1 AND feature = ?2", params![uid, "noun"]).unwrap();
        let noun_learned: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.learned_words WHERE user_id=?1 AND feature='noun'", params![uid], |r| r.get(0))
            .unwrap();
        let gender_learned: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.learned_words WHERE user_id=?1 AND feature='gender'", params![uid], |r| r.get(0))
            .unwrap();
        assert_eq!((noun_learned, gender_learned), (0, 1), "learn 重置只清 noun，gender 保留");

        // listen 重置 noun/listen
        conn.execute(
            "DELETE FROM main.listen_progress WHERE user_id = ?1 AND feature = ?2 AND mode = ?3",
            params![uid, "noun", "listen"],
        )
        .unwrap();
        let listen_left: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.listen_progress WHERE user_id=?1 AND feature='noun' AND mode='listen'", params![uid], |r| r.get(0))
            .unwrap();
        let dictate_left: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.listen_progress WHERE user_id=?1 AND feature='noun' AND mode='dictate'", params![uid], |r| r.get(0))
            .unwrap();
        assert_eq!((listen_left, dictate_left), (0, 1), "listen 重置只清 listen，dictate 保留");
    }

    /// 复习一键重置：只清目标 feature 的 srs_plan，不误伤其它 feature 与 srs_graduated。
    #[test]
    fn reset_srs_progress_clears_only_target_feature_plan_keeps_graduated() {
        let conn = crate::db::tests::setup_layered_db();
        conn.execute("INSERT INTO main.users(username,password_hash) VALUES('TU','h')", []).unwrap();
        let uid: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='TU'", [], |r| r.get(0))
            .unwrap();
        for w in ["S1", "S2", "S3"] {
            conn.execute("INSERT INTO main.words(german_word,gender) VALUES(?1,'der')", params![w]).unwrap();
        }
        let ids: Vec<i64> = ["S1", "S2", "S3"]
            .iter()
            .map(|w| conn.query_row("SELECT id FROM main.words WHERE german_word=?1", params![*w], |r| r.get::<_, i64>(0)).unwrap())
            .collect();
        apply_srs(&conn, uid, "noun", ids[0], false).unwrap();
        apply_srs(&conn, uid, "gender", ids[1], false).unwrap();
        conn.execute(
            "INSERT INTO main.srs_graduated(user_id,feature,word_id) VALUES(?1,'noun',?2)",
            params![uid, ids[2]],
        )
        .unwrap();

        reset_srs_progress_core(&conn, "noun", uid).unwrap();

        let noun_plan: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.srs_plan WHERE user_id=?1 AND feature='noun'", params![uid], |r| r.get(0))
            .unwrap();
        let gender_plan: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.srs_plan WHERE user_id=?1 AND feature='gender'", params![uid], |r| r.get(0))
            .unwrap();
        let graduated: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.srs_graduated WHERE user_id=?1", params![uid], |r| r.get(0))
            .unwrap();
        assert_eq!((noun_plan, gender_plan, graduated), (0, 1, 1));
    }

    /// 错题本一键重置：只清目标 (feature,mode) 的 last_wrong，保留 listen_progress 已练行与其它 feature/mode 错题。
    #[test]
    fn reset_mistake_book_clears_last_wrong_only_and_keeps_seen_rows() {
        let conn = crate::db::tests::setup_layered_db();
        conn.execute("INSERT INTO main.users(username,password_hash) VALUES('TU','h')", []).unwrap();
        let uid: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='TU'", [], |r| r.get(0))
            .unwrap();
        conn.execute("INSERT INTO main.words(german_word,gender) VALUES('M1','der')", []).unwrap();
        let wid: i64 = conn
            .query_row("SELECT id FROM main.words WHERE german_word='M1'", [], |r| r.get(0))
            .unwrap();
        let sql = mode_answer_sql();
        conn.execute(sql, params![uid, wid, "noun", "listen", "错选A"]).unwrap();
        conn.execute(sql, params![uid, wid, "noun", "dictate", "错选B"]).unwrap();
        conn.execute(sql, params![uid, wid, "gender", "listen", "错选C"]).unwrap();
        // 同 feature/mode 下再放一条已毕业（last_wrong=''）的已练行，验证台账不被删
        conn.execute(
            "INSERT INTO main.listen_progress(user_id,word_id,feature,mode,last_wrong) VALUES(?1,?2,'noun','listen','')",
            params![uid, wid + 1],
        )
        .unwrap();

        assert!(reset_mistake_book_core(&conn, "noun", "unknown", uid).is_err());
        reset_mistake_book_core(&conn, "noun", "listen", uid).unwrap();

        let wrong_count = |feature: &str, mode: &str| -> i64 {
            conn.query_row(
                "SELECT COUNT(*) FROM main.listen_progress WHERE user_id=?1 AND feature=?2 AND mode=?3 AND last_wrong <> ''",
                params![uid, feature, mode],
                |r| r.get(0),
            )
            .unwrap()
        };
        let seen_rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.listen_progress WHERE user_id=?1 AND feature='noun' AND mode='listen'",
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(seen_rows, 2, "已练/已听过行保留，不删台账");
        assert_eq!(wrong_count("noun", "listen"), 0);
        assert_eq!(wrong_count("noun", "dictate"), 1);
        assert_eq!(wrong_count("gender", "listen"), 1);
    }

    /// 单词审查（阶段51）：audit/audit_voice/audit_write 三本台账记账幂等（错题本按词去重）、
    /// 四块计数口径（与 get_audit_counts 同 SQL）、两本错题可各自单独重置、已审查台账重置只删 audit 行。
    #[test]
    fn audit_ledgers_dedupe_count_and_per_book_reset() {
        let conn = crate::db::tests::setup_layered_db();
        conn.execute("INSERT INTO main.users(username,password_hash) VALUES('TAU','h')", []).unwrap();
        let uid: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='TAU'", [], |r| r.get(0))
            .unwrap();
        let mut ids = Vec::new();
        for w in ["A1", "A2", "A3"] {
            conn.execute("INSERT INTO main.words(german_word,gender) VALUES(?1,'der')", params![w]).unwrap();
            ids.push(conn
                .query_row("SELECT id FROM main.words WHERE german_word=?1", params![w], |r| r.get::<_, i64>(0))
                .unwrap());
        }
        let sql = mode_answer_sql();
        // A1：已审查 + 发音错；A2：已审查 + 书写错；A3：未审查
        conn.execute(sql, params![uid, ids[0], "noun", "audit", ""]).unwrap();
        conn.execute(sql, params![uid, ids[1], "noun", "audit", ""]).unwrap();
        conn.execute(sql, params![uid, ids[0], "noun", "audit_voice", "A1"]).unwrap();
        // 同词重复判错 → PK 幂等，错题本仍只 1 条
        conn.execute(sql, params![uid, ids[0], "noun", "audit_voice", "A1"]).unwrap();
        conn.execute(sql, params![uid, ids[1], "noun", "audit_write", "A2"]).unwrap();

        // 四块计数（与 get_audit_counts 同口径）
        let count = |sub_mode: &str, only_wrong: bool| -> i64 {
            let extra = if only_wrong { " AND p.last_wrong <> ''" } else { "" };
            conn.query_row(
                &format!(
                    "SELECT COUNT(*) FROM main.words w WHERE w.id IN \
                     (SELECT p.word_id FROM main.listen_progress p WHERE p.user_id=?1 AND p.feature='noun' AND p.mode='{sub_mode}'{extra})"
                ),
                params![uid],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!((count("audit", false), count("audit_voice", true), count("audit_write", true)), (2, 1, 1));

        // 发音本单独重置：只清 audit_voice 的 last_wrong，书写本与已审查台账不动
        reset_mistake_book_core(&conn, "noun", "audit_voice", uid).unwrap();
        assert_eq!(count("audit_voice", true), 0);
        assert_eq!((count("audit", false), count("audit_write", true)), (2, 1));

        // 已审查台账重置（与 reset_mode_progress mode='audit' 同 SQL）：只删 audit 行
        conn.execute(
            "DELETE FROM main.listen_progress WHERE user_id = ?1 AND feature = ?2 AND mode = ?3",
            params![uid, "noun", "audit"],
        )
        .unwrap();
        assert_eq!(count("audit", false), 0);
        let write_rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.listen_progress WHERE user_id=?1 AND feature='noun' AND mode='audit_write'",
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(write_rows, 1, "audit 台账重置不误伤错题本行");
    }

    #[test]
    fn tested_untested_source_overlaps_modules() {
        // 阶段35：测试选块二屏可叠加自选模块限定（与学习模式 status × scope 同构）
        let conn = crate::db::tests::setup_layered_db();
        conn.execute("INSERT INTO main.users(username,password_hash) VALUES('TUM','h')", []).unwrap();
        let uid: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='TUM'", [], |r| r.get(0))
            .unwrap();
        // 造词：M1 已测+模块A；M2 未测+模块A；M3 已测+模块B
        for (w, m) in [("M1", "ModA"), ("M2", "ModA"), ("M3", "ModB")] {
            conn.execute(
                "INSERT INTO main.words(german_word,gender,module) VALUES(?1,'der',?2)",
                params![w, m],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO main.test_records(user_id,feature,question_count,correct_count,accuracy,duration_seconds) VALUES(?1,'noun',2,2,1.0,5)",
            params![uid],
        )
        .unwrap();
        let rid = conn.last_insert_rowid();
        for w in ["M1", "M3"] {
            let wid: i64 = conn
                .query_row("SELECT id FROM main.words WHERE german_word=?1", params![w], |r| r.get(0))
                .unwrap();
            conn.execute(
                "INSERT INTO main.test_details(record_id,feature,word_id,user_answer,is_correct) VALUES(?1,'noun',?2,'der',1)",
                params![rid, wid],
            )
            .unwrap();
        }
        let sub = tested_sub(Feature::Noun);
        let count = |op: &str, mods: &[&str]| -> i64 {
            let owned: Vec<String> = mods.iter().map(|s| s.to_string()).collect();
            let frag = if owned.is_empty() { String::new() } else { format!(" AND {}", module_where(&owned)) };
            conn.query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words w WHERE w.id {op} ({sub}){frag}"),
                params![uid],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(count("IN", &["ModA"]), 1, "已测试 × 模块A：仅 M1");
        assert_eq!(count("IN", &["ModB"]), 1, "已测试 × 模块B：仅 M3");
        assert_eq!(count("NOT IN", &["ModA"]), 1, "未测试 × 模块A：仅 M2");
        assert_eq!(count("IN", &[]), 2, "不叠加模块时与旧口径一致：M1+M3");
    }

    /// 造一个管理员 + 一条可写的 base 名词，返回 (uid, base_id)。
    fn seed_base_noun(conn: &Connection, tag: &str, word: &str) -> (i64, i64) {
        conn.execute(
            "INSERT INTO main.users(username, password_hash, is_admin) VALUES(?1,'h',1)",
            params![format!("wm_adm_{tag}")],
        )
        .unwrap();
        let uid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO base.words(german_word, gender, meaning_zh, word_class) VALUES(?1,'der','测试词','noun')",
            params![word],
        )
        .unwrap();
        let id: i64 = conn
            .query_row(
                "SELECT id FROM base.words WHERE german_word=?1",
                params![word],
                |r| r.get(0),
            )
            .unwrap();
        (uid, id)
    }

    #[test]
    fn wm_fetch_row_reads_integer_separable_as_text() {
        // 阶段48：verbs.separable 是 INTEGER(0/1)，旧实现用 get::<Option<String>>
        // 读整数列抛 InvalidColumnType 并被吞成 WORD_NOT_FOUND → 所有动词编辑都报「未找到」。
        let conn = crate::db::tests::setup_writable_layered_db("wm_int_col");
        conn.execute(
            "INSERT INTO main.verbs(german_word, meaning_zh, separable) VALUES('aufsteigen','上升',1)",
            [],
        )
        .unwrap();
        let id: i64 = conn
            .query_row("SELECT id FROM main.verbs WHERE german_word='aufsteigen'", [], |r| r.get(0))
            .unwrap();
        let rows = wm_fetch_row(&conn, "main", "verbs", id).unwrap();
        let sep = rows.iter().find(|(c, _)| c == "separable").unwrap();
        assert_eq!(sep.1.as_deref(), Some("1"), "INTEGER 列应归一为文本");
        let gw = rows.iter().find(|(c, _)| c == "german_word").unwrap();
        assert_eq!(gw.1.as_deref(), Some("aufsteigen"));
        let absent = wm_fetch_row(&conn, "main", "verbs", id + 999_999);
        assert_eq!(absent.unwrap_err(), "WORD_NOT_FOUND");
    }

    #[test]
    fn get_word_fields_uses_sqlite_schema_for_overlay_twin() {
        // 回归：UI 层名 "overlay" 不能当 SQLite schema 用。烘焙高 id 词同时存在于 base/main 时，
        // 合并视图命中 overlay 行；取字段必须走 main，否则 SQL 变成 FROM overlay.words 直接失败。
        let conn = crate::db::tests::setup_writable_layered_db("wm_fields_schema");
        conn.execute(
            "INSERT INTO main.users(username, password_hash, is_admin) VALUES('wm_fields_adm','h',1)",
            [],
        )
        .unwrap();
        let uid = conn.last_insert_rowid();

        let twin_id: i64 = 1_000_777;
        conn.execute(
            "INSERT INTO base.words(id,german_word,gender,meaning_zh,word_class)
             VALUES(?1,'TwinWort','die','底包义','noun')",
            params![twin_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.words(id,german_word,gender,meaning_zh,word_class)
             VALUES(?1,'TwinWort','die','覆盖义','noun')",
            params![twin_id],
        )
        .unwrap();

        assert_eq!(wm_layer_of_conn(&conn, "words", twin_id), "overlay");
        assert_eq!(wm_schema_of_conn(&conn, "words", twin_id), "main");
        // 故意传错的 source 也应被忽略，以物理表为准。
        let rows = get_word_fields_core(&conn, uid, "words", "base", twin_id).unwrap();
        let meaning = rows
            .iter()
            .find(|(c, _)| c == "meaning_zh")
            .and_then(|(_, v)| v.as_deref());
        assert_eq!(meaning, Some("覆盖义"), "双份词必须读到 overlay 副本");

        let base_id: i64 = 1_000_778;
        conn.execute(
            "INSERT INTO base.words(id,german_word,gender,meaning_zh,word_class)
             VALUES(?1,'BaseOnly','der','底包独有意义','noun')",
            params![base_id],
        )
        .unwrap();
        assert_eq!(wm_schema_of_conn(&conn, "words", base_id), "base");
        let rows = get_word_fields_core(&conn, uid, "words", "overlay", base_id).unwrap();
        let meaning = rows
            .iter()
            .find(|(c, _)| c == "meaning_zh")
            .and_then(|(_, v)| v.as_deref());
        assert_eq!(meaning, Some("底包独有意义"), "纯 base 行仍应从 base 读取");
    }

    #[test]
    fn update_word_core_migrates_progress_to_overlay_copy() {
        // 阶段37：编辑 base 词 = 复制副本（新 id≥1M）+ 事务内把用户进度迁到新 id（按 feature 收窄）。
        let conn = crate::db::tests::setup_writable_layered_db("wm_migrate");
        let (uid, base_id) = seed_base_noun(&conn, "mig", "EditWort");
        // 进度：noun/gender 应随副本迁移；同号 verb 行（另一张词表碰巧同 id）不得误伤
        conn.execute(
            "INSERT INTO main.learned_words(user_id, feature, word_id) VALUES(?1,'noun',?2)",
            params![uid, base_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.learned_words(user_id, feature, word_id) VALUES(?1,'verb',?2)",
            params![uid, base_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.mistake_book(user_id, feature, word_id, last_wrong_answer) VALUES(?1,'gender',?2,'falsch')",
            params![uid, base_id],
        )
        .unwrap();
        // 阶段42 审计：复数识别也基于 words，其进度必须一同迁移（曾漏在 wm_features_of 白名单外）
        conn.execute(
            "INSERT INTO main.learned_words(user_id, feature, word_id) VALUES(?1,'plural',?2)",
            params![uid, base_id],
        )
        .unwrap();
        let mut f = std::collections::HashMap::new();
        f.insert("meaning_zh".to_string(), "测试词".to_string());
        update_word_core(&conn, uid, "words", "base", base_id, &f).unwrap();
        let oid: i64 = conn
            .query_row(
                "SELECT overlay_rowid FROM main.word_edits WHERE table_name='words' AND base_rowid=?1 AND tombstone=0",
                params![base_id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(oid >= 1_000_000, "副本应在 overlay ID 段: {oid}");
        let moved = |tbl: &str, feat: &str| -> i64 {
            conn.query_row(
                &format!("SELECT COUNT(*) FROM main.{tbl} WHERE word_id=?1 AND feature='{feat}'"),
                params![oid],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(moved("learned_words", "noun"), 1, "已学进度应迁到副本 id");
        assert_eq!(moved("learned_words", "plural"), 1, "复数识别进度也应迁到副本 id");
        assert_eq!(moved("mistake_book", "gender"), 1, "错题本应迁到副本 id");
        assert_eq!(moved("learned_words", "verb"), 0, "同号 verb 进度不得被迁走");
        let kept: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.learned_words WHERE word_id=?1 AND feature='verb'",
                params![base_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kept, 1);
        let shown: String = conn
            .query_row(
                &format!("{ALL_WORDS_CTE} SELECT meaning_zh FROM v_all_words WHERE german_word='EditWort'"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(shown, "测试词", "合并视图应显示副本内容且仍只有 1 行");
    }

    #[test]
    fn update_word_core_rejects_bad_input_and_rolls_back_on_failure() {
        // 阶段37：冠词/必填校验在事务前拒绝；阶段41 去掉 overlay UNIQUE 后，
        // 改用 BEFORE UPDATE 触发器制造失败，继续验证「副本已建但更新失败」必须整体回滚。
        let conn = crate::db::tests::setup_writable_layered_db("wm_update_guard");
        let (uid, base_id) = seed_base_noun(&conn, "guard", "EditWort");
        let mut bad_gender = std::collections::HashMap::new();
        bad_gender.insert("gender".to_string(), "des".to_string());
        assert_eq!(
            update_word_core(&conn, uid, "words", "base", base_id, &bad_gender).unwrap_err(),
            "INVALID_GENDER"
        );
        let mut blank = std::collections::HashMap::new();
        blank.insert("german_word".to_string(), "   ".to_string());
        assert_eq!(
            update_word_core(&conn, uid, "words", "base", base_id, &blank).unwrap_err(),
            "GERMAN_WORD_REQUIRED"
        );
        // 制造 UPDATE 失败：BEFORE UPDATE 触发器 RAISE(ABORT) → 整段事务回滚
        conn.execute_batch(
            "CREATE TRIGGER wm_fail BEFORE UPDATE ON main.words
             BEGIN SELECT RAISE(ABORT, 'boom'); END;",
        )
        .unwrap();
        let mut clash = std::collections::HashMap::new();
        clash.insert("meaning_zh".to_string(), "覆盖后".to_string());
        let err = update_word_core(&conn, uid, "words", "base", base_id, &clash).unwrap_err();
        assert!(err.starts_with("UPDATE_FAILED"), "err={err}");
        let regs: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.word_edits", [], |r| r.get(0))
            .unwrap();
        assert_eq!(regs, 0, "回滚后不得残留覆盖登记");
        let copies: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.words WHERE german_word='EditWort'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(copies, 0, "回滚后不得残留副本行");
    }

    #[test]
    fn delete_word_core_tombstones_copy_without_reviving_base() {
        // 阶段38：删除编辑副本 = 软删除（墓碑 + 副本行保留），合并视图不可见，但可原样还原。
        let conn = crate::db::tests::setup_writable_layered_db("wm_delete");
        let (uid, base_id) = seed_base_noun(&conn, "del", "EditWort");
        let mut f = std::collections::HashMap::new();
        f.insert("meaning_zh".to_string(), "测试词".to_string());
        update_word_core(&conn, uid, "words", "base", base_id, &f).unwrap();
        let oid: i64 = conn
            .query_row(
                "SELECT overlay_rowid FROM main.word_edits WHERE table_name='words' AND base_rowid=?1",
                params![base_id],
                |r| r.get(0),
            )
            .unwrap();
        delete_word_core(&conn, uid, "words", "overlay", oid).unwrap();
        let visible = |c: &Connection| -> i64 {
            c.query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words WHERE german_word='EditWort'"),
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(visible(&conn), 0, "删除后合并视图不得再出现");
        let copy_rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.words WHERE id=?1", params![oid], |r| r.get(0))
            .unwrap();
        assert_eq!(copy_rows, 0, "副本行已物理删除（回收站靠快照还原）");
        let base_rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM base.words WHERE id=?1", params![base_id], |r| r.get(0))
            .unwrap();
        assert_eq!(base_rows, 1, "不动 base 物理行");

        // 还原：按快照回插副本（原 id），编辑内容不变
        let rec: i64 = conn
            .query_row(
                "SELECT id FROM main.word_edits WHERE table_name='words' AND base_rowid=?1 AND tombstone=1",
                params![base_id],
                |r| r.get(0),
            )
            .unwrap();
        restore_word_core(&conn, uid, rec).unwrap();
        assert_eq!(visible(&conn), 1);
        let shown: String = conn
            .query_row(
                &format!("{ALL_WORDS_CTE} SELECT meaning_zh FROM v_all_words WHERE german_word='EditWort'"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(shown, "测试词", "还原应回到编辑副本而不是 base 原义");

        // 幂等：重复删除同一行不报错
        delete_word_core(&conn, uid, "words", "overlay", oid).unwrap();
        delete_word_core(&conn, uid, "words", "overlay", oid).unwrap();
    }

    #[test]
    fn delete_word_core_base_trashes_copy_and_restores() {
        // 阶段38：直接删「已被编辑过的 base 行」→ 副本快照后下架，还原后回到编辑后的内容。
        let conn = crate::db::tests::setup_writable_layered_db("wm_delete_base");
        let (uid, base_id) = seed_base_noun(&conn, "delbase", "ZweitWort");
        let mut f = std::collections::HashMap::new();
        f.insert("meaning_zh".to_string(), "测试词".to_string());
        update_word_core(&conn, uid, "words", "base", base_id, &f).unwrap();
        let oid: i64 = conn
            .query_row(
                "SELECT overlay_rowid FROM main.word_edits WHERE table_name='words' AND base_rowid=?1",
                params![base_id],
                |r| r.get(0),
            )
            .unwrap();
        delete_word_core(&conn, uid, "words", "base", base_id).unwrap();
        let count_visible = |c: &Connection| -> i64 {
            c.query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words WHERE german_word='ZweitWort'"),
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(count_visible(&conn), 0);
        let copy_rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.words WHERE id=?1", params![oid], |r| r.get(0))
            .unwrap();
        assert_eq!(copy_rows, 0, "副本行已下架（快照在回收站里）");
        // 已删除的 base 行不允许再编辑（否则会撞 UNIQUE 或把删除状态改成可见）
        assert_eq!(
            update_word_core(&conn, uid, "words", "base", base_id, &f).unwrap_err(),
            "WORD_DELETED"
        );
        let rec: i64 = conn
            .query_row(
                "SELECT id FROM main.word_edits WHERE table_name='words' AND base_rowid=?1 AND tombstone=1",
                params![base_id],
                |r| r.get(0),
            )
            .unwrap();
        restore_word_core(&conn, uid, rec).unwrap();
        assert_eq!(count_visible(&conn), 1);
        // 幂等：重复删同一条 base 行不应报错
        delete_word_core(&conn, uid, "words", "base", base_id).unwrap();
        delete_word_core(&conn, uid, "words", "base", base_id).unwrap();
    }

    #[test]
    fn soft_delete_base_without_copy_restores_original() {
        // base 行从未编辑就删除：无副本，还原 = 删掉墓碑记录，base 原行重新可见。
        let conn = crate::db::tests::setup_writable_layered_db("wm_delete_plain");
        let (uid, base_id) = seed_base_noun(&conn, "plain", "PlainWort");
        delete_word_core(&conn, uid, "words", "base", base_id).unwrap();
        let visible = |c: &Connection| -> i64 {
            c.query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words WHERE german_word='PlainWort'"),
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(visible(&conn), 0);
        let items = list_deleted_words_core(&conn, uid).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].german_word, "PlainWort");
        assert!(!items[0].purgeable, "base 行的墓碑不可彻底删除");
        assert_eq!(items[0].source, "base");
        // base 物理行删不掉 → 彻底删除必须被拒
        assert_eq!(
            purge_deleted_word_core(&conn, uid, items[0].record_id).unwrap_err(),
            "PURGE_NOT_ALLOWED"
        );
        restore_word_core(&conn, uid, items[0].record_id).unwrap();
        assert_eq!(visible(&conn), 1);
    }

    #[test]
    fn update_word_core_rejects_duplicate_spelling() {
        let conn = crate::db::tests::setup_writable_layered_db("wm_edit_dup");
        let (uid, a_id) = seed_base_noun(&conn, "editdup_a", "WordA");
        seed_base_noun(&conn, "editdup_b", "WordB");

        let mut dup = std::collections::HashMap::new();
        dup.insert("german_word".to_string(), "WordB".to_string());
        assert_eq!(
            update_word_core(&conn, uid, "words", "base", a_id, &dup).unwrap_err(),
            "DUPLICATE_WORD"
        );

        let mut fresh = std::collections::HashMap::new();
        fresh.insert("german_word".to_string(), "WordC".to_string());
        update_word_core(&conn, uid, "words", "base", a_id, &fresh).unwrap();
    }

    #[test]
    fn baked_high_id_base_row_uses_physical_layer() {
        // 发布底包把 overlay 行按原 id 烘进 base；干净 overlay 下这些高 id 行仍属于 base。
        let conn = crate::db::tests::setup_writable_layered_db("wm_baked_layer");
        conn.execute(
            "INSERT INTO main.users(username, password_hash, is_admin) VALUES('wm_baked_adm','h',1)",
            [],
        )
        .unwrap();
        let uid: i64 = conn.last_insert_rowid();

        let del_id: i64 = 1_000_901;
        conn.execute(
            "INSERT INTO base.words(id,german_word,gender,meaning_zh,word_class)
             VALUES(?1,'BakedDel','der','测试词','noun')",
            params![del_id],
        )
        .unwrap();
        assert_eq!(wm_layer_of_conn(&conn, "words", del_id), "base");
        // 即使客户端按旧逻辑误传 overlay，也必须写入 base 墓碑而不是静默成功。
        delete_word_core(&conn, uid, "words", "overlay", del_id).unwrap();
        let tomb: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.word_edits
                 WHERE table_name='words' AND base_rowid=?1 AND tombstone=1",
                params![del_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tomb, 1);
        let visible: i64 = conn
            .query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words WHERE id=?1"),
                params![del_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(visible, 0);

        let edit_id: i64 = 1_000_902;
        conn.execute(
            "INSERT INTO base.words(id,german_word,gender,meaning_zh,word_class)
             VALUES(?1,'BakedEdit','die','测试词','noun')",
            params![edit_id],
        )
        .unwrap();
        let mut fields = std::collections::HashMap::new();
        fields.insert("meaning_zh".to_string(), "测试词".to_string());
        update_word_core(&conn, uid, "words", "overlay", edit_id, &fields).unwrap();
        let copy: Option<i64> = conn
            .query_row(
                "SELECT overlay_rowid FROM main.word_edits
                 WHERE table_name='words' AND base_rowid=?1 AND tombstone=0",
                params![edit_id],
                |r| r.get(0),
            )
            .optional()
            .unwrap();
        assert!(copy.unwrap_or(0) > 0, "高 id base 行应复制为 overlay 副本后再编辑");
    }

    #[test]
    fn purge_baked_overlay_tombstone_is_rejected() {
        // 阶段47：烘焙底包里的同 id 副本靠墓碑遮挡，purge 不得删墓碑把词放回来。
        let conn = crate::db::tests::setup_writable_layered_db("wm_purge_baked");
        let (uid, _) = seed_base_noun(&conn, "purgebaked", "AnchorWort");
        let baked_id: i64 = 1_000_888;
        conn.execute(
            "INSERT INTO base.words(id,german_word,gender,meaning_zh,module) VALUES(?1,'BakedPurge','die','烘焙词','baked')",
            params![baked_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.words(id,german_word,gender,meaning_zh,module) VALUES(?1,'BakedPurge','die','烘焙词','baked')",
            params![baked_id],
        )
        .unwrap();
        delete_word_core(&conn, uid, "words", "overlay", baked_id).unwrap();
        let items = list_deleted_words_core(&conn, uid).unwrap();
        let item = items.iter().find(|x| x.id == baked_id).unwrap();
        assert!(!item.purgeable, "base 有同 id 烘焙副本时不可彻底删除");
        assert_eq!(
            purge_deleted_word_core(&conn, uid, item.record_id).unwrap_err(),
            "PURGE_NOT_ALLOWED"
        );
        let visible: i64 = conn
            .query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words WHERE german_word='BakedPurge'"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(visible, 0, "purge 被拒后词仍不可见");
    }

    #[test]
    fn purge_removes_overlay_word_physically() {
        // 纯 overlay 增量词：删除→回收站→还原→再删→彻底删除，行与墓碑都应消失。
        let conn = crate::db::tests::setup_writable_layered_db("wm_purge");
        let (uid, _) = seed_base_noun(&conn, "purge", "AnkerWort");
        let mut f = std::collections::HashMap::new();
        f.insert("german_word".to_string(), "SoftWort".to_string());
        f.insert("gender".to_string(), "der".to_string());
        f.insert("meaning_zh".to_string(), "测试词".to_string());
        let added = add_word_core(&conn, uid, "words", &f).unwrap();
        delete_word_core(&conn, uid, "words", "overlay", added.id).unwrap();
        let items = list_deleted_words_core(&conn, uid).unwrap();
        assert_eq!(items.len(), 1);
        assert!(items[0].purgeable, "纯增量词可在回收站彻底删除");
        assert_eq!(items[0].id, added.id);
        assert_eq!(items[0].source, "overlay");

        // 还原 -> 再删 -> 彻底删除
        let rec = items[0].record_id;
        restore_word_core(&conn, uid, rec).unwrap();
        delete_word_core(&conn, uid, "words", "overlay", added.id).unwrap();
        let rec2: i64 = conn
            .query_row(
                "SELECT id FROM main.word_edits WHERE table_name='words' AND base_rowid=?1 AND tombstone=1",
                params![-added.id],
                |r| r.get(0),
            )
            .unwrap();
        purge_deleted_word_core(&conn, uid, rec2).unwrap();
        let row: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.words WHERE id=?1", params![added.id], |r| r.get(0))
            .unwrap();
        assert_eq!(row, 0, "彻底删除应移除物理行");
        let tomb: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.word_edits WHERE table_name='words' AND overlay_rowid=?1",
                params![added.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tomb, 0, "墓碑记录一并清理");
        assert!(list_deleted_words_core(&conn, uid).unwrap().is_empty());
    }

    #[test]
    fn restore_rejects_duplicate_visible_word() {
        // 删除后重新录入同名单词时，还原必须拒绝，否则合并视图会出现两行同词。
        let conn = crate::db::tests::setup_writable_layered_db("wm_restore_dup");
        let (uid, _) = seed_base_noun(&conn, "dup", "AnkerWort2");
        let mut f = std::collections::HashMap::new();
        f.insert("german_word".to_string(), "DupWort".to_string());
        f.insert("gender".to_string(), "die".to_string());
        f.insert("meaning_zh".to_string(), "测试词".to_string());
        let added = add_word_core(&conn, uid, "words", &f).unwrap();
        delete_word_core(&conn, uid, "words", "overlay", added.id).unwrap();
        // 合并视图已看不见旧词，同名单词可以重新录入
        let again = add_word_core(&conn, uid, "words", &f).unwrap();
        assert_ne!(again.id, added.id);
        let rec: i64 = conn
            .query_row(
                "SELECT id FROM main.word_edits WHERE table_name='words' AND base_rowid=?1 AND tombstone=1",
                params![-added.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(restore_word_core(&conn, uid, rec).unwrap_err(), "DUPLICATE_WORD");
    }

    #[test]
    fn search_words_sql_is_valid_and_finds_row() {
        // 阶段31 回归：检索 SQL 曾误插重复 `?1`（LIKE '%'||?1||'%' ?1）导致 syntax error（检索 zeit 报错）。
        // 覆盖四表 × LIKE/精确两种模式：prepare 必须通过，且能命中插入词。
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.words(german_word, gender, meaning_zh) VALUES('Zeit','die','时间')",
            [],
        )
        .unwrap();
        let cases = [
            (Feature::Gender, ", gender", true),
            (Feature::Verb, "", false),
            (Feature::Adjective, "", false),
            (Feature::Special, ", word_class", false),
        ];
        for (feat, extra, expect_hit) in cases {
            for exact in [false, true] {
                let sql = wm_search_sql(feat, "words", extra, exact);
                let mut stmt = conn
                    .prepare(&sql)
                    .unwrap_or_else(|e| panic!("prepare 失败 exact={exact}: {e}"));
                let n = stmt
                    .query_map(params!["Zeit", 50, 0], |r| r.get::<_, String>(1))
                    .unwrap()
                    .filter_map(|x| x.ok())
                    .filter(|w| w == "Zeit")
                    .count();
                if expect_hit {
                    assert_eq!(n, 1, "words 表应检索到 Zeit（exact={exact}）");
                } else {
                    assert_eq!(n, 0, "非 words 表不含 Zeit");
                }
            }
        }
    }

    #[test]
    fn word_table_counts_cover_merged_views() {
        // 饼图总览回归：四表计数走合并 CTE（base⊕overlay）,overlay 新词必须计入且不影响其他表。
        let conn = crate::db::tests::setup_layered_db();
        let c1 = word_table_counts_of(&conn).unwrap();
        assert!(c1.total > 0, "底库非空");
        conn.execute(
            "INSERT INTO main.adjectives(german_word, meaning_zh) VALUES('quarkneu','夸克新的')",
            [],
        )
        .unwrap();
        let c2 = word_table_counts_of(&conn).unwrap();
        assert_eq!(c2.adjectives, c1.adjectives + 1, "overlay 新形容词应计入合并视图");
        assert_eq!(c2.words, c1.words);
        assert_eq!(c2.total, c1.total + 1, "合计同步增长");
        // plural 是 words 的真子集（只统计有复数词形的名词），且不参与合计（否则同源词双计）
        assert!(c2.plural > 0 && c2.plural < c2.words, "plural 应为 words 子集: {} vs {}", c2.plural, c2.words);
        assert_eq!(c2.plural, c1.plural, "无复数词形的 overlay 词不影响 plural 计数");
    }

    #[test]
    fn word_map_search_hits_all_three_fields_and_tables() {
        // 真实库检索回归：词形/中文义/英文义任一 LIKE 命中;gender/noun 同源只返一份 words。
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.words(german_word, gender, meaning_zh, meaning_en) VALUES('quarkzeit','die','夸克时间','quarktime')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.verbs(german_word, meaning_zh, meaning_en) VALUES('quarkarbeiten','夸克工作','to quarkwork')",
            [],
        )
        .unwrap();
        let hits = word_map_search_items(&conn, "quarkzeit").unwrap();
        assert_eq!(hits.len(), 4, "四表各一份命中集（words 即 gender/noun 同源）");
        let table = |name: &str| hits.iter().find(|h| h.table == name).unwrap().ids.len();
        assert_eq!(table("words"), 1, "德文词形命中");
        assert_eq!(table("verbs"), 0);
        // 中文含义命中（跨字段）;仅取本轮插入行,底库同义行由 >=1 容错
        let zh = word_map_search_items(&conn, "夸克工作").unwrap();
        assert_eq!(zh.iter().find(|h| h.table == "verbs").unwrap().ids.len(), 1, "中文义命中动词");
        assert_eq!(zh.iter().find(|h| h.table == "words").unwrap().ids.len(), 0);
        // 英文含义命中
        let en = word_map_search_items(&conn, "quarktime").unwrap();
        assert_eq!(en.iter().find(|h| h.table == "words").unwrap().ids.len(), 1, "英文义命中名词表");
    }

    #[test]
    fn batch_delete_words_core_partial_missing_and_progress_cleanup() {
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username,password_hash,is_admin) VALUES('BADMIN','h',1)",
            [],
        )
        .unwrap();
        let uid: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='BADMIN'", [], |r| r.get(0))
            .unwrap();

        let mut next_overlay_id = 1_000_001_i64;
        let mut insert_overlay = |name: &str| -> i64 {
            let id = next_overlay_id;
            next_overlay_id += 1;
            conn.execute(
                "INSERT INTO main.special_words(id,german_word,word_class) VALUES(?1,?2,'adverb')",
                params![id, name],
            )
            .unwrap();
            id
        };
        let sohn = insert_overlay("Sohn");
        let vater = insert_overlay("Vater");
        let zwill1 = insert_overlay("Zwill");
        let zwill2 = insert_overlay("Zwill");
        conn.execute(
            "INSERT INTO base.special_words(id,german_word,word_class) VALUES(5001,'BasisWort','adverb')",
            [],
        )
        .unwrap();

        for id in [sohn, vater] {
            conn.execute(
                "INSERT INTO main.learned_words(user_id,feature,word_id) VALUES(?1,'special',?2)",
                params![uid, id],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO main.srs_plan(user_id,feature,word_id,stage,next_due,updated_at) VALUES(?1,'special',?2,0,0,0)",
                params![uid, id],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO main.srs_graduated(user_id,feature,word_id) VALUES(?1,'special',?2)",
                params![uid, id],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO main.mistake_book(user_id,feature,word_id) VALUES(?1,'special',?2)",
                params![uid, id],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO main.listen_progress(user_id,word_id,feature,mode) VALUES(?1,?2,'special','dictate')",
                params![uid, id],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO main.test_records(user_id,feature,question_count,correct_count,accuracy,duration_seconds,duration_ms) VALUES(?1,'special',1,1,1.0,1,1)",
            params![uid],
        )
        .unwrap();
        let rid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO main.test_details(record_id,feature,word_id,is_correct) VALUES(?1,'special',?2,1)",
            params![rid, sohn],
        )
        .unwrap();

        let (result, keys) = batch_delete_words_core(
            &conn,
            uid,
            Feature::Special,
            vec!["Sohn".into(), "Vater".into(), "Zwill".into(), "Fehlt".into(), "Sohn".into(), "BasisWort".into()],
        )
        .unwrap();

        assert_eq!(result.deleted, vec!["Sohn", "Vater", "Zwill", "BasisWort"], "去重保序且全部命中");
        assert_eq!(result.missing, vec!["Fehlt"], "未找到的词单列");
        assert_eq!(result.audio_cleared, 0, "core 不碰文件系统");
        assert_eq!(
            keys,
            vec![
                format!("special_{sohn}"),
                format!("special_{vater}"),
                format!("special_{zwill1}"),
                format!("special_{zwill2}"),
                "special_5001".to_string(),
            ],
            "同拼写多条记录都要删"
        );
        assert!(result.progress_cleared >= 11, "6 类进度 × 2 词应清掉 11+ 行");

        let left: i64 = conn
            .query_row(
                &format!(
                    "SELECT COUNT(*) FROM main.special_words WHERE id IN ({sohn},{vater},{zwill1},{zwill2})"
                ),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 0, "overlay 行物理删除");
        let tombstones: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.word_edits WHERE table_name='special_words' AND tombstone=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tombstones, 5, "4 个 overlay 行 + 1 个 base 墓碑都进回收站");

        let base_left: i64 = conn
            .query_row("SELECT COUNT(*) FROM base.special_words WHERE id=5001", [], |r| r.get(0))
            .unwrap();
        assert_eq!(base_left, 1, "base 原行不改写");
        let visible: i64 = conn
            .query_row(
                &format!("{ALL_SPECIAL_CTE} SELECT COUNT(*) FROM v_all_special_words WHERE german_word='BasisWort'"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(visible, 0);

        for tbl in [
            "learned_words",
            "srs_plan",
            "srs_graduated",
            "mistake_book",
            "listen_progress",
        ] {
            let n: i64 = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM main.{tbl} WHERE user_id=?1 AND word_id IN ({sohn},{vater})"),
                    params![uid],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 0, "{tbl} 进度应清空");
        }
        let details: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.test_details WHERE word_id=?1", params![sohn], |r| r.get(0))
            .unwrap();
        assert_eq!(details, 0, "测试明细应清空");
    }

    #[test]
    fn batch_delete_words_core_requires_admin_and_single_feature() {
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username,password_hash,is_admin) VALUES('BADMIN2','h',1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.users(username,password_hash,is_admin) VALUES('BUSER','h',0)",
            [],
        )
        .unwrap();
        let admin: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='BADMIN2'", [], |r| r.get(0))
            .unwrap();
        let normal: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='BUSER'", [], |r| r.get(0))
            .unwrap();

        assert_eq!(
            batch_delete_words_core(&conn, normal, Feature::Noun, vec!["任意".into()]).unwrap_err(),
            "FORBIDDEN"
        );
        assert_eq!(
            batch_delete_words_core(&conn, admin, Feature::Plural, vec!["任意".into()]).unwrap_err(),
            "INVALID_TABLE",
            "gender/plural 与名词同源，批量删除不开放"
        );
    }

    #[test]
    fn export_words_core_filters_selected_modules() {
        let conn = crate::db::tests::setup_layered_db();
        for (id, word, module) in [
            (1_000_100_i64, "A1Wort", "a1-lesson-1"),
            (1_000_101_i64, "A2Wort", "a2-lesson-1"),
            (1_000_102_i64, "A1Wort2", "a1-lesson-2"),
            (1_000_103_i64, "NoModuleWort", ""),
        ] {
            conn.execute(
                "INSERT INTO main.special_words(id,german_word,module,word_class) VALUES(?1,?2,?3,'adverb')",
                params![id, word, module],
            )
            .unwrap();
        }

        let (all_json, all_count) =
            export_words_core(&conn, Feature::Special, None, None, false).unwrap();
        let all: std::collections::BTreeMap<i64, String> =
            serde_json::from_str(&all_json).unwrap();
        assert_eq!(all_count, all.len() as i64);
        for w in ["A1Wort", "A2Wort", "A1Wort2", "NoModuleWort"] {
            assert!(all.values().any(|v| v == w), "全量导出应含 {w}");
        }

        let (some_json, some_count) = export_words_core(
            &conn,
            Feature::Special,
            Some(vec!["a1-lesson-1".into(), "a2-lesson-1".into()]),
            None,
            false,
        )
        .unwrap();
        let some: std::collections::BTreeMap<i64, String> =
            serde_json::from_str(&some_json).unwrap();
        assert_eq!(some_count, 2, "多选模块只导出命中词");
        let values: Vec<&str> = some.values().map(|s| s.as_str()).collect();
        assert!(values.contains(&"A1Wort") && values.contains(&"A2Wort"));
        assert!(!values.contains(&"A1Wort2") && !values.contains(&"NoModuleWort"));

        let (empty_json, empty_count) =
            export_words_core(&conn, Feature::Special, Some(vec![]), None, false).unwrap();
        // 审计修复·中危4 统一口径：Some(空列表)=用户未选任何模块 → 恒不匹配（与计数路一致），
        // 不再等同 None 的全量导出。
        assert_eq!(empty_count, 0, "空数组=未选范围，恒不匹配");
        assert!(empty_json.is_empty() || empty_json == "{}");
    }

    #[test]
    fn export_words_cross_table_keeps_overlapping_ids() {
        let conn = crate::db::tests::setup_layered_db();
        let (main_id, sub_id): (String, String) = conn
            .query_row(
                "SELECT main_id, id FROM main.scene_sub ORDER BY sort_order LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO main.words(id,german_word,gender,word_class) VALUES(100011,'Kreuznomen','das','noun')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.special_words(id,german_word,word_class) VALUES(100011,'Kreuzspecial','adverb')",
            [],
        )
        .unwrap();
        for t in ["words", "special_words"] {
            conn.execute(
                "INSERT INTO main.word_scene(table_name,row_id,main_id,sub_id,source) VALUES(?1,100011,?2,?3,'manual')",
                params![t, main_id, sub_id],
            )
            .unwrap();
        }
        let (json, count) = export_words_core(
            &conn,
            Feature::Noun,
            None,
            Some(vec![sub_id.clone()]),
            true,
        )
        .unwrap();
        let map: std::collections::BTreeMap<String, String> = serde_json::from_str(&json).unwrap();
        assert_eq!(count, 2, "跨表导出不得因同 id 覆盖丢词");
        assert_eq!(map.get("words:100011").map(|s| s.as_str()), Some("Kreuznomen"));
        assert_eq!(map.get("special_words:100011").map(|s| s.as_str()), Some("Kreuzspecial"));

        let (json2, count2) =
            export_words_core(&conn, Feature::Noun, None, Some(vec![sub_id]), false).unwrap();
        let map2: std::collections::BTreeMap<String, String> = serde_json::from_str(&json2).unwrap();
        assert_eq!(count2, 1, "关闭跨表仍只导当前功能单表");
        assert_eq!(map2.get("100011").map(|s| s.as_str()), Some("Kreuznomen"));
    }

    #[test]
    fn reset_test_scope_same_second_boundary() {
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(id,username,password_hash,is_admin) VALUES(7,'scopeu','h',0)",
            [],
        )
        .unwrap();
        // 两条记录强制同一秒 created_at：重置发生在两者之间
        conn.execute(
            "INSERT INTO main.test_records(id,user_id,feature,question_count,correct_count,accuracy,duration_seconds,created_at) \
             VALUES(100,7,'noun',1,1,1.0,1,'2026-01-01 10:00:00')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.test_details(record_id,feature,word_id,is_correct) VALUES(100,'noun',700001,1)",
            [],
        )
        .unwrap();
        reset_test_scope_core(&conn, Feature::Noun, 7).unwrap();
        // 重置后同秒新增的作答
        conn.execute(
            "INSERT INTO main.test_records(id,user_id,feature,question_count,correct_count,accuracy,duration_seconds,created_at) \
             VALUES(101,7,'noun',1,0,0.0,1,'2026-01-01 10:00:00')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.test_details(record_id,feature,word_id,is_correct) VALUES(101,'noun',700002,0)",
            [],
        )
        .unwrap();
        let baseline: (String, i64) = conn
            .query_row(
                "SELECT cleared_at, cleared_record_id FROM main.test_scope_reset WHERE user_id=7 AND feature='noun'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(baseline.1, 100, "基线应记录重置瞬间最大 test_records.id");

        let sub = tested_sub(Feature::Noun);
        let sql = format!(
            "SELECT DISTINCT d.word_id FROM main.test_details d JOIN main.test_records r ON r.id=d.record_id \
             WHERE r.user_id=?1 AND d.feature='noun' AND d.word_id IN ({sub}) ORDER BY d.word_id"
        );
        let ids: Vec<i64> = conn
            .prepare(&sql)
            .unwrap()
            .query_map(params![7], |r| r.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(ids, vec![700002], "同秒重置前的记录不计入，重置后的记录计入");
    }

    #[test]
    fn add_word_core_rolls_back_when_scene_match_fails() {
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username,password_hash,is_admin) VALUES('admrb','h',1)",
            [],
        )
        .unwrap();
        let adm: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='admrb'", [], |r| r.get(0))
            .unwrap();
        let mut f = std::collections::HashMap::new();
        f.insert("german_word".to_string(), "Unmatchbarxyz".to_string());
        f.insert("gender".to_string(), "das".to_string());
        f.insert("meaning_zh".to_string(), "无场景".to_string());
        let err = add_word_core(&conn, adm, "words", &f).unwrap_err();
        assert!(err.starts_with("AUTO_SCENE_FAILED"), "无场景命中应报错: {err}");
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.words WHERE german_word='Unmatchbarxyz'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 0, "场景匹配失败时新词必须回滚，不得留下孤儿词");
    }

    #[test]
    fn delete_word_core_clears_progress_like_batch_delete() {
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username,password_hash,is_admin) VALUES('admclr','h',1)",
            [],
        )
        .unwrap();
        let uid: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='admclr'", [], |r| r.get(0))
            .unwrap();
        let id = 1_000_901_i64;
        conn.execute(
            "INSERT INTO main.words(id,german_word,gender,word_class) VALUES(?1,'ClearWort','das','noun')",
            params![id],
        )
        .unwrap();
        for tbl in ["learned_words", "srs_graduated"] {
            conn.execute(
                &format!("INSERT INTO main.{tbl}(user_id, word_id, feature) VALUES(?1, ?2, 'noun')"),
                params![uid, id],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO main.srs_plan(user_id, word_id, feature, next_due, updated_at) VALUES(?1, ?2, 'noun', 0, 0)",
            params![uid, id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.listen_progress(user_id, word_id, feature, mode, last_wrong) VALUES(?1, ?2, 'noun', 'learn', '错答')",
            params![uid, id],
        )
        .unwrap();
        delete_word_core(&conn, uid, "words", "overlay", id).unwrap();
        for tbl in ["learned_words", "srs_plan", "srs_graduated", "listen_progress"] {
            let n: i64 = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM main.{tbl} WHERE user_id=?1 AND word_id=?2"),
                    params![uid, id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 0, "单条删除应清掉 {tbl} 的该词进度");
        }
    }

    #[test]
    fn list_mistake_words_matches_mode_and_feature_scope() {
        let conn = crate::db::tests::setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username,password_hash,is_admin) VALUES('mkuser','h',0)",
            [],
        )
        .unwrap();
        let uid: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='mkuser'", [], |r| r.get(0))
            .unwrap();
        conn.execute(
            "INSERT INTO main.words(id,german_word,gender,word_class,meaning_zh) VALUES(1000901,'FehlWort','das','noun','错词')",
            [],
        )
        .unwrap();
        // 同模式仅当前错进入清单；已毕业(last_wrong='')与其它模式不计
        for (mode, wrong) in [
            ("listen", "错选A"),
            ("dictate", ""),
            ("learn", "错选B"),
        ] {
            conn.execute(
                "INSERT INTO main.listen_progress(user_id,word_id,feature,mode,last_wrong) VALUES(?1,1000901,'noun',?2,?3)",
                params![uid, mode, wrong],
            )
            .unwrap();
        }
        let listen = list_mistake_words_core(&conn, Feature::Noun, "listen", uid).unwrap();
        assert_eq!(listen.len(), 1);
        assert_eq!(listen[0].german_word, "FehlWort");
        assert_eq!(listen[0].last_wrong, "错选A");
        assert_eq!(listen[0].meaning_zh.as_deref(), Some("错词"));
        let dictate = list_mistake_words_core(&conn, Feature::Noun, "dictate", uid).unwrap();
        assert!(dictate.is_empty(), "答对清错标记后不进错题清单");
        let learn = list_mistake_words_core(&conn, Feature::Noun, "learn", uid).unwrap();
        assert_eq!(learn[0].last_wrong, "错选B");
        assert!(list_mistake_words_core(&conn, Feature::Verb, "listen", uid).unwrap().is_empty());
        assert_eq!(list_mistake_words_core(&conn, Feature::Noun, "bogus", uid).unwrap_err(), "INVALID_MODE");
    }
}
