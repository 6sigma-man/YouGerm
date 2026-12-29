"""Offline German pronunciation risk audit for the merged 11,671-word vocabulary.

Step 1 of the pronunciation QA pipeline: no ASR model required.
Scans every merged word (base.db + overlay.db, same CTE exclusion rules as db.rs),
maps it to its `@5` (UI Voice 6) cached WAV via Rust's exact short_hash,
and assigns deterministic risk tags + audio anomalies.

Outputs:
  scripts/pronunciation_high_risk.csv  - all flagged words, sorted by risk score
  scripts/pronunciation_audit_summary.json - counts by tag and anomaly
"""
from __future__ import annotations

import csv
import json
import os
import pathlib
import re
import sqlite3
import wave

import numpy as np

ROOT = pathlib.Path(__file__).resolve().parents[1]
BASE_DB = ROOT / "app" / "src-tauri" / "resources" / "base.db"
OVERLAY_DB = pathlib.Path(os.environ["APPDATA"]) / "com.yougerm.app" / "yougerm_overlay.db"
WAV_DIR = ROOT / "voice_data" / "voices" / "de" / "supertonic"
OUT_CSV = ROOT / "scripts" / "pronunciation_high_risk.csv"
OUT_JSON = ROOT / "scripts" / "pronunciation_audit_summary.json"

MASK = (1 << 64) - 1


def short_hash(s: str) -> str:
    """Exact port of app/src-tauri/src/supertonic.rs::short_hash."""
    h = 0xCBF29CE484222325
    for b in s.encode("utf-8"):
        h ^= b
        h = (h * 0x00001000000001B3) & MASK
    return f"{h:016x}"


KEY_PREFIX = {
    "words": "noun",
    "verbs": "verb",
    "adjectives": "adjective",
    "special_words": "special",
}


def wav_name(table: str, word_id: int, text: str) -> str:
    key = f"{KEY_PREFIX[table]}_{word_id}"
    return f"{key}@5-s1.00-h{short_hash(text.strip())[:8]}.wav"


# 与 app/src-tauri/src/supertonic.rs::de_pronunciation_text 保持一致。
MAPPING_FILE = pathlib.Path(__file__).resolve().parent / "pronunciation_mapping_final.json"
DE_MAPPING: dict[str, str] = json.loads(MAPPING_FILE.read_text(encoding="utf-8")) if MAPPING_FILE.is_file() else {}
ACCENTS = {
    "é": "e", "è": "e", "ê": "e", "ë": "e",
    "á": "a", "à": "a", "â": "a",
    "í": "i", "ì": "i", "î": "i", "ï": "i",
    "ó": "o", "ò": "o", "ô": "o", "õ": "o",
    "ú": "u", "ù": "u", "û": "u",
    "ç": "c", "ñ": "n",
}


def de_text(raw: str) -> str:
    s = raw.strip()
    if s in DE_MAPPING:
        return DE_MAPPING[s]
    return "".join(ACCENTS.get(c, c) for c in s)


def wav_of(table: str, word_id: int, word: str) -> str:
    return wav_name(table, word_id, de_text(word))


def merged_words(conn: sqlite3.Connection) -> list[tuple[str, int, str, str]]:
    out: list[tuple[str, int, str, str]] = []
    for t in ("words", "verbs", "adjectives", "special_words"):
        q = f"""
        SELECT id, german_word, COALESCE(meaning_zh, '') FROM (
          SELECT id, german_word, meaning_zh FROM base.{t} b
           WHERE NOT EXISTS (SELECT 1 FROM main.word_edits e WHERE e.table_name='{t}' AND e.base_rowid=b.id AND e.tombstone=1)
             AND NOT EXISTS (SELECT 1 FROM main.word_edits e2 WHERE e2.table_name='{t}' AND e2.base_rowid=b.id AND e2.tombstone=0)
             AND NOT EXISTS (SELECT 1 FROM main.word_edits e4 WHERE e4.table_name='{t}' AND e4.base_rowid=-b.id AND e4.tombstone=1)
             AND NOT EXISTS (SELECT 1 FROM main.{t} twin WHERE twin.id=b.id AND b.id>=1000000)
          UNION ALL
          SELECT id, german_word, meaning_zh FROM main.{t} m
           WHERE NOT EXISTS (SELECT 1 FROM main.word_edits e3 WHERE e3.table_name='{t}' AND e3.overlay_rowid=m.id AND e3.tombstone=1)
        )
        """
        for wid, w, zh in conn.execute(q):
            out.append((t, wid, w or "", zh or ""))
    return out


# Risk rules, weighted. Each hit records a short machine-readable tag.
ENGLISH_LOAN = re.compile(
    r"(?i)\b(?:computer|manager|team|job|software|hardware|handy|design|internet|online|"
    r"offline|stress|service|fashion|hobby|club|rock|pop|jazz|hotel|restaurant|caf[eé]|"
    r"garage|budget|marketing|container|scanner|ticket|email|e-mail|web|app|blog|chat|"
    r"cool|smart|show|shop|start|stop|check|test|download|upload|update|link|server|"
    r"user|event|team|sponsor|fan|rapper|dj|pc|tv|cd|dvd|usb|wifi|wi-fi|ok|o\.k\.)",
)
ENGLISH_SUFFIX = re.compile(r"(?i)(?:ing|ment|able|ible|ness|less|ship|ware)$")
ABBREV = re.compile(r"(?:\b[A-Za-zÄÖÜäöü]{1,4}\.|\b(?:z\.B\.|bzw\.|ca\.|usw\.|etc\.|Nr\.|St\.|Dr\.|Prof\.|inkl\.|exkl\.|max\.|min\.|vs\.|ca))")
SYMBOL_DIGIT = re.compile(r"[0-9%€$£&/+=@#§]")
PARENS = re.compile(r"[()\[\]{}]")
NON_DE_CHAR = re.compile(r"[^A-Za-zÄÖÜäöüß0-9\s\-.'/]")
HYPHEN = "-"
SHORT_UE = re.compile(r"ü(?=[bd fg h k l m n p r s t x z])", re.I)
CH_DIGRAPH = re.compile(r"(?i)ch")
IG_ENDING = re.compile(r"(?i)ig$")
TION_SION = re.compile(r"(?i)(?:tion|sion|zz)$")
ENGLISH_DIGRAPH = re.compile(r"(?i)(?:sh|th|wh|oo|ee|ey|ay|ai|ou|gh)")

RULES: list[tuple[str, int, re.Pattern[str] | str]] = [
    ("english_loanword", 4, ENGLISH_LOAN),
    ("english_suffix", 3, ENGLISH_SUFFIX),
    ("abbreviation", 5, ABBREV),
    ("symbol_or_digit", 4, SYMBOL_DIGIT),
    ("parentheses", 4, PARENS),
    ("non_german_char", 5, NON_DE_CHAR),
    ("hyphen", 2, HYPHEN),
    ("short_umlaut_u", 2, SHORT_UE),
    ("ch_digraph", 1, CH_DIGRAPH),
    ("ig_ending", 1, IG_ENDING),
    ("tion_sion", 2, TION_SION),
    ("english_digraph", 2, ENGLISH_DIGRAPH),
]


def audio_stats(path: pathlib.Path) -> tuple[float, float, float]:
    """Return (duration_seconds, silence_ratio, peak_amplitude)."""
    with wave.open(str(path), "rb") as w:
        rate = w.getframerate()
        n = w.getnframes()
        raw = w.readframes(n)
    if n == 0 or rate == 0:
        return 0.0, 1.0, 0.0
    data = np.frombuffer(raw, dtype=np.int16).astype(np.float32) / 32768.0
    dur = n / rate
    peak = float(np.max(np.abs(data))) if data.size else 0.0
    # 20 ms frames, -40 dBFS threshold
    hop = max(1, int(rate * 0.02))
    frames = data[: (len(data) // hop) * hop].reshape(-1, hop)
    rms = np.sqrt(np.mean(frames * frames, axis=1)) if frames.size else np.array([0.0])
    silent = float(np.mean(rms < 0.01))
    return dur, silent, peak


def main() -> None:
    conn = sqlite3.connect(OVERLAY_DB)
    conn.execute("ATTACH ? AS base", (str(BASE_DB),))
    words = merged_words(conn)
    conn.close()

    tag_counts: dict[str, int] = {}
    anomaly_counts: dict[str, int] = {}
    rows: list[dict[str, object]] = []
    missing = 0

    for table, wid, word, zh in words:
        tags: list[str] = []
        score = 0
        for tag, weight, pat in RULES:
            hit = (pat in word) if isinstance(pat, str) else bool(pat.search(word))
            if hit:
                tags.append(tag)
                score += weight
                tag_counts[tag] = tag_counts.get(tag, 0) + 1
        if len(word) >= 18:
            tags.append("long_word")
            score += 2
            tag_counts["long_word"] = tag_counts.get("long_word", 0) + 1

        fname = wav_of(table, wid, word)
        p = WAV_DIR / fname
        dur = sil = peak = -1.0
        if not p.is_file():
            missing += 1
            tags.append("missing_wav")
            score += 10
            anomaly_counts["missing_wav"] = anomaly_counts.get("missing_wav", 0) + 1
        else:
            dur, sil, peak = audio_stats(p)
            if dur > 2.5:
                tags.append("audio_long")
                anomaly_counts["audio_long"] = anomaly_counts.get("audio_long", 0) + 1

        if tags:
            priority = "P1" if score >= 7 else ("P2" if score >= 4 else "P3")
            rows.append({
                "priority": priority,
                "score": score,
                "key": f"{KEY_PREFIX[table]}_{wid}",
                "table": table,
                "id": wid,
                "german_word": word,
                "meaning_zh": zh.replace("\n", " ")[:80],
                "duration_s": round(dur, 3),
                "silence_ratio": round(sil, 3),
                "peak": round(peak, 3),
                "risk_tags": "|".join(tags),
                "wav": fname,
            })

    rows.sort(key=lambda r: (-int(r["score"]), str(r["german_word"])))
    with OUT_CSV.open("w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
        w.writeheader()
        w.writerows(rows)

    summary = {
        "total_words": len(words),
        "flagged_words": len(rows),
        "missing_wav": missing,
        "tag_counts": dict(sorted(tag_counts.items(), key=lambda kv: -kv[1])),
        "anomaly_counts": anomaly_counts,
        "P1": sum(1 for r in rows if r["priority"] == "P1"),
        "P2": sum(1 for r in rows if r["priority"] == "P2"),
        "P3": sum(1 for r in rows if r["priority"] == "P3"),
    }
    OUT_JSON.write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(summary, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
