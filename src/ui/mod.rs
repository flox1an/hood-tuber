mod crop;
mod editor;
#[cfg(target_os = "macos")]
mod hotkeys;
mod loader;
mod thumbnails;
mod control;
mod theme;
mod widgets;
mod wizard;

use crate::{
    engine::{
        animation::{AnimSettings, AnimationEngine, Expression, LiveAction},
        package::Manifest,
        renderer::{AvatarGpuResources, AvatarUniforms, RigParams},
    },
    mac, models,
    ui::widgets::{BadgeTone, ButtonVariant},
    voice::Voice,
    Action, Shared,
};
use eframe::{
    egui::{self, Color32, CornerRadius, Margin, RichText, Stroke},
    wgpu,
};
use serde_json::{json, Value};
use std::{
    fs,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc, Arc, Mutex,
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
    Rig,
    App,
}

enum RenderMsg {
    SetExpression(Expression),
    /// Index into the active package's actions.
    Action(usize),
    /// Action label or expression name; answers what happened.
    Play(String, mpsc::Sender<Result<String, String>>),
    /// Answers with the pixels of the next rendered frame.
    Snapshot(mpsc::Sender<Result<Vec<u8>, String>>),
}

/// What the render thread is doing, mirrored for the buttons: hotkeys change it
/// without going through the UI.
#[derive(Clone, Copy)]
struct LiveState {
    expression: Expression,
    looking: bool,
    burst: bool,
    /// Package toggle actions that are on, one bit per action.
    toggled: u32,
}

struct RenderBridge {
    window_visible: AtomicBool,
    /// Keeps rendering for command line requests while nothing else looks.
    awake_until: Mutex<Option<Instant>>,
    syphon_clients: AtomicBool,
    render_fps_x10: AtomicU32,
    target_fps: AtomicU32,
    shutdown: AtomicBool,
    reload_model: AtomicBool,
    /// Manifest of the package on screen; the UI builds its controls from it.
    active: Mutex<Option<(String, Arc<Manifest>)>>,
    live: Mutex<LiveState>,
    /// Saved slider values, `{model: {control: value}}`.
    controls: Mutex<Value>,
    controls_changed: AtomicBool,
    voice: Arc<Voice>,
}

impl Default for RenderBridge {
    fn default() -> Self {
        Self {
            window_visible: AtomicBool::new(true),
            awake_until: Default::default(),
            syphon_clients: AtomicBool::new(false),
            render_fps_x10: AtomicU32::new(600),
            target_fps: AtomicU32::new(60),
            shutdown: AtomicBool::new(false),
            reload_model: AtomicBool::new(false),
            active: Mutex::new(None),
            live: Mutex::new(LiveState {
                expression: Expression::Neutral,
                looking: false,
                burst: false,
                toggled: 0,
            }),
            controls: Mutex::new(json!({})),
            controls_changed: AtomicBool::new(false),
            voice: Default::default(),
        }
    }
}

pub struct HoodTuberApp {
    shared: Shared,
    bridge: Arc<RenderBridge>,
    tx_render: mpsc::Sender<RenderMsg>,
    mode: AppMode,
    tab: StudioTab,
    hotkey_notice: String,
    preview_when_unfocused: bool,
    obs_password: String,
    obs_port_text: String,
    avatar_name_text: String,
    cached_cfg: Value,
    cached_status: Value,
    cached_geo_scene: String,
    cached_db: f32,
    model_notice: String,
    editor: editor::Editor,
    rx_events: tokio::sync::broadcast::Receiver<(&'static str, Value)>,
    preview_tex: Option<egui::TextureId>,
    thumbnails: thumbnails::Thumbnails,
    pub show_wizard: bool,
    pub wizard_step: u8,
    pub show_crop_editor: bool,
    pub crop_show_zones: bool,
}

impl HoodTuberApp {
    pub fn new(cc: &eframe::CreationContext<'_>, shared: Shared) -> Self {
        theme::apply_theme(&cc.egui_ctx);
        let cfg = shared.get();
        let status = shared.status.lock().unwrap().clone();
        let initial_model = cfg["model"].as_str().unwrap_or("").to_owned();
        let initial_anim = AnimSettings::from_value(&cfg);

        let bridge = Arc::new(RenderBridge::default());
        let initial_fps = cfg["targetFps"].as_u64().unwrap_or(60) as u32;
        bridge
            .target_fps
            .store(if initial_fps == 30 { 30 } else { 60 }, Ordering::Relaxed);
        let (tx_render, rx_render) = mpsc::channel::<RenderMsg>();
        #[cfg(target_os = "macos")]
        let hotkey_notice = match hotkeys::register(tx_render.clone()) {
            0 => String::new(),
            n => format!("{n} hotkeys are taken by another app."),
        };
        #[cfg(not(target_os = "macos"))]
        let hotkey_notice = String::new();
        *bridge.controls.lock().unwrap() = load_controls(&shared);
        crate::voice::spawn(shared.clone(), bridge.voice.clone());
        let mut preview_tex = None;

        if let Some(wgpu_state) = &cc.wgpu_render_state {
            // A broken character must not take rendering down: fall back to any other one.
            let others = status["models"].as_array().cloned().unwrap_or_default();
            let ids = std::iter::once(initial_model.clone())
                .chain(others.iter().filter_map(|m| m["id"].as_str().map(str::to_owned)));
            let mut loaded = None;
            let mut failure = "No characters found.".to_owned();
            for id in ids {
                let (dir, rig) = load_model_bundle(&shared, &id);
                match AvatarGpuResources::new(&wgpu_state.device, &wgpu_state.queue, &dir) {
                    Ok(res) => {
                        loaded = Some((res, id, RigParams::from_value(&rig)));
                        break;
                    }
                    Err(error) if id == initial_model => failure = format!("{error:#}"),
                    Err(_) => {}
                }
            }
            if loaded.as_ref().is_none_or(|(_, id, _)| *id != initial_model) {
                shared.report(json!({"renderError": failure}));
            }
            if let Some((res, initial_model, initial_rig)) = loaded {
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

        control::spawn(
            shared.clone(),
            bridge.clone(),
            tx_render.clone(),
            cc.egui_ctx.clone(),
        );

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
            hotkey_notice,
            preview_when_unfocused: false,
            obs_password: String::new(),
            obs_port_text,
            avatar_name_text,
            cached_cfg: cfg,
            cached_status: status,
            cached_geo_scene,
            cached_db,
            model_notice: String::new(),
            editor: Default::default(),
            rx_events,
            preview_tex,
            thumbnails: Default::default(),
            show_wizard,
            wizard_step: 1,
            show_crop_editor: false,
            crop_show_zones: true,
        }
    }

    pub fn bridge_has_syphon(&self) -> bool {
        self.bridge.syphon_clients.load(Ordering::Relaxed)
    }

    pub fn cached_db_value(&self) -> f32 {
        self.cached_db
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
            ui.label(
                RichText::new("HoodTuber")
                    .size(16.0)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(10.0);

            let mut nav_mode = self.mode;
            if widgets::segmented_control(
                ui,
                &mut nav_mode,
                &[(AppMode::Live, "Live"), (AppMode::Studio, "Studio")],
            ) {
                self.mode = nav_mode;
                self.show_wizard = false;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::action_button(ui, "Setup Guide", ButtonVariant::Secondary).clicked() {
                    self.mode = AppMode::Studio;
                    self.show_wizard = true;
                    self.wizard_step = 1;
                }
                if widgets::action_button(ui, "Reload model", ButtonVariant::Secondary).clicked() {
                    // Picks up newer shipped characters; edited ones are left alone.
                    if let Some(bundled) = models::bundled_dir() {
                        if let Err(error) = models::seed(&bundled, &self.shared.file) {
                            self.shared
                                .report(json!({"renderError": format!("{error:#}")}));
                        }
                    }
                    self.bridge.reload_model.store(true, Ordering::Relaxed);
                    if let Ok(list) = models::scan(&self.shared.file) {
                        self.shared.report(json!({"models": list}));
                    }
                }
                widgets::badge(ui, BadgeTone::Neutral, &format!("{fps:.0} FPS"), false);
                widgets::badge(
                    ui,
                    if light_active {
                        BadgeTone::Accent
                    } else {
                        BadgeTone::Neutral
                    },
                    if light_active { "Light live" } else { "Light off" },
                    true,
                );
                widgets::badge(
                    ui,
                    if syphon_connected {
                        BadgeTone::Success
                    } else {
                        BadgeTone::Neutral
                    },
                    if syphon_connected {
                        "Syphon live"
                    } else {
                        "Syphon ready"
                    },
                    true,
                );
                widgets::badge(
                    ui,
                    if connected {
                        BadgeTone::Success
                    } else {
                        BadgeTone::Amber
                    },
                    if connected { "OBS" } else { "OBS off" },
                    true,
                );
            });
        });
    }

    fn draw_preview(&self, ui: &mut egui::Ui) {
        let side = ui.available_width().min(ui.available_height()).max(220.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
        ui.painter().rect(
            rect,
            14.0,
            theme::SIDEBAR_BG,
            Stroke::new(1.0_f32, theme::CARD_BORDER),
            egui::StrokeKind::Inside,
        );
        if let Some(tex_id) = self.preview_tex {
            ui.painter().image(
                tex_id,
                rect.shrink(4.0),
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }

    fn model_picker(&mut self, ui: &mut egui::Ui, current: &str, status: &Value) {
        let models: Vec<Value> = status["models"].as_array().cloned().unwrap_or_default();
        self.thumbnails.refresh(ui.ctx(), &self.shared.file, &models);
        if models.is_empty() {
            ui.label("No characters found.");
        }
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            for m in &models {
                let Some(id) = m["id"].as_str() else { continue };
                let name = m["name"].as_str().unwrap_or(id);
                let card = self.thumbnails.card(ui, id, name, current == id);
                let description = m["description"].as_str().unwrap_or("");
                let card = if description.is_empty() {
                    card
                } else {
                    card.on_hover_text(description)
                };
                if card.clicked() {
                    picked = Some(id.to_owned());
                }
            }
        });
        if let Some(id) = picked {
            self.patch(json!({ "model": id }));
        }
        let selected = models.iter().find(|m| m["id"] == current);
        if let Some(text) = selected.and_then(|m| m["description"].as_str()) {
            ui.label(RichText::new(text).size(12.0).color(theme::TEXT_SECONDARY));
        }
    }

    fn draw_package_actions(&mut self, ui: &mut egui::Ui, m: &Manifest) {
        let live = *self.bridge.live.lock().unwrap();
        // An even grid: every cell has the same width, whatever its label.
        let gap = 6.0;
        let width = ui.available_width();
        let columns = if width >= 480.0 { 3 } else { 2 };
        let cell = ((width - gap * (columns - 1) as f32) / columns as f32).floor();
        egui::Grid::new("package_actions")
            .spacing(egui::vec2(gap, gap))
            .min_col_width(cell)
            .show(ui, |ui| {
                for (i, a) in m.actions.iter().enumerate() {
                    // `Some` for actions that stay on: whether this one is on right now.
                    let state = match a.action {
                        Some(LiveAction::LookAtCamera) => Some(live.looking),
                        Some(LiveAction::BurstTyping) => Some(live.burst),
                        _ => a.toggle.then(|| live.toggled & (1 << i) != 0),
                    };
                    let hotkey = (i < 9).then(|| (i + 1).to_string());
                    if widgets::action_tile(ui, cell, &a.label, hotkey.as_deref(), state).clicked()
                    {
                        let _ = self.tx_render.send(RenderMsg::Action(i));
                    }
                    if (i + 1) % columns == 0 {
                        ui.end_row();
                    }
                }
            });
    }

    fn draw_model_controls(&mut self, ui: &mut egui::Ui, id: &str, m: &Manifest) {
        if m.controls.is_empty() {
            return;
        }
        widgets::section_card(ui, Some("MODEL SETTINGS"), |ui| {
            let mut all = self.bridge.controls.lock().unwrap().clone();
            let (mut changed, mut save) = (false, false);
            for c in &m.controls {
                let mut value = all[id][&c.id]
                    .as_f64()
                    .map_or(c.default, |v| v as f32)
                    .clamp(c.min, c.max);
                let r = ui.add(egui::Slider::new(&mut value, c.min..=c.max).text(&c.label));
                if r.changed() {
                    all[id][&c.id] = json!(value);
                    changed = true;
                }
                // Write the file once the drag ends, not on every step.
                save |= r.drag_stopped() || (r.changed() && !r.dragged());
            }
            if ui.small_button("Reset").clicked() {
                if let Some(o) = all.as_object_mut() {
                    o.remove(id);
                }
                changed = true;
                save = true;
            }
            if save {
                if let Err(e) = crate::config::store(&controls_file(&self.shared), &all) {
                    self.shared.report(json!({"renderError": e.to_string()}));
                }
            }
            if changed {
                *self.bridge.controls.lock().unwrap() = all;
                self.bridge.controls_changed.store(true, Ordering::Relaxed);
            }
        });
    }

    fn draw_voice_card(&mut self, ui: &mut egui::Ui, cfg: &Value, status: &Value) {
        widgets::section_card(ui, Some("MOUTH SHAPES"), |ui| {
            let mut on = cfg["mouthShapes"] == true;
            widgets::setting_row(
                ui,
                "Shape the mouth from speech",
                Some("Listens to the microphone itself. Nothing is stored or sent."),
                |ui| {
                    if widgets::toggle_switch(ui, &mut on).changed() {
                        self.patch(json!({"mouthShapes": on}));
                    }
                },
            );
            if !on {
                return;
            }
            let current = cfg["micDevice"].as_str().unwrap_or("").to_owned();
            egui::ComboBox::from_id_salt("mic_device")
                .selected_text(if current.is_empty() {
                    "System default microphone"
                } else {
                    &current
                })
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(current.is_empty(), "System default microphone")
                        .clicked()
                    {
                        self.patch(json!({"micDevice": ""}));
                    }
                    let devices = self.bridge.voice.devices.lock().unwrap().clone();
                    for name in devices {
                        if ui.selectable_label(current == name, &name).clicked() {
                            self.patch(json!({"micDevice": name}));
                        }
                    }
                });
            let state = if cfg["voiceEnabled"] != true {
                "Microphone lip-sync is switched off"
            } else {
                status["voiceState"].as_str().unwrap_or("")
            };
            ui.label(RichText::new(state).size(11.5).color(theme::TEXT_SECONDARY));
        });
    }

    fn draw_live_panel(&mut self, ui: &mut egui::Ui) {
        widgets::pane_header(
            ui,
            "Live Control",
            Some("Override idle motion per channel during your stream."),
        );

        let cfg = self.cached_cfg.clone();
        let status = self.cached_status.clone();
        widgets::section_card(ui, Some("CHARACTER MODEL"), |ui| {
            let current = cfg["model"].as_str().unwrap_or("");
            self.model_picker(ui, current, &status);
            if let Some(error) = status["renderError"].as_str().filter(|e| !e.is_empty()) {
                ui.colored_label(Color32::LIGHT_RED, error);
            }
        });

        let active = self.bridge.active.lock().unwrap().clone();
        let expression = self.bridge.live.lock().unwrap().expression;
        widgets::section_card(ui, Some("EXPRESSIONS"), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                for (i, expr) in Expression::ALL.iter().enumerate() {
                    if active
                        .as_ref()
                        .is_some_and(|(_, m)| !m.expressions.contains(expr))
                    {
                        continue;
                    }
                    let active = expression == *expr;
                    let variant = if active {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(expr.label()).size(12.5).strong().color(
                                    if active {
                                        theme::ON_ACCENT
                                    } else {
                                        theme::TEXT_PRIMARY
                                    },
                                ),
                            )
                            .fill(if active {
                                theme::ACCENT_FILL
                            } else {
                                theme::BG_BUTTON
                            })
                            .stroke(Stroke::new(
                                1.0_f32,
                                if active {
                                    theme::ACCENT_FILL
                                } else {
                                    theme::CARD_BORDER
                                },
                            ))
                            .corner_radius(theme::BUTTON_RADIUS)
                            .min_size(egui::vec2(96.0, 34.0)),
                        )
                        .on_hover_text(format!("{} · Ctrl+Option+Shift+{}", expr.label(), i + 1))
                        .clicked()
                    {
                        let _ = variant;
                        let _ = self.tx_render.send(RenderMsg::SetExpression(*expr));
                    }
                }
            });
        });

        widgets::section_card(ui, Some("ACTIONS"), |ui| {
            if let Some((_, m)) = &active {
                self.draw_package_actions(ui, m);
            }
            let hint = if self.hotkey_notice.is_empty() {
                "Hotkeys: Ctrl+Option+number for actions, add Shift for expressions."
            } else {
                &self.hotkey_notice
            };
            ui.label(RichText::new(hint).size(11.5).color(theme::TEXT_SECONDARY));
        });

        if let Some((id, m)) = &active {
            self.draw_model_controls(ui, id, m);
        }
        // Only offered where the model has lip shapes, or while it is still on.
        let shapes = active.as_ref().is_some_and(|(_, m)| m.uses("form"));
        if shapes || cfg["mouthShapes"] == true {
            self.draw_voice_card(ui, &cfg, &status);
        }

        widgets::section_card(ui, Some("OUTPUT"), |ui| {
            widgets::setting_row(
                ui,
                "Syphon Metal Server",
                Some("HoodTuber · 1120 × 1120 transparent"),
                |ui| {
                    let live = self.bridge.syphon_clients.load(Ordering::Relaxed);
                    widgets::badge(
                        ui,
                        if live {
                            BadgeTone::Success
                        } else {
                            BadgeTone::Neutral
                        },
                        if live { "Connected" } else { "Ready" },
                        true,
                    );
                },
            );
            widgets::divider(ui);
            ui.label(
                RichText::new("Tip: clicking into OBS or minimizing puts the Studio UI to 0 FPS while the background Metal thread keeps streaming.")
                    .size(11.5)
                    .color(theme::TEXT_SECONDARY),
            );
        });
    }

    fn draw_studio_panel(&mut self, ui: &mut egui::Ui) {
        widgets::segmented_control(
            ui,
            &mut self.tab,
            &[
                (StudioTab::Obs, "OBS"),
                (StudioTab::Mic, "Mic"),
                (StudioTab::Light, "Light"),
                (StudioTab::Motion, "Motion"),
                (StudioTab::Rig, "Rig"),
                (StudioTab::App, "App"),
            ],
        );
        ui.add_space(10.0);

        let cfg = self.cached_cfg.clone();
        let status = self.cached_status.clone();
        egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
            StudioTab::Obs => self.draw_tab_obs_inner(ui, &cfg, &status, false),
            StudioTab::Mic => self.draw_tab_mic_inner(ui, &cfg, &status),
            StudioTab::Light => self.draw_tab_light_inner(ui, &cfg, &status),
            StudioTab::Motion => self.draw_tab_motion(ui, &cfg, &status),
            StudioTab::Rig => {
                let id = cfg["model"].as_str().unwrap_or("");
                self.editor.draw(ui, &self.shared, id);
            }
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
            widgets::pane_header(
                ui,
                "OBS Connection",
                Some("WebSocket input for mic meters, lighting frames, and scene tracking."),
            );
        }

        if !connected && !source_only {
            widgets::section_card(ui, Some("STATUS"), |ui| {
                widgets::setting_row(
                    ui,
                    status["message"].as_str().unwrap_or("OBS disconnected"),
                    status["keyError"].as_str().filter(|s| !s.is_empty()),
                    |ui| {
                        widgets::badge(ui, BadgeTone::Amber, "Offline", true);
                    },
                );
            });
            widgets::section_card(ui, Some("CREDENTIALS"), |ui| {
                ui.label(RichText::new("WebSocket Port").size(12.0).color(theme::TEXT_SECONDARY));
                ui.text_edit_singleline(&mut self.obs_port_text);
                widgets::divider(ui);
                ui.label(
                    RichText::new("WebSocket Password")
                        .size(12.0)
                        .color(theme::TEXT_SECONDARY),
                );
                ui.add(egui::TextEdit::singleline(&mut self.obs_password).password(true));
                ui.horizontal(|ui| {
                    if widgets::action_button(ui, "Connect to OBS", ButtonVariant::Primary).clicked()
                    {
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
                    if cfg["saved"] == true
                        && widgets::action_button(
                            ui,
                            "Forget password",
                            ButtonVariant::Danger,
                        )
                        .clicked()
                    {
                        let _ = self.shared.patch(json!({"enabled": false}), true);
                        let _ = self.shared.cmd.send(Action::Forget);
                    }
                });
            });
        } else {
            widgets::section_card(ui, Some("SYPHON SOURCE"), |ui| {
                ui.label(
                    RichText::new("OBS Source Name")
                        .size(12.0)
                        .color(theme::TEXT_SECONDARY),
                );
                if ui.text_edit_singleline(&mut self.avatar_name_text).lost_focus() {
                    let clean = self.avatar_name_text.trim();
                    self.patch(
                        json!({"avatarName": if clean.is_empty() { "Avatar" } else { clean }}),
                    );
                }
                if widgets::action_button(
                    ui,
                    "Create Avatar Source in OBS",
                    ButtonVariant::Primary,
                )
                .clicked()
                {
                    self.shared
                        .report(json!({"sourceFeedback": "Creating Syphon source in OBS…"}));
                    self.shared.send("create_source", Value::Null);
                }
                if let Some(fb) = status["sourceFeedback"].as_str().filter(|s| !s.is_empty()) {
                    ui.label(RichText::new(fb).size(11.5).color(theme::TEXT_SECONDARY));
                }
                if !source_only {
                    widgets::divider(ui);
                    ui.horizontal(|ui| {
                        if widgets::action_button(
                            ui,
                            "Refresh Sources",
                            ButtonVariant::Secondary,
                        )
                        .clicked()
                        {
                            self.shared.send("refresh", Value::Null);
                        }
                        if widgets::action_button(ui, "Disconnect", ButtonVariant::Danger).clicked()
                        {
                            let _ = self.shared.patch(json!({"enabled": false}), true);
                            let _ = self.shared.cmd.send(Action::Disconnect);
                        }
                    });
                }
            });
        }
    }

    pub fn draw_tab_mic_inner(&mut self, ui: &mut egui::Ui, cfg: &Value, status: &Value) {
        widgets::pane_header(
            ui,
            "Microphone",
            Some("Drive lip-sync directly from your OBS mixer volume meter."),
        );

        widgets::section_card(ui, Some("INPUT"), |ui| {
            let mut voice_on = cfg["voiceEnabled"].as_bool().unwrap_or(true);
            widgets::setting_row(
                ui,
                "Microphone lip-sync",
                Some("Opens and closes the mouth from voice volume."),
                |ui| {
                    if widgets::toggle_switch(ui, &mut voice_on).changed() {
                        self.patch(json!({"voiceEnabled": voice_on, "automouth": true}));
                    }
                },
            );
            widgets::divider(ui);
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
        });

        widgets::section_card(ui, Some("SENSITIVITY"), |ui| {
            let mut gate = cfg["gate"].as_i64().unwrap_or(-45) as i32;
            draw_mic_meter(ui, self.cached_db, gate as f32);
            if ui
                .add(egui::Slider::new(&mut gate, -65..=-20).text("Opening threshold (dB)"))
                .changed()
            {
                self.patch(json!({"gate": gate}));
            }
            ui.label(
                RichText::new("Violet line = open threshold. Amber line = close threshold (−4 dB hysteresis to prevent flicker).")
                    .size(11.5)
                    .color(theme::TEXT_SECONDARY),
            );
        });
    }

    pub fn draw_tab_light_inner(&mut self, ui: &mut egui::Ui, cfg: &Value, status: &Value) {
        widgets::pane_header(
            ui,
            "Ambient Lighting",
            Some("Sample your OBS background so rim lights match the scene."),
        );

        let current_src = cfg["obsSource"].as_str().unwrap_or("").to_owned();
        if !current_src.is_empty()
            && !self.cached_geo_scene.is_empty()
            && current_src == self.cached_geo_scene
        {
            widgets::callout(
                ui,
                BadgeTone::Amber,
                "Feedback loop detected: this scene also contains your Avatar. Separate your backgrounds into their own scene.",
            );
            ui.add_space(6.0);
        }

        widgets::section_card(ui, Some("SOURCE & STRENGTH"), |ui| {
            egui::ComboBox::from_label("Background Source")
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
            widgets::divider(ui);
            let mut intensity = cfg["intensity"].as_i64().unwrap_or(90) as i32;
            if ui
                .add(egui::Slider::new(&mut intensity, 0..=100).text("Intensity (%)"))
                .changed()
            {
                self.patch(json!({"intensity": intensity}));
            }
            let mut hz = cfg["lightHz"].as_i64().unwrap_or(15) as i32;
            if ui
                .add(egui::Slider::new(&mut hz, 3..=30).text("Update rate (Hz)"))
                .changed()
            {
                self.patch(json!({"lightHz": hz}));
            }
            let mut smooth = cfg["lightSmooth"].as_i64().unwrap_or(35) as i32;
            if ui
                .add(egui::Slider::new(&mut smooth, 0..=100).text("Color smoothing"))
                .on_hover_text("Higher values fade between colors more slowly and flicker less.")
                .changed()
            {
                self.patch(json!({"lightSmooth": smooth}));
            }
        });

        widgets::section_card(ui, Some("POSITION & OUTPUT"), |ui| {
            let mut follow = cfg["follow"].as_bool().unwrap_or(true);
            widgets::setting_row(
                ui,
                "Follow avatar in OBS",
                Some("Automatically tracks the visible source bounds."),
                |ui| {
                    if widgets::toggle_switch(ui, &mut follow).changed() {
                        self.patch(json!({"follow": follow}));
                    }
                },
            );
            if !follow {
                widgets::divider(ui);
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
            widgets::divider(ui);
            let mut send = cfg["send"].as_bool().unwrap_or(true);
            widgets::setting_row(
                ui,
                "Scene light on avatar",
                Some("Applies live sampled colors to the rim shader."),
                |ui| {
                    if widgets::toggle_switch(ui, &mut send).changed() {
                        self.patch(json!({"send": send}));
                    }
                },
            );
            widgets::divider(ui);
            if widgets::action_button(ui, "Open Crop Editor…", ButtonVariant::Secondary).clicked() {
                self.show_crop_editor = true;
            }
        });
    }

    fn draw_tab_motion(&mut self, ui: &mut egui::Ui, cfg: &Value, status: &Value) {
        widgets::pane_header(
            ui,
            "Motion & Models",
            Some("Switch character artwork, typing mode, and manual channel overrides."),
        );

        widgets::section_card(ui, Some("CHARACTER MODEL"), |ui| {
            let current_model = cfg["model"].as_str().unwrap_or("").to_owned();
            if let Some(error) = status["renderError"].as_str().filter(|e| !e.is_empty()) {
                ui.colored_label(Color32::LIGHT_RED, error);
            }
            self.model_picker(ui, &current_model, status);
            ui.horizontal(|ui| {
                if widgets::action_button(ui, "Upload PNG…", ButtonVariant::Secondary).clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("PNG", &["png"])
                        .pick_file()
                    {
                        if let (Some(fname), Ok(bytes)) = (
                            path.file_name().and_then(|s| s.to_str()),
                            fs::read(&path),
                        ) {
                            match models::import(&self.shared.file, fname, &bytes) {
                                Ok(id) => {
                                    if let Ok(list) = models::scan(&self.shared.file) {
                                        self.shared.report(json!({"models": list}));
                                    }
                                    self.patch(json!({"model": id}));
                                    self.model_notice = format!("Loaded {id}");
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
                        .size(11.5)
                        .color(theme::TEXT_SECONDARY),
                );
            }
            widgets::divider(ui);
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
        });

        widgets::section_card(ui, Some("CHANNELS"), |ui| {
            for (idx, (key, label, min, max)) in [
                ("yaw", "Head turn", -100, 100),
                ("head", "Head tilt", -100, 100),
                ("nod", "Nod", -100, 100),
                ("brow", "Eyebrows", -100, 100),
                ("eyes", "Gaze", -100, 100),
                ("contact", "Eye contact", 0, 100),
                ("blink", "Blink", 0, 100),
                ("mouth", "Mouth", 0, 100),
                ("hood", "Breathing & hood", -100, 100),
                ("arms", "Typing", -100, 100),
            ]
            .into_iter()
            .filter(|(key, ..)| {
                !matches!(*key, "yaw" | "brow")
                    || self
                        .bridge
                        .active
                        .lock()
                        .unwrap()
                        .as_ref()
                        .is_some_and(|(_, m)| m.uses(key))
            })
            .enumerate()
            {
                if idx > 0 {
                    widgets::divider(ui);
                }
                let mut val = cfg[key].as_i64().unwrap_or(0) as i32;
                let mut auto = cfg[format!("auto{key}")].as_bool().unwrap_or(true);
                ui.horizontal(|ui| {
                    if widgets::toggle_switch(ui, &mut auto).changed() {
                        self.patch(json!({ format!("auto{key}"): auto, key: val }));
                    }
                    ui.label(
                        RichText::new("Auto")
                            .size(11.0)
                            .color(if auto {
                                theme::ACCENT_TEXT
                            } else {
                                theme::TEXT_MUTED
                            }),
                    );
                    if ui
                        .add(egui::Slider::new(&mut val, min..=max).text(label))
                        .changed()
                    {
                        self.patch(json!({ key: val, format!("auto{key}"): false }));
                    }
                });
            }
        });
    }

    fn draw_tab_app(&mut self, ui: &mut egui::Ui, status: &Value) {
        widgets::pane_header(
            ui,
            "App Settings",
            Some("Performance, startup behavior, and local storage."),
        );

        widgets::section_card(ui, Some("PERFORMANCE & STARTUP"), |ui| {
            let mut autostart = status["autostart"].as_bool().unwrap_or(false);
            widgets::setting_row(
                ui,
                "Launch at login",
                Some("Starts automatically when you sign in to macOS."),
                |ui| {
                    if widgets::toggle_switch(ui, &mut autostart).changed() {
                        let _ = mac::autostart(autostart);
                        self.shared
                            .report(json!({"autostart": mac::startup_enabled()}));
                    }
                },
            );
            widgets::divider(ui);
            let mut cur_fps = self.bridge.target_fps.load(Ordering::Relaxed);
            widgets::setting_row(
                ui,
                "Syphon Output FPS",
                Some("30 FPS cuts GPU/Metal load in half."),
                |ui| {
                    if widgets::segmented_control(
                        ui,
                        &mut cur_fps,
                        &[(30u32, "30 FPS"), (60u32, "60 FPS")],
                    ) {
                        self.bridge.target_fps.store(cur_fps, Ordering::Relaxed);
                        self.patch(json!({"targetFps": cur_fps}));
                    }
                },
            );
            widgets::divider(ui);
            widgets::setting_row(
                ui,
                "Animate when unfocused",
                Some("Keep off for 0% UI CPU while OBS stays at full FPS."),
                |ui| {
                    widgets::toggle_switch(ui, &mut self.preview_when_unfocused);
                },
            );
        });

        widgets::section_card(ui, Some("LOCAL DATA"), |ui| {
            widgets::path_info_row(ui, "Settings file", &self.shared.file.display().to_string());
            widgets::divider(ui);
            widgets::path_info_row(
                ui,
                "Render engine",
                "Pure Rust · wgpu Push Constants · Metal + Syphon",
            );
        });

        ui.horizontal(|ui| {
            if widgets::action_button(ui, "Run Setup Guide Again", ButtonVariant::Secondary)
                .clicked()
            {
                self.mode = AppMode::Studio;
                self.show_wizard = true;
                self.wizard_step = 1;
            }
            if widgets::action_button(ui, "Quit HoodTuber", ButtonVariant::Danger).clicked() {
                self.bridge.shutdown.store(true, Ordering::Relaxed);
                std::process::exit(0);
            }
        });
    }
}

impl eframe::App for HoodTuberApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let (minimized, focused) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.minimized.unwrap_or(false), vp.focused.unwrap_or(true))
        });
        let ui_animating = !minimized && (focused || self.preview_when_unfocused);
        self.bridge
            .window_visible
            .store(ui_animating, Ordering::Relaxed);

        if minimized {
            return;
        }

        self.drain_ui_events();

        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(theme::SIDEBAR_BG)
                    .inner_margin(Margin::symmetric(16, 10))
                    .stroke(Stroke::new(1.0_f32, theme::DIVIDER)),
            )
            .show(ctx, |ui| {
                self.draw_header(ui);
            });

        egui::TopBottomPanel::bottom("footer")
            .frame(
                egui::Frame::new()
                    .fill(theme::SIDEBAR_BG)
                    .inner_margin(Margin::symmetric(16, 10))
                    .stroke(Stroke::new(1.0_f32, theme::DIVIDER)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let mut running = self.cached_cfg["running"].as_bool().unwrap_or(true);
                    if widgets::action_button(
                        ui,
                        if running { "Pause" } else { "Resume" },
                        if running {
                            ButtonVariant::Secondary
                        } else {
                            ButtonVariant::Primary
                        },
                    )
                    .clicked()
                    {
                        running = !running;
                        self.patch(json!({"running": running}));
                    }
                    ui.add_space(6.0);
                    let mut send = self.cached_cfg["send"].as_bool().unwrap_or(true);
                    if widgets::toggle_switch(ui, &mut send).changed() {
                        self.patch(json!({"send": send}));
                    }
                    ui.label(
                        RichText::new("Scene light on avatar")
                            .size(12.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(8.0);
                    let gate = self.cached_cfg["gate"].as_i64().unwrap_or(-45) as f32;
                    draw_mic_meter(ui, self.cached_db, gate);
                });
            });

        egui::SidePanel::right("controls")
            .resizable(true)
            .default_width(400.0)
            .min_width(340.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::CONTENT_PANEL_BG)
                    .inner_margin(Margin::symmetric(16, 14))
                    .stroke(Stroke::new(1.0_f32, theme::DIVIDER)),
            )
            .show(ctx, |ui| {
                if self.show_wizard {
                    let cfg = self.cached_cfg.clone();
                    let status = self.cached_status.clone();
                    wizard::draw_setup_guide(self, ui, &cfg, &status);
                } else {
                    match self.mode {
                        AppMode::Live => {
                            egui::ScrollArea::vertical().show(ui, |ui| self.draw_live_panel(ui));
                        }
                        AppMode::Studio => self.draw_studio_panel(ui),
                    }
                }
            });

        if self.show_crop_editor {
            let cfg = self.cached_cfg.clone();
            crop::draw_crop_window(self, ctx, &cfg);
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::WINDOW_BG)
                    .inner_margin(Margin::same(16)),
            )
            .show(ctx, |ui| {
                ui.centered_and_justified(|ui| {
                    self.draw_preview(ui);
                });
            });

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
            let rx_scene = loader::watch(
                device.clone(),
                queue.clone(),
                &res,
                shared.clone(),
                bridge.clone(),
                loaded_model.clone(),
            );
            loader::activate(&mut res.scene, &loaded_model, &shared, &bridge);
            let mut hotkey_at = Instant::now();
            let mut snapshots: Vec<mpsc::Sender<Result<Vec<u8>, String>>> = Vec::new();
            let mut lights = [0.0f32; 19];
            // What the avatar shows; follows `lights` softly so that changing scenes do not flicker.
            let mut shown_lights = [0.0f32; 19];
            let mut light_time = light_time_constant(&shared.get());
            let mut mouth_goal = 0.0f32;
            let mut gate = shared.get()["gate"].as_f64().unwrap_or(-45.0) as f32;
            let mut typing_active = false;
            let mut last_tick = Instant::now();
            let mut fps = 60.0f32;

            while !bridge.shutdown.load(Ordering::Relaxed) {
                let frame_start = Instant::now();

                while let Ok(msg) = rx_cmd.try_recv() {
                    if matches!(msg, RenderMsg::SetExpression(_) | RenderMsg::Action(_)) {
                        hotkey_at = Instant::now();
                    }
                    // A command line request is turned into the same message a button sends.
                    let msg = match msg {
                        RenderMsg::Play(name, reply) => {
                            let m = res.scene.manifest.clone();
                            let same = |s: &str| s.eq_ignore_ascii_case(&name);
                            let action = m.actions.iter().position(|a| {
                                same(&a.label) || a.signal.as_deref().is_some_and(same)
                            });
                            let expression = m
                                .expressions
                                .iter()
                                .copied()
                                .find(|e| same(&format!("{e:?}")));
                            let outcome = match (action, expression) {
                                (Some(_), _) if !anim_cfg.running => {
                                    Err("Animation is paused".to_owned())
                                }
                                (Some(i), _) => Ok((
                                    RenderMsg::Action(i),
                                    match m.actions[i].action {
                                        Some(LiveAction::LookAtCamera | LiveAction::BurstTyping) => {
                                            "toggled; play it again to switch back"
                                        }
                                        _ if m.actions[i].toggle => {
                                            "toggled; play it again to switch back"
                                        }
                                        _ => "started",
                                    },
                                )),
                                (None, Some(e)) => Ok((
                                    RenderMsg::SetExpression(e),
                                    "stays until another expression, e.g. Neutral",
                                )),
                                (None, None) => {
                                    Err(format!("This model has no action or expression {name}"))
                                }
                            };
                            match outcome {
                                Ok((message, note)) => {
                                    let _ = reply.send(Ok(note.to_owned()));
                                    message
                                }
                                Err(error) => {
                                    let _ = reply.send(Err(error));
                                    continue;
                                }
                            }
                        }
                        other => other,
                    };
                    match msg {
                        RenderMsg::Play(..) => {}
                        RenderMsg::Snapshot(reply) => snapshots.push(reply),
                        RenderMsg::SetExpression(e) => {
                            if res.scene.manifest.expressions.contains(&e) {
                                anim.set_expression(e);
                                bridge.live.lock().unwrap().expression = e;
                            }
                        }
                        RenderMsg::Action(i) => {
                            let Some(a) = res.scene.manifest.actions.get(i) else {
                                continue;
                            };
                            let Some(builtin) = a.action else {
                                res.scene.trigger(i);
                                continue;
                            };
                            anim.trigger(builtin);
                            let mut live = bridge.live.lock().unwrap();
                            match builtin {
                                LiveAction::LookAtCamera => live.looking = !live.looking,
                                LiveAction::BurstTyping => live.burst = !live.burst,
                                _ => {}
                            }
                        }
                    }
                }

                loop {
                    match rx_events.try_recv() {
                        Ok((k, v)) => match k {
                            // Only "light" is meant for the avatar: "palette" keeps coming while
                            // sending is switched off.
                            "light" => {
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
                                anim_cfg = AnimSettings::from_value(&v);
                                light_time = light_time_constant(&v);
                                gate = v["gate"].as_f64().unwrap_or(-45.0) as f32;
                            }
                            _ => {}
                        },
                        Err(TryRecvError::Lagged(_)) => {
                            let cfg = shared.get();
                            anim_cfg = AnimSettings::from_value(&cfg);
                            light_time = light_time_constant(&cfg);
                            gate = cfg["gate"].as_f64().unwrap_or(-45.0) as f32;
                        }
                        Err(TryRecvError::Empty | TryRecvError::Closed) => break,
                    }
                }

                if let Ok((id, scene)) = rx_scene.try_recv() {
                    res.scene = scene;
                    rig = res.scene.rig.clone();
                    loader::activate(&mut res.scene, &id, &shared, &bridge);
                    loaded_model = id;
                    let mut live = bridge.live.lock().unwrap();
                    let actions = &res.scene.manifest.actions;
                    let offers = |a| actions.iter().any(|b| b.action == Some(a));
                    if live.looking && !offers(LiveAction::LookAtCamera) {
                        anim.trigger(LiveAction::LookAtCamera);
                        live.looking = false;
                    }
                    if live.burst && !offers(LiveAction::BurstTyping) {
                        anim.trigger(LiveAction::BurstTyping);
                        live.burst = false;
                    }
                    if !res.scene.manifest.expressions.contains(&live.expression) {
                        live.expression = Expression::Neutral;
                        anim.set_expression(Expression::Neutral);
                    }
                }

                if bridge.controls_changed.swap(false, Ordering::Relaxed) {
                    loader::apply_controls(&mut res.scene, &loaded_model, &bridge);
                }

                if bridge.reload_model.swap(false, Ordering::Relaxed) {
                    let (dir, rig_val) = load_model_bundle(&shared, &loaded_model);
                    // A broken package keeps the current scene on screen.
                    match res.reload_model(&device, &queue, &dir) {
                        Ok(()) => {
                            rig = RigParams::from_value(&rig_val);
                            loader::activate(&mut res.scene, &loaded_model, &shared, &bridge);
                        }
                        Err(e) => {
                            eprintln!("Reload failed: {e:#}");
                            shared.report(json!({"renderError":format!("{loaded_model} · {e:#}")}));
                        }
                    }
                }

                // Read back from the scene, so a new or reloaded model starts with all off.
                bridge.live.lock().unwrap().toggled = res.scene.graph.toggled();

                let visible = bridge.window_visible.load(Ordering::Relaxed);
                let clients = res.has_syphon_clients();
                bridge.syphon_clients.store(clients, Ordering::Relaxed);

                let awake = bridge
                    .awake_until
                    .lock()
                    .unwrap()
                    .is_some_and(|t| Instant::now() < t);
                if visible || clients || awake {
                    let dt = frame_start
                        .duration_since(last_tick)
                        .as_secs_f32()
                        .clamp(0.001, 0.06);
                    last_tick = frame_start;
                    fps = fps * 0.9 + (1.0 / dt) * 0.1;
                    bridge
                        .render_fps_x10
                        .store((fps * 10.0).round() as u32, Ordering::Relaxed);

                    anim_cfg.accepts_typing = res.scene.manifest.keyboard;
                    // A shortcut is a key press too; do not let it start typing.
                    let typing = typing_active && hotkey_at.elapsed() > Duration::from_millis(400);
                    let mut mouth = mouth_goal;
                    let listening = bridge.voice.listening();
                    // Without an OBS microphone our own capture also opens the mouth.
                    // With one, OBS stays in charge so that muting there still works.
                    // Decided per frame on a copy, never stored in the settings.
                    let mut cfg = anim_cfg.clone();
                    if listening && !cfg.mic_active {
                        let over = bridge.voice.db() - gate;
                        mouth = if over > 0.0 {
                            ((over + 3.0) / 30.0).clamp(0.09, 1.0)
                        } else {
                            0.0
                        };
                        cfg.mic_active = true;
                    }
                    let mut pose = anim.step(dt, &cfg, typing, mouth);
                    if listening && mouth > 0.0 && pose.mouth > 0.0 {
                        pose.form = bridge.voice.form() * (pose.mouth * 4.0).min(1.0);
                    }
                    let blend = if light_time > 0.0 {
                        1.0 - (-dt / light_time).exp()
                    } else {
                        1.0
                    };
                    for (shown, target) in shown_lights.iter_mut().zip(&lights) {
                        *shown += (target - *shown) * blend;
                    }
                    let ambient = res.scene.manifest.ambient;
                    let mut uniforms = AvatarUniforms::from_state(
                        pose,
                        &rig,
                        if ambient { &shown_lights } else { &[0.0; 19] },
                    );
                    // Runs the package's springs; without it layers and hair stay rigid.
                    res.scene.apply(
                        &mut uniforms,
                        pose,
                        dt,
                        anim_cfg.running,
                        anim_cfg.auto_arms,
                    );
                    res.render_and_publish(&device, &queue, &uniforms);
                    // Only now does the picture contain everything requested before it.
                    for reply in snapshots.drain(..) {
                        let pixels =
                            crate::engine::offline::read_pixels(&res, &device, &queue);
                        let _ = reply.send(pixels.map_err(|e| format!("{e:#}")));
                    }

                    let target_fps = bridge.target_fps.load(Ordering::Relaxed).max(1) as u64;
                    let frame_time = Duration::from_micros(1_000_000 / target_fps);
                    let elapsed = frame_start.elapsed();
                    if let Some(sleep_dur) = frame_time.checked_sub(elapsed) {
                        thread::sleep(sleep_dur);
                    }
                } else {
                    bridge.render_fps_x10.store(0, Ordering::Relaxed);
                    last_tick = Instant::now();
                    thread::sleep(IDLE_SLEEP);
                }
            }
        });
}

/// Seconds in which the shown light covers about two thirds of a color change.
fn light_time_constant(cfg: &Value) -> f32 {
    cfg["lightSmooth"].as_f64().unwrap_or(35.0) as f32 / 100.0
}

fn load_model_bundle(shared: &Shared, model: &str) -> (std::path::PathBuf, Value) {
    let dir = models::folder(&shared.file, model)
        .unwrap_or_else(|_| crate::config::models_dir(&shared.file));
    let rig = models::read(&dir).unwrap_or_else(|_| models::preset());
    (dir, rig)
}

fn controls_file(shared: &Shared) -> std::path::PathBuf {
    shared.file.with_file_name("controls.json")
}

fn load_controls(shared: &Shared) -> Value {
    fs::read(controls_file(shared))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

pub fn draw_mic_meter(ui: &mut egui::Ui, db: f32, open_db: f32) {
    let width = ui.available_width().clamp(140.0, 420.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 14.0), egui::Sense::hover());
    let pct = |v: f32| ((v + 70.0) / 70.0).clamp(0.0, 1.0);
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(7), theme::INPUT_BG);
    let fill_w = rect.width() * pct(db);
    if fill_w > 0.0 {
        let fill = egui::Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
        p.rect_filled(fill, CornerRadius::same(7), theme::SUCCESS);
    }
    let x_open = rect.left() + rect.width() * pct(open_db);
    let x_close = rect.left() + rect.width() * pct((open_db - 4.0).max(-70.0));
    p.rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(x_close, rect.top()),
            egui::pos2(x_open, rect.bottom()),
        ),
        0.0,
        theme::ACCENT_TINT,
    );
    p.line_segment(
        [egui::pos2(x_close, rect.top()), egui::pos2(x_close, rect.bottom())],
        Stroke::new(2.0_f32, theme::AMBER),
    );
    p.line_segment(
        [egui::pos2(x_open, rect.top()), egui::pos2(x_open, rect.bottom())],
        Stroke::new(2.0_f32, theme::ACCENT_TEXT),
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(1.0_f32, theme::CARD_BORDER),
        egui::StrokeKind::Inside,
    );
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
                    label: Some("hoodtuber"),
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
            .with_title("HoodTuber")
            .with_inner_size([1120.0, 720.0])
            .with_min_inner_size([780.0, 540.0]),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options,
        ..Default::default()
    };
    eframe::run_native(
        "HoodTuber",
        options,
        Box::new(move |cc| Ok(Box::new(HoodTuberApp::new(cc, shared.clone())))),
    )
    .map_err(|e| anyhow::anyhow!("UI error: {e}"))
}
