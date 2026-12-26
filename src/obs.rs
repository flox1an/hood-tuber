use crate::{
    lighting::{geometry, num, sample},
    mac, Action, Shared,
};
use anyhow::{bail, ensure, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};
use tokio::{
    sync::mpsc,
    time::{interval, sleep, timeout, MissedTickBehavior},
};
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};
type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;
fn ms(v: u64) -> Duration {
    Duration::from_millis(v)
}
fn hash(text: String) -> String {
    B64.encode(Sha256::digest(text))
}
fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
async fn write(ws: &mut Socket, v: Value) -> Result<()> {
    timeout(ms(4000), ws.send(Message::Text(v.to_string().into()))).await??;
    Ok(())
}
async fn ask(ws: &mut Socket, kind: &str, id: &str, data: Value) -> Result<()> {
    write(
        ws,
        json!({"op":6,"d":{"requestType":kind,"requestId":id,"requestData":data}}),
    )
    .await
}
async fn list(ws: &mut Socket) -> Result<()> {
    for k in ["GetSceneList", "GetInputList"] {
        ask(ws, k, k, json!({})).await?
    }
    Ok(())
}
fn names(data: &Value, key: &str, name: &str) -> Vec<String> {
    data[key]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| text(v, name).to_owned())
        .collect()
}
fn blank(app: &Shared) {
    *app.geo.lock().unwrap() = Value::Null;
    *app.image.lock().unwrap() = None;
    app.send("geometry", Value::Null);
    app.send("light", json!(vec![0.; 19]));
}
pub async fn run(app: Shared, rx: mpsc::UnboundedReceiver<Action>) {
    let mut rx_cmd = rx;
    let mut next = if app.get()["enabled"] == true {
        Some(Action::Connect(String::new()))
    } else {
        None
    };
    loop {
        let action = match next.take() {
            Some(a) => a,
            None => match rx_cmd.recv().await {
                Some(a) => a,
                None => return,
            },
        };
        let mut key = match action {
            Action::Connect(k) => k,
            Action::Forget => {
                if mac::forget().is_ok() {
                    let _ = app.patch(json!({"saved":false}), true);
                    app.report(json!({"keyError":""}))
                } else {
                    app.report(json!({"keyError":"Could not update macOS Keychain."}))
                }
                continue;
            }
            Action::CreateSource => {
                app.report(json!({"sourceFeedback":"Connect to OBS first before creating the source."}));
                continue;
            }
            _ => continue,
        };
        let saved = app.get()["saved"] == true;
        let mut remember = !key.is_empty() || !saved;
        app.report(json!({"keyError":"","message":"Connecting to OBS…"}));
        if saved && key.is_empty() {
            if let Ok(Ok(pass)) = tokio::task::spawn_blocking(mac::read).await {
                key = pass
            } else {
                app.report(json!({"message":"OBS disconnected","keyError":"Keychain is locked. Allow access or enter the password manually."}));
                continue;
            }
        }
        loop {
            let outcome = tokio::select! {
             action=rx_cmd.recv()=>{
              if matches!(action, Some(Action::CreateSource)){
               // Handled inside session via event bus trigger
               app.send("create_source", Value::Null);
               continue;
              }
              next=action;Ok(())
             }
             result=session(&app,&key,&mut remember)=>result
            };
            blank(&app);
            app.send("mouth", json!([0]));
            app.report(json!({"connected":false,"message":"OBS disconnected","meter":null,"light":""}));
            if outcome.is_ok() {
                break;
            }
            if outcome.unwrap_err().to_string() == "auth" {
                app.report(json!({"message":"OBS password rejected"}));
                break;
            }
            app.report(json!({"message":"Waiting for OBS · retrying in 4 s"}));
            tokio::select! {action=rx_cmd.recv()=>{next=action;break},_=sleep(ms(4000))=>{}}
        }
    }
}
#[derive(Default)]
struct Mic {
    muted: Option<bool>,
    open: bool,
    last: Option<Instant>,
    version: u64,
}
impl Mic {
    fn voice(&mut self, a: &Shared, s: &Value, db: f64, reason: &str) {
        let active = s["voiceEnabled"] == true;
        self.open = active
            && self.muted == Some(false)
            && db > num(s, "gate") - if self.open { 4. } else { 0. };
        let val = if self.open {
            ((db - num(s, "gate") + 3.) / 30.).clamp(0.09, 1.)
        } else {
            0.
        };
        let meter = json!({"db":db,"muted":self.muted,"reason":if active{reason}else{"Voice lip-sync paused"}});
        a.status.lock().unwrap()["meter"] = meter.clone();
        a.send("meter", meter);
        a.send("mouth", json!([val]));
    }
    fn mute(&mut self, a: &Shared, s: &Value, m: Option<bool>) {
        self.muted = m;
        self.last = None;
        self.voice(
            a,
            s,
            -80.,
            match m {
                Some(true) => "Muted in OBS",
                Some(false) => "Waiting for OBS audio level…",
                None => "Input unavailable",
            },
        )
    }
    fn event(&mut self, a: &Shared, s: &Value, kind: &str, d: &Value) {
        if s["mic"] == "" {
            return;
        }
        if kind == "InputMuteStateChanged" && d["inputName"] == s["mic"] {
            self.version += 1;
            self.mute(a, s, d["inputMuted"].as_bool())
        }
        if kind != "InputVolumeMeters" || self.muted != Some(false) {
            return;
        }
        let Some(input) = d["inputs"]
            .as_array()
            .and_then(|v| v.iter().find(|i| i["inputName"] == s["mic"]))
        else {
            return;
        };
        let Some(levels) = input["inputLevelsMul"].as_array().filter(|v| !v.is_empty()) else {
            return;
        };
        let mag = levels
            .iter()
            .filter_map(|v| v.get(0)?.as_f64())
            .fold(0.0001, f64::max);
        self.last = Some(Instant::now());
        self.voice(a, s, 20. * mag.log10(), "")
    }
}
fn placement(items: &Value, s: &Value, scene: &str, local: &HashSet<String>) -> Value {
    let visible: Vec<_> = items["sceneItems"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["sceneItemEnabled"] == true)
        .collect();
    let bg: Vec<_> = visible
        .iter()
        .filter(|i| i["sourceName"] == s["obsSource"])
        .collect();
    let browsers: Vec<_> = visible
        .iter()
        .filter(|i| i["inputKind"] == "browser_source")
        .collect();
    let mut av: Vec<_> = browsers
        .iter()
        .filter(|i| i["sourceName"] == s["avatarName"])
        .collect();
    if av.is_empty() {
        av = browsers
            .iter()
            .filter(|i| local.contains(text(i, "sourceName")))
            .collect()
    }
    let b = if bg.len() == 1 {
        &bg[0]["sceneItemTransform"]
    } else {
        &Value::Null
    };
    let item = if av.len() == 1 { *av[0] } else { &Value::Null };
    json!({"sceneName":scene,"name":item["sourceName"],"width":b["sourceWidth"],"height":b["sourceHeight"],"box":geometry(b,&item["sceneItemTransform"])})
}
async fn session(a: &Shared, key: &str, remember: &mut bool) -> Result<()> {
    let mut s = a.get();
    let (mut ws, _) = timeout(
        ms(6000),
        connect_async(format!("ws://127.0.0.1:{}", s["obsPort"])),
    )
    .await??;
    let mut events = a.bus.subscribe();
    let mut ready = false;
    let mut mic = Mic::default();
    let mut tick = interval(ms(4));
    tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let start = Instant::now();
    let mut locate = start;
    let mut capture = start;
    let mut source = String::new();
    let mut input = String::new();
    let mut scene = String::new();
    let mut local = HashSet::new();
    let mut checked = HashMap::<String, Instant>::new();
    let mut request = None;
    let mut geometry = Value::Null;
    let mut seq = 0;
    let mut subscribe = s["mic"] != "";
    let mut last_ping = start;
    let mut last_msg = start;
    loop {
        tokio::select! {
         _=tick.tick()=>{
          let now=Instant::now();
          ensure!(last_msg.elapsed()<ms(16000)&& (ready||start.elapsed()<ms(8000)),"OBS timeout");
          if !ready{continue}
          if last_ping.elapsed()>ms(5000){ws.send(Message::Ping(Default::default())).await?;last_ping=now}
          if input!=text(&s,"mic"){
           input=text(&s,"mic").to_owned();mic.version+=1;mic.last=None;mic.muted=None;
           mic.voice(a,&s,-80.,"Checking microphone…");
           if subscribe==input.is_empty(){
            subscribe=!input.is_empty();
            write(&mut ws,json!({"op":3,"d":{"eventSubscriptions":if subscribe{65544}else{8}}})).await?;
           }
           if !input.is_empty(){ask(&mut ws,"GetInputMute",&format!("mic{}",mic.version),json!({"inputName":input})).await?}
          }
          if mic.last.is_some_and(|t|t.elapsed()>ms(320)){mic.last=None;mic.voice(a,&s,-80.,"No level from OBS")}
          if source!=text(&s,"obsSource"){
           source=text(&s,"obsSource").to_owned();blank(a);geometry=Value::Null;locate=now;capture=now;request=None;seq+=1;
           a.report(json!({"light":""}));
          }
          if source.is_empty(){continue}
          if now>=locate{locate=now+ms(550);ask(&mut ws,"GetCurrentProgramScene","program",json!({})).await?}
          if request.is_some_and(|t:Instant|t.elapsed()>ms(5000)){bail!("OBS image timeout")}
          if request.is_none()&&now>=capture{
           let editor=a.preview.lock().unwrap().is_some_and(|at|at.elapsed()<ms(1200));
           let hz=num(&s,"lightHz");
           let edge=if editor||hz<=8.{512.}else if hz<=18.{320.}else{240.};
           let (w,h)=(num(&geometry,"width"),num(&geometry,"height"));
           let mut args=json!({"sourceName":source,"imageFormat":"png","imageWidth":320});
           if w>0.&&h>0.{let k=edge/w.max(h);args["imageWidth"]=json!((w*k).round().max(8.)as u32);args["imageHeight"]=json!((h*k).round().max(8.)as u32)}
           request=Some(now);seq+=1;
           ask(&mut ws,"GetSourceScreenshot",&format!("frame{seq}"),args).await?;
          }
         }
         change=events.recv()=>match change{
          Ok(("settings",v))=>{if s["send"]!=v["send"]{a.send("light",json!(vec![0.;19]))}s=v;}
          Ok(("refresh",_)) if ready=>{checked.clear();list(&mut ws).await?;}
          Ok(("create_source",_)) if ready=>{
           let name=text(&s,"avatarName");
           let source_name=if name.is_empty(){"Avatar"}else{name};
           if scene.is_empty(){
            ask(&mut ws,"GetCurrentProgramScene","program_then_create",json!({})).await?;
           }else{
            ask(&mut ws,"CreateInput","create_avatar",json!({
             "sceneName":scene,
             "inputName":source_name,
             "inputKind":"browser_source",
             "inputSettings":{
              "url":a.url("avatar"),
              "width":1120,
              "height":1120,
              "fps":60,
              "fps_custom":true,
              "shutdown":false,
              "restart_when_active":false
             },
             "sceneItemEnabled":true
            })).await?;
           }
          }
          Err(_)=>s=a.get(),_=>{}
         },
         msg=ws.next()=>{
          let m=msg.ok_or_else(||anyhow::anyhow!("OBS closed"))??;last_msg=Instant::now();
          if let Message::Close(reason)=m{if reason.is_some_and(|v|u16::from(v.code)==4009){bail!("auth")}bail!("closed")}
          let Message::Text(body)=m else{continue};
          let packet:Value=serde_json::from_str(&body)?;let d=&packet["d"];
          match packet["op"].as_i64(){
           Some(0)=>{
            let mut id=json!({"rpcVersion":1,"eventSubscriptions":if subscribe{65544}else{8}});
            let auth=&d["authentication"];
            if auth.is_object(){id["authentication"]=json!(hash(hash(key.to_owned()+text(auth,"salt"))+text(auth,"challenge")))}
            write(&mut ws,json!({"op":1,"d":id})).await?;
           }
           // A Reidentify acknowledgement must never trigger another subscription.
           Some(2) if !ready=>{
            ready=true;
            a.report(json!({"connected":true,"message":"OBS connected"}));
            if *remember{
             *remember=false;
             let saved=!key.is_empty()&&mac::save(key).is_ok();
             if !saved&&!key.is_empty(){a.report(json!({"keyError":"Keychain unavailable · password kept for this session only"}))}
             a.patch(json!({"enabled":true,"saved":saved}),true)?;
            }else if s["enabled"]!=true{a.patch(json!({"enabled":true}),true)?}
            list(&mut ws).await?;
           }
           Some(5)=>{
            let kind=text(d,"eventType");
            if matches!(kind,"InputCreated"|"InputRemoved"|"InputNameChanged"){input.clear();list(&mut ws).await?}
            mic.event(a,&s,kind,&d["eventData"])
           }
           Some(7)=>{
            let r=&d["responseData"];let id=text(d,"requestId");
            match id{
             "GetInputList"=>a.report(json!({"inputs":names(r,"inputs","inputName")})),
             "GetSceneList"=>a.report(json!({"scenes":names(r,"scenes","sceneName")})),
             "program"=>{
              scene=text(r,"currentProgramSceneName").to_owned();
              if !scene.is_empty(){ask(&mut ws,"GetSceneItemList","items",json!({"sceneName":scene})).await?}
             }
             "program_then_create"=>{
              scene=text(r,"currentProgramSceneName").to_owned();
              let name=text(&s,"avatarName");
              let source_name=if name.is_empty(){"Avatar"}else{name};
              if scene.is_empty(){
               a.report(json!({"sourceFeedback":"No active OBS program scene found."}));
              }else{
               ask(&mut ws,"CreateInput","create_avatar",json!({
                "sceneName":scene,
                "inputName":source_name,
                "inputKind":"browser_source",
                "inputSettings":{
                 "url":a.url("avatar"),
                 "width":1120,
                 "height":1120,
                 "fps":60,
                 "fps_custom":true,
                 "shutdown":false,
                 "restart_when_active":false
                },
                "sceneItemEnabled":true
               })).await?;
              }
             }
             "create_avatar"=>{
              let rs=&d["requestStatus"];
              let ok=rs["result"]==true;
              let name=text(&s,"avatarName");
              let source_name=if name.is_empty(){"Avatar"}else{name};
              if ok{
               a.report(json!({"sourceFeedback":format!("Created \"{source_name}\" in scene \"{scene}\" (1120 × 1120, 60 FPS).")}));
               checked.clear();
               list(&mut ws).await?;
               if !scene.is_empty(){ask(&mut ws,"GetSceneItemList","items",json!({"sceneName":scene})).await?}
              }else if rs["code"].as_i64()==Some(601){
               a.report(json!({"sourceFeedback":format!("A source named \"{source_name}\" already exists in OBS.")}));
              }else{
               let comment=text(rs,"comment");
               a.report(json!({"sourceFeedback":if comment.is_empty(){"Could not create source in OBS.".into()}else{format!("OBS error: {comment}")}}));
              }
             }
             "items"=>{
              for i in r["sceneItems"].as_array().into_iter().flatten().filter(|i|i["inputKind"]=="browser_source"){
               let name=text(i,"sourceName");
               if checked.get(name).is_none_or(|t|t.elapsed()>ms(15000)){
                checked.insert(name.into(),Instant::now());
                ask(&mut ws,"GetInputSettings",&format!("url:{name}"),json!({"inputName":name})).await?;
               }
              }
              let next=placement(r,&s,&scene,&local);
              if geometry!=next{geometry=next;*a.geo.lock().unwrap()=geometry.clone();a.send("geometry",geometry.clone())}
             }
             _ if id.starts_with("url:")=>{
              let url=text(&r["inputSettings"],"url").split(['?','#']).next().unwrap().trim_end_matches('/');
              let name=&id[4..];local.remove(name);
              if ["avatar","OBS.html"].iter().any(|k|url==a.url(k)||url==a.url(k).replace("127.0.0.1","localhost")){local.insert(name.to_owned());}
             }
             _ if id==format!("mic{}",mic.version)=>mic.mute(a,&s,r["inputMuted"].as_bool()),
             _ if id==format!("frame{seq}")=>{
              let Some(at)=request.take()else{continue};
              let result=text(r,"imageData").split_once(',').and_then(|(_,b)|B64.decode(b).ok()).and_then(|bytes|sample(&bytes,&s,&geometry).ok().map(|p|(bytes,p)));
              if let Some((bytes,p))=result{
               *a.image.lock().unwrap()=Some((Instant::now(),bytes));
               a.send("palette",p.clone());if s["send"]==true{a.send("light",p)}
               a.report(json!({"light":"active"}));
               capture=at+Duration::from_secs_f64(1./num(&s,"lightHz"));
              }else{blank(a);a.report(json!({"light":"No image"}));capture=Instant::now()+ms(600)}
             }
             _=>{}
            }
           }
           _=>{}
          }
         }
        }
    }
}
