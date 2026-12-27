-- 发布烘焙（1.2.0）：把本机 overlay 的个人导入词并入随包 base 底包。
-- overlay 行 id 恒 ≥ 1,000,000（ensure_overlay_word_seq 抬高 AUTOINCREMENT 起点），base 行 id 1~999,999，主键天然无冲突。
-- 去重按 german_word 用 WHERE NOT EXISTS 跨库判定。
-- ⚠ 不能用 CREATE UNIQUE INDEX ON base.words(...)：SQLite 禁止在 ATTACH 的其他库里建索引（会静默失败退化成全量插入）。
ATTACH DATABASE 'E:/funny_project/YouGerm/app/src-tauri/resources/base.db' AS base;

INSERT INTO base.words         SELECT * FROM main.words         m WHERE NOT EXISTS (SELECT 1 FROM base.words         x WHERE x.german_word = m.german_word);
INSERT INTO base.verbs         SELECT * FROM main.verbs         m WHERE NOT EXISTS (SELECT 1 FROM base.verbs         x WHERE x.german_word = m.german_word);
INSERT INTO base.adjectives    SELECT * FROM main.adjectives    m WHERE NOT EXISTS (SELECT 1 FROM base.adjectives    x WHERE x.german_word = m.german_word);
INSERT INTO base.special_words SELECT * FROM main.special_words m WHERE NOT EXISTS (SELECT 1 FROM base.special_words x WHERE x.german_word = m.german_word);

SELECT 'words',         (SELECT COUNT(*) FROM base.words),         (SELECT COUNT(*) FROM main.words);
SELECT 'verbs',         (SELECT COUNT(*) FROM base.verbs),         (SELECT COUNT(*) FROM main.verbs);
SELECT 'adjectives',    (SELECT COUNT(*) FROM base.adjectives),    (SELECT COUNT(*) FROM main.adjectives);
SELECT 'special_words', (SELECT COUNT(*) FROM base.special_words), (SELECT COUNT(*) FROM main.special_words);
SELECT 'total', (SELECT COUNT(*) FROM base.words) + (SELECT COUNT(*) FROM base.verbs) + (SELECT COUNT(*) FROM base.adjectives) + (SELECT COUNT(*) FROM base.special_words), 0;
SELECT 'dup_german_word_left', (SELECT COUNT(*) FROM (SELECT german_word FROM base.words GROUP BY german_word HAVING COUNT(*) > 1));
SELECT 'max_id_words',  (SELECT MAX(id) FROM base.words), (SELECT MAX(id) FROM base.special_words);

DETACH DATABASE base;
