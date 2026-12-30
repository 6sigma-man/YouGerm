"""Score second-pass IPA override candidates with 4+4 multiprocessing workers.

Triple gate (all must hold for installation):
  1. xlsr53 phoneme PER <= 0.35 AND <= base_per - 0.10
  2. 16 kHz mono 16-bit PCM WAV, 0.12-6.0 s, peak > 0.01
  3. dual ASR (Kroko DE + Whisper base de): not both CER > 0.25 vs word face

Every worker writes its own exclusive shard CSV with atomic .part + os.replace;
the main process merges shards and installs accepted WAVs (new keys only).
Run with D:/conda/envs/ai_apply/python.exe.
"""
from __future__ import annotations

import csv
import json
import os
import pathlib
import shutil
import sys
import time
import wave
from concurrent.futures import ProcessPoolExecutor

import numpy as np
import torch

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import audit_pronunciation_ipa as ipa_mod  # noqa: E402
import audit_pronunciation_asr as asr_mod  # noqa: E402
from audit_pronunciation_ipa import init_model, phonemes, per, read16  # noqa: E402
from audit_pronunciation_asr import init_worker, read_pcm16, decode_kroko, decode_whisper, cer  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[1]
SCRIPTS = ROOT / "scripts"
SHARD_DIR = SCRIPTS / "ipa_shards" / "full_fix"
META = SCRIPTS / "pronunciation_full_fix_candidates.json"
OUT = SCRIPTS / "pronunciation_full_fix_report.csv"
OVERRIDE_DIR = ROOT / "voice_data" / "voices" / "override" / "de"

WORKERS = 4
THREADS = 4
IPA_CHUNK = 24
FIELDS = [
    "key", "word", "ipa", "base_per", "best_per", "best_source",
    "kroko_cer", "whisper_cer", "duration_s", "peak", "accepted", "notes",
]
IPA_FIELDS = [
    "cand_id", "key", "word", "ipa", "base_per", "source", "wav",
    "candidate_per", "duration_s", "peak", "format_ok", "ipa_gate",
]
ASR_FIELDS = ["cand_id", "kroko_cer", "whisper_cer", "kroko_text", "whisper_text"]


def write_atomic(path: pathlib.Path, rows: list[dict], fields: list[str]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    part = path.with_suffix(path.suffix + ".part")
    with part.open("w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=fields)
        w.writeheader()
        w.writerows(rows)
    os.replace(part, path)


def read_shard(path: pathlib.Path) -> list[dict]:
    if not path.is_file():
        return []
    with path.open(encoding="utf-8-sig", newline="") as f:
        return list(csv.DictReader(f))


def wav_ms(path: pathlib.Path) -> float:
    try:
        with wave.open(str(path), "rb") as wf:
            return wf.getnframes() / wf.getframerate() * 1000.0 if wf.getframerate() else 0.0
    except (OSError, wave.Error):
        return 0.0


def fmt_ok(path: pathlib.Path) -> bool:
    try:
        with wave.open(str(path), "rb") as wf:
            return wf.getframerate() == 16000 and wf.getnchannels() == 1 and wf.getsampwidth() == 2
    except (OSError, wave.Error):
        return False


def ipa_worker(shard_idx: int, shard_path: pathlib.Path, batches: list[list[tuple]]) -> int:
    """One process: xlsr53 scoring on length-bucketed batches, exclusive shard output."""
    init_model(THREADS)
    done = {r["cand_id"] for r in read_shard(shard_path)}
    rows = read_shard(shard_path)
    pending = [[it for it in b if it[0] not in done] for b in batches]
    pending = [b for b in pending if b]
    proc = ipa_mod.PROC
    model = ipa_mod.MODEL
    for batch in pending:
        xs = [read16(it[6]) for it in batch]
        inp = proc(xs, sampling_rate=16000, padding=True, return_tensors="pt")
        with torch.inference_mode():
            ids = torch.argmax(model(**inp).logits, dim=-1)
        texts = proc.batch_decode(ids)
        new_rows = []
        for (cand_id, key, word, ipa, base_per, source, wav, ref_p), hyp_txt, x in zip(batch, texts, xs):
            hyp_p = [p for p in phonemes(hyp_txt) if p != "|"]
            cper = round(per(ref_p, hyp_p), 3)
            dur = round(len(x) / 16000.0, 3)
            peak = round(float(np.max(np.abs(x))), 3) if x.size else 0.0
            ok = fmt_ok(wav)
            r = {
                "cand_id": cand_id,
                "key": key,
                "word": word,
                "ipa": ipa,
                "base_per": base_per,
                "source": source,
                "wav": str(wav),
                "candidate_per": cper,
                "duration_s": dur,
                "peak": peak,
                "format_ok": int(ok),
                "ipa_gate": int(
                    ok
                    and 0.12 <= dur <= 6.0
                    and peak > 0.01
                    and cper <= 0.35
                    and cper <= float(base_per) - 0.10
                ),
            }
            new_rows.append(r)
            rows.append(r)
        write_atomic(shard_path, rows, IPA_FIELDS)
    print(f"  ipa shard {shard_idx}: {len(pending)} batches, {len(rows)} rows", flush=True)
    return len(rows)


def asr_worker(shard_idx: int, shard_path: pathlib.Path, batches: list[list[tuple]]) -> int:
    """One process: dual ASR verification on IPA-passing candidates only."""
    init_worker()
    done = {r["cand_id"] for r in read_shard(shard_path)}
    rows = read_shard(shard_path)
    pending = [[it for it in b if it[0] not in done] for b in batches]
    pending = [b for b in pending if b]
    for batch in pending:
        for cand_id, word, wav in batch:
            pcm = read_pcm16(wav)
            k_txt = decode_kroko(pcm)
            w_txt = decode_whisper(pcm)
            rows.append({
                "cand_id": cand_id,
                "kroko_cer": round(cer(word, k_txt), 3),
                "whisper_cer": round(cer(word, w_txt), 3),
                "kroko_text": k_txt.strip()[:80],
                "whisper_text": w_txt.strip()[:80],
            })
        write_atomic(shard_path, rows, ASR_FIELDS)
    print(f"  asr shard {shard_idx}: {len(pending)} items, {len(rows)} rows", flush=True)
    return len(rows)


def bucket_batches(jobs: list[tuple], key_idx: int, chunk: int, workers: int) -> list[list[list[tuple]]]:
    jobs = sorted(jobs, key=lambda it: (wav_ms(it[key_idx]), it[0]))
    chunks = [jobs[s:s + chunk] for s in range(0, len(jobs), chunk)]
    return [chunks[i::workers] for i in range(workers)]


def run_stage(fn, prefix: str, jobs: list[tuple], key_idx: int, chunk: int) -> list[dict]:
    for old in SHARD_DIR.glob(f"{prefix}_shard_*.csv"):
        old.unlink()
    batches = bucket_batches(jobs, key_idx, chunk, WORKERS)
    active = [(i, b) for i, b in enumerate(batches) if b]
    print(f"{prefix}: {len(jobs)} jobs, {sum(len(b) for b in batches)} batches, {len(active)} workers", flush=True)
    if active:
        with ProcessPoolExecutor(max_workers=len(active)) as ex:
            futs = [ex.submit(fn, i, SHARD_DIR / f"{prefix}_shard_{i}.csv", b) for i, b in active]
            for f in futs:
                f.result()
    out: list[dict] = []
    for p in sorted(SHARD_DIR.glob(f"{prefix}_shard_*.csv")):
        out.extend(read_shard(p))
    return out


def main() -> None:
    t0 = time.time()
    targets = json.loads(META.read_text(encoding="utf-8"))
    ref_p = {t["key"]: phonemes(t["ipa"]) for t in targets}
    cands = {
        f"{t['key']}__{c['id']}": (t, c)
        for t in targets
        for c in t["candidates"]
    }
    ipa_jobs = []
    for t in targets:
        for c in t["candidates"]:
            wav = SHARD_DIR / f"{t['key']}__{c['id']}.wav"
            if not wav.is_file():
                continue
            ipa_jobs.append((
                f"{t['key']}__{c['id']}", t["key"], t["word"], t["ipa"], t["base_per"],
                c["source"], wav, ref_p[t["key"]],
            ))
    print(f"loaded {len(targets)} words / {len(cands)} candidate definitions / {len(ipa_jobs)} WAVs", flush=True)

    ipa_rows = run_stage(ipa_worker, "ipa", ipa_jobs, 6, IPA_CHUNK)
    ipa_by_id = {r["cand_id"]: r for r in ipa_rows}
    ipa_pass = [r for r in ipa_rows if int(r["ipa_gate"]) == 1]
    asr_jobs = [
        (r["cand_id"], r["word"], pathlib.Path(r["wav"]))
        for r in ipa_pass
    ]
    asr_rows = run_stage(asr_worker, "asr", asr_jobs, 2, 16)
    asr_by_id = {r["cand_id"]: r for r in asr_rows}
    print(f"ipa_pass={len(ipa_pass)} / {len(ipa_rows)} ({time.time() - t0:.0f}s)", flush=True)

    rows: list[dict] = []
    installed = 0
    OVERRIDE_DIR.mkdir(parents=True, exist_ok=True)
    for t in targets:
        key = t["key"]
        scored = []
        for c in t["candidates"]:
            cid = f"{key}__{c['id']}"
            r = ipa_by_id.get(cid)
            if r is None:
                continue
            a = asr_by_id.get(cid)
            kc = float(a["kroko_cer"]) if a else ""
            wc = float(a["whisper_cer"]) if a else ""
            asr_ok = a is not None and not (float(a["kroko_cer"]) > 0.25 and float(a["whisper_cer"]) > 0.25)
            scored.append((r, a, kc, wc, asr_ok))
        eligible = [s for s in scored if int(s[0]["ipa_gate"]) == 1 and s[4]]
        if eligible:
            best = min(eligible, key=lambda s: (float(s[0]["candidate_per"]), max(float(s[2]), float(s[3]))))
            accepted = 1
            notes = "installed"
            dest = OVERRIDE_DIR / f"{key}.wav"
            if dest.exists():
                accepted = 0
                notes = "target_exists_not_overwritten"
            else:
                shutil.copyfile(best[0]["wav"], dest)
                installed += 1
        else:
            best = min(scored, key=lambda s: float(s[0]["candidate_per"])) if scored else None
            accepted = 0
            if not scored:
                notes = "no_wav"
            elif not any(int(s[0]["ipa_gate"]) == 1 for s in scored):
                notes = "ipa_gate_fail"
            elif not any(int(s[0]["ipa_gate"]) == 1 and s[4] for s in scored):
                notes = "asr_reject_both_cer_gt_0.25"
            else:
                notes = "unexpected"
        if best is None:
            rows.append({
                "key": key, "word": t["word"], "ipa": t["ipa"], "base_per": t["base_per"],
                "best_per": "", "best_source": "", "kroko_cer": "", "whisper_cer": "",
                "duration_s": "", "peak": "", "accepted": 0, "notes": notes,
            })
        else:
            r, a, kc, wc, _ = best
            rows.append({
                "key": key, "word": t["word"], "ipa": t["ipa"], "base_per": t["base_per"],
                "best_per": r["candidate_per"], "best_source": r["source"],
                "kroko_cer": kc, "whisper_cer": wc,
                "duration_s": r["duration_s"], "peak": r["peak"],
                "accepted": accepted, "notes": notes,
            })
    rows.sort(key=lambda r: (-float(r["base_per"]), -r["accepted"], float(r["best_per"]) if r["best_per"] != "" else 9.9))
    write_atomic(OUT, rows, FIELDS)
    print(
        f"done: {len(rows)} words, installed={installed}, "
        f"ipa_pass={len(ipa_pass)}, asr_checked={len(asr_rows)}, elapsed={time.time() - t0:.0f}s",
        flush=True,
    )


if __name__ == "__main__":
    main()
