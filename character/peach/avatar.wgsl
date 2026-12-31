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

// Keep the rig editable in HoodTuber's 1254 square while tracing at the native resolution.
const px = 2048.0 / 1254.0;
fn art(p: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(art_tex, samp, p / 2048.0, 0.0);
}

// Two 192 px iris cutouts, left then right, at the resolution of the painted inset.
fn heart_iris(d: vec2<f32>, right: bool, power: f32) -> vec4<f32> {
    let center = vec2<f32>(select(96.0, 288.0, right), 96.0);
    let local = (d - vec2<f32>(0.0, 5.0)) * 1.76;
    if abs(local.x) >= 96.0 || abs(local.y) >= 96.0 { return vec4<f32>(0.0); }
    let inset = textureSampleLevel(art_tex, samp, (center + local) / vec2<f32>(384.0, 192.0), 0.0);
    let lit = min(vec3<f32>(inset.a), inset.rgb * (0.90 + 0.23 * power));
    return vec4<f32>(lit, inset.a) * smoothstep(0.0, 0.68, power);
}

fn eye(p: vec2<f32>, base: vec4<f32>, right: bool) -> vec4<f32> {
    let center = select(u.eyes_lr.xy, u.eyes_lr.zw, right)*px;
    let d = (p-center)*(44.0/u.taps_eye.z);
    let side = select(-1.0,1.0,right);
    let x = side*d.x;
    let y = d.y+0.16*d.x;
    if x < -90.0 || x > 124.0 || abs(y)>85.0 { return base; }

    // Shift the iris inside the inked lash line. Taper at the corners and lash roots.
    let power = placement.signals.w;
    let listening = smoothstep(0.0, 0.68, power);
    let contact = max(u.motion0.w, listening);
    let gaze = u.motion0.z*(1.0-contact);
    let iris = band(x,31.0,63.0)*band(y-2.0,26.0,57.0);
    let offset = vec2<f32>(7.0*gaze, 3.0*mix(u.motion0.y,-0.08,listening)-5.0*contact-1.6*gaze)
               + vec2<f32>(11.0,-10.0)*u.extra.z*(1.0-u.motion0.w);
    let overlay = placement.params.y > 0.5;
    var color = base;
    if overlay {
        color = heart_iris(d - iris * offset, right, power);
    } else {
        color = vec4<f32>(art(p-iris*offset).rgb, base.a);
    }
    let blink = max(u.extra.w, u.motion1.x*select(1.0,1.0-u.hair.z,right));
    if blink<0.001 { return color; }

    // The two outer corners and the tips of the bangs differ in the source.
    // Trace the upper fringe and lower lashes independently in the source square.
    let s = p.x;
    var top = 0.0;
    var bottom = 0.0;
    var edge = 0.0;
    var fringe = 0.0;
    if right {
        top = 641.0-1.6*(s-1060.0);
        if s>1096.0 { top = 583.4-0.44*(s-1096.0); }
        if s>1159.0 { top = 555.7+0.13*(s-1159.0); }
        if s>1204.0 { top = 561.55+0.48*(s-1204.0); }
        if s>1227.0 { top = 572.59+1.12*(s-1227.0); }
        if s>1237.0 { top = 604.0+0.22*(s-1237.0); }
        bottom = min(697.0-0.008*min(0.0,s-1149.0)*min(0.0,s-1149.0),620.0-0.35*(s-1256.0)+max(0.0,1230.0-s)*1.6);
        edge = 1237.4-s-0.12*max(p.y-610.0,0.0);
        fringe = min(s-(1188.0-0.45*(596.0-p.y)),1188.6-s-0.08*(596.0-p.y));
        fringe = min(fringe,596.0-p.y);
    } else {
        top = 685.0-0.6*(s-768.0);
        if s>777.0 { top = 657.0-0.46*(s-779.0); }
        if s>793.0 { top = 631.0-0.21*(s-793.0); }
        if s>846.0 { top = 609.0+0.21*(s-846.0); }
        if s>905.0 { top = 621.39+0.51*(s-905.0); }
        if s>931.0 { top = 634.65+1.19*(s-931.0); }
        bottom = min(738.0-0.009*max(0.0,s-887.0)*max(0.0,s-887.0),690.0+0.53*(s-779.0));
        edge = s-781.0-0.255*max(683.0-p.y,0.0)-0.47*max(p.y-683.0,0.0);
        fringe = min(s-(856.0-0.61*(643.0-p.y)),856.0-s-0.235*(643.0-p.y));
        fringe = min(fringe,643.0-p.y);
    }
    let zone = smoothstep(top-4.0,top+1.0,p.y)*(1.0-smoothstep(bottom-1.0,bottom+10.0,p.y))*
        smoothstep(-1.3,1.3,-fringe);
    let hair = 1.0-smoothstep(-1.0,1.0,edge);
    let lid = 21.0-0.0037*(x-14.0)*(x-14.0);
    let high = mix(-76.0,lid,blink);
    let low = mix(67.0,lid,smoothstep(0.42,1.0,blink));
    let cover = max(smoothstep(0.82,1.0,blink),max(1.0-smoothstep(high-2.0,high+1.5,y),smoothstep(low-2.0,low+2.0,y)));
    let thickness = 1.0+3.0*band(x-35.0,22.0,79.0);
    let lash = band(y-high,thickness-0.7,thickness+1.0)*band(x-22.0,57.0,68.0);
    let flick = band(y-high+0.42*(x-62.0),0.4,2.1)*band(x-72.0,8.0,14.0);
    let shade = band(y-high+4.0,3.0,14.0)*band(x-22.0,48.0,72.0);
    let line = max(lash,flick)*smoothstep(0.12,0.45,blink);
    if overlay {
        // Keep exactly the amount of the iris left visible by both lid and lashes.
        return color * mix(1.0, (1.0-cover)*(1.0-line), zone);
    }
    let skin = mix(u.skin_lighting.rgb - vec3<f32>(0.009,0.069,0.049)*smoothstep(3.0,63.0,y),art(p+vec2<f32>(side*23.0,0.0)).rgb,hair);
    let ink = vec3<f32>(0.205,0.111,0.109);
    let contour = mix(skin,vec3<f32>(0.35,0.19,0.15),0.84*band(edge,0.4,1.65));
    let shut = mix(color.rgb,contour-vec3<f32>(0.025,0.056,0.038)*shade,cover);
    return vec4<f32>(mix(color.rgb,mix(shut,ink,line),zone), color.a);
}

fn lips(p: vec2<f32>, base: vec3<f32>) -> vec3<f32> {
    let d = p-u.lip_neck.xy*px;
    let amount = clamp(u.motion1.y*u.body.w,0.0,1.25);
    if amount<0.001 || abs(d.x)>52.0 || abs(d.y)>60.0 { return base; }
    let y = d.y+0.133*d.x;
    let form = u.hair.w;
    let width = u.taps_eye.w*px*(1.0+amount*(0.39+0.48*form));
    let x = d.x/width;
    let shape = sqrt(max(0.0,1.0-x*x));
    let curve = u.extra.x*px*(1.0-smoothstep(0.0,0.84,amount));
    let top = (curve*shape-10.0*amount)*shape;
    let bottom = (curve*shape+amount*(27.0-7.0*form))*shape;
    let clear = band(d.x,21.0,26.0)*band(y+4.0,7.0,13.0);
    let paper = mix(base,art(p+vec2<f32>(0.0,20.0)).rgb,clear);
    let edge = min(min(y-top,bottom-y),width-abs(d.x))-max(0.0,abs(d.x)-width);
    let tongue = smoothstep(0.5,3.5,y-bottom+amount*(13.0-12.0*x*x));
    let teeth = smoothstep(0.35,0.86,amount)*(1.0-smoothstep(3.0,5.0,y-top))*smoothstep(-1.0,0.1,form);
    let inside = mix(mix(vec3<f32>(0.41,0.13,0.19),vec3<f32>(1.0,0.55,0.60),tongue),vec3<f32>(1.0,0.955,0.91),teeth);
    let paint = mix(vec3<f32>(0.32,0.13,0.14),inside,smoothstep(0.2,2.0,edge));
    return mix(base,mix(paper,paint,smoothstep(-1.8,0.0,edge)),smoothstep(0.0,0.12,amount));
}


// Ground contact traced in source pixels. The two shoes sit at different heights.
// Composite black behind the premultiplied character after lighting, in canvas space.
fn floor_shadow(p: vec2<f32>) -> f32 {
    let x = p.x;
    if p.y<1840.0 || x<458.0 || x>1588.0 { return 0.0; }
    var top = 1845.0;
    var bottom = 0.0;
    if x<540.0 {
        let t = (x-540.0)/80.0;
        let arc = sqrt(max(0.0,1.0-t*t));
        top = 1956.0-23.0*arc;
        bottom = 1956.0+16.0*arc;
    } else {
        top = 1933.0-88.0*smoothstep(540.0,930.0,x);
        bottom = 1972.0-36.0*smoothstep(540.0,888.0,x);
    }
    if x>888.0 {
        let d = x-888.0;
        bottom = 1936.0+(0.000162+0.00000015*d)*d*d;
    }
    if x>1360.0 {
        let t = clamp((x-1360.0)/120.0,0.0,1.0);
        bottom = 1987.86+t*(30.38+t*(-7.84-4.9*t));
    }
    if x>1140.0 {
        top = 1845.0+117.0*smoothstep(1140.0,1480.0,x);
    }
    if x>1480.0 {
        let t = (x-1480.0)/106.0;
        let arc = sqrt(max(0.0,1.0-t*t));
        top = 1985.0-23.0*arc;
        bottom = 1985.0+20.5*arc;
    }
    let inside = min(min(p.y-top,bottom-p.y),min(x-460.0,1586.0-x));
    return smoothstep(-1.9,1.9,inside);
}

// Ceiling right above both sneakers and laces so the shoes stay 100% static on the floor.
fn shoe_ceiling(x: f32) -> f32 {
    let y_left = 1696.0 + 0.36 * max(x - 540.0, 0.0);
    let y_right = 1714.0 + 0.08 * max(1490.0 - x, 0.0);
    let tl = smoothstep(820.0, 910.0, x);
    let tr = smoothstep(1070.0, 1150.0, x);
    return mix(mix(y_left, 1795.0, tl), y_right, tr);
}

fn turn(p: vec2<f32>, a: f32) -> vec2<f32> {
    return vec2<f32>(cos(a)*p.x + sin(a)*p.y, cos(a)*p.y - sin(a)*p.x);
}

fn inked(edge: f32, fill: vec3<f32>, width: f32) -> vec4<f32> {
    let alpha = 1.0 - smoothstep(width - 1.4, width + 1.4, edge);
    let rgb = mix(fill, vec3<f32>(0.29, 0.135, 0.18), smoothstep(-1.4, 1.4, edge));
    return vec4<f32>(rgb * alpha, alpha);
}

fn pondering(p: vec2<f32>, t: f32) -> vec4<f32> {
    let q = p - vec2<f32>(1695.0, 157.0 + 9.0 * sin(t * 2.1));
    var cloud = length(q - vec2<f32>(-145.0, 2.0)) - 88.0;
    cloud = min(cloud, length(q - vec2<f32>(-75.0, -43.0)) - 105.0);
    cloud = min(cloud, length(q - vec2<f32>(53.0, -39.0)) - 112.0);
    cloud = min(cloud, length(q - vec2<f32>(143.0, 4.0)) - 89.0);
    cloud = min(cloud, length(q - vec2<f32>(65.0, 47.0)) - 93.0);
    cloud = min(cloud, length(q - vec2<f32>(-64.0, 44.0)) - 103.0);
    cloud = min(cloud, length(q - vec2<f32>(-173.0, 150.0)) - 26.0);
    cloud = min(cloud, length(q - vec2<f32>(-232.0, 194.0)) - 13.0);
    let shade = smoothstep(31.0, 119.0, q.y) * smoothstep(-22.0, -14.0, cloud);
    let paper = vec3<f32>(1.0, 0.984, 0.935) - vec3<f32>(0.02, 0.12, 0.10) * shade;
    let bubble = inked(cloud, paper, 9.0);

    // First a question, then a small flash of recognition.
    let beat = t * 3.2;
    let m = turn(q - vec2<f32>(-60.0, -29.0 - 20.0 * max(0.0, sin(beat))), -0.15 + 0.09 * sin(beat));
    let hook = select(abs(length(m) - 46.0), length(m + vec2<f32>(46.0, 0.0)), m.y > 0.0 && m.x < 0.0);
    let stem = length(vec2<f32>(m.x, m.y - clamp(m.y, 46.0, 63.0)));
    let dot_dist = length(m - vec2<f32>(0.0, 114.0)) - 2.0;
    let question = inked(min(hook, min(stem, dot_dist)) - 14.0, vec3<f32>(1.0, 0.44, 0.61), 7.0);

    let pop = max(0.0, -sin(beat));
    let b = turn(q - vec2<f32>(65.0, 0.0 - 18.0 * pop), 0.19 + 0.08 * pop);
    let bar = length(vec2<f32>(b.x, b.y - clamp(b.y, -59.0, 25.0))) - (17.0 - 0.10 * b.y);
    let point = length(b - vec2<f32>(0.0, 80.0)) - 18.0;
    let bang = inked(min(bar, point), vec3<f32>(1.0, 0.73 + 0.12 * pop, 0.22), 7.0);
    return question + bang + bubble * (1.0 - question.a - bang.a);
}

fn over(front: vec4<f32>, back: vec4<f32>) -> vec4<f32> {
    return front + back * (1.0 - front.a);
}

// Local coordinates point to the right, with the sheep facing left.
fn sheep(p: vec2<f32>, jump: f32, step: f32) -> vec4<f32> {
    if abs(p.x) > 140.0 || abs(p.y) > 108.0 { return vec4<f32>(0.0); }
    let ink = vec3<f32>(0.28, 0.17, 0.24);
    let fleece = vec3<f32>(1.0, 0.985, 0.91);
    let feet = turn(vec2<f32>(abs(p.x) - 36.0, p.y - 37.0), -0.88 * jump + 0.28 * step);
    let leg = length(vec2<f32>(feet.x, feet.y - clamp(feet.y, 0.0, 34.0)));
    let legs = inked(leg - 6.0, ink, 4.0);
    let x = abs(p.x - 6.0);
    var wool = length(vec2<f32>(x * 0.75, p.y)) - 53.0;
    wool = min(wool, length(p - vec2<f32>(6.0, -37.0)) - 33.0);
    wool = min(wool, length(vec2<f32>(x - 40.0, p.y + 26.0)) - 32.0);
    wool = min(wool, length(vec2<f32>(x - 54.0, p.y - 8.0)) - 30.0);
    wool = min(wool, length(vec2<f32>(x - 29.0, p.y - 32.0)) - 27.0);
    wool = min(wool, length(p - vec2<f32>(93.0, -11.0)) - 15.0);
    let shade = smoothstep(8.0, 50.0, p.y) * smoothstep(-17.0, -9.0, wool);
    let body = inked(wool, mix(fleece, vec3<f32>(0.87, 0.80, 0.89), shade), 6.0);

    let h = p - vec2<f32>(-65.0, -7.0);
    let ear = turn(vec2<f32>(abs(h.x) - 43.0, h.y + 12.0), 0.48 - 0.35 * jump);
    let ears = inked(length(vec2<f32>(ear.x, ear.y * 1.8)) - 20.0, vec3<f32>(0.92, 0.57, 0.58), 5.5);
    let muzzle = vec2<f32>(abs(h.x + 5.0), h.y);
    let cheek = band(length(muzzle - vec2<f32>(25.0, 16.0)), 5.0, 10.0);
    var face = mix(vec3<f32>(0.46, 0.34, 0.40), vec3<f32>(1.0, 0.61, 0.66), cheek);
    let eye_dot = length(muzzle - vec2<f32>(17.0, 2.0)) - 5.2;
    let nose = length(vec2<f32>(muzzle.x, (muzzle.y - 17.0) * 1.4)) - 5.0;
    face = mix(face, fleece, 1.0 - smoothstep(-1.0, 1.0, min(eye_dot, nose)));
    let head = inked(length(vec2<f32>(h.x, h.y * 0.91)) - 38.0, face, 6.0);
    let tuft = min(length(vec2<f32>(abs(h.x) - 19.0, h.y + 31.0)) - 18.0,
                   length(h + vec2<f32>(0.0, 44.0)) - 20.0);
    return over(inked(tuft, fleece, 5.0), over(head, over(ears, over(body, legs))));
}

fn dozing(p: vec2<f32>, t: f32) -> vec4<f32> {
    let q = p - vec2<f32>(1745.0, 337.0);
    if abs(q.x) > 400.0 || q.y > 32.0 { return vec4<f32>(0.0); }
    let post = length(vec2<f32>(abs(q.x) - 63.0, q.y - clamp(q.y, -78.0, 0.0))) - 11.0;
    let rail = length(vec2<f32>(q.x - clamp(q.x, -87.0, 87.0), abs(q.y + 39.0) - 18.0)) - 9.0;
    let wood = vec3<f32>(0.92, 0.61, 0.42);
    var scene = over(inked(rail, wood, 5.0), inked(post, wood * 0.87, 5.0));

    // Two alternating phases keep a lamb in view as its neighbour lands.
    for (var i = 0; i < 2; i++) {
        let phase = fract(t / 3.8 + f32(i) * 0.5);
        let x = 285.0 - 570.0 * phase;
        let fade = band(x, 185.0, 280.0);
        if fade > 0.0 {
            let jump = max(0.0, 1.0 - (x * x) / (228.0 * 228.0));
            let stride = sin(phase * 37.7);
            let center = vec2<f32>(x, -63.0 - 164.0 * jump - 6.0 * abs(stride));
            let pose = turn(q - center, 0.002 * clamp(x, -150.0, 150.0) * jump);
            scene = over(sheep(pose / 0.84, jump, stride) * fade, scene);
        }
    }
    return scene;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let neck = u.lip_neck.zw*px;
    var p = (in.uv-0.5)*2200.0 + vec2<f32>(1024.0,1010.0);
    let thinking = u.extra.z;
    let sleeping = u.extra.w;
    if placement.params.x > 0.5 {
        if thinking + sleeping <= 0.0 { return vec4<f32>(0.0); }
        let time = placement.signals.x;
        var marks = vec4<f32>(0.0);
        if thinking > 0.0 {
            // Only the thought bubble follows the head. Keep the fence still.
            let drift = clamp(51.0 * placement.signals.y + 57.0 * u.hair.x, -175.0, 164.0);
            marks += pondering(p - vec2<f32>(drift, 0.0), time) * thinking;
        }
        if sleeping > 0.0 { marks += dozing(p, time) * sleeping; }
        return marks;
    }
    let overlay = placement.params.y > 0.5;
    if overlay && placement.signals.w <= 0.0 { return vec4<f32>(0.0); }
    let ground = floor_shadow(p)*u.extra.y;

    // Grounded motion: rigid leg pivots + soft hoodie/sleeve sway — strictly 0 on both shoes.
    let sway = placement.signals.x;
    let leg_rock = placement.signals.y;
    let hoodie_morph = placement.signals.z;
    let p0 = p;
    let dx0 = p0.x - neck.x;
    let x0 = abs(dx0);
    let side0 = select(-1.0, 1.0, dx0 > 0.0);
    let clearance = max(shoe_ceiling(p0.x) - p0.y, 0.0);
    let shoe_guard = smoothstep(0.0, 48.0, clearance);

    // Each pant leg moves as one rigid piece pivoting right at its static sneaker contact.
    let leg_pivot = select(vec2<f32>(540.0, 1715.0), vec2<f32>(1490.0, 1730.0), dx0 > 0.0);
    let leg_a = leg_rock * 0.026;
    let lv = p0 - leg_pivot;
    let leg_rot = leg_pivot + vec2<f32>(
        cos(leg_a) * lv.x + sin(leg_a) * lv.y,
        cos(leg_a) * lv.y - sin(leg_a) * lv.x
    );
    let p_leg = mix(p0, leg_rot, smoothstep(0.0, 55.0, clearance));

    // Upper body, loose hoodie fabric, and sleeves sway and morph smoothly above the seat.
    let seat = vec2<f32>(neck.x, 1760.0);
    let body_a = sway * 0.028;
    let sv = p0 - seat;
    var p_hoodie = seat + vec2<f32>(
        cos(body_a) * sv.x + sin(body_a) * sv.y,
        cos(body_a) * sv.y - sin(body_a) * sv.x
    );
    p_hoodie.x -= sway * 16.0;
    let fabric_w = smoothstep(980.0, 1220.0, p0.y) * smoothstep(0.0, 145.0, clearance);
    p_hoodie.x -= fabric_w * hoodie_morph * 18.0;
    p_hoodie.y += fabric_w * side0 * hoodie_morph * 6.0 * smoothstep(70.0, 260.0, x0);
    p_hoodie = mix(p0, p_hoodie, smoothstep(0.0, 150.0, clearance));

    // Separate the soft pink hoodie/sleeves from the solid outer pant legs along the sleeve edge.
    let hoodie_hw = 395.0 - 0.72 * max(p0.y - 1350.0, 0.0);
    let in_hoodie = 1.0 - smoothstep(hoodie_hw - 35.0, hoodie_hw + 55.0, x0)
                        * smoothstep(1300.0, 1380.0, p0.y);
    p = mix(p_leg, p_hoodie, in_hoodie);

    let dx = p.x-neck.x;
    let x = abs(dx);
    let y = p.y;
    let side = select(-1.0,1.0,dx>0.0);
    let roll = u.hair.x;
    let yaw = u.hair.y;
    let nod = mix(u.motion0.y, -0.08, smoothstep(0.0, 0.68, placement.signals.w)) * (1.0 - sleeping - 0.65 * thinking) - 0.52 * thinking + 1.28 * sleeping;
    let breath = u.motion1.z * (1.0 - sleeping);
    // Keep the crossed shoes grounded. Both sleeves taper into one pair of touching cuffs.
    let chest = band(y-1060.0,150.0,482.0)*band(x,340.0,462.0);
    p.y += chest*u.body.x;
    p.x -= chest*(dx*0.009*breath + 6.0*roll);
    let sleeve = band(x-(313.0-0.49*max(y-1260.0,0.0)),72.0,205.0)*band(y-1390.0,123.0,415.0)*shoe_guard;
    let tap = mix(u.body.y,u.body.z,smoothstep(-90.0,90.0,dx));
    p.x -= side*sleeve*(7.0*tap+2.4*breath)*smoothstep(42.0,160.0,x);
    p.y += (sleeve*12.0+band(x,83.0,287.0)*band(y-1670.0,40.0,180.0)*shoe_guard*6.0)*tap;
    // Fade rotation down the shoulders and into the hanging locks.
    let skull = 1.0-smoothstep(773.0,1185.0,p.y);
    let a = 0.079*roll*skull;
    let v = p-neck;
    p = neck+vec2<f32>(cos(a)*v.x+sin(a)*v.y,cos(a)*v.y-sin(a)*v.x);
    p -= skull*vec2<f32>(roll*12.0+yaw*8.0,24.0*nod-4.0*breath);
    let face = band(p.x-1020.0,174.0,385.0)*band(p.y-646.0,130.0,306.0);
    p -= face*vec2<f32>(yaw*18.0, nod*9.0);
    if overlay { return eye(p, vec4<f32>(0.0), p.x>neck.x); }
    var c = art(p);
    if face>0.0 {
        c = vec4<f32>(lips(p,eye(p,c,p.x>neck.x).rgb),c.a);
    }
    if u.skin_lighting.w>0.001 && c.a>0.0 {
        let dist = textureSampleLevel(rim_tex,samp,p/2048.0,0.0).r*85.0;
        let i = select(0,3,dx>0.0);
        let light = mix(mix(u.lights[i].rgb,u.lights[i+1].rgb,smoothstep(0.13,0.5,in.uv.y)),
                        u.lights[i+2].rgb,smoothstep(0.5,0.87,in.uv.y));
        c = vec4<f32>(min(vec3<f32>(c.a),c.rgb+light*(c.a*0.55*u.skin_lighting.w*exp(-dist/21.0))),c.a);
    }
    return vec4<f32>(c.rgb,c.a+ground*(1.0-c.a));
}
