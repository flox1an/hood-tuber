struct Uniforms {
    lights: array<vec4<f32>, 6>,
    skin_lighting: vec4<f32>,       // xyz = skin, w = lighting
    motion0: vec4<f32>,             // head, nod, eyes, contact
    motion1: vec4<f32>,             // blink, mouth, hood, facial
    taps_eye: vec4<f32>,            // taps.x, taps.y, eyeWidth, mouthWidth
    eyes_lr: vec4<f32>,             // leftEye.xy, rightEye.xy
    lip_neck: vec4<f32>,            // lipCenter.xy, neckPoint.xy
    extra: vec4<f32>,               // curve, 0, 0, 0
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

fn band(x: f32, a: f32, b: f32) -> f32 {
    return 1.0 - smoothstep(a, b, abs(x));
}

fn illumination(i: i32, y: f32) -> vec3<f32> {
    let c0 = u.lights[i].rgb;
    let c1 = u.lights[i + 1].rgb;
    let c2 = u.lights[i + 2].rgb;
    return mix(mix(c0, c1, smoothstep(0.15, 0.45, y)), c2, smoothstep(0.45, 0.75, y));
}

// Distance to the segment a-b.
fn segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let d = b - a;
    return length(p - a - d * clamp(dot(p - a, d) / dot(d, d), 0.0, 1.0));
}

// The painted warm highlight on the right front brim of the hood. It runs inside the
// outline, where the rim light does not reach.
fn brim_distance(p: vec2<f32>) -> f32 {
    let upper = min(segment(p, vec2<f32>(826.0, 284.0), vec2<f32>(868.0, 317.0)),
                    segment(p, vec2<f32>(868.0, 317.0), vec2<f32>(927.0, 366.0)));
    let lower = min(segment(p, vec2<f32>(927.0, 366.0), vec2<f32>(978.0, 421.0)),
                    segment(p, vec2<f32>(978.0, 421.0), vec2<f32>(1010.0, 478.0)));
    return min(min(upper, lower), segment(p, vec2<f32>(1010.0, 478.0), vec2<f32>(1024.0, 530.0)));
}

fn sample_art(p: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(art_tex));
    if (p.x < 0.0 || p.y < 0.0 || p.x >= size.x || p.y >= size.y) {
        return vec4<f32>(0.0);
    }
    return textureSampleLevel(art_tex, samp, p / size, 0.0);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let head = u.motion0.x;
    let nod = u.motion0.y;
    let eyes = u.motion0.z;
    let contact = u.motion0.w;
    let blink = u.motion1.x;
    let mouth = u.motion1.y;
    let hood = u.motion1.z;
    let facial = u.motion1.w;
    let taps = u.taps_eye.xy;
    let eye_width = max(u.taps_eye.z, 1.0);
    let mouth_width = max(u.taps_eye.w, 1.0);
    let left_eye = u.eyes_lr.xy;
    let right_eye = u.eyes_lr.zw;
    let lip_center = u.lip_neck.xy;
    let neck_point = u.lip_neck.zw;
    let curve = u.extra.x;
    let skin = u.skin_lighting.rgb;
    let lighting = u.skin_lighting.w;

    var p = (in.uv - 0.5) * 1400.0 + 627.0;
    let original = p;
    let lid_side = 269.0 - 0.039 * clamp(p.y - 990.0, 0.0, 225.0);
    let outside = abs(p.x - 627.0) - lid_side;
    let foreground = smoothstep(955.0, 958.0, p.y) * (1.0 - smoothstep(2.0, 6.0, outside));
    if (foreground >= 1.0) {
        return sample_art(original);
    }

    let body = 1.0 - smoothstep(935.0, 959.0, p.y) * band(p.x - 627.0, 274.0, 314.0);
    let neck = 1.0 - smoothstep(neck_point.y - 72.0, neck_point.y + 104.0, p.y);
    let dx = p.x - 627.0;
    let shoulder = smoothstep(155.0, 310.0, abs(dx));
    let breath = body * hood * mix(1.0, shoulder, smoothstep(785.0, 915.0, p.y));

    let press = select(taps.y, taps.x, dx < 0.0);
    let cuff = smoothstep(975.0, 1095.0, p.y) * (1.0 - smoothstep(1170.0, 1230.0, p.y));
    let stroke = press * cuff * (1.0 - 0.94 * smoothstep(8.0, 135.0, outside));

    p.y += breath * (4.0 + 4.0 * (1.0 - neck)) - stroke * 17.0;
    p.x -= breath * clamp(dx / 310.0, -1.0, 1.0) * 3.0;
    p.x += sign(dx) * stroke * (0.66 + 5.0 * smoothstep(2.0, 36.0, outside));

    let r = p - neck_point;
    let angle = 0.034 * head * neck;
    let ca = cos(angle);
    let sa = sin(angle);
    p = vec2<f32>(ca * r.x - sa * r.y, sa * r.x + ca * r.y) + neck_point;
    p -= neck * vec2<f32>(head * 10.0, nod * 10.0);

    let face = band(p.x - 627.0, 270.0, 407.0) * band(p.y - 630.0, 168.0, 316.0);
    p -= face * vec2<f32>(head * 18.0, nod * 10.0);

    var q = p;
    let use_left = distance(p, left_eye) < distance(p, right_eye);
    let center = select(right_eye, left_eye, use_left);
    let eye_x = center.x;
    let e = (p - center) * 85.0 / eye_width;
    let home = select(vec2<f32>(0.0, -1.0), vec2<f32>(1.0, -2.0), eye_x < 627.0);
    let gaze_offset = vec2<f32>(eyes * 8.0, nod * 1.5 * (1.0 - contact) - 5.0 * contact);

    // Lip shape from speech: form < 0 purses the mouth (rounded vowels such as O and U), > 0 spreads it (I, E).
    let round_lips = max(-u.extra.w, 0.0);
    let wide_lips = max(u.extra.w, 0.0);
    let lip = (p.x - lip_center.x) / (mouth_width * (1.0 + 0.14 * wide_lips - 0.38 * round_lips));
    let arch = max(0.0, 1.0 - lip * lip);
    let shape = mix(arch, sqrt(arch), round_lips);
    let line = lip_center.y + curve * shape;
    let gap = facial * mouth * shape * (1.0 + 0.35 * round_lips - 0.2 * wide_lips);
    let top = line - 10.0 * gap;
    let bottom = line + 32.0 * gap;
    let spread = select(32.0, -10.0, p.y < line) * facial * mouth * band(lip * 67.0, 12.0, 86.0) * (1.0 + 0.35 * round_lips - 0.2 * wide_lips);
    let falloff = select(100.0, 27.0, p.y < line);
    q.y -= spread * band(p.y - line, 0.0, falloff);

    var color = sample_art(q);

    if (facial > 0.5 && abs(e.x) < 70.0 && abs(e.y) < 60.0) {
        let iris = e - home;
        let moved = iris - gaze_offset;
        let old_disc = 1.0 - smoothstep(55.0, 58.0, length(iris));
        let new_disc = 1.0 - smoothstep(50.0, 52.0, length(moved));
        let upper = -48.0 + 0.005 * e.x * e.x;
        let lower = select(52.0, 54.0, eye_x > 627.0) - 0.0055 * e.x * e.x;
        let aperture = smoothstep(upper, upper + 6.0, e.y) * (1.0 - smoothstep(lower - 1.5, lower, e.y));
        let sclera = mix(vec3<f32>(0.57, 0.50, 0.53), vec3<f32>(1.0, 0.968, 0.959), smoothstep(-40.0, 35.0, e.y));
        var eye = mix(color.rgb, sclera, old_disc);
        let src = center + (home + moved) * eye_width / 85.0;
        eye = mix(eye, sample_art(src).rgb, new_disc);
        color = vec4<f32>(mix(color.rgb, eye, aperture * smoothstep(0.0, 1.0, length(gaze_offset))), color.a);
    }

    if (foreground > 0.0) {
        color = mix(color, sample_art(original), foreground);
    }

    if (lighting > 0.001 && color.a > 0.01) {
        let dist = textureSampleLevel(rim_tex, samp, q / 1254.0, 0.0).r * 85.0;
        let fabric = 1.0 - smoothstep(941.0, 959.0, q.y) * band(q.x - 627.0, 274.0, 314.0);
        let base = color.rgb / color.a;
        let luma = dot(base, vec3<f32>(0.2126, 0.7152, 0.0722));
        // Only the bright pixels near the line, so the dark fabric around it stays.
        let brim = (1.0 - smoothstep(9.0, 17.0, brim_distance(q))) * smoothstep(0.24, 0.42, luma);
        let edge = max(exp(-dist / 24.0) * fabric, 0.6 * brim);
        let light = mix(illumination(0, in.uv.y), illumination(3, in.uv.y), smoothstep(0.43, 0.57, in.uv.x));
        let peak = max(light.r, max(light.g, light.b));
        let dye = mix(vec3<f32>(1.0), light / max(0.01, peak), 0.91);
        let inner_limit = 312.0 + 218.0 * (1.0 - smoothstep(170.0, 465.0, q.y)) + 65.0 * smoothstep(775.0, 865.0, q.y);
        let cloth = (1.0 - smoothstep(inner_limit - 24.0, inner_limit, q.x)) * fabric;
        let blue_fold = cloth * smoothstep(0.055, 0.175, base.b - base.r) * smoothstep(0.007, 0.065, base.g - base.r);
        let glasses = band(q.x - 627.0, 304.0, 322.0) * band(q.y - 658.0, 105.0, 126.0);
        let mask = max(max(blue_fold, brim), smoothstep(0.03, 0.54, edge)) * (1.0 - glasses);
        var lit = luma * (0.37 + 0.85 * peak) * dye + edge * light * 0.49;
        lit += vec3<f32>(0.28) * smoothstep(0.69, 1.0, luma) * peak;
        color = vec4<f32>(mix(color.rgb, min(lit, vec3<f32>(1.0)) * color.a, lighting * mask), color.a);
    }

    if (facial > 0.5 && abs(lip) < 1.0 && mouth > 0.005) {
        let opening = smoothstep(top - 1.6, top + 1.0, p.y) * (1.0 - smoothstep(bottom - 1.0, bottom + 1.6, p.y));
        var inner = mix(vec3<f32>(0.09, 0.022, 0.035), vec3<f32>(0.31, 0.065, 0.09), smoothstep(top, top + 38.0, p.y));
        let tongue = smoothstep(bottom - 13.0 * gap, bottom - 9.0 * gap + 0.1, p.y) * band(lip, 0.24, 0.68);
        inner = mix(inner, vec3<f32>(0.91, 0.42, 0.43), tongue);
        inner = mix(inner, vec3<f32>(0.97, 0.89, 0.82), smoothstep(0.42, 0.88, mouth) * (1.0 - smoothstep(top + 6.0 * gap, top + 8.0 * gap + 0.2, p.y)));
        inner = mix(inner, vec3<f32>(0.065, 0.022, 0.022), 1.0 - smoothstep(0.0, 3.0, min(p.y - top, bottom - p.y)));
        color = vec4<f32>(mix(color.rgb, inner, opening), color.a);
    }

    if (facial > 0.5 && blink > 0.0 && abs(e.x) < 105.0 && abs(e.y) < 70.0) {
        let x = e.x * sign(eye_x - 627.0);
        let mask = band(length(vec2<f32>((x - 2.0) / 85.0, e.y / 60.0)), 0.88, 1.08) * band(x - 5.0, 73.0, 86.0) * smoothstep(-60.0, -48.0, e.y);
        let lash = 17.0 - 0.0036 * x * x;
        let lid = mix(-64.0, lash, blink);
        let lower = mix(63.0, lash, blink);
        let cover = max(1.0 - smoothstep(lid - 2.0, lid + 2.0, e.y), smoothstep(lower - 2.0, lower + 2.0, e.y));
        var lid_color = skin / vec3<f32>(1.0, 0.815686, 0.678431) * mix(vec3<f32>(0.58, 0.305, 0.2), vec3<f32>(1.0, 0.795, 0.666), smoothstep(-52.0, 38.0, e.y));
        lid_color *= 1.0 - 0.19 * smoothstep(25.0, 90.0, x);
        color = vec4<f32>(mix(color.rgb, lid_color, mask * max(cover, smoothstep(0.88, 1.0, blink))), color.a);
        color = vec4<f32>(mix(color.rgb, vec3<f32>(0.135, 0.057, 0.044), mask * band(x, 62.0, 81.0) * band(e.y - lid, 3.0, 6.0) * smoothstep(0.1, 0.45, blink)), color.a);
    }

    return color;
}
