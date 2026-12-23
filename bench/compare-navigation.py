"""Compare two release executables against the same disposable warm directory."""
import csv
import random
import subprocess
import sys
import tempfile
import time
from pathlib import Path

builds = dict(zip(("before", "after"), map(lambda p: Path(p).resolve(), sys.argv[1:]), strict=True))
rng = random.Random(416)
writer = csv.writer(sys.stdout)
writer.writerow(["build", "files", "trial", "first_batch_us", "sorted_us", "process_us"])
with tempfile.TemporaryDirectory(prefix="jellyfiche-navigation-") as tmp:
    for size in (0, 100, 10000, 100000):
        fixture = Path(tmp) / str(size)
        fixture.mkdir()
        for i in range(size):
            (fixture / f"file-{i:06d}.txt").touch()
        for trial in range(16):
            order = list(builds)
            rng.shuffle(order)
            for build in order:
                start = time.monotonic_ns()
                result = subprocess.run([builds[build], "--measure", fixture], text=True,
                                        capture_output=True, check=True)
                elapsed = (time.monotonic_ns() - start) // 1000
                n, first, sorted_us = map(int, result.stdout.split())
                assert n == size
                writer.writerow([build, size, trial, first if size else "", sorted_us, elapsed])
