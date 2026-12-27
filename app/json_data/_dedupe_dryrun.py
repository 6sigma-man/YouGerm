#!/usr/bin/env python3
"""Generate a conservative dry-run report for database deduplication.

No database writes. Output: app/json_data/_dedupe_dryrun.json
"""
import json
import re
import sqlite3
from collections import defaultdict
from pathlib import Path

DBS = [
    ("base", "app/src-tauri/resources/base.db"),
    ("overlay", r"C:\Users\87115\AppData\Roaming\com.yougerm.app\yougerm_overlay.db"),
]
OUT = Path("app/json_data/_dedupe_dryrun.json")


def norm(s):
    return re.sub(r"\s+", " ", str(s or "").strip().lower())


def clean_form(s):
    s = str(s or "").strip()
    if not s or s in ("-", "—"):
        return None
    s = re.sub(r"\[.*?\]", "", s).strip()
    s = re.sub(r"\s+", " ", s)
    return s or None


def extract_plural(s):
    s = clean_form(s)
    if not s:
        return None
    m = re.match(r"(?:die|der|das)\s+([^\s,;]+)", s, re.I)
    return m.group(1) if m else None


def rows_of(conn, table):
    conn.row_factory = sqlite3.Row
    return [dict(r) for r in conn.execute(f"select * from {table}")]


def completeness(row):
    n = 0
    for k, v in row.items():
        if k in ("id", "created_at"):
            continue
        if v is None:
            continue
        s = str(v).strip()
        if s and s not in ("-", "—"):
            n += 1
    return n


def brief(r):
    return {
        "id": r["id"],
        "word": r["german_word"],
        "meaning_zh": r.get("meaning_zh"),
        "meaning_en": r.get("meaning_en"),
        "completeness": completeness(r),
    }


def main():
    report = {
        "scope": "physical base+overlay semantic duplicates only; base/overlay twins untouched",
        "mode": "dry-run",
        "rules": {
            "case_normalization": True,
            "sich_prefix": True,
            "separator_notation": True,
            "field_backed_inflected_forms": True,
            "ambiguous_or_homonym": "review",
            "overlay_delete": "word_edits tombstone",
            "base_delete": "physical",
        },
        "databases": {},
    }
    summary = {}

    for label, db in DBS:
        conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
        groups = []

        spec = [
            ("words", lambda r: (norm(r["german_word"]), r.get("gender") or "")),
            ("verbs", lambda r: norm(r["german_word"])),
            ("adjectives", lambda r: norm(r["german_word"])),
            ("special_words", lambda r: (r["german_word"], r.get("word_class") or "")),
        ]
        for table, keyfn in spec:
            rows = rows_of(conn, table)
            buckets = defaultdict(list)
            for r in rows:
                buckets[keyfn(r)].append(r)
            for key, rs in buckets.items():
                if len(rs) < 2:
                    continue
                comparable = [
                    {k: v for k, v in r.items() if k not in ("id", "created_at", "german_word")}
                    for r in rs
                ]
                same = all(x == comparable[0] for x in comparable)
                canon = key[0] if isinstance(key, tuple) else key
                keeper = max(
                    rs,
                    key=lambda r: (completeness(r), 0 if r["german_word"] == canon else 1),
                )
                groups.append({
                    "table": table,
                    "type": "exact_normalized_duplicate",
                    "status": "auto" if same else "review",
                    "key": list(key) if isinstance(key, tuple) else key,
                    "keep": brief(keeper),
                    "delete": [brief(r) for r in rs if r["id"] != keeper["id"]],
                    "reason": "all fields identical except id/created_at/case" if same
                    else "same key but differing fields or meanings; manual review",
                })

        rows = rows_of(conn, "verbs")
        formmap = defaultdict(set)
        fieldmap = defaultdict(set)
        vfields = [
            "third_person_singular_present", "third_person_singular_past", "past_participle",
            "conj_present_ich", "conj_present_du", "conj_present_er_es_sie",
            "conj_present_ihr", "conj_present_wir_sie_Sie",
            "conj_past_ich", "conj_past_du", "conj_past_er_es_sie",
            "conj_past_ihr", "conj_past_wir_sie_Sie",
        ]
        for r in rows:
            for f in vfields:
                v = clean_form(r.get(f))
                if v:
                    formmap[norm(v)].add(r["german_word"])
                    fieldmap[(norm(v), r["german_word"])].add(f)
        for r in rows:
            targets = sorted(x for x in formmap.get(norm(r["german_word"]), set()) if x != r["german_word"])
            if not targets:
                continue
            amb = len(targets) > 1
            keeper_rows = [x for x in rows if x["german_word"] in targets]
            keeper = max(keeper_rows, key=completeness) if keeper_rows else None
            status = "review" if amb or (keeper and completeness(keeper) < completeness(r)) else "auto"
            groups.append({
                "table": "verbs",
                "type": "inflected_form",
                "status": status,
                "candidate": brief(r),
                "targets": [brief(x) for x in keeper_rows],
                "matched_fields": sorted({f for t in targets for f in fieldmap.get((norm(r["german_word"]), t), set())}),
                "keep": brief(keeper) if keeper else None,
                "delete": [brief(r)],
                "reason": "multiple possible lemmas" if amb
                else ("candidate row is more complete than lemma" if status == "review"
                      else "field explicitly maps form to lemma"),
            })

        rows = rows_of(conn, "adjectives")
        cmap = defaultdict(set)
        cfield = defaultdict(set)
        for r in rows:
            for f in ("comparative", "superlative"):
                v = clean_form(r.get(f))
                if v:
                    cmap[norm(v)].add(r["german_word"])
                    cfield[(norm(v), r["german_word"])].add(f)
        for r in rows:
            targets = sorted(x for x in cmap.get(norm(r["german_word"]), set()) if x != r["german_word"])
            if not targets:
                continue
            amb = len(targets) > 1
            keeper_rows = [x for x in rows if x["german_word"] in targets]
            keeper = max(keeper_rows, key=completeness) if keeper_rows else None
            status = "review" if amb or (keeper and completeness(keeper) < completeness(r)) else "auto"
            groups.append({
                "table": "adjectives",
                "type": "degree_form",
                "status": status,
                "candidate": brief(r),
                "targets": [brief(x) for x in keeper_rows],
                "matched_fields": sorted({f for t in targets for f in cfield.get((norm(r["german_word"]), t), set())}),
                "keep": brief(keeper) if keeper else None,
                "delete": [brief(r)],
                "reason": "multiple possible base forms" if amb
                else ("candidate row is more complete than base form" if status == "review"
                      else "comparative/superlative field explicitly maps to base form"),
            })

        rows = rows_of(conn, "words")
        pmap = defaultdict(set)
        pfield = defaultdict(set)
        for r in rows:
            p = extract_plural(r.get("plural_format"))
            if p:
                pmap[norm(p)].add(r["german_word"])
                pfield[(norm(p), r["german_word"])].add("plural_format")
        for r in rows:
            targets = sorted(x for x in pmap.get(norm(r["german_word"]), set()) if x != r["german_word"])
            if not targets:
                continue
            amb = len(targets) > 1
            keeper_rows = [x for x in rows if x["german_word"] in targets]
            keeper = max(keeper_rows, key=completeness) if keeper_rows else None
            status = "review" if amb or (keeper and completeness(keeper) < completeness(r)) else "auto"
            groups.append({
                "table": "words",
                "type": "plural_form",
                "status": status,
                "candidate": brief(r),
                "targets": [brief(x) for x in keeper_rows],
                "matched_fields": sorted({f for t in targets for f in pfield.get((norm(r["german_word"]), t), set())}),
                "keep": brief(keeper) if keeper else None,
                "delete": [brief(r)],
                "reason": "multiple possible singular forms" if amb
                else ("candidate row is more complete than singular row" if status == "review"
                      else "plural_format explicitly maps to singular noun"),
            })

        for g in groups:
            if g["type"] != "exact_normalized_duplicate":
                g["status"] = "review"
                g["reason"] = (
                    "field-backed morphology mapping is not reliable enough for automatic deletion; "
                    "possible homonym or independent lemma, manual review required"
                )

        auto = [g for g in groups if g["status"] == "auto"]
        review = [g for g in groups if g["status"] == "review"]
        report["databases"][label] = {
            "db": db,
            "auto": auto,
            "review": review,
            "autoCount": len(auto),
            "reviewCount": len(review),
        }
        summary[label] = {"auto": len(auto), "review": len(review)}
        conn.close()

    report["summary"] = summary
    OUT.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print("wrote", OUT)
    print(json.dumps(summary, ensure_ascii=False, indent=2))
    for label in ("base", "overlay"):
        print("auto samples", label)
        for g in report["databases"][label]["auto"][:8]:
            word = (g.get("candidate") or {}).get("word") or g.get("key")
            keep = (g.get("keep") or {}).get("word")
            print(" ", g["table"], g["type"], word, "->", keep)


if __name__ == "__main__":
    main()
