"""Compare two GPUI test binaries compiled with the same keyboard fixture."""
import csv
import os
from pathlib import Path
import subprocess
import sys

builds = dict(zip(("before", "after"), (Path(p).resolve() for p in sys.argv[1:]), strict=True))
writer = csv.writer(sys.stdout)
writer.writerow(["session", "build", "trial", "keys", "elapsed_us"])
for session, order in enumerate([("before", "after"), ("after", "before")]):
    for build in order:
        result = subprocess.run([builds[build], "navigate_large_directory_by_keyboard", "--nocapture", "--test-threads=1"],
                                text=True, capture_output=True, env={**os.environ, "JELLYFICHE_FOCUS_TRIALS": "1"}, check=True)
        records = [s.split("focus-trial,")[-1] for s in result.stdout.splitlines() if "focus-trial," in s]
        assert len(records) == 16
        for record in records:
            trial, elapsed = record.split(",")
            writer.writerow([session, build, trial, 32, elapsed])
