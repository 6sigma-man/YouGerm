"""Generate Edge TTS de-DE-KatjaNeural candidate WAVs for IPA-deviant German words.

Candidates:
  1. All words with PER >= 0.75 in scripts/pronunciation_ipa_report.csv
  2. All merged-vocabulary words whose phonetic contains /ʒ/ or /d͡ʒ/

Uses plain-text synthesis (Edge free WebSocket rejects raw SSML tags). Outputs
16 kHz mono 16-bit WAVs under outer_tools/_models/override_candidates/<key>__v<n>.wav
plus scripts/pronunciation_override_candidates.json for the IPA scoring step.

Run with system Python (has edge_tts + imageio-ffmpeg).
"""
from __future__ import annotations

import asyncio
import csv
import json
import os
import pathlib
import sqlite3
import subprocess
import sys

import edge_tts
import imageio_ffmpeg

FFMPEG = imageio_ffmpeg.get_ffmpeg_exe()

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from audit_pronunciation import merged_words  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[1]
CAND_DIR = ROOT / "outer_tools" / "_models" / "override_candidates"
META = pathlib.Path(__file__).resolve().parent / "pronunciation_override_candidates.json"
IPA_REPORT = pathlib.Path(__file__).resolve().parent / "pronunciation_ipa_report.csv"
VOICE = "de-DE-KatjaNeural"
CONCURRENCY = 4

# 拼写替身候选：Edge 常规拼读不达标时用于逼近词库 IPA（仅用于合成文本，不改词面）
SPELL_VARIANTS: dict[str, list[str]] = {
    "Show": ["Schow", "Scho"],
    "Chor": ["Koor", "Kohr"],
    "Schuh": ["Schuh"],
    "Chaussee": ["Schaussee", "Scho-see"],
    "Jazz": ["Dschäss", "Jäss"],
    "Ohr": ["Ohr"],
    "Saison": ["Säson", "Seh-son"],
    "Bosheit": ["Bosheit"],
    "er": ["er"],
    "ihr": ["ihr"],
    "eher": ["eher"],
    "inner": ["inner"],
    "um": ["um"],
    "Radrennen": ["Rad-rennen"],
    "Restaurant": ["Restorang", "Restaurang"],
    "Recherche": ["Recherche"],
    "Dossier": ["Dossieh"],
    "Segway": ["Seg-wei"],
    "Restaurantmanager": ["Restaurang-manager"],
    "CD": ["Zeh-Deh", "C D"],
    "Regie": ["Regie"],
    "These": ["These"],
    "WG": ["Weh-Geh", "W G"],
    "Haerdoepfel": ["Herzöpfel"],
    "Poulet": ["Pu-leh"],
    "Au-pair": ["O-pähr"],
    "Annonce": ["Annonss"],
    "Bart": ["Bart"],
    "Grüezi": ["Grüezi"],
    "Etage": ["Etage"],
    "Garage": ["Garage"],
    "Regisseur": ["Regisseur"],
    "Journal": ["Journal"],
    "Passagier": ["Passagier"],
    "Hommage": ["Hommage"],
    "Engagement": ["Engagement"],
    "Sabotage": ["Sabotage"],
    "Reportage": ["Reportage"],
    "Chefetage": ["Chefetage"],
    "Demontage": ["Demontage"],
    "Orange": ["Orange"],
    "Journalist": ["Journalist"],
    "Journalistin": ["Journalistin"],
    "Journalismus": ["Journalismus"],
    "Regime": ["Regime"],
    "Ingenieur": ["Ingenieur"],
    "Judo": ["Judo"],
    "Job": ["Job"],
    "Jeans": ["Jeans"],
    "Management": ["Management"],
}


def load_phonetic(conn: sqlite3.Connection) -> dict[tuple[str, int], str]:
    ph: dict[tuple[str, int], str] = {}
    for t in ("words", "verbs", "adjectives", "special_words"):
        for wid, p in conn.execute(
            f"SELECT id, phonetic FROM (SELECT id, phonetic FROM base.{t} UNION ALL SELECT id, phonetic FROM main.{t})"
        ):
            ph[(t, wid)] = p or ""
    return ph


def collect() -> list[dict]:
    base_db = ROOT / "app" / "src-tauri" / "resources" / "base.db"
    overlay_db = pathlib.Path(os.environ["APPDATA"]) / "com.yougerm.app" / "yougerm_overlay.db"
    conn = sqlite3.connect(overlay_db)
    conn.execute("ATTACH ? AS base", (str(base_db),))
    words = merged_words(conn)
    ph = load_phonetic(conn)
    conn.close()

    hi_per: set[str] = set()
    per_by_key: dict[str, float] = {}
    with IPA_REPORT.open(encoding="utf-8-sig", newline="") as f:
        for r in csv.DictReader(f):
            if float(r["per"]) >= 0.75:
                hi_per.add(r["key"])
                per_by_key[r["key"]] = float(r["per"])

    out: list[dict] = []
    for t, wid, word, _ in words:
        prefix = {"words": "noun", "verbs": "verb", "adjectives": "adjective", "special_words": "special"}[t]
        key = f"{prefix}_{wid}"
        ipa = ph.get((t, wid), "")
        is_zh = "ʒ" in ipa or "d͡ʒ" in ipa or "dʒ" in ipa
        if key not in hi_per and not is_zh:
            continue
        variants = [word] + [v for v in SPELL_VARIANTS.get(word, []) if v != word]
        out.append({
            "key": key,
            "word": word,
            "ipa": ipa,
            "base_per": per_by_key.get(key),
            "reason": ("high_per" if key in hi_per else "") + ("+zh" if is_zh else ""),
            "variants": variants,
        })
    return out


async def synth_one(sem: asyncio.Semaphore, item: dict, vi: int, text: str) -> None:
    target = CAND_DIR / f"{item['key']}__v{vi}.wav"
    if target.is_file() and target.stat().st_size > 1000:
        return
    mp3 = CAND_DIR / f"{item['key']}__v{vi}.mp3"
    async with sem:
        for attempt in range(3):
            try:
                comm = edge_tts.Communicate(text, voice=VOICE)
                await comm.save(str(mp3))
                subprocess.run(
                    [FFMPEG, "-y", "-loglevel", "error", "-i", str(mp3), "-ac", "1", "-ar", "16000", str(target)],
                    check=True,
                )
                mp3.unlink(missing_ok=True)
                return
            except Exception as exc:
                if attempt == 2:
                    print(f"FAIL {item['key']} v{vi} ({text}): {exc}", flush=True)
                    mp3.unlink(missing_ok=True)
                    return
                await asyncio.sleep(1.5 * (attempt + 1))


async def main() -> None:
    CAND_DIR.mkdir(parents=True, exist_ok=True)
    items = collect()
    print(f"candidates: {len(items)} words, {sum(len(i['variants']) for i in items)} variants", flush=True)
    sem = asyncio.Semaphore(CONCURRENCY)
    tasks = [
        synth_one(sem, item, vi, text)
        for item in items
        for vi, text in enumerate(item["variants"])
    ]
    await asyncio.gather(*tasks)
    META.write_text(json.dumps(items, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"wrote {META}", flush=True)


if __name__ == "__main__":
    asyncio.run(main())
