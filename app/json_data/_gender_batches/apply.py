#!/usr/bin/env python3
"""把一个已审查通过的模块写回主映射 JSON 与 base.db。

用法：python apply.py <module>.input.json <module>.done.json
机械审查有 ERROR 时拒绝写入；WARN（锁定规则导致的场景超限）允许。
"""
import json
import shutil
import sqlite3
import sys
from pathlib import Path

from audit import audit

ROOT = Path(__file__).resolve().parents[2]
MAP_PATH = ROOT / "json_data" / "gender_recog_map.json"
DB_PATH = ROOT / "src-tauri" / "resources" / "base.db"
OVERLAY_PATH = Path(r"C:\Users\87115\AppData\Roaming\com.yougerm.app\yougerm_overlay.db")
BACKUP_PATH = DB_PATH.with_name(DB_PATH.name + ".bak_gender_recog_20261207")
OVERLAY_BACKUP_PATH = OVERLAY_PATH.with_name(OVERLAY_PATH.name + ".bak_gender_recog_20261207")


def main(input_path, done_path):
    report = audit(input_path, done_path)
    if report["errors"]:
        print(json.dumps(report, ensure_ascii=False, indent=2))
        raise SystemExit("审查有 ERROR，拒绝写入")

    with open(done_path, encoding="utf-8") as f:
        done = json.load(f)
    with open(MAP_PATH, encoding="utf-8") as f:
        master = json.load(f)
    master.update(done)
    with open(MAP_PATH, "w", encoding="utf-8") as f:
        json.dump(master, f, ensure_ascii=False, indent=2)
        f.write("\n")

    for db, backup in ((DB_PATH, BACKUP_PATH), (OVERLAY_PATH, OVERLAY_BACKUP_PATH)):
        if not backup.exists():
            shutil.copy2(db, backup)
    changed = {}
    for name, db in (("base", DB_PATH), ("overlay", OVERLAY_PATH)):
        conn = sqlite3.connect(db)
        conn.executemany(
            "UPDATE words SET gender_recog=? WHERE german_word=?",
            [(v, k) for k, v in done.items()],
        )
        conn.commit()
        changed[name] = conn.total_changes
        conn.close()
    print(json.dumps({
        "module": Path(input_path).name.replace(".input.json", ""),
        "words": report["words"],
        "scenes": report["scenes"],
        "warnings": report["warnings"],
        "dbChanged": changed,
        "mapKeys": len(master),
        "backup": str(BACKUP_PATH),
    }, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
