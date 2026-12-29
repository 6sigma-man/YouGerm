//! 双层数据库架构 (Base 只读 + Overlay 可写) 初始化与连接管理。
//!
//! - Base:  `resources/base.db`  随 exe 打包，只读，含初始 `words` 数据。
//! - Overlay: `%APPDATA%/com.yougerm.app/yougerm_overlay.db`  读写，含全部用户行为与增量词。
//! - 运行时把 base.db `ATTACH` 为 `base`，在 overlay 中创建合并视图 `v_all_words`。

use std::sync::Mutex;

use rusqlite::{params, Connection};
use tauri::Manager;
use tauri::path::BaseDirectory;

use crate::scene;

/// Overlay 库完整表结构（与 DBD.md 一致）。列顺序与 base 对应表对齐，供 UNION ALL。
/// 五功能：gender/noun 共用 `words`；verb→`verbs`；adjective→`adjectives`；special→`special_words`。
/// 用户行为表统一加 `feature` 维度（`word_id` 需与 `feature` 联合才能定位单词）。
pub(crate) const OVERLAY_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS users (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    is_admin INTEGER NOT NULL DEFAULT 0,
    is_temp_admin INTEGER NOT NULL DEFAULT 0,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS words (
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
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);
-- 阶段41：不再建唯一约束——导入时“去重”是可选项，关闭后允许同拼写重复录入。
-- 查重改由代码层负责（commands::load_seen 跨 base∪overlay 比对拼字），索引只保证检索性能。
CREATE INDEX IF NOT EXISTS idx_words_german_word ON words(german_word);

CREATE TABLE IF NOT EXISTS verbs (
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
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS idx_verbs_german_word ON verbs(german_word);

CREATE TABLE IF NOT EXISTS adjectives (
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
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS idx_adjectives_german_word ON adjectives(german_word);

CREATE TABLE IF NOT EXISTS special_words (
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
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS idx_special_words_german_word ON special_words(german_word);

CREATE TABLE IF NOT EXISTS test_records (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    feature TEXT NOT NULL DEFAULT 'gender',
    question_count INTEGER NOT NULL,
    correct_count INTEGER NOT NULL,
    accuracy REAL NOT NULL,
    duration_seconds INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS test_details (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    record_id INTEGER NOT NULL,
    feature TEXT NOT NULL DEFAULT 'gender',
    word_id INTEGER NOT NULL,
    user_answer TEXT,
    is_correct INTEGER NOT NULL CHECK(is_correct IN (0, 1)),
    answer_ms INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY (record_id) REFERENCES test_records(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_test_details_record ON test_details(record_id);

CREATE TABLE IF NOT EXISTS srs_plan (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    feature TEXT NOT NULL,
    word_id INTEGER NOT NULL,
    stage INTEGER NOT NULL DEFAULT 0,
    next_due INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(user_id, word_id, feature),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_srs_due ON srs_plan(user_id, feature, next_due);

CREATE TABLE IF NOT EXISTS srs_graduated (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    feature TEXT NOT NULL,
    word_id INTEGER NOT NULL,
    graduated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_srs_graduated_lookup ON srs_graduated(user_id, feature, word_id);

CREATE TABLE IF NOT EXISTS growth_stage (
    user_id INTEGER PRIMARY KEY,
    stage INTEGER NOT NULL,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS battle_progress (
    user_id INTEGER NOT NULL,
    feature TEXT NOT NULL,
    level INTEGER NOT NULL DEFAULT 0,
    wins INTEGER NOT NULL DEFAULT 0,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (user_id, feature),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS capsules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    note TEXT NOT NULL,
    open_at INTEGER NOT NULL,
    opened INTEGER NOT NULL DEFAULT 0,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS listen_progress (
    user_id INTEGER NOT NULL,
    word_id INTEGER NOT NULL,
    feature TEXT NOT NULL,
    mode TEXT NOT NULL,
    last_wrong TEXT NOT NULL DEFAULT '',
    seen_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME,
    PRIMARY KEY (user_id, word_id, feature, mode),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_listen_progress_mode ON listen_progress(user_id, feature, mode, word_id);

CREATE TABLE IF NOT EXISTS memory_records (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    feature TEXT NOT NULL,
    elapsed_sec INTEGER NOT NULL,
    pairs INTEGER NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_memory_best ON memory_records(user_id, feature, elapsed_sec);

CREATE TABLE IF NOT EXISTS mistake_book (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    feature TEXT NOT NULL DEFAULT 'gender',
    word_id INTEGER NOT NULL,
    last_wrong_answer TEXT,
    added_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(user_id, word_id, feature),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

-- 分级考试（CEFR A1-C1）：独立记录表，不污染 test_records 排行榜与「已测试」练习口径。
CREATE TABLE IF NOT EXISTS placement_exam_records (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    level TEXT NOT NULL,
    score INTEGER NOT NULL,
    max_score INTEGER NOT NULL DEFAULT 100,
    question_count INTEGER NOT NULL,
    correct_count INTEGER NOT NULL,
    grade TEXT NOT NULL,
    duration_seconds INTEGER NOT NULL DEFAULT 0,
    timed_out INTEGER NOT NULL DEFAULT 0,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_placement_records_user ON placement_exam_records(user_id, created_at DESC);

CREATE TABLE IF NOT EXISTS placement_exam_details (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    record_id INTEGER NOT NULL,
    section_key TEXT NOT NULL,
    feature TEXT NOT NULL,
    table_name TEXT NOT NULL,
    word_id INTEGER NOT NULL,
    german_word TEXT NOT NULL,
    meaning_zh TEXT,
    correct_answer TEXT NOT NULL,
    user_answer TEXT NOT NULL DEFAULT '',
    points INTEGER NOT NULL,
    earned INTEGER NOT NULL,
    FOREIGN KEY (record_id) REFERENCES placement_exam_records(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_placement_details_record ON placement_exam_details(record_id);

CREATE INDEX IF NOT EXISTS idx_records_rank
    ON test_records(user_id, feature, question_count, accuracy DESC, duration_seconds ASC);

CREATE TABLE IF NOT EXISTS learned_words (
    user_id INTEGER NOT NULL,
    feature TEXT NOT NULL DEFAULT 'gender',
    word_id INTEGER NOT NULL,
    learned_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (user_id, word_id, feature),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_learned_words_feature ON learned_words(user_id, feature, word_id);

-- 测试选围重置基线（非破坏）：某(用户+功能)一次「一键重置」写下 cleared_at，
-- 此后「已测试」只统计 created_at > cleared_at 的 test_records，历史/排行榜/SRS 均不删除。
-- 无此行时以 '0000-01-01' 为基线（全部历史均计入已测试）。
CREATE TABLE IF NOT EXISTS test_scope_reset (
    user_id INTEGER NOT NULL,
    feature TEXT NOT NULL,
    cleared_at DATETIME NOT NULL,
    -- 重置瞬间该(用户+功能)最大 test_records.id：解决 CURRENT_TIMESTAMP 秒级精度下同秒测试边界误判
    cleared_record_id INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, feature),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

-- 数据导入历史：每次 import_json 调用（成功或失败）写一行，供管理员页查询。
-- username/feature 为导入时快照；created_at 为 UTC（与其它表 CURRENT_TIMESTAMP 口径一致）。
CREATE TABLE IF NOT EXISTS import_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    username TEXT NOT NULL,
    feature TEXT NOT NULL,
    file_name TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('success', 'failed')),
    total INTEGER NOT NULL DEFAULT 0,
    skipped INTEGER NOT NULL DEFAULT 0,
    inserted INTEGER NOT NULL DEFAULT 0,
    -- 阶段41：本次导入是否开启单词去重（1=开，0=关，关时同拼写会重复新增）
    dedupe INTEGER NOT NULL DEFAULT 1,
    error_msg TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

-- 使用时长流水（阶段28）：每次登录建一行会话，心跳刷新 last_tick，退出时结算 duration。
-- 未正常退出（关进程）的会话统计口径：last_tick - started（最多低估一个心跳周期）。
-- 永久管理员不限时；普通用户与临时管理员的累计上限由后端 begin_usage 校验（30 分钟）。
CREATE TABLE IF NOT EXISTS usage_sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    started_at INTEGER NOT NULL,
    last_tick_at INTEGER NOT NULL,
    ended_at INTEGER,
    duration_seconds INTEGER,
    FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE
);

-- 单词管理（阶段31）覆盖表：base 行不可变，编辑/删除通过本表在四张合并 CTE 里屏蔽原行。
-- base_rowid = 被覆盖的 base 行 id；tombstone=1 表示删除，0 表示其 overlay 副本行为生效。
-- 阶段38 软删除约定（回收站）：
--   base_rowid > 0  有 base 原行；overlay_rowid=0 + row_snapshot 表示删的是编辑副本（行已物理删除，快照可还原）
--   base_rowid < 0  纯 overlay 增量词的墓碑，取 -row_id；行已物理删除，靠快照还原
--   row_snapshot    删除时整行 JSON 快照（含原 id），还原时按原 id 回插，用户进度不丢
--   为何不留行：隐藏行会占据 overlay 词表位置（阶段41 前有 UNIQUE(german_word, gender)，同名词再录入直接撞键）
--   deleted_at      删除时间（回收站展示）；恢复时置 NULL
CREATE TABLE IF NOT EXISTS word_edits (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    table_name TEXT NOT NULL CHECK(table_name IN ('words','verbs','adjectives','special_words')),
    base_rowid INTEGER NOT NULL,
    overlay_rowid INTEGER NOT NULL,
    tombstone INTEGER NOT NULL DEFAULT 0,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    deleted_at DATETIME,
    row_snapshot TEXT,
    UNIQUE(table_name, base_rowid)
);
CREATE INDEX IF NOT EXISTS idx_word_edits_overlay ON word_edits(table_name, overlay_rowid);

-- 场景分类（独立表）：不改动四张原词表，一词可对应多个「主场景/子场景」。
-- 场景名保留中/英/德三语，供前端按当前语言展示。
CREATE TABLE IF NOT EXISTS scene_main (
    id TEXT PRIMARY KEY,
    name_zh TEXT NOT NULL,
    name_en TEXT NOT NULL,
    name_de TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS scene_sub (
    id TEXT PRIMARY KEY,
    main_id TEXT NOT NULL REFERENCES scene_main(id) ON DELETE CASCADE,
    name_zh TEXT NOT NULL,
    name_en TEXT NOT NULL,
    name_de TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    UNIQUE(main_id, id)
);

-- 分类体系版本：场景定义升级后据此重算自动场景并清理旧兜底。
CREATE TABLE IF NOT EXISTS scene_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- 语义匹配规则：alias=旧 categories.json 词形精确命中（高权重），keyword=语义关键词。
CREATE TABLE IF NOT EXISTS scene_rule (
    match_text TEXT NOT NULL,
    main_id TEXT NOT NULL REFERENCES scene_main(id) ON DELETE CASCADE,
    sub_id TEXT NOT NULL REFERENCES scene_sub(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK(kind IN ('alias','keyword')),
    score INTEGER NOT NULL DEFAULT 1,
    UNIQUE(match_text, main_id, sub_id, kind)
);
CREATE INDEX IF NOT EXISTS idx_scene_rule_match ON scene_rule(match_text);

-- 单词与场景关系：table_name + row_id 定位四张词表中的有效行；source=auto/manual。
CREATE TABLE IF NOT EXISTS word_scene (
    table_name TEXT NOT NULL CHECK(table_name IN ('words','verbs','adjectives','special_words')),
    row_id INTEGER NOT NULL,
    main_id TEXT NOT NULL REFERENCES scene_main(id) ON DELETE CASCADE,
    sub_id TEXT NOT NULL REFERENCES scene_sub(id) ON DELETE CASCADE,
    source TEXT NOT NULL DEFAULT 'auto' CHECK(source IN ('auto','manual')),
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY(table_name, row_id, main_id, sub_id)
);
CREATE INDEX IF NOT EXISTS idx_word_scene_sub ON word_scene(table_name, sub_id);
CREATE INDEX IF NOT EXISTS idx_word_scene_word ON word_scene(table_name, row_id);

-- 同场景对照词规则（同义/近义/反义）：按德文拼写种下，导入/回填时解析到实际词行。
CREATE TABLE IF NOT EXISTS word_relation_rule (
    word_a TEXT NOT NULL,
    word_b TEXT NOT NULL,
    relation_type TEXT NOT NULL CHECK(relation_type IN ('synonym','near_synonym','antonym')),
    main_id TEXT NOT NULL REFERENCES scene_main(id) ON DELETE CASCADE,
    sub_id TEXT NOT NULL REFERENCES scene_sub(id) ON DELETE CASCADE,
    UNIQUE(word_a, word_b, relation_type, main_id, sub_id)
);
CREATE INDEX IF NOT EXISTS idx_word_relation_rule_a ON word_relation_rule(word_a);
CREATE INDEX IF NOT EXISTS idx_word_relation_rule_b ON word_relation_rule(word_b);

-- 已解析的对照词关系：只连接同一张词表、同一子场景下的两个词；双向各存一行便于查询。
CREATE TABLE IF NOT EXISTS word_relation (
    table_name TEXT NOT NULL CHECK(table_name IN ('words','verbs','adjectives','special_words')),
    word_id INTEGER NOT NULL,
    related_id INTEGER NOT NULL,
    relation_type TEXT NOT NULL CHECK(relation_type IN ('synonym','near_synonym','antonym')),
    main_id TEXT NOT NULL,
    sub_id TEXT NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY(table_name, word_id, related_id, relation_type, main_id, sub_id)
);
CREATE INDEX IF NOT EXISTS idx_word_relation_lookup ON word_relation(table_name, word_id, relation_type);
"#;

/// Overlay schema 版本。低于此值时一次性 DROP 并重建 4 张用户行为表（清历史）。
const SCHEMA_VERSION: i64 = 2;

/// 合并 Base + Overlay 全部单词的运行时 CTE（已剔除被 word_edits 覆盖/删除的 base 行）。
/// ⚠ SQLite 不允许持久化视图引用 ATTACH 库对象（"view ... cannot reference objects in database base"），
/// 因此不用 `CREATE VIEW`，改为每条查询前置此 CTE，统一以 `v_all_words` 之名查询（详见 BUG_SUM.md）。
/// ⚠ 阶段47（烘焙底包双份词 / 已删词复活）：发布底包把 overlay 行按**原 id**（≥ 1e6）烘进了 base，
/// 本机 overlay 仍留着同 id 的行。因此 base 分支额外挡两种：
///   ① base_rowid = -b.id 的墓碑（overlay 行被删后，烘焙副本不能把它放回来）；
///   ② 同 id 的 overlay 行仍在（烘焙副本与 overlay 原件只显示一份）。
/// 普通底包 id 均 < 1e6、overlay id 均 ≥ 1e6，两条新条件对旧库完全无影响。
pub const ALL_WORDS_CTE: &str = "WITH v_all_words AS (
    SELECT id, german_word, gender, phonetic, meaning_zh, meaning_en, single_format, plural_format, module, example_de, example_phonetic, example_zh, example_en, word_class, gender_recog, created_at FROM base.words b
    WHERE NOT EXISTS (SELECT 1 FROM main.word_edits e WHERE e.table_name = 'words' AND e.base_rowid = b.id AND e.tombstone = 1)
      AND NOT EXISTS (SELECT 1 FROM main.word_edits e2 WHERE e2.table_name = 'words' AND e2.base_rowid = b.id AND e2.tombstone = 0)
      AND NOT EXISTS (SELECT 1 FROM main.word_edits e4 WHERE e4.table_name = 'words' AND e4.base_rowid = -b.id AND e4.tombstone = 1)
      AND NOT EXISTS (SELECT 1 FROM main.words twin WHERE twin.id = b.id AND b.id >= 1000000)
    UNION ALL
    SELECT id, german_word, gender, phonetic, meaning_zh, meaning_en, single_format, plural_format, module, example_de, example_phonetic, example_zh, example_en, word_class, gender_recog, created_at FROM main.words m
    WHERE NOT EXISTS (SELECT 1 FROM main.word_edits e3 WHERE e3.table_name = 'words' AND e3.overlay_rowid = m.id AND e3.tombstone = 1)
)";

/// 复数识别专用的合并 CTE：在 words 合并结果上只保留「有复数形式」的名词。
/// `plural_format` 为 `-` / 空 的词无法出题（选项会退化成 `-`），必须在源头过滤；
/// 因此复数识别的练习范围是「有复数的名词」，比名词识记少。
pub const ALL_PLURAL_CTE: &str = "WITH v_all_plural AS (
    SELECT * FROM (
        SELECT id, german_word, gender, phonetic, meaning_zh, meaning_en, single_format, plural_format, module, example_de, example_phonetic, example_zh, example_en, word_class, gender_recog, created_at FROM base.words b
        WHERE NOT EXISTS (SELECT 1 FROM main.word_edits e WHERE e.table_name = 'words' AND e.base_rowid = b.id AND e.tombstone = 1)
          AND NOT EXISTS (SELECT 1 FROM main.word_edits e2 WHERE e2.table_name = 'words' AND e2.base_rowid = b.id AND e2.tombstone = 0)
          AND NOT EXISTS (SELECT 1 FROM main.word_edits e4 WHERE e4.table_name = 'words' AND e4.base_rowid = -b.id AND e4.tombstone = 1)
          AND NOT EXISTS (SELECT 1 FROM main.words twin WHERE twin.id = b.id AND b.id >= 1000000)
        UNION ALL
        SELECT id, german_word, gender, phonetic, meaning_zh, meaning_en, single_format, plural_format, module, example_de, example_phonetic, example_zh, example_en, word_class, gender_recog, created_at FROM main.words m
        WHERE NOT EXISTS (SELECT 1 FROM main.word_edits e3 WHERE e3.table_name = 'words' AND e3.overlay_rowid = m.id AND e3.tombstone = 1)
    ) WHERE TRIM(COALESCE(plural_format, '')) NOT IN ('', '-', '—', '–', '−')
)";

/// 合并 Base + Overlay 动词表的运行时 CTE。
pub const ALL_VERBS_CTE: &str = "WITH v_all_verbs AS (
    SELECT id, german_word, module, phonetic, meaning_zh, meaning_en, verb_type, separable, auxiliary, past_participle, third_person_singular_present, third_person_singular_past, original_format, example_de, example_phonetic, example_zh, example_en, word_class, conj_present_ich, conj_present_du, conj_present_er_es_sie, conj_present_ihr, conj_present_wir_sie_Sie, conj_past_ich, conj_past_du, conj_past_er_es_sie, conj_past_ihr, conj_past_wir_sie_Sie, created_at FROM base.verbs b
    WHERE NOT EXISTS (SELECT 1 FROM main.word_edits e WHERE e.table_name = 'verbs' AND e.base_rowid = b.id AND e.tombstone = 1)
      AND NOT EXISTS (SELECT 1 FROM main.word_edits e2 WHERE e2.table_name = 'verbs' AND e2.base_rowid = b.id AND e2.tombstone = 0)
      AND NOT EXISTS (SELECT 1 FROM main.word_edits e4 WHERE e4.table_name = 'verbs' AND e4.base_rowid = -b.id AND e4.tombstone = 1)
      AND NOT EXISTS (SELECT 1 FROM main.verbs twin WHERE twin.id = b.id AND b.id >= 1000000)
    UNION ALL
    SELECT id, german_word, module, phonetic, meaning_zh, meaning_en, verb_type, separable, auxiliary, past_participle, third_person_singular_present, third_person_singular_past, original_format, example_de, example_phonetic, example_zh, example_en, word_class, conj_present_ich, conj_present_du, conj_present_er_es_sie, conj_present_ihr, conj_present_wir_sie_Sie, conj_past_ich, conj_past_du, conj_past_er_es_sie, conj_past_ihr, conj_past_wir_sie_Sie, created_at FROM main.verbs m
    WHERE NOT EXISTS (SELECT 1 FROM main.word_edits e3 WHERE e3.table_name = 'verbs' AND e3.overlay_rowid = m.id AND e3.tombstone = 1)
)";

/// 合并 Base + Overlay 形容词表的运行时 CTE。
pub const ALL_ADJECTIVES_CTE: &str = "WITH v_all_adjectives AS (
    SELECT id, german_word, module, phonetic, meaning_zh, meaning_en, adjective_type, comparative, superlative, original_format, example_de, example_phonetic, example_zh, example_en, word_class, created_at FROM base.adjectives b
    WHERE NOT EXISTS (SELECT 1 FROM main.word_edits e WHERE e.table_name = 'adjectives' AND e.base_rowid = b.id AND e.tombstone = 1)
      AND NOT EXISTS (SELECT 1 FROM main.word_edits e2 WHERE e2.table_name = 'adjectives' AND e2.base_rowid = b.id AND e2.tombstone = 0)
      AND NOT EXISTS (SELECT 1 FROM main.word_edits e4 WHERE e4.table_name = 'adjectives' AND e4.base_rowid = -b.id AND e4.tombstone = 1)
      AND NOT EXISTS (SELECT 1 FROM main.adjectives twin WHERE twin.id = b.id AND b.id >= 1000000)
    UNION ALL
    SELECT id, german_word, module, phonetic, meaning_zh, meaning_en, adjective_type, comparative, superlative, original_format, example_de, example_phonetic, example_zh, example_en, word_class, created_at FROM main.adjectives m
    WHERE NOT EXISTS (SELECT 1 FROM main.word_edits e3 WHERE e3.table_name = 'adjectives' AND e3.overlay_rowid = m.id AND e3.tombstone = 1)
)";

/// 合并 Base + Overlay 少数词表的运行时 CTE。
pub const ALL_SPECIAL_CTE: &str = "WITH v_all_special_words AS (
    SELECT id, german_word, word_class, module, phonetic, meaning_zh, meaning_en, single_format, example_de, example_phonetic, example_zh, example_en, special_original, special_comparative, special_superlative, special_origin, special_note_zh, special_note_en, created_at FROM base.special_words b
    WHERE NOT EXISTS (SELECT 1 FROM main.word_edits e WHERE e.table_name = 'special_words' AND e.base_rowid = b.id AND e.tombstone = 1)
      AND NOT EXISTS (SELECT 1 FROM main.word_edits e2 WHERE e2.table_name = 'special_words' AND e2.base_rowid = b.id AND e2.tombstone = 0)
      AND NOT EXISTS (SELECT 1 FROM main.word_edits e4 WHERE e4.table_name = 'special_words' AND e4.base_rowid = -b.id AND e4.tombstone = 1)
      AND NOT EXISTS (SELECT 1 FROM main.special_words twin WHERE twin.id = b.id AND b.id >= 1000000)
    UNION ALL
    SELECT id, german_word, word_class, module, phonetic, meaning_zh, meaning_en, single_format, example_de, example_phonetic, example_zh, example_en, special_original, special_comparative, special_superlative, special_origin, special_note_zh, special_note_en, created_at FROM main.special_words m
    WHERE NOT EXISTS (SELECT 1 FROM main.word_edits e3 WHERE e3.table_name = 'special_words' AND e3.overlay_rowid = m.id AND e3.tombstone = 1)
)";

/// 跨表场景查询用的统一视图：在四张合并 CTE 之上补齐各自特有列（缺失填 NULL），
/// 并附 `src_table` 以便 `word_scene` 精确按来源表匹配。
pub fn all_cross_cte() -> String {
    let mut sql = String::from("WITH ");
    for (i, c) in [ALL_WORDS_CTE, ALL_VERBS_CTE, ALL_ADJECTIVES_CTE, ALL_SPECIAL_CTE]
        .iter()
        .enumerate()
    {
        if i > 0 {
            sql.push_str(", ");
        }
        sql.push_str(c.strip_prefix("WITH ").unwrap_or(c));
    }
    sql.push_str(
        ", v_cross_all AS (\
         SELECT id, german_word, module, phonetic, meaning_zh, meaning_en, word_class, \
           example_de, example_phonetic, example_zh, example_en, created_at, \
           gender, single_format, plural_format, gender_recog, \
           NULL AS verb_type, NULL AS separable, NULL AS auxiliary, NULL AS past_participle, \
           NULL AS third_person_singular_present, NULL AS third_person_singular_past, NULL AS original_format, \
           NULL AS conj_present_ich, NULL AS conj_present_du, NULL AS conj_present_er_es_sie, \
           NULL AS conj_present_ihr, NULL AS conj_present_wir_sie_Sie, \
           NULL AS conj_past_ich, NULL AS conj_past_du, NULL AS conj_past_er_es_sie, \
           NULL AS conj_past_ihr, NULL AS conj_past_wir_sie_Sie, \
           NULL AS adjective_type, NULL AS comparative, NULL AS superlative, \
           NULL AS special_original, NULL AS special_comparative, NULL AS special_superlative, \
           NULL AS special_origin, NULL AS special_note_zh, NULL AS special_note_en, \
           'words' AS src_table FROM v_all_words \
         UNION ALL \
         SELECT id, german_word, module, phonetic, meaning_zh, meaning_en, word_class, \
           example_de, example_phonetic, example_zh, example_en, created_at, \
           '' AS gender, NULL AS single_format, NULL AS plural_format, NULL AS gender_recog, \
           verb_type, separable, auxiliary, past_participle, \
           third_person_singular_present, third_person_singular_past, original_format, \
           conj_present_ich, conj_present_du, conj_present_er_es_sie, \
           conj_present_ihr, conj_present_wir_sie_Sie, \
           conj_past_ich, conj_past_du, conj_past_er_es_sie, \
           conj_past_ihr, conj_past_wir_sie_Sie, \
           NULL AS adjective_type, NULL AS comparative, NULL AS superlative, \
           NULL AS special_original, NULL AS special_comparative, NULL AS special_superlative, \
           NULL AS special_origin, NULL AS special_note_zh, NULL AS special_note_en, \
           'verbs' AS src_table FROM v_all_verbs \
         UNION ALL \
         SELECT id, german_word, module, phonetic, meaning_zh, meaning_en, word_class, \
           example_de, example_phonetic, example_zh, example_en, created_at, \
           '' AS gender, NULL AS single_format, NULL AS plural_format, NULL AS gender_recog, \
           NULL AS verb_type, NULL AS separable, NULL AS auxiliary, NULL AS past_participle, \
           NULL AS third_person_singular_present, NULL AS third_person_singular_past, \
           original_format, \
           NULL AS conj_present_ich, NULL AS conj_present_du, NULL AS conj_present_er_es_sie, \
           NULL AS conj_present_ihr, NULL AS conj_present_wir_sie_Sie, \
           NULL AS conj_past_ich, NULL AS conj_past_du, NULL AS conj_past_er_es_sie, \
           NULL AS conj_past_ihr, NULL AS conj_past_wir_sie_Sie, \
           adjective_type, comparative, superlative, \
           NULL AS special_original, NULL AS special_comparative, NULL AS special_superlative, \
           NULL AS special_origin, NULL AS special_note_zh, NULL AS special_note_en, \
           'adjectives' AS src_table FROM v_all_adjectives \
         UNION ALL \
         SELECT id, german_word, module, phonetic, meaning_zh, meaning_en, word_class, \
           example_de, example_phonetic, example_zh, example_en, created_at, \
           '' AS gender, single_format, NULL AS plural_format, NULL AS gender_recog, \
           NULL AS verb_type, NULL AS separable, NULL AS auxiliary, NULL AS past_participle, \
           NULL AS third_person_singular_present, NULL AS third_person_singular_past, NULL AS original_format, \
           NULL AS conj_present_ich, NULL AS conj_present_du, NULL AS conj_present_er_es_sie, \
           NULL AS conj_present_ihr, NULL AS conj_present_wir_sie_Sie, \
           NULL AS conj_past_ich, NULL AS conj_past_du, NULL AS conj_past_er_es_sie, \
           NULL AS conj_past_ihr, NULL AS conj_past_wir_sie_Sie, \
           NULL AS adjective_type, NULL AS comparative, NULL AS superlative, \
           special_original, special_comparative, special_superlative, \
           special_origin, special_note_zh, special_note_en, \
           'special_words' AS src_table FROM v_all_special_words\
         )",
    );
    sql
}

/// Tauri 托管状态：单连接包在 Mutex 中（桌面单机场景足够，且保证 ATTACH 持续生效）。
/// 用 Arc 包一层，便于 async 命令把连接克隆进 `spawn_blocking`（避免主线程阻塞）。
pub struct DbState {
    pub conn: std::sync::Arc<Mutex<Connection>>,
}

/// SQLite 路径字符串转义（单引号翻倍）。
fn quote_path(p: &std::path::Path) -> String {
    p.to_string_lossy().replace('\'', "''")
}

/// 在 dev 与 prod 下定位 base.db（Tauri 经典坑：`tauri dev` 不会拷贝 bundle.resources）。
/// 依次尝试：打包资源目录 → exe 同级 resources → src-tauri/resources（dev CWD）。
fn locate_base_db(app: &tauri::App) -> Result<std::path::PathBuf, String> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();

    // 1) 打包资源（prod）
    if let Ok(p) = app.path().resolve("resources/base.db", BaseDirectory::Resource) {
        candidates.push(p);
    }
    if let Ok(dir) = app.path().resource_dir() {
        candidates.push(dir.join("base.db"));
    }
    // 2) 可执行文件同级 / 同级 resources
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent() {
            candidates.push(dir.join("resources").join("base.db"));
            candidates.push(dir.join("base.db"));
        }
    // 3) dev：CWD 通常是 src-tauri
    candidates.push(std::path::Path::new("resources/base.db").to_path_buf());
    candidates.push(
        std::path::Path::new("src-tauri/resources/base.db").to_path_buf(),
    );

    for c in &candidates {
        if c.exists() {
            return Ok(c.clone());
        }
    }
    Err(format!(
        "未找到 base.db，已尝试: {:?}",
        candidates
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
    ))
}

/// 初始化 Overlay 库、ATTACH Base 库、建表建视图、开启 WAL、设置 words 自增起点。
pub fn init_db(app: &tauri::App) -> Result<Connection, String> {
    // 1. Base 只读库路径
    let base_path = locate_base_db(app)?;

    // 2. Overlay 库路径（系统 AppData）
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("app_data_dir 获取失败: {e}"))?;
    std::fs::create_dir_all(&app_data).map_err(|e| format!("创建 AppData 目录失败: {e}"))?;
    let overlay_path = app_data.join("yougerm_overlay.db");

    // 2b. 阶段38 数据安全：先处理“待还原的备份”（此时尚无连接，纯文件操作安全），再做启动滚动备份。
    let backup_dir = app_data.join("backups");
    apply_pending_restore(&overlay_path, &backup_dir)?;
    if let Err(e) = backup_overlay(&overlay_path, &backup_dir, BACKUP_KEEP) {
        log::warn!("overlay 自动备份失败（不影响启动）: {e}");
    }

    // 3. 打开 Overlay 连接并做全局 PRAGMA
    let conn = Connection::open(&overlay_path).map_err(|e| format!("打开 overlay.db 失败: {e}"))?;
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")
        .map_err(|e| format!("PRAGMA 设置失败: {e}"))?;

    // 4. ATTACH Base
    let attach = format!("ATTACH DATABASE '{}' AS base;", quote_path(&base_path));
    conn.execute_batch(&attach)
        .map_err(|e| format!("ATTACH base.db 失败: {e}"))?;

    // 5. 版本迁移：低版本 overlay 的 4 张用户行为表结构不含 feature / 且 test_details.user_choice 有 CHECK，
    //    无法容纳含义作答——按新结构 DROP 重建（清历史；词表数据保留）。放在建表前，让
    //    OVERLAY_SCHEMA 的 CREATE IF NOT EXISTS 直接以新结构重建。
    let ver: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|e| format!("读取 user_version 失败: {e}"))?;
    let need_reset = ver < SCHEMA_VERSION;
    if need_reset {
        conn.execute_batch(
            "DROP TABLE IF EXISTS main.test_details;
             DROP TABLE IF EXISTS main.test_records;
             DROP TABLE IF EXISTS main.mistake_book;
             DROP TABLE IF EXISTS main.learned_words;",
        )
        .map_err(|e| format!("重建用户行为表失败: {e}"))?;
    }

    // 6. 建 Overlay 表（合并查询走运行时 CTE，不建持久视图）
    conn.execute_batch(OVERLAY_SCHEMA)
        .map_err(|e| format!("创建 Overlay 表结构失败: {e}"))?;

    // 6a. 迁移（阶段38）：word_edits 补 deleted_at（老库无此列，回收站展示删除时间用）
    ensure_word_edit_columns(&conn)?;

    if need_reset {
        conn.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))
            .map_err(|e| format!("设置 user_version 失败: {e}"))?;
    }

    // 6b. 迁移：老库 users 表补 is_admin / is_temp_admin 列（新库建表时已含，跳过）
    migrate_add_is_admin(&conn)?;
    migrate_add_is_temp_admin(&conn)?;
    // 6b2. 迁移：老库 test_records 补 duration_ms（毫秒精度用时）并回填历史行
    migrate_add_duration_ms(&conn)?;
    // 6b2b. 迁移：老库 test_details 补 answer_ms（逐题作答耗时，阶段33；历史行保持 0 不回填）
    migrate_add_answer_ms(&conn)?;
    // 6b3. 迁移：老库 words 补 module + example_* 列（新格式增量字段，全新建表已含，跳过）
    migrate_add_word_columns(&conn)?;
    // 6b4. 迁移（阶段34）：老库 words/verbs/adjectives 补 word_class 固定值列（新库建表已含，跳过）
    migrate_add_word_class(&conn)?;
    // 6b4b. 迁移：老库 words 补 gender_recog 名词性别联想列（普通文本，老行留 NULL）
    migrate_add_gender_recog(&conn)?;
    // 6b5. 迁移（阶段41）：解除 overlay 词表唯一约束（导入可关闭去重、强制新增重复词）
    migrate_drop_word_unique(&conn)?;
    // 6b6. 迁移（阶段41）：import_history 补 dedupe 列（记录本次是否去重）
    ensure_import_history_columns(&conn)?;
    // 6b7. 迁移：老库 test_scope_reset 补 cleared_record_id（同秒重置边界修正）
    ensure_test_scope_reset_columns(&conn)?;
    // 6c. 废弃旧账号 + 种子 5 个永久管理员与 5 个 30 分钟临时管理员（幂等）
    ensure_admin_user(&conn)?;
    // 6e. 场景定义/语义规则种子；首次启动为存量四类词回填场景（仅写新表，不动原词表）
    scene::ensure_seed(&conn)?;
    scene::migrate_taxonomy(&conn)?;
    scene::backfill_if_empty(&conn)?;

    // 7. 确保各 overlay 词表自增 ID 从 1,000,000 起（避免与 Base 1~999,999 冲突）
    ensure_overlay_word_seq(&conn)?;
    for t in ["verbs", "adjectives", "special_words"] {
        ensure_overlay_seq_simple(&conn, t)?;
    }

    log::info!(
        "YouGerm DB 初始化完成: overlay={}, base_attached=true",
        overlay_path.display()
    );
    Ok(conn)
}

/// 启动自动备份保留份数（阶段38）。
pub(crate) const BACKUP_KEEP: usize = 5;
/// 两次自动备份的最小间隔：24 小时。
const BACKUP_MIN_INTERVAL_SECS: u64 = 24 * 3600;

/// 当前 Unix 秒（备份文件名用，不引 chrono）。
fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 阶段38：启动时把 overlay.db 拷贝到 `<app_data>/backups/overlay_backup_<epoch>.db`。
/// 24h 内已有备份则跳过；拷贝后按时间倒序只留最新 `keep` 份。
/// 必须在 `Connection::open` 之前调用：此刻无连接持有 WAL，普通文件拷贝即一致。
/// 返回本次新建的备份路径（未备份则 `None`）。
pub(crate) fn backup_overlay(
    overlay: &std::path::Path,
    backup_dir: &std::path::Path,
    keep: usize,
) -> Result<Option<std::path::PathBuf>, String> {
    if !overlay.exists() {
        return Ok(None);
    }
    let len = std::fs::metadata(overlay)
        .map_err(|e| format!("读取 overlay 大小失败: {e}"))?
        .len();
    if len == 0 {
        return Ok(None);
    }
    std::fs::create_dir_all(backup_dir).map_err(|e| format!("创建备份目录失败: {e}"))?;

    let mut stamps: Vec<(u64, std::path::PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(backup_dir).map_err(|e| format!("列备份目录失败: {e}"))? {
        let p = entry.map_err(|e| e.to_string())?.path();
        let Some(secs) = p
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix("overlay_backup_"))
            .and_then(|n| n.strip_suffix(".db"))
            .and_then(|n| n.parse::<u64>().ok())
        else {
            continue;
        };
        stamps.push((secs, p));
    }
    // 最新在前：第一条即最近一次备份，用于 24h 去重
    stamps.sort_by_key(|(secs, _)| std::cmp::Reverse(*secs));
    let now = now_secs();
    if let Some((latest, _)) = stamps.first()
        && now.saturating_sub(*latest) < BACKUP_MIN_INTERVAL_SECS
    {
        return Ok(None);
    }

    let dest = backup_dir.join(format!("overlay_backup_{now}.db"));
    std::fs::copy(overlay, &dest).map_err(|e| format!("备份 overlay 失败: {e}"))?;
    // 轮转：刚生成的算最新，其余按时间倒序保留
    stamps.insert(0, (now, dest.clone()));
    for (_, p) in stamps.into_iter().skip(keep) {
        let _ = std::fs::remove_file(p);
    }
    log::info!("overlay 已备份: {}", dest.display());
    Ok(Some(dest))
}

/// 阶段38：启动前处理“待还原备份”（`restore_pending.db`）。
/// 顺序：先备份当前库 → 删 WAL/SHM（旧库残留会让新文件错乱）→ 覆盖 → 删 pending。
fn apply_pending_restore(
    overlay: &std::path::Path,
    backup_dir: &std::path::Path,
) -> Result<(), String> {
    let pending = overlay.with_file_name("restore_pending.db");
    if !pending.exists() {
        return Ok(());
    }
    if overlay.exists() {
        std::fs::create_dir_all(backup_dir).map_err(|e| format!("创建备份目录失败: {e}"))?;
        let dest = backup_dir.join(format!("overlay_pre_restore_{}.db", now_secs()));
        std::fs::copy(overlay, &dest).map_err(|e| format!("还原前备份失败: {e}"))?;
    }
    for suffix in ["-wal", "-shm"] {
        let p = std::path::PathBuf::from(format!("{}{suffix}", overlay.display()));
        let _ = std::fs::remove_file(p);
    }
    std::fs::copy(&pending, overlay).map_err(|e| format!("还原 overlay 失败: {e}"))?;
    let _ = std::fs::remove_file(&pending);
    log::info!("已从备份还原 overlay.db（原库已另存备份）");
    Ok(())
}

/// 阶段38：老库 word_edits 补 `deleted_at` / `row_snapshot`（回收站所需）。
fn ensure_word_edit_columns(conn: &Connection) -> Result<(), String> {
    for (col, ddl) in [
        ("deleted_at", "ALTER TABLE main.word_edits ADD COLUMN deleted_at DATETIME"),
        ("row_snapshot", "ALTER TABLE main.word_edits ADD COLUMN row_snapshot TEXT"),
    ] {
        if !column_exists(conn, "word_edits", col)? {
            conn.execute_batch(ddl)
                .map_err(|e| format!("word_edits 补 {col} 失败: {e}"))?;
        }
    }
    Ok(())
}

/// 检查（main 库）某表是否已存在某列。
fn column_exists(conn: &Connection, table: &str, col: &str) -> Result<bool, String> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|e| e.to_string())?;
    let names = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect::<Vec<_>>();
    Ok(names.iter().any(|n| n == col))
}

/// 老库迁移：users 表若无 is_admin 列则补上（默认 0 普通用户）。
fn migrate_add_is_admin(conn: &Connection) -> Result<(), String> {
    if !column_exists(conn, "users", "is_admin")? {
        conn.execute_batch(
            "ALTER TABLE main.users ADD COLUMN is_admin INTEGER NOT NULL DEFAULT 0;",
        )
        .map_err(|e| format!("迁移 is_admin 列失败: {e}"))?;
    }
    Ok(())
}

/// 老库迁移：users 表补 is_temp_admin 列（1=临时管理员：全功能但累计 30 分钟上限）。
fn migrate_add_is_temp_admin(conn: &Connection) -> Result<(), String> {
    if !column_exists(conn, "users", "is_temp_admin")? {
        conn.execute_batch(
            "ALTER TABLE main.users ADD COLUMN is_temp_admin INTEGER NOT NULL DEFAULT 0;",
        )
        .map_err(|e| format!("迁移 is_temp_admin 列失败: {e}"))?;
    }
    Ok(())
}

/// 老库迁移：test_records 若无 duration_ms 列则补上，并用 `duration_seconds * 1000`
/// 回填历史行（旧数据只精确到秒，不回填会显示成 0ms）。
/// 新库建表时已含此列，直接跳过；排行榜排序仍用 duration_seconds，口径不变。
fn migrate_add_duration_ms(conn: &Connection) -> Result<(), String> {
    if !column_exists(conn, "test_records", "duration_ms")? {
        conn.execute_batch(
            "ALTER TABLE main.test_records ADD COLUMN duration_ms INTEGER NOT NULL DEFAULT 0;
             UPDATE main.test_records SET duration_ms = duration_seconds * 1000
              WHERE duration_ms = 0;",
        )
        .map_err(|e| format!("迁移 duration_ms 列失败: {e}"))?;
    }
    Ok(())
}

/// 老库迁移（阶段33）：test_details 若无 answer_ms 列则补上（逐题作答耗时）。
/// 历史行无法倒推逐题时间，保持默认 0（前端显 `-`）；新库建表已含此列→跳过。
fn migrate_add_answer_ms(conn: &Connection) -> Result<(), String> {
    if !column_exists(conn, "test_details", "answer_ms")? {
        conn.execute_batch("ALTER TABLE main.test_details ADD COLUMN answer_ms INTEGER NOT NULL DEFAULT 0;")
            .map_err(|e| format!("迁移 answer_ms 列失败: {e}"))?;
    }
    Ok(())
}

/// 老库迁移：words 表若缺 module / example_* 列则逐列 ALTER 补上（可空，老行留 NULL）。
/// 全新库建表时已含这些列，逐列检测缺失才补，幂等。
fn migrate_add_word_columns(conn: &Connection) -> Result<(), String> {
    const COLS: [&str; 5] = ["module", "example_de", "example_phonetic", "example_zh", "example_en"];
    for col in COLS {
        if !column_exists(conn, "words", col)? {
            conn.execute_batch(&format!("ALTER TABLE main.words ADD COLUMN {col} TEXT;"))
                .map_err(|e| format!("迁移 words.{col} 列失败: {e}"))?;
        }
    }
    Ok(())
}

/// 老库迁移（阶段34）：words/verbs/adjectives 三表若缺 word_class 列则 ALTER 补上。
/// 固定值由列 DEFAULT 承担（存量行自动填充对应词性）；新库建表已含→跳过，幂等。
/// 需与 base.db（gen_base_db 重烘焙）及合并 CTE 列清单保持同步。
fn migrate_add_word_class(conn: &Connection) -> Result<(), String> {
    const TABS: [(&str, &str); 3] =
        [("words", "'noun'"), ("verbs", "'verb'"), ("adjectives", "'adjective'")];
    for (t, def) in TABS {
        if !column_exists(conn, t, "word_class")? {
            conn.execute_batch(&format!(
                "ALTER TABLE main.{t} ADD COLUMN word_class TEXT NOT NULL DEFAULT {def};"
            ))
            .map_err(|e| format!("迁移 {t}.word_class 列失败: {e}"))?;
        }
    }
    Ok(())
}

/// 老库迁移：words 表若无 gender_recog 列则 ALTER 补上（普通文本，老行留 NULL）。
/// 与 base.db 建表及合并 CTE 列清单保持同步；放在解除唯一约束之前，确保重建表时带上该列。
fn migrate_add_gender_recog(conn: &Connection) -> Result<(), String> {
    if !column_exists(conn, "words", "gender_recog")? {
        conn.execute_batch("ALTER TABLE main.words ADD COLUMN gender_recog TEXT;")
            .map_err(|e| format!("迁移 words.gender_recog 列失败: {e}"))?;
    }
    Ok(())
}

/// 阶段41：老库解除 4 张 overlay 词表的唯一约束（导入可关闭去重、强制新增同拼写词）。
/// SQLite 不能 DROP 约束，只能重建表；用 `INSERT ... SELECT *` 保留原 id，
/// 让 test_details / mistake_book / learned_words / srs_plan 的 word_id 关联不失效。
/// 幂等：建表语句里已无 UNIQUE 时直接跳过（新库首次建表即无约束）。
fn migrate_drop_word_unique(conn: &Connection) -> Result<(), String> {
    for t in ["words", "verbs", "adjectives", "special_words"] {
        let ddl: String = conn
            .query_row(
                "SELECT sql FROM main.sqlite_master WHERE type='table' AND name=?1",
                params![t],
                |r| r.get(0),
            )
            .map_err(|e| format!("读取 {t} 建表语句失败: {e}"))?;
        if !ddl.to_ascii_uppercase().contains("UNIQUE") {
            continue;
        }
        let tmp = format!("{t}__nu");
        // sqlite_master 里的建表语句不带结尾分号，拼接前必须补上（否则 INSERT 紧贴 ')' 报语法错）
        let rebuilt = strip_unique_clause(&ddl)
            .and_then(|s| rename_table_ddl(&s, t, &tmp))
            .map(|s| format!("{};", s.trim_end().trim_end_matches(';')))
            .ok_or_else(|| format!("解析 {t} 建表语句失败"))?;
        conn.execute_batch(&format!(
            "BEGIN;
             DROP TABLE IF EXISTS main.{tmp};
             {rebuilt}
             INSERT INTO main.{tmp} SELECT * FROM main.{t};
             DROP TABLE main.{t};
             ALTER TABLE main.{tmp} RENAME TO {t};
             CREATE INDEX IF NOT EXISTS idx_{t}_german_word ON {t}(german_word);
             COMMIT;"
        ))
        .map_err(|e| {
            let _ = conn.execute_batch("ROLLBACK");
            format!("解除 {t} 唯一约束失败: {e}")
        })?;
        log::info!("{t} 已解除唯一约束（允许导入重复词）");
    }
    Ok(())
}

/// 从建表语句里删掉 `UNIQUE(...)` 子句（连同它前面的逗号），其余 DDL 原样保留。
fn strip_unique_clause(sql: &str) -> Option<String> {
    let up = sql.to_ascii_uppercase();
    let start = up.find("UNIQUE")?;
    let open = up[start..].find('(')? + start;
    let mut depth = 0usize;
    let mut end = None;
    for (i, c) in up[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(open + i);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end?;
    let mut head = sql[..start].trim_end().to_string();
    if head.ends_with(',') {
        head.pop();
        head = head.trim_end().to_string();
    }
    Some(format!("{}{}", head, &sql[end + 1..]))
}

/// 把建表语句里的表名换掉（只改 `TABLE` 后第一个表名，不碰列名/约束）。
fn rename_table_ddl(sql: &str, from: &str, to: &str) -> Option<String> {
    let up = sql.to_ascii_uppercase();
    let tbl = up.find("TABLE")?;
    // 在已大写的文本里找表名，必须同样大写化再搜（否则中文/小写表名永远 miss）
    let idx = up[tbl..].find(&from.to_ascii_uppercase())? + tbl;
    Some(format!("{}{}{}", &sql[..idx], to, &sql[idx + from.len()..]))
}

/// 老库 test_scope_reset 补 cleared_record_id 列（历史行默认 0，继续按 cleared_at 时间基线判定）。
fn ensure_test_scope_reset_columns(conn: &Connection) -> Result<(), String> {
    if !column_exists(conn, "test_scope_reset", "cleared_record_id")? {
        conn.execute_batch(
            "ALTER TABLE main.test_scope_reset ADD COLUMN cleared_record_id INTEGER NOT NULL DEFAULT 0",
        )
        .map_err(|e| format!("test_scope_reset 补 cleared_record_id 失败: {e}"))?;
    }
    Ok(())
}

/// 阶段41：老库 import_history 补 dedupe 列（历史行按默认 1 = 开启去重看待）。
fn ensure_import_history_columns(conn: &Connection) -> Result<(), String> {
    if !column_exists(conn, "import_history", "dedupe")? {
        conn.execute_batch(
            "ALTER TABLE main.import_history ADD COLUMN dedupe INTEGER NOT NULL DEFAULT 1",
        )
        .map_err(|e| format!("import_history 补 dedupe 失败: {e}"))?;
    }
    Ok(())
}

/// 种子单个管理员账号（bcrypt）。幂等——不存在则创建，已存在则校正角色标记、不覆盖已改密码。
/// temp_admin=true 时拥有全部管理员功能，但受 30 分钟累计使用时长限制。
fn ensure_admin_named(
    conn: &Connection,
    username: &str,
    password: &str,
    temp_admin: bool,
) -> Result<(), String> {
    let temp = i64::from(temp_admin);
    let exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM main.users WHERE username = ?1",
            params![username],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if exists == 0 {
        let hash = bcrypt::hash(password, 10).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO main.users(username, password_hash, is_admin, is_temp_admin) VALUES(?1, ?2, 1, ?3)",
            params![username, hash, temp],
        )
        .map_err(|e| e.to_string())?;
    } else {
        conn.execute(
            "UPDATE main.users SET is_admin = 1, is_temp_admin = ?2 WHERE username = ?1",
            params![username, temp],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 废弃旧账号（german666 / deutsch777），并种子 5 个永久管理员 + 5 个 30 分钟临时管理员。
/// 均拥有 JSON 导入等全部管理员权限；临时管理员仅额外受累计时长限制（见 begin_usage_core）。
pub fn ensure_admin_user(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "DELETE FROM main.users WHERE username IN ('german666', 'deutsch777');",
    )
    .map_err(|e| e.to_string())?;
    for (u, p) in [
        ("delta666", "665216"),
        ("neun789", "a8a99c"),
        ("lustig456", "b8a99b"),
        ("name123", "c8t99d"),
        ("gelb987", "d8w99b"),
    ] {
        ensure_admin_named(conn, u, p, false)?;
    }
    for (u, p) in [
        ("1hunde", "22a22a"),
        ("2katze", "bb3bb3"),
        ("3tiger", "22c22c"),
        ("4florist", "44a44a"),
        ("5mond", "22d22d"),
    ] {
        ensure_admin_named(conn, u, p, true)?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn ensure_regular_user_for_test(
    conn: &Connection,
    username: &str,
    password: &str,
) -> Result<(), String> {
    let exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM main.users WHERE username = ?1",
            params![username],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if exists == 0 {
        let hash = bcrypt::hash(password, 10).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO main.users(username, password_hash, is_admin, is_temp_admin) VALUES(?1, ?2, 0, 0)",
            params![username, hash],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 将 words 的 sqlite_sequence 抬到 999,999，使首条增量词 id=1,000,000。
/// 仅在尚无增量数据时执行，避免回退已用 ID。
fn ensure_overlay_word_seq(conn: &Connection) -> Result<(), String> {
    let max_id: i64 = conn
        .query_row("SELECT COALESCE(MAX(id),0) FROM main.words", [], |r| r.get(0))
        .map_err(|e| format!("查询 words 最大 id 失败: {e}"))?;
    if max_id >= 1_000_000 {
        return Ok(()); // 已有增量数据，无需处理
    }
    // 保证 sqlite_sequence 中存在 words 行：插入占位后删除
    conn.execute_batch(
        "INSERT INTO main.words(id, german_word, gender) VALUES(1000000, '__seq_seed__', 'der');
         DELETE FROM main.words WHERE id = 1000000;
         UPDATE sqlite_sequence SET seq = 999999 WHERE name = 'words';",
    )
    .map_err(|e| format!("设置 words 自增起点失败: {e}"))?;
    Ok(())
}

/// 通用版自增起点抬高（verbs/adjectives/special_words）：这些表 NOT NULL 仅 german_word，
/// 插占位后删除，把 sqlite_sequence 抬到 999999，首条增量词 id=1,000,000。仅无数据时执行。
fn ensure_overlay_seq_simple(conn: &Connection, table: &str) -> Result<(), String> {
    let max_id: i64 = conn
        .query_row(
            &format!("SELECT COALESCE(MAX(id),0) FROM main.{table}"),
            [],
            |r| r.get(0),
        )
        .map_err(|e| format!("查询 {table} 最大 id 失败: {e}"))?;
    if max_id >= 1_000_000 {
        return Ok(());
    }
    conn.execute_batch(&format!(
        "INSERT INTO main.{table}(id, german_word) VALUES(1000000, '__seq_seed__');
         DELETE FROM main.{table} WHERE id = 1000000;
         UPDATE sqlite_sequence SET seq = 999999 WHERE name = '{table}';"
    ))
    .map_err(|e| format!("设置 {table} 自增起点失败: {e}"))?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use rusqlite::params;

    /// 测试专用的最小 base schema：列与 CTE / 生成器一致，但不依赖发布词库内容。
    const TEST_BASE_SCHEMA: &str = r#"
        CREATE TABLE base.words (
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
        CREATE TABLE base.verbs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            german_word TEXT NOT NULL UNIQUE,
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
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );
        CREATE TABLE base.adjectives (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            german_word TEXT NOT NULL UNIQUE,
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
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );
        CREATE TABLE base.special_words (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            german_word TEXT NOT NULL UNIQUE,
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
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );
    "#;

    fn seed_test_base(conn: &Connection) {
        conn.execute_batch(TEST_BASE_SCHEMA).unwrap();
        conn.execute_batch(
            "WITH RECURSIVE seq(n) AS (
                SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < 900
             )
             INSERT INTO base.words(id, german_word, gender, meaning_zh, meaning_en,
                                   single_format, plural_format, module, word_class)
             SELECT n,
                    printf('sw%03d', n),
                    CASE n % 3 WHEN 0 THEN 'der' WHEN 1 THEN 'die' ELSE 'das' END,
                    printf('测试词%d', n),
                    printf('seed noun %d', n),
                    printf('sw%03d', n),
                    CASE WHEN n = 1 THEN 'sw001e' ELSE '-' END,
                    'seed',
                    'noun'
             FROM seq;
             INSERT INTO base.verbs(id, german_word, meaning_zh, meaning_en, word_class, separable)
             VALUES(1, 'sgehen', '测试词', 'seed verb', 'verb', 0);
             INSERT INTO base.adjectives(id, german_word, meaning_zh, meaning_en, word_class)
             VALUES(1, 'sadj', '测试词', 'seed adjective', 'adjective');
             INSERT INTO base.special_words(id, german_word, word_class, meaning_zh, meaning_en)
             VALUES(1, 'sspecial', 'adverb', '测试词', 'seed special');",
        )
        .unwrap();
    }

    fn setup_layered_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON; ATTACH DATABASE ':memory:' AS base;")
            .unwrap();
        // ATTACH 后 main 与 base 都是本连接私有的内存库：互不污染，也不需要复制发布词库。
        seed_test_base(&conn);
        // overlay schema 建在 main（不建持久视图，查询用 CTE）
        conn.execute_batch(OVERLAY_SCHEMA).unwrap();
        // 与真实 init_db 对齐：先种场景定义/规则，否则 word_scene 外键无处指向。
        scene::ensure_seed(&conn).unwrap();
        // 测试夹具：CRUD 测试用“测试词”等合成词义新增词，需一条通用关键词规则让自动匹配成功，
        // 否则语义 taxonomy 下这些人工词义无法命中任何场景（NO_SCENE_MATCH）。
        if let Ok(sub_id) = conn.query_row(
            "SELECT id FROM scene_sub ORDER BY sort_order LIMIT 1", [], |r| r.get::<_, String>(0),
        ) {
            let main_id: String = conn.query_row(
                "SELECT main_id FROM scene_sub WHERE id=?1", [&sub_id], |r| r.get(0),
            ).unwrap_or_default();
            let _ = conn.execute(
                "INSERT OR IGNORE INTO scene_rule(match_text, main_id, sub_id, kind, score) VALUES('测试',?1,?2,'keyword',1)",
                [&main_id, &sub_id],
            );
        }
        ensure_overlay_word_seq(&conn).unwrap();
        for t in ["verbs", "adjectives", "special_words"] {
            ensure_overlay_seq_simple(&conn, t).unwrap();
        }
        conn
    }

    /// 用确定性合成 base 验证双层架构核心逻辑（不依赖发布词库内容）。
    pub(crate) fn setup_layered_db() -> Connection {
        setup_layered_conn()
    }

    /// 与 setup_layered_db 同构，base 同样可写；参数保留给既有调用点，便于以后追加场景标签。
    /// 命令核心（update_word_core/delete_word_core）自带 BEGIN/COMMIT，测试无法再用外层事务回滚，
    /// 而墓碑语义需要可写的 base 行，故每个连接都拿到独立的 base 内存库。
    pub(crate) fn setup_writable_layered_db(_tag: &str) -> Connection {
        setup_layered_conn()
    }

    /// 阶段38：启动备份按 24h 去重，并按时间只保留最新 keep 份。
    #[test]
    fn backup_overlay_rotates_and_skips_fresh() {
        let dir = std::env::temp_dir().join(format!("yg_backup_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let overlay = dir.join("yougerm_overlay.db");
        std::fs::write(&overlay, b"db-bytes").unwrap();
        let backup_dir = dir.join("backups");
        std::fs::create_dir_all(&backup_dir).unwrap();
        // 7 份“旧备份”（时间戳远早于现在）→ 新建一份后应只剩最新 5 份
        for i in 0..7u64 {
            std::fs::write(
                backup_dir.join(format!("overlay_backup_{}.db", 1_000_000 + i)),
                b"old",
            )
            .unwrap();
        }
        let first = backup_overlay(&overlay, &backup_dir, 5).unwrap();
        assert!(first.is_some(), "距上次备份超过 24h 应新建");
        let files = std::fs::read_dir(&backup_dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect::<Vec<_>>();
        assert_eq!(files.len(), 5, "只保留最新 5 份: {files:?}");
        // 24h 内再调 → 跳过
        assert!(backup_overlay(&overlay, &backup_dir, 5).unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

/// import_history 表：写入与最新在前查询链路（供 list_import_history 使用的字段齐全）。
    #[test]
    fn import_history_roundtrip_with_all_fields() {
        let conn = setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(id, username, password_hash, is_admin) VALUES(1,'delta666','x',1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.import_history(user_id, username, feature, file_name, status, total, skipped, inserted, error_msg)
             VALUES(1,'delta666','verb','v79.json','success',72,30,42,NULL)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.import_history(user_id, username, feature, file_name, status, total, skipped, inserted, error_msg)
             VALUES(1,'delta666','noun','bad.json','failed',0,0,0,'JSON 解析失败')",
            [],
        )
        .unwrap();
        let mut stmt = conn
            .prepare_cached(
                "SELECT id, username, feature, file_name, status, total, skipped, inserted, error_msg, created_at
                 FROM main.import_history ORDER BY id DESC",
            )
            .unwrap();
        type HistRow = (i64, String, String, String, String, i64, i64, i64, Option<String>, Option<String>);
        let rows: Vec<HistRow> = stmt
            .query_map([], |r| {
                Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                    r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?,
                ))
            })
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(rows.len(), 2);
        // 最新在前：失败记录在第二条位置
        assert_eq!(rows[0].4, "failed");
        assert_eq!(rows[0].8.as_deref(), Some("JSON 解析失败"));
        assert_eq!(rows[1].1, "delta666");
        assert_eq!((rows[1].5, rows[1].6, rows[1].7), (72, 30, 42));
        assert!(rows[1].9.is_some(), "created_at 应有默认时间戳");
    }

    #[test]
    fn merges_base_and_overlay_words() {
        let conn = setup_layered_db();
        // 阶段25 起 base.words 已清空（用户主动删除 module=a1-start-in-german），故不要求 base 有行
        let base_cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM base.words", [], |r| r.get(0))
            .unwrap();

        let view_cnt: i64 = conn
            .query_row(&format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(view_cnt, base_cnt, "初始合并总数应等于 base（overlay 空）");

        // 插入一条增量词
        conn.execute(
            "INSERT INTO main.words(german_word,gender,meaning_zh) VALUES(?1,?2,?3)",
            params!["Hund", "der", "狗"],
        )
        .unwrap();
        let new_id: i64 = conn
            .query_row("SELECT id FROM main.words WHERE german_word='Hund'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(new_id, 1_000_000, "首条增量词 ID 应为 1,000,000");

        let view_cnt2: i64 = conn
            .query_row(&format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(view_cnt2, base_cnt + 1, "合并查询应包含 base+overlay");
    }

    #[test]
    fn baked_base_row_hidden_when_overlay_twin_or_negative_tombstone() {
        // 阶段47：发布底包把 overlay 行按原 id（≥1e6）烘进 base，本机 overlay 仍有同 id 行。
        // ① 同 id 双份只显示一份；② 删掉 overlay 行留负墓碑后，烘焙副本不得把已删词放回来。
        let conn = setup_writable_layered_db("baked_cte");
        let baked_id: i64 = 1_000_777;
        conn.execute(
            "INSERT INTO base.words(id,german_word,gender,meaning_zh,module) VALUES(?1,'BakedTwin','die','烤制词','baked')",
            params![baked_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.words(id,german_word,gender,meaning_zh,module) VALUES(?1,'BakedTwin','die','烤制词','baked')",
            params![baked_id],
        )
        .unwrap();
        let count = |c: &Connection| -> i64 {
            c.query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words WHERE german_word='BakedTwin'"),
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(count(&conn), 1, "烘焙副本与 overlay 原件只显示一份");

        // 模拟 delete_word_core：物理删 overlay 行 + 写负墓碑（base 烘焙副本仍在）
        conn.execute("DELETE FROM main.words WHERE id=?1", params![baked_id])
            .unwrap();
        conn.execute(
            "INSERT INTO main.word_edits(table_name,base_rowid,overlay_rowid,tombstone,row_snapshot)
             VALUES('words',?1,0,1,'{}')",
            params![-baked_id],
        )
        .unwrap();
        assert_eq!(count(&conn), 0, "负墓碑必须同时挡住 base 里的烘焙副本");
        // 还原（删墓碑回插行）后仍只有一份
        conn.execute("DELETE FROM main.word_edits WHERE base_rowid=?1", params![-baked_id])
            .unwrap();
        assert_eq!(count(&conn), 1);
    }

    /// 阶段41：overlay 词表已无 UNIQUE —— 同拼写允许重复入库（导入关闭去重时依赖这一点）。
    /// 是否重复改由代码层判定（commands::load_seen 跨 base∪overlay 比拼字）。
    #[test]
    fn duplicate_word_rows_allowed_without_unique_constraint() {
        let conn = setup_layered_db();
        conn.execute(
            "INSERT INTO main.words(german_word,gender) VALUES(?1,?2)",
            params!["Test", "der"],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.words(german_word,gender) VALUES(?1,?2)",
            params!["Test", "der"],
        )
        .unwrap();
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.words WHERE german_word='Test'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 2, "同拼写应允许重复入库");
        let v: i64 = conn
            .query_row(
                &format!(
                    "{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words WHERE german_word='Test'"
                ),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v, 2, "合并视图按行计数，重复词各成一道题");
    }
    
    /// 阶段41 迁移：老库（建表语句带 UNIQUE）重建后约束消失，且行与 id 原样保留。
    #[test]
    fn migrate_drop_word_unique_keeps_rows_and_ids() {
        let conn = setup_layered_db();
        // 造一个“阶段40 之前”的老表：带 UNIQUE(german_word,gender)
        conn.execute_batch(
            "DROP TABLE main.words;
             CREATE TABLE main.words (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 german_word TEXT NOT NULL,
                 gender TEXT NOT NULL,
                 UNIQUE(german_word, gender)
             );
             INSERT INTO main.words(id, german_word, gender) VALUES(1000000,'Alt','der');",
        )
        .unwrap();
        migrate_drop_word_unique(&conn).unwrap();
        let (n, id): (i64, i64) = conn
            .query_row("SELECT COUNT(*), MAX(id) FROM main.words", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(n, 1, "重建不得丢行");
        assert_eq!(id, 1_000_000, "重建必须保留原 id（行为表 word_id 关联）");
        conn.execute(
            "INSERT INTO main.words(german_word,gender) VALUES('Alt','der')",
            [],
        )
        .unwrap();
        // 幂等：再跑一次不报错、不丢新增行
        migrate_drop_word_unique(&conn).unwrap();
        let n2: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.words", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n2, 2);
    }

    #[test]
    fn import_history_dedupe_defaults_to_on() {
        // 阶段41：新增 dedupe 列后，未显式传值的历史行按 1（开启）看待
        let conn = setup_layered_db();
        conn.execute(
            "INSERT INTO main.import_history(user_id,username,feature,file_name,status)
             VALUES(1,'delta666','noun','f.json','success')",
            [],
        )
        .unwrap();
        let d: i64 = conn
            .query_row("SELECT dedupe FROM main.import_history", [], |r| r.get(0))
            .unwrap();
        assert_eq!(d, 1);
    }

    #[test]
    fn random_fetch_from_view_works() {
        let conn = setup_layered_db();
        // base 已清空：自造 5 条 overlay 增量词供随机抽题
        for w in ["R1", "R2", "R3", "R4", "R5"] {
            conn.execute(
                "INSERT INTO main.words(german_word,gender) VALUES(?1,'der')",
                params![w],
            )
            .unwrap();
        }
        let sql = format!("{ALL_WORDS_CTE} SELECT id, german_word, gender FROM v_all_words ORDER BY RANDOM() LIMIT 5");
        let mut stmt = conn.prepare(&sql).unwrap();
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .unwrap()
            .filter_map(|x| x.ok())
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 5, "随机抽题应返回 5 条");
    }

    #[test]
    fn test_records_details_mistake_and_fk() {
        let conn = setup_layered_db();
        // 建用户
        conn.execute(
            "INSERT INTO main.users(username, password_hash) VALUES(?1,?2)",
            params!["u1", "h"],
        )
        .unwrap();
        let uid = conn.last_insert_rowid();
        // 自备一条增量词（base 已清空）
        conn.execute(
            "INSERT INTO main.words(german_word,gender) VALUES('WortA','der')",
            [],
        )
        .unwrap();
        let wid: i64 = conn
            .query_row("SELECT id FROM main.words WHERE german_word='WortA'", [], |r| r.get(0))
            .unwrap();
        // 写记录
        conn.execute(
            "INSERT INTO main.test_records(user_id, question_count, correct_count, accuracy, duration_seconds) VALUES(?1,1,0,0.0,5)",
            params![uid],
        )
        .unwrap();
        let rid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO main.test_details(record_id, word_id, user_answer, is_correct) VALUES(?1,?2,'der',0)",
            params![rid, wid],
        )
        .unwrap();
        // 错题幂等：两次 INSERT OR IGNORE 只 1 行
        conn.execute(
            "INSERT OR IGNORE INTO main.mistake_book(user_id, word_id) VALUES(?1,?2)",
            params![uid, wid],
        )
        .unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO main.mistake_book(user_id, word_id) VALUES(?1,?2)",
            params![uid, wid],
        )
        .unwrap();
        let mk: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.mistake_book WHERE user_id=?1", params![uid], |r| r.get(0))
            .unwrap();
        assert_eq!(mk, 1, "错题本应幂等（同词只 1 行）");
        // 明细 join 合并查询可取回单词
        let cnt: i64 = conn
            .query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM main.test_details d JOIN v_all_words w ON w.id=d.word_id WHERE d.record_id=?1"),
                params![rid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cnt, 1, "明细应能 join 到单词");
        // 外键级联：删用户 → 记录/明细/错题均清空
        conn.execute("DELETE FROM main.users WHERE id=?1", params![uid]).unwrap();
        let rec: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.test_records", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rec, 0, "删用户应级联删除 test_records");
    }

    #[test]
    fn mode_mistake_repractice_correct_graduates() {
        let conn = setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username, password_hash) VALUES(?1,?2)",
            params!["u2", "h"],
        )
        .unwrap();
        let uid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO main.words(german_word,gender) VALUES('ReWort','die')",
            [],
        )
        .unwrap();
        let wid: i64 = conn
            .query_row("SELECT id FROM main.words WHERE german_word='ReWort'", [], |r| r.get(0))
            .unwrap();
        // 先入本模式错题本（listen_progress mode='test' 且 last_wrong 非空）
        conn.execute(
            "INSERT INTO main.listen_progress(user_id, word_id, feature, mode, last_wrong) VALUES(?1,?2,'gender','test','der')",
            params![uid, wid],
        )
        .unwrap();
        let in_book = || -> i64 {
            conn.query_row(
                "SELECT COUNT(*) FROM main.listen_progress WHERE user_id=?1 AND mode='test' AND last_wrong <> ''",
                params![uid],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(in_book(), 1, "重练前应存在于该模式错题本");
        // 模拟错题重练答对（submit_test: source==test_mistake 且 is_correct）→ 清空 last_wrong（毕业）
        conn.execute(
            "UPDATE main.listen_progress SET last_wrong = '' WHERE user_id=?1 AND word_id=?2 AND feature='gender' AND mode='test'",
            params![uid, wid],
        )
        .unwrap();
        assert_eq!(in_book(), 0, "错题重练答对应自动移出该模式错题本");
    }

    #[test]
    fn leaderboard_picks_best_per_user() {
        let conn = setup_layered_db();
        for name in ["A", "B"] {
            conn.execute(
                "INSERT INTO main.users(username, password_hash) VALUES(?1,'h')",
                params![name],
            )
            .unwrap();
        }
        let a: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='A'", [], |r| r.get(0))
            .unwrap();
        let b: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='B'", [], |r| r.get(0))
            .unwrap();
        // 均为 10 题记录：A 有 3 条（最佳应为 0.8/50000ms），B 有 1 条（0.9/80000ms）
        let recs = [
            (a, 0.5f64, 100i64, 100000i64),
            (a, 0.8, 60, 60000),
            (a, 0.8, 50, 50000),
            (b, 0.9, 80, 80000),
        ];
        for (uid, acc, dur, ms) in recs {
            conn.execute(
                "INSERT INTO main.test_records(user_id, question_count, correct_count, accuracy, duration_seconds, duration_ms) VALUES(?1,10,8,?2,?3,?4)",
                params![uid, acc, dur, ms],
            )
            .unwrap();
        }
        // 同口径的排行榜查询（窗口函数，按 duration_ms 排序）
        let sql = "
            SELECT username, accuracy, duration_ms FROM (
                SELECT u.username AS username, tr.accuracy AS accuracy, tr.duration_ms AS duration_ms,
                       ROW_NUMBER() OVER (PARTITION BY tr.user_id ORDER BY tr.accuracy DESC, tr.duration_ms ASC, tr.id ASC) AS rn
                FROM main.test_records tr JOIN main.users u ON u.id = tr.user_id
                WHERE tr.question_count = 10
            ) WHERE rn = 1 ORDER BY accuracy DESC, duration_ms ASC LIMIT 10";
        let mut stmt = conn.prepare(sql).unwrap();
        let rows = stmt
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?, r.get::<_, i64>(2)?))
            })
            .unwrap()
            .filter_map(|x| x.ok())
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 2, "两用户各只保留最佳一条");
        assert_eq!(rows[0].0, "B", "第一名应为最高正确率 B(0.9)");
        assert_eq!(rows[1].0, "A", "第二名 A");
        assert_eq!(rows[1].1, 0.8, "A 取最佳正确率 0.8");
        assert_eq!(rows[1].2, 50000, "同分 0.8 取毫秒耗时最少 50000");
    }

    #[test]
    fn learning_learned_partition_and_idempotent_mark() {
        let conn = setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username,password_hash) VALUES('U','h')",
            [],
        )
        .unwrap();
        let uid: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='U'", [], |r| r.get(0))
            .unwrap();
        // 取三个不同的增量词 id（base 已清空，自备）
        for w in ["L1", "L2", "L3"] {
            conn.execute(
                "INSERT INTO main.words(german_word,gender) VALUES(?1,'der')",
                params![w],
            )
            .unwrap();
        }
        let w1: i64 = conn
            .query_row("SELECT id FROM main.words WHERE german_word='L1'", [], |r| r.get(0))
            .unwrap();
        let w2: i64 = conn
            .query_row("SELECT id FROM main.words WHERE german_word='L2'", [], |r| r.get(0))
            .unwrap();
        let w3: i64 = conn
            .query_row("SELECT id FROM main.words WHERE german_word='L3'", [], |r| r.get(0))
            .unwrap();
        // 已学口径：仅学习模式作答标记。w1、w2 写入 learned_words（w2 写两次验幂等）
        conn.execute(
            "INSERT OR IGNORE INTO main.learned_words(user_id,word_id) VALUES(?1,?2)",
            params![uid, w1],
        )
        .unwrap();
        for _ in 0..2 {
            conn.execute(
                "INSERT OR IGNORE INTO main.learned_words(user_id,word_id) VALUES(?1,?2)",
                params![uid, w2],
            )
            .unwrap();
        }
        // w3：仅在测试中作答（test_details⋈test_records），按新语义不应算已学
        conn.execute(
            "INSERT INTO main.test_records(user_id,question_count,correct_count,accuracy,duration_seconds) VALUES(?1,1,1,1.0,5)",
            params![uid],
        )
        .unwrap();
        let rid: i64 = conn.query_row("SELECT last_insert_rowid()", [], |r| r.get(0)).unwrap();
        conn.execute(
            "INSERT INTO main.test_details(record_id,word_id,user_answer,is_correct) VALUES(?1,?2,'der',1)",
            params![rid, w3],
        )
        .unwrap();

        // 已学子查询（与 commands.rs LEARNED_IDS_SUB 同口径：只取 learned_words）
        let learned_sql = format!(
            "{ALL_WORDS_CTE} SELECT w.id FROM v_all_words w WHERE w.id IN (\
               SELECT lw.word_id FROM main.learned_words lw WHERE lw.user_id=?1) ORDER BY w.id"
        );
        let mut stmt = conn.prepare(&learned_sql).unwrap();
        let learned: Vec<i64> = stmt
            .query_map(params![uid], |r| r.get(0))
            .unwrap()
            .filter_map(|x| x.ok())
            .collect();
        assert!(
            learned.contains(&w1) && learned.contains(&w2),
            "学习模式标记的词应算已学"
        );
        assert!(!learned.contains(&w3), "仅测试中作答不应算已学");
        assert_eq!(learned.len(), 2, "恰好 2 个已学词");
        let mark_cnt: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.learned_words WHERE user_id=?1",
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(mark_cnt, 2, "幂等：w2 重复写不新增，共 2 行");
        let total: i64 = conn
            .query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        let unlearned: i64 = conn
            .query_row(
                &format!(
                    "{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words w WHERE w.id NOT IN (\
                     SELECT lw.word_id FROM main.learned_words lw WHERE lw.user_id=?1)"
                ),
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(unlearned, total - 2, "未学 = 总数 - 已学(2)");
    }

    #[test]
    fn import_seen_set_covers_base_words_cross_db() {
        let conn = setup_layered_db();
        // base.words 已被清空（阶段25）：在事务内临时种一条 base 词验证跨库 seen，测完回滚，不改动 base.db
        conn.execute_batch("BEGIN").unwrap();
        conn.execute(
            "INSERT INTO base.words(german_word,gender) VALUES('BaseHaus','das')",
            [],
        )
        .unwrap();
        // 取一条 base 词
        let (gw, g): (String, String) = conn
            .query_row("SELECT german_word, gender FROM base.words LIMIT 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        // 与 import_words_json 同逻辑：用合并 CTE 一次性载入 seen 集
        let mut seen = std::collections::HashSet::new();
        {
            let mut stmt = conn
                .prepare_cached(&format!("{ALL_WORDS_CTE} SELECT german_word, gender FROM v_all_words"))
                .unwrap();
            let rows = stmt
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                .unwrap();
            for x in rows.flatten() {
                seen.insert(x);
            }
        }
        assert!(
            seen.contains(&(gw, g)),
            "base 词应在合并 seen 集→导入时跨库幂等跳过（main 单库 UNIQUE 无法拦截 base 重复）"
        );
        // 新词不在 seen→应被插入（验证集合区分新/旧）
        assert!(!seen.contains(&("__not_exist__".to_string(), "der".to_string())));
        conn.execute_batch("ROLLBACK").unwrap();
    }

    #[test]
    fn admin_user_seed_idempotent_and_flagged() {
        let conn = setup_layered_db();
        ensure_admin_user(&conn).unwrap();
        let admin: i64 = conn
            .query_row(
                "SELECT is_admin FROM main.users WHERE username='delta666'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(admin, 1, "delta666 应为管理员");
        // 幂等：再次初始化不重复插入
        ensure_admin_user(&conn).unwrap();
        let cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM main.users WHERE username='delta666'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(cnt, 1, "种子管理员应幂等（只 1 行）");
        // 永久管理员 vs 临时管理员标记
        let perm: (i64, i64) = conn
            .query_row(
                "SELECT is_admin, is_temp_admin FROM main.users WHERE username='neun789'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(perm, (1, 0), "neun789 应为永久管理员");
        let temp: (i64, i64) = conn
            .query_row(
                "SELECT is_admin, is_temp_admin FROM main.users WHERE username='1hunde'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(temp, (1, 1), "1hunde 应为临时管理员（全功能+限时）");
        let total_admins: i64 = conn.query_row("SELECT COUNT(*) FROM main.users WHERE is_admin=1", [], |r| r.get(0)).unwrap();
        assert_eq!(total_admins, 10, "应有 5 个永久管理员 + 5 个临时管理员");
        for old in ["german666", "deutsch777"] {
            let c: i64 = conn
                .query_row("SELECT COUNT(*) FROM main.users WHERE username=?1", [old], |r| r.get(0))
                .unwrap();
            assert_eq!(c, 0, "{old} 应已废弃");
        }
        // 普通注册默认 is_admin=0
        conn.execute(
            "INSERT INTO main.users(username, password_hash) VALUES('norm','h')",
            [],
        )
        .unwrap();
        let n: i64 = conn
            .query_row("SELECT is_admin FROM main.users WHERE username='norm'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "新注册默认普通用户");
    }

    #[test]
    fn regular_user_seed_idempotent_and_usage_sessions_roundtrip() {
        let conn = setup_layered_db();
        // 测试用普通账号幂等：两次初始化仍只 1 行，且非管理员
        ensure_regular_user_for_test(&conn, "german666", "666666").unwrap();
        ensure_regular_user_for_test(&conn, "german666", "666666").unwrap();
        let (cnt, admin): (i64, i64) = conn
            .query_row(
                "SELECT COUNT(*), MAX(is_admin) FROM main.users WHERE username='german666'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(cnt, 1, "种子普通账号应幂等（只 1 行）");
        assert_eq!(admin, 0, "german666 应为普通用户");

        // usage_sessions 表随 OVERLAY_SCHEMA 自动建（老库重启补建），写入/结算回环
        let uid: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='german666'", [], |r| r.get(0))
            .unwrap();
        conn.execute(
            "INSERT INTO main.usage_sessions(user_id, started_at, last_tick_at) VALUES(?1, 1000, 1300)",
            params![uid],
        )
        .unwrap();
        let sid = conn.last_insert_rowid();
        conn.execute(
            "UPDATE main.usage_sessions SET ended_at=1600, duration_seconds=600 WHERE id=?1",
            params![sid],
        )
        .unwrap();
        // 累计口径：已结算行取 duration，未结算行取 last_tick-started
        let total: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(CASE WHEN duration_seconds IS NOT NULL THEN duration_seconds\n                              ELSE MAX(last_tick_at - started_at, 0) END), 0)\n                 FROM main.usage_sessions WHERE user_id = ?1",
                params![uid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(total, 600, "已结算会话按 duration 累计");
    }

    #[test]
    fn mode_mistake_book_upsert_updates_last_wrong() {
        let conn = setup_layered_db();
        // 先建用户（listen_progress.user_id 有 FK），word_id 无 FK 直接用 1
        conn.execute(
            "INSERT INTO main.users(username, password_hash) VALUES('u1','h')",
            [],
        )
        .unwrap();
        let uid: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='u1'", [], |r| r.get(0))
            .unwrap();
        let upsert = |choice: &str| {
            conn.execute(
                "INSERT INTO main.listen_progress(user_id, word_id, feature, mode, last_wrong, updated_at)
                 VALUES(?1, 1, 'gender', 'learn', ?2, CURRENT_TIMESTAMP)
                 ON CONFLICT(user_id, word_id, feature, mode) DO UPDATE
                   SET last_wrong = excluded.last_wrong,
                       updated_at = CURRENT_TIMESTAMP",
                params![uid, choice],
            )
            .unwrap();
        };
        upsert("die");
        upsert("das"); // 同一词再次答错→应更新错选且不新增行
        let (cnt, wrong): (i64, String) = conn
            .query_row(
                "SELECT COUNT(*), MAX(last_wrong) FROM main.listen_progress WHERE user_id=?1 AND word_id=1 AND mode='learn'",
                params![uid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(cnt, 1, "同一模式同一词错题应幂等（只 1 行）");
        assert_eq!(wrong, "das", "last_wrong 应更新为最新错选");
    }

    #[test]
    fn mode_mistake_source_returns_only_current_wrong() {
        // 验证 {mode}_mistake 取词链路（与 commands.rs mode_seen_sub only_wrong 同口径）：
        // 仅 last_wrong 非空的词属于该模式错题本；已毕业（空）与其他 mode 的词不计入。
        let conn = setup_layered_db();
        conn.execute(
            "INSERT INTO main.users(username, password_hash) VALUES('u2','h')",
            [],
        )
        .unwrap();
        let uid: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='u2'", [], |r| r.get(0))
            .unwrap();
        for (w, wrong, mode) in [
            ("ErrWort", "die", "learn"),
            ("GradWort", "", "learn"),
            ("OtherMode", "der", "test"),
        ] {
            conn.execute(
                "INSERT INTO main.words(german_word,gender) VALUES(?1,'die')",
                params![w],
            )
            .unwrap();
            let wid: i64 = conn
                .query_row("SELECT id FROM main.words WHERE german_word=?1", params![w], |r| r.get(0))
                .unwrap();
            conn.execute(
                "INSERT INTO main.listen_progress(user_id, word_id, feature, mode, last_wrong) VALUES(?1,?2,'gender',?3,?4)",
                params![uid, wid, mode, wrong],
            )
            .unwrap();
        }
        let sql = format!(
            "{ALL_WORDS_CTE} SELECT w.german_word FROM v_all_words w WHERE w.id IN (SELECT p.word_id FROM main.listen_progress p WHERE p.user_id=?1 AND p.feature='gender' AND p.mode='learn' AND p.last_wrong <> '')"
        );
        let mut stmt = conn.prepare(&sql).unwrap();
        let rows: Vec<String> = stmt
            .query_map(params![uid], |r| r.get(0))
            .unwrap()
            .filter_map(|x| x.ok())
            .collect();
        assert_eq!(rows, vec!["ErrWort".to_string()], "只返回该模式当前错的词");
    }

    #[test]
    fn verb_table_merges_and_random_fetch() {
        // 验证新增 verbs 表：base+overlay 合并、自增起点、随机抽题可用。
        let conn = setup_layered_db();
        ensure_overlay_seq_simple(&conn, "verbs").unwrap();
        // base.verbs 已清空（阶段25）：不要求 base 有行，验证增量插入后合并数=base+1
        let base_cnt: i64 = conn
            .query_row(
                &format!("{ALL_VERBS_CTE} SELECT COUNT(*) FROM v_all_verbs"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO main.verbs(german_word,meaning_zh,meaning_en) VALUES(?1,?2,?3)",
            params!["testen", "测试", "to test"],
        )
        .unwrap();
        let new_id: i64 = conn
            .query_row("SELECT id FROM main.verbs WHERE german_word='testen'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(new_id, 1_000_000, "首条增量动词 ID 应为 1,000,000");
        let total: i64 = conn
            .query_row(
                &format!("{ALL_VERBS_CTE} SELECT COUNT(*) FROM v_all_verbs"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(total, base_cnt + 1, "合并查询含 base+overlay 动词");
    }

    #[test]
    fn feature_isolation_same_word_id() {
        // 同一 word_id 在不同 feature 的错题/已学互不干扰（word_id 需与 feature 联合定位）。
        let conn = setup_layered_db();
        conn.execute("INSERT INTO main.users(username,password_hash) VALUES('U','h')", []).unwrap();
        let uid: i64 = conn
            .query_row("SELECT id FROM main.users WHERE username='U'", [], |r| r.get(0))
            .unwrap();
        // 自备一条增量词（base 已清空）
        conn.execute(
            "INSERT INTO main.words(german_word,gender) VALUES('IsoWort','der')",
            [],
        )
        .unwrap();
        let wid: i64 = conn
            .query_row("SELECT id FROM main.words WHERE german_word='IsoWort'", [], |r| r.get(0))
            .unwrap();
        // word_id 相同，feature 不同→应各占一行
        for f in ["gender", "noun"] {
            conn.execute(
                "INSERT OR IGNORE INTO main.learned_words(user_id, word_id, feature) VALUES(?1,?2,?3)",
                params![uid, wid, f],
            )
            .unwrap();
        }
        let lk: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.learned_words WHERE user_id=?1 AND word_id=?2",
                params![uid, wid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(lk, 2, "同词不同 feature 应各 1 行（共 2）");
        // 已学子查询按 feature 隔离：只取 gender
        let g: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM main.learned_words WHERE user_id=?1 AND word_id=?2 AND feature='gender'",
                params![uid, wid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(g, 1, "按 feature=gender 只 1 行");
    }

    #[test]
    fn duration_ms_backfill_on_old_schema() {
        // 验证老库迁移：test_records 缺 duration_ms 时补列并按 duration_seconds*1000 回填。
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        // 手工建“旧版”表结构（无 duration_ms 列）
        conn.execute_batch(
            "CREATE TABLE test_records (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 user_id INTEGER NOT NULL,
                 question_count INTEGER NOT NULL,
                 correct_count INTEGER NOT NULL,
                 accuracy REAL NOT NULL,
                 duration_seconds INTEGER NOT NULL,
                 created_at DATETIME DEFAULT CURRENT_TIMESTAMP
             );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO test_records(user_id, question_count, correct_count, accuracy, duration_seconds) VALUES(1,10,8,0.8,42)",
            [],
        )
        .unwrap();
        assert!(!column_exists(&conn, "test_records", "duration_ms").unwrap());

        // 运行迁移（主库名为主：此处内表就在 main）
        migrate_add_duration_ms(&conn).unwrap();

        assert!(column_exists(&conn, "test_records", "duration_ms").unwrap());
        let ms: i64 = conn
            .query_row("SELECT duration_ms FROM test_records WHERE id=1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ms, 42_000, "旧行应按 duration_seconds*1000 回填");
    }

    #[test]
    fn answer_ms_added_on_old_test_details() {
        // 阶段33迁移验证：test_details 缺 answer_ms 时补列默认 0（历史行不回填）；幂等可重跑。
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE test_details (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 record_id INTEGER NOT NULL,
                 feature TEXT NOT NULL DEFAULT 'gender',
                 word_id INTEGER NOT NULL,
                 user_answer TEXT,
                 is_correct INTEGER NOT NULL
             );
             INSERT INTO test_details(record_id, word_id, user_answer, is_correct) VALUES(1,1,'der',1);",
        )
        .unwrap();
        assert!(!column_exists(&conn, "test_details", "answer_ms").unwrap());

        migrate_add_answer_ms(&conn).unwrap();
        assert!(column_exists(&conn, "test_details", "answer_ms").unwrap());
        let ms: i64 = conn
            .query_row("SELECT answer_ms FROM test_details WHERE id=1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ms, 0, "旧行保持 0（前端显 -）");
        migrate_add_answer_ms(&conn).unwrap(); // 幂等
    }

    #[test]
    fn word_class_fixed_values_base_overlay_and_cte() {
        // 阶段34：三表 word_class 固定值链路——base 全行取固定值、overlay DEFAULT 自动填、合并 CTE 透出。
        let conn = setup_layered_db();
        for (t, expect) in
            [("words", "noun"), ("verbs", "verb"), ("adjectives", "adjective")]
        {
            let bad: i64 = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM base.{t} WHERE word_class <> ?1"),
                    params![expect],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(bad, 0, "base.{t} 所有行 word_class 应为 {expect}");
        }
        // 合成 base 也保持足够规模，覆盖四表并防止测试误把词库裁成极小样本。
        let tot: i64 = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM base.words)+(SELECT COUNT(*) FROM base.verbs)\
                 +(SELECT COUNT(*) FROM base.adjectives)+(SELECT COUNT(*) FROM base.special_words)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(tot >= 900, "合成 base 词库应完整(>=900)，实际 {tot}");
        // overlay 插入不指定 word_class → DEFAULT 固定值自动填
        conn.execute(
            "INSERT INTO main.words(german_word,gender) VALUES('WC1','der')",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO main.verbs(german_word) VALUES('WC2')", []).unwrap();
        conn.execute("INSERT INTO main.adjectives(german_word) VALUES('WC3')", []).unwrap();
        for (t, w, expect) in [
            ("words", "WC1", "noun"),
            ("verbs", "WC2", "verb"),
            ("adjectives", "WC3", "adjective"),
        ] {
            let wc: String = conn
                .query_row(
                    &format!("SELECT word_class FROM main.{t} WHERE german_word=?1"),
                    params![w],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(wc, expect, "overlay {t} DEFAULT 应自动填 {expect}");
        }
        // 合并 CTE 透出 word_class（overlay 行与 base 行同列可取）
        let wc: String = conn
            .query_row(
                &format!("{ALL_WORDS_CTE} SELECT word_class FROM v_all_words WHERE german_word='WC1'"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(wc, "noun", "合并 CTE 应透出 word_class");
        let base_wc: String = conn
            .query_row(
                &format!("{ALL_ADJECTIVES_CTE} SELECT word_class FROM v_all_adjectives WHERE word_class='adjective' LIMIT 1"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(base_wc, "adjective", "base 行经 CTE 同样带 word_class");
    }

    #[test]
    fn production_base_archive_has_full_vocabulary() {
        // 发布词库的完整性单独校验，不与行为测试共用合成 fixture。
        let path = std::path::Path::new("resources/base.db");
        assert!(path.exists(), "发布底包 resources/base.db 应存在");
        let conn = Connection::open(path).unwrap();
        let total: i64 = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM words)+(SELECT COUNT(*) FROM verbs)\
                 +(SELECT COUNT(*) FROM adjectives)+(SELECT COUNT(*) FROM special_words)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(total >= 900, "发布词库四表合计应 >=900，实际 {total}");
        for (table, expect) in
            [("words", "noun"), ("verbs", "verb"), ("adjectives", "adjective")]
        {
            let bad: i64 = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM {table} WHERE word_class <> ?1"),
                    params![expect],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(bad, 0, "发布底包 {table}.word_class 应固定为 {expect}");
        }
    }

    #[test]
    fn word_class_migrated_on_old_overlay_tables() {
        // 阶段34迁移：老 overlay 三表缺 word_class 时 ALTER 补列，存量行按 DEFAULT 回填；幂等。
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE words (id INTEGER PRIMARY KEY, german_word TEXT NOT NULL, gender TEXT NOT NULL);
             CREATE TABLE verbs (id INTEGER PRIMARY KEY, german_word TEXT NOT NULL);
             CREATE TABLE adjectives (id INTEGER PRIMARY KEY, german_word TEXT NOT NULL);
             INSERT INTO words(german_word,gender) VALUES('Old1','der');
             INSERT INTO verbs(german_word) VALUES('Old2');
             INSERT INTO adjectives(german_word) VALUES('Old3');",
        )
        .unwrap();
        assert!(!column_exists(&conn, "words", "word_class").unwrap());
        migrate_add_word_class(&conn).unwrap();
        for (t, w, expect) in
            [("words", "Old1", "noun"), ("verbs", "Old2", "verb"), ("adjectives", "Old3", "adjective")]
        {
            assert!(column_exists(&conn, t, "word_class").unwrap(), "{t} 应已补列");
            let wc: String = conn
                .query_row(&format!("SELECT word_class FROM {t} WHERE german_word=?1"), params![w], |r| r.get(0))
                .unwrap();
            assert_eq!(wc, expect, "老行 {t} 应回填固定值 {expect}");
        }
        migrate_add_word_class(&conn).unwrap(); // 幂等可重跑
    }

    #[test]
    fn module_filter_and_grouping() {
        // 验证新列 module 的过滤/分组查询口径（base 四表已清空·阶段25，数据全部由 overlay 自造）。
        let conn = setup_layered_db();
        // overlay 插入两个模块的增量词
        conn.execute(
            "INSERT INTO main.words(german_word,gender,module) VALUES('Apfel','der','food')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.words(german_word,gender,module) VALUES('Birne','die','food')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO main.words(german_word,gender,module) VALUES('Auto','das','car')",
            [],
        )
        .unwrap();
        // 1) 分组列模块（等价 list_modules）
        let sql = format!(
            "{ALL_WORDS_CTE} SELECT module, COUNT(*) FROM v_all_words WHERE module IS NOT NULL AND module <> '' GROUP BY module ORDER BY module"
        );
        let mut stmt = conn.prepare(&sql).unwrap();
        let mods: Vec<(String, i64)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .filter_map(|x| x.ok())
            .collect();
        let names: Vec<&str> = mods.iter().map(|(n, _)| n.as_str()).collect();
        assert!(names.contains(&"food") && names.contains(&"car"), "overlay 新模块应列入");
        assert_eq!(mods.iter().find(|(n, _)| n == "food").unwrap().1, 2, "food 应有 2 词");
        // 2) 按模块 IN 过滤计数（等价 module_where 内联字面量）
        let cnt: i64 = conn
            .query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words WHERE module IN ('food','car')"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cnt, 3, "food(2)+car(1)=3");
        // 3) 未选模块（空列表）→ 0=1 恒不匹配
        let zero: i64 = conn
            .query_row(
                &format!("{ALL_WORDS_CTE} SELECT COUNT(*) FROM v_all_words WHERE 0=1"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(zero, 0, "未选模块应无词");
    }
}
