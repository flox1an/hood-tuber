#!/usr/bin/env python3
"""Cuts character/panda/avatar.png into ears, body, head and forepaws."""
import pathlib
from PIL import Image
from layerlib import *

ROOT = pathlib.Path(__file__).resolve().parents[1]
OUT = ROOT / "character/panda-layered"

def mirror(points, axis=628):
    return [(2 * axis - x, y) for x, y in points]

HEAD = [(630,8),(720,30),(800,75),(875,170),(940,280),(985,390),(1012,500),(990,580),(945,645),
    (870,692),(750,720),(630,724),(510,720),(390,694),(315,648),(262,580),(240,500),(255,400),
    (295,305),(350,215),(420,120),(520,35)]
FOREARM = [(318,752),(298,815),(306,858),(335,893),(385,925),(450,940),(525,925),(580,895),(608,862),
    (616,800),(605,760),(575,732),(530,708),(478,692),(430,698),(385,722),(345,738)]
# Silhouette of the torso where the arms cover it, and the stump that stays.
TORSO = [(400,672),(856,672),(905,760),(945,850),(965,940),(860,1010),(396,1010),(291,940),(311,850),(351,760)]
STUMP = [(345,700),(420,668),(520,690),(470,735),(420,775),(385,800),(345,812),(300,805),(305,760)]

def main():
    OUT.mkdir(parents=True, exist_ok=True)
    art, removed = despeckle(load(ROOT / "character/panda/avatar.png"))
    print("despeckled pixels:", removed)
    r, g, b, A = art[..., 0], art[..., 1], art[..., 2], art[..., 3]
    lum = 0.2126 * r + 0.7152 * g + 0.0722 * b
    dark = 1 - smooth(0.45, 0.80, lum)

    ears_zone = np.maximum(ellipse(300, 190, 188, 208, 2), ellipse(956, 190, 188, 208, 2))
    head_shape = polygon(HEAD, feather=1.5)
    # Ear fur may only be removed near the outline, not from brows or eye patches.
    rim = 1 - morph(head_shape, -48)
    # Above the chin the outline only meets transparency and ears: take every fur tip.
    tips = morph(head_shape, 16) * (YY < 650) * (1 - np.clip(ears_zone * dark * rim, 0, 1))
    head_shape = np.maximum(head_shape, tips)
    head_m = head_shape * (1 - ears_zone * dark * rim)
    forearm = np.maximum(polygon(FOREARM, 1.5), polygon(mirror(FOREARM), 1.5))
    # Matte dark fur against the cream belly; claws and highlights stay inside the core.
    inner = morph((forearm > 0.99).astype(np.float32), -15)
    matte = np.clip((0.93 - lum) / (0.93 - 0.36), 0, 1)
    outer = np.clip((np.abs(XX - 628) - 230) / 20, 0, 1)
    reach = morph(forearm, 3) * (1 - outer) + morph(forearm, 7) * outer * (YY < 885) + morph(forearm, 3) * outer * (YY >= 885)
    paws_m = np.maximum(reach * matte, inner)
    paws_m *= 1 - np.clip(head_shape * (1 - dark) * (YY < 740), 0, 1)
    paws_m[paws_m < 0.04] = 0

    shoulders = np.maximum(polygon(STUMP, 2), polygon(mirror(STUMP), 2))
    paws_m = np.maximum(paws_m, shoulders * (1 - smooth(0.45, 0.65, lum)))

    stack = Stack(art)
    paws = stack.add(paws_m)
    # Unmix soft paw edges so they carry fur color instead of the cream behind them.
    fur_color = fill(art[..., :3], ((lum < 0.36) & (morph(paws_m, -3) > 0.9)).astype(np.float32))
    soft = (1 - smooth(0.85, 0.99, paws_m))[..., None]
    paws[..., :3] = paws[..., :3] * (1 - soft) + fur_color * soft

    head_mask = head_m * (1 - dark * smooth(640, 660, YY))
    head = stack.add(head_mask, paws_m * (head_shape > 0.5), (lum > 0.8) * (paws_m < 0.02))

    # Body: belly continues behind the arms, chest and shoulders behind the chin.
    torso = polygon(TORSO, 1.0)
    stump = np.maximum(polygon(STUMP, 2), polygon(mirror(STUMP), 2))
    # Fur tips of the hind feet poke into the paw outline; never repaint them.
    feet = ((lum < 0.55) & (paws_m < 0.3) & (YY > 885)).astype(np.float32)
    arms_area = morph(paws_m, 4) * (1 - feet)
    visible = np.clip((1 - ears_zone * (1 - head_shape)) * (1 - head_m * (YY < 640)) * (YY > 640), 0, 1)
    body_mask = np.clip(visible * (1 - arms_area) + np.maximum(torso, stump) * arms_area, 0, 1)
    holes = np.clip(np.maximum(arms_area * torso * (1 - stump), head_mask * (YY > 640)), 0, 1)
    cream = (lum > 0.82) * (1 - morph(paws_m, 6)) * (1 - head_m) * (YY > 700) * (YY < 930) * (np.abs(XX - 628) < 180)
    brown = (lum < 0.45) * (1 - morph(paws_m, 1)) * (YY > 640) * (YY < 730)
    sides = blur(np.maximum(morph(stump, 24), ((np.abs(XX - 628) > 150) & (YY < 700)).astype(np.float32)), 10)
    body = stack.add(body_mask, holes, cream.astype(np.float32),
                     fills=[(sides, brown.astype(np.float32))], force=False)
    # The belly under the soft paw edge must be plain fur, not the old outline.
    belly = fill(art[..., :3], cream.astype(np.float32))
    edge = blur(morph(paws_m, 4) * torso * (1 - stump) * (1 - feet), 1.0)[..., None] * (1 - feet)[..., None]
    body[..., :3] = body[..., :3] * (1 - edge) + belly * edge
    body[..., 3] = np.maximum(body[..., 3], edge[..., 0] * A)

    # Ears continue as discs behind the head.
    discs = np.maximum(ellipse(318, 195, 128, 150, 2), ellipse(938, 195, 128, 150, 2))
    covered = morph((head[..., 3] > 0.95).astype(np.float32), -24)
    ears_mask = np.clip(np.maximum(ears_zone * (1 - covered), discs), 0, 1) * (YY < 420) * (1 - morph(head_shape, -48))
    fur = (lum < 0.40) * (ears_zone > 0.9) * (head_shape < 0.05)
    ears = stack.add(ears_mask, discs * (head_shape > 0.5), fur.astype(np.float32))

    # Under the head the ears are plain dark fur: remove the old fur-edge pixels.
    plush = fill(art[..., :3], fur.astype(np.float32))
    light = blur(np.clip(morph(smooth(0.30, 0.45, lum), 2) * np.maximum(discs, ears_mask), 0, 1) * (head[..., 3] > 0.55), 0.8)[..., None] * (head[..., 3:4] > 0.55)
    ears[..., :3] = ears[..., :3] * (1 - light) + plush * light
    ears[..., 3] = np.maximum(ears[..., 3], light[..., 0] * A)

    # The torso comes from a generated plate without forepaws and without any cast
    # shadow (Nano Banana, aligned to the art). The shadows move with their casters.
    plate = np.asarray(Image.open(OUT / "plates/body_clean.jpg").convert("RGB")
                       .resize((art.shape[1], art.shape[0]), Image.LANCZOS), np.float32) / 255.0
    green = plate[..., 1] - np.maximum(plate[..., 0], plate[..., 2])
    solid = morph(1 - smooth(0.08, 0.30, green), -1)
    hind = morph(((lum < 0.55) & (paws_m < 0.3) & (YY > 890)).astype(np.float32), 5)
    torso_zone = blur(smooth(640, 670, YY) * (1 - smooth(960, 1000, YY)) * (1 - hind), 2.0)
    # Under the chin show plain chest fur, not a second chin line.
    lower = np.roll(plate, -80, axis=0)
    chin = blur(morph((head_mask > 0.6).astype(np.float32), 6) * (np.abs(XX - 628) < 200) * (YY > 640), 6)
    fur_plate = plate * (1 - chin[..., None]) + lower * chin[..., None]
    w = np.maximum(torso_zone, chin)[..., None]
    body[..., :3] = body[..., :3] * (1 - w) + fur_plate * w
    body[..., 3] = body[..., 3] * (1 - w[..., 0]) + solid * w[..., 0]

    def cast(layer, caster, down, soft, strength, where):
        """Bakes a soft drop shadow under `layer`, so it moves with its caster."""
        shade = blur(np.roll(caster, down, axis=0), soft) * strength * where * solid
        own = layer[..., 3]
        out = own + shade * (1 - own)
        tint = np.array([0.74, 0.58, 0.52], np.float32)
        rgb = (layer[..., :3] * own[..., None] + tint * (shade * (1 - own))[..., None])
        layer[..., :3] = rgb / np.maximum(out, 1e-4)[..., None]
        layer[..., 3] = out

    cast(paws, paws_m, 14, 7, 0.45, 1 - hind)
    cast(head, np.clip(head[..., 3], 0, 1), 16, 8, 0.40, smooth(640, 690, YY))

    # One layer per paw so a paw may cross the middle during gestures.
    paw_l, paw_r = paws.copy(), paws.copy()
    paw_l[:, 628:, 3] = 0
    paw_r[:, :628, 3] = 0
    layers = [("ears", ears), ("body", body), ("head", head), ("paw_left", paw_l), ("paw_right", paw_r)]
    for name, data in layers:
        save(OUT / f"{name}.png", data)
    result, diff = check_rest(art, [d for _, d in layers], "panda")
    save(OUT / "avatar.png", art)
    if (OUT / "character.json").exists():
        write_bounds(OUT / "character.json", offset_scale=1320.0, margin=110)
    return result, diff

if __name__ == "__main__":
    import sys
    result, diff = main()
    if len(sys.argv) > 1:
        save(sys.argv[1], np.dstack([np.clip(diff * 8, 0, 1)] * 3 + [np.ones_like(diff)]))
