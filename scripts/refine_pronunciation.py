"""Evidence-driven German pronunciation correction selector.

For each candidate German spelling variant, synthesize with the project's exact
Supertonic engine (`--lang=de --sid=5 --speed=1.0`), then score the resulting
audio with two independent German ASRs (Kroko DE + Whisper base de).
Only accept a mapping when it strictly lowers CER vs the existing @5 WAV.

No human listening involved. Outputs scripts/pronunciation_mapping_accepted.json
and scripts/pronunciation_mapping_trials.csv.
"""
from __future__ import annotations

import csv
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import wave

import numpy as np
import sherpa_onnx
from scipy.signal import resample_poly

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from audit_pronunciation import WAV_DIR, wav_name  # noqa: E402
from audit_pronunciation_asr import cer, decode_kroko, decode_whisper, init_worker, read_pcm16  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[1]
EXE = ROOT / "voice_data" / "supertonic" / "bin" / "sherpa-onnx-offline-tts.exe"
DATA = ROOT / "voice_data" / "supertonic" / "data"
REPORT = pathlib.Path(__file__).resolve().parent / "pronunciation_asr_report.csv"
OUT_JSON = pathlib.Path(__file__).resolve().parent / "pronunciation_mapping_accepted.json"
OUT_CSV = pathlib.Path(__file__).resolve().parent / "pronunciation_mapping_trials.csv"

# Candidate German-spelling normalizations for words whose @5 audio was read
# as English or broken by Supertonic's multilingual text front-end.
CANDIDATES: dict[str, list[str]] = {
    "Café": ["Cafe", "Kafee", "Kaffee"],
    "Café-Kette": ["Cafe-Kette", "Kaffee-Kette"],
    "Caféteria": ["Cafeteria", "Kafeteria"],
    "Theatercafé": ["Theater Cafe", "Theater Kaffee"],
    "Morchelcrèmesuppe": ["Morchelcremesuppe", "Morchel-Creme-Suppe"],
    "Lieblingscafé": ["Lieblings Cafe", "Lieblings Kaffee"],
    "ca.": ["circa", "Ca."],
    "St. Petersburg": ["Sankt Petersburg"],
    "ggf": ["gegebenenfalls", "G G F"],
    "Bad": ["Baad", "Baaad"],
    "klauen": ["klau-en", "Klaue n"],
    "User": ["Yuser", "Juser", "Juuser"],
    "Exil": ["Exiil", "Ex-Il"],
    "Fan": ["Fän", "Faan"],
    "Oldtimer": ["Old-Taimer", "Olt-Taimer"],
    "Call": ["Kall", "Kahl"],
    "Camper": ["Kämper", "Kamper"],
    "Chipkarte": ["Tschipkarte"],
    "Quelle": ["Kwelle"],
    "quellen": ["kwellen"],
    "quer": ["kwer"],
    "krächzen": ["kräch-zen", "kräx-zen"],
    "surreal": ["Sur-real", "Sürreal"],
    "Reisetrend": ["Reise-Trend", "Reise Trend"],
    "blendend": ["blen-dend", "Blendend"],
    "naiv": ["Na-iiv", "Na-iw", "Na-iif"],
    "Tatzeit": ["Tat-Zeit", "Tat Zeit"],
    "powern": ["Pauern", "Pow-ern"],
    "Schadstoffemission": ["Schadstoff-Emission", "Schadstoff Emission"],
    "skypen": ["Skaipen", "Sky-pen"],
    "igitt": ["I-gitt", "Igitt!"],
    "Jazz": ["Dschass", "Dschäzz"],
    "Airbus": ["Ärbus", "Air-Bus"],
    "Diskothek": ["Disko-Thek", "Diskothek."],
    "Bestseller": ["Best-Seller", "Bestseller."],
    "Flyer": ["Flayer", "Fly-er"],
    "Buggy": ["Bugi", "Bug-gi"],
    "Buckinghamshire": ["Buckingham-shire", "Bucking-ham-shire"],
    "Mountainbiking": ["Mountain-Biking", "Maunten-Baiking"],
    "Schuh-Discounter": ["Schuh-Discount-er", "Schuh Diskounter"],
    "Onlinebanking": ["Online-Banking", "Online Banking"],
    "Teamregelung": ["Team-Regelung", "Tiim-Regelung"],
    "Marketingabteilung": ["Marketing-Abteilung", "Marketing Abteilung"],
    "Nordseeküste": ["Nordsee-Küste", "Nordsee Küste"],
    "Hotelübernachtung": ["Hotel-Übernachtung", "Hotel Übernachtung"],
    "E-Mail-Anhang": ["E-Mail Anhang", "Email-Anhang"],
    "Theatercafé": ["Theater Cafe", "Theater Kaffee"],
    "Coiffeur": ["Koafför", "Koffeur"],
    "Fauteuil": ["Fotöj", "Fo-teuil"],
    "Couvert": ["Kuwär", "Kovert"],
    "Bosheit": ["Boßheit", "Boss-heit"],
    "Refrain": ["Re-frain", "Refrain."],
    "Endorphin": ["Endorfin", "Endor-phin"],
    "Couch": ["Kautsch", "Kouch"],
    "Steward": ["Stjuard", "Stew-ard"],
    "Stewardess": ["Stjuardess", "Stew-ardess"],
    "Steak": ["Steik", "Steek"],
}


def synth(text: str, out: pathlib.Path) -> None:
    cmd = [
        str(EXE),
        "--num-threads=2",
        f"--supertonic-duration-predictor={DATA / 'duration_predictor.int8.onnx'}",
        f"--supertonic-text-encoder={DATA / 'text_encoder.int8.onnx'}",
        f"--supertonic-vector-estimator={DATA / 'vector_estimator.int8.onnx'}",
        f"--supertonic-vocoder={DATA / 'vocoder.int8.onnx'}",
        f"--supertonic-tts-json={DATA / 'tts.json'}",
        f"--supertonic-unicode-indexer={DATA / 'unicode_indexer.bin'}",
        f"--supertonic-voice-style={DATA / 'voice.bin'}",
        "--sid=5",
        "--lang=de",
        "--speed=1.0",
        f"--output-filename={out}",
        text,
    ]
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if r.returncode != 0 or not out.is_file():
        raise RuntimeError(f"synth failed for {text!r}: {r.stdout[-300:]} {r.stderr[-300:]}")


def main() -> None:
    init_worker()
    report = {}
    with REPORT.open(encoding="utf-8-sig", newline="") as f:
        for r in csv.DictReader(f):
            report[r["german_word"]] = r

    trials = []
    accepted = {}
    with tempfile.TemporaryDirectory(prefix="de_pron_") as td:
        tmp = pathlib.Path(td) / "trial.wav"
        for word, variants in CANDIDATES.items():
            r = report.get(word)
            if not r:
                print("NOT IN REPORT", word)
                continue
            old_k = float(r["kroko_cer"])
            old_w = float(r["whisper_cer"]) if r["whisper_cer"] else old_k
            old_mean = (old_k + old_w) / 2
            best = None
            for variant in variants:
                try:
                    synth(variant, tmp)
                    pcm = read_pcm16(tmp)
                    kt = decode_kroko(pcm)
                    wt = decode_whisper(pcm)
                    kc = cer(word, kt)
                    wc = cer(word, wt)
                    mean = (kc + wc) / 2
                    trials.append({
                        "german_word": word, "variant": variant,
                        "old_kroko_cer": old_k, "old_whisper_cer": round(old_w, 3),
                        "old_mean": round(old_mean, 3),
                        "new_kroko": kt, "new_whisper": wt,
                        "new_kroko_cer": round(kc, 3), "new_whisper_cer": round(wc, 3),
                        "new_mean": round(mean, 3),
                        "improved": mean < old_mean - 0.05,
                    })
                    if best is None or mean < best[0]:
                        best = (mean, variant, kc, wc, kt, wt)
                except Exception as e:
                    print("ERR", word, variant, str(e)[:120])
            if best and best[0] < old_mean - 0.05:
                accepted[word] = best[1]
                print(f"ACCEPT {word:24s} -> {best[1]:26s} mean {old_mean:.2f} -> {best[0]:.2f}  K={best[4]!r} W={best[5]!r}", flush=True)
            elif best:
                print(f"reject {word:24s} best={best[1]:26s} mean {old_mean:.2f} -> {best[0]:.2f}  K={best[4]!r} W={best[5]!r}", flush=True)

    with OUT_CSV.open("w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(trials[0].keys()))
        w.writeheader()
        w.writerows(trials)
    OUT_JSON.write_text(json.dumps(accepted, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"\naccepted {len(accepted)} / {len(CANDIDATES)} candidate words")


if __name__ == "__main__":
    main()
