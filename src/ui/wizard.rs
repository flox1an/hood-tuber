use crate::{
    platform,
    ui::{
        theme,
        widgets::{self, BadgeTone, ButtonVariant},
        HoodTuberApp,
    },
};
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};
use serde_json::{json, Value};

pub fn draw_setup_guide(app: &mut HoodTuberApp, ui: &mut egui::Ui, cfg: &Value, status: &Value) {
    let step = app.wizard_step;
    let connected = status["connected"] == true;
    let audio_source = cfg["audioSource"].as_str().unwrap_or("off");
    let mic = cfg["mic"].as_str().unwrap_or("");
    let mic_device = cfg["micDevice"].as_str().unwrap_or("");
    let audio_configured = match audio_source {
        "obs" => !mic.is_empty(),
        "mic" => true,
        _ => false,
    };
    let audio_label = match audio_source {
        "obs" if !mic.is_empty() => format!("OBS · {mic}"),
        "obs" => "OBS (no input selected)".to_owned(),
        "mic" if !mic_device.is_empty() => format!("Mic · {mic_device}"),
        "mic" => "System default microphone".to_owned(),
        _ => "Optional".to_owned(),
    };
    let src = cfg["obsSource"].as_str().unwrap_or("");

    widgets::pane_header(
        ui,
        "Setup Guide",
        Some(&format!("Step {step} of 5 — configure everything step by step.")),
    );

    // Compact step progress bar modeled after NosTube's segmented track
    egui::Frame::new()
        .fill(theme::CONTROL_TRACK_BG)
        .stroke(Stroke::new(1.0_f32, theme::CARD_BORDER))
        .corner_radius(theme::CONTROL_RADIUS)
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (idx, label, done) in [
                    (1u8, "1. OBS", connected),
                    (2u8, "2. Source", app.bridge_has_syphon()),
                    (3u8, "3. Audio", audio_configured),
                    (4u8, "4. Light", !src.is_empty()),
                    (5u8, "5. Done", false),
                ] {
                    let active = step == idx;
                    let text_str = if done && !active {
                        format!("✓ {label}")
                    } else {
                        label.to_owned()
                    };
                    let fg = if active {
                        theme::TEXT_PRIMARY
                    } else if done {
                        theme::SUCCESS
                    } else {
                        theme::TEXT_SECONDARY
                    };
                    let mut btn = egui::Button::new(RichText::new(text_str).size(11.5).strong().color(fg))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(egui::vec2(0.0, 26.0));
                    if active {
                        btn = btn
                            .fill(theme::CONTROL_PILL_BG)
                            .stroke(Stroke::new(1.0_f32, theme::ACTIVE_PILL_BORDER));
                    } else {
                        btn = btn.fill(Color32::TRANSPARENT).stroke(Stroke::NONE);
                    }
                    if ui.add(btn).clicked() {
                        app.wizard_step = idx;
                    }
                }
            });
        });

    ui.add_space(10.0);

    egui::ScrollArea::vertical()
        .max_height((ui.available_height() - 52.0).max(160.0))
        .show(ui, |ui| match step {
            1 => {
                widgets::section_card(ui, Some("Why connect OBS?"), |ui| {
                    ui.label(
                        RichText::new("Reading your mic level and background scene colors requires OBS WebSocket — no virtual camera or second audio track needed.")
                            .size(12.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                    widgets::divider(ui);
                    ui.label(RichText::new("1. In OBS, open Tools → WebSocket Server Settings.").size(12.0));
                    ui.label(RichText::new("2. Enable WebSocket Server and authentication (port 4455).").size(12.0));
                    ui.label(RichText::new("3. Click Show Connect Info, copy the password, and press Apply.").size(12.0));
                });
                app.draw_tab_obs_inner(ui, cfg, status, false);
            }
            2 => {
                let heading = format!("Add {} Output to OBS", platform::output_name());
                let body = if cfg!(target_os = "windows") {
                    "OBS displays the transparent DirectX 12 texture directly from your GPU via the OBS Spout2 plugin. Choose the resolution in Setup → App."
                } else if cfg!(target_os = "linux") {
                    "Choose Window Capture (stock OBS on Wayland/X11) or obs-vkcapture (zero-copy Vulkan DMA-BUF), and open the clean \"HoodTuber Output\" window below."
                } else {
                    "OBS displays the transparent Metal texture directly from your GPU. Choose the resolution in Setup → App."
                };
                let callout = format!(
                    "Connect to OBS in Step 1 to enable one-click {} source creation.",
                    platform::output_name()
                );
                widgets::section_card(ui, Some(&heading), |ui| {
                    ui.label(
                        RichText::new(body)
                            .size(12.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                    widgets::divider(ui);
                    if connected {
                        app.draw_tab_obs_inner(ui, cfg, status, true);
                    } else {
                        widgets::callout(ui, BadgeTone::Amber, &callout);
                    }
                });
            }
            3 => {
                widgets::section_card(ui, Some("Audio Lip-Sync"), |ui| {
                    ui.label(
                        RichText::new("Choose an OBS mixer input, a local microphone, or no input at all.")
                            .size(12.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                });
                app.draw_tab_mic_inner(ui, cfg, status);
            }
            4 => {
                widgets::section_card(ui, Some("Ambient Rim Lighting"), |ui| {
                    ui.label(
                        RichText::new("Samples the scene behind your avatar so the edges of your avatar reflect your real desktop colors.")
                            .size(12.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                });
                app.draw_tab_light_inner(ui, cfg, status);
            }
            _ => {
                widgets::section_card(ui, Some("Ready Check"), |ui| {
                    for (i, (name, ok, detail)) in [
                        (
                            "OBS WebSocket",
                            connected,
                            if connected { "Connected" } else { "Optional" },
                        ),
                        (
                            "Audio",
                            audio_configured,
                            audio_label.as_str(),
                        ),
                        (
                            "Ambient Light",
                            !src.is_empty(),
                            if src.is_empty() { "Optional" } else { src },
                        ),
                        ("Model", true, cfg["model"].as_str().unwrap_or("")),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if i > 0 {
                            widgets::divider(ui);
                        }
                        widgets::setting_row(ui, name, None, |ui| {
                            widgets::badge(
                                ui,
                                if ok {
                                    BadgeTone::Success
                                } else {
                                    BadgeTone::Neutral
                                },
                                detail,
                                ok,
                            );
                        });
                    }
                });
            }
        });

    ui.add_space(6.0);
    widgets::divider(ui);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui
            .add_enabled(step > 1, egui::Button::new("← Back"))
            .clicked()
        {
            app.wizard_step = step.saturating_sub(1).max(1);
        }
        if widgets::action_button(ui, "Skip", ButtonVariant::Secondary).clicked() {
            app.patch(json!({"onboarded": true}));
            app.show_wizard = false;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let next_label = if step < 5 {
                "Next →"
            } else {
                "Finish & Open Live"
            };
            if widgets::action_button(ui, next_label, ButtonVariant::Primary).clicked() {
                if step < 5 {
                    app.wizard_step = step + 1;
                } else {
                    app.patch(json!({"onboarded": true}));
                    app.show_wizard = false;
                }
            }
        });
    });
}
