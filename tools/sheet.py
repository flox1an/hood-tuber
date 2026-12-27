#!/usr/bin/env python3
"""Contact sheet: sheet.py OUT.png [--bg checker|white|black|gray|green|RRGGBB] [--crop x0,y0,x1,y1] [--cols N] [--size PX] IMG[:label]..."""
import sys, argparse
from PIL import Image, ImageDraw

def background(kind, size):
    named = {"white": (255, 255, 255), "black": (0, 0, 0), "gray": (128, 128, 128), "green": (0, 200, 60)}
    if kind == "checker":
        im = Image.new("RGBA", size, (200, 200, 200, 255))
        d = ImageDraw.Draw(im)
        for y in range(0, size[1], 24):
            for x in range((y // 24) % 2 * 24, size[0], 48):
                d.rectangle([x, y, x + 23, y + 23], fill=(120, 120, 120, 255))
        return im
    rgb = named.get(kind) or tuple(int(kind[i:i + 2], 16) for i in (0, 2, 4))
    return Image.new("RGBA", size, rgb + (255,))

def main():
    a = argparse.ArgumentParser()
    a.add_argument("out"); a.add_argument("images", nargs="+")
    a.add_argument("--bg", default="6b7a8f"); a.add_argument("--crop"); a.add_argument("--cols", type=int, default=5)
    a.add_argument("--size", type=int, default=360)
    args = a.parse_args()
    tiles = []
    for spec in args.images:
        path, _, label = spec.partition(":")
        im = Image.open(path).convert("RGBA")
        if args.crop:
            im = im.crop(tuple(map(int, args.crop.split(","))))
        tile = background(args.bg, im.size)
        tile.alpha_composite(im)
        tile.thumbnail((args.size, args.size), Image.LANCZOS)
        d = ImageDraw.Draw(tile)
        if label:
            d.rectangle([0, 0, 8 * len(label) + 8, 16], fill=(0, 0, 0, 200))
            d.text((4, 2), label, fill=(255, 255, 255, 255))
        tiles.append(tile)
    w, h = tiles[0].size
    cols = min(args.cols, len(tiles))
    sheet = Image.new("RGBA", (cols * w, ((len(tiles) + cols - 1) // cols) * h), (30, 30, 30, 255))
    for i, t in enumerate(tiles):
        sheet.paste(t, ((i % cols) * w, (i // cols) * h))
    sheet.convert("RGB").save(args.out)

main()
