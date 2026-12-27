#!/usr/bin/env python3
"""Cuts character/hoodie/avatar.png into body, forearms, glasses and laptop."""
import pathlib
from layerlib import *

ROOT = pathlib.Path(__file__).resolve().parents[1]
OUT = ROOT / "character/hoodie-layered"

FRAME = [(329,561),(398,558),(502,563),(598,576),(607,584),(608,609),(658,609),(658,582),(679,572),
    (752,565),(848,559),(929,561),(928,603),(910,607),(902,657),(889,722),(868,749),(791,757),(725,753),
    (687,738),(668,703),(652,649),(629,640),(608,643),(595,703),(579,730),(548,749),(502,757),(425,751),
    (387,740),(360,703),(347,626),(341,603),(329,601)]
LENS_L = [(370,597),(387,584),(464,582),(579,597),(587,615),(585,665),(575,711),(548,736),(483,745),
    (418,738),(387,718),(373,676)]
LENS_R = [(677,607),(695,595),(772,582),(868,584),(889,597),(887,645),(875,711),(848,738),(779,745),
    (725,738),(695,711),(681,665)]

def main():
    OUT.mkdir(parents=True, exist_ok=True)
    art = load(ROOT / "character/hoodie/avatar.png")
    r, g, b, A = art[..., 0], art[..., 1], art[..., 2], art[..., 3]
    lum = 0.2126 * r + 0.7152 * g + 0.0722 * b

    # Same outline as the original shader's foreground mask.
    side = 269.0 - 0.039 * np.clip(YY - 990.0, 0.0, 225.0)
    outside = np.abs(XX - 627.0) - side
    laptop_m = smooth(955, 958, YY) * (1 - smooth(2, 6, outside))

    lenses = np.maximum(polygon(LENS_L), polygon(LENS_R))
    glasses_m = np.clip(morph(polygon(FRAME), 2) - morph(lenses, -5), 0, 1)

    stack = Stack(art)
    laptop = stack.add(laptop_m)
    glasses = stack.add(glasses_m)

    # Forearms: everything beside the laptop, continued a little behind it.
    beside = smooth(968, 1012, YY) * (np.abs(XX - 627) > 200)
    arms_mask = np.clip(beside * (1 - laptop_m) + beside * laptop_m * morph(((beside > 0.5) & (laptop_m < 0.5) & (A > 0.5)).astype(np.float32), 34) * (1 - smooth(1208, 1220, YY)), 0, 1)
    arms = stack.add(arms_mask, laptop_m * (arms_mask > 0.5),
                     ((lum < 0.45) * (laptop_m < 0.01) * (beside > 0.9)).astype(np.float32))

    # Body: dark hoodie continues behind the moving forearms, never up to their outline.
    deep = blur(morph((A > 0.5).astype(np.float32), -24), 3)
    zone = smooth(985, 1035, YY) * (np.abs(XX - 627) > 200)
    body_mask = 1 - zone * (1 - deep)
    cloth = ((lum < 0.16) & (laptop_m < 0.01) & (glasses_m < 0.01) & (YY > 930)).astype(np.float32)
    face = (1 - np.clip(morph(glasses_m, 5), 0, 1)) * (lum > 0.5) * (r - b > 0.12) * (YY < 800)
    under_frame = morph(glasses_m, 3) * (YY < 800)
    holes = np.clip(under_frame + zone * deep * (arms[..., 3] > 0.9), 0, 1)
    body = stack.add(body_mask, holes, np.clip(face + cloth, 0, 1),
                     fills=[(blur((YY > 940).astype(np.float32), 8), cloth)])

    layers = [("body", body), ("arms", arms), ("glasses", glasses), ("laptop", laptop)]
    for name, data in layers:
        save(OUT / f"{name}.png", data)
    result, diff = check_rest(art, [d for _, d in layers], "hoodie")
    save(OUT / "avatar.png", art)
    if (OUT / "character.json").exists():
        write_bounds(OUT / "character.json")
    return result, diff

if __name__ == "__main__":
    main()
