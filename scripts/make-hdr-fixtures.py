"""Development-only FFmpeg fixture creation. FFmpeg is never used by Jellyfiche."""
import pathlib
import struct
import subprocess

root = pathlib.Path(__file__).resolve().parents[1] / "tests/fixtures"
for suffix, transfer in [("hlg", "arib-std-b67"), ("pq", "smpte2084")]:
    subprocess.run([
        "ffmpeg", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i",
        "nullsrc=s=160x96:r=30,format=yuv420p10le,geq=lum=64+876*X/(W-1):cb=512:cr=512",
        "-frames:v", "1", "-c:v", "libx265", "-x265-params",
        "pools=none:frame-threads=1:lossless=1:log-level=error", "-tag:v", "hvc1",
        "-color_primaries", "bt2020", "-color_trc", transfer, "-colorspace", "bt2020nc",
        "-y", str(root / f"gray-hevc-main10-{suffix}.mov"),
    ], check=True)
# Encode a known clockwise quarter turn without depending on FFmpeg's
# version-specific -metadata rotate / -display_rotation behavior.
data = bytearray((root / "gray-hevc-main10-hlg.mov").read_bytes())
at = data.index(b"tkhd") + 4
assert data[at] == 0
matrix = at + 40
assert struct.unpack(">9i", data[matrix:matrix+36]) == (65536,0,0,0,65536,0,0,0,1073741824)
data[matrix:matrix+36] = struct.pack(">9i",0,65536,0,-65536,0,0,96*65536,0,1073741824)
(root / "gray-hevc-main10-hlg-rotated.mov").write_bytes(data)
