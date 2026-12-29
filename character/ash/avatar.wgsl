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

fn rot2(p: vec2<f32>, pivot: vec2<f32>, a: f32) -> vec2<f32> {
    let v = p - pivot;
    let c = cos(a);
    let s = sin(a);
    return pivot + vec2<f32>(c * v.x + s * v.y, c * v.y - s * v.x);
}

// Keep the rig editable in HoodTuber's 1254 square while tracing at the native 2048 resolution.
const px = 2048.0 / 1254.0;
fn art(p: vec2<f32>) -> vec4<f32> {
    let c = textureSampleLevel(art_tex, samp, p / 2048.0, 0.0);
    return select(vec4<f32>(0.0), c, all(p >= vec2<f32>(0.0)) && all(p < vec2<f32>(2048.0)));
}

fn eye(p: vec2<f32>, base: vec3<f32>, right: bool, droop: f32) -> vec3<f32> {
    let center = select(u.eyes_lr.xy, u.eyes_lr.zw, right) * px;
    let d = (p - center) * (44.0 / u.taps_eye.z);
    let side = select(-1.0, 1.0, right);
    let x = side * d.x;
    let y = d.y + 0.047 * d.x;
    if x < -84.0 || x > 92.0 || abs(y) > 74.0 { return base; }

    // Subdued, calm iris tracking inside the inked lash line.
    let gaze = u.motion0.z * (1.0 - u.motion0.w);
    let iris = band(x, 28.0, 56.0) * band(y - 2.0, 22.0, 48.0);
    // Signed attention: positive looks up towards the cloud, negative lights the print.
    let offset = vec2<f32>(6.5 * gaze, 2.5 * u.extra.z - 4.5 * u.motion0.w - 0.6 * gaze)
               + vec2<f32>(9.0, -8.0) * max(u.extra.y, 0.0) * (1.0 - u.motion0.w);
    var rgb = art(p - iris * offset).rgb;
    // Close both eyes for the full sleep toggle, even during a wink.
    let raw_blink = max(u.extra.w, u.motion1.x * select(1.0, 1.0 - u.hair.z, right));
    let lid_state = max(raw_blink, droop * select(1.0, 1.0 - 0.6 * u.hair.z, right));
    if lid_state < 0.001 { return rgb; }

    // Trace each eye's lash aperture and hair boundary in native 2048 coordinates.
    let s = p.x;
    var top = 0.0;
    var bottom = 0.0;
    var edge = 0.0;
    if right {
        let dt = s - 1149.0;
        let db = s - 1145.0;
        top = 604.0 + 0.0072 * dt * dt;
        bottom = 700.0 - 0.0085 * db * db;
        edge = min(s - 1079.0 - 0.30 * max(654.0 - p.y, 0.0), 1216.0 - s);
    } else {
        let dt = s - 907.0;
        let db = s - 918.0;
        top = 612.0 + 0.0068 * dt * dt;
        bottom = 709.0 - 0.0085 * db * db;
        edge = min(s - 843.0, 983.0 - s - 0.35 * max(664.0 - p.y, 0.0));
    }
    var zone = smoothstep(top - 4.0, top + 1.5, p.y)
             * (1.0 - smoothstep(bottom - 1.5, bottom + 8.0, p.y))
             * smoothstep(-1.5, 1.5, edge);
    // A held blink needs to cover the fine lower lashes but keep the crease and fringe.
    let asleep = smoothstep(0.65, 1.0, u.extra.w);
    if asleep > 0.0 {
        let lower = select(712.0, 700.0, right);
        let dx = s - select(913.0, 1143.0, right);
        let outer = select(s - 848.0, 1207.0 - s, right);
        let inner = select(981.0 - s - 0.62 * max(652.0 - p.y, 0.0), s - 1076.0, right);
        let upper = select(620.0, 608.0, right) + 0.0052 * dx * dx;
        let under = lower - 0.0075 * dx * dx + 8.0;
        let mask = smoothstep(upper - 1.0, upper + 1.0, p.y)
                 * (1.0 - smoothstep(under - 6.0, under + 5.0, p.y))
                 * smoothstep(-1.0, 1.0, min(inner, outer));
        zone = mix(zone, mask, asleep);
    }
    let lid = 14.0 - 0.0032 * x * x;
    let high = mix(-56.0, lid, lid_state);
    let low = mix(54.0, lid, smoothstep(0.45, 1.0, raw_blink));
    let cover = max(
        smoothstep(0.84, 1.0, raw_blink),
        max(1.0 - smoothstep(high - 2.0, high + 1.5, y), smoothstep(low - 2.0, low + 2.0, y))
    );
    let skin = u.skin_lighting.rgb - vec3<f32>(0.008, 0.036, 0.028) * smoothstep(4.0, 50.0, y)
             - asleep * vec3<f32>(0.068, 0.076, 0.071) * (1.0 - smoothstep(-40.0, 12.0, y));
    let ink = vec3<f32>(0.09, 0.085, 0.085);
    let thickness = 1.6 + 2.6 * band(x - 6.0, 22.0, 62.0);
    let lash = band(y - high, thickness - 0.7, thickness + 1.0) * band(x - 2.0, 54.0, 66.0);
    let shade = band(y - high + 4.0, 3.0, 12.0) * band(x - 2.0, 44.0, 64.0);
    let shut = mix(rgb, skin - vec3<f32>(0.024, 0.036, 0.030) * shade, cover);
    let line = lash * smoothstep(0.08, 0.30, lid_state);
    return mix(rgb, mix(shut, ink, line), zone);
}

fn lips(p: vec2<f32>, base: vec3<f32>) -> vec3<f32> {
    let center = u.lip_neck.xy * px;
    let d = p - center;
    let amount = clamp(u.motion1.y * u.body.w, 0.0, 1.25);
    if amount < 0.001 || abs(d.x) > 64.0 || abs(d.y) > 60.0 { return base; }
    let y = d.y + 0.047 * d.x;
    let form = u.hair.w;
    let width = u.taps_eye.w * px * (1.0 + amount * (0.36 + 0.44 * form));
    let x = d.x / width;
    let shape = sqrt(max(0.0, 1.0 - x * x));
    let curve = u.extra.x * px * (1.0 - smoothstep(0.0, 0.84, amount));
    let top = (curve * shape - 8.5 * amount) * shape;
    let bottom = (curve * shape + amount * (23.0 - 5.5 * form)) * shape;
    // Erase the drawn closed-mouth ink cleanly using spotless skin above and below the mouth.
    let clear = band(d.x, 24.0, 32.0) * band(y, 8.0, 16.0);
    let clean_skin = mix(
        art(vec2<f32>(p.x, center.y - 18.0)).rgb,
        art(vec2<f32>(p.x, center.y + 22.0)).rgb,
        smoothstep(-14.0, 14.0, d.y)
    );
    let paper = mix(base, clean_skin, clear);
    let edge = min(min(y - top, bottom - y), width - abs(d.x)) - max(0.0, abs(d.x) - width);
    let tongue = smoothstep(0.5, 3.5, y - bottom + amount * (11.5 - 10.5 * x * x));
    let teeth = smoothstep(0.38, 0.88, amount) * (1.0 - smoothstep(3.0, 5.0, y - top)) * smoothstep(-1.0, 0.1, form);
    let inside = mix(
        mix(vec3<f32>(0.34, 0.13, 0.16), vec3<f32>(0.88, 0.48, 0.50), tongue),
        vec3<f32>(0.96, 0.94, 0.91),
        teeth
    );
    let paint = mix(vec3<f32>(0.15, 0.12, 0.12), inside, smoothstep(0.2, 2.0, edge));
    return mix(base, mix(paper, paint, smoothstep(-1.8, 0.0, edge)), smoothstep(0.0, 0.12, amount));
}

// Ceiling right above both sneakers and laces so the shoes stay 100% static on the floor.
fn shoe_ceiling(x: f32) -> f32 {
    let y_left = 1628.0 + 0.65 * max(x - 610.0, 0.0);
    let y_right = 1638.0 + 0.08 * max(1428.0 - x, 0.0);
    let tl = smoothstep(805.0, 895.0, x);
    let tr = smoothstep(1105.0, 1180.0, x);
    return mix(mix(y_left, 1718.0, tl), y_right, tr);
}

// Sample the original ink in garment space, so even the fine spikes follow the fabric.
fn print_mask(p: vec2<f32>, value: f32) -> f32 {
    let d = p - vec2<f32>(1035.0, 1170.0);
    let cords = band(abs(d.x) - 104.0, 8.0, 14.0) * band(d.y - 74.0, 14.0, 24.0);
    return smoothstep(0.27, 0.53, value) * (1.0 - cords)
         * band(d.x, 170.0, 184.0) * band(d.y, 182.0, 197.0);
}

fn lit_print(p: vec2<f32>, rgb: vec3<f32>, power: f32) -> vec3<f32> {
    let d = p - vec2<f32>(1035.0, 1170.0);
    if abs(d.x) > 226.0 || abs(d.y) > 240.0 { return rgb; }
    let ink = print_mask(p, rgb.g);
    var halo = 0.0;
    for (var i = 0; i < 8; i++) {
        let a = f32(i) * 2.4;
        let q = p + vec2<f32>(cos(a), sin(a)) * (5.0 + f32(i) * 2.6);
        halo += print_mask(q, art(q).g);
    }
    let spill = halo * 0.035 + 0.18 * band(length(d), 20.0, 220.0);
    let light = mix(rgb + vec3<f32>(0.0, 0.86, 0.8) * spill, vec3<f32>(0.49, 1.0, 0.94), ink);
    return mix(rgb, light, power);
}

// Warm paper, dark keyline and a shaded lower edge. All distances are in art pixels.
fn thought_cloud(p: vec2<f32>, t: f32) -> vec4<f32> {
    let bob = 10.0 * sin(t * 2.1);
    let q = p - vec2<f32>(1572.0, 158.0 + bob);
    var cloud = length(q - vec2<f32>(-124.0, 6.0)) - 76.0;
    cloud = min(cloud, length(q - vec2<f32>(-66.0, -36.0)) - 87.0);
    cloud = min(cloud, length(q - vec2<f32>(42.0, -38.0)) - 96.0);
    cloud = min(cloud, length(q - vec2<f32>(125.0, 5.0)) - 81.0);
    cloud = min(cloud, length(q - vec2<f32>(62.0, 44.0)) - 74.0);
    cloud = min(cloud, length(q - vec2<f32>(-47.0, 39.0)) - 88.0);
    let tail = min(length(q - vec2<f32>(-161.0, 131.0)) - 25.0,
                   length(q - vec2<f32>(-217.0, 174.0 - 0.5 * bob)) - 13.0);
    let edge = min(cloud, tail);
    let alpha = 1.0 - smoothstep(8.0, 11.0, edge);
    let pen = vec3<f32>(0.09, 0.085, 0.095);
    let paper = vec3<f32>(1.0, 0.974, 0.918) - vec3<f32>(0.14, 0.15, 0.16)
              * smoothstep(22.0, 96.0, q.y) * smoothstep(-18.0, -12.0, edge);
    var dots = 0.0;
    for (var i = -1; i <= 1; i++) {
        let beat = max(0.0, sin(t * 4.2 - f32(i) * 1.1));
        let center = vec2<f32>(f32(i) * 77.0, 10.0 - 26.0 * beat);
        dots = max(dots, 1.0 - smoothstep(20.0, 23.0, length(q - center) - 4.0 * beat));
    }
    let fill = (1.0 - smoothstep(-1.5, 1.5, edge)) * (1.0 - dots);
    return vec4<f32>(mix(pen, paper, fill) * alpha, alpha);
}

// Three round-ended Zs rise in a staggered rhythm, matching the tilt of the hood.
fn sleep_marks(p: vec2<f32>, t: f32) -> vec4<f32> {
    var edge = 1000.0;
    for (var i = 0; i < 3; i++) {
        let k = f32(i);
        let bob = sin(t * 1.25 - k * 0.9);
        let center = vec2<f32>(1430.0 + k * 117.0, 425.0 - k * 158.0 - 15.0 * bob);
        let q = rot2(p, center, -0.16 + 0.12 * bob) - center;
        let r = 24.0 + 13.0 * k;
        let bars = length(vec2<f32>(max(abs(q.x) - r, 0.0), abs(q.y) - r));
        let diag = clamp(0.5 * (q.x - q.y), -r, r);
        let slash = length(q - vec2<f32>(diag, -diag));
        edge = min(edge, min(bars, slash) - 0.25 * r);
    }
    let alpha = 1.0 - smoothstep(6.0, 9.0, edge);
    let rgb = mix(vec3<f32>(0.84, 0.88, 1.0), vec3<f32>(0.09, 0.085, 0.12), smoothstep(-1.5, 1.5, edge));
    return vec4<f32>(rgb * alpha, alpha);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let neck = u.lip_neck.zw * px;
    var p = (in.uv - 0.5) * 2200.0 + vec2<f32>(1035.0, 1025.0);

    // The overlay shares the base texture binding but draws only procedural marks.
    if placement.params.x > 1.5 {
        let s = placement.signals;
        if s.y + u.extra.w <= 0.0 { return vec4<f32>(0.0); }
        p.x -= 24.0 * s.z + 40.0 * u.hair.x + 6.5 * u.hair.y;
        p.y -= 20.0 * u.extra.z - 3.5 * u.motion1.z * (1.0 - u.extra.w);
        var marks = vec4<f32>(0.0);
        if s.y > 0.0 && p.y < 400.0 {
            marks += thought_cloud(p, s.x) * s.y;
        }
        if u.extra.w > 0.0 && p.y < 500.0 {
            marks += sleep_marks(p, s.x) * u.extra.w;
        }
        return marks;
    }

    // Static transparent black floor shadow extracted from the artwork.
    if placement.params.x > 0.5 {
        let sh = art(p).a * placement.signals.x;
        return vec4<f32>(0.0, 0.0, 0.0, sh);
    }

    // Subdued, cohesive emo posture: restrained arms, rigid following legs, subtle inner-thigh press, static shoes.
    let sway = placement.signals.x;
    let leg_follow = placement.signals.y;
    let hoodie_morph = placement.signals.z;
    let droop = placement.signals.w;
    let arm_drive = mix(sway, hoodie_morph, 0.35);
    let p0 = p;
    let dx0 = p0.x - neck.x;
    let x0 = abs(dx0);
    let side0 = select(-1.0, 1.0, dx0 > 0.0);
    let clearance = max(shoe_ceiling(p0.x) - p0.y, 0.0);
    let shoe_guard = smoothstep(0.0, 48.0, clearance);

    // Separate the loose hoodie/sleeves from the solid outer pant legs along the sleeve edge.
    let hoodie_hw = 395.0 - 0.96 * max(p0.y - 1298.0, 0.0);
    let in_hoodie = 1.0 - smoothstep(hoodie_hw - 35.0, hoodie_hw + 55.0, x0)
                        * smoothstep(1258.0, 1338.0, p0.y);

    // Two-bone rigid chain per leg: solid shoe around floor contact -> ankle hinge -> solid shin/knee.
    let shoe_a = leg_follow * 0.0065;
    let shin_a = leg_follow * 0.0115;
    let p_shoe_l = rot2(p0, vec2<f32>(730.0, 1865.0), shoe_a);
    let p_shoe_r = rot2(p0, vec2<f32>(1300.0, 1900.0), shoe_a);
    let p_shin_l = rot2(p_shoe_l, vec2<f32>(610.0, 1642.0), shin_a);
    let p_shin_r = rot2(p_shoe_r, vec2<f32>(1428.0, 1652.0), shin_a);

    // Pure rigid shoe below the ankle seam; pure rigid shin/knee above it; smooth across center folds.
    let ankle_t = smoothstep(0.0, 45.0, clearance);
    let t_side = smoothstep(910.0, 1140.0, p0.x);
    var p_leg = mix(mix(p_shoe_l, p_shin_l, ankle_t), mix(p_shoe_r, p_shin_r, ankle_t), t_side);

    // Very subtle localized cloth press right along the inner thigh where the sleeve rests on the pants.
    let d_seam = x0 - hoodie_hw;
    let inner_thigh = band(d_seam - 20.0, 28.0, 85.0)
                    * smoothstep(1275.0, 1365.0, p0.y)
                    * smoothstep(0.0, 95.0, clearance);
    let press_in = max(side0 * arm_drive, 0.0);
    let relax = max(-side0 * arm_drive, 0.0);
    p_leg.x -= inner_thigh * side0 * (press_in * 2.8 - relax * 1.0);
    p_leg.y -= inner_thigh * press_in * 2.0;

    // Upper body and sleeves move cohesively with restrained travel, anchored cleanly into the legs.
    let seat = vec2<f32>(neck.x, 1700.0);
    let body_a = sway * 0.014;
    var p_hoodie = rot2(p0, seat, body_a);
    p_hoodie.x -= sway * 5.0;
    let fabric_w = smoothstep(960.0, 1200.0, p0.y) * smoothstep(0.0, 145.0, clearance);
    p_hoodie.x -= fabric_w * hoodie_morph * 4.5;
    p_hoodie.y += fabric_w * side0 * hoodie_morph * 1.8 * smoothstep(70.0, 260.0, x0);
    p_hoodie = mix(p_leg, p_hoodie, smoothstep(0.0, 150.0, clearance));

    p = mix(p_leg, p_hoodie, in_hoodie);

    let dx = p.x - neck.x;
    let x = abs(dx);
    let y = p.y;
    let side = select(-1.0, 1.0, dx > 0.0);
    let roll = u.hair.x;
    let yaw = u.hair.y;
    let nod = u.extra.z;
    let breath = u.motion1.z * (1.0 - u.extra.w);

    // Deep, slow breathing & heavy shoulder sigh, strictly guarded above both shoes.
    let chest = band(y - 1100.0, 140.0, 380.0) * band(x, 320.0, 440.0);
    p.y += chest * u.body.x;
    p.x -= chest * (dx * 0.008 * breath + 4.0 * roll);
    let sleeve = band(x - (300.0 - 0.55 * max(y - 1240.0, 0.0)), 70.0, 190.0)
               * band(y - 1360.0, 110.0, 290.0) * shoe_guard;
    let tap = mix(u.body.y, u.body.z, smoothstep(-90.0, 90.0, dx));
    p.x -= side * sleeve * (3.2 * tap + 1.4 * breath) * smoothstep(42.0, 160.0, x);
    p.y += (sleeve * 5.5 + band(x, 75.0, 230.0) * band(y - 1540.0, 35.0, 130.0) * shoe_guard * 3.0) * tap;

    // Heavier, slower head tilt and brooding downward chin settle.
    let skull = 1.0 - smoothstep(760.0, 1100.0, p.y);
    let a = 0.068 * roll * skull;
    let v = p - neck;
    p = neck + vec2<f32>(cos(a) * v.x + sin(a) * v.y, cos(a) * v.y - sin(a) * v.x);
    p -= skull * vec2<f32>(roll * 9.0 + yaw * 6.5, 20.0 * nod - 3.5 * breath);
    let face = band(p.x - 1035.0, 165.0, 350.0) * band(p.y - 670.0, 125.0, 280.0);
    p -= face * vec2<f32>(yaw * 14.0, nod * 7.5);

    var c = art(p);
    if u.extra.y < 0.0 {
        c = vec4<f32>(lit_print(p, c.rgb, -u.extra.y), c.a);
    }
    if face > 0.0 {
        c = vec4<f32>(lips(p, eye(p, c.rgb, p.x > neck.x, droop)), c.a);
    }
    if u.skin_lighting.w > 0.001 && c.a > 0.0 {
        let dist = textureSampleLevel(rim_tex, samp, p / 2048.0, 0.0).r * 85.0;
        let i = select(0, 3, dx > 0.0);
        let light = mix(
            mix(u.lights[i].rgb, u.lights[i + 1].rgb, smoothstep(0.13, 0.5, in.uv.y)),
            u.lights[i + 2].rgb,
            smoothstep(0.5, 0.87, in.uv.y)
        );
        c = vec4<f32>(min(vec3<f32>(c.a), c.rgb + light * (c.a * 0.55 * u.skin_lighting.w * exp(-dist / 21.0))), c.a);
    }
    return c;
}
