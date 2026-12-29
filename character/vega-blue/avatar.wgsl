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

// Source pixels. The original drawing and all its painted light stay registered.
fn band(x: f32, inner: f32, outer: f32) -> f32 {
    return 1.0 - smoothstep(inner, outer, abs(x));
}

fn art(p: vec2<f32>) -> vec4<f32> {
    if p.x < 0.0 || p.y < 0.0 || p.x >= 1254.0 || p.y >= 1254.0 { return vec4<f32>(0.0); }
    return textureSampleLevel(art_tex, samp, p / 1254.0, 0.0);
}

// Map both upper and lower lips back to their own side of the painted seam.
// Only the space revealed between them needs new shading.
fn speak(p: vec2<f32>, base: vec3<f32>) -> vec3<f32> {
    let d = p-u.lip_neck.xy;
    let a = min(1.13, u.motion1.y*u.body.z);
    if a < 0.001 || abs(d.x) > 111.0 || abs(d.y) > 81.0 { return base; }
    let form = u.body.y;
    let weight = band(d.x, 61.0, 108.0)*band(d.y, 23.0, 79.0);
    let dx = d.x*(1.0+a*weight*(0.075-0.18*form));
    let x = dx/u.taps_eye.w;
    let arch = max(0.0, 1.0-x*x);
    let seam = -u.extra.x*(0.49*x*x+0.51*x*x*x*x)-1.0*x;
    let opening = a*arch*(1.0-0.22*form);
    let top = seam-6.0*opening;
    let bottom = seam+29.0*opening;
    let y = d.y-clamp(d.y, top, bottom)+seam;
    let lip = art(u.lip_neck.xy+vec2<f32>(dx, mix(d.y,y,band(d.y,32.0,80.0)))).rgb;
    let inside = min(d.y-top,bottom-d.y);
    let center = band(x,0.12,0.93);
    let tongue = smoothstep(0.0,5.0,d.y-bottom+opening*12.0);
    let teeth = band(d.y-top,3.8*opening,6.7*opening+0.1)*smoothstep(0.16,0.6,a)*smoothstep(-0.88,0.0,form);
    let cavity = mix(vec3<f32>(0.105,0.033,0.075),vec3<f32>(0.60,0.215,0.275),tongue*center);
    let interior = mix(cavity,vec3<f32>(0.94,0.86,0.845)*(0.65+0.35*center),teeth);
    return mix(lip,interior,smoothstep(-0.5,1.8,inside)*smoothstep(0.0,0.10,opening));
}

// Both eyes use an outward-positive x axis. Keep the eyelid shadows attached
// to the skull, sliding the iris and its reflection only inside the lashes.
fn eye(p: vec2<f32>, base: vec3<f32>) -> vec3<f32> {
    let right = p.x > u.lip_neck.z;
    let side = select(-1.0,1.0,right);
    let center = select(u.eyes_lr.xy,u.eyes_lr.zw,right);
    let d = p-center;
    let x = d.x*side;
    let y = d.y;
    if x < -60.0 || x > 80.0 || y < -94.0 || y > 45.0 { return base; }
    let think = u.extra.z;
    let free = max(0.0,1.0-u.extra.y-think-u.extra.w);
    let brow = placement.signals.w*free+0.35*u.extra.y+think*side*0.68-0.48*u.extra.w;
    let browWeight = band(y+56.0,12.0,27.0)*band(x-4.0,43.0,60.0);
    let portrait = art(p+vec2<f32>(0.0,brow*5.0*browWeight)).rgb;
    if y < -43.0 { return portrait; }
    let top = -14.5-0.27*x+0.0105*x*x-0.000064*x*x*x;
    let bottom = 16.3-0.19*x-0.0039*x*x;
    let gaze = u.motion0.z*(1.0-u.motion0.w)*free;
    let iris = band(x,19.0,u.taps_eye.z)*smoothstep(top-4.0,top+3.0,y)*smoothstep(-2.0,3.0,bottom-y);
    let shift = vec2<f32>(6.0*gaze+6.0*think,1.5*u.hair.z-1.8*think);
    let open = mix(portrait,art(p-shift).rgb,iris);
    let close = max(u.extra.w,u.motion1.x*select(1.0,1.0-u.body.x,right));
    if close < 0.001 { return open; }

    // Reconstruct the shaded lid from skin above and below this very column.
    let zone = smoothstep(-54.0,-42.0,x)*band(max(0.0,x),61.0,73.0)*smoothstep(-41.0,-29.0,y)*band(max(0.0,y),21.0,37.0);
    let lid = 11.0-0.17*x-0.0035*x*x;
    let high = mix(top-7.5,lid,close);
    let low = mix(bottom+3.0,lid,smoothstep(0.38,1.0,close));
    let cover = max(smoothstep(0.79,1.0,close),max(1.0-smoothstep(high-2.0,high+1.0,y),smoothstep(low-1.0,low+2.0,y)));
    let upper = vec2<f32>(p.x,center.y-38.0+0.12*y);
    let lower = vec2<f32>(p.x,center.y+35.0+0.17*y);
    let dx = vec2<f32>(3.0,0.0);
    let skinTop = (art(upper-dx).rgb+art(upper+dx).rgb+art(upper).rgb)/3.0;
    let skinLow = (art(lower-dx).rgb+art(lower+dx).rgb+art(lower).rgb)/3.0;
    let lidShadow = band(y-high,2.0,13.0)*band(x,35.0,64.0);
    let fold = band(y-high+19.0-0.007*x*x,0.05,2.0)*band(x-4.0,15.0,45.0);
    let skin = mix(skinTop,skinLow,smoothstep(-29.0,32.0,y))*(0.92+0.13*band(y+7.0,1.0,23.0)-0.25*lidShadow-0.12*fold);
    let w = 0.7+2.55*smoothstep(-42.0,32.0,x);
    let lash = band(y-high,w-0.6,w+0.85)*band(x-6.0,42.0,53.0);
    let wing = band(y-high+0.29*(x-46.0),0.45,2.35)*band(x-52.0,3.0,12.0);
    let ink = max(lash,wing)*smoothstep(0.05,0.32,close);
    let shut = mix(mix(open,skin,cover),vec3<f32>(0.089,0.042,0.074),ink);
    return mix(open,shut,zone*smoothstep(0.0,0.21,close));
}

// Fit to the two arcs of the hand-drawn ring. Its rear edge flattens out
// above the right shoulder. Angle zero in the graph is the pearl's dock.
fn orbit(angle: f32) -> vec2<f32> {
    let c = cos(angle);
    let s = sin(angle);
    let back = smoothstep(0.0,0.65,-s)*smoothstep(0.0,0.28,c);
    let adjust = 1.5+1.6*c-3.85*c*c + back*max(0.0,24.0-27.0*c);
    return vec2<f32>(628.5+507.7*c,1033.5-109.0*c+129.0*s+adjust);
}

// Repair just the painted pearl's footprint by following the curvature
// of the silver line to either side. Sample the pearl itself from the PNG.
fn rail(x: f32) -> f32 {
    let dx = x-924.0;
    return 1076.44-0.388*dx-0.00050*dx*dx;
}

fn orbital_light(p: vec2<f32>, base: vec4<f32>) -> vec4<f32> {
    let phase = placement.signals.y;
    let power = u.extra.y*placement.signals.z;
    if phase == 0.0 && power == 0.0 { return base; }
    let dock = vec2<f32>(923.8,1075.1);
    let angle = 0.95+6.2831853*phase;
    let at = orbit(angle);
    let dist = length(p-dock);
    var result = base;
    if dist < 25.0 {
        let v = p.y-rail(p.x);
        let l = p.x-42.0;
        let r = p.x+42.0;
        let repaired = mix(art(vec2<f32>(l,rail(l)+v)),art(vec2<f32>(r,rail(r)+v)),smoothstep(-18.0,18.0,p.x-dock.x));
        result = mix(result,repaired,band(dist,18.5,24.8));
    }
    let d = p-at;
    let radius = length(d);
    if radius > 106.0 { return result; }
    // On the far arc, the opaque neckline hides the orb. Detect the thin
    // exposed silver stroke separately so it does not slice through the pearl.
    var visible = 1.0;
    if sin(angle) < 0.0 && p.x > 155.0 && p.x < 850.0 {
        let solid = max(art(p+vec2<f32>(0.0,-10.0)).a,art(p+vec2<f32>(0.0,10.0)).a);
        visible = 1.0-result.a*solid;
    }
    let glow = power*(0.86+0.14*sin(placement.signals.x*4.2));
    let light = vec3<f32>(0.30,0.82,1.0);
    let blur = 0.72*glow*exp(-radius*radius/1070.0);
    let pearl = art(dock+d/(1.0+0.18*glow)).rgb;
    let core = mix(pearl,vec3<f32>(0.89,0.99,1.0),0.38*glow);
    let alpha = band(radius,15.2+2.8*glow,16.9+2.8*glow);
    let halo = vec4<f32>(light,1.0)*blur;
    let bead = mix(halo,vec4<f32>(core,1.0),alpha)*visible;
    return bead+result*(1.0-bead.a);
}

fn star(d: vec2<f32>, size: f32) -> f32 {
    let x = sqrt(abs(d.x)*1.24);
    let y = sqrt(abs(d.y));
    let ray = band((x+y)*(x+y),size-2.0,size+1.5);
    return ray+0.4*exp(-length(d)*3.1/size);
}

// The stars follow Vega's gaze. In sleep the light moves to her crescent.
fn night(p: vec2<f32>, base: vec4<f32>) -> vec4<f32> {
    let t = placement.signals.x;
    let strength = placement.signals.z;
    let sleep = u.extra.w;
    let think = u.extra.z;
    var c = base;
    if sleep > 0.0 {
        let q = p-vec2<f32>(747.0,252.0);
        let moon = band(length(q)-111.0,7.0,46.0)*smoothstep(6.0,56.0,q.x);
        let lit = (0.74+0.24*sin(1.28*t))*sleep*strength*moon;
        let rgb = c.rgb*(1.0-0.14*sleep)+vec3<f32>(0.20,0.44,0.78)*lit*c.a;
        c = vec4<f32>(min(vec3<f32>(c.a),rgb),c.a);
    }
    if think > 0.0 && p.x > 880.0 && p.y < 526.0 {
        let q = p-vec2<f32>(961.0,432.0+6.0*sin(t*1.9));
        let beat = t*3.5;
        let a = star(q,16.0+7.0*sin(beat));
        let b = star(q-vec2<f32>(63.0,-50.0),25.0+11.0*sin(beat-1.6));
        let k = star(q-vec2<f32>(84.0,-135.0),18.0+8.0*sin(beat-3.2));
        let sparkle = (a+b+k)*strength;
        let rgb = mix(vec3<f32>(0.29,0.72,1.0),vec3<f32>(0.98,1.0,1.0),smoothstep(0.23,1.24,sparkle));
        c = mix(c,vec4<f32>(rgb,1.0),min(1.0,sparkle)*think);
    }
    return c;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let rest = (in.uv-0.5)*1350.0+627.0;
    let roll = u.hair.x;
    let yaw = u.hair.y;
    let nod = u.hair.z;
    let breath = u.hair.w;
    let neck = u.lip_neck.zw;
    // The bust and its orbit float together. Only the neck blends two poses.
    var p = rest-vec2<f32>(3.0*roll,-4.6*breath);
    let skull = 1.0-smoothstep(783.0,917.0,p.y);
    p.x -= (p.x-neck.x)*0.005*breath*(1.0-skull);
    let a = 0.075*roll*skull;
    let d = p-neck-skull*vec2<f32>(yaw*7.0,14.0*nod+1.8*breath);
    p = neck+vec2<f32>(cos(a)*d.x+sin(a)*d.y,cos(a)*d.y-sin(a)*d.x);
    // Let the pendants hang under gravity, with a small inertial swing.
    // The mask widens below the jaw to include the tips of the star.
    if p.y > 610.0 && p.y < 814.0 {
        let pin = vec2<f32>(select(452.0,805.5,p.x>neck.x),610.5);
        let v = p-pin;
        let margin = 11.0+0.094*v.y+26.0*band(v.y-135.0,8.0,30.0);
        let pendant = band(v.x,margin,margin+4.0)*band(v.y,179.0,192.0)*smoothstep(6.0,19.0,v.y);
        let angle = clamp(a+u.body.w*0.50,-0.096,0.096)*pendant;
        p = pin+vec2<f32>(cos(angle)*v.x-sin(angle)*v.y,sin(angle)*v.x+cos(angle)*v.y);
    }
    let face = band(p.x-628.0,94.0,197.0)*band(p.y-549.0,117.0,220.0);
    p -= face*vec2<f32>(10.0*yaw,6.0*nod);
    var c = art(p);
    if p.y > 795.0 { c = orbital_light(p,c); }
    if p.y > 424.0 && p.y < 765.0 && abs(p.x-628.0) < 183.0 {
        c = vec4<f32>(speak(p,eye(p,c.rgb)),c.a);
    }
    if u.extra.z+u.extra.w > 0.0 { c = night(p,c); }
    if u.skin_lighting.w > 0.001 && c.a > 0.0 {
        let dist = textureSampleLevel(rim_tex,samp,p/1254.0,0.0).r*85.0;
        let i = select(0,3,p.x>neck.x);
        let light = mix(mix(u.lights[i].rgb,u.lights[i+1].rgb,smoothstep(0.13,0.5,in.uv.y)),
                        u.lights[i+2].rgb,smoothstep(0.5,0.87,in.uv.y));
        c = vec4<f32>(min(vec3<f32>(c.a),c.rgb+light*(c.a*0.52*u.skin_lighting.w*exp(-dist/21.0))),c.a);
    }
    return c;
}
