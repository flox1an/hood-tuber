const $=id=>document.getElementById(id)
const overlay=document.documentElement.classList.contains("overlay")
const channels={head:'Head turn',nod:'Nod',eyes:'Gaze',blink:'Blink',mouth:'Mouth',hood:'Breathing & hood',arms:'Typing'}
const names=Object.keys(channels)
for(const name of names){
 $('controls').insertAdjacentHTML('beforeend','<div><label for="'+name+'">'+channels[name]+'<span><input aria-label="Auto '+channels[name]+'" type="checkbox" checked id="auto'+name+'"> Auto</span></label><input id="'+name+'" type="range" min="'+(['blink','mouth'].includes(name)?0:-100)+'" max="100" value="0"></div>')
 $(name).oninput=()=>$('auto'+name).checked=false
}
let running=true
$('pause').onclick=()=>{running=!running;$('pause').textContent=running?'Pause':'Resume'}
$('all').onclick=()=>{for(const n of names)$('auto'+n).checked=true;if(!running){running=true;$('pause').textContent='Pause'}}
$('reset').onclick=()=>{for(const n of names){$(n).value=0;$('auto'+n).checked=false}}
const canvas=$('avatar'), gl=canvas.getContext('webgl2',{premultipliedAlpha:true})
function fail(msg){$('error').textContent=msg;throw Error(msg)}
if(!gl)fail('Please open in a browser with WebGL 2 enabled.')
const program=gl.createProgram()
function shader(type,src){
 const s=gl.createShader(type);gl.shaderSource(s,'#version 300 es\n'+src);gl.compileShader(s)
 if(!gl.getShaderParameter(s,gl.COMPILE_STATUS))fail(gl.getShaderInfoLog(s))
 gl.attachShader(program,s)
}
shader(gl.VERTEX_SHADER,`{{vertex}}`)
shader(gl.FRAGMENT_SHADER,`{{fragment}}`)
gl.linkProgram(program)
if(!gl.getProgramParameter(program,gl.LINK_STATUS))fail(gl.getProgramInfoLog(program))
gl.useProgram(program)
const loc=names.map(n=>gl.getUniformLocation(program,n))
const tapsLocation=gl.getUniformLocation(program,'taps')

let loadedModel=null,started=false
const art=new Image()
const avatarTex=gl.createTexture()
art.onload=()=>{
 gl.activeTexture(gl.TEXTURE0)
 gl.bindTexture(gl.TEXTURE_2D,avatarTex)
 gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL,true)
 gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE)
 gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE)
 gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,art)
 gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR)
 makeRim(art)
 if(!started){started=true;requestAnimationFrame(frame)}
}
art.onerror=()=>fail('Could not load the character image.')
function loadAvatar(model){
 const next=model||'default'
 if(loadedModel===next)return
 loadedModel=next
 art.src='/avatar.png?m='+encodeURIComponent(next)
}
loadAvatar('default')
const rand=(a,b)=>a+Math.random()*(b-a), sin=Math.sin
let t=0,last=0,blinkAt=1.6,nextPose=0,nextLook=0,look=0,yaw=0,pitch=0,targetX=0,targetY=0,targetLook=0
let mode='rest',end=2.2,speaking=true,speechEnd=2.6,speechStart=0
const strokes=[0,0],velocity=[0,0]
let nextStroke=0,hand=0
function typeMotion(dt){
 if(typingNow()&&t>=nextStroke){
  if(Math.random()<.78)hand=1-hand
  velocity[hand]=rand(38,59)
  nextStroke=t+rand(.09,.19)+(Math.random()<.13?.2:0)
 }
 // Integrate short keystrokes with a small rebound, independently per hand.
 for(let i=0;i<2;i++){
  for(let left=dt;left>0;left-=.006){
   const step=Math.min(left,.006)
   velocity[i]-=(1450*strokes[i]+41*velocity[i])*step
   strokes[i]+=velocity[i]*step
  }
 }
 return strokes[1]-strokes[0]
}
function animate(dt){
 t+=dt
 if(t>end){mode=mode==='rest'?'type':'rest';end=t+(mode==='rest'?rand(2,5):rand(1.4,4.2));nextPose=t}
 if(t>nextPose){targetX=rand(-.9,.9);targetY=typingNow()?.86:rand(-.72,.4);nextPose=t+rand(1.3,4.6)}
 if(t>nextLook){targetLook=rand(-1,1);nextLook=t+rand(.45,2.8)}
 yaw+=(targetX-yaw)*(1-Math.exp(-dt*3))
 pitch+=((typingNow()?.86:targetY)-pitch)*(1-Math.exp(-dt*4))
 look+=(targetLook-look)*(1-Math.exp(-dt*19))
 if(t>blinkAt+.22)blinkAt=t+rand(2,6)
 const blink=Math.min(1,Math.max(0,1.36-Math.abs(t-blinkAt-.105)*13))
 if(t>speechEnd){speaking=!speaking;speechStart=t;speechEnd=t+(speaking?rand(.75,3.8):rand(.38,2.4))}
 const mouth=overlay||micActive()?voicePose(dt):speaking?Math.min(1,(t-speechStart)*7,(speechEnd-t)*7)*Math.max(0,.42+.36*sin(24*t)+.21*sin(39*t)):0
 return [yaw,pitch-.13*mouth,look,blink,mouth,.75*sin(t*1.52)+.25*sin(t*2.35),typeMotion(dt)]
}
function frame(now){
 const dt=Math.min(.06,(now-last)/1000);last=now
 const pose=running?animate(dt):null
 names.forEach((n,i)=>{
  if(pose&&$('auto'+n).checked)$(n).value=Math.round(pose[i]*100)
  const value=$(n).value/100
  if(n==='arms'){
   if(running&&$('autoarms').checked)gl.uniform2fv(tapsLocation,strokes)
   else gl.uniform2f(tapsLocation,Math.max(-value,0),Math.max(value,0))
  }else gl.uniform1f(loc[i],value)
 })
 updateLight(now,dt)
 gl.drawArrays(gl.TRIANGLES,0,3)
 requestAnimationFrame(frame)
}
