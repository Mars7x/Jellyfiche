#!/usr/bin/env python3
"""Compare contained thumbnail decode cost; no window/GPU frame-rate claim."""
import argparse
import json
import pathlib
import statistics
import struct
import subprocess
import tempfile
import time
import zlib

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--before', required=True)
p.add_argument('--after', required=True)
p.add_argument('--output', required=True)
a = p.parse_args()
def chunk(kind, data):
    return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
w, h = 1024, 768
raw = b''.join(b'\0' + bytes(v for x in range(w) for v in (x % 256, y % 256, (x ^ y) % 256, 255)) for y in range(h))
png = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b'')
results = {'scope': 'contained PNG worker, cold process per call; excludes UI upload/rendering; synthetic 1024x768 RGBA pattern', 'trials_ms': {'before': [], 'after': []}, 'output_size': {}}
with tempfile.TemporaryFile() as f:
    f.write(png)
    for trial in range(22):
        for label in (['before', 'after'] if trial % 2 == 0 else ['after', 'before']):
            f.seek(0)
            start = time.perf_counter()
            r = subprocess.run([getattr(a, label), '--image-worker-v1'], stdin=f, capture_output=True, timeout=5)
            elapsed = (time.perf_counter() - start) * 1000
            assert r.returncode == 0 and r.stdout[:4] == b'STL1', (label, r.returncode, r.stderr)
            results['output_size'][label] = struct.unpack('<II', r.stdout[4:12])
            if trial >= 2:
                results['trials_ms'][label].append(elapsed)
results['median_ms'] = {k: statistics.median(v) for k, v in results['trials_ms'].items()}
pathlib.Path(a.output).write_text(json.dumps(results, indent=2) + '\n')
print(json.dumps({k: results[k] for k in ['median_ms', 'output_size']}))
