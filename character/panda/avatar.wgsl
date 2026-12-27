struct Uniforms {
    lights: array<vec4<f32>, 6>,
    skin_lighting: vec4<f32>,
    motion0: vec4<f32>,
    motion1: vec4<f32>,
    taps_eye: vec4<f32>,
    eyes_lr: vec4<f32>,
    lip_neck: vec4<f32>,
    extra: vec4<f32>,
    ears_paws: vec4<f32>,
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
    let look = u.motion0.z;
    let contact = u.motion0.w;
    // Dance (outputs 7-10): body rock, head, bounce and how much joy is showing.
    let rock = u.body.z;
    let sway = u.body.w;
    let hop = u.extra.y;
    let joy = u.extra.z;
    // A little smile while dancing; speech still opens the mouth further.
    let voice = max(clamp(u.motion1.y,0.0,1.0), 0.45*joy);
    let breath = u.motion1.z;
    let neck = u.lip_neck.zw;
    // Keep the entire seated silhouette in view even with tilted ears.
    var p = (in.uv-0.5)*1320.0+627.0;
    // The upper body rocks and bounces; bottom and foot soles follow only a little.
    let seat = vec2<f32>(627.0,1110.0);
    let still = p;
    let lean = p-seat;
    let tilt = -rock*0.085;
    var moved = seat+vec2<f32>(cos(tilt)*lean.x-sin(tilt)*lean.y,sin(tilt)*lean.x+cos(tilt)*lean.y);
    moved.x -= 16.0*rock;
    moved.y = seat.y+(moved.y-seat.y)*(1.0+0.028*hop);
    let soles = smoothstep(800.0,930.0,still.y)*smoothstep(80.0,170.0,abs(still.x-seat.x));
    let free = (1.0-smoothstep(840.0,1060.0,still.y))*(1.0-soles);
    p = mix(still,moved,mix(0.4,1.0,free));
    // The sole on the side the panda leans to turns a touch that way.
    let foot_side = select(-1.0,1.0,p.x>seat.x);
    let foot = vec2<f32>(seat.x+foot_side*252.0,1085.0);
    let toe = p-foot;
    let twist = -foot_side*max(foot_side*rock,0.0)*0.022*(1.0-smoothstep(125.0,215.0,length(toe)));
    p = foot+vec2<f32>(cos(twist)*toe.x-sin(twist)*toe.y,sin(twist)*toe.x+cos(twist)*toe.y);
    let dx = p.x-neck.x;
    let side = select(-1.0,1.0,dx>0.0);
    let x = abs(dx);
    let y = p.y;
    let raise = u.body.x;
    let skull = 1.0-smoothstep(614.0,753.0,y);
    let belly = smoothstep(634.0,772.0,y)*(1.0-smoothstep(861.0,1030.0,y))*band(x,148.0,322.0);
    p.x -= belly*(head*4.0+dx*0.017*breath);
    p.y += belly*raise;
    // Each forepaw rolls around the outer shoulder. The inner and bottom
    // transitions are anchored between paws and above the hind feet.
    let tap = select(u.ears_paws.z,u.ears_paws.w,dx>0.0);
    let paw = smoothstep(0.0,52.0,x)*band(x-167.0,158.0,216.0)
            *smoothstep(672.0,758.0,y)*(1.0-smoothstep(871.0,936.0,y));
    p.y += paw*tap*(11.0+14.0*band(x,75.0,277.0));
    p.x += paw*side*tap*(4.0+0.052*(y-809.0));

    let a = (head*0.064+sway*0.13)*skull;
    let r = p-neck;
    p = neck+vec2<f32>(cos(a)*r.x-sin(a)*r.y,sin(a)*r.x+cos(a)*r.y);
    p -= skull*vec2<f32>(head*9.0+sway*16.0,11.0*nod+9.0*hop-raise);
    let ear = select(u.ears_paws.x,u.ears_paws.y,dx>0.0);
    let local = vec2<f32>(abs(p.x-neck.x)-308.0,p.y-175.0);
    let ear_mask = band(length(local/vec2<f32>(152.0,171.0)),0.78,1.19)
                 *smoothstep(122.0,294.0,abs(p.x-neck.x));
    p.x -= side*ear_mask*ear*(5.0-0.042*local.y);
    p.y += ear_mask*ear*(8.0+0.037*local.x);
    let face = band(p.x-neck.x,236.0,375.0)*band(p.y-451.0,145.0,245.0);
    p.x -= 19.0*head*face;
    p.y -= 9.0*nod*face;

    // Put the opening below the original two cheek arcs, leaving the nose fixed.
    let loud = smoothstep(0.62,0.97,voice);
    let lip = (p.x-u.lip_neck.x)/u.taps_eye.w;
    let cheek = 1.0-(2.0*abs(lip)-1.0)*(2.0*abs(lip)-1.0);
    let line = u.lip_neck.y+u.extra.x*cheek-4.5*abs(lip);
    let d = p.y-line;
    // Lip shape from speech: form < 0 purses the mouth (rounded vowels such as O and U), > 0 spreads it (I, E).
    let round_lips = max(-u.extra.w,0.0);
    let wide_lips = max(u.extra.w,0.0);
    let span = abs(lip)/((0.60+0.34*loud)*(1.0+0.16*wide_lips-0.38*round_lips));
    let gap = max(0.0,1.0-span*span)*voice;
    let round_lip = u.lip_neck.y+(36.0+23.0*loud)*voice*(1.0-span*span);
    let bottom = max(0.0, mix(gap*(36.0+23.0*loud),round_lip-line,
                     smoothstep(0.0,0.42,voice)*band(span,0.44,0.92)))
                 *(1.0+0.35*round_lips-0.25*wide_lips);
    var q=p;
    // Sample the chin below the lower lip without dragging a second smile into it.
    if d>0.0 && gap>0.0 {
        q.y = line+max(0.0,d-bottom)*120.0/(120.0-bottom);
        if d>=120.0 {q.y=p.y;}
    }
    var c=sample_art(q);
    if gap>0.0 && d > -2.0 && d<bottom+3.0 {
        let cover=smoothstep(-1.6,0.0,d)*(1.0-smoothstep(bottom,bottom+1.6,d));
        let tongue = u.lip_neck.y+voice*(21.0+14.0*loud+21.0*span*span)-line;
        let inside = mix(vec3<f32>(0.265,0.104,0.106),vec3<f32>(1.0,0.57,0.55),smoothstep(tongue-1.0,tongue+1.0,d));
        let ink=mix(vec3<f32>(0.15,0.08,0.07),inside,smoothstep(0.5,2.6,min(d,bottom-d)));
        c=vec4<f32>(mix(c.rgb,ink,cover*smoothstep(0.0,0.06,gap)),c.a);
    }

    // Mirror both eyes into the same local space. Positive X points to the ear.
    let center = select(u.eyes_lr.xy,u.eyes_lr.zw,side>0.0);
    let e = (p-center)*vec2<f32>(side,1.0)*66.0/u.taps_eye.z;
    let blink = select(u.motion1.x,0.0,u.body.y>0.5 && side>0.0);
    if abs(e.x)<111.0 && abs(e.y)<110.0 {
        let radius=length((e-vec2<f32>(0.0,1.0))/vec2<f32>(65.0,65.0));
        let aperture=band(radius,0.91,0.98);
        let pupil=e+vec2<f32>(15.0,1.0);
        let gaze=vec2<f32>(look*side*9.0+contact*5.0,nod*4.0-contact*4.0);
        let iris=pupil-gaze;
        let edge=length(iris/vec2<f32>(51.5,58.0));
        let src=p-vec2<f32>(side,1.0)*gaze*u.taps_eye.z/66.0;
        let white=mix(vec3<f32>(0.90,0.83,0.78),vec3<f32>(1.0,0.99,0.97),smoothstep(-63.0,-29.0,e.y));
        let shifted=mix(white,sample_art(src).rgb,band(edge,0.98,1.015));
        var rgb=mix(c.rgb,shifted,aperture*smoothstep(0.0,1.0,length(gaze)));
        let lid=13.0-0.0048*e.x*e.x;
        let upper=mix(-91.0,lid,blink);
        let lower=mix(76.0,lid,blink);
        let zone=length((e+vec2<f32>(0.0,8.0))/vec2<f32>(73.0,86.0));
        let mask=band(zone,1.0,1.09);
        let closed=max(1.0-smoothstep(upper-1.5,upper+1.5,e.y),smoothstep(lower-1.5,lower+1.5,e.y));
        let fur=u.skin_lighting.rgb*mix(0.95,1.05,smoothstep(-66.0,65.0,e.y));
        let lashes=band(e.x-74.0,22.0,33.0)*band(e.y+15.0,30.0,46.0);
        rgb=mix(rgb,fur,max(mask,lashes)*max(closed,smoothstep(0.84,1.0,blink))*smoothstep(0.0,0.14,blink));
        let lash=band(e.y-upper,2.4,5.5)*band(e.x-2.0,51.0,66.0);
        rgb=mix(rgb,vec3<f32>(0.093,0.051,0.043),lash*smoothstep(0.09,0.32,blink));
        c=vec4<f32>(rgb,c.a);
    }
    return c;
}
