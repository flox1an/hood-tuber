#!/usr/bin/env python3
"""Cuts character/starlight/avatar.png into the layers of starlight-layered."""
import pathlib
import numpy as np
from PIL import Image, ImageDraw
from layerlib import *

ROOT = pathlib.Path(__file__).resolve().parents[1]
OUT = ROOT / "character/starlight-layered"

def mirror(points, axis=634):
    return [(2 * axis - x, y) for x, y in points]

BODY = [(585,500),(586,540),(563,590),(525,600),(470,625),(420,628),(385,645),(362,685),(356,720),
    (355,798),(398,815),(428,835),(428,870),(432,894),(444,910),(452,958),(462,1014),(448,1082),
    (440,1150),(400,1215),(385,1260),(883,1260),(862,1215),(825,1150),(792,1135),(785,1070),
    (793,1050),(800,1000),(808,945),(818,900),(828,860),(830,835),(843,818),(899,800),(899,772),
    (897,725),(885,665),(850,635),(800,625),(750,602),(712,588),(690,545),(690,500)]
# Outer frill edges are traced per side (the drawing is not mirrored) with 3 px margin.
SLEEVE_L = [(357,790),(308,805),(281,852),(289,884),(317,898),(303,905),(296,928),(256,975),(223,1025),
    (206,1058),(189,1095),(188,1112),(195,1128),(168,1196),(169,1216),(192,1260),(386,1260),(400,1215),
    (440,1150),(448,1082),(462,1014),(452,958),(444,910),(432,894),(428,870),(428,826),(408,816),(385,800)]
SLEEVE_R = [(899,790),(951,802),(990,850),(981,885),(953,898),(967,905),(976,928),(1025,988),(1055,1045),
    (1082,1096),(1073,1127),(1092,1200),(1090,1218),(1078,1260),(882,1260),(868,1215),(828,1150),
    (820,1082),(806,1014),(816,958),(824,910),(836,894),(840,870),(840,826),(860,816),(883,800)]
HEAD = [(455,60),(560,25),(710,25),(815,60),(842,200),(836,330),(832,440),(806,522),(772,525),
    (745,455),(723,489),(687,515),(635,539),(580,515),(547,489),(522,455),(500,525),(462,525),
    (440,430),(432,330),(428,200)]
FACE = [(500,300),(520,200),(748,200),(770,300),(762,420),(743,452),(723,487),(687,512),(635,536),
    (580,512),(547,487),(523,452),(506,420)]
RIBBON = [(327,183),(350,162),(384,143),(431,133),(442,110),(458,134),(481,139),(463,172),(452,192),
    (436,276),(438,313),(427,390),(406,481),(376,430),(317,467),(343,361),(367,312),(389,277),(354,240)]
COLLAR = [(496,626),(575,588),(640,600),(610,650),(566,690),(505,742),(472,797),(456,790),
    (488,728),(538,668),(522,630)]
LOCK = [(447,515),(463,560),(482,588),(491,615),(493,653),(489,676),(468,711),(453,699),(454,683),
    (478,668),(456,676),(448,694),(455,715),(471,727),(448,731),(428,708),(434,731),(450,741),(474,742),
    (458,759),(500,736),(522,699),(532,664),(545,641),(545,606),(529,571),(508,550),(492,515)]

def gold(art):
    r, g, b = art[..., 0], art[..., 1], art[..., 2]
    return smooth(0.06, 0.14, r - b) * smooth(0.30, 0.45, r) * smooth(0.02, 0.07, g - b)

# Eyebrows are drawn through the fringe; (x, y, width) along each stroke.
BROWS = [[(505,325,1.5),(518,318,3),(533,313,4.5),(550,309,5),(566,309,5),(583,313,4),(598,320,1.5)],
    [(672,320,1.5),(687,313,4),(702,309,5),(718,309,5),(735,312,4.5),(750,317,3),(764,325,1.5)]]

def brows_layer(art):
    """Redraws both brows as clean strokes, 4x supersampled."""
    h, w = art.shape[:2]
    big = Image.new("L", (w * 4, h * 4), 0)
    draw = ImageDraw.Draw(big)
    for stroke in BROWS:
        for (x0, y0, a), (x1, y1, b) in zip(stroke, stroke[1:]):
            for t in np.linspace(0, 1, 40):
                x, y, r = x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, (a + (b - a) * t) / 2
                draw.ellipse([(x - r) * 4, (y - r) * 4, (x + r) * 4, (y + r) * 4], fill=235)
    alpha = np.asarray(big.resize((w, h), Image.LANCZOS), np.float32) / 255.0
    color = np.ones((h, w, 3), np.float32) * np.array([132, 112, 168], np.float32) / 255.0
    return np.dstack([color, alpha]).astype(np.float32)

def erase_brows(layer, reach=8):
    """Closes the painted-in brow lines from the pixels just above and below them."""
    out = layer.copy()
    pre = np.dstack([layer[..., :3] * layer[..., 3:], layer[..., 3]])
    for stroke in BROWS:
        xs, ys = [p[0] for p in stroke], [p[1] for p in stroke]
        for x in range(xs[0] - 4, xs[-1] + 5):
            y = int(round(float(np.interp(x, xs, ys))))
            top, bottom = pre[y - reach - 1, x], pre[y + reach, x]
            for j in range(y - reach, y + reach):
                t = (j - (y - reach - 1)) / (2 * reach + 1)
                mix = top * (1 - t) + bottom * t
                out[j, x, 3] = mix[3]
                out[j, x, :3] = mix[:3] / mix[3] if mix[3] > 1e-3 else 0
    return out

def hang(art_earrings):
    """Each earring reduced to chain, bead and star, moved under its ear lobe and pinned there by a stud."""
    big = Image.new("RGBA", (1254 * 4, 1254 * 4), (0, 0, 0, 0))
    d = ImageDraw.Draw(big)
    dark, gold_, light = (122, 66, 48, 255), (226, 178, 110, 255), (255, 236, 196, 255)
    box = lambda cx, cy, rx, ry: [(cx - rx) * 4, (cy - ry) * 4, (cx + rx) * 4, (cy + ry) * 4]
    out = np.zeros_like(art_earrings)
    for drawn, lobe in ((511, 519), (752, 746)):
        part = art_earrings.copy()
        yy, xx = np.mgrid[0:1254, 0:1254]
        part[..., 3] *= (yy >= 470) & (np.abs(xx - drawn) < 19)
        out = np.where((np.roll(part, lobe - drawn, axis=1)[..., 3:] > 0), np.roll(part, lobe - drawn, axis=1), out)
        for k in range(4):
            cy, rx = 458 + k * 4.2, 2.4 if k % 2 == 0 else 1.3
            d.ellipse(box(lobe, cy, rx + 0.8, 3.6), outline=dark, width=10)
            d.ellipse(box(lobe, cy, rx + 0.2, 3.0), outline=gold_, width=5)
        d.ellipse(box(lobe, 454, 4.0, 4.0), fill=dark)
        d.ellipse(box(lobe, 454, 2.9, 2.9), fill=gold_)
        d.ellipse(box(lobe - 0.9, 453.1, 1.1, 1.1), fill=light)
    pins = np.asarray(big.resize((1254, 1254), Image.LANCZOS), np.float32) / 255
    a = out[..., 3:] + pins[..., 3:] * (1 - out[..., 3:])
    rgb = (out[..., :3] * out[..., 3:] + pins[..., :3] * pins[..., 3:] * (1 - out[..., 3:])) / np.maximum(a, 1e-6)
    return np.dstack([rgb, a]).astype(np.float32)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    art, removed = despeckle(load(ROOT / "character/starlight/avatar.png"))
    print("despeckled pixels:", removed)
    r, g, b = art[..., 0], art[..., 1], art[..., 2]
    lum = 0.2126 * r + 0.7152 * g + 0.0722 * b

    body_m = polygon(BODY)
    sleeves_m = np.maximum(polygon(SLEEVE_L), polygon(SLEEVE_R))
    # Below the hair every opaque pixel next to a sleeve belongs to it: take the whole
    # outline and the frills that show through the gap to the corset.
    wide = morph(sleeves_m, 16) * smooth(950, 990, YY)
    gap = ((np.abs(XX - 634) > 140) & (np.abs(XX - 634) < 230) & (YY > 940)).astype(np.float32)
    sleeves_m = np.clip(np.maximum(sleeves_m, np.maximum(wide, gap) * (1 - body_m)), 0, 1)
    head_m = polygon(HEAD, feather=5)
    face_m = polygon(FACE)

    # Bows: navy cloth, gold trim and the blue star inside a traced outline.
    bow_shape = np.maximum(polygon(RIBBON), polygon(mirror(RIBBON, 628)))
    cloth = np.maximum(1 - smooth(0.40, 0.56, lum), np.maximum(gold(art), smooth(0.14, 0.24, b - r)))
    bows_m = np.clip(morph(bow_shape, 1) * morph(cloth, 3), 0, 1)

    # Front locks: lilac strands only. Skin is warmer, the dress is darker.
    lock_shape = np.maximum(polygon(LOCK), polygon(mirror(LOCK)))
    lilac = smooth(-0.035, 0.0, b - r) * smooth(0.36, 0.5, lum)
    locks_m = np.clip(morph(lilac, 3) * morph(lock_shape, 2), 0, 1) * smooth(512, 540, YY)

    boxes = lambda x0, y0, x1, y1: ((XX >= x0) & (XX <= x1) & (YY >= y0) & (YY <= y1)).astype(np.float32)
    jewel_box = boxes(494, 451, 540, 527) + boxes(728, 451, 776, 527)
    earrings_m = np.clip(morph(gold(art), 4) * jewel_box, 0, 1)
    drop = (smooth(0.0, 0.5, gold(art)))
    pendant_m = morph(drop, 4) * np.clip(boxes(362, 976, 412, 1114) + boxes(848, 976, 892, 1114), 0, 1)
    crystal = np.maximum(drop, smooth(0.08, 0.18, b - r) * (1 - smooth(0.8, 0.9, lum)))
    crystal = np.maximum(crystal, 1 - smooth(0.35, 0.5, lum))
    charm_m = morph(crystal, 3) * polygon([(627,655),(641,655),(644,686),(658,708),(634,732),(610,708),(625,686)])
    pendant_m = np.clip(pendant_m + charm_m, 0, 1)

    def read_plate(name):
        rgb = np.asarray(Image.open(OUT / "plates" / name).convert("RGB")
                         .resize((art.shape[1], art.shape[0]), Image.LANCZOS), np.float32) / 255.0
        other = np.maximum(rgb[..., 0], rgb[..., 2])
        solid = morph(1 - smooth(0.06, 0.25, rgb[..., 1] - other), -1)
        rgb = rgb.copy()
        rgb[..., 1] = np.minimum(rgb[..., 1], np.maximum(other, rgb[..., 1] * (rgb[..., 1] - other < 0.06)))
        return rgb, solid
    plate, bald_solid = read_plate("bald.jpg")
    cap_rgb, cap_solid = read_plate("cap.jpg")
    torso_rgb, torso_solid = read_plate("torso.jpg")

    def like(a, b, lo=0.06, hi=0.13):
        return 1 - smooth(lo, hi, blur(np.abs(a - b).max(axis=-1), 1.0))

    # The head ends at the jaw line. The neck belongs to the body alone: a strip of it on
    # the head would slide sideways against the neck below whenever the head tilts.
    skull_m = bald_solid * polygon([(455,105),(815,105),(815,420),(766,437),(742,480),(707,499),
        (682,511),(668,521),(634,539),(600,525),(584,515),(560,500),(526,480),(502,437),(455,420)], 1.0)
    # Scalp hair from the cap plate: everything outside the bald head is hair, inside
    # it whatever differs from bare skin. Holes where hair matches skin are closed.
    head_zone = 1 - smooth(600, 625, YY)
    # Beside the neck the hair thins out gradually: a straight cut would show as a line
    # that turns with the head over the neck. The curtain holds the same hair below.
    head_zone *= 1 - (1 - smooth(68, 104, np.abs(XX - 634))) * smooth(488, 535, YY)
    outside = cap_solid * (1 - morph(bald_solid, 2))
    inside = smooth(0.025, 0.06, blur(np.abs(cap_rgb - plate).max(axis=-1), 0.8)) * cap_solid
    cap_m = np.clip(np.maximum(outside, inside) * head_zone, 0, 1)
    cap_m = np.maximum(cap_m, morph(morph(cap_m, 5), -5))
    jewels = ((np.abs(XX - 515) < 24) | (np.abs(XX - 752) < 24)) & (YY > 448) & (YY < 532)
    cap_m *= 1 - jewels
    cap_m = np.minimum(cap_m, cap_solid)
    # Nothing of eyes, brows or skin may stay in the hair: inside the face only real,
    # light lilac strands that clearly differ from the bald face survive.
    face_zone = polygon([(505,330),(765,330),(778,400),(760,470),(700,520),(634,540),
        (570,520),(510,470),(492,400)], 3.0)
    cl = 0.2126 * cap_rgb[..., 0] + 0.7152 * cap_rgb[..., 1] + 0.0722 * cap_rgb[..., 2]
    strand = (smooth(0.52, 0.62, cl) * smooth(-0.01, 0.02, cap_rgb[..., 2] - cap_rgb[..., 0])
              * smooth(0.05, 0.10, blur(np.abs(cap_rgb - plate).max(axis=-1), 0.8)))
    strand = morph(morph(strand, -2), 2)
    cap_m = cap_m * (1 - face_zone) + np.minimum(cap_m, strand) * face_zone
    same = like(art[..., :3], cap_rgb, 0.08, 0.18)
    cap_colors = cap_rgb
    # Skull: original pixels only where no hair lies over the face.
    w = (like(art[..., :3], plate) * (1 - np.clip(morph(cap_m, 4), 0, 1)))[..., None]
    skull_rgb = plate

    diff = blur(np.abs(art[..., :3] - plate).max(axis=-1), 0.8)
    lilac_hair = smooth(-0.03, 0.01, b - r) * smooth(0.45, 0.55, lum)
    tight = np.maximum(polygon(SLEEVE_L), polygon(SLEEVE_R))
    # Wisps beside a sleeve are hair, not sleeve: hand them back to the back hair.
    beside = lilac_hair * (1 - morph(tight, 2)) * (1 - morph(body_m, 2))
    sleeves_m = sleeves_m * (1 - np.clip(beside, 0, 1))

    clothing = morph(np.maximum(body_m, tight), -2) * smooth(640, 700, YY)
    clothing *= 1 - np.clip(morph(np.maximum(charm_m, pendant_m), 4) + bows_m, 0, 1)
    candidate = ((diff > 0.07) & (lilac_hair > 0.5) & (clothing > 0.5)).astype(np.float32)
    # Only strands that continue hair which is already known as such.
    seed = np.maximum(morph(locks_m, 6), lilac_hair * (1 - morph(np.maximum(body_m, tight), 1)))
    grown = (seed > 0.5).astype(np.float32)
    for _ in range(90):
        grown = np.maximum(grown, morph(grown, 3) * candidate)
    strands_m = np.clip(morph(grown * candidate, 3) * smooth(0.03, 0.09, diff) * clothing, 0, 1)
    locks_m = np.clip(np.maximum(locks_m, strands_m), 0, 1)

    A = art[..., 3]
    stack = Stack(art)
    pendants = stack.add(pendant_m)
    earrings = hang(stack.add(earrings_m))
    bows = stack.add(bows_m)
    locks = stack.add(locks_m)

    def generated(rgb, mask):
        stack.U = stack.U + np.clip(mask, 0, 1) * (1 - stack.U)
        return np.dstack([rgb, mask]).astype(np.float32)
    cap = generated(cap_colors, cap_m)
    skull = generated(skull_rgb, skull_m)

    # Arms: everything the bald plate shows beside the torso plate, so no hair sticks
    # to them and their outline is complete up to the shoulder.
    region = morph(np.maximum(polygon(SLEEVE_L), polygon(SLEEVE_R)), 16) * smooth(770, 790, YY)
    differs = smooth(0.04, 0.09, blur(np.abs(plate - torso_rgb).max(axis=-1), 0.8))
    arms_m = np.clip(region * bald_solid * np.maximum(differs, 1 - torso_solid), 0, 1)
    arms_m = np.minimum(np.maximum(arms_m, morph(morph(arms_m, 6), -6)), bald_solid)
    keep = like(art[..., :3], plate)[..., None]
    arm_rgb = plate
    under_pendant = np.clip(blur(morph(pendant_m, 5), 1.0), 0, 1)
    arm_rgb = arm_rgb * (1 - under_pendant[..., None]) + fill(arm_rgb, (1 - morph(pendant_m, 7)) * (arms_m > 0.98)) * under_pendant[..., None]
    # Torso: the whole plate, original pixels where nothing lies over them.
    body_alpha = torso_solid * smooth(440, 460, YY)
    keep = (like(art[..., :3], torso_rgb) * (1 - np.clip(morph(locks_m, 3), 0, 1)))[..., None]
    body_rgb = torso_rgb
    charm_area = np.clip(blur(morph(charm_m, 4), 1.0), 0, 1)
    body_rgb = body_rgb * (1 - charm_area[..., None]) + fill(body_rgb, (1 - morph(charm_m, 7)) * (body_alpha > 0.98)) * charm_area[..., None]

    cap = erase_brows(cap)
    skull = erase_brows(skull, 13)  # the bald plate has its own brows painted in
    brows = brows_layer(art)
    sleeves = generated(arm_rgb, arms_m)
    body = generated(body_rgb, body_alpha)
    sleeves_m, body_m = arms_m, body_alpha

    # Twin tails: a complete hair-only plate, so nothing of the body is left in the
    # layer and every strand ends in its own tip. Soft matte keeps the thin points.
    rgb = np.asarray(Image.open(OUT / "plates/tails.jpg").convert("RGB")
                     .resize((art.shape[1], art.shape[0]), Image.LANCZOS), np.float32) / 255.0
    other = np.maximum(rgb[..., 0], rgb[..., 2])
    tails_m = np.clip((0.82 - (rgb[..., 1] - other)) / 0.72, 0, 1)
    tails_m[tails_m < 0.08] = 0
    rgb = rgb.copy()
    rgb[..., 1] = np.minimum(rgb[..., 1], other)
    keep = (like(art[..., :3], rgb, 0.05, 0.11) * (stack.U < 0.5))[..., None]
    tail_rgb = rgb
    # The loops above the bows are only in the original.
    loops = A * (1 - stack.U) * smooth(-0.04, 0.01, b - r) * (1 - smooth(190, 230, YY)) * (np.abs(XX - 634) > 95) * smooth(0.45, 0.55, lum)
    extra = (loops > tails_m)[..., None]
    hair = np.dstack([tail_rgb * ~extra + art[..., :3] * extra, np.maximum(tails_m, loops)]).astype(np.float32)

    # Inner hair behind head and neck; its lower end stays behind the shoulders.
    curtain_m = polygon([(478,250),(792,250),(800,480),(778,600),(720,640),(690,600),(578,600),
        (548,640),(490,600),(468,480)], 2.0)
    seen = (stack.U < 0.05) * (A > 0.98) * smooth(-0.01, 0.03, b - r) * (curtain_m > 0.9) * (YY > 420)
    colors = fill(art[..., :3], seen.astype(np.float32))
    keep = (seen > 0.5)[..., None]
    curtain = np.dstack([colors * ~keep + art[..., :3] * keep, curtain_m]).astype(np.float32)

    layers = [("hair", hair), ("curtain", curtain), ("body", body), ("sleeves", sleeves), ("skull", skull),
              ("cap", cap), ("brows", brows), ("locks", locks), ("bows", bows), ("earrings", earrings), ("pendants", pendants)]
    left, right = hair.copy(), hair.copy()
    left[:, 634:, 3] = 0
    right[:, :634, 3] = 0
    layers[0:1] = [("hair_l", left), ("hair_r", right)]
    for name, data in layers:
        save(OUT / f"{name}.png", data)
    result, diff = check_rest(art, [d for _, d in layers], "starlight")
    save(OUT / "avatar.png", art)
    # Outline of the assembled figure: rim light follows it, cut edges inside stay dark.
    save(OUT / "silhouette.png", result)
    if (OUT / "character.json").exists():
        write_bounds(OUT / "character.json", margin=120)
    return result, diff

if __name__ == "__main__":
    import sys
    result, diff = main()
    if len(sys.argv) > 1:
        save(sys.argv[1], np.dstack([np.clip(diff * 8, 0, 1)] * 3 + [np.ones_like(diff)]))
