"""Fresh process, warm filesystem. No GUI claim. All fixtures are disposable."""
import csv
import os
import platform
import random
import subprocess
import sys
import tempfile
import time
from pathlib import Path

exe = Path(sys.argv[1]).resolve()
sizes = (0, 100, 10_000, 100_000)
schedule = list(sizes) * 8
random.Random(416).shuffle(schedule)
with tempfile.TemporaryDirectory(prefix="jellyfiche-bench-") as tmp:
    for size in sizes:
        folder = Path(tmp) / str(size)
        folder.mkdir()
        for index in range(size):
            (folder / f"file-{index:06d}.txt").touch(exist_ok=False)
    writer = csv.writer(sys.stdout)
    writer.writerow(["schema", "trial", "fixture", "entries", "process_us", "first_batch_us", "sorted_us", "exit"])
    for trial, size in enumerate(schedule):
        start = time.monotonic_ns()
        r = subprocess.run([exe, "--measure", Path(tmp) / str(size)], capture_output=True, text=True)
        elapsed = (time.monotonic_ns() - start) // 1000
        count, first, sorted_us = map(int, r.stdout.split()) if r.returncode == 0 else (-1, -1, -1)
        writer.writerow([1, trial, f"flat-v1-{size}", count, elapsed, first if count else "", sorted_us, r.returncode])
        if r.returncode or count != size:
            raise RuntimeError((r.stderr, count, size))
