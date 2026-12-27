#!/usr/bin/env python3
"""Draws the loose decorative locks that lie over Starlight Layered's twin tails.

They move with their own springs, so that the tail below reads less as one piece.
Writes strand_l.png and a differently shaped strand_r.png (art coordinates, 1254 px).
"""
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / "character/starlight-layered"
SIZE, SS, AXIS = 1254, 4, 634
# Part of a side strand over which it emerges from the main strand.
FADE = 0.45

OUTLINE = (128, 108, 172)
LAVENDER, PINK, BLUE = (219, 207, 242), (242, 178, 226), (150, 208, 244)
SHINE = (250, 246, 255)


def bezier(segments, steps=160):
    points = []
    for p0, p1, p2, p3 in segments:
        t = np.linspace(0, 1, steps)[:, None]
        points.append((1 - t) ** 3 * p0 + 3 * (1 - t) ** 2 * t * p1
                      + 3 * (1 - t) * t ** 2 * p2 + t ** 3 * p3)
    return np.concatenate(points)


def mix(a, b, k):
    return tuple(int(x + (y - x) * k) for x, y in zip(a, b))


def color_at(colors, t):
    stops = np.linspace(0, 1, len(colors))
    return tuple(int(np.interp(t, stops, [c[k] for c in colors])) for k in range(3))


def smooth(x):
    x = np.clip(x, 0, 1)
    return x * x * (3 - 2 * x)


def stroke(image, points, widths, colors, alphas):
    """One line whose width, color and opacity change along its length."""
    points = points * SS
    low = np.floor(points.min(axis=0) - 4 * SS).astype(int).clip(0)
    high = np.ceil(points.max(axis=0) + 4 * SS).astype(int).clip(0, SIZE * SS)
    layer = Image.new("RGBA", (int(high[0] - low[0]), int(high[1] - low[1])))
    draw = ImageDraw.Draw(layer)
    local = points - low
    for i in range(len(points) - 1):
        draw.line([tuple(local[i]), tuple(local[i + 1])],
                  fill=colors[i] + (int(alphas[i]),), width=max(1, round(widths[i] * SS)))
    image.alpha_composite(layer, (int(low[0]), int(low[1])))


def hairs(image, path, width, colors, accent, rng, fade=0.0):
    """A lock made of single hairs along `path`, over a faint veil that holds them together."""
    path = path[::3]
    n = len(path)
    t = np.linspace(0, 1, n)
    tangent = np.gradient(path, axis=0)
    tangent /= np.linalg.norm(tangent, axis=1, keepdims=True)
    normal = np.stack([-tangent[:, 1], tangent[:, 0]], axis=1)
    spread = width * np.minimum(1, 0.4 + t * 2.0) * np.clip((1 - t) / 0.6, 0, 1) ** 0.7
    appear = smooth(t / fade) if fade > 0 else np.ones(n)
    tones = [color_at(colors, x) for x in t]
    for share, alpha in ((0.95, 38), (0.6, 50), (0.3, 55)):
        stroke(image, path, spread * share, tones, alpha * appear * smooth((1 - t) / 0.25))

    def hair(offset, start, end, color, shade, thickness, opacity, stray=0.0):
        wave = rng.uniform(0.6, 2.2) * 2 * np.pi * t + rng.uniform(0, 2 * np.pi)
        side = (offset + 0.07 * np.sin(wave)) * spread + stray * smooth((t - start) / 0.6) ** 2
        keep = (t >= start) & (t <= end)
        if keep.sum() < 4:
            return
        u = (t[keep] - start) / (end - start)
        strength = opacity * appear[keep] * smooth(u / 0.12) * smooth((1 - u) / 0.3)
        line = (path + normal * side[:, None])[keep]
        tint = [mix(c, shade, color) for c in [tones[i] for i in np.flatnonzero(keep)]]
        stroke(image, line, thickness * (1 - 0.55 * u), tint, strength)

    # Body hairs in three tones, a band of the accent color, a few bright and loose ones.
    for _ in range(int(width * 2.4)):
        shade, amount = [(OUTLINE, 0.55), (OUTLINE, 0.25), (SHINE, 0.45)][rng.integers(3)]
        hair(rng.normal(0, 0.24), rng.uniform(0, 0.12), 1 - rng.uniform(0, 0.22) ** 1.3,
             amount, shade, rng.uniform(0.7, 1.7), rng.uniform(130, 225))
    band = rng.uniform(0.08, 0.2)
    for _ in range(int(width * 0.7)):
        hair(rng.normal(band, 0.07), rng.uniform(0.05, 0.35), rng.uniform(0.7, 1.0),
             0.85, accent, rng.uniform(0.8, 1.8), rng.uniform(150, 235))
    for _ in range(int(width * 0.45)):
        hair(rng.normal(-0.18, 0.1), rng.uniform(0.05, 0.45), rng.uniform(0.55, 0.95),
             1.0, SHINE, rng.uniform(0.6, 1.2), rng.uniform(150, 240))
    for _ in range(int(width * 0.3)):
        hair(rng.uniform(-0.45, 0.45), rng.uniform(0.15, 0.55), rng.uniform(0.75, 1.0),
             0.3, OUTLINE, rng.uniform(0.5, 0.9), rng.uniform(110, 180),
             stray=rng.uniform(-22, 22))


# Both sides are written in left-side coordinates; the right one is mirrored after drawing.
# A lock is (main strand, side strands). The main strand is bezier segments, width, colors
# from root to tip and accent. A side strand grows out of it like hair does: it leaves
# along the main strand's direction and only drifts away. It is (height on the main
# strand where it leaves, tip, direction at the tip, width, colors, accent).
LEFT = (
    ([[(436, 170), (352, 250), (330, 400), (352, 520)],
      [(352, 520), (372, 630), (336, 720), (270, 800)],
      [(270, 800), (222, 858), (190, 906), (180, 968)]], 30, [LAVENDER, LAVENDER, PINK], PINK),
    [(470, (232, 778), (-0.55, 0.83), 15, [LAVENDER, LAVENDER, BLUE], BLUE),
     (700, (252, 1012), (-0.3, 0.95), 13, [LAVENDER, PINK], PINK)],
)
RIGHT = (
    # Hangs further in with two soft waves and turns blue towards the tip.
    ([[(440, 176), (392, 262), (398, 352), (372, 432)],
      [(372, 432), (340, 530), (274, 570), (274, 664)],
      [(274, 664), (274, 756), (338, 808), (312, 894)],
      [(312, 894), (294, 952), (248, 974), (232, 1022)]], 25, [LAVENDER, LAVENDER, BLUE], BLUE),
    [(530, (206, 726), (-0.5, 0.87), 17, [LAVENDER, PINK, PINK], PINK),
     (740, (228, 946), (-0.5, 0.87), 11, [LAVENDER, PINK], PINK)],
)


def side_strand(main, height, tip, direction):
    """A segment that starts on the main strand, tangent to it."""
    i = int(np.argmax(main[:, 1] >= height))
    start, tangent = main[i], main[i + 1] - main[i - 1]
    tangent = tangent / np.linalg.norm(tangent)
    end = np.array(tip, float)
    reach = np.linalg.norm(end - start)
    return [start, start + tangent * reach * 0.45,
            end - np.array(direction) / np.linalg.norm(direction) * reach * 0.3, end]


def draw(locks, seed):
    rng = np.random.default_rng(seed)
    image = Image.new("RGBA", (SIZE * SS, SIZE * SS))
    (segments, width, colors, accent), sides = locks
    path = bezier([[np.array(p, float) for p in segment] for segment in segments])
    for height, tip, direction, side_width, side_colors, side_accent in sides:
        # Start in the color of the main strand at that place.
        here = color_at(colors, int(np.argmax(path[:, 1] >= height)) / len(path))
        hairs(image, bezier([side_strand(path, height, tip, direction)]), side_width,
              [here] + side_colors[1:], side_accent, rng, fade=FADE)
    hairs(image, path, width, colors, accent, rng)
    return image.resize((SIZE, SIZE), Image.LANCZOS)


def main():
    draw(LEFT, 3).save(OUT / "strand_l.png")
    right = draw(RIGHT, 8)
    mirrored = Image.new("RGBA", right.size)
    mirrored.paste(right.transpose(Image.FLIP_LEFT_RIGHT), (2 * AXIS - SIZE, 0))
    mirrored.save(OUT / "strand_r.png")


if __name__ == "__main__":
    main()
