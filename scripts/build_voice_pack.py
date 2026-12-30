"""Build the release voice pack (scheme B: 16 kHz mono 16-bit WAV, keeps sid=5 = UI Voice 6).

Source: <repo>/voice_data/voices/de/supertonic/*@5-*.wav,
        <repo>/voice_data/voices/override/de/* (IPA-verified pronunciation corrections),
        plus <repo>/voice_data/supertonic/{data,bin}
Output: <repo>/app/release/voice_pack_v1.2.3.tar.gz with paths rooted at app/src-tauri/resources/voice_data/...
Note: Settings UI numbers voices from 1, so "Voice 6" is internal sid=5 (the default German voice).
"""
from __future__ import annotations

import audioop
import io
import os
import pathlib
import re
import tarfile
import time
import wave
from concurrent.futures import ProcessPoolExecutor

ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_WAV = ROOT / "voice_data" / "voices" / "de" / "supertonic"
SRC_OVERRIDE = ROOT / "voice_data" / "voices" / "override" / "de"
SRC_DATA = ROOT / "voice_data" / "supertonic" / "data"
SRC_BIN = ROOT / "voice_data" / "supertonic" / "bin"
OUT = ROOT / "app" / "release" / "voice_pack_v1.2.3.tar.gz"
SID_FROM = 5
SID_TO = 5  # 与前端默认音色「音色 6」(内部 sid=5) 一致，不再重命名为 @0
OUT_RATE = 16000
SID_RE = re.compile(r"@(\d+)-s")


def resample_wav(path: pathlib.Path) -> bytes:
    with wave.open(str(path), "rb") as w:
        assert w.getnchannels() == 1 and w.getsampwidth() == 2, f"unexpected WAV format: {path}"
        rate = w.getframerate()
        raw = w.readframes(w.getnframes())
    if rate != OUT_RATE:
        raw, _ = audioop.ratecv(raw, 2, 1, rate, OUT_RATE, None)
    buf = io.BytesIO()
    with wave.open(buf, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(OUT_RATE)
        w.writeframes(raw)
    return buf.getvalue()


def main() -> None:
    t0 = time.time()
    files = sorted(p for p in SRC_WAV.glob("*.wav") if SID_RE.search(p.name) and int(SID_RE.search(p.name).group(1)) == SID_FROM)
    print(f"found {len(files)} sid={SID_FROM} German WAVs", flush=True)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    tmp = OUT.with_suffix(".tar.gz.part")
    count = 0
    # 多进程并行重采样，主进程单写 tar（无并发写同一归档的锁冲突）；imap 保序且内存有界。
    with tarfile.open(tmp, "w:gz", compresslevel=6) as tf:
        with ProcessPoolExecutor(max_workers=4) as pool:
            for p, data in zip(files, pool.map(resample_wav, files, chunksize=32)):
                name = SID_RE.sub(f"@{SID_TO}-s", p.name, count=1)
                info = tarfile.TarInfo(f"resources/voice_data/voices/de/supertonic/{name}")
                info.size = len(data)
                info.mtime = int(p.stat().st_mtime)
                tf.addfile(info, io.BytesIO(data))
                count += 1
                if count % 2000 == 0:
                    print(f"  {count}/{len(files)} ({time.time() - t0:.0f}s)", flush=True)
        if SRC_OVERRIDE.is_dir():
            overrides = sorted(p for p in SRC_OVERRIDE.iterdir() if p.is_file() and p.suffix.lower() in (".wav", ".mp3", ".m4a", ".aac", ".ogg"))
            for p in overrides:
                tf.add(p, arcname=f"resources/voice_data/voices/override/de/{p.name}")
            print(f"  included {len(overrides)} override WAVs", flush=True)
        for folder in ("data", "bin"):
            src = SRC_DATA if folder == "data" else SRC_BIN
            for p in sorted(src.rglob("*")):
                if p.is_file():
                    tf.add(p, arcname=f"resources/voice_data/supertonic/{folder}/{p.relative_to(src).as_posix()}")
    os.replace(tmp, OUT)
    print(f"done: {OUT} ({OUT.stat().st_size / 1024**3:.2f} GiB, {count} WAVs, {time.time() - t0:.0f}s)", flush=True)


if __name__ == "__main__":
    main()
