"""Phoneme-level German pronunciation audit against the vocabulary's own IPA.

Uses `facebook/wav2vec2-xlsr-53-espeak-cv-ft` (offline CTC phoneme recognizer)
to transcribe each @5 WAV into espeak IPA phonemes, then compares with the
`phonetic` IPA column in base/overlay DB. Unlike word-level ASR, this catches
words that are read with English phonetics yet still transcribed as the correct
word (e.g. Ski [ʃiː] -> ski, Etage [eˈtaːʒə] -> eːtaːɡə), and dropped onsets.

Parallel design: WAV-header duration bucketing -> interleaved shard assignment
-> one exclusive shard CSV per worker with atomic checkpoints -> lock-free
resume from shard key sets -> final dedup merge into out_csv + summary json.

Run with D:/conda/envs/ai_apply/python.exe (torch + transformers).
Default outputs scripts/pronunciation_ipa_report.csv and
scripts/pronunciation_ipa_summary.json; --out=PATH derives both the output
summary and an isolated shard directory under scripts/ipa_shards/.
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
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from concurrent.futures.process import BrokenProcessPool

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
SCRIPTS_DIR = pathlib.Path(__file__).resolve().parent
SHARDS_ROOT = SCRIPTS_DIR / "ipa_shards"
OUT_CSV = SCRIPTS_DIR / "pronunciation_ipa_report.csv"
FIELDS = [
    "key", "table", "id", "german_word", "ipa_ref",
    "ref_phonemes", "hyp_phonemes", "per", "first_missing",
]
TARGET_WORDS = ("Ski", "Sandwich", "Etage", "Taxifahrer", "Show", "Regie", "Garage")

VOCAB = json.loads((MODEL_DIR / "vocab.json").read_text(encoding="utf-8"))
TOKENS = sorted((k for k in VOCAB if k not in ("<s>", "<pad>", "</s>", "<unk>", "|")), key=len, reverse=True)
UNIFORM = {
    "ʁ": "R", "ɾ": "R", "ʀ": "R", "ɹ": "R",
    "ɡ": "G", "g": "G",
    "ʏ": "y",
    # 非成音节 r 音色：xlsr53/espeak CTC 在词尾 -er/-or/-ur 等处输出 R/r，而非独立 ɐ。
    # 用 1,362 个双 ASR PASS 且含 ɐ̯ 的词标定：ɐ̯→R 使平均 PER 0.299→0.212、PER≤0.25 642→927。
    "ɐ̯": "R",
    "t͡ʃ": "tʃ", "d͡ʒ": "dʒ", "t͡s": "ts",
}
COMBINING = re.compile(r"[\u0300-\u036f]")
STRIP = re.compile(r"[\[\]ˈˌ.‿ʲʷ̯̩̥̪̃()\s]")
VOWELS = frozenset("aeiouyɛɔɑøœɐəɪʊʏ")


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


def wav_ms(path: pathlib.Path) -> float:
    """Estimate audio duration in ms from the WAV header only."""
    try:
        with wave.open(str(path), "rb") as wf:
            rate = wf.getframerate()
            return wf.getnframes() / rate * 1000.0 if rate else 0.0
    except (OSError, wave.Error):
        return 0.0


def read16(path: pathlib.Path) -> np.ndarray:
    with wave.open(str(path), "rb") as wf:
        rate = wf.getframerate()
        x = np.frombuffer(wf.readframes(wf.getnframes()), dtype=np.int16).astype(np.float32) / 32768.0
    if rate != 16000:
        x = resample_poly(x, 160, rate // 100).astype(np.float32)
    return x


def key_of(item: tuple) -> str:
    return item[4].name.split("@")[0]


PROC = None
MODEL = None


def init_model(threads: int) -> None:
    global PROC, MODEL
    torch.set_num_threads(max(1, threads))
    fe = Wav2Vec2FeatureExtractor.from_pretrained(str(MODEL_DIR), local_files_only=True)
    tok = Wav2Vec2CTCTokenizer(
        str(MODEL_DIR / "vocab.json"), unk_token="<unk>", pad_token="<pad>", word_delimiter_token="|"
    )
    PROC = Wav2Vec2Processor(feature_extractor=fe, tokenizer=tok)
    MODEL = Wav2Vec2ForCTC.from_pretrained(str(MODEL_DIR), local_files_only=True).eval()


def read_batch(chunk: list[tuple]) -> list[np.ndarray]:
    return [read16(it[4]) for it in chunk]


def score_chunk(chunk: list[tuple], xs: list[np.ndarray] | None = None) -> list[dict]:
    if xs is None:
        xs = read_batch(chunk)
    inp = PROC(xs, sampling_rate=16000, padding=True, return_tensors="pt")
    with torch.inference_mode():
        ids = torch.argmax(MODEL(**inp).logits, dim=-1)
    texts = PROC.batch_decode(ids)
    rows = []
    for (t, wid, word, ipa, wav, _ms), hyp_txt in zip(chunk, texts):
        ref_p = phonemes(ipa)
        hyp_p = [p for p in phonemes(hyp_txt) if p != "|"]
        score = per(ref_p, hyp_p)
        # 首音缺失检测：参考首辅音在识别结果前 2 个音素里完全消失
        first_missing = bool(
            ref_p and ref_p[0] not in VOWELS and ref_p[0] not in hyp_p[:2]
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
    return rows


def shard_dir_for(out_csv: pathlib.Path) -> pathlib.Path:
    """Isolate shards per output file stem so different --out runs never mix."""
    return SHARDS_ROOT / out_csv.stem


def write_rows_atomic(path: pathlib.Path, rows_by_key: dict[str, dict]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    part = path.with_suffix(path.suffix + ".part")
    ordered = sorted(rows_by_key.values(), key=lambda r: (-float(r["per"]), -int(r["first_missing"])))
    with part.open("w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=FIELDS)
        w.writeheader()
        w.writerows(ordered)
    os.replace(part, path)


def load_shard_rows(sd: pathlib.Path) -> dict[str, dict]:
    out: dict[str, dict] = {}
    if sd.is_dir():
        for p in sorted(sd.glob("shard_*.csv")):
            with p.open(encoding="utf-8-sig", newline="") as f:
                for r in csv.DictReader(f):
                    out[r["key"]] = r
    return out


def run_shard(
    shard_idx: int,
    shard_path: pathlib.Path,
    batches: list[list[tuple]],
    threads: int,
    checkpoint_every: int,
    started: float,
) -> int:
    """One worker process: exclusive shard CSV, 2-thread WAV prefetch, periodic atomic checkpoints."""
    init_model(threads)
    rows_by_key: dict[str, dict] = {}
    if shard_path.is_file():
        with shard_path.open(encoding="utf-8-sig", newline="") as f:
            for r in csv.DictReader(f):
                rows_by_key[r["key"]] = r
    pending = [b for b in batches if any(key_of(it) not in rows_by_key for it in b)]
    pending = [[it for it in b if key_of(it) not in rows_by_key] for b in pending]
    print(f"  shard {shard_idx}: {len(pending)} batches / {sum(len(b) for b in pending)} words, threads={threads}", flush=True)
    done = 0
    with ThreadPoolExecutor(max_workers=2) as pool:
        inflight = {}
        nxt = 0
        while nxt < len(pending) and len(inflight) < 2:
            inflight[nxt] = pool.submit(read_batch, pending[nxt])
            nxt += 1
        for i, batch in enumerate(pending):
            fut = inflight.pop(i)
            while nxt < len(pending) and len(inflight) < 2:
                inflight[nxt] = pool.submit(read_batch, pending[nxt])
                nxt += 1
            xs = fut.result()
            for r in score_chunk(batch, xs):
                rows_by_key[r["key"]] = r
            done += 1
            if done % checkpoint_every == 0 or done == len(pending):
                write_rows_atomic(shard_path, rows_by_key)
                print(
                    f"  shard {shard_idx}: {done}/{len(pending)} batches, "
                    f"{len(rows_by_key)} rows ({time.time() - started:.0f}s)",
                    flush=True,
                )
    return len(rows_by_key)


def main() -> None:
    t0 = time.time()
    argv = sys.argv[1:]
    args = set(argv)
    workers = 1
    batch = 32
    resume = "--resume" in args
    out_csv = OUT_CSV
    limit = 0
    for a in args:
        if a.startswith("--workers="):
            workers = int(a.split("=", 1)[1])
        elif a.startswith("--chunk="):
            batch = int(a.split("=", 1)[1])
        elif a.startswith("--out="):
            out_csv = pathlib.Path(a.split("=", 1)[1])
        elif a.startswith("--limit="):
            limit = int(a.split("=", 1)[1])
    workers = max(1, workers)
    batch = max(1, batch)
    threads = max(1, 16 // workers)
    checkpoint_every = 6
    out_csv.parent.mkdir(parents=True, exist_ok=True)
    sd = shard_dir_for(out_csv)

    done_keys: set[str] = set()
    if resume:
        if out_csv.is_file() and not any(sd.glob("shard_*.csv")):
            # 兼容旧版全局检查点：把已有 out_csv 结果分摊进各分片，避免重复推理
            with out_csv.open(encoding="utf-8-sig", newline="") as f:
                prev = list(csv.DictReader(f))
            for i in range(workers):
                part = {r["key"]: r for r in prev[i::workers]}
                if part:
                    write_rows_atomic(sd / f"shard_{i}.csv", part)
            print(f"resume: seeded {len(prev)} rows from {out_csv} into {workers} shards", flush=True)
        done_keys = set(load_shard_rows(sd))
        if out_csv.is_file():
            with out_csv.open(encoding="utf-8-sig", newline="") as f:
                done_keys |= {r["key"] for r in csv.DictReader(f)}
        print(f"resume: {len(done_keys)} rows already done for {out_csv.name}", flush=True)
    else:
        if sd.is_dir():
            for p in sd.glob("shard_*.csv"):
                p.unlink()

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
        items.append((t, wid, word, ipa, wav, wav_ms(wav)))
    # 命令行可选：--limit N 限定数量；--only word1,word2 只查指定词；--priority 只查
    # 规则 P1/P2 或双 ASR 有疑点的词（快速复核模式）；--workers=N 并行进程数。
    only_raw = None
    if "--only=" in args:
        only_raw = next(a.split("=", 1)[1] for a in argv if a.startswith("--only="))
    elif "--only" in args:
        idx = argv.index("--only")
        if idx + 1 < len(argv) and not argv[idx + 1].startswith("--"):
            only_raw = argv[idx + 1]
    if only_raw is not None:
        wanted = set(only_raw.split(",")) if only_raw else set()
        items = [it for it in items if it[2] in wanted or it[2].lower() in wanted]
    elif "--priority" in args:
        rules: dict[str, tuple[str, str]] = {}
        with (SCRIPTS_DIR / "pronunciation_high_risk.csv").open(encoding="utf-8-sig", newline="") as f:
            for r in csv.DictReader(f):
                rules[r["key"]] = (r["priority"], r["risk_tags"])
        asr: dict[str, str] = {}
        with (SCRIPTS_DIR / "pronunciation_asr_report.csv").open(encoding="utf-8-sig", newline="") as f:
            for r in csv.DictReader(f):
                asr[r["key"]] = r["verdict"]
        items = [
            it for it in items
            if rules.get(key_of(it), ("", ""))[0] in ("P1", "P2")
            or asr.get(key_of(it)) in ("CONFIRMED_MISMATCH", "SUSPECT", "ASR_DISAGREE")
        ]
    if done_keys:
        items = [it for it in items if key_of(it) not in done_keys]
    if limit > 0:
        items = items[:limit]
    print(f"IPA-reference words to audit: {len(items)} ({time.time() - t0:.0f}s load)", flush=True)

    # 长度分桶：按 WAV 头估算毫秒数升序排列，切批后交错分配各 worker，
    # 既减少单批 padding，又让各分片获得均衡的长度分布与批次数。
    items.sort(key=lambda it: (it[5], it[4].name))
    chunks = [items[start : start + batch] for start in range(0, len(items), batch)]
    shard_batches = [chunks[i::workers] for i in range(workers)]
    effective_workers = min(workers, max(1, sum(1 for b in shard_batches if b)))
    print(
        f"length-bucketed batches: {len(chunks)} (chunk={batch}), "
        f"workers={workers}, prefix={sd}",
        flush=True,
    )

    # 分批执行；若个别 worker 进程被外部终止导致 BrokenProcessPool，
    # 自动从各分片已有检查点续跑并降并发重试，已完成的词不会重复推理。
    cur_workers = effective_workers
    attempt = 0
    while True:
        done_now = set(load_shard_rows(sd))
        remaining = [it for it in items if key_of(it) not in done_now]
        if not remaining:
            break
        ch = [remaining[start : start + batch] for start in range(0, len(remaining), batch)]
        cur_batches = [ch[i::cur_workers] for i in range(cur_workers)]
        cur_threads = max(1, 16 // cur_workers)
        active = [(i, b) for i, b in enumerate(cur_batches) if b]
        try:
            if len(active) <= 1:
                i, b = active[0]
                run_shard(i, sd / f"shard_{i}.csv", b, cur_threads, checkpoint_every, t0)
            else:
                with ProcessPoolExecutor(max_workers=len(active), initializer=init_model, initargs=(cur_threads,)) as ex:
                    futs = [
                        ex.submit(run_shard, i, sd / f"shard_{i}.csv", b, cur_threads, checkpoint_every, t0)
                        for i, b in active
                    ]
                    for f in futs:
                        f.result()
            break
        except BrokenProcessPool:
            attempt += 1
            if cur_workers <= 1 or attempt >= 4:
                raise
            cur_workers = max(1, cur_workers // 2)
            print(
                f"BrokenProcessPool: retrying from shard checkpoints with {cur_workers} workers "
                f"(threads={max(1, 16 // cur_workers)})",
                flush=True,
            )

    merged = load_shard_rows(sd)
    if resume and out_csv.is_file():
        # 兜底：旧全局检查点中未被分片覆盖的行也并入最终结果
        with out_csv.open(encoding="utf-8-sig", newline="") as f:
            for r in csv.DictReader(f):
                merged.setdefault(r["key"], r)
    rows = list(merged.values())
    rows.sort(key=lambda r: (-float(r["per"]), -int(r["first_missing"])))
    with out_csv.open("w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=FIELDS)
        w.writeheader()
        w.writerows(rows)

    pers = np.array([float(r["per"]) for r in rows])
    by_word: dict[str, dict] = {}
    for r in rows:
        by_word.setdefault(r["german_word"], r)
    summary = {
        "total": len(rows),
        "elapsed_seconds": round(time.time() - t0, 1),
        "per_mean": round(float(pers.mean()), 3) if len(pers) else 0.0,
        "per_p50": round(float(np.percentile(pers, 50)), 3) if len(pers) else 0.0,
        "per_p90": round(float(np.percentile(pers, 90)), 3) if len(pers) else 0.0,
        "per_p99": round(float(np.percentile(pers, 99)), 3) if len(pers) else 0.0,
        "per_ge_050": int((pers >= 0.50).sum()),
        "per_ge_075": int((pers >= 0.75).sum()),
        "first_missing": int(sum(int(r["first_missing"]) for r in rows)),
        "target_words": {w: by_word[w] for w in TARGET_WORDS if w in by_word},
    }
    out_json = out_csv.with_name(out_csv.stem + "_summary.json")
    out_json.write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(summary, ensure_ascii=False, indent=2), flush=True)


if __name__ == "__main__":
    main()
