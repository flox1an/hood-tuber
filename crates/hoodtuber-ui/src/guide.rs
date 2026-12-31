//! The guide for the first start: the tabs of Setup in a sensible order.
use super::{
    context::{Context, Go},
    setup::{audio, light, obs::ObsPane},
    theme,
    widgets::{self, BadgeTone, ButtonVariant},
};
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};
use hoodtuber_core::settings::AudioSource;
use hoodtuber_platform as platform;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Obs,
    Source,
    Audio,
    Light,
    Done,
}
use Step::*;
const STEPS: [(Step, &str); 5] = [
    (Obs, "1. OBS"),
    (Source, "2. Source"),
    (Audio, "3. Audio"),
    (Light, "4. Light"),
    (Done, "5. Done"),
];

pub struct Guide {
    step: Step,
}

impl Default for Guide {
    fn default() -> Self {
        Self { step: Obs }
    }
}

impl Guide {
    pub fn draw(&mut self, ui: &mut egui::Ui, cx: &Context, obs: &mut ObsPane) {
        let position = self.step as usize;
        let subtitle = format!(
            "Step {} of {} — configure everything step by step.",
            position + 1,
            STEPS.len()
        );
        widgets::pane_header(ui, "Setup Guide", Some(&subtitle));
        self.progress(ui, cx);
        ui.add_space(10.0);
        egui::ScrollArea::vertical()
            .id_salt(("guide", position))
            .max_height((ui.available_height() - 52.0).max(160.0))
            .show(ui, |ui| match self.step {
                Obs => {
                    instructions(ui);
                    obs.draw(ui, cx);
                }
                Source => source(ui, cx, obs),
                Audio => audio::draw(ui, cx),
                Light => light::draw(ui, cx),
                Done => summary(ui, cx),
            });
        ui.add_space(6.0);
        widgets::divider(ui);
        ui.add_space(6.0);
        self.navigation(ui, cx, position);
    }

    fn progress(&mut self, ui: &mut egui::Ui, cx: &Context) {
        egui::Frame::new()
            .fill(theme::CONTROL_TRACK_BG)
            .stroke(Stroke::new(1.0_f32, theme::CARD_BORDER))
            .corner_radius(theme::CONTROL_RADIUS)
            .inner_margin(Margin::same(3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (step, label) in STEPS {
                        if step_button(ui, label, step == self.step, is_done(step, cx)).clicked() {
                            self.step = step;
                        }
                    }
                });
            });
    }

    fn navigation(&mut self, ui: &mut egui::Ui, cx: &Context, position: usize) {
        let mut finished = false;
        ui.horizontal(|ui| {
            let back = ui.add_enabled(position > 0, egui::Button::new("← Back"));
            if back.clicked() {
                self.step = STEPS[position - 1].0;
            }
            let last = position + 1 == STEPS.len();
            if !last {
                let skip = widgets::action_button(ui, "Skip guide", ButtonVariant::Secondary);
                finished |= skip
                    .on_hover_text("You can open it again in Setup → App")
                    .clicked();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let next = if last {
                    "Finish & Open Live"
                } else {
                    "Next →"
                };
                if widgets::action_button(ui, next, ButtonVariant::Primary).clicked() {
                    if last {
                        finished = true;
                    } else {
                        self.step = STEPS[position + 1].0;
                    }
                }
            });
        });
        if finished {
            cx.state.configure(|s| s.onboarded = true);
            cx.go(Go::CloseGuide);
        }
    }
}

fn is_done(step: Step, cx: &Context) -> bool {
    match step {
        Obs => cx.status.connected,
        Source => cx.renderer.is_streaming(),
        Audio => cx.settings.hears_voice(),
        Light => !cx.settings.obs_source.is_empty(),
        Done => false,
    }
}

fn step_button(ui: &mut egui::Ui, label: &str, active: bool, done: bool) -> egui::Response {
    let label = if done && !active {
        format!("✓ {label}")
    } else {
        label.to_owned()
    };
    let color = match (active, done) {
        (true, _) => theme::TEXT_PRIMARY,
        (_, true) => theme::SUCCESS,
        _ => theme::TEXT_SECONDARY,
    };
    let (fill, edge) = if active {
        (
            theme::CONTROL_PILL_BG,
            Stroke::new(1.0_f32, theme::ACTIVE_PILL_BORDER),
        )
    } else {
        (Color32::TRANSPARENT, Stroke::NONE)
    };
    ui.add(
        egui::Button::new(RichText::new(label).size(11.5).strong().color(color))
            .corner_radius(CornerRadius::same(6))
            .min_size(egui::vec2(0.0, 26.0))
            .fill(fill)
            .stroke(edge),
    )
}

fn paragraph(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(theme::TEXT_SECONDARY));
}

fn instructions(ui: &mut egui::Ui) {
    widgets::section_card(ui, Some("WHY CONNECT OBS?"), |ui| {
        paragraph(ui, "Reading your mic level and background scene colors requires OBS WebSocket — no virtual camera or second audio track needed.");
        widgets::divider(ui);
        for step in [
            "1. In OBS, open Tools → WebSocket Server Settings.",
            "2. Enable WebSocket Server and authentication (port 4455).",
            "3. Click Show Connect Info, copy the password, and press Apply.",
        ] {
            ui.label(RichText::new(step).size(12.0));
        }
    });
}

fn source(ui: &mut egui::Ui, cx: &Context, obs: &mut ObsPane) {
    let output = platform::output_name();
    let heading = format!("ADD {} OUTPUT TO OBS", output.to_uppercase());
    widgets::section_card(ui, Some(&heading), |ui| {
        paragraph(
            ui,
            if cfg!(target_os = "windows") {
                "OBS displays the transparent DirectX 12 texture directly from your GPU via the OBS Spout2 plugin. Choose the resolution in Setup → App."
            } else if cfg!(target_os = "linux") {
                "Choose Window Capture (stock OBS on Wayland/X11) or obs-vkcapture (zero-copy Vulkan DMA-BUF), and open the clean \"HoodTuber Output\" window below."
            } else {
                "OBS displays the transparent Metal texture directly from your GPU. Choose the resolution in Setup → App."
            },
        );
        widgets::divider(ui);
        if cx.status.connected {
            obs.source(ui, cx);
        } else {
            let text =
                format!("Connect to OBS in Step 1 to enable one-click {output} source creation.");
            widgets::callout(ui, BadgeTone::Amber, &text);
        }
    });
}

fn summary(ui: &mut egui::Ui, cx: &Context) {
    let s = &cx.settings;
    let audio = match (s.audio_source, s.mic.as_str(), s.mic_device.as_str()) {
        (AudioSource::Off, ..) => "Optional".to_owned(),
        (AudioSource::Obs, "", _) => "OBS (no input selected)".to_owned(),
        (AudioSource::Obs, input, _) => format!("OBS · {input}"),
        (AudioSource::Mic, _, "") => "System default microphone".to_owned(),
        (AudioSource::Mic, _, device) => format!("Mic · {device}"),
    };
    let light = if s.obs_source.is_empty() {
        "Optional"
    } else {
        &s.obs_source
    };
    let connected = cx.status.connected;
    widgets::section_card(ui, Some("READY CHECK"), |ui| {
        for (i, (name, ok, detail)) in [
            (
                "OBS WebSocket",
                connected,
                if connected { "Connected" } else { "Optional" },
            ),
            ("Audio", s.hears_voice(), &audio),
            ("Ambient Light", !s.obs_source.is_empty(), light),
            ("Model", cx.active.is_some(), cx.model_name()),
        ]
        .into_iter()
        .enumerate()
        {
            if i > 0 {
                widgets::divider(ui);
            }
            widgets::setting_row(ui, name, None, |ui| {
                let tone = if ok {
                    BadgeTone::Success
                } else {
                    BadgeTone::Neutral
                };
                widgets::badge(ui, tone, detail, ok);
            });
        }
    });
}
