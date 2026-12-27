mod crop;
mod wizard;

use crate::{
    engine::{
        animation::{AnimationEngine, Expression, LiveAction},
        renderer::{AvatarGpuResources, AvatarUniforms},
    },
    mac, models, Action, Shared,
};
use eframe::{
    egui::{self, Color32, RichText, Stroke},
    egui_wgpu::{self, Callback, CallbackTrait},
    wgpu,
};
use serde_json::{json, Value};
use std::{fs, time::Instant};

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

struct AvatarPaintCallback {
    uniforms: AvatarUniforms,
    reload_model: Option<(Vec<u8>, bool)>,
    shared: Shared,
}

impl CallbackTrait for AvatarPaintCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &egui_wgpu::ScreenDescriptor,
        egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(res) = callback_resources.get_mut::<AvatarGpuResources>() {
            if let Some((ref bytes, hoodie)) = self.reload_model {
                let _ = res.reload_model(device, queue, bytes, hoodie);
            }
            queue.write_buffer(&res.uniform_buffer, 0, bytemuck::bytes_of(&self.uniforms));
            res.render_and_publish(device, queue, egui_encoder);
            #[cfg(target_os = "macos")]
            {
                let uuid = res.syphon_uuid();
                if !uuid.is_empty() {
                    let cur = self.shared.status.lock().unwrap()["syphonUuid"]
                        .as_str()
                        .unwrap_or("")
                        .to_owned();
                    if cur != uuid {
                        self.shared.report(json!({"syphonUuid": uuid}));
                    }
                }
            }
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(res) = callback_resources.get::<AvatarGpuResources>() {
            let pipeline = if res.hoodie_shader {
                &res.pipeline_hoodie
            } else {
                &res.pipeline_portrait
            };
            render_pass.set_pipeline(pipeline);
            render_pass.set_bind_group(0, &res.bind_group, &[]);
            render_pass.draw(0..3, 0..1);
        }
    }
}

pub struct HoodieApp {
    shared: Shared,
    anim: AnimationEngine,
    mode: AppMode,
    tab: StudioTab,
    last_frame: Instant,
    obs_password: String,
    obs_port_text: String,
    avatar_name_text: String,
    loaded_model: String,
    current_rig: Value,
    lights: [f32; 19],
    mouth_goal: f32,
    typing_active: bool,
    model_notice: String,
    rx_events: tokio::sync::broadcast::Receiver<(&'static str, Value)>,
    pending_reload: Option<(Vec<u8>, bool)>,
    fps: f32,
    copied_timer: f32,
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
        let initial_model = cfg["model"].as_str().unwrap_or("default").to_owned();
        let (png_bytes, rig, hoodie) = load_model_bundle(&shared, &initial_model);

        if let Some(wgpu_state) = &cc.wgpu_render_state {
            if let Ok(res) = AvatarGpuResources::new(
                &wgpu_state.device,
                &wgpu_state.queue,
                wgpu_state.target_format,
                &png_bytes,
                hoodie,
            ) {
                wgpu_state
                    .renderer
                    .write()
                    .callback_resources
                    .insert(res);
            }
        }

        let obs_port_text = cfg["obsPort"].as_i64().unwrap_or(4455).to_string();
        let avatar_name_text = cfg["avatarName"].as_str().unwrap_or("Avatar").to_owned();
        let show_wizard = cfg["onboarded"] != true && cfg["enabled"] != true;
        let rx_events = shared.bus.subscribe();

        Self {
            shared,
            anim: AnimationEngine::default(),
            mode: if show_wizard { AppMode::Studio } else { AppMode::Live },
            tab: StudioTab::Obs,
            last_frame: Instant::now(),
            obs_password: String::new(),
            obs_port_text,
            avatar_name_text,
            loaded_model: initial_model,
            current_rig: rig,
            lights: [0.0; 19],
            mouth_goal: 0.0,
            typing_active: false,
            model_notice: String::new(),
            rx_events,
            pending_reload: None,
            fps: 60.0,
            copied_timer: 0.0,
            show_wizard,
            wizard_step: 1,
            show_crop_editor: false,
            crop_show_zones: true,
            last_crop_req: Instant::now(),
        }
    }

    fn drain_events(&mut self) {
        while let Ok((k, v)) = self.rx_events.try_recv() {
            match k {
                "palette" | "light" => {
                    if let Some(arr) = v.as_array() {
                        if arr.len() == 19 {
                            for (i, x) in arr.iter().enumerate() {
                                self.lights[i] = x.as_f64().unwrap_or(0.0) as f32;
                            }
                        }
                    }
                }
                "mouth" => {
                    if let Some(m) = v.as_array().and_then(|a| a.first()).and_then(|x| x.as_f64()) {
                        self.mouth_goal = m as f32;
                    }
                }
                "typing" => {
                    self.typing_active = v.as_bool().unwrap_or(false);
                }
                "settings" => {
                    if let Some(model) = v["model"].as_str() {
                        if model != self.loaded_model {
                            let (bytes, rig, hoodie) = load_model_bundle(&self.shared, model);
                            self.current_rig = rig;
                            self.loaded_model = model.to_owned();
                            self.pending_reload = Some((bytes, hoodie));
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pub fn patch(&self, patch: Value) {
        let _ = self.shared.patch(patch, false);
    }

    fn draw_header(&mut self, ui: &mut egui::Ui, status: &Value) {
        let connected = status["connected"] == true;
        let avatars = status["avatars"].as_i64().unwrap_or(0);
        let light_active = status["light"].as_str() == Some("active");
        ui.horizontal(|ui| {
            ui.heading(RichText::new("Hoodie Avatar").strong().color(Color32::from_rgb(238, 242, 247)));
            ui.add_space(12.0);
            if ui.selectable_label(self.mode == AppMode::Live && !self.show_wizard, "Live").clicked() {
                self.mode = AppMode::Live;
                self.show_wizard = false;
            }
            if ui.selectable_label(self.mode == AppMode::Studio && !self.show_wizard, "Studio").clicked() {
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
                    RichText::new(format!("{:.0} FPS", self.fps))
                        .small()
                        .color(Color32::from_rgb(154, 168, 190)),
                );
                status_dot(ui, light_active, "Light");
                status_dot(ui, avatars > 0, &format!("OBS Views ({avatars})"));
                status_dot(ui, connected, if connected { "OBS" } else { "OBS off" });
            });
        });
    }

    fn draw_preview(&mut self, ui: &mut egui::Ui, pose: crate::engine::animation::Pose) {
        let side = ui.available_width().min(ui.available_height()).max(220.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
        ui.painter().rect(
            rect,
            16.0,
            Color32::from_rgb(27, 36, 54),
            Stroke::new(1.0_f32, Color32::from_rgb(37, 46, 63)),
            egui::StrokeKind::Inside,
        );
        let uniforms = AvatarUniforms::from_state(pose, &self.current_rig, &self.lights);
        let cb = AvatarPaintCallback {
            uniforms,
            reload_model: self.pending_reload.take(),
            shared: self.shared.clone(),
        };
        ui.painter()
            .add(Callback::new_paint_callback(rect.shrink(2.0), cb));
    }

    fn draw_live_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("EXPRESSIONS").small().strong().color(Color32::from_rgb(154, 239, 206)));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for expr in Expression::ALL {
                let active = self.anim.expression == *expr;
                let btn = egui::Button::new(expr.label())
                    .min_size(egui::vec2(96.0, 36.0))
                    .fill(if active {
                        Color32::from_rgb(154, 239, 206)
                    } else {
                        Color32::from_rgb(26, 33, 48)
                    });
                let text_col = if active {
                    Color32::from_rgb(8, 36, 29)
                } else {
                    Color32::from_rgb(238, 242, 247)
                };
                if ui.add(btn.stroke(Stroke::new(1.0_f32, Color32::from_rgb(53, 65, 88)))).on_hover_text(format!("Set expression: {}", expr.label())).clicked() {
                    self.anim.set_expression(*expr);
                }
                let _ = text_col;
            }
        });

        ui.add_space(16.0);
        ui.label(RichText::new("ACTIONS").small().strong().color(Color32::from_rgb(154, 239, 206)));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let look_on = self.anim.look_at_camera_toggle || self.anim.look_at_camera_hold;
            if ui
                .add(
                    egui::Button::new(if look_on { "Looking at camera" } else { "Look at camera" })
                        .min_size(egui::vec2(140.0, 38.0))
                        .fill(if look_on {
                            Color32::from_rgb(38, 66, 62)
                        } else {
                            Color32::from_rgb(26, 33, 48)
                        }),
                )
                .clicked()
            {
                self.anim.trigger(LiveAction::LookAtCamera);
            }
            if ui
                .add(egui::Button::new("Wink").min_size(egui::vec2(90.0, 38.0)))
                .clicked()
            {
                self.anim.trigger(LiveAction::Wink);
            }
            if ui
                .add(egui::Button::new("Nod yes").min_size(egui::vec2(96.0, 38.0)))
                .clicked()
            {
                self.anim.trigger(LiveAction::NodYes);
            }
            let burst_on = self.anim.burst_typing_hold;
            if ui
                .add(
                    egui::Button::new(if burst_on { "Fast typing: ON" } else { "Fast typing" })
                        .min_size(egui::vec2(128.0, 38.0))
                        .fill(if burst_on {
                            Color32::from_rgb(38, 66, 62)
                        } else {
                            Color32::from_rgb(26, 33, 48)
                        }),
                )
                .clicked()
            {
                self.anim.trigger(LiveAction::BurstTyping);
            }
        });

        ui.add_space(16.0);
        ui.label(
            RichText::new("Hold/Toggle actions override idle motion per channel — you can smile, look at the camera, speak, and breathe at the same time.")
                .small()
                .color(Color32::from_rgb(154, 168, 190)),
        );

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);
        let url = self.shared.url("avatar");
        ui.horizontal(|ui| {
            ui.label(RichText::new("OBS URL:").small().color(Color32::from_rgb(154, 168, 190)));
            ui.monospace(&url);
            if ui
                .button(if self.copied_timer > 0.0 { "Copied" } else { "Copy" })
                .clicked()
            {
                ui.ctx().copy_text(url);
                self.copied_timer = 1.6;
            }
        });
    }

    fn draw_studio_panel(&mut self, ui: &mut egui::Ui, cfg: &Value, status: &Value) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, StudioTab::Obs, "OBS");
            ui.selectable_value(&mut self.tab, StudioTab::Mic, "Mic");
            ui.selectable_value(&mut self.tab, StudioTab::Light, "Light");
            ui.selectable_value(&mut self.tab, StudioTab::Motion, "Motion");
            ui.selectable_value(&mut self.tab, StudioTab::App, "App");
        });
        ui.separator();

        egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
            StudioTab::Obs => self.draw_tab_obs(ui, cfg, status),
            StudioTab::Mic => self.draw_tab_mic(ui, cfg, status),
            StudioTab::Light => self.draw_tab_light(ui, cfg, status),
            StudioTab::Motion => self.draw_tab_motion(ui, cfg, status),
            StudioTab::App => self.draw_tab_app(ui, status),
        });
    }

    fn draw_tab_obs(&mut self, ui: &mut egui::Ui, cfg: &Value, status: &Value) {
        self.draw_tab_obs_inner(ui, cfg, status, false);
    }

    pub fn draw_tab_obs_inner(&mut self, ui: &mut egui::Ui, cfg: &Value, status: &Value, source_only: bool) {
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
                    let _ = self.shared.cmd.send(Action::Connect(self.obs_password.clone()));
                    self.obs_password.clear();
                }
            }
            if cfg["saved"] == true && ui.button("Forget saved password").clicked() {
                let _ = self.shared.patch(json!({"enabled": false}), true);
                let _ = self.shared.cmd.send(Action::Forget);
            }
        } else {
            ui.label("OBS Browser Source Name");
            if ui.text_edit_singleline(&mut self.avatar_name_text).lost_focus() {
                let clean = self.avatar_name_text.trim();
                self.patch(json!({"avatarName": if clean.is_empty() { "Avatar" } else { clean }}));
            }
            if ui.button("Create Avatar Source in OBS").clicked() {
                self.shared.report(json!({"sourceFeedback": "Creating Browser Source in OBS…"}));
                self.shared.send("create_source", Value::Null);
            }
            if let Some(fb) = status["sourceFeedback"].as_str().filter(|s| !s.is_empty()) {
                ui.label(RichText::new(fb).small().color(Color32::from_rgb(154, 168, 190)));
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

    fn draw_tab_mic(&mut self, ui: &mut egui::Ui, cfg: &Value, status: &Value) {
        self.draw_tab_mic_inner(ui, cfg, status);
    }

    pub fn draw_tab_mic_inner(&mut self, ui: &mut egui::Ui, cfg: &Value, status: &Value) {
        let mut voice_on = cfg["voiceEnabled"].as_bool().unwrap_or(true);
        if ui.checkbox(&mut voice_on, "Enable microphone lip-sync").changed() {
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
                if ui.selectable_label(current_mic.is_empty(), "Microphone off").clicked() {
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
        let db = status["meter"]["db"].as_f64().unwrap_or(-70.0) as f32;
        draw_mic_meter(ui, db, gate as f32);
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

    fn draw_tab_light(&mut self, ui: &mut egui::Ui, cfg: &Value, status: &Value) {
        self.draw_tab_light_inner(ui, cfg, status);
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
                if ui.selectable_label(current_src.is_empty(), "No OBS background").clicked() {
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

        let geo_scene = self
            .shared
            .geo
            .lock()
            .unwrap()
            .get("sceneName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        if !current_src.is_empty() && !geo_scene.is_empty() && current_src == geo_scene {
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
        if ui.checkbox(&mut follow, "Follow avatar position from OBS").changed() {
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
            ui.label(RichText::new(&self.model_notice).small().color(Color32::from_rgb(154, 168, 190)));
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
                if ui.add(egui::Slider::new(&mut val, min..=max).text(label)).changed() {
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
        ui.add_space(8.0);
        ui.label(
            RichText::new(format!("Settings: {}", self.shared.file.display()))
                .small()
                .color(Color32::from_rgb(154, 168, 190)),
        );
        ui.label(
            RichText::new("Rendering: Native Rust · wgpu + WGSL · Metal")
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
            std::process::exit(0);
        }
    }
}

impl eframe::App for HoodieApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().clamp(0.001, 0.06);
        self.last_frame = now;
        self.fps = self.fps * 0.9 + (1.0 / dt) * 0.1;
        if self.copied_timer > 0.0 {
            self.copied_timer = (self.copied_timer - dt).max(0.0);
        }

        self.drain_events();
        let cfg = self.shared.get();
        let status = self.shared.status.lock().unwrap().clone();
        let mic_active = !cfg["mic"].as_str().unwrap_or("").is_empty();
        let pose = self
            .anim
            .step(dt, &cfg, self.typing_active, mic_active, self.mouth_goal);

        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.add_space(4.0);
            self.draw_header(ui, &status);
            ui.add_space(4.0);
        });

        egui::TopBottomPanel::bottom("footer").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let mut running = cfg["running"].as_bool().unwrap_or(true);
                if ui.button(if running { "Pause" } else { "Resume" }).clicked() {
                    running = !running;
                    self.patch(json!({"running": running}));
                }
                let mut send = cfg["send"].as_bool().unwrap_or(true);
                if ui.checkbox(&mut send, "Auto Light").changed() {
                    self.patch(json!({"send": send}));
                }
                let db = status["meter"]["db"].as_f64().unwrap_or(-70.0) as f32;
                let gate = cfg["gate"].as_i64().unwrap_or(-45) as f32;
                draw_mic_meter(ui, db, gate);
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
                    wizard::draw_setup_guide(self, ui, &cfg, &status);
                } else {
                    match self.mode {
                        AppMode::Live => self.draw_live_panel(ui),
                        AppMode::Studio => self.draw_studio_panel(ui, &cfg, &status),
                    }
                }
            });

        crop::draw_crop_window(self, ctx, &cfg);

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.centered_and_justified(|ui| {
                self.draw_preview(ui, pose);
            });
        });

        ctx.request_repaint();
    }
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

fn draw_mic_meter(ui: &mut egui::Ui, db: f32, open_db: f32) {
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
    // Hysteresis band
    p.rect_filled(
        egui::Rect::from_min_max(egui::pos2(x_close, rect.top()), egui::pos2(x_open, rect.bottom())),
        0.0,
        Color32::from_rgba_unmultiplied(154, 239, 206, 40),
    );
    // Dashed close marker
    p.line_segment(
        [egui::pos2(x_close, rect.top()), egui::pos2(x_close, rect.bottom())],
        Stroke::new(2.0_f32, Color32::from_rgb(245, 185, 113)),
    );
    // Solid open marker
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
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Hoodie Avatar")
            .with_inner_size([1080.0, 700.0])
            .with_min_inner_size([760.0, 520.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "Hoodie Avatar",
        options,
        Box::new(move |cc| Ok(Box::new(HoodieApp::new(cc, shared.clone())))),
    )
    .map_err(|e| anyhow::anyhow!("UI error: {e}"))
}
