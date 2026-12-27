#!/usr/bin/env python3
"""grid.py IN.png OUT.png x0 y0 x1 y1 [zoom] — crop with source-pixel coordinate grid."""
import sys
from PIL import Image, ImageDraw
src, out = sys.argv[1:3]
x0, y0, x1, y1 = map(int, sys.argv[3:7])
z = float(sys.argv[7]) if len(sys.argv) > 7 else 2
im = Image.open(src).convert("RGBA")
bg = Image.new("RGBA", im.size, (90, 130, 90, 255))
bg.alpha_composite(im)
tile = bg.crop((x0, y0, x1, y1)).resize((int((x1 - x0) * z), int((y1 - y0) * z)), Image.LANCZOS)
d = ImageDraw.Draw(tile)
for x in range((x0 // 50 + 1) * 50, x1, 50):
    d.line([((x - x0) * z, 0), ((x - x0) * z, tile.height)], fill=(255, 255, 0, 255) if x % 100 == 0 else (255, 180, 0, 255))
    d.text(((x - x0) * z + 2, 2), str(x), fill=(255, 0, 0, 255))
for y in range((y0 // 50 + 1) * 50, y1, 50):
    d.line([(0, (y - y0) * z), (tile.width, (y - y0) * z)], fill=(255, 255, 0, 255) if y % 100 == 0 else (255, 180, 0, 255))
    d.text((2, (y - y0) * z + 2), str(y), fill=(255, 0, 0, 255))
tile.convert("RGB").save(out)
