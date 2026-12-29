"""IPA-guided synthesis-text variant selector for German pronunciation fixes.

Objective: phoneme error rate (PER) from wav2vec2-xlsr-53-espeak-cv-ft against
the vocabulary's own `phonetic` IPA, with word-level dual ASR as secondary check.
Run with D:/conda/envs/ai_apply/python.exe.
"""
from __future__ import annotations

import os
import pathlib
import sys
import tempfile

import torch

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from audit_pronunciation_ipa import MODEL_DIR, per, phonemes, read16  # noqa: E402
from audit_pronunciation_asr import cer, decode_kroko, decode_whisper, init_worker, read_pcm16  # noqa: E402
from refine_pronunciation import synth  # noqa: E402

IPA_CANDIDATES: dict[tuple[str, str], list[str]] = {
    ("words", "Ski"): ["Schi", "Schii", "Schie", "Schi:"],
    ("words", "Etage"): ["Etaje", "Etasche", "E-Tage", "Etatsche", "Eta-Zsche"],
    ("words", "Sandwich"): ["Sändwitsch", "Zäntwitsch", "Sänd-Vitsch", "Zentvitsch", "Sändwich"],
    ("words", "Taxifahrer"): ["Taxi-Fahrer", "Taksi-Fahrer", "Ta-Xi-Fahrer", "Taxi Fahrer"],
}


def main() -> None:
    from transformers import (
        Wav2Vec2CTCTokenizer,
        Wav2Vec2FeatureExtractor,
        Wav2Vec2ForCTC,
        Wav2Vec2Processor,
    )

    torch.set_num_threads(4)
    fe = Wav2Vec2FeatureExtractor.from_pretrained(str(MODEL_DIR), local_files_only=True)
    tok = Wav2Vec2CTCTokenizer(str(MODEL_DIR / "vocab.json"), unk_token="<unk>", pad_token="<pad>", word_delimiter_token="|")
    proc = Wav2Vec2Processor(feature_extractor=fe, tokenizer=tok)
    model = Wav2Vec2ForCTC.from_pretrained(str(MODEL_DIR), local_files_only=True).eval()
    init_worker()

    import csv
    import sqlite3
    from audit_pronunciation import merged_words

    conn = sqlite3.connect(pathlib.Path(os.environ["APPDATA"]) / "com.yougerm.app" / "yougerm_overlay.db")
    conn.execute("ATTACH ? AS base", (str(pathlib.Path(__file__).resolve().parents[1] / "app" / "src-tauri" / "resources" / "base.db"),))
    words = merged_words(conn)
    ph = {}
    for t in ("words", "verbs", "adjectives", "special_words"):
        for wid, p in conn.execute(
            f"SELECT id, phonetic FROM (SELECT id, phonetic FROM base.{t} UNION ALL SELECT id, phonetic FROM main.{t})"
        ):
            ph[(t, wid)] = p or ""
    conn.close()
    ipa_by_word = {w: ph.get((t, i), "") for t, i, w, _ in words}
    ipa_ref = {}
    report_p = pathlib.Path(__file__).resolve().parent / "pronunciation_ipa_report.csv"
    if report_p.is_file():
        with report_p.open(encoding="utf-8-sig", newline="") as f:
            for r in csv.DictReader(f):
                ipa_ref[r["german_word"]] = (r["ipa_ref"], r["ref_phonemes"], float(r["per"]))

    with tempfile.TemporaryDirectory(prefix="de_ipa_") as td:
        tmp = pathlib.Path(td) / "v.wav"
        for (table, word), variants in IPA_CANDIDATES.items():
            ipa = ipa_by_word.get(word, "")
            ref_p = phonemes(ipa)
            ref_str = " ".join(ref_p)
            old_per = ipa_ref.get(word, ("", "", -1.0))[2]
            print(f"\n=== {word} ref={ipa} ref_ph=[{ref_str}] old_PER={old_per:.2f} ===", flush=True)
            for variant in variants:
                synth(variant, tmp)
                x = read16(tmp)
                with torch.no_grad():
                    inp = proc([x], sampling_rate=16000, return_tensors="pt")
                    hyp = proc.batch_decode(torch.argmax(model(**inp).logits, dim=-1))[0]
                hyp_p = [p for p in phonemes(hyp) if p != "|"]
                score = per(ref_p, hyp_p)
                pcm = read_pcm16(tmp)
                kt = decode_kroko(pcm)
                wt = decode_whisper(pcm)
                print(
                    f"  {variant:18s} PER={score:.2f} ref=[{ref_str}] hyp=[{' '.join(hyp_p)}] "
                    f"| K={kt!r} W={wt!r} wordCER={(cer(word,kt)+cer(word,wt))/2:.2f}",
                    flush=True,
                )


if __name__ == "__main__":
    main()
