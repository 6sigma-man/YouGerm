//! 场景分类：独立表存储主/子场景与单词关系，不改动四张原词表。
//!
//! 场景定义来自根目录 `scene_taxonomy.json`（三语名称 + 语义关键词），
//! 旧 `categories.json` 中的词表作为精确别名种子。启动/导入/新增/编辑时自动匹配，
//! 手动选择的场景优先级高于自动匹配。

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;

use crate::db::{
    ALL_ADJECTIVES_CTE, ALL_SPECIAL_CTE, ALL_VERBS_CTE, ALL_WORDS_CTE,
};
use crate::models::{
    SceneMainInfo, SceneSelection, SceneSubInfo, WordSceneInfo,
};

const TAXONOMY_JSON: &str = include_str!("../../../scene_taxonomy.json");
const CATEGORIES_JSON: &str = include_str!("../../../categories.json");
/// 分类体系版本：更新场景定义后递增，启动时重算自动场景并清理旧兜底。
/// v7→v8：补齐 57 个新词的精确归类，并启用 126 个子场景的低权重语义关键词层。
/// v8→v9：新增 8 个 C1 语义子场景，补齐 c1-word 16 组 2117 词的精确归类并强化关键词层。
const TAXONOMY_VERSION: i64 = 9;

#[derive(Debug, Deserialize)]
struct Taxonomy {
    mains: Vec<MainDef>,
    #[serde(default)]
    relations: Vec<RelationDef>,
}

#[derive(Debug, Deserialize)]
struct RelationDef {
    #[serde(rename = "type")]
    kind: String,
    a: String,
    b: String,
    #[serde(rename = "mainId")]
    main_id: String,
    #[serde(rename = "subId")]
    sub_id: String,
}

#[derive(Debug, Deserialize)]
struct MainDef {
    id: String,
    zh: String,
    en: String,
    de: String,
    subs: Vec<SubDef>,
}

#[derive(Debug, Deserialize)]
struct SubDef {
    id: String,
    zh: String,
    en: String,
    de: String,
    #[serde(default)]
    keywords: Vec<String>,
    /// 细分场景用的精确词形：以 100 分写入 scene_rule，远高于旧别名 4 分，
    /// 避免一个词在原子场景命中多条泛化关键词后累加超过细分权重。
    #[serde(default)]
    exact_words: Vec<String>,
    #[serde(default, rename = "sourceName")]
    source_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LegacyCategory {
    big: String,
    subs: Vec<LegacySub>,
}

#[derive(Debug, Deserialize)]
struct LegacySub {
    name: String,
    #[serde(default)]
    words: Vec<String>,
}

fn taxonomy() -> Result<Taxonomy, String> {
    serde_json::from_str(TAXONOMY_JSON).map_err(|e| format!("场景定义解析失败: {e}"))
}

fn norm(s: &str) -> String {
    s.trim().to_lowercase()
}

fn is_cjk(ch: char) -> bool {
    ('\u{3400}'..='\u{9fff}').contains(&ch)
}

fn token_match(text: &str, keyword: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .any(|t| t == keyword)
}

fn keyword_hit(texts: &[String], keyword: &str) -> bool {
    let k = norm(keyword);
    if k.is_empty() {
        return false;
    }
    // -suffix / ^prefix 只作用于德文词形；用于构词法层面的弱语义线索。
    if let Some(suffix) = k.strip_prefix('-') {
        return texts.first().is_some_and(|g| g.ends_with(suffix));
    }
    if let Some(prefix) = k.strip_prefix('^') {
        return texts.first().is_some_and(|g| g.starts_with(prefix));
    }
    for text in texts {
        if k.chars().count() == 1 && k.chars().all(is_cjk) {
            // 单字中文只在释义字段恰好等于该字时命中，避免“年/在/和”泛滥。
            if text.trim() == k {
                return true;
            }
        } else if k.is_ascii() && k.chars().count() <= 3 {
            if token_match(text, &k) {
                return true;
            }
        } else if text.contains(&k) {
            return true;
        }
    }
    false
}

/// 幂等写入场景定义、语义规则与旧 categories.json 精确别名。
pub fn ensure_seed(conn: &Connection) -> Result<(), String> {
    let tax = taxonomy()?;
    conn.execute_batch("BEGIN").map_err(|e| format!("BEGIN_FAILED: {e}"))?;
    let out = (|| -> Result<(), String> {
        let mut main_stmt = conn.prepare_cached(
            "INSERT OR IGNORE INTO main.scene_main(id, name_zh, name_en, name_de, sort_order) VALUES(?1,?2,?3,?4,?5)",
        ).map_err(|e| e.to_string())?;
        let mut sub_stmt = conn.prepare_cached(
            "INSERT OR IGNORE INTO main.scene_sub(id, main_id, name_zh, name_en, name_de, sort_order) VALUES(?1,?2,?3,?4,?5,?6)",
        ).map_err(|e| e.to_string())?;
        let mut rule_stmt = conn.prepare_cached(
            "INSERT OR IGNORE INTO main.scene_rule(match_text, main_id, sub_id, kind, score) VALUES(?1,?2,?3,?4,?5)",
        ).map_err(|e| e.to_string())?;
        // scene_rule 的 CHECK 只允许 alias/keyword；细分精确词复用 alias 类型，用 100 分区分。
        let mut exact_stmt = conn.prepare_cached(
            "INSERT OR IGNORE INTO main.scene_rule(match_text, main_id, sub_id, kind, score) VALUES(?1,?2,?3,'alias',100)",
        ).map_err(|e| e.to_string())?;

        for (mi, main) in tax.mains.iter().enumerate() {
            main_stmt.execute(params![main.id, main.zh, main.en, main.de, mi as i64])
                .map_err(|e| format!("场景主类写入失败: {e}"))?;
            for (si, sub) in main.subs.iter().enumerate() {
                sub_stmt.execute(params![sub.id, main.id, sub.zh, sub.en, sub.de, si as i64])
                    .map_err(|e| format!("场景子类写入失败: {e}"))?;
                for kw in &sub.keywords {
                    rule_stmt.execute(params![norm(kw), main.id, sub.id, "keyword", 1i64])
                        .map_err(|e| format!("场景规则写入失败: {e}"))?;
                }
                for word in &sub.exact_words {
                    exact_stmt.execute(params![norm(word), main.id, sub.id])
                        .map_err(|e| format!("细分场景精确词写入失败: {e}"))?;
                }
            }
        }
        drop(rule_stmt);
        drop(exact_stmt);

        // 旧 categories.json：按“大类名 + 子类名”映射到稳定 id，词形作为精确别名（高权重）。
        let legacy: Vec<LegacyCategory> = serde_json::from_str(CATEGORIES_JSON)
            .map_err(|e| format!("旧场景词表解析失败: {e}"))?;
        let mut alias_stmt = conn.prepare_cached(
            "INSERT OR IGNORE INTO main.scene_rule(match_text, main_id, sub_id, kind, score) VALUES(?1,?2,?3,'alias',4)",
        ).map_err(|e| e.to_string())?;
        for cat in &legacy {
            let main = tax.mains.iter().find(|m| m.zh == cat.big);
            let Some(main) = main else { continue };
            for sub in &cat.subs {
                let Some(s) = main.subs.iter().find(|s| s.source_name.as_deref() == Some(sub.name.as_str())) else {
                    continue;
                };
                for word in &sub.words {
                    alias_stmt.execute(params![norm(word), main.id, s.id])
                        .map_err(|e| format!("场景别名写入失败: {e}"))?;
                }
            }
        }
        drop(alias_stmt);

        // 同场景对照词（同义/近义/反义）规则，待解析到实际词行。
        let mut rel_stmt = conn.prepare_cached(
            "INSERT OR IGNORE INTO main.word_relation_rule(word_a, word_b, relation_type, main_id, sub_id) VALUES(?1,?2,?3,?4,?5)",
        ).map_err(|e| e.to_string())?;
        for rel in &tax.relations {
            rel_stmt.execute(params![
                norm(&rel.a), norm(&rel.b), rel.kind, rel.main_id, rel.sub_id
            ]).map_err(|e| format!("对照词规则写入失败: {e}"))?;
        }
        drop(rel_stmt);
        // 旧 taxonomy 升级会清掉失效子场景，但不会回收只剩空壳的主场景；
        // 每次种子写入后顺手清理：只删既无子场景、又无任何关联行的主场景，
        // 避免误伤“暂时未挂载子场景但仍被引用”的历史数据。
        conn.execute(
            "DELETE FROM main.scene_main WHERE id NOT IN (SELECT DISTINCT main_id FROM main.scene_sub) \
             AND NOT EXISTS (SELECT 1 FROM main.scene_rule r WHERE r.main_id = main.scene_main.id) \
             AND NOT EXISTS (SELECT 1 FROM main.word_relation_rule r WHERE r.main_id = main.scene_main.id) \
             AND NOT EXISTS (SELECT 1 FROM main.word_relation r WHERE r.main_id = main.scene_main.id) \
             AND NOT EXISTS (SELECT 1 FROM main.word_scene ws WHERE ws.main_id = main.scene_main.id)",
            [],
        ).map_err(|e| format!("清理空壳主场景失败: {e}"))?;
        drop(sub_stmt);
        drop(main_stmt);
        Ok(())
    })();
    let res = match out {
        Ok(()) => conn.execute_batch("COMMIT").map_err(|e| format!("COMMIT_FAILED: {e}")),
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(e)
        }
    };
    if res.is_ok() {
        invalidate_rules_cache();
    }
    res
}

pub fn cte_view_of(table: &str) -> Option<(&'static str, &'static str)> {
    match table {
        "words" => Some((ALL_WORDS_CTE, "v_all_words")),
        "verbs" => Some((ALL_VERBS_CTE, "v_all_verbs")),
        "adjectives" => Some((ALL_ADJECTIVES_CTE, "v_all_adjectives")),
        "special_words" => Some((ALL_SPECIAL_CTE, "v_all_special_words")),
        _ => None,
    }
}

#[derive(Debug)]
struct RowText {
    id: i64,
    texts: Vec<String>,
}

fn row_texts(conn: &Connection, table: &str) -> Result<Vec<RowText>, String> {
    let Some((cte, view)) = cte_view_of(table) else {
        return Err("INVALID_TABLE".into());
    };
    let sql = format!(
        "{cte} SELECT w.id, w.german_word, w.meaning_zh, w.meaning_en FROM {view} w"
    );
    let mut stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| {
        let id = r.get::<_, i64>(0)?;
        let german: Option<String> = r.get(1)?;
        let zh: Option<String> = r.get(2)?;
        let en: Option<String> = r.get(3)?;
        Ok(RowText {
            id,
            texts: [german, zh, en]
                .into_iter()
                .flatten()
                .map(|s| norm(&s))
                .filter(|s| !s.is_empty())
                .collect(),
        })
    }).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

fn row_text_by_id(conn: &Connection, table: &str, id: i64) -> Result<Option<RowText>, String> {
    let Some((cte, view)) = cte_view_of(table) else {
        return Err("INVALID_TABLE".into());
    };
    let sql = format!(
        "{cte} SELECT w.id, w.german_word, w.meaning_zh, w.meaning_en FROM {view} w WHERE w.id = ?1"
    );
    conn.query_row(&sql, params![id], |r| {
        let german: Option<String> = r.get(1)?;
        let zh: Option<String> = r.get(2)?;
        let en: Option<String> = r.get(3)?;
        Ok(RowText {
            id: r.get(0)?,
            texts: [german, zh, en]
                .into_iter()
                .flatten()
                .map(|s| norm(&s))
                .filter(|s| !s.is_empty())
                .collect(),
        })
    })
    .optional()
    .map_err(|e| e.to_string())
}

/// 分类规则快照：批量回填时只从 DB 读一次规则/排序，避免逐词重扫 scene_rule。
struct SceneRules {
    rules: Vec<(String, String, String, String, i64)>,
    order: HashMap<String, usize>,
}

/// 规则快照缓存：导入/新增/编辑逐词 classification 不再每次全表读取 9568 条规则（N+1）。
/// 签名覆盖世界观 taxonomy 版本与规则/场景聚合特征；种子/迁移结束还会显式失效。
static RULES_CACHE: OnceLock<Mutex<Option<(i64, Arc<SceneRules>)>>> = OnceLock::new();

pub fn invalidate_rules_cache() {
    if let Some(m) = RULES_CACHE.get() {
        if let Ok(mut guard) = m.lock() {
            *guard = None;
        }
    }
}

fn rules_signature(conn: &Connection) -> Result<i64, String> {
    conn.query_row(
        "SELECT COALESCE((SELECT CAST(value AS INTEGER) FROM main.scene_meta WHERE key='taxonomy_version'), 0) * 1000000007 \
          + (SELECT COUNT(*) FROM main.scene_rule) * 1000003 \
          + COALESCE((SELECT SUM(length(match_text) * (rowid + 1) + score * 7) FROM main.scene_rule), 0) \
          + (SELECT COUNT(*) FROM main.scene_sub) * 1009 \
          + COALESCE((SELECT SUM(sort_order) FROM main.scene_sub), 0)",
        [], |r| r.get(0),
    ).map_err(|e| e.to_string())
}

impl SceneRules {
    fn load(conn: &Connection) -> Result<Arc<Self>, String> {
        let sig = rules_signature(conn)?;
        let cache = RULES_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(guard) = cache.lock() {
            if let Some((cached_sig, rules)) = guard.as_ref() {
                if *cached_sig == sig {
                    return Ok(Arc::clone(rules));
                }
            }
        }
        let mut stmt = conn.prepare_cached(
            "SELECT match_text, main_id, sub_id, kind, score FROM main.scene_rule ORDER BY score DESC, rowid",
        ).map_err(|e| e.to_string())?;
        let mut rules = Vec::new();
        let mut seen: HashSet<(String, String, String)> = HashSet::new();
        for rule in stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?))
        }).map_err(|e| e.to_string())? {
            let (text, main_id, sub_id, kind, score) = rule.map_err(|e| e.to_string())?;
            if seen.insert((text.clone(), main_id.clone(), sub_id.clone())) {
                rules.push((text, main_id, sub_id, kind, score));
            }
        }
        drop(stmt);

        let mut order = HashMap::new();
        let mut stmt = conn.prepare_cached("SELECT id, sort_order FROM main.scene_sub")
            .map_err(|e| e.to_string())?;
        for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .map_err(|e| e.to_string())? {
            let (id, order_no) = row.map_err(|e| e.to_string())?;
            order.insert(id, order_no as usize);
        }
        let loaded = Arc::new(Self { rules, order });
        if let Ok(mut guard) = cache.lock() {
            *guard = Some((sig, Arc::clone(&loaded)));
        }
        Ok(loaded)
    }

    /// 语义打分：旧别名 4 分、关键词 1 分；一词可取多个场景，最多 3 个。
    /// 无命中是分类体系缺陷，直接报错，绝不创建“其他词”兜底。
    fn classify(&self, texts: &[String]) -> Result<Vec<SceneSelection>, String> {
        let mut scores: HashMap<(String, String), i64> = HashMap::new();
        for (text, main_id, sub_id, kind, score) in &self.rules {
            let hit = if kind == "alias" || kind == "exact" {
                texts.first().is_some_and(|g| g == text)
            } else {
                keyword_hit(texts, text)
            };
            if hit {
                *scores.entry((main_id.clone(), sub_id.clone())).or_insert(0) += *score;
            }
        }

        // 细分场景的 exact 规则（100 分）命中后只保留 exact 结果：
        // 否则一个词会同时挂在原子场景和细分场景，原子场景词数仍超限。
        let has_exact = scores.values().any(|&v| v >= 100);
        let mut picked: Vec<((String, String), i64)> = scores
            .into_iter()
            .filter(|(_, v)| !has_exact || *v >= 100)
            .collect();
        picked.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| self.order.get(&a.0.1).unwrap_or(&usize::MAX).cmp(self.order.get(&b.0.1).unwrap_or(&usize::MAX)))
                .then_with(|| a.0.0.cmp(&b.0.0))
        });
        picked.truncate(3);
        if picked.is_empty() {
            return Err(format!("NO_SCENE_MATCH: {}", texts.join(" | ")));
        }
        Ok(picked.into_iter().map(|((main_id, sub_id), _)| SceneSelection { main_id, sub_id }).collect())
    }
}

/// 单条分类入口（导入/新增/编辑用）；批量回填请用 SceneRules::load 复用规则快照。
pub fn classify_texts(conn: &Connection, texts: &[String]) -> Result<Vec<SceneSelection>, String> {
    SceneRules::load(conn)?.classify(texts)
}

fn insert_scenes(
    conn: &Connection,
    table: &str,
    id: i64,
    scenes: &[SceneSelection],
    source: &str,
) -> Result<(), String> {
    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO main.word_scene(table_name, row_id, main_id, sub_id, source) VALUES(?1,?2,?3,?4,?5)",
    ).map_err(|e| e.to_string())?;
    for s in scenes {
        stmt.execute(params![table, id, s.main_id, s.sub_id, source])
            .map_err(|e| format!("场景关系写入失败: {e}"))?;
    }
    Ok(())
}

fn has_scene(conn: &Connection, table: &str, id: i64, main: &str, sub: &str) -> Result<bool, String> {
    // EXISTS 命中即停，避免 COUNT(*) 扫完该词全部场景行
    let ok: i64 = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM main.word_scene WHERE table_name=?1 AND row_id=?2 AND main_id=?3 AND sub_id=?4)",
        params![table, id, main, sub],
        |r| r.get(0),
    ).map_err(|e| e.to_string())?;
    Ok(ok != 0)
}

fn insert_relation_pair(
    conn: &Connection,
    table: &str,
    a: i64,
    b: i64,
    kind: &str,
    main: &str,
    sub: &str,
) -> Result<(), String> {
    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO main.word_relation(table_name, word_id, related_id, relation_type, main_id, sub_id) \
         VALUES(?1,?2,?3,?4,?5,?6)",
    ).map_err(|e| e.to_string())?;
    stmt.execute(params![table, a, b, kind, main, sub])
        .map_err(|e| format!("对照词关系写入失败: {e}"))?;
    stmt.execute(params![table, b, a, kind, main, sub])
        .map_err(|e| format!("对照词关系写入失败: {e}"))?;
    Ok(())
}

/// 按德文拼写解析同义/近义/反义规则；只有双方都在同一子场景时才建立关系。
pub fn resolve_relations_for(conn: &Connection, table: &str, id: i64) -> Result<(), String> {
    let Some(row) = row_text_by_id(conn, table, id)? else {
        return Ok(());
    };
    let Some(word) = row.texts.first().cloned() else {
        return Ok(());
    };
    let mut stmt = conn.prepare_cached(
        "SELECT word_a, word_b, relation_type, main_id, sub_id FROM main.word_relation_rule \
         WHERE word_a = ?1 OR word_b = ?1",
    ).map_err(|e| e.to_string())?;
    let rules = stmt.query_map(params![word], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?))
    }).map_err(|e| e.to_string())?;
    let rule_rows: Vec<(String, String, String, String, String)> = rules
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    drop(stmt);
    if rule_rows.is_empty() {
        return Ok(());
    }
    // 一次性收集规则对端词形，单次 CTE 扫描取全部 id，避免每条规则全表扫描（N+1）。
    let others: HashSet<String> = rule_rows
        .iter()
        .map(|(a, b, _, _, _)| norm(if word == a.as_str() { b.as_str() } else { a.as_str() }))
        .filter(|x| x != &norm(&word) && !x.is_empty())
        .collect();
    if others.is_empty() {
        return Ok(());
    }
    let Some((cte, view)) = cte_view_of(table) else {
        return Err("INVALID_TABLE".into());
    };
    let list = others
        .iter()
        .map(|s| format!("'{}'", s.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(",");
    let sql = format!(
        "{cte} SELECT id, german_word FROM {view} WHERE lower(trim(german_word)) IN ({list})"
    );
    let mut ws = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
    let mut by_word: HashMap<String, Vec<i64>> = HashMap::new();
    for row in ws.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?)))
        .map_err(|e| e.to_string())?
    {
        let (wid, w) = row.map_err(|e| e.to_string())?;
        if let Some(w) = w {
            by_word.entry(norm(&w)).or_default().push(wid);
        }
    }
    drop(ws);

    // 本词的场景 membership 对全部规则恒定，按 (main,sub) 缓存；对端同样去重。
    let mut self_scene: HashMap<(String, String), bool> = HashMap::new();
    let mut other_scene: HashMap<(i64, String, String), bool> = HashMap::new();
    let mut pending = Vec::new();
    for (a, b, kind, main, sub) in rule_rows {
        let other = norm(if word == a { b.as_str() } else { a.as_str() });
        let Some(ids) = by_word.get(&other) else { continue };
        let self_ok = *self_scene
            .entry((main.clone(), sub.clone()))
            .or_insert_with(|| has_scene(conn, table, id, &main, &sub).unwrap_or(false));
        if !self_ok {
            continue;
        }
        for &other_id in ids {
            if other_id == id {
                continue;
            }
            let ok = *other_scene
                .entry((other_id, main.clone(), sub.clone()))
                .or_insert_with(|| has_scene(conn, table, other_id, &main, &sub).unwrap_or(false));
            if ok {
                pending.push((other_id, kind.clone(), main.clone(), sub.clone()));
            }
        }
    }
    for (other_id, kind, main, sub) in pending {
        insert_relation_pair(conn, table, id, other_id, &kind, &main, &sub)?;
    }
    Ok(())
}

/// 首次回填后一次性解析全部对照词关系。
/// 老实现逐词调用 resolve_relations_for，每个词又按规则逐词跑合并 CTE 查 id；
/// 这里把「拼写→id」「已有场景」和规则表各读一次，全在内存里配对。
pub fn resolve_all_relations(conn: &Connection) -> Result<(), String> {
    let mut rule_stmt = conn.prepare_cached(
        "SELECT word_a, word_b, relation_type, main_id, sub_id FROM main.word_relation_rule",
    ).map_err(|e| e.to_string())?;
    let rules: Vec<(String, String, String, String, String)> = rule_stmt.query_map([], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
    }).map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    drop(rule_stmt);

    for table in ["words", "verbs", "adjectives", "special_words"] {
        let Some((cte, view)) = cte_view_of(table) else {
            return Err("INVALID_TABLE".into());
        };
        let mut by_word: HashMap<String, Vec<i64>> = HashMap::new();
        let sql = format!("{cte} SELECT id, german_word FROM {view}");
        let mut word_stmt = conn.prepare_cached(&sql).map_err(|e| e.to_string())?;
        for row in word_stmt.query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
        }).map_err(|e| e.to_string())? {
            let (id, word) = row.map_err(|e| e.to_string())?;
            if let Some(w) = word {
                let w = norm(&w);
                if !w.is_empty() {
                    by_word.entry(w).or_default().push(id);
                }
            }
        }
        drop(word_stmt);

        let mut scenes: HashSet<(i64, String, String)> = HashSet::new();
        let mut scene_stmt = conn.prepare_cached(
            "SELECT row_id, main_id, sub_id FROM main.word_scene WHERE table_name=?1",
        ).map_err(|e| e.to_string())?;
        for row in scene_stmt.query_map(params![table], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        }).map_err(|e| e.to_string())? {
            scenes.insert(row.map_err(|e| e.to_string())?);
        }
        drop(scene_stmt);

        let mut pair_stmt = conn.prepare_cached(
            "INSERT OR IGNORE INTO main.word_relation(table_name, word_id, related_id, relation_type, main_id, sub_id) \
             VALUES(?1,?2,?3,?4,?5,?6)",
        ).map_err(|e| e.to_string())?;
        for (word, ids) in &by_word {
            for (a, b, kind, main, sub) in &rules {
                let other = if word == a { b } else if word == b { a } else { continue };
                if other == word {
                    continue;
                }
                let Some(other_ids) = by_word.get(other) else { continue };
                for id in ids {
                    if !scenes.contains(&(*id, main.clone(), sub.clone())) {
                        continue;
                    }
                    for other_id in other_ids {
                        if *other_id == *id
                            || !scenes.contains(&(*other_id, main.clone(), sub.clone()))
                        {
                            continue;
                        }
                        pair_stmt.execute(params![table, id, other_id, kind, main, sub])
                            .map_err(|e| format!("对照词关系写入失败: {e}"))?;
                        pair_stmt.execute(params![table, other_id, id, kind, main, sub])
                            .map_err(|e| format!("对照词关系写入失败: {e}"))?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn has_manual(conn: &Connection, table: &str, id: i64) -> Result<bool, String> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM main.word_scene WHERE table_name=?1 AND row_id=?2 AND source='manual'",
        params![table, id],
        |r| r.get(0),
    ).map_err(|e| e.to_string())?;
    Ok(n > 0)
}

/// 导入/新增后自动匹配；若用户已手动选择场景则不覆盖。
pub fn auto_match(conn: &Connection, table: &str, id: i64) -> Result<(), String> {
    if cte_view_of(table).is_none() {
        return Err("INVALID_TABLE".into());
    }
    if has_manual(conn, table, id)? {
        return Ok(());
    }
    let Some(row) = row_text_by_id(conn, table, id)? else {
        return Ok(());
    };
    let scenes = classify_texts(conn, &row.texts)?;
    conn.execute(
        "DELETE FROM main.word_scene WHERE table_name=?1 AND row_id=?2 AND source='auto'",
        params![table, id],
    ).map_err(|e| e.to_string())?;
    insert_scenes(conn, table, id, &scenes, "auto")?;
    resolve_relations_for(conn, table, id)
}

/// 编辑后刷新：手动场景保留，自动场景按新释义重算；随后重建对照词关系。
pub fn refresh_after_edit(conn: &Connection, table: &str, id: i64) -> Result<(), String> {
    conn.execute(
        "DELETE FROM main.word_relation WHERE table_name=?1 AND (word_id=?2 OR related_id=?2)",
        params![table, id],
    ).map_err(|e| e.to_string())?;
    if !has_manual(conn, table, id)? {
        auto_match(conn, table, id)?;
    }
    resolve_relations_for(conn, table, id)
}

/// 首次启动时为存量词回填；已有任意场景关系则跳过（避免覆盖用户选择）。
pub fn backfill_if_empty(conn: &Connection) -> Result<(), String> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM main.word_scene", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if n > 0 {
        return Ok(());
    }
    conn.execute_batch("BEGIN").map_err(|e| format!("BEGIN_FAILED: {e}"))?;
    let out = (|| -> Result<(), String> {
        let rules = SceneRules::load(conn)?;
        for table in ["words", "verbs", "adjectives", "special_words"] {
            for row in row_texts(conn, table)? {
                let scenes = rules.classify(&row.texts)?;
                insert_scenes(conn, table, row.id, &scenes, "auto")?;
            }
        }
        resolve_all_relations(conn)?;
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

/// 分类体系升级：清理旧兜底场景、改名具体场景，并重算所有自动场景；手动选择保持不变。
/// v6→v7：旧「基数序数与倍数分数」拆为基数词/序数词/倍数分数词。
/// 按词形把用户手工选中的旧场景归属迁到新子场景（保留 manual 语义），
/// 自动归属行删除后由后续全量重算重建到新子场景。
fn remap_legacy_quantity_sub(conn: &Connection) -> Result<(), String> {
    let tax = taxonomy()?;
    let mut targets: Vec<(String, HashSet<String>)> = Vec::new();
    for m in &tax.mains {
        if m.id == "quantity_measure" {
            for s in &m.subs {
                if matches!(s.id.as_str(), "quantity_measure_cardinal" | "quantity_measure_ordinal" | "quantity_measure_fraction") {
                    targets.push((s.id.clone(), s.exact_words.iter().map(|w| norm(w)).collect()));
                }
            }
        }
    }
    let rows: Vec<(String, i64, String)> = conn
        .prepare_cached("SELECT table_name, row_id, source FROM main.word_scene WHERE sub_id='quantity_measure_g1'")
        .map_err(|e| e.to_string())?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    for (table, id, source) in rows {
        let form = row_text_by_id(conn, &table, id)?
            .and_then(|r| r.texts.first().cloned())
            .unwrap_or_default();
        let target = targets
            .iter()
            .find(|(_, words)| words.contains(&form))
            .map(|(sid, _)| sid.as_str())
            .unwrap_or("quantity_measure_cardinal");
        if source == "manual" {
            conn.execute(
                "UPDATE OR IGNORE main.word_scene SET sub_id=?1, main_id='quantity_measure' \
                 WHERE table_name=?2 AND row_id=?3 AND sub_id='quantity_measure_g1'",
                params![target, table, id],
            )
            .map_err(|e| e.to_string())?;
        }
        conn.execute(
            "DELETE FROM main.word_scene WHERE table_name=?1 AND row_id=?2 AND sub_id='quantity_measure_g1'",
            params![table, id],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn migrate_taxonomy(conn: &Connection) -> Result<(), String> {
    let current: Option<String> = conn.query_row(
        "SELECT value FROM main.scene_meta WHERE key='taxonomy_version'",
        [], |r| r.get(0),
    ).optional().map_err(|e| e.to_string())?;
    let expected = TAXONOMY_VERSION.to_string();
    if current.as_deref() == Some(expected.as_str()) {
        return Ok(());
    }
    conn.execute_batch("BEGIN").map_err(|e| format!("BEGIN_FAILED: {e}"))?;
    let out = (|| -> Result<(), String> {
        // v6→v7：旧数量场景手工归属先按词形迁到 3 个新子场景，避免后续清理误删。
        // v7→v8 / v8→v9：新增子场景、精确词与关键词规则由 ensure_seed 写入；下方全量重算自动场景。
        remap_legacy_quantity_sub(conn)?;
        // 清理已从 taxonomy 移除的场景（如细分后清空的父场景）在各类表中的残留。
        // 按当前 taxonomy 的有效 sub 集合做差集，保证不误伤手动场景与细分场景。
        let tax = taxonomy()?;
        let valid: Vec<String> = tax.mains.iter()
            .flat_map(|m| m.subs.iter().map(|s| s.id.clone()))
            .collect();
        let placeholders = vec!["?"; valid.len()].join(",");
        let params: Vec<&dyn rusqlite::ToSql> = valid.iter()
            .map(|s| s as &dyn rusqlite::ToSql).collect();
        let sql = format!("DELETE FROM main.scene_sub WHERE id NOT IN ({placeholders})");
        conn.execute(&sql, params.as_slice()).map_err(|e| format!("清理失效场景 scene_sub 失败: {e}"))?;
        for table in ["scene_rule", "word_relation_rule", "word_relation", "word_scene"] {
            let sql = format!("DELETE FROM main.{table} WHERE sub_id NOT IN ({placeholders})");
            conn.execute(&sql, params.as_slice()).map_err(|e| format!("清理失效场景 {table} 失败: {e}"))?;
        }
        // 兜底场景整体删除，包括用户曾手动选中的旧“其他词语”。
        for sql in [
            "DELETE FROM main.word_scene WHERE sub_id='other_words'",
            "DELETE FROM main.word_relation WHERE sub_id='other_words'",
            "DELETE FROM main.word_relation_rule WHERE sub_id='other_words'",
            "DELETE FROM main.scene_rule WHERE sub_id='other_words'",
            "DELETE FROM main.scene_sub WHERE id='other_words'",
        ] {
            conn.execute(sql, []).map_err(|e| format!("清理兜底场景失败: {e}"))?;
        }
        // 旧分类名升级为语义更明确的具体场景 id。
        for (old, new) in [
            ("other_professions", "technical_service_professions"),
            ("other_continent_countries", "non_european_countries"),
            ("other_european_cities", "european_cities_outside_dach"),
        ] {
            for sql in [
                "UPDATE OR IGNORE main.word_scene SET sub_id=?2 WHERE sub_id=?1",
                "UPDATE OR IGNORE main.word_relation SET sub_id=?2 WHERE sub_id=?1",
                "UPDATE OR IGNORE main.word_relation_rule SET sub_id=?2 WHERE sub_id=?1",
                "UPDATE OR IGNORE main.scene_rule SET sub_id=?2 WHERE sub_id=?1",
            ] {
                conn.execute(sql, params![old, new])
                    .map_err(|e| format!("升级场景 id 失败: {e}"))?;
            }
            conn.execute("DELETE FROM main.scene_sub WHERE id=?1", params![old])
                .map_err(|e| format!("删除旧场景 id 失败: {e}"))?;
        }
        // 对照词按最新场景重算；用户手动场景保留。
        conn.execute("DELETE FROM main.word_relation", [])
            .map_err(|e| e.to_string())?;
        let rules = SceneRules::load(conn)?;
        for table in ["words", "verbs", "adjectives", "special_words"] {
            for row in row_texts(conn, table)? {
                if has_manual(conn, table, row.id)? {
                    continue;
                }
                conn.execute(
                    "DELETE FROM main.word_scene WHERE table_name=?1 AND row_id=?2 AND source='auto'",
                    params![table, row.id],
                ).map_err(|e| e.to_string())?;
                let scenes = rules.classify(&row.texts)?;
                insert_scenes(conn, table, row.id, &scenes, "auto")?;
            }
        }
        resolve_all_relations(conn)?;
        conn.execute(
            "INSERT OR REPLACE INTO main.scene_meta(key, value) VALUES('taxonomy_version', ?1)",
            params![TAXONOMY_VERSION.to_string()],
        ).map_err(|e| e.to_string())?;
        Ok(())
    })();
    let res = match out {
        Ok(()) => conn.execute_batch("COMMIT").map_err(|e| format!("COMMIT_FAILED: {e}")),
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(e)
        }
    };
    if res.is_ok() {
        invalidate_rules_cache();
    }
    res
}

/// base 行复制为 overlay 副本时迁移场景关系；新 id 无场景时自动匹配。
pub fn migrate_scenes(conn: &Connection, table: &str, old_id: i64, new_id: i64) -> Result<(), String> {
    conn.execute(
        "UPDATE OR IGNORE main.word_scene SET row_id=?1 WHERE table_name=?2 AND row_id=?3",
        params![new_id, table, old_id],
    ).map_err(|e| format!("MIGRATE_SCENE_FAILED: {e}"))?;
    if has_manual(conn, table, new_id)? {
        return Ok(());
    }
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM main.word_scene WHERE table_name=?1 AND row_id=?2",
        params![table, new_id],
        |r| r.get(0),
    ).map_err(|e| e.to_string())?;
    if n == 0 {
        auto_match(conn, table, new_id)?;
    }
    resolve_relations_for(conn, table, new_id)?;
    Ok(())
}

/// 删除词时清理场景关系，恢复时按快照 id 回填（由调用方决定是否使用）。
pub fn delete_scenes(conn: &Connection, table: &str, id: i64) -> Result<(), String> {
    conn.execute(
        "DELETE FROM main.word_scene WHERE table_name=?1 AND row_id=?2",
        params![table, id],
    ).map_err(|e| e.to_string())?;
    conn.execute(
        "DELETE FROM main.word_relation WHERE table_name=?1 AND (word_id=?2 OR related_id=?2)",
        params![table, id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

fn valid_scenes(conn: &Connection, scenes: &[SceneSelection]) -> Result<(), String> {
    let mut stmt = conn.prepare_cached(
        "SELECT COUNT(*) FROM main.scene_sub WHERE id=?1 AND main_id=?2",
    ).map_err(|e| e.to_string())?;
    for s in scenes {
        let n: i64 = stmt.query_row(params![s.sub_id, s.main_id], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err(format!("INVALID_SCENE: {}.{}", s.main_id, s.sub_id));
        }
    }
    Ok(())
}

/// 手动重选场景：整体替换，source 记为 manual，不再被自动匹配覆盖。
pub fn set_scenes(
    conn: &Connection,
    table: &str,
    id: i64,
    scenes: &[SceneSelection],
) -> Result<(), String> {
    if cte_view_of(table).is_none() {
        return Err("INVALID_TABLE".into());
    }
    valid_scenes(conn, scenes)?;
    conn.execute_batch("BEGIN").map_err(|e| format!("BEGIN_FAILED: {e}"))?;
    let out = (|| -> Result<(), String> {
        conn.execute(
            "DELETE FROM main.word_scene WHERE table_name=?1 AND row_id=?2",
            params![table, id],
        ).map_err(|e| e.to_string())?;
        // 空选择表示交给自动匹配重新决定，避免出现“无场景”的单词。
        conn.execute(
            "DELETE FROM main.word_relation WHERE table_name=?1 AND (word_id=?2 OR related_id=?2)",
            params![table, id],
        ).map_err(|e| e.to_string())?;
        if scenes.is_empty() {
            auto_match(conn, table, id)?;
        } else {
            insert_scenes(conn, table, id, scenes, "manual")?;
            resolve_relations_for(conn, table, id)?;
        }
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

pub fn get_scenes(conn: &Connection, table: &str, id: i64) -> Result<Vec<WordSceneInfo>, String> {
    let sql = "SELECT ws.main_id, ws.sub_id, ws.source, m.name_zh, m.name_en, m.name_de, \
               s.name_zh, s.name_en, s.name_de \
               FROM main.word_scene ws \
               JOIN main.scene_main m ON m.id = ws.main_id \
               JOIN main.scene_sub s ON s.id = ws.sub_id \
               WHERE ws.table_name=?1 AND ws.row_id=?2 \
               ORDER BY ws.source DESC, m.sort_order, s.sort_order";
    let mut stmt = conn.prepare_cached(sql).map_err(|e| e.to_string())?;
    let rows = stmt.query_map(params![table, id], |r| Ok(WordSceneInfo {
        main_id: r.get(0)?,
        sub_id: r.get(1)?,
        source: r.get(2)?,
        main_name_zh: r.get(3)?,
        main_name_en: r.get(4)?,
        main_name_de: r.get(5)?,
        sub_name_zh: r.get(6)?,
        sub_name_en: r.get(7)?,
        sub_name_de: r.get(8)?,
    })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// 场景列表（含当前功能下的词数），供前端“自选场景”与单词管理编辑使用。
/// cross_table=true 时按四表合并视图统计所有来源表的关联词数；
/// `cte_view` 可覆盖统计口径，复数识别只统计有复数词形的名词（ALL_PLURAL_CTE / v_all_plural）。
pub fn list_scenes_of(
    conn: &Connection,
    table: &str,
    cross_table: bool,
    cte_view: Option<(&'static str, &'static str)>,
) -> Result<Vec<SceneMainInfo>, String> {
    let Some((cte, view)) = cte_view else {
        return Err("INVALID_TABLE".into());
    };
    // 一次 GROUP BY 拿到全部子场景词数：老实现按 160 个子场景逐个跑带合并 CTE 的
    // COUNT(*)，真实词库上单次 list_scenes 要 40 秒以上并一直占着连接锁，会把
    // 同页的 get_learning_counts/list_modules 全部堵住，界面表现为三档计数为 0 + 未响应。
    let (count_sql, count_params): (String, Vec<&dyn rusqlite::ToSql>) = if cross_table {
        (
            format!(
                "{} SELECT ws.sub_id, COUNT(*) FROM main.word_scene ws \
                 JOIN v_cross_all w ON w.id = ws.row_id AND ws.table_name = w.src_table GROUP BY ws.sub_id",
                crate::db::all_cross_cte()
            ),
            vec![],
        )
    } else {
        (
            format!(
                "{cte} SELECT ws.sub_id, COUNT(*) FROM main.word_scene ws \
                 JOIN {view} w ON w.id = ws.row_id WHERE ws.table_name=?1 GROUP BY ws.sub_id"
            ),
            vec![&table],
        )
    };
    let mut count_stmt = conn.prepare_cached(&count_sql).map_err(|e| e.to_string())?;
    let counts: HashMap<String, i64> = count_stmt
        .query_map(count_params.as_slice(), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?
        .into_iter()
        .collect();
    let mut mains_stmt = conn.prepare_cached(
        "SELECT id, name_zh, name_en, name_de FROM main.scene_main ORDER BY sort_order",
    ).map_err(|e| e.to_string())?;
    let mains: Vec<(String, String, String, String)> = mains_stmt.query_map([], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
    }).map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())?;

    // 一次取回全部子类按 main_id 分组（此前逐主类各查一遍，审计修复·N+1#6）。
    let mut subs_stmt = conn.prepare_cached(
        "SELECT main_id, id, name_zh, name_en, name_de FROM main.scene_sub ORDER BY main_id, sort_order",
    ).map_err(|e| e.to_string())?;
    let all_subs: Vec<(String, String, String, String, String)> = subs_stmt.query_map([], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
    }).map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    let mut by_main: HashMap<String, Vec<(String, String, String, String)>> = HashMap::new();
    for (smid, sid, szh, sen, sde) in all_subs {
        by_main.entry(smid).or_default().push((sid, szh, sen, sde));
    }
    let mut out = Vec::new();
    for (mid, mzh, men, mde) in mains {
        let subs = by_main.remove(&mid).unwrap_or_default();
        let mut main_count = 0;
        let mut sub_infos = Vec::new();
        for (sid, szh, sen, sde) in subs {
            let count = *counts.get(&sid).unwrap_or(&0);
            main_count += count;
            sub_infos.push(SceneSubInfo {
                id: sid,
                main_id: mid.clone(),
                name_zh: szh,
                name_en: sen,
                name_de: sde,
                count,
            });
        }
        out.push(SceneMainInfo {
            id: mid,
            name_zh: mzh,
            name_en: men,
            name_de: mde,
            count: main_count,
            subs: sub_infos,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE scene_main(id TEXT PRIMARY KEY, name_zh TEXT, name_en TEXT, name_de TEXT, sort_order INTEGER);
             CREATE TABLE scene_sub(id TEXT PRIMARY KEY, main_id TEXT, name_zh TEXT, name_en TEXT, name_de TEXT, sort_order INTEGER);
             CREATE TABLE scene_rule(match_text TEXT, main_id TEXT, sub_id TEXT, kind TEXT, score INTEGER);
             CREATE TABLE scene_meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE word_scene(table_name TEXT, row_id INTEGER, main_id TEXT, sub_id TEXT, source TEXT,
               UNIQUE(table_name,row_id,main_id,sub_id));
             CREATE TABLE word_relation_rule(word_a TEXT, word_b TEXT, relation_type TEXT, main_id TEXT, sub_id TEXT,
               UNIQUE(word_a,word_b,relation_type,main_id,sub_id));
             CREATE TABLE word_relation(table_name TEXT, word_id INTEGER, related_id INTEGER, relation_type TEXT,
               main_id TEXT, sub_id TEXT,
               PRIMARY KEY(table_name,word_id,related_id,relation_type,main_id,sub_id));",
        ).unwrap();
        ensure_seed(&conn).unwrap();
        conn
    }

    #[test]
    fn seed_has_all_three_languages_and_legacy_aliases() {
        let conn = test_conn();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM scene_main", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 40);
        let subs: i64 = conn.query_row("SELECT COUNT(*) FROM scene_sub", [], |r| r.get(0)).unwrap();
        assert!(subs >= 120, "语义子场景应已写入，实际仅 {subs} 个");
        let exact: i64 = conn.query_row(
            "SELECT COUNT(*) FROM scene_rule WHERE score>=100", [], |r| r.get(0),
        ).unwrap();
        assert!(exact > 1000, "细分场景精确词规则应已写入，实际仅 {exact} 条");
        let fallback: i64 = conn.query_row(
            "SELECT COUNT(*) FROM scene_sub WHERE id='other_words'", [], |r| r.get(0),
        ).unwrap();
        assert_eq!(fallback, 0, "不允许存在其他词兜底场景");
        let alias: i64 = conn.query_row(
            "SELECT COUNT(*) FROM scene_rule WHERE kind='alias' AND match_text='haus'", [], |r| r.get(0),
        ).unwrap();
        assert!(alias > 0);
        let rels: i64 = conn.query_row("SELECT COUNT(*) FROM word_relation_rule", [], |r| r.get(0)).unwrap();
        assert!(rels >= 40);
    }

    /// taxonomy 升级会留下没有子场景的旧主场景；ensure_seed 必须幂等回收它们，
    /// 但仍保留被任何表引用的主场景，避免误删历史数据。
    #[test]
    fn ensure_seed_removes_only_unreferenced_orphan_main_scenes() {
        let conn = test_conn();
        let tax = taxonomy().unwrap();
        let valid_main = tax.mains[0].id.clone();
        let valid_sub = tax.mains[0].subs[0].id.clone();
        conn.execute(
            "INSERT INTO main.scene_main(id,name_zh,name_en,name_de,sort_order) VALUES('legacy_empty','旧空壳','Legacy Empty','Leer',999)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO main.scene_main(id,name_zh,name_en,name_de,sort_order) VALUES('legacy_referenced','有引用','Legacy Ref','Ref',998)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO main.scene_rule(match_text,main_id,sub_id,kind,score) VALUES('legacyref',?1,?2,'keyword',1)",
            params!["legacy_referenced", valid_sub],
        ).unwrap();

        ensure_seed(&conn).unwrap();

        let orphan: i64 = conn.query_row(
            "SELECT COUNT(*) FROM main.scene_main WHERE id='legacy_empty'", [], |r| r.get(0),
        ).unwrap();
        assert_eq!(orphan, 0, "无子场景且无引用的旧主场景应被清理");
        let referenced: i64 = conn.query_row(
            "SELECT COUNT(*) FROM main.scene_main WHERE id='legacy_referenced'", [], |r| r.get(0),
        ).unwrap();
        assert_eq!(referenced, 1, "仍被引用的主场景必须保留");
        let valid: i64 = conn.query_row(
            "SELECT COUNT(*) FROM main.scene_main WHERE id=?1", [&valid_main], |r| r.get(0),
        ).unwrap();
        assert_eq!(valid, 1, "当前 taxonomy 的主场景不得被删除");
    }

    #[test]
    fn migrate_taxonomy_clears_fallback_and_keeps_manual_scenes() {
        let conn = crate::db::tests::setup_writable_layered_db("scene_taxonomy_migrate");
        conn.execute(
            "INSERT INTO base.words(id,german_word,gender,meaning_zh,word_class) VALUES(900001,'Haus','der','房子','noun'),(900002,'Hund','der','狗','noun')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO scene_sub(id,main_id,name_zh,name_en,name_de,sort_order) VALUES('other_words','abstract_concepts','其他词语','Other Words','Sonstige Wörter',99)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO word_scene(table_name,row_id,main_id,sub_id,source) VALUES\
             ('words',900001,'cognition_perception','cognition_perception_g1','manual'),\
             ('words',900001,'abstract_concepts','other_words','auto'),\
             ('words',900002,'abstract_concepts','other_words','auto')",
            [],
        ).unwrap();

        migrate_taxonomy(&conn).unwrap();

        let fallback: i64 = conn.query_row(
            "SELECT COUNT(*) FROM word_scene WHERE sub_id='other_words'", [], |r| r.get(0),
        ).unwrap();
        assert_eq!(fallback, 0, "升级后不得残留其他词兜底场景");
        let manual: i64 = conn.query_row(
            "SELECT COUNT(*) FROM word_scene WHERE table_name='words' AND row_id=900001 \
             AND main_id='cognition_perception' AND sub_id='cognition_perception_g1' AND source='manual'",
            [], |r| r.get(0),
        ).unwrap();
        assert_eq!(manual, 1, "用户手动场景必须保留");
        let auto: i64 = conn.query_row(
            "SELECT COUNT(*) FROM word_scene WHERE table_name='words' AND row_id=900002 \
             AND main_id='animals_plants' AND sub_id='animals_plants_g1' AND source='auto'",
            [], |r| r.get(0),
        ).unwrap();
        assert_eq!(auto, 1, "自动场景应按新分类体系重算到细分场景");
    }

    #[test]
    fn list_scenes_groups_counts_in_one_pass() {
        let conn = crate::db::tests::setup_writable_layered_db("scene_list_counts");
        conn.execute(
            "INSERT INTO base.words(id,german_word,gender,meaning_zh,word_class) VALUES(900001,'Haus','der','房子','noun'),(900002,'Hund','der','狗','noun')",
            [],
        ).unwrap();
        conn.execute_batch(
            "INSERT INTO word_scene(table_name,row_id,main_id,sub_id,source) VALUES \
             ('words',900001,'animals_plants','animals_plants_g1','auto'), \
             ('words',900002,'animals_plants','animals_plants_g1','auto'), \
             ('words',900001,'cognition_perception','cognition_perception_g1','manual');",
        ).unwrap();

        let mains = list_scenes_of(&conn, "words", false, cte_view_of("words")).unwrap();
        let animals = mains.iter().find(|m| m.id == "animals_plants").unwrap();
        assert_eq!(animals.count, 2, "主场景词数应按子场景汇总");
        assert_eq!(
            animals.subs.iter().find(|s| s.id == "animals_plants_g1").unwrap().count,
            2,
            "子场景词数应来自一次性 GROUP BY",
        );
        let cognition = mains.iter().find(|m| m.id == "cognition_perception").unwrap();
        assert_eq!(
            cognition.subs.iter().find(|s| s.id == "cognition_perception_g1").unwrap().count,
            1,
            "手动场景词数也应计入",
        );
    }

    #[test]
    #[ignore = "需要本机 overlay.db，且在临时副本上做全量回填；手动运行验证"]
    fn backfill_copied_overlay_creates_scene_relations() {
        let Some(appdata) = std::env::var("APPDATA").ok() else {
            return;
        };
        let overlay = std::path::Path::new(&appdata)
            .join("com.yougerm.app")
            .join("yougerm_overlay.db");
        if !overlay.exists() {
            return;
        }
        let temp = std::env::temp_dir().join(format!("yg_scene_backfill_{}.db", std::process::id()));
        let _ = std::fs::remove_file(&temp);
        std::fs::copy(&overlay, &temp).unwrap();
        for suffix in ["-wal", "-shm"] {
            let mut src_name = overlay.clone().into_os_string();
            src_name.push(suffix);
            let src = std::path::PathBuf::from(src_name);
            if src.exists() {
                let mut dst_name = temp.clone().into_os_string();
                dst_name.push(suffix);
                let _ = std::fs::copy(src, std::path::PathBuf::from(dst_name));
            }
        }
        let dst = Connection::open(&temp).unwrap();

        let base = std::fs::canonicalize("resources/base.db").unwrap();
        let attach = format!(
            "ATTACH DATABASE '{}' AS base",
            base.display().to_string().replace('\'', "''")
        );
        dst.execute_batch(&format!("PRAGMA foreign_keys=ON; {attach}")).unwrap();
        dst.execute_batch(crate::db::OVERLAY_SCHEMA).unwrap();
        ensure_seed(&dst).unwrap();
        migrate_taxonomy(&dst).unwrap();
        backfill_if_empty(&dst).unwrap();

        let words: i64 = dst.query_row("SELECT COUNT(*) FROM main.word_scene", [], |r| r.get(0)).unwrap();
        let rels: i64 = dst.query_row("SELECT COUNT(*) FROM main.word_relation", [], |r| r.get(0)).unwrap();
        let integrity: String = dst.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
        eprintln!("回填验证: word_scene={words}, word_relation={rels}, integrity={integrity}");
        assert_eq!(integrity, "ok");
        assert!(words > 9000, "四类词场景关系数不足: {words}");
        assert!(rels > 0, "同场景对照词关系应至少解析出一组");
        let fallback_words: i64 = dst.query_row(
            "SELECT COUNT(*) FROM word_scene WHERE sub_id='other_words'", [], |r| r.get(0),
        ).unwrap();
        assert_eq!(fallback_words, 0, "回填后不得存在其他词兜底场景");
        drop(dst);
        let _ = std::fs::remove_file(&temp);
    }

    #[test]
    #[ignore = "需要本机 overlay.db，在临时副本上验证细分场景计数；手动运行验证"]
    fn subdivided_scene_counts_under_100_on_real_overlay() {
        let Some(appdata) = std::env::var("APPDATA").ok() else {
            return;
        };
        let overlay = std::path::Path::new(&appdata)
            .join("com.yougerm.app")
            .join("yougerm_overlay.db");
        if !overlay.exists() {
            return;
        }
        let temp = std::env::temp_dir().join(format!("yg_scene_counts_{}.db", std::process::id()));
        let _ = std::fs::remove_file(&temp);
        std::fs::copy(&overlay, &temp).unwrap();
        for suffix in ["-wal", "-shm"] {
            let mut src_name = overlay.clone().into_os_string();
            src_name.push(suffix);
            let src = std::path::PathBuf::from(src_name);
            if src.exists() {
                let mut dst_name = temp.clone().into_os_string();
                dst_name.push(suffix);
                let _ = std::fs::copy(src, std::path::PathBuf::from(dst_name));
            }
        }
        let dst = Connection::open(&temp).unwrap();
        let base = std::fs::canonicalize("resources/base.db").unwrap();
        let attach = format!(
            "ATTACH DATABASE '{}' AS base",
            base.display().to_string().replace('\'', "''")
        );
        dst.execute_batch(&format!("PRAGMA foreign_keys=ON; {attach}")).unwrap();
        dst.execute_batch(crate::db::OVERLAY_SCHEMA).unwrap();
        ensure_seed(&dst).unwrap();
        migrate_taxonomy(&dst).unwrap();
        backfill_if_empty(&dst).unwrap();

        let exact_rules: i64 = dst.query_row(
            "SELECT COUNT(*) FROM main.scene_rule WHERE score>=100", [], |r| r.get(0),
        ).unwrap();
        eprintln!("细分精确规则数: {exact_rules}");
        for table in ["words", "verbs", "adjectives", "special_words"] {
            let (cte, view) = cte_view_of(table).unwrap();
            let sql = format!(
                "{cte} SELECT ws.sub_id, COUNT(*) FROM main.word_scene ws \
                 JOIN {view} w ON w.id=ws.row_id WHERE ws.table_name=?1 GROUP BY ws.sub_id"
            );
            let mut stmt = dst.prepare_cached(&sql).unwrap();
            let rows = stmt.query_map(params![table], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            }).unwrap();
            let mut max_seen = (String::new(), 0);
            for row in rows {
                let (sub_id, n) = row.unwrap();
                // 基数词场景按用户口径作为例外，允许突破 100 词；其余细分场景仍须 <100。
                assert!(
                    sub_id == "quantity_measure_cardinal" || n < 100,
                    "{table}/{sub_id} 仍有 {n} 个词，应细分到 100 以下"
                );
                if n > max_seen.1 {
                    max_seen = (sub_id, n);
                }
            }
            eprintln!("{table} 最大子场景: {}={}", max_seen.0, max_seen.1);
        }
        drop(dst);
        let _ = std::fs::remove_file(&temp);
    }

    #[test]
    fn classify_real_base_has_full_coverage() {
        let Some(appdata) = std::env::var("APPDATA").ok() else {
            eprintln!("场景覆盖检查跳过：非 Windows 环境无 APPDATA");
            return;
        };
        let overlay = std::path::Path::new(&appdata)
            .join("com.yougerm.app")
            .join("yougerm_overlay.db");
        if !overlay.exists() {
            eprintln!("场景覆盖检查跳过：未找到 overlay.db");
            return;
        }
        let base = std::fs::canonicalize("resources/base.db").unwrap();
        let conn = Connection::open(&overlay).unwrap();
        let attach = format!(
            "ATTACH DATABASE '{}' AS base",
            base.display().to_string().replace('\'', "''")
        );
        conn.execute_batch(&attach).unwrap();
        let rules = SceneRules::load(&conn).unwrap();
        let mut total = 0usize;
        let mut fallback = 0usize;
        let mut multi = 0usize;
        let mut fallback_report = Vec::new();
        for table in ["words", "verbs", "adjectives", "special_words"] {
            let mut table_total = 0usize;
            let mut table_fallback = 0usize;
            let mut table_mains = HashSet::new();
            let mut table_subs = HashSet::new();
            let (cte, view) = cte_view_of(table).unwrap();
            let mut stmt = conn
                .prepare(&format!(
                    "{cte} SELECT w.german_word, w.meaning_zh, w.meaning_en FROM {view} w"
                ))
                .unwrap();
            let rows = stmt
                .query_map([], |r| {
                    Ok([
                        r.get::<_, Option<String>>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<String>>(2)?,
                    ])
                })
                .unwrap();
            for row in rows {
                let vals = row.unwrap();
                let word = vals[0].clone().unwrap_or_default();
                let texts: Vec<String> = vals
                    .into_iter()
                    .flatten()
                    .map(|s| norm(&s))
                    .filter(|s| !s.is_empty())
                    .collect();
                let scenes = match rules.classify(&texts) {
                    Ok(scenes) => scenes,
                    Err(e) => {
                        fallback += 1;
                        table_fallback += 1;
                        fallback_report.push(format!("{table}\t{word}\t{e}"));
                        continue;
                    }
                };
                assert!(!scenes.is_empty(), "{table} 存在无场景词");
                total += 1;
                table_total += 1;
                for s in &scenes {
                    table_mains.insert(s.main_id.clone());
                    table_subs.insert(s.sub_id.clone());
                }
                if scenes.len() > 1 {
                    multi += 1;
                }
            }
            eprintln!(
                "分类统计 {table}: total={table_total}, mains={}, subs={}, fallback={table_fallback}",
                table_mains.len(),
                table_subs.len()
            );
        }
        eprintln!("场景覆盖: total={total}, multi={multi}, no_match={fallback}");
        let report_path = std::env::temp_dir().join("yougerm_scene_fallback_report.txt");
        std::fs::write(&report_path, fallback_report.join("\n"))
            .expect("写入兜底词报告失败");
        eprintln!("完整兜底词报告: {}", report_path.display());
        assert!(total > 9000, "四类词合计应超过 9000，实际 {total}");
        assert_eq!(fallback, 0, "存在未命中具体场景的词: {fallback}/{total}");
    }

    #[test]
    fn classify_supports_multiple_scenes_and_rejects_no_match() {
        let conn = test_conn();
        let scenes = classify_texts(&conn, &["haus".into(), "房子 居住".into(), "house".into()]).unwrap();
        assert!(scenes.iter().any(|s| s.sub_id == "home_household_g1"));
        let scenes = classify_texts(&conn, &["laufen".into(), "跑".into(), "run".into()]).unwrap();
        // laufen 已被语义细分场景的 exact 规则接管（位移与行进移动）。
        assert!(
            scenes.iter().any(|s| s.sub_id.contains("_g")),
            "细分场景 exact 规则应接管该词，实际: {:?}",
            scenes.iter().map(|s| s.sub_id.as_str()).collect::<Vec<_>>()
        );
        let result = classify_texts(&conn, &["zzzzzzzzzz".into(), "yyyyyyyyyy".into()]);
        assert!(result.is_err(), "无语义命中的词必须报错，不允许创建兜底场景");
        assert!(result.unwrap_err().starts_with("NO_SCENE_MATCH"));
    }

    #[test]
    fn taxonomy_v8_covers_new_batch_and_semantic_keyword_layer() {
        let conn = test_conn();
        let exact: i64 = conn
            .query_row("SELECT COUNT(*) FROM scene_rule WHERE score=100", [], |r| r.get(0))
            .unwrap();
        assert!(exact >= 9668, "v8 精确场景规则应覆盖新增词，实际 {exact}");
        let keywords: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM scene_rule WHERE kind='keyword' AND score=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(keywords >= 900, "v8 应写入低权重语义关键词层，实际 {keywords}");

        // 本批 57 个新词全部具备精确归类（按其德语原形归一化）
        for word in [
            "abbruch", "abdruck", "abendmahl", "abfindung", "abgang", "abhandlung",
            "ablösung", "abneigung", "abrechnung", "abreibung", "abriegelung", "abruf",
            "abschaum", "absprung", "absturz", "abtei", "abteil", "abtreibung",
            "abzweigung", "adlige", "admiral", "adoption", "affengeräusch", "agenda",
            "ahn", "alarmstufe", "algorithmus", "alleingang", "allerletzte",
            "allgemeinheit", "allianz", "alptraum", "ambition", "analytiker", "anbau",
            "anblick", "anflug", "angelegenheit", "angesicht", "anhieb", "animation",
            "ankündigung", "anlauf", "anleihe", "anmerkung", "anomalie", "anordnung",
            "ansammlung", "anschein", "anschlag", "anspannung", "anspielung", "anstalt",
            "anstellung", "anstiftung", "anstoß", "anweisung",
        ] {
            let n: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM scene_rule WHERE match_text=?1 AND score=100",
                    params![word],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(n > 0, "新词缺少精确场景规则: {word}");
        }

        // 未收录的新词由低权重关键词层泛化归类（不恢复「其他词」兜底）
        let scenes = classify_texts(
            &conn,
            &[
                "zerstörung".into(),
                "破坏;损毁".into(),
                "destruction; demolition".into(),
            ],
        )
        .unwrap();
        assert!(
            scenes.iter().any(|s| s.sub_id == "actions_handling_g3"),
            "关键词层应把未收录的破坏/拆除类新词归入 actions_handling_g3，实际 {scenes:?}"
        );
    }

    #[test]
    fn taxonomy_v9_covers_c1_modules_with_new_sub_scenes() {
        let conn = test_conn();
        let subs: i64 = conn.query_row("SELECT COUNT(*) FROM scene_sub", [], |r| r.get(0)).unwrap();
        assert_eq!(subs, 134, "v9 应有 126 + 8 个 C1 子场景");
        let exact: i64 = conn
            .query_row("SELECT COUNT(*) FROM scene_rule WHERE score=100", [], |r| r.get(0))
            .unwrap();
        assert!(exact >= 12333, "v9 精确规则应覆盖 c1-word 16 组，实际 {exact}");
        for (word, expected) in [
            ("abbruch", "actions_handling_g3"),
            ("artillerie", "law_politics_g6"),
            ("kläger", "law_politics_g5"),
            ("beerdigung", "social_community_g4"),
            ("hepatitis", "body_health_life_g6"),
            ("geometrie", "science_research_g2"),
            ("auktion", "economy_finance_g6"),
            ("jacht", "transport_travel_g4"),
            ("granit", "nature_geography_g7"),
        ] {
            let scenes = classify_texts(&conn, &[word.into()]).unwrap();
            assert!(
                scenes.iter().any(|s| s.sub_id == expected),
                "{word} 应归入 {expected}，实际 {scenes:?}"
            );
        }
    }
}
