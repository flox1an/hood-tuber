// The renderer appends hoodtuber_has_mask, hoodtuber_has_clip and the params of the layer.
// Inverse mapping keeps the output grid continuous across soft masks.
struct Placement {
    rest: vec4<f32>,
    moved: vec4<f32>,
    alpha: vec4<f32>,
    params: vec4<f32>,
    signals: vec4<f32>,
}
@group(1) @binding(0) var<uniform> placement: Placement;
@group(1) @binding(1) var weight_map: texture_2d<f32>;
@group(1) @binding(2) var clip_map: texture_2d<f32>;

fn to_local(t: vec4<f32>, uv: vec2<f32>) -> vec2<f32> {
    return t.zw + t.xy * uv.x + vec2<f32>(-t.y,t.x) * uv.y;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    var part = in;
    part.uv = to_local(placement.moved, in.uv);
    if hoodtuber_has_mask {
        let rest = to_local(placement.rest, in.uv);
        let weight = textureSampleLevel(weight_map, samp, rest, 0.0).r;
        part.uv = mix(rest, part.uv, weight);
    }
    let inside = all(part.uv >= vec2<f32>(0.0)) && all(part.uv <= vec2<f32>(1.0));
    var coverage = 1.0;
    if hoodtuber_has_clip {
        coverage = textureSampleLevel(clip_map, samp, part.uv, 0.0).r;
    }
    return shade_layer(part) * select(0.0, coverage * placement.alpha.x, inside);
}
