"""Development-only FFmpeg fixtures for video poster choice. FFmpeg is never
used by Jellyfiche. Each video opens on black, so a first-frame poster fails."""
import pathlib
import struct
import subprocess
import tempfile

root = pathlib.Path(__file__).resolve().parents[1] / "tests/fixtures"
ffmpeg = ["ffmpeg", "-hide_banner", "-loglevel", "error", "-y"]
size = "s=80x60:r=25"


def grid(colour, seconds):
    return (f"color={colour}:{size}:d={seconds},"
            "drawgrid=w=8:h=8:t=2:c=white,format=yuv420p")


# 1 s of black, then a detailed blue grid; a keyframe every 6 frames (0.24 s).
black_then_grid = (f"color=black:{size}:d=1,format=yuv420p[a];{grid('blue', 2)}[b];"
                   "[a][b]concat=n=2:v=1[v]")
h264 = ["-c:v", "libx264", "-pix_fmt", "yuv420p", "-g", "6", "-keyint_min", "6",
        "-sc_threshold", "0"]


def encode(graph, codec, name, extra=()):
    subprocess.run(ffmpeg + ["-filter_complex", graph, "-map", "[v]"] + codec
                   + list(extra) + [str(root / name)], check=True)


encode(black_then_grid, h264, "poster-black-start.mp4", ["-movflags", "+faststart"])
encode(black_then_grid, h264, "poster-black-start-fragmented.mp4",
       ["-movflags", "frag_keyframe+empty_moov+default_base_moof"])
# Without the trailing mfra index, fragments are found by walking headers.
encode(black_then_grid, h264, "poster-black-start-fragmented-no-index.mp4",
       ["-movflags", "frag_keyframe+empty_moov+default_base_moof+skip_trailer"])
encode(black_then_grid, h264, "poster-black-start.mkv")
encode(black_then_grid, ["-c:v", "libvpx-vp9", "-g", "6", "-keyint_min", "6",
                         "-deadline", "realtime"], "poster-black-start.webm")

# Cover art: a flat green image the author chose wins over every frame.
with tempfile.TemporaryDirectory() as tmp:
    cover = pathlib.Path(tmp) / "cover.png"
    subprocess.run(ffmpeg + ["-f", "lavfi", "-i", f"color=green:{size}", "-frames:v", "1",
                             str(cover)], check=True)
    subprocess.run(ffmpeg + ["-i", str(root / "poster-black-start.mp4"), "-i", str(cover),
                             "-map", "0", "-map", "1", "-c", "copy",
                             "-disposition:v:1", "attached_pic",
                             str(root / "poster-cover-art.mp4")], check=True)

# QuickTime poster time at 2.5 s: a red grid until 2 s, then a blue grid. A
# third of the way in is red; the poster time must win and pick blue.
encode(f"{grid('red', 2)}[a];{grid('blue', 1)}[b];[a][b]concat=n=2:v=1[v]", h264,
       "poster-time.mov", ["-f", "mov"])
mov = root / "poster-time.mov"
data = bytearray(mov.read_bytes())
body = data.index(b"mvhd") + 4
assert data[body] == 0, "version 0 mvhd"
timescale = struct.unpack(">I", data[body + 12:body + 16])[0]
data[body + 80:body + 84] = struct.pack(">I", int(2.5 * timescale))
mov.write_bytes(data)
