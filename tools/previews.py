#!/usr/bin/env python3
"""Renders before/after motion videos into previews/ (needs ffmpeg and a release build)."""
import json, pathlib, shutil, subprocess, sys, tempfile
from PIL import Image, ImageDraw

root = pathlib.Path(__file__).resolve().parents[1]
binary = root / "target/release/hoodtuber"
out = root / "previews"
out.mkdir(exist_ok=True)

def render(package, job, folder):
    report = subprocess.run([binary, "render", root / "character" / package, root / "examples" / job, folder],
                            check=True, capture_output=True, text=True).stdout
    return [f["path"] for f in json.loads(report)["frames"]]

def encode(name, columns, bg=(58, 72, 92)):
    """columns: list of (label, frame paths)."""
    size = 720
    with tempfile.TemporaryDirectory() as tmp:
        ffmpeg = subprocess.Popen(
            ["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24",
             "-s", f"{size * len(columns)}x{size}", "-r", "30", "-i", "-",
             "-c:v", "libx264", "-crf", "20", "-pix_fmt", "yuv420p", out / f"{name}.mp4"],
            stdin=subprocess.PIPE)
        for i in range(len(columns[0][1])):
            sheet = Image.new("RGB", (size * len(columns), size), bg)
            for x, (label, frames) in enumerate(columns):
                art = Image.open(frames[i]).convert("RGBA").resize((size, size), Image.BILINEAR)
                sheet.paste(art, (x * size, 0), art)
                ImageDraw.Draw(sheet).text((x * size + 12, 10), label, fill=(255, 255, 255))
            ffmpeg.stdin.write(sheet.tobytes())
        ffmpeg.stdin.close()
        assert ffmpeg.wait() == 0
    print(out / f"{name}.mp4")

for short, original in (("starlight", "starlight"), ("panda", "panda"), ("hoodie", "hoodie")):
    if len(sys.argv) > 1 and short not in sys.argv[1:]:
        continue
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        job = f"motion-{short}.json"
        encode(f"{short}-before-after",
               [("original", render(original, job, tmp / "a")), ("layered", render(original + "-layered", job, tmp / "b"))])
        extra = root / "examples" / f"showcase-{short}.json"
        if extra.exists():
            encode(f"{short}-gestures", [("layered", render(original + "-layered", extra.name, tmp / "c"))])
