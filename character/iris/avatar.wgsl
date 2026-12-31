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

// Native brush coordinates: the 512 px painting has 8 px of padding on all sides.
const scale = 1254.0 / 528.0;
fn art(p: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(art_tex, samp, (p+8.0)/528.0, 0.0);
}

fn band(x: f32, inner: f32, outer: f32) -> f32 {
    return 1.0-smoothstep(inner,outer,abs(x));
}

fn eye(p: vec2<f32>, base: vec3<f32>, right: bool) -> vec3<f32> {
    let center = select(u.eyes_lr.xy,u.eyes_lr.zw,right)/scale-8.0;
    let side = select(-1.0,1.0,right);
    let d = (p-center)*(38.0/u.taps_eye.z);
    let x = d.x*side;
    let y = d.y+0.044*d.x;
    if x < -22.0 || x > 26.0 || y < -33.0 || y > 15.0 { return base; }
    let listen = u.extra.y;
    let think = u.extra.z;
    let sleep = u.extra.w;
    let free = max(0.0,1.0-listen-think-sleep);
    if y < -9.0 {
        let brow = free*placement.signals.y+0.43*listen+0.94*side*think-0.42*sleep;
        let weight = band(y+16.5+0.15*x,3.8,10.0)*band(x,15.0,23.0);
        return art(p+vec2<f32>(0.0,2.7*brow*weight)).rgb;
    }
    let top = -4.1-0.08*x+0.026*x*x;
    let bottom = 4.2-0.026*x-0.012*x*x;
    let gaze = u.motion0.z*(1.0-u.motion0.w)*free;
    let offset = vec2<f32>(2.25*gaze+2.7*think,0.65*u.hair.z-0.95*think);
    let iris = band(x,7.0,13.2)*smoothstep(top-0.7,top+1.6,y)*smoothstep(-0.3,1.4,bottom-y);
    var open = mix(base,art(p-offset).rgb,iris);
    let heart = placement.signals.z;
    if heart > 0.0 {
        let q = (d-offset-vec2<f32>(0.0,0.35))/(1.0+0.064*sin(5.2*placement.signals.x));
        let h = vec2<f32>(abs(q.x),q.y);
        let edge = select(length(h-vec2<f32>(3.0,-1.7))-3.55,
                          (h.x+0.91*h.y-6.15)*0.74,h.y>0.65);
        let glint = band(length(q+vec2<f32>(3.1,2.6)),0.62,1.48);
        let red = mix(vec3<f32>(0.98,0.14,0.31),vec3<f32>(0.54,0.03,0.17),smoothstep(-2.2,0.1,edge));
        open = mix(open,mix(red,vec3<f32>(1.0,0.94,0.89),glint),heart*(1.0-smoothstep(-0.4,0.44,edge)));
    }
    let close = max(sleep,u.motion1.x*select(1.0,1.0-u.body.x,right));
    if close <= 0.0 { return open; }
    // Repaint the lids with the skin above and below each eye, keeping the cheek wash.
    let zone = band(x-1.0,15.6,20.0)*band(y,6.1,9.0);
    let lid = 3.35-0.034*x-0.014*x*x;
    let high = mix(top-1.4,lid,close);
    let low = mix(bottom+1.3,lid,smoothstep(0.42,1.0,close));
    let cover = max(smoothstep(0.8,1.0,close),1.0-smoothstep(-0.4,0.7,min(y-high,low-y)));
    let column = p.x-side*smoothstep(9.0,19.0,x)*3.0;
    let upper = art(vec2<f32>(column,center.y-9.0+0.14*y)).rgb;
    let lower = art(vec2<f32>(column,center.y+10.5+0.23*y)).rgb;
    let shade = band(y-high,0.0,4.1)*band(x,10.0,18.0);
    let fold = band(y-high+5.4-0.012*x*x,0.0,0.98)*band(x,8.0,14.0);
    let skin = mix(upper,lower,smoothstep(-8.0,9.0,y))*(1.0-0.21*shade-0.065*fold);
    let outer = smoothstep(-11.0,10.0,x);
    let line = band(y-high+0.09*sin(1.7*x),0.07+0.28*outer,1.22)*band(x-1.0,10.5,16.6);
    let tips = band(y-high+0.28*(x-13.0),0.05,0.86)*band(x-15.0,1.0,3.4);
    let lashes = band(y-high-1.0,0.05,1.6)*band(x-9.0,3.4,8.0)*max(0.0,sin(2.35*x-1.7*y));
    let ink = max(line,tips)*(0.65+0.28*outer)+0.34*lashes;
    let shut = mix(mix(open,skin,cover),vec3<f32>(0.16,0.09,0.085),min(1.0,ink));
    return mix(open,shut,zone*smoothstep(0.0,0.23,close));
}

fn lips(p: vec2<f32>, base: vec3<f32>, smile: f32) -> vec3<f32> {
    let center = u.lip_neck.xy/scale-8.0;
    let d = p-center;
    let a = min(1.18,u.motion1.y*u.body.z);
    if a+smile <= 0.0 || abs(d.x) > 43.0 || abs(d.y) > 33.0 { return base; }
    // Follow the asymmetric seam, lifting the corners without moving the chin.
    // Fade both lip warps out at the nostrils, with more room below for the jaw.
    let falloff = smoothstep(-21.5,-10.0,d.y)*(1.0-smoothstep(14.0,32.0,d.y));
    let weight = band(d.x,26.0,42.0)*falloff;
    let dx = d.x*(1.0+weight*(a*(0.058-0.14*u.body.y)-0.07*smile));
    let x = dx*scale/u.taps_eye.w;
    let y = d.y+3.75*smile*weight*smoothstep(0.13,0.97,abs(x));
    let seam = -u.extra.x/scale*(0.4*abs(x)+0.6*x*x*x*x)-1.12*x;
    let gap = max(0.0,1.0-x*x)*a*(1.0-0.23*u.body.y);
    let top = seam-2.0*gap;
    let bottom = seam+11.8*gap;
    let v = y+(seam-clamp(y,top,bottom))*falloff;
    let lip = art(center+vec2<f32>(dx,v)).rgb;
    let tongue = smoothstep(0.0,2.8,y-bottom+gap*5.7)*band(x,0.1,0.81);
    let teeth = band(y-top,2.7*gap,4.0*gap+0.1)*smoothstep(0.15,0.64,a)*smoothstep(-0.95,0.0,u.body.y);
    let mouth = mix(vec3<f32>(0.24,0.066,0.11),vec3<f32>(0.79,0.31,0.39),tongue);
    let inside = mix(mouth,vec3<f32>(0.97,0.88,0.84)*(0.78+0.22*band(x,0.15,0.87)),teeth);
    return mix(lip,inside,smoothstep(-0.3,0.74,min(y-top,bottom-y))*smoothstep(0.0,0.08,gap));
}

// Three brush marks pick up the pink, yellow and turquoise of the sleeves.
fn accents(p: vec2<f32>, base: vec4<f32>) -> vec4<f32> {
    let t = placement.signals.x;
    var c = base;
    for (var i = 0; i < 3; i++) {
        let k = f32(i);
        let beat = sin(4.5*t-1.7*k);
        var pigment = select(vec3<f32>(0.94,0.25,0.39),vec3<f32>(1.0,0.74,0.13),i==1);
        if i==2 { pigment = vec3<f32>(0.15,0.69,0.71); }
        var edge = 0.0;
        var strength = 0.0;
        if u.extra.y > 0.0 {
            let q = p-vec2<f32>(340.0,154.0);
            let radius = 30.0+k*12.0+2.2*beat;
            edge = max(abs(length(q)-radius)-2.5+0.045*abs(q.y),abs(q.y)-radius*0.52);
            strength = u.extra.y*(0.71+0.29*beat)*step(0.0,q.x);
        }
        if u.extra.z > 0.0 {
            let q = p-vec2<f32>(370.0+23.0*k,94.0-16.0*k-4.0*beat);
            let dot = length(q)-5.8-1.5*k-1.5*beat;
            if dot < 2.0 {
                edge = dot;
                strength = u.extra.z;
                pigment = mix(pigment,vec3<f32>(1.0,0.98,0.92),band(length(q+vec2<f32>(2.1,2.5)),0.6,2.0));
            }
        }
        if u.extra.w > 0.0 {
            let phase = fract(0.24*t+k/3.0);
            let q = (p-vec2<f32>(373.0+49.0*phase+5.0*beat,129.0-107.0*phase))/(0.57+phase);
            let bars = max(abs(q.x)-6.5,abs(abs(q.y)-6.0)-1.38);
            let z = min(bars,max(abs(q.x+q.y*0.87)-1.8,abs(q.y)-6.0));
            if z < 1.3 {
                edge = z;
                strength = u.extra.w*smoothstep(0.0,0.16,phase)*band(phase,0.74,1.0);
            }
        }
        let ink = mix(pigment,vec3<f32>(0.21,0.14,0.17),0.86*smoothstep(-0.64,0.53,edge));
        c = mix(c,vec4<f32>(ink,1.0),strength*u.body.w*(1.0-smoothstep(0.34,1.25,edge)));
    }
    return c;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let rest = (in.uv-0.5)*552.0+256.0;
    let roll = u.hair.x;
    let yaw = u.hair.y;
    let nod = u.hair.z;
    let breath = u.hair.w;
    let neck = u.lip_neck.zw/scale-8.0;
    var p = rest-vec2<f32>(1.6*roll,-2.0*breath);
    let skull = 1.0-smoothstep(245.0,305.0,p.y);
    p.x -= (p.x-neck.x)*0.006*breath*(1.0-skull);
    let a = 0.098*roll*skull;
    let d = p-neck-skull*vec2<f32>(yaw*4.3,7.0*nod+0.9*breath);
    p = neck+vec2<f32>(cos(a)*d.x+sin(a)*d.y,cos(a)*d.y-sin(a)*d.x);
    let face = band(p.x-neck.x,35.0,89.0)*band(p.y-165.0,51.0,98.0);
    p -= face*vec2<f32>(5.6*yaw,3.5*nod);
    var c = art(p);
    if p.x>350.0 && p.y<201.0 && u.extra.y+u.extra.z+u.extra.w>0.0 {
        return accents(p,c);
    }
    if c.a <= 0.0 { return c; }
    if p.y>110.0 && p.y<251.0 && abs(p.x-neck.x)<66.0 {
        let right = p.x>neck.x;
        let blush = placement.signals.w*(1.0-u.extra.w);
        var rgb = lips(p,eye(p,c.rgb,right),blush);
        if blush>0.0 {
            let q = (p-select(vec2<f32>(218.0,181.0),vec2<f32>(296.0,177.0),right))/vec2<f32>(21.0,13.0);
            let wash = length(vec2<f32>(q.x,q.y+select(-0.22,0.22,right)*q.x));
            rgb *= mix(vec3<f32>(1.0),vec3<f32>(1.0,0.66,0.76),blush*band(wash,0.04,1.37));
        }
        c = vec4<f32>(rgb,c.a);
    }
    if u.skin_lighting.w>0.001 {
        let dist = textureSampleLevel(rim_tex,samp,(p+8.0)/528.0,0.0).r*85.0;
        let i = select(0,3,p.x>neck.x);
        let light = mix(mix(u.lights[i].rgb,u.lights[i+1].rgb,smoothstep(0.13,0.5,in.uv.y)),
                        u.lights[i+2].rgb,smoothstep(0.5,0.87,in.uv.y));
        c = vec4<f32>(min(vec3<f32>(c.a),c.rgb+light*(c.a*0.52*u.skin_lighting.w*exp(-dist/21.0))),c.a);
    }
    return c;
}
