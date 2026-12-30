"""Score multi-voice Edge candidates and install further IPA-verified overrides.

Run with D:/conda/envs/ai_apply/python.exe.
Reads scripts/pronunciation_voice_search.json and
outer_tools/_models/override_candidates/<key>__voice_<voice>.wav.
Outputs scripts/pronunciation_voice_search_report.csv; accepted clips replace
voice_data/voices/override/de/<key>.wav.
"""
from __future__ import annotations

import csv
import json
import pathlib
import shutil

import torch
from transformers import (
    Wav2Vec2CTCTokenizer,
    Wav2Vec2FeatureExtractor,
    Wav2Vec2ForCTC,
    Wav2Vec2Processor,
)

from select_pronunciation_overrides import OVERRIDE_DIR, ROOT, SCRIPTS, score as score_wav
from audit_pronunciation_ipa import MODEL_DIR, phonemes

REPORT = SCRIPTS / "pronunciation_override_report.csv"
TARGETS = SCRIPTS / "pronunciation_voice_search.json"
CAND_DIR = ROOT / "outer_tools" / "_models" / "override_candidates"
OUT = SCRIPTS / "pronunciation_voice_search_report.csv"


def main() -> None:
    torch.set_num_threads(16)
    fe = Wav2Vec2FeatureExtractor.from_pretrained(str(MODEL_DIR), local_files_only=True)
    tok = Wav2Vec2CTCTokenizer(
        str(MODEL_DIR / "vocab.json"), unk_token="<unk>", pad_token="<pad>", word_delimiter_token="|"
    )
    proc = Wav2Vec2Processor(feature_extractor=fe, tokenizer=tok)
    model = Wav2Vec2ForCTC.from_pretrained(str(MODEL_DIR), local_files_only=True).eval()

    base_per: dict[str, float] = {}
    with REPORT.open(encoding="utf-8-sig", newline="") as f:
        for r in csv.DictReader(f):
            base_per[r["key"]] = float(r["base_per"])

    targets = json.loads(TARGETS.read_text(encoding="utf-8"))
    rows = []
    accepted = 0
    for t in targets:
        key = t["key"]
        ref_p = phonemes(t["ipa"])
        bp = base_per.get(key, 1.0)
        best = None
        for voice in t["voices"]:
            p = CAND_DIR / f"{key}__voice_{voice}.wav"
            if not p.is_file():
                continue
            cand = score_wav(proc, model, p, ref_p)
            if best is None or cand[0] < best[1][0]:
                best = (voice, cand)
        if best is None:
            continue
        voice, (vper, vfirst, dur, peak) = best
        existing = OVERRIDE_DIR / f"{key}.wav"
        ok = vper <= 0.35 and vper <= bp - 0.10 and 0.12 <= dur <= 6.0 and peak > 0.01
        if ok:
            OVERRIDE_DIR.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(CAND_DIR / f"{key}__voice_{voice}.wav", existing)
            accepted += 1
        rows.append({
            "key": key,
            "word": t["word"],
            "ipa": t["ipa"],
            "base_per": bp,
            "best_voice": voice,
            "per": vper,
            "first_missing": vfirst,
            "duration_s": dur,
            "peak": peak,
            "accepted": int(ok),
        })
        if len(rows) % 10 == 0:
            print(f"  {len(rows)}/{len(targets)} accepted={accepted}", flush=True)

    rows.sort(key=lambda r: r["per"])
    with OUT.open("w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
        w.writeheader()
        w.writerows(rows)
    print(f"done: {len(rows)} words, accepted={accepted}", flush=True)


if __name__ == "__main__":
    main()
