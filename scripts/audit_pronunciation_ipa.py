"""Phoneme-level German pronunciation audit against the vocabulary's own IPA.

Uses `facebook/wav2vec2-xlsr-53-espeak-cv-ft` (offline CTC phoneme recognizer)
to transcribe each @5 WAV into espeak IPA phonemes, then compares with the
`phonetic` IPA column in base/overlay DB. Unlike word-level ASR, this catches
words that are read with English phonetics yet still transcribed as the correct
word (e.g. Ski [ʃiː] -> ski, Etage [eˈtaːʒə] -> eːtaːɡə), and dropped onsets.

Run with D:/conda/envs/ai_apply/python.exe (torch + transformers).
Outputs scripts/pronunciation_ipa_report.csv and scripts/pronunciation_ipa_summary.json.
"""
from __future__ import annotations

import csv
import json
import os
import pathlib
import re
import sys
import time
import unicodedata
import wave
from collections import Counter

import numpy as np
import torch
from scipy.signal import resample_poly
from transformers import (
    Wav2Vec2CTCTokenizer,
    Wav2Vec2FeatureExtractor,
    Wav2Vec2ForCTC,
    Wav2Vec2Processor,
)

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from audit_pronunciation import WAV_DIR, merged_words, sqlite3, wav_of  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[1]
MODEL_DIR = ROOT / "outer_tools" / "_models" / "phoneme_xlsr53"
BASE_DB = ROOT / "app" / "src-tauri" / "resources" / "base.db"
OVERLAY_DB = pathlib.Path(os.environ["APPDATA"]) / "com.yougerm.app" / "yougerm_overlay.db"
OUT_CSV = pathlib.Path(__file__).resolve().parent / "pronunciation_ipa_report.csv"
OUT_JSON = pathlib.Path(__file__).resolve().parent / "pronunciation_ipa_summary.json"

VOCAB = json.loads((MODEL_DIR / "vocab.json").read_text(encoding="utf-8"))
TOKENS = sorted((k for k in VOCAB if k not in ("<s>", "<pad>", "</s>", "<unk>", "|")), key=len, reverse=True)
UNIFORM = {
    "ʁ": "R", "ɾ": "R", "ʀ": "R", "ɹ": "R",
    "ɡ": "G", "g": "G",
    "ʏ": "y",
    "ɐ̯": "ɐ",
    "t͡ʃ": "tʃ", "d͡ʒ": "dʒ", "t͡s": "ts",
}
COMBINING = re.compile(r"[\u0300-\u036f]")
STRIP = re.compile(r"[\[\]ˈˌ.‿ʲʷ̯̩̥̪̃()\s]")


def phonemes(s: str) -> list[str]:
    """Tokenize an IPA-ish string into model-vocabulary phoneme units."""
    s = unicodedata.normalize("NFC", s).strip().strip("[]")
    for a, b in UNIFORM.items():
        s = s.replace(a, b)
    s = COMBINING.sub("", s)
    s = STRIP.sub("", s)
    out = []
    i = 0
    while i < len(s):
        for tok in TOKENS:
            if s.startswith(tok, i):
                out.append(UNIFORM.get(tok, tok))
                i += len(tok)
                break
        else:
            ch = UNIFORM.get(s[i], s[i])
            if ch in VOCAB or len(ch) == 1:
                out.append(ch)
            i += 1
    return out


def per(ref: list[str], hyp: list[str]) -> float:
    if not ref and not hyp:
        return 0.0
    if not ref or not hyp:
        return 1.0
    prev = list(range(len(hyp) + 1))
    for i, a in enumerate(ref, 1):
        cur = [i]
        for j, b in enumerate(hyp, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (a != b)))
        prev = cur
    return prev[-1] / len(ref)


def read16(path: pathlib.Path) -> np.ndarray:
    with wave.open(str(path), "rb") as wf:
        rate = wf.getframerate()
        x = np.frombuffer(wf.readframes(wf.getnframes()), dtype=np.int16).astype(np.float32) / 32768.0
    if rate != 16000:
        x = resample_poly(x, 160, rate // 100).astype(np.float32)
    return x


def main() -> None:
    t0 = time.time()
    torch.set_num_threads(16)
    fe = Wav2Vec2FeatureExtractor.from_pretrained(str(MODEL_DIR), local_files_only=True)
    tok = Wav2Vec2CTCTokenizer(
        str(MODEL_DIR / "vocab.json"), unk_token="<unk>", pad_token="<pad>", word_delimiter_token="|"
    )
    proc = Wav2Vec2Processor(feature_extractor=fe, tokenizer=tok)
    model = Wav2Vec2ForCTC.from_pretrained(str(MODEL_DIR), local_files_only=True).eval()

    conn = sqlite3.connect(OVERLAY_DB)
    conn.execute("ATTACH ? AS base", (str(BASE_DB),))
    words = merged_words(conn)
    ph: dict[tuple[str, int], str] = {}
    for t in ("words", "verbs", "adjectives", "special_words"):
        for wid, p in conn.execute(
            f"SELECT id, phonetic FROM (SELECT id, phonetic FROM base.{t} UNION ALL SELECT id, phonetic FROM main.{t})"
        ):
            ph[(t, wid)] = p or ""
    conn.close()

    items = []
    for t, wid, word, _ in words:
        ipa = ph.get((t, wid), "")
        wav = WAV_DIR / wav_of(t, wid, word)
        if not ipa or not wav.is_file():
            continue
        items.append((t, wid, word, ipa, wav))
    # 命令行可选：--limit N 限定数量；--only word1,word2 只查指定词；--priority 只查
    # 规则 P1/P2 或双 ASR 有疑点的词（快速复核模式）。
    args = set(sys.argv[1:])
    limit = 0
    for a in args:
        if a.startswith("--limit="):
            limit = int(a.split("=", 1)[1])
    if "--only" in args or any(a.startswith("--only=") for a in args):
        raw = next((a.split("=", 1)[1] for a in args if a.startswith("--only=")), "")
        wanted = set(raw.split(",")) if raw else set()
        items = [it for it in items if it[2] in wanted or it[2].lower() in wanted]
    elif "--priority" in args:
        rules: dict[str, tuple[str, str]] = {}
        with (OUT_CSV.parent / "pronunciation_high_risk.csv").open(encoding="utf-8-sig", newline="") as f:
            for r in csv.DictReader(f):
                rules[r["key"]] = (r["priority"], r["risk_tags"])
        asr: dict[str, str] = {}
        with (OUT_CSV.parent / "pronunciation_asr_report.csv").open(encoding="utf-8-sig", newline="") as f:
            for r in csv.DictReader(f):
                asr[r["key"]] = r["verdict"]
        items = [
            it for it in items
            if rules.get(it[4].name.split("@")[0], ("", ""))[0] in ("P1", "P2")
            or asr.get(it[4].name.split("@")[0]) in ("CONFIRMED_MISMATCH", "SUSPECT", "ASR_DISAGREE")
        ]
    if limit > 0:
        items = items[:limit]
    print(f"IPA-reference words to audit: {len(items)}", flush=True)

    rows = []
    batch = 32
    with torch.no_grad():
        for start in range(0, len(items), batch):
            chunk = items[start : start + batch]
            xs = [read16(it[4]) for it in chunk]
            inp = proc(xs, sampling_rate=16000, padding=True, return_tensors="pt")
            ids = torch.argmax(model(**inp).logits, dim=-1)
            texts = proc.batch_decode(ids)
            for (t, wid, word, ipa, wav), hyp_txt in zip(chunk, texts):
                ref_p = phonemes(ipa)
                hyp_p = [p for p in phonemes(hyp_txt) if p != "|"]
                score = per(ref_p, hyp_p)
                # 首音缺失检测：参考首辅音在识别结果前 2 个音素里完全消失
                first_missing = bool(
                    ref_p and ref_p[0] not in ("a", "e", "i", "o", "u", "y", "ɛ", "ɔ", "ɑ", "ø", "œ", "ɐ", "ə", "ɪ", "ʊ", "ʏ")
                    and ref_p[0] not in hyp_p[:2]
                )
                rows.append({
                    "key": wav.name.split("@")[0],
                    "table": t,
                    "id": wid,
                    "german_word": word,
                    "ipa_ref": ipa,
                    "ref_phonemes": " ".join(ref_p),
                    "hyp_phonemes": " ".join(hyp_p),
                    "per": round(score, 3),
                    "first_missing": int(first_missing),
                })
            done = start + len(chunk)
            if done % 1000 == 0:
                print(f"  {done}/{len(items)} ({time.time()-t0:.0f}s)", flush=True)

    rows.sort(key=lambda r: (-r["per"], -r["first_missing"]))
    with OUT_CSV.open("w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
        w.writeheader()
        w.writerows(rows)

    pers = np.array([r["per"] for r in rows])
    summary = {
        "total": len(rows),
        "elapsed_seconds": round(time.time() - t0, 1),
        "per_mean": round(float(pers.mean()), 3),
        "per_p50": round(float(np.percentile(pers, 50)), 3),
        "per_p90": round(float(np.percentile(pers, 90)), 3),
        "per_p99": round(float(np.percentile(pers, 99)), 3),
        "per_ge_050": int((pers >= 0.50).sum()),
        "per_ge_075": int((pers >= 0.75).sum()),
        "first_missing": int(sum(r["first_missing"] for r in rows)),
        "target_words": {r["german_word"]: r for r in rows if r["german_word"] in ("Sandwich", "Etage", "Ski", "Taxifahrer")},
    }
    OUT_JSON.write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(summary, ensure_ascii=False, indent=2), flush=True)


if __name__ == "__main__":
    main()
