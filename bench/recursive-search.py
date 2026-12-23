"""Interleave prior and current recursive search on identical warm-cache fixtures."""
import csv
import random
import subprocess
import sys
import tempfile
from pathlib import Path

builds = dict(zip(("before", "after"), map(lambda p: Path(p).resolve(), sys.argv[1:]), strict=True))
rng = random.Random(475)
writer = csv.writer(sys.stdout)
writer.writerow(("build", "folders", "files", "trial", "first_us", "complete_us", "matches"))
with tempfile.TemporaryDirectory(prefix="jellyfiche-recursive-") as temp:
    for folders, files in [(8, 32), (256, 32), (32, 1024)]:
        root = Path(temp) / str(folders)
        root.mkdir()
        expected = []
        for d in range(folders):
            sub = root / f"group-{d % 8}" / f"folder-{d}"
            sub.mkdir(parents=True)
            for i in range(files):
                path = sub / (f"report-{i}.txt" if i % 97 == 0 else f"capture-{i}.jpg")
                path.touch()
                if i % 97 == 0:
                    expected.append(str(path.relative_to(root)))
        expected.sort()
        for trial in range(24):
            order = list(builds)
            rng.shuffle(order)
            for build in order:
                run = subprocess.run([builds[build], "--measure-search", root, "REPORT"], capture_output=True, text=True, check=True)
                timings, *paths = run.stdout.splitlines()
                assert paths == expected
                first, complete, count = map(int, timings.split())
                writer.writerow((build, folders + 8, folders * files, trial, first, complete, count))
