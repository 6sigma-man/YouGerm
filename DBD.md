# 📄 文档 3：数据库设计

# YouGerm 数据库设计文档 (SQLite)

## 1. 表结构定义 (DDL)

> 说明：`base.db` 与 `overlay.db` 的表结构一致。`base.db` 初始仅 `words` 表有数据；`overlay.db` 包含完整表结构，记录所有用户行为、增量词和成绩。

sql

```
-- 开启外键约束
PRAGMA foreign_keys = ON;
-- 开启 WAL 模式 (在连接初始化时执行)
-- PRAGMA journal_mode = WAL;

-- 1. 用户表 (Base 中为空，全在 Overlay)
CREATE TABLE IF NOT EXISTS users (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

-- 2. 单词库表 (Base 初始有数据，Overlay 放增量)
-- 注意：Overlay 的 id 需与 Base 的 id 不冲突。建议 Overlay 的 id 起始值为 1,000,000
CREATE TABLE IF NOT EXISTS words (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    german_word TEXT NOT NULL,
    gender TEXT NOT NULL CHECK(gender IN ('der', 'die', 'das')),
    phonetic TEXT,
    meaning_zh TEXT,
    meaning_en TEXT,
    single_format TEXT, -- 单数完整格式 (如: der Mann [dɛʁ man])
    plural_format TEXT, -- 复数完整格式 (如: die Männer [diː ˈmɛnɐ])
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(german_word, gender) -- 幂等校验
);

-- 3. 测试记录表 (全在 Overlay)
CREATE TABLE IF NOT EXISTS test_records (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    question_count INTEGER NOT NULL,
    correct_count INTEGER NOT NULL,
    accuracy REAL NOT NULL,
    duration_seconds INTEGER NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

-- 4. 测试明细表 (全在 Overlay)
CREATE TABLE IF NOT EXISTS test_details (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    record_id INTEGER NOT NULL,
    word_id INTEGER NOT NULL,
    user_choice TEXT NOT NULL CHECK(user_choice IN ('der', 'die', 'das')),
    is_correct INTEGER NOT NULL CHECK(is_correct IN (0, 1)),
    FOREIGN KEY (record_id) REFERENCES test_records(id) ON DELETE CASCADE
);

-- 5. 错题本表 (全在 Overlay)
CREATE TABLE IF NOT EXISTS mistake_book (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    word_id INTEGER NOT NULL,
    added_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(user_id, word_id),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);

-- 6. 合并视图 (Overlay 中创建，用于统一查询)
-- 查询时前端直接 SELECT * FROM v_all_words
CREATE VIEW IF NOT EXISTS v_all_words AS
    SELECT * FROM base.words
    UNION ALL
    SELECT * FROM main.words;
```



## 2. 关键查询逻辑（基于视图）

### 2.1 抽题逻辑（从合并视图随机抽取）

sql

```
SELECT * FROM v_all_words
ORDER BY RANDOM()
LIMIT ?;
```



### 2.2 判断增量单词是否重复（导入前校验）

sql

```
SELECT 1 FROM base.words WHERE german_word = ? AND gender = ?
UNION
SELECT 1 FROM main.words WHERE german_word = ? AND gender = ?;
```



### 2.3 排行榜查询 (按题量维度，取前 10 名)

sql

```
SELECT u.username, tr.accuracy, tr.duration_seconds, tr.created_at
FROM test_records tr
JOIN users u ON tr.user_id = u.id
WHERE tr.question_count = ? -- 例如 10
GROUP BY tr.user_id -- 同一用户只取最佳成绩
HAVING tr.accuracy = MAX(tr.accuracy) AND tr.duration_seconds = MIN(tr.duration_seconds)
ORDER BY tr.accuracy DESC, tr.duration_seconds ASC
LIMIT 10;
```



### 2.4 错题重练答对后移出

sql

```
DELETE FROM mistake_book WHERE user_id = ? AND word_id = ?;
```