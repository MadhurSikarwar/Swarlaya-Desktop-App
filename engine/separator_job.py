"""One Stem Separator job for the desktop app: Demucs, then the stems' zip and waveform peaks.

The same steps as the website's C++ server (drogon_server/services/JobWorkerPool.cpp):
  demucs -n htdemucs_6s --float32 --mp3 --shifts 1 --overlap 0.25 [--two-stems vocals] <input>
then <out>/<stem>.mp3, <out>/../<id>_stems.zip and <out>/peaks.json (800 points per stem,
max |mono| per chunk, scaled to 0..1, 4 decimals — utils/Peaks.cpp).

  python separator_job.py --id <job id> --input <file> --stems-dir <dir> [--two-stems]

Demucs' own output (progress bars, messages) is passed through; the app reads it
for the progress shown on the page. The last line is "@@DONE {json}" or "@@ERROR text".
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

SIX = ["vocals", "drums", "bass", "guitar", "piano", "other"]
TWO = ["vocals", "no_vocals"]
# What soundfile (libsndfile) decodes itself; anything else goes through ffmpeg first
NATIVE = {".wav", ".flac", ".mp3", ".ogg", ".aiff", ".aif"}


def ffmpeg():
    exe = os.environ.get("SWARALAYA_FFMPEG") or shutil.which("ffmpeg")
    if exe:
        return exe
    try:
        import imageio_ffmpeg
        return imageio_ffmpeg.get_ffmpeg_exe()
    except Exception:
        return None


def to_wav(src: Path, dst: Path) -> bool:
    exe = ffmpeg()
    if not exe:
        return False
    flags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
    res = subprocess.run([exe, "-hide_banner", "-loglevel", "error", "-y", "-i", str(src), "-vn",
                          "-ac", "2", "-ar", "44100", "-c:a", "pcm_s16le", str(dst)],
                         capture_output=True, creationflags=flags)
    return res.returncode == 0 and dst.exists()


def peaks(path: Path, resolution: int = 800):
    import numpy as np
    import soundfile as sf
    data, _ = sf.read(str(path), dtype="float32", always_2d=True)
    mono = np.abs(data.mean(axis=1))
    n = len(mono)
    if n == 0:
        return []
    chunk = max(1, n // resolution)
    out = []
    for i in range(0, n, chunk):
        if len(out) >= resolution:
            break
        out.append(float(mono[i:i + chunk].max()))
    top = max(out) if out else 0.0
    if top > 0:
        out = [round(p / top, 4) for p in out]
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--id", required=True)
    ap.add_argument("--input", required=True)
    ap.add_argument("--stems-dir", required=True)
    ap.add_argument("--two-stems", action="store_true")
    args = ap.parse_args()

    job_id = args.id
    src = Path(args.input)
    stems_dir = Path(args.stems_dir)
    out_dir = stems_dir / f"out_{job_id}"
    out_dir.mkdir(parents=True, exist_ok=True)
    names = TWO if args.two_stems else SIX

    if src.suffix.lower() not in NATIVE:
        print("Converting the upload to WAV for the model...", flush=True)
        wav = src.with_suffix(".wav")
        if not to_wav(src, wav):
            print("@@ERROR This file type needs ffmpeg, which was not found. Try an MP3 or WAV file.", flush=True)
            return 2
        src = wav

    model_dir = stems_dir / "htdemucs_6s"
    cmd = [sys.executable, "-m", "demucs", "--out", str(stems_dir), "-n", "htdemucs_6s",
           "--float32", "--mp3", "--shifts", "1", "--overlap", "0.25"]
    if args.two_stems:
        cmd += ["--two-stems", "vocals"]
    cmd.append(str(src))
    flags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
    proc = subprocess.run(cmd, creationflags=flags)
    if proc.returncode != 0:
        print(f"@@ERROR Demucs failed with exit code {proc.returncode}", flush=True)
        return 1

    produced = model_dir / src.stem
    for name in names:
        f = produced / f"{name}.mp3"
        if f.exists():
            shutil.move(str(f), str(out_dir / f"{name}.mp3"))
    shutil.rmtree(model_dir, ignore_errors=True)

    found = [n for n in names if (out_dir / f"{n}.mp3").exists()]
    if not found:
        print("@@ERROR Demucs finished but wrote no stems.", flush=True)
        return 1

    zip_path = stems_dir / f"{job_id}_stems.zip"
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_STORED) as z:   # mp3s don't compress
        for n in found:
            z.write(out_dir / f"{n}.mp3", f"{n}.mp3")

    peak_data = {}
    for n in found:
        try:
            peak_data[n] = peaks(out_dir / f"{n}.mp3")
        except Exception as err:   # an old libsndfile without mp3: the page draws flat lines
            print(f"(no waveform for {n}: {err})", flush=True)
            peak_data[n] = []
    (out_dir / "peaks.json").write_text(json.dumps(peak_data, separators=(",", ":")), encoding="utf-8")

    print("@@DONE " + json.dumps({"stems": found, "zip": str(zip_path), "peaks": str(out_dir / "peaks.json")}), flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
