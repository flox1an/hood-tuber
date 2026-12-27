#!/usr/bin/env python3
"""Draws character/red-duck: the front-view duck as SVG, rendered through browser-harness."""
import base64, subprocess, pathlib
out = pathlib.Path(__file__).resolve().parents[1] / "character/red-duck"
INK = "#6d0f22"
def mirror(s):  # draw once on the left, mirror around x=627
    return s + f'<g transform="translate(1254 0) scale(-1 1)">{s}</g>'

wing = f'''<path d="M430 768 C372 778 318 846 302 930 C296 958 318 968 338 950
 C334 982 360 992 382 970 C386 996 418 994 432 966 C462 930 470 850 462 790 Z"
 fill="url(#wing)" stroke="{INK}" stroke-width="15" stroke-linejoin="round"/>
 <path d="M340 944 C356 916 376 900 404 890 M386 964 C398 940 412 926 434 916" fill="none" stroke="{INK}" stroke-width="10" stroke-linecap="round"/>'''

foot = f'''<path d="M545 1070 C500 1076 448 1108 440 1136 C436 1154 456 1160 474 1150 C482 1170 512 1172 528 1154
 C544 1172 576 1166 584 1146 C606 1150 620 1134 612 1112 C602 1084 576 1070 545 1070 Z"
 fill="url(#foot)" stroke="{INK}" stroke-width="14" stroke-linejoin="round"/>'''

eyes = (mirror('<ellipse cx="500" cy="446" rx="50" ry="70" fill="#3a1a24"/><ellipse cx="500" cy="474" rx="36" ry="34" fill="#5d2c38"/>')
    + '<circle cx="518" cy="418" r="17" fill="#fff"/><circle cx="772" cy="418" r="17" fill="#fff"/>')
svg = f'''<svg xmlns="http://www.w3.org/2000/svg" width="1254" height="1254" viewBox="0 0 1254 1254">
<defs>
 <filter id="soft" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="9"/></filter>
 <clipPath id="hc"><path d="M627 164 C802 164 952 282 952 466 C952 640 824 744 627 744 C430 744 302 640 302 466 C302 282 452 164 627 164 Z"/></clipPath>
 <clipPath id="bc"><path d="M482 690 C420 760 390 850 400 930 C414 1040 510 1096 627 1096 C744 1096 840 1040 854 930 C864 850 834 760 772 690 Z"/></clipPath>
 <radialGradient id="head" cx="0.4" cy="0.3" r="0.78"><stop offset="0" stop-color="#ff4358"/><stop offset="0.6" stop-color="#ee1f3b"/><stop offset="1" stop-color="#c31235"/></radialGradient>
 <radialGradient id="body" cx="0.45" cy="0.45" r="0.66"><stop offset="0" stop-color="#f62f47"/><stop offset="1" stop-color="#c01137"/></radialGradient>
 <linearGradient id="wing" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#e01938"/><stop offset="1" stop-color="#ad0d30"/></linearGradient>
 <linearGradient id="bill" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffc533"/><stop offset="1" stop-color="#fb8a0a"/></linearGradient>
 <linearGradient id="foot" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffb321"/><stop offset="1" stop-color="#f37c0b"/></linearGradient>
</defs>
{mirror(foot)}
<!-- body -->
<path d="M482 690 C420 760 390 850 400 930 C414 1040 510 1096 627 1096 C744 1096 840 1040 854 930 C864 850 834 760 772 690 Z" fill="url(#body)" stroke="{INK}" stroke-width="16"/>
<path d="M627 760 C552 760 488 850 488 932 C488 1014 550 1052 627 1052 C704 1052 766 1014 766 932 C766 850 702 760 627 760 Z" fill="#ff6d6c"/>
<g clip-path="url(#bc)" filter="url(#soft)">
 <ellipse cx="627" cy="734" rx="250" ry="58" fill="#7c0526" opacity="0.62"/>
 <path d="M850 800 C884 960 790 1090 627 1096 C760 1064 838 980 826 820 Z" fill="#8d062c" opacity="0.7"/>
 <path d="M430 870 C428 960 468 1030 532 1062" fill="none" stroke="#ff7a80" stroke-width="20" stroke-linecap="round" opacity="0.7"/>
</g>
<ellipse cx="584" cy="838" rx="34" ry="52" transform="rotate(32 584 838)" fill="#ffa29c" opacity="0.85" filter="url(#soft)"/>
{mirror(wing)}
<!-- tuft -->
<path d="M590 178 C556 160 540 128 556 112 C570 100 584 118 600 130 C588 98 592 66 614 62 C636 60 634 94 638 112 C650 84 676 68 692 82 C708 100 678 118 664 134 C690 122 716 126 716 146 C714 168 686 170 666 180 Z" fill="#d8173a" stroke="{INK}" stroke-width="14" stroke-linejoin="round"/>
<!-- head -->
<path d="M627 164 C802 164 952 282 952 466 C952 640 824 744 627 744 C430 744 302 640 302 466 C302 282 452 164 627 164 Z" fill="url(#head)" stroke="{INK}" stroke-width="17"/>
<ellipse cx="452" cy="244" rx="48" ry="27" transform="rotate(-34 452 244)" fill="#ffb4bb" opacity="0.9"/>
<circle cx="400" cy="298" r="13" fill="#ffb4bb" opacity="0.85"/>
<g clip-path="url(#hc)">
 <path d="M952 440 C960 660 790 752 627 744 C500 738 402 700 352 636 C430 696 540 716 660 708 C826 694 930 600 930 420 Z" fill="#8d062c" opacity="0.55" filter="url(#soft)"/>
 <path d="M668 188 C798 202 898 286 924 402" fill="none" stroke="#ff7480" stroke-width="18" stroke-linecap="round" opacity="0.75" filter="url(#soft)"/>
</g>
<!-- eye mask with widow's peak -->
<path d="M627 372 C600 308 540 280 478 290 C396 304 352 376 356 462 C360 548 420 596 500 592 C560 590 596 560 627 556 C658 560 694 590 754 592 C834 596 894 548 898 462 C902 376 858 304 776 290 C714 280 654 308 627 372 Z" fill="#e4eaea" stroke="#a40f31" stroke-width="12"/>
<!-- brows -->
<path d="M358 390 C380 312 434 268 502 270 C562 272 606 312 627 366 C648 312 692 272 752 270 C820 268 874 312 896 390 C862 338 816 306 756 304 C698 304 654 334 627 392 C600 334 556 304 498 304 C438 306 392 338 358 390 Z" fill="#54101f" stroke="#54101f" stroke-width="8" stroke-linejoin="round"/>
<!-- eyes -->{eyes}<!-- /eyes -->
<!-- lower bill -->
<path d="M508 596 C520 654 568 678 627 678 C686 678 734 654 746 596 Z" fill="#f4770c" stroke="{INK}" stroke-width="13" stroke-linejoin="round"/>
<!-- upper bill -->
<path d="M627 506 C552 506 524 544 484 576 C452 596 438 610 452 626 C476 648 540 620 627 620 C714 620 778 648 802 626 C816 610 802 596 770 576 C730 544 702 506 627 506 Z" fill="url(#bill)" stroke="{INK}" stroke-width="14" stroke-linejoin="round"/>
<path d="M520 560 C546 532 578 524 604 526" fill="none" stroke="#ffe9a0" stroke-width="15" stroke-linecap="round"/>
{mirror('<ellipse cx="594" cy="556" rx="8" ry="12" transform="rotate(28 594 556)" fill="#b9500a"/>')}
</svg>'''
(out / "duck.svg").write_text(svg)
# Two renders: the whole duck, and the shader's source. In the source the wings
# and feet are parked in the empty margin so they can move on their own.
wings = mirror(wing)
parked = (f'<g transform="translate(-290 0)">{wing}</g>'
          f'<g transform="translate(1544 0) scale(-1 1)">{wing}</g>')
feet_parked = (f'<g transform="translate(-400 0)">{foot}</g>'
               f'<g transform="translate(1654 0) scale(-1 1)">{foot}</g>')
atlas = svg.replace(wings, "").replace(eyes, "").replace(mirror(foot), "")
variants = {"avatar": svg, "atlas": atlas.replace("</svg>", parked + feet_parked + "</svg>")}
script = "import base64\nnew_tab('about:blank')\n"
for name, doc in variants.items():
    js = """(async()=>{const i=new Image();i.src='data:image/svg+xml;base64,%s';await i.decode();
const c=document.createElement('canvas');c.width=c.height=1254;c.getContext('2d').drawImage(i,0,0);
return c.toDataURL('image/png').split(',')[1]})()""" % base64.b64encode(doc.encode()).decode()
    script += f"open({str(out/(name+'.png'))!r},'wb').write(base64.b64decode(js({js!r})))\n"
script += "cdp('Page.close')\n"
subprocess.run(["browser-harness"], input=script, text=True, check=True, timeout=90)
