#!/usr/bin/env python3
"""compare.py NAME — static original-vs-layered diff with idle oscillators frozen.

Both packages are copied to a temporary folder, every `sin` result is replaced by 0 in every
spring input, and the same poses are rendered. Differences then come only from
the layer cut and from local motion that depends on the pose.
"""
import json, pathlib, re, shutil, subprocess, sys, tempfile
import numpy as np
from PIL import Image

root = pathlib.Path(__file__).resolve().parents[1]
name = sys.argv[1]
binary = root / "target/release/hoodtuber"
names = json.loads((root / "examples/pose-names.json").read_text())
keep = pathlib.Path(sys.argv[2]) if len(sys.argv) > 2 else None
with tempfile.TemporaryDirectory() as tmp:
    frames = {}
    for kind, folder in (("base", name), ("new", name + "-layered")):
        copy = pathlib.Path(tmp) / kind
        shutil.copytree(root / "character" / folder, copy)
        m = json.loads((copy / "character.json").read_text())
        for n in m.get("nodes", []):
            n["input"] = re.sub(r"(?<![\w.])sin(?![\w.])", "0 *", n["input"])
        m["pulses"] = m.get("pulses", [])
        (copy / "character.json").write_text(json.dumps(m))
        report = subprocess.run([binary, "render", copy, root / "examples/all-poses.json", copy / "out"],
                                check=True, capture_output=True, text=True).stdout
        frames[kind] = [np.asarray(Image.open(f["path"]).convert("RGBA"), np.float32) / 255
                        for f in json.loads(report)["frames"]]
    heat = []
    for pose, a, b in zip(names, frames["base"], frames["new"]):
        d = np.abs(a[..., :3] * a[..., 3:] - b[..., :3] * b[..., 3:]).max(axis=2)
        d = np.maximum(d, np.abs(a[..., 3] - b[..., 3]))
        print(f"{pose:12s} mean {d.mean() * 255:6.3f}  >24/255: {int((d > 24 / 255).sum()):6d}")
        if keep:
            keep.mkdir(parents=True, exist_ok=True)
            Image.fromarray((np.clip(d * 4, 0, 1) * 255).astype(np.uint8)).save(keep / f"{pose}.png")
