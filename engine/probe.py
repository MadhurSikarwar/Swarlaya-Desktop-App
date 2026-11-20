"""What this Python can run, as one line of JSON (the app reads it to choose a Python).

Only looks the packages up (importlib.util.find_spec), never imports them, so
it answers in a fraction of a second even with torch installed.
"""
import importlib.util
import json
import shutil
import sys

NAMES = [
    "numpy", "scipy", "soundfile", "librosa", "pedalboard", "pyloudnorm", "noisereduce",
    "fastapi", "uvicorn", "multipart", "python_multipart", "imageio_ffmpeg",
    "demucs", "torch", "torchaudio", "lameenc", "venv", "ensurepip", "pip",
]


def has(name):
    try:
        return importlib.util.find_spec(name) is not None
    except (ImportError, ValueError):
        return False


print(json.dumps({
    "executable": sys.executable,
    "prefix": sys.prefix,
    "version": list(sys.version_info[:3]),
    "venv": sys.prefix != getattr(sys, "base_prefix", sys.prefix),
    "modules": {n: has(n) for n in NAMES},
    "ffmpeg": shutil.which("ffmpeg"),
}))
