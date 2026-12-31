//! One connection to OBS over its WebSocket protocol, version 5.
use super::{mic::Mic, Request};
use anyhow::{anyhow, bail, ensure, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use futures_util::{SinkExt, StreamExt};
use hoodtuber_core::{
    lighting,
    settings::Settings,
    state::{LightState, Placement, Shared, Status},
};
use hoodtuber_platform as platform;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    sync::mpsc,
    time::{sleep_until, timeout},
};
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

const fn ms(v: u64) -> Duration {
    Duration::from_millis(v)
}
const CONNECT_TIMEOUT: Duration = ms(6000);
const HELLO_TIMEOUT: Duration = ms(8000);
const WRITE_TIMEOUT: Duration = ms(4000);
const PING: Duration = ms(5000);
/// Longest silence before the connection counts as lost.
const SILENCE: Duration = ms(16000);
const IMAGE_TIMEOUT: Duration = ms(5000);
/// Pause after a picture that could not be read.
const IMAGE_RETRY: Duration = ms(600);
/// How often the position of the avatar in the scene is looked up.
const LOCATE: Duration = ms(550);
/// Longer side of the pictures OBS sends for the scene light.
const IMAGE_SIDE: f64 = 128.;

/// Bits of `eventSubscriptions`.
const INPUT_EVENTS: u32 = 1 << 3;
const INPUT_METERS: u32 = 1 << 16;
/// OBS closes the connection with this code after a wrong password.
const AUTHENTICATION_FAILED: u16 = 4009;
const ALREADY_EXISTS: i64 = 601;

/// Kinds of sources that can show the avatar, on any platform.
const AVATAR_KINDS: [&str; 5] = [
    "syphon-input",
    "spout_capture",
    "vkcapture",
    "xcomposite_input",
    "pipewire-window-capture-source",
];

/// Why a session is over.
pub enum End {
    Password,
    Lost,
}

pub async fn run(
    state: &Shared,
    password: &str,
    remember: &mut bool,
    requests: &mut mpsc::UnboundedReceiver<Request>,
) -> End {
    let result = async {
        let mut session = Session::connect(state, password, remember).await?;
        session.work(requests).await
    };
    match result.await {
        Ok(end) => end,
        Err(_) => End::Lost,
    }
}

struct Socket(WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>);

impl Socket {
    async fn write(&mut self, message: Value) -> Result<()> {
        timeout(
            WRITE_TIMEOUT,
            self.0.send(Message::Text(message.to_string().into())),
        )
        .await??;
        Ok(())
    }
    async fn ask(&mut self, kind: &str, id: &str, data: Value) -> Result<()> {
        let request = json!({"requestType": kind, "requestId": id, "requestData": data});
        self.write(json!({"op": 6, "d": request})).await
    }
    async fn list_sources(&mut self) -> Result<()> {
        for kind in ["GetSceneList", "GetInputList"] {
            self.ask(kind, kind, json!({})).await?;
        }
        Ok(())
    }
}

struct Session<'a> {
    state: &'a Shared,
    password: &'a str,
    /// Store the password once OBS has accepted it.
    remember: &'a mut bool,
    socket: Socket,
    settings: Arc<Settings>,
    status: Arc<Status>,
    started: Instant,
    ready: bool,
    last_message: Instant,
    last_ping: Instant,

    mic: Mic,
    input: String,
    meters: bool,

    light: Light,
    scene: String,
    placement: Placement,
}

/// The loop of asking OBS for pictures of the background.
struct Light {
    source: String,
    locate_at: Instant,
    capture_at: Instant,
    /// When the picture that is still missing was asked for.
    waiting: Option<Instant>,
    sequence: u64,
    /// Reused between pictures.
    buffer: Vec<u8>,
}

impl Light {
    fn request_id(&self) -> String {
        format!("frame{}", self.sequence)
    }
}

impl<'a> Session<'a> {
    async fn connect(state: &'a Shared, password: &'a str, remember: &'a mut bool) -> Result<Self> {
        let url = format!("ws://127.0.0.1:{}", state.settings.get().obs_port);
        let (socket, _) = timeout(CONNECT_TIMEOUT, connect_async(url)).await??;
        let settings = state.settings.get();
        let now = Instant::now();
        Ok(Self {
            state,
            password,
            remember,
            socket: Socket(socket),
            meters: !settings.obs_mic().is_empty(),
            settings,
            status: state.status.get(),
            started: now,
            ready: false,
            last_message: now,
            last_ping: now,
            mic: Mic::default(),
            input: String::new(),
            light: Light {
                source: String::new(),
                locate_at: now,
                capture_at: now,
                waiting: None,
                sequence: 0,
                buffer: vec![],
            },
            scene: String::new(),
            placement: Placement::default(),
        })
    }

    async fn work(&mut self, requests: &mut mpsc::UnboundedReceiver<Request>) -> Result<End> {
        let mut settings = self.state.settings.subscribe();
        let mut status = self.state.status.subscribe();
        settings.mark_changed();
        status.mark_changed();
        loop {
            let wake = tokio::time::Instant::from_std(self.next_deadline());
            tokio::select! {
                _ = sleep_until(wake) => self.tick().await?,
                changed = settings.changed() => {
                    changed?;
                    let next = settings.borrow_and_update().clone();
                    if next.send != self.settings.send {
                        self.state.signals.set_lights([0.; 19]);
                    }
                    self.settings = next;
                }
                // Another character may not use the light.
                changed = status.changed() => {
                    changed?;
                    self.status = status.borrow_and_update().clone();
                }
                Some(request) = requests.recv() => self.request(request).await?,
                message = self.socket.0.next() => {
                    let message = message.ok_or_else(|| anyhow!("OBS closed"))??;
                    self.last_message = Instant::now();
                    match message {
                        Message::Close(Some(reason))
                            if u16::from(reason.code) == AUTHENTICATION_FAILED =>
                        {
                            return Ok(End::Password)
                        }
                        Message::Close(_) => bail!("OBS closed"),
                        Message::Text(body) => self.receive(serde_json::from_str(&body)?).await?,
                        _ => {}
                    }
                }
            }
        }
    }

    /// The source to sample; empty if this character does not use the light.
    fn light_source(&self) -> &str {
        if self.status.capabilities.ambient {
            &self.settings.obs_source
        } else {
            ""
        }
    }

    /// When there is something to do even if OBS stays silent.
    fn next_deadline(&self) -> Instant {
        if !self.ready {
            return self.started + HELLO_TIMEOUT;
        }
        if self.input != self.settings.obs_mic() || self.light.source != self.light_source() {
            return Instant::now();
        }
        let mut next = (self.last_ping + PING).min(self.last_message + SILENCE);
        if let Some(at) = self.mic.deadline() {
            next = next.min(at);
        }
        if !self.light.source.is_empty() {
            let picture = self
                .light
                .waiting
                .map_or(self.light.capture_at, |at| at + IMAGE_TIMEOUT);
            next = next.min(self.light.locate_at).min(picture);
        }
        next
    }

    async fn tick(&mut self) -> Result<()> {
        let now = Instant::now();
        ensure!(
            now < self.last_message + SILENCE && (self.ready || now < self.started + HELLO_TIMEOUT),
            "OBS timeout"
        );
        if !self.ready {
            return Ok(());
        }
        if now >= self.last_ping + PING {
            self.socket
                .0
                .send(Message::Ping(Default::default()))
                .await?;
            self.last_ping = now;
        }
        if self.input != self.settings.obs_mic() {
            self.select_input().await?;
        }
        self.mic.check_deadline(now, &self.state.signals);
        if self.light.source != self.light_source() {
            self.select_light(now);
        }
        if self.light.source.is_empty() {
            return Ok(());
        }
        if now >= self.light.locate_at {
            self.light.locate_at = now + LOCATE;
            self.socket
                .ask("GetCurrentProgramScene", "program", json!({}))
                .await?;
        }
        match self.light.waiting {
            Some(at) => ensure!(now < at + IMAGE_TIMEOUT, "OBS image timeout"),
            None if now >= self.light.capture_at => self.capture(now).await?,
            None => {}
        }
        Ok(())
    }

    fn subscriptions(&self) -> u32 {
        if self.meters {
            INPUT_EVENTS | INPUT_METERS
        } else {
            INPUT_EVENTS
        }
    }

    async fn select_input(&mut self) -> Result<()> {
        self.input = self.settings.obs_mic().to_owned();
        let id = self.mic.select(&self.state.signals);
        if self.meters == self.input.is_empty() {
            self.meters = !self.input.is_empty();
            let change = json!({"eventSubscriptions": self.subscriptions()});
            self.socket.write(json!({"op": 3, "d": change})).await?;
        }
        if !self.input.is_empty() {
            let data = json!({"inputName": self.input});
            self.socket.ask("GetInputMute", &id, data).await?;
        }
        Ok(())
    }

    fn select_light(&mut self, now: Instant) {
        self.light.source = self.light_source().to_owned();
        self.light.locate_at = now;
        self.light.capture_at = now;
        self.light.waiting = None;
        // An answer for the previous source no longer matches.
        self.light.sequence += 1;
        self.placement = Placement::default();
        self.state.signals.set_lights([0.; 19]);
        self.state.status.update(|s| {
            s.light = LightState::Off;
            s.placement = None;
        });
    }

    async fn capture(&mut self, now: Instant) -> Result<()> {
        let mut data = json!({
            "sourceName": self.light.source,
            "imageFormat": "png",
            "imageWidth": IMAGE_SIDE as u32,
        });
        let (w, h) = (self.placement.width, self.placement.height);
        if w > 0. && h > 0. {
            let scale = IMAGE_SIDE / w.max(h);
            data["imageWidth"] = json!((w * scale).round().max(8.) as u32);
            data["imageHeight"] = json!((h * scale).round().max(8.) as u32);
        }
        self.light.waiting = Some(now);
        self.light.sequence += 1;
        let id = self.light.request_id();
        self.socket.ask("GetSourceScreenshot", &id, data).await
    }

    async fn request(&mut self, request: Request) -> Result<()> {
        if !self.ready {
            return Ok(());
        }
        match request {
            Request::RefreshSources => self.socket.list_sources().await,
            Request::CreateSource => {
                self.socket
                    .ask("GetCurrentProgramScene", "program_then_create", json!({}))
                    .await
            }
        }
    }

    async fn receive(&mut self, packet: Value) -> Result<()> {
        let d = &packet["d"];
        match packet["op"].as_i64() {
            Some(0) => {
                let mut identify =
                    json!({"rpcVersion": 1, "eventSubscriptions": self.subscriptions()});
                let auth = &d["authentication"];
                if auth.is_object() {
                    let secret = hash(self.password.to_owned() + text(auth, "salt"));
                    identify["authentication"] = json!(hash(secret + text(auth, "challenge")));
                }
                self.socket.write(json!({"op": 1, "d": identify})).await
            }
            // OBS also sends this after a changed subscription.
            Some(2) if !self.ready => self.identified().await,
            Some(5) => {
                let kind = text(d, "eventType");
                if matches!(kind, "InputCreated" | "InputRemoved" | "InputNameChanged") {
                    // Asks again whether the input exists and is muted.
                    self.input.clear();
                    self.socket.list_sources().await?;
                }
                self.mic
                    .event(&self.settings, &self.state.signals, kind, &d["eventData"]);
                Ok(())
            }
            Some(7) => self.response(d).await,
            _ => Ok(()),
        }
    }

    async fn identified(&mut self) -> Result<()> {
        self.ready = true;
        self.state.status.update(|s| {
            s.connected = true;
            s.message = "OBS connected".into();
        });
        if *self.remember {
            *self.remember = false;
            let saved = !self.password.is_empty() && platform::save_password(self.password).is_ok();
            if !saved && !self.password.is_empty() {
                self.state.status.update(|s| {
                    s.password_error = format!(
                        "{} unavailable · password kept for this session only",
                        platform::keychain_name()
                    );
                });
            }
            self.state.configure(|s| {
                s.enabled = true;
                s.saved = saved;
            });
        } else {
            self.state.configure(|s| s.enabled = true);
        }
        // Belongs to the password store, so it must not wait.
        self.state.flush();
        self.socket.list_sources().await
    }

    async fn response(&mut self, d: &Value) -> Result<()> {
        let r = &d["responseData"];
        match text(d, "requestId") {
            "GetInputList" => {
                let inputs = names(r, "inputs", "inputName");
                self.state.status.update(|s| s.inputs = inputs);
            }
            "GetSceneList" => {
                let scenes = names(r, "scenes", "sceneName");
                self.state.status.update(|s| s.scenes = scenes);
            }
            "program" => {
                self.scene = text(r, "currentProgramSceneName").to_owned();
                self.list_scene().await?;
            }
            "program_then_create" => {
                self.scene = text(r, "currentProgramSceneName").to_owned();
                self.create_source().await?;
            }
            "create_avatar" => self.source_created(&d["requestStatus"]).await?,
            "items" => {
                let next = placement(r, &self.settings, &self.scene);
                if next != self.placement {
                    self.placement = next;
                    let shown = Some(self.placement.clone());
                    self.state.status.update(|s| s.placement = shown);
                }
            }
            id if id == self.mic.request_id() => {
                self.mic
                    .set_muted(r["inputMuted"].as_bool(), &self.state.signals);
            }
            id if id == self.light.request_id() => self.picture(r),
            _ => {}
        }
        Ok(())
    }

    async fn list_scene(&mut self) -> Result<()> {
        if self.scene.is_empty() {
            return Ok(());
        }
        let data = json!({"sceneName": self.scene});
        self.socket.ask("GetSceneItemList", "items", data).await
    }

    fn picture(&mut self, response: &Value) {
        let Some(asked) = self.light.waiting.take() else {
            return;
        };
        let area = self.placement.area;
        let lights = text(response, "imageData")
            .split_once(',')
            .and_then(|(_, data)| B64.decode(data).ok())
            .and_then(|png| {
                lighting::sample(&png, &self.settings, area, &mut self.light.buffer).ok()
            });
        let found = lights.is_some();
        match lights {
            Some(lights) => {
                if self.settings.send {
                    self.state.signals.set_lights(lights);
                }
                self.light.capture_at =
                    asked + Duration::from_secs_f64(1. / f64::from(self.settings.light_hz));
            }
            None => {
                self.state.signals.set_lights([0.; 19]);
                self.light.capture_at = Instant::now() + IMAGE_RETRY;
            }
        }
        self.state.status.update(|s| {
            s.light = if found {
                LightState::Active
            } else {
                LightState::NoImage
            };
        });
    }

    fn source_feedback(&self, text: String) {
        self.state.status.update(|s| s.source_feedback = text);
    }

    async fn create_source(&mut self) -> Result<()> {
        if self.scene.is_empty() {
            self.source_feedback("No active OBS program scene found.".into());
            return Ok(());
        }
        let (kind, settings) = avatar_source(&self.settings, &self.status.output_id);
        let data = json!({
            "sceneName": self.scene,
            "inputName": self.settings.source_name(),
            "inputKind": kind,
            "inputSettings": settings,
            "sceneItemEnabled": true,
        });
        self.socket.ask("CreateInput", "create_avatar", data).await
    }

    async fn source_created(&mut self, status: &Value) -> Result<()> {
        let name = self.settings.source_name();
        if status["result"] == true {
            self.source_feedback(format!(
                "Created {} source \"{name}\" in scene \"{}\" (transparency enabled).",
                platform::output_name(),
                self.scene
            ));
            self.socket.list_sources().await?;
            return self.list_scene().await;
        }
        self.source_feedback(match (status["code"].as_i64(), text(status, "comment")) {
            (Some(ALREADY_EXISTS), _) => {
                format!("A source named \"{name}\" already exists in OBS.")
            }
            (_, "") => "Could not create source in OBS.".into(),
            (_, comment) => format!("OBS error: {comment}"),
        });
        Ok(())
    }
}

/// Kind and settings of the OBS source that shows this program's output.
fn avatar_source(settings: &Settings, output_id: &str) -> (&'static str, Value) {
    let _ = (settings, output_id);
    #[cfg(target_os = "macos")]
    {
        let mut source = json!({"allow_transparency": true});
        if !output_id.is_empty() {
            source["uuid"] = json!(output_id);
        }
        ("syphon-input", source)
    }
    #[cfg(target_os = "windows")]
    {
        (
            "spout_capture",
            json!({"spout_sender": "HoodTuber", "composite_mode": 0}),
        )
    }
    #[cfg(target_os = "linux")]
    {
        if settings.linux_output == hoodtuber_core::settings::LinuxOutput::Vkcapture {
            ("vkcapture", json!({"allow_transparency": true}))
        } else if platform::is_wayland() {
            ("pipewire-window-capture-source", json!({}))
        } else {
            (
                "xcomposite_input",
                json!({"capture_window": "HoodTuber Output"}),
            )
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        ("xcomposite_input", json!({}))
    }
}

/// Finds the background and the avatar in a scene. An ambiguous name counts as missing.
fn placement(response: &Value, s: &Settings, scene: &str) -> Placement {
    let only = |wanted: &dyn Fn(&Value) -> bool| {
        let items = response["sceneItems"].as_array().into_iter().flatten();
        let mut found = items.filter(|i| i["sceneItemEnabled"] == true && wanted(i));
        found.next().filter(|_| found.next().is_none())
    };
    let background = only(&|i| i["sourceName"] == s.obs_source.as_str());
    let avatar = only(&|i| {
        i["sourceName"] == s.avatar_name.as_str()
            && i["inputKind"]
                .as_str()
                .is_some_and(|k| AVATAR_KINDS.contains(&k))
    });
    let transform =
        |item: Option<&Value>| item.map_or(Value::Null, |i| i["sceneItemTransform"].clone());
    let (background, avatar) = (transform(background), transform(avatar));
    Placement {
        scene: scene.to_owned(),
        width: lighting::num(&background, "sourceWidth"),
        height: lighting::num(&background, "sourceHeight"),
        area: lighting::geometry(&background, &avatar),
    }
}

fn hash(text: String) -> String {
    B64.encode(Sha256::digest(text))
}
fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
fn names(data: &Value, list: &str, name: &str) -> Vec<String> {
    let items = data[list].as_array().into_iter().flatten();
    items.map(|v| text(v, name).to_owned()).collect()
}
