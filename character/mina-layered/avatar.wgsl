struct Uniforms {
    lights: array<vec4<f32>, 6>,
    skin_lighting: vec4<f32>,
    motion0: vec4<f32>,
    motion1: vec4<f32>,
    taps_eye: vec4<f32>,
    eyes_lr: vec4<f32>,
    lip_neck: vec4<f32>,
    extra: vec4<f32>,
    hair: vec4<f32>,
    body: vec4<f32>,
};

var<push_constant> u: Uniforms;
@group(0) @binding(0) var art_tex: texture_2d<f32>;
@group(0) @binding(1) var rim_tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    let x = select(0.0, 2.0, vid == 1u);
    let y = select(0.0, 2.0, vid == 2u);
    let a = vec2<f32>(x, y);
    var out: VsOut;
    out.uv = vec2<f32>(a.x, 1.0 - a.y);
    out.pos = vec4<f32>(2.0 * a - 1.0, 0.0, 1.0);
    return out;
}

fn band(x: f32, inner: f32, outer: f32) -> f32 {
    return 1.0 - smoothstep(inner, outer, abs(x));
}

// Scene colors on one side: top, middle, bottom of the OBS picture.
fn illumination(i: i32, y: f32) -> vec3<f32> {
    let c0 = u.lights[i].rgb;
    let c1 = u.lights[i + 1].rgb;
    let c2 = u.lights[i + 2].rgb;
    return mix(mix(c0, c1, smoothstep(0.15, 0.45, y)), c2, smoothstep(0.45, 0.75, y));
}

// Ambient backlight for a very bright character. Adding light to white hair is
// invisible, so the scene color is multiplied in (a gel on a lamp) and its hue
// is exaggerated, because averaged screen colors are muted. No painted
// highlights or normals are needed, only the distance to the figure outline.
fn ambient_light(c: vec4<f32>, p: vec2<f32>) -> vec4<f32> {
    let lighting = u.skin_lighting.w;
    if lighting <= 0.001 || c.a <= 0.01 {
        return c;
    }
    let dist = textureSampleLevel(rim_tex, samp, p/1254.0, 0.0).r*85.0;
    let at = (p-vec2<f32>(627.0,554.0))/1400.0+0.5;
    let light = mix(illumination(0, at.y), illumination(3, at.y), smoothstep(0.35, 0.65, at.x));
    let peak = max(light.r, max(light.g, light.b));
    let hue = light/max(0.01, peak);
    let dye = clamp(vec3<f32>(1.0)-(vec3<f32>(1.0)-hue)*1.0, vec3<f32>(0.25), vec3<f32>(1.0));
    let base = c.rgb/c.a;
    let edge = exp(-dist/12.0);
    // A dim scene darkens the edge a little, a bright one lets it glow.
    var rim = base*dye*(0.72+0.45*peak);
    rim += light*edge*edge*0.2;
    var rgb = mix(base, min(rim, vec3<f32>(1.0)), lighting*0.6*smoothstep(0.03, 0.75, edge));
    // Towards the sides the whole figure picks up the color, the face stays natural.
    let side = smoothstep(0.06, 0.34, abs(at.x-0.5));
    rgb *= mix(vec3<f32>(1.0), dye*(0.8+0.3*peak), lighting*(0.03+0.09*side));
    return vec4<f32>(min(rgb, vec3<f32>(1.0))*c.a, c.a);
}

// Packed portrait layers use denser art, but the shared lighting silhouette
// and every deformation stay in the original 1254-unit coordinate system.
var<private> pixel_width: f32;

fn sample_art(p:vec2<f32>) -> vec4<f32> {
    let span = placement.params.z;
    var c: vec4<f32>;
    if span > 1.0 {
        let uv = (p-vec2<f32>(627.0,246.0))/span+0.5;
        let d = 0.25*pixel_width/span;
        c = 0.25*(textureSampleLevel(art_tex,samp,uv+vec2<f32>( d, d),0.0)
                + textureSampleLevel(art_tex,samp,uv+vec2<f32>(-d, d),0.0)
                + textureSampleLevel(art_tex,samp,uv+vec2<f32>( d,-d),0.0)
                + textureSampleLevel(art_tex,samp,uv+vec2<f32>(-d,-d),0.0));
    } else {
        c = textureSampleLevel(art_tex,samp,p/1254.0,0.0);
    }
    let inside = all(p>=vec2<f32>(0.0)) && all(p<vec2<f32>(1254.0));
    return ambient_light(select(vec4<f32>(0.0),c,inside), p);
}

// Mina. placement.params.x selects the part:
// 1 back hair, 2 torso, 12 hips, 3 arms, 4 skull, 9 scalp hair, 5 front strand, 7 earrings, 8 pendant, 11 brows.
// outputs: u.hair = chest x, chest roll, chest turn, hip x; u.body = hip roll, hip turn, arm L, arm R (art px / 0..1).
fn turn_about(p: vec2<f32>, pivot: vec2<f32>, angle: f32) -> vec2<f32> {
    let r = p - pivot;
    return pivot + vec2<f32>(cos(angle)*r.x - sin(angle)*r.y, sin(angle)*r.x + cos(angle)*r.y);
}

// Swing of one arm about its shoulder, shared by the arm and the hand on it.
fn arm_motion(p0: vec2<f32>, hand: f32, lift: f32, shoulders: f32, breath: f32) -> vec2<f32> {
    var p = p0;
    let x = abs(p.x - 627.0);
    let y = p.y;
    let arm = select(u.body.z,u.body.w,hand>0.0);
    let w = smoothstep(500.0,720.0,y);
    p.y -= hand*u.hair.y*0.95*smoothstep(400.0,480.0,y);
    let pivot = vec2<f32>(627.0+hand*145.0,490.0);
    p.y += lift*smoothstep(700.0,900.0,y)*30.0 + shoulders*7.0*shoulder_lift(x,y);
    p = turn_about(p, pivot, hand*w*(0.045*arm + 0.004*breath + 0.05*lift));
    // Elbow: forearm and sleeve come a few degrees inwards and, foreshortened, up.
    let e = clamp(u.extra.y, -1.0, 1.0);
    let bend = clamp(0.35*abs(e) + 0.65*max(-hand*e, 0.0) + 0.25*lift, 0.0, 1.0);
    let elbow = vec2<f32>(627.0+hand*228.0,775.0);
    let fw = smoothstep(715.0,865.0,p.y);
    p = turn_about(p, elbow, -hand*0.085*bend*fw);
    p.y = mix(p.y, elbow.y + (p.y-elbow.y)*(1.0+0.06*bend), fw*step(elbow.y,p.y));
    return p;
}

// Long hair keeps hanging while the head rolls: only the lower part counter-turns.
fn hang(p: vec2<f32>, neck: vec2<f32>) -> vec2<f32> {
    return turn_about(p, neck, -0.075*u.extra.z*smoothstep(400.0,720.0,p.y));
}

fn shoulder_lift(x: f32, y: f32) -> f32 {
    return band(x-145.0,45.0,100.0)*(1.0-smoothstep(540.0,760.0,y));
}

// One continuous spine bend: shoulders above the waist, hips below, so the two can
// move against each other without opening a seam. The torso layer and its children
// already carry chest x as a transform, the hips layer does not.
fn posture(p0: vec2<f32>, has_chest_x: bool) -> vec2<f32> {
    let y = p0.y;
    let dx = p0.x - 627.0;
    let t = smoothstep(720.0, 915.0, y);
    let chest_base = u.hair.x + 0.6*u.hair.z;
    let inherited = select(0.0, chest_base, has_chest_x);

    // Hips, shorts and thighs are one rigid piece, so the denim never bends: it leans
    // about a point below the picture and tips very slightly around its own middle.
    let lean = (u.hair.w + 0.6*u.body.y)/470.0;
    var h = turn_about(p0, vec2<f32>(627.0,1400.0), -lean);
    h = turn_about(h, vec2<f32>(627.0,1010.0), -u.body.x/420.0);
    h.x += inherited;

    // Ribcage and shoulders. Only the soft belly in between blends the two.
    var c = p0;
    let chest_turn = u.hair.z*smoothstep(420.0, 560.0, y);
    let ac = clamp(dx/170.0, -1.0, 1.0);
    c.x -= chest_base - inherited + chest_turn*(1.0 - ac*ac);
    c.y -= u.hair.y*smoothstep(400.0, 480.0, y)*clamp(dx/150.0, -1.2, 1.2);
    return mix(c, h, t);
}

// Thin, soft shadow of the trunk on whatever lies beside it. It is measured from the torso
// outline, not painted into the arm, so it stays with the body while the arm moves.
// The two arrays are the half widths of torso.png every 16 art px from y 544:
// measure them again if the torso cut changes.
fn body_shadow(q: vec2<f32>) -> f32 {
    var left = array<f32, 17>(133.0, 140.0, 150.0, 157.0, 162.0, 166.0, 167.0, 166.0, 161.0, 153.0, 141.0, 136.0, 132.0, 129.0, 124.0, 120.0, 119.0);
    var right = array<f32, 17>(133.0, 139.0, 149.0, 156.0, 161.0, 164.0, 166.0, 164.0, 160.0, 153.0, 140.0, 134.0, 131.0, 127.0, 122.0, 119.0, 117.0);
    let at = clamp((q.y - 10.0 - 544.0)/16.0, 0.0, 16.0 - 0.001);
    let i = i32(at);
    let f = at - f32(i);
    let edge = select(mix(left[i], left[i+1], f), mix(right[i], right[i+1], f), q.x > 627.0);
    let d = abs(q.x - 627.0) - edge;
    return (1.0 - smoothstep(3.0, 19.0, d))*smoothstep(550.0, 650.0, q.y)*(1.0 - smoothstep(760.0, 800.0, q.y));
}

// Cast shadow of the open jacket on what lies a few centimetres behind it (waist, shorts,
// thighs). The light comes from the front and above, so the shadow drops inwards and down.
// It follows the arms. The arrays are the half widths of the jacket's inner edge in
// arm_l/arm_r.png every 16 art px from y 720: measure them again if the arm cut changes.
fn jacket_shadow(p: vec2<f32>, lift: f32, shoulders: f32, breath: f32) -> f32 {
    var left = array<f32, 30>(160.0, 165.0, 169.0, 172.0, 170.0, 166.0, 162.0, 161.0, 161.0, 163.0, 166.0, 171.0, 178.0, 184.0, 188.0, 191.0, 193.0, 196.0, 200.0, 203.0, 206.0, 209.0, 219.0, 221.0, 223.0, 225.0, 226.0, 227.0, 227.0, 228.0);
    var right = array<f32, 30>(159.0, 164.0, 167.0, 170.0, 167.0, 164.0, 161.0, 159.0, 160.0, 161.0, 165.0, 170.0, 176.0, 182.0, 186.0, 188.0, 189.0, 193.0, 196.0, 199.0, 203.0, 206.0, 215.0, 216.0, 218.0, 221.0, 222.0, 223.0, 223.0, 224.0);
    let hand = select(-1.0, 1.0, p.x > 627.0);
    // The point of the jacket that stands between this pixel and the light.
    let q = arm_motion(p + vec2<f32>(hand*32.0, -20.0), hand, lift, shoulders, breath);
    let at = clamp((q.y - 720.0)/16.0, 0.0, 29.0 - 0.001);
    let i = i32(at);
    let f = at - f32(i);
    let edge = select(mix(left[i], left[i+1], f), mix(right[i], right[i+1], f), hand > 0.0);
    let covered = smoothstep(-20.0, 20.0, abs(q.x - 627.0) - edge);
    return covered*smoothstep(760.0, 830.0, q.y)*(1.0 - smoothstep(1185.0, 1205.0, q.y));
}

// Cast shadow of a sleeve cuff on the wrist and hand below it. Sleeve and hand move
// differently, so it is computed from where the cuff is now, never painted on the hand.
// The points are the lower edges of sleeve_l/r.png: measure them again if the cut changes.
fn cuff_shadow(p: vec2<f32>, hand: f32, lift: f32, shoulders: f32, breath: f32) -> f32 {
    let q = arm_motion(p, hand, lift, shoulders, breath);
    // The cuff's two lower corners in sleeve_l/r.png. The shadow's lower edge is one arc
    // that bows the same way as the cuff's outline, up towards it in the middle of the wrist.
    let from_x = select(276.0, 930.0, hand > 0.0);
    let from_y = select(1076.0, 1090.0, hand > 0.0);
    let to_y = select(1090.0, 1076.0, hand > 0.0);
    let along = (q.x - from_x)/48.0;
    let t = clamp(2.0*along - 1.0, -1.0, 1.0);
    let lower = mix(from_y, to_y, along) + 15.0 - 8.0*(1.0 - t*t);
    return 1.0 - smoothstep(-3.0, 3.0, q.y - lower);
}

fn cast_on(c: vec4<f32>, shade: f32) -> vec4<f32> {
    return vec4<f32>(c.rgb*mix(vec3<f32>(1.0), vec3<f32>(0.80,0.73,0.76), shade), c.a);
}

// Translate the two eyes, lids and brows together. Taper only outside
// the eye strip so the temple stays put without squeezing the far iris.
fn face_pan(yaw: f32, head: f32, x: f32) -> f32 {
    return 10.0*tanh(0.9*yaw+0.22*head)*band(x,100.0,127.0);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    pixel_width = length(dpdx(in.uv))*1400.0;
    let kind = i32(placement.params.x + 0.5);
    let head = select(u.motion0.x, placement.signals.x, kind == 2);
    let nod = select(u.motion0.y, placement.signals.y, kind == 4);
    let turn = u.motion0.z;
    let contact = u.motion0.w;
    let blink = u.motion1.x;
    let mouth = clamp(u.motion1.y,0.0,1.0);
    let breath = u.motion1.z;
    let neck = u.lip_neck.zw;
    let s = placement.signals;
    var p = (in.uv-0.5)*1400.0+vec2<f32>(627.0,554.0);
    let dx = p.x-neck.x;
    let side = select(-1.0,1.0,dx>0.0);
    let x = abs(dx);
    let y = p.y;

    if kind == 1 || kind == 10 {
        // Left, right and middle back hair move by the same amount at the same height:
        // still behind the head, then trailing softly and evenly towards the tips.
        let w = smoothstep(420.0,900.0,p.y);
        let trail = mix(s.x,s.z,w);
        p = hang(p, neck);
        p.x -= w*(3.3*trail + 1.2*s.w);
        p.y -= 1.5*breath*w;
        return sample_art(p);
    }
    if kind == 13 {
        p = posture(p, true);
        return sample_art(p);
    }
    if kind == 2 || kind == 12 {
        let screen = p;
        if kind == 2 {
            let chest = band(y-640.0,45.0,120.0)*band(dx,110.0,185.0);
            p.y += chest*1.8*breath;
            // Shoulders rise and sink on their own.
            p.y += s.y*7.0*shoulder_lift(x,y);
            // The neck leans a few pixels towards the head.
            p.x -= 2.5*head*(1.0-smoothstep(390.0,445.0,y))*band(dx,45.0,75.0);
        }
        p = posture(p, kind == 2);
        // The thighs continue below the art, so a hop never shows their end.
        p.y = min(p.y, 1251.5);
        let c = sample_art(p);
        if c.a <= 0.0 {
            return vec4<f32>(0.0);
        }
        if kind == 2 {
            return cast_on(c, jacket_shadow(screen, s.z, s.y, breath));
        }
        // Arms hang from the torso, which already carries the chest's sideways shift.
        return cast_on(c, jacket_shadow(screen - vec2<f32>(u.hair.x + 0.6*u.hair.z, 0.0), s.x, s.y, breath));
    }
    if kind == 3 {
        // One layer per arm (params.y: -1 left, 1 right).
        let c = sample_art(arm_motion(p, placement.params.y, s.x, s.y, breath));
        if c.a <= 0.0 {
            return vec4<f32>(0.0);
        }
        let shade = body_shadow(posture(p, true));
        return vec4<f32>(c.rgb*mix(vec3<f32>(1.0), vec3<f32>(0.78,0.63,0.63), shade), c.a);
    }
    if kind == 6 {
        // The hand is one rigid piece: it rides on the wrist (no squash, no size change) and only
        // tips in the picture plane, fingers outwards and up.
        let hand = placement.params.y;
        let screen = p;
        let wrist = vec2<f32>(627.0+hand*327.0,1084.0);
        let a = arm_motion(wrist, hand, s.z, s.w, breath);
        let b = arm_motion(wrist+vec2<f32>(0.0,40.0), hand, s.z, s.w, breath);
        let ride = atan2(b.y-a.y, b.x-a.x) - 1.5707963;
        p = turn_about(p - wrist + a, a, ride);
        let tip = clamp(0.07*s.x + 0.24*s.y + 0.10*s.z, -0.05, 0.30);
        p = turn_about(p, a, hand*tip);
        let c = sample_art(p);
        if c.a <= 0.0 {
            return vec4<f32>(0.0);
        }
        let shade = cuff_shadow(screen, hand, s.z, s.w, breath);
        return vec4<f32>(c.rgb*mix(vec3<f32>(1.0), vec3<f32>(0.865,0.745,0.735), shade), c.a);
    }
    if kind == 9 {
        let across = clamp((p.x-neck.x)/150.0,-1.0,1.0);
        let chin = 1.0-smoothstep(370.0,440.0,p.y);
        p.x -= s.x*22.0*(1.0-across*across)*chin;
        p.x -= 3.2*s.y*smoothstep(250.0,440.0,p.y);
        return sample_art(p);
    }
    if kind == 11 {
        let mood = s.x;
        let inner = 1.0-smoothstep(28.0,75.0,abs(p.x-neck.x));
        let turned = face_pan(s.y,u.motion0.x,dx);
        let down = max(-mood,0.0);
        let shut = step(neck.x,p.x)*s.z*blink;
        p.y += max(mood,0.0)*(6.5 + 1.5*inner) - down*(10.0*inner - 3.0) - u.motion0.y - s.w*5.0 - shut*5.0;
        p.x += side*down*3.0 - turned;
        return sample_art(p)*0.84;
    }
    if kind == 5 {
        p = posture(p, true);
        p = hang(p, neck);
        let w = smoothstep(370.0,700.0,p.y);
        p.x -= w*w*((s.x - s.y)*8.0 + s.x*5.0 + 3.5*s.z);
        p.y -= w*w*abs(s.x - s.y)*0.6;
        return sample_art(p);
    }
    if kind == 7 {
        let right = p.x > 627.0;
        let pivot = select(vec2<f32>(538.0,314.0),vec2<f32>(720.0,310.0),right);
        // The stud follows exactly what the skull shader does to the ear at this spot.
        let across = clamp((pivot.x-neck.x)/120.0,-1.0,1.0);
        let near_face = band(pivot.x-neck.x,75.0,135.0)*band(pivot.y-290.0,58.0,120.0);
        p.x -= s.z*17.0*(1.0-across*across) + near_face*u.motion0.x*3.5;
        p.y -= near_face*u.motion0.y;
        // Two joints: the chain hangs from the stud however the head is tilted,
        // the ring hangs from the chain and swings on its own, a little later.
        p = turn_about(p, pivot, 0.01745*s.y + s.x);
        let joint = pivot + vec2<f32>(0.0,13.0);
        let q = turn_about(p, joint, s.w - s.x);
        var top = vec4<f32>(0.0);
        if p.y < joint.y + 1.0 {
            top = sample_art(p);
        }
        var ring = vec4<f32>(0.0);
        if q.y >= joint.y - 2.0 {
            ring = sample_art(q);
        }
        return top + ring*(1.0 - top.a);
    }
    if kind == 8 {
        p = posture(p, true);
        let pivot = vec2<f32>(627.0,425.0);
        p = turn_about(p, pivot, clamp(0.1*s.x,-0.08,0.08)*smoothstep(10.0,80.0,p.y-pivot.y));
        return sample_art(p);
    }
    // A painted eyelid is invisible while the eye is open.
    if placement.params.y > 0.5 {
        if blink <= select(0.18, 0.62, placement.params.y > 1.5) {
            return vec4<f32>(0.0);
        }
    }
    // Skull: face features turn inside the head outline.
    let across = clamp(dx/120.0,-1.0,1.0);
    // Keep the chin on the same axis as the nose and mouth through a turn.
    // Only the cheeks transition to the ear motion.
    let central = band(dx,44.0,92.0)*band(y-302.0,110.0,135.0);
    let rigid = max(central,band(y-264.0,33.0,53.0));
    let contour = s.z*17.0*(1.0-across*across)*(1.0-smoothstep(370.0,440.0,y));
    let face = band(dx-contour,75.0,135.0)*band(y-290.0,58.0,120.0);
    p.x -= mix(contour+face*u.motion0.x*3.5,face_pan(s.z,u.motion0.x,dx),rigid);
    p.y -= mix(face,band(dx,100.0,127.0),rigid)*(nod+s.y*5.0);

    // Shape both lower lids in eye-local coordinates, including blink layers.
    let center = select(u.eyes_lr.xy,u.eyes_lr.zw,p.x>neck.x);
    let lid = p-center;
    let outward = lid.x*side;
    // Ease the upper lid down and lift the cheek under the outer iris.
    // The same lookup applies to the half and fully closed overlays.
    let spread = max(u.extra.w,0.0);
    let smile = (0.64+0.36*spread)*(1.0-max(-u.extra.w,0.0));
    let eye_mask = band(outward,23.0,39.0)*band(lid.y,16.0,31.0);
    p.y += eye_mask*(0.045*lid.y+0.055*outward+
        smile*1.9*smoothstep(-1.0,12.0,lid.y)*band(outward-5.0,9.0,25.0));
    let lower = smoothstep(4.5,12.0,lid.y)*band(lid.y,19.0,33.0);
    let inner_rise = 4.1*smoothstep(0.0,22.0,-outward);
    let outer_rise = 1.9*smoothstep(1.0,21.0,outward);
    p.y += (0.6+inner_rise+outer_rise)*lower*band(outward,23.0,34.0);
    // Bring the two lash lines to a point outside the iris.
    let corner = smoothstep(19.0,32.0,outward)*band(outward,32.0,43.0);
    p.x -= side*corner*(3.0*max(0.0,1.0-abs(lid.y)/6.0)+1.2*band(lid.y-5.0,3.0,9.0));

    let loud = smoothstep(0.65,0.96,mouth);
    // Map the softer chin arc back to the painted outline in face space.
    // Fade above the jaw before computing lip travel, never across the smile.
    let jaw_x = p.x-u.lip_neck.x;
    let painted = 394.0-0.49*sqrt(jaw_x*jaw_x+24.0);
    let rounded = 388.5-0.65*(sqrt(jaw_x*jaw_x+576.0)-24.0);
    p.y += (painted-rounded)*band(jaw_x,30.0,52.0)*smoothstep(357.0,384.0,p.y);
    // Lift one corner a little more. Move the seam and the painted lips
    // together, easing off for rounded vowels and wide-open speech.
    let lip_offset = p-u.lip_neck.xy;
    let softness = smile*(1.0-0.8*loud);
    let corner_lift = smoothstep(5.0,26.0,abs(lip_offset.x))*(3.6+1.6*side);
    p.y += softness*corner_lift*band(lip_offset.x,26.0,46.0)*band(lip_offset.y,9.0,24.0);
    let rel = p-u.lip_neck.xy;
    let form = u.extra.w;
    let round_lips = max(-form,0.0);
    let near = band(rel.y,10.0,34.0)*band(rel.x,28.0,60.0);
    let widen = (1.0+0.38*loud*near)*(1.0+(0.3*spread-0.38*round_lips)*near);
    let lip = rel.x/(u.taps_eye.w*widen);
    let arch = max(0.0,1.0-lip*lip);
    let shape = mix(arch,sqrt(arch),0.45*round_lips);
    let line = u.lip_neck.y+u.extra.x*shape;
    let delta = p.y-line;
    let parted = mouth+0.32*softness*(1.0-mouth);
    let gap = parted*mix(shape,shape*(1.0+0.38*lip*lip),loud)*(1.0+0.35*round_lips-0.35*spread);
    let top = -(3.0+3.0*loud)*gap;
    // The jaw runs up in a V from the chin: the opening and the lip stay clear of it,
    // and nothing from the jaw line on moves.
    let jaw = 388.0-0.52*abs(rel.x)-line;
    let bottom = min((11.0+8.0*loud)*gap,max(jaw-13.0,0.0));
    var q = p;
    // Widening the mouth must not drag the jaw outline sideways either.
    q.x = u.lip_neck.x+rel.x/mix(1.0,widen,smoothstep(0.0,12.0,388.0-0.52*abs(rel.x)-p.y));
    // The full lower lip travels with the opening as one piece. The skin under it takes up
    // the travel and everything from the chin line on stays exactly where it is drawn.
    if delta>0.0 {
        let lip_end = bottom+8.0;
        let chin_line = max(jaw,lip_end+1.0);
        var drawn = delta;
        if delta<lip_end {
            drawn = mix(delta,delta-bottom,smoothstep(0.0,max(bottom,0.001),delta));
        } else if delta<chin_line {
            drawn = mix(8.0,chin_line,(delta-lip_end)/(chin_line-lip_end));
        }
        q.y = line+drawn+(p.y-line-delta);
    } else {
        q.y -= top*band(delta,8.0-top,42.0);
    }
    var c = sample_art(q);
    // Nothing below adds to an empty pixel, except the iris on the skull itself.
    let e = (p-center)*32.0/u.taps_eye.z;
    if c.a <= 0.0 && (placement.params.y > 0.5 || abs(e.x) >= 28.0 || abs(e.y) >= 18.0) {
        return vec4<f32>(0.0);
    }
    // Soften the specular nose and lip pigment, preserving the dark seam.
    let nose = band(rel.x,7.0,18.0)*band(rel.y+31.0,7.0,19.0);
    let pigment = band(rel.x,19.0,28.0)*band(q.y-line,7.0,12.0)*smoothstep(0.5,0.84,c.r);
    c = vec4<f32>(mix(c.rgb,vec3<f32>(0.98,0.83,0.77)*c.a,
        0.38*nose+0.33*pigment),c.a);
    // A diffuse flush below the lashes, following the face through turns.
    let cheek = (p-vec2<f32>(neck.x+side*59.0,305.0))/vec2<f32>(36.0,22.0);
    let flush = (1.0-smoothstep(0.0,1.0,length(cheek)))*(0.06+0.08*smile);
    c = vec4<f32>(c.rgb*mix(vec3<f32>(1.0),vec3<f32>(1.0,0.60,0.54),flush),c.a);
    if gap>0.001 {
        let opening = smoothstep(top-0.8,top+0.4,delta)*(1.0-smoothstep(bottom-0.4,bottom+0.8,delta));
        let tongue = bottom-(5.0+3.0*loud)*gap*band(lip,0.2,0.87);
        var inside = mix(vec3<f32>(0.27,0.07,0.09),vec3<f32>(0.86,0.45,0.45),smoothstep(tongue-0.9,tongue+0.9,delta));
        let teeth = top+(2.3+2.3*loud)*gap+2.1*softness*shape;
        inside = mix(inside,vec3<f32>(0.97,0.92,0.89),max(1.28*softness,smoothstep(0.45,0.9,mouth))*(1.0-smoothstep(teeth-0.4,teeth+0.4,delta)));
        let edge = smoothstep(0.0,1.2,min(delta-top,bottom-delta));
        inside = mix(vec3<f32>(0.38,0.14,0.13),inside,edge);
        c = vec4<f32>(mix(c.rgb,inside*c.a,opening*smoothstep(0.0,0.08,gap)),c.a);
    }
    // Shade the crease and strengthen the painted lashes on all blink layers.
    // Work in the painted lid coordinates so the pigment follows the lid.
    let outer = e.x*side;
    let upper = -11.2+0.013*(outer-2.0)*(outer-2.0);
    if abs(outer)<39.0 && abs(e.y)<34.0 {
        let half_lid = placement.params.y>0.5;
        let shut_lid = placement.params.y>1.5;
        let blink_line = select(3.0,7.0,shut_lid)-0.005*outer*outer;
        let arc = e.y-select(upper,blink_line,half_lid);
        let wing = band(outer-3.0,19.0,35.0);
        let shadow = wing*band(arc+5.0,1.0,select(11.0,16.0,half_lid))*(0.15+0.17*smoothstep(-21.0,22.0,outer));
        let lash = band(outer-4.0,23.0,35.0)*band(arc+2.0,4.0,9.0);
        let under = band(outer-6.0,11.0,25.0)*band(e.y-16.0,1.0,5.0);
        let ink = 1.0-smoothstep(0.25,0.87,c.r);
        let tint = vec3<f32>(0.41,0.74,0.72)*shadow + vec3<f32>(0.52,0.60,0.54)*ink*(lash+0.64*under);
        c = vec4<f32>(c.rgb*(1.0-tint),c.a);
    }
    // Painted eyelids lie over the eyes: half closed, then closed.
    if kind==4 && placement.params.y>0.5 {
        let closing = select(blink,0.0,s.w>0.5 && p.x<neck.x);
        let start = select(0.18,0.62,placement.params.y>1.5);
        return c*smoothstep(start,start+0.1,closing);
    }
    // Translate the painted iris at constant scale. The transition lies
    // in the whites, with a fixed clip at the upper and lower lash lines.
    if abs(e.x)<28.0 && abs(e.y)<18.0 {
        let shift = vec2<f32>(turn*2.7,0.65*nod-0.8*contact);
        // The iris meets the lower lid. Carry its entire width to that edge,
        // then crossfade into the stationary lashes instead of bending the rim.
        let visible = smoothstep(upper-0.8,upper+2.0,e.y)*(1.0-smoothstep(14.1,15.8,e.y));
        let travel = vec2<f32>(shift.x,shift.y*(1.0-smoothstep(8.0,13.0,e.y)));
        // Sample the pupil and catchlight in unwarped face space. Only the
        // periphery blends back into the moving lids, even during a glance.
        let local = lid*32.0/u.taps_eye.z-travel;
        let iris = mix(local,e-travel,smoothstep(8.0,15.0,length(local)));
        let moved = sample_art(center+iris*u.taps_eye.z/32.0);
        c = mix(c,moved,visible*band(e.x,19.5,27.0));
        // Honey-coloured lower iris and a small reflection follow the gaze.
        let radius = length(iris);
        let ring = smoothstep(4.5,7.0,radius)*band(radius,13.4,16.2);
        let amber = ring*smoothstep(-9.0,10.0,iris.y)*0.38;
        let glint = band(length(iris-vec2<f32>(-8.5,8.0)),0.65,1.55);
        let warm = mix(c.rgb,vec3<f32>(0.98,0.57,0.26),amber);
        c = vec4<f32>(mix(c.rgb,mix(warm,vec3<f32>(1.0,0.91,0.8),glint*0.86),visible),c.a);
    }
    return c;
}
