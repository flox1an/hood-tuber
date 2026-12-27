struct Uniforms {
    lights: array<vec4<f32>, 6>,
    skin_lighting: vec4<f32>,
    motion0: vec4<f32>,
    motion1: vec4<f32>,
    taps_eye: vec4<f32>,
    eyes_lr: vec4<f32>,
    lip_neck: vec4<f32>,
    extra: vec4<f32>,
    anim: vec4<f32>,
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

fn rot(r: vec2<f32>, a: f32) -> vec2<f32> {
    return vec2<f32>(cos(a)*r.x-sin(a)*r.y, sin(a)*r.x+cos(a)*r.y);
}
// coverage of an ellipse, soft over about 1.5 art pixels
fn disc(d: vec2<f32>, r: vec2<f32>) -> f32 {
    return 1.0 - smoothstep(-0.75, 0.75, (length(d/r)-1.0)*min(r.x,r.y));
}
fn seg(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let t = clamp(dot(p-a,b-a)/dot(b-a,b-a),0.0,1.0);
    return length(p-a-(b-a)*t);
}

// "?" thought bubble, drawn in front of everything
fn bubble(p: vec2<f32>, show: f32, base: vec4<f32>) -> vec4<f32> {
    if show < 0.02 { return base; }
    let ink = vec3<f32>(0.427,0.059,0.133);
    let pop = 0.6 + 0.4*show;
    var c = base;
    var centers = array<vec3<f32>,3>(vec3<f32>(962.0,318.0,13.0), vec3<f32>(994.0,282.0,21.0), vec3<f32>(1076.0,188.0,92.0));
    for (var i=0; i<3; i++) {
        let b = centers[i];
        let d = length(p-b.xy) - b.z*pop;
        let cover = (1.0-smoothstep(9.0,10.5,d))*smoothstep(0.02,0.35,show);
        let rgb = mix(vec3<f32>(1.0), ink, smoothstep(-0.8,0.8,d));
        c = vec4<f32>(rgb*cover, cover) + c*(1.0-cover);
    }
    // hook: arc from the left over the top and down to the right, then a stem
    let q = (p - vec2<f32>(1076.0,166.0))/pop;
    var d = abs(length(q)-30.0);
    if q.y > 0.0 && q.x < 0.0 { d = min(length(q-vec2<f32>(-30.0,0.0)), length(q-vec2<f32>(0.0,30.0))); }
    d = min(d, seg(q, vec2<f32>(0.0,30.0), vec2<f32>(0.0,48.0)));
    let mark = max(1.0-smoothstep(9.0,10.5,d), disc(q-vec2<f32>(0.0,76.0), vec2<f32>(11.0)))*smoothstep(0.3,0.7,show);
    return vec4<f32>(ink*mark, mark) + c*(1.0-mark);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let head = u.motion0.x;
    let nod = u.motion0.y;
    let look = u.motion0.z;
    let contact = u.motion0.w;
    let voice = clamp(u.motion1.y,0.0,1.0);
    let breath = u.motion1.z;
    let puzzled = clamp(u.anim.w,0.0,1.15);
    let bob = u.body.x;
    let waddle = u.body.z;
    let brow = u.body.w;
    let neck = u.lip_neck.zw;
    let screen = (in.uv-0.5)*1320.0+627.0;
    // dance: glide from side to side and hop
    let hop = 30.0*u.extra.y;
    let slide = 42.0*u.extra.z;
    var p = screen + vec2<f32>(-slide, hop);

    // waddle: the body rocks and sways over the feet; the feet step on their own
    let sway = 22.0*waddle;
    p.x -= sway;
    p.y += 12.0*abs(waddle)*(1.0-abs(waddle)*0.3);
    let hip = vec2<f32>(627.0,1070.0);
    p = hip + rot(p-hip, -waddle*0.08);

    // breathing belly; feet stay planted
    let torso = smoothstep(720.0,800.0,p.y)*(1.0-smoothstep(1000.0,1090.0,p.y));
    p.x -= torso*(p.x-neck.x)*0.016*breath*band(p.x-neck.x,190.0,300.0);

    // wings are parked 290 px outward in the same picture and turn rigidly
    // around the shoulders, in front of the complete body
    let side = select(-1.0,1.0,p.x>neck.x);
    let flap = select(u.anim.x,u.anim.y,side>0.0);
    let m = vec2<f32>(abs(p.x-neck.x), p.y);
    let turned = vec2<f32>(185.0,792.0) + rot(m-vec2<f32>(185.0,792.0), flap*0.8);
    var wing = vec4<f32>(0.0);
    if turned.x>140.0 && turned.x<345.0 && turned.y>740.0 && turned.y<1030.0 {
        wing = sample_art(vec2<f32>(neck.x+side*(turned.x+290.0), turned.y));
    }

    // head: tilt, nod, confused cock of the head
    let skull = 1.0-smoothstep(705.0,835.0,p.y);
    p = neck + rot(p-neck, -(head*0.07+puzzled*0.11-u.extra.z*0.08)*skull);
    p.y -= skull*(13.0*nod-bob);

    // tuft swings around its root
    let tuft = (1.0-smoothstep(132.0,164.0,p.y))*band(p.x-634.0,100.0,135.0);
    p = vec2<f32>(634.0,178.0) + rot(p-vec2<f32>(634.0,178.0), -u.anim.z*0.32*tuft);

    // face slides a bit inside the head
    let face = band(p.x-neck.x,200.0,315.0)*band(p.y-500.0,120.0,235.0);
    p.x -= 15.0*head*face;
    p.y -= 10.0*nod*face;

    let eyes_p = p;

    // brows follow the expression; confused raises one side only
    let bx = p.x-neck.x;
    let lift = brow*13.0 + select(-8.0,30.0,bx>0.0)*puzzled;
    p.y += lift*band(p.y-312.0,42.0,92.0)*band(abs(bx)-135.0,90.0,138.0)
        *(1.0-smoothstep(0.86,0.95,length((p-vec2<f32>(627.0,454.0))/vec2<f32>(325.0,290.0))));

    // beak: the lower bill drops, the inside of the mouth shows
    let round_lips = max(-u.extra.w,0.0);
    let wide_lips = max(u.extra.w,0.0);
    let half = u.taps_eye.w*(1.0-0.3*round_lips+0.08*wide_lips);
    let span = (p.x-u.lip_neck.x)/half;
    let drop = 74.0*voice*max(0.0,1.0-span*span);
    let line = u.lip_neck.y + u.extra.x*span*span;
    let d = p.y-line;
    var q = p;
    if d>0.0 && d<210.0 && drop>0.0 {
        if d < drop+62.0 { q.y = line+max(d-drop,0.0); }
        else { q.y = line+62.0+(d-drop-62.0)*148.0/(148.0-drop); }
    }
    var c = sample_art(q);
    // the margin holds the parked wings
    if abs(q.x-neck.x)>390.0 { c = vec4<f32>(0.0); }
    if drop>0.5 && d>0.0 && d<drop {
        let tongue = smoothstep(-1.0,1.0, d-(drop-26.0*voice*(1.0-span*span)));
        var rgb = mix(vec3<f32>(0.30,0.04,0.09), vec3<f32>(1.0,0.45,0.48), tongue);
        rgb = mix(vec3<f32>(0.427,0.059,0.133), rgb, smoothstep(2.0,5.0,min(d,drop-d)));
        c = vec4<f32>(rgb,1.0)*smoothstep(0.0,1.5,d) + c*(1.0-smoothstep(0.0,1.5,d));
    }

    // eyes are redrawn so that they can look around, blink and wink
    let right = eyes_p.x>neck.x;
    let center = select(u.eyes_lr.xy,u.eyes_lr.zw,right);
    let e = eyes_p-center;
    let area = disc(e, vec2<f32>(68.0,87.0));
    if area > 0.0 {
        let blink = max(u.motion1.x, select(0.0,1.0,u.body.y>0.5 && right));
        var rgb = vec3<f32>(0.894,0.918,0.918);
        let gaze = vec2<f32>(look*14.0*(1.0-contact), (nod*7.0)*(1.0-contact)-puzzled*9.0);
        let open = max(1.0-blink, 0.04);
        let g = (e-gaze)/vec2<f32>(1.0,open);
        let big = 1.0+0.06*contact;
        var eye = vec3<f32>(0.227,0.102,0.141);
        eye = mix(eye, vec3<f32>(0.365,0.173,0.220), disc(g-vec2<f32>(0.0,28.0), vec2<f32>(36.0,34.0)*big));
        eye = mix(eye, vec3<f32>(1.0), disc(g-vec2<f32>(18.0,-28.0), vec2<f32>(17.0)*big));
        eye = mix(eye, vec3<f32>(1.0), disc(g-vec2<f32>(-19.0,34.0), vec2<f32>(7.0)*contact+vec2<f32>(0.01)));
        rgb = mix(rgb, eye, disc(g, vec2<f32>(50.0,70.0)*big)*(1.0-smoothstep(0.75,0.9,blink)));
        let arc = abs(e.y - 14.0 + 0.011*e.x*e.x);
        let closed = (1.0-smoothstep(6.0,7.5,arc))*(1.0-smoothstep(44.0,52.0,abs(e.x)));
        rgb = mix(rgb, vec3<f32>(0.227,0.102,0.141), closed*smoothstep(0.75,0.9,blink));
        c = vec4<f32>(mix(c.rgb, rgb*c.a, area), c.a);
    }
    c = wing + c*(1.0-wing.a);

    // feet, behind the body: parked 400 px outward, one lifts while the other stands
    let fx = screen.x - 627.0 - slide - sway*0.35;
    let fs = select(-1.0,1.0,fx>0.0);
    // waddle > 0 leans to picture right, so the left foot is in the air
    let step = max(-fs*waddle,0.0);
    let ankle = vec2<f32>(100.0,1120.0);
    let f = ankle + rot(vec2<f32>(abs(fx),screen.y+hop+62.0*step)-ankle, 0.32*step)/(1.0+0.12*step);
    if f.x>0.0 && f.x<215.0 && f.y>1040.0 {
        let foot = sample_art(vec2<f32>(627.0+fs*(f.x+400.0), f.y));
        c = c + foot*(1.0-c.a);
    }
    return bubble(screen, puzzled, c);
}
