"""Score Edge TTS candidates against vocabulary IPA and install accepted overrides.

Run with D:/conda/envs/ai_apply/python.exe (torch + transformers).
Reads scripts/pronunciation_override_candidates.json and
outer_tools/_models/override_candidates/<key>__v<n>.wav.

Acceptance rule (fully automatic, no human listening):
  best_per <= 0.35  AND  best_per <= base_per - 0.10
  AND audio duration in [0.12, 6.0] s AND peak amplitude > 0.01

Accepted WAVs are installed as voice_data/voices/override/de/<key>.wav, which
voices.rs::find_word_override serves before the Supertonic @5 cache.
Outputs scripts/pronunciation_override_report.csv.
"""
from __future__ import annotations

import csv
import json
import os
import pathlib
import shutil
import sqlite3
import sys

import numpy as np
import torch
from transformers import (
    Wav2Vec2CTCTokenizer,
    Wav2Vec2FeatureExtractor,
    Wav2Vec2ForCTC,
    Wav2Vec2Processor,
)

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from audit_pronunciation import WAV_DIR, merged_words, wav_of  # noqa: E402
from audit_pronunciation_ipa import MODEL_DIR, per, phonemes, read16  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[1]
SCRIPTS = ROOT / "scripts"
CAND_DIR = ROOT / "outer_tools" / "_models" / "override_candidates"
META = SCRIPTS / "pronunciation_override_candidates.json"
REPORT = SCRIPTS / "pronunciation_override_report.csv"
OVERRIDE_DIR = ROOT / "voice_data" / "voices" / "override" / "de"
VOWELS = set("a e i o u y ɛ ɔ ɑ ø œ ɐ ə ɪ ʊ ʏ".split())


def first_missing(ref_p: list[str], hyp_p: list[str]) -> int:
    return int(bool(
        ref_p and ref_p[0] not in VOWELS and ref_p[0] not in hyp_p[:2]
    ))


def score(proc, model, path: pathlib.Path, ref_p: list[str]) -> tuple[float, int, float, float]:
    x = read16(path)
    dur = len(x) / 16000.0
    peak = float(np.max(np.abs(x))) if x.size else 0.0
    inp = proc([x], sampling_rate=16000, padding=True, return_tensors="pt")
    with torch.no_grad():
        ids = torch.argmax(model(**inp).logits, dim=-1)
    hyp_txt = proc.batch_decode(ids)[0]
    hyp_p = [p for p in phonemes(hyp_txt) if p != "|"]
    return round(per(ref_p, hyp_p), 3), first_missing(ref_p, hyp_p), round(dur, 3), round(peak, 3)


def main() -> None:
    torch.set_num_threads(16)
    fe = Wav2Vec2FeatureExtractor.from_pretrained(str(MODEL_DIR), local_files_only=True)
    tok = Wav2Vec2CTCTokenizer(
        str(MODEL_DIR / "vocab.json"), unk_token="<unk>", pad_token="<pad>", word_delimiter_token="|"
    )
    proc = Wav2Vec2Processor(feature_extractor=fe, tokenizer=tok)
    model = Wav2Vec2ForCTC.from_pretrained(str(MODEL_DIR), local_files_only=True).eval()

    base_db = ROOT / "app" / "src-tauri" / "resources" / "base.db"
    overlay_db = pathlib.Path(os.environ["APPDATA"]) / "com.yougerm.app" / "yougerm_overlay.db"
    conn = sqlite3.connect(overlay_db)
    conn.execute("ATTACH ? AS base", (str(base_db),))
    key_to_wav: dict[str, pathlib.Path] = {}
    for t, wid, word, _ in merged_words(conn):
        prefix = {"words": "noun", "verbs": "verb", "adjectives": "adjective", "special_words": "special"}[t]
        key_to_wav[f"{prefix}_{wid}"] = WAV_DIR / wav_of(t, wid, word)
    conn.close()

    items = json.loads(META.read_text(encoding="utf-8"))
    rows = []
    accepted = 0
    improved = 0
    for it in items:
        key = it["key"]
        ref_p = phonemes(it["ipa"])
        base_path = key_to_wav.get(key)
        base_per = it.get("base_per")
        base_first = ""
        if base_path and base_path.is_file():
            bp, bf, _, _ = score(proc, model, base_path, ref_p)
            if base_per is None:
                base_per = bp
            base_first = bf
        elif base_per is None:
            continue

        best = None
        for vi in range(len(it["variants"])):
            p = CAND_DIR / f"{key}__v{vi}.wav"
            if not p.is_file():
                continue
            cand = score(proc, model, p, ref_p)
            if best is None or cand[0] < best[1][0]:
                best = (vi, cand)
        if best is None:
            continue
        vi, (bper, bfirst, dur, peak) = best
        ok = (
            bper <= 0.35
            and bper <= base_per - 0.10
            and 0.12 <= dur <= 6.0
            and peak > 0.01
        )
        if ok:
            OVERRIDE_DIR.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(CAND_DIR / f"{key}__v{vi}.wav", OVERRIDE_DIR / f"{key}.wav")
            accepted += 1
        if bper < base_per - 0.10:
            improved += 1
        rows.append({
            "key": key,
            "word": it["word"],
            "ipa": it["ipa"],
            "reason": it["reason"],
            "base_per": base_per,
            "base_first_missing": base_first,
            "best_variant": it["variants"][vi],
            "override_per": bper,
            "override_first_missing": bfirst,
            "duration_s": dur,
            "peak": peak,
            "delta": round(bper - base_per, 3),
            "accepted": int(ok),
        })
        if (len(rows) % 20) == 0:
            print(f"  {len(rows)}/{len(items)} accepted={accepted}", flush=True)

    rows.sort(key=lambda r: (r["accepted"], -(r["base_per"] - r["override_per"])))
    with REPORT.open("w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
        w.writeheader()
        w.writerows(rows)
    print(f"done: {len(rows)} candidates, improved={improved}, accepted_overrides={accepted}", flush=True)


if __name__ == "__main__":
    main()
