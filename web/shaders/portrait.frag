precision highp float;
in vec2 uv;
out vec4 color;
uniform sampler2D art,rim;
uniform vec3 lights[6],skin;
uniform float lighting,head,nod,eyes,contact,blink,mouth,hood;
uniform vec2 taps,leftEye,rightEye,lipCenter,neckPoint;
uniform float eyeWidth,mouthWidth,curve,facial;
float band(float x,float inner,float outer){return 1.-smoothstep(inner,outer,abs(x));}
vec3 side(int i){
 return mix(mix(lights[i],lights[i+1],smoothstep(.15,.45,uv.y)),lights[i+2],smoothstep(.45,.75,uv.y));
}
void main(){
 // Preserve source aspect ratio, with a square 1254-unit calibration space.
 vec2 size=vec2(textureSize(art,0));
 vec2 p=(uv-.5)*1400.+627.;
 float weight=1.-smoothstep(neckPoint.y-110.,neckPoint.y+50.,p.y);
 float angle=.042*head*weight;
 p=mat2(cos(angle),-sin(angle),sin(angle),cos(angle))*(p-neckPoint)+neckPoint;
 p-=weight*vec2(12.*head,10.*nod);
 p.y+=hood*(3.+2.*weight);
 vec2 center=distance(p,leftEye)<distance(p,rightEye)?leftEye:rightEye;
 vec2 e=(p-center)/eyeWidth;
 float eye=band(length(e*vec2(1.,1.4)),.76,1.)*facial;
 vec2 q=p;
 q.x-=eyes*eyeWidth*.11*eye;
 q.y+=contact*eyeWidth*.085*eye;
 vec2 lip=(p-lipCenter)/mouthWidth;
 float line=curve/mouthWidth*max(0.,1.-lip.x*lip.x);
 float gap=mouth*max(0.,1.-lip.x*lip.x)*facial;
 float spread=lip.y<line?-.12:.43;
 q.y-=spread*gap*mouthWidth*band(lip.y-line,.1,.95);
 vec2 st=(q-627.)*max(size.x,size.y)/1254./size+.5;
 if(any(lessThan(st,vec2(0)))||any(greaterThanEqual(st,vec2(1)))){color=vec4(0);return;}
 color=texture(art,st);
 float lid=.16-.24*e.x*e.x;
 float closure=smoothstep(.0,.15,blink)*smoothstep(.68*(1.-blink),.72*(1.-blink)+.02,abs(e.y-lid*blink));
 vec3 eyelid=mix(skin,skin*.21,band(e.y-lid,.026,.067)*smoothstep(.65,1.,blink));
 color.rgb=mix(color.rgb,eyelid*color.a,eye*closure);
 float opening=smoothstep(-.12*gap-.02,-.12*gap,lip.y-line)*band(max(0.,lip.y-line),.43*gap,.43*gap+.02)*smoothstep(.0,.04,gap);
 vec3 inside=mix(vec3(.15,.035,.06),vec3(.86,.34,.39),smoothstep(.24*gap,.32*gap+.01,lip.y-line));
 color.rgb=mix(color.rgb,inside*color.a,opening);
 float edge=exp(-texture(rim,st).r*max(size.x,size.y)/30000.);
 vec3 light=mix(side(0),side(3),smoothstep(.43,.57,uv.x));
 color.rgb=mix(color.rgb,light*color.a,edge*lighting*.82);
}
