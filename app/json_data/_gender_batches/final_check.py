#!/usr/bin/env python3
"""全部模块完成后的总校验：映射覆盖、双库一致、旧苏式残留、全局机械违规。"""
import json
import sqlite3
from pathlib import Path

from audit import BAN, detect

ROOT = Path(__file__).resolve().parents[2]
MAP_PATH = ROOT / "json_data" / "gender_recog_map.json"
BASE = ROOT / "src-tauri" / "resources" / "base.db"
OVERLAY = Path(r"C:\Users\87115\AppData\Roaming\com.yougerm.app\yougerm_overlay.db")

with open(MAP_PATH, encoding="utf-8") as f:
    master = json.load(f)

rows = {}
for db in (BASE, OVERLAY):
    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    for w, g in conn.execute("select german_word,gender from words"):
        rows[w] = g  # overlay 后写，覆盖 base，与 UI 优先级一致
    conn.close()

missing = sorted(set(rows) - set(master))
extra = sorted(set(master) - set(rows))
soviet = [w for w, v in master.items() if "苏式" in v or "Soviet" in v]
format_bad, scene_bad, banned_bad = [], [], []
for w, g in rows.items():
    v = master.get(w, "")
    if v.count(";") != 1:
        format_bad.append(w)
        continue
    zh, en = v.split(";", 1)
    if len(detect(g, v, zh, en)) != 1:
        scene_bad.append(w)
    if any(b in v for b in BAN):
        banned_bad.append(w)

mismatch = {}
for name, db in (("base", BASE), ("overlay", OVERLAY)):
    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    bad = [w for w, v in conn.execute("select german_word,gender_recog from words") if master.get(w) != v]
    conn.close()
    mismatch[name] = len(bad)

print(json.dumps({
    "mapKeys": len(master),
    "dbUniqueWords": len(rows),
    "missing": len(missing),
    "extra": len(extra),
    "soviet": len(soviet),
    "formatBad": len(format_bad),
    "sceneBad": len(scene_bad),
    "bannedBad": len(banned_bad),
    "dbMismatch": mismatch,
    "samples": {
        "missing": missing[:10],
        "soviet": soviet[:10],
        "sceneBad": scene_bad[:10],
    },
}, ensure_ascii=False, indent=2))
