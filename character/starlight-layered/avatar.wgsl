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
    @location(1) screen_y: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    let x = select(0.0, 2.0, vid == 1u);
    let y = select(0.0, 2.0, vid == 2u);
    let a = vec2<f32>(x, y);
    var out: VsOut;
    out.uv = vec2<f32>(a.x, 1.0 - a.y);
    out.screen_y = out.uv.y;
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
    let at = (p-627.0)/1400.0+0.5;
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

// The art ends at this row, and the figure stands on it: whatever the body does, the
// lower edge stays level.
const FLOOR: f32 = 1248.0;

fn sample_art(at:vec2<f32>) -> vec4<f32> {
    // A side that tips up is continued down to the floor with its last row.
    let p = vec2<f32>(at.x, min(at.y, FLOOR-2.0));
    let c = textureSampleLevel(art_tex,samp,p/1254.0,0.0);
    let inside = all(p>=vec2<f32>(0.0)) && all(p<vec2<f32>(1254.0));
    return ambient_light(select(vec4<f32>(0.0),c,inside), p);
}

// Layered Starlight. placement.params.x selects the part:
// 1 back hair, 2 body, 3 sleeves, 4 skull, 9 scalp hair, 5 front locks, 6 bows, 7 earrings, 8 pendants, 11 brows.
// Every part shares the posture warp of the original single-image shader, so parts
// that touch stay aligned. Only loose parts add their own motion.
fn turn_about(p: vec2<f32>, pivot: vec2<f32>, angle: f32) -> vec2<f32> {
    let r = p - pivot;
    return pivot + vec2<f32>(cos(angle)*r.x - sin(angle)*r.y, sin(angle)*r.x + cos(angle)*r.y);
}

// What moves a sleeve at screen point q. The pendants use it at their hook, so they never slide.
fn sleeve_shift(q: vec2<f32>, neck_x: f32, arm_in: vec2<f32>, lift: f32, breath: f32) -> vec2<f32> {
    let dx = q.x-neck_x;
    let side = select(-1.0,1.0,dx>0.0);
    let x = abs(dx);
    let y = q.y;
    let arm = select(arm_in.x,arm_in.y,dx>0.0);
    let sleeve = band(x-(259.0+0.125*(y-700.0)),90.0,190.0)*smoothstep(790.0,962.0,y);
    var d = vec2<f32>(-side*sleeve*(9.0*arm + 2.0*breath), sleeve*(11.0*arm + 2.0*breath)*band(y-1000.0,150.0,380.0));
    // Dancing: the arms swing sideways with the body, fixed at the shoulder.
    d.x -= u.hair.y*16.0*smoothstep(770.0,1050.0,y);
    // Shrug: forearms come up and out, the shoulder joint stays.
    let raise = lift*smoothstep(770.0,1000.0,y)*smoothstep(95.0,190.0,x);
    d += vec2<f32>(-side*raise*14.0, raise*34.0);
    return d;
}

// Torso and chest motion at screen point q, shared by every part.
fn posture_shift(q: vec2<f32>, neck_x: f32, head: f32, breath: f32) -> vec2<f32> {
    let dx = q.x-neck_x;
    let torso = band(dx,225.0,320.0)*band(q.y-776.0,155.0,348.0);
    let chest = band(q.y-865.0,55.0,165.0)*band(dx,145.0,225.0);
    return vec2<f32>(-torso*(head*3.4+dx*0.006*breath) - chest*u.hair.z*16.0,
        torso*u.body.z + chest*(2.1*breath + 3.1*u.body.w));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    // Screen coordinates stay level when the layer UV rotates.
    if in.screen_y > (FLOOR-627.0)/1400.0+0.5 {
        return vec4<f32>(0.0);
    }
    return shade(in);
}

fn shoulder_lift(p: vec2<f32>, neck_x: f32, shoulders: f32) -> f32 {
    return shoulders*9.0*band(abs(p.x-neck_x)-215.0,50.0,120.0)*band(p.y-700.0,70.0,190.0);
}

fn shade(in: VsOut) -> vec4<f32> {
    let kind_id = i32(placement.params.x + 0.5);
    // Skull and torso follow the smoothed posture, not the raw head signal.
    let head = select(u.motion0.x, placement.signals.x, kind_id == 4 || kind_id == 2);
    let nod = select(u.motion0.y, placement.signals.y, kind_id == 4);
    let turn = u.motion0.z;
    let contact = u.motion0.w;
    let blink = u.motion1.x;
    let mouth = clamp(u.motion1.y,0.0,1.0);
    let breath = u.motion1.z;
    let neck = u.lip_neck.zw;
    let kind = i32(placement.params.x + 0.5);
    let s = placement.signals;
    var p = (in.uv-0.5)*1400.0+627.0;
    let dx = p.x-neck.x;
    let side = select(-1.0,1.0,dx>0.0);
    let x = abs(dx);
    let y = p.y;

    // Shared posture: torso and breathing.
    let rest_p = p;
    p += posture_shift(rest_p, neck.x, head, breath);

    let hair = smoothstep(197.0,365.0,x)*smoothstep(200.0,590.0,y);

    if kind == 1 {
        // One layer per tail (params.y: -1 left, 1 right). Signals: how far
        // root, middle and tip trail behind the head (the tip latest), and a loose
        // vertical spring that lets the curls stretch and coil again.
        let hand = placement.params.y;
        let k = clamp((y-230.0)/900.0,0.0,1.0);
        let a = s.x;
        let b = s.y;
        let c = s.z;
        var lag = mix(0.0,a,smoothstep(0.0,0.34,k));
        lag = mix(lag,b,smoothstep(0.26,0.67,k));
        lag = mix(lag,c,smoothstep(0.59,1.0,k));
        let free = smoothstep(0.0,0.45,k);
        p.x -= free*(25.0*lag + hand*4.0*breath);
        // Gravity: positive stretch pulls the strands long and opens the curls.
        let stretch = clamp(s.w,-1.2,1.2);
        p.y -= stretch*15.0*k*k + 3.0*breath*free;
        p.x -= hand*stretch*2.6*sin(y*0.024)*free;
    }
    if kind == 2 {
        // Shoulders rise and sink on their own, neck, harness and waist stay put.
        p.y += shoulder_lift(rest_p,neck.x,s.y);
    }
    if kind == 3 {
        p += sleeve_shift(rest_p, neck.x, u.body.xy, s.w, breath);
        // The loose hem trails the arm, below the hooks of the pendants.
        let hem = smoothstep(990.0,1230.0,y);
        p.x -= hem*(select(s.x,s.y,dx>0.0) - s.z)*11.0;
        // The art stops around row 1248; its last rows are soft. Where a lifted sleeve would show that cut,
        // the cloth continues: mirrored there, sheared to keep the folds running
        // down and outward.
        let over = p.y-1243.0;
        if over>0.0 {
            p.y = 1243.0-over;
            p.x -= side*over*0.45;
        }
    }

    // Shared posture: head turn and face parallax, tapering into the body.
    // The head turns on top of the neck through its parent transform (character.json).
    // The neck stays straight and only leans a few pixels towards the head.
    if kind == 2 {
        p.x -= 3.0*head*(1.0-smoothstep(480.0,610.0,y));
    }
    // Head turn: skull and scalp hair move like the front of a ball. The middle
    // travels most, the outline stays, so the far side narrows and the near widens.
    if kind == 4 || kind == 9 || kind == 5 {
        // Locks inherit the cap transform. Match its warp at the roots too.
        let cap = kind != 4;
        let yaw = select(select(s.z, s.x, cap), s.w, kind == 5);
        let across = clamp((p.x-neck.x)/select(170.0,205.0,cap),-1.0,1.0);
        let chin = 1.0-smoothstep(530.0,640.0,p.y);
        p.x -= yaw*select(26.0,34.0,cap)*(1.0-across*across)*chin;
    }
    if kind == 11 {
        // Brows ride on the face (same turn as the skull) and carry the mood:
        // raised lifts the whole arch, frowning lowers the inner ends and knits them.
        let mood = placement.signals.x;
        let inner = 1.0-smoothstep(36.0,100.0,abs(p.x-neck.x));
        let across = clamp((p.x-neck.x)/170.0,-1.0,1.0);
        let turned = placement.signals.y*26.0*(1.0-across*across) + head*5.0;
        let down = max(-mood,0.0);
        // A wink pulls the brow over the closed eye down a little.
        let shut = step(neck.x,p.x)*placement.signals.z*blink;
        p.y += max(mood,0.0)*(9.0 + 2.0*inner) - down*(15.0*inner - 4.0) - nod*1.5 - placement.signals.w*7.0 - shut*7.0;
        p.x += side*down*4.0 - turned;
        return sample_art(p);
    }
    let face = band(p.x-neck.x,106.0,201.0)*band(p.y-394.0,83.0,177.0);
    // Only the face features turn inside the skull; hair gets its depth from parallax.
    if kind == 4 {
        p.x -= face*head*5.0;
        p.y -= face*(nod*1.5 + placement.signals.y*7.0);
    }

    if kind == 5 {
        // Undo head motion in the hanging section only. The skull pivot
        // is in art coordinates, distinct from the neck landmark.
        // lockRoll leaves a small critically damped fraction of the tilt.
        let pivot = (vec2<f32>(0.505,0.4129)-0.5)*1400.0 + 627.0;
        var contact_p = turn_about(rest_p,pivot,radians(s.x));
        contact_p.y += 0.85*s.y;
        let weight = smoothstep(430.0,665.0,mix(rest_p.y,contact_p.y,0.5));
        let lift = shoulder_lift(contact_p,neck.x,s.z);
        contact_p += posture_shift(contact_p,neck.x,head,breath);
        contact_p.y += lift;
        p = mix(p,contact_p,weight);
    }
    if kind == 6 {
        // The bows ride on the turning head: both travel with it, the one turning
        // away gets narrower and the approaching one wider.
        let side6 = select(-1.0,1.0,dx>0.0);
        let knot = select(443.0,813.0,dx>0.0);
        p.x = knot + (p.x - s.w*14.0 - knot)/(1.0 - side6*s.w*0.18);
        let pivot = vec2<f32>(select(443.0,813.0,dx>0.0),152.0);
        let w = smoothstep(30.0,230.0,distance(p,pivot));
        let bow = select(s.x,s.y,dx>0.0);
        p = turn_about(p, pivot, w*(0.16*(bow - s.z) + 0.012*bow*side));
    }
    if kind == 7 {
        // Pinned by the stud in the ear lobe.
        // One layer per ear (params.y: -1 left, 1 right). Signals: swing, head roll,
        // and the head turn and nod the skull uses, so the hook rides the lobe exactly.
        let ear = placement.params.y;
        if ear*dx<0.0 {
            return vec4<f32>(0.0);
        }
        let pivot = vec2<f32>(select(519.0,746.0,ear>0.0),454.0);
        var hook = pivot;
        var carry = vec2<f32>(0.0);
        for (var i = 0; i < 3; i++) {
            let across = clamp((hook.x-neck.x)/170.0,-1.0,1.0);
            let face = band(hook.x-neck.x,106.0,201.0)*band(hook.y-394.0,83.0,177.0);
            carry = vec2<f32>(-s.z*26.0*(1.0-across*across), -face*(nod*1.5 + s.w*7.0));
            hook = pivot - carry;
        }
        p = rest_p + carry;
        // Rigid and hanging from the lobe: undo the head roll, then swing.
        // A soft limit keeps a resonating swing from reaching the horizontal.
        let swing = 0.5*tanh(s.x/0.5);
        let angle = 0.01745*s.y + swing;
        p = turn_about(p, pivot, angle*smoothstep(0.0,4.0,p.y-pivot.y));
    }
    if kind == 8 {
        if y > 780.0 && x < 160.0 {
            return vec4<f32>(0.0);
        }
        var pivot = vec2<f32>(634.0,652.0);
        var angle = 0.5*tanh(s.x/0.5);
        let sleeve = x > 120.0;
        if sleeve {
            pivot = vec2<f32>(select(387.0,869.0,dx>0.0),972.0);
            angle = 0.5*tanh(select(s.y,s.z,dx>0.0)/0.5);
        }
        // Each chain moves as one piece with the spot it is hooked to: find where
        // that spot is on screen and take over its motion for the whole chain.
        var hook = pivot;
        var carry = vec2<f32>(0.0);
        for (var i = 0; i < 3; i++) {
            carry = posture_shift(hook, neck.x, head, breath);
            if sleeve {
                carry += sleeve_shift(hook, neck.x, u.body.xy, s.w, breath);
            }
            hook = pivot - carry;
        }
        p = rest_p + carry;
        p = turn_about(p, pivot, clamp(angle,-0.6,0.6)*smoothstep(0.0,30.0,p.y-pivot.y));
    }
    if kind != 4 {
        return sample_art(p);
    }

    // Two mouth poses. Keep the smile corners attached when widening the lip line.
    let loud = smoothstep(0.65,0.96,mouth);
    let rel = p-u.lip_neck.xy;
    // Lip shape from speech: form < 0 purses the mouth (O, U), > 0 spreads it (I, E).
    let form = u.extra.w;
    let round_lips = max(-form,0.0);
    let spread = max(form,0.0);
    let near = band(rel.y,14.0,47.0)*band(rel.x,38.0,83.0);
    let widen = (1.0+0.38*loud*near)*(1.0+(0.3*spread-0.38*round_lips)*near);
    let lip = rel.x/(u.taps_eye.w*widen);
    let arch = max(0.0,1.0-lip*lip);
    let shape = mix(arch,sqrt(arch),round_lips);
    let line = u.lip_neck.y+u.extra.x*shape;
    let delta = p.y-line;
    let gap = mouth*mix(shape,shape*(1.0+0.38*lip*lip),loud)*(1.0+0.35*round_lips-0.35*spread);
    let top = -(4.0+4.0*loud)*gap;
    let bottom = (15.0+11.0*loud)*gap;
    var q = p;
    q.x = u.lip_neck.x+rel.x/widen;
    q.y -= select(top,bottom,delta>0.0)*band(delta,2.0,60.0);
    var c = sample_art(q);
    if gap>0.001 {
        let opening = smoothstep(top-1.0,top+0.5,delta)*(1.0-smoothstep(bottom-0.5,bottom+1.0,delta));
        let tongue = bottom-(7.0+4.0*loud)*gap*band(lip,0.2,0.87);
        var inside = mix(vec3<f32>(0.265,0.06,0.12),vec3<f32>(0.98,0.49,0.54),smoothstep(tongue-1.1,tongue+1.1,delta));
        let teeth = top+(3.0+3.0*loud)*gap;
        inside = mix(inside,vec3<f32>(1.0,0.94,0.92),smoothstep(0.45,0.9,mouth)*(1.0-smoothstep(teeth-0.5,teeth+0.5,delta)));
        let edge = smoothstep(0.0,1.5,min(delta-top,bottom-delta));
        inside = mix(vec3<f32>(0.31,0.065,0.09),inside,edge);
        c = vec4<f32>(mix(c.rgb,inside*c.a,opening*smoothstep(0.0,0.08,gap)),c.a);
    }
    let center = select(u.eyes_lr.xy,u.eyes_lr.zw,p.x>neck.x);
    let e = (p-center)*44.0/u.taps_eye.z;
    if abs(e.x)<76.0 && abs(e.y)<48.0 {
        // A rigid iris behind the lid. Keep the outer lashes in face space.
        let moved = e-vec2<f32>(turn*4.0,1.5*nod-2.7*contact);
        let lid_top = -23.0+0.008*e.x*e.x;
        let lid_base = 24.0-0.009*e.x*e.x;
        let aperture = smoothstep(lid_top,lid_top+3.0,e.y)*(1.0-smoothstep(lid_base-2.0,lid_base,e.y));
        let white = mix(vec3<f32>(0.60,0.52,0.62),vec3<f32>(1.0,0.98,1.0),smoothstep(-22.0,12.0,e.y));
        let base = mix(c.rgb,white,band(length(e),25.0,27.0));
        let iris = sample_art(center+moved*u.taps_eye.z/44.0).rgb;
        var rgb = mix(c.rgb,mix(base,iris,band(length(moved),23.5,24.8)),aperture);
        let outward = e.x*side;
        let lash = 11.0-0.009*e.x*e.x;
        // Winking closes only the eye on the right of the picture.
        let closing = select(blink,0.0,placement.signals.w>0.5 && p.x<neck.x);
        let upper = mix(-42.0,lash,closing);
        let lower = mix(35.0,lash,closing);
        let zone = length(vec2<f32>((outward-5.0)/57.0,(e.y+3.0)/37.0));
        let mask = band(zone,0.96,1.09);
        let closed = max(1.0-smoothstep(upper-1.5,upper+1.5,e.y),smoothstep(lower-1.5,lower+1.5,e.y));
        let skin = u.skin_lighting.rgb*mix(0.97,1.016,smoothstep(-32.0,24.0,e.y));
        rgb = mix(rgb,skin,mask*max(closed,smoothstep(0.82,1.0,closing)));
        let eyelash = band(e.y-upper,1.35,3.8)*band(outward-2.0,34.0,48.0);
        rgb = mix(rgb,vec3<f32>(0.18,0.055,0.12),eyelash*smoothstep(0.15,0.5,closing));
        c = vec4<f32>(rgb,c.a);
    }
    return c;
}
