"""Second-pass override search: try multiple Edge German voices on unresolved /ʒ/ words.

Run with system Python. Generates 16 kHz mono WAVs:
  outer_tools/_models/override_candidates/<key>__voice_<shortname>.wav
and writes scripts/pronunciation_voice_search.json.
"""
from __future__ import annotations

import asyncio
import csv
import json
import pathlib
import subprocess
import sys

import edge_tts
import imageio_ffmpeg

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from generate_pronunciation_overrides import CONCURRENCY, META, ROOT, CAND_DIR  # noqa: E402

FFMPEG = imageio_ffmpeg.get_ffmpeg_exe()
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
REPORT = pathlib.Path(__file__).resolve().parent / "pronunciation_override_report.csv"
OUT_JSON = pathlib.Path(__file__).resolve().parent / "pronunciation_voice_search.json"


async def synth(sem: asyncio.Semaphore, key: str, text: str, voice: str) -> bool:
    target = CAND_DIR / f"{key}__voice_{voice}.wav"
    if target.is_file() and target.stat().st_size > 1000:
        return True
    mp3 = CAND_DIR / f"{key}__voice_{voice}.mp3"
    async with sem:
        for attempt in range(2):
            try:
                await edge_tts.Communicate(text, voice=voice).save(str(mp3))
                subprocess.run(
                    [FFMPEG, "-y", "-loglevel", "error", "-i", str(mp3), "-ac", "1", "-ar", "16000", str(target)],
                    check=True,
                )
                mp3.unlink(missing_ok=True)
                return True
            except Exception as exc:
                if attempt == 1:
                    print(f"FAIL {key} {voice}: {exc}", flush=True)
                    mp3.unlink(missing_ok=True)
                    return False
                await asyncio.sleep(1.0)


async def main() -> None:
    meta = {it["key"]: it for it in json.loads(META.read_text(encoding="utf-8"))}
    targets = []
    with REPORT.open(encoding="utf-8-sig", newline="") as f:
        for r in csv.DictReader(f):
            if r["accepted"] == "1":
                continue
            if float(r["base_per"]) < 0.35:
                continue
            it = meta.get(r["key"])
            if it and ("zh" in it["reason"] or float(r["base_per"]) >= 0.75):
                targets.append({"key": r["key"], "word": it["word"], "ipa": it["ipa"], "voices": VOICES})
    print(f"voice-search targets: {len(targets)} words x {len(VOICES)} voices", flush=True)
    sem = asyncio.Semaphore(CONCURRENCY)
    tasks = [synth(sem, t["key"], t["word"], v) for t in targets for v in VOICES]
    await asyncio.gather(*tasks)
    OUT_JSON.write_text(json.dumps(targets, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"wrote {OUT_JSON}", flush=True)


if __name__ == "__main__":
    asyncio.run(main())
