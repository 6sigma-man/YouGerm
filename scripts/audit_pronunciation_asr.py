"""Full-vocabulary German pronunciation QA with two independent offline ASRs.

Primary:  Kroko DE streaming Zipformer (sherpa-onnx, 68 MB) — fast, full 11,671 words.
Verifier: Whisper base int8 with language="de" (sherpa-onnx, 154 MB) — cross-check on
          every word flagged by primary and on all rule-based P1/P2 candidates.

No human listening involved. Verdict is derived from agreement between two ASRs:
  PASS                both ASRs read the word face (CER <= 0.25)
  CONFIRMED_MISMATCH  both ASRs agree on a text that differs from the word face
  SUSPECT             primary ASR differs, verifier absent or inconclusive
  REVIEW              ASRs disagree with each other

Outputs: scripts/pronunciation_asr_report.csv + scripts/pronunciation_asr_summary.json
"""
from __future__ import annotations

import csv
import json
import os
import pathlib
import re
import sys
import time
import wave
from concurrent.futures import ProcessPoolExecutor

import numpy as np
import sherpa_onnx
from scipy.signal import resample_poly

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from audit_pronunciation import (  # noqa: E402
    KEY_PREFIX,
    WAV_DIR,
    merged_words,
    sqlite3,
    wav_of,
)

MODELS = pathlib.Path(__file__).resolve().parents[1] / "outer_tools" / "_models"
KROKO = MODELS / "asr_de_kroko"
WHISPER = MODELS / "asr_whisper_base"
RULE_CSV = pathlib.Path(__file__).resolve().parent / "pronunciation_high_risk.csv"
OUT_CSV = pathlib.Path(__file__).resolve().parent / "pronunciation_asr_report.csv"
OUT_JSON = pathlib.Path(__file__).resolve().parent / "pronunciation_asr_summary.json"

REC_KROKO = None
REC_WHISPER = None


def init_worker() -> None:
    global REC_KROKO, REC_WHISPER
    REC_KROKO = sherpa_onnx.OnlineRecognizer.from_transducer(
        encoder=str(KROKO / "encoder.onnx"),
        decoder=str(KROKO / "decoder.onnx"),
        joiner=str(KROKO / "joiner.onnx"),
        tokens=str(KROKO / "tokens.txt"),
        num_threads=1,
        sample_rate=16000,
        feature_dim=80,
    )
    REC_WHISPER = sherpa_onnx.OfflineRecognizer.from_whisper(
        encoder=str(WHISPER / "base-encoder.int8.onnx"),
        decoder=str(WHISPER / "base-decoder.int8.onnx"),
        tokens=str(WHISPER / "base-tokens.txt"),
        num_threads=1,
        language="de",
        task="transcribe",
    )


def read_pcm16(path: pathlib.Path) -> np.ndarray:
    with wave.open(str(path), "rb") as wf:
        rate = wf.getframerate()
        pcm = np.frombuffer(wf.readframes(wf.getnframes()), dtype=np.int16).astype(np.float32) / 32768.0
    if rate != 16000:
        pcm = resample_poly(pcm, 160, 441).astype(np.float32)
    return np.ascontiguousarray(pcm, dtype=np.float32)


def norm(s: str) -> str:
    s = s.lower().strip().replace("ß", "ss")
    s = re.sub(r"[\[\](){}.,!?;:\"'`/+\-–_…*]", " ", s)
    return re.sub(r"\s+", " ", s).strip()


def cer(a: str, b: str) -> float:
    a, b = norm(a), norm(b)
    if not a and not b:
        return 0.0
    if not a or not b:
        return 1.0
    prev = list(range(len(b) + 1))
    for i, ca in enumerate(a, 1):
        cur = [i]
        for j, cb in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (ca != cb)))
        prev = cur
    return prev[-1] / max(len(a), len(b))


def decode_kroko(pcm: np.ndarray) -> str:
    s = REC_KROKO.create_stream()
    for i in range(0, len(pcm), 1600):
        s.accept_waveform(16000, pcm[i : i + 1600])
    tail = np.zeros(int(0.5 * 16000), dtype=np.float32)
    s.accept_waveform(16000, tail)
    s.input_finished()
    while REC_KROKO.is_ready(s):
        REC_KROKO.decode_stream(s)
    return REC_KROKO.get_result(s)


def decode_whisper(pcm: np.ndarray) -> str:
    s = REC_WHISPER.create_stream()
    s.accept_waveform(16000, pcm)
    REC_WHISPER.decode_stream(s)
    return s.result.text.strip()


def run_one(item: tuple) -> dict[str, object]:
    key, table, wid, word, zh, priority, tags = item
    fname = wav_of(table, wid, word)
    p = WAV_DIR / fname
    if not p.is_file():
        return {"key": key, "german_word": word, "error": "missing_wav"}
    pcm = read_pcm16(p)
    k_txt = decode_kroko(pcm)
    k_cer = cer(word, k_txt)
    w_txt = ""
    w_cer = -1.0
    need_verify = priority in ("P1", "P2") or k_cer > 0.20
    if need_verify:
        w_txt = decode_whisper(pcm)
        w_cer = cer(word, w_txt)

    if need_verify and w_cer <= 0.25 and k_cer <= 0.25:
        verdict = "PASS"
    elif need_verify and k_cer > 0.25 and w_cer > 0.25 and norm(k_txt) == norm(w_txt):
        verdict = "CONFIRMED_MISMATCH"
    elif need_verify and k_cer > 0.25 and w_cer > 0.25:
        verdict = "SUSPECT"
    elif need_verify and ((k_cer > 0.25) != (w_cer > 0.25)):
        verdict = "ASR_DISAGREE"
    elif k_cer <= 0.25:
        verdict = "PASS"
    else:
        verdict = "SUSPECT"
    return {
        "key": key,
        "table": table,
        "id": wid,
        "german_word": word,
        "meaning_zh": zh.replace("\n", " ")[:80],
        "priority": priority,
        "risk_tags": tags,
        "kroko_de": k_txt.strip(),
        "kroko_cer": round(k_cer, 3),
        "whisper_de": w_txt.strip(),
        "whisper_cer": round(w_cer, 3) if w_cer >= 0 else "",
        "verdict": verdict,
        "wav": fname,
    }


def main() -> None:
    t0 = time.time()
    conn = sqlite3.connect(
        os.path.join(os.environ["APPDATA"], "com.yougerm.app", "yougerm_overlay.db")
    )
    conn.execute("ATTACH ? AS base", (str(pathlib.Path(__file__).resolve().parents[1] / "app" / "src-tauri" / "resources" / "base.db"),))
    words = merged_words(conn)
    conn.close()

    rules: dict[str, tuple[str, str]] = {}
    with RULE_CSV.open(encoding="utf-8-sig", newline="") as f:
        for r in csv.DictReader(f):
            rules[r["key"]] = (r["priority"], r["risk_tags"])

    items = []
    for table, wid, word, zh in words:
        key = f"{KEY_PREFIX[table]}_{wid}"
        pr, tags = rules.get(key, ("", ""))
        items.append((key, table, wid, word, zh, pr, tags))
    limit = int(sys.argv[1]) if len(sys.argv) > 1 else 0
    if limit > 0:
        items = items[:limit]
    print(f"loaded {len(items)} words, starting dual-ASR audit", flush=True)

    workers = min(8, os.cpu_count() or 2)
    results: list[dict[str, object]] = []
    with ProcessPoolExecutor(max_workers=workers, initializer=init_worker) as ex:
        for i, res in enumerate(ex.map(run_one, items, chunksize=8), 1):
            results.append(res)
            if i % 1000 == 0:
                print(f"  {i}/{len(items)} ({time.time()-t0:.0f}s)", flush=True)

    results.sort(key=lambda r: (r.get("verdict") != "CONFIRMED_MISMATCH", r.get("verdict") != "SUSPECT", float(r.get("kroko_cer") or 0)), reverse=False)
    # confirmed/suspect first, then by CER descending
    order = {"CONFIRMED_MISMATCH": 0, "SUSPECT": 1, "ASR_DISAGREE": 2, "PASS": 3}
    results.sort(key=lambda r: (order.get(str(r.get("verdict")), 9), -float(r.get("kroko_cer") or 0)))

    fields = ["key", "table", "id", "german_word", "meaning_zh", "priority", "risk_tags",
              "kroko_de", "kroko_cer", "whisper_de", "whisper_cer", "verdict", "wav"]
    with OUT_CSV.open("w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=fields, extrasaction="ignore")
        w.writeheader()
        w.writerows(results)

    from collections import Counter
    summary = {
        "total": len(results),
        "verdicts": dict(Counter(str(r.get("verdict")) for r in results)),
        "elapsed_seconds": round(time.time() - t0, 1),
        "workers": workers,
        "models": {"primary": "Kroko DE zipformer", "verifier": "Whisper base int8 (de)"},
    }
    OUT_JSON.write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(summary, ensure_ascii=False, indent=2), flush=True)


if __name__ == "__main__":
    main()
