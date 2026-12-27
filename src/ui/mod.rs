mod crop;
mod wizard;

use crate::{
    engine::{
        animation::{AnimSettings, AnimationEngine, Expression, LiveAction},
        renderer::{AvatarGpuResources, AvatarUniforms, RigParams},
    },
    mac, models, Action, Shared,
};
use eframe::{
    egui::{self, Color32, RichText, Stroke},
    wgpu,
};
use serde_json::{json, Value};
use std::{
    fs,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

const PREVIEW_UI_INTERVAL: Duration = Duration::from_millis(33); // 30 FPS idle UI refresh when focused
const IDLE_SLEEP: Duration = Duration::from_millis(200); // Minimized + no Syphon clients

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppMode {
    Live,
    Studio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StudioTab {
    Obs,
    Mic,
    Light,
    Motion,
    App,
}

enum RenderMsg {
    SetExpression(Expression),
    Trigger(LiveAction),
}

struct RenderBridge {
    window_visible: AtomicBool,
    syphon_clients: AtomicBool,
    render_fps_x10: AtomicU32,
    target_fps: AtomicU32,
    shutdown: AtomicBool,
}

impl Default for RenderBridge {
    fn default() -> Self {
        Self {
            window_visible: AtomicBool::new(true),
            syphon_clients: AtomicBool::new(false),
            render_fps_x10: AtomicU32::new(600),
            target_fps: AtomicU32::new(60),
            shutdown: AtomicBool::new(false),
        }
    }
}

pub struct HoodieApp {
    shared: Shared,
    bridge: Arc<RenderBridge>,
    tx_render: mpsc::Sender<RenderMsg>,
    mode: AppMode,
    tab: StudioTab,
    active_expression: Expression,
    look_at_camera_on: bool,
    burst_typing_on: bool,
    preview_when_unfocused: bool,
    obs_password: String,
    obs_port_text: String,
    avatar_name_text: String,
    cached_cfg: Value,
    cached_status: Value,
    cached_geo_scene: String,
    cached_db: f32,
    model_notice: String,
    rx_events: tokio::sync::broadcast::Receiver<(&'static str, Value)>,
    preview_tex: Option<egui::TextureId>,
    pub show_wizard: bool,
    pub wizard_step: u8,
    pub show_crop_editor: bool,
    pub crop_show_zones: bool,
    pub last_crop_req: Instant,
}

impl HoodieApp {
    pub fn new(cc: &eframe::CreationContext<'_>, shared: Shared) -> Self {
        apply_theme(&cc.egui_ctx);
        let cfg = shared.get();
        let status = shared.status.lock().unwrap().clone();
        let initial_model = cfg["model"].as_str().unwrap_or("default").to_owned();
        let (png_bytes, rig_val, hoodie) = load_model_bundle(&shared, &initial_model);
        let initial_rig = RigParams::from_value(&rig_val);
        let initial_anim = AnimSettings::from_value(&cfg);

        let bridge = Arc::new(RenderBridge::default());
        let initial_fps = cfg["targetFps"].as_u64().unwrap_or(60) as u32;
        bridge.target_fps.store(if initial_fps == 30 { 30 } else { 60 }, Ordering::Relaxed);
        let (tx_render, rx_render) = mpsc::channel::<RenderMsg>();
        let mut preview_tex = None;

        if let Some(wgpu_state) = &cc.wgpu_render_state {
            if let Ok(res) = AvatarGpuResources::new(
                &wgpu_state.device,
                &wgpu_state.queue,
                &png_bytes,
                hoodie,
            ) {
                #[cfg(target_os = "macos")]
                {
                    let uuid = res.syphon_uuid().to_owned();
                    if !uuid.is_empty() {
                        shared.report(json!({"syphonUuid": uuid}));
                    }
                }
                let mut renderer = wgpu_state.renderer.write();
                let tex_id = renderer.register_native_texture(
                    &wgpu_state.device,
                    &res.preview_view,
                    wgpu::FilterMode::Linear,
                );
                preview_tex = Some(tex_id);
                drop(renderer);

                // Spawn dedicated 60 FPS GPU render + Syphon publish thread.
                // Runs completely independently of egui so minimized UI uses 0% CPU.
                spawn_render_thread(
                    wgpu_state.device.clone(),
                    wgpu_state.queue.clone(),
                    res,
                    shared.clone(),
                    bridge.clone(),
                    rx_render,
                    initial_model,
                    initial_rig,
                    initial_anim,
                );
            }
        }

        let obs_port_text = cfg["obsPort"].as_i64().unwrap_or(4455).to_string();
        let avatar_name_text = cfg["avatarName"].as_str().unwrap_or("Avatar").to_owned();
        let show_wizard = cfg["onboarded"] != true && cfg["enabled"] != true;
        let cached_db = status["meter"]["db"].as_f64().unwrap_or(-70.0) as f32;
        let cached_geo_scene = shared
            .geo
            .lock()
            .unwrap()
            .get("sceneName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let rx_events = shared.bus.subscribe();

        Self {
            shared,
            bridge,
            tx_render,
            mode: if show_wizard {
                AppMode::Studio
            } else {
                AppMode::Live
            },
            tab: StudioTab::Obs,
            active_expression: Expression::Neutral,
            look_at_camera_on: false,
            burst_typing_on: false,
            preview_when_unfocused: false,
            obs_password: String::new(),
            obs_port_text,
            avatar_name_text,
            cached_cfg: cfg,
            cached_status: status,
            cached_geo_scene,
            cached_db,
            model_notice: String::new(),
            rx_events,
            preview_tex,
            show_wizard,
            wizard_step: 1,
            show_crop_editor: false,
            crop_show_zones: true,
            last_crop_req: Instant::now(),
        }
    }

    fn drain_ui_events(&mut self) {
        use tokio::sync::broadcast::error::TryRecvError;
        loop {
            match self.rx_events.try_recv() {
                Ok((k, v)) => match k {
                    "meter" => {
                        self.cached_db = v["db"].as_f64().unwrap_or(-70.0) as f32;
                        self.cached_status["meter"] = v;
                    }
                    "geometry" => {
                        self.cached_geo_scene = v
                            .get("sceneName")
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .to_owned();
                    }
                    "status" => {
                        if let Some(db) = v["meter"]["db"].as_f64() {
                            self.cached_db = db as f32;
                        }
                        self.cached_status = v;
                    }
                    "settings" => {
                        if let Some(fps) = v["targetFps"].as_u64() {
                            self.bridge
                                .target_fps
                                .store(if fps == 30 { 30 } else { 60 }, Ordering::Relaxed);
                        }
                        self.cached_cfg = v;
                    }
                    _ => {}
                },
                Err(TryRecvError::Lagged(_)) => {
                    self.cached_cfg = self.shared.get();
                    self.cached_status = self.shared.status.lock().unwrap().clone();
                }
                Err(TryRecvError::Empty | TryRecvError::Closed) => break,
            }
        }
    }

    pub fn patch(&self, patch: Value) {
        let _ = self.shared.patch(patch, false);
    }

    fn draw_header(&mut self, ui: &mut egui::Ui) {
        let connected = self.cached_status["connected"] == true;
        let syphon_connected = self.bridge.syphon_clients.load(Ordering::Relaxed);
        let light_active = self.cached_status["light"].as_str() == Some("active");
        let fps = self.bridge.render_fps_x10.load(Ordering::Relaxed) as f32 / 10.0;
        ui.horizontal(|ui| {
            ui.heading(
                RichText::new("Hoodie Avatar")
                    .strong()
                    .color(Color32::from_rgb(238, 242, 247)),
            );
            ui.add_space(12.0);
            if ui
                .selectable_label(self.mode == AppMode::Live && !self.show_wizard, "Live")
                .clicked()
            {
                self.mode = AppMode::Live;
                self.show_wizard = false;
            }
            if ui
                .selectable_label(self.mode == AppMode::Studio && !self.show_wizard, "Studio")
                .clicked()
            {
                self.mode = AppMode::Studio;
                self.show_wizard = false;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Setup Guide").clicked() {
                    self.mode = AppMode::Studio;
                    self.show_wizard = true;
                    self.wizard_step = 1;
                }
                ui.label(
                    RichText::new(format!("{fps:.0} FPS"))
                        .small()
                        .color(Color32::from_rgb(154, 168, 190)),
                );
                status_dot(ui, light_active, "Light");
                status_dot(
                    ui,
                    syphon_connected,
                    if syphon_connected {
                        "Syphon live"
                    } else {
                        "Syphon ready"
                    },
                );
                status_dot(ui, connected, if connected { "OBS" } else { "OBS off" });
            });
        });
    }

    fn draw_preview(&self, ui: &mut egui::Ui) {
        let side = ui.available_width().min(ui.available_height()).max(220.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
        ui.painter().rect(
            rect,
            16.0,
            Color32::from_rgb(27, 36, 54),
            Stroke::new(1.0_f32, Color32::from_rgb(37, 46, 63)),
            egui::StrokeKind::Inside,
        );
        if let Some(tex_id) = self.preview_tex {
            ui.painter().image(
                tex_id,
                rect.shrink(2.0),
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }

    fn draw_live_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("EXPRESSIONS")
                .small()
                .strong()
                .color(Color32::from_rgb(154, 239, 206)),
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for expr in Expression::ALL {
                let active = self.active_expression == *expr;
                let btn = egui::Button::new(
                    RichText::new(expr.label()).color(if active {
                        Color32::from_rgb(8, 36, 29)
                    } else {
                        Color32::from_rgb(238, 242, 247)
                    }),
                )
                .min_size(egui::vec2(96.0, 36.0))
                .fill(if active {
                    Color32::from_rgb(154, 239, 206)
                } else {
                    Color32::from_rgb(26, 33, 48)
                })
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(53, 65, 88)));
                if ui
                    .add(btn)
                    .on_hover_text(format!("Set expression: {}", expr.label()))
                    .clicked()
                {
                    self.active_expression = *expr;
                    let _ = self.tx_render.send(RenderMsg::SetExpression(*expr));
                }
            }
        });

        ui.add_space(16.0);
        ui.label(
            RichText::new("ACTIONS")
                .small()
                .strong()
                .color(Color32::from_rgb(154, 239, 206)),
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::Button::new(if self.look_at_camera_on {
                        "Looking at camera"
                    } else {
                        "Look at camera"
                    })
                    .min_size(egui::vec2(140.0, 38.0))
                    .fill(if self.look_at_camera_on {
                        Color32::from_rgb(38, 66, 62)
                    } else {
                        Color32::from_rgb(26, 33, 48)
                    }),
                )
                .clicked()
            {
                self.look_at_camera_on = !self.look_at_camera_on;
                let _ = self.tx_render.send(RenderMsg::Trigger(LiveAction::LookAtCamera));
            }
            if ui
                .add(egui::Button::new("Wink").min_size(egui::vec2(90.0, 38.0)))
                .clicked()
            {
                let _ = self.tx_render.send(RenderMsg::Trigger(LiveAction::Wink));
            }
            if ui
                .add(egui::Button::new("Nod yes").min_size(egui::vec2(96.0, 38.0)))
                .clicked()
            {
                let _ = self.tx_render.send(RenderMsg::Trigger(LiveAction::NodYes));
            }
            if ui
                .add(
                    egui::Button::new(if self.burst_typing_on {
                        "Fast typing: ON"
                    } else {
                        "Fast typing"
                    })
                    .min_size(egui::vec2(128.0, 38.0))
                    .fill(if self.burst_typing_on {
                        Color32::from_rgb(38, 66, 62)
                    } else {
                        Color32::from_rgb(26, 33, 48)
                    }),
                )
                .clicked()
            {
                self.burst_typing_on = !self.burst_typing_on;
                let _ = self.tx_render.send(RenderMsg::Trigger(LiveAction::BurstTyping));
            }
        });

        ui.add_space(16.0);
        ui.label(
            RichText::new("Minimize this window while streaming: the Studio UI drops to 0 FPS while the background Metal thread keeps feeding OBS at 60 FPS.")
                .small()
                .color(Color32::from_rgb(154, 168, 190)),
        );

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Output:")
                    .small()
                    .color(Color32::from_rgb(154, 168, 190)),
            );
            ui.label(
                RichText::new("Syphon Metal · Hoodie Avatar (1120 × 1120 · 60 FPS)")
                    .small()
                    .color(Color32::from_rgb(154, 239, 206)),
            );
        });
    }

    fn draw_studio_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, StudioTab::Obs, "OBS");
            ui.selectable_value(&mut self.tab, StudioTab::Mic, "Mic");
            ui.selectable_value(&mut self.tab, StudioTab::Light, "Light");
            ui.selectable_value(&mut self.tab, StudioTab::Motion, "Motion");
            ui.selectable_value(&mut self.tab, StudioTab::App, "App");
        });
        ui.separator();

        let cfg = self.cached_cfg.clone();
        let status = self.cached_status.clone();
        egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
            StudioTab::Obs => self.draw_tab_obs_inner(ui, &cfg, &status, false),
            StudioTab::Mic => self.draw_tab_mic_inner(ui, &cfg, &status),
            StudioTab::Light => self.draw_tab_light_inner(ui, &cfg, &status),
            StudioTab::Motion => self.draw_tab_motion(ui, &cfg, &status),
            StudioTab::App => self.draw_tab_app(ui, &status),
        });
    }

    pub fn draw_tab_obs_inner(
        &mut self,
        ui: &mut egui::Ui,
        cfg: &Value,
        status: &Value,
        source_only: bool,
    ) {
        let connected = status["connected"] == true;
        if !source_only {
            ui.label(
                RichText::new(status["message"].as_str().unwrap_or("OBS disconnected"))
                    .strong()
                    .color(if connected {
                        Color32::from_rgb(154, 239, 206)
                    } else {
                        Color32::from_rgb(245, 185, 113)
                    }),
            );
            if let Some(err) = status["keyError"].as_str().filter(|s| !s.is_empty()) {
                ui.colored_label(Color32::from_rgb(245, 149, 149), err);
            }
            ui.add_space(8.0);
        }
        if !connected && !source_only {
            ui.label("WebSocket Port");
            ui.text_edit_singleline(&mut self.obs_port_text);
            ui.label("WebSocket Password");
            ui.add(egui::TextEdit::singleline(&mut self.obs_password).password(true));
            if ui.button("Connect to OBS").clicked() {
                if let Ok(port) = self.obs_port_text.trim().parse::<u16>() {
                    if cfg["obsPort"].as_i64() != Some(port as i64) {
                        let _ = self.shared.patch(
                            json!({"obsPort": port, "enabled": false, "saved": false}),
                            true,
                        );
                    }
                    let _ = self
                        .shared
                        .cmd
                        .send(Action::Connect(self.obs_password.clone()));
                    self.obs_password.clear();
                }
            }
            if cfg["saved"] == true && ui.button("Forget saved password").clicked() {
                let _ = self.shared.patch(json!({"enabled": false}), true);
                let _ = self.shared.cmd.send(Action::Forget);
            }
        } else {
            ui.label("OBS Source Name");
            if ui.text_edit_singleline(&mut self.avatar_name_text).lost_focus() {
                let clean = self.avatar_name_text.trim();
                self.patch(json!({"avatarName": if clean.is_empty() { "Avatar" } else { clean }}));
            }
            if ui.button("Create Avatar Source in OBS").clicked() {
                self.shared
                    .report(json!({"sourceFeedback": "Creating Syphon source in OBS…"}));
                self.shared.send("create_source", Value::Null);
            }
            if let Some(fb) = status["sourceFeedback"].as_str().filter(|s| !s.is_empty()) {
                ui.label(
                    RichText::new(fb)
                        .small()
                        .color(Color32::from_rgb(154, 168, 190)),
                );
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Refresh Sources").clicked() {
                    self.shared.send("refresh", Value::Null);
                }
                if ui.button("Disconnect").clicked() {
                    let _ = self.shared.patch(json!({"enabled": false}), true);
                    let _ = self.shared.cmd.send(Action::Disconnect);
                }
            });
        }
    }

    pub fn draw_tab_mic_inner(&mut self, ui: &mut egui::Ui, cfg: &Value, status: &Value) {
        let mut voice_on = cfg["voiceEnabled"].as_bool().unwrap_or(true);
        if ui
            .checkbox(&mut voice_on, "Enable microphone lip-sync")
            .changed()
        {
            self.patch(json!({"voiceEnabled": voice_on, "automouth": true}));
        }
        let current_mic = cfg["mic"].as_str().unwrap_or("").to_owned();
        egui::ComboBox::from_label("OBS Mixer Input")
            .selected_text(if current_mic.is_empty() {
                "Microphone off"
            } else {
                &current_mic
            })
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(current_mic.is_empty(), "Microphone off")
                    .clicked()
                {
                    self.patch(json!({"mic": "", "automouth": true}));
                }
                if let Some(inputs) = status["inputs"].as_array() {
                    for inp in inputs.iter().filter_map(|v| v.as_str()) {
                        if ui.selectable_label(current_mic == inp, inp).clicked() {
                            self.patch(json!({"mic": inp, "automouth": true}));
                        }
                    }
                }
            });
        ui.add_space(10.0);
        let mut gate = cfg["gate"].as_i64().unwrap_or(-45) as i32;
        draw_mic_meter(ui, self.cached_db, gate as f32);
        if ui
            .add(egui::Slider::new(&mut gate, -65..=-20).text("Opening threshold (dB)"))
            .changed()
        {
            self.patch(json!({"gate": gate}));
        }
        ui.label(
            RichText::new("Solid line = open threshold. Dashed amber line = closing threshold (−4 dB hysteresis to prevent mouth chatter).")
                .small()
                .color(Color32::from_rgb(154, 168, 190)),
        );
    }

    pub fn draw_tab_light_inner(&mut self, ui: &mut egui::Ui, cfg: &Value, status: &Value) {
        let current_src = cfg["obsSource"].as_str().unwrap_or("").to_owned();
        egui::ComboBox::from_label("OBS Background Source")
            .selected_text(if current_src.is_empty() {
                "No OBS background"
            } else {
                &current_src
            })
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(current_src.is_empty(), "No OBS background")
                    .clicked()
                {
                    self.patch(json!({"obsSource": ""}));
                }
                for key in ["scenes", "inputs"] {
                    if let Some(list) = status[key].as_array() {
                        for item in list.iter().filter_map(|v| v.as_str()) {
                            if ui.selectable_label(current_src == item, item).clicked() {
                                self.patch(json!({"obsSource": item}));
                            }
                        }
                    }
                }
            });

        if !current_src.is_empty()
            && !self.cached_geo_scene.is_empty()
            && current_src == self.cached_geo_scene
        {
            ui.colored_label(
                Color32::from_rgb(245, 185, 113),
                "Feedback loop detected: this scene also contains your Avatar. Separate your backgrounds into their own scene.",
            );
        }

        let mut intensity = cfg["intensity"].as_i64().unwrap_or(90) as i32;
        if ui
            .add(egui::Slider::new(&mut intensity, 0..=100).text("Intensity (%)"))
            .changed()
        {
            self.patch(json!({"intensity": intensity}));
        }
        let mut hz = cfg["lightHz"].as_i64().unwrap_or(15) as i32;
        if ui
            .add(egui::Slider::new(&mut hz, 3..=30).text("OBS update rate (Hz)"))
            .changed()
        {
            self.patch(json!({"lightHz": hz}));
        }
        let mut follow = cfg["follow"].as_bool().unwrap_or(true);
        if ui
            .checkbox(&mut follow, "Follow avatar position from OBS")
            .changed()
        {
            self.patch(json!({"follow": follow}));
        }
        if !follow {
            for (k, label, range) in [
                ("posX", "Horizontal (%)", 0..=100),
                ("posY", "Vertical (%)", 0..=100),
                ("size", "Crop size (%)", 5..=100),
            ] {
                let mut v = cfg[k].as_i64().unwrap_or(50) as i32;
                if ui.add(egui::Slider::new(&mut v, range).text(label)).changed() {
                    self.patch(json!({ k: v }));
                }
            }
        }
        let mut send = cfg["send"].as_bool().unwrap_or(true);
        if ui.checkbox(&mut send, "Send light to OBS").changed() {
            self.patch(json!({"send": send}));
        }
        ui.add_space(6.0);
        if ui.button("Open Crop Editor…").clicked() {
            self.show_crop_editor = true;
        }
    }

    fn draw_tab_motion(&mut self, ui: &mut egui::Ui, cfg: &Value, status: &Value) {
        let current_model = cfg["model"].as_str().unwrap_or("default").to_owned();
        ui.horizontal(|ui| {
            egui::ComboBox::from_label("Model")
                .selected_text(if current_model == "default" {
                    "Default (Hoodie v2)"
                } else {
                    current_model.trim_end_matches(".png")
                })
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(current_model == "default", "Default (Hoodie v2)")
                        .clicked()
                    {
                        self.patch(json!({"model": "default"}));
                    }
                    if let Some(list) = status["models"].as_array() {
                        for m in list.iter().filter_map(|v| v.as_str()) {
                            if ui
                                .selectable_label(current_model == m, m.trim_end_matches(".png"))
                                .clicked()
                            {
                                self.patch(json!({"model": m}));
                            }
                        }
                    }
                });
            if ui.button("Upload PNG…").clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("PNG", &["png"]).pick_file() {
                    if let (Some(fname), Ok(bytes)) = (
                        path.file_name().and_then(|s| s.to_str()),
                        fs::read(&path),
                    ) {
                        match models::import(&self.shared.file, fname, &bytes) {
                            Ok(()) => {
                                if let Ok(list) = models::scan(&self.shared.file) {
                                    self.shared.report(json!({"models": list}));
                                }
                                self.patch(json!({"model": fname}));
                                self.model_notice = format!("Loaded {fname}");
                            }
                            Err(e) => self.model_notice = format!("Error: {e}"),
                        }
                    }
                }
            }
        });
        if !self.model_notice.is_empty() {
            ui.label(
                RichText::new(&self.model_notice)
                    .small()
                    .color(Color32::from_rgb(154, 168, 190)),
            );
        }

        ui.add_space(6.0);
        let typing = cfg["typing"].as_str().unwrap_or("demo").to_owned();
        egui::ComboBox::from_label("Typing mode")
            .selected_text(match typing.as_str() {
                "keys" => "Mac · real keyboard",
                "off" => "Off",
                _ => "Auto-simulate",
            })
            .show_ui(ui, |ui| {
                for (val, label) in [
                    ("demo", "Auto-simulate"),
                    ("keys", "Mac · real keyboard"),
                    ("off", "Off"),
                ] {
                    if ui.selectable_label(typing == val, label).clicked() {
                        self.patch(json!({"typing": val, "autoarms": true}));
                    }
                }
            });

        ui.add_space(8.0);
        for (key, label, min, max) in [
            ("head", "Head turn", -100, 100),
            ("nod", "Nod", -100, 100),
            ("eyes", "Gaze", -100, 100),
            ("contact", "Eye contact", 0, 100),
            ("blink", "Blink", 0, 100),
            ("mouth", "Mouth", 0, 100),
            ("hood", "Breathing & hood", -100, 100),
            ("arms", "Typing", -100, 100),
        ] {
            let mut val = cfg[key].as_i64().unwrap_or(0) as i32;
            let mut auto = cfg[format!("auto{key}")].as_bool().unwrap_or(true);
            ui.horizontal(|ui| {
                if ui.checkbox(&mut auto, "Auto").changed() {
                    self.patch(json!({ format!("auto{key}"): auto, key: val }));
                }
                if ui
                    .add(egui::Slider::new(&mut val, min..=max).text(label))
                    .changed()
                {
                    self.patch(json!({ key: val, format!("auto{key}"): false }));
                }
            });
        }
    }

    fn draw_tab_app(&mut self, ui: &mut egui::Ui, status: &Value) {
        let mut autostart = status["autostart"].as_bool().unwrap_or(false);
        if ui.checkbox(&mut autostart, "Launch at login").changed() {
            let _ = mac::autostart(autostart);
            self.shared
                .report(json!({"autostart": mac::startup_enabled()}));
        }
        ui.add_space(6.0);
        let cur_fps = self.bridge.target_fps.load(Ordering::Relaxed);
        ui.horizontal(|ui| {
            ui.label("Syphon Output FPS:");
            if ui.selectable_label(cur_fps == 30, "30 FPS (lowest CPU)").clicked() {
                self.bridge.target_fps.store(30, Ordering::Relaxed);
                self.patch(json!({"targetFps": 30}));
            }
            if ui.selectable_label(cur_fps == 60, "60 FPS").clicked() {
                self.bridge.target_fps.store(60, Ordering::Relaxed);
                self.patch(json!({"targetFps": 60}));
            }
        });
        ui.checkbox(
            &mut self.preview_when_unfocused,
            "Keep Studio preview animating when unfocused",
        );
        ui.label(
            RichText::new("When off (recommended), clicking into OBS or another app drops Studio UI CPU to 0% while Syphon keeps streaming.")
                .small()
                .color(Color32::from_rgb(154, 168, 190)),
        );
        ui.add_space(8.0);
        ui.label(
            RichText::new(format!("Settings: {}", self.shared.file.display()))
                .small()
                .color(Color32::from_rgb(154, 168, 190)),
        );
        ui.label(
            RichText::new("Engine: Zero-alloc Metal Push Constants + Syphon background thread")
                .small()
                .color(Color32::from_rgb(154, 239, 206)),
        );
        ui.add_space(8.0);
        if ui.button("Run Setup Guide Again").clicked() {
            self.mode = AppMode::Studio;
            self.show_wizard = true;
            self.wizard_step = 1;
        }
        if ui.button("Quit Hoodie Avatar").clicked() {
            self.bridge.shutdown.store(true, Ordering::Relaxed);
            std::process::exit(0);
        }
    }
}

impl eframe::App for HoodieApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let (minimized, focused) = ctx.input(|i| {
            let vp = i.viewport();
            (
                vp.minimized.unwrap_or(false),
                vp.focused.unwrap_or(true),
            )
        });
        let ui_animating = !minimized && (focused || self.preview_when_unfocused);
        self.bridge
            .window_visible
            .store(ui_animating, Ordering::Relaxed);

        // When minimized, skip UI & swapchain work completely (0 FPS / 0% UI CPU)
        if minimized {
            return;
        }

        self.drain_ui_events();

        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.add_space(4.0);
            self.draw_header(ui);
            ui.add_space(4.0);
        });

        egui::TopBottomPanel::bottom("footer").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let mut running = self.cached_cfg["running"].as_bool().unwrap_or(true);
                if ui.button(if running { "Pause" } else { "Resume" }).clicked() {
                    running = !running;
                    self.patch(json!({"running": running}));
                }
                let mut send = self.cached_cfg["send"].as_bool().unwrap_or(true);
                if ui.checkbox(&mut send, "Auto Light").changed() {
                    self.patch(json!({"send": send}));
                }
                let gate = self.cached_cfg["gate"].as_i64().unwrap_or(-45) as f32;
                draw_mic_meter(ui, self.cached_db, gate);
            });
            ui.add_space(4.0);
        });

        egui::SidePanel::right("controls")
            .resizable(true)
            .default_width(390.0)
            .min_width(320.0)
            .show(ctx, |ui| {
                ui.add_space(8.0);
                if self.show_wizard {
                    let cfg = self.cached_cfg.clone();
                    let status = self.cached_status.clone();
                    wizard::draw_setup_guide(self, ui, &cfg, &status);
                } else {
                    match self.mode {
                        AppMode::Live => self.draw_live_panel(ui),
                        AppMode::Studio => self.draw_studio_panel(ui),
                    }
                }
            });

        if self.show_crop_editor {
            let cfg = self.cached_cfg.clone();
            crop::draw_crop_window(self, ctx, &cfg);
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.centered_and_justified(|ui| {
                self.draw_preview(ui);
            });
        });

        // Only repaint periodically while focused (or if user explicitly opted in).
        // When unfocused, egui sleeps at 0 FPS (0% CAMetalLayer/FramePacing CPU!) until clicked/focused again.
        if ui_animating {
            ctx.request_repaint_after(PREVIEW_UI_INTERVAL);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.bridge.shutdown.store(true, Ordering::Relaxed);
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_render_thread(
    device: wgpu::Device,
    queue: wgpu::Queue,
    mut res: AvatarGpuResources,
    shared: Shared,
    bridge: Arc<RenderBridge>,
    rx_cmd: mpsc::Receiver<RenderMsg>,
    mut loaded_model: String,
    mut rig: RigParams,
    mut anim_cfg: AnimSettings,
) {
    let mut rx_events = shared.bus.subscribe();
    let _ = thread::Builder::new()
        .name("avatar-render".into())
        .spawn(move || {
            use tokio::sync::broadcast::error::TryRecvError;
            let mut anim = AnimationEngine::default();
            let mut lights = [0.0f32; 19];
            let mut mouth_goal = 0.0f32;
            let mut typing_active = false;
            let mut last_tick = Instant::now();
            let mut fps = 60.0f32;

            while !bridge.shutdown.load(Ordering::Relaxed) {
                let frame_start = Instant::now();

                // 1. Drain UI Live commands
                while let Ok(msg) = rx_cmd.try_recv() {
                    match msg {
                        RenderMsg::SetExpression(e) => anim.set_expression(e),
                        RenderMsg::Trigger(a) => anim.trigger(a),
                    }
                }

                // 2. Drain OBS / Settings / Keyboard broadcast events directly
                loop {
                    match rx_events.try_recv() {
                        Ok((k, v)) => match k {
                            "palette" | "light" => {
                                if let Some(arr) = v.as_array() {
                                    if arr.len() == 19 {
                                        for (i, x) in arr.iter().enumerate() {
                                            lights[i] = x.as_f64().unwrap_or(0.0) as f32;
                                        }
                                    }
                                }
                            }
                            "mouth" => {
                                if let Some(m) =
                                    v.as_array().and_then(|a| a.first()).and_then(|x| x.as_f64())
                                {
                                    mouth_goal = m as f32;
                                }
                            }
                            "typing" => {
                                typing_active = v.as_bool().unwrap_or(false);
                            }
                            "settings" => {
                                if let Some(model) = v["model"].as_str() {
                                    if model != loaded_model {
                                        let (bytes, rig_val, hoodie) =
                                            load_model_bundle(&shared, model);
                                        rig = RigParams::from_value(&rig_val);
                                        loaded_model = model.to_owned();
                                        let _ = res.reload_model(&device, &queue, &bytes, hoodie);
                                    }
                                }
                                anim_cfg = AnimSettings::from_value(&v);
                            }
                            _ => {}
                        },
                        Err(TryRecvError::Lagged(_)) => {
                            let cfg = shared.get();
                            anim_cfg = AnimSettings::from_value(&cfg);
                        }
                        Err(TryRecvError::Empty | TryRecvError::Closed) => break,
                    }
                }

                let visible = bridge.window_visible.load(Ordering::Relaxed);
                let clients = res.has_syphon_clients();
                bridge.syphon_clients.store(clients, Ordering::Relaxed);

                if visible || clients {
                    let dt = frame_start
                        .duration_since(last_tick)
                        .as_secs_f32()
                        .clamp(0.001, 0.06);
                    last_tick = frame_start;
                    fps = fps * 0.9 + (1.0 / dt) * 0.1;
                    bridge
                        .render_fps_x10
                        .store((fps * 10.0).round() as u32, Ordering::Relaxed);

                    let pose = anim.step(dt, &anim_cfg, typing_active, mouth_goal);
                    let uniforms = AvatarUniforms::from_state(pose, &rig, &lights);
                    res.render_and_publish(&device, &queue, &uniforms);

                    let target_fps = bridge.target_fps.load(Ordering::Relaxed).max(1) as u64;
                    let frame_time = Duration::from_micros(1_000_000 / target_fps);
                    let elapsed = frame_start.elapsed();
                    if let Some(sleep_dur) = frame_time.checked_sub(elapsed) {
                        thread::sleep(sleep_dur);
                    }
                } else {
                    // Window is minimized AND no Syphon client in OBS -> near 0% CPU/GPU
                    bridge.render_fps_x10.store(0, Ordering::Relaxed);
                    last_tick = Instant::now();
                    thread::sleep(IDLE_SLEEP);
                }
            }
        });
}

fn load_model_bundle(shared: &Shared, model: &str) -> (Vec<u8>, Value, bool) {
    if let Ok(dir) = models::folder(&shared.file, model) {
        if let Ok(bytes) = fs::read(dir.join("avatar.png")) {
            let rig = models::read(&dir).unwrap_or_else(|_| models::preset(model == "default"));
            let hoodie = rig["hoodie"].as_bool().unwrap_or(model == "default");
            return (bytes, rig, hoodie);
        }
    }
    (models::ART.to_vec(), models::preset(true), true)
}

fn status_dot(ui: &mut egui::Ui, ok: bool, label: &str) {
    let color = if ok {
        Color32::from_rgb(154, 239, 206)
    } else {
        Color32::from_rgb(95, 110, 134)
    };
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 3.5, color);
        ui.label(RichText::new(label).small());
    });
}

pub fn draw_mic_meter(ui: &mut egui::Ui, db: f32, open_db: f32) {
    let width = ui.available_width().clamp(140.0, 420.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 16.0), egui::Sense::hover());
    let pct = |v: f32| ((v + 70.0) / 70.0).clamp(0.0, 1.0);
    let p = ui.painter();
    p.rect_filled(rect, 4.0, Color32::from_rgb(12, 15, 22));
    let fill_w = rect.width() * pct(db);
    if fill_w > 0.0 {
        let fill = egui::Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
        p.rect_filled(fill, 4.0, Color32::from_rgb(80, 185, 150));
    }
    let x_open = rect.left() + rect.width() * pct(open_db);
    let x_close = rect.left() + rect.width() * pct((open_db - 4.0).max(-70.0));
    p.rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(x_close, rect.top()),
            egui::pos2(x_open, rect.bottom()),
        ),
        0.0,
        Color32::from_rgba_unmultiplied(154, 239, 206, 40),
    );
    p.line_segment(
        [egui::pos2(x_close, rect.top()), egui::pos2(x_close, rect.bottom())],
        Stroke::new(2.0_f32, Color32::from_rgb(245, 185, 113)),
    );
    p.line_segment(
        [egui::pos2(x_open, rect.top()), egui::pos2(x_open, rect.bottom())],
        Stroke::new(2.0_f32, Color32::from_rgb(154, 239, 206)),
    );
}

fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = Color32::from_rgb(12, 15, 22);
    visuals.panel_fill = Color32::from_rgb(19, 24, 34);
    visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(19, 24, 34);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(26, 33, 48);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(36, 46, 66);
    visuals.selection.bg_fill = Color32::from_rgb(154, 239, 206);
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(8, 36, 29));
    ctx.set_visuals(visuals);
}

pub fn run(shared: Shared) -> anyhow::Result<()> {
    let mut wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default();
    wgpu_options.wgpu_setup = eframe::egui_wgpu::WgpuSetup::CreateNew(
        eframe::egui_wgpu::WgpuSetupCreateNew {
            device_descriptor: Arc::new(|adapter| {
                let mut limits =
                    wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits());
                limits.max_push_constant_size = 256;
                wgpu::DeviceDescriptor {
                    label: Some("hoodie-avatar"),
                    required_features: wgpu::Features::PUSH_CONSTANTS,
                    required_limits: limits,
                    memory_hints: Default::default(),
                }
            }),
            ..Default::default()
        },
    );
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Hoodie Avatar")
            .with_inner_size([1080.0, 700.0])
            .with_min_inner_size([760.0, 520.0]),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options,
        ..Default::default()
    };
    eframe::run_native(
        "Hoodie Avatar",
        options,
        Box::new(move |cc| Ok(Box::new(HoodieApp::new(cc, shared.clone())))),
    )
    .map_err(|e| anyhow::anyhow!("UI error: {e}"))
}
