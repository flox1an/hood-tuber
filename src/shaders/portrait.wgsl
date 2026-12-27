struct Uniforms {
    lights: array<vec4<f32>, 6>,
    skin_lighting: vec4<f32>,
    motion0: vec4<f32>,
    motion1: vec4<f32>,
    taps_eye: vec4<f32>,
    eyes_lr: vec4<f32>,
    lip_neck: vec4<f32>,
    extra: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var art_tex: texture_2d<f32>;
@group(0) @binding(2) var rim_tex: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;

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

fn side_light(i: i32, y: f32) -> vec3<f32> {
    let c0 = u.lights[i].rgb;
    let c1 = u.lights[i + 1].rgb;
    let c2 = u.lights[i + 2].rgb;
    return mix(mix(c0, c1, smoothstep(0.15, 0.45, y)), c2, smoothstep(0.45, 0.75, y));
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
    let eye_width = max(u.taps_eye.z, 1.0);
    let mouth_width = max(u.taps_eye.w, 1.0);
    let left_eye = u.eyes_lr.xy;
    let right_eye = u.eyes_lr.zw;
    let lip_center = u.lip_neck.xy;
    let neck_point = u.lip_neck.zw;
    let curve = u.extra.x;
    let skin = u.skin_lighting.rgb;
    let lighting = u.skin_lighting.w;

    let size = vec2<f32>(textureDimensions(art_tex));
    var p = (in.uv - 0.5) * 1400.0 + 627.0;
    let weight = 1.0 - smoothstep(neck_point.y - 110.0, neck_point.y + 50.0, p.y);
    let angle = 0.042 * head * weight;
    let ca = cos(angle);
    let sa = sin(angle);
    let r = p - neck_point;
    p = vec2<f32>(ca * r.x - sa * r.y, sa * r.x + ca * r.y) + neck_point;
    p -= weight * vec2<f32>(12.0 * head, 10.0 * nod);
    p.y += hood * (3.0 + 2.0 * weight);

    let center = select(right_eye, left_eye, distance(p, left_eye) < distance(p, right_eye));
    let e = (p - center) / eye_width;
    let eye = band(length(e * vec2<f32>(1.0, 1.4)), 0.76, 1.0) * facial;

    var q = p;
    q.x -= eyes * eye_width * 0.11 * eye;
    q.y += contact * eye_width * 0.085 * eye;

    let lip = (p - lip_center) / mouth_width;
    let line = curve / mouth_width * max(0.0, 1.0 - lip.x * lip.x);
    let gap = mouth * max(0.0, 1.0 - lip.x * lip.x) * facial;
    let spread = select(0.43, -0.12, lip.y < line);
    q.y -= spread * gap * mouth_width * band(lip.y - line, 0.1, 0.95);

    let st = (q - 627.0) * max(size.x, size.y) / 1254.0 / size + 0.5;
    if (st.x < 0.0 || st.y < 0.0 || st.x >= 1.0 || st.y >= 1.0) {
        return vec4<f32>(0.0);
    }

    var color = textureSampleLevel(art_tex, samp, st, 0.0);
    let lid = 0.16 - 0.24 * e.x * e.x;
    let closure = smoothstep(0.0, 0.15, blink) * smoothstep(0.68 * (1.0 - blink), 0.72 * (1.0 - blink) + 0.02, abs(e.y - lid * blink));
    let eyelid = mix(skin, skin * 0.21, band(e.y - lid, 0.026, 0.067) * smoothstep(0.65, 1.0, blink));
    color = vec4<f32>(mix(color.rgb, eyelid * color.a, eye * closure), color.a);

    let opening = smoothstep(-0.12 * gap - 0.02, -0.12 * gap, lip.y - line) * band(max(0.0, lip.y - line), 0.43 * gap, 0.43 * gap + 0.02) * smoothstep(0.0, 0.04, gap);
    let inside = mix(vec3<f32>(0.15, 0.035, 0.06), vec3<f32>(0.86, 0.34, 0.39), smoothstep(0.24 * gap, 0.32 * gap + 0.01, lip.y - line));
    color = vec4<f32>(mix(color.rgb, inside * color.a, opening), color.a);

    let edge = exp(-textureSampleLevel(rim_tex, samp, st, 0.0).r * max(size.x, size.y) / 30000.0);
    let light = mix(side_light(0, in.uv.y), side_light(3, in.uv.y), smoothstep(0.43, 0.57, in.uv.x));
    color = vec4<f32>(mix(color.rgb, light * color.a, edge * lighting * 0.82), color.a);
    return color;
}
