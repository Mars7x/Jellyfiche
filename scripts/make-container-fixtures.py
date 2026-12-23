"""Development-only FFmpeg fixtures for MP4/MOV container layouts. FFmpeg is
never used by Jellyfiche."""
import pathlib
import struct
import subprocess

root = pathlib.Path(__file__).resolve().parents[1] / "tests/fixtures"
red = ["-f", "lavfi", "-i", "color=red:s=80x60:r=25"]
avc = ["-c:v", "libx264", "-pix_fmt", "yuv420p", "-tune", "stillimage"]
ffmpeg = ["ffmpeg", "-hide_banner", "-loglevel", "error", "-y"]

# QuickTime MOV as cameras and editors write it: the moov index after the
# media data, and AAC in a version 1 QuickTime sound description.
mov = root / "red-avc-qt-audio-moov-last.mov"
subprocess.run(ffmpeg + red + ["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000",
    "-t", "0.4"] + avc + ["-c:a", "aac", "-f", "mov", str(mov)], check=True)
data = mov.read_bytes()
assert data.index(b"moov") > data.index(b"mdat"), "moov must follow mdat"
entry = data.index(b"mp4a") + 4
assert struct.unpack(">H", data[entry + 8:entry + 10])[0] == 1, "sound description v1"

# Fragmented MP4 with one fragment per frame: over a thousand moof/mdat
# pairs, more than the poster's container inspection budget can walk.
subprocess.run(ffmpeg + ["-f", "lavfi", "-i", "color=red:s=80x60:r=100", "-t", "11"] + avc
    + ["-g", "1", "-movflags", "frag_every_frame+empty_moov+default_base_moof",
       str(root / "red-avc-1100-fragments.mp4")], check=True)

# WebM whose CodecID is NUL-padded, as GStreamer (GNOME's screen recorder)
# writes it: "V_VP8\0". One byte moves from the track Name ("XY" -> "X") to
# the CodecID inside the same TrackEntry, so no offset outside it changes.
webm = root / "red-vp8-padded-codec-id.webm"
subprocess.run(ffmpeg + red + ["-t", "0.4", "-c:v", "libvpx", "-b:v", "200k",
    "-metadata:s:v:0", "title=XY", str(webm)], check=True)
data = webm.read_bytes()
codec = data.index(b"\x86\x85V_VP8")
name = data.index(b"\x53\x6e\x82XY")
lo, hi = sorted([codec, name])
pieces = {codec: b"\x86\x86V_VP8\x00", name: b"\x53\x6e\x81X"}
lengths = {codec: 7, name: 5}
patched = (data[:lo] + pieces[lo] + data[lo + lengths[lo]:hi] + pieces[hi]
           + data[hi + lengths[hi]:])
assert len(patched) == len(data)
webm.write_bytes(patched)

# AV1 in each layout the poster converts: 8-bit 4:2:0 in MP4, full range as
# OBS and screen recorders write it, 10-bit in WebM, and 4:4:4 in Matroska.
aom = ["-c:v", "libaom-av1", "-cpu-used", "8", "-row-mt", "0", "-still-picture", "0",
       "-frames:v", "1"]
for name, extra in [
    ("red-av1.mp4", ["-pix_fmt", "yuv420p"]),
    ("red-av1-full-range.mp4", ["-vf", "scale=out_range=full", "-pix_fmt", "yuv420p",
                                "-color_range", "pc"]),
    ("red-av1-10bit.webm", ["-pix_fmt", "yuv420p10le"]),
    ("red-av1-444.mkv", ["-pix_fmt", "yuv444p"]),
]:
    subprocess.run(ffmpeg + red + aom + extra + [str(root / name)], check=True)

# Dark grey (RGB 40) in full range: read as video range it would decode
# near 28, so this separates the two where solid red cannot.
subprocess.run(ffmpeg + ["-f", "lavfi", "-i", "color=0x282828:s=80x60:r=25"] + aom
    + ["-vf", "scale=out_range=full", "-pix_fmt", "yuv420p", "-color_range", "pc",
       str(root / "gray40-av1-full-range.mp4")], check=True)

# HEVC whose sample description ends with QuickTime's 32-bit zero terminator,
# as iPhone video does. Derived from red-hevc.mov: the terminator goes after
# the hvc1 entry's last box and every enclosing box grows by four bytes. The
# index follows the media data, so no chunk offset moves.
data = bytearray((root / "red-hevc.mov").read_bytes())
assert data.index(b"moov") > data.index(b"mdat"), "moov must follow mdat"


def find(start, end, kind, skip=8):
    at = start + skip
    while at < end:
        size, code = struct.unpack(">I4s", data[at:at + 8])
        if code == kind:
            return at, at + size
        at += size
    raise LookupError(kind)


moov = data.index(b"moov") - 4
path = [(moov, moov + struct.unpack(">I", data[moov:moov + 4])[0])]
for kind, skip in [(b"trak", 8), (b"mdia", 8), (b"minf", 8), (b"stbl", 8), (b"stsd", 8),
                   (b"hvc1", 16)]:
    path.append(find(*path[-1], kind, skip))
entry_end = path[-1][1]
assert data[entry_end - 4:entry_end] != b"\0\0\0\0"
for start, _ in path:
    size = struct.unpack(">I", data[start:start + 4])[0]
    data[start:start + 4] = struct.pack(">I", size + 4)
data[entry_end:entry_end] = b"\0\0\0\0"
(root / "red-hevc-qt-terminator.mov").write_bytes(data)
