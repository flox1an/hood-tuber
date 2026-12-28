"""Pack the portrait layers at higher texel density in Mina's existing art space."""
from PIL import Image, ImageDraw
import numpy as np
from layerlib import SIZE, XX, YY, smooth, polygon, blur, save, load

# Portrait textures share the 1254 px rim map, which stays in full-body UV.
# params.z is the width in art pixels covered by the square layer.
SPANS = {"skull": 362, "cap": 440, "hair_shadow": 362, "brows": 362, "lids_closed": 362, "lids_half": 362, "earrings": 362}


def box(span):
    r = span // 2
    return (627-r, 246-r, 627+r, 246+r)


def image(data):
    return Image.fromarray(np.clip(data*255+0.5, 0, 255).astype(np.uint8))


def array(im):
    return np.asarray(im, np.float32)/255


def enlarge(data, span=362):
    return array(image(data).crop(box(span)).resize((SIZE, SIZE), Image.Resampling.BICUBIC))


def blend(dest, src, weight):
    dest += (src-dest)*weight[...,None]


def skin_and_eyes(head, portrait, sheet, blink):
    half = np.zeros_like(head)
    closed = np.zeros_like(head)
    # The mouth seam on the portrait is at y=943..960, mapping to 337..342.
    # Register it to the animated lip seam (345..348) separately from the nose.
    skin = head[..., :3]
    cheeks = polygon([(322,764),(930,764),(877,842),(778,930),(475,930),(378,843)],12)
    nose = 1-smooth(88,130,np.hypot(XX-627,YY-850))
    blend(skin,portrait,np.maximum(cheeks,nose))
    lips = np.roll(portrait,21,axis=0)
    blend(skin,lips,(1-smooth(110,145,np.abs(XX-630)))*(1-smooth(43,65,np.abs(YY-971))))

    # Remove the low-resolution eyes completely. Use clean forehead and cheek
    # donors, leaving ears and jaw on the original animated silhouette.
    for cx, src in ((450,414),(797,1122)):
        region = np.s_[620:780,cx-160:cx+160]
        local = skin[region]
        x = XX[region]-cx
        y = YY[region]-715
        # Average along the donor rows so fine blush hatching does not
        # stretch into vertical lines across the eyelids during a blink.
        rows = skin[[586,783],cx-160:cx+160]
        donors = np.pad(rows,((0,0),(8,8),(0,0)),mode="edge")
        donors = np.lib.stride_tricks.sliding_window_view(donors,17,axis=1).mean(axis=-1)
        clean = donors[0]+(donors[1]-donors[0])*((y+95)/160)[...,None]
        blend(local,clean,(1-smooth(142,159,np.abs(x)))*(1-smooth(68,79,np.abs(y+13))))
        # One resample directly from the approved eye master. The two iris
        # centres stay exactly 100 art pixels apart at every output resolution.
        eye = array(sheet.crop((src-350,312,src+350,662)).resize((320,160), Image.Resampling.LANCZOS))
        background = np.median(eye[-2:],axis=(0,1))
        ink = smooth(0.008,0.11,np.max(np.abs(eye-background),axis=2))
        # Keep the crease just above the lashes; exclude the higher arc.
        inner = x if cx==450 else -x
        cutoff = -72 + 0.0015*(inner+15)**2
        ink *= smooth(cutoff-2,cutoff+1,y)
        # Register blink frames by the lower lash edge, which stays still.
        # Cover the full open eye, including its crease and outer lashes.
        for layer,start in ((half,101),(closed,552)):
            lids = np.s_[620:796,cx-160:cx+160]
            target = layer[lids]
            target[...,:3] = skin[lids]
            ly = YY[lids]-715
            lid = array(blink.crop((src-350,start,src+350,start+385)).resize((320,176), Image.Resampling.LANCZOS))
            density = smooth(0.005,0.085,np.max(np.abs(lid-lid[-1:].mean(axis=1)),axis=2))
            density *= smooth(-18,-12,ly) if layer is half else smooth(-30,-18,ly)
            blend(target[...,:3],lid,density)
            target[...,3] = (1-smooth(152,159,np.abs(XX[lids]-cx)))*(1-smooth(77,86,np.abs(ly+7)))
        blend(local,eye,ink)
    return half,closed


def contour(*segments):
    points = []
    t = np.linspace(0,1,65)[1:,None]
    for seg in segments:
        if len(seg)==2:
            points.append(seg)
        else:
            q = (1-t)**2*np.array(points[-1])+2*t*(1-t)*seg[:2]+t*t*seg[2:]
            points.extend(map(tuple,q))
    return polygon(points,0.42)


def brow_pair():
    # The right arch of the portrait, continued behind the fringe. Keep it
    # separate so emotion controls can lift it without revealing a second brow.
    arch = contour((682,616),(702,581,771,560),(867,532,944,576),
                   (861,548,764,586),(707,602,682,616))
    alpha = np.maximum(arch,arch[:,::-1])
    rgb = np.ones((SIZE,SIZE,3),np.float32)*[0.31,0.19,0.17]
    return np.dstack((rgb,alpha*0.92)).astype(np.float32)


def foreground(cap, portrait):
    old = enlarge(cap)
    # Trace the negative space as well as each tip. A colour key alone would
    # also pick up the brows, lid crease and outer lashes under the bangs.
    hair = contour((100,0),(1140,0),(1140,609),(1000,656),
        (991,774,886,853),(966,812,957,562),(949,627,931,657),
        (964,463,775,311),(790,588,671,658),(731,609,728,433),
        (687,624,602,663),(637,644,679,532),(620,651,547,661),
        (583,646,618,537),(570,630,521,654),(544,633,569,587),
        (522,644,476,650),(513,624,530,494),(480,620,398,639),
        (441,616,482,450),(405,610,348,642),(397,601,435,494),
        (357,635,298,659),(308,824,389,869),(278,816,266,716),(100,657))
    # Limit edge contamination from peach skin. The pins are fully opaque.
    edge = 1-smooth(0.39,0.65,portrait[...,1])
    hair *= np.maximum(edge,polygon([(950,455),(1047,385),(1096,464),(995,561),(944,543)],3))
    # Replace the fringe completely, fading to the original at the crown
    # and in the side lengths before the separately animated earrings.
    w = smooth(0,140,YY)*(1-smooth(860,938,YY))
    w *= smooth(110,265,XX)*(1-smooth(1030,1150,XX))
    side = smooth(338,400,np.abs(XX-627))
    w *= 1-side*smooth(545,681,YY)
    w *= np.maximum(smooth(350,480,YY),blur(old[...,3],15))
    hair *= np.maximum(old[...,3],smooth(350,480,YY))
    # Match the chestnut midtones of the long locks. The portrait sides
    # are in deeper shade than the fringe. Keep ink and silver pins intact.
    tone = portrait[...,1]*255
    amount = smooth(8,38,tone)*(1-smooth(88,158,tone))
    lift = np.array([6,12,13],np.float32) + 3*side[...,None]
    corrected = portrait + amount[...,None]*lift/255
    # Weight by coverage so transparent texels cannot darken the join.
    mask = old[...,3]*(1-w)+hair*w
    rgb = old[...,:3].copy()
    blend(rgb,corrected,hair*w/np.maximum(mask,1e-6))
    patch = np.dstack((rgb,mask))
    # Outside the portrait use the full cap, including its crown and ends.
    large = image(cap).crop(box(440)).resize((SIZE,SIZE),Image.Resampling.BICUBIC)
    side = round(362*SIZE/440)
    offset = (SIZE-side)//2
    large.paste(image(patch).resize((side,side),Image.Resampling.LANCZOS),(offset,offset))
    return array(large), mask


def silver_hoops():
    # Keep the stud and hinge at the existing shader pivots. The visible
    # right hoop is redrawn at portrait density with a fine faceted edge.
    ring = Image.new("RGBA", (SIZE*2,SIZE*2))
    draw = ImageDraw.Draw(ring)
    def oval(cx,cy,rx,ry,color,width=0):
        k = 2*SIZE/362
        rect = [(cx-446-rx)*k,(cy-65-ry)*k,(cx-446+rx)*k,(cy-65+ry)*k]
        if width:
            draw.ellipse(rect,outline=color,width=round(width*k))
        else:
            draw.ellipse(rect,fill=color)
    for r,w,c in ((1,4.6,"#392936"),(0.35,3.3,"#a79fae"),(-0.2,1.3,"#f3edf6")):
        oval(720,343,11+r,20+r,c,w)
    for t in np.linspace(0,2*np.pi,38,endpoint=False):
        x,y = 720+9.7*np.cos(t),343+18.7*np.sin(t)
        oval(x,y,0.83,0.83,"#fffaff")
        oval(x+0.35,y+0.32,0.43,0.43,"#b5acbd")
    for y in (315,319,323):
        oval(720,y,2.1,2.9,"#342536",1.7)
        oval(720,y,1.8,2.6,"#ece4f4",1)
    for r,c in ((4.7,"#402d3d"),(4.1,"#eae6ed"),(3.2,"#afa7bc"),(2.4,"#e3dded")):
        oval(720,310,r,r,c)
    oval(719,309,1.3,1.3,"white")
    right = array(ring.resize((SIZE,SIZE),Image.Resampling.LANCZOS))
    # Mirror around the midpoint of the two earlobes and follow their height offset.
    offset = round(4*SIZE/362)
    return right + np.roll(right[:,::-1],(offset,offset),axis=(0,1))


def pack(out, cut):
    portrait = load(out/'plates/portrait.png')[...,:3]
    assert portrait.shape[:2] == (SIZE,SIZE)
    head = enlarge(cut['skull'])
    # Trim the two small neck outlines baked into the jaw on the source plate.
    dx = (XX + 0.5 - SIZE/2) * 362/SIZE
    dy = (YY + 0.5 - SIZE/2) * 362/SIZE
    d = np.abs(dx) - 40
    edge = 126.2 - 0.75*d - 0.012*d*d - 0.45*np.sign(dx)
    head[...,3] *= 1 - (1-smooth(5,11,np.abs(d))) * smooth(edge-0.65, edge+0.65, dy)
    half,closed = skin_and_eyes(head,portrait,Image.open(out/'plates/soft_eye.png').convert('RGB'),
                                Image.open(out/'plates/blink_hd.png').convert('RGB'))
    cap, alpha = foreground(cut['cap'],portrait)
    def cast(dy,dx,radius):
        shifted = np.roll(alpha,dy,axis=0)
        return blur(np.where(XX<627,np.roll(shifted,dx,1),np.roll(shifted,-dx,1)),radius)
    shadow = np.zeros_like(head)
    shadow[...,:3] = [0.40,0.22,0.22]
    shadow[...,3] = np.minimum(1,0.7*cast(21,10,4)+0.55*cast(54,24,17))*head[...,3]*0.37
    for name,data in [('skull',head),('cap',cap),('hair_shadow',shadow),('brows',brow_pair()),
                      ('lids_half',half),('lids_closed',closed),('earrings',silver_hoops())]:
        save(out/(name+'_hd.png'),data)
        span = SPANS[name]
        x,y,right,bottom = box(span)
        cut[name][y:bottom,x:right] = array(image(data).resize((span,span),Image.Resampling.LANCZOS))


if __name__ == '__main__':
    from cut_mina import OUT
    pack(OUT, {name:load(OUT/(name+'.png')) for name in SPANS})
