//! 分级考试（CEFR A1–C1）：按级别从四张合并词表随机组 5 大题 75 题（满分 100），
//! 全卷单词互不重复；交卷由后端独立判分，写 exam 专属记录，并把错题按「功能+模式」
//! 同步进现有错题本（listen_progress），不污染正式测试榜与「已测试」练习口径。

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::commands::{
    assemble, cte, mode_answer_sql, plural_word_of, query_items, shuffle, view, Xor,
};
use crate::db::DbState;
use crate::models::{ContentItem, Feature, QuizOption};

/// 推荐完成时长（30 分钟）；倒计时归零自动交卷。
pub const RECOMMENDED_SECONDS: i64 = 30 * 60;
pub const EXAM_LEVELS: [&str; 5] = ["A1", "A2", "B1", "B2", "C1"];
pub const EXAM_QUESTION_COUNT: usize = 75;
pub const EXAM_MAX_SCORE: i32 = 100;

// ============ 前后端数据结构 ============

/// 一道分级考试题。听力/听写题的 item 已抹掉音标（防盲听提示），听写另抹掉释义。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExamQuestion {
    /// 全卷序号 1..75
    pub index: i32,
    /// 大题号 1..5
    pub section: i32,
    pub section_key: &'static str,
    /// 错题本归属功能：gender / plural / noun / verb / adjective / special
    pub feature: &'static str,
    /// 物理词表名：words / verbs / adjectives / special_words
    pub table_name: &'static str,
    pub word_id: i64,
    pub german_word: String,
    pub item: ContentItem,
    pub options: Vec<QuizOption>,
    pub points: i32,
}

/// 前端提交的单题作答。后端按词库重新判分，不信任前端 is_correct。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExamAnswerDto {
    pub section_key: String,
    pub feature: String,
    pub table_name: String,
    pub word_id: i64,
    pub user_answer: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementExamConfig {
    pub recommended_seconds: i64,
    pub levels: Vec<&'static str>,
    pub question_count: i32,
    pub max_score: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementExamDetail {
    pub id: i64,
    pub record_id: i64,
    pub section_key: String,
    pub feature: String,
    pub table_name: String,
    pub word_id: i64,
    pub german_word: String,
    pub meaning_zh: Option<String>,
    pub correct_answer: String,
    pub user_answer: String,
    pub points: i32,
    pub earned: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementExamRecord {
    pub id: i64,
    pub user_id: i64,
    pub level: String,
    pub score: i32,
    pub max_score: i32,
    pub question_count: i32,
    pub correct_count: i32,
    pub grade: String,
    pub duration_seconds: i64,
    pub timed_out: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementExamResult {
    pub record_id: i64,
    pub level: String,
    pub score: i32,
    pub max_score: i32,
    pub grade: String,
    pub question_count: i32,
    pub correct_count: i32,
    pub duration_seconds: i64,
    pub timed_out: bool,
    pub created_at: String,
    pub details: Vec<PlacementExamDetail>,
}

// ============ 级别过滤与候选池 ============

fn valid_level(level: &str) -> Result<&'static str, String> {
    let upper = level.trim().to_ascii_uppercase();
    EXAM_LEVELS
        .iter()
        .copied()
        .find(|l| *l == upper)
        .ok_or_else(|| "INVALID_EXAM_LEVEL".to_string())
}

/// 与前端 `wordLevel` 同口径：级别 token 两侧必须是非字母数字边界。
fn module_in_level(module: Option<&str>, level: &str) -> bool {
    let s = module.unwrap_or("").to_ascii_lowercase();
    let k = level.to_ascii_lowercase();
    let bytes = s.as_bytes();
    let kb = k.as_bytes();
    if bytes.len() < kb.len() {
        return false;
    }
    for i in 0..=bytes.len() - kb.len() {
        if &bytes[i..i + kb.len()] == kb {
            let before_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let after = i + kb.len();
            let after_ok = after == bytes.len() || !bytes[after].is_ascii_alphanumeric();
            if before_ok && after_ok {
                return true;
            }
        }
    }
    false
}

#[derive(Clone)]
struct Candidate {
    key: (String, i64),
    table_name: &'static str,
    natural_feature: &'static str,
    item: ContentItem,
    plural_word: Option<String>,
}

struct LevelPools {
    nouns: Vec<Candidate>,
    verbs: Vec<Candidate>,
    adjectives: Vec<Candidate>,
    specials: Vec<Candidate>,
}

fn load_pool(conn: &Connection, f: Feature, level: &str) -> Result<Vec<Candidate>, String> {
    let table_name = match f {
        Feature::Gender | Feature::Noun | Feature::Plural => "words",
        Feature::Verb => "verbs",
        Feature::Adjective => "adjectives",
        Feature::Special => "special_words",
    };
    let natural = match f {
        Feature::Gender | Feature::Noun | Feature::Plural => "noun",
        Feature::Verb => "verb",
        Feature::Adjective => "adjective",
        Feature::Special => "special",
    };
    // 级别 token 是大小写不敏感的子串，LIKE 只是超集预筛；精确边界由 module_in_level 判定。
    let sql = format!(
        "{} SELECT w.* FROM {} w WHERE LOWER(COALESCE(w.module, '')) LIKE '%{}%'",
        cte(f),
        view(f),
        level.to_ascii_lowercase()
    );
    let rows = query_items(conn, f, &sql, None)?;
    let mut out = Vec::with_capacity(rows.len());
    for mut item in rows {
        if !module_in_level(item.module.as_deref(), level) {
            continue;
        }
        // 与 v_all_plural 同口径：过滤无复数词形的名词
        let plural_word = if f == Feature::Gender || f == Feature::Noun {
            let raw = item
                .sections
                .iter()
                .find(|s| s.group == "number")
                .and_then(|s| s.entries.iter().find(|e| e.key == "plural_format"))
                .map(|e| e.value.trim())
                .unwrap_or("");
            if matches!(raw, "" | "-" | "—" | "–" | "−") {
                None
            } else {
                plural_word_of(&item)
            }
        } else {
            None
        };
        // 题干展示不泄露音标（与盲听/听写口径一致；组卷时再按题型剔除释义）
        item.phonetic = None;
        out.push(Candidate {
            key: (table_name.to_string(), item.id),
            table_name,
            natural_feature: natural,
            item,
            plural_word,
        });
    }
    Ok(out)
}

fn load_level_pools(conn: &Connection, level: &str) -> Result<LevelPools, String> {
    Ok(LevelPools {
        nouns: load_pool(conn, Feature::Noun, level)?,
        verbs: load_pool(conn, Feature::Verb, level)?,
        adjectives: load_pool(conn, Feature::Adjective, level)?,
        specials: load_pool(conn, Feature::Special, level)?,
    })
}

struct Picker<'a> {
    items: Vec<&'a Candidate>,
    cursor: usize,
}

impl<'a> Picker<'a> {
    fn new(pool: &'a [Candidate], rng: &mut Xor) -> Self {
        let mut items: Vec<&Candidate> = pool.iter().collect();
        shuffle(&mut items, rng);
        Picker { items, cursor: 0 }
    }
    fn take(
        &mut self,
        n: usize,
        accept: impl Fn(&Candidate) -> bool,
        used: &mut HashSet<(String, i64)>,
    ) -> Result<Vec<&'a Candidate>, String> {
        let mut out = Vec::with_capacity(n);
        while self.cursor < self.items.len() && out.len() < n {
            let c = self.items[self.cursor];
            self.cursor += 1;
            if !accept(c) || !used.insert(c.key.clone()) {
                continue;
            }
            out.push(c);
        }
        if out.len() < n {
            return Err("EXAM_POOL_TOO_SMALL".to_string());
        }
        Ok(out)
    }
}

// ============ 组卷 ============

const ANY: fn(&Candidate) -> bool = |_| true;
const HAS_PLURAL: fn(&Candidate) -> bool = |c| c.plural_word.is_some();

struct RawQuestion<'a> {
    section: i32,
    section_key: &'static str,
    feature: &'static str,
    candidate: &'a Candidate,
    options: Vec<QuizOption>,
    points: i32,
    strip_meaning: bool,
}

fn generate_paper_core(conn: &Connection, level: &str) -> Result<Vec<ExamQuestion>, String> {
    let level = valid_level(level)?;
    let pools = load_level_pools(conn, level)?;
    let mut rng = Xor::new();
    let mut used: HashSet<(String, i64)> = HashSet::new();
    let mut pn = Picker::new(&pools.nouns, &mut rng);
    let mut pv = Picker::new(&pools.verbs, &mut rng);
    let mut pa = Picker::new(&pools.adjectives, &mut rng);
    let mut ps = Picker::new(&pools.specials, &mut rng);

    // 先抽复数识别（名词子集约束最紧），再抽其余大题；used 保证全卷 75 词互不重复。
    let gender = pn.take(10, ANY, &mut used)?;
    let plural = pn.take(5, HAS_PLURAL, &mut used)?;
    let meaning_noun = pn.take(5, ANY, &mut used)?;
    let meaning_verb = pv.take(5, ANY, &mut used)?;
    let meaning_adj = pa.take(5, ANY, &mut used)?;
    let meaning_spe = ps.take(3, ANY, &mut used)?;
    let listen_noun = pn.take(5, ANY, &mut used)?;
    let listen_verb = pv.take(5, ANY, &mut used)?;
    let listen_adj = pa.take(5, ANY, &mut used)?;
    let listen_spe = ps.take(2, ANY, &mut used)?;
    let dictate_noun = pn.take(10, ANY, &mut used)?;
    let dictate_verb = pv.take(5, ANY, &mut used)?;
    let dictate_adj = pa.take(5, ANY, &mut used)?;
    let dictate_spe = ps.take(5, ANY, &mut used)?;

    let mut raw: Vec<RawQuestion<'_>> = Vec::with_capacity(EXAM_QUESTION_COUNT);
    fn push_group<'a>(
        raw: &mut Vec<RawQuestion<'a>>,
        section: i32,
        key: &'static str,
        feature: &'static str,
        cs: Vec<&'a Candidate>,
        options: Vec<Vec<QuizOption>>,
        points: i32,
        strip_meaning: bool,
    ) {
        for (c, opt) in cs.into_iter().zip(options.into_iter()) {
            raw.push(RawQuestion {
                section,
                section_key: key,
                feature,
                candidate: c,
                options: opt,
                points,
                strip_meaning,
            });
        }
    }

    // 大题1：阴阳识别（名词 10 × 1 分），复用现有冠词题组卷（options 为空，答案取 gender）
    let q_gender = assemble(Feature::Gender, conn, gender.iter().map(|c| c.item.clone()).collect())?;
    push_group(&mut raw, 1, "gender", "gender", gender, q_gender.into_iter().map(|q| q.options).collect(), 1, false);

    // 大题2：复数识别（名词 5 × 1 分），复用现有复数题干扰项生成
    let q_plural = assemble(Feature::Plural, conn, plural.iter().map(|c| c.item.clone()).collect())?;
    push_group(&mut raw, 2, "plural", "plural", plural, q_plural.into_iter().map(|q| q.options).collect(), 1, false);

    // 大题3 & 4：四类词义测试与听力，各功能一次性 assemble（含义题干扰池一功能一查，避免 N+1）
    for (f, m, l) in [
        (Feature::Noun, meaning_noun, listen_noun),
        (Feature::Verb, meaning_verb, listen_verb),
        (Feature::Adjective, meaning_adj, listen_adj),
        (Feature::Special, meaning_spe, listen_spe),
    ] {
        let mut items: Vec<ContentItem> = m.iter().map(|c| c.item.clone()).collect();
        items.extend(l.iter().map(|c| c.item.clone()));
        let qs = assemble(f, conn, items)?;
        let mut it = qs.into_iter().map(|q| q.options);
        let m_opts: Vec<Vec<QuizOption>> = (0..m.len()).map(|_| it.next().unwrap_or_default()).collect();
        let l_opts: Vec<Vec<QuizOption>> = (0..l.len()).map(|_| it.next().unwrap_or_default()).collect();
        let key = f.as_str();
        push_group(&mut raw, 3, "meaning", key, m, m_opts, 1, false);
        push_group(&mut raw, 4, "listen", key, l, l_opts, 1, false);
    }

    // 大题5：听写（名词10+动词5+形容词5+其他5 = 25 × 2 分），不给选项且隐藏音标与释义
    for (key, cs) in [
        ("noun", dictate_noun),
        ("verb", dictate_verb),
        ("adjective", dictate_adj),
        ("special", dictate_spe),
    ] {
        let n = cs.len();
        push_group(&mut raw, 5, "dictate", key, cs, vec![Vec::new(); n], 2, true);
    }

    shuffle(&mut raw, &mut rng);
    // 大题按 1→5 排序，大题内随机；全卷序号 1..75
    raw.sort_by_key(|q| q.section);
    let mut out = Vec::with_capacity(raw.len());
    for (i, q) in raw.into_iter().enumerate() {
        let mut item = q.candidate.item.clone();
        if q.section_key == "gender" {
            item.feature = Feature::Gender;
        } else if q.section_key == "plural" {
            item.feature = Feature::Plural;
        } else {
            item.feature = match q.feature {
                "noun" => Feature::Noun,
                "verb" => Feature::Verb,
                "adjective" => Feature::Adjective,
                _ => Feature::Special,
            };
        }
        if q.strip_meaning {
            item.meaning_zh = None;
            item.meaning_en = None;
        }
        out.push(ExamQuestion {
            index: (i + 1) as i32,
            section: q.section,
            section_key: q.section_key,
            feature: q.feature,
            table_name: q.candidate.table_name,
            word_id: item.id,
            german_word: item.german_word.clone(),
            item,
            options: q.options,
            points: q.points,
        });
    }
    Ok(out)
}

// ============ 判分与错题写入 ============

/// 与前端 utils/dictate.ts 的 checkDictation 同口径：小写→变音展开→剥离冠词→去空白/连字符。
fn normalize_dictation(raw: &str) -> String {
    let lower = raw.trim().to_lowercase();
    let mut folded = String::with_capacity(lower.len() + 8);
    for ch in lower.chars() {
        match ch {
            'ä' => folded.push_str("ae"),
            'ö' => folded.push_str("oe"),
            'ü' => folded.push_str("ue"),
            'ß' => folded.push_str("ss"),
            _ => folded.push(ch),
        }
    }
    let mut s = folded.as_str();
    for art in ["der ", "die ", "das ", "ein ", "eine "] {
        if let Some(rest) = s.strip_prefix(art) {
            s = rest;
            break;
        }
    }
    s.chars().filter(|c| !matches!(c, ' ' | '\t' | '\n' | '\r' | '-' | '_')).collect()
}

fn grade(answer: &ExamAnswerDto, c: &Candidate) -> Result<(String, bool, i32, &'static str, &'static str), String> {
    let section = answer.section_key.as_str();
    let (correct_answer, ok, points, feat, mode): (String, bool, i32, &str, &str) = match section {
        "gender" => {
            let correct = c.item.gender.clone().unwrap_or_default();
            let ok = !correct.is_empty() && answer.user_answer.trim().eq_ignore_ascii_case(&correct);
            (correct, ok, 1, "gender", "test")
        }
        "plural" => {
            let correct = c.plural_word.clone().unwrap_or_default();
            let ok = !correct.is_empty() && answer.user_answer.trim().eq_ignore_ascii_case(&correct);
            (correct, ok, 1, "plural", "test")
        }
        "meaning" | "listen" | "dictate" => {
            let natural = c.natural_feature;
            if answer.feature != natural {
                return Err("EXAM_ANSWER_FEATURE_MISMATCH".to_string());
            }
            let mode = match section {
                "meaning" => "test",
                "listen" => "listen",
                _ => "dictate",
            };
            if section == "dictate" {
                let correct = c.item.german_word.clone();
                let got = normalize_dictation(&answer.user_answer);
                let ok = !got.is_empty() && got == normalize_dictation(&correct);
                (correct, ok, 2, natural, mode)
            } else {
                let correct = c.item.meaning_zh.clone().unwrap_or_default();
                let ok = !correct.trim().is_empty() && answer.user_answer.trim() == correct.trim();
                (correct, ok, 1, natural, mode)
            }
        }
        _ => return Err("INVALID_EXAM_SECTION".to_string()),
    };
    Ok((correct_answer, ok, points, feat, mode))
}

fn grade_of(score: i32) -> &'static str {
    if score >= 95 {
        "excellent"
    } else if score >= 80 {
        "pass"
    } else {
        "fail"
    }
}

#[allow(clippy::too_many_arguments)]
fn submit_paper_core(
    conn: &Connection,
    user_id: i64,
    level: &str,
    duration_seconds: i64,
    timed_out: bool,
    answers: &[ExamAnswerDto],
) -> Result<PlacementExamResult, String> {
    let level = valid_level(level)?;
    if answers.len() != EXAM_QUESTION_COUNT {
        return Err(format!("EXAM_ANSWER_COUNT_MISMATCH: {}", answers.len()));
    }
    let pools = load_level_pools(conn, level)?;
    let mut by_key: HashMap<(String, i64), &Candidate> = HashMap::with_capacity(
        pools.nouns.len() + pools.verbs.len() + pools.adjectives.len() + pools.specials.len(),
    );
    for c in pools.nouns.iter().chain(&pools.verbs).chain(&pools.adjectives).chain(&pools.specials) {
        by_key.insert(c.key.clone(), c);
    }

    // 先全部在内存中判分，避免事务中途因坏数据回滚
    let mut graded: Vec<(PlacementExamDetail, bool, &str)> = Vec::with_capacity(answers.len());
    let mut seen: HashSet<(String, i64)> = HashSet::new();
    for a in answers {
        let key = (a.table_name.clone(), a.word_id);
        if !seen.insert(key.clone()) {
            return Err("DUPLICATE_EXAM_ANSWER".to_string());
        }
        let c = by_key.get(&key).ok_or("EXAM_WORD_NOT_IN_LEVEL")?;
        let (correct_answer, ok, points, feat, mode) = grade(a, c)?;
        graded.push((
            PlacementExamDetail {
                id: 0,
                record_id: 0,
                section_key: a.section_key.clone(),
                feature: feat.to_string(),
                table_name: a.table_name.clone(),
                word_id: a.word_id,
                german_word: c.item.german_word.clone(),
                meaning_zh: c.item.meaning_zh.clone(),
                correct_answer,
                user_answer: a.user_answer.clone(),
                points,
                earned: if ok { points } else { 0 },
            },
            !ok,
            mode,
        ));
    }

    let score: i32 = graded.iter().map(|(d, _, _)| d.earned).sum();
    let correct_count = graded.iter().filter(|(d, _, _)| d.earned > 0).count() as i32;
    let grade = grade_of(score);

    conn.execute_batch("BEGIN").map_err(|e| format!("BEGIN_FAILED: {e}"))?;
    let out = (|| -> Result<(i64, String), String> {
        conn.execute(
            "INSERT INTO main.placement_exam_records \
             (user_id, level, score, max_score, question_count, correct_count, grade, duration_seconds, timed_out) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                user_id,
                level,
                score,
                EXAM_MAX_SCORE,
                EXAM_QUESTION_COUNT as i32,
                correct_count,
                grade,
                duration_seconds.max(0),
                if timed_out { 1 } else { 0 }
            ],
        )
        .map_err(|e| e.to_string())?;
        let record_id = conn.last_insert_rowid();
        for (d, wrong, mode) in &mut graded {
            conn.execute(
                "INSERT INTO main.placement_exam_details \
                 (record_id, section_key, feature, table_name, word_id, german_word, meaning_zh, correct_answer, user_answer, points, earned) \
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                params![
                    record_id,
                    d.section_key,
                    d.feature,
                    d.table_name,
                    d.word_id,
                    d.german_word,
                    d.meaning_zh,
                    d.correct_answer,
                    d.user_answer,
                    d.points,
                    d.earned
                ],
            )
            .map_err(|e| e.to_string())?;
            d.id = conn.last_insert_rowid();
            d.record_id = record_id;
            if *wrong {
                // 按对应功能+模式错题本写入；答对的题不覆盖该模式下已有错题
                conn.execute(
                    mode_answer_sql(),
                    params![user_id, d.word_id, d.feature.as_str(), *mode, d.user_answer.as_str()],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        let created_at: String = conn.query_row(
            "SELECT created_at FROM main.placement_exam_records WHERE id = ?1",
            params![record_id],
            |r| r.get(0),
        ).map_err(|e| e.to_string())?;
        Ok((record_id, created_at))
    })();
    let (record_id, created_at) = match out {
        Ok(v) => {
            conn.execute_batch("COMMIT").map_err(|e| format!("COMMIT_FAILED: {e}"))?;
            v
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(e);
        }
    };

    Ok(PlacementExamResult {
        record_id,
        level: level.to_string(),
        score,
        max_score: EXAM_MAX_SCORE,
        grade: grade.to_string(),
        question_count: EXAM_QUESTION_COUNT as i32,
        correct_count,
        duration_seconds: duration_seconds.max(0),
        timed_out,
        created_at,
        details: graded.into_iter().map(|(d, _, _)| d).collect(),
    })
}

fn history_core(conn: &Connection, user_id: i64) -> Result<Vec<PlacementExamRecord>, String> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT id, user_id, level, score, max_score, question_count, correct_count, \
                    grade, duration_seconds, timed_out, created_at \
             FROM main.placement_exam_records WHERE user_id = ?1 \
             ORDER BY id DESC LIMIT 30",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![user_id], |r| {
            Ok(PlacementExamRecord {
                id: r.get(0)?,
                user_id: r.get(1)?,
                level: r.get(2)?,
                score: r.get(3)?,
                max_score: r.get(4)?,
                question_count: r.get(5)?,
                correct_count: r.get(6)?,
                grade: r.get(7)?,
                duration_seconds: r.get(8)?,
                timed_out: r.get::<_, i64>(9)? != 0,
                created_at: r.get(10)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

fn details_core(conn: &Connection, user_id: i64, record_id: i64) -> Result<Vec<PlacementExamDetail>, String> {
    let owner: i64 = conn
        .query_row(
            "SELECT user_id FROM main.placement_exam_records WHERE id = ?1",
            params![record_id],
            |r| r.get(0),
        )
        .map_err(|_| "EXAM_RECORD_NOT_FOUND".to_string())?;
    if owner != user_id {
        return Err("EXAM_RECORD_FORBIDDEN".to_string());
    }
    let mut stmt = conn
        .prepare_cached(
            "SELECT id, record_id, section_key, feature, table_name, word_id, german_word, \
                    meaning_zh, correct_answer, user_answer, points, earned \
             FROM main.placement_exam_details WHERE record_id = ?1 ORDER BY id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![record_id], |r| {
            Ok(PlacementExamDetail {
                id: r.get(0)?,
                record_id: r.get(1)?,
                section_key: r.get(2)?,
                feature: r.get(3)?,
                table_name: r.get(4)?,
                word_id: r.get(5)?,
                german_word: r.get(6)?,
                meaning_zh: r.get(7)?,
                correct_answer: r.get(8)?,
                user_answer: r.get(9)?,
                points: r.get(10)?,
                earned: r.get(11)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

// ============ Tauri 命令 ============

#[tauri::command]
pub fn get_placement_exam_config() -> PlacementExamConfig {
    PlacementExamConfig {
        recommended_seconds: RECOMMENDED_SECONDS,
        levels: EXAM_LEVELS.to_vec(),
        question_count: EXAM_QUESTION_COUNT as i32,
        max_score: EXAM_MAX_SCORE,
    }
}

#[tauri::command]
pub fn generate_placement_exam(
    state: State<DbState>,
    level: String,
) -> Result<Vec<ExamQuestion>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    generate_paper_core(&conn, &level)
}

#[tauri::command]
pub fn submit_placement_exam(
    state: State<DbState>,
    user_id: i64,
    level: String,
    duration_seconds: i64,
    timed_out: bool,
    answers: Vec<ExamAnswerDto>,
) -> Result<PlacementExamResult, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    submit_paper_core(&conn, user_id, &level, duration_seconds, timed_out, &answers)
}

#[tauri::command]
pub fn get_placement_exam_history(
    state: State<DbState>,
    user_id: i64,
) -> Result<Vec<PlacementExamRecord>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    history_core(&conn, user_id)
}

#[tauri::command]
pub fn get_placement_exam_details(
    state: State<DbState>,
    user_id: i64,
    record_id: i64,
) -> Result<Vec<PlacementExamDetail>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    details_core(&conn, user_id, record_id)
}

// ============ 回归测试 ============

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests::setup_layered_db;

    #[test]
    fn exam_paper_has_75_unique_words_and_100_points_per_level() {
        let conn = setup_layered_db();
        // 造每个级别四类词各若干，满足 5 大题抽题配额
        let levels = ["a1", "a2", "b1", "b2", "c1"];
        for lv in levels {
            for i in 0..40 {
                let m = format!("{lv}-lesson-1");
                let w = format!("{lv}Noun{i}");
                conn.execute(
                    "INSERT INTO main.words(german_word, gender, plural_format, module, meaning_zh) VALUES(?1,'der',?2,?3,?4)",
                    params![w, format!("{w}en"), m, format!("名词{i}")],
                ).unwrap();
                let v = format!("{lv}Verb{i}");
                conn.execute(
                    "INSERT INTO main.verbs(german_word, module, meaning_zh) VALUES(?1,?2,?3)",
                    params![v, m, format!("动词{i}")],
                ).unwrap();
                let a = format!("{lv}Adj{i}");
                conn.execute(
                    "INSERT INTO main.adjectives(german_word, module, meaning_zh) VALUES(?1,?2,?3)",
                    params![a, m, format!("形容词{i}")],
                ).unwrap();
                let s = format!("{lv}Spe{i}");
                conn.execute(
                    "INSERT INTO main.special_words(german_word, module, meaning_zh) VALUES(?1,?2,?3)",
                    params![s, m, format!("其他{i}")],
                ).unwrap();
            }
        }
        for level in EXAM_LEVELS {
            let q = generate_paper_core(&conn, level).unwrap();
            assert_eq!(q.len(), 75, "{level} 题量");
            assert_eq!(q.iter().map(|x| x.points).sum::<i32>(), 100, "{level} 分值");
            let uniq: HashSet<(String, i64)> = q.iter().map(|x| (x.table_name.to_string(), x.word_id)).collect();
            assert_eq!(uniq.len(), 75, "{level} 全卷单词不得重复");
            let counts: HashMap<i32, usize> = q.iter().fold(HashMap::new(), |mut acc, x| {
                *acc.entry(x.section).or_insert(0) += 1;
                acc
            });
            assert_eq!(counts.get(&1), Some(&10));
            assert_eq!(counts.get(&2), Some(&5));
            assert_eq!(counts.get(&3), Some(&18));
            assert_eq!(counts.get(&4), Some(&17));
            assert_eq!(counts.get(&5), Some(&25));
            for x in &q {
                if x.section >= 4 {
                    assert!(x.item.phonetic.is_none(), "听力/听写不透音标");
                }
                if x.section_key == "dictate" {
                    assert!(x.options.is_empty() && x.item.meaning_zh.is_none());
                }
            }
        }
    }

    #[test]
    fn exam_grading_records_and_mistake_book_mapping() {
        let conn = setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(id, username, password_hash, is_admin) VALUES(1,'u','x',0)",
            [],
        ).unwrap();
        for i in 0..40 {
            let m = "a1-lesson-1";
            let w = format!("Noun{i}");
            conn.execute(
                "INSERT INTO main.words(german_word, gender, plural_format, module, meaning_zh) VALUES(?1,'der',?2,?3,?4)",
                params![w, format!("{w}en"), m, format!("名词{i}")],
            ).unwrap();
            conn.execute(
                "INSERT INTO main.verbs(german_word, module, meaning_zh) VALUES(?1,?2,?3)",
                params![format!("Verb{i}"), m, format!("动词{i}")],
            ).unwrap();
            conn.execute(
                "INSERT INTO main.adjectives(german_word, module, meaning_zh) VALUES(?1,?2,?3)",
                params![format!("Adj{i}"), m, format!("形容词{i}")],
            ).unwrap();
            conn.execute(
                "INSERT INTO main.special_words(german_word, module, meaning_zh) VALUES(?1,?2,?3)",
                params![format!("Spe{i}"), m, format!("其他{i}")],
            ).unwrap();
        }
        let paper = generate_paper_core(&conn, "A1").unwrap();
        let answers: Vec<ExamAnswerDto> = paper
            .iter()
            .map(|q| ExamAnswerDto {
                section_key: q.section_key.to_string(),
                feature: q.feature.to_string(),
                table_name: q.table_name.to_string(),
                word_id: q.word_id,
                // 除第一题答错外，其余全部按正确答案提交
                user_answer: if q.index == 1 {
                    "WRONG".to_string()
                } else {
                    match q.section_key {
                        "gender" => q.item.gender.clone().unwrap_or_default(),
                        "plural" => q.options.iter().find(|o| o.correct).map(|o| o.text_zh.clone()).unwrap_or_default(),
                        "dictate" => q.german_word.clone(),
                        _ => q.options.iter().find(|o| o.correct).map(|o| o.text_zh.clone()).unwrap_or_default(),
                    }
                },
            })
            .collect();
        let res = submit_paper_core(&conn, 1, "A1", 600, false, &answers).unwrap();
        assert_eq!(res.details.len(), 75);
        assert_eq!(res.correct_count, 74);
        assert_eq!(res.score, 100 - paper[0].points);
        assert_eq!(res.grade, "excellent");
        let wrong = res.details.iter().find(|d| d.earned == 0).unwrap();
        let cnt: i64 = conn.query_row(
            "SELECT COUNT(*) FROM main.listen_progress WHERE user_id=1 AND word_id=?1 AND feature=?2 AND last_wrong <> ''",
            params![wrong.word_id, wrong.feature],
            |r| r.get(0),
        ).unwrap();
        assert_eq!(cnt, 1);
        assert_eq!(history_core(&conn, 1).unwrap().len(), 1);
        assert_eq!(details_core(&conn, 1, res.record_id).unwrap().len(), 75);
        assert_eq!(grade_of(80), "pass");
        assert_eq!(grade_of(94), "pass");
        assert_eq!(grade_of(79), "fail");
        assert_eq!(grade_of(95), "excellent");
        assert_eq!(normalize_dictation("Der  Häuser-Ä"), normalize_dictation("Häuserä"));
    }
}
