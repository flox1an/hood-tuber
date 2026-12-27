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

fn sample_art(p:vec2<f32>) -> vec4<f32> {
    let c = textureSampleLevel(art_tex,samp,p/1254.0,0.0);
    return select(vec4<f32>(0.0),c,all(p>=vec2<f32>(0.0)) && all(p<vec2<f32>(1254.0)));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let head = u.motion0.x;
    let nod = u.motion0.y;
    let turn = u.motion0.z;
    let contact = u.motion0.w;
    let blink = u.motion1.x;
    let mouth = clamp(u.motion1.y,0.0,1.0);
    let breath = u.motion1.z;
    let neck = u.lip_neck.zw;
    var p = (in.uv-0.5)*1400.0+627.0;
    let dx = p.x-neck.x;
    let side = select(-1.0,1.0,dx>0.0);
    let x = abs(dx);
    let y = p.y;
    // The shoulders settle before the fabric. Pin the bottom of the drawing.
    let torso = band(dx,225.0,320.0)*band(y-776.0,155.0,348.0);
    let chest = band(y-831.0,55.0,171.0)*band(dx,145.0,225.0);
    p.y += torso*u.body.z + chest*(2.1*breath + 2.35*u.body.w);
    p.x -= torso*(head*3.4+dx*0.006*breath);
    let arm = select(u.body.x,u.body.y,dx>0.0);
    let sleeve = band(x-(259.0+0.125*(y-700.0)),59.0,151.0)*smoothstep(635.0,962.0,y);
    p.x -= side*sleeve*(8.0*arm + 2.0*breath);
    p.y += sleeve*(10.0*arm + 2.0*breath)*band(y-943.0,100.0,300.0);

    // High ponytail anchors follow the skull, loose ends trail behind.
    let hair = smoothstep(197.0,365.0,x)*smoothstep(200.0,590.0,y);
    let tip = select(u.hair.y,u.hair.z,dx>0.0);
    let cascade = smoothstep(305.0,1060.0,y);
    let flight = mix(u.hair.x,tip,cascade);
    let flow = hair*(1.0-0.93*sleeve);
    p.x -= flow*(16.0*flight + 21.0*(flight-head) + side*4.0*breath);
    let vertical = select(u.extra.y,u.extra.z,dx>0.0);
    let anchor = 10.0*nod - 3.0*breath - side*9.0*head;
    p.y -= flow*(anchor + vertical*(0.25+0.75*cascade));
    // Rotate around the neck and taper into the bodice and the hanging hair.
    let skull = (1.0-smoothstep(488.0,647.0,y))*(1.0-hair);
    let a = 0.045*head*skull;
    let r = p-neck;
    p = neck+vec2<f32>(cos(a)*r.x-sin(a)*r.y,sin(a)*r.x+cos(a)*r.y);
    p -= skull*vec2<f32>(11.0*head,10.0*nod-3.0*breath);
    let face = band(p.x-neck.x,106.0,201.0)*band(p.y-394.0,83.0,177.0);
    p.x -= face*head*9.5;
    p.y -= face*nod*4.0;
    let lock = band(abs(p.x-neck.x)-152.0,20.0,82.0)*band(p.y-649.0,44.0,131.0);
    p.x -= lock*7.0*flight;
    p.y -= lock*vertical*0.28;
    let jewel = band(abs(p.x-neck.x)-121.0,14.0,38.0)*band(p.y-498.0,12.0,44.0);
    p.x -= jewel*clamp(u.hair.w,-1.0,1.0)*5.0;
    // Two mouth poses. Keep the smile corners attached when widening the lip line.
    let loud = smoothstep(0.65,0.96,mouth);
    let rel = p-u.lip_neck.xy;
    let widen = 1.0+0.38*loud*band(rel.y,14.0,47.0)*band(rel.x,38.0,83.0);
    let lip = rel.x/(u.taps_eye.w*widen);
    let shape = max(0.0,1.0-lip*lip);
    let line = u.lip_neck.y+u.extra.x*shape;
    let delta = p.y-line;
    let gap = mouth*mix(shape,shape*(1.0+0.38*lip*lip),loud);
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
    if abs(e.x)<65.0 && abs(e.y)<45.0 {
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
        let upper = mix(-42.0,lash,blink);
        let lower = mix(35.0,lash,blink);
        let zone = length(vec2<f32>((outward-3.0)/49.0,(e.y+3.0)/35.0));
        let mask = band(zone,0.96,1.09);
        let closed = max(1.0-smoothstep(upper-1.5,upper+1.5,e.y),smoothstep(lower-1.5,lower+1.5,e.y));
        let skin = u.skin_lighting.rgb*mix(0.97,1.016,smoothstep(-32.0,24.0,e.y));
        rgb = mix(rgb,skin,mask*max(closed,smoothstep(0.82,1.0,blink)));
        let eyelash = band(e.y-upper,1.35,3.8)*band(outward-2.0,34.0,48.0);
        rgb = mix(rgb,vec3<f32>(0.18,0.055,0.12),eyelash*smoothstep(0.15,0.5,blink));
        c = vec4<f32>(rgb,c.a);
    }
    return c;
}
