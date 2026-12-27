#!/usr/bin/env python3
"""共用只读查询：按桌面端实际合并口径读取四类有效词，供大审查脚本/人工复核使用。

不写数据库。用法：
    import sys; sys.path.insert(0, r'app\\json_data')
    from _audit_common import connect, effective_rows, form_of, ipa_of
"""
import re
import sqlite3

BASE_DB = r"E:\funny_project\YouGerm\app\release\YouGerm_1.2.3_Portable\resources\base.db"
OVERLAY_DB = r"C:\Users\87115\AppData\Roaming\com.yougerm.app\yougerm_overlay.db"

COLUMNS = {
    "words": [
        "id", "german_word", "gender", "phonetic", "meaning_zh", "meaning_en",
        "single_format", "plural_format", "module", "example_de", "example_phonetic",
        "example_zh", "example_en", "word_class", "gender_recog", "created_at",
    ],
    "verbs": [
        "id", "german_word", "module", "phonetic", "meaning_zh", "meaning_en",
        "verb_type", "separable", "auxiliary", "past_participle",
        "third_person_singular_present", "third_person_singular_past", "original_format",
        "example_de", "example_phonetic", "example_zh", "example_en", "word_class",
        "conj_present_ich", "conj_present_du", "conj_present_er_es_sie",
        "conj_present_ihr", "conj_present_wir_sie_Sie",
        "conj_past_ich", "conj_past_du", "conj_past_er_es_sie",
        "conj_past_ihr", "conj_past_wir_sie_Sie", "created_at",
    ],
    "adjectives": [
        "id", "german_word", "module", "phonetic", "meaning_zh", "meaning_en",
        "adjective_type", "comparative", "superlative", "original_format",
        "example_de", "example_phonetic", "example_zh", "example_en", "word_class", "created_at",
    ],
    "special_words": [
        "id", "german_word", "word_class", "module", "phonetic", "meaning_zh", "meaning_en",
        "single_format", "example_de", "example_phonetic", "example_zh", "example_en",
        "special_original", "special_comparative", "special_superlative", "special_origin",
        "special_note_zh", "special_note_en", "created_at",
    ],
}


def connect():
    con = sqlite3.connect(f"file:{OVERLAY_DB}?mode=ro", uri=True)
    con.row_factory = sqlite3.Row
    con.execute(f"ATTACH DATABASE '{BASE_DB}' AS base")
    return con


def effective_sql(table):
    cols = ", ".join(COLUMNS[table])
    return f"""
    WITH v AS (
        SELECT {cols} FROM base.{table} b
        WHERE NOT EXISTS (SELECT 1 FROM word_edits e WHERE e.table_name='{table}' AND e.base_rowid=b.id AND e.tombstone=1)
          AND NOT EXISTS (SELECT 1 FROM word_edits e2 WHERE e2.table_name='{table}' AND e2.base_rowid=b.id AND e2.tombstone=0)
          AND NOT EXISTS (SELECT 1 FROM word_edits e4 WHERE e4.table_name='{table}' AND e4.base_rowid=-b.id AND e4.tombstone=1)
          AND NOT EXISTS (SELECT 1 FROM {table} twin WHERE twin.id=b.id AND b.id>=1000000)
        UNION ALL
        SELECT {cols} FROM {table} m
        WHERE NOT EXISTS (SELECT 1 FROM word_edits e3 WHERE e3.table_name='{table}' AND e3.overlay_rowid=m.id AND e3.tombstone=1)
    )
    SELECT * FROM v
    """


def effective_rows(con, table):
    return [dict(r) for r in con.execute(effective_sql(table))]


def form_of(value):
    """取 'die Regenschirme [diː ...]' 的词形部分。"""
    s = re.sub(r"\[[^\]]*\]", "", str(value or "")).strip()
    return re.sub(r"\s+", " ", s)


def ipa_of(value):
    """取方括号里的 IPA；没有则返回空串。"""
    m = re.search(r"\[([^\]]+)\]", str(value or ""))
    return m.group(1).strip() if m else ""


def split_form(value):
    return form_of(value), ipa_of(value)
