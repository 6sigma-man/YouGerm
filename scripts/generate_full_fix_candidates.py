"""Second-pass IPA override candidate generation for newly exposed high-PER words.

Reads (read-only):
  scripts/pronunciation_ipa_full.csv
  scripts/pronunciation_overrides_final.csv
  scripts/pronunciation_mapping_final.json

Generates independent 16 kHz mono 16-bit PCM WAVs under
  scripts/ipa_shards/full_fix/<key>__v<n>.wav
and writes scripts/pronunciation_full_fix_candidates.json.

Uses asyncio + Semaphore(6) with per-candidate temp files and exponential retry
backoff so no two coroutines ever write the same path.
Run with system Python (edge_tts + imageio_ffmpeg).
"""
from __future__ import annotations

import asyncio
import csv
import json
import pathlib
import subprocess

import edge_tts
import imageio_ffmpeg

ROOT = pathlib.Path(__file__).resolve().parents[1]
SCRIPTS = ROOT / "scripts"
SHARD_DIR = SCRIPTS / "ipa_shards" / "full_fix"
IPA_FULL = SCRIPTS / "pronunciation_ipa_full.csv"
OVERRIDES = SCRIPTS / "pronunciation_overrides_final.csv"
MAPPING = SCRIPTS / "pronunciation_mapping_final.json"
META = SCRIPTS / "pronunciation_full_fix_candidates.json"

FFMPEG = imageio_ffmpeg.get_ffmpeg_exe()
CONCURRENCY = 6
MAX_REQUESTS = 1500
MAX_VARIANTS = 3

VOICES = [
    "de-DE-KatjaNeural",
    "de-DE-ConradNeural",
    "de-DE-TanjaNeural",
    "de-DE-ChristophNeural",
    "de-AT-IngridNeural",
    "de-AT-JonasNeural",
    "de-CH-LeniNeural",
    "de-CH-JanNeural",
]
VARIANT_VOICES = ["de-DE-KatjaNeural", "de-AT-JonasNeural", "de-CH-JanNeural"]

# Only synthesis text; the word face in the DB is never changed.
SPELL_VARIANTS: dict[str, list[str]] = {
    "Fond": ["Fong", "Fohn"],
    "Ensemble": ["An-sambl", "Ahnsambel"],
    "Grand Prix": ["Grang Pree", "Grand Pree"],
    "Prix": ["Pree", "Pri"],
    "Bonbon": ["Bongbong", "Bong-bong"],
    "Euro": ["Oyro"],
    "Tongji": ["Tong-dschi"],
    "Grüezi": ["Grüe-zi"],
    "Charme": ["Scharm", "Schahrm"],
    "Jazz": ["Dschäss", "Jäss"],
    "Saison": ["Säson", "Seh-son"],
    "orange": ["Oran-sche", "Orangsche"],
    "naiv": ["Na-iiv"],
    "Frites": ["Freet", "Frit"],
    "beige": ["Beesch", "Besch"],
    "Fonds": ["Fong", "Fon"],
    "Hommage": ["Ohmahsche", "O-mahsch"],
    "Champignon": ["Schampinjon", "Schampignon"],
    "Radrennen": ["Rad-rennen"],
    "Restaurant": ["Restaurang", "Resto-rang"],
    "Recherche": ["Reschär-sche"],
    "surreal": ["Sur-real"],
    "Dossier": ["Dossieh", "Dos-see"],
    "Chance": ["Tschance", "Schance"],
    "Pension": ["Pahnsjon", "Pang-sjon"],
    "Dessert": ["Dessähr", "Des-sär"],
    "Segway": ["Seg-wei"],
    "Bachelor": ["Bätschelor"],
    "Restaurantmanager": ["Restaurang-manager", "Restaurant-manedscher"],
    "Eglifilet": ["Eg-li-fi-leh", "Eglifileh"],
    "Cello": ["Tschello", "Chello"],
    "Regie": ["Reschie"],
    "Chemie": ["Che-mie", "Kemie"],
    "Judo": ["Dschudo", "Dschuudo"],
    "Chaos": ["Ka-os"],
    "Poulet": ["Pu-leh", "Puleh"],
    "Perron": ["Pehrong", "Perrong"],
    "Quiz": ["Kwiss", "Quiss"],
    "Bart": ["Baahrt"],
    "quer": ["kwer"],
    "Palais": ["Paleh", "Pa-leh"],
    "Ingenieur": ["In-sche-niör", "Ingenjör"],
    "Annonce": ["Annonss", "A-nongss"],
    "Au-pair": ["O-pähr", "O-pair"],
    "Cousin": ["Ku-säng", "Kuzäng"],
    "Haerdoepfel": ["Herzöpfel", "Härde-öpfel"],
    "Filet": ["Fileh", "Fi-leh"],
    "Debüt": ["Debü", "De-bü"],
    "Regisseur": ["Reschissör", "Regissör"],
    "Bauingenieur": ["Bau-insche-niör"],
    "Jazzfan": ["Dschäss-fan", "Jässfan"],
    "Journal": ["Dschurnal", "Schurnal"],
    "Guangzhou": ["Guang-dschou"],
    "Orangensaft": ["Oran-schen-saft"],
    "Restaurantmanagerin": ["Restaurang-managerin"],
    "Theaterregisseur": ["Theater-reschissör"],
    "engagieren": ["Angaschieren", "An-gaschi-ren"],
    "arrangieren": ["Arrangschieren"],
    "Orange": ["Oran-sche", "Orangsche"],
}


def collect_targets() -> list[dict]:
    with OVERRIDES.open(encoding="utf-8-sig", newline="") as f:
        existing = {r["key"] for r in csv.DictReader(f)}
    mapping = json.loads(MAPPING.read_text(encoding="utf-8"))

    targets: list[dict] = []
    with IPA_FULL.open(encoding="utf-8-sig", newline="") as f:
        for r in csv.DictReader(f):
            key = r["key"]
            if key in existing:
                continue
            per = float(r["per"])
            ipa = r["ipa_ref"]
            hi = per >= 0.75
            zh = "ʒ" in ipa and per >= 0.50
            if not (hi or zh):
                continue
            word = r["german_word"]
            variants: list[str] = []
            for v in SPELL_VARIANTS.get(word, []):
                if v != word and v not in variants:
                    variants.append(v)
            mapped = mapping.get(word)
            if mapped and mapped != word and mapped not in variants:
                variants.append(mapped)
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
                cands.append({
                    "id": f"v{len(cands):02d}",
                    "text": text,
                    "voice": VARIANT_VOICES[vi % len(VARIANT_VOICES)],
                    "source": f"spelling:{text}:{VARIANT_VOICES[vi % len(VARIANT_VOICES)]}",
                    "kind": "spelling",
                })
            targets.append({
                "key": key,
                "word": word,
                "ipa": ipa,
                "ref_phonemes": r["ref_phonemes"],
                "base_per": per,
                "reason": ("high_per" if hi else "") + ("+zh" if zh else ""),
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
