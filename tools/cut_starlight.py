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
RIBBON = [(327,183),(350,162),(384,143),(431,133),(442,110),(458,134),(481,139),(463,172),(452,192),
    (436,276),(438,313),(427,390),(406,481),(376,430),(317,467),(343,361),(367,312),(389,277),(354,240)]
# Quadratic Beziers in avatar.png coordinates. A pair is a corner, a quartet
# is a control point followed by the end point. Keep the two sides asymmetric.
def trace(*segments):
    points = []
    t = np.linspace(0, 1, 33)[1:, None]
    for segment in segments:
        if len(segment) == 2:
            points.append(segment)
        else:
            curve = ((1-t)**2 * np.array(points[-1]) + 2*t*(1-t)*segment[:2] + t*t*segment[2:])
            points.extend(map(tuple, curve))
    return polygon(points, feather=0.28, scale=6)


def hair_masks():
    # Follow the ink, including the narrow skin wedges between bangs.
    fringe = trace((430,210),(830,210),(830,330),(816,355),(765,363),(765,350),
        (752,338,742,321),(745,340,750,349),(739,340,700,251),
        (707,321,670,365),(690,336,685,291),(678,336,659,360),
        (665,366,674,370),(655,375,637,366),(646,378,658,382),
        (624,376,608,342),(615,369,629,380),(588,361,577,287),
        (576,332,586,355),(557,320,560,260),(538,318,518,349),
        (522,338,524,322),(515,339,504,350),(504,363),(440,355),(430,330))
    left = trace((440,355),(504,355),(504,360),(507,378),
        (511,408,538,423),(524,419,514,410),(526,434,552,441),
        (516,441,490,419),(497,444,518,460),(493,450,478,428),
        (481,442,491,454),(474,439,465,410),(464,480,500,531),
        (544,578,546,616),(549,650,526,668),(517,719,480,737),
        (463,749,457,757),(459,750,466,741),(433,743,431,711),
        (436,742,468,727),(438,715,458,682),(465,672,478,668),
        (450,687,462,708),(468,714,477,714),(488,694,491,654),
        (483,634,484,600),(480,587),(441,566,448,453),(440,411))
    right = trace((765,355),(816,355),(818,436,810,470),
        (817,565,780,593),(777,599),(781,632,770,653),
        (773,697,786,714),(811,710,798,682),(794,674,785,668),
        (816,679,810,709),(806,722,795,727),(826,743,831,710),
        (831,744,797,741),(803,748,805,757),(785,737),
        (746,719,737,668),(715,653,718,618),(719,582,761,532),
        (789,488,792,415),(788,444,771,459),(780,446,782,433),
        (764,459,743,466),(761,454,769,425),(744,441,717,449),
        (734,441,746,420),(734,431,720,434),(751,421,759,380),
        (765,360))
    # Negative space between the flyaways and the main curls.
    gaps = [
        trace((449,485),(448,558,477,581),(464,548,456,537),(453,518,449,485)),
        trace((486,606),(486,636,492,649),(496,627,486,606)),
        trace((519,582),(534,619,528,658),(557,625,519,582)),
        trace((806,498),(808,555,782,585),(795,548,800,540),(804,520,806,498)),
        trace((776,604),(776,630,770,649),(768,622,776,604)),
        trace((746,582),(706,626,735,658),(729,619,746,582))]
    locks = np.maximum(left, right) * (1 - np.maximum.reduce(gaps))
    return fringe, locks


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

def erase_brows(layer, reach=8, hair=False):
    """Interpolate across each painted brow along the local hair direction."""
    # dx/dy at the strand edges. Subpixel sampling keeps edges continuous
    # across the brow instead of switching direction at individual pixels.
    slopes = [(500,0),(511,-0.5),(524,-0.28),(539,-0.53),(561,0.2),
              (577,0.04),(583,0.35),(600,0.42),(668,-0.45),(679,-0.3),
              (685,-0.04),(698,-0.21),(728,0.5),(745,0.63),(769,0.1)]
    out = layer.copy()
    for stroke in BROWS:
        xs, ys, _ = zip(*stroke)
        for x in range(xs[0] - 4, xs[-1] + 5):
            y = np.interp(x, xs, ys)
            k = np.interp(x, *zip(*slopes)) if hair else 0
            if hair:
                top, bottom = int(y - reach), int(y + reach + 1)
            else:
                top, bottom = round(y) - reach - 1, round(y) + reach
            for row in range(top+1, bottom):
                def sample(r):
                    u = x + k * (r - row)
                    a = int(u)
                    return layer[r,a] + (u-a)*(layer[r,a+1] - layer[r,a])
                t = (row-top)/(bottom-top)
                out[row,x] = sample(top)*(1-t) + sample(bottom)*t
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

    # Bows: navy cloth, gold trim and the blue star inside a traced outline.
    bow_shape = np.maximum(polygon(RIBBON), polygon(mirror(RIBBON, 628)))
    cloth = np.maximum(1 - smooth(0.40, 0.56, lum), np.maximum(gold(art), smooth(0.14, 0.24, b - r)))
    bows_m = np.clip(morph(bow_shape, 1) * morph(cloth, 3), 0, 1)

    fringe, locks_m = hair_masks()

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

    # The head ends at the jaw line. The neck belongs to the body alone: a strip of it on
    # the head would slide sideways against the neck below whenever the head tilts.
    skull_m = bald_solid * polygon([(455,105),(815,105),(815,420),(766,437),(742,480),(707,499),
        (682,511),(668,521),(634,539),(600,525),(584,515),(560,500),(526,480),(502,437),(455,420)], 1.0)
    # Blend the crown plate into the source drawing above the first parting.
    # Both overlapping layers sample the same art at the temples.
    source = erase_brows(art, reach=6, hair=True)[..., :3]
    # The lashes belong to the blinking face. Continue the hair underneath
    # their outer corners from the rows just above and below them.
    for x0, x1, slope in [(486, 508, 0.26), (758, 782, -0.26)]:
        for y in range(357, 381):
            xs = np.arange(x0, x1)
            t = (y-356)/25
            above = source[356, xs - round((y-356)*slope)]
            below = source[381, xs + round((381-y)*slope)]
            source[y,xs] = above*(1-t) + below*t
    blend = smooth(211, 240, YY) * smooth(443, 483, XX) * (1 - smooth(784, 818, XX))
    blend = np.maximum(blend, smooth(325, 355, YY))
    cap_colors = cap_rgb + blend[..., None] * (source - cap_rgb)
    cap_m = cap_solid + blend * (np.maximum(fringe, locks_m) - cap_solid)
    cap_m *= 1 - smooth(396, 418, YY)
    locks_m *= smooth(366, 390, YY)
    skull_rgb = plate
    lilac_hair = smooth(-0.03, 0.01, b - r) * smooth(0.45, 0.55, lum)
    tight = np.maximum(polygon(SLEEVE_L), polygon(SLEEVE_R))
    # Wisps beside a sleeve are hair, not sleeve: hand them back to the back hair.
    beside = lilac_hair * (1 - morph(tight, 2)) * (1 - morph(body_m, 2))
    sleeves_m = sleeves_m * (1 - np.clip(beside, 0, 1))

    A = art[..., 3]
    stack = Stack(art)
    pendants = stack.add(pendant_m)
    earrings = hang(stack.add(earrings_m))
    bows = stack.add(bows_m)
    # Remove warm skin and dark trim sampled along subpixel flyaways.
    locks = stack.add(locks_m)
    locks[355:381, :, :3] = source[355:381]
    edge = (locks_m > 0) & (YY > 570) & ((b - r < -0.01) | (lum < 0.39))
    clean = fill(art[..., :3], (locks_m > 0.6) & ~edge)
    locks[edge, :3] = clean[edge] * 0.86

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
    arm_rgb = plate
    under_pendant = np.clip(blur(morph(pendant_m, 5), 1.0), 0, 1)
    arm_rgb = arm_rgb * (1 - under_pendant[..., None]) + fill(arm_rgb, (1 - morph(pendant_m, 7)) * (arms_m > 0.98)) * under_pendant[..., None]
    # Torso: the whole plate, original pixels where nothing lies over them.
    body_alpha = torso_solid * smooth(440, 460, YY)
    body_rgb = torso_rgb
    charm_area = np.clip(blur(morph(charm_m, 4), 1.0), 0, 1)
    body_rgb = body_rgb * (1 - charm_area[..., None]) + fill(body_rgb, (1 - morph(charm_m, 7)) * (body_alpha > 0.98)) * charm_area[..., None]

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
    tail_rgb = rgb
    # The loops above the bows are only in the original.
    loops = A * (1 - stack.U) * smooth(-0.04, 0.01, b - r) * (1 - smooth(190, 230, YY)) * (np.abs(XX - 634) > 95) * smooth(0.45, 0.55, lum)
    extra = (loops > tails_m)[..., None]
    hair = np.dstack([tail_rgb * ~extra + art[..., :3] * extra, np.maximum(tails_m, loops)]).astype(np.float32)

    # Inner hair behind head and neck; its lower end stays behind the shoulders.
    curtain_m = trace((434,300),(817,300),(809,540,853,691),
                      (407,691),(447,540,434,300))
    # Use only shadow hair as donors, even where an earring or a moving
    # curl hides it. Keep the backing continuous down past the shoulders.
    seen = (curtain_m > 0.99) & (YY > 445) & (YY < 628) & (A > 0.98)
    seen &= (b - r > 0.12) & (lum > 0.48) & (lum < 0.81)
    seen &= morph(np.maximum(locks_m, earrings_m), 4) < 0.01
    seen &= (np.abs(XX - 634) > 62) & (np.abs(XX - 634) < 190)
    colors = fill(art[..., :3], morph(seen, -2))
    colors = np.stack([blur(c, 1.6) for c in colors.transpose(2, 0, 1)], axis=-1)
    # Carry the vertical shading up behind the ears where no donor is visible.
    sample_y = np.clip(540 + (YY - 450)*0.28, 510, 572).astype(int)
    mix = (1 - smooth(459, 553, YY))[..., None]
    colors += mix * (colors[sample_y, XX.astype(int)] - colors)
    curtain = np.dstack([colors, curtain_m]).astype(np.float32)

    layers = [("hair", hair), ("curtain", curtain), ("body", body), ("sleeves", sleeves), ("skull", skull),
              ("brows", brows), ("cap", cap), ("locks", locks), ("bows", bows), ("earrings", earrings), ("pendants", pendants)]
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
