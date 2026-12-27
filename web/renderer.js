const $=id=>document.getElementById(id)
const overlay=document.documentElement.classList.contains("overlay")
const channels={head:'Head turn',nod:'Nod',eyes:'Horizontal gaze',contact:'Eye contact',blink:'Blink',mouth:'Mouth',hood:'Breathing & hood',arms:'Typing'}
const names=Object.keys(channels)
for(const name of names){
 $('controls').insertAdjacentHTML('beforeend','<div><label for="'+name+'">'+channels[name]+'<span><input aria-label="Auto '+channels[name]+'" type="checkbox" checked id="auto'+name+'"> Auto</span></label><input id="'+name+'" type="range" min="'+(['blink','mouth','contact'].includes(name)?0:-100)+'" max="100" value="0"></div>')
 $(name).oninput=()=>$('auto'+name).checked=false
}
let running=true
$('pause').onclick=()=>{running=!running;$('pause').textContent=running?'Pause':'Resume'}
$('all').onclick=()=>{for(const n of names)$('auto'+n).checked=true;if(!running){running=true;$('pause').textContent='Pause'}}
$('reset').onclick=()=>{for(const n of names){$(n).value=0;$('auto'+n).checked=false}}
const canvas=$('avatar'), gl=canvas.getContext('webgl2',{premultipliedAlpha:true})
function fail(msg){$('error').textContent=msg;throw Error(msg)}
if(!gl)fail('Please open in a browser with WebGL 2 enabled.')
let program,loc,tapsLocation,lighting,palette,rig,loadedModel,requested,art,started=false,version=0
const avatarTex=gl.createTexture(),rimTex=gl.createTexture()
function compileAvatar(fragment){
 const next=gl.createProgram()
 try{
  for(const [type,src] of [[gl.VERTEX_SHADER,`{{vertex}}`],[gl.FRAGMENT_SHADER,fragment]]){
   const shader=gl.createShader(type)
   gl.shaderSource(shader,'#version 300 es\n'+src)
   gl.compileShader(shader)
   gl.attachShader(next,shader)
   gl.deleteShader(shader)
   if(!gl.getShaderParameter(shader,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(shader))
  }
  gl.linkProgram(next)
  if(!gl.getProgramParameter(next,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(next))
  return next
 }catch(e){gl.deleteProgram(next);throw e}
}
function setRig(data){
 rig=data
 const uniform=name=>gl.getUniformLocation(program,name)
 for(const [key,name] of Object.entries({left:'leftEye',right:'rightEye',mouth:'lipCenter',neck:'neckPoint'}))gl.uniform2fv(uniform(name),rig[key])
 for(const name of ['eyeWidth','mouthWidth','curve'])gl.uniform1f(uniform(name),rig[name])
 gl.uniform1f(uniform('facial'),Number(rig.face))
 gl.uniform3fv(uniform('skin'),rig.skin.slice(1).match(/../g).map(x=>parseInt(x,16)/255))
}
async function loadAvatar(model,force=false){
 if(!force&&requested===model)return
 requested=model
 const token=++version,query='?m='+encodeURIComponent(model),image=new Image()
 image.src='/avatar.png'+query
 try{
  const [profile,shader]=await Promise.all([fetch('/rig'+query),fetch('/avatar.frag'+query),image.decode()])
  if(!profile.ok||!shader.ok)throw Error('Missing or invalid character files')
  const data=await profile.json(),fragment=await shader.text()
  if(token!==version)return
  const next=compileAvatar(fragment)
  if(program)gl.deleteProgram(program)
  program=next;gl.useProgram(program)
  const uniform=name=>gl.getUniformLocation(program,name)
  loc=names.map(uniform);tapsLocation=uniform('taps')
  lighting=uniform('lighting');palette=uniform('lights[0]')
  setRig(data)
  art=image
  gl.activeTexture(gl.TEXTURE0)
  gl.bindTexture(gl.TEXTURE_2D,avatarTex)
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL,true)
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE)
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE)
  gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,art)
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR)
  makeRim(art)
  loadedModel=model
  if(!overlay){
   $('editRig').disabled=false
   $('modelStatus').textContent=data.face?'Character ready.':'Set face points to enable eyes and mouth.'
   if($('cropDialog').open)$('ghost').src=art.src
  }
  if(!started){started=true;requestAnimationFrame(frame)}
 }catch(e){
  if(token!==version)return
  console.error(e)
  if(!overlay)$('modelStatus').textContent='Could not load '+model+' · '+e.message
  if(!started&&model!=='default')loadAvatar('default')
 }
}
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
// Group syllables into phrases. Look up briefly, then allow time to look away.
let lastSpeech=-10,phraseStart=0,glanceAt=Infinity,glanceEnd=0,focus=0
function audienceGaze(dt,level){
 if(level>.06){
  if(t-lastSpeech>.48){
   phraseStart=t
   glanceAt=Math.max(t+rand(.18,.52),glanceEnd>0?glanceEnd+rand(.9,1.8):0)
  }
  lastSpeech=t
 }
 if(t-lastSpeech>.48){
  glanceAt=Infinity
  glanceEnd=Math.min(glanceEnd,t)
 }else if(t>=glanceAt&&t-phraseStart>.16&&t-lastSpeech<.18){
  glanceEnd=t+rand(1.05,2.25)
  glanceAt=glanceEnd+rand(1.4,3.8)
 }
 const desired=t<glanceEnd?1:0
 focus+=(desired-focus)*(1-Math.exp(-dt*(desired?16:9)))
 return $('autocontact').checked?focus:$('contact').value/100
}
function animate(dt){
 t+=dt
 if(t>end){mode=mode==='rest'?'type':'rest';end=t+(mode==='rest'?rand(2,5):rand(1.4,4.2));nextPose=t}
 if(t>nextPose){targetX=rand(-.9,.9);targetY=typingNow()?.86:rand(-.72,.4);nextPose=t+rand(1.3,4.6)}
 if(t>nextLook){targetLook=rand(-1,1);nextLook=t+rand(.45,2.8)}
 if(t>blinkAt+.22)blinkAt=t+rand(2,6)
 const blink=Math.min(1,Math.max(0,1.36-Math.abs(t-blinkAt-.105)*13))
 if(t>speechEnd){speaking=!speaking;speechStart=t;speechEnd=t+(speaking?rand(.75,3.8):rand(.38,2.4))}
 const mouth=overlay||micActive()?voicePose(dt):speaking?Math.min(1,(t-speechStart)*7,(speechEnd-t)*7)*Math.max(0,.42+.36*sin(24*t)+.21*sin(39*t)):0
 const attention=audienceGaze(dt,mouth)
 const restingPitch=typingNow()?.86:targetY
 yaw+=(targetX*(1-.86*attention)-yaw)*(1-Math.exp(-dt*3))
 pitch+=(restingPitch*(1-attention)-.44*attention-pitch)*(1-Math.exp(-dt*4))
 look+=(targetLook*(1-.96*attention)-look)*(1-Math.exp(-dt*19))
 return [yaw,pitch-.13*mouth,look,attention,blink,mouth,.75*sin(t*1.52)+.25*sin(t*2.35),typeMotion(dt)]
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
