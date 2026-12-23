"""Interleave cold/warm disk-thumbnail trials in an isolated XDG cache."""
import csv
import os
from pathlib import Path
import random
import shutil
import subprocess
import sys
import tempfile

exe = Path(sys.argv[1]).resolve()
fixtures = Path(__file__).resolve().parents[1] / "tests/fixtures"
writer = csv.writer(sys.stdout)
writer.writerow(["fixture", "trial", "cache", "parent_us", "width", "height"])
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    env = dict(os.environ, XDG_CACHE_HOME=str(root / "cache"))
    env.pop("JELLYFICHE_PRIVATE", None)
    schedule = [(name, i) for name in ["red-avc.mp4", "white.heic"] for i in range(16)]
    random.Random(416).shuffle(schedule)
    for name, trial in schedule:
        path = root / f"{trial}-{name}"
        shutil.copyfile(fixtures / name, path)
        for state in ["cold", "warm"]:
            output = subprocess.check_output([exe, "--measure-preview", path], env=env, text=True)
            duration, width, height = map(int, output.split())
            writer.writerow([name, trial, state, duration, width, height])
        if len(list((root / "cache/thumbnails/large").glob("*.png"))) != len(list(root.glob("*-*"))):
            raise RuntimeError("Expected a published thumbnail for each source")
