"""Targeted re-render of German @5 audio affected by DE_PRONUNCIATION_MAP.

Replicates app/src-tauri/src/supertonic.rs `de_pronunciation_text` identically,
synthesizes only the affected words with the project's exact Supertonic CLI
(`--lang=de --sid=5 --speed=1.0`), writes the new hashed @5 WAV, and removes the
old hashed WAV. Untouched words and their caches remain byte-identical.
"""
from __future__ import annotations

import json
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from audit_pronunciation import (  # noqa: E402
    KEY_PREFIX,
    WAV_DIR,
    de_text,
    merged_words,
    sqlite3,
    wav_name,
)
from refine_pronunciation import synth  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[1]


def main() -> None:
    conn = sqlite3.connect(
        pathlib.Path(os.environ["APPDATA"]) / "com.yougerm.app" / "yougerm_overlay.db"
    )
    conn.execute("ATTACH ? AS base", (str(ROOT / "app" / "src-tauri" / "resources" / "base.db"),))
    words = merged_words(conn)
    conn.close()

    targets = []
    for table, wid, word, _ in words:
        new_text = de_text(word)
        if new_text == word.strip():
            continue
        old_p = WAV_DIR / wav_name(table, wid, word)
        new_p = WAV_DIR / wav_name(table, wid, new_text)
        targets.append((f"{KEY_PREFIX[table]}_{wid}", word, new_text, old_p, new_p))

    print(f"targeted words: {len(targets)}", flush=True)
    import tempfile
    with tempfile.TemporaryDirectory(prefix="de_fix_") as td:
        tmp = pathlib.Path(td) / "out.wav"
        for i, (key, word, text, old_p, new_p) in enumerate(targets, 1):
            synth(text, tmp)
            import shutil
            shutil.copyfile(tmp, new_p)
            if old_p.is_file() and old_p != new_p:
                old_p.unlink()
            print(f"  {i}/{len(targets)} {key:22s} {word:24s} -> {text}", flush=True)
    print("done", flush=True)


if __name__ == "__main__":
    import os
    main()
