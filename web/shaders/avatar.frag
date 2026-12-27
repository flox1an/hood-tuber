
precision highp float;
in vec2 uv;
out vec4 color;
uniform sampler2D art;
uniform sampler2D rim;
uniform vec3 lights[6];
uniform float lighting;
vec3 illumination(int i,float y){
 return mix(mix(lights[i],lights[i+1],smoothstep(.15,.45,y)),lights[i+2],smoothstep(.45,.75,y));
}
uniform float head,nod,eyes,contact,blink,mouth,hood;
uniform vec2 taps,leftEye,rightEye,lipCenter,neckPoint;
uniform float eyeWidth,mouthWidth,curve,facial;
uniform vec3 skin;
float band(float x,float a,float b){return 1.-smoothstep(a,b,abs(x));}
vec4 sampleArt(vec2 p){
 // Check the source coordinates after all motion, not the output rectangle.
 vec2 size=vec2(textureSize(art,0));
 if(any(lessThan(p,vec2(0)))||any(greaterThanEqual(p,size)))return vec4(0);
 return texture(art,p/size);
}
void main(){
 vec2 p=(uv-.5)*1400.+627.;
 // Composite the original lid in front of the sleeves. Its sides taper
 // from x=358/896 at y=990 to x=367/887 just above the lower corners.
 vec2 original=p;
 float lidSide=269.-.039*clamp(p.y-990.,0.,225.);
 float outside=abs(p.x-627.)-lidSide;
 float foreground=smoothstep(955.,958.,p.y)*(1.-smoothstep(2.,6.,outside));
 if(foreground>=1.){color=sampleArt(original);return;}
 float body=1.-smoothstep(935.,959.,p.y)*band(p.x-627.,274.,314.);
 float neck=1.-smoothstep(neckPoint.y-72.,neckPoint.y+104.,p.y);
 // Blend from a fixed collar to the sleeves. No left/right split at the chin.
 float dx=p.x-627.;
 float shoulder=smoothstep(155.,310.,abs(dx));
 float breath=body*hood*mix(1.,shoulder,smoothstep(785.,915.,p.y));
 // Wrist motion is strongest at the lid. Let folds follow the wrist
 // with decreasing amplitude towards the elbow and shoulder.
 float press=dx<0.?taps.x:taps.y;
 float cuff=smoothstep(975.,1095.,p.y)*(1.-smoothstep(1170.,1230.,p.y));
 float stroke=press*cuff*(1.-.94*smoothstep(8.,135.,outside));
 p.y+=breath*(4.+4.*(1.-neck))-stroke*17.;
 p.x-=breath*clamp(dx/310.,-1.,1.)*3.;
 p.x+=sign(dx)*stroke*(.66+5.*smoothstep(2.,36.,outside));
 vec2 r=p-neckPoint;
 float angle=.034*head*neck;
 p=mat2(cos(angle),-sin(angle),sin(angle),cos(angle))*r+neckPoint;
 p-=neck*vec2(head*10.,nod*10.);
 // Parallax inside the hood, with common local coordinates for facial features.
 float face=band(p.x-627.,270.,407.)*band(p.y-630.,168.,316.);
 p-=face*vec2(head*18.,nod*10.);
 vec2 q=p;
 vec2 center=distance(p,leftEye)<distance(p,rightEye)?leftEye:rightEye;
 float eyeX=center.x;
 vec2 e=(p-center)*85./eyeWidth;
 // The iris is a rigid disc behind the stationary eyelids.
 vec2 home=vec2(eyeX<627.?1.:0.,eyeX<627.?-2.:-1.);
 vec2 gazeOffset=vec2(eyes*8.,nod*1.5*(1.-contact)-5.*contact);
 float lip=(p.x-lipCenter.x)/mouthWidth;
 float shape=max(0.,1.-lip*lip);
 float line=lipCenter.y+curve*shape;
 float gap=facial*mouth*shape;
 float top=line-10.*gap, bottom=line+32.*gap;
 // Pull the original lip edges apart and follow the chin into the beard.
 float spread=(p.y<line?-10.:32.)*facial*mouth*band(lip*67.,12.,86.);
 float falloff=p.y<line?27.:100.;
 q.y-=spread*band(p.y-line,0.,falloff);
 color=sampleArt(q);
 if(facial>.5 && abs(e.x)<70. && abs(e.y)<60.){
  vec2 iris=e-home;
  vec2 moved=iris-gazeOffset;
  float oldDisc=1.-smoothstep(55.,58.,length(iris));
  float newDisc=1.-smoothstep(50.,52.,length(moved));
  // Mask in eye space, not in moving iris coordinates.
  float upper=-48.+.005*e.x*e.x;
  float lower=(eyeX>627.?54.:52.)-.0055*e.x*e.x;
  float aperture=smoothstep(upper,upper+6.,e.y)*(1.-smoothstep(lower-1.5,lower,e.y));
  // Reconstruct only the part of the sclera uncovered by the disc.
  vec3 sclera=mix(vec3(.57,.50,.53),vec3(1.,.968,.959),smoothstep(-40.,35.,e.y));
  vec3 eye=mix(color.rgb,sclera,oldDisc);
  vec2 src=center+(home+moved)*eyeWidth/85.;
  eye=mix(eye,sampleArt(src).rgb,newDisc);
  color.rgb=mix(color.rgb,eye,aperture*smoothstep(0.,1.,length(gazeOffset)));
 }
 if(foreground>0.)color=mix(color,sampleArt(original),foreground);
 if(lighting>.001 && color.a>.01){
  float dist=texture(rim,q/1254.).r*85.;
  float fabric=1.-smoothstep(941.,959.,q.y)*band(q.x-627.,274.,314.);
  float edge=exp(-dist/24.)*fabric;
  vec3 light=mix(illumination(0,uv.y),illumination(3,uv.y),smoothstep(.43,.57,uv.x));
  float peak=max(light.r,max(light.g,light.b));
  vec3 dye=mix(vec3(1.),light/max(.01,peak),.91);
  vec3 base=color.rgb/color.a;
  float luma=dot(base,vec3(.2126,.7152,.0722));
  // Reflected blue on folds can be far from the silhouette. Use the
  // original fabric colour and pose-independent coordinates, excluding glasses.
  float innerLimit=312.+218.*(1.-smoothstep(170.,465.,q.y))
                         +65.*smoothstep(775.,865.,q.y);
  float cloth=(1.-smoothstep(innerLimit-24.,innerLimit,q.x))*fabric;
  float blueFold=cloth*smoothstep(.055,.175,base.b-base.r)
                      *smoothstep(.007,.065,base.g-base.r);
  float glasses=band(q.x-627.,304.,322.)*band(q.y-658.,105.,126.);
  float mask=max(blueFold,smoothstep(.03,.54,edge))*(1.-glasses);
  vec3 lit=luma*(.37+.85*peak)*dye+edge*light*.49;
  lit+=vec3(.28)*smoothstep(.69,1.,luma)*peak;
  color.rgb=mix(color.rgb,min(lit,vec3(1.))*color.a,lighting*mask);
 }
 if(facial>.5 && abs(lip)<1. && mouth>.005){
  float opening=smoothstep(top-1.6,top+1.,p.y)*(1.-smoothstep(bottom-1.,bottom+1.6,p.y));
  vec3 inner=mix(vec3(.09,.022,.035),vec3(.31,.065,.09),smoothstep(top,top+38.,p.y));
  float tongue=smoothstep(bottom-13.*gap,bottom-9.*gap+.1,p.y)*band(lip,.24,.68);
  inner=mix(inner,vec3(.91,.42,.43),tongue);
  inner=mix(inner,vec3(.97,.89,.82),smoothstep(.42,.88,mouth)*(1.-smoothstep(top+6.*gap,top+8.*gap+.2,p.y)));
  inner=mix(inner,vec3(.065,.022,.022),1.-smoothstep(0.,3.,min(p.y-top,bottom-p.y)));
  color.rgb=mix(color.rgb,inner,opening);
 }
 if(facial>.5 && blink>0. && abs(e.x)<105. && abs(e.y)<70.){
  float x=e.x*sign(eyeX-627.);
  float mask=band(length(vec2((x-2.)/85.,e.y/60.)),.88,1.08)*band(x-5.,73.,86.)*smoothstep(-60.,-48.,e.y);
  float lash=17.-.0036*x*x;
  float lid=mix(-64.,lash,blink);
  float lower=mix(63.,lash,blink);
  float cover=max(1.-smoothstep(lid-2.,lid+2.,e.y),smoothstep(lower-2.,lower+2.,e.y));
  vec3 lidColor=skin/vec3(1.,.815686,.678431)*mix(vec3(.58,.305,.2),vec3(1.,.795,.666),smoothstep(-52.,38.,e.y));
  lidColor*=1.-.19*smoothstep(25.,90.,x);
  color.rgb=mix(color.rgb,lidColor,mask*max(cover,smoothstep(.88,1.,blink)));
  color.rgb=mix(color.rgb,vec3(.135,.057,.044),mask*band(x,62.,81.)*band(e.y-lid,3.,6.)*smoothstep(.1,.45,blink));
 }
}