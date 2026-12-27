// Distance to the nearest transparent pixel in the unposed drawing.
function makeRim(image){
 const w=image.width,h=image.height
 const c=document.createElement('canvas');c.width=w;c.height=h
 const ctx=c.getContext('2d');ctx.drawImage(image,0,0)
 const pixels=ctx.getImageData(0,0,w,h).data
 const d=new Uint8Array(w*h)
 for(let i=0;i<d.length;i++){
  const x=i%w
  if(x&&x<w-1&&i>=w&&pixels[i*4+3]>100)
   d[i]=Math.min(255,d[i-1]+3,d[i-w]+3,d[i-w-1]+4,d[i-w+1]+4)
 }
 for(let i=d.length-w-2;i>=0;i--)
  if(d[i])d[i]=Math.min(d[i],d[i+1]+3,d[i+w]+3,d[i+w-1]+4,d[i+w+1]+4)
 gl.activeTexture(gl.TEXTURE1)
 gl.bindTexture(gl.TEXTURE_2D,rimTex)
 gl.pixelStorei(gl.UNPACK_ALIGNMENT,1)
 gl.texImage2D(gl.TEXTURE_2D,0,gl.R8,w,h,0,gl.RED,gl.UNSIGNED_BYTE,d)
 gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR)
 gl.uniform1i(gl.getUniformLocation(program,'rim'),1)
 gl.activeTexture(gl.TEXTURE0)
}


const target=new Float32Array(19),current=new Float32Array(19)
const network=location.protocol==='http:'
const backdrop=$('backdrop'),ctx=backdrop.getContext('2d',{willReadFrequently:true})
const video=document.createElement('video');video.muted=true;video.playsInline=true
let lightMode='off',lastSample=-200,stream=null,sourceURL='',sending=false,revision=0

function stopLight(){
 revision++
 if(config.obsSource)save({obsSource:''})
 if(stream)stream.getTracks().forEach(track=>track.stop())
 stream=null;video.pause();video.srcObject=null;video.removeAttribute('src')
 if(sourceURL)URL.revokeObjectURL(sourceURL)
 sourceURL='';lightMode='off';target.fill(0);backdrop.hidden=true
 $('lightTools').hidden=true;$('region').hidden=true;$('file').value=''
 $('status').textContent='Original lighting'
}
function startLight(type){
 $('tracking').hidden=true;$('manualRegion').hidden=false
 lightMode=type;backdrop.hidden=false
 $('lightTools').hidden=$('region').hidden=type==='demo'
 $('status').textContent=type==='demo'?'Demo · cycling colors':type==='screen'?'Screen share active':'Local video file'
}
$('off').onclick=stopLight
$('demo').onclick=()=>{stopLight();startLight('demo')}
$('pick').onclick=()=>$('file').click()
$('file').onchange=async()=>{
 const file=$('file').files[0];if(!file)return
 stopLight();const id=revision
 sourceURL=URL.createObjectURL(file);video.src=sourceURL;video.loop=true
 try{await video.play();if(id===revision)startLight('video')}
 catch{if(id===revision){stopLight();$('status').textContent='Unsupported video format.'}}
}
$('share').onclick=async()=>{
 stopLight();const id=revision
 if(!navigator.mediaDevices?.getDisplayMedia){$('status').textContent='Please open in Chrome or Brave for screen sharing.';return}
 try{
  const result=await navigator.mediaDevices.getDisplayMedia({video:true,audio:false})
  if(id!==revision){result.getTracks().forEach(t=>t.stop());return}
  stream=result;stream.getVideoTracks()[0].onended=()=>{if(id===revision)stopLight()}
  video.srcObject=stream;await video.play()
  if(id===revision)startLight('screen')
 }catch{if(id===revision){stopLight();$('status').textContent='Screen sharing cancelled or blocked.'}}
}

function sampleLight(time){
 if(lightMode==='demo'){
  const gradient=ctx.createLinearGradient(4,0,108,112)
  for(const [i,h] of [[0,157],[.5,267],[1,356]])
   gradient.addColorStop(i,'hsl('+((h+time*.018)%360)+' 86% 54%)')
  ctx.fillStyle=gradient;ctx.fillRect(0,0,112,112)
 }else{
  const image=video
  if(!image)return
  const w=image.videoWidth||image.width,h=image.videoHeight||image.height
  if(!w||!h||(image===video&&video.readyState<2))return
  const side=Math.min(w,h)*$('size').value/100
  ctx.clearRect(0,0,112,112)
  ctx.drawImage(image,(w-side)*$('posX').value/100,(h-side)*$('posY').value/100,side,side,0,0,112,112)
 }
 const pixels=ctx.getImageData(0,0,112,112).data
 for(let i=0;i<6;i++){
  const row=i%3,x=[27,13,18][row],cx=i<3?x:111-x,cy=[17,50,83][row]
  const rgb=[0,0,0]
  for(let y=cy-10;y<=cy+10;y++)for(let j=cx-9;j<=cx+9;j++)
   for(let c=0;c<3;c++)rgb[c]+=(pixels[(112*y+j)*4+c]/255)**2.2
  for(let c=0;c<3;c++)target[3*i+c]=(rgb[c]/399)**(1/2.2)
 }
 target[18]=$('intensity').value/100
}
function updateLight(now,dt){
 if(!overlay&&lightMode!=='off'&&lightMode!=='obs'&&now-lastSample>=100){
  lastSample=now;sampleLight(now)
 }
 const response=(overlay||lightMode==='obs')?Math.min(16,Math.max(6,config.lightHz||6)):6
 const blend=1-Math.exp(-dt*response)
 for(let i=0;i<19;i++)current[i]+=(target[i]-current[i])*blend
 gl.uniform3fv(palette,current.subarray(0,18))
 gl.uniform1f(lighting,current[18])
}

$('send').disabled=!network
if(!network)$('linkLabel').textContent='Start the local server to send light to OBS'

let config={},obs={},activity=false,mouthGoal=0,mouthPose=0,lastMeter=0
const micActive=()=>!!config.mic
function voicePose(dt){
 if(performance.now()-lastMeter>350)mouthGoal=0
 mouthPose+=(mouthGoal-mouthPose)*(1-Math.exp(-dt*(mouthGoal>mouthPose?36:17)))
 return mouthPose
}
function typingNow(){
 return config.typing==='keys'?activity:config.typing==='off'?false:mode==='type'
}

let queue=Promise.resolve()
function post(path,data={}){
 return fetch(path,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(data),keepalive:true})
 .then(r=>{if(!r.ok)throw Error()})
}
function command(path,data){
 if(!network)return
 $('saved').textContent='Saving…'
 queue=queue.then(()=>post(path,data)).then(()=>$('saved').textContent='Saved locally')
 .catch(()=>$('saved').textContent='Error · check server or input')
}
function save(patch){
 Object.assign(config,patch)
 command('/settings',patch)
}
function choices(id,items,title){
 const el=$(id),selected=config[id]
 const values=new Set(items)
 if(selected)values.add(selected)
 el.replaceChildren(new Option(title,''))
 for(const name of values)el.add(new Option(name,name))
 el.value=selected||''
}

function updatePills(){
 const setPill=(id,state,label)=>{
  const el=$(id)
  el.classList.toggle('ok',state==='ok')
  el.classList.toggle('warn',state==='warn')
  el.lastElementChild.textContent=label
 }
 setPill('pillObs',obs.connected?'ok':'warn',obs.connected?'OBS connected':'OBS offline')
 setPill('pillAvatar',obs.avatars>0?'ok':'',obs.avatars>0?'Avatar · '+obs.avatars+'×':'No avatar view')
 setPill('pillMic',config.mic&&obs.connected?(config.voiceEnabled?'ok':'warn'):'',config.mic?'Mic · '+config.mic:'Mic off')
 setPill('pillLight',obs.light==='active'||(lightMode!=='off'&&lightMode!=='obs')?'ok':'',obs.light==='active'?'Light live':lightMode!=='off'&&lightMode!=='obs'?'Light · '+lightMode:'Light off')
}

function updateSummary(){
 const list=$('summaryList')
 if(!list)return
 const items=[
  ['OBS WebSocket',!!obs.connected,obs.connected?'Connected':'Not connected'],
  ['Avatar browser view',obs.avatars>0,obs.avatars>0?obs.avatars+' open':'Open in OBS'],
  ['Microphone lip-sync',!!config.mic,config.mic||'Optional'],
  ['Ambient lighting',!!config.obsSource,config.obsSource||'Optional'],
  ['Typing mode',true,config.typing==='keys'?'Real keyboard':config.typing==='off'?'Off':'Simulated'],
 ]
 list.replaceChildren(...items.map(([name,ok,val])=>{
  const li=document.createElement('li')
  const a=document.createElement('span');a.textContent=name
  const b=document.createElement('span');b.className=ok?'badge-ok':'badge-pending';b.textContent=val
  li.append(a,b)
  return li
 }))
 if($('stepNav')){
  const done={1:!!obs.connected,2:obs.avatars>0,3:!!config.mic,4:!!config.obsSource,5:false}
  for(const btn of $('stepNav').children){
   const s=Number(btn.dataset.step)
   btn.classList.toggle('done',done[s]&&s!==walkStep)
  }
 }
}

function updateGateMarkers(){
 const openDb=Number($('gate').value)
 const closeDb=Math.max(-70,openDb-4)
 const pct=db=>Math.max(0,Math.min(100,((db+70)/70)*100))
 const op=pct(openDb),cl=pct(closeDb)
 $('gateMarker').style.left=op+'%'
 $('closeMarker').style.left=cl+'%'
 $('gateBand').style.left=cl+'%'
 $('gateBand').style.width=Math.max(0,op-cl)+'%'
}

function updateSceneWarning(){
 const warn=$('sceneWarning')
 if(!warn)return
 const same=!!(config.obsSource&&placement?.sceneName&&config.obsSource===placement.sceneName)
 warn.hidden=!same
}

function updateModelsUI(){
 const sel=$('modelSelect')
 if(!sel)return
 const selected=config.model||'default'
 const items=obs.models||[]
 const signature=JSON.stringify([selected,items])
 if(sel.dataset.list===signature)return
 sel.dataset.list=signature
 sel.replaceChildren(new Option('Default (Hoodie v2)','default'))
 for(const name of items)sel.add(new Option(name.replace(/\.png$/i,''),name))
 if(selected!=='default'&&!items.includes(selected))sel.add(new Option(selected+' (missing)',selected))
 sel.value=selected
}

function statusUI(){
 $('micOfflineNote').hidden=!!obs.connected
 $('startup').checked=!!obs.autostart
 $('obsLogin').hidden=!!obs.connected
 $('obsConnected').hidden=!obs.connected
 $('createSourceStep2').hidden=!obs.connected
 const fb=obs.sourceFeedback||''
 $('sourceFeedback').textContent=fb
 $('sourceFeedback2').textContent=fb
 $('online').textContent=[obs.message,obs.light&&'Light '+obs.light].filter(Boolean).join(' · ')
 $('connections').textContent=obs.avatars?obs.avatars+' avatar view'+(obs.avatars===1?'':'s')+' open':'No avatar view open'
 $('problem').textContent=obs.keyError||''
 if(!activity&&config.typing==='keys'){
  $('keyInfo').textContent=obs.keyState||'Checks only whether a key was pressed recently. No characters or keycodes.'
 }
 $('obsKey').placeholder=config.saved?'Saved in Keychain · leave blank':'Password from Show Connect Info'
 $('forget').hidden=!config.saved
 choices('mic',obs.inputs||[],'Microphone off')
 choices('obsSource',[...(obs.scenes||[]),...(obs.inputs||[])],'No OBS background')
 $('meterPanel').hidden=!config.mic
 updateModelsUI()
 updateSceneWarning()
 updatePills()
 updateSummary()
}

const sliders=['size','posX','posY','gate','intensity','lightHz']
let placement=null
const tracked=()=>lightMode==='obs'&&config.follow&&placement?.box
function trackingUI(){
 const enabled=lightMode==='obs',active=!!tracked()
 $('tracking').hidden=$('trackDialog').hidden=!enabled
 $('follow').checked=$('followDialog').checked=!!config.follow
 $('manualRegion').hidden=active
 $('cropStage').classList.toggle('follow',active)
 $('cropSize').disabled=active
 const text=active
  ? placement.sceneName+' · '+placement.name+' · synced from OBS'
  : enabled&&config.follow
   ? 'No unique avatar match in the active scene. Using manual crop.'
   : 'Manual crop position'
 $('trackInfo').textContent=text
 $('cropHelp').textContent=text+(active?' Move or resize the Avatar directly in OBS.':' Drag the square, click inside the frame, or resize from any corner.')
 updateSceneWarning()
}

function syncOutputs(){
 $('gateValue').textContent=$('gate').value+' dB'
 $('rateValue').textContent=$('lightHz').value+' Hz'
 $('intensityValue').textContent=$('intensity').value+'%'
 $('posXValue').textContent=$('posX').value+'%'
 $('posYValue').textContent=$('posY').value+'%'
 $('sizeValue').textContent=$('size').value+'%'
 updateGateMarkers()
}

function applySettings(next){
 if(next.obsSource!==config.obsSource||next.lightHz!==config.lightHz){
  rateSamples.length=0
  $('actualHz').textContent='Measuring…'
 }
 config=next
 if(!overlay)updateModelsUI()
 if(typeof loadAvatar==='function')loadAvatar(next.model||'default')
 if(!overlay){
  if(!launched){
   launched=true
   if(!next.onboarded&&!next.enabled)openGuide(1)
   else showTab('obs')
  }
  $('voiceEnabled').checked=next.voiceEnabled
  if(document.activeElement!==$('avatarName'))$('avatarName').value=next.avatarName
 }
 $('ratePanel').hidden=!next.obsSource
 if(document.activeElement!==$('obsPort'))$('obsPort').value=next.obsPort
 for(const n of sliders)if(document.activeElement!==$(n))$(n).value=next[n]
 syncOutputs()
 $('typing').value=next.typing;$('send').checked=next.send
 running=next.running;$('pause').textContent=running?'Pause':'Resume'
 for(const n of names){
  $('auto'+n).checked=next['auto'+n]
  if((!running||!next['auto'+n])&&document.activeElement!==$(n))$(n).value=next[n]
 }
 if(!overlay){
  if(next.obsSource){
   if(lightMode!=='obs'){if(stream)stream.getTracks().forEach(t=>t.stop());video.pause();backdrop.hidden=true}
   lightMode='obs';$('lightTools').hidden=false;$('region').hidden=false;$('status').textContent='OBS · '+next.obsSource
  }else if(lightMode==='obs')stopLight()
  statusUI();trackingUI()
 }
}

function wireControls(){
 for(const id of ['follow','followDialog'])$(id).onchange=()=>{
  save({follow:$(id).checked});trackingUI()
 }
 $('connect').onclick=()=>{
  if(!$('obsPort').reportValidity())return
  command('/connect',{obsPort:$('obsPort').valueAsNumber,password:$('obsKey').value});$('obsKey').value=''
 }
 $('disconnect').onclick=()=>command('/disconnect')
 $('refresh').onclick=()=>command('/refresh')
 $('createSourceBtn').onclick=$('createSourceBtn2').onclick=()=>command('/create-source',{})
 $('modelSelect').onchange=()=>save({model:$('modelSelect').value})
 $('openModels').onclick=()=>command('/open-models',{})
 $('refreshModelsBtn').onclick=()=>command('/models-refresh',{})
 $('uploadModelBtn').onclick=()=>$('modelFile').click()
 $('modelFile').onchange=async()=>{
  const file=$('modelFile').files[0];if(!file)return
  if(!file.name.toLowerCase().endsWith('.png')){$('modelStatus').textContent='Please choose a .png file.';return}
  $('modelStatus').textContent='Uploading '+file.name+'…'
  const reader=new FileReader()
  reader.onload=async()=>{
   try{
    const res=await fetch('/models/upload',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({name:file.name,data:reader.result})})
    if(!res.ok)throw Error(await res.text())
    $('modelStatus').textContent='Loaded '+file.name
   }catch(e){$('modelStatus').textContent='Upload failed: '+(e.message||'invalid PNG')}
   finally{$('modelFile').value=''}
  }
  reader.readAsDataURL(file)
 }
 $('forget').onclick=()=>{if(confirm('Delete the saved OBS password from Keychain and disconnect?'))command('/forget')}
 $('mic').onchange=()=>save({mic:$('mic').value,automouth:true})
 $('obsSource').onchange=()=>save({obsSource:$('obsSource').value})
 $('send').onchange=()=>save({send:$('send').checked})
 $('typing').onchange=()=>save({typing:$('typing').value,autoarms:true})
 for(const n of sliders){
  $(n).oninput=syncOutputs
  $(n).onchange=()=>save({[n]:Number($(n).value)})
 }
 for(const n of names){
  $(n).onchange=()=>save({[n]:Number($(n).value),['auto'+n]:false})
  $('auto'+n).onchange=()=>save({[n]:Number($(n).value),['auto'+n]:$('auto'+n).checked})
 }
 for(const id of ['all','reset','pause'])$(id).addEventListener('click',()=>{
  const patch={running}
  for(const n of names){patch[n]=Number($(n).value);patch['auto'+n]=$('auto'+n).checked}
  save(patch)
 })
}

const rateSamples=[]
if(network){
 if(!overlay)wireControls()
 const events=new EventSource('/light?role='+(overlay?'avatar':'studio'))
 const on=(name,fn)=>events.addEventListener(name,e=>fn(JSON.parse(e.data)))
 events.onerror=()=>{activity=false;$('saved').textContent='Server unreachable';$('online').textContent='Disconnected';$('connections').textContent=''}
 events.onopen=()=>$('saved').textContent='Auto-save active'
 on('settings',applySettings)
 on('reload',()=>loadAvatar(config.model||'default',true))
 on('rig',data=>{
  if(data.model===loadedModel)setRig(data.rig)
  if(data.model===requested&&loadedModel!==requested)loadAvatar(requested,true)
 })
 if(!overlay)on('geometry',value=>{placement=value;trackingUI()})
 on('typing',value=>{
  activity=value
  if(!overlay&&config.typing==='keys'){
   $('keyInfo').textContent=value?'Keyboard activity detected.':'Waiting for keypress…'
  }
 })
 on('status',data=>{obs=data;statusUI()})
 on('meter',({db,reason})=>{
  $('meter').value=db;$('micStatus').textContent=reason||(db<=-80?'Silence':Math.round(db)+' dB')
 })
 on('mouth',([value])=>{mouthGoal=value;lastMeter=performance.now()})
 let expiry
 function setLight(values){
  target.set(values);clearTimeout(expiry)
  expiry=setTimeout(()=>{target.fill(0);backdrop.hidden=true;rateSamples.length=0;$('actualHz').textContent='No light updates'},2000)
 }
 if(overlay)on('message',setLight)
 else{
  on('palette',values=>{
   if(lightMode!=='obs')return
   const now=performance.now()
   rateSamples.push(now)
   while(rateSamples.length>2&&now-rateSamples[1]>=2000)rateSamples.shift()
   if(now-rateSamples[0]>=1000){
    const rate=(rateSamples.length-1)*1000/(now-rateSamples[0])
    $('actualHz').textContent='Measured · '+rate.toFixed(1)+' Hz'
   }
   setLight(values);backdrop.hidden=false
   for(let y=0;y<112;y++){
    const g=ctx.createLinearGradient(0,0,112,0)
    for(let i=0;i<2;i++){
     const row=Math.min(2,Math.max(0,(y-17)/33)),k=Math.min(1,Math.floor(row)),f=row-k
     const rgb=[0,1,2].map(c=>{const j=i*9+k*3+c;return Math.round(255*(values[j]*(1-f)+values[j+3]*f))})
     g.addColorStop(i,'rgb('+rgb.join(',')+')')
    }
    ctx.fillStyle=g;ctx.fillRect(0,y,112,1)
   }
  })
  setInterval(async()=>{
   if(sending||!$('send').checked||['obs','off'].includes(lightMode))return
   if(document.hidden)sampleLight(performance.now())
   sending=true
   try{await post('/light',[...target])}catch{}finally{sending=false}
  },125)
 }
}else{
 $('saved').textContent='Offline preview · start the Rust server to save'
}

// Crop Editor modal
if(!overlay){
 const dialog=$('cropDialog'),stage=$('cropStage'),box=$('square'),image=$('cropImage')
 const paint=image.getContext('2d')
 const clip=(v,min,max)=>Math.max(min,Math.min(max,v))
 const fields=['posX','posY','size']
 let drag=null,timer,cycle=0,source=''
 const zones=[]
 for(const right of [false,true])for(const [x,y] of [[27,17],[13,50],[18,83]]){
  const area=document.createElement('i')
  area.style.cssText='left:'+((right?111-x:x)-9)*100/112+'%;top:'+(y-10)*100/112+'%;width:'+1900/112+'%;height:'+2100/112+'%'
  box.append(area);zones.push(area)
 }
 for(const x of [0,1])for(const y of [0,1]){
  const handle=document.createElement('b')
  handle.dataset.corner=x+','+y
  handle.style.cssText='left:'+x*100+'%;top:'+y*100+'%;cursor:'+(x===y?'nwse':'nesw')+'-resize'
  box.append(handle)
 }
 function rect(){
  const {width:w,height:h}=stage.getBoundingClientRect()
  const side=Math.min(w,h)*$('size').value/100
  return {w,h,side,x:(w-side)*$('posX').value/100,y:(h-side)*$('posY').value/100}
 }
 function draw(){
  if(!dialog.open)return
  const {w,h,x,y,side}=rect(),auto=tracked()
  const bounds=auto?[auto.x*w,auto.y*h,auto.w*w,auto.h*h]:[x,y,side,side]
  Object.assign(box.style,{left:bounds[0]+'px',top:bounds[1]+'px',width:bounds[2]+'px',height:bounds[3]+'px'})
  $('cropSize').value=auto?Math.round(bounds[2]/Math.min(w,h)*100):$('size').value
  $('cropPct').textContent=auto?'OBS':$('size').value+'%'
  $('ghost').hidden=!$('showAvatar').checked
  for(const z of zones)z.hidden=!$('showZones').checked
 }
 new ResizeObserver(draw).observe(stage)
 $('showAvatar').onchange=$('showZones').onchange=draw
 function commit(){
  const patch=Object.fromEntries(fields.map(k=>[k,Number($(k).value)]))
  save(patch)
  $('cropState').textContent=network?'Saving…':'Local preview only'
  if(network)queue.then(()=>{$('cropState').textContent=$('saved').textContent})
 }
 $('cropSize').oninput=()=>{$('size').value=$('cropSize').value;syncOutputs();draw()}
 $('cropSize').onchange=commit
 function move(e){
  if(!drag||drag.id!==e.pointerId)return
  const r=stage.getBoundingClientRect(),px=e.clientX-r.left,py=e.clientY-r.top
  const {w,h}=rect()
  let x=px-drag.dx,y=py-drag.dy
  if(drag.corner){
   const [cx,cy]=drag.corner
   const ax=drag.x+(1-cx)*drag.side,ay=drag.y+(1-cy)*drag.side
   const limit=Math.min(cx?w-ax:ax,cy?h-ay:ay)
   const size=Math.max((px-ax)*(cx?1:-1),(py-ay)*(cy?1:-1))
   $('size').value=Math.round(100*Math.min(limit,size)/Math.min(w,h))
   const {side}=rect()
   x=ax-(1-cx)*side;y=ay-(1-cy)*side
  }
  const {side}=rect()
  if(w>side)$('posX').value=clip(Math.round(x*100/(w-side)),0,100)
  if(h>side)$('posY').value=clip(Math.round(y*100/(h-side)),0,100)
  syncOutputs();draw()
 }
 stage.onpointerdown=e=>{
  if(tracked()||e.button!==0||drag)return
  const b=box.getBoundingClientRect(),inside=box.contains(e.target)
  drag={...rect(),id:e.pointerId,corner:e.target.dataset.corner?.split(',').map(Number),
   dx:inside?e.clientX-b.left:b.width/2,dy:inside?e.clientY-b.top:b.height/2}
  stage.setPointerCapture(e.pointerId)
  if(!inside)move(e)
 }
 stage.onpointermove=move
 stage.onlostpointercapture=e=>{if(drag?.id===e.pointerId){drag=null;commit()}}
 async function showFrame(id){
  if(!dialog.open||id!==cycle)return
  if(source!==(config.obsSource||lightMode)){dialog.close();return}
  let frame=video
  try{
   if(lightMode==='obs'){
    const response=await fetch('/crop-preview',{method:'POST',headers:{'Content-Type':'application/json'},body:'{}'})
    if(response.status!==200)throw Error()
    frame=await createImageBitmap(await response.blob())
   }
   if(id!==cycle)return
   const w=frame.videoWidth||frame.width,h=frame.videoHeight||frame.height
   if(!w||!h)throw Error()
   image.width=w;image.height=h
   paint.drawImage(frame,0,0,w,h)
   const native=lightMode==='obs'&&placement?.width&&placement?.height
   const W=native?placement.width:w,H=native?placement.height:h
   stage.style.aspectRatio=W+'/'+H
   stage.style.width='min(100%, '+54*W/H+'vh)'
   stage.hidden=false
   $('cropSource').textContent=source+' · '+W+' × '+H+' · live preview'
   draw()
  }catch{
   if(id!==cycle)return
   stage.hidden=true;$('cropSource').textContent='Waiting for a frame from '+source+'…'
  }finally{if(frame!==video)frame.close()}
  if(id===cycle)timer=setTimeout(()=>showFrame(id),350)
 }
 $('cropButton').onclick=()=>{
  trackingUI()
  source=config.obsSource||lightMode
  $('ghost').src=art.src
  $('cropSource').textContent='Loading '+source+'…';$('cropState').textContent=''
  dialog.showModal();draw();showFrame(++cycle)
 }
 $('doneCrop').onclick=()=>dialog.close()
 dialog.onclose=()=>{cycle++;clearTimeout(timer);image.width=1;stage.hidden=true;drag=null}
}

// Structured Studio tabs & 5-step Guided Setup
let launched=false,walkStep=0
const tabMeta={
 obs:['OBS Connection','Connect via WebSocket to sync audio meters and scene lighting.'],
 mic:['Microphone','Drive lip-sync straight from your OBS mixer volume.'],
 light:['Ambient Lighting','Match the avatar rim lights to the colors behind it.'],
 motion:['Motion & Typing','Tune procedural animation or take manual control.'],
 app:['App Settings','Startup behavior, local storage, and privacy details.']
}

function showTab(tab){
 walkStep=0
 $('tabs').hidden=false
 $('stepNav').hidden=true
 $('wizardIntro').hidden=true
 $('walk').hidden=true
 $('setup').hidden=false
 $('panelTitle').textContent=tabMeta[tab][0]
 $('panelSubtitle').textContent=tabMeta[tab][1]
 $('obsPanel').hidden=tab!=='obs'
 $('micPanel').hidden=tab!=='mic'
 $('lightPanel').hidden=tab!=='light'
 $('motionPanel').hidden=tab!=='motion'
 $('appPanel').hidden=tab!=='app'
 $('avatarNameField').hidden=false
 for(const btn of $('tabs').children){
  btn.setAttribute('aria-pressed',String(tab===btn.dataset.tab))
 }
}

function openGuide(step){
 walkStep=step
 $('tabs').hidden=true
 $('stepNav').hidden=false
 $('wizardIntro').hidden=false
 $('walk').hidden=false
 $('panelTitle').textContent='Setup Guide'
 $('panelSubtitle').textContent='Step '+step+' of 5 — follow along at your own pace.'

 for(let i=1;i<=5;i++)$('step'+i+'Intro').hidden=i!==step
 for(const btn of $('stepNav').children){
  btn.classList.toggle('active',Number(btn.dataset.step)===step)
 }

 // Show only the controls relevant to this step
 $('obsPanel').hidden=step!==1
 $('micPanel').hidden=step!==3
 $('lightPanel').hidden=step!==4
 $('motionPanel').hidden=step!==5
 $('appPanel').hidden=true
 $('avatarNameField').hidden=step===1

 $('back').disabled=step===1
 $('next').textContent=step===5?'Finish & Open Studio':'Next →'
 $('skip').textContent=step===5?'Close':'Skip'
 updateSummary()
}

if(!overlay){
 for(const b of $('tabs').children)b.onclick=()=>showTab(b.dataset.tab)
 for(const b of $('stepNav').children)b.onclick=()=>openGuide(Number(b.dataset.step))
 for(const p of document.querySelectorAll('.pill'))p.onclick=()=>showTab(p.dataset.jump)

 for(const suffix of ['','2']){
  const link=$('url'+suffix),copy=$('copy'+suffix)
  link.textContent=link.href
  copy.onclick=async()=>{
   try{
    await navigator.clipboard.writeText(link.href)
    const old=suffix?'Copy':'Copy URL'
    copy.textContent='Copied'
    setTimeout(()=>copy.textContent=old,1400)
   }catch{
    const range=document.createRange();range.selectNodeContents(link)
    getSelection().removeAllRanges();getSelection().addRange(range)
    copy.textContent='Press ⌘C'
   }
  }
 }

 $('setup').onclick=()=>openGuide(1)
 $('restartGuide').onclick=()=>openGuide(1)
 $('back').onclick=()=>openGuide(Math.max(1,walkStep-1))
 $('next').onclick=()=>{
  if(walkStep<5)openGuide(walkStep+1)
  else{save({onboarded:true});showTab('obs')}
 }
 $('skip').onclick=()=>{save({onboarded:true});showTab('obs')}
 $('voiceEnabled').onchange=()=>save({voiceEnabled:$('voiceEnabled').checked,automouth:true})
 $('avatarName').onchange=()=>save({avatarName:$('avatarName').value.trim()||'Avatar'})
 $('startup').onchange=()=>command('/autostart',{enabled:$('startup').checked})
 $('obsKey').onkeydown=e=>{if(e.key==='Enter')$('connect').click()}
 showTab('obs')
}

if(!overlay){
 const dialog=$('rigDialog'),board=$('rigBoard'),handles=board.querySelectorAll('button')
 let draft,id
 function position(){
  for(const handle of handles){
   const key=handle.dataset.point,[x,y]=draft[key]
   handle.style.left=x/12.54+'%';handle.style.top=y/12.54+'%'
   const radius=key==='neck'?0:key==='mouth'?draft.mouthWidth:draft.eyeWidth
   handle.style.setProperty('--guide',radius*board.clientWidth/627+'px')
  }
 }
 for(const handle of handles){
  handle.onpointerdown=e=>handle.setPointerCapture(e.pointerId)
  handle.onpointermove=e=>{
   if(!handle.hasPointerCapture(e.pointerId))return
   const rect=board.getBoundingClientRect()
   const point=n=>Math.min(1254,Math.max(0,Math.round(n*1254/rect.width)))
   draft[handle.dataset.point]=[point(e.clientX-rect.left),point(e.clientY-rect.top)]
   position()
  }
 }
 const fields=['eyeWidth','mouthWidth','curve','skin']
 for(const name of fields)$(name).oninput=()=>{
  draft[name]=name==='skin'?$(name).value:$(name).valueAsNumber
  position()
 }
 $('editRig').onclick=()=>{
  id=loadedModel;draft=structuredClone(rig)
  $('rigArt').src=art.src
  $('rigTitle').textContent=id==='default'?'Hoodie v2':id.slice(0,-4)
  $('faceOn').checked=true
  $('rigFeedback').textContent=''
  for(const name of fields)$(name).value=draft[name]
  dialog.showModal();position()
 }
 $('cancelRig').onclick=()=>dialog.close()
 $('saveRig').onclick=async()=>{
  draft.face=$('faceOn').checked
  try{
   const res=await fetch('/rig',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({model:id,rig:draft})})
   if(!res.ok)throw Error('Could not save character.')
   $('modelStatus').textContent='Face points saved.'
   dialog.close()
  }catch(e){$('rigFeedback').textContent=e.message}
 }
}
