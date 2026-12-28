#!/usr/bin/env python3
"""Cuts the plates of Mina into the rig layers. Art space 1254 x 1254.

character.json and avatar.wgsl of Mina are edited by hand; this script only
rewrites the layer images and their bounds."""
import pathlib
import numpy as np
from PIL import Image, ImageDraw
from layerlib import *

OUT = pathlib.Path(__file__).resolve().parents[1] / "character/mina-layered"
AXIS = 627
CY = 554  # framing: uv = (art - (627, 554)) / 1400 + 0.5, thighs reach the bottom edge


def plate(name):
    """RGB and soft matte of a plate on pure green, green spill removed."""
    rgb = np.asarray(Image.open(OUT / "plates" / f"{name}.jpg").convert("RGB")
                     .resize((SIZE, SIZE), Image.LANCZOS), np.float32) / 255
    other = np.maximum(rgb[..., 0], rgb[..., 2])
    excess = rgb[..., 1] - other
    matte = np.clip((0.75 - excess) / 0.65, 0, 1)
    matte = smooth(0.2, 1.0, matte)
    # Edge pixels are mixed with the green screen: unmix them and keep green neutral.
    rgb = rgb.copy()
    edge = (morph((matte > 0.98).astype(np.float32), -4) < 0.5) & (matte > 0)
    a = np.maximum(matte, 0.5)[..., None]
    unmixed = np.clip((rgb - (1 - a) * np.array([0, 1, 0], np.float32)) / a, 0, 1)
    rgb[edge] = unmixed[edge]
    neutral = (rgb[..., 0] + rgb[..., 2]) / 2
    rgb[..., 1] = np.where(edge, np.minimum(rgb[..., 1], neutral + 0.01),
                           np.where(excess > 0.02, other, rgb[..., 1]))
    return rgb, matte


def neutral_green(rgb, where=None):
    """Hair is brown: green never exceeds the red/blue average."""
    out = rgb.copy()
    g = np.minimum(out[..., 1], (out[..., 0] + out[..., 2]) / 2 + 0.005)
    out[..., 1] = g if where is None else np.where(where, g, out[..., 1])
    return out


def rgba(rgb, alpha):
    return np.dstack([rgb, np.clip(alpha, 0, 1)]).astype(np.float32)


def soft_ellipse(cx, cy, rx, ry, soft):
    d = np.hypot((XX - cx) / rx, (YY - cy) / ry)
    return 1 - smooth(1 - soft, 1 + soft, d)


def face_layers(skull):
    """Use a clean skin base for all three eye states, keeping the approved lips."""
    face = skull.copy()
    rgb = face[..., :3]
    ref = np.asarray(Image.open(OUT / "plates" / "approved.png").convert("RGB")
                     .resize((SIZE, SIZE), Image.LANCZOS), np.float32) / 255
    lips = soft_ellipse(627, 345, 37, 19, 0.16)
    ring = (soft_ellipse(627, 345, 43, 24, 0.02) > 0.5) & (lips < 0.01) & (ref[..., 0] > 0.8) & (rgb[..., 0] > 0.8)
    shift = np.median(rgb[ring] - ref[ring], axis=0)
    rgb += lips[..., None] * (np.clip(ref + shift, 0, 1) - rgb)

    # Follow the cheek outline when interpolating past the long old wings.
    for y in range(238, 299):
        t = (y-238)/61
        x = np.arange(518, 734)
        lower = np.rint(626 + (x-626)*0.78).astype(int)
        skin = rgb[238,x]*(1-t) + rgb[299,lower]*t
        fade = smooth(238,246,y)*(1-smooth(285,299,y))
        w = fade*(1-smooth(99,106,np.abs(x-626)-(y-265)*-0.31))
        rgb[y,x] += w[:,None]*(skin-rgb[y,x])

    nose = Image.open(OUT / "plates/soft_nose.png").convert("RGB")
    nose = np.asarray(nose.resize((34,36), Image.LANCZOS),np.float32)/255
    nose_skin = np.median(nose[:, :3], axis=(0,1))
    region = np.s_[295:331,610:644]
    base = rgb[region]
    clean = 0.5*(rgb[295:331,599:600]+rgb[295:331,654:655])
    base += soft_ellipse(627,313,15,17,0.22)[region][...,None]*(clean+nose-nose_skin-base)

    # Overhead key light: keep the tip bright and cast a short warm shadow below.
    shadow = np.exp(-((XX[region]-626.5)/7.6)**2 - ((YY[region]-318)/3.7)**2)
    base -= shadow[...,None]*np.array([0.041,0.089,0.077],np.float32)

    clean = rgb.copy()
    # New frontal eye sheet. Register both iris centres at the same scale,
    # leaving out the separate crease above the lids. Keep the two highlights
    # in the same lighting direction without mirroring any part of the iris.
    sheet = Image.open(OUT / "plates/soft_eye.png").convert("RGB")
    for x, origin in ((576,414),(676,1122)):
        eye = sheet.crop((origin-360,352,origin+360,688)).resize((96,45), Image.LANCZOS)
        eye = np.asarray(eye,np.float32)/255
        region = np.s_[249:294,x-48:x+48]
        target = rgb[region]
        peach = np.median(eye[-2:],axis=(0,1))
        # Match only the background, retaining the whites and fine lashes.
        ink = smooth(0.008,0.11,np.max(np.abs(eye-peach),axis=2))
        # The outer ends of the high crease dip into the crop.
        row,col = np.mgrid[:45,:96]
        ink *= row >= 2 + np.maximum(0, (np.abs(col-47.5)-18)*0.22)
        target += ink[...,None]*(eye-target)

    return face, [lids_layer(name, clean) for name in ("half", "closed")]


def cool_eyes(part, iris=17):
    """Takes the red out of liner, lashes and shadow around the eyes; irises stay warm."""
    out = part.copy()
    rgb = out[..., :3]
    luma = np.array([0.2126, 0.7152, 0.0722], np.float32)
    zone = np.clip(soft_ellipse(570, 266, 62, 36, 0.3) + soft_ellipse(683, 266, 62, 36, 0.3), 0, 1)
    if iris:
        low = 271 if iris > 14 else 276
        zone = zone * (1 - np.clip(soft_ellipse(576, low, iris, iris, 0.15) + soft_ellipse(677, low, iris, iris, 0.15), 0, 1))
    lum = (rgb @ luma)[..., None]
    # Tinted skin goes back towards the plain skin tone of the same brightness.
    skin = np.array((0.996, 0.882, 0.824), np.float32)
    plain = skin * lum / (skin @ luma)
    tint = smooth(0.12, 0.24, rgb[..., 0] - rgb[..., 1])[..., None] * smooth(0.45, 0.7, lum)
    toned = rgb + (np.clip(plain, 0, 1) - rgb) * tint * 0.42
    # Dark strokes turn from reddish to a calm, nearly neutral brown.
    dark = 1 - smooth(0.3, 0.6, lum)
    toned = toned + (lum + (toned - lum) * 0.4 - toned) * dark
    rgb += (toned - rgb) * zone[..., None]
    return out


def hair_shadow(hair, head):
    """What the hair casts on the face under light from the front above: crisp right at the
    strands, softer further out. It falls down and a little towards the middle of the face."""
    def cast(dy, dx):
        a = np.roll(hair, dy, axis=0)
        return np.where(XX > AXIS, np.roll(a, -dx, axis=1), np.roll(a, dx, axis=1))
    near = blur(cast(8, 4), 1.3)
    far = blur(cast(18, 9), 6.0)
    a = np.clip(near * 0.7 + far * 0.55, 0, 1) * head * 0.46
    tone = np.ones((SIZE, SIZE, 3), np.float32) * np.array((0.40, 0.22, 0.22), np.float32)
    return rgba(tone, a)


def brows_layer(bare):
    """The brows are what the plate with brows adds to the plate without them."""
    rgb, _ = plate("brows")
    luma = np.array([0.2126, 0.7152, 0.0722], np.float32)
    zone = np.clip(soft_ellipse(570, 230, 50, 19, 0.15) + soft_ellipse(684, 230, 50, 19, 0.15), 0, 1)
    dark = bare @ luma - rgb @ luma
    a = np.clip((dark - 0.04) / 0.36, 0, 1) * zone
    color = np.where(a[..., None] > 0.05, (rgb - (1 - a[..., None]) * bare) / np.maximum(a, 0.05)[..., None], rgb)
    # Where the fringe crosses them they only show through it.
    # Charcoal rather than brown. The fringe covers them: they lie on the layer below it.
    grey = (color @ luma)[..., None]
    color = (color * 0.2 + grey * 0.8) * 0.78
    return rgba(np.clip(color, 0, 1), np.clip(a * 1.15, 0, 1))


def lids_layer(name, skin):
    """Shorten the outer wings and keep baked-in hair above the lid off the rig."""
    rgb, _ = plate(name)
    out = skin.copy()
    mask = np.zeros_like(XX)
    for x, sign in ((576,-1),(676,1)):
        mask = np.maximum(mask,soft_ellipse(x+sign*3,271,48,31,0.1))
        area = np.s_[245:302,x-44:x+45]
        dx = sign*(XX[area]-x)
        y = YY[area]
        u = x + sign*(dx*1.12 + smooth(8,41,dx)*4)
        v = y - 4*smooth(8,41,dx)
        ix, iy = u.astype(int), v.astype(int)
        a,b = (u-ix)[...,None], (v-iy)[...,None]
        sample = ((1-a)*rgb[iy,ix]+a*rgb[iy,ix+1])*(1-b) + ((1-a)*rgb[iy+1,ix]+a*rgb[iy+1,ix+1])*b
        w = smooth(255,266,v)*(1-smooth(287,295,v))*smooth(-35,-29,dx)*(1-smooth(39,42,dx))
        # Clip along the lash, before the temple hair on the source plates.
        if name == "half":
            w *= 1-smooth(24,30,dx)*smooth(31,40,dx+1.6*np.abs(v-268))
        else:
            w *= 1-smooth(37,39,dx+0.65*np.maximum(v-272,0)+0.6*np.maximum(272-v,0))
        out[area] += w[...,None]*(sample-out[area])
    if name == "half":
        # Match the separate blink plate to the muted brown open irises.
        for cx in (576, 676):
            area = np.s_[271:284,cx-15:cx+15]
            iris = out[area]
            weight = soft_ellipse(cx, 272, 13, 11, 0.12)[area]
            weight *= smooth(0.10, 0.26, iris[...,0]-iris[...,1])
            luma = iris @ np.array([0.2126,0.7152,0.0722],np.float32)
            iris += weight[...,None]*(0.83*(0.66*iris+0.34*luma[...,None])-iris)
    return cool_eyes(rgba(out, mask), 13 if name=="half" else 0)


def hoop(cx, cy, rx, ry):
    """A complete silver hoop, 4x supersampled."""
    def ring(width, grow, color):
        big = Image.new("L", (SIZE * 4, SIZE * 4), 0)
        ImageDraw.Draw(big).ellipse([(cx - rx - grow) * 4, (cy - ry - grow) * 4, (cx + rx + grow) * 4,
                                     (cy + ry + grow) * 4], outline=255, width=int(width * 4))
        a = np.asarray(big.resize((SIZE, SIZE), Image.LANCZOS), np.float32) / 255
        return rgba(np.ones((SIZE, SIZE, 3), np.float32) * np.array(color, np.float32) / 255, a)
    body = over(ring(3.2, 0, (214, 214, 222)), ring(5.2, 1, (78, 70, 76)))
    return over(ring(1.1, -0.6, (250, 250, 255)), body)


def chain(x, y0, links=3, step=4.3):
    """A stud pinned at (x, y0) and a short chain below it, 4x supersampled."""
    big = Image.new("RGBA", (SIZE * 4, SIZE * 4), (0, 0, 0, 0))
    d = ImageDraw.Draw(big)
    box = lambda cx, cy, rx, ry: [(cx - rx) * 4, (cy - ry) * 4, (cx + rx) * 4, (cy + ry) * 4]
    for i in range(links):
        cy = y0 + 3.5 + i * step
        rx = 2.6 if i % 2 == 0 else 1.5
        d.ellipse(box(x, cy, rx + 0.8, 3.9), outline=(78, 70, 76, 255), width=11)
        d.ellipse(box(x, cy, rx + 0.2, 3.3), outline=(222, 222, 230, 255), width=5)
    d.ellipse(box(x, y0, 3.6, 3.6), fill=(78, 70, 76, 255))
    d.ellipse(box(x, y0, 2.6, 2.6), fill=(222, 222, 230, 255))
    d.ellipse(box(x - 0.8, y0 - 0.8, 1.0, 1.0), fill=(255, 255, 255, 255))
    return np.asarray(big.resize((SIZE, SIZE), Image.LANCZOS), np.float32) / 255


def match_collar(torso):
    """Blend the standing collar into the original top along its curved seam."""
    rgb = torso[..., :3]
    distance = np.abs(XX - AXIS)
    seam = 466 - 0.0013 * distance**2
    panel = (1 - smooth(seam - 5, seam + 8, YY)) * (1 - smooth(94, 122, distance))
    # Protect the neck, piping and knotted closure. The chain is a separate layer.
    value = rgb.max(axis=2) * 255
    cloth = smooth(12, 34, value) * (1 - smooth(48, 69, value))
    rgb += (panel * cloth)[..., None] * np.array([16, 14, 12], np.float32) / 255


def main():
    front = load(OUT / "plates/front.png")[..., :3]
    body_rgb, body_a = plate("body")
    arm_rgb, arm_a = plate("arms")
    bald_rgb, bald_a = plate("bald")

    # Arms from the complete plate: full limbs, plus the jacket back as its own part.
    full_rgb, full_a = plate("arms_full")
    full_lum = full_rgb @ np.array([0.2126, 0.7152, 0.0722], np.float32)
    back_shape = polygon([(478, 648), (776, 648), (812, 720), (826, 900), (840, 1040),
                          (416, 1040), (428, 900), (444, 720)], 1.0)
    dark = 1 - smooth(0.30, 0.42, full_lum)
    jacket_back = rgba(full_rgb, full_a * back_shape * dark)
    # The arms end where the visible jacket ends in the reference; only skin and the
    # shoulder region reach further in.
    _, seen_a = plate("arms")
    skin = (full_lum > 0.5).astype(np.float32)
    keep = np.maximum.reduce([morph((seen_a > 0.5).astype(np.float32), 3), morph(skin, 2), (YY < 640).astype(np.float32)])
    arm_a = full_a * blur(keep, 0.7)
    zl = np.interp(YY, [1040, 1095, 1120, 1150, 1180], [409, 403, 401, 399, 397]) + 2.5
    zr = np.interp(YY, [1040, 1095, 1120, 1150, 1180], [841, 846, 849.5, 851, 853]) - 2.5
    band_y = (YY > 1070) & (YY < 1192)
    arm_a = arm_a * ~(band_y & (((XX > zl) & (XX < AXIS)) | ((XX < zr) & (XX > AXIS))))
    # Hands: everything below the cuffs, with the wrist continued up under the cuff.
    cuff_l = np.interp(XX, [240, 273, 325, 345], [1064, 1077, 1096, 1099])
    cuff_r = np.interp(XX, [900, 928, 979, 1012], [1098, 1093, 1076, 1068])
    below_l = polygon([(150, 1064), (273, 1077), (325, 1096), (346, 1099), (352, 1254), (150, 1254)], 0.6)
    below_r = polygon([(903, 1098), (928, 1093), (979, 1076), (1100, 1052), (1100, 1254), (897, 1254)], 0.6)
    # plates/wrist_*.png: the two wrists painted without the jacket (230 px crops). At rest
    # everything outside the cuff is the reference itself; only what the cuff hides is new.
    hands, cuffs = [], []
    for name, left, below, cuff in (("wrist_l", 230, below_l, cuff_l), ("wrist_r", 800, below_r, cuff_r)):
        crop = Image.open(OUT / "plates" / f"{name}.png").convert("RGB").resize((230, 230), Image.LANCZOS)
        bare = np.zeros((SIZE, SIZE, 3), np.float32)
        bare[..., 1] = 1
        bare[980:1210, left:left + 230] = np.asarray(crop, np.float32) / 255
        green = np.clip((bare[..., 1] - np.maximum(bare[..., 0], bare[..., 2]) - 0.15) * 3, 0, 1)
        bare[..., 1] = np.where(green < 0.5, np.minimum(bare[..., 1], np.maximum(bare[..., 0], bare[..., 2])), bare[..., 1])
        # The hand's side of the jacket: the crop also holds shorts and thigh.
        own = (XX < 356) if left < AXIS else (XX > 896)
        inside = own & (YY < 1208) & (XX >= left + 2) & (XX < left + 228)
        jacket = ((full_lum < 0.24) & (np.abs(full_rgb - bare).max(axis=2) > 0.22) & inside
                  & (YY < cuff + 16) & (YY > cuff - 40)).astype(np.float32)
        jacket = morph(morph(jacket, -1), 2)
        cuffs.append(jacket)
        # Along and above the cuff edge the hand is the painted wrist, silhouette included.
        near = YY < cuff + 14
        painted = (1 - green) * inside * (YY > cuff - 34)
        shown = full_a * below * (1 - jacket)
        covered = np.maximum((near & ((below < 0.99) | (shown < 0.5))).astype(np.float32), jacket)
        rgb = full_rgb * (1 - covered[..., None]) + bare * covered[..., None]
        rgb[..., 1] = np.minimum(rgb[..., 1], np.maximum(rgb[..., 0], rgb[..., 2]) + 0.02)
        alpha = np.where(near, np.maximum(painted, shown), full_a * below)
        if left < AXIS:
            # The painted left wrist is wider than the one the cuff was drawn around, so it
            # takes over completely and fades into the reference on plain skin below.
            own_w = np.maximum(1 - smooth(14.0, 34.0, YY - cuff), jacket)
            rgb = full_rgb * (1 - own_w[..., None]) + bare * own_w[..., None]
            alpha = painted * own_w + full_a * below * (1 - own_w)
        hands.append(np.dstack([rgb, alpha]).astype(np.float32))
    wrist_cloth = np.clip(cuffs[0] + cuffs[1], 0, 1)
    arm_a = arm_a * (1 - np.clip(below_l + below_r, 0, 1) * (1 - wrist_cloth))
    arm_a = np.maximum(arm_a, full_a * wrist_cloth)
    hands[1][1135:1175, 895:904, 3] = 0
    # A stray piece of hand outline under the left cuff.
    arm_a[1097:1140, 312:329] = 0
    # What the reference shows at the cuff corners and neither sleeve nor hand draws.
    front_rgb, front_a = plate("front")
    for hand, cuff, side in zip(hands[1:], (cuff_r,), (1,)):
        gap = ((front_a > 0.5) & (arm_a < 0.6) & (hand[..., 3] < 0.6) & (YY > cuff - 16) & (YY < cuff + 16)
               & (((XX > 262) & (XX < 344)) if side < 0 else ((XX > 906) & (XX < 992))))
        hand[gap, :3] = front_rgb[gap]
        hand[gap, 3] = front_a[gap]

    # Torso: the body without the upper-arm stumps the plate kept, continued behind the belt.
    # Only neck, shoulder line and trunk: the upper arms belong to the arm layers behind.
    torso_shape = polygon([(575, 370), (680, 370), (700, 428), (744, 446), (746, 500), (764, 556),
        (796, 606), (798, 662), (770, 722), (752, 770), (778, 840), (826, 930), (840, 980),
        (414, 980), (428, 930), (476, 840), (502, 770), (484, 722), (456, 662), (458, 606),
        (490, 556), (508, 500), (510, 446), (554, 428)], 1.0)
    belt_top = np.interp(XX, [400, 457, 527, 627, 727, 794, 860], [893, 901, 925, 935, 921, 900, 892])
    torso = rgba(body_rgb, body_a * torso_shape * (1 - smooth(belt_top + 1.0, belt_top + 4.0, YY)))
    warm = (body_rgb[..., 0] > 0.6) & (body_rgb[..., 0] - body_rgb[..., 2] > 0.04)
    sliver = warm & (np.abs(XX - AXIS) > 140) & (YY > 560) & (YY < 730)
    torso[..., 3] *= 1 - blur(morph(sliver.astype(np.float32), 1), 0.8)
    # The neck continues up behind the head, so a tilted jaw never uncovers its end.
    for y in range(336, 379):
        torso[y, 560:695] = torso[380, 560:695]
    # Hips: belt, shorts and thighs, in front of the belly.
    hips = rgba(body_rgb, body_a * smooth(belt_top - 48.0, belt_top - 40.0, YY))

    # The head ends at the jaw line. The neck belongs to the torso alone: a strip of it on
    # the head would slide sideways against the neck below whenever the head tilts.
    skull_m = bald_a * polygon([(440, 30), (815, 30), (815, 330), (742, 318), (722, 328), (695, 345),
        (671, 369), (647, 385), (627, 394), (604, 383), (583, 370), (565, 355), (533, 332), (512, 318), (440, 330)], 1.0)
    skull = rgba(bald_rgb, skull_m)

    # The hoops hang on their own layer.
    hoop_box = lambda x0, y0, x1, y1: ((XX >= x0) & (XX <= x1) & (YY >= y0) & (YY <= y1)).astype(np.float32)
    boxes = np.clip(hoop_box(524, 308, 553, 356) + hoop_box(702, 308, 736, 356), 0, 1)
    flum = front @ np.array([0.2126, 0.7152, 0.0722], np.float32)
    silver = smooth(0.42, 0.55, flum) * (1 - smooth(0.09, 0.15, front[..., 0] - front[..., 2]))
    hoops_m = np.clip(morph(silver, 2) * boxes, 0, 1)
    wig_rgb, wig_a = plate("fronthair")
    cap = rgba(wig_rgb, wig_a * (1 - smooth(428, 440, YY)) * (1 - (np.abs(XX - AXIS) < 70) * (YY > 394)))
    left = rgba(front, hoops_m * (XX < AXIS))
    earrings = over(over(chain(720, 310), hoop(720, 343, 11, 20)), left)

    # Necklace: what the front picture has and the body plate lacks.
    zone = polygon([(550, 420), (574, 416), (600, 470), (627, 492), (655, 470), (682, 416), (704, 422),
        (670, 490), (642, 505), (646, 548), (610, 548), (612, 505), (584, 490)], 1.0)
    changed = smooth(0.06, 0.14, blur(np.abs(front - body_rgb).max(axis=-1), 0.6))
    pendant = rgba(front, morph(changed, 1) * zone)

    # Hair: wherever the reference shows hair, its own pixels are used on every depth, so
    # the layers agree at rest. The mane plate only fills what was hidden.
    green = front[..., 1] - np.maximum(front[..., 0], front[..., 2])
    fg = smooth(0.2, 1.0, np.clip((0.75 - green) / 0.65, 0, 1))
    brown = (1 - smooth(0.50, 0.60, flum)) * smooth(0.012, 0.030, front[..., 0] - front[..., 2])
    brown *= smooth(-0.004, 0.012, front[..., 0] - front[..., 1])
    core_hair = morph(morph((brown * (fg > 0.5) > 0.5).astype(np.float32), -1), 1)
    outline = ((morph(core_hair, 3) > 0.5) & (flum < 0.33) & (np.abs(front[..., 0] - front[..., 2]) > 0.006)
               | (morph(core_hair, 2) > 0.5) & (green > 0.05))
    hair_o = np.clip(np.maximum(core_hair, outline.astype(np.float32)), 0, 1) * (YY < 800)
    # Face, neck and belongings on the upper body are not hair.
    hair_o *= 1 - polygon([(548, 250), (706, 250), (722, 320), (690, 372), (674, 392), (674, 440),
                           (627, 480), (580, 440), (580, 392), (562, 372), (532, 320)], 2.0)
    ring_zone = ellipse(720, 333, 18, 28, 1.0)
    hair_o *= 1 - ring_zone
    cap[..., 3] *= 1 - ring_zone
    hair_rgb = neutral_green(front)
    hair_a = hair_o * fg

    # Same hair color as the layers behind.
    shared = (wig_a > 0.95) & (hair_a > 0.95)
    tinted = np.clip(wig_rgb * np.median(front[shared], axis=0) / np.median(wig_rgb[shared], axis=0), 0, 1)
    silver = smooth(0.55, 0.7, wig_rgb @ np.array([0.2126, 0.7152, 0.0722], np.float32))[..., None]
    wig_rgb = tinted * (1 - silver) + wig_rgb * silver
    # No green screen left in the strand edges.
    wig_rgb[..., 1] = np.minimum(wig_rgb[..., 1], np.maximum(wig_rgb[..., 0], wig_rgb[..., 2]) * (1 - silver[..., 0]) + wig_rgb[..., 1] * silver[..., 0])
    cap = rgba(wig_rgb, cap[..., 3])

    srgb, sa = plate("strand")
    strand_zone = morph((sa > 0.3).astype(np.float32), 4) * smooth(215, 285, YY)
    # The strand keeps the clean matte of its own plate, colored by the reference where it shows.
    use_front = blur(hair_o * (sa > 0.8), 0.8)[..., None]
    strand = rgba(neutral_green(srgb) * (1 - use_front) + hair_rgb * use_front, sa * smooth(215, 285, YY))

    mane_rgb, mane_a = plate("mane")
    both = (hair_a > 0.95) & (mane_a > 0.95) & (strand_zone < 0.5)
    gain = np.median(front[both], axis=0) / np.maximum(np.median(mane_rgb[both], axis=0), 1e-3)
    mane_rgb = neutral_green(np.clip(mane_rgb * gain, 0, 1))
    hidden = morph(((fg > 0.5) & ((hair_o < 0.5) | (strand_zone > 0.3))).astype(np.float32), 9)
    mane_rgb = np.where((mane_a > 0.9)[..., None], mane_rgb, fill(mane_rgb, (mane_a > 0.9).astype(np.float32)))
    near = morph(((fg > 0.5) & (hair_o < 0.5)).astype(np.float32), 8)
    use_o = blur(hair_o * (1 - strand_zone) * (1 - near * (YY > 400)), 5.0) * np.clip(hair_o * 2, 0, 1)
    use_o = np.where(mane_a > 0.3, use_o, hair_o)
    back_rgb = mane_rgb * (1 - use_o[..., None]) + hair_rgb * use_o[..., None]
    back_a = np.maximum(hair_a * (1 - strand_zone), mane_a * np.clip(blur(hidden, 2.0), 0, 1) * (fg > 0.02))
    left = rgba(back_rgb, back_a * (XX < AXIS + 42))
    right = rgba(back_rgb, back_a * (XX > AXIS - 42))
    # A calm middle depth behind head and shoulders hides the motion of the halves there.
    mid_shape = blur(polygon([(440, 40), (814, 40), (800, 400), (760, 470), (494, 470), (454, 400)]), 26)
    mid = rgba(back_rgb, back_a * mid_shape)

    # Front hair: the cap over the head, continued downwards with the reference's own
    # strands, which dissolve softly into the hair behind.
    front_a = cap[..., 3].copy()
    front_a *= 1 - smooth(340, 440, YY)
    # Never over the shoulders: beside them the same pixels live on the layers behind.
    front_a *= 1 - smooth(108, 134, np.abs(XX - AXIS)) * smooth(385, 420, YY)
    front_a *= 1 - (1 - smooth(85, 105, np.abs(XX - AXIS))) * smooth(322, 356, YY)
    # Beside the head the lock has its own layer; over the head the wig stays, so no ear shows.
    front_a *= 1 - np.clip(strand_zone, 0, 1) * smooth(225, 290, YY) * (1 - skull[..., 3])
    cap = rgba(cap[..., :3], front_a)

    arm_l = rgba(full_rgb, arm_a * (XX < AXIS))
    arm_r = rgba(full_rgb, arm_a * (XX >= AXIS))
    # The jacket hangs in front of the body, the bare shoulder reaches in behind it: the cloth
    # of the arms is repeated on a layer above the torso.
    lum = full_rgb @ np.array([0.2126, 0.7152, 0.0722], np.float32)
    bare = ((lum > 0.5) & (full_rgb[..., 0] - full_rgb[..., 2] > 0.06)).astype(np.float32)
    bare = morph(morph(bare, -1), 2)
    # Only solid cloth: the thin outline of the bare arm stays behind with its arm.
    solid = ((arm_a > 0.5) & (bare < 0.5)).astype(np.float32)
    solid = morph(morph(solid, -3), 3)
    cloth = (1 - blur(bare, 0.7)) * blur(solid, 0.7)
    sleeve_l, sleeve_r = arm_l.copy(), arm_r.copy()
    sleeve_l[..., 3] *= cloth
    sleeve_r[..., 3] *= cloth

    # The inside of the open jacket lies behind the body and stays put while the sleeves move
    # in front of it. The plate marks where it shows; it continues, unseen at rest, behind the
    # sleeves and down to the hem behind hips and thighs, so a swinging arm uncovers cloth.
    seen = np.asarray(Image.open(OUT / "plates" / "lining.png").convert("L"), np.float32) / 255
    seen = (seen > 0.5).astype(np.float32)
    # Row by row and per side: from the jacket's inner edge to the body as marked, then one
    # continuous sheet, generously wider than what shows and carried down to the hem.
    lining_a = np.zeros((SIZE, SIZE), np.float32)
    inward = np.zeros((SIZE, SIZE), np.float32)  # what lies inward of the jacket's inner edge
    for side in (-1, 1):
        half = seen * ((XX - AXIS) * side > 0)
        rows = np.array([y for y in range(SIZE) if half[y].sum() > 2])
        lo = np.array([np.argmax(half[y] > 0) for y in rows])
        hi = np.array([SIZE - 1 - np.argmax(half[y, ::-1] > 0) for y in rows])
        for y in range(rows.min() - 40, 1168):
            x_lo, x_hi = np.interp(y, rows, lo), np.interp(y, rows, hi)
            outer, body = (x_lo, x_hi) if side < 0 else (x_hi, x_lo)
            # The arm turns about the shoulder and travels furthest at the hem, so the
            # spare cloth behind the jacket grows downwards. At rest the jacket covers it.
            spare = np.interp(y, [960, 1090], [40, 55])
            x0, x1 = sorted((outer + side * spare, body - side * 28))
            if y >= rows.min():
                lining_a[y, int(x0):int(x1)] = 1
            if y <= rows.max() + 4:
                edge = int(outer)
                if side < 0:
                    inward[y, edge:AXIS] = 1
                else:
                    inward[y, AXIS:edge + 1] = 1
    # Never outside the resting figure, and never a ragged edge where it meets background.
    hidden = morph((fg > 0.5).astype(np.float32), -2)
    sheet = morph(morph(lining_a * hidden, -3), 3)
    lining_a = np.maximum(morph(seen, 1), sheet)
    # Colour it from the dark cloth only; edge pixels of denim and skin would streak into it.
    cloth_only = morph(seen, -2) * (front @ np.float32([0.299, 0.587, 0.114]) < 0.2)
    lining = rgba(fill(front, cloth_only), blur(lining_a, 0.7))
    jacket_back = over(lining, jacket_back)
    # Below the elbows nothing may stand outside the resting figure, or it shows as a block.
    # Low down the jacket is narrow. Beyond its inner edge the lining stays well inside the
    # jacket's outline, or an arm swinging inwards would leave it standing beside the jacket.
    leather = (np.maximum(arm_l[..., 3], arm_r[..., 3]) > 0.5).astype(np.float32)
    # ...and unbroken under the zipper edge, or a swinging arm opens a slot beside it.
    allowed = np.maximum.reduce([morph(leather, -14), morph(inward, 18) * leather, inward, morph(seen, 1)])
    jacket_back[..., 3] = np.where(YY > 960, np.minimum(jacket_back[..., 3], blur(allowed, 0.7)), jacket_back[..., 3])
    for part in (arm_l, arm_r, sleeve_l, sleeve_r):
        part[..., 3] *= 1 - blur(np.maximum(inward, morph(seen, 1)), 0.7)

    match_collar(torso)

    face, (half, closed) = face_layers(skull)
    layers = [("hair_l", left), ("hair_r", right), ("hair_mid", mid), ("jacket_back", jacket_back),
              ("hips", hips), ("hand_l", hands[0]), ("hand_r", hands[1]), ("arm_l", arm_l), ("arm_r", arm_r),
              ("torso", torso), ("sleeve_l", sleeve_l), ("sleeve_r", sleeve_r), ("skull", face), ("cap", cap),
              ("hair_shadow", hair_shadow(np.maximum(cap[..., 3], strand[..., 3]), skull[..., 3])),
              ("lids_half", half), ("lids_closed", closed),
              ("brows", brows_layer(bald_rgb)), ("strand", strand), ("earrings", earrings), ("pendant", pendant)]
    cut = {}
    for name, data in layers:
        cut[name], _ = despeckle(data, 150 if name.startswith("hair") else 30)
        save(OUT / f"{name}.png", cut[name])
    from mina_portrait import pack
    pack(OUT, cut)
    # The composite is the face at rest: no lids, and brows and shadow below the fringe.
    order = [name for name, _ in layers if not name.startswith("lids_") and name not in ("brows", "hair_shadow")]
    order[order.index("cap"):order.index("cap")] = ["brows", "hair_shadow"]
    result = cut[order[0]]
    for name in order[1:]:
        result = over(cut[name], result)
    save(OUT / "avatar.png", result)
    save(OUT / "silhouette.png", result)
    bounds()


def bounds(margin=110):
    """Like layerlib.write_bounds, but for this framing (vertical center 554)."""
    import json
    path = OUT / "character.json"
    if not path.exists():
        return
    data = json.loads(path.read_text())
    for part in data["layers"]:
        ys, xs = np.nonzero(load(OUT / part["image"])[..., 3] > 0.01)
        if part["image"].endswith("_hd.png"):
            span = part["params"][2]
            xs = 627 + (xs / SIZE - 0.5) * span
            ys = 246 + (ys / SIZE - 0.5) * span
        uv = lambda v, c: round(float(np.clip((v - c) / 1400 + 0.5, 0, 1)), 4)
        bottom = 1.0 if ys.max() > 1240 else uv(ys.max() + margin, CY)
        part["bounds"] = [uv(xs.min() - margin, 627), uv(ys.min() - margin, CY),
                          uv(xs.max() + margin, 627), bottom]
    path.write_text(json.dumps(data, indent=2) + "\n")


if __name__ == "__main__":
    main()
