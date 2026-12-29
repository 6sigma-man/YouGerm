"""将 b12-wordsadded-1..9 按 B1 官方词表拆分为 b1-wordsadded-1..N / b2-wordsadded-1..M。

判定口径：german_word 去首尾空白、折叠连续空白并忽略大小写后，若命中参考 JSON 词条则归 b1，否则归 b2。
每张词表按原 b12 组号升序、再按 id 升序，分别汇总 b1 与 b2 后按 CHUNK 连续递增编号。
用法：python scripts/split_b12_modules.py [--dry-run]
"""
import json
import re
import shutil
import sqlite3
import sys
import time
from pathlib import Path

REF = Path(r"D:\Desktop\2026-德语学习计划\b1-歌德官方-words.json")
OVERLAY = Path(r"C:\Users\87115\AppData\Roaming\com.yougerm.app\yougerm_overlay.db")
BASE = Path(r"E:\funny_project\YouGerm\app\src-tauri\resources\base.db")
OVERLAY_BACKUPS = OVERLAY.parent / "backups"
BASE_BACKUPS = Path(r"E:\funny_project\YouGerm\backups")
TABLES = ["words", "verbs", "adjectives", "special_words"]
CHUNK = 120


def norm(s: str) -> str:
    return re.sub(r"\s+", " ", str(s or "").strip()).lower()


def load_ref() -> set[str]:
    data = json.loads(REF.read_text(encoding="utf-8"))
    words = data.values() if isinstance(data, dict) else data
    return {norm(w) for w in words if w}


def rows_of(conn: sqlite3.Connection, table: str):
    sql = (
        f"SELECT id, german_word, module FROM main.{table} "
        "WHERE module LIKE 'b12-wordsadded-%' "
        "ORDER BY CAST(substr(module, instr(module, '-wordsadded-') + 12) AS INTEGER), id"
    )
    return conn.execute(sql).fetchall()


def plan_of(rows, b1_ref: set[str]) -> dict[int, str]:
    groups = {"b1": [], "b2": []}
    for row_id, word, _ in rows:
        groups["b1" if norm(word) in b1_ref else "b2"].append(row_id)
    out: dict[int, str] = {}
    for prefix, ids in groups.items():
        # 尽量均分成 ceil(n/CHUNK) 组，避免末尾出现只有几个词的碎片模块
        k = (len(ids) + CHUNK - 1) // CHUNK
        if k == 0:
            continue
        base, extra = divmod(len(ids), k)
        start = 0
        for i in range(k):
            size = base + (1 if i < extra else 0)
            mod = f"{prefix}-wordsadded-{i + 1}"
            for row_id in ids[start : start + size]:
                out[row_id] = mod
            start += size
    return out


def apply_db(path: Path, b1_ref: set[str], dry_run: bool):
    conn = sqlite3.connect(path)
    conn.execute("PRAGMA busy_timeout=5000")
    print(f"== {path} ==")
    plans = {}
    for tbl in TABLES:
        rows = rows_of(conn, tbl)
        plan = plan_of(rows, b1_ref)
        plans[tbl] = plan
        by_mod: dict[str, int] = {}
        for m in plan.values():
            by_mod[m] = by_mod.get(m, 0) + 1
        print(f"  {tbl}: {len(rows)} rows -> " + ", ".join(f"{k}={v}" for k, v in sorted(by_mod.items())))
    if dry_run:
        conn.close()
        return
    ts = int(time.time())
    backup_dir = OVERLAY_BACKUPS if path == OVERLAY else BASE_BACKUPS
    backup_dir.mkdir(parents=True, exist_ok=True)
    backup = backup_dir / f"{path.stem}_before_b12_split_{ts}.db"
    shutil.copy2(path, backup)
    print(f"  backup: {backup}")
    try:
        for tbl in TABLES:
            conn.executemany(
                f"UPDATE main.{tbl} SET module=? WHERE id=?",
                [(mod, row_id) for row_id, mod in plans[tbl].items()],
            )
        conn.commit()
        for tbl in TABLES:
            left = conn.execute(
                f"SELECT COUNT(*) FROM main.{tbl} WHERE module LIKE 'b12-wordsadded-%'"
            ).fetchone()[0]
            assert left == 0, f"{tbl} 仍残留 {left} 条 b12 模块"
        print("  done")
    except Exception:
        conn.rollback()
        raise
    finally:
        conn.close()


def main():
    dry = "--dry-run" in sys.argv
    b1_ref = load_ref()
    print(f"B1 参考词条: {len(b1_ref)} 个规范化词形, dry_run={dry}")
    apply_db(OVERLAY, b1_ref, dry)
    apply_db(BASE, b1_ref, dry)


if __name__ == "__main__":
    main()
