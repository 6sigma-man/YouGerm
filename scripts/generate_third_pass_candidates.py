"""Third-pass IPA override candidate generation for 96 triaged pronunciation deviations.

Reads (read-only):
  scripts/third_pass_targets.txt
  scripts/pronunciation_ipa_full_v1.csv         (frozen baseline: per + ipa_ref)
  scripts/pronunciation_overrides_all.csv       (68 already installed keys)
  scripts/pronunciation_mapping_final.json
  scripts/pronunciation_full_fix_report.csv     (known spelling substitutes)
  scripts/generate_full_fix_candidates.py       (SPELL_VARIANTS / VOICES)

Generates independent 16 kHz mono 16-bit PCM WAVs under
  scripts/ipa_shards/third_pass/<key>__v<n>.wav
and writes scripts/pronunciation_third_pass_candidates.json.

Uses asyncio + Semaphore(6) with per-candidate temp files and exponential retry
backoff so no two coroutines ever write the same path.
Run with system Python (edge_tts + imageio_ffmpeg).
"""
from __future__ import annotations

import asyncio
import csv
import importlib.util
import json
import pathlib
import subprocess

import edge_tts
import imageio_ffmpeg

ROOT = pathlib.Path(__file__).resolve().parents[1]
SCRIPTS = ROOT / "scripts"
SHARD_DIR = SCRIPTS / "ipa_shards" / "third_pass"
TARGETS_TXT = SCRIPTS / "third_pass_targets.txt"
IPA_FULL = SCRIPTS / "pronunciation_ipa_full_v1.csv"
OVERRIDES = SCRIPTS / "pronunciation_overrides_all.csv"
MAPPING = SCRIPTS / "pronunciation_mapping_final.json"
PREV_REPORT = SCRIPTS / "pronunciation_full_fix_report.csv"
META = SCRIPTS / "pronunciation_third_pass_candidates.json"

_spec = importlib.util.spec_from_file_location(
    "generate_full_fix_candidates", SCRIPTS / "generate_full_fix_candidates.py"
)
_prev = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_prev)
VOICES = list(_prev.VOICES)
VARIANT_VOICES = list(_prev.VARIANT_VOICES)
SPELL_VARIANTS: dict[str, list[str]] = dict(_prev.SPELL_VARIANTS)

# Additional targeted spellings for v1 phoneme reference / stubborn loanwords.
EXTRA_VARIANTS: dict[str, list[str]] = {
    "Gruezi": ["Grüezi", "Grüe-zi"],
    "Grüezi": ["Gruezi", "Grüe-zi"],
    "eher": ["Ee-er", "E-er"],
    "er": ["E-er", "Ehr"],
    "ihr": ["Ih-er", "I-ehr"],
    "um": ["Umm"],
    "Um": ["Umm"],
    "Bus": ["Buss"],
    "Call": ["Kall"],
    "Zoo": ["Tsoo"],
    "Hai": ["Ha-i"],
    "Tee": ["Te-e"],
    "Mathe": ["Ma-the", "Maate"],
    "Oper": ["O-per", "O-pa"],
    "Goethe": ["Gö-the"],
    "igitt": ["I-gitt"],
    "checken": ["Tsche-ken"],
    "Bub": ["Buhp"],
    "Couvert": ["Ku-vähr"],
    "Fauteuil": ["Fo-töj"],
    "Paella": ["Pa-el-ja"],
    "Jazz": ["Dschas"],
    "Saison": ["Seh-zon"],
    "Frites": ["Freet"],
    "Hommage": ["O-mahsch"],
    "Dossier": ["Dossieh"],
    "Regie": ["Reschie"],
    "Bachelorabschluss": ["Bätschelor-abschluss"],
    "Restaurantfachfrau": ["Restaurang-fachfrau"],
    "Karriereweg": ["Karriere-weg"],
    "Souveränitätsrecht": ["Souveränitäts-recht"],
    "Vakuum": ["Va-ku-um"],
    "Kabel": ["Ka-bel"],
    "Diglossie": ["Diglos-sie"],
    "Tongji": ["Tong-dschi"],
    "Stewardess": ["Stew-ardess"],
    "Aerobic": ["Äro-bik"],
    "Buckinghamshire": ["Bucking-ham-shire"],
    "Radrennen": ["Rad-ren-nen"],
    "Rahmsauce": ["Rahm-sauce"],
    "Alleinernährer": ["Allein-ernährer"],
}

FFMPEG = imageio_ffmpeg.get_ffmpeg_exe()
CONCURRENCY = 6
MAX_REQUESTS = 1100
MAX_VARIANTS = 3


def collect_targets() -> list[dict]:
    keys = [ln.strip() for ln in TARGETS_TXT.read_text(encoding="utf-8").splitlines() if ln.strip()]
    with OVERRIDES.open(encoding="utf-8-sig", newline="") as f:
        existing = {r["key"] for r in csv.DictReader(f)}
    overlap = set(keys) & existing
    if overlap:
        raise RuntimeError(f"targets overlap installed overrides: {sorted(overlap)}")
    mapping = json.loads(MAPPING.read_text(encoding="utf-8"))
    v1 = {}
    with IPA_FULL.open(encoding="utf-8-sig", newline="") as f:
        for r in csv.DictReader(f):
            if r["key"] in keys:
                v1[r["key"]] = r
    missing = set(keys) - set(v1)
    if missing:
        raise RuntimeError(f"targets missing from v1: {sorted(missing)}")

    # Known spelling substitutes from the previous full-fix report (word -> spellings).
    prev_spellings: dict[str, list[str]] = {}
    with PREV_REPORT.open(encoding="utf-8-sig", newline="") as f:
        for r in csv.DictReader(f):
            src = r.get("best_source", "")
            if src.startswith("spelling:"):
                text = src.split(":", 2)[1]
                if text and text != r["word"]:
                    lst = prev_spellings.setdefault(r["word"], [])
                    if text not in lst:
                        lst.append(text)

    targets: list[dict] = []
    for key in keys:
        r = v1[key]
        word = r["german_word"]
        ipa = r["ipa_ref"]
        variants: list[str] = []

        def add_variants(texts: list[str]) -> None:
            for v in texts:
                if v and v != word and v not in variants:
                    variants.append(v)

        add_variants(SPELL_VARIANTS.get(word, []))
        add_variants(EXTRA_VARIANTS.get(word, []))
        add_variants(prev_spellings.get(word, []))
        mapped = mapping.get(word)
        if mapped:
            add_variants([mapped])
        variants = variants[:MAX_VARIANTS]

        cands: list[dict] = []
        for voice in VOICES:
            cands.append({
                "id": f"v{len(cands):02d}",
                "text": word,
                "voice": voice,
                "source": f"voice:{voice}",
                "kind": "base_voice",
            })
        for vi, text in enumerate(variants):
            voice = VARIANT_VOICES[vi % len(VARIANT_VOICES)]
            cands.append({
                "id": f"v{len(cands):02d}",
                "text": text,
                "voice": voice,
                "source": f"spelling:{text}:{voice}",
                "kind": "spelling",
            })
        targets.append({
            "key": key,
            "word": word,
            "ipa": ipa,
            "ref_phonemes": r["ref_phonemes"],
            "base_per": float(r["per"]),
            "candidates": cands,
        })
    return targets


async def synth_one(sem: asyncio.Semaphore, key: str, cand: dict) -> bool:
    target = SHARD_DIR / f"{key}__{cand['id']}.wav"
    mp3 = SHARD_DIR / f"{key}__{cand['id']}.mp3"
    if target.is_file() and target.stat().st_size > 1000:
        return True
    async with sem:
        for attempt in range(3):
            try:
                await edge_tts.Communicate(cand["text"], voice=cand["voice"]).save(str(mp3))
                subprocess.run(
                    [
                        FFMPEG, "-y", "-loglevel", "error", "-i", str(mp3),
                        "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le", str(target),
                    ],
                    check=True,
                )
                mp3.unlink(missing_ok=True)
                return True
            except Exception as exc:
                mp3.unlink(missing_ok=True)
                if attempt == 2:
                    print(f"FAIL {key} {cand['id']} ({cand['text']}): {exc}", flush=True)
                    return False
                await asyncio.sleep(1.0 * (attempt + 1))
    return False


async def main() -> None:
    SHARD_DIR.mkdir(parents=True, exist_ok=True)
    targets = collect_targets()
    jobs = [(t["key"], c) for t in targets for c in t["candidates"]]
    if len(jobs) > MAX_REQUESTS:
        raise RuntimeError(f"too many requests: {len(jobs)} > {MAX_REQUESTS}")
    print(
        f"targets={len(targets)} words, candidates={len(jobs)} "
        f"(base={len(targets) * len(VOICES)}, spelling={len(jobs) - len(targets) * len(VOICES)}), "
        f"concurrency={CONCURRENCY}",
        flush=True,
    )
    sem = asyncio.Semaphore(CONCURRENCY)
    done = 0
    ok = 0
    tasks = [asyncio.create_task(synth_one(sem, key, cand)) for key, cand in jobs]
    for coro in asyncio.as_completed(tasks):
        res = await coro
        done += 1
        ok += int(res)
        if done % 150 == 0 or done == len(tasks):
            print(f"  synth {done}/{len(tasks)} ok={ok}", flush=True)
    META.write_text(json.dumps(targets, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"wrote {META} ({ok}/{len(jobs)} WAVs ready)", flush=True)


if __name__ == "__main__":
    asyncio.run(main())
