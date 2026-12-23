"""Fresh-process GPUI test window, native enumeration, cached filesystem."""
import csv
import os
import random
import subprocess
import sys
import tempfile
import time
from pathlib import Path

builds = dict(zip(("before", "after"), [Path(p).resolve() for p in sys.argv[1:]], strict=True))
rng = random.Random(831)
writer = csv.writer(sys.stdout)
writer.writerow(["files", "trial", "build", "enqueue_us", "viewport_us", "process_us"])
with tempfile.TemporaryDirectory() as tmp:
    for count in (1, 100, 10000):
        root = Path(tmp) / str(count)
        root.mkdir()
        for i in range(count):
            (root / f"photo-{i:04d}.txt").touch()
        for trial in range(24):
            order = list(builds)
            rng.shuffle(order)
            for build in order:
                start = time.monotonic_ns()
                p = subprocess.run([builds[build], "startup_viewport_probe", "--nocapture", "--test-threads=1"],
                                   env=dict(os.environ, JELLYFICHE_STARTUP_FIXTURE=str(root)), capture_output=True, text=True, check=True)
                outer = (time.monotonic_ns()-start)//1000
                line = next(l for l in p.stdout.splitlines() if "startup-probe," in l)
                enqueue, viewport = map(int,line.split("startup-probe,")[1].split(","))
                writer.writerow([count,trial,build,enqueue,viewport,outer])
